//! The phone's storage, files received, sharing (state.svelte.js' "the
//! phone's storage" and "sharing").
//!
//! Phase 1 holds what the Phone page's tiles need: `loadStorage`,
//! `openStorage` (busy-guarded), `chooseAndSendFiles`, and the `received`
//! and `storage` events. **The files + media slice** adds `closeStorage`,
//! `sendFiles` (a drop: `cx.api.offer(paths)` first, as the Tauri build's
//! DragDrop handler did), `sendText`, `dial`, `copyText` here, and the Files
//! page and the window's drop veil.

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
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// `loadStorage()`.
    Load,
    Loaded {
        device: String,
        r: Result<Value, String>,
    },
    /// `openStorage()`.
    Open,
    Opened {
        device: String,
        r: Result<String, String>,
    },
    /// `chooseAndSendFiles()`: ewe's file picker, then send.
    Pick,
    Picked(Result<usize, String>),
    /// Files dropped on the window (`sendFiles(paths)`): offered to the back
    /// end first, as the Tauri build's DragDrop handler did — `share_files`
    /// sends only what was offered.
    Dropped(Vec<std::path::PathBuf>),
    Sent(Result<usize, String>),
}

fn m(msg: Msg) -> Message {
    Message::Store(super::StoreMsg::Files(msg))
}

/// `loadStorage()`.
pub fn load(cx: &mut Cx) -> Task<Message> {
    let device = cx.device_id();
    let api = cx.api.clone();
    let d = device.clone();
    Task::perform(async move { api.storage_state(&d).await }, move |r| {
        m(Msg::Loaded {
            device: device.clone(),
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

pub fn update(cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Load => load(cx),
        Msg::Loaded { device, r } => {
            // a failed look: the page keeps what it had
            if let (true, Ok(s)) = (device == cx.store.device_id, r) {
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
            if device == cx.store.device_id {
                cx.store.files.storage.busy = false;
            }
            match r {
                Ok(_) => {
                    if device == cx.store.device_id {
                        cx.store.files.storage.mounted = true;
                    }
                }
                Err(e) => cx.fail(&e, "Couldn’t open the phone’s storage."),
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
}
