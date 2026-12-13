//! mobile-core — ewe Mobile's back end, with no UI toolkit in it. The Tauri
//! app (`src-tauri`, until the switch) and the libewe app (`app/`) build on
//! it (`docs/MOBILE-LIBEWE.md`).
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
//! - [`api`] — `src/lib/api.js` as typed methods over one `invoke`, real
//!   ([`api::Backend`]: what the Tauri build kept as managed state) or fake.
//! - [`launch`] — the command line both builds share: `--page`, the
//!   headless verbs.
//! - [`tools`], [`rt`], [`crash`].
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
pub mod crash;
pub mod events;
pub mod kdc;
pub mod launch;
pub mod rt;
pub mod runcommand;
pub mod screen;
pub mod send;
pub mod tools;
pub mod watch;
