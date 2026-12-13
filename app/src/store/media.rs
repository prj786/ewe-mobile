//! What plays on the phone (state.svelte.js' "what is playing on the phone").
//!
//! `loadMedia` (numbered, the art decoded square, small and large),
//! `mediaSoon` (120 ms), `mediaDo` (PlayPause answers at once),
//! `mediaPosition`, `mediaSet` (volume, position, player: the value shown at
//! once, the phone's report after it) and `watchHere` (C8: one at a time, its
//! answer — the `--watch-here` JSON — read by [`watch`] as one toast).
//!
//! The Media page reads the debugging link (`loadAdb`: is the screen link up,
//! so a non-YouTube player can be watched here) and, after Watch here opened
//! the phone's screen, the mirror windows (`loadWindows`). Those two are the
//! screen + apps slice's in state.svelte.js; [`load_adb`] and
//! [`load_windows`] are the smallest copies that write the same shared fields
//! (`store.screen.adb`, `store.screen.windows`) until the merge points them
//! at `store::screen`'s.

use std::time::Duration;

use ewe::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::app::Message;
use crate::cx::{Cx, Said, after};
use crate::pic::{Pic, decode_square};

pub mod watch;

/// `mediaSoon()`'s pause.
const SOON: Duration = Duration::from_millis(120); // ewe-lint: allow — state.svelte.js' 120 ms
/// `setTimeout(loadWindows, 800)` after Watch here opened the screen.
const WINDOWS_AFTER: Duration = Duration::from_millis(800); // ewe-lint: allow — state.svelte.js' 800 ms

/// The phone's player, as `kdc::media_of` reads it.
#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Playing {
    pub player: String,
    pub players: Vec<String>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub can_seek: bool,
    /// ms
    pub length: i64,
    /// ms, when it was read (`mediaAt`)
    pub position: i64,
    pub volume: i64,
    /// the album art as a `data:` URL
    pub art: String,
    /// `art`, decoded small (a row's 40 px cover)
    #[serde(skip)]
    pub art_small: Option<Pic>,
    /// `art`, decoded for the Media page's big cover
    #[serde(skip)]
    pub art_large: Option<Pic>,
}

/// Privacy: what the phone holds (words, names, numbers) never reaches a log or a `{:?}` — only what identifies the item.
impl std::fmt::Debug for Playing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Playing")
            .field("playing", &self.playing)
            .field("length", &self.length)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

/// `app.media`, `app.mediaAt`.
#[derive(Debug, Default)]
pub struct Media {
    pub now: Option<Playing>,
    /// ms: when `now.position` was read
    pub at: i64,
    pub seq: u64,
    pub soon: u64,
    /// How many of the phone's reports have landed (the Media page's volume
    /// slider lets go of its value on the phone's report, not on its own
    /// write).
    pub reports: u64,
    /// Watch here is under way (one at a time): its number.
    pub watching: Option<u64>,
    pub watches: u64,
}

/// What `mediaSet` changes.
#[derive(Debug, Clone, PartialEq)]
pub enum Set {
    /// 0–100
    Volume(i64),
    /// ms
    Position(i64),
    Player(String),
}

impl Set {
    /// api.js' `what` and `value`.
    fn wire(&self) -> (&'static str, Value) {
        match self {
            Set::Volume(v) => ("volume", json!(v)),
            Set::Position(v) => ("position", json!(v)),
            Set::Player(p) => ("player", json!(p)),
        }
    }
}

#[derive(Clone)]
pub enum Msg {
    /// `loadMedia()`.
    Load,
    Loaded {
        device: String,
        seq: u64,
        r: Result<Box<Playing>, String>,
    },
    /// `mediaSoon()`'s 120 ms are up.
    Soon(u64),
    /// `mediaDo(action)`: Play | Pause | PlayPause | Next | Previous | Stop.
    Do(String),
    Done(Result<(), String>),
    /// `mediaSet(what, value)`.
    Set(Set),
    /// `watchHere()`.
    Watch,
    Watched {
        device: String,
        n: u64,
        /// the phone's name when it was asked (the toast's words)
        phone: String,
        r: Result<Value, String>,
    },
    /// `loadAdb()` (the Media page's: is the screen link up?).
    AdbLoaded {
        device: String,
        r: Result<Value, String>,
    },
    /// `loadWindows()`, after Watch here opened the screen.
    Windows,
    WindowsLoaded(Result<Value, String>),
}

/// Privacy: a title, a player's words or the phone's link never reach a log —
/// the variant and what identifies the answer only.
impl std::fmt::Debug for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Msg::Load => f.write_str("Load"),
            Msg::Loaded { device, seq, r } => f
                .debug_struct("Loaded")
                .field("device", device)
                .field("seq", seq)
                .field("ok", &r.is_ok())
                .finish(),
            Msg::Soon(n) => f.debug_tuple("Soon").field(n).finish(),
            Msg::Do(a) => f.debug_tuple("Do").field(a).finish(),
            Msg::Done(r) => f.debug_tuple("Done").field(&r.is_ok()).finish(),
            Msg::Set(s) => f
                .debug_tuple("Set")
                .field(&match s {
                    Set::Volume(_) => "volume",
                    Set::Position(_) => "position",
                    Set::Player(_) => "player",
                })
                .finish(),
            Msg::Watch => f.write_str("Watch"),
            Msg::Watched { device, n, r, .. } => f
                .debug_struct("Watched")
                .field("device", device)
                .field("n", n)
                .field("ok", &r.is_ok())
                .finish_non_exhaustive(),
            Msg::AdbLoaded { device, r } => f
                .debug_struct("AdbLoaded")
                .field("device", device)
                .field("ok", &r.is_ok())
                .finish(),
            Msg::Windows => f.write_str("Windows"),
            Msg::WindowsLoaded(r) => f.debug_tuple("WindowsLoaded").field(&r.is_ok()).finish(),
        }
    }
}

fn m(msg: Msg) -> Message {
    Message::Store(super::StoreMsg::Media(msg))
}

/// `loadMedia()`.
pub fn load(cx: &mut Cx) -> Task<Message> {
    let device = cx.device_id();
    cx.store.media.seq += 1;
    let seq = cx.store.media.seq;
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(
        async move {
            let v = api.media(&d).await?;
            let mut p: Playing = serde_json::from_value(v).map_err(|e| e.to_string())?;
            p.art_small = decode_square(&p.art, 96);
            p.art_large = decode_square(&p.art, 512);
            Ok(Box::new(p))
        },
        move |r| {
            m(Msg::Loaded {
                device: device.clone(),
                seq,
                r,
            })
        },
    )
}

/// `mediaSoon()`.
pub fn soon(cx: &mut Cx) -> Task<Message> {
    cx.store.media.soon += 1;
    after(SOON, m(Msg::Soon(cx.store.media.soon))) // ewe-lint: allow — state.svelte.js' 120 ms
}

/// `mediaPosition(now)`: the last report plus the time since, while playing.
pub fn position(cx: &Cx, now: i64) -> i64 {
    let Some(p) = &cx.store.media.now else {
        return 0;
    };
    let pos = if p.playing {
        p.position + (now - cx.store.media.at)
    } else {
        p.position
    };
    if p.length > 0 {
        pos.clamp(0, p.length)
    } else {
        pos.max(0)
    }
}

/// `view.adbReady`: the debugging link is connected (`None`: not read yet).
pub fn adb_ready(cx: &Cx) -> Option<bool> {
    cx.store
        .screen
        .adb
        .as_ref()
        .map(|a| a["connected"].as_bool().unwrap_or(false))
}

/// `loadAdb()`: the debugging link of the phone in use, into the shared
/// `store.screen.adb` (a failed look reads as "no link", with its words).
pub fn load_adb(cx: &mut Cx) -> Task<Message> {
    let device = cx.device_id();
    if device.is_empty() {
        return Task::none();
    }
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(async move { api.adb_status(&d).await }, move |r| {
        m(Msg::AdbLoaded {
            device: device.clone(),
            r,
        })
    })
}

/// `loadWindows()`: the mirror windows, and a toast for one that died.
pub fn load_windows(cx: &Cx) -> Task<Message> {
    let api = cx.api.clone();
    Task::perform(async move { api.windows_state().await }, |r| {
        m(Msg::WindowsLoaded(r))
    })
}

fn set(cx: &mut Cx, what: Set) -> Task<Message> {
    let now = crate::format::now_ms(cx.demo);
    if let Some(p) = cx.store.media.now.as_mut() {
        // the value shown at once; the phone's report follows
        match &what {
            Set::Volume(v) => p.volume = *v,
            Set::Position(v) => {
                p.position = *v;
                cx.store.media.at = now;
            }
            Set::Player(n) => p.player = n.clone(),
        }
    }
    let api = cx.api.clone();
    let device = cx.device_id();
    let (key, value) = what.wire();
    Task::perform(
        async move { api.media_set(&device, key, value).await },
        |r| m(Msg::Done(r)),
    )
}

fn watch(cx: &mut Cx) -> Task<Message> {
    if cx.store.media.watching.is_some() {
        return Task::none();
    }
    cx.store.media.watches += 1;
    let n = cx.store.media.watches;
    cx.store.media.watching = Some(n);
    let phone = cx.store.phone_name("the phone").to_string();
    let api = cx.api.clone();
    let device = cx.device_id();
    let d = device.clone();
    Task::perform(async move { api.watch_here(&d).await }, move |r| {
        m(Msg::Watched {
            device: device.clone(),
            n,
            phone: phone.clone(),
            r,
        })
    })
}

pub fn update(cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Load => load(cx),
        Msg::Loaded { device, seq, r } => {
            if device != cx.store.device_id || seq != cx.store.media.seq {
                return Task::none();
            }
            match r {
                Ok(p) => {
                    cx.store.media.now = Some(*p);
                    cx.store.media.at = crate::format::now_ms(cx.demo);
                }
                Err(_) => cx.store.media.now = None,
            }
            cx.store.media.reports += 1;
            Task::none()
        }
        Msg::Soon(n) if n == cx.store.media.soon => load(cx),
        Msg::Soon(_) => Task::none(),
        Msg::Do(action) => {
            if action == "PlayPause" {
                // the button answers at once; the phone's report follows
                let now = crate::format::now_ms(cx.demo);
                let pos = position(cx, now);
                if let Some(p) = cx.store.media.now.as_mut() {
                    p.position = pos;
                    p.playing = !p.playing;
                    cx.store.media.at = now;
                }
            }
            let api = cx.api.clone();
            let device = cx.device_id();
            Task::perform(
                async move { api.media_action(&device, &action).await },
                |r| m(Msg::Done(r)),
            )
        }
        Msg::Done(Ok(())) => Task::none(),
        Msg::Done(Err(e)) => {
            cx.fail(&e, "The phone’s player didn’t answer.");
            load(cx)
        }
        Msg::Set(what) => set(cx, what),
        Msg::Watch => watch(cx),
        Msg::Watched {
            device,
            n,
            phone,
            r,
        } => {
            if cx.store.media.watching == Some(n) {
                cx.store.media.watching = None;
            }
            // what happened happened: the toast says so even when another
            // phone was chosen meanwhile; only the phone in use is read again
            match r {
                Ok(v) => {
                    let (words, tone) = watch::words(&v, &phone);
                    cx.toast(words, tone);
                    let mine = device == cx.store.device_id;
                    match v["via"].as_str() {
                        Some("screen") => after(WINDOWS_AFTER, m(Msg::Windows)),
                        // the phone paused
                        Some("web") if mine => soon(cx),
                        _ => Task::none(),
                    }
                }
                Err(e) => {
                    cx.fail(&e, "Couldn’t move it here.");
                    Task::none()
                }
            }
        }
        Msg::AdbLoaded { device, r } => {
            if device == cx.store.device_id {
                cx.store.screen.adb = Some(r.unwrap_or_else(|e| {
                    json!({ "tools": { "adb": false, "scrcpy": false }, "paired": false, "connected": false, "error": e })
                }));
                cx.store.screen.adb_at = crate::format::now_ms(cx.demo);
            }
            Task::none()
        }
        Msg::Windows => load_windows(cx),
        Msg::WindowsLoaded(Ok(st)) => {
            cx.store.screen.windows = st["windows"].as_array().cloned().unwrap_or_default();
            for d in st["died"].as_array().into_iter().flatten() {
                let ok = d["ok"].as_bool().unwrap_or(false);
                let words = d["words"].as_str().unwrap_or("");
                if !ok || !words.is_empty() {
                    let title = d["title"].as_str().unwrap_or("");
                    let tail = if words.is_empty() {
                        ".".to_string()
                    } else {
                        format!(": {words}")
                    };
                    cx.toast(
                        format!("**{title}** closed{tail}"),
                        if ok { Said::Info } else { Said::Warning },
                    );
                }
            }
            Task::none()
        }
        // the page keeps what it had
        Msg::WindowsLoaded(Err(_)) => Task::none(),
    }
}
