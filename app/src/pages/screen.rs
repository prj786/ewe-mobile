//! Screen (`src/lib/screens/Screen.svelte`): the phone's screen in a window
//! on this computer (scrcpy over adb). It says what this costs before it
//! asks for anything — developer options on the phone, a paired computer
//! that can do anything on it, and the banking apps that refuse while
//! developer options is on — then walks through the four steps once, and
//! from then on is one button: Mirror. The window is scrcpy's own (class
//! `ewe-mobile-screen`, the phone's name as its title); Hyprland floats it
//! at the phone's shape. The phone's apps open inside it (C3′). Once the
//! link is up, the phone's clipboard is allowed to reach this computer
//! (C9) — said in the link's last row.
//!
//! While the page is shown the link is looked at every 3 s until it is up,
//! every 10 s after, and the windows of ours every 2 s, so Stop and
//! "closed" are honest. Opening the page only looks: pairing, connecting,
//! mirroring and the clipboard's "Try again" are the person's.

pub mod mock;

use std::time::Duration;

use ewe::iced::widget::row;
use ewe::prelude::*;
use ewe::theme::Text as TextClass;
use ewe::widget::{Segment, badge, button, icon_button, segmented, spinner, switch, text_field};
use serde_json::Value;

use crate::app::Message;
use crate::cx::Cx;
use crate::demo::Demo;
use crate::pages::{Layers, PageMsg};
use crate::parts::rich::marked;
use crate::parts::{self, group, row_of};
use crate::parts::{Paint, act, alert, bullets, with_spinner};
use crate::store::screen::{self as store, SCREEN_CLASS, ScreenOpts};
use crate::store::{Private, StoreMsg, screen as screen_store};

/// The link looked at again: every 3 s until it is up, every 10 s after.
const POLL_SETUP: Duration = Duration::from_secs(3); // ewe-lint: allow — Screen.svelte's 3 s
const POLL_READY: Duration = Duration::from_secs(10); // ewe-lint: allow — Screen.svelte's 10 s
/// The windows of ours, every 2 s.
const POLL_WINDOWS: Duration = Duration::from_secs(2); // ewe-lint: allow — Screen.svelte's 2 s
/// `--shot`: a scene's steps wait this long for the page to be read.
pub const SCENE_RETRY: Duration = Duration::from_millis(200); // ewe-lint: allow — the shots' pause
/// The pairing code: six digits.
const CODE_LEN: usize = 6;

#[derive(Default)]
pub struct State {
    pub code: String,
    pub pairing: bool,
    pub connecting: bool,
    pub starting: bool,
    pub looking: bool,
    /// the phone the page last looked at the link for
    pub looked_for: String,
    /// `connected` as the clipboard's effect last saw it
    pub was_connected: bool,
}

/// Privacy: the pairing code typed never reaches a `{:?}`.
impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("pairing", &self.pairing)
            .field("connecting", &self.connecting)
            .field("starting", &self.starting)
            .field("looking", &self.looking)
            .field("was_connected", &self.was_connected)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// `look()`: the link and the windows (the refresh button, on the way in).
    Look,
    Looked(u64),
    /// The page's timers.
    PollAdb,
    PollWindows,
    /// The pairing code typed, and Pair.
    Code(Private<String>),
    Pair,
    Paired {
        shown: u64,
        r: Result<String, String>,
    },
    PairDone {
        shown: u64,
        ok: bool,
    },
    Connect,
    Connected {
        shown: u64,
        r: Result<(), String>,
    },
    ConnectDone(u64),
    /// Mirror screen, and its end.
    Mirror,
    Mirrored(u64),
    Stop,
    /// "Install with Komble".
    Offer,
    /// The clipboard row's "Try again".
    AllowAgain,
    /// The options.
    ScreenOff(bool),
    Audio(bool),
    Quick(bool),
    StayAwake(bool),
    Quality(&'static str),
    /// `--shot`: the scene's steps once the page has read the link.
    Scene(String),
}

fn m(msg: Msg) -> Message {
    Message::Page(PageMsg::Screen(msg))
}

fn st_msg(msg: screen_store::Msg) -> Message {
    Message::Store(StoreMsg::Screen(msg))
}

/// What the link's look says, as the page reads it.
#[derive(Debug, Clone, Default)]
pub struct Link {
    /// the tools are known (`adb.tools`)
    pub known: bool,
    pub adb: bool,
    pub scrcpy: bool,
    pub paired: bool,
    pub connected: bool,
    pub model: String,
    pub error: String,
    /// the phone's pairing dialog (`host`, `port`)
    pub pairing: Option<(String, u16)>,
    /// the phone's Wireless debugging, ready to connect
    pub connect: Option<(String, u16)>,
}

impl Link {
    pub fn of(adb: Option<&Value>) -> Link {
        let Some(a) = adb else {
            return Link::default();
        };
        let svc = |kind: &str| {
            a["services"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|s| s["kind"] == kind)
                .map(|s| {
                    (
                        s["host"].as_str().unwrap_or("").to_string(),
                        s["port"].as_u64().unwrap_or(0) as u16,
                    )
                })
        };
        let tools = &a["tools"];
        Link {
            known: tools.is_object(),
            adb: tools["adb"].as_bool().unwrap_or(false),
            scrcpy: tools["scrcpy"].as_bool().unwrap_or(false),
            paired: a["paired"].as_bool().unwrap_or(false),
            connected: a["connected"].as_bool().unwrap_or(false),
            model: a["model"].as_str().unwrap_or("").to_string(),
            error: a["error"].as_str().unwrap_or("").to_string(),
            pairing: svc("pairing"),
            connect: svc("connect"),
        }
    }

    pub fn have_tools(&self) -> bool {
        self.known && self.adb && self.scrcpy
    }

    /// Wireless debugging is on and found.
    pub fn seen(&self) -> bool {
        self.pairing.is_some() || self.connect.is_some()
    }

    pub fn ready(&self) -> bool {
        self.have_tools() && self.connected
    }

    /// Which step is "now": the first one not done.
    pub fn step(&self) -> u8 {
        if !self.have_tools() {
            1
        } else if !self.seen() && !self.connected {
            2
        } else if !self.paired {
            3
        } else if !self.connected {
            4
        } else {
            5
        }
    }
}

/// `look()`: the link and the windows; `looking` until both answered.
fn look(st: &mut State, cx: &mut Cx) -> Task<Message> {
    if st.looking {
        return Task::none();
    }
    st.looking = true;
    st.looked_for = cx.device_id();
    let shown = cx.shown;
    Task::batch([store::load_adb(cx), store::load_windows(cx)])
        .chain(Task::done(m(Msg::Looked(shown))))
}

pub fn open(st: &mut State, cx: &mut Cx) -> Task<Message> {
    let t = look(st, cx);
    Task::batch([store::load_opts(cx), t])
}

/// The page's effects: the link looked at for the phone in use (one chosen
/// while the page is open, or the first once the boot found it), and the
/// phone's clipboard looked at — and allowed when missing — each time the
/// link comes up (C9; a look only — `clipboard_state` grants nothing: the
/// row's Allow does, lead decision 2026-12-13).
pub fn follow(st: &mut State, cx: &mut Cx) -> Task<Message> {
    let mut t = Vec::new();
    let device = cx.device_id();
    if !device.is_empty() && device != st.looked_for && !st.looking {
        t.push(look(st, cx));
    }
    let connected = Link::of(cx.store.screen.adb.as_ref()).connected;
    if connected != st.was_connected {
        st.was_connected = connected;
        if connected {
            t.push(store::load_clip(cx, false));
        }
    }
    Task::batch(t)
}

pub fn update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message> {
    let here = |shown: u64, cx: &Cx| shown == cx.shown;
    match msg {
        Msg::Look => look(st, cx),
        Msg::Looked(shown) => {
            if here(shown, cx) {
                st.looking = false;
            }
            Task::none()
        }
        Msg::PollAdb => store::poll_adb(cx),
        Msg::PollWindows => store::load_windows(cx),
        Msg::Code(Private(v)) => {
            // maxlength="6"
            st.code = v.chars().take(CODE_LEN).collect();
            Task::none()
        }
        Msg::Pair => {
            let link = Link::of(cx.store.screen.adb.as_ref());
            let code = st.code.trim().to_string();
            let Some((host, port)) = link.pairing else {
                return Task::none();
            };
            if st.pairing || !code_ok(&code) {
                return Task::none();
            }
            st.pairing = true;
            let api = cx.api.clone();
            let shown = cx.shown;
            Task::perform(
                async move { api.adb_pair(&host, port, &code).await },
                move |r| m(Msg::Paired { shown, r }),
            )
        }
        Msg::Paired { shown, r } => {
            let ok = r.is_ok();
            store::on_paired(cx, &r).chain(Task::done(m(Msg::PairDone { shown, ok })))
        }
        Msg::PairDone { shown, ok } => {
            if here(shown, cx) {
                st.pairing = false;
                if ok {
                    st.code.clear();
                }
            }
            Task::none()
        }
        Msg::Connect => {
            let link = Link::of(cx.store.screen.adb.as_ref());
            let Some((host, port)) = link.connect else {
                return Task::none();
            };
            if st.connecting {
                return Task::none();
            }
            st.connecting = true;
            let api = cx.api.clone();
            let shown = cx.shown;
            Task::perform(
                async move { api.adb_connect(&host, port).await },
                move |r| m(Msg::Connected { shown, r }),
            )
        }
        Msg::Connected { shown, r } => {
            store::on_connected(cx, &r).chain(Task::done(m(Msg::ConnectDone(shown))))
        }
        Msg::ConnectDone(shown) => {
            if here(shown, cx) {
                st.connecting = false;
            }
            Task::none()
        }
        Msg::Mirror => {
            if st.starting {
                return Task::none();
            }
            st.starting = true;
            store::start_screen(cx).chain(Task::done(m(Msg::Mirrored(cx.shown))))
        }
        Msg::Mirrored(shown) => {
            if here(shown, cx) {
                st.starting = false;
            }
            Task::none()
        }
        Msg::Stop => Task::done(st_msg(screen_store::Msg::StopWindow(SCREEN_CLASS.into()))),
        Msg::Offer => Task::done(st_msg(screen_store::Msg::OfferTools)),
        Msg::AllowAgain => store::load_clip(cx, true),
        Msg::ScreenOff(v) => set(cx, |o| o.screen_off = v),
        Msg::Audio(v) => set(cx, |o| o.audio = v),
        Msg::Quick(v) => set(cx, |o| o.quick = v),
        Msg::StayAwake(v) => set(cx, |o| o.stay_awake = v),
        Msg::Quality(q) => set(cx, |o| o.quality = q.into()),
        Msg::Scene(name) => scene(st, cx, &name),
    }
}

/// An option changed: kept, and saved (picking what shows changes nothing).
fn set(cx: &mut Cx, f: impl FnOnce(&mut ScreenOpts)) -> Task<Message> {
    let mut o = cx.store.screen.opts();
    f(&mut o);
    store::set_opts(cx, o)
}

/// `/^\d{6}$/`
fn code_ok(code: &str) -> bool {
    code.len() == CODE_LEN && code.bytes().all(|b| b.is_ascii_digit())
}

/// The pairing code field (`.codefield .ewe-input`).
pub fn code_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("screen-code")
}

pub fn view<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let d = cx.store.device();
    let name = d.map_or("the phone", |d| d.name.as_str());
    let refresh =
        icon_button("refresh-cw", "Look again").on_press_maybe((!st.looking).then(|| m(Msg::Look)));
    let mut blocks: Vec<Element<'a, Message>> = vec![parts::header(
        "Screen",
        format!("{name}’s screen in a window on this computer."),
        Some(refresh.into()),
    )];

    if !d.is_some_and(|d| d.paired) {
        blocks.push(parts::empty(
            "screen-share",
            "Link a phone first",
            "The screen is mirrored from a phone that is paired under Devices.",
            None,
            false,
        ));
        return parts::page(false, blocks);
    }

    let link = Link::of(cx.store.screen.adb.as_ref());
    let ready = link.ready();
    if ready {
        blocks.push(mirror(cx, st, name));
    } else {
        blocks.push(alert(
            Tone::Info,
            "shield-alert",
            "What this takes, honestly",
            vec![bullets(&[
                "**Developer options** and **Wireless debugging** on the phone.",
                "A computer paired this way **can do anything** on the phone that you can. Pair only your own.",
                "Some banking apps refuse to run while Developer options is on. Switch Developer options off when you need them.",
            ])],
        ));
    }
    blocks.push(the_link(st, cx, &link, name, ready));
    let _ = s;
    parts::page(false, blocks)
}

/// "Mirror": the phone, Mirror screen (or Mirroring + Stop), the options.
fn mirror<'a>(cx: &'a Cx, st: &'a State, name: &'a str) -> Element<'a, Message> {
    let mirroring = cx.store.screen.mirroring();
    let o = cx.store.screen.opts();
    let mut first = row_of(name).tile("screen-share").desc(if mirroring {
        "Mirroring in its own window. Your mouse and keyboard work in it, and the apps you open from Apps show up in it. Close it or stop it here."
    } else {
        "Opens in its own window, at the phone’s shape. Apps you open from Apps show up in it too."
    });
    if mirroring {
        first = first
            .trail(badge("Mirroring").tone(Tone::Success))
            .trail(button("Stop").icon("circle-stop").on_press(m(Msg::Stop)));
    } else {
        first = first.trail(act(
            "Mirror screen",
            Paint::Primary,
            ControlSize::Md,
            st.starting,
            Some(m(Msg::Mirror)),
        ));
    }
    let toggle =
        |title: &'a str, glyph: &'static str, desc: &'a str, on: bool, f: fn(bool) -> Msg| {
            row_of(title)
                .plain()
                .icon(glyph)
                .desc(desc)
                .trail(switch(on).on_toggle(move |v| m(f(v))))
                .view()
        };
    let quick_desc = if o.quick {
        "Less delay, for games and typing. On a busy Wi-Fi the sound may stutter."
    } else {
        "Off: the sound is held back a moment so it plays smoothly over Wi-Fi, and the picture waits for it. Switch on for games."
    };
    let quick = row_of("Quick response")
        .plain()
        .icon("rocket")
        .desc(quick_desc)
        .dim(!o.audio)
        .trail(switch(o.quick).on_toggle_maybe(o.audio.then_some(|v| m(Msg::Quick(v)))))
        .view();
    let quality: &'static str = match o.quality.as_str() {
        "low" => "low",
        "high" => "high",
        _ => "balanced",
    };
    let seg = segmented(
        [
            Segment::new("low", "Low"),
            Segment::new("balanced", "Balanced"),
            Segment::new("high", "High"),
        ],
        quality,
    )
    .size(ControlSize::Sm)
    .on_change(|q| m(Msg::Quality(q)));
    let rows = vec![
        first.view(),
        toggle(
            "Phone screen off while mirroring",
            "moon",
            "The phone goes dark and saves its battery; the window stays live.",
            o.screen_off,
            Msg::ScreenOff,
        ),
        toggle(
            "Sound on this computer",
            "volume-2",
            "What the phone plays comes out here, not on the phone.",
            o.audio,
            Msg::Audio,
        ),
        quick,
        toggle(
            "Stay awake",
            "power",
            "The phone doesn’t lock while the window is open (when it is plugged in).",
            o.stay_awake,
            Msg::StayAwake,
        ),
        row_of("Quality")
            .plain()
            .icon("gauge")
            .desc("Lower is smoother on a slow Wi-Fi; higher is sharper.")
            .trail(seg)
            .view(),
    ];
    group("Mirror")
        .first(true)
        .rows(rows)
        .block(parts::note(
            "Apps that mark their screens secure (banking, video with DRM) come out black — that is Android’s doing.",
        ))
        .view()
}

/// One of the four steps (`stepRow`).
fn step<'a>(
    n: u8,
    title: &'a str,
    done: bool,
    now: bool,
    desc: Element<'a, Message>,
    trail: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut r = row_of(title).lead(step_num(n, done, now)).desc_el(desc);
    if let Some(t) = trail {
        r = r.trail(t);
    }
    r.view()
}

/// The link's desc lines: `.ewe-row__desc` (11/14 `text-muted`).
fn desc<'a>(words: &str) -> Element<'a, Message> {
    marked(words, Type::Caption, TextClass::Muted).into()
}

/// "Set up once" / "The link": the four steps and the clipboard's row.
fn the_link<'a>(
    st: &'a State,
    cx: &'a Cx,
    link: &Link,
    name: &'a str,
    ready: bool,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let step_now = link.step();
    let have = link.have_tools();
    let mut rows = Vec::new();

    let tools_desc = if have {
        "adb and scrcpy are installed.".to_string()
    } else if link.known {
        let missing = if link.adb {
            "scrcpy"
        } else if link.scrcpy {
            "android-tools"
        } else {
            "android-tools and scrcpy"
        };
        format!("{missing} missing. Both come from Komble; nothing else is needed.")
    } else {
        "Looking…".to_string()
    };
    let tools_trail = (link.known && !have).then(|| {
        button("Install with Komble")
            .size(ControlSize::Sm)
            .on_press(m(Msg::Offer))
            .into()
    });
    rows.push(step(
        1,
        "The tools on this computer",
        have,
        step_now == 1,
        desc(&tools_desc),
        tools_trail,
    ));

    let wd = if link.connected {
        "On, and this computer is connected.".to_string()
    } else if link.seen() {
        format!("On — {name} is on this Wi-Fi.")
    } else {
        "On the phone: Settings → System → Developer options → **Wireless debugging**, on the same Wi-Fi as this computer. (Developer options appears after tapping the build number seven times under About phone.)".to_string()
    };
    rows.push(step(
        2,
        "Wireless debugging on the phone",
        link.seen() || link.connected,
        step_now == 2,
        desc(&wd),
        None,
    ));

    let pair_desc: Element<'a, Message> = if link.paired {
        desc("Paired. The phone remembers this computer until you forget it there.")
    } else if link.pairing.is_some() {
        desc("The phone is showing a six-digit code. Type it here — nothing else is asked.")
    } else {
        let words = marked(
            "Under Wireless debugging, tap **Pair device with pairing code**. The code it shows is typed here.",
            Type::Caption,
            TextClass::Muted,
        );
        if step_now == 3 {
            with_spinner(words.width(Length::Shrink).into())
        } else {
            words.into()
        }
    };
    let pair_trail = (!link.paired && link.pairing.is_some()).then(|| {
        let ok = code_ok(st.code.trim());
        let field = text_field("000000", st.code.clone())
            .id(code_id())
            .icon("key-round")
            .mono(true)
            .on_input(|v| m(Msg::Code(Private(v))))
            .on_submit(m(Msg::Pair))
            .width(6.0 * s.control_md);
        row![
            field,
            act(
                "Pair",
                Paint::Primary,
                ControlSize::Sm,
                st.pairing,
                (ok && !st.pairing).then(|| m(Msg::Pair)),
            )
        ]
        .spacing(s.space_s)
        .align_y(Alignment::Center)
        .into()
    });
    rows.push(step(
        3,
        "Pair this computer",
        link.paired,
        step_now == 3,
        pair_desc,
        pair_trail,
    ));

    let conn = if link.connected {
        format!(
            "Connected{}. It reconnects by itself whenever the phone is on this Wi-Fi with Wireless debugging on.",
            if link.model.is_empty() {
                String::new()
            } else {
                format!(" · {}", link.model)
            }
        )
    } else if link.connect.is_some() {
        format!("{name} is in reach; connecting usually happens by itself.")
    } else {
        "Not connected. Switch Wireless debugging on, on this Wi-Fi.".to_string()
    };
    let conn_trail = (!link.connected && link.connect.is_some() && link.paired).then(|| {
        act(
            "Connect",
            Paint::Secondary,
            ControlSize::Sm,
            st.connecting,
            Some(m(Msg::Connect)),
        )
    });
    rows.push(step(
        4,
        "Connected",
        link.connected,
        step_now == 4,
        desc(&conn),
        conn_trail,
    ));

    let clip = &cx.store.screen.clip;
    let there = &clip.phone_to_pc;
    if link.connected || there.state == "granted" {
        let words = if clip.busy {
            "Allowing it over this link…".to_string()
        } else if there.state == "granted" {
            "Allowed over this link: copy on the phone, paste here. The phone may ask once, “Allow access to all device logs?” — tap Allow.".to_string()
        } else if there.state == "no-app" {
            "Needs ewe Mobile for Android on the phone.".to_string()
        } else if there.state == "missing" && there.error.is_empty() {
            // looked at, not allowed yet: a look grants nothing
            "Not allowed yet.".to_string()
        } else if there.state == "missing" || there.state == "error" {
            if there.error.is_empty() {
                "The phone didn’t take it.".to_string()
            } else {
                there.error.clone()
            }
        } else {
            "Not allowed yet.".to_string()
        };
        let mut r = row_of("The phone’s clipboard here")
            .icon("clipboard-copy")
            .desc(words);
        if clip.busy {
            r = r.trail(
                spinner()
                    .size(IconSize::Sm)
                    .tone(ewe::widget::SpinnerTone::Neutral),
            );
        } else if there.state == "granted" {
            r = r.trail(badge("Allowed").tone(Tone::Success));
        } else if link.connected && there.state != "no-app" {
            let words = if there.state == "error" || !there.error.is_empty() {
                "Try again"
            } else {
                "Allow"
            };
            r = r.trail(
                button(words)
                    .size(ControlSize::Sm)
                    .on_press(m(Msg::AllowAgain)),
            );
        }
        rows.push(r.view());
    }

    let mut g = group(if ready { "The link" } else { "Set up once" }).rows(rows);
    if !link.error.is_empty() {
        g = g.block(alert(
            Tone::Warning,
            "alert-triangle",
            "adb didn’t answer",
            vec![marked(&link.error, Type::Body, TextClass::Primary).into()],
        ));
    }
    g.block(parts::note(
        "Pairing keys stay with adb (`~/.android`), never in ewe’s settings. ewe Mobile only asks for the six digits.",
    ))
    .view()
}

pub fn layers<'a>(_st: &'a State, _cx: &'a Cx) -> Layers<'a> {
    Layers::default()
}

/// While shown: the link every 3 s (10 s once it is up), the windows every 2 s.
pub fn subscription(_st: &State, cx: &Cx) -> Subscription<Message> {
    let ready = Link::of(cx.store.screen.adb.as_ref()).ready();
    let adb = if ready {
        ewe::iced::time::every(POLL_READY).map(|_| m(Msg::PollAdb))
    } else {
        ewe::iced::time::every(POLL_SETUP).map(|_| m(Msg::PollAdb))
    };
    Subscription::batch([
        adb,
        ewe::iced::time::every(POLL_WINDOWS).map(|_| m(Msg::PollWindows)),
    ])
}

/// `--shot=<scene>`: what mock-shots.sh clicked and typed.
pub fn scene(st: &mut State, cx: &mut Cx, scene: &str) -> Task<Message> {
    // the harness clicked once the page showed the link (a busy box may
    // take longer than its 600 ms to boot)
    const STEPS: [&str; 7] = [
        "screen-end",
        "screen-clip-allowing",
        "screen-starting",
        "screen-started",
        "screen-options",
        "screen-pairing-code",
        "screen-pair-wrong",
    ];
    if !STEPS.contains(&scene) {
        return Task::none();
    }
    if cx.device_id().is_empty() || cx.store.screen.adb.is_none() {
        return crate::cx::after(SCENE_RETRY, m(Msg::Scene(scene.into())));
    }
    match scene {
        "screen-end" | "screen-clip-allowing" => crate::demo::scroll_end(),
        "screen-starting" | "screen-started" => update(st, cx, Msg::Mirror),
        "screen-options" => Task::batch([
            update(st, cx, Msg::ScreenOff(true)),
            update(st, cx, Msg::Audio(false)),
            update(st, cx, Msg::Quality("high")),
        ]),
        "screen-pairing-code" => update(st, cx, Msg::Code(Private("123456".into()))),
        "screen-pair-wrong" => {
            let t = update(st, cx, Msg::Code(Private("111111".into())));
            Task::batch([t, update(st, cx, Msg::Pair)])
        }
        _ => Task::none(),
    }
}

/// devmock.js' answers for the debugging link, the mirror, the apps and the
/// keys (the three pages of this slice share them: [`demo`]).
pub fn demo(d: &Demo, cmd: &str, args: &Value) -> Option<Result<Value, String>> {
    mock::answer(d, cmd, args)
}

pub fn demo_scene(d: &mut Demo, scene: &str) {
    mock::scene(d, scene);
}

/// `.step__num`: a `control-sm` square (the page's `--full` radius names no
/// token, so it has none), the number — or a check once done; done in
/// `success`, now in `accent`, else `surface-sunken`.
fn step_num<'a>(n: u8, done: bool, now: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let inner: Element<'a, Message> = if done {
        icon("check").class(TextClass::Tone(Tone::Success)).into()
    } else {
        ewe::iced::widget::text(n.to_string())
            .size(s.font_xs)
            .line_height(ewe::iced::Pixels(s.line_xs))
            .font(ewe::font::sans(ewe::iced::font::Weight::Semibold))
            .class(if now {
                TextClass::Accent
            } else {
                TextClass::Secondary
            })
            .into()
    };
    ewe::iced::widget::container(inner)
        .center(s.control_sm)
        .class(ewe::theme::Container::custom(move |th: &ewe::Theme| {
            let c = th.colors();
            let bg = if done {
                c.success_subtle
            } else if now {
                c.accent_subtle
            } else {
                c.surface_sunken
            };
            ewe::iced::widget::container::Style {
                background: Some(ewe::theme::bg(bg)),
                ..ewe::iced::widget::container::Style::default()
            }
        }))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_step_that_is_now_is_the_first_not_done() {
        let l = |v: Value| Link::of(Some(&v)).step();
        assert_eq!(l(json!({ "tools": { "adb": false, "scrcpy": true } })), 1);
        assert_eq!(l(json!({ "tools": { "adb": true, "scrcpy": true } })), 2);
        let seen = json!([{ "kind": "connect", "host": "192.168.1.5", "port": 39855 }]);
        assert_eq!(
            l(json!({ "tools": { "adb": true, "scrcpy": true }, "services": seen })),
            3
        );
        assert_eq!(
            l(
                json!({ "tools": { "adb": true, "scrcpy": true }, "services": seen, "paired": true })
            ),
            4
        );
        assert_eq!(
            l(
                json!({ "tools": { "adb": true, "scrcpy": true }, "paired": true, "connected": true })
            ),
            5
        );
        // nothing read yet: the tools are not known (step 1, "Looking…")
        assert_eq!(Link::of(None).step(), 1);
        assert!(!Link::of(None).known);
    }

    #[test]
    fn the_code_is_six_digits() {
        assert!(code_ok("123456"));
        assert!(!code_ok("12345"));
        assert!(!code_ok("12345a"));
        assert!(!code_ok("1234567"));
    }
}
