//! Messages and contacts (state.svelte.js' "messages" and "contacts").
//!
//! Phase 1 holds what the rail, the Phone page and the device change need:
//! the threads (`loadThreads`, `ingest`, `settle`), a thread opened from the
//! Phone page (`openThread`, `askThread`), the address book (`loadContacts`)
//! and its photos (`needPhoto`). **The talk slice** adds the rest here:
//! sending (`sendMessage`, `pending`, `retryPending`, `dropPending`), a new
//! message (`startMessage`, `compose`), `loadEarlier`, `closeThread`,
//! `openAttachment` (+ the `attachment` event), `syncContacts`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

use ewe::prelude::*;
use serde::Deserialize;
use serde_json::Value;

use crate::app::Message;
use crate::cx::{Cx, after};
use crate::format::number_key;
use crate::pic::{Pic, decode_square};

/// Messages asked for when a thread opens.
pub const FIRST_LOAD: i32 = 40;
/// … and with each "Show earlier messages".
pub const MORE: i32 = 60;

/// An attachment of a message.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Attachment {
    pub part: i64,
    pub mime: String,
    /// a `data:` URL thumbnail, "" for none
    pub thumb: String,
    pub uid: String,
}

/// One message as `kdc::message_json` reads it.
#[derive(Clone, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Sms {
    pub event: i64,
    pub body: String,
    pub addresses: Vec<String>,
    /// ms
    pub date: i64,
    /// 1 received, 2 sent, 5 failed …
    #[serde(rename = "type")]
    pub kind: i64,
    pub read: bool,
    pub thread: i64,
    pub uid: i64,
    pub sub: i64,
    pub attachments: Vec<Attachment>,
}

/// Privacy: what the phone holds (words, names, numbers) never reaches a log or a `{:?}` — only what identifies the item.
impl std::fmt::Debug for Sms {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sms")
            .field("thread", &self.thread)
            .field("uid", &self.uid)
            .field("date", &self.date)
            .finish_non_exhaustive()
    }
}

/// A phone number of a contact.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Number {
    pub number: String,
    pub kind: String,
}

/// One contact as `contacts::load` reads it.
#[derive(Clone, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Contact {
    pub uid: String,
    pub name: String,
    pub phones: Vec<Number>,
    pub emails: Vec<String>,
    pub org: String,
    pub note: String,
    pub has_photo: bool,
}

/// Privacy: what the phone holds (words, names, numbers) never reaches a log or a `{:?}` — only what identifies the item.
impl std::fmt::Debug for Contact {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Contact")
            .field("uid", &self.uid)
            .finish_non_exhaustive()
    }
}

/// A message sent from here, not yet confirmed by the phone (the talk slice).
#[derive(Clone, Default, PartialEq)]
pub struct Pending {
    pub id: u64,
    pub thread: Option<i64>,
    pub key: String,
    pub addresses: Vec<String>,
    pub body: String,
    pub after: i64,
    pub date: i64,
    /// sending | unconfirmed | failed
    pub state: String,
    pub error: String,
}

/// Privacy: what the phone holds (words, names, numbers) never reaches a log or a `{:?}` — only what identifies the item.
impl std::fmt::Debug for Pending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pending")
            .field("id", &self.id)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// The talk part of the reading.
#[derive(Debug, Default)]
pub struct Talk {
    /// the newest message of each thread, newest thread first
    pub threads: Vec<Sms>,
    pub threads_ready: bool,
    /// thread → its messages, oldest first
    pub messages: BTreeMap<i64, Vec<Sms>>,
    /// thread → the phone is sending its messages
    pub loading: BTreeMap<i64, bool>,
    /// thread → how many messages were asked for so far
    pub asked: BTreeMap<i64, i32>,
    pub pending: Vec<Pending>,
    /// the open thread
    pub thread: Option<i64>,
    /// a new message that is not a thread yet: its addresses
    pub compose: Option<Vec<String>>,
    pub contacts: Vec<Contact>,
    pub contacts_ready: bool,
    /// contact uid → its photo (None: it has none)
    pub photos: HashMap<String, Option<Pic>>,
    /// photos asked for (`photoAsked`): device/uid
    pub photo_asked: BTreeSet<String>,
    /// the newest reads asked (older answers are dropped)
    pub threads_seq: u64,
    pub contacts_seq: u64,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// `loadThreads()`.
    LoadThreads,
    ThreadsLoaded {
        device: String,
        seq: u64,
        r: Result<Vec<Sms>, String>,
    },
    /// 4 s after an empty answer: "no messages" is true now.
    ThreadsSettled(String),
    /// `loadContacts()`.
    LoadContacts,
    ContactsLoaded {
        device: String,
        seq: u64,
        r: Result<Vec<Contact>, String>,
    },
    /// `needPhoto(uid)`.
    NeedPhoto(String),
    Photo {
        device: String,
        uid: String,
        r: Result<Option<Pic>, String>,
    },
    /// `openThread(thread)`.
    Open(i64),
    /// `askThread`'s call answered.
    Asked {
        device: String,
        thread: i64,
        start: i32,
        end: i32,
        r: Result<(), String>,
    },
    /// 8 s after an ask: a phone that never answered must not spin forever.
    AskTimeout { thread: i64, end: i32, start: i32 },
}

fn m(msg: Msg) -> Message {
    Message::Store(super::StoreMsg::Talk(msg))
}

fn parse_list<T: serde::de::DeserializeOwned>(list: Vec<Value>) -> Vec<T> {
    list.into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect()
}

/// `loadThreads()`.
pub fn load_threads(cx: &mut Cx) -> Task<Message> {
    let device = cx.device_id();
    cx.store.talk.threads_seq += 1;
    let seq = cx.store.talk.threads_seq;
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(
        async move { api.conversations(&d).await.map(parse_list) },
        move |r| {
            m(Msg::ThreadsLoaded {
                device: device.clone(),
                seq,
                r,
            })
        },
    )
}

/// `loadContacts()`.
pub fn load_contacts(cx: &mut Cx) -> Task<Message> {
    let device = cx.device_id();
    if device.is_empty() {
        return Task::none();
    }
    cx.store.talk.contacts_seq += 1;
    let seq = cx.store.talk.contacts_seq;
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(
        async move { api.contacts(&d).await.map(parse_list) },
        move |r| {
            m(Msg::ContactsLoaded {
                device: device.clone(),
                seq,
                r,
            })
        },
    )
}

/// `addressesKey(addresses)`: who a thread is with, spelling aside.
pub fn addresses_key(addresses: &[String]) -> String {
    let set: BTreeSet<String> = addresses.iter().map(|a| number_key(a)).collect();
    set.into_iter().collect::<Vec<_>>().join(",")
}

/// `ingest(m)`: a message the phone reported (a load, an event).
pub fn ingest(cx: &mut Cx, msg: Sms) -> Task<Message> {
    if msg.thread < 0 {
        return Task::none();
    }
    let t = &mut cx.store.talk;
    t.threads_ready = true;
    match t.threads.iter().position(|x| x.thread == msg.thread) {
        None => t.threads.push(msg.clone()),
        Some(i) if msg.date >= t.threads[i].date => t.threads[i] = msg.clone(),
        Some(_) => {}
    }
    t.threads.sort_by_key(|x| std::cmp::Reverse(x.date));
    let list = t.messages.entry(msg.thread).or_default();
    match list
        .iter()
        .position(|x| x.uid == msg.uid && x.date == msg.date)
    {
        Some(j) => list[j] = msg.clone(),
        None => {
            // oldest first; most arrivals belong at an end
            let mut at = list.len();
            while at > 0 && list[at - 1].date > msg.date {
                at -= 1;
            }
            list.insert(at, msg.clone());
        }
    }
    settle(cx, &msg)
}

/// `settle(m)`: a message of ours the phone now reports — its "Sending…"
/// copy is done; a new message that became a thread shows the thread.
fn settle(cx: &mut Cx, msg: &Sms) -> Task<Message> {
    if msg.kind == 1 {
        return Task::none();
    }
    let key = addresses_key(&msg.addresses);
    let body = msg.body.trim();
    let t = &mut cx.store.talk;
    if let Some(i) = t.pending.iter().position(|p| {
        p.body == body && (p.thread == Some(msg.thread) || p.key == key) && msg.date > p.after
    }) {
        t.pending.remove(i);
    }
    if t.compose.as_ref().is_some_and(|c| addresses_key(c) == key) {
        t.compose = None;
        return open_thread(cx, msg.thread);
    }
    Task::none()
}

/// `openThread(thread)`.
pub fn open_thread(cx: &mut Cx, thread: i64) -> Task<Message> {
    cx.store.talk.thread = Some(thread);
    cx.store.talk.compose = None;
    if cx.store.talk.asked.get(&thread).copied().unwrap_or(0) == 0 {
        return ask_thread(cx, thread, 0, FIRST_LOAD);
    }
    Task::none()
}

/// `askThread(thread, start, end)`.
pub fn ask_thread(cx: &mut Cx, thread: i64, start: i32, end: i32) -> Task<Message> {
    let t = &mut cx.store.talk;
    t.asked.insert(thread, end);
    t.loading.insert(thread, true);
    let api = cx.api.clone();
    let device = cx.device_id();
    let d = device.clone();
    Task::perform(
        async move { api.conversation_load(&d, thread, start, end).await },
        move |r| {
            m(Msg::Asked {
                device: device.clone(),
                thread,
                start,
                end,
                r,
            })
        },
    )
}

/// "Not asked after all": the same window can be asked for again.
fn unask(cx: &mut Cx, thread: i64, start: i32, end: i32) {
    let t = &mut cx.store.talk;
    if t.asked.get(&thread) == Some(&end) {
        t.asked.insert(thread, start);
    }
    t.loading.insert(thread, false);
}

pub fn update(cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::LoadThreads => load_threads(cx),
        Msg::ThreadsLoaded { device, seq, r } => {
            if device != cx.store.device_id || seq != cx.store.talk.threads_seq {
                return Task::none();
            }
            match r {
                Ok(list) => {
                    let empty = list.is_empty();
                    let tasks: Vec<_> = list.into_iter().map(|x| ingest(cx, x)).collect();
                    // a daemon that has not asked the phone yet answers with
                    // nothing and the conversations follow as events: "no
                    // messages" is only true once the phone had a moment
                    let later = if empty {
                        after(Duration::from_secs(4), m(Msg::ThreadsSettled(device))) // ewe-lint: allow — state.svelte.js' 4 s
                    } else {
                        Task::none()
                    };
                    Task::batch(tasks.into_iter().chain([later]))
                }
                Err(e) => {
                    cx.store.talk.threads_ready = true;
                    cx.fail(&e, "Couldn’t read the messages.");
                    Task::none()
                }
            }
        }
        Msg::ThreadsSettled(device) => {
            if device == cx.store.device_id {
                cx.store.talk.threads_ready = true;
            }
            Task::none()
        }
        Msg::LoadContacts => load_contacts(cx),
        Msg::ContactsLoaded { device, seq, r } => {
            if device != cx.store.device_id || seq != cx.store.talk.contacts_seq {
                return Task::none();
            }
            cx.store.talk.contacts = r.unwrap_or_default();
            cx.store.talk.contacts_ready = true;
            Task::none()
        }
        Msg::NeedPhoto(uid) => {
            let device = cx.device_id();
            let key = format!("{device}/{uid}");
            if uid.is_empty() || !cx.store.talk.photo_asked.insert(key) {
                return Task::none();
            }
            let api = cx.api.clone();
            let (d, u) = (device.clone(), uid.clone());
            Task::perform(
                async move {
                    let url = api.contact_photo(&d, &u).await?;
                    Ok(decode_square(&url, AVATAR_PX))
                },
                move |r| {
                    m(Msg::Photo {
                        device: device.clone(),
                        uid: uid.clone(),
                        r,
                    })
                },
            )
        }
        Msg::Photo { device, uid, r } => {
            match r {
                Ok(p) if device == cx.store.device_id => {
                    cx.store.talk.photos.insert(uid, p);
                }
                Ok(_) => {}
                // asked again the next time the face is on screen
                Err(_) => {
                    cx.store.talk.photo_asked.remove(&format!("{device}/{uid}"));
                }
            }
            Task::none()
        }
        Msg::Open(thread) => open_thread(cx, thread),
        Msg::Asked {
            device,
            thread,
            start,
            end,
            r,
        } => {
            if device != cx.store.device_id {
                return Task::none();
            }
            match r {
                Ok(()) => after(
                    Duration::from_secs(8), // ewe-lint: allow — state.svelte.js' 8 s
                    m(Msg::AskTimeout { thread, end, start }),
                ),
                Err(e) => {
                    unask(cx, thread, start, end);
                    cx.fail(&e, "Couldn’t load that conversation.");
                    Task::none()
                }
            }
        }
        Msg::AskTimeout { thread, end, start } => {
            let t = &cx.store.talk;
            if t.loading.get(&thread) == Some(&true) && t.asked.get(&thread) == Some(&end) {
                unask(cx, thread, start, end);
            }
            Task::none()
        }
    }
}

/// Avatars are 32–40 px: photos decoded at twice that.
pub const AVATAR_PX: u32 = 96;

/// `message` event.
pub fn on_message(cx: &mut Cx, msg: &Value) -> Task<Message> {
    match serde_json::from_value::<Sms>(msg.clone()) {
        Ok(s) => ingest(cx, s),
        Err(_) => Task::none(),
    }
}

/// `attachment` event: a file the daemon saved for a message (the talk
/// slice opens the one it asked for — `wanted` — with `open_file`).
pub fn on_attachment(_cx: &mut Cx, _ev: &Value) -> Task<Message> {
    Task::none()
}

/// `threadRemoved` event.
pub fn on_thread_removed(cx: &mut Cx, thread: i64) {
    let t = &mut cx.store.talk;
    t.threads.retain(|x| x.thread != thread);
    t.messages.remove(&thread);
    if t.thread == Some(thread) {
        t.thread = None;
    }
}

/// `threadLoaded` event.
pub fn on_thread_loaded(cx: &mut Cx, thread: i64) {
    cx.store.talk.loading.insert(thread, false);
}

/// The device became usable again (`loadDevice`'s sms part): the threads,
/// and an open conversation whose messages never came is asked again.
pub fn on_usable(cx: &mut Cx) -> Task<Message> {
    let threads = load_threads(cx);
    let reask = match cx.store.talk.thread {
        Some(t) if cx.store.talk.asked.get(&t).copied().unwrap_or(0) == 0 => {
            ask_thread(cx, t, 0, FIRST_LOAD)
        }
        _ => Task::none(),
    };
    Task::batch([threads, reask])
}

#[cfg(test)]
mod tests {
    use super::*;
    use mobile_core::api::{Api, Recorder};

    fn cx() -> Cx {
        let mut cx = Cx::new(Api::fake(Recorder::new()), true);
        cx.store.device_id = "p".into();
        cx
    }

    fn sms(thread: i64, uid: i64, date: i64, kind: i64, body: &str) -> Sms {
        Sms {
            thread,
            uid,
            date,
            kind,
            body: body.into(),
            addresses: vec!["+12025550101".into()],
            ..Sms::default()
        }
    }

    #[test]
    fn ingest_keeps_threads_newest_first_and_messages_oldest_first() {
        let mut cx = cx();
        let _ = ingest(&mut cx, sms(1, 1, 100, 1, "a"));
        let _ = ingest(&mut cx, sms(2, 2, 300, 1, "b"));
        let _ = ingest(&mut cx, sms(1, 3, 50, 1, "older"));
        let _ = ingest(&mut cx, sms(1, 4, 400, 2, "newest"));
        // the same message again replaces itself
        let _ = ingest(&mut cx, sms(1, 4, 400, 2, "newest"));
        let t = &cx.store.talk;
        assert_eq!(
            t.threads.iter().map(|x| x.thread).collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(t.threads[0].body, "newest");
        let bodies: Vec<&str> = t.messages[&1].iter().map(|m| m.body.as_str()).collect();
        assert_eq!(bodies, ["older", "a", "newest"]);
        assert!(t.threads_ready);
        // a message with no thread is not one
        let _ = ingest(&mut cx, sms(-1, 9, 500, 1, "x"));
        assert_eq!(cx.store.talk.threads.len(), 2);
    }

    #[test]
    fn a_sent_message_settles_its_pending_copy_by_the_phones_clock() {
        let mut cx = cx();
        cx.store.talk.pending.push(Pending {
            id: 1,
            thread: Some(1),
            key: addresses_key(&["+1 202 555 0101".to_string()]),
            body: "ok".into(),
            after: 1000,
            state: "sending".into(),
            ..Pending::default()
        });
        // an older "ok" (before the thread's newest when it was sent): stays
        let _ = ingest(&mut cx, sms(1, 5, 900, 2, "ok"));
        assert_eq!(cx.store.talk.pending.len(), 1);
        // the phone's report of it: settled
        let _ = ingest(&mut cx, sms(1, 6, 1100, 2, " ok "));
        assert!(cx.store.talk.pending.is_empty());
    }

    #[test]
    fn spellings_of_one_number_are_one_thread() {
        assert_eq!(
            addresses_key(&["+1 202 555 0101".into(), "(202) 555-0102".into()]),
            addresses_key(&["+12025550102".into(), "202 555 0101".into()])
        );
    }
}
