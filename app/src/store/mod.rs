//! Everything the window knows, and everything it can do —
//! `src/lib/state.svelte.js` in Rust.
//!
//! The daemon is the source of truth; this is a reading of it. Commands ask
//! (`mobile_core::api::Api`, always inside a `Task`), the `kdc` events say
//! when to ask again ([`events`]). Per-device data is dropped and read again
//! whenever the chosen phone changes or comes back in reach — nothing here
//! outlives the window.
//!
//! The reading is split by area, one file each, so the phase-2 slices each
//! own theirs and never share a match (`docs/MOBILE-LIBEWE.md`, "Phase 2"):
//!
//! | file | state.svelte.js | who |
//! |---|---|---|
//! | `mod.rs` (this) | `app.boot`, `installed`, `running`, `self`, `devices`, `deviceId`, `route`, `now`, `call`; `view` | phase 1 |
//! | [`devices`] | `refreshDevices`, `boot`, `chooseDevice`, `selectDevice`, `pairing`, `lookAgain` | phase 1 |
//! | [`notes`] | notifications: load, dismiss, dismiss all, reply | phase 1 |
//! | [`talk`] | threads, messages, contacts, photos, pending sends | talk |
//! | [`media`] | what plays on the phone, Watch here | files + media |
//! | [`files`] | the phone's storage, files received, sharing | files + media |
//! | [`screen`] | the phone's apps, the debugging link, the mirror, the clipboard both ways, the keyboard | screen + apps |
//! | [`events`] | `onEvent`: one arm per kind, into the area that owns it | phase 1 |
//!
//! Every answer that lands in the store carries the device it was asked for
//! (the page's `id !== app.deviceId` check) and, for a read that may be
//! asked again before it answers, a sequence number: a late answer never
//! overwrites a newer one, and never lands on another phone.

use ewe::prelude::*;
use serde::Deserialize;
use serde_json::Value;

use crate::app::Message;
use crate::cx::Cx;
use crate::format::number_key;
use crate::pages::Route;

pub mod devices;
pub mod events;
pub mod files;
pub mod media;
pub mod notes;
pub mod screen;
pub mod talk;

/// Words that never reach a log: a message, a number, a name, a link, what
/// was typed or pasted. `{:?}` prints `Private(…)`.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Private<T>(pub T);

impl<T> std::fmt::Debug for Private<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Private(…)")
    }
}

/// Where the window is with the daemon (`app.boot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Boot {
    #[default]
    Starting,
    Ready,
    Failed,
}

/// `{ charge, charging }`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
pub struct Battery {
    pub charge: i64,
    #[serde(default)]
    pub charging: bool,
}

/// `{ type, strength }`
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
pub struct Signal {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub strength: i64,
}

/// One device as `kdc::device_of` reads it.
#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Device {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub reachable: bool,
    pub paired: bool,
    /// 0 not paired · 1 we asked · 2 it asks · 3 paired
    pub pair_state: i64,
    pub pair_requested: bool,
    pub pair_requested_by_peer: bool,
    pub verification_key: String,
    pub supported: Vec<String>,
    pub loaded: Vec<String>,
    pub battery: Option<Battery>,
    pub signal: Option<Signal>,
}

impl Device {
    pub fn parse(v: &Value) -> Option<Device> {
        serde_json::from_value(v.clone()).ok()
    }
}

/// `app.self`: this computer as phones see it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SelfInfo {
    pub name: String,
    pub id: String,
}

/// `app.call`: a call the phone reported.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Call {
    /// `ringing` | `talking`
    pub event: String,
    pub number: String,
    pub name: String,
    /// which call this is (the banner's timer ends only its own)
    pub seq: u64,
}

/// Privacy: what the phone holds (words, names, numbers) never reaches a log or a `{:?}` — only what identifies the item.
impl std::fmt::Debug for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Call")
            .field("event", &self.event)
            .field("seq", &self.seq)
            .finish_non_exhaustive()
    }
}

/// The whole reading (`app`).
#[derive(Debug, Default)]
pub struct Store {
    pub boot: Boot,
    pub error: String,
    pub installed: bool,
    pub running: bool,
    pub me: SelfInfo,
    pub devices: Vec<Device>,
    pub device_id: String,
    pub route: Route,
    /// ms; ticks every 30 s so "5 min" stays true
    pub now: i64,
    pub call: Option<Call>,
    pub calls: u64,

    pub notes: notes::Notes,
    pub talk: talk::Talk,
    pub media: media::Media,
    pub files: files::Files,
    pub screen: screen::Screen,

    /// The device remembered as in use (`$XDG_STATE_HOME/<app id>/device.json`,
    /// read with every look; the demo's lives here only).
    pub remembered: String,
    /// `refreshDevices`' sequence (a later look answers first: the older is dropped).
    pub devices_seq: u64,
    /// `devicesSoon`'s debounce.
    pub devices_soon: u64,
    /// The device the per-device data is for (App.svelte's `lastDevice`), and
    /// what was loaded for it last (`deviceKey`, `usable`, `featureKey`).
    pub followed: Followed,
}

/// What App.svelte's device effect last saw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Followed {
    pub device: String,
    pub usable: bool,
    pub features: String,
    /// Ever booted with a paired phone (`hadPhone`): null at first.
    pub had_phone: Option<bool>,
}

impl Store {
    pub fn new(installed: bool) -> Store {
        Store {
            installed,
            ..Store::default()
        }
    }

    /// `view.device`: the chosen device, or none.
    pub fn device(&self) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == self.device_id)
    }

    pub fn device_mut(&mut self, id: &str) -> Option<&mut Device> {
        self.devices.iter_mut().find(|d| d.id == id)
    }

    /// `view.usable`: paired and in reach — its pages work.
    pub fn usable(&self) -> bool {
        self.device().is_some_and(|d| d.paired && d.reachable)
    }

    /// `view.can(...plugins)`: the phone offers (and this computer allows)
    /// any of these features.
    pub fn can(&self, plugins: &[&str]) -> bool {
        self.device()
            .is_some_and(|d| plugins.iter().any(|p| d.loaded.iter().any(|l| l == p)))
    }

    /// The chosen phone supports this feature (what it offered last time,
    /// while it is out of reach).
    pub fn supports(&self, plugin: &str) -> bool {
        self.device()
            .is_some_and(|d| d.supported.iter().any(|s| s == plugin))
    }

    /// Any phone paired at all.
    pub fn paired(&self) -> bool {
        self.devices.iter().any(|d| d.paired)
    }

    /// The chosen phone's name, or `fallback` ("the phone").
    pub fn phone_name<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.device().map_or(fallback, |d| d.name.as_str())
    }

    /// `view.contact(address)`: the contact a number belongs to.
    pub fn contact(&self, address: &str) -> Option<&talk::Contact> {
        let k = number_key(address);
        if k.is_empty() {
            return None;
        }
        self.talk
            .contacts
            .iter()
            .find(|c| c.phones.iter().any(|p| number_key(&p.number) == k))
    }

    /// `view.name(address)`: the name a number goes by, or the number.
    pub fn name_of(&self, address: &str) -> String {
        self.contact(address)
            .map_or_else(|| address.to_string(), |c| c.name.clone())
    }

    /// `view.title(addresses)`: "Nino" · "Nino, Gio" · "+1 202 555 …".
    pub fn title_of(&self, addresses: &[String]) -> String {
        if addresses.is_empty() {
            return "Unknown sender".into();
        }
        addresses
            .iter()
            .map(|a| self.name_of(a))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// `view.unread`: threads whose newest message came in unread.
    pub fn unread(&self) -> usize {
        self.talk
            .threads
            .iter()
            .filter(|t| t.kind == 1 && !t.read)
            .count()
    }

    /// `view.alerts`: notifications that are not silent.
    pub fn alerts(&self) -> usize {
        self.notes.list.iter().filter(|n| !n.silent).count()
    }

    /// `view.appIcon(pkg)`: the launcher icon of a phone app, from its list.
    pub fn app_icon(&self, package: &str) -> Option<&crate::pic::Pic> {
        if package.is_empty() {
            return None;
        }
        self.screen
            .apps
            .list
            .iter()
            .find(|a| a.package == package)
            .and_then(|a| a.icon.as_ref())
    }

    /// `resetDevice()`: forget what was read from the last device (the files
    /// received this session, the mirror list and the launcher setting stay).
    pub fn reset_device(&mut self) {
        self.notes = notes::Notes::default();
        self.talk = talk::Talk::default();
        self.media = media::Media::default();
        let received = std::mem::take(&mut self.files.received);
        self.files = files::Files {
            received,
            ..files::Files::default()
        };
        self.screen.reset();
        self.call = None;
    }
}

/// An answer for the store, by area (each area's file owns its messages).
#[derive(Debug, Clone)]
pub enum StoreMsg {
    Devices(devices::Msg),
    Notes(notes::Msg),
    Talk(talk::Msg),
    Media(media::Msg),
    Files(files::Msg),
    Screen(screen::Msg),
}

pub fn update(cx: &mut Cx, msg: StoreMsg) -> Task<Message> {
    match msg {
        StoreMsg::Devices(m) => devices::update(cx, m),
        StoreMsg::Notes(m) => notes::update(cx, m),
        StoreMsg::Talk(m) => talk::update(cx, m),
        StoreMsg::Media(m) => media::update(cx, m),
        StoreMsg::Files(m) => files::update(cx, m),
        StoreMsg::Screen(m) => screen::update(cx, m),
    }
}

/// `loadDevice()`: read everything the chosen phone offers (it became usable).
pub fn load_device(cx: &mut Cx) -> Task<Message> {
    if !cx.store.usable() {
        return Task::none();
    }
    let mut t = Vec::new();
    if cx.store.can(&["notifications"]) {
        t.push(notes::load(cx));
    }
    if cx.store.can(&["sms"]) {
        t.push(talk::on_usable(cx));
    }
    if cx.store.can(&["mprisremote"]) {
        t.push(media::load(cx));
    }
    if cx.store.can(&["sftp"]) {
        t.push(files::load(cx));
    }
    if cx.store.can(&["remotekeyboard"]) {
        t.push(screen::load_keyboard(cx));
    }
    // live now: the cache was read while it was away
    t.push(screen::load_apps(cx));
    Task::batch(t)
}

/// App.svelte's effects, after every update: the welcome is the Devices
/// page and the first phone linked leads to Phone; the chosen phone's data
/// follows it — read again when another phone is chosen, when it comes back
/// in reach, when a feature is turned on. Keyed on strings, so a refreshed
/// device list that says the same changes nothing.
pub fn follow(cx: &mut Cx) -> Task<Message> {
    let s = &mut cx.store;
    let mut tasks = Vec::new();
    if s.boot == Boot::Ready && s.running {
        let has = s.paired();
        if !has && s.route != Route::Devices {
            s.route = Route::Devices;
        } else if has && s.followed.had_phone == Some(false) {
            s.route = Route::Phone;
        }
        s.followed.had_phone = Some(has);
    }
    let paired_id = match s.device() {
        Some(d) if d.paired => d.id.clone(),
        _ => String::new(),
    };
    let usable = s.usable();
    let features = s.device().map(|d| d.loaded.join(",")).unwrap_or_default();
    let before = s.followed.clone();
    if paired_id == before.device && usable == before.usable && features == before.features {
        return Task::none();
    }
    s.followed.device = paired_id.clone();
    s.followed.usable = usable;
    s.followed.features = features;
    if paired_id != before.device {
        s.reset_device();
        if !paired_id.is_empty() {
            // the address book is on disk: readable out of reach; and so is
            // the apps cache (C2)
            tasks.push(talk::load_contacts(cx));
            tasks.push(screen::load_apps(cx));
        }
    }
    if !paired_id.is_empty() && usable {
        tasks.push(load_device(cx));
    }
    Task::batch(tasks)
}
