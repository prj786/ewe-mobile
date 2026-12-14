//! Messages and contacts (state.svelte.js' "messages" and "contacts").
//!
//! The threads (`loadThreads`, `ingest`, `settle`), a thread opened
//! (`openThread`, `askThread` + its 8 s give-up, `loadEarlier`,
//! `closeThread`), a new message to people who have no thread yet
//! (`startMessage`, `compose`), sending (`sendMessage`: a message is
//! "Sending…" at once, "not confirmed yet" after 30 s without the phone's
//! report, "Not sent" on a refusal — Try again, Discard, Hide), the
//! attachments (`openAttachment`: fetched, then opened when the daemon has
//! saved the one asked for — `wanted`; the thumbnails decoded off the UI
//! thread), the address book (`loadContacts`, `syncContacts`) and its photos
//! (`needPhoto`), and what both pages do with a number (`dial`, `copyText`)
//! or a link (`openLink`).
//!
//! **Privacy**: what the phone holds — words, names, numbers, links,
//! pictures — lives here, in memory, while the window is open, and is
//! dropped with the device (`Store::reset_device`). It never reaches a log:
//! every type here that carries it prints only what identifies it under
//! `{:?}`, and the messages that carry it wrap it in [`Private`].
//!
//! Every answer carries the device it was asked for (a phone chosen
//! meanwhile drops it); the reads that can be asked again carry a sequence
//! number too, and a send carries its pending copy's id and attempt.

pub mod text;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

use ewe::prelude::*;
use serde::Deserialize;
use serde_json::Value;

use crate::app::Message;
use crate::cx::{Cx, Said, after};
use crate::format::{base_name, number_key};
use crate::pic::{Pic, decode, decode_square};

/// Messages asked for when a thread opens.
pub const FIRST_LOAD: i32 = 40;
/// … and with each "Show earlier messages".
pub const MORE: i32 = 60;

/// The phone reports a sent message within seconds; after this it says so.
const UNCONFIRMED: Duration = Duration::from_secs(30); // ewe-lint: allow — state.svelte.js' 30 s
/// A thread the phone never says it loaded stops spinning after this.
const ASK_LIMIT: Duration = Duration::from_secs(8); // ewe-lint: allow — state.svelte.js' 8 s
/// An empty answer is "no messages" only after this.
const SETTLE_EMPTY: Duration = Duration::from_secs(4); // ewe-lint: allow — state.svelte.js' 4 s

/// A picture in a message is decoded at most this many pixels on its longer
/// side (`.bubble__media img`: at most the bubble's 560 px, 240 tall).
pub const THUMB_PX: u32 = 560;

pub use super::Private;

/// An attachment of a message.
#[derive(Clone, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Attachment {
    pub part: i64,
    pub mime: String,
    /// a `data:` URL thumbnail, "" for none
    pub thumb: String,
    pub uid: String,
}

/// Privacy: the picture never reaches a `{:?}`.
impl std::fmt::Debug for Attachment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Attachment")
            .field("part", &self.part)
            .field("uid", &self.uid)
            .field("mime", &self.mime)
            .finish_non_exhaustive()
    }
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

impl Sms {
    /// Sent from the phone (`m.type !== 1`).
    pub fn mine(&self) -> bool {
        self.kind != 1
    }
}

/// A phone number of a contact.
#[derive(Clone, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Number {
    pub number: String,
    pub kind: String,
}

/// Privacy: the number never reaches a `{:?}`.
impl std::fmt::Debug for Number {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Number")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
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

/// Where a message sent from here is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sending {
    /// handed (or being handed) to the phone, its report not in yet
    #[default]
    Sending,
    /// handed over 30 s ago and never reported
    Unconfirmed,
    /// the phone (or the link) refused it
    Failed,
}

/// A message sent from here, not yet confirmed by the phone.
#[derive(Clone, Default, PartialEq)]
pub struct Pending {
    pub id: u64,
    pub thread: Option<i64>,
    pub key: String,
    pub addresses: Vec<String>,
    pub body: String,
    /// how new the thread was, by the phone's clock, when this was sent
    pub after: i64,
    pub date: i64,
    pub state: Sending,
    pub error: String,
    /// which try this is (an older try's timer changes nothing)
    pub attempt: u32,
    /// the back end has not answered this try yet (the composer is busy)
    pub handing: bool,
}

/// Privacy: what the phone holds (words, names, numbers) never reaches a log or a `{:?}` — only what identifies the item.
impl std::fmt::Debug for Pending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pending")
            .field("id", &self.id)
            .field("state", &self.state)
            .field("attempt", &self.attempt)
            .finish_non_exhaustive()
    }
}

/// The talk part of the reading.
#[derive(Default)]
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
    pub pending_seq: u64,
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
    /// a message's pictures, decoded ([`thumb_key`] → the picture)
    pub thumbs: HashMap<String, Option<Pic>>,
    pub thumb_asked: BTreeSet<String>,
    /// attachments asked for by a click (their uids): opened when the
    /// daemon has saved them
    pub wanted: Vec<String>,
    /// attachments whose `attachment_fetch` is out (a second click on one
    /// sends nothing)
    pub fetching: Vec<String>,
    /// "Ask the phone for its contacts again" is out
    pub syncing: bool,
    /// the newest reads asked (older answers are dropped)
    pub threads_seq: u64,
    pub contacts_seq: u64,
}

/// Privacy: counts and ids only.
impl std::fmt::Debug for Talk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Talk")
            .field("threads", &self.threads.len())
            .field("threads_ready", &self.threads_ready)
            .field("thread", &self.thread)
            .field("compose", &self.compose.as_ref().map(Vec::len))
            .field("pending", &self.pending)
            .field("contacts", &self.contacts.len())
            .field("contacts_ready", &self.contacts_ready)
            .field("wanted", &self.wanted.len())
            .finish_non_exhaustive()
    }
}

impl Talk {
    /// `view.addresses(thread)`: who a thread is with.
    pub fn addresses_of(&self, thread: Option<i64>) -> Vec<String> {
        thread
            .and_then(|th| self.threads.iter().find(|t| t.thread == th))
            .map(|t| t.addresses.clone())
            .unwrap_or_default()
    }

    /// `view.threadFor(addresses)`: the thread with exactly these people.
    pub fn thread_for(&self, addresses: &[String]) -> Option<i64> {
        let key = addresses_key(addresses);
        if key.is_empty() {
            return None;
        }
        self.threads
            .iter()
            .find(|t| addresses_key(&t.addresses) == key)
            .map(|t| t.thread)
    }

    /// `view.hasEarlier(thread)`: may there be older messages on the phone
    /// than the ones shown?
    pub fn has_earlier(&self, thread: i64) -> bool {
        let have = self.messages.get(&thread).map_or(0, Vec::len);
        let asked = self.asked.get(&thread).copied().unwrap_or(0).max(0) as usize;
        !self.is_loading(thread) && have >= asked && have > 0
    }

    pub fn is_loading(&self, thread: i64) -> bool {
        self.loading.get(&thread).copied().unwrap_or(false)
    }

    /// `view.pendingFor(thread, compose)`: what was sent from here into the
    /// open thread (or the new message).
    pub fn pending_shown(&self) -> Vec<&Pending> {
        let key = self.compose.as_ref().map(|c| addresses_key(c));
        self.pending
            .iter()
            .filter(|p| {
                (self.thread.is_some() && p.thread == self.thread)
                    || key.as_ref().is_some_and(|k| !k.is_empty() && *k == p.key)
            })
            .collect()
    }

    pub fn pending_mut(&mut self, id: u64) -> Option<&mut Pending> {
        self.pending.iter_mut().find(|p| p.id == id)
    }
}

/// Which picture of which message: `<uid>:<date>:<n>`.
pub fn thumb_key(m: &Sms, n: usize) -> String {
    format!("{}:{}:{n}", m.uid, m.date)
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
    /// `closeThread()`.
    Close,
    /// `loadEarlier(thread)`.
    Earlier(i64),
    /// `askThread`'s call answered.
    Asked {
        device: String,
        thread: i64,
        start: i32,
        end: i32,
        r: Result<(), String>,
    },
    /// 8 s after an ask: a phone that never answered must not spin forever.
    AskTimeout {
        device: String,
        thread: i64,
        end: i32,
        start: i32,
    },
    /// `startMessage(addresses)`: their thread, or a new message.
    Start(Private<Vec<String>>),
    /// The back end took (or refused) a send.
    Handed {
        device: String,
        id: u64,
        attempt: u32,
        r: Result<(), String>,
    },
    /// 30 s after a send was handed over.
    Unconfirmed {
        device: String,
        id: u64,
        attempt: u32,
    },
    /// "Try again" on a message that was not sent.
    Retry(u64),
    /// "Discard", "Hide".
    Drop(u64),
    /// A picture or a file in a message, clicked.
    Attachment(Attachment),
    AttachmentAsked {
        device: String,
        uid: String,
        r: Result<(), String>,
    },
    FileOpened(Result<(), String>),
    /// The pictures of a thread's messages, decoded.
    NeedThumbs(i64),
    Thumb {
        device: String,
        key: String,
        pic: Option<Pic>,
    },
    /// "Ask the phone for its contacts again".
    SyncContacts,
    ContactsSynced {
        device: String,
        r: Result<(), String>,
    },
    /// "Call on the phone".
    Dial(Private<String>),
    Dialed {
        name: Private<String>,
        r: Result<(), String>,
    },
    /// "Copy number", "Copy address": the words, the toast.
    Copy(Private<String>, &'static str),
    /// A link in a message.
    Link(Private<String>),
    LinkOpened(Result<(), String>),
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
///
/// Ours when it says the same, to the same people, and is newer than the
/// thread was when we sent — measured on the phone's clock alone, so a
/// phone that is minutes off still settles, and an older message that
/// happens to say the same ("ok") never does.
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

/// `startMessage(addresses)`: write to these numbers — their thread when
/// there is one, else a new message (Messages shows it).
pub fn start_message(cx: &mut Cx, addresses: &[String]) -> Task<Message> {
    let list: Vec<String> = addresses
        .iter()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .collect();
    if list.is_empty() {
        return Task::none();
    }
    cx.store.route = crate::pages::Route::Messages;
    match cx.store.talk.thread_for(&list) {
        Some(t) => open_thread(cx, t),
        None => {
            cx.store.talk.thread = None;
            cx.store.talk.compose = Some(list);
            Task::none()
        }
    }
}

/// `sendMessage(text)`: into the open thread (or the new message). The
/// message is in the thread from here on — "Sending…", or "Not sent" with
/// Try again — so the box does not get the words back as well. `None` when
/// there is nothing to send or no one to send it to (the box keeps them).
pub fn send_message(cx: &mut Cx, text: &str) -> Option<(u64, Task<Message>)> {
    let body = text.trim().to_string();
    if body.is_empty() {
        return None;
    }
    let t = &cx.store.talk;
    let (thread, addresses) = match &t.compose {
        Some(c) => (t.thread_for(c), c.clone()),
        None => (t.thread, t.addresses_of(t.thread)),
    };
    if thread.is_none() && addresses.is_empty() {
        return None;
    }
    let after = thread
        .and_then(|th| t.threads.iter().find(|x| x.thread == th))
        .map_or(0, |x| x.date);
    let t = &mut cx.store.talk;
    t.pending_seq += 1;
    let id = t.pending_seq;
    t.pending.push(Pending {
        id,
        thread,
        key: addresses_key(&addresses),
        addresses,
        body,
        after,
        date: crate::format::now_ms(cx.demo),
        state: Sending::Sending,
        error: String::new(),
        attempt: 1,
        handing: true,
    });
    Some((id, hand(cx, id)))
}

/// Hand a pending message to the phone (`hand(id)`).
fn hand(cx: &mut Cx, id: u64) -> Task<Message> {
    let Some(p) = cx.store.talk.pending.iter().find(|p| p.id == id) else {
        return Task::none();
    };
    let (thread, addresses, body, attempt) =
        (p.thread, p.addresses.clone(), p.body.clone(), p.attempt);
    let api = cx.api.clone();
    let device = cx.device_id();
    let d = device.clone();
    Task::perform(
        async move { api.send_message(&d, thread, &addresses, &body).await },
        move |r| {
            m(Msg::Handed {
                device: device.clone(),
                id,
                attempt,
                r,
            })
        },
    )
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
                        after(SETTLE_EMPTY, m(Msg::ThreadsSettled(device)))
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
        Msg::Close => {
            cx.store.talk.thread = None;
            cx.store.talk.compose = None;
            Task::none()
        }
        Msg::Earlier(thread) => {
            // one ask at a time; not while the phone is out of reach
            if !cx.store.usable() || cx.store.talk.is_loading(thread) {
                return Task::none();
            }
            let from = cx.store.talk.asked.get(&thread).copied().unwrap_or(0);
            ask_thread(cx, thread, from, from + MORE)
        }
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
                    ASK_LIMIT,
                    m(Msg::AskTimeout {
                        device,
                        thread,
                        end,
                        start,
                    }),
                ),
                Err(e) => {
                    unask(cx, thread, start, end);
                    cx.fail(&e, "Couldn’t load that conversation.");
                    Task::none()
                }
            }
        }
        Msg::AskTimeout {
            device,
            thread,
            end,
            start,
        } => {
            let t = &cx.store.talk;
            if device == cx.store.device_id
                && t.is_loading(thread)
                && t.asked.get(&thread) == Some(&end)
            {
                unask(cx, thread, start, end);
            }
            Task::none()
        }
        Msg::Start(Private(addresses)) => start_message(cx, &addresses),
        Msg::Handed {
            device,
            id,
            attempt,
            r,
        } => {
            if device != cx.store.device_id {
                return Task::none();
            }
            let Some(p) = cx.store.talk.pending_mut(id) else {
                // settled meanwhile (the report came first), or dropped
                return Task::none();
            };
            if p.attempt != attempt {
                return Task::none();
            }
            p.handing = false;
            match r {
                Ok(()) => after(
                    UNCONFIRMED,
                    m(Msg::Unconfirmed {
                        device,
                        id,
                        attempt,
                    }),
                ),
                Err(e) => {
                    p.state = Sending::Failed;
                    p.error = e.trim().to_string();
                    Task::none()
                }
            }
        }
        Msg::Unconfirmed {
            device,
            id,
            attempt,
        } => {
            if device == cx.store.device_id
                && let Some(p) = cx.store.talk.pending_mut(id)
                && p.attempt == attempt
                && p.state == Sending::Sending
            {
                p.state = Sending::Unconfirmed;
            }
            Task::none()
        }
        Msg::Retry(id) => {
            // out of reach: nothing to hand it to (the button is off then)
            if !cx.store.usable() {
                return Task::none();
            }
            let now = crate::format::now_ms(cx.demo);
            let Some(p) = cx.store.talk.pending_mut(id) else {
                return Task::none();
            };
            // one try at a time: a second click while it is out sends nothing
            if p.handing || p.state != Sending::Failed {
                return Task::none();
            }
            p.state = Sending::Sending;
            p.error.clear();
            p.date = now;
            p.attempt += 1;
            p.handing = true;
            hand(cx, id)
        }
        Msg::Drop(id) => {
            cx.store.talk.pending.retain(|p| p.id != id);
            Task::none()
        }
        Msg::Attachment(a) => {
            if a.uid.is_empty() || !cx.store.usable() {
                return Task::none();
            }
            let t = &mut cx.store.talk;
            // one fetch of an attachment at a time
            if t.fetching.contains(&a.uid) {
                return Task::none();
            }
            t.fetching.push(a.uid.clone());
            if !t.wanted.contains(&a.uid) {
                t.wanted.push(a.uid.clone());
            }
            cx.toast("Getting the file from the phone…", Said::Info);
            let api = cx.api.clone();
            let device = cx.device_id();
            let d = device.clone();
            let uid = a.uid.clone();
            Task::perform(
                async move { api.attachment_fetch(&d, a.part, &a.uid).await },
                move |r| {
                    m(Msg::AttachmentAsked {
                        device: device.clone(),
                        uid: uid.clone(),
                        r,
                    })
                },
            )
        }
        Msg::AttachmentAsked { device, uid, r } => {
            if device == cx.store.device_id {
                cx.store.talk.fetching.retain(|u| *u != uid);
            }
            if let (Err(e), true) = (r, device == cx.store.device_id) {
                cx.store.talk.wanted.retain(|u| *u != uid);
                cx.fail(&e, "Couldn’t get that file from the phone.");
            }
            Task::none()
        }
        Msg::FileOpened(r) => {
            if let Err(e) = r {
                cx.fail(&e, "Couldn’t open that file.");
            }
            Task::none()
        }
        Msg::NeedThumbs(thread) => {
            let device = cx.device_id();
            let t = &mut cx.store.talk;
            let mut jobs = Vec::new();
            for msg in t.messages.get(&thread).into_iter().flatten() {
                for (n, a) in msg.attachments.iter().enumerate() {
                    let key = thumb_key(msg, n);
                    if a.thumb.is_empty() || t.thumb_asked.contains(&key) {
                        continue;
                    }
                    t.thumb_asked.insert(key.clone());
                    jobs.push((key, a.thumb.clone()));
                }
            }
            Task::batch(jobs.into_iter().map(|(key, url)| {
                let device = device.clone();
                Task::perform(async move { decode(&url, THUMB_PX) }, move |pic| {
                    m(Msg::Thumb {
                        device: device.clone(),
                        key: key.clone(),
                        pic,
                    })
                })
            }))
        }
        Msg::Thumb { device, key, pic } => {
            if device == cx.store.device_id {
                cx.store.talk.thumbs.insert(key, pic);
            }
            Task::none()
        }
        Msg::SyncContacts => {
            if cx.store.talk.syncing || !cx.store.usable() {
                return Task::none();
            }
            cx.store.talk.syncing = true;
            let api = cx.api.clone();
            let device = cx.device_id();
            let d = device.clone();
            Task::perform(async move { api.contacts_sync(&d).await }, move |r| {
                m(Msg::ContactsSynced {
                    device: device.clone(),
                    r,
                })
            })
        }
        Msg::ContactsSynced { device, r } => {
            if device != cx.store.device_id {
                return Task::none();
            }
            cx.store.talk.syncing = false;
            match r {
                Ok(()) => cx.toast("Asked the phone for its contacts", Said::Info),
                Err(e) => cx.fail(&e, "Couldn’t reach the phone’s contacts."),
            }
            Task::none()
        }
        Msg::Dial(Private(number)) => {
            if number.trim().is_empty() || !cx.store.usable() {
                return Task::none();
            }
            let name = cx.store.name_of(&number);
            let api = cx.api.clone();
            let device = cx.device_id();
            Task::perform(async move { api.dial(&device, &number).await }, move |r| {
                m(Msg::Dialed {
                    name: Private(name.clone()),
                    r,
                })
            })
        }
        Msg::Dialed { name, r } => {
            match r {
                Ok(()) => cx.toast(
                    format!("**{}** is ready in the phone’s dialler", name.0),
                    Said::Success,
                ),
                Err(e) => cx.fail(&e, "Couldn’t open the phone’s dialler."),
            }
            Task::none()
        }
        Msg::Copy(Private(words), what) => {
            cx.toast(what, Said::Success);
            ewe::iced::clipboard::write(words)
        }
        Msg::Link(Private(url)) => {
            let api = cx.api.clone();
            Task::perform(async move { api.open_link(&url).await }, |r| {
                m(Msg::LinkOpened(r))
            })
        }
        Msg::LinkOpened(r) => {
            if let Err(e) = r {
                cx.fail(&e, "Couldn’t open that link.");
            }
            Task::none()
        }
    }
}

/// Avatars are 32–96 px: photos decoded at that.
pub const AVATAR_PX: u32 = 96;

/// `message` event.
pub fn on_message(cx: &mut Cx, msg: &Value) -> Task<Message> {
    match serde_json::from_value::<Sms>(msg.clone()) {
        Ok(s) => ingest(cx, s),
        Err(_) => Task::none(),
    }
}

/// `attachment` event: a file the daemon saved for a message. The one asked
/// for (`wanted`) opens: the daemon names the file after the attachment's
/// unique id — the event's `name`, or the file's name starting with it.
pub fn on_attachment(cx: &mut Cx, ev: &Value) -> Task<Message> {
    let path = ev["path"].as_str().unwrap_or("");
    if path.is_empty() {
        return Task::none();
    }
    let name = ev["name"].as_str().unwrap_or("");
    let file = base_name(path);
    let t = &mut cx.store.talk;
    // only the one asked for: the daemon names the file after the
    // attachment's uid (another requester's attachment never opens here —
    // 0.2.x's "the only one wanted" fallback is gone, review 3)
    let Some(at) = t
        .wanted
        .iter()
        .position(|u| !u.is_empty() && (u == name || file.starts_with(u.as_str())))
    else {
        return Task::none();
    };
    t.wanted.remove(at);
    let api = cx.api.clone();
    let path = path.to_string();
    Task::perform(async move { api.open_file(&path, false).await }, |r| {
        m(Msg::FileOpened(r))
    })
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

    #[test]
    fn a_new_message_to_someone_with_a_thread_opens_it() {
        let mut cx = cx();
        let _ = ingest(&mut cx, sms(7, 1, 100, 1, "hi"));
        let _ = start_message(&mut cx, &["(202) 555-0101".into()]);
        assert_eq!(cx.store.talk.thread, Some(7));
        assert!(cx.store.talk.compose.is_none());
        assert_eq!(cx.store.route, crate::pages::Route::Messages);
        // nobody's thread yet: a new message
        let _ = start_message(&mut cx, &[" +1 202 555 0199 ".into(), " ".into()]);
        assert_eq!(cx.store.talk.thread, None);
        assert_eq!(
            cx.store.talk.compose.as_deref(),
            Some(&["+1 202 555 0199".to_string()][..])
        );
        // its first message, reported: the thread it became opens
        cx.store.talk.pending.clear();
        let mut first = sms(8, 2, 200, 2, "hello");
        first.addresses = vec!["+12025550199".into()];
        let _ = ingest(&mut cx, first);
        assert_eq!(cx.store.talk.thread, Some(8));
        assert!(cx.store.talk.compose.is_none());
    }

    #[test]
    fn earlier_messages_may_be_there_only_when_all_asked_for_came() {
        let mut cx = cx();
        for uid in 0..3 {
            let _ = ingest(&mut cx, sms(1, uid, 100 + uid, 1, "x"));
        }
        let t = &mut cx.store.talk;
        t.asked.insert(1, 40);
        assert!(!t.has_earlier(1), "fewer came than were asked for");
        t.asked.insert(1, 3);
        assert!(t.has_earlier(1));
        t.loading.insert(1, true);
        assert!(!t.has_earlier(1), "not while they come");
        assert!(!t.has_earlier(2), "an empty thread has none");
    }

    #[test]
    fn nothing_private_in_a_debug_print() {
        let mut cx = cx();
        let mut s = sms(1, 1, 100, 1, "the gate code is 4812");
        s.attachments.push(Attachment {
            part: 7,
            mime: "image/jpeg".into(),
            thumb: "data:image/jpeg;base64,c2VjcmV0".into(),
            uid: "PART_7".into(),
        });
        let _ = ingest(&mut cx, s);
        cx.store.talk.compose = Some(vec!["+1 202 555 0199".into()]);
        cx.store.talk.contacts.push(Contact {
            uid: "c1".into(),
            name: "Nino Abashidze".into(),
            phones: vec![Number {
                number: "+1 202 555 0101".into(),
                kind: "mobile".into(),
            }],
            ..Contact::default()
        });
        let printed = format!(
            "{:?} {:?} {:?} {:?}",
            cx.store.talk,
            cx.store.talk.messages,
            cx.store.talk.contacts[0].phones,
            Msg::Dial(Private("+1 202 555 0101".into()))
        );
        for secret in ["gate code", "c2VjcmV0", "202 555", "Nino"] {
            assert!(!printed.contains(secret), "{secret} in {printed}");
        }
    }
}
