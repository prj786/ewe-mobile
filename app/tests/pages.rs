//! The window held across all ten pages (phase 3): every `--page <id>`
//! handed to a running window, opening every page sends nothing to the
//! phone, what the phone holds never reaches a log whatever page it passed
//! through, and a phone that goes out of reach in the middle of an action on
//! any page leaves no busy state behind and is asked to do nothing more.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use ewe::app::{App, Args, Core};
use ewe::iced::widget::text_editor::{Action, Edit};
use ewe_mobile::demo::Demo;
use ewe_mobile::pages::{
    PageMsg, Route, apps, contacts, devices as dev_page, files as files_page, media as media_page,
    messages, notifications, phone, remote, screen,
};
use ewe_mobile::store::{Private, StoreMsg, devices, talk};
use ewe_mobile::{Message, Mobile};
use mobile_core::api::Fake;
use serde_json::{Value, json};

/// What a page may ask on its own: reads of the daemon and of this
/// computer — none of them makes the phone do anything (`conversation_load`
/// asks it to send messages to read, as opening a thread did).
const READS: [&str; 19] = [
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
    "apps_scrcpy",
];

fn writes(calls: &[(String, Value)]) -> Vec<String> {
    calls
        .iter()
        .map(|(c, _)| c.clone())
        .filter(|c| !READS.contains(&c.as_str()))
        .collect()
}

fn has(a: &Mobile, core: &Core, words: &str) -> bool {
    ewe::test::app(a, core).has_text(words)
}

fn on(scene: &str) -> (Arc<Tap>, Core, Runner, Mobile) {
    let tap = Tap::new(Demo::for_scene(scene, true));
    let core = core();
    let mut run = Runner::new();
    let a = started(&tap, &core, &mut run);
    (tap, core, run, a)
}

fn page(m: PageMsg) -> Message {
    Message::Page(m)
}

fn hand_over(run: &mut Runner, a: &mut Mobile, core: &Core, argv: &[&str]) {
    let args = Args::parse(
        argv.iter().map(|s| s.to_string()).collect(),
        std::path::PathBuf::from("/"),
    );
    let t = a.activate(core, args);
    run.push(t);
    run.settle(a, core, SOON);
}

#[test]
fn every_page_id_is_handed_to_the_running_window() {
    // `ewe-mobile --page <id>` while the window is open: the shell's Quick
    // settings, a phone notification's click, the dock — the ten ids, both
    // spellings; an id nobody knows changes nothing
    let (tap, core, mut run, mut a) = on("phone");
    for r in Route::ALL {
        tap.take();
        hand_over(&mut run, &mut a, &core, &["--page", r.id()]);
        assert_eq!(a.cx.store.route, r, "--page {}", r.id());
        assert!(has(&a, &core, r.label()), "{} on screen", r.id());
        assert!(writes(&tap.calls()).is_empty(), "{r:?}: {:?}", tap.names());
        hand_over(&mut run, &mut a, &core, &["--page", "phone"]);
        hand_over(&mut run, &mut a, &core, &[&format!("--page={}", r.id())]);
        assert_eq!(a.cx.store.route, r, "--page={}", r.id());
    }
    for bad in [
        &["--page", "sound"][..],
        &["--page=settings"],
        &["--page"],
        &["--page", ""],
    ] {
        hand_over(&mut run, &mut a, &core, bad);
        assert_eq!(a.cx.store.route, Route::Devices, "{bad:?}");
    }
    // the first --page wins (lib.rs' order)
    hand_over(
        &mut run,
        &mut a,
        &core,
        &["--page", "media", "--page", "files"],
    );
    assert_eq!(a.cx.store.route, Route::Media);
}

#[test]
fn opening_all_ten_pages_sends_nothing_to_the_phone() {
    // every page, by the rail and by a hand-over, one after another and back:
    // only reads go out
    let (tap, core, mut run, mut a) = on("phone");
    tap.take();
    for r in Route::ALL.into_iter().chain(Route::ALL.into_iter().rev()) {
        run.send(&mut a, &core, Message::Go(r));
        run.settle(&mut a, &core, SOON);
        assert!(has(&a, &core, r.label()), "{r:?}");
    }
    for r in Route::ALL {
        hand_over(&mut run, &mut a, &core, &["--page", r.id()]);
    }
    let calls = tap.calls();
    assert!(writes(&calls).is_empty(), "{:?}", writes(&calls));
    // and with the phone out of reach, not even the per-device reads
    let (tap, core, mut run, mut a) = on("phone-away");
    tap.take();
    for r in Route::ALL {
        run.send(&mut a, &core, Message::Go(r));
        run.settle(&mut a, &core, SOON);
    }
    let calls = tap.calls();
    assert!(writes(&calls).is_empty(), "{:?}", writes(&calls));
}

#[test]
fn what_the_phone_holds_never_reaches_a_log_on_any_page() {
    // SMS, numbers, contacts, notifications, clipboard text, the names of
    // files on the phone, app icons and names — through every page and its
    // controls: every message the window handled, the store, every page's
    // state print ids and counts only
    let (_tap, core, mut run, mut a) = on("phone");
    let send = |run: &mut Runner, a: &mut Mobile, m: Message| {
        run.send(a, &core, m);
    };
    for r in Route::ALL {
        send(&mut run, &mut a, Message::Go(r));
        run.settle(&mut a, &core, SOON);
    }
    // Messages: a thread, a message typed and sent, a search, a new number
    send(&mut run, &mut a, Message::OpenThread(1));
    send(
        &mut run,
        &mut a,
        page(PageMsg::Messages(messages::Msg::Edit(Private(
            Action::Edit(Edit::Paste(Arc::new("my secret words".into()))),
        )))),
    );
    send(
        &mut run,
        &mut a,
        page(PageMsg::Messages(messages::Msg::Send)),
    );
    send(
        &mut run,
        &mut a,
        page(PageMsg::Messages(messages::Msg::Query(Private(
            "lomidze".into(),
        )))),
    );
    run.settle(&mut a, &core, SOON);
    // Contacts: a search, a person, dialled
    send(&mut run, &mut a, Message::Go(Route::Contacts));
    send(
        &mut run,
        &mut a,
        page(PageMsg::Contacts(contacts::Msg::Query(Private(
            "abashidze".into(),
        )))),
    );
    send(
        &mut run,
        &mut a,
        page(PageMsg::Contacts(contacts::Msg::Select("c1".into()))),
    );
    send(
        &mut run,
        &mut a,
        Message::Store(StoreMsg::Talk(talk::Msg::Dial(Private(
            "+1 202 555 0101".into(),
        )))),
    );
    run.settle(&mut a, &core, SOON);
    // Notifications: a reply typed and sent
    send(&mut run, &mut a, Message::Go(Route::Notifications));
    run.settle(&mut a, &core, SOON);
    send(
        &mut run,
        &mut a,
        page(PageMsg::Notifications(notifications::Msg::StartReply(
            "9".into(),
        ))),
    );
    send(
        &mut run,
        &mut a,
        page(PageMsg::Notifications(notifications::Msg::Reply(Private(
            "typed reply words".into(),
        )))),
    );
    send(
        &mut run,
        &mut a,
        page(PageMsg::Notifications(notifications::Msg::Send("9".into()))),
    );
    run.settle(&mut a, &core, SOON);
    // Files: a line for the phone's clipboard, a file the phone sent
    send(&mut run, &mut a, Message::Go(Route::Files));
    send(
        &mut run,
        &mut a,
        page(PageMsg::Files(files_page::Msg::Text(
            "Shopping list: bread".into(),
        ))),
    );
    send(
        &mut run,
        &mut a,
        page(PageMsg::Files(files_page::Msg::Submit)),
    );
    send(
        &mut run,
        &mut a,
        Message::kdc(
            json!({ "kind": "received", "device": "mock_pixel", "path": "/home/you/Downloads/IMG_2041.jpg" }),
        ),
    );
    run.settle(&mut a, &core, SOON);
    // Remote: keys typed, text pasted
    send(&mut run, &mut a, Message::Go(Route::Remote));
    run.settle(&mut a, &core, SOON);
    send(
        &mut run,
        &mut a,
        page(PageMsg::Remote(remote::Msg::Typing(true))),
    );
    send(
        &mut run,
        &mut a,
        page(PageMsg::Remote(remote::Msg::Key(
            Private("q".into()),
            Default::default(),
            Private("q".into()),
        ))),
    );
    send(
        &mut run,
        &mut a,
        page(PageMsg::Remote(remote::Msg::Text(Private(
            "pasted secret".into(),
        )))),
    );
    run.settle(&mut a, &core, SOON);
    // Apps: a search; Screen: a pairing code
    send(&mut run, &mut a, Message::Go(Route::Apps));
    send(
        &mut run,
        &mut a,
        page(PageMsg::Apps(apps::Msg::Query(Private("zzsecretq".into())))),
    );
    send(&mut run, &mut a, Message::Go(Route::Screen));
    send(
        &mut run,
        &mut a,
        page(PageMsg::Screen(screen::Msg::Code(Private("424242".into())))),
    );
    run.settle(&mut a, &core, SOON);
    let p = &a.pages;
    let printed = format!(
        "{:?}\n{:?}\n{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        run.log,
        a.cx.store,
        p.phone,
        p.messages,
        p.contacts,
        p.notifications,
        p.media,
        p.files,
        p.screen,
        p.apps,
        p.remote,
        p.devices
    );
    for secret in [
        // SMS and what was typed for one
        "gate code",
        "my secret words",
        "Thanks",
        // numbers, names, the address book
        "202 555",
        "2025550",
        "Abashidze",
        "abashidze",
        "Lomidze",
        "lomidze",
        "example.org",
        // notifications and a reply
        "schedule for next week",
        "khachapuri",
        "Elene",
        "typed reply words",
        // the clipboard / a line for it, keys and pasted text
        "Shopping list",
        "pasted secret",
        // files on the phone
        "IMG_2041",
        // what is playing
        "Suliko",
        // app icons (data: URLs, PNG base64) and the apps' names
        "data:image",
        "iVBOR",
        "WhatsApp",
        "zzsecretq",
        // a pairing code
        "424242",
    ] {
        if let Some(i) = printed.find(secret) {
            let from = printed[..i]
                .char_indices()
                .rev()
                .nth(200)
                .map_or(0, |(j, _)| j);
            let to = (i + 80).min(printed.len());
            let to = (to..printed.len())
                .find(|j| printed.is_char_boundary(*j))
                .unwrap_or(printed.len());
            panic!("{secret} in a debug print: …{}…", &printed[from..to]);
        }
    }
    // the screen store's answers print counts (review: an app icon's data:
    // URL reached {:?} through AppsLoaded)
    assert!(!a.cx.store.screen.apps.list.is_empty());
    assert!(
        a.cx.store.screen.apps.list.iter().any(|x| x.icon.is_some()),
        "the demo's icons decoded"
    );
}

#[test]
fn files_dropped_on_the_rail_go_to_the_phone_too() {
    // lead decision (phase 3): the whole window takes a drop — the rail
    // too — and the veil shows over the pane wherever the drag is
    use ewe::iced::{Event, Point, window};
    use ewe::transfer::{self, Action, Payload};
    let redraw = || Event::Window(window::Event::RedrawRequested(std::time::Instant::now()));
    let id = window::Id::unique();
    // over the rail (196 px wide at 1040), near its foot
    let rail = Point::new(60.0, 600.0);
    let payload = Payload {
        paths: vec![std::path::PathBuf::from("/home/you/a.jpg")],
        text: None,
    };
    let (tap, core, mut run, mut a) = on("phone");
    let msgs = {
        let mut ui = ewe::test::app(&a, &core);
        transfer::simulate_hover(id, rail, vec![transfer::URI_LIST.into()]);
        ui.simulate([redraw()]);
        assert!(
            ui.has_text("Drop to send to Pixel 9"),
            "the veil over the pane"
        );
        transfer::simulate_drop(id, rail, payload.clone(), Action::Copy);
        ui.simulate([redraw()]);
        ui.messages()
    };
    transfer::simulate_leave();
    let dropped: Vec<Message> = msgs
        .into_iter()
        .filter(|m| matches!(m, Message::Store(StoreMsg::Files(_))))
        .collect();
    assert_eq!(dropped.len(), 1, "the drop on the rail was taken");
    tap.take();
    for m in dropped {
        run.send(&mut a, &core, m);
    }
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("share_files"),
        [json!({ "device": "mock_pixel", "paths": ["/home/you/a.jpg"] })]
    );
    // out of reach: no target anywhere, nothing taken, no veil
    let (_tap, core, _run, a) = on("phone-away");
    let msgs = {
        let mut ui = ewe::test::app(&a, &core);
        transfer::simulate_hover(id, rail, vec![transfer::URI_LIST.into()]);
        ui.simulate([redraw()]);
        assert!(!ui.has_text("Drop to send to Pixel 9"));
        transfer::simulate_drop(id, rail, payload, Action::Copy);
        ui.simulate([redraw()]);
        ui.messages()
    };
    transfer::simulate_leave();
    assert!(
        !msgs
            .iter()
            .any(|m| matches!(m, Message::Store(StoreMsg::Files(_)))),
        "nothing taken out of reach"
    );
}

/// A phone out of reach from now on: the daemon's list says so and the
/// window looks again (what its `devices` event does).
fn goes_away(tap: &Tap, run: &mut Runner, a: &mut Mobile, core: &Core) {
    let mut list = tap
        .demo
        .invoke("devices", &json!({}))
        .expect("the demo's devices");
    for d in list.as_array_mut().into_iter().flatten() {
        d["reachable"] = json!(false);
    }
    tap.answer("devices", Ok(list));
    run.send(
        a,
        core,
        Message::Store(StoreMsg::Devices(devices::Msg::Look(None))),
    );
}

/// One page's action that takes its time.
struct Case {
    route: Route,
    /// what the page does first (a thread opened, a reply started)
    before: Vec<Message>,
    /// the command that answers late
    slow: &'static str,
    act: Vec<Message>,
    busy: fn(&Mobile) -> bool,
    /// what may still go out after the phone left: what was in a line
    /// before it did (Remote's calls go in order, as 0.2.x's chain did)
    queued: &'static [&'static str],
}

#[test]
fn a_phone_that_leaves_mid_action_leaves_no_busy_state_on_any_page() {
    let late = Duration::from_secs(3);
    let p = |m: PageMsg| Message::Page(m);
    let cases = vec![
        Case {
            route: Route::Phone,
            before: vec![],
            slow: "act",
            act: vec![p(PageMsg::Phone(phone::Msg::Act("ring")))],
            busy: |a| !a.pages.phone.busy.is_empty(),
            queued: &[],
        },
        Case {
            route: Route::Messages,
            before: vec![
                Message::OpenThread(2),
                p(PageMsg::Messages(messages::Msg::Edit(Private(
                    Action::Edit(Edit::Paste(Arc::new("on my way".into()))),
                )))),
            ],
            slow: "send_message",
            act: vec![p(PageMsg::Messages(messages::Msg::Send))],
            busy: |a| a.cx.store.talk.pending.iter().any(|x| x.handing),
            queued: &[],
        },
        Case {
            route: Route::Contacts,
            before: vec![],
            slow: "contacts_sync",
            act: vec![Message::Store(StoreMsg::Talk(talk::Msg::SyncContacts))],
            busy: |a| a.cx.store.talk.syncing,
            queued: &[],
        },
        Case {
            route: Route::Notifications,
            before: vec![
                p(PageMsg::Notifications(notifications::Msg::StartReply(
                    "9".into(),
                ))),
                p(PageMsg::Notifications(notifications::Msg::Reply(Private(
                    "on my way".into(),
                )))),
            ],
            slow: "notification_reply",
            act: vec![p(PageMsg::Notifications(notifications::Msg::Send(
                "9".into(),
            )))],
            busy: |a| a.pages.notifications.sending,
            queued: &[],
        },
        Case {
            route: Route::Media,
            before: vec![],
            slow: "watch_here",
            act: vec![p(PageMsg::Media(media_page::Msg::Watch))],
            busy: |a| a.cx.store.media.watching.is_some(),
            queued: &[],
        },
        Case {
            route: Route::Files,
            before: vec![],
            slow: "storage_open",
            act: vec![Message::Store(StoreMsg::Files(
                ewe_mobile::store::files::Msg::Open,
            ))],
            busy: |a| a.cx.store.files.storage.busy,
            queued: &[],
        },
        Case {
            route: Route::Screen,
            before: vec![],
            slow: "screen_start",
            act: vec![p(PageMsg::Screen(screen::Msg::Mirror))],
            busy: |a| a.pages.screen.starting,
            queued: &[],
        },
        Case {
            route: Route::Apps,
            before: vec![],
            slow: "app_open",
            act: vec![p(PageMsg::Apps(apps::Msg::Open(
                "com.whatsapp".into(),
                "here",
            )))],
            busy: |a| !a.pages.apps.busy.is_empty(),
            queued: &[],
        },
        Case {
            // Back is out (slow), Home waits its turn behind it
            route: Route::Remote,
            before: vec![],
            slow: "pointer_do",
            act: vec![
                p(PageMsg::Remote(remote::Msg::Button("backclick"))),
                p(PageMsg::Remote(remote::Msg::Button("middleclick"))),
            ],
            busy: |a| !a.pages.remote.line.waiting().is_empty(),
            queued: &["pointer_do"],
        },
        Case {
            route: Route::Devices,
            before: vec![
                p(PageMsg::Devices(dev_page::Msg::StartRename)),
                p(PageMsg::Devices(dev_page::Msg::Name("ewe-desk".into()))),
            ],
            slow: "set_name",
            act: vec![p(PageMsg::Devices(dev_page::Msg::SaveName))],
            busy: |a| a.pages.devices.saving,
            queued: &[],
        },
    ];
    for c in cases {
        let (tap, core, mut run, mut a) = on("phone");
        run.send(&mut a, &core, Message::Go(c.route));
        run.settle(&mut a, &core, SOON);
        for m in c.before {
            run.send(&mut a, &core, m);
            run.settle(&mut a, &core, SOON);
        }
        tap.slow(c.slow, late);
        for m in c.act {
            run.send(&mut a, &core, m);
        }
        // the action is out
        run.run(&mut a, &core, Duration::from_millis(200), |_| false);
        assert!(
            tap.names().iter().any(|n| n == c.slow),
            "{:?}: {} asked",
            c.route,
            c.slow
        );
        assert!((c.busy)(&a), "{:?}: busy while {} is out", c.route, c.slow);
        // the phone leaves; then the answer comes
        goes_away(&tap, &mut run, &mut a, &core);
        tap.take();
        run.settle(&mut a, &core, Duration::from_secs(10));
        assert!(!a.cx.store.usable(), "{:?}: away", c.route);
        assert!(!(c.busy)(&a), "{:?}: still busy", c.route);
        // nothing more was asked of the phone that left
        let calls = tap.calls();
        let after: Vec<String> = writes(&calls)
            .into_iter()
            .filter(|w| !c.queued.contains(&w.as_str()))
            .collect();
        assert!(after.is_empty(), "{:?}: {:?}", c.route, after);
        // the page shows it, and builds
        if c.route != Route::Devices {
            assert!(
                has(&a, &core, "Pixel 9 isn’t in reach"),
                "{:?}: route {:?}, boot {:?}, device {:?}",
                c.route,
                a.cx.store.route,
                a.cx.store.boot,
                a.cx.store.device()
            );
        }
    }
}
