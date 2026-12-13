//! The window's flows on the demo's answers: what each control asks of the
//! back end — the names and the argument objects api.js sent — and that
//! opening a page, a late answer or an event sends nothing to the phone.

mod common;

use common::*;
use ewe::app::{App, Window};
use ewe::iced::{Size, window};
use ewe_mobile::Message;
use ewe_mobile::demo::Demo;
use ewe_mobile::launch::Launch;
use ewe_mobile::pages::{PageMsg, Route, devices as dev_page, notifications as notes_page, phone};
use ewe_mobile::store::{Boot, StoreMsg, devices, notes};
use serde_json::json;

/// What a page may ask on its own: reads of the daemon (none of them makes
/// the phone do anything; `conversation_load` asks it to send messages to
/// read, as opening a thread did). Everything else is an action.
const READS: [&str; 18] = [
    "status",
    "devices",
    "plugins",
    "notifications",
    "conversations",
    "conversation_load",
    "contacts",
    "contact_photo",
    "media",
    "storage_state",
    "keyboard_state",
    "apps",
    "launcher_setting",
    "adb_status",
    "adb_look",
    "windows_state",
    "clipboard_state",
    "adb_services",
];

fn writes(calls: &[(String, serde_json::Value)]) -> Vec<String> {
    calls
        .iter()
        .map(|(c, _)| c.clone())
        .filter(|c| !READS.contains(&c.as_str()))
        .collect()
}

fn page(m: PageMsg) -> Message {
    Message::Page(m)
}

#[test]
fn the_start_reads_what_app_svelte_read_and_writes_nothing() {
    let tap = Tap::new(Demo::for_scene("phone", true));
    let core = core();
    let mut run = Runner::new();
    let a = started(&tap, &core, &mut run);
    assert_eq!(a.cx.store.boot, Boot::Ready);
    assert_eq!(a.cx.store.device_id, "mock_pixel");
    let names = tap.names();
    // onMount: the launcher setting, then boot()'s look
    assert_eq!(&names[..3], ["launcher_setting", "status", "devices"]);
    for read in [
        "contacts",
        "apps",
        "notifications",
        "conversations",
        "media",
        "storage_state",
        "keyboard_state",
        "clipboard_state",
    ] {
        assert!(names.iter().any(|n| n == read), "{read} in {names:?}");
    }
    assert!(writes(&tap.calls()).is_empty(), "{:?}", tap.names());
    // every per-device read named the phone in use
    for (c, args) in tap.calls() {
        if !["status", "devices", "launcher_setting"].contains(&c.as_str()) {
            assert_eq!(args["device"], "mock_pixel", "{c}");
        }
    }
    // the data landed
    assert_eq!(a.cx.store.notes.list.len(), 6);
    assert_eq!(a.cx.store.talk.threads.len(), 6);
    assert_eq!(a.cx.store.talk.contacts.len(), 10);
    assert_eq!(a.cx.store.unread(), 1);
    assert_eq!(a.cx.store.alerts(), 4);
    assert!(a.cx.store.screen.clip.ready);
}

#[test]
fn opening_a_page_sends_nothing_to_the_phone() {
    let tap = Tap::new(Demo::for_scene("phone", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    for r in Route::ALL {
        tap.take();
        run.send(&mut a, &core, Message::Go(r));
        run.settle(&mut a, &core, SOON);
        assert_eq!(a.cx.store.route, r);
        let calls = tap.calls();
        assert!(writes(&calls).is_empty(), "{r:?}: {calls:?}");
        // the view of every page builds, and names it
        let mut ui = ewe::test::app(&a, &core);
        assert!(ui.has_text(r.label()), "{r:?}");
    }
    // Devices reads what the chosen phone may do — nothing more
    tap.take();
    run.send(&mut a, &core, Message::Go(Route::Phone));
    run.send(&mut a, &core, Message::Go(Route::Devices));
    run.settle(&mut a, &core, SOON);
    let mut names = tap.names();
    names.sort();
    // Phone looks at the clipboard as it opens (its effect); Devices reads
    // what the chosen phone may do
    assert_eq!(names, ["clipboard_state", "plugins"]);
}

#[test]
fn pairing_from_the_welcome() {
    let tap = Tap::new(Demo::for_scene("welcome", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    // nothing paired: the welcome is all there is
    assert_eq!(a.cx.store.route, Route::Devices);
    assert!(ewe::test::app(&a, &core).has_text("Link your phone"));
    tap.take();
    run.send(
        &mut a,
        &core,
        Message::Store(StoreMsg::Devices(devices::Msg::Pair(
            "mock_pixel".into(),
            "request".into(),
        ))),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.calls()[0],
        (
            "pair".to_string(),
            json!({ "device": "mock_pixel", "action": "request" })
        )
    );
    // the daemon's "devices" and the 200 ms look after it: the key shows
    assert!(tap.names().iter().any(|n| n == "devices"));
    assert_eq!(a.cx.store.devices[0].pair_state, 1);
    assert!(ewe::test::app(&a, &core).has_text("B2F0AC1E"));
    // the phone accepts: the first phone linked leads to Phone
    tap.demo.pair_done("mock_pixel");
    run.send(&mut a, &core, Message::kdc(json!({ "kind": "devices" })));
    run.settle(&mut a, &core, SOON);
    assert!(a.cx.store.paired());
    assert_eq!(a.cx.store.route, Route::Phone);
}

#[test]
fn unpair_asks_first_and_cancel_sends_nothing() {
    let tap = Tap::new(Demo::for_scene("devices", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    run.send(&mut a, &core, Message::Go(Route::Devices));
    run.settle(&mut a, &core, SOON);
    tap.take();
    let leave = || {
        page(PageMsg::Devices(dev_page::Msg::Leave(
            "mock_pixel".into(),
            "Pixel 9".into(),
        )))
    };
    run.send(&mut a, &core, leave());
    assert!(ewe::test::app(&a, &core).has_text("Unpair Pixel 9?"));
    run.send(
        &mut a,
        &core,
        page(PageMsg::Devices(dev_page::Msg::StayPaired)),
    );
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty());
    run.send(&mut a, &core, leave());
    run.send(&mut a, &core, page(PageMsg::Devices(dev_page::Msg::Unpair)));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.calls()[0],
        (
            "pair".to_string(),
            json!({ "device": "mock_pixel", "action": "unpair" })
        )
    );
}

#[test]
fn rename_and_the_features() {
    let tap = Tap::new(Demo::for_scene("devices", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    run.send(&mut a, &core, Message::Go(Route::Devices));
    run.settle(&mut a, &core, SOON);
    tap.take();
    let d = |m: dev_page::Msg| page(PageMsg::Devices(m));
    // the same name: nothing to say
    run.send(&mut a, &core, d(dev_page::Msg::StartRename));
    run.send(&mut a, &core, d(dev_page::Msg::SaveName));
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty());
    run.send(&mut a, &core, d(dev_page::Msg::StartRename));
    run.send(&mut a, &core, d(dev_page::Msg::Name("  ewe-desk ".into())));
    run.send(&mut a, &core, d(dev_page::Msg::SaveName));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("set_name"), [json!({ "name": "ewe-desk" })]);
    assert_eq!(a.cx.store.me.name, "ewe-desk");
    assert_eq!(
        a.cx.said.as_ref().map(|s| s.0.as_str()),
        Some("Phones now see this computer as **ewe-desk**")
    );
    // a feature off, then off again (the switch already shows it): one call
    tap.take();
    run.send(
        &mut a,
        &core,
        d(dev_page::Msg::SetFeature("sms".into(), false)),
    );
    run.send(
        &mut a,
        &core,
        d(dev_page::Msg::SetFeature("sms".into(), false)),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("set_plugin"),
        [json!({ "device": "mock_pixel", "plugin": "sms", "enabled": false })]
    );
    // Messages left the rail with it
    assert!(!ewe_mobile::pages::visible(&a.cx.store).contains(&Route::Messages));
}

#[test]
fn notifications_dismiss_reply_and_dismiss_all() {
    let tap = Tap::new(Demo::for_scene("notifications", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    run.send(&mut a, &core, Message::Go(Route::Notifications));
    run.settle(&mut a, &core, SOON);
    assert!(ewe::test::app(&a, &core).has_text("Dismiss 4 on the phone"));
    tap.take();
    let n = |m: notes_page::Msg| page(PageMsg::Notifications(m));
    // a reply: the reply id, not the notification's; one at a time
    tap.hang("notification_reply");
    run.send(&mut a, &core, n(notes_page::Msg::StartReply("8".into())));
    run.send(
        &mut a,
        &core,
        n(notes_page::Msg::Reply(ewe_mobile::store::Private(
            "on my way".into(),
        ))),
    );
    run.send(&mut a, &core, n(notes_page::Msg::Send("8".into())));
    run.send(&mut a, &core, n(notes_page::Msg::Send("8".into())));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("notification_reply"),
        [json!({ "device": "mock_pixel", "replyId": "r8", "text": "on my way" })]
    );
    tap.unhang("notification_reply");
    // dismiss: gone here at once, then the daemon's word
    tap.take();
    run.send(
        &mut a,
        &core,
        Message::Store(StoreMsg::Notes(notes::Msg::Dismiss("9".into()))),
    );
    assert!(!a.cx.store.notes.list.iter().any(|x| x.id == "9"));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("notification_dismiss"),
        [json!({ "device": "mock_pixel", "id": "9" })]
    );
    // dismiss all: every dismissable one, in order, then a look (and the
    // daemon's "removed" signals' one look, 150 ms on, as in 0.2.x)
    tap.take();
    run.send(
        &mut a,
        &core,
        Message::Store(StoreMsg::Notes(notes::Msg::DismissAll(vec![
            "8".into(),
            "7".into(),
        ]))),
    );
    run.settle(&mut a, &core, SOON);
    let names = tap.names();
    assert_eq!(
        tap.of("notification_dismiss"),
        [
            json!({ "device": "mock_pixel", "id": "8" }),
            json!({ "device": "mock_pixel", "id": "7" })
        ]
    );
    assert_eq!(
        &names[..2],
        ["notification_dismiss", "notification_dismiss"]
    );
    assert!(names[2..].iter().all(|n| n == "notifications"), "{names:?}");
    assert!((1..=2).contains(&names[2..].len()), "{names:?}");
}

#[test]
fn the_phone_pages_tiles() {
    let tap = Tap::new(Demo::for_scene("phone", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    tap.take();
    let p = |m: phone::Msg| page(PageMsg::Phone(m));
    run.send(&mut a, &core, p(phone::Msg::Act("ping")));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("act"),
        [json!({ "device": "mock_pixel", "action": "ping" })]
    );
    assert_eq!(
        a.cx.said.as_ref().map(|s| s.0.as_str()),
        Some("Ping sent to **Pixel 9**")
    );
    // Browse while the storage mounts: one call however often it is pressed
    tap.take();
    tap.hang("storage_open");
    run.send(&mut a, &core, p(phone::Msg::Act("browse")));
    run.send(&mut a, &core, p(phone::Msg::Act("browse")));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.names(), ["storage_open"]);
    assert!(a.cx.store.files.storage.busy);
    assert!(ewe::test::app(&a, &core).has_text("Connecting…"));
    // Send files…: ewe's picker in the back end, the count back
    tap.take();
    run.send(&mut a, &core, p(phone::Msg::Act("files")));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("share_pick"), [json!({ "device": "mock_pixel" })]);
    assert_eq!(
        a.cx.said.as_ref().map(|s| s.0.as_str()),
        Some("Sending 2 files to the phone…")
    );
    // the clipboard switch: off once, off again sends nothing more
    tap.take();
    let off = || {
        Message::Store(StoreMsg::Screen(ewe_mobile::store::screen::Msg::AutoShare(
            false,
        )))
    };
    run.send(&mut a, &core, off());
    run.send(&mut a, &core, off());
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("clipboard_autoshare"),
        [json!({ "device": "mock_pixel", "on": false })]
    );
}

#[test]
fn a_late_or_stray_answer_never_lands() {
    let tap = Tap::new(Demo::for_scene("phone", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    let before = a.cx.store.notes.list.len();
    let seq = a.cx.store.notes.seq;
    let stray = |device: &str, seq: u64| {
        Message::Store(StoreMsg::Notes(notes::Msg::Loaded {
            device: device.into(),
            seq,
            r: Ok(Vec::new()),
        }))
    };
    // another phone's answer
    run.send(&mut a, &core, stray("mock_tab", seq));
    // an older read of this phone's
    run.send(&mut a, &core, stray("mock_pixel", seq - 1));
    assert_eq!(a.cx.store.notes.list.len(), before);
    // the newest one lands
    run.send(&mut a, &core, stray("mock_pixel", seq));
    assert!(a.cx.store.notes.list.is_empty());
}

#[test]
fn the_daemons_events() {
    let tap = Tap::new(Demo::for_scene("phone", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    tap.take();
    let ev = |v| Message::kdc(v);
    run.send(
        &mut a,
        &core,
        ev(json!({ "kind": "battery", "device": "mock_pixel", "charge": 12, "charging": true })),
    );
    let b = a.cx.store.device().and_then(|d| d.battery).unwrap();
    assert_eq!((b.charge, b.charging), (12, true));
    run.send(
        &mut a,
        &core,
        ev(json!({ "kind": "call", "device": "mock_pixel", "event": "ringing", "number": "+1 202 555 0101", "name": "" })),
    );
    assert!(ewe::test::app(&a, &core).has_text("Incoming call · Nino Abashidze"));
    let seq = a.cx.store.call.as_ref().unwrap().seq;
    // an earlier call's timer does not hide this one
    run.send(&mut a, &core, Message::CallOver(seq - 1));
    assert!(a.cx.store.call.is_some());
    run.send(&mut a, &core, Message::CallOver(seq));
    assert!(a.cx.store.call.is_none());
    // another phone's notifications: not this one's to read
    run.send(
        &mut a,
        &core,
        ev(json!({ "kind": "notifications", "device": "mock_tab" })),
    );
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty(), "{:?}", tap.names());
    // this phone's: one look, 150 ms on
    run.send(
        &mut a,
        &core,
        ev(json!({ "kind": "notifications", "device": "mock_pixel" })),
    );
    run.send(
        &mut a,
        &core,
        ev(json!({ "kind": "notifications", "device": "mock_pixel" })),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.names(), ["notifications"]);
    run.send(
        &mut a,
        &core,
        ev(json!({ "kind": "call", "device": "mock_pixel", "event": "missedCall", "number": "+12025550101", "name": "" })),
    );
    assert_eq!(
        a.cx.said.as_ref().map(|s| s.0.as_str()),
        Some("Missed call from **Nino Abashidze**")
    );
}

#[test]
fn page_at_start_and_from_a_second_launch() {
    let tap = Tap::new(Demo::for_scene("phone", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = ewe_mobile::Mobile::new(
        mobile_core::api::Api::fake(tap.clone()),
        true,
        Launch {
            page: Some(Route::Notifications),
            ..Launch::default()
        },
    );
    let t = a.start();
    run.push(t);
    run.settle(&mut a, &core, SOON);
    assert_eq!(a.cx.store.route, Route::Notifications);
    let args = ewe::app::Args::parse(
        vec!["--page".into(), "devices".into()],
        std::path::PathBuf::from("/"),
    );
    let t = a.activate(&core, args);
    run.push(t);
    run.settle(&mut a, &core, SOON);
    assert_eq!(a.cx.store.route, Route::Devices);
    // an id nobody knows changes nothing
    let args = ewe::app::Args::parse(vec!["--page=sound".into()], std::path::PathBuf::from("/"));
    let t = a.activate(&core, args);
    run.push(t);
    run.settle(&mut a, &core, SOON);
    assert_eq!(a.cx.store.route, Route::Devices);
    // Ctrl+3: the third page the rail shows
    run.send(&mut a, &core, Message::Nth(2));
    assert_eq!(a.cx.store.route, Route::Contacts);
}

#[test]
fn the_window_closing_stops_what_it_started() {
    let tap = Tap::new(Demo::for_scene("phone", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    let w = Window::new(window::Id::unique(), "main", Size::new(1040.0, 700.0));
    let _ = a.window_closed(&core, w);
    assert_eq!(*tap.shut.lock().unwrap(), 1);
}

#[test]
fn boot_states() {
    let core = core();
    for (scene, words) in [
        ("boot-starting", "Connecting to the phone link…"),
        ("boot-failed", "Couldn’t reach this computer’s session"),
        ("not-installed", "KDE Connect isn’t installed"),
        ("not-running", "The phone link isn’t running"),
    ] {
        let tap = Tap::new(Demo::for_scene(scene, true));
        let mut run = Runner::new();
        let a = started(&tap, &core, &mut run);
        assert!(ewe::test::app(&a, &core).has_text(words), "{scene}");
        assert!(
            writes(&tap.calls()).iter().all(|c| c == "daemon_start"),
            "{scene}: {:?}",
            tap.names()
        );
    }
}

#[test]
fn files_dropped_on_the_window_are_offered_then_sent() {
    use ewe_mobile::store::files;
    let tap = Tap::new(Demo::for_scene("phone", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    tap.take();
    let drop = |p: &[&str]| {
        Message::Store(StoreMsg::Files(files::Msg::Dropped(
            p.iter().map(std::path::PathBuf::from).collect(),
        )))
    };
    run.send(&mut a, &core, drop(&["/home/you/a.jpg", "/home/you/b.pdf"]));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        *tap.offered.lock().unwrap(),
        ["/home/you/a.jpg", "/home/you/b.pdf"].map(std::path::PathBuf::from)
    );
    assert_eq!(
        tap.of("share_files"),
        [json!({ "device": "mock_pixel", "paths": ["/home/you/a.jpg", "/home/you/b.pdf"] })]
    );
    assert_eq!(
        a.cx.said.as_ref().map(|s| s.0.as_str()),
        Some("Sending 2 files to the phone…")
    );
    // out of reach: a drop is not taken (App.svelte's `dropping` was false)
    let tap = Tap::new(Demo::for_scene("phone-away", true));
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    tap.take();
    run.send(&mut a, &core, drop(&["/home/you/a.jpg"]));
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty());
    assert!(tap.offered.lock().unwrap().is_empty());
}

#[test]
fn what_the_phone_holds_never_reaches_a_log() {
    // `{:?}` of every message that carries a phone's words: ids only
    let tap = Tap::new(Demo::for_scene("phone", true));
    let core = core();
    let mut run = Runner::new();
    let a = started(&tap, &core, &mut run);
    let logged = format!("{:?}", run.log);
    for secret in [
        "gate code",
        "Nino Abashidze",
        "+1 202 555",
        "schedule for next week",
        "Suliko",
        "Elene",
    ] {
        assert!(!logged.contains(secret), "{secret} in the log");
    }
    let n = &a.cx.store.notes.list[0];
    assert!(!format!("{n:?}").contains(&n.text));
    let ev = Message::kdc(
        json!({ "kind": "message", "device": "mock_pixel", "msg": { "body": "secret words" } }),
    );
    assert!(!format!("{ev:?}").contains("secret words"));
}
