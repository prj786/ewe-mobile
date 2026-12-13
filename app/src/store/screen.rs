//! The phone's apps, the debugging link, the mirror, the clipboard both
//! ways, typing on the phone (state.svelte.js' "the phone's apps, and the
//! debugging link", "the clipboard both ways", "typing on the phone").
//!
//! Phase 1 holds what the device change, the Phone page and the
//! Notifications page need: `loadApps` (+ `appsSoon`, the `apps` event: the
//! icons notifications are drawn with), `loadLauncherSetting`,
//! `loadClipboard`, `setAutoShare`, `loadKeyboard` (+ the `keyboard` and
//! `keyEcho` events). **The screen + apps slice** adds `refreshApps`,
//! `loadScrcpyApps`, `openApp`, `loadAdb`, `pairAdb`, `connectAdb`,
//! `offerTools`, `loadWindows`, `startScreen`, `stopWindow`,
//! `setLauncherApps`, the Screen page's options (`loadScreenOpts`,
//! `saveScreenOpts`: the app's state folder) here, and the Screen, Apps and
//! Remote pages.

use std::time::Duration;

use ewe::prelude::*;
use serde::Deserialize;
use serde_json::Value;

use crate::app::Message;
use crate::cx::{Cx, Said, after};
use crate::pic::{Pic, decode};

/// `appsSoon()`'s pause.
const SOON: Duration = Duration::from_millis(300); // ewe-lint: allow — state.svelte.js' 300 ms

/// One app of the phone (C2 row).
#[derive(Debug, Clone, Deserialize, Default)]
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
        }
    }
}

impl Screen {
    /// `resetDevice()`'s part: the mirror list and the launcher setting stay.
    pub fn reset(&mut self) {
        let windows = std::mem::take(&mut self.windows);
        let launcher = self.launcher_apps;
        *self = Screen {
            windows,
            launcher_apps: launcher,
            ..Screen::default()
        };
    }
}

/// The apps answer, icons decoded.
#[derive(Debug, Clone)]
pub struct AppsAnswer {
    pub source: String,
    pub list: Vec<PhoneApp>,
    pub updated: i64,
}

#[derive(Debug, Clone)]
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
}

fn m(msg: Msg) -> Message {
    Message::Store(super::StoreMsg::Screen(msg))
}

/// App icons are drawn 32–64 px: decoded at 128.
const APP_ICON_PX: u32 = 128;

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
            Ok(Box::new(AppsAnswer {
                source: r["source"].as_str().unwrap_or("").to_string(),
                list,
                updated: r["updated"].as_i64().unwrap_or(0),
            }))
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

pub fn update(cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::LoadApps => load_apps(cx),
        Msg::AppsLoaded { device, seq, r } => {
            if device != cx.store.device_id || seq != cx.store.screen.apps_seq {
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
    }
}
