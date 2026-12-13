//! The dev mock's answers (`src/lib/devmock.js`): what the `--shot=` scenes
//! and the tests run on — nothing reaches the system, the bus or a phone.
//! Everyone in here is made up (Pixel 9, ewe-laptop, Nino Abashidze,
//! +1 202 555 01xx, example.org).
//!
//! The scenes are the reference shots' (`scripts/mock-shots.sh --list` on
//! the mobile/ref branch, `scripts/scenes.md`): the same names, the same
//! data — the mock's query (`scene=`, `clip=`, `adb=`, `call=1` …) and its
//! `pre` changes in [`Demo::for_scene`], what the harness clicked or typed
//! in [`scene`]. `<scene>-w<width>` is the scene in a narrower window
//! (`--shot-width`). The mock's `still`: a scripted moment happens at once.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use ewe::prelude::*;
use mobile_core::api::Fake;
use mobile_core::events::Emit;
use serde_json::{Value, json};

use crate::app::{Message, Mobile};
use crate::format::DEMO_NOW_MS;
use crate::pages::{PageMsg, Route};
use crate::store::{Device, StoreMsg, devices};

const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;

/// A `data:image/svg+xml` URL, as the mock writes its pictures.
fn svg(body: &str, w: u32, h: u32) -> String {
    let doc = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\">{body}</svg>"
    );
    let mut out = String::from("data:image/svg+xml;utf8,");
    for b in doc.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// A face: two colours and a letter. The mock's square, cut round here as
/// the avatar's CSS cut it (a picture's corners are not clipped by the
/// software renderer).
fn face(a: &str, b: &str, letter: &str) -> String {
    svg(
        &format!(
            "<defs><linearGradient id=\"g\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"{a}\"/><stop offset=\"1\" stop-color=\"{b}\"/></linearGradient></defs><circle cx=\"48\" cy=\"48\" r=\"48\" fill=\"url(#g)\"/><text x=\"48\" y=\"62\" font-family=\"sans-serif\" font-size=\"42\" font-weight=\"600\" fill=\"#fff\" text-anchor=\"middle\">{letter}</text>"
        ),
        96,
        96,
    )
}

/// An app icon: a rounded square in the app's colour and its letter.
fn app_icon(color: &str, letter: &str) -> String {
    svg(
        &format!(
            "<rect width=\"96\" height=\"96\" rx=\"22\" fill=\"{color}\"/><text x=\"48\" y=\"64\" font-family=\"sans-serif\" font-size=\"46\" font-weight=\"700\" fill=\"#fff\" text-anchor=\"middle\">{letter}</text>"
        ),
        96,
        96,
    )
}

fn cover() -> String {
    svg(
        "<defs><linearGradient id=\"c\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"#1f4b5c\"/><stop offset=\"1\" stop-color=\"#e6ab09\"/></linearGradient></defs><rect width=\"300\" height=\"300\" rx=\"24\" fill=\"url(#c)\"/><circle cx=\"150\" cy=\"150\" r=\"78\" fill=\"none\" stroke=\"#fff\" stroke-opacity=\".55\" stroke-width=\"3\"/><circle cx=\"150\" cy=\"150\" r=\"18\" fill=\"#fff\" fill-opacity=\".8\"/>",
        300,
        300,
    )
}

/// The mock's picture colours (`app/demo/pictures.json`: data the made-up
/// faces and icons are drawn in — kept out of the code, where the token
/// lint reads every colour as a look).
const PICTURES: &str = include_str!("../demo/pictures.json");

fn pictures() -> Value {
    serde_json::from_str(PICTURES).unwrap_or_default()
}

fn face_of(pics: &Value, uid: &str) -> String {
    let f = &pics["faces"][uid];
    face(
        f[0].as_str().unwrap_or(""),
        f[1].as_str().unwrap_or(""),
        f[2].as_str().unwrap_or(""),
    )
}

/// The address book (sorted by name as the mock sorts it).
pub fn people() -> Vec<Value> {
    let pics = pictures();
    let mut p = vec![
        json!({ "uid": "c1", "name": "Nino Abashidze", "phones": [{ "number": "+1 202 555 0101", "kind": "mobile" }, { "number": "202 555 0111", "kind": "home" }], "emails": ["nino@example.org"], "org": "", "note": "", "hasPhoto": true, "photo": face_of(&pics, "c1") }),
        json!({ "uid": "c2", "name": "Giorgi Lomidze", "phones": [{ "number": "+1 202 555 0102", "kind": "mobile" }], "emails": [], "org": "Lomidze Studio", "note": "Prefers messages after six.", "hasPhoto": false }),
        json!({ "uid": "c3", "name": "მარიამ კაპანაძე", "phones": [{ "number": "+1 202 555 0103", "kind": "mobile" }], "emails": ["mariam@example.org"], "org": "", "note": "", "hasPhoto": true, "photo": face_of(&pics, "c3") }),
        json!({ "uid": "c4", "name": "Ana Tsereteli", "phones": [{ "number": "+1 202 555 0104", "kind": "work" }], "emails": [], "org": "", "note": "", "hasPhoto": false }),
        json!({ "uid": "c5", "name": "Dato Gelashvili", "phones": [{ "number": "+1 202 555 0105", "kind": "mobile" }], "emails": [], "org": "", "note": "", "hasPhoto": true, "photo": face_of(&pics, "c5") }),
        json!({ "uid": "c6", "name": "Elene Beridze", "phones": [{ "number": "+1 202 555 0106", "kind": "mobile" }], "emails": ["elene@example.org"], "org": "", "note": "", "hasPhoto": false }),
        json!({ "uid": "c7", "name": "Luka Meskhi", "phones": [{ "number": "+1 202 555 0107", "kind": "mobile" }], "emails": [], "org": "", "note": "", "hasPhoto": false }),
        json!({ "uid": "c8", "name": "Salome Kiknadze", "phones": [{ "number": "+1 202 555 0108", "kind": "mobile" }], "emails": [], "org": "", "note": "", "hasPhoto": false }),
        json!({ "uid": "c9", "name": "Tamar Chkheidze", "phones": [{ "number": "+1 202 555 0109", "kind": "mobile" }], "emails": [], "org": "", "note": "", "hasPhoto": false }),
        json!({ "uid": "c10", "name": "Vakho Janelidze", "phones": [{ "number": "+1 202 555 0110", "kind": "mobile" }], "emails": [], "org": "Plumber", "note": "", "hasPhoto": false }),
    ];
    p.sort_by_key(|c| c["name"].as_str().unwrap_or("").to_lowercase());
    p
}

/// The conversations: thread → its messages, oldest first.
pub fn history() -> BTreeMap<i64, Vec<Value>> {
    let now = DEMO_NOW_MS;
    let mut uid = 1000;
    let mut msg = |thread: i64,
                   addresses: &[&str],
                   kind: i64,
                   mins_ago: i64,
                   body: &str,
                   extra: Value| {
        uid += 1;
        let mut m = json!({ "event": 1, "body": body, "addresses": addresses, "date": now - mins_ago * MIN,
            "type": kind, "read": true, "thread": thread, "uid": uid, "sub": 1, "attachments": [] });
        if let (Some(o), Some(e)) = (m.as_object_mut(), extra.as_object()) {
            for (k, v) in e {
                o.insert(k.clone(), v.clone());
            }
        }
        m
    };
    let (a, g, mm) = ("+12025550101", "+12025550102", "+12025550103");
    let picture = svg(
        "<defs><linearGradient id=\"s\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"#f6c36a\"/><stop offset=\".6\" stop-color=\"#e98a5b\"/><stop offset=\"1\" stop-color=\"#4b3a5c\"/></linearGradient></defs><rect width=\"320\" height=\"220\" fill=\"url(#s)\"/><circle cx=\"230\" cy=\"92\" r=\"34\" fill=\"#fff3d6\"/><path d=\"M0 170 L70 120 L130 160 L200 110 L320 180 V220 H0Z\" fill=\"#2c2438\"/>",
        320,
        220,
    );
    let mut h = BTreeMap::new();
    h.insert(1, vec![
        msg(1, &[a], 1, 3 * 24 * 60 + 200, "Are you coming to the lake on Saturday?", json!({})),
        msg(1, &[a], 2, 3 * 24 * 60 + 190, "Yes. I can bring the tent and the small stove.", json!({})),
        msg(1, &[a], 1, 3 * 24 * 60 + 185, "Perfect. Dato has the boat.", json!({})),
        msg(1, &[a], 1, 26 * 60, "Look at this from yesterday", json!({ "attachments": [{ "part": 7, "mime": "image/jpeg", "thumb": picture, "uid": "PART_7" }] })),
        msg(1, &[a], 2, 26 * 60 - 4, "That light. Send me the full one later?", json!({})),
        msg(1, &[a], 1, 25 * 60, "Uploading here: https://example.org/lake/album.", json!({})),
        msg(1, &[a], 2, 95, "Leaving in ten minutes", json!({})),
        msg(1, &[a], 2, 94, "Do you need anything from the shop?", json!({})),
        msg(1, &[a], 1, 90, "Bread, and the good cheese if they have it", json!({})),
        msg(1, &[a], 1, 12, "Also — the gate code is 4812, the bell is broken.", json!({ "read": false })),
    ]);
    h.insert(
        2,
        vec![
            msg(
                2,
                &[g],
                1,
                2 * 24 * 60,
                "Invoice is in your mail.",
                json!({}),
            ),
            msg(
                2,
                &[g],
                2,
                2 * 24 * 60 - 30,
                "Got it, paying today.",
                json!({}),
            ),
            msg(
                2,
                &[g],
                2,
                5 * 60,
                "The drawings look right. Go ahead with the second version.",
                json!({}),
            ),
        ],
    );
    h.insert(
        3,
        vec![msg(
            3,
            &["MyBank"],
            1,
            7 * 60,
            "Payment of 24.50 GEL at CAFE LITERA. Balance: 1,204.18 GEL.",
            json!({}),
        )],
    );
    h.insert(
        4,
        vec![
            msg(
                4,
                &[mm, a],
                1,
                30 * 60,
                "დილა მშვიდობისა! ხვალ შვიდზე ვხვდებით?",
                json!({ "event": 3 }),
            ),
            msg(
                4,
                &[a, mm],
                1,
                29 * 60,
                "Seven works for me.",
                json!({ "event": 3 }),
            ),
            msg(
                4,
                &[mm, a],
                2,
                28 * 60,
                "See you both there.",
                json!({ "event": 3 }),
            ),
        ],
    );
    h.insert(
        5,
        vec![msg(
            5,
            &["+12025550147"],
            1,
            4 * 24 * 60,
            "Your parcel is at the pick-up point until Friday.",
            json!({}),
        )],
    );
    h.insert(
        6,
        vec![msg(
            6,
            &["2020"],
            1,
            9 * 24 * 60,
            "Your code is 418 220. Don’t share it with anyone.",
            json!({}),
        )],
    );
    h
}

/// The phone's apps (C1 → C2), sorted by name, the system ones last added.
pub fn apps() -> Vec<Value> {
    let pics = pictures();
    let mut out: Vec<Value> = pics["apps"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            json!({ "package": a[0], "name": a[1], "sys": false,
                "icon": app_icon(a[2].as_str().unwrap_or(""), a[3].as_str().unwrap_or("")) })
        })
        .collect();
    let sys = pics["system_app"].as_str().unwrap_or("");
    for (p, n) in [
        ("com.android.settings", "Settings"),
        ("com.android.documentsui", "Files"),
        ("com.google.android.apps.wellbeing", "Digital Wellbeing"),
    ] {
        out.push(json!({ "package": p, "name": n, "sys": true, "icon": app_icon(sys, &n[..1]) }));
    }
    out.sort_by_key(|a| a["name"].as_str().unwrap_or("").to_lowercase());
    out
}

/// The phone's notifications (newest first), with the packages they name.
pub fn notifications() -> Vec<Value> {
    let pics = pictures();
    let note_icon =
        |app: &str, letter: &str| app_icon(pics["notes"][app].as_str().unwrap_or(""), letter);
    let signal = note_icon("Signal", "S");
    vec![
        json!({ "id": "9", "app": "Signal", "package": "org.signal", "title": "Elene Beridze", "text": "Did you see the schedule for next week? I moved Tuesday.", "ticker": "", "icon": signal, "dismissable": true, "replyId": "r9", "silent": false, "conversation": true }),
        json!({ "id": "8", "app": "Signal", "package": "org.signal", "title": "Family", "text": "Dato: bringing khachapuri", "ticker": "", "icon": signal, "dismissable": true, "replyId": "r8", "silent": false, "conversation": true }),
        json!({ "id": "7", "app": "Calendar", "package": "com.google.android.calendar", "title": "Dentist", "text": "Tomorrow, 10:30 – 11:00", "ticker": "", "icon": note_icon("Calendar", "31"), "dismissable": true, "replyId": "", "silent": false, "conversation": false }),
        json!({ "id": "6", "app": "Mail", "package": "com.google.android.gm", "title": "Giorgi Lomidze", "text": "Invoice 0412 — attached is the invoice for October. Let me know if anything is unclear.", "ticker": "", "icon": note_icon("Mail", "M"), "dismissable": true, "replyId": "", "silent": false, "conversation": false }),
        json!({ "id": "3", "app": "Weather", "package": "", "title": "18° · Partly cloudy", "text": "Tbilisi", "ticker": "", "icon": note_icon("Weather", "W"), "dismissable": false, "replyId": "", "silent": true, "conversation": false }),
        json!({ "id": "2", "app": "System", "package": "", "title": "Charging slowly", "text": "Use the charger that came with the phone.", "ticker": "", "icon": "", "dismissable": false, "replyId": "", "silent": true, "conversation": false }),
    ]
}

/// Pixel 9, as the mock's `phone`.
pub fn pixel() -> Value {
    let supported = [
        "sms",
        "contacts",
        "notifications",
        "telephony",
        "battery",
        "connectivity_report",
        "share",
        "clipboard",
        "sftp",
        "mprisremote",
        "findmyphone",
        "ping",
        "remotecontrol",
        "remotekeyboard",
        "mpriscontrol",
        "pausemusic",
        "systemvolume",
        "mousepad",
        "presenter",
        "runcommand",
        "sendnotifications",
        "findthisdevice",
    ];
    json!({ "id": "mock_pixel", "name": "Pixel 9", "type": "phone", "reachable": true, "paired": true,
        "pairState": 3, "pairRequested": false, "pairRequestedByPeer": false, "verificationKey": "B2F0AC1E",
        "supported": supported, "loaded": supported,
        "battery": { "charge": 64, "charging": false }, "signal": { "type": "LTE", "strength": 3 } })
}

/// The Galaxy Tab S9 (`scene=two`).
pub fn tablet() -> Value {
    let mut t = pixel();
    let supported: Vec<Value> = t["supported"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| {
            !["sms", "telephony", "connectivity_report"].contains(&p.as_str().unwrap_or(""))
        })
        .collect();
    t["id"] = json!("mock_tab");
    t["name"] = json!("Galaxy Tab S9");
    t["type"] = json!("tablet");
    t["battery"] = json!({ "charge": 91, "charging": true });
    t["signal"] = Value::Null;
    t["supported"] = json!(supported);
    t["loaded"] = json!(supported);
    t
}

/// The demo back end: devmock.js' answers, with a scene's changes.
pub struct Demo {
    pub dark: bool,
    /// The mock's `scene=` (welcome, pairing, asks, away, empty, nodaemon, two).
    pub scene: String,
    /// `adb=`: none | tools | seen | pairing | paired | connected.
    pub adb: String,
    /// `clip=`: missing | granted | noapp | remembered | off | drop.
    pub clip: String,
    pub stock: bool,
    pub mirror: bool,
    pub nosshfs: bool,
    /// What `status` says about the daemon.
    pub installed: bool,
    pub running: Mutex<bool>,
    /// `daemon_start` brings it up (the mock's: yes, later).
    pub starts: bool,
    pub devices: Mutex<Vec<Value>>,
    pub self_name: Mutex<String>,
    /// `device/plugin` → on (every feature on unless set).
    pub enabled: Mutex<BTreeMap<String, bool>>,
    pub notes: Mutex<Vec<Value>>,
    pub history: Mutex<BTreeMap<i64, Vec<Value>>>,
    pub people: Vec<Value>,
    pub media: Mutex<Value>,
    pub storage: Mutex<Value>,
    pub auto_share: Mutex<bool>,
    pub clip_granted: Mutex<bool>,
    /// Commands that never answer (`__shot.HANG`), and the ones that fail
    /// with these words (`__shot.fail`).
    pub hangs: Vec<String>,
    pub fails: BTreeMap<String, String>,
    /// What the scene changes in an answer (`__shot.wrap`).
    pub wraps: BTreeMap<String, Value>,
    /// Events the mock sends once the window listens (`call=1`, the file the
    /// phone sent at start).
    pub moments: Vec<Value>,
    emit: Mutex<Option<Emit>>,
    /// Free-form, by a page's own keys: what a page's scene set for its own
    /// answers (`pages::<page>::demo_scene` writes, `pages::<page>::demo` reads).
    pub extra: BTreeMap<String, Value>,
}

impl Demo {
    /// devmock.js as it is (`?mock=1&still`).
    pub fn new(dark: bool) -> Demo {
        let notes = notifications();
        Demo {
            dark,
            scene: String::new(),
            adb: "connected".into(),
            clip: "missing".into(),
            stock: false,
            mirror: false,
            nosshfs: false,
            installed: true,
            running: Mutex::new(true),
            starts: true,
            devices: Mutex::new(vec![pixel()]),
            self_name: Mutex::new("ewe-laptop".into()),
            enabled: Mutex::new(BTreeMap::new()),
            notes: Mutex::new(notes),
            history: Mutex::new(history()),
            people: people(),
            media: Mutex::new(
                json!({ "player": "Spotify", "players": ["Spotify", "YouTube"], "title": "Suliko", "artist": "Trio Mandili", "album": "With Love", "playing": true, "canSeek": true, "length": 201000, "position": 64000, "volume": 56, "art": cover() }),
            ),
            storage: Mutex::new(json!({ "mounted": false, "sshfs": true })),
            auto_share: Mutex::new(true),
            clip_granted: Mutex::new(false),
            hangs: Vec::new(),
            fails: BTreeMap::new(),
            wraps: BTreeMap::new(),
            moments: Vec::new(),
            emit: Mutex::new(None),
            extra: BTreeMap::new(),
        }
    }

    /// The mock's query parameters of a scene (`scene=…&adb=…&clip=…`, the
    /// second column of mock-shots.sh): a page's `demo_scene` calls it for
    /// its own scenes (the window's are in `QUERIES`). Call it once, first.
    pub fn query(&mut self, q: &str) {
        // a second call (a page's demo_scene for a scene the window has no
        // query for) starts the scripted moments over
        self.moments.clear();
        for kv in q.split('&').filter(|s| !s.is_empty()) {
            let (k, v) = kv.split_once('=').unwrap_or((kv, "1"));
            match k {
                "scene" => self.scene = v.into(),
                "adb" => self.adb = v.into(),
                "clip" => self.clip = v.into(),
                "stock" => self.stock = true,
                "mirror" => self.mirror = true,
                "nosshfs" => self.nosshfs = true,
                "call" => self.moments.push(json!({ "kind": "call", "device": "mock_pixel", "event": "ringing", "number": "+1 202 555 0101", "name": "" })),
                _ => {}
            }
        }
        // the mock's scene=…, applied to its data
        let mut devs = self.devices.lock().unwrap_or_else(|e| e.into_inner());
        match self.scene.as_str() {
            "welcome" | "pairing" | "asks" => {
                let p = &mut devs[0];
                p["paired"] = json!(false);
                p["pairState"] = json!(match self.scene.as_str() {
                    "pairing" => 1,
                    "asks" => 2,
                    _ => 0,
                });
                p["loaded"] = json!([]);
                p["battery"] = Value::Null;
                p["signal"] = Value::Null;
                p["pairRequested"] = json!(self.scene == "pairing");
                p["pairRequestedByPeer"] = json!(self.scene == "asks");
            }
            "away" => {
                let p = &mut devs[0];
                p["reachable"] = json!(false);
                p["loaded"] = json!([]);
                p["battery"] = Value::Null;
                p["signal"] = Value::Null;
            }
            "empty" => {
                *self.notes.lock().unwrap_or_else(|e| e.into_inner()) = Vec::new();
                *self.history.lock().unwrap_or_else(|e| e.into_inner()) = BTreeMap::new();
                self.people = Vec::new();
                *self.media.lock().unwrap_or_else(|e| e.into_inner()) = json!({ "player": "", "players": [], "title": "", "artist": "", "album": "", "playing": false, "canSeek": false, "length": 0, "position": 0, "volume": 40, "art": "" });
            }
            "nodaemon" => *self.running.lock().unwrap_or_else(|e| e.into_inner()) = false,
            "two" => devs.push(tablet()),
            _ => {}
        }
        drop(devs);
        if !["welcome", "pairing", "asks", "nodaemon", "empty"].contains(&self.scene.as_str()) {
            self.moments.push(json!({ "kind": "received", "device": "mock_pixel", "url": "file:///home/you/Downloads/IMG_2041.jpg", "path": "/home/you/Downloads/IMG_2041.jpg" }));
        }
        *self.clip_granted.lock().unwrap_or_else(|e| e.into_inner()) =
            self.clip == "granted" || self.clip == "remembered";
        *self.auto_share.lock().unwrap_or_else(|e| e.into_inner()) = self.clip != "off";
        self.storage = Mutex::new(json!({ "mounted": false, "sshfs": !self.nosshfs }));
    }

    /// `__shot.HANG`: `cmd` never answers.
    pub fn hang(&mut self, cmd: &str) {
        self.hangs.push(cmd.into());
    }

    /// `__shot.fail(words)`.
    pub fn fail(&mut self, cmd: &str, words: &str) {
        self.fails.insert(cmd.into(), words.into());
    }

    /// The answers a scene runs on.
    pub fn for_scene(scene: &str, dark: bool) -> Demo {
        let mut d = Demo::new(dark);
        let b = base(scene);
        let (q, _) = QUERIES
            .iter()
            .find(|(n, _)| *n == b)
            .map(|(_, q)| (*q, ()))
            .unwrap_or(("", ()));
        d.query(q);
        match b {
            "boot-starting" => d.hang("status"),
            "boot-failed" => d.fail(
                "status",
                "no session bus: I/O error: No such file or directory (os error 2)",
            ),
            "not-installed" => {
                d.installed = false;
                *d.running.lock().unwrap_or_else(|e| e.into_inner()) = false;
            }
            "not-running" => {
                *d.running.lock().unwrap_or_else(|e| e.into_inner()) = false;
                d.starts = false;
            }
            "phone-clip-looking" => d.hang("clipboard_state"),
            "phone-clip-off" => {
                d.wraps.insert(
                    "clipboard_state".into(),
                    json!({ "pcToPhone": { "on": false } }),
                );
            }
            "phone-clip-disabled" => d.set_enabled("mock_pixel", "clipboard", false),
            "notifications-off" => d.set_enabled("mock_pixel", "notifications", false),
            "phone-reading" => {
                d.hang("conversations");
                d.hang("notifications");
            }
            "phone-battery-low" => d.battery(9, false),
            "phone-battery-warning" => d.battery(18, false),
            "phone-charging" => d.battery(64, true),
            "phone-ring-error" => d.fail("act", "The phone didn’t answer."),
            "phone-browse-connecting" => d.hang("storage_open"),
            "notifications-reading" => d.hang("notifications"),
            "welcome-none" => *d.devices.lock().unwrap_or_else(|e| e.into_inner()) = Vec::new(),
            _ => {}
        }
        crate::pages::demo_scene(&mut d, b);
        d
    }

    fn battery(&mut self, charge: i64, charging: bool) {
        for dev in self
            .devices
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter_mut()
        {
            dev["battery"] = json!({ "charge": charge, "charging": charging });
        }
    }

    /// `set_plugin`: the feature on or off, the device's loaded list after it.
    pub fn set_enabled(&self, device: &str, plugin: &str, on: bool) {
        self.enabled
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(format!("{device}/{plugin}"), on);
        let mut devs = self.devices.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(dv) = devs.iter_mut().find(|x| x["id"] == device) {
            let sup: Vec<Value> = dv["supported"].as_array().cloned().unwrap_or_default();
            let en = self.enabled.lock().unwrap_or_else(|e| e.into_inner());
            dv["loaded"] = json!(
                sup.into_iter()
                    .filter(|p| *en
                        .get(&format!("{device}/{}", p.as_str().unwrap_or("")))
                        .unwrap_or(&true))
                    .collect::<Vec<_>>()
            );
        }
    }

    /// A device of the mock, read.
    pub fn device(&self, id: &str) -> Option<Device> {
        self.devices
            .lock()
            .ok()?
            .iter()
            .find(|d| d["id"] == id)
            .and_then(Device::parse)
    }

    /// Whether this computer allows `plugin` for `device`.
    pub fn enabled(&self, device: &str, plugin: &str) -> bool {
        self.enabled
            .lock()
            .ok()
            .and_then(|e| e.get(&format!("{device}/{plugin}")).copied())
            .unwrap_or(true)
    }

    /// The phone accepted the pairing this computer asked for (the mock's
    /// `later(1800, …)` after `request`; tests say when).
    pub fn pair_done(&self, device: &str) {
        if let Ok(mut devs) = self.devices.lock()
            && let Some(d) = devs.iter_mut().find(|x| x["id"] == device)
        {
            d["paired"] = json!(true);
            d["pairState"] = json!(3);
            d["pairRequested"] = json!(false);
            d["loaded"] = d["supported"].clone();
            d["battery"] = json!({ "charge": 64, "charging": false });
            d["signal"] = json!({ "type": "LTE", "strength": 3 });
        }
    }

    /// `emit(payload)`: a daemon event, if the window listens.
    pub fn emit(&self, ev: Value) {
        if let Some(e) = self.emit.lock().ok().and_then(|e| e.clone()) {
            e(ev);
        }
    }

    fn connected(&self) -> bool {
        self.adb == "connected"
    }

    fn clipboard_state(&self, again: bool) -> Value {
        let mut granted = self.clip_granted.lock().unwrap_or_else(|e| e.into_inner());
        let phone_to_pc = if !self.connected() {
            if *granted {
                json!({ "state": "granted", "app": "io.github.prj786.ewemobile.debug", "fresh": false, "error": "", "remembered": true })
            } else {
                json!({ "state": "no-link", "app": "", "fresh": false, "error": "", "remembered": false })
            }
        } else if self.clip == "noapp" {
            json!({ "state": "no-app", "app": "", "fresh": false, "error": "" })
        } else if self.clip == "drop" {
            json!({ "state": "error", "app": "", "fresh": false, "error": "The debugging link dropped. Try again." })
        } else if !again && !*granted {
            // a look grants nothing: the row's Allow does
            json!({ "state": "missing", "app": "io.github.prj786.ewemobile.debug", "fresh": false, "error": "" })
        } else {
            let fresh = again || !*granted;
            *granted = true;
            json!({ "state": "granted", "app": "io.github.prj786.ewemobile.debug", "fresh": fresh, "error": "" })
        };
        let reachable = self
            .devices
            .lock()
            .ok()
            .and_then(|d| d.first().map(|p| p["reachable"] == true))
            .unwrap_or(false);
        json!({ "pcToPhone": { "on": *self.auto_share.lock().unwrap_or_else(|e| e.into_inner()), "loaded": reachable }, "phoneToPc": phone_to_pc })
    }

    fn apps_answer(&self) -> Value {
        if self.stock {
            return json!({ "source": "none", "updated": 0, "apps": [] });
        }
        let reachable = self
            .devices
            .lock()
            .ok()
            .and_then(|d| d.first().map(|p| p["reachable"] == true))
            .unwrap_or(false);
        if !reachable {
            return json!({ "source": "cache", "updated": DEMO_NOW_MS - 3 * HOUR, "apps": apps() });
        }
        json!({ "source": "phone", "updated": DEMO_NOW_MS, "apps": apps() })
    }
}

/// The mock's query per scene (`scripts/mock-shots.sh`, the second column).
const QUERIES: &[(&str, &str)] = &[
    ("call", "call=1&clip=granted"),
    ("call-talking", "clip=granted"),
    ("missed-call", "clip=granted"),
    ("phone", "clip=granted"),
    ("phone-end", "clip=granted"),
    ("phone-away", "scene=away&adb=seen&clip=granted"),
    ("phone-clip-allowed", "clip=missing"),
    ("phone-clip-nolink", "adb=seen&clip=missing"),
    ("phone-clip-noapp", "clip=noapp"),
    ("phone-clip-error", "clip=drop"),
    ("phone-clip-looking", "clip=granted"),
    ("phone-clip-off", "clip=granted"),
    ("phone-clip-disabled", "clip=granted"),
    ("phone-reading", "clip=granted"),
    ("phone-empty", "scene=empty&clip=granted"),
    ("phone-battery-low", "clip=granted"),
    ("phone-battery-warning", "clip=granted"),
    ("phone-charging", "clip=granted"),
    ("phone-tablet", "scene=two&clip=granted"),
    ("phone-ping", "clip=granted"),
    ("phone-ring-error", "clip=granted"),
    ("phone-browse-connecting", "clip=granted"),
    ("phone-a11y", "clip=granted"),
    ("notifications-empty", "scene=empty"),
    ("notifications-away", "scene=away"),
    ("notifications-off", "clip=granted"),
    ("devices-two", "scene=two"),
    ("devices-away", "scene=away"),
    ("welcome", "scene=welcome"),
    ("welcome-end", "scene=welcome"),
    ("welcome-pairing", "scene=pairing"),
    ("welcome-asks", "scene=asks"),
    ("welcome-none", "scene=welcome"),
    ("welcome-pair-error", "scene=welcome"),
    ("messages-empty", "scene=empty"),
    ("messages-away", "scene=away"),
    ("contacts-empty", "scene=empty"),
    ("contacts-away", "scene=away"),
];

impl Fake for Demo {
    fn invoke(&self, cmd: &str, a: &Value) -> Result<Value, String> {
        if let Some(words) = self.fails.get(cmd) {
            return Err(words.clone());
        }
        let device = a["device"].as_str().unwrap_or("");
        if let Some(r) = crate::pages::demo(self, cmd, a) {
            return r;
        }
        let mut out = match cmd {
            "status" => {
                json!({ "installed": self.installed, "running": *self.running.lock().map_err(|e| e.to_string())?, "name": *self.self_name.lock().map_err(|e| e.to_string())?, "id": "mock_self" })
            }
            "daemon_start" => {
                if self.starts {
                    *self.running.lock().map_err(|e| e.to_string())? = true;
                    self.emit(json!({ "kind": "daemon", "running": true }));
                }
                json!(self.starts)
            }
            "devices" => json!(*self.devices.lock().map_err(|e| e.to_string())?),
            "rescan" => Value::Null,
            "set_name" => {
                *self.self_name.lock().map_err(|e| e.to_string())? =
                    a["name"].as_str().unwrap_or("").to_string();
                Value::Null
            }
            "pair" => {
                let action = a["action"].as_str().unwrap_or("");
                let mut devs = self.devices.lock().map_err(|e| e.to_string())?;
                let d = devs
                    .iter_mut()
                    .find(|x| x["id"] == device)
                    .ok_or("That device is gone.")?;
                match action {
                    "request" => {
                        d["pairState"] = json!(1);
                        d["pairRequested"] = json!(true);
                    }
                    "accept" => {
                        d["paired"] = json!(true);
                        d["pairState"] = json!(3);
                        d["pairRequestedByPeer"] = json!(false);
                        d["loaded"] = d["supported"].clone();
                        d["battery"] = json!({ "charge": 64, "charging": false });
                        d["signal"] = json!({ "type": "LTE", "strength": 3 });
                    }
                    "cancel" => {
                        d["pairState"] = json!(0);
                        d["pairRequested"] = json!(false);
                        d["pairRequestedByPeer"] = json!(false);
                    }
                    "unpair" => {
                        d["paired"] = json!(false);
                        d["pairState"] = json!(0);
                        d["loaded"] = json!([]);
                        d["battery"] = Value::Null;
                        d["signal"] = Value::Null;
                    }
                    _ => {}
                }
                drop(devs);
                self.emit(json!({ "kind": "devices" }));
                Value::Null
            }
            "set_plugin" => {
                self.set_enabled(
                    device,
                    a["plugin"].as_str().unwrap_or(""),
                    a["enabled"].as_bool().unwrap_or(true),
                );
                self.emit(json!({ "kind": "devices" }));
                Value::Null
            }
            "notifications" => json!(*self.notes.lock().map_err(|e| e.to_string())?),
            "notification_dismiss" => {
                let id = a["id"].as_str().unwrap_or("");
                self.notes
                    .lock()
                    .map_err(|e| e.to_string())?
                    .retain(|n| n["id"] != id);
                self.emit(json!({ "kind": "notifications", "device": "mock_pixel" }));
                Value::Null
            }
            "notification_reply" => Value::Null,
            "conversations" => {
                let h = self.history.lock().map_err(|e| e.to_string())?;
                json!(
                    h.values()
                        .filter_map(|l| l.last().cloned())
                        .collect::<Vec<_>>()
                )
            }
            "conversation_load" => Value::Null,
            "contacts" => json!(
                self.people
                    .iter()
                    .map(|c| {
                        let mut c = c.clone();
                        if let Some(o) = c.as_object_mut() {
                            o.remove("photo");
                        }
                        c
                    })
                    .collect::<Vec<_>>()
            ),
            "contact_photo" => {
                let uid = a["uid"].as_str().unwrap_or("");
                json!(
                    self.people
                        .iter()
                        .find(|c| c["uid"] == uid)
                        .and_then(|c| c["photo"].as_str())
                        .unwrap_or("")
                )
            }
            "contacts_sync" => Value::Null,
            "media" => self.media.lock().map_err(|e| e.to_string())?.clone(),
            "media_action"
            | "media_set"
            | "dial"
            | "act"
            | "attachment_fetch"
            | "send_message"
            | "key_send"
            | "text_send"
            | "pointer_move"
            | "pointer_do"
            | "open_file"
            | "open_link"
            | "apps_refresh"
            | "adb_connect"
            | "storage_close"
            | "set_launcher_setting" => Value::Null,
            "share_files" => json!(a["paths"].as_array().map_or(0, Vec::len)),
            "share_pick" => json!(2),
            "share_text" => {
                let t = a["text"].as_str().unwrap_or("").trim();
                let link = (t.starts_with("https://") || t.starts_with("http://"))
                    && !t.chars().any(char::is_whitespace);
                json!(if link { "link" } else { "text" })
            }
            "storage_state" => self.storage.lock().map_err(|e| e.to_string())?.clone(),
            "storage_open" => json!("/run/user/1000/mock_pixel/storage/emulated/0"),
            "keyboard_state" => json!(false),
            "apps" => self.apps_answer(),
            "launcher_setting" => json!(true),
            "adb_status" | "adb_look" => {
                json!({ "ok": true, "tools": { "adb": self.adb != "none", "scrcpy": self.adb != "none" },
                "paired": self.adb == "paired" || self.adb == "connected", "connected": self.connected(),
                "serial": if self.connected() { "adb-0A1B2C3D4E5F6G-AbCdEf._adb-tls-connect._tcp" } else { "" },
                "model": if self.connected() { "Pixel 9" } else { "" }, "services": [], "devices": [] })
            }
            "windows_state" => {
                json!({ "windows": if self.mirror { json!([{ "class": "ewe-mobile-screen", "title": "Pixel 9", "package": null }]) } else { json!([]) }, "died": [] })
            }
            "tools_offer" => json!(true),
            "clipboard_state" => self.clipboard_state(false),
            "clipboard_allow" => self.clipboard_state(true),
            "clipboard_autoshare" => {
                *self.auto_share.lock().map_err(|e| e.to_string())? =
                    a["on"].as_bool().unwrap_or(true);
                Value::Null
            }
            _ => return Err(format!("mock: no such command {cmd}")),
        };
        // `__shot.wrap`: the scene's change to the answer
        if let Some(w) = self.wraps.get(cmd) {
            merge(&mut out, w);
        }
        Ok(out)
    }

    fn hangs(&self, cmd: &str, _a: &Value) -> bool {
        self.hangs.iter().any(|h| h == cmd)
    }

    fn listen(&self, emit: Emit) {
        if let Ok(mut e) = self.emit.lock() {
            *e = Some(emit);
        }
    }
}

/// Merge `w` into `v`, object by object.
fn merge(v: &mut Value, w: &Value) {
    match (v, w) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, x) in b {
                merge(a.entry(k.clone()).or_insert(Value::Null), x);
            }
        }
        (v, w) => *v = w.clone(),
    }
}

/// A scene without its narrow-window suffix (`phone-w560` → `phone`).
pub fn base(scene: &str) -> &str {
    match scene.rsplit_once("-w") {
        Some((b, w)) if !w.is_empty() && w.bytes().all(|c| c.is_ascii_digit()) => b,
        _ => scene,
    }
}

/// The page a scene shows (its `page` column): its name's first part; the
/// window's own scenes show Phone, `welcome*` Devices.
pub fn page_of(scene: &str) -> Route {
    let b = base(scene);
    if b.starts_with("welcome") {
        return Route::Devices;
    }
    Route::ALL
        .iter()
        .copied()
        .find(|p| b == p.id() || b.starts_with(&format!("{}-", p.id())))
        .unwrap_or(Route::Phone)
}

/// The scene's page, then (once the answers are in, 600 ms on, as the
/// harness waited) the rest of it.
pub fn scene_start(app: &mut Mobile, scene: &str) -> Task<Message> {
    app.cx.store.route = page_of(scene);
    if base(scene) == "phone-tablet" {
        app.cx.store.remembered = "mock_tab".into();
    }
    crate::cx::after(Duration::from_millis(600), Message::Shot) // ewe-lint: allow — the harness' pause
}

/// The rest of the scene: what the harness clicked, typed or emitted.
pub fn scene(app: &mut Mobile) -> Task<Message> {
    let Some(scene) = app.launch.shot.clone() else {
        return Task::none();
    };
    let steps = scene_steps(app, &scene);
    let moments = app
        .demo_moments
        .take()
        .map(|list| Task::batch(list.into_iter().map(|v| Task::done(Message::kdc(v)))))
        .unwrap_or_else(Task::none);
    // the moments first (a call banner the scene's steps may stand under)
    moments.chain(steps)
}

fn scene_steps(app: &mut Mobile, scene: &str) -> Task<Message> {
    let b = base(scene);
    let ev = |v: Value| Task::done(Message::kdc(v));

    let phone = |m: crate::pages::phone::Msg| Task::done(Message::Page(PageMsg::Phone(m)));
    match b {
        "call-talking" => ev(
            json!({ "kind": "call", "device": "mock_pixel", "event": "talking", "number": "+1 202 555 0102", "name": "" }),
        ),
        "missed-call" => ev(
            json!({ "kind": "call", "device": "mock_pixel", "event": "missedCall", "number": "+12025550101", "name": "" }),
        ),
        "welcome-pair-error" => {
            ev(json!({ "kind": "pairError", "device": "mock_pixel", "error": "Timed out" }))
        }
        "phone-end" | "devices-end" | "welcome-end" => scroll_end(),
        "phone-ping" => phone(crate::pages::phone::Msg::Act("ping")),
        "phone-ring-error" => phone(crate::pages::phone::Msg::Act("ring")),
        "phone-browse-connecting" => phone(crate::pages::phone::Msg::Act("browse")),
        "notifications-reply" | "notifications-replied" => {
            use crate::pages::notifications::Msg as N;
            let n = |m: N| Message::Page(PageMsg::Notifications(m));
            let mut steps = vec![
                Task::done(n(N::StartReply("9".into()))),
                Task::done(n(N::Reply(crate::store::Private(
                    "Yes, saw it. Tuesday works.".into(),
                )))),
            ];
            if b == "notifications-replied" {
                steps.push(Task::done(n(N::Send("9".into()))));
            }
            Task::batch(steps)
        }
        "devices-renamed" => {
            use crate::pages::devices::Msg as D;
            let d = |m: D| Message::Page(PageMsg::Devices(m));
            Task::done(d(D::StartRename))
                .chain(Task::done(d(D::Name("ewe-desk".into()))))
                .chain(Task::done(d(D::SaveName)))
        }
        _ => {
            let r = app.showing;
            app.pages.scene(r, &mut app.cx, b)
        }
    }
}

/// A scene's "scrolled to the end" (`$end`): the page's scroll at its foot,
/// then a no-op message so the window draws it.
pub fn scroll_end() -> Task<Message> {
    ewe::iced::widget::operation::snap_to(
        crate::parts::page_scroll_id(),
        ewe::iced::widget::operation::RelativeOffset { x: 0.0, y: 1.0 },
    )
    .chain(Task::done(Message::Nothing))
}

/// The demo's `boot()` for tests: what the window reads first.
pub fn boot() -> Message {
    Message::Store(StoreMsg::Devices(devices::Msg::Boot))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_find_their_page_and_their_base() {
        assert_eq!(base("phone-w560"), "phone");
        assert_eq!(base("devices-unpair-w560"), "devices-unpair");
        assert_eq!(page_of("welcome-pairing"), Route::Devices);
        assert_eq!(page_of("notifications-reply"), Route::Notifications);
        assert_eq!(page_of("call"), Route::Phone);
        assert_eq!(page_of("boot-starting"), Route::Phone);
        assert_eq!(page_of("phone-clip-off-w700"), Route::Phone);
    }

    #[test]
    fn the_mock_answers_like_devmock() {
        let d = Demo::for_scene("welcome-pairing", true);
        let devs = d.invoke("devices", &json!({})).unwrap();
        assert_eq!(devs[0]["pairState"], 1);
        assert_eq!(devs[0]["paired"], false);
        let d = Demo::for_scene("phone-clip-off", true);
        assert_eq!(
            d.invoke("clipboard_state", &json!({ "device": "mock_pixel" }))
                .unwrap()["pcToPhone"]["on"],
            false
        );
        let d = Demo::for_scene("phone-ring-error", true);
        assert_eq!(
            d.invoke("act", &json!({})),
            Err("The phone didn’t answer.".to_string())
        );
        assert!(Demo::for_scene("boot-starting", true).hangs("status", &json!({})));
        // the faces are pictures; the book is sorted by name
        let book = people();
        assert_eq!(book[0]["name"], "Ana Tsereteli");
        let nino = book.iter().find(|c| c["uid"] == "c1").unwrap();
        assert!(
            nino["photo"]
                .as_str()
                .unwrap_or("")
                .starts_with("data:image/svg+xml")
        );
    }
}
