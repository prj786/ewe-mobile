//! The phone's notifications: `loadNotifications`, `notificationsSoon`,
//! `dismissNotification`, `dismissAll`, `replyNotification`
//! (state.svelte.js).

use std::time::Duration;

use ewe::prelude::*;
use serde::Deserialize;
use serde_json::Value;

use crate::app::Message;
use crate::cx::{Cx, Said, after};
use crate::pic::{Pic, decode};

/// `notificationsSoon()`'s pause.
const SOON: Duration = Duration::from_millis(150); // ewe-lint: allow — state.svelte.js' 150 ms

/// One notification as `kdc::notifications_of` reads it.
#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Note {
    pub id: String,
    pub app: String,
    /// the phone app's package (the apps list draws its icon)
    pub package: String,
    pub title: String,
    pub text: String,
    pub ticker: String,
    /// the picture the phone sent with it, as a `data:` URL
    pub icon: String,
    pub dismissable: bool,
    pub reply_id: String,
    pub silent: bool,
    pub conversation: bool,
    /// `icon`, decoded (in the job that read it)
    #[serde(skip)]
    pub pic: Option<Pic>,
}

/// Privacy: what the phone holds (words, names, numbers) never reaches a log or a `{:?}` — only what identifies the item.
impl std::fmt::Debug for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Note")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// `app.notifications`, `app.notificationsReady`.
#[derive(Debug, Default)]
pub struct Notes {
    pub list: Vec<Note>,
    pub ready: bool,
    /// the newest read asked (an older answer is dropped)
    pub seq: u64,
    /// `notificationsSoon`'s debounce
    pub soon: u64,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// `loadNotifications()`.
    Load,
    Loaded {
        device: String,
        seq: u64,
        r: Result<Vec<Note>, String>,
    },
    /// `notificationsSoon()`'s 150 ms are up.
    Soon(u64),
    /// `dismissNotification(n)`.
    Dismiss(String),
    Dismissed(Result<(), String>),
    /// `dismissAll(list)`: the ids that may be dismissed.
    DismissAll(Vec<String>),
    DismissedAll,
}

fn m(msg: Msg) -> Message {
    Message::Store(super::StoreMsg::Notes(msg))
}

/// The pictures a row shows are 32 px: decoded at twice that.
const ICON_PX: u32 = 64;

/// `loadNotifications()`.
pub fn load(cx: &mut Cx) -> Task<Message> {
    let device = cx.device_id();
    cx.store.notes.seq += 1;
    let seq = cx.store.notes.seq;
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(
        async move {
            let list = api.notifications(&d).await?;
            Ok(list
                .iter()
                .filter_map(|v| serde_json::from_value::<Note>(v.clone()).ok())
                .map(|mut n| {
                    n.pic = decode(&n.icon, ICON_PX);
                    n
                })
                .collect())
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

/// `notificationsSoon()`.
pub fn soon(cx: &mut Cx) -> Task<Message> {
    cx.store.notes.soon += 1;
    after(SOON, m(Msg::Soon(cx.store.notes.soon))) // ewe-lint: allow — state.svelte.js' 150 ms
}

pub fn update(cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Load => load(cx),
        Msg::Loaded { device, seq, r } => {
            if device != cx.store.device_id || seq != cx.store.notes.seq {
                return Task::none();
            }
            // a failed read shows none (the page says so)
            cx.store.notes.list = r.unwrap_or_default();
            cx.store.notes.ready = true;
            Task::none()
        }
        Msg::Soon(n) if n == cx.store.notes.soon => load(cx),
        Msg::Soon(_) => Task::none(),
        Msg::Dismiss(id) => {
            // gone at once here; the daemon's "removed" signal confirms it
            cx.store.notes.list.retain(|x| x.id != id);
            let api = cx.api.clone();
            let device = cx.device_id();
            Task::perform(
                async move { api.notification_dismiss(&device, &id).await },
                |r| m(Msg::Dismissed(r)),
            )
        }
        Msg::Dismissed(Ok(())) => Task::none(),
        Msg::Dismissed(Err(e)) => {
            cx.fail(&e, "Couldn’t dismiss that notification.");
            load(cx)
        }
        Msg::DismissAll(ids) => {
            cx.store.notes.list.retain(|x| !ids.contains(&x.id));
            let api = cx.api.clone();
            let device = cx.device_id();
            Task::perform(
                async move {
                    // allSettled: every one asked, failures said by the reload
                    for id in ids {
                        let _ = api.notification_dismiss(&device, &id).await;
                    }
                },
                |_| m(Msg::DismissedAll),
            )
        }
        Msg::DismissedAll => load(cx),
    }
}

/// `replyNotification(n, text)`'s answer, said: the Notifications page asks
/// (it keeps its own "sending" state) and lands here.
pub fn replied(cx: &mut Cx, to: &str, r: &Result<(), String>) -> bool {
    match r {
        Ok(()) => {
            cx.toast(format!("Reply sent to **{to}**"), Said::Success);
            true
        }
        Err(e) => {
            cx.fail(e, "Couldn’t send the reply.");
            false
        }
    }
}

/// The ids of the notifications in `list` that may be dismissed.
pub fn dismissable(list: &[&Note]) -> Vec<String> {
    list.iter()
        .filter(|n| n.dismissable)
        .map(|n| n.id.clone())
        .collect()
}

/// A notification's JSON (tests, the demo).
pub fn parse(v: &Value) -> Option<Note> {
    serde_json::from_value(v.clone()).ok()
}
