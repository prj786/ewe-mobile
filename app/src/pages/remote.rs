//! Remote (`src/lib/screens/Remote.svelte`): this computer's mouse and
//! keyboard, on the phone.
//!
//! The pad moves the phone's pointer while you hold and drag; a click taps,
//! holding still puts the finger down for a swipe, the wheel turns the
//! page, and the other mouse buttons are the phone's Back, Home and Recent
//! apps. The typing box sends keys to whatever field is open on the phone.
//!
//! None of it works until the phone allows it — KDE Connect has to be an
//! accessibility service there, and until it is the phone drops everything
//! without a word. Two things do come back, and the page is built on them:
//! `store.screen.keyboard` (the phone says it takes input) and `key_acks`
//! (it typed a key). What a gesture means is [`touch`] (remote.js).
//!
//! Every call goes out in order, one at a time (a click never overtakes the
//! move that led to it); moves waiting in the line are added up into one,
//! so a slow phone gets fewer, bigger moves, never a flood. The line
//! ([`Line`]) outlives the page, as Remote.svelte's promise chain did: what
//! was typed or done before the page was left still goes, in order. A
//! finger left down on the phone when the page goes is lifted ([`Lift`]):
//! the finger counts as up only once a release went through.

pub mod keys;
pub mod pad;
pub mod touch;

use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use ewe::iced::font::Weight;
use ewe::iced::widget::{Row, column, container, row, text};
use ewe::iced::{Pixels, widget::Id};
use ewe::prelude::*;
use ewe::theme::{Container, Text as TextClass};
use ewe::widget::button;
use mobile_core::api::Api;
use serde_json::Value;

use crate::app::Message;
use crate::cx::{Cx, after};
use crate::demo::Demo;
use crate::pages::{Layers, PageMsg};
use crate::parts::alert;
use crate::parts::rich::marked;
use crate::parts::{self, group};
use crate::store::Private;
use crate::store::screen as store;
use touch::{Act, KeyIn, Look, Mods, Pad, Part, Wheel, is_touch, paste_parts};

/// A key with no echo from the phone this long after it went nowhere.
const ANSWER: Duration = Duration::from_millis(1500); // ewe-lint: allow — Remote.svelte's 1.5 s
/// One failure toast per this long, not one per movement.
const QUIET: Duration = Duration::from_secs(5); // ewe-lint: allow — Remote.svelte's 5 s
/// The echo line keeps the last few keys.
const ECHO: usize = 32;

/// One call to the phone, waiting its turn. What is typed prints as its
/// length only.
#[derive(Debug, Clone, PartialEq)]
pub enum Send {
    Move {
        device: String,
        dx: i32,
        dy: i32,
    },
    Do {
        device: String,
        action: &'static str,
        dx: Option<f64>,
        dy: Option<f64>,
    },
    Key {
        device: String,
        key: Private<String>,
        mods: Mods,
    },
    Text {
        device: String,
        text: Private<String>,
    },
}

/// Whether a finger is down on the phone: `singlehold` went into the line
/// and no `singlerelease` has gone through since.
#[derive(Debug, Default)]
pub struct Finger {
    down: AtomicBool,
    /// releases in the line or out, not answered yet
    releasing: AtomicU32,
    /// the page went while a release was in the line: if that one fails,
    /// one more is sent
    orphaned: AtomicBool,
}

impl Finger {
    pub fn is_down(&self) -> bool {
        self.down.load(Ordering::SeqCst)
    }
}

/// The line of calls to the phone (Remote.svelte's `inOrder`): one at a
/// time, in the order they happened. Each call is its own task waiting its
/// turn; the tasks run whatever the page does, so leaving the page drops
/// nothing that was already in the line.
#[derive(Debug, Clone, Default)]
pub struct Line {
    waiting: Arc<Mutex<VecDeque<Send>>>,
    turn: Arc<tokio::sync::Mutex<()>>,
    pub finger: Arc<Finger>,
}

impl Line {
    /// The calls waiting their turn (the one out is not among them).
    pub fn waiting(&self) -> Vec<Send> {
        self.lock().iter().cloned().collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, VecDeque<Send>> {
        self.waiting.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `s` into the line; a move behind a move still waiting is added to it
    /// (`false`: nothing new to send).
    fn add(&self, s: Send) -> bool {
        let mut q = self.lock();
        if let (
            Send::Move { device, dx, dy },
            Some(Send::Move {
                device: d2,
                dx: x2,
                dy: y2,
            }),
        ) = (&s, q.back_mut())
            && device == d2
        {
            *x2 += dx;
            *y2 += dy;
            return false;
        }
        if let Send::Do { action, .. } = &s {
            match *action {
                "singlehold" => self.finger.down.store(true, Ordering::SeqCst),
                "singlerelease" => {
                    self.finger.releasing.fetch_add(1, Ordering::SeqCst);
                }
                _ => {}
            }
        }
        q.push_back(s);
        true
    }

    /// The call at the head of the line, once it is its turn (one task per
    /// call added). A release that went through lifts the finger.
    async fn next(self, api: Api) -> Result<(), String> {
        let _turn = self.turn.clone().lock_owned().await; // held until this one is answered
        let Some(s) = self.lock().pop_front() else {
            return Ok(());
        };
        let release = matches!(
            s,
            Send::Do {
                action: "singlerelease",
                ..
            }
        );
        let device = match &s {
            Send::Move { device, .. }
            | Send::Do { device, .. }
            | Send::Key { device, .. }
            | Send::Text { device, .. } => device.clone(),
        };
        let r = send(api.clone(), s).await;
        if release {
            let f = &self.finger;
            f.releasing.fetch_sub(1, Ordering::SeqCst);
            if r.is_ok() {
                f.down.store(false, Ordering::SeqCst);
                f.orphaned.store(false, Ordering::SeqCst);
            } else if f.orphaned.swap(false, Ordering::SeqCst) {
                // nobody is left to lift it: once more (after this turn)
                self.lift(&api, &device);
            }
        }
        r
    }

    /// The page went with the finger down: lift it — unless a release is
    /// in the line already (then once more if that one fails).
    fn lift(&self, api: &Api, device: &str) {
        let f = &self.finger;
        if !f.is_down() {
            return;
        }
        if f.releasing.load(Ordering::SeqCst) > 0 {
            f.orphaned.store(true, Ordering::SeqCst);
            return;
        }
        let release = Send::Do {
            device: device.to_string(),
            action: "singlerelease",
            dx: None,
            dy: None,
        };
        if self.add(release) {
            let line = self.clone();
            let api = api.clone();
            mobile_core::rt::spawn(async move {
                let _ = line.next(api).await;
            });
        }
    }
}

#[derive(Default)]
pub struct State {
    pub pad: Pad,
    pub wheel: Wheel,
    pub look: Look,
    /// the typing box has the keyboard
    pub typing: bool,
    /// the last few keys, so typing has an answer
    pub echo: String,
    /// keys went out and the phone answered none
    pub untaken: bool,
    /// `key_acks` as the page last saw it
    pub acks_seen: Option<u64>,
    /// `on/canType` when the keyboard was last looked at
    pub keyboard_key: String,
    /// the line of calls to the phone (it outlives the page)
    pub line: Line,
    /// a failure was said in the last 5 s
    pub warned: bool,
    /// which hold this is (the lift's subscription is keyed on it)
    pub holds: u64,
}

/// Privacy: the keys typed (the echo line) never reaches a `{:?}`.
impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("look", &self.look)
            .field("typing", &self.typing)
            .field("untaken", &self.untaken)
            .field("acks_seen", &self.acks_seen)
            .field("line", &self.line)
            .field("warned", &self.warned)
            .field("holds", &self.holds)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The pad: a button went down, the pointer moved (once a frame), the
    /// button came up, the press was taken away, the wheel turned.
    Press(f32, f32, u8),
    Motion(f32, f32),
    Release,
    Lost,
    Wheel(f32, f32),
    /// The hold timer of a press.
    Hold(u64),
    /// Back, Home, Recents.
    Button(&'static str),
    Sent {
        shown: u64,
        r: Result<(), String>,
    },
    Unwarn,
    /// The typing box.
    Typing(bool),
    /// A key (its name, its modifiers, what it shows in the echo line).
    Key(Private<String>, Mods, Private<String>),
    /// Pasted or composed text.
    Text(Private<String>),
    /// The 1.5 s look for the phone's answer to a key.
    Expect {
        shown: u64,
        device: String,
        acks: u64,
    },
    /// `--shot`: the scene's steps once the phone said it takes keys.
    Scene(String),
}

fn m(msg: Msg) -> Message {
    Message::Page(PageMsg::Remote(msg))
}

/// The typing box.
pub fn keys_id() -> Id {
    Id::new("remote-keys")
}

/// What the page can do for the phone in use.
struct Can {
    on: bool,
    touch: bool,
    point: bool,
    kind: bool,
    /// the phone has not said it takes input: on Android that is one switch
    setup: bool,
    pad: bool,
    keys: bool,
}

fn can(cx: &Cx) -> Can {
    let on = cx.store.usable();
    let touch = is_touch(cx.store.device().map_or("phone", |d| d.kind.as_str()));
    let point = cx.store.can(&["remotecontrol"]);
    let kind = cx.store.can(&["remotekeyboard"]);
    let keyboard = cx.store.screen.keyboard;
    Can {
        on,
        touch,
        point,
        kind,
        setup: on && touch && (point || kind) && !keyboard,
        pad: on && point,
        keys: on && kind && keyboard,
    }
}

pub fn open(st: &mut State, cx: &mut Cx) -> Task<Message> {
    follow(st, cx)
}

/// The page's effects: the keyboard looked at when the phone in reach can
/// type, and "didn't take that" gone with each key the phone typed.
pub fn follow(st: &mut State, cx: &mut Cx) -> Task<Message> {
    let acks = cx.store.screen.key_acks;
    if st.acks_seen != Some(acks) {
        st.acks_seen = Some(acks);
        st.untaken = false;
    }
    let c = can(cx);
    let key = format!("{}/{}", c.on, c.kind);
    if key != st.keyboard_key {
        st.keyboard_key = key;
        if c.on && c.kind {
            return store::load_keyboard(cx);
        }
    }
    Task::none()
}

/// The wheel's clock (ms).
fn now_ms() -> f64 {
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// The last `ECHO` characters.
fn tail(s: &str) -> String {
    let n = s.chars().count();
    s.chars().skip(n.saturating_sub(ECHO)).collect()
}

/// Runs of white space as one space (`replace(/\s+/g, " ")`).
fn collapse(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars() {
        if c.is_whitespace() {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

/// A call into the line, sent when its turn comes; moves still waiting are
/// added up into one.
fn push(st: &mut State, cx: &mut Cx, s: Send) -> Task<Message> {
    if matches!(
        s,
        Send::Do {
            action: "singlehold",
            ..
        }
    ) {
        st.holds += 1;
    }
    if !st.line.add(s) {
        return Task::none();
    }
    let api = cx.api.clone();
    let shown = cx.shown;
    Task::perform(st.line.clone().next(api), move |r| {
        m(Msg::Sent { shown, r })
    })
}

async fn send(api: Api, s: Send) -> Result<(), String> {
    match s {
        Send::Move { device, dx, dy } => api.pointer_move(&device, dx, dy).await,
        Send::Do {
            device,
            action,
            dx,
            dy,
        } => api.pointer_do(&device, action, dx, dy).await,
        Send::Key { device, key, mods } => api.key_send(&device, &key.0, mods.into()).await,
        Send::Text { device, text } => api.text_send(&device, &text.0).await,
    }
}

/// What the pad said, into the line.
fn acts(st: &mut State, cx: &mut Cx, list: Vec<Act>) -> Task<Message> {
    let device = cx.device_id();
    let tasks: Vec<Task<Message>> = list
        .into_iter()
        .map(|a| match a {
            Act::Move { dx, dy } => Send::Move {
                device: device.clone(),
                dx,
                dy,
            },
            Act::Do(action) => Send::Do {
                device: device.clone(),
                action,
                dx: None,
                dy: None,
            },
        })
        .map(|s| push(st, cx, s))
        .collect();
    st.look = st.pad.look();
    Task::batch(tasks)
}

/// The phone answers each key it typed. One that gets no answer went
/// nowhere: no text field is open there.
fn expect_answer(cx: &Cx) -> Task<Message> {
    after(
        ANSWER,
        m(Msg::Expect {
            shown: cx.shown,
            device: cx.device_id(),
            acks: cx.store.screen.key_acks,
        }),
    )
}

pub fn update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message> {
    let c = can(cx);
    match msg {
        Msg::Press(x, y, b) => {
            if !c.pad {
                return Task::none();
            }
            let hold = st.pad.down(f64::from(x), f64::from(y), b);
            st.look = st.pad.look();
            match hold {
                Some(tok) => after(Duration::from_millis(touch::HOLD_MS), m(Msg::Hold(tok))),
                None => Task::none(),
            }
        }
        Msg::Motion(x, y) => {
            st.pad.moved(f64::from(x), f64::from(y));
            // the surface tells at most once a frame: the frame is now
            let a = st.pad.flush().into_iter().collect();
            acts(st, cx, a)
        }
        Msg::Release => {
            let a = st.pad.up(c.touch);
            acts(st, cx, a)
        }
        Msg::Lost => {
            let a = st.pad.cancel(c.touch);
            acts(st, cx, a)
        }
        Msg::Hold(tok) => {
            let a = st.pad.hold(tok);
            acts(st, cx, a)
        }
        Msg::Wheel(x, y) => {
            if !c.pad {
                return Task::none();
            }
            let device = cx.device_id();
            let turns = st.wheel.add(f64::from(x), f64::from(y), c.touch, now_ms());
            let tasks: Vec<Task<Message>> = turns
                .into_iter()
                .map(|(dx, dy)| {
                    push(
                        st,
                        cx,
                        Send::Do {
                            device: device.clone(),
                            action: "scroll",
                            dx: Some(dx),
                            dy: Some(dy),
                        },
                    )
                })
                .collect();
            Task::batch(tasks)
        }
        Msg::Button(action) => {
            if !c.pad {
                return Task::none();
            }
            let device = cx.device_id();
            push(
                st,
                cx,
                Send::Do {
                    device,
                    action,
                    dx: None,
                    dy: None,
                },
            )
        }
        Msg::Sent { shown, r } => {
            if shown != cx.shown {
                // a call of an earlier showing went (or not): that page is gone
                return Task::none();
            }
            match r {
                Err(e) if !st.warned => {
                    st.warned = true;
                    cx.fail(&e, "The phone didn’t take that.");
                    after(QUIET, m(Msg::Unwarn))
                }
                _ => Task::none(),
            }
        }
        Msg::Unwarn => {
            st.warned = false;
            Task::none()
        }
        Msg::Typing(on) => {
            st.typing = on;
            Task::none()
        }
        Msg::Key(Private(key), mods, Private(shown)) => {
            if !c.keys {
                return Task::none();
            }
            if key == "Backspace" && !mods.ctrl {
                let n = st.echo.chars().count();
                st.echo = st.echo.chars().take(n.saturating_sub(1)).collect();
            } else if !shown.is_empty() {
                st.echo = tail(&format!("{}{shown}", st.echo));
            }
            let device = cx.device_id();
            let key = Private(key);
            let t = push(st, cx, Send::Key { device, key, mods });
            Task::batch([t, expect_answer(cx)])
        }
        Msg::Text(Private(text)) => {
            if !c.keys {
                return Task::none();
            }
            let parts = paste_parts(&text, touch::TEXT_MAX);
            if parts.is_empty() {
                return Task::none();
            }
            let device = cx.device_id();
            let mut said = String::new();
            let mut tasks = Vec::new();
            for p in parts {
                let s = match p {
                    Part::Text(t) => {
                        said.push_str(&t);
                        Send::Text {
                            device: device.clone(),
                            text: Private(t),
                        }
                    }
                    Part::Enter => {
                        said.push('⏎');
                        Send::Key {
                            device: device.clone(),
                            key: Private("Enter".into()),
                            mods: Mods::default(),
                        }
                    }
                };
                tasks.push(push(st, cx, s));
            }
            st.echo = tail(&format!("{}{}", st.echo, collapse(&said)));
            tasks.push(expect_answer(cx));
            Task::batch(tasks)
        }
        Msg::Scene(name) => scene(st, cx, &name),
        Msg::Expect {
            shown,
            device,
            acks,
        } => {
            if shown == cx.shown && device == cx.store.device_id && cx.store.screen.key_acks == acks
            {
                st.untaken = true;
            }
            Task::none()
        }
    }
}

pub fn view<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let c = can(cx);
    let name = cx.store.phone_name("the phone");
    let mut blocks: Vec<Element<'a, Message>> = vec![parts::header(
        "Remote",
        format!("Use this computer’s mouse and keyboard on {name}."),
        None,
    )];
    let mut first = true;
    if c.setup {
        first = false;
        blocks.push(alert(
            Tone::Accent,
            "accessibility",
            format!("Allow it on {name} first"),
            vec![
                marked(
                    "Android lets an app move a pointer and type only as an accessibility service. On the phone, open KDE Connect, tap **Mouse receiver** under “Some plugins need permissions”, and turn KDE Connect on in Accessibility. Until then the phone ignores what this page sends. The page notices by itself when you are done.",
                    Type::Body,
                    TextClass::Primary,
                )
                .into(),
                marked(
                    "Is the switch greyed out? The app came from outside the Play Store: open its App info, then ⋮ and “Allow restricted settings”. Typing this way needs KDE Connect 1.36 or newer on the phone.",
                    Type::Caption,
                    TextClass::Primary,
                )
                .into(),
            ],
        ));
    }
    if c.point || !c.on {
        let mut g = group("Pointer")
            .first(std::mem::replace(&mut first, false))
            .block(the_pad(st, &c, name));
        if c.touch {
            let s = ewe::theme::tokens().size;
            let key = |words: &'static str, glyph: &'static str, action: &'static str| {
                container(
                    button(words)
                        .icon(glyph)
                        .block()
                        .on_press_maybe(c.pad.then(|| m(Msg::Button(action)))),
                )
                .width(Length::Fill)
                .into()
            };
            g = g
                .block(
                    Row::with_children(vec![
                        key("Back", "arrow-left", "backclick"),
                        key("Home", "home", "middleclick"),
                        key("Recents", "square", "forwardclick"),
                    ])
                    .spacing(s.space_s),
                )
                .block(parts::note(
                    "The pointer shows on the phone while it moves, and hides again a few seconds later.",
                ));
        }
        blocks.push(g.view());
    }
    if c.kind || !c.on {
        let note: Element<'a, Message> = if st.untaken && c.keys {
            let s = ewe::theme::tokens().size;
            container(
                parts::styled(
                    Type::Caption,
                    format!(
                        "{name} didn’t take that. Tap a text field on the phone first: keys go to the field that is open there."
                    ),
                )
                .class(TextClass::Tone(Tone::Warning)),
            )
            .padding(Padding::from([0.0, s.space_s]))
            .width(Length::Fill)
            .into()
        } else {
            parts::note(
                "What you type goes to the field that is open on the phone, not into this window. Paste works too, and Ctrl+Tab moves to the phone’s next field.",
            )
        };
        blocks.push(
            group("Keyboard")
                .first(first)
                .block(the_keys(st, &c, name))
                .block(note)
                .view(),
        );
    }
    parts::page(false, blocks)
}

/// `.pad`: the glyph, what a press does now, the hint.
fn the_pad<'a>(st: &'a State, c: &Can, name: &str) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let look = st.look;
    let on = c.pad;
    let title = if look.dragging {
        if c.touch {
            "Finger down. Drag to swipe"
        } else {
            "Button held. Drag"
        }
    } else if look.held {
        "Moving the pointer…"
    } else {
        "Hold and drag to move the pointer"
    };
    let hint = if c.touch {
        "Click to tap · hold still, then drag, to swipe or long-press · scroll to turn the page · right-click to go back"
    } else {
        "Click · right-click · hold still, then drag, to drag · scroll"
    };
    let glyph = icon("mouse-pointer-2").size(IconSize::Xl).class(if !on {
        TextClass::Disabled
    } else if look.held {
        TextClass::Accent
    } else {
        TextClass::Muted
    });
    let body = column![
        container(glyph).padding(Padding {
            bottom: s.space_xs,
            ..Padding::ZERO
        }),
        text(title)
            .size(s.font_md)
            .line_height(Pixels(s.line_md))
            .font(ewe::font::sans(Weight::Medium))
            .class(if on {
                TextClass::Primary
            } else {
                TextClass::Disabled
            }),
        text(hint)
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .center()
            .class(TextClass::Muted),
    ]
    .spacing(s.space_xs)
    .align_x(Alignment::Center);
    let held = look.held;
    let dragging = look.dragging;
    let bw = if dragging {
        t.shape.border_2
    } else {
        t.shape.border_1
    };
    let surface = container(body)
        .padding(s.space_md + bw)
        .width(Length::Fill)
        .height(6.0 * s.control_2xl)
        .center_x(Length::Fill)
        .center_y(6.0 * s.control_2xl)
        .class(Container::custom(move |th: &ewe::Theme| {
            let c = th.colors();
            let edge = if !on {
                c.border_subtle
            } else if dragging {
                c.accent
            } else if held {
                c.focus_ring
            } else {
                c.border_strong
            };
            container::Style {
                background: Some(ewe::theme::bg(if held && on {
                    c.accent_subtle
                } else {
                    c.surface_sunken
                })),
                border: ewe::theme::outline(edge, bw, th.tokens().shape.rounded),
                text_color: Some(ewe::theme::color(c.text_secondary)),
                ..container::Style::default()
            }
        }));
    let _ = name;
    pad::pad_area(
        surface,
        on,
        held,
        pad::Calls {
            press: |x, y, b| m(Msg::Press(x, y, b)),
            motion: |x, y| m(Msg::Motion(x, y)),
            release: m(Msg::Release),
            lost: m(Msg::Lost),
            wheel: |x, y| m(Msg::Wheel(x, y)),
        },
    )
    .into()
}

/// `.keys`: the keyboard glyph and the echo (or what to do).
fn the_keys<'a>(st: &'a State, c: &Can, name: &str) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let on = c.keys;
    let typing = st.typing && on;
    let words: Element<'a, Message> = if typing {
        let echo = if st.echo.is_empty() {
            "Typing on the phone…".to_string()
        } else {
            st.echo.clone()
        };
        text(echo)
            .size(s.font_md)
            .line_height(Pixels(s.line_md))
            .font(ewe::font::mono(Weight::Normal))
            .wrapping(text::Wrapping::None)
            .class(TextClass::Primary)
            .into()
    } else {
        let hint = if on {
            "Click here, then type".to_string()
        } else if c.on {
            format!("Waiting for {name}")
        } else {
            "The phone isn’t in reach".to_string()
        };
        text(hint)
            .size(s.font_md)
            .line_height(Pixels(s.line_md))
            .class(if on {
                TextClass::Secondary
            } else {
                TextClass::Disabled
            })
            .into()
    };
    let ink = if on {
        TextClass::Secondary
    } else {
        TextClass::Disabled
    };
    let line = row![icon("keyboard").class(ink), container(words).clip(true)]
        .spacing(s.space_s)
        .align_y(Alignment::Center);
    let bw = t.shape.border_1;
    let boxed = container(line)
        .padding(Padding::from([0.0, s.space_md + bw]))
        .width(Length::Fill)
        .height(s.control_2xl)
        .center_y(s.control_2xl)
        .class(Container::custom(move |th: &ewe::Theme| {
            let c = th.colors();
            let edge = if !on {
                c.border_subtle
            } else if typing {
                c.focus_ring
            } else {
                c.border_strong
            };
            container::Style {
                background: Some(ewe::theme::bg(c.surface_sunken)),
                border: ewe::theme::outline(edge, bw, th.tokens().shape.primary),
                ..container::Style::default()
            }
        }));
    keys::keys_box(
        boxed,
        on,
        keys_id(),
        keys::Calls {
            typing: |on| m(Msg::Typing(on)),
            key: |k, mods, shown| m(Msg::Key(Private(k), mods, Private(shown))),
            text: |t| m(Msg::Text(Private(t))),
        },
    )
    .into()
}

pub fn layers<'a>(_st: &'a State, _cx: &'a Cx) -> Layers<'a> {
    Layers::default()
}

/// A finger down on the phone: when this ends with it still down — the page
/// went — the finger is lifted (`$effect(() => () => pad.cancel())`).
#[derive(Clone)]
pub struct Lift {
    pub api: Api,
    pub device: String,
    pub line: Line,
    pub hold: u64,
}

impl Hash for Lift {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.device.hash(state);
        self.hold.hash(state);
    }
}

/// Lifts the finger when it is dropped, if it is still down: a release
/// through the line (after what is waiting in it), unless one is in the
/// line already.
pub struct LiftGuard(pub Lift);

impl Drop for LiftGuard {
    fn drop(&mut self) {
        self.0.line.lift(&self.0.api, &self.0.device);
    }
}

fn lift(l: &Lift) -> impl ewe::iced::futures::Stream<Item = Message> + use<> {
    let guard = LiftGuard(l.clone());
    ewe::iced::futures::stream::once(async move {
        let _guard = guard;
        std::future::pending::<()>().await;
        Message::Nothing
    })
}

pub fn subscription(st: &State, cx: &Cx) -> Subscription<Message> {
    if !st.line.finger.is_down() {
        return Subscription::none();
    }
    Subscription::run_with(
        Lift {
            api: cx.api.clone(),
            device: cx.device_id(),
            line: st.line.clone(),
            hold: st.holds,
        },
        lift,
    )
}

/// `--shot=<scene>`: what mock-shots.sh clicked and typed (the headless cage
/// has no keyboard: the box is given the keyboard by hand, as the reference
/// dispatched its focus event).
pub fn scene(st: &mut State, cx: &mut Cx, scene: &str) -> Task<Message> {
    let typed = |st: &mut State, cx: &mut Cx, keys: &[&str]| {
        let mut t = vec![ewe::focus::to(keys_id()), update(st, cx, Msg::Typing(true))];
        for k in keys {
            let e = KeyIn {
                key: (*k).into(),
                shift: *k == "H",
                ..KeyIn::default()
            };
            if let touch::KeyOut::Send { key, mods, shown } = touch::key_for(&e) {
                t.push(update(st, cx, Msg::Key(Private(key), mods, Private(shown))));
            }
        }
        Task::batch(t)
    };
    let typing = matches!(scene, "remote-typing" | "remote-untaken");
    if typing && !can(cx).keys {
        return after(
            crate::pages::screen::SCENE_RETRY,
            m(Msg::Scene(scene.into())),
        );
    }
    match scene {
        "remote-typing" => typed(st, cx, &["H", "e", "l", "l", "o"]),
        "remote-untaken" => typed(st, cx, &["H", "i"]),
        _ => Task::none(),
    }
}

/// The slice's answers live with the Screen page (`screen::mock`).
pub fn demo(_d: &Demo, _cmd: &str, _args: &Value) -> Option<Result<Value, String>> {
    None
}

pub fn demo_scene(_d: &mut Demo, _scene: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_echo_keeps_the_last_keys() {
        assert_eq!(tail("abc"), "abc");
        assert_eq!(collapse(" a \n\t b "), " a b ");
        let long = "x".repeat(40) + "ქართ";
        assert_eq!(tail(&long).chars().count(), ECHO);
        assert!(tail(&long).ends_with("ქართ"));
    }

    /// Waits (on the real clock) until `rec` has `n` calls.
    fn calls(rec: &mobile_core::api::Recorder, n: usize) -> Vec<String> {
        for _ in 0..200 {
            if rec.names().len() >= n {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        rec.names()
    }

    fn hold() -> Send {
        Send::Do {
            device: "mock_pixel".into(),
            action: "singlehold",
            dx: None,
            dy: None,
        }
    }

    #[test]
    fn a_finger_left_down_is_lifted_when_the_lift_goes() {
        let rec = mobile_core::api::Recorder::new();
        let api = Api::fake(rec.clone());
        let line = Line::default();
        assert!(line.add(hold()));
        assert!(line.finger.is_down());
        drop(LiftGuard(Lift {
            api: api.clone(),
            device: "mock_pixel".into(),
            line: line.clone(),
            hold: 1,
        }));
        // the lift goes through the line, on mobile-core's runtime: after
        // the hold still waiting in it
        mobile_core::rt::spawn(line.clone().next(api.clone()));
        let names = calls(&rec, 2);
        assert_eq!(names, ["pointer_do", "pointer_do"]);
        let actions: Vec<_> = rec.calls().iter().map(|c| c.1["action"].clone()).collect();
        assert_eq!(actions, ["singlehold", "singlerelease"]);
        for _ in 0..200 {
            if !line.finger.is_down() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!line.finger.is_down());
        // lifted already: nothing more
        drop(LiftGuard(Lift {
            api,
            device: "mock_pixel".into(),
            line,
            hold: 2,
        }));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(rec.names().len(), 2);
    }

    #[test]
    fn a_release_in_the_line_is_not_sent_twice() {
        let rec = mobile_core::api::Recorder::new();
        let api = Api::fake(rec.clone());
        let line = Line::default();
        line.add(hold());
        line.add(Send::Do {
            device: "mock_pixel".into(),
            action: "singlerelease",
            dx: None,
            dy: None,
        });
        // the page goes before the release went: it still goes, once
        drop(LiftGuard(Lift {
            api: api.clone(),
            device: "mock_pixel".into(),
            line: line.clone(),
            hold: 1,
        }));
        assert_eq!(line.waiting().len(), 2);
        mobile_core::rt::spawn(line.clone().next(api.clone()));
        mobile_core::rt::spawn(line.clone().next(api));
        assert_eq!(calls(&rec, 2).len(), 2);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(rec.names().len(), 2);
        assert!(!line.finger.is_down());
    }
}
