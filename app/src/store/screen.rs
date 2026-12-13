//! The phone's apps, the debugging link, the mirror, the clipboard both
//! ways, typing on the phone (state.svelte.js' "the phone's apps, and the
//! debugging link", "the clipboard both ways", "typing on the phone").
//!
//! Phase 1: what the device change, the Phone page and the Notifications
//! page need — `loadApps` (+ `appsSoon`, the `apps` event: the icons
//! notifications are drawn with), `loadLauncherSetting`, `loadClipboard`,
//! `setAutoShare`, `loadKeyboard` (+ the `keyboard` and `keyEcho` events).
//! The screen + apps slice: `loadAdb`, `pairAdb` / `connectAdb` (their
//! answers: the pages ask, [`on_paired`] / [`on_connected`] take them),
//! `offerTools`, `loadWindows` (numbered: the pages poll it), `startScreen`,
//! `stopWindow`, `openApp`, `refreshApps`, `loadScrcpyApps`,
//! `setLauncherApps`, and the Screen page's options ([`ScreenOpts`]:
//! `$XDG_STATE_HOME/<app id>/screen.json`, was WebKit's localStorage
//! `ewe-mobile.screen`; read and written off the UI thread, never in the
//! demo).
//!
//! Nothing here runs by itself: every call that reaches the phone or the
//! system (`app_open`, `screen_start`, `adb_pair` …) is a person's action
//! on a page; the reads (`adb_status`, `windows_state`, `apps`) are what
//! the pages poll while they are shown.

use std::time::Duration;

use ewe::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::app::Message;
use crate::cx::{Cx, Said, after};
use crate::pic::{Pic, decode};

/// `appsSoon()`'s pause.
const SOON: Duration = Duration::from_millis(300); // ewe-lint: allow — state.svelte.js' 300 ms
/// `startScreen`: the windows looked at again this long after scrcpy started.
const AFTER_START: Duration = Duration::from_millis(800); // ewe-lint: allow — state.svelte.js' 800 ms
/// `openApp` (here): … and after an app was opened in the screen window.
const AFTER_OPEN: Duration = Duration::from_millis(1500); // ewe-lint: allow — state.svelte.js' 1500 ms

/// The mirror's window class (scrcpy's `SDL_APP_ID`; hyprland.lua floats it).
pub const SCREEN_CLASS: &str = "ewe-mobile-screen";

/// The Screen page's options, each one scrcpy flag (`SCREEN_DEFAULTS`); the
/// mirror an app opens wears them too. Saved as the page saved them
/// (`{ screenOff, audio, stayAwake, quality, quick }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ScreenOpts {
    pub screen_off: bool,
    pub audio: bool,
    pub stay_awake: bool,
    /// low | balanced | high
    pub quality: String,
    /// "Quick response" (C11)
    pub quick: bool,
}

impl Default for ScreenOpts {
    fn default() -> Self {
        ScreenOpts {
            screen_off: false,
            audio: true,
            stay_awake: false,
            quality: "balanced".into(),
            quick: false,
        }
    }
}

impl ScreenOpts {
    /// api.js' `screenOptsArg`: the names the back end takes.
    pub fn arg(&self) -> Value {
        json!({
            "screen_off": self.screen_off,
            "audio": self.audio,
            "stay_awake": self.stay_awake,
            "quality": if self.quality.is_empty() { "balanced" } else { self.quality.as_str() },
            "quick": self.quick,
        })
    }
}

/// Where the options live: the app's state folder.
const OPTS_FILE: &str = "screen.json";

fn opts_read() -> ScreenOpts {
    ewe::desktop::AppState::new(<crate::Mobile as ewe::app::App>::ID)
        .load::<ScreenOpts>(OPTS_FILE)
        .unwrap_or_default()
}

/// One app of the phone (C2 row).
#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub struct PhoneApp {
    pub package: String,
    pub name: String,
    pub sys: bool,
    /// the launcher icon as a `data:` URL ("" for none)
    #[serde(rename = "icon")]
    pub icon_url: String,
    #[serde(skip)]
    pub icon: Option<Pic>,
}

/// Privacy: an app prints its package (its id) only — never its icon (a
/// `data:` URL) or the name the phone gave it.
impl std::fmt::Debug for PhoneApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhoneApp")
            .field("package", &self.package)
            .field("sys", &self.sys)
            .field("icon", &self.icon.is_some())
            .finish_non_exhaustive()
    }
}

/// `app.apps`.
#[derive(Debug, Default)]
pub struct Apps {
    /// phone | cache | none | scrcpy
    pub source: String,
    pub list: Vec<PhoneApp>,
    pub ready: bool,
    pub updated: i64,
    pub fallback: bool,
    pub error: String,
}

/// `app.clip.pcToPhone`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PcToPhone {
    pub on: bool,
    pub loaded: bool,
}

/// `app.clip.phoneToPc`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct PhoneToPc {
    /// granted | missing | no-app | no-link | error | ""
    pub state: String,
    pub app: String,
    pub fresh: bool,
    pub error: String,
    pub remembered: bool,
}

/// `app.clip`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub ready: bool,
    pub busy: bool,
    pub pc_to_phone: PcToPhone,
    pub phone_to_pc: PhoneToPc,
}

impl Default for Clip {
    fn default() -> Self {
        Clip {
            ready: false,
            busy: false,
            pc_to_phone: PcToPhone {
                on: true,
                loaded: false,
            },
            phone_to_pc: PhoneToPc::default(),
        }
    }
}

#[derive(Debug)]
pub struct Screen {
    pub apps: Apps,
    /// the debugging link (`adb_status`'s JSON), read by the slice
    pub adb: Option<Value>,
    pub adb_at: i64,
    /// the mirror, when it is up (`windows_state`'s list) — not dropped with
    /// the device
    pub windows: Vec<Value>,
    /// "Show the phone's apps in the launcher" — not dropped with the device
    pub launcher_apps: bool,
    pub clip: Clip,
    /// the phone says it takes keys
    pub keyboard: bool,
    /// keys the phone said it typed, counted
    pub key_acks: u64,
    pub apps_seq: u64,
    pub apps_soon: u64,
    pub clip_seq: u64,
    /// bumped by each flip of the auto-share switch
    pub share_seq: u64,
    /// The Screen page's options, once read (the window's, not the phone's).
    pub opts: Option<ScreenOpts>,
    /// `loadAdb`'s sequence: the Screen page asks every 3 s, the Apps page
    /// on the way in — an older look never overwrites a newer one.
    pub adb_seq: u64,
    /// the adb look that is out (its sequence), 0 for none: a timer's look
    /// waits for it (adb can take 10 s to answer; the Screen page asks
    /// every 3)
    pub adb_out: u64,
    /// `loadWindows`' sequence (polled every 2 s / 3 s).
    pub windows_seq: u64,
    /// `loadScrcpyApps`' sequence, and whether one is out (12 s and more).
    pub scrcpy_seq: u64,
    pub scrcpy_out: bool,
}

impl Default for Screen {
    fn default() -> Self {
        Screen {
            apps: Apps::default(),
            adb: None,
            adb_at: 0,
            windows: Vec::new(),
            launcher_apps: true,
            clip: Clip::default(),
            keyboard: false,
            key_acks: 0,
            apps_seq: 0,
            apps_soon: 0,
            clip_seq: 0,
            share_seq: 0,
            opts: None,
            adb_seq: 0,
            adb_out: 0,
            windows_seq: 0,
            scrcpy_seq: 0,
            scrcpy_out: false,
        }
    }
}

impl Screen {
    /// `resetDevice()`'s part: the mirror list, the launcher setting and the
    /// Screen page's options stay; the sequences go on counting (an answer
    /// asked for the last phone never matches).
    pub fn reset(&mut self) {
        let windows = std::mem::take(&mut self.windows);
        let launcher = self.launcher_apps;
        let opts = self.opts.take();
        let (apps, soon, clip, adb, win, scrcpy) = (
            self.apps_seq,
            self.apps_soon,
            self.clip_seq,
            self.adb_seq,
            self.windows_seq,
            self.scrcpy_seq,
        );
        *self = Screen {
            windows,
            launcher_apps: launcher,
            opts,
            apps_seq: apps,
            apps_soon: soon,
            clip_seq: clip,
            adb_seq: adb,
            windows_seq: win,
            scrcpy_seq: scrcpy,
            ..Screen::default()
        };
    }

    /// `view.adbReady`: the debugging link is up — an app can open in the
    /// phone's screen window here.
    pub fn adb_ready(&self) -> bool {
        self.adb
            .as_ref()
            .is_some_and(|a| a["connected"].as_bool().unwrap_or(false))
    }

    /// The link's adb serial ("" until it is connected).
    pub fn serial(&self) -> &str {
        self.adb
            .as_ref()
            .and_then(|a| a["serial"].as_str())
            .unwrap_or("")
    }

    /// `view.eweOnPhone`: the phone runs ewe Mobile for Android (it sent its
    /// apps list).
    pub fn ewe_on_phone(&self) -> bool {
        self.apps.source == "phone"
    }

    /// `view.mirroring`: this phone's mirror is up (by its adb serial when
    /// both are known: with two phones, the other's mirror is not this
    /// one's). A mirror another launch started counts only when both
    /// serials are known and the same (review 4: one of unknown serial may
    /// be another phone's).
    pub fn mirroring(&self) -> bool {
        let serial = self.serial();
        self.windows.iter().any(|w| {
            let ws = w["serial"].as_str().unwrap_or("");
            let external = w["external"].as_bool().unwrap_or(false);
            let same = if external {
                !ws.is_empty() && ws == serial
            } else {
                ws.is_empty() || serial.is_empty() || ws == serial
            };
            w["class"] == SCREEN_CLASS && same
        })
    }

    /// The options as they stand (the defaults until read).
    pub fn opts(&self) -> ScreenOpts {
        self.opts.clone().unwrap_or_default()
    }
}

/// The apps answer, icons decoded.
#[derive(Clone)]
pub struct AppsAnswer {
    pub source: String,
    pub list: Vec<PhoneApp>,
    pub updated: i64,
}

/// Privacy: where the list came from and how long it is.
impl std::fmt::Debug for AppsAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppsAnswer")
            .field("source", &self.source)
            .field("apps", &self.list.len())
            .field("updated", &self.updated)
            .finish()
    }
}

#[derive(Clone)]
pub enum Msg {
    /// `loadApps()`.
    LoadApps,
    AppsLoaded {
        device: String,
        seq: u64,
        r: Result<Box<AppsAnswer>, String>,
    },
    /// `appsSoon()`'s 300 ms are up.
    AppsSoon(u64),
    /// `loadLauncherSetting()`.
    Launcher(Result<bool, String>),
    /// `loadClipboard(again)`.
    LoadClip(bool),
    ClipLoaded {
        device: String,
        seq: u64,
        share: u64,
        again: bool,
        r: Result<Value, String>,
    },
    /// `setAutoShare(on)`.
    AutoShare(bool),
    AutoShared {
        was: bool,
        on: bool,
        r: Result<(), String>,
    },
    /// `loadKeyboard()`.
    LoadKeyboard,
    KeyboardLoaded {
        device: String,
        r: Result<bool, String>,
    },
    /// `loadAdb()`.
    LoadAdb,
    AdbLoaded {
        device: String,
        seq: u64,
        r: Result<Value, String>,
    },
    /// `loadWindows()`.
    LoadWindows,
    WindowsLoaded {
        seq: u64,
        r: Result<Value, String>,
    },
    /// `loadScrcpyApps(refresh)`'s answer.
    ScrcpyLoaded {
        device: String,
        seq: u64,
        r: Result<Box<AppsAnswer>, String>,
    },
    /// `refreshApps()`'s answer.
    AppsRefreshed(Result<(), String>),
    /// `offerTools()`.
    OfferTools,
    ToolsOffered(Result<bool, String>),
    /// `startScreen(opts)`'s answer: opened | focused | running.
    Started(Result<String, String>),
    /// `stopWindow(class)`, and its answer.
    StopWindow(String),
    Stopped {
        class: String,
        serial: String,
    },
    /// `openApp(a, where)`'s answer.
    AppOpened {
        name: String,
        phone: String,
        r: Result<Value, String>,
    },
    /// `setLauncherApps(on)`, and its answer.
    SetLauncher(bool),
    LauncherSet {
        was: bool,
        on: bool,
        r: Result<(), String>,
    },
    /// The Screen page's options, read from the state folder.
    OptsLoaded(ScreenOpts),
}

/// Privacy: what the phone holds (its apps' names and icons, the link's
/// answer, an app's name in a toast) never reaches a log — the variant and
/// what identifies the answer only.
impl std::fmt::Debug for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ok = |r: bool| if r { "ok" } else { "err" };
        match self {
            Msg::LoadApps => f.write_str("LoadApps"),
            Msg::AppsLoaded { device, seq, r } | Msg::ScrcpyLoaded { device, seq, r } => f
                .debug_struct(if matches!(self, Msg::AppsLoaded { .. }) {
                    "AppsLoaded"
                } else {
                    "ScrcpyLoaded"
                })
                .field("device", device)
                .field("seq", seq)
                .field("apps", &r.as_ref().map(|a| a.list.len()).map_err(|_| ()))
                .finish(),
            Msg::AppsSoon(n) => f.debug_tuple("AppsSoon").field(n).finish(),
            Msg::Launcher(r) => f.debug_tuple("Launcher").field(&r.as_ref().ok()).finish(),
            Msg::LoadClip(again) => f.debug_tuple("LoadClip").field(again).finish(),
            Msg::ClipLoaded {
                device,
                seq,
                share,
                again,
                r,
            } => f
                .debug_struct("ClipLoaded")
                .field("device", device)
                .field("seq", seq)
                .field("share", share)
                .field("again", again)
                .field("r", &ok(r.is_ok()))
                .finish(),
            Msg::AutoShare(on) => f.debug_tuple("AutoShare").field(on).finish(),
            Msg::AutoShared { was, on, r } => f
                .debug_struct("AutoShared")
                .field("was", was)
                .field("on", on)
                .field("r", &ok(r.is_ok()))
                .finish(),
            Msg::LoadKeyboard => f.write_str("LoadKeyboard"),
            Msg::KeyboardLoaded { device, r } => f
                .debug_struct("KeyboardLoaded")
                .field("device", device)
                .field("r", &r.as_ref().ok())
                .finish(),
            Msg::LoadAdb => f.write_str("LoadAdb"),
            Msg::AdbLoaded { device, seq, r } => f
                .debug_struct("AdbLoaded")
                .field("device", device)
                .field("seq", seq)
                .field("r", &ok(r.is_ok()))
                .finish(),
            Msg::LoadWindows => f.write_str("LoadWindows"),
            Msg::WindowsLoaded { seq, r } => f
                .debug_struct("WindowsLoaded")
                .field("seq", seq)
                .field("r", &ok(r.is_ok()))
                .finish(),
            Msg::AppsRefreshed(r) => f
                .debug_tuple("AppsRefreshed")
                .field(&ok(r.is_ok()))
                .finish(),
            Msg::OfferTools => f.write_str("OfferTools"),
            Msg::ToolsOffered(r) => f
                .debug_tuple("ToolsOffered")
                .field(&r.as_ref().ok())
                .finish(),
            Msg::Started(r) => f.debug_tuple("Started").field(&r.as_ref().ok()).finish(),
            Msg::StopWindow(class) => f.debug_tuple("StopWindow").field(class).finish(),
            Msg::Stopped { class, .. } => f
                .debug_struct("Stopped")
                .field("class", class)
                .finish_non_exhaustive(),
            Msg::AppOpened { r, .. } => f
                .debug_struct("AppOpened")
                .field("r", &ok(r.is_ok()))
                .finish_non_exhaustive(),
            Msg::SetLauncher(on) => f.debug_tuple("SetLauncher").field(on).finish(),
            Msg::LauncherSet { was, on, r } => f
                .debug_struct("LauncherSet")
                .field("was", was)
                .field("on", on)
                .field("r", &ok(r.is_ok()))
                .finish(),
            Msg::OptsLoaded(o) => f.debug_tuple("OptsLoaded").field(o).finish(),
        }
    }
}

fn m(msg: Msg) -> Message {
    Message::Store(super::StoreMsg::Screen(msg))
}

/// App icons are drawn 32–64 px: decoded at 128.
const APP_ICON_PX: u32 = 128;

/// An apps answer (`apps`, `apps_scrcpy`), its icons decoded — in the job
/// that read it, never on the UI thread.
fn answer_of(r: &Value, source: Option<&str>) -> Box<AppsAnswer> {
    let list = r["apps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| serde_json::from_value::<PhoneApp>(v.clone()).ok())
        .map(|mut a| {
            a.icon = decode(&a.icon_url, APP_ICON_PX);
            a
        })
        .collect();
    Box::new(AppsAnswer {
        source: source
            .unwrap_or_else(|| r["source"].as_str().unwrap_or(""))
            .to_string(),
        list,
        updated: r["updated"].as_i64().unwrap_or(0),
    })
}

/// `loadApps()`.
pub fn load_apps(cx: &mut Cx) -> Task<Message> {
    let device = cx.device_id();
    if device.is_empty() {
        return Task::none();
    }
    cx.store.screen.apps_seq += 1;
    let seq = cx.store.screen.apps_seq;
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(
        async move {
            let r = api.apps(&d).await?;
            Ok(answer_of(&r, None))
        },
        move |r| {
            m(Msg::AppsLoaded {
                device: device.clone(),
                seq,
                r,
            })
        },
    )
}

/// `appsSoon()`.
pub fn apps_soon(cx: &mut Cx) -> Task<Message> {
    cx.store.screen.apps_soon += 1;
    after(SOON, m(Msg::AppsSoon(cx.store.screen.apps_soon))) // ewe-lint: allow — state.svelte.js' 300 ms
}

/// `loadLauncherSetting()` (the window, on start).
pub fn load_launcher(cx: &Cx) -> Task<Message> {
    let api = cx.api.clone();
    Task::perform(async move { api.launcher_setting().await }, |r| {
        m(Msg::Launcher(r))
    })
}

/// `loadClipboard(again)`.
pub fn load_clip(cx: &mut Cx, again: bool) -> Task<Message> {
    let device = cx.device_id();
    if device.is_empty() {
        return Task::none();
    }
    let s = &mut cx.store.screen;
    s.clip_seq += 1;
    let (seq, share) = (s.clip_seq, s.share_seq);
    s.clip.busy = true;
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(
        async move {
            if again {
                api.clipboard_allow(&d).await
            } else {
                api.clipboard_state(&d).await
            }
        },
        move |r| {
            m(Msg::ClipLoaded {
                device: device.clone(),
                seq,
                share,
                again,
                r,
            })
        },
    )
}

/// `loadKeyboard()`.
pub fn load_keyboard(cx: &mut Cx) -> Task<Message> {
    let device = cx.device_id();
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(async move { api.keyboard_state(&d).await }, move |r| {
        m(Msg::KeyboardLoaded {
            device: device.clone(),
            r,
        })
    })
}

/// A timer's `loadAdb()`: none while a look is out.
pub fn poll_adb(cx: &mut Cx) -> Task<Message> {
    if cx.store.screen.adb_out != 0 {
        return Task::none();
    }
    load_adb(cx)
}

/// `loadAdb()` on the Screen page, the page that sets the link up: what
/// the debugging link is (tools, paired, connected, the phone's Wireless
/// debugging services). The back end starts adb's server when none runs
/// (Wireless debugging cannot be found without one) — nowhere else does a
/// look ([`look_adb`]).
pub fn load_adb(cx: &mut Cx) -> Task<Message> {
    read_adb(cx, false)
}

/// `loadAdb()` anywhere but the Screen page (Media, Apps): is the link up?
/// Never starts adb's server.
pub fn look_adb(cx: &mut Cx) -> Task<Message> {
    read_adb(cx, true)
}

fn read_adb(cx: &mut Cx, passive: bool) -> Task<Message> {
    let device = cx.device_id();
    if device.is_empty() {
        return Task::none();
    }
    cx.store.screen.adb_seq += 1;
    let seq = cx.store.screen.adb_seq;
    cx.store.screen.adb_out = seq;
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(
        async move {
            if passive {
                api.adb_look(&d).await
            } else {
                api.adb_status(&d).await
            }
        },
        move |r| {
            m(Msg::AdbLoaded {
                device: device.clone(),
                seq,
                r,
            })
        },
    )
}

/// `loadWindows()`: which scrcpy windows of ours are up, and which just
/// ended (said in a toast).
pub fn load_windows(cx: &mut Cx) -> Task<Message> {
    cx.store.screen.windows_seq += 1;
    let seq = cx.store.screen.windows_seq;
    let api = cx.api.clone();
    Task::perform(async move { api.windows_state().await }, move |r| {
        m(Msg::WindowsLoaded { seq, r })
    })
}

/// `loadScrcpyApps(refresh)`: the fallback list, what scrcpy lists (no
/// icons; twelve seconds and more the first time).
pub fn load_scrcpy(cx: &mut Cx, refresh: bool) -> Task<Message> {
    let device = cx.device_id();
    let s = &mut cx.store.screen;
    s.apps.ready = false;
    s.apps.error.clear();
    s.scrcpy_seq += 1;
    s.scrcpy_out = true;
    let seq = s.scrcpy_seq;
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(
        async move {
            let r = api.apps_scrcpy(&d, refresh).await?;
            Ok(answer_of(&r, Some("scrcpy")))
        },
        move |r| {
            m(Msg::ScrcpyLoaded {
                device: device.clone(),
                seq,
                r,
            })
        },
    )
}

/// `refreshApps()`: ask the phone for its list again (C1 `ewe:refresh`);
/// the `apps` event brings it.
pub fn refresh_apps(cx: &Cx) -> Task<Message> {
    let api = cx.api.clone();
    let device = cx.device_id();
    Task::perform(async move { api.apps_refresh(&device).await }, |r| {
        m(Msg::AppsRefreshed(r))
    })
}

/// The options to start a mirror with: the ones read, else the file's
/// (read in the job), else the defaults (the demo never reads it).
fn opts_for(cx: &Cx) -> impl FnOnce() -> ScreenOpts + Send + 'static {
    let opts = cx.store.screen.opts.clone();
    let demo = cx.demo;
    move || {
        opts.unwrap_or_else(|| {
            if demo {
                ScreenOpts::default()
            } else {
                opts_read()
            }
        })
    }
}

/// `startScreen(opts)`: the mirror — or the one that is up, brought forward.
pub fn start_screen(cx: &Cx) -> Task<Message> {
    let api = cx.api.clone();
    let device = cx.device_id();
    let opts = opts_for(cx);
    Task::perform(
        async move { api.screen_start(&device, opts().arg()).await },
        |r| m(Msg::Started(r)),
    )
}

/// `openApp(a, where)`: here (in the phone's screen window — the mirror
/// comes forward, or opens with the app in it), on the phone, or wherever
/// it can (`auto`, C3′).
pub fn open_app(cx: &Cx, package: &str, name: &str, place: &str) -> Task<Message> {
    let api = cx.api.clone();
    let device = cx.device_id();
    let opts = opts_for(cx);
    let (package, place) = (package.to_string(), place.to_string());
    let name = name.to_string();
    let phone = cx.store.phone_name("the phone").to_string();
    Task::perform(
        async move {
            api.app_open(&device, &package, &place, Some(opts().arg()))
                .await
        },
        move |r| {
            m(Msg::AppOpened {
                name: name.clone(),
                phone: phone.clone(),
                r,
            })
        },
    )
}

/// `pairAdb`'s answer (the Screen page asks, with its six digits): said,
/// and the link looked at again.
pub fn on_paired(cx: &mut Cx, r: &Result<String, String>) -> Task<Message> {
    match r {
        Ok(_) => {
            cx.toast("Paired with the phone for debugging", Said::Success);
            load_adb(cx)
        }
        Err(e) => {
            cx.fail(e, "The phone didn’t take the code.");
            Task::none()
        }
    }
}

/// `connectAdb`'s answer.
pub fn on_connected(cx: &mut Cx, r: &Result<(), String>) -> Task<Message> {
    match r {
        Ok(()) => load_adb(cx),
        Err(e) => {
            cx.fail(e, "Couldn’t connect to the phone.");
            Task::none()
        }
    }
}

/// The Screen page's options, read once (off the UI thread; the demo's
/// are the defaults).
pub fn load_opts(cx: &mut Cx) -> Task<Message> {
    if cx.store.screen.opts.is_some() {
        return Task::none();
    }
    if cx.demo {
        cx.store.screen.opts = Some(ScreenOpts::default());
        return Task::none();
    }
    Task::perform(async { opts_read() }, |o| m(Msg::OptsLoaded(o)))
}

/// `saveScreenOpts(opts)`: kept, and written to the state folder (a write
/// that fails keeps them for the session, as a private window did).
pub fn set_opts(cx: &mut Cx, opts: ScreenOpts) -> Task<Message> {
    if cx.store.screen.opts.as_ref() == Some(&opts) {
        return Task::none();
    }
    cx.store.screen.opts = Some(opts.clone());
    if cx.demo {
        return Task::none();
    }
    Task::future(async move {
        let _ = ewe::desktop::AppState::new(<crate::Mobile as ewe::app::App>::ID)
            .save(OPTS_FILE, &opts);
        Message::Nothing
    })
}

pub fn update(cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::LoadApps => load_apps(cx),
        Msg::AppsLoaded { device, seq, r } => {
            if device != cx.store.device_id || seq != cx.store.screen.apps_seq {
                return Task::none();
            }
            // scrcpy is reading the list (twelve seconds): "Reading the
            // apps…" stays until it answers — a phone without a list of its
            // own has nothing to say meanwhile
            let none = r.as_ref().map_or(true, |a| a.source == "none");
            if cx.store.screen.scrcpy_out && none {
                return Task::none();
            }
            let apps = &mut cx.store.screen.apps;
            match r {
                Ok(a) => {
                    // the scrcpy list stays while the phone has none of its own
                    if a.source == "none" && apps.fallback && !apps.list.is_empty() {
                        apps.ready = true;
                        return Task::none();
                    }
                    *apps = Apps {
                        source: a.source,
                        list: a.list,
                        ready: true,
                        updated: a.updated,
                        fallback: false,
                        error: String::new(),
                    };
                }
                Err(e) => {
                    apps.ready = true;
                    apps.error = e;
                }
            }
            Task::none()
        }
        Msg::AppsSoon(n) if n == cx.store.screen.apps_soon => load_apps(cx),
        Msg::AppsSoon(_) => Task::none(),
        Msg::Launcher(r) => {
            // the default (on) stands
            if let Ok(on) = r {
                cx.store.screen.launcher_apps = on;
            }
            Task::none()
        }
        Msg::LoadClip(again) => load_clip(cx, again),
        Msg::ClipLoaded {
            device,
            seq,
            share,
            again,
            r,
        } => {
            if seq != cx.store.screen.clip_seq || device != cx.store.device_id {
                return Task::none();
            }
            let s = &mut cx.store.screen;
            match r {
                Ok(v) => {
                    let mut pc_to_phone = PcToPhone {
                        on: v["pcToPhone"]["on"].as_bool().unwrap_or(true),
                        loaded: v["pcToPhone"]["loaded"].as_bool().unwrap_or(false),
                    };
                    // the switch was flipped while this look was out: the flip stands
                    if share != s.share_seq {
                        pc_to_phone.on = s.clip.pc_to_phone.on;
                    }
                    let phone_to_pc: PhoneToPc =
                        serde_json::from_value(v["phoneToPc"].clone()).unwrap_or_default();
                    let fresh = phone_to_pc.fresh;
                    let granted = phone_to_pc.state == "granted";
                    let error = phone_to_pc.error.clone();
                    s.clip = Clip {
                        ready: true,
                        busy: false,
                        pc_to_phone,
                        phone_to_pc,
                    };
                    if fresh {
                        cx.toast(
                            "What you copy on the phone now pastes here. If the phone asks **“Allow access to all device logs?”**, tap Allow.",
                            Said::Success,
                        );
                    } else if again && !granted {
                        let words = if error.is_empty() {
                            "The phone didn’t take it.".to_string()
                        } else {
                            error
                        };
                        cx.toast(words, Said::Warning);
                    }
                }
                Err(e) => {
                    // said on the rows, with Try again — never a row left "allowing…"
                    let error = if e.trim().is_empty() {
                        "Couldn’t look over the debugging link. Try again.".to_string()
                    } else {
                        e.trim().to_string()
                    };
                    s.clip.ready = true;
                    s.clip.busy = false;
                    s.clip.phone_to_pc = PhoneToPc {
                        state: "error".into(),
                        error,
                        ..PhoneToPc::default()
                    };
                    if again {
                        cx.fail(&e, "Couldn’t allow it over the debugging link.");
                    }
                }
            }
            Task::none()
        }
        Msg::AutoShare(on) => {
            let s = &mut cx.store.screen;
            let was = s.clip.pc_to_phone.on;
            if was == on {
                // the switch shows this already: nothing to send
                return Task::none();
            }
            s.share_seq += 1;
            s.clip.pc_to_phone.on = on;
            let api = cx.api.clone();
            let device = cx.device_id();
            Task::perform(
                async move { api.clipboard_autoshare(&device, on).await },
                move |r| m(Msg::AutoShared { was, on, r }),
            )
        }
        Msg::AutoShared { was, on, r } => {
            match r {
                Ok(()) => cx.toast(
                    if on {
                        "What you copy here goes to the phone"
                    } else {
                        "What you copy here stays here"
                    },
                    Said::Success,
                ),
                Err(e) => {
                    cx.store.screen.share_seq += 1;
                    cx.store.screen.clip.pc_to_phone.on = was;
                    cx.fail(&e, "Couldn’t change that setting.");
                }
            }
            Task::none()
        }
        Msg::LoadKeyboard => load_keyboard(cx),
        Msg::KeyboardLoaded { device, r } => {
            if device == cx.store.device_id {
                cx.store.screen.keyboard = r.unwrap_or(false);
            }
            Task::none()
        }
        Msg::LoadAdb => load_adb(cx),
        Msg::AdbLoaded { device, seq, r } => {
            if seq == cx.store.screen.adb_out {
                cx.store.screen.adb_out = 0;
            }
            if device != cx.store.device_id || seq != cx.store.screen.adb_seq {
                return Task::none();
            }
            let now = crate::format::now_ms(cx.demo);
            let s = &mut cx.store.screen;
            s.adb = Some(match r {
                Ok(v) => v,
                Err(e) => json!({
                    "tools": { "adb": false, "scrcpy": false },
                    "paired": false,
                    "connected": false,
                    "error": e,
                }),
            });
            s.adb_at = now;
            Task::none()
        }
        Msg::LoadWindows => load_windows(cx),
        Msg::WindowsLoaded { seq, r } => {
            // the page keeps what it had when the look failed
            let Ok(v) = r else {
                return Task::none();
            };
            // a window that ended is said once, whichever look found it
            for d in v["died"].as_array().into_iter().flatten() {
                let ok = d["ok"].as_bool().unwrap_or(false);
                let words = d["words"].as_str().unwrap_or("");
                if !ok || !words.is_empty() {
                    let title = d["title"].as_str().unwrap_or("");
                    let end = if words.is_empty() {
                        ".".to_string()
                    } else {
                        format!(": {words}")
                    };
                    cx.toast(
                        format!("**{title}** closed{end}"),
                        if ok { Said::Info } else { Said::Warning },
                    );
                }
            }
            if seq == cx.store.screen.windows_seq {
                cx.store.screen.windows = v["windows"].as_array().cloned().unwrap_or_default();
            }
            Task::none()
        }
        Msg::ScrcpyLoaded { device, seq, r } => {
            if device != cx.store.device_id || seq != cx.store.screen.scrcpy_seq {
                return Task::none();
            }
            let s = &mut cx.store.screen;
            s.scrcpy_out = false;
            match r {
                Ok(a) => {
                    s.apps = Apps {
                        source: a.source,
                        list: a.list,
                        ready: true,
                        updated: a.updated,
                        fallback: true,
                        error: String::new(),
                    };
                }
                Err(e) => {
                    s.apps.ready = true;
                    s.apps.error = e;
                }
            }
            Task::none()
        }
        Msg::AppsRefreshed(r) => {
            match r {
                Ok(()) => cx.toast("Asked the phone for its apps", Said::Info),
                Err(e) => cx.fail(&e, "Couldn’t ask the phone for its apps."),
            }
            Task::none()
        }
        Msg::OfferTools => {
            let api = cx.api.clone();
            Task::perform(async move { api.tools_offer().await }, |r| {
                m(Msg::ToolsOffered(r))
            })
        }
        Msg::ToolsOffered(r) => {
            match r {
                Ok(true) => {}
                Ok(false) => cx.toast(
                    "Komble isn’t installed. Install android-tools and scrcpy with pacman.",
                    Said::Warning,
                ),
                Err(e) => cx.fail(&e, "Couldn’t open Komble."),
            }
            Task::none()
        }
        Msg::Started(r) => match r {
            Ok(how) => {
                let phone = cx.store.phone_name("the phone").to_string();
                cx.toast(
                    if how == "opened" {
                        format!("Mirroring **{phone}** in its own window")
                    } else {
                        format!("**{phone}**’s screen is already open — it’s in front now")
                    },
                    Said::Success,
                );
                after(AFTER_START, m(Msg::LoadWindows))
            }
            Err(e) => {
                cx.fail(&e, "Couldn’t start the mirror.");
                Task::none()
            }
        },
        Msg::StopWindow(class) => {
            // this phone's mirror (its adb serial, when the link knows it)
            let serial = cx.store.screen.serial().to_string();
            let api = cx.api.clone();
            let (c, s) = (class.clone(), serial.clone());
            Task::perform(
                async move { api.window_stop(&c, Some(&s)).await },
                move |_| {
                    // it may have closed by itself: either way it is gone
                    m(Msg::Stopped {
                        class: class.clone(),
                        serial: serial.clone(),
                    })
                },
            )
        }
        Msg::Stopped { class, serial } => {
            cx.store.screen.windows.retain(|w| {
                let ws = w["serial"].as_str().unwrap_or("");
                !(w["class"] == class.as_str()
                    && (serial.is_empty() || ws.is_empty() || ws == serial))
            });
            load_windows(cx)
        }
        Msg::AppOpened { name, phone, r } => match r {
            Ok(v) if v["where"] == "here" => {
                let opened = v["mirror"] == "opened";
                cx.toast(
                    if opened {
                        format!("Opening **{name}** in {phone}’s screen window…")
                    } else {
                        format!("**{name}** is in {phone}’s screen window")
                    },
                    if opened { Said::Info } else { Said::Success },
                );
                after(AFTER_OPEN, m(Msg::LoadWindows))
            }
            Ok(_) => {
                cx.toast(format!("**{name}** opened on {phone}"), Said::Success);
                Task::none()
            }
            Err(e) => {
                cx.fail(&e, &format!("Couldn’t open {name}."));
                Task::none()
            }
        },
        Msg::SetLauncher(on) => {
            let was = cx.store.screen.launcher_apps;
            if was == on {
                // the switch shows this already: nothing to send
                return Task::none();
            }
            cx.store.screen.launcher_apps = on;
            let api = cx.api.clone();
            Task::perform(
                async move { api.set_launcher_setting(on).await },
                move |r| m(Msg::LauncherSet { was, on, r }),
            )
        }
        Msg::LauncherSet { was, on, r } => {
            match r {
                Ok(()) => cx.toast(
                    if on {
                        "The phone’s apps show in the launcher"
                    } else {
                        "The phone’s apps are hidden from the launcher"
                    },
                    Said::Success,
                ),
                Err(e) => {
                    cx.store.screen.launcher_apps = was;
                    cx.fail(&e, "Couldn’t change that setting.");
                }
            }
            Task::none()
        }
        Msg::OptsLoaded(o) => {
            // a choice made meanwhile stands
            if cx.store.screen.opts.is_none() {
                cx.store.screen.opts = Some(o);
            }
            Task::none()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mirror_of_unknown_serial_another_launch_started_is_not_this_phones() {
        let mut s = Screen {
            adb: Some(json!({ "connected": true, "serial": "adb-A" })),
            ..Screen::default()
        };
        // another launch's mirror, its phone unknown: not "Mirroring" (review 4)
        s.windows = vec![json!({ "class": SCREEN_CLASS, "serial": null, "external": true })];
        assert!(!s.mirroring());
        // … another phone's
        s.windows = vec![json!({ "class": SCREEN_CLASS, "serial": "adb-B", "external": true })];
        assert!(!s.mirroring());
        // … this phone's
        s.windows = vec![json!({ "class": SCREEN_CLASS, "serial": "adb-A", "external": true })];
        assert!(s.mirroring());
        // ours (this window opened it): counts while either serial is unknown
        s.windows = vec![json!({ "class": SCREEN_CLASS, "serial": null })];
        assert!(s.mirroring());
        s.adb = None;
        s.windows = vec![json!({ "class": SCREEN_CLASS, "serial": null, "external": true })];
        assert!(!s.mirroring());
    }
}
