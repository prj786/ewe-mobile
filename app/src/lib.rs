//! ewe Mobile on libewe (`docs/MOBILE-LIBEWE.md`). The back end is
//! `mobile-core`; this crate is the window. The Svelte files the modules
//! name as their origin (`src/lib/…`, devmock.js, format.js) are the Tauri
//! build's, in the tag `tauri-final`.
//!
//! - [`app`]: the [`Mobile`] app — its [`Message`] tree, `update`, the
//!   launch, the keys, the boot states, the banners, the `--shot=` scenes.
//! - [`cx`]: what every page shares (the back end, the store, toasts, the
//!   clock, the width tier).
//! - [`store`]: state.svelte.js — the reading of the daemon, by area.
//! - [`pages`]: one module per page, registered once ([`pages::Route`]).
//! - [`parts`], [`grid`], [`style`]: the page grammar and the app's looks.
//! - [`rail`]: the side navigation with the phone in use.
//! - [`demo`]: the dev mock's answers (shots and tests).
//! - [`format`], [`pic`], [`icons`]: format.js, pictures, icons.js.

pub mod app;
pub mod cx;
pub mod demo;
pub mod format;
pub mod grid;
pub mod icons;
pub mod launch;
pub mod pages;
pub mod parts;
pub mod pic;
pub mod rail;
pub mod store;
pub mod style;
pub mod toast;
pub mod trace;

pub use app::{Message, Mobile};
