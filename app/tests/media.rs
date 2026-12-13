//! The files + media slice's flows on the demo's answers (devmock.js as a
//! Fake, every call written down): what each control of the Media and Files
//! pages asks of the back end — the names and the argument objects api.js
//! sent — that opening them writes nothing, that the position ticks only
//! while Media is shown, that the volume holds its value until the phone
//! reports it, Watch here, the phone's storage, sending, drops, and that no
//! late answer lands where it no longer belongs. Nothing reaches a phone, a
//! bus, sshfs or xdg-open.

mod common;

use std::sync::Arc;

use common::*;
use ewe::app::{App, Core};
use ewe_mobile::demo::Demo;
use ewe_mobile::launch::Launch;
use ewe_mobile::pages::{PageMsg, Route, files as files_page, media as media_page};
use ewe_mobile::store::talk::{self, Private};
use ewe_mobile::store::{StoreMsg, files, media, screen};
use ewe_mobile::{Message, Mobile};
use serde_json::json;

fn media_msg(m: media_page::Msg) -> Message {
    Message::Page(PageMsg::Media(m))
}

fn files_msg(m: files_page::Msg) -> Message {
    Message::Page(PageMsg::Files(m))
}

fn store_files(m: files::Msg) -> Message {
    Message::Store(StoreMsg::Files(m))
}

/// The one `dial` (the talk store's: Contacts, Messages' head, Files).
fn dial(number: &str) -> Message {
    Message::Store(StoreMsg::Talk(talk::Msg::Dial(Private(number.into()))))
}

/// The window on `scene`'s answers, started, on `page`, the calls so far
/// forgotten.
fn on(scene: &str, page: Route) -> (Arc<Tap>, Mobile, Runner, Core) {
    let tap = Tap::new(Demo::for_scene(scene, true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    run.send(&mut a, &core, Message::Go(page));
    run.settle(&mut a, &core, SOON);
    tap.take();
    (tap, a, run, core)
}

/// `--shot=<scene>`: the window as the scene sets it up (its page, its
/// answers, its clicks), settled.
fn shot(scene: &str) -> (Arc<Tap>, Mobile, Core) {
    let tap = Tap::new(Demo::for_scene(scene, true));
    let core = core();
    let mut run = Runner::new();
    let mut a = Mobile::new(
        mobile_core::api::Api::fake(tap.clone()),
        true,
        Launch {
            shot: Some(scene.into()),
            ..Launch::default()
        },
    );
    a.demo_moments = Some(tap.demo.moments.clone());
    let t = a.start();
    run.push(t);
    let t = ewe_mobile::demo::scene_start(&mut a, scene);
    run.push(t);
    run.settle(&mut a, &core, SOON);
    (tap, a, core)
}

fn has(a: &Mobile, core: &Core, words: &str) -> bool {
    ewe::test::app(a, core).has_text(words)
}

fn said(a: &Mobile) -> Option<&str> {
    a.cx.said.as_ref().map(|s| s.0.as_str())
}

fn playing(a: &Mobile) -> &media::Playing {
    a.cx.store.media.now.as_ref().expect("the phone's player")
}

// ── Media ───────────────────────────────────────────────────────────────────

#[test]
fn opening_media_and_files_writes_nothing() {
    let tap = Tap::new(Demo::for_scene("phone", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    tap.take();
    // Media reads whether the screen link is up (Spotify plays: Watch here
    // needs it) — once, however often the window updates
    run.send(&mut a, &core, Message::Go(Route::Media));
    run.settle(&mut a, &core, SOON);
    run.send(&mut a, &core, Message::Tick);
    run.settle(&mut a, &core, SOON);
    // (a look that starts no adb server: review 2)
    assert_eq!(tap.names(), ["adb_look"]);
    assert_eq!(tap.of("adb_look"), [json!({ "device": "mock_pixel" })]);
    tap.take();
    run.send(&mut a, &core, Message::Go(Route::Files));
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty(), "{:?}", tap.names());
    assert!(has(&a, &core, "Drop files here, or choose them…"));
    assert!(has(&a, &core, "Browse Pixel 9"));
}

#[test]
fn the_controls_ask_what_media_svelte_asked() {
    let (tap, mut a, mut run, core) = on("phone", Route::Media);
    assert!(has(&a, &core, "Suliko"));
    assert!(has(&a, &core, "Trio Mandili · With Love"));
    assert!(has(&a, &core, "1:04"));
    assert!(has(&a, &core, "3:21"));
    assert!(has(&a, &core, "56%"));
    // play/pause answers at once, the phone's report follows
    run.send(&mut a, &core, media_msg(media_page::Msg::Do("PlayPause")));
    assert!(!playing(&a).playing);
    run.settle(&mut a, &core, SOON);
    run.send(&mut a, &core, media_msg(media_page::Msg::Do("Next")));
    run.send(&mut a, &core, media_msg(media_page::Msg::Do("Previous")));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("media_action"),
        [
            json!({ "device": "mock_pixel", "action": "PlayPause" }),
            json!({ "device": "mock_pixel", "action": "Next" }),
            json!({ "device": "mock_pixel", "action": "Previous" }),
        ]
    );
    // the phone said so (a `media` event): read again
    assert!(tap.names().iter().any(|n| n == "media"));
    assert!(has(&a, &core, "Tsintskaro"));
    tap.take();

    // the players: the one shown sends nothing, another is asked for
    run.send(
        &mut a,
        &core,
        media_msg(media_page::Msg::Player("Spotify".into())),
    );
    run.settle(&mut a, &core, SOON);
    assert!(tap.of("media_set").is_empty());
    let mut ui = ewe::test::app(&a, &core);
    ui.click_text("YouTube");
    let clicked = ui.messages();
    for msg in clicked {
        run.send(&mut a, &core, msg);
    }
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("media_set"),
        [json!({ "device": "mock_pixel", "what": "player", "value": "YouTube" })]
    );
    assert!(has(&a, &core, "How sheep are sheared"));
    tap.take();

    // the position: written on release, where the thumb was let go
    run.send(&mut a, &core, media_msg(media_page::Msg::Seek(120_000.0)));
    assert!(has(&a, &core, "2:00"), "the time follows the thumb");
    run.send(&mut a, &core, media_msg(media_page::Msg::Seeked));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("media_set"),
        [json!({ "device": "mock_pixel", "what": "position", "value": 120000 })]
    );
    assert_eq!(playing(&a).position, 120_000);
    // a release without a move sends nothing
    tap.take();
    run.send(&mut a, &core, media_msg(media_page::Msg::Seeked));
    run.send(&mut a, &core, media_msg(media_page::Msg::VolumeSet));
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty(), "{:?}", tap.names());
}

#[test]
fn the_volume_holds_its_value_until_the_phone_reports_it() {
    let (tap, mut a, mut run, core) = on("phone", Route::Media);
    // re-picking the value shown sends nothing
    run.send(&mut a, &core, media_msg(media_page::Msg::Volume(56.0)));
    run.send(&mut a, &core, media_msg(media_page::Msg::VolumeSet));
    run.settle(&mut a, &core, SOON);
    assert!(tap.of("media_set").is_empty());

    // the phone is slow: what it reports meanwhile is the old volume
    tap.answer(
        "media",
        Ok(json!({ "player": "Spotify", "players": ["Spotify", "YouTube"], "title": "Suliko", "playing": true, "canSeek": true, "length": 201000, "position": 64000, "volume": 56 })),
    );
    run.send(&mut a, &core, media_msg(media_page::Msg::Volume(30.4)));
    assert!(has(&a, &core, "30%"), "the thumb's value while dragging");
    run.send(&mut a, &core, media_msg(media_page::Msg::VolumeSet));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("media_set"),
        [json!({ "device": "mock_pixel", "what": "volume", "value": 30 })]
    );
    // the demo's `media` event brought the stale report in: the slider
    // holds 30 (no fighting)
    assert_eq!(playing(&a).volume, 56);
    assert!(has(&a, &core, "30%"));
    assert!(!has(&a, &core, "56%"));
    assert_eq!(a.pages.media.volume.shown(56), 30);

    // the phone reports what was sent: the hold lets go…
    tap.answer(
        "media",
        Ok(json!({ "player": "Spotify", "players": ["Spotify", "YouTube"], "title": "Suliko", "playing": true, "length": 201000, "volume": 30 })),
    );
    run.send(
        &mut a,
        &core,
        Message::kdc(json!({ "kind": "media", "device": "mock_pixel" })),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(a.pages.media.volume, media_page::Hold::default());
    // …and the next report is the phone's own
    tap.answer(
        "media",
        Ok(json!({ "player": "Spotify", "players": ["Spotify", "YouTube"], "title": "Suliko", "playing": true, "length": 201000, "volume": 40 })),
    );
    run.send(
        &mut a,
        &core,
        Message::kdc(json!({ "kind": "media", "device": "mock_pixel" })),
    );
    run.settle(&mut a, &core, SOON);
    assert!(has(&a, &core, "40%"));
}

#[test]
fn the_position_ticks_only_while_media_is_shown_and_something_plays() {
    let (_tap, mut a, mut run, core) = on("phone", Route::Phone);
    let base = App::subscription(&a).units();
    run.send(&mut a, &core, Message::Go(Route::Media));
    run.settle(&mut a, &core, SOON);
    assert!(playing(&a).playing);
    assert_eq!(App::subscription(&a).units(), base + 1, "the 500 ms clock");
    // paused: the bar stands still, no clock
    run.send(&mut a, &core, media_msg(media_page::Msg::Do("PlayPause")));
    assert_eq!(App::subscription(&a).units(), base);
    run.send(&mut a, &core, media_msg(media_page::Msg::Do("PlayPause")));
    assert_eq!(App::subscription(&a).units(), base + 1);
    // another page: no clock, though it plays
    run.send(&mut a, &core, Message::Go(Route::Files));
    run.settle(&mut a, &core, SOON);
    assert!(playing(&a).playing);
    assert_eq!(App::subscription(&a).units(), base);
}

#[test]
fn the_position_counts_on_from_the_last_report() {
    let (_tap, mut a, mut run, core) = on("phone", Route::Media);
    let now = a.pages.media.now;
    let at = a.cx.store.media.at;
    assert_eq!(media::position(&a.cx, now), 64_000);
    assert_eq!(media::position(&a.cx, at + 5_000), 69_000);
    // never past the end, never before the start
    assert_eq!(media::position(&a.cx, at + 10_000_000), 201_000);
    // paused: it stands
    run.send(&mut a, &core, media_msg(media_page::Msg::Do("PlayPause")));
    assert_eq!(media::position(&a.cx, at + 5_000), 64_000);
}

#[test]
fn watch_here_runs_one_at_a_time_and_says_how_it_went() {
    // YouTube: the video moves to the browser here, paused on the phone
    let (tap, mut a, mut run, core) = on("phone", Route::Media);
    run.send(
        &mut a,
        &core,
        media_msg(media_page::Msg::Player("YouTube".into())),
    );
    run.settle(&mut a, &core, SOON);
    tap.take();
    tap.hang("watch_here");
    let mut ui = ewe::test::app(&a, &core);
    ui.click_text("Watch here");
    for msg in ui.messages() {
        run.send(&mut a, &core, msg);
    }
    run.send(&mut a, &core, media_msg(media_page::Msg::Watch));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("watch_here"), [json!({ "device": "mock_pixel" })]);
    assert!(has(&a, &core, "Finding the video…"));

    let (tap, mut a, mut run, core) = on("phone", Route::Media);
    run.send(
        &mut a,
        &core,
        media_msg(media_page::Msg::Player("YouTube".into())),
    );
    run.settle(&mut a, &core, SOON);
    tap.take();
    run.send(&mut a, &core, media_msg(media_page::Msg::Watch));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        said(&a),
        Some("**How sheep are sheared** is playing here. Paused on Pixel 9.")
    );
    // the phone paused: read again (the answer's `mediaSoon` and the
    // phone's own `media` event); the button is back
    let names = tap.names();
    assert_eq!(names[0], "watch_here");
    assert!(
        names.len() > 1 && names[1..].iter().all(|n| n == "media"),
        "{names:?}"
    );
    assert!(!playing(&a).playing);
    assert!(has(&a, &core, "Watch here"));
    assert!(a.cx.store.media.watching.is_none());

    // anything else: the phone's screen (the link is up), the mirror
    // windows looked at after it
    let (tap, mut a, mut run, core) = on("phone", Route::Media);
    tap.hang("watch_here");
    run.send(&mut a, &core, media_msg(media_page::Msg::Watch));
    run.settle(&mut a, &core, SOON);
    assert!(has(&a, &core, "Opening the screen…"));
    let (tap, mut a, mut run, core) = on("phone", Route::Media);
    run.send(&mut a, &core, media_msg(media_page::Msg::Watch));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        said(&a),
        Some("Showing **Pixel 9**’s screen here, with its sound")
    );
    assert_eq!(tap.names(), ["watch_here", "windows_state"]);

    // what the back end refused, in its words
    let (tap, mut a, mut run, core) = on("phone", Route::Media);
    tap.answer(
        "watch_here",
        Ok(json!({ "ok": false, "error": "cannot-move", "message": "Only YouTube can move here; switch on the screen link to watch anything else here." })),
    );
    run.send(&mut a, &core, media_msg(media_page::Msg::Watch));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        a.cx.said.clone(),
        Some((
            "Only YouTube can move here; switch on the screen link to watch anything else here."
                .into(),
            ewe_mobile::cx::Said::Warning
        ))
    );
    tap.answer("watch_here", Err(String::new()));
    run.send(&mut a, &core, media_msg(media_page::Msg::Watch));
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), Some("Couldn’t move it here."));
}

#[test]
fn watch_here_needs_the_screen_link_for_anything_but_youtube() {
    let (tap, mut a, mut run, core) = on("media-nolink", Route::Media);
    assert!(has(&a, &core, "Suliko"));
    assert!(!has(&a, &core, "Watch here"));
    assert_eq!(a.cx.store.screen.adb.as_ref().unwrap()["connected"], false);
    run.send(
        &mut a,
        &core,
        media_msg(media_page::Msg::Player("YouTube".into())),
    );
    run.settle(&mut a, &core, SOON);
    assert!(has(&a, &core, "Watch here"));
    // the link was asked once, never again for YouTube
    assert!(tap.of("adb_look").is_empty());
    // out of reach: nothing to watch from
    let (_tap, a, _run, core) = on("media-away", Route::Media);
    assert!(has(&a, &core, "Nothing read yet"));
    assert!(!has(&a, &core, "Watch here"));
}

#[test]
fn a_late_answer_never_lands_on_another_phone() {
    let (_tap, mut a, mut run, core) = on("phone", Route::Media);
    // the link of a phone no longer in use
    let seq = a.cx.store.screen.adb_seq;
    run.send(
        &mut a,
        &core,
        Message::Store(StoreMsg::Screen(screen::Msg::AdbLoaded {
            device: "mock_tab".into(),
            seq,
            r: Ok(json!({ "connected": false })),
        })),
    );
    assert_eq!(a.cx.store.screen.adb.as_ref().unwrap()["connected"], true);
    // an older read of the player answers after a newer one
    let seq = a.cx.store.media.seq;
    run.send(
        &mut a,
        &core,
        Message::Store(StoreMsg::Media(media::Msg::Loaded {
            device: "mock_pixel".into(),
            seq: seq - 1,
            r: Err("late".into()),
        })),
    );
    assert!(a.cx.store.media.now.is_some());
    // the storage of another phone, a stale look at this one's
    let seq = a.cx.store.files.storage_seq;
    run.send(&mut a, &core, store_files(files::Msg::Open));
    run.settle(&mut a, &core, SOON);
    assert!(a.cx.store.files.storage.mounted);
    for (device, seq) in [
        ("mock_pixel", seq),
        ("mock_tab", a.cx.store.files.storage_seq),
    ] {
        run.send(
            &mut a,
            &core,
            store_files(files::Msg::Loaded {
                device: device.into(),
                seq,
                r: Ok(json!({ "mounted": false, "sshfs": true })),
            }),
        );
    }
    assert!(
        a.cx.store.files.storage.mounted,
        "a look from before the open"
    );
}

// ── Files ───────────────────────────────────────────────────────────────────

#[test]
fn the_phones_storage_opens_once_and_disconnects() {
    let (tap, mut a, mut run, core) = on("phone", Route::Files);
    tap.hang("storage_open");
    let mut ui = ewe::test::app(&a, &core);
    ui.click_text("Open");
    for msg in ui.messages() {
        run.send(&mut a, &core, msg);
    }
    // busy: a second Open (and the Phone page's tile) asks nothing more
    run.send(&mut a, &core, store_files(files::Msg::Open));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("storage_open"), [json!({ "device": "mock_pixel" })]);
    assert!(has(&a, &core, "Connecting to the phone…"));

    let (tap, mut a, mut run, core) = on("phone", Route::Files);
    run.send(&mut a, &core, store_files(files::Msg::Open));
    run.settle(&mut a, &core, SOON);
    assert!(has(
        &a,
        &core,
        "Connected. It shows in ewe Files like any folder."
    ));
    let mut ui = ewe::test::app(&a, &core);
    ui.click_text("Disconnect");
    for msg in ui.messages() {
        run.send(&mut a, &core, msg);
    }
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("storage_close"), [json!({ "device": "mock_pixel" })]);
    assert_eq!(said(&a), Some("The phone’s storage is disconnected"));
    assert!(!a.cx.store.files.storage.mounted);
    assert!(has(
        &a,
        &core,
        "Opens its photos, downloads and documents in ewe Files."
    ));

    // the daemon's reason when it fails
    tap.answer("storage_open", Err("Unlock the phone first.".into()));
    run.send(&mut a, &core, store_files(files::Msg::Open));
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), Some("Unlock the phone first."));
    assert!(!a.cx.store.files.storage.busy);
    tap.answer("storage_close", Err(String::new()));
    run.send(&mut a, &core, store_files(files::Msg::Close));
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), Some("Couldn’t disconnect the phone’s storage."));
    // a `storage` event says what is true now
    run.send(
        &mut a,
        &core,
        Message::kdc(json!({ "kind": "storage", "device": "mock_pixel", "mounted": true })),
    );
    assert!(a.cx.store.files.storage.mounted);
}

#[test]
fn without_sshfs_browsing_is_off_and_says_why() {
    let (_tap, a, _run, core) = on("files-nosshfs", Route::Files);
    assert!(has(&a, &core, "Browsing needs sshfs"));
    assert!(!a.cx.store.files.storage.sshfs);
}

#[test]
fn a_line_of_text_or_a_link_goes_to_the_phone() {
    let (tap, mut a, mut run, core) = on("phone", Route::Files);
    // nothing typed: nothing sent
    run.send(&mut a, &core, files_msg(files_page::Msg::Submit));
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty());
    run.send(
        &mut a,
        &core,
        files_msg(files_page::Msg::Text("Shopping list: bread".into())),
    );
    let mut ui = ewe::test::app(&a, &core);
    ui.click_text("Send to its clipboard");
    for msg in ui.messages() {
        run.send(&mut a, &core, msg);
    }
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("share_text"),
        [json!({ "device": "mock_pixel", "text": "Shopping list: bread" })]
    );
    assert_eq!(said(&a), Some("Text sent to the phone’s clipboard"));
    assert!(a.pages.files.text.is_empty(), "sent: the line is cleared");
    tap.take();
    run.send(
        &mut a,
        &core,
        files_msg(files_page::Msg::Text(
            "https://example.org/lake/album".into(),
        )),
    );
    assert!(has(&a, &core, "Open on the phone"));
    run.send(&mut a, &core, files_msg(files_page::Msg::Submit));
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), Some("Link opened on the phone"));

    // one at a time
    tap.take();
    tap.hang("share_text");
    run.send(&mut a, &core, files_msg(files_page::Msg::Text("a".into())));
    run.send(&mut a, &core, files_msg(files_page::Msg::Submit));
    run.send(&mut a, &core, files_msg(files_page::Msg::Submit));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("share_text").len(), 1);

    // refused: the words stay to try again
    let (tap, mut a, mut run, core) = on("phone", Route::Files);
    tap.answer("share_text", Err(String::new()));
    run.send(&mut a, &core, files_msg(files_page::Msg::Text("b".into())));
    run.send(&mut a, &core, files_msg(files_page::Msg::Submit));
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), Some("Couldn’t send that."));
    assert_eq!(a.pages.files.text, "b");
    // an answer for an earlier showing of the page clears nothing of this one
    run.send(&mut a, &core, Message::Go(Route::Phone));
    run.send(&mut a, &core, Message::Go(Route::Files));
    run.send(&mut a, &core, files_msg(files_page::Msg::Text("c".into())));
    let old = a.cx.shown - 1;
    run.send(
        &mut a,
        &core,
        files_msg(files_page::Msg::TextSent {
            shown: old,
            r: Ok("text".into()),
        }),
    );
    assert_eq!(a.pages.files.text, "c");
}

#[test]
fn files_are_picked_one_choice_at_a_time() {
    let (tap, mut a, mut run, core) = on("phone", Route::Files);
    let mut ui = ewe::test::app(&a, &core);
    ui.click_text("Drop files here, or choose them…");
    for msg in ui.messages() {
        run.send(&mut a, &core, msg);
    }
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("share_pick"), [json!({ "device": "mock_pixel" })]);
    assert_eq!(said(&a), Some("Sending 2 files to the phone…"));
    tap.take();
    tap.hang("share_pick");
    run.send(&mut a, &core, store_files(files::Msg::Pick));
    run.send(&mut a, &core, store_files(files::Msg::Pick));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("share_pick").len(), 1);
    // cancelled: nothing said
    let (tap, mut a, mut run, core) = on("phone", Route::Files);
    tap.answer("share_pick", Ok(json!(0)));
    run.send(&mut a, &core, store_files(files::Msg::Pick));
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), None);
}

#[test]
fn drops_go_to_the_phone_while_it_takes_files() {
    let (tap, mut a, mut run, core) = on("phone", Route::Files);
    // the veil (and the drop target under it) is there while a drop can
    // land: the phone in use, in reach, sharing on
    assert!(ewe_mobile::pages::files::veil(&a.cx).is_some());
    run.send(
        &mut a,
        &core,
        store_files(files::Msg::Dropped(vec!["/home/you/a.jpg".into()])),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        *tap.offered.lock().unwrap(),
        [std::path::PathBuf::from("/home/you/a.jpg")]
    );
    assert_eq!(
        tap.of("share_files"),
        [json!({ "device": "mock_pixel", "paths": ["/home/you/a.jpg"] })]
    );
    assert_eq!(said(&a), Some("Sending 1 file to the phone…"));
    // nothing dropped (a text dragged in): nothing sent
    tap.take();
    run.send(&mut a, &core, store_files(files::Msg::Dropped(Vec::new())));
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty());
    // the phone refused
    tap.answer("share_files", Err(String::new()));
    run.send(
        &mut a,
        &core,
        store_files(files::Msg::Dropped(vec!["/home/you/b.pdf".into()])),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), Some("Couldn’t send those files."));

    // sharing turned off for this phone, or out of reach: no target at all
    let tap = Tap::new(Demo::for_scene("phone", true));
    tap.demo.set_enabled("mock_pixel", "share", false);
    let mut run = Runner::new();
    let a = started(&tap, &core, &mut run);
    assert!(ewe_mobile::pages::files::veil(&a.cx).is_none());
    let (_tap, a, _run, _core) = on("files-away", Route::Files);
    assert!(ewe_mobile::pages::files::veil(&a.cx).is_none());
}

#[test]
fn the_veil_shows_only_while_something_is_dragged_over_the_window() {
    let (_tap, a, _run, core) = on("phone", Route::Files);
    assert!(!has(&a, &core, "Drop to send to Pixel 9"));
    let w = ewe::iced::window::Id::unique();
    ewe::transfer::simulate_hover(
        w,
        ewe::iced::Point::new(400.0, 300.0),
        vec!["text/uri-list".into()],
    );
    let shown = has(&a, &core, "Drop to send to Pixel 9");
    // over the rail a drop is taken too (phase 3, lead decision): the veil
    // shows over the pane all the same
    ewe::transfer::simulate_hover(
        w,
        ewe::iced::Point::new(60.0, 300.0),
        vec!["text/uri-list".into()],
    );
    let over_rail = has(&a, &core, "Drop to send to Pixel 9");
    ewe::transfer::simulate_leave();
    assert!(shown);
    assert!(over_rail);
    assert!(!has(&a, &core, "Drop to send to Pixel 9"));
}

#[test]
fn received_files_open_here_or_in_their_folder() {
    let (tap, mut a, mut run, core) = on("files-empty", Route::Files);
    assert!(has(&a, &core, "Nothing received yet"));
    run.send(
        &mut a,
        &core,
        Message::kdc(json!({ "kind": "received", "device": "mock_pixel", "path": "/home/you/Downloads/IMG_2041.jpg" })),
    );
    assert!(has(&a, &core, "IMG_2041.jpg"));
    assert!(has(&a, &core, "now · /home/you/Downloads"));
    let mut ui = ewe::test::app(&a, &core);
    ui.click_text("Show in folder");
    let clicked = ui.messages();
    for msg in clicked {
        run.send(&mut a, &core, msg);
    }
    // "Open" is also the storage's (the first on the page): the row's, sent
    run.send(
        &mut a,
        &core,
        files_msg(files_page::Msg::OpenFile {
            path: "/home/you/Downloads/IMG_2041.jpg".into(),
            reveal: false,
        }),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("open_file"),
        [
            json!({ "path": "/home/you/Downloads/IMG_2041.jpg", "reveal": true }),
            json!({ "path": "/home/you/Downloads/IMG_2041.jpg", "reveal": false }),
        ]
    );
    tap.answer("open_file", Err(String::new()));
    run.send(
        &mut a,
        &core,
        files_msg(files_page::Msg::OpenFile {
            path: "/home/you/Downloads/IMG_2041.jpg".into(),
            reveal: false,
        }),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), Some("Couldn’t open that file."));
}

#[test]
fn a_number_is_made_ready_in_the_phones_dialler() {
    let (tap, mut a, mut run, core) = on("phone", Route::Phone);
    run.send(&mut a, &core, dial("+1 202 555 0101"));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("dial"),
        [json!({ "device": "mock_pixel", "number": "+1 202 555 0101" })]
    );
    assert_eq!(
        said(&a),
        Some("**Nino Abashidze** is ready in the phone’s dialler")
    );
    tap.answer("dial", Err(String::new()));
    run.send(&mut a, &core, dial("+1 202 555 0199"));
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), Some("Couldn’t open the phone’s dialler."));
}

#[test]
fn what_is_sent_and_dialled_never_reaches_a_log() {
    let logged = format!(
        "{:?} {:?} {:?}",
        dial("+1 202 555 0101"),
        files_msg(files_page::Msg::Text("the gate code".into())),
        Message::Store(StoreMsg::Media(media::Msg::Watched {
            device: "mock_pixel".into(),
            n: 1,
            phone: "Pixel 9".into(),
            r: Ok(json!({ "title": "Suliko" })),
        })),
    );
    for secret in ["+1 202 555", "gate code", "Suliko"] {
        assert!(!logged.contains(secret), "{secret} in {logged}");
    }
}

// ── the scenes (scripts/scenes.md): what the reference shows ───────────────

#[test]
fn the_media_scenes_set_up_what_the_reference_shows() {
    for (scene, words) in [
        (
            "media",
            &["Suliko", "Watch here", "Spotify", "YouTube", "56%"][..],
        ),
        ("media-paused", &["Suliko"]),
        (
            "media-youtube",
            &["How sheep are sheared", "Wool Works", "Watch here"],
        ),
        ("media-one-player", &["Playing in Spotify"]),
        ("media-nolink", &["Suliko"]),
        ("media-watch-finding", &["Finding the video…"]),
        ("media-watch-opening", &["Opening the screen…"]),
        ("media-watch-web", &["How sheep are sheared", "Watch here"]),
        ("media-watch-screen", &["Suliko"]),
        ("media-nothing", &["Nothing is playing on Pixel 9"]),
        ("media-away", &["Nothing read yet"]),
    ] {
        let (_tap, a, core) = shot(scene);
        assert_eq!(a.cx.store.route, Route::Media, "{scene}");
        for w in words {
            assert!(has(&a, &core, w), "{scene}: {w}");
        }
        match scene {
            "media-paused" => assert!(!playing(&a).playing),
            "media-nolink" => assert!(!has(&a, &core, "Watch here")),
            "media-watch-web" => {
                assert_eq!(
                    said(&a),
                    Some("**How sheep are sheared** is playing here. Paused on Pixel 9.")
                );
                assert!(!playing(&a).playing);
            }
            "media-watch-screen" => assert_eq!(
                said(&a),
                Some("Showing **Pixel 9**’s screen here, with its sound")
            ),
            _ => {}
        }
    }
}

#[test]
fn the_files_scenes_set_up_what_the_reference_shows() {
    for (scene, words) in [
        (
            "files",
            &["IMG_2041.jpg", "Browse Pixel 9", "Send to its clipboard"][..],
        ),
        ("files-text", &["Send to its clipboard"]),
        ("files-link", &["Open on the phone"]),
        ("files-text-sent", &["Send to its clipboard"]),
        ("files-sent", &["IMG_2041.jpg"]),
        ("files-connecting", &["Connecting to the phone…"]),
        (
            "files-mounted",
            &[
                "Connected. It shows in ewe Files like any folder.",
                "Disconnect",
            ],
        ),
        (
            "files-open-error",
            &["Opens its photos, downloads and documents in ewe Files."],
        ),
        ("files-nosshfs", &["Browsing needs sshfs"]),
        ("files-empty", &["Nothing received yet"]),
        ("files-away", &["Pixel 9 isn’t in reach", "IMG_2041.jpg"]),
    ] {
        let (_tap, a, core) = shot(scene);
        assert_eq!(a.cx.store.route, Route::Files, "{scene}");
        for w in words {
            assert!(has(&a, &core, w), "{scene}: {w}");
        }
        match scene {
            "files-text" => {
                assert_eq!(a.pages.files.text, "Shopping list: bread, cheese, tomatoes")
            }
            "files-text-sent" => {
                assert_eq!(said(&a), Some("Text sent to the phone’s clipboard"));
                assert!(a.pages.files.text.is_empty());
            }
            "files-sent" => assert_eq!(said(&a), Some("Sending 2 files to the phone…")),
            "files-open-error" => assert_eq!(
                said(&a),
                Some(
                    "Couldn’t open the phone’s storage. Unlock the phone and allow file access in KDE Connect."
                )
            ),
            _ => {}
        }
    }
}
