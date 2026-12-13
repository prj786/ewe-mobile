//! The phone's storage, files received, sharing (state.svelte.js' "the
//! phone's storage" and "sharing").
//!
//! `loadStorage` (numbered: an answer older than an open, a close or a
//! `storage` event is dropped), `openStorage` (busy-guarded: a mount can take
//! 45 s), `closeStorage`, `chooseAndSendFiles` (ewe's file picker in the back
//! end, one at a time), `sendFiles` (files dropped on the window:
//! `cx.api.offer(paths)` first, as the Tauri build's DragDrop handler did),
//! `sendText`'s words ([`text_sent`]: the Files page holds the line and its
//! busy flag), `dial`, and the `received` and `storage` events.
//! (`copyText` is the talk slice's: `docs/MOBILE-LIBEWE.md`, "Phase 2".)

use ewe::prelude::*;
use serde_json::Value;

use crate::app::Message;
use crate::cx::{Cx, Said};

/// `app.storage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Storage {
    pub mounted: bool,
    pub sshfs: bool,
    pub busy: bool,
}

impl Default for Storage {
    fn default() -> Self {
        Storage {
            mounted: false,
            sshfs: true,
            busy: false,
        }
    }
}

/// A file the phone sent while the window was open.
#[derive(Clone, PartialEq, Eq)]
pub struct Received {
    pub path: String,
    /// ms
    pub at: i64,
    pub device: String,
}

/// Privacy: what the phone holds (words, names, numbers) never reaches a log or a `{:?}` — only what identifies the item.
impl std::fmt::Debug for Received {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Received")
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
pub struct Files {
    pub storage: Storage,
    /// newest first, at most 50 (not dropped with the device)
    pub received: Vec<Received>,
    pub sending: bool,
    /// `loadStorage`'s number: an open, a close or a `storage` event moves it
    /// on, so a look asked before them never lands after them.
    pub storage_seq: u64,
    /// Disconnect is under way.
    pub closing: bool,
}

#[derive(Clone)]
pub enum Msg {
    /// `loadStorage()`.
    Load,
    Loaded {
        device: String,
        seq: u64,
        r: Result<Value, String>,
    },
    /// `openStorage()`.
    Open,
    Opened {
        device: String,
        r: Result<String, String>,
    },
    /// `closeStorage()`.
    Close,
    Closed {
        device: String,
        r: Result<(), String>,
    },
    /// `chooseAndSendFiles()`: ewe's file picker, then send.
    Pick,
    Picked(Result<usize, String>),
    /// Files dropped on the window (`sendFiles(paths)`): offered to the back
    /// end first, as the Tauri build's DragDrop handler did — `share_files`
    /// sends only what was offered.
    Dropped(Vec<std::path::PathBuf>),
    Sent(Result<usize, String>),
    /// `dial(number)`: the number ready in the phone's dialler.
    Dial(String),
    Dialled {
        number: String,
        r: Result<(), String>,
    },
}

/// Privacy: a number dialled, the files dropped and the paths received never
/// reach a log — the variant and what identifies the answer only.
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
            Msg::Open => f.write_str("Open"),
            Msg::Opened { device, r } => f
                .debug_struct("Opened")
                .field("device", device)
                .field("ok", &r.is_ok())
                .finish(),
            Msg::Close => f.write_str("Close"),
            Msg::Closed { device, r } => f
                .debug_struct("Closed")
                .field("device", device)
                .field("ok", &r.is_ok())
                .finish(),
            Msg::Pick => f.write_str("Pick"),
            Msg::Picked(r) => f.debug_tuple("Picked").field(&r.is_ok()).finish(),
            Msg::Dropped(p) => f.debug_tuple("Dropped").field(&p.len()).finish(),
            Msg::Sent(r) => f.debug_tuple("Sent").field(&r.is_ok()).finish(),
            Msg::Dial(_) => f.write_str("Dial"),
            Msg::Dialled { r, .. } => f
                .debug_struct("Dialled")
                .field("ok", &r.is_ok())
                .finish_non_exhaustive(),
        }
    }
}

fn m(msg: Msg) -> Message {
    Message::Store(super::StoreMsg::Files(msg))
}

/// `loadStorage()`.
pub fn load(cx: &mut Cx) -> Task<Message> {
    let device = cx.device_id();
    cx.store.files.storage_seq += 1;
    let seq = cx.store.files.storage_seq;
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(async move { api.storage_state(&d).await }, move |r| {
        m(Msg::Loaded {
            device: device.clone(),
            seq,
            r,
        })
    })
}

/// "Sending 1 file to the phone…"
pub fn sending_word(n: usize) -> String {
    if n == 1 {
        "Sending 1 file to the phone…".into()
    } else {
        format!("Sending {n} files to the phone…")
    }
}

/// `sendText(text)`'s answer as a toast: whether it went (the Files page
/// clears its line then).
pub fn text_sent(cx: &mut Cx, r: &Result<String, String>) -> bool {
    match r {
        Ok(kind) => {
            cx.toast(
                if kind == "link" {
                    "Link opened on the phone"
                } else {
                    "Text sent to the phone’s clipboard"
                },
                Said::Success,
            );
            true
        }
        Err(e) => {
            cx.fail(e, "Couldn’t send that.");
            false
        }
    }
}

/// The storage changed by an action or an event: older looks are stale.
fn settled(cx: &mut Cx) {
    cx.store.files.storage_seq += 1;
}

pub fn update(cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Load => load(cx),
        Msg::Loaded { device, seq, r } => {
            // a failed look: the page keeps what it had
            if let (true, Ok(s)) = (
                device == cx.store.device_id && seq == cx.store.files.storage_seq,
                r,
            ) {
                let st = &mut cx.store.files.storage;
                st.mounted = s["mounted"].as_bool().unwrap_or(false);
                st.sshfs = s["sshfs"].as_bool().unwrap_or(false);
            }
            Task::none()
        }
        Msg::Open => {
            if cx.store.files.storage.busy {
                return Task::none();
            }
            cx.store.files.storage.busy = true;
            let api = cx.api.clone();
            let device = cx.device_id();
            let d = device.clone();
            Task::perform(async move { api.storage_open(&d).await }, move |r| {
                m(Msg::Opened {
                    device: device.clone(),
                    r,
                })
            })
        }
        Msg::Opened { device, r } => {
            let mine = device == cx.store.device_id;
            if mine {
                cx.store.files.storage.busy = false;
            }
            match r {
                Ok(_) => {
                    if mine {
                        cx.store.files.storage.mounted = true;
                        settled(cx);
                    }
                }
                Err(e) => cx.fail(&e, "Couldn’t open the phone’s storage."),
            }
            Task::none()
        }
        Msg::Close => {
            if cx.store.files.closing {
                return Task::none();
            }
            cx.store.files.closing = true;
            let api = cx.api.clone();
            let device = cx.device_id();
            let d = device.clone();
            Task::perform(async move { api.storage_close(&d).await }, move |r| {
                m(Msg::Closed {
                    device: device.clone(),
                    r,
                })
            })
        }
        Msg::Closed { device, r } => {
            let mine = device == cx.store.device_id;
            if mine {
                cx.store.files.closing = false;
            }
            match r {
                Ok(()) => {
                    if mine {
                        cx.store.files.storage.mounted = false;
                        settled(cx);
                    }
                    cx.toast("The phone’s storage is disconnected", Said::Info);
                }
                Err(e) => cx.fail(&e, "Couldn’t disconnect the phone’s storage."),
            }
            Task::none()
        }
        Msg::Pick => {
            if cx.store.files.sending {
                return Task::none();
            }
            cx.store.files.sending = true;
            let api = cx.api.clone();
            let device = cx.device_id();
            Task::perform(async move { api.share_pick(&device).await }, |r| {
                m(Msg::Picked(r))
            })
        }
        Msg::Picked(r) => {
            cx.store.files.sending = false;
            match r {
                Ok(n) if n > 0 => cx.toast(sending_word(n), Said::Success),
                Ok(_) => {}
                Err(e) => cx.fail(&e, "Couldn’t send those files."),
            }
            Task::none()
        }
        Msg::Dropped(paths) => {
            // App.svelte took a drop only while `dropping`: the phone in
            // use and in reach, sharing allowed
            if paths.is_empty() || !cx.store.usable() || !cx.store.can(&["share"]) {
                return Task::none();
            }
            cx.api.offer(&paths);
            let list: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
            let api = cx.api.clone();
            let device = cx.device_id();
            Task::perform(async move { api.share_files(&device, &list).await }, |r| {
                m(Msg::Sent(r))
            })
        }
        Msg::Sent(Ok(n)) => {
            cx.toast(sending_word(n), Said::Success);
            Task::none()
        }
        Msg::Sent(Err(e)) => {
            cx.fail(&e, "Couldn’t send those files.");
            Task::none()
        }
        Msg::Dial(number) => {
            let api = cx.api.clone();
            let device = cx.device_id();
            Task::perform(
                {
                    let number = number.clone();
                    async move { api.dial(&device, &number).await }
                },
                move |r| {
                    m(Msg::Dialled {
                        number: number.clone(),
                        r,
                    })
                },
            )
        }
        Msg::Dialled { number, r } => {
            match r {
                Ok(()) => {
                    let who = cx.store.name_of(&number);
                    cx.toast(
                        format!("**{who}** is ready in the phone’s dialler"),
                        Said::Success,
                    );
                }
                Err(e) => cx.fail(&e, "Couldn’t open the phone’s dialler."),
            }
            Task::none()
        }
    }
}

/// `received` event: a file the phone sent (the back end checked it was
/// just written).
pub fn on_received(cx: &mut Cx, path: &str, device: &str) {
    if path.is_empty() {
        return;
    }
    let r = &mut cx.store.files.received;
    r.insert(
        0,
        Received {
            path: path.to_string(),
            at: crate::format::now_ms(cx.demo),
            device: device.to_string(),
        },
    );
    r.truncate(50);
}

/// `storage` event.
pub fn on_storage(cx: &mut Cx, mounted: bool) {
    cx.store.files.storage.mounted = mounted;
    settled(cx);
}
