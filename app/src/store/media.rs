//! What plays on the phone (state.svelte.js' "what is playing on the phone").
//!
//! Phase 1 holds what the Phone page's "Playing on the phone" row needs:
//! `loadMedia`, `mediaSoon`, `mediaDo`, `mediaPosition`. **The files +
//! media slice** adds `mediaSet` (volume, position, player) and
//! `watchHere` here, and the Media page.

use std::time::Duration;

use ewe::prelude::*;
use serde::Deserialize;

use crate::app::Message;
use crate::cx::{Cx, after};
use crate::pic::{Pic, decode_square};

/// `mediaSoon()`'s pause.
const SOON: Duration = Duration::from_millis(120); // ewe-lint: allow — state.svelte.js' 120 ms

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
}

#[derive(Debug, Clone)]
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
    }
}
