//! mobile-core — ewe Mobile's back end, with no UI toolkit in it. The app on
//! libewe (`app/`) builds on it, as the Tauri build did until 0.3.0-beta (the
//! tag `tauri-final`; `docs/MOBILE-LIBEWE.md`).
//!
//! - [`bus`] — the session bus and the plumbing every KDE Connect call goes
//!   through; [`kdc`] — every command the window runs against kdeconnectd;
//!   [`events`] — the daemon's signals as `{ kind, device, … }` events.
//! - [`contacts`] — the vCards the daemon caches.
//! - [`apps`], [`runcommand`] — the phone's apps (C1/C2), the launcher
//!   entries (C4), the runcommand entry; [`adb`], [`screen`] — the debugging
//!   link, scrcpy's windows, the Screen and Apps pages' commands and the C3
//!   verbs; [`clip`] — the clipboard both ways (C9); [`send`], [`watch`] —
//!   `--send`/`--send-text` (C7) and Watch here both ways (C8).
//! - [`api`] — the Svelte page's `src/lib/api.js` as typed methods over one
//!   `invoke`, real ([`api::Backend`]: what the Tauri build kept as managed
//!   state) or fake.
//! - [`launch`] — the command line: `--page`, the headless verbs.
//! - [`tools`], [`rt`]. A panic's journal line is libewe's (under the app id).
//!
//! Every command that took Tauri's `State<'_, T>` takes `&T`; events go to a
//! callback ([`events::Emit`]); background work runs on the caller's tokio
//! runtime or the crate's own ([`rt`]).

pub mod adb;
pub mod api;
pub mod apps;
pub mod bus;
pub mod clip;
pub mod contacts;
pub mod events;
pub mod kdc;
pub mod launch;
pub mod rt;
pub mod runcommand;
pub mod screen;
pub mod send;
pub mod tools;
pub mod watch;
