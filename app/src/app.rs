//! ewe Mobile (App.svelte): the rail and the page on screen, the boot states
//! (connecting, the session failed, KDE Connect missing or not running), the
//! welcome, a feature turned off, the call and "isn't in reach" banners, the
//! keys, the toasts, the daemon's events; `--page` (also from a second
//! launch) and the `--shot=` scenes.

use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ewe::app::{App, Args, Core, Settings as AppSettings, Window};
use ewe::iced::futures::Stream;
use ewe::iced::widget::{Column, column, container, row, space, stack, text};
use ewe::iced::{Pixels, Size, window};
use ewe::prelude::*;
use ewe::shortcuts::{Shortcut, Shortcuts};
use ewe::theme::Text as TextClass;
use ewe::widget::{app_shell, button, drag_area, icon_button, modal, spinner, with_sheet};
use mobile_core::api::{Api, Backend};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::cx::{Cx, Tier};
use crate::launch::Launch;
use crate::pages::{PageMsg, Pages, Route, visible};
use crate::parts;
use crate::store::{self, Boot, StoreMsg, devices, talk};
use crate::style;
use crate::toast::ToastEvent;
use crate::trace;

/// The window's first size: the Tauri window's 1040 × 700.
pub const WINDOW: Size = Size::new(1040.0, 700.0); // ewe-lint: allow — lib.rs' inner_size

/// `--version`'s line: the Tauri build's shape, this build's version, and
/// the toolkit.
pub fn version_json() -> Value {
    let mut v = mobile_core::tools::version_json(env!("CARGO_PKG_VERSION"));
    v["toolkit"] = Value::from(format!("libewe {}", ewe::app::TOOLKIT_VERSION));
    v
}

#[derive(Debug, Clone)]
pub enum Message {
    /// The rail, Up/Down on it, a button that leads to a page, `--page`.
    Go(Route),
    /// Ctrl+1 … 9: the n-th page the rail shows.
    Nth(usize),
    /// A thread on the Phone page: Messages, that thread open.
    OpenThread(i64),
    Page(PageMsg),
    Store(StoreMsg),
    /// One `kdc` event from the daemon.
    Kdc(Event),
    Toast(ToastEvent),
    /// A second launch handed its arguments over.
    Activated(Box<Launch>),
    /// `app.now` (every 30 s, so "5 min" stays true).
    Tick,
    /// The call banner's time is up (this call's, if still the one shown).
    CallOver(u64),
    HideCall,
    /// "Try again", "Start it": `boot()`.
    Boot,
    /// "Look again" in the away banner.
    LookAgain,
    /// The scene is set up (`--shot=`).
    Shot,
    /// A frame was drawn (the start-up mark).
    Painted,
    Nothing,
}

/// A daemon event (`{ kind, device, … }`). Its `{:?}` names the kind and
/// the device only: a message's words never reach a log.
#[derive(Clone)]
pub struct Event(pub Value);

impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Event")
            .field("kind", &self.0["kind"])
            .field("device", &self.0["device"])
            .finish_non_exhaustive()
    }
}

impl Message {
    /// A daemon event as a message.
    pub fn kdc(v: Value) -> Message {
        Message::Kdc(Event(v))
    }
}

/// The daemon's events, as a subscription: the receiver the back end's
/// listener writes into, taken once by the stream.
#[derive(Clone)]
pub struct Feed {
    id: u64,
    rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<Value>>>>,
}

impl Hash for Feed {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl Feed {
    /// Listen on `api` for the window's whole life.
    pub fn start(api: &Api) -> Feed {
        let (tx, rx) = mpsc::unbounded_channel();
        api.listen(Arc::new(move |ev| {
            let _ = tx.send(ev);
        }));
        Feed {
            id: 1,
            rx: Arc::new(Mutex::new(Some(rx))),
        }
    }

    /// The events waiting in the feed while no subscription has taken it
    /// (the tests pump them by hand).
    pub fn drain(&self) -> Vec<Value> {
        let mut out = Vec::new();
        if let Ok(mut g) = self.rx.lock()
            && let Some(rx) = g.as_mut()
        {
            while let Ok(v) = rx.try_recv() {
                out.push(v);
            }
        }
        out
    }

    fn stream(&self) -> impl Stream<Item = Message> + use<> {
        let rx = self.rx.lock().ok().and_then(|mut r| r.take());
        ewe::iced::futures::stream::unfold(rx, |rx| async move {
            let mut rx = rx?;
            let ev = rx.recv().await?;
            Some((Message::kdc(ev), Some(rx)))
        })
    }
}

/// ewe Mobile.
pub struct Mobile {
    pub cx: Cx,
    pub pages: Pages,
    pub launch: Launch,
    /// The page whose state is the one on screen (a page shown again starts over).
    pub showing: Route,
    pub feed: Option<Feed>,
    /// `--shot`: the demo's scripted events (`call=1`, a file the phone
    /// sent), sent once the scene's page has read the phone.
    pub demo_moments: Option<Vec<Value>>,
    paint_pending: bool,
}

impl Mobile {
    /// The window over `api` with no task run (tests build it this way).
    pub fn new(api: Api, demo: bool, launch: Launch) -> Mobile {
        let mut cx = Cx::new(api, demo);
        if let Some(p) = launch.page {
            cx.store.route = p;
        }
        let showing = cx.store.route;
        Mobile {
            cx,
            pages: Pages::default(),
            launch,
            showing,
            feed: None,
            demo_moments: None,
            paint_pending: true,
        }
    }

    /// App.svelte's onMount: the launcher setting, the daemon's events, the
    /// boot, the page on screen.
    pub fn start(&mut self) -> Task<Message> {
        if self.feed.is_none() {
            self.feed = Some(Feed::start(&self.cx.api));
        }
        let launcher = store::screen::load_launcher(&self.cx);
        let page = self.pages.open(self.showing, &mut self.cx);
        Task::batch([
            launcher,
            Task::done(Message::Store(StoreMsg::Devices(devices::Msg::Boot))),
            page,
        ])
    }

    /// The page on screen follows `store.route` (a click, a key, `--page`, an
    /// effect): a page shown again starts over, as a Svelte page mounted.
    fn show(&mut self) -> Task<Message> {
        let r = self.cx.store.route;
        if r == self.showing {
            return Task::none();
        }
        self.showing = r;
        self.cx.shown += 1;
        self.pages.reset(r);
        let top = ewe::iced::widget::operation::snap_to(
            parts::page_scroll_id(),
            ewe::iced::widget::operation::RelativeOffset { x: 0.0, y: 0.0 },
        );
        Task::batch([self.pages.open(r, &mut self.cx), top])
    }

    /// What App.svelte shows in the pane, as a route: the Devices page while
    /// nothing is paired.
    pub fn content(&self) -> Content {
        let s = &self.cx.store;
        if s.boot == Boot::Starting {
            return Content::Starting;
        }
        if s.boot == Boot::Failed {
            return Content::Failed;
        }
        if !s.installed {
            return Content::NotInstalled;
        }
        if !s.running {
            return Content::NotRunning;
        }
        if !s.paired() || s.route == Route::Devices {
            return Content::Page(Route::Devices);
        }
        let needs = s.route.info().needs;
        if s.usable() && !needs.is_empty() && !s.can(needs) {
            return Content::TurnedOff(s.route);
        }
        Content::Page(s.route)
    }

    fn tier(&self, core: &Core) -> Tier {
        let w = self.launch.shot_width.unwrap_or(core.window_size.width);
        Tier {
            compact: w <= 720.0, // ewe-lint: allow — app.css' `max-width: 720px`
        }
    }
}

/// What fills the pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content {
    Starting,
    Failed,
    NotInstalled,
    NotRunning,
    TurnedOff(Route),
    Page(Route),
}

impl App for Mobile {
    type Message = Message;
    /// The binary, the Wayland app id (`StartupWMClass=ewe-mobile`), the bus
    /// name (org.ewe.ewe_mobile), the state folder
    /// (`$XDG_STATE_HOME/ewe-mobile/`) and the journal tag of a panic
    /// (`journalctl -t ewe-mobile -p crit`).
    const ID: &'static str = "ewe-mobile";
    const NAME: &'static str = "ewe Mobile";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn settings() -> AppSettings {
        // no minimum size: Hyprland gives a tiled window the size of its
        // tile whatever it asks for (lib.rs' show_main); not remembered: the
        // Tauri window opened at 1040 × 700 every time
        AppSettings {
            size: WINDOW,
            min_size: None,
            remember_windows: false,
            ..AppSettings::default()
        }
    }

    fn init(core: &Core) -> (Self, Task<Message>) {
        trace::mark("window");
        let launch = Launch::parse(&core.args);
        let mut moments = None;
        let (api, demo) = match &launch.shot {
            Some(scene) => {
                let dark = ewe::theme::tokens().mode == ewe::theme::Mode::Dark;
                let demo = crate::demo::Demo::for_scene(scene, dark);
                moments = Some(demo.moments.clone());
                (Api::fake(Arc::new(demo)), true)
            }
            None => {
                // "Send files…" asks ewe's file picker through the portal
                let pick: mobile_core::kdc::Picker = Arc::new(|| {
                    Box::pin(async {
                        let req = ewe::dialog::OpenRequest::new(mobile_core::kdc::PICK_TITLE)
                            .multiple(true);
                        match ewe::ewe_desktop::portal::open_file(req).await {
                            Ok(Some(p)) if !p.paths.is_empty() => Some(p.paths),
                            _ => None,
                        }
                    })
                });
                (Api::real(Arc::new(Backend::new(Some(pick)))), false)
            }
        };
        let mut app = Mobile::new(api, demo, launch);
        app.demo_moments = moments;
        // a scene's toast is a still picture, as the reference's (its CSS
        // animations off)
        app.cx.toasts.hold(app.launch.shot.is_some());
        let mut tasks = vec![app.start()];
        if let Some(scene) = app.launch.shot.clone() {
            tasks.push(crate::demo::scene_start(&mut app, &scene));
        }
        (app, Task::batch(tasks))
    }

    fn update(&mut self, _core: &Core, message: Message) -> Task<Message> {
        let t = match message {
            Message::Go(r) => {
                self.cx.store.route = r;
                Task::none()
            }
            Message::Nth(n) => {
                let pages = visible(&self.cx.store);
                if let Some(r) = pages.get(n) {
                    self.cx.store.route = *r;
                }
                Task::none()
            }
            Message::OpenThread(t) => {
                self.cx.store.route = Route::Messages;
                talk::open_thread(&mut self.cx, t)
            }
            Message::Page(m) => self.pages.update(m, &mut self.cx),
            Message::Store(m) => store::update(&mut self.cx, m),
            Message::Kdc(ev) => store::events::on_event(&mut self.cx, &ev.0),
            Message::Toast(e) => match self.cx.toasts.update(e) {
                Some(m) => Task::done(m),
                None => Task::none(),
            },
            Message::Activated(l) => {
                // a page the launch named (the bar's phone glyph, the dock)
                if let Some(p) = l.page {
                    self.cx.store.route = p;
                }
                Task::none()
            }
            Message::Tick => {
                self.cx.store.now = crate::format::now_ms(self.cx.demo);
                Task::none()
            }
            Message::CallOver(seq) => {
                if self.cx.store.call.as_ref().is_some_and(|c| c.seq == seq) {
                    self.cx.store.call = None;
                }
                Task::none()
            }
            Message::HideCall => {
                self.cx.store.call = None;
                Task::none()
            }
            Message::Boot => Task::done(Message::Store(StoreMsg::Devices(devices::Msg::Boot))),
            Message::LookAgain => {
                Task::done(Message::Store(StoreMsg::Devices(devices::Msg::LookAgain)))
            }
            Message::Shot => crate::demo::scene(self),
            Message::Painted => {
                if std::mem::take(&mut self.paint_pending) {
                    trace::mark("painted");
                }
                Task::none()
            }
            Message::Nothing => Task::none(),
        };
        // App.svelte's effects, then the page's: what follows the device,
        // the route, the keys the page is read by
        let follow = store::follow(&mut self.cx);
        let shown = self.show();
        let page = self.pages.follow(self.showing, &mut self.cx);
        Task::batch([t, follow, shown, page])
    }

    fn view<'a>(&'a self, core: &'a Core) -> Element<'a, Message> {
        let tier = self.tier(core);
        self.cx.tier.set(tier);
        let pages = visible(&self.cx.store);
        let rail = crate::rail::view(&self.cx, &pages, tier.compact);
        let mut pane = Column::new().width(Length::Fill).height(Length::Fill);
        if let Some(b) = call_banner(&self.cx) {
            pane = pane.push(b);
        }
        if let Some(b) = away_banner(&self.cx) {
            pane = pane.push(b);
        }
        let content = self.content();
        pane = pane.push(match content {
            Content::Page(r) => self.pages.view(r, &self.cx),
            other => state_view(&self.cx, other),
        });
        // `.dropveil` over the pane while files are dragged over the window
        let pane: Element<'a, Message> = match crate::pages::files::veil(&self.cx) {
            Some(v) => stack![pane, v].into(),
            None => pane.into(),
        };
        // the pane's 1px edge takes room in CSS (border-box) and none in
        // iced: the banners and the page start inside it
        let pane = container(pane).padding(ewe::theme::tokens().shape.border_1);
        // files dropped anywhere on the window go to the phone — the rail
        // too (lead decision, phase 3): the whole window takes them (a
        // target under the shell, never seen); the veil is drawn over the
        // pane while files are dragged anywhere over the window
        let shell =
            stack![app_shell(rail, pane)].push_under(crate::pages::files::window_target(&self.cx));
        let shell = drag_area::<(), Message>(shell).on_drop_files(|f| {
            // taken only where a target said so (the phone takes files)
            match f.target {
                Some(()) => Message::Store(StoreMsg::Files(store::files::Msg::Dropped(f.paths))),
                None => Message::Nothing,
            }
        });
        let layers = match content {
            Content::Page(r) => self.pages.layers(r, &self.cx),
            _ => Default::default(),
        };
        let shell = with_sheet(shell, layers.sheet);
        let shell = modal(shell, layers.dialog);
        // the toast over every layer, bottom centre (`.toasts { bottom:
        // space-s + space-xs }`), at most `panel-lg` and the window less
        // `space-md` a side wide
        let s = ewe::theme::tokens().size;
        let width = self.launch.shot_width.unwrap_or(core.window_size.width);
        let widest = s.panel_lg.min(width - 2.0 * s.space_md).max(0.0);
        let root: Element<'a, Message> = match self.cx.toasts.view(widest, Message::Toast) {
            Some(t) => {
                // the toast's slot keeps `slide-offset` under it for its rise
                let lift =
                    (s.space_s + s.space_xs - ewe::theme::tokens().motion.slide_offset).max(0.0);
                let layer = container(t)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_bottom(Length::Fill)
                    .center_x(Length::Fill)
                    .padding(Padding {
                        bottom: lift,
                        ..Padding::ZERO
                    });
                stack![shell, layer].into()
            }
            None => shell,
        };
        match (self.launch.shot_width, self.launch.shot_height) {
            (None, None) => root,
            (w, h) => container(
                container(root)
                    .width(w.unwrap_or(WINDOW.width))
                    .height(h.unwrap_or(WINDOW.height)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        }
    }

    fn title(&self) -> String {
        Self::NAME.to_string()
    }

    fn activate(&mut self, _core: &Core, args: Args) -> Task<Message> {
        // `ewe-mobile --page X` while the window is open: the runtime has
        // raised it; go to X
        Task::done(Message::Activated(Box::new(Launch::parse(&args))))
    }

    fn window_closed(&mut self, _core: &Core, _window: Window) -> Task<Message> {
        // A2: an adb server this app started goes with the window, unless a
        // scrcpy window of ours still needs it (the Tauri build's Destroyed)
        self.cx.api.shutdown();
        Task::none()
    }

    fn shortcuts(&self) -> Shortcuts<Message> {
        // Ctrl+1 … 9: the pages the rail shows, in order
        let list: Vec<Shortcut<Message>> = (1..=9)
            .map(|i| Shortcut::new(&format!("Ctrl+{i}"), Message::Nth(i - 1)).global())
            .collect();
        Shortcuts::new(list)
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            self.cx.toasts.subscription().map(Message::Toast),
            ewe::iced::time::every(Duration::from_secs(30)).map(|_| Message::Tick), // ewe-lint: allow — App.svelte's 30 s
        ];
        if let Some(f) = &self.feed {
            subs.push(Subscription::run_with(f.clone(), |f: &Feed| f.stream()));
        }
        if self.paint_pending {
            subs.push(window::frames().map(|_| Message::Painted));
        }
        subs.push(self.pages.subscription(self.showing, &self.cx));
        Subscription::batch(subs)
    }
}

/// `.ewe-alert--banner` in the pane: a glyph, the words in one line that
/// wraps, an action at the end; a 1px edge under it.
fn banner<'a>(
    tone: Tone,
    glyph: &'static str,
    title: String,
    desc: Option<&'static str>,
    action: Element<'a, Message>,
    dismiss: bool,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let glyph_class = if tone == Tone::Neutral {
        TextClass::Secondary
    } else {
        TextClass::Tone(tone)
    };
    let mut words = ewe::iced::widget::Row::new().spacing(s.space_s).push(
        parts::styled(Type::BodyStrong, title).class(if tone == Tone::Neutral {
            TextClass::Primary
        } else {
            TextClass::Tone(tone)
        }),
    );
    if let Some(d) = desc {
        words = words.push(parts::styled(Type::Body, d).class(TextClass::Primary));
    }
    let line = row![
        icon(glyph).class(glyph_class),
        container(words.wrap()).width(Length::Fill),
        action
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    // `.ewe-alert > .ewe-iconbtn { margin: -2px -4px 0 0 }`: a dismiss button
    // takes 2 px off the line (a pixel each side here) and sits 4 px further out
    let (trim, out) = if dismiss {
        (s.space_xxs / 2.0, s.space_xs)
    } else {
        (0.0, 0.0)
    };
    column![
        container(line)
            .padding(Padding {
                top: s.space_s - trim,
                bottom: s.space_s - trim,
                left: s.space_s + s.space_xs,
                right: s.space_s + s.space_xs - out,
            })
            .width(Length::Fill)
            .class(style::banner(tone)),
        container(space().width(Length::Fill).height(t.shape.border_1)).class(style::edge()),
    ]
    .into()
}

/// The phone says a call came in (or is going on).
fn call_banner<'a>(cx: &'a Cx) -> Option<Element<'a, Message>> {
    let c = cx.store.call.as_ref()?;
    let who = if !c.name.is_empty() {
        c.name.clone()
    } else if !c.number.is_empty() {
        cx.store.name_of(&c.number)
    } else {
        "Unknown number".into()
    };
    let what = if c.event == "ringing" {
        "Incoming call"
    } else {
        "On a call"
    };
    Some(banner(
        Tone::Info,
        "phone-incoming",
        format!("{what} · {who}"),
        None,
        icon_button("x", "Hide")
            .size(ControlSize::Sm)
            .on_press(Message::HideCall)
            .into(),
        true,
    ))
}

/// The phone in use is paired but out of reach (everywhere but Devices).
fn away_banner<'a>(cx: &'a Cx) -> Option<Element<'a, Message>> {
    let s = &cx.store;
    let d = s.device()?;
    if s.boot != Boot::Ready || !d.paired || d.reachable || s.route == Route::Devices {
        return None;
    }
    Some(banner(
        Tone::Neutral,
        "wifi-off",
        format!("{} isn’t in reach", d.name),
        Some("Unlock it and check that it is on the same Wi-Fi as this computer."),
        button("Look again")
            .size(ControlSize::Sm)
            .on_press(Message::LookAgain)
            .into(),
        false,
    ))
}

/// The pane when it shows no page: connecting, the session failed, KDE
/// Connect missing or not running, a feature turned off.
fn state_view<'a>(cx: &'a Cx, c: Content) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    match c {
        Content::Starting => parts::center(
            column![
                spinner().size(IconSize::Xl),
                text("Connecting to the phone link…")
                    .size(s.font_md)
                    .line_height(Pixels(s.line_md))
                    .class(TextClass::Secondary)
            ]
            .spacing(s.space_s)
            .align_x(Alignment::Center),
        ),
        Content::Failed => parts::center(parts::empty(
            "alert-circle",
            "Couldn’t reach this computer’s session",
            if cx.store.error.is_empty() {
                "The session bus didn’t answer.".to_string()
            } else {
                cx.store.error.clone()
            },
            Some(button("Try again").on_press(Message::Boot).into()),
            false,
        )),
        Content::NotInstalled => parts::center(parts::empty(
            "smartphone",
            "KDE Connect isn’t installed",
            "ewe Mobile talks to the phone through it. Install kdeconnect with Komble, then open ewe Mobile again.",
            None,
            false,
        )),
        Content::NotRunning => parts::center(parts::empty(
            "smartphone",
            "The phone link isn’t running",
            "It usually starts by itself when you sign in.",
            Some(button("Start it").primary().on_press(Message::Boot).into()),
            false,
        )),
        Content::TurnedOff(r) => {
            let name = cx.store.phone_name("the phone");
            parts::center(parts::empty(
                r.info().icon,
                format!("{} is turned off for {name}", r.label()),
                format!("Turn it back on under Devices, in what {name} may do."),
                Some(
                    button("Open Devices")
                        .on_press(Message::Go(Route::Devices))
                        .into(),
                ),
                false,
            ))
        }
        Content::Page(_) => space().into(),
    }
}
