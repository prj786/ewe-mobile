//! The screen + apps slice's flows on the demo's answers (devmock.js), every
//! call written down: what Screen, Apps and Remote ask of the back end —
//! the names and the argument objects api.js sent, in order — that opening
//! them asks the phone for nothing, that the slow ones (pairing, scrcpy's
//! list, the mirror) are one at a time, that a late answer lands nowhere,
//! and that the touchpad's moves are added up while the phone is slow.
//! Nothing reaches adb, scrcpy, a bus or a phone: the Tap is the back end.

mod common;

use common::*;
use ewe_mobile::Message;
use ewe_mobile::demo::Demo;
use ewe_mobile::pages::remote::{self, Send};
use ewe_mobile::pages::{PageMsg, Route, apps, screen};
use ewe_mobile::store::{Private, StoreMsg, screen as store};
use serde_json::{Value, json};

/// Calls that only look (none of them makes the phone or this computer do
/// anything a person did not ask for). `clipboard_state` is the one 0.2.x
/// made on the way in with the link up: it allows the phone's clipboard
/// when that is missing (C9), on the Phone page and the Screen page alike.
const LOOKS: [&str; 15] = [
    "status",
    "devices",
    "notifications",
    "conversations",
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
];

fn acts(tap: &Tap) -> Vec<String> {
    tap.names()
        .into_iter()
        .filter(|c| !LOOKS.contains(&c.as_str()))
        .collect()
}

fn scr(m: screen::Msg) -> Message {
    Message::Page(PageMsg::Screen(m))
}
fn app(m: apps::Msg) -> Message {
    Message::Page(PageMsg::Apps(m))
}
fn rem(m: remote::Msg) -> Message {
    Message::Page(PageMsg::Remote(m))
}
fn sto(m: store::Msg) -> Message {
    Message::Store(StoreMsg::Screen(m))
}

/// The window on `scene`'s answers, `page` on screen; the calls written
/// down are the page's (the start's are forgotten).
fn on(
    scene: &str,
    page: Route,
) -> (
    std::sync::Arc<Tap>,
    ewe::app::Core,
    Runner,
    ewe_mobile::Mobile,
) {
    let tap = Tap::new(Demo::for_scene(scene, true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    tap.take();
    run.send(&mut a, &core, Message::Go(page));
    run.settle(&mut a, &core, SOON);
    (tap, core, run, a)
}

fn said(a: &ewe_mobile::Mobile) -> String {
    a.cx.said.as_ref().map(|s| s.0.clone()).unwrap_or_default()
}

fn has(a: &ewe_mobile::Mobile, core: &ewe::app::Core, words: &str) -> bool {
    ewe::test::app(a, core).has_text(words)
}

const PIXEL: &str = "mock_pixel";
const SERIAL: &str = "adb-0A1B2C3D4E5F6G-AbCdEf._adb-tls-connect._tcp";

#[test]
fn opening_screen_apps_and_remote_asks_the_phone_for_nothing() {
    for (scene, page) in [
        ("screen", Route::Screen),
        ("screen-pairing", Route::Screen),
        ("screen-tools", Route::Screen),
        ("apps", Route::Apps),
        ("apps-stock", Route::Apps),
        ("apps-nolink", Route::Apps),
        ("remote", Route::Remote),
        ("remote-setup", Route::Remote),
    ] {
        let tap = Tap::new(Demo::for_scene(scene, true));
        let core = core();
        let mut run = Runner::new();
        let mut a = started(&tap, &core, &mut run);
        tap.take();
        run.send(&mut a, &core, Message::Go(page));
        run.settle(&mut a, &core, SOON);
        assert!(acts(&tap).is_empty(), "{scene}: {:?}", tap.names());
        // and every look names the phone in use
        for (c, args) in tap.calls() {
            if c != "windows_state" {
                assert_eq!(args["device"], PIXEL, "{scene}: {c}");
            }
        }
    }
}

#[test]
fn screen_looks_at_the_link_and_the_windows_on_the_way_in() {
    let tap = Tap::new(Demo::for_scene("screen", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    tap.take();
    run.send(&mut a, &core, Message::Go(Route::Screen));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("adb_status"), [json!({ "device": PIXEL })]);
    assert_eq!(tap.of("windows_state"), [json!({})]);
    // the link is up: the phone's clipboard looked at (0.2.x's effect)
    assert_eq!(tap.of("clipboard_state"), [json!({ "device": PIXEL })]);
    assert!(has(&a, &core, "Mirror screen"));
    assert!(has(&a, &core, "The link"));
    assert!(has(&a, &core, "Allowed"));
    assert!(!a.pages.screen.looking);
    // Look again: the link and the windows once more, nothing else
    tap.take();
    run.send(&mut a, &core, scr(screen::Msg::Look));
    run.send(&mut a, &core, scr(screen::Msg::Look));
    run.settle(&mut a, &core, SOON);
    let mut names = tap.names();
    names.sort();
    assert_eq!(names, ["adb_status", "windows_state"]);
}

#[test]
fn screen_without_the_tools_says_what_it_takes() {
    let (tap, core, mut run, mut a) = on("screen-tools", Route::Screen);
    assert!(has(&a, &core, "What this takes, honestly"));
    assert!(has(&a, &core, "Set up once"));
    assert!(has(
        &a,
        &core,
        "android-tools and scrcpy missing. Both come from Komble; nothing else is needed."
    ));
    // no link: the clipboard is not looked at
    assert!(tap.of("clipboard_state").is_empty());
    tap.take();
    run.send(&mut a, &core, scr(screen::Msg::Offer));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.calls(), [("tools_offer".to_string(), json!({}))]);
    // no Komble: said
    tap.answer("tools_offer", Ok(json!(false)));
    run.send(&mut a, &core, scr(screen::Msg::Offer));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        said(&a),
        "Komble isn’t installed. Install android-tools and scrcpy with pacman."
    );
}

#[test]
fn pairing_takes_six_digits_one_try_at_a_time() {
    let (tap, core, mut run, mut a) = on("screen-pairing", Route::Screen);
    assert!(has(
        &a,
        &core,
        "The phone is showing a six-digit code. Type it here — nothing else is asked."
    ));
    tap.take();
    // five digits: nothing goes
    run.send(
        &mut a,
        &core,
        scr(screen::Msg::Code(Private("12345".into()))),
    );
    run.send(&mut a, &core, scr(screen::Msg::Pair));
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty());
    // maxlength 6; a wrong code is the phone's refusal, said
    run.send(
        &mut a,
        &core,
        scr(screen::Msg::Code(Private("1111119".into()))),
    );
    assert_eq!(a.pages.screen.code, "111111");
    run.send(&mut a, &core, scr(screen::Msg::Pair));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("adb_pair"),
        [json!({ "host": "192.168.1.5", "port": 41021, "code": "111111" })]
    );
    assert!(said(&a).starts_with("The phone refused the code."));
    assert!(!a.pages.screen.pairing);
    assert_eq!(a.pages.screen.code, "111111");
    // the right code: paired, said, the link looked at again, the field empty
    tap.take();
    run.send(
        &mut a,
        &core,
        scr(screen::Msg::Code(Private("123456".into()))),
    );
    run.send(&mut a, &core, scr(screen::Msg::Pair));
    run.settle(&mut a, &core, SOON);
    let names = tap.names();
    assert_eq!(names[0], "adb_pair");
    assert!(names.contains(&"adb_status".to_string()));
    assert_eq!(said(&a), "Paired with the phone for debugging");
    assert_eq!(a.pages.screen.code, "");
    assert!(!a.pages.screen.pairing);
    // the demo connects at once: the link is up, and the clipboard looked at
    assert!(store_connected(&a));
    assert!(names.contains(&"clipboard_state".to_string()));
}

fn store_connected(a: &ewe_mobile::Mobile) -> bool {
    a.cx.store.screen.adb_ready()
}

#[test]
fn a_pairing_that_takes_its_time_is_asked_once() {
    let (tap, core, mut run, mut a) = on("screen-pairing", Route::Screen);
    tap.take();
    tap.hang("adb_pair");
    run.send(
        &mut a,
        &core,
        scr(screen::Msg::Code(Private("123456".into()))),
    );
    run.send(&mut a, &core, scr(screen::Msg::Pair));
    run.send(&mut a, &core, scr(screen::Msg::Pair));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.names(), ["adb_pair"]);
    assert!(a.pages.screen.pairing);
    // the page shown again starts over; the first showing's answer lands
    // in the store (said) but not on the new showing's Pair button
    let old = a.cx.shown;
    run.send(&mut a, &core, Message::Go(Route::Phone));
    run.send(&mut a, &core, Message::Go(Route::Screen));
    run.settle(&mut a, &core, SOON);
    run.send(
        &mut a,
        &core,
        scr(screen::Msg::Code(Private("123456".into()))),
    );
    run.send(&mut a, &core, scr(screen::Msg::Pair));
    assert!(a.pages.screen.pairing);
    run.send(
        &mut a,
        &core,
        scr(screen::Msg::Paired {
            shown: old,
            r: Err("The phone refused the code.".into()),
        }),
    );
    run.settle(&mut a, &core, SOON);
    assert!(a.pages.screen.pairing, "an earlier showing's answer");
    assert_eq!(said(&a), "The phone refused the code.");
}

#[test]
fn connect_when_paired_and_in_reach() {
    let (tap, core, mut run, mut a) = on("screen-paired", Route::Screen);
    assert!(has(
        &a,
        &core,
        "Pixel 9 is in reach; connecting usually happens by itself."
    ));
    tap.take();
    tap.hang("adb_connect");
    run.send(&mut a, &core, scr(screen::Msg::Connect));
    run.send(&mut a, &core, scr(screen::Msg::Connect));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("adb_connect"),
        [json!({ "host": "192.168.1.5", "port": 39855 })]
    );
    assert!(a.pages.screen.connecting);
    // a fresh window: connected, the link read again
    let (tap, core, mut run, mut a) = on("screen-paired", Route::Screen);
    tap.take();
    run.send(&mut a, &core, scr(screen::Msg::Connect));
    run.settle(&mut a, &core, SOON);
    assert_eq!(&tap.names()[..2], ["adb_connect", "adb_status"]);
    assert!(store_connected(&a));
    assert!(!a.pages.screen.connecting);
}

#[test]
fn the_mirror_starts_with_the_options_and_stops() {
    let (tap, core, mut run, mut a) = on("screen", Route::Screen);
    tap.take();
    // the options: kept (the demo never writes the file), nothing sent
    run.send(&mut a, &core, scr(screen::Msg::ScreenOff(true)));
    run.send(&mut a, &core, scr(screen::Msg::Audio(false)));
    run.send(&mut a, &core, scr(screen::Msg::Quality("high")));
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty());
    // Quick response follows the sound: off while the sound is
    assert!(has(&a, &core, "Quick response"));
    // Mirror screen: one start, with the options as api.js named them
    tap.hang("screen_start");
    run.send(&mut a, &core, scr(screen::Msg::Mirror));
    run.send(&mut a, &core, scr(screen::Msg::Mirror));
    run.settle(&mut a, &core, SOON);
    let opts = json!({ "screen_off": true, "audio": false, "stay_awake": false, "quality": "high", "quick": false });
    assert_eq!(
        tap.of("screen_start"),
        [json!({ "device": PIXEL, "opts": opts })]
    );
    assert!(a.pages.screen.starting);
    // a fresh window: it opens, said, and the windows read 800 ms on
    let (tap, core, mut run, mut a) = on("screen", Route::Screen);
    tap.take();
    run.send(&mut a, &core, scr(screen::Msg::Mirror));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.names(), ["screen_start", "windows_state"]);
    assert_eq!(said(&a), "Mirroring **Pixel 9** in its own window");
    assert!(a.cx.store.screen.mirroring());
    assert!(has(&a, &core, "Mirroring"));
    assert!(!a.pages.screen.starting);
    // again: it comes forward
    run.send(&mut a, &core, scr(screen::Msg::Mirror));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        said(&a),
        "**Pixel 9**’s screen is already open — it’s in front now"
    );
    // Stop: this phone's mirror (its adb serial), then the windows again
    tap.take();
    run.send(&mut a, &core, scr(screen::Msg::Stop));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.calls()[0],
        (
            "window_stop".to_string(),
            json!({ "class": "ewe-mobile-screen", "serial": SERIAL })
        )
    );
    assert_eq!(tap.names()[1], "windows_state");
    assert!(!a.cx.store.screen.mirroring());
    assert!(has(&a, &core, "Mirror screen"));
}

#[test]
fn a_mirror_that_failed_is_said() {
    let (tap, core, mut run, mut a) = on("screen", Route::Screen);
    tap.answer(
        "screen_start",
        Err("No phone is paired with this computer.".into()),
    );
    run.send(&mut a, &core, scr(screen::Msg::Mirror));
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), "No phone is paired with this computer.");
    tap.answer("screen_start", Err(String::new()));
    run.send(&mut a, &core, scr(screen::Msg::Mirror));
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), "Couldn’t start the mirror.");
    // a window that ended by itself is said, whichever look found it
    tap.answer(
        "windows_state",
        Ok(json!({ "windows": [], "died": [{ "class": "ewe-mobile-screen", "title": "Pixel 9", "ok": false, "words": "ERROR: Device disconnected" }] })),
    );
    run.send(&mut a, &core, sto(store::Msg::LoadWindows));
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), "**Pixel 9** closed: ERROR: Device disconnected");
}

#[test]
fn opening_screen_phone_and_media_grants_nothing_and_starts_no_server() {
    // review 2 (lead decision): the clipboard's state is a look — the
    // grant is the row's Allow — and only the Screen page's look may start
    // adb's server (the back end starts one only when none runs: with the
    // link up, none); Media and Apps look without one
    let tap = Tap::new(Demo::for_scene("phone-clip-allowed", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    for r in [
        Route::Phone,
        Route::Screen,
        Route::Media,
        Route::Apps,
        Route::Phone,
    ] {
        run.send(&mut a, &core, Message::Go(r));
        run.settle(&mut a, &core, SOON);
    }
    let names = tap.names();
    assert!(names.iter().any(|n| n == "clipboard_state"), "{names:?}");
    assert!(!names.iter().any(|n| n == "clipboard_allow"), "{names:?}");
    // Media and Apps looked without starting a server
    assert!(!tap.of("adb_look").is_empty());
    assert_eq!(
        tap.of("adb_status").len(),
        1,
        "only the Screen page's own look: {names:?}"
    );
    // missing, looked at: not allowed yet — the Allow grants
    assert_eq!(a.cx.store.screen.clip.phone_to_pc.state, "missing");
    assert!(has(&a, &core, "Not allowed yet."));
    assert!(has(&a, &core, "Allow"));
    tap.take();
    run.send(
        &mut a,
        &core,
        Message::Store(StoreMsg::Screen(store::Msg::LoadClip(true))),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("clipboard_allow"), [json!({ "device": PIXEL })]);
    assert_eq!(a.cx.store.screen.clip.phone_to_pc.state, "granted");
}

#[test]
fn the_clipboard_row_tries_again() {
    let (tap, core, mut run, mut a) = on("screen-clip-allowing", Route::Screen);
    // the look is out: "Allowing it over this link…"
    assert!(has(&a, &core, "Allowing it over this link…"));
    assert!(a.cx.store.screen.clip.busy);
    // a drop on another link: Try again allows it once more
    let (tap2, core2, mut run2, mut a2) = on("phone-clip-error", Route::Screen);
    assert!(has(&a2, &core2, "The debugging link dropped. Try again."));
    tap2.take();
    run2.send(&mut a2, &core2, scr(screen::Msg::AllowAgain));
    run2.settle(&mut a2, &core2, SOON);
    assert_eq!(tap2.of("clipboard_allow"), [json!({ "device": PIXEL })]);
    let _ = (tap, &mut run, &mut a);
}

#[test]
fn apps_open_here_with_the_link_and_on_the_phone_without() {
    let (tap, core, mut run, mut a) = on("apps", Route::Apps);
    assert_eq!(a.cx.store.screen.apps.list.len(), 27);
    assert!(has(&a, &core, "Hide 3 system apps"));
    assert!(has(&a, &core, "From Pixel 9 · just now"));
    assert!(has(&a, &core, "Apps open in the phone’s screen window"));
    tap.take();
    tap.hang("app_open");
    run.send(
        &mut a,
        &core,
        app(apps::Msg::Open("com.whatsapp".into(), "auto")),
    );
    run.send(
        &mut a,
        &core,
        app(apps::Msg::Open("com.whatsapp".into(), "auto")),
    );
    run.send(
        &mut a,
        &core,
        app(apps::Msg::Open("org.signal".into(), "auto")),
    );
    run.settle(&mut a, &core, SOON);
    let opts = json!({ "screen_off": false, "audio": true, "stay_awake": false, "quality": "balanced", "quick": false });
    assert_eq!(
        tap.of("app_open"),
        [json!({ "device": PIXEL, "package": "com.whatsapp", "where": "auto", "opts": opts })]
    );
    assert_eq!(a.pages.apps.busy, "com.whatsapp");
    // a fresh window: it opens in the screen window, the windows looked at
    let (tap, core, mut run, mut a) = on("apps", Route::Apps);
    tap.take();
    run.send(
        &mut a,
        &core,
        app(apps::Msg::Open("com.whatsapp".into(), "auto")),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.names(), ["app_open", "windows_state"]);
    assert_eq!(said(&a), "Opening **WhatsApp** in Pixel 9’s screen window…");
    assert!(has(&a, &core, "Pixel 9’s screen is open"));
    run.send(
        &mut a,
        &core,
        app(apps::Msg::Open("org.signal".into(), "auto")),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(said(&a), "**Signal** is in Pixel 9’s screen window");
    // without the link: on the phone
    let (tap, core, mut run, mut a) = on("apps-opened-phone", Route::Apps);
    assert!(has(&a, &core, "Apps open on the phone for now"));
    tap.take();
    run.send(
        &mut a,
        &core,
        app(apps::Msg::Open("com.whatsapp".into(), "auto")),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.names(), ["app_open"]);
    assert_eq!(said(&a), "**WhatsApp** opened on Pixel 9");
    // the stock app can't open apps: the phone's words
    let (_tap, core, mut run, mut a) = on("apps-stock-nolink", Route::Apps);
    assert!(has(&a, &core, "Set up the debugging link"));
    a.cx.store.screen.apps.list = vec![store::PhoneApp {
        package: "com.whatsapp".into(),
        name: "WhatsApp".into(),
        ..Default::default()
    }];
    run.send(
        &mut a,
        &core,
        app(apps::Msg::Open("com.whatsapp".into(), "phone")),
    );
    run.settle(&mut a, &core, SOON);
    assert!(said(&a).contains("runs the stock KDE Connect app"));
}

#[test]
fn the_menu_opens_under_its_app_and_closes() {
    let (tap, core, mut run, mut a) = on("apps", Route::Apps);
    tap.take();
    run.send(&mut a, &core, app(apps::Msg::Menu("com.whatsapp".into())));
    assert_eq!(a.pages.apps.menu.as_deref(), Some("com.whatsapp"));
    assert!(has(&a, &core, "Open in the screen window"));
    assert!(has(&a, &core, "Open on Pixel 9 only"));
    run.send(
        &mut a,
        &core,
        app(apps::Msg::Open("com.whatsapp".into(), "phone")),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(a.pages.apps.menu, None);
    assert_eq!(tap.of("app_open")[0]["where"], "phone");
    // no link: the screen window's item says what it needs
    let (_tap, core, mut run, mut a) = on("apps-nolink", Route::Apps);
    run.send(&mut a, &core, app(apps::Msg::Menu("com.whatsapp".into())));
    assert!(has(
        &a,
        &core,
        "Open in the screen window (needs the debugging link)"
    ));
}

#[test]
fn searching_and_hiding_the_system_apps() {
    let (_tap, core, mut run, mut a) = on("apps", Route::Apps);
    run.send(&mut a, &core, app(apps::Msg::Query(Private("cal".into()))));
    assert!(has(&a, &core, "Calculator"));
    assert!(has(&a, &core, "Calendar"));
    assert!(!has(&a, &core, "WhatsApp"));
    run.send(&mut a, &core, app(apps::Msg::Query(Private("zzq".into()))));
    assert!(has(&a, &core, "No app matches"));
    run.send(&mut a, &core, app(apps::Msg::Query(Private(String::new()))));
    run.send(&mut a, &core, app(apps::Msg::HideSys));
    assert!(has(&a, &core, "Show 3 system apps"));
    assert!(!has(&a, &core, "Digital Wellbeing"));
}

#[test]
fn scrcpy_lists_the_apps_for_the_stock_app() {
    let (tap, core, mut run, mut a) = on("apps-stock", Route::Apps);
    assert!(has(&a, &core, "Install ewe Mobile on your phone"));
    // opening the page never lists them by itself (twelve seconds of adb)
    assert!(tap.of("apps_scrcpy").is_empty());
    tap.take();
    run.send(&mut a, &core, app(apps::Msg::Scrcpy));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("apps_scrcpy"),
        [json!({ "device": PIXEL, "refresh": false })]
    );
    let s = &a.cx.store.screen.apps;
    assert!(s.fallback && s.ready);
    assert_eq!(s.list.len(), 27);
    assert!(s.list.iter().all(|x| x.icon.is_none()));
    assert!(has(&a, &core, "From scrcpy · just now"));
    // no launcher switch for scrcpy's list
    assert!(!has(&a, &core, "Show the phone’s apps in the launcher"));
    // the phone still sends none: scrcpy's list stays
    tap.take();
    run.send(
        &mut a,
        &core,
        Message::kdc(json!({ "kind": "apps", "device": PIXEL })),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.names(), ["apps"]);
    assert_eq!(a.cx.store.screen.apps.list.len(), 27);
    // Read the list again: scrcpy afresh, then the phone's list
    tap.take();
    tap.hang("apps_scrcpy");
    run.send(&mut a, &core, app(apps::Msg::Refresh));
    run.send(&mut a, &core, app(apps::Msg::Refresh));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("apps_scrcpy"),
        [json!({ "device": PIXEL, "refresh": true })]
    );
    assert!(a.pages.apps.refreshing);
    assert!(has(
        &a,
        &core,
        "Asking scrcpy for the apps — about twelve seconds…"
    ));
}

#[test]
fn the_first_scrcpy_listing_reads_the_apps_and_an_apps_event_waits_for_it() {
    let (tap, core, mut run, mut a) = on("apps-stock", Route::Apps);
    tap.hang("apps_scrcpy");
    run.send(&mut a, &core, app(apps::Msg::Scrcpy));
    run.settle(&mut a, &core, SOON);
    // 0.2.x's words for the first listing
    assert!(has(&a, &core, "Reading the apps…"));
    // the phone has no list of its own: the page keeps reading
    run.send(
        &mut a,
        &core,
        Message::kdc(json!({ "kind": "apps", "device": PIXEL })),
    );
    run.settle(&mut a, &core, SOON);
    assert!(!a.cx.store.screen.apps.ready);
    assert!(has(&a, &core, "Reading the apps…"));
}

#[test]
fn read_the_list_again_asks_a_phone_with_ewe_mobile() {
    let (tap, core, mut run, mut a) = on("apps", Route::Apps);
    tap.take();
    run.send(&mut a, &core, app(apps::Msg::Refresh));
    run.settle(&mut a, &core, SOON);
    let names = tap.names();
    assert_eq!(names[0], "apps_refresh");
    assert_eq!(tap.of("apps_refresh"), [json!({ "device": PIXEL })]);
    assert!(names.contains(&"apps".to_string()));
    assert!(!a.pages.apps.refreshing);
    assert_eq!(said(&a), "Asked the phone for its apps");
}

#[test]
fn the_launcher_switch_and_its_failure() {
    let (tap, core, mut run, mut a) = on("apps", Route::Apps);
    tap.take();
    run.send(&mut a, &core, app(apps::Msg::Launcher(true)));
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty(), "the switch shows that already");
    run.send(&mut a, &core, app(apps::Msg::Launcher(false)));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("set_launcher_setting"), [json!({ "on": false })]);
    assert_eq!(said(&a), "The phone’s apps are hidden from the launcher");
    assert!(!a.cx.store.screen.launcher_apps);
    tap.answer(
        "set_launcher_setting",
        Err("ewe-conf isn't here, so the setting has nowhere to live.".into()),
    );
    run.send(&mut a, &core, app(apps::Msg::Launcher(true)));
    run.settle(&mut a, &core, SOON);
    assert!(!a.cx.store.screen.launcher_apps, "back as it was");
    assert_eq!(
        said(&a),
        "ewe-conf isn't here, so the setting has nowhere to live."
    );
}

#[test]
fn the_apps_page_away_and_failing() {
    let (_tap, core, _run, a) = on("apps-away", Route::Apps);
    assert!(has(&a, &core, "Kept from last time · 3 h ago"));
    let (_tap, core, _run, a) = on("apps-nothing", Route::Apps);
    assert!(has(&a, &core, "Nothing read yet"));
    let (tap, core, mut run, mut a) = on("apps-error", Route::Apps);
    assert!(has(&a, &core, "Couldn’t read the apps"));
    assert!(has(&a, &core, "KDE Connect didn’t answer."));
    tap.take();
    run.send(&mut a, &core, app(apps::Msg::TryAgain));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("apps"), [json!({ "device": PIXEL })]);
}

#[test]
fn late_answers_land_nowhere() {
    let (_tap, core, mut run, mut a) = on("screen", Route::Screen);
    let before = a.cx.store.screen.adb.clone();
    let seq = a.cx.store.screen.adb_seq;
    // another phone's look, and an older look of this one
    for (device, s) in [("mock_tab", seq), (PIXEL, seq - 1)] {
        run.send(
            &mut a,
            &core,
            sto(store::Msg::AdbLoaded {
                device: device.into(),
                seq: s,
                r: Ok(json!({ "tools": { "adb": false, "scrcpy": false } })),
            }),
        );
    }
    assert_eq!(a.cx.store.screen.adb, before);
    // an older windows look: its list is not the one shown
    let wseq = a.cx.store.screen.windows_seq;
    run.send(
        &mut a,
        &core,
        sto(store::Msg::WindowsLoaded {
            seq: wseq - 1,
            r: Ok(json!({ "windows": [{ "class": "ewe-mobile-screen" }], "died": [] })),
        }),
    );
    assert!(!a.cx.store.screen.mirroring());
    // scrcpy's list for another phone
    let sseq = a.cx.store.screen.scrcpy_seq;
    run.send(
        &mut a,
        &core,
        sto(store::Msg::ScrcpyLoaded {
            device: "mock_tab".into(),
            seq: sseq,
            r: Err("nope".into()),
        }),
    );
    assert!(a.cx.store.screen.apps.error.is_empty());
    // an earlier showing's Mirror ends: this showing's button stays busy
    let old = a.cx.shown;
    run.send(&mut a, &core, Message::Go(Route::Apps));
    run.send(&mut a, &core, Message::Go(Route::Screen));
    a.pages.screen.starting = true;
    run.send(&mut a, &core, scr(screen::Msg::Mirrored(old)));
    assert!(a.pages.screen.starting);
}

#[test]
fn the_options_are_the_mirror_an_app_opens_too() {
    let (tap, core, mut run, mut a) = on("screen", Route::Screen);
    run.send(&mut a, &core, scr(screen::Msg::StayAwake(true)));
    run.send(&mut a, &core, scr(screen::Msg::Quick(true)));
    run.send(&mut a, &core, Message::Go(Route::Apps));
    run.settle(&mut a, &core, SOON);
    tap.take();
    run.send(
        &mut a,
        &core,
        app(apps::Msg::Open("com.whatsapp".into(), "here")),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("app_open"),
        [
            json!({ "device": PIXEL, "package": "com.whatsapp", "where": "here",
                 "opts": { "screen_off": false, "audio": true, "stay_awake": true, "quality": "balanced", "quick": true } })
        ]
    );
    // shown again, the Screen page reads them as they were left
    run.send(&mut a, &core, Message::Go(Route::Screen));
    run.settle(&mut a, &core, SOON);
    let o = a.cx.store.screen.opts();
    assert!(o.stay_awake && o.quick);
}

#[test]
fn remote_keys_and_text_go_out_in_order() {
    let (tap, core, mut run, mut a) = on("remote", Route::Remote);
    // the page looked at the keyboard: the phone takes keys
    assert!(tap.names().contains(&"keyboard_state".to_string()));
    assert!(a.cx.store.screen.keyboard);
    assert!(has(&a, &core, "Click here, then type"));
    tap.take();
    run.send(&mut a, &core, rem(remote::Msg::Typing(true)));
    for (k, shift) in [("H", true), ("i", false)] {
        let e = remote::touch::KeyIn {
            key: k.into(),
            shift,
            ..Default::default()
        };
        let remote::touch::KeyOut::Send { key, mods, shown } = remote::touch::key_for(&e) else {
            panic!("{k}")
        };
        run.send(
            &mut a,
            &core,
            rem(remote::Msg::Key(Private(key), mods, Private(shown))),
        );
    }
    run.send(
        &mut a,
        &core,
        rem(remote::Msg::Text(Private("a\tb\nc".into()))),
    );
    run.settle(&mut a, &core, SOON);
    let k = |key: &str, shift: bool| json!({ "device": PIXEL, "key": key, "shift": shift, "ctrl": false, "alt": false, "meta": false });
    let calls: Vec<(String, Value)> = tap.calls();
    assert_eq!(
        calls,
        [
            ("key_send".to_string(), k("H", true)),
            ("key_send".to_string(), k("i", false)),
            (
                "text_send".to_string(),
                json!({ "device": PIXEL, "text": "a b" })
            ),
            ("key_send".to_string(), k("Enter", false)),
            (
                "text_send".to_string(),
                json!({ "device": PIXEL, "text": "c" })
            ),
        ]
    );
    assert_eq!(a.pages.remote.echo, "Hia b⏎c");
    assert!(has(&a, &core, "Hia b⏎c"));
    // the phone typed every one: no "didn't take that" after 1.5 s
    assert!(a.cx.store.screen.key_acks >= 5);
    assert!(!a.pages.remote.untaken);
}

#[test]
fn keys_the_phone_answers_none_of_are_said() {
    let (_tap, core, mut run, mut a) = on("remote-untaken", Route::Remote);
    run.send(&mut a, &core, rem(remote::Msg::Typing(true)));
    run.send(
        &mut a,
        &core,
        rem(remote::Msg::Key(
            Private("H".into()),
            Default::default(),
            Private("H".into()),
        )),
    );
    run.settle(&mut a, &core, SOON);
    assert!(a.pages.remote.untaken);
    assert!(has(
        &a,
        &core,
        "Pixel 9 didn’t take that. Tap a text field on the phone first: keys go to the field that is open there."
    ));
    // a key the phone did type: the words go
    run.send(
        &mut a,
        &core,
        Message::kdc(json!({ "kind": "keyEcho", "device": PIXEL })),
    );
    run.settle(&mut a, &core, SOON);
    assert!(!a.pages.remote.untaken);
}

#[test]
fn keys_wait_for_the_phone_to_allow_them() {
    let (tap, core, mut run, mut a) = on("remote-setup", Route::Remote);
    assert!(has(&a, &core, "Allow it on Pixel 9 first"));
    assert!(has(&a, &core, "Waiting for Pixel 9"));
    tap.take();
    run.send(
        &mut a,
        &core,
        rem(remote::Msg::Key(
            Private("a".into()),
            Default::default(),
            Private("a".into()),
        )),
    );
    run.send(
        &mut a,
        &core,
        rem(remote::Msg::Text(Private("hello".into()))),
    );
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty());
    // the phone says it takes keys: the page notices by itself
    run.send(
        &mut a,
        &core,
        Message::kdc(json!({ "kind": "keyboard", "device": PIXEL, "active": true })),
    );
    assert!(has(&a, &core, "Click here, then type"));
    assert!(!has(&a, &core, "Allow it on Pixel 9 first"));
}

#[test]
fn a_click_on_the_pad_is_its_move_then_the_tap() {
    let (tap, core, mut run, mut a) = on("remote", Route::Remote);
    tap.take();
    run.send(&mut a, &core, rem(remote::Msg::Press(50.0, 50.0, 0)));
    run.send(&mut a, &core, rem(remote::Msg::Motion(52.0, 50.0)));
    run.send(&mut a, &core, rem(remote::Msg::Release));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.calls(),
        [
            (
                "pointer_move".to_string(),
                json!({ "device": PIXEL, "dx": 3, "dy": 0 })
            ),
            (
                "pointer_do".to_string(),
                json!({ "device": PIXEL, "action": "singleclick", "dx": null, "dy": null })
            ),
        ]
    );
    // Back, Home, Recents; the wheel turns one page per notch
    tap.take();
    run.send(&mut a, &core, rem(remote::Msg::Button("backclick")));
    run.send(&mut a, &core, rem(remote::Msg::Button("middleclick")));
    run.send(&mut a, &core, rem(remote::Msg::Wheel(0.0, 111.0)));
    run.settle(&mut a, &core, SOON);
    let actions: Vec<Value> = tap
        .of("pointer_do")
        .into_iter()
        .map(|v| v["action"].clone())
        .collect();
    assert_eq!(actions, ["backclick", "middleclick", "scroll"]);
    assert_eq!(tap.of("pointer_do")[2]["dy"], 600.0);
}

#[test]
fn holding_still_puts_the_finger_down_and_letting_go_lifts_it() {
    let (tap, core, mut run, mut a) = on("remote", Route::Remote);
    tap.take();
    run.send(&mut a, &core, rem(remote::Msg::Press(10.0, 10.0, 0)));
    // the paused clock: the 450 ms pass
    run.settle(&mut a, &core, SOON);
    assert!(a.pages.remote.look.dragging);
    assert!(a.pages.remote.line.finger.is_down());
    assert!(has(&a, &core, "Finger down. Drag to swipe"));
    run.send(&mut a, &core, rem(remote::Msg::Motion(10.0, 50.0)));
    run.send(&mut a, &core, rem(remote::Msg::Release));
    run.settle(&mut a, &core, SOON);
    let seen: Vec<String> = tap
        .calls()
        .into_iter()
        .map(|(c, v)| match c.as_str() {
            "pointer_do" => v["action"].as_str().unwrap_or("").to_string(),
            _ => format!("move {},{}", v["dx"], v["dy"]),
        })
        .collect();
    assert_eq!(seen, ["singlehold", "move 0,60", "singlerelease"]);
    assert!(!a.pages.remote.line.finger.is_down());
}

#[test]
fn leaving_the_page_lifts_the_finger_and_sends_what_was_typed() {
    // review 1: a release still in the line when the page goes is sent
    // (the finger is up only once it went through), and so are the keys
    // typed before it
    let (tap, core, mut run, mut a) = on("remote", Route::Remote);
    tap.take();
    run.send(&mut a, &core, rem(remote::Msg::Press(10.0, 10.0, 0)));
    run.settle(&mut a, &core, SOON);
    assert!(a.pages.remote.line.finger.is_down());
    // a slow phone: the move is out, the release waits behind it
    tap.slow("pointer_move", std::time::Duration::from_secs(3));
    run.send(&mut a, &core, rem(remote::Msg::Motion(10.0, 60.0)));
    run.run(&mut a, &core, std::time::Duration::from_millis(500), |_| {
        false
    });
    run.send(&mut a, &core, rem(remote::Msg::Release));
    assert_eq!(a.pages.remote.line.waiting().len(), 1);
    assert!(a.pages.remote.line.finger.is_down());
    run.send(&mut a, &core, Message::Go(Route::Phone));
    run.settle(&mut a, &core, std::time::Duration::from_secs(10));
    let actions: Vec<String> = tap
        .calls()
        .into_iter()
        .filter(|(c, _)| c.starts_with("pointer"))
        .map(|(c, v)| match c.as_str() {
            "pointer_do" => v["action"].as_str().unwrap_or("").to_string(),
            _ => "move".into(),
        })
        .collect();
    assert_eq!(actions, ["singlehold", "move", "singlerelease"]);
    // the release a refusing phone did not take: lifted once more
    let (tap, core, mut run, mut a) = on("remote", Route::Remote);
    run.send(&mut a, &core, rem(remote::Msg::Press(10.0, 10.0, 0)));
    run.settle(&mut a, &core, SOON);
    tap.take();
    tap.slow("pointer_do", std::time::Duration::from_secs(1));
    tap.answer("pointer_do", Err("The phone isn’t in reach.".into()));
    run.send(&mut a, &core, rem(remote::Msg::Release));
    // the page goes: its subscription's guard with it (what the runtime
    // does when Remote's subscription leaves the window's)
    let lift = remote::Lift {
        api: a.cx.api.clone(),
        device: PIXEL.into(),
        line: a.pages.remote.line.clone(),
        hold: a.pages.remote.holds,
    };
    run.send(&mut a, &core, Message::Go(Route::Phone));
    drop(remote::LiftGuard(lift));
    // the release fails; the second goes on the same runtime: the clock
    // runs on while a task sleeps
    run.push(ewe::iced::Task::perform(
        async { tokio::time::sleep(std::time::Duration::from_secs(5)).await },
        |_| Message::Nothing,
    ));
    run.settle(&mut a, &core, std::time::Duration::from_secs(10));
    run.push(ewe::iced::Task::perform(
        async { tokio::time::sleep(std::time::Duration::from_secs(5)).await },
        |_| Message::Nothing,
    ));
    run.settle(&mut a, &core, std::time::Duration::from_secs(10));
    let releases: Vec<Value> = tap
        .of("pointer_do")
        .into_iter()
        .map(|v| v["action"].clone())
        .collect();
    assert_eq!(releases, ["singlerelease", "singlerelease"]);
    // keys typed while a call is out still go when the page is left
    let (tap, core, mut run, mut a) = on("remote", Route::Remote);
    run.send(&mut a, &core, rem(remote::Msg::Typing(true)));
    tap.take();
    tap.slow("key_send", std::time::Duration::from_secs(2));
    for k in ["a", "b", "c"] {
        run.send(
            &mut a,
            &core,
            rem(remote::Msg::Key(
                Private(k.into()),
                Default::default(),
                Private(k.into()),
            )),
        );
    }
    run.send(&mut a, &core, Message::Go(Route::Phone));
    run.settle(&mut a, &core, std::time::Duration::from_secs(20));
    let keys: Vec<Value> = tap
        .of("key_send")
        .into_iter()
        .map(|v| v["key"].clone())
        .collect();
    assert_eq!(keys, ["a", "b", "c"]);
}

#[test]
fn a_slow_phone_gets_the_moves_added_up_not_a_flood() {
    let (tap, core, mut run, mut a) = on("remote", Route::Remote);
    tap.take();
    tap.hang("pointer_move");
    run.send(&mut a, &core, rem(remote::Msg::Press(0.0, 0.0, 0)));
    // the first move goes out (and the phone never answers it)
    run.send(&mut a, &core, rem(remote::Msg::Motion(10.0, 0.0)));
    run.settle(&mut a, &core, SOON);
    for x in 2..=40 {
        run.send(
            &mut a,
            &core,
            rem(remote::Msg::Motion(x as f32 * 10.0, 0.0)),
        );
    }
    run.settle(&mut a, &core, SOON);
    // one move out (the phone has not answered it), the rest in one
    assert_eq!(tap.names(), ["pointer_move"]);
    assert_eq!(tap.of("pointer_move")[0]["dx"], 15);
    let queue = a.pages.remote.line.waiting();
    assert_eq!(
        queue,
        [Send::Move {
            device: PIXEL.into(),
            dx: 585,
            dy: 0
        }]
    );
    // the release waits its turn behind the moves (a click never
    // overtakes): nothing more goes out while the first move is out
    run.send(&mut a, &core, rem(remote::Msg::Release));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.names(), ["pointer_move"]);
}

#[test]
fn a_phone_that_refuses_is_said_once() {
    let (tap, core, mut run, mut a) = on("remote", Route::Remote);
    tap.answer("pointer_do", Err("The phone isn’t in reach.".into()));
    for _ in 0..5 {
        run.send(&mut a, &core, rem(remote::Msg::Button("backclick")));
    }
    run.settle(&mut a, &core, std::time::Duration::from_secs(1));
    assert_eq!(tap.of("pointer_do").len(), 5);
    assert_eq!(said(&a), "The phone isn’t in reach.");
    assert!(a.pages.remote.warned);
}

#[test]
fn the_pad_and_the_keys_are_off_out_of_reach() {
    let (tap, core, mut run, mut a) = on("remote-away", Route::Remote);
    assert!(has(&a, &core, "The phone isn’t in reach"));
    tap.take();
    run.send(&mut a, &core, rem(remote::Msg::Press(1.0, 1.0, 0)));
    run.send(&mut a, &core, rem(remote::Msg::Release));
    run.send(&mut a, &core, rem(remote::Msg::Button("backclick")));
    run.send(&mut a, &core, rem(remote::Msg::Wheel(0.0, 300.0)));
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty());
}

#[test]
fn every_scene_of_the_slice_sets_its_page_up() {
    // the scenes' words, from the same answers the shots run on
    for (scene, page, words) in [
        ("screen-mirroring", Route::Screen, "Mirroring"),
        (
            "screen-wireless-off",
            Route::Screen,
            "Wireless debugging on the phone",
        ),
        (
            "screen-seen",
            Route::Screen,
            "On — Pixel 9 is on this Wi-Fi.",
        ),
        ("screen-looking", Route::Screen, "Looking…"),
        (
            "screen-adb-error",
            Route::Screen,
            "adb didn’t answer in time.",
        ),
        ("apps-mirroring", Route::Apps, "Pixel 9’s screen is open"),
        (
            "apps-stock",
            Route::Apps,
            "List the apps with scrcpy instead",
        ),
        ("apps-reading", Route::Apps, "Reading the apps…"),
    ] {
        let (_tap, core, _run, a) = on(scene, page);
        assert!(has(&a, &core, words), "{scene}: {words}");
    }
}

#[test]
fn the_links_timer_waits_for_a_look_that_is_out() {
    let tap = Tap::new(Demo::for_scene("screen", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    tap.take();
    // adb takes its time: the timer's looks wait for it
    tap.hang("adb_status");
    run.send(&mut a, &core, Message::Go(Route::Screen));
    for _ in 0..4 {
        run.send(&mut a, &core, scr(screen::Msg::PollAdb));
    }
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("adb_status").len(), 1);
    assert!(has(&a, &core, "Looking…"));
    // the windows are this process's own list: every 2 s, as in 0.2.x
    tap.take();
    run.send(&mut a, &core, scr(screen::Msg::PollWindows));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.names(), ["windows_state"]);
}
