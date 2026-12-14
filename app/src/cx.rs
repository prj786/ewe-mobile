//! What every page shares: the back end, the reading of the daemon (the
//! store), the toasts, the clock and the window's width tier.

use std::cell::Cell;
use std::time::Duration;

use ewe::prelude::*;
use mobile_core::api::Api;

use crate::app::Message;
use crate::format::Clock;
use crate::store::Store;
use crate::toast::{Toast, Toasts};

/// How wide the window is, as the page's breakpoints read it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tier {
    /// 720px and narrower (`max-width: 720px`): the rail folds to icons.
    pub compact: bool,
}

/// A toast's tone (`toast(message, tone)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Said {
    #[default]
    Info,
    Success,
    Warning,
    Danger,
}

impl Said {
    /// Toasts.svelte's glyph per tone, as a Lucide name.
    pub fn glyph(self) -> &'static str {
        match self {
            Said::Success => "check-circle-2",
            Said::Warning => "alert-triangle",
            Said::Danger => "alert-circle",
            Said::Info => "info",
        }
    }

    fn tone(self) -> Tone {
        match self {
            Said::Success => Tone::Success,
            Said::Warning => Tone::Warning,
            Said::Danger => Tone::Danger,
            Said::Info => Tone::Info,
        }
    }
}

/// What every page shares.
pub struct Cx {
    pub api: Api,
    /// The demo's answers (`--shot`, tests): the clock is pinned and nothing
    /// is remembered on disk.
    pub demo: bool,
    pub clock: Clock,
    pub store: Store,
    pub toasts: Toasts,
    /// The last toast's words and tone (tests read them).
    pub said: Option<(String, Said)>,
    /// The window's width tier, set by the view.
    pub tier: Cell<Tier>,
    /// Which showing of the page on screen this is: an answer a page asked
    /// for carries it, and lands only on the same showing (a page shown
    /// again starts over, as a Svelte page mounted afresh).
    pub shown: u64,
}

impl Cx {
    pub fn new(api: Api, demo: bool) -> Cx {
        let mut store = Store::new(true);
        store.now = crate::format::now_ms(demo);
        Cx {
            api,
            demo,
            clock: Clock::new(demo),
            store,
            toasts: Toasts::new(),
            said: None,
            tier: Cell::new(Tier::default()),
            shown: 0,
        }
    }

    pub fn tier(&self) -> Tier {
        self.tier.get()
    }

    /// The chosen device's id ("" for none).
    pub fn device_id(&self) -> String {
        self.store.device_id.clone()
    }

    /// `toast(message, tone)`: one at a time, 4 s — 8 s for a warning, an
    /// error or one with an action; `**name**` in weight 600.
    pub fn toast(&mut self, words: impl Into<String>, tone: Said) {
        let words = words.into();
        self.said = Some((words.clone(), tone));
        let long = matches!(tone, Said::Danger | Said::Warning);
        self.toasts.push(Toast {
            words,
            glyph: tone.glyph(),
            tone: tone.tone(),
            action: None,
            timeout: Duration::from_millis(if long { 8000 } else { 4000 }), // ewe-lint: allow — toast.svelte.js' 4 s / 8 s
        });
    }

    /// A toast with one action (8 s).
    pub fn toast_with(&mut self, words: impl Into<String>, tone: Said, label: &str, then: Message) {
        let words = words.into();
        self.said = Some((words.clone(), tone));
        self.toasts.push(Toast {
            words,
            glyph: tone.glyph(),
            tone: tone.tone(),
            action: Some((label.to_string(), then)),
            timeout: Duration::from_millis(8000), // ewe-lint: allow — toast.svelte.js' 8 s
        });
    }

    /// `fail(e, fallback)`: an error from the back end, as a sentence.
    pub fn fail(&mut self, e: &str, fallback: &str) {
        let s = e.trim();
        let words = if s.is_empty() { fallback } else { s };
        self.toast(words.to_string(), Said::Danger);
    }
}

/// `m` after `d`. The timer is made when the task runs (on the runtime), never
/// when `update` builds it (no reactor there).
pub fn after(d: Duration, m: Message) -> Task<Message> {
    Task::perform(async move { tokio::time::sleep(d).await }, move |_| {
        m.clone()
    })
}
