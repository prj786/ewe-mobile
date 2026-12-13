//! Messages and Contacts on the demo's answers: what each control asks of
//! the back end (the names and the argument objects api.js sent), a send
//! through its states (sending → sent, not confirmed, not sent → try
//! again), earlier messages, a new message, attachments, the address book;
//! that opening the pages sends nothing to the phone, that a late answer
//! never lands, and that nothing the phone holds reaches a `{:?}`.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use ewe::iced::Size;
use ewe::iced::widget::text_editor::{Action, Edit};
use ewe_mobile::Message;
use ewe_mobile::demo::Demo;
use ewe_mobile::pages::{PageMsg, Route, contacts as contacts_page, messages as msgs};
use ewe_mobile::store::StoreMsg;
use ewe_mobile::store::talk::{self, Private, Sending};
use serde_json::{Value, json};

fn page(m: msgs::Msg) -> Message {
    Message::Page(PageMsg::Messages(m))
}

fn people(m: contacts_page::Msg) -> Message {
    Message::Page(PageMsg::Contacts(m))
}

fn store(m: talk::Msg) -> Message {
    Message::Store(StoreMsg::Talk(m))
}

fn typed(words: &str) -> Message {
    page(msgs::Msg::Edit(Private(Action::Edit(Edit::Paste(
        Arc::new(words.to_string()),
    )))))
}

fn ev(v: Value) -> Message {
    Message::kdc(v)
}

/// What only reads (opening a thread asks the phone to send its messages,
/// as the page did — `conversation_load` reads).
const READS: [&str; 6] = [
    "conversations",
    "conversation_load",
    "contacts",
    "contact_photo",
    "clipboard_state",
    "plugins",
];

/// The window started on Messages (Phone's reads done), every call so far
/// forgotten.
fn on_messages(scene: &str) -> (Arc<Tap>, ewe::app::Core, Runner, ewe_mobile::Mobile) {
    let tap = Tap::new(Demo::for_scene(scene, true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    run.send(&mut a, &core, Message::Go(Route::Messages));
    run.settle(&mut a, &core, SOON);
    tap.take();
    (tap, core, run, a)
}

#[test]
fn opening_the_pages_and_a_thread_sends_nothing_to_the_phone() {
    let (tap, core, mut run, mut a) = on_messages("phone");
    assert!(ewe::test::app(&a, &core).has_text("Choose a conversation"));
    run.send(&mut a, &core, Message::Go(Route::Contacts));
    run.settle(&mut a, &core, SOON);
    assert!(ewe::test::app(&a, &core).has_text("Choose a contact"));
    assert!(ewe::test::app(&a, &core).has_text("10 contacts"));
    // a thread from the Phone page: its newest forty are asked for, nothing else
    run.send(&mut a, &core, Message::OpenThread(1));
    run.settle(&mut a, &core, SOON);
    assert_eq!(a.cx.store.route, Route::Messages);
    let names = tap.names();
    assert!(
        names.iter().all(|n| READS.contains(&n.as_str())),
        "{names:?}"
    );
    assert_eq!(
        tap.of("conversation_load"),
        [json!({ "device": "mock_pixel", "thread": 1, "start": 0, "end": 40 })]
    );
    // the phone sent them: they are in, oldest first, the thread no longer loading
    let t = &a.cx.store.talk;
    assert_eq!(t.thread, Some(1));
    assert_eq!(t.messages[&1].len(), 10);
    assert!(t.messages[&1].windows(2).all(|w| w[0].date <= w[1].date));
    assert!(!t.is_loading(1));
    assert!(
        !t.has_earlier(1),
        "ten came of forty asked: there are no more"
    );
    let mut ui = ewe::test::app(&a, &core);
    assert!(ui.has_text("Mobile · +1 202 555 0101"));
    // the times under the turns (the words are rich text, links in them)
    assert!(ui.has_text("09:00 AM"));
    assert!(ui.has_text("Today"));
}

#[test]
fn earlier_messages_are_asked_sixty_at_a_time() {
    let (tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, Message::OpenThread(1));
    run.settle(&mut a, &core, SOON);
    // as many came as were asked for: there may be earlier ones
    a.cx.store.talk.asked.insert(1, 10);
    assert!(a.cx.store.talk.has_earlier(1));
    // (above the end the thread opens at)
    assert!(ewe::test::app(&a, &core).has_text("Show earlier messages"));
    run.send(&mut a, &core, store(talk::Msg::Earlier(1)));
    // one ask at a time
    run.send(&mut a, &core, store(talk::Msg::Earlier(1)));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("conversation_load").len(), 2);
    assert_eq!(
        tap.of("conversation_load").last(),
        Some(&json!({ "device": "mock_pixel", "thread": 1, "start": 10, "end": 70 }))
    );
}

#[test]
fn a_message_arriving_while_the_reader_is_further_up_keeps_their_place() {
    let (_tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, Message::OpenThread(1));
    run.settle(&mut a, &core, SOON);
    // the reader is 500 px up from the end of a 2000 px thread
    run.send(&mut a, &core, page(msgs::Msg::Scrolled(500.0, 2000.0)));
    let reply = json!({ "kind": "message", "device": "mock_pixel", "msg": { "event": 1,
        "body": "One more thing", "addresses": ["+12025550101"], "date": ewe_mobile::format::DEMO_NOW_MS,
        "type": 1, "read": false, "thread": 1, "uid": 9000, "sub": 1, "attachments": [] } });
    run.send(&mut a, &core, ev(reply));
    assert!(a.pages.messages.keep_place);
    // the thread grew by the new bubble: the reader stays where they were
    run.send(&mut a, &core, page(msgs::Msg::Scrolled(500.0, 2060.0)));
    assert_eq!(a.pages.messages.from_end, 560.0);
    assert!(!a.pages.messages.keep_place);
    // at the end, a new message keeps the end in view
    run.send(&mut a, &core, page(msgs::Msg::Scrolled(0.0, 2060.0)));
    let more = json!({ "kind": "message", "device": "mock_pixel", "msg": { "event": 1,
        "body": "And another", "addresses": ["+12025550101"], "date": ewe_mobile::format::DEMO_NOW_MS + 1,
        "type": 1, "read": false, "thread": 1, "uid": 9001, "sub": 1, "attachments": [] } });
    run.send(&mut a, &core, ev(more));
    assert!(!a.pages.messages.keep_place);
}

#[test]
fn a_thread_that_never_says_it_loaded_stops_spinning_and_is_asked_again() {
    let (tap, core, mut run, mut a) = on_messages("phone");
    // the daemon takes the ask; the phone never sends a thing
    tap.answer("conversation_load", Ok(Value::Null));
    run.send(&mut a, &core, Message::OpenThread(2));
    run.run(&mut a, &core, SOON, |a| a.cx.store.talk.is_loading(2));
    assert!(ewe::test::app(&a, &core).has_text("Getting messages from the phone…"));
    // 8 s on: not loading, and not asked
    run.settle(&mut a, &core, Duration::from_secs(10));
    assert!(!a.cx.store.talk.is_loading(2));
    assert_eq!(a.cx.store.talk.asked.get(&2), Some(&0));
    run.send(&mut a, &core, store(talk::Msg::Close));
    run.send(&mut a, &core, Message::OpenThread(2));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("conversation_load").len(), 2, "asked again");
}

#[test]
fn a_sent_message_is_sending_then_settles_on_the_phones_report() {
    let (tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, Message::OpenThread(2));
    run.settle(&mut a, &core, SOON);
    tap.take();
    run.send(&mut a, &core, typed("Thanks, paid."));
    assert_eq!(a.pages.messages.composer.text().trim(), "Thanks, paid.");
    run.send(&mut a, &core, page(msgs::Msg::Send));
    // the box empties at once; the message is in the thread as "Sending…"
    assert_eq!(a.pages.messages.composer.text().trim(), "");
    assert_eq!(a.cx.store.talk.pending.len(), 1);
    assert_eq!(a.cx.store.talk.pending[0].state, Sending::Sending);
    assert!(ewe::test::app(&a, &core).has_text("Sending…"));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("send_message"),
        [
            json!({ "device": "mock_pixel", "thread": 2, "addresses": ["+12025550102"], "text": "Thanks, paid." })
        ]
    );
    // the phone reported it: settled, in the thread
    assert!(a.cx.store.talk.pending.is_empty());
    let last = a.cx.store.talk.messages[&2].last().unwrap();
    assert_eq!(last.body, "Thanks, paid.");
    assert!(!ewe::test::app(&a, &core).has_text("Sending…"));
}

#[test]
fn a_message_never_reported_says_so_after_thirty_seconds() {
    let (tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, Message::OpenThread(2));
    run.settle(&mut a, &core, SOON);
    tap.answer("send_message", Ok(Value::Null));
    run.send(&mut a, &core, typed("Thanks, paid."));
    run.send(&mut a, &core, page(msgs::Msg::Send));
    // handed over: still "Sending…" until 30 s pass
    run.run(&mut a, &core, SOON, |a| {
        a.cx.store.talk.pending.first().is_some_and(|p| !p.handing)
    });
    assert_eq!(a.cx.store.talk.pending[0].state, Sending::Sending);
    run.settle(&mut a, &core, Duration::from_secs(40));
    assert_eq!(a.cx.store.talk.pending[0].state, Sending::Unconfirmed);
    let mut ui = ewe::test::app(&a, &core);
    assert!(ui.has_text("Handed to the phone · not confirmed yet"));
    ui.click_text("Hide");
    for msg in ui.messages() {
        run.send(&mut a, &core, msg);
    }
    assert!(a.cx.store.talk.pending.is_empty());
}

#[test]
fn a_refused_message_can_be_tried_again_or_discarded() {
    let (tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, Message::OpenThread(2));
    run.settle(&mut a, &core, SOON);
    tap.take();
    // the demo refuses anything that says "fail"
    let words = "Sorry, the payment failed. Trying again tomorrow.";
    run.send(&mut a, &core, typed(words));
    run.send(&mut a, &core, page(msgs::Msg::Send));
    run.settle(&mut a, &core, SOON);
    let p = &a.cx.store.talk.pending[0];
    assert_eq!(p.state, Sending::Failed);
    assert_eq!(p.error, "The phone didn’t answer.");
    assert!(ewe::test::app(&a, &core).has_text("Not sent: The phone didn’t answer."));
    // the words are in the thread, not back in the box
    assert_eq!(a.pages.messages.composer.text().trim(), "");
    // out of reach, Try again hands nothing to anyone (review 8)
    let id = p.id;
    let reach = |a: &mut ewe_mobile::Mobile, on: bool| {
        for d in a.cx.store.devices.iter_mut() {
            d.reachable = on;
        }
    };
    reach(&mut a, false);
    run.send(&mut a, &core, store(talk::Msg::Retry(id)));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("send_message").len(), 1);
    assert_eq!(a.cx.store.talk.pending[0].state, Sending::Failed);
    reach(&mut a, true);
    // Try again: the same message, once — a second click while it is out sends nothing
    tap.hang("send_message");
    run.send(&mut a, &core, store(talk::Msg::Retry(id)));
    run.send(&mut a, &core, store(talk::Msg::Retry(id)));
    run.settle(&mut a, &core, SOON);
    let sent = tap.of("send_message");
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
    assert_eq!(a.cx.store.talk.pending[0].state, Sending::Sending);
    assert_eq!(a.cx.store.talk.pending[0].attempt, 2);
    // and Discard drops it
    run.send(&mut a, &core, store(talk::Msg::Drop(id)));
    assert!(a.cx.store.talk.pending.is_empty());
}

#[test]
fn one_send_at_a_time() {
    let (tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, Message::OpenThread(2));
    run.settle(&mut a, &core, SOON);
    tap.take();
    tap.hang("send_message");
    run.send(&mut a, &core, typed("one"));
    run.send(&mut a, &core, page(msgs::Msg::Send));
    run.send(&mut a, &core, typed("two"));
    run.send(&mut a, &core, page(msgs::Msg::Send));
    run.send(&mut a, &core, page(msgs::Msg::Send));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("send_message").len(),
        1,
        "busy while the first is out"
    );
    assert_eq!(a.cx.store.talk.pending.len(), 1);
    // the second text waits in the box
    assert_eq!(a.pages.messages.composer.text().trim(), "two");
    // and nothing is sent out of reach
    let (tap, core, mut run, mut a) = on_messages("messages-away");
    a.cx.store.talk.thread = Some(1);
    run.send(&mut a, &core, typed("hello"));
    run.send(&mut a, &core, page(msgs::Msg::Send));
    run.settle(&mut a, &core, SOON);
    assert!(tap.of("send_message").is_empty());
}

#[test]
fn a_new_message_to_a_new_number_becomes_its_thread() {
    let (tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, page(msgs::Msg::Pick));
    assert!(a.pages.messages.picking.is_some());
    assert!(ewe::test::app(&a, &core).has_text("New message"));
    assert!(ewe::test::app(&a, &core).has_text("Work · +1 202 555 0104"));
    run.send(
        &mut a,
        &core,
        page(msgs::Msg::PickQuery(Private("+1 202 555 0199".into()))),
    );
    assert!(ewe::test::app(&a, &core).has_text("Send to this number"));
    run.send(&mut a, &core, page(msgs::Msg::PickEnter));
    run.settle(&mut a, &core, SOON);
    assert!(a.pages.messages.picking.is_none());
    assert_eq!(a.cx.store.talk.thread, None);
    assert!(
        ewe::test::app(&a, &core)
            .has_text("This is the start of your conversation with +1 202 555 0199.")
    );
    // picking sends nothing
    assert!(tap.names().is_empty(), "{:?}", tap.names());
    run.send(&mut a, &core, typed("Hello"));
    run.send(&mut a, &core, page(msgs::Msg::Send));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("send_message"),
        [
            json!({ "device": "mock_pixel", "thread": null, "addresses": ["+1 202 555 0199"], "text": "Hello" })
        ]
    );
    // the phone reported it in a new thread: that thread is open now
    let t = &a.cx.store.talk;
    assert!(t.compose.is_none());
    assert_eq!(t.thread, Some(7));
    assert!(t.pending.is_empty());
}

#[test]
fn the_picker_moves_picks_and_opens_a_thread_there_is() {
    let (tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, page(msgs::Msg::Pick));
    run.send(
        &mut a,
        &core,
        page(msgs::Msg::PickQuery(Private("el".into()))),
    );
    // "el": Elene Beridze and Salome Kiknadze? only names with "el" in them
    let n = ewe_mobile::pages::messages::picker::count(
        &a.cx,
        a.pages.messages.picking.as_ref().unwrap(),
    );
    assert!((1..10).contains(&n), "{n}");
    run.send(&mut a, &core, page(msgs::Msg::PickMove(-1)));
    assert_eq!(a.pages.messages.picking.as_ref().unwrap().at, n - 1);
    run.send(&mut a, &core, page(msgs::Msg::PickMove(1)));
    assert_eq!(a.pages.messages.picking.as_ref().unwrap().at, 0);
    // nobody by that name
    run.send(
        &mut a,
        &core,
        page(msgs::Msg::PickQuery(Private("zzq".into()))),
    );
    assert!(
        ewe::test::app(&a, &core)
            .has_text("Nobody by that name. Type the full number to send to it.")
    );
    // Giorgi has a thread: it opens
    run.send(
        &mut a,
        &core,
        page(msgs::Msg::PickQuery(Private("giorgi".into()))),
    );
    run.send(&mut a, &core, page(msgs::Msg::PickEnter));
    run.settle(&mut a, &core, SOON);
    assert_eq!(a.cx.store.talk.thread, Some(2));
    assert_eq!(tap.of("conversation_load")[0]["thread"], 2);
    // Esc / the close button
    run.send(&mut a, &core, page(msgs::Msg::Pick));
    run.send(&mut a, &core, page(msgs::Msg::Unpick));
    assert!(a.pages.messages.picking.is_none());
}

#[test]
fn the_search_and_the_one_pane_mode() {
    let (_tap, core, mut run, mut a) = on_messages("phone");
    run.send(
        &mut a,
        &core,
        page(msgs::Msg::Query(Private("giorgi".into()))),
    );
    assert_eq!(msgs::filtered(&a.cx, &a.pages.messages.query).len(), 1);
    run.send(&mut a, &core, page(msgs::Msg::Query(Private("zzq".into()))));
    assert!(ewe::test::app(&a, &core).has_text("No conversation matches “zzq”."));
    run.send(
        &mut a,
        &core,
        page(msgs::Msg::Query(Private(String::new()))),
    );
    // wide: the list beside the open thread
    run.send(&mut a, &core, Message::OpenThread(1));
    run.settle(&mut a, &core, SOON);
    assert!(ewe::test::app(&a, &core).has_text("MyBank"));
    // a 560 px window: one pane — the thread alone, the list back with Back
    let narrow = ewe::test::core_sized::<ewe_mobile::Mobile>(Size::new(560.0, 700.0));
    assert!(!ewe::test::app(&a, &narrow).has_text("MyBank"));
    assert!(ewe::test::app(&a, &narrow).has_text("Nino Abashidze"));
    run.send(&mut a, &narrow, page(msgs::Msg::Back));
    assert!(ewe::test::app(&a, &narrow).has_text("MyBank"));
    // 700 px: the icon rail, two panes again
    let mid = ewe::test::core_sized::<ewe_mobile::Mobile>(Size::new(700.0, 700.0));
    run.send(&mut a, &mid, Message::OpenThread(1));
    assert!(ewe::test::app(&a, &mid).has_text("MyBank"));
}

#[test]
fn an_attachment_is_fetched_and_the_one_asked_for_opens() {
    let (tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, Message::OpenThread(1));
    run.settle(&mut a, &core, SOON);
    tap.take();
    let att = a.cx.store.talk.messages[&1]
        .iter()
        .find_map(|m| m.attachments.first().cloned())
        .unwrap();
    // its picture was decoded off the UI thread
    assert!(a.cx.store.talk.thumbs.values().any(Option::is_some));
    run.send(&mut a, &core, store(talk::Msg::Attachment(att.clone())));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("attachment_fetch"),
        [json!({ "device": "mock_pixel", "part": 7, "uid": "PART_7" })]
    );
    assert_eq!(
        a.cx.said.as_ref().map(|s| s.0.as_str()),
        Some("Getting the file from the phone…")
    );
    // another phone's file, or one nobody asked for: nothing opens
    run.send(
        &mut a,
        &core,
        ev(json!({ "kind": "attachment", "device": "mock_tab", "path": "/tmp/x/PART_7", "name": "PART_7" })),
    );
    run.settle(&mut a, &core, SOON);
    assert!(tap.of("open_file").is_empty());
    // asked again while its fetch is out: the second click asks nothing
    tap.slow("attachment_fetch", std::time::Duration::from_secs(2));
    run.send(&mut a, &core, store(talk::Msg::Attachment(att.clone())));
    run.send(&mut a, &core, store(talk::Msg::Attachment(att.clone())));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("attachment_fetch").len(), 2);
    // review 3: another requester's attachment, with ours the only one
    // asked for, is not ours — it never opens
    run.send(
        &mut a,
        &core,
        ev(json!({ "kind": "attachment", "device": "mock_pixel", "path": "/run/user/1000/kdeconnect/PART_9", "name": "PART_9" })),
    );
    run.settle(&mut a, &core, SOON);
    assert!(tap.of("open_file").is_empty());
    // the daemon saved it: it opens, once
    let saved = json!({ "kind": "attachment", "device": "mock_pixel", "path": "/run/user/1000/kdeconnect/PART_7", "name": "PART_7" });
    run.send(&mut a, &core, ev(saved.clone()));
    run.send(&mut a, &core, ev(saved));
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("open_file"),
        [json!({ "path": "/run/user/1000/kdeconnect/PART_7", "reveal": false })]
    );
}

#[test]
fn late_answers_never_land() {
    let (_tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, Message::OpenThread(2));
    run.settle(&mut a, &core, SOON);
    let threads = a.cx.store.talk.threads.len();
    let (tseq, cseq) = (a.cx.store.talk.threads_seq, a.cx.store.talk.contacts_seq);
    // another phone's threads, an older look's threads
    let one = talk::Sms {
        thread: 99,
        uid: 1,
        date: 1,
        kind: 1,
        ..talk::Sms::default()
    };
    run.send(
        &mut a,
        &core,
        store(talk::Msg::ThreadsLoaded {
            device: "mock_tab".into(),
            seq: tseq,
            r: Ok(vec![one.clone()]),
        }),
    );
    run.send(
        &mut a,
        &core,
        store(talk::Msg::ThreadsLoaded {
            device: "mock_pixel".into(),
            seq: tseq - 1,
            r: Ok(vec![one]),
        }),
    );
    assert_eq!(a.cx.store.talk.threads.len(), threads);
    // an older book
    run.send(
        &mut a,
        &core,
        store(talk::Msg::ContactsLoaded {
            device: "mock_pixel".into(),
            seq: cseq - 1,
            r: Ok(Vec::new()),
        }),
    );
    assert_eq!(a.cx.store.talk.contacts.len(), 10);
    // a send's answer for another phone, an older try's timer
    a.cx.store.talk.pending.push(talk::Pending {
        id: 41,
        attempt: 2,
        handing: true,
        ..talk::Pending::default()
    });
    run.send(
        &mut a,
        &core,
        store(talk::Msg::Handed {
            device: "mock_tab".into(),
            id: 41,
            attempt: 2,
            r: Err("no".into()),
        }),
    );
    run.send(
        &mut a,
        &core,
        store(talk::Msg::Unconfirmed {
            device: "mock_pixel".into(),
            id: 41,
            attempt: 1,
        }),
    );
    let p = a.cx.store.talk.pending.last().unwrap();
    assert_eq!((p.state, p.handing), (Sending::Sending, true));
    // a photo for another phone
    run.send(
        &mut a,
        &core,
        store(talk::Msg::Photo {
            device: "mock_tab".into(),
            uid: "c9".into(),
            r: Ok(None),
        }),
    );
    assert!(!a.cx.store.talk.photos.contains_key("c9"));
    // a thread's 8 s for another phone
    a.cx.store.talk.loading.insert(2, true);
    let end = *a.cx.store.talk.asked.get(&2).unwrap();
    run.send(
        &mut a,
        &core,
        store(talk::Msg::AskTimeout {
            device: "mock_tab".into(),
            thread: 2,
            end,
            start: 0,
        }),
    );
    assert!(a.cx.store.talk.is_loading(2));
}

#[test]
fn contacts_search_sync_dial_copy_and_write() {
    let tap = Tap::new(Demo::for_scene("contacts", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    run.send(&mut a, &core, Message::Go(Route::Contacts));
    run.settle(&mut a, &core, SOON);
    tap.take();
    let mut ui = ewe::test::app(&a, &core);
    assert!(ui.has_text("Ana Tsereteli"));
    assert!(ui.has_text("მარიამ კაპანაძე"));
    drop(ui);
    run.send(
        &mut a,
        &core,
        people(contacts_page::Msg::Query(Private("el".into()))),
    );
    assert!(!ewe::test::app(&a, &core).has_text("Luka Meskhi"));
    assert!(ewe::test::app(&a, &core).has_text("Elene Beridze"));
    run.send(
        &mut a,
        &core,
        people(contacts_page::Msg::Query(Private("zzq".into()))),
    );
    assert!(ewe::test::app(&a, &core).has_text("Nobody matches “zzq”."));
    run.send(
        &mut a,
        &core,
        people(contacts_page::Msg::Query(Private(String::new()))),
    );
    run.send(
        &mut a,
        &core,
        people(contacts_page::Msg::Select("c1".into())),
    );
    let mut ui = ewe::test::app(&a, &core);
    assert!(ui.has_text("nino@example.org"));
    assert!(ui.has_text("202 555 0111"));
    drop(ui);
    // looking sent nothing
    assert!(tap.names().is_empty(), "{:?}", tap.names());
    // ask again: once, however often it is pressed; the phone answers with the book
    tap.hang("contacts_sync");
    run.send(&mut a, &core, store(talk::Msg::SyncContacts));
    run.send(&mut a, &core, store(talk::Msg::SyncContacts));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.of("contacts_sync"), [json!({ "device": "mock_pixel" })]);
    tap.unhang("contacts_sync");
    a.cx.store.talk.syncing = false;
    tap.take();
    run.send(&mut a, &core, store(talk::Msg::SyncContacts));
    run.settle(&mut a, &core, SOON);
    assert_eq!(tap.names(), ["contacts_sync", "contacts"]);
    assert_eq!(
        a.cx.said.as_ref().map(|s| s.0.as_str()),
        Some("Asked the phone for its contacts")
    );
    // dial
    tap.take();
    run.send(
        &mut a,
        &core,
        store(talk::Msg::Dial(Private("+1 202 555 0101".into()))),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(
        tap.of("dial"),
        [json!({ "device": "mock_pixel", "number": "+1 202 555 0101" })]
    );
    assert_eq!(
        a.cx.said.as_ref().map(|s| s.0.as_str()),
        Some("**Nino Abashidze** is ready in the phone’s dialler")
    );
    // copy: the toast says so, nothing reaches the phone
    tap.take();
    run.send(
        &mut a,
        &core,
        store(talk::Msg::Copy(
            Private("+1 202 555 0101".into()),
            "Number copied",
        )),
    );
    assert_eq!(
        a.cx.said.as_ref().map(|s| s.0.as_str()),
        Some("Number copied")
    );
    assert!(tap.names().is_empty());
    // Message: Messages, with Nino's thread open
    run.send(
        &mut a,
        &core,
        store(talk::Msg::Start(Private(vec!["+1 202 555 0101".into()]))),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(a.cx.store.route, Route::Messages);
    assert_eq!(a.cx.store.talk.thread, Some(1));
}

#[test]
fn out_of_reach_the_book_is_still_there_and_nothing_goes_to_the_phone() {
    let tap = Tap::new(Demo::for_scene("contacts-away", true));
    let core = core();
    let mut run = Runner::new();
    let mut a = started(&tap, &core, &mut run);
    run.send(&mut a, &core, Message::Go(Route::Contacts));
    run.send(
        &mut a,
        &core,
        people(contacts_page::Msg::Select("c1".into())),
    );
    run.settle(&mut a, &core, SOON);
    assert_eq!(a.cx.store.talk.contacts.len(), 10);
    tap.take();
    run.send(&mut a, &core, store(talk::Msg::SyncContacts));
    run.send(
        &mut a,
        &core,
        store(talk::Msg::Dial(Private("+1 202 555 0101".into()))),
    );
    run.settle(&mut a, &core, SOON);
    assert!(tap.names().is_empty(), "{:?}", tap.names());
    // Messages out of reach: nothing read yet, no new message
    run.send(&mut a, &core, Message::Go(Route::Messages));
    run.send(&mut a, &core, page(msgs::Msg::Pick));
    run.settle(&mut a, &core, SOON);
    assert!(a.pages.messages.picking.is_none());
    assert!(ewe::test::app(&a, &core).has_text("Nothing read yet"));
}

#[test]
fn what_the_phone_holds_never_reaches_a_log() {
    let (_tap, core, mut run, mut a) = on_messages("phone");
    run.send(&mut a, &core, Message::OpenThread(1));
    run.settle(&mut a, &core, SOON);
    assert!(a.cx.store.talk.thumbs.values().any(Option::is_some));
    run.send(&mut a, &core, Message::OpenThread(2));
    run.settle(&mut a, &core, SOON);
    run.send(&mut a, &core, typed("my secret words"));
    run.send(&mut a, &core, page(msgs::Msg::Send));
    run.send(&mut a, &core, typed("typed not sent"));
    run.send(
        &mut a,
        &core,
        page(msgs::Msg::Query(Private("lomidze".into()))),
    );
    run.send(&mut a, &core, page(msgs::Msg::Pick));
    run.send(
        &mut a,
        &core,
        page(msgs::Msg::PickQuery(Private("+1 202 555 0199".into()))),
    );
    run.send(&mut a, &core, page(msgs::Msg::PickEnter));
    run.send(
        &mut a,
        &core,
        store(talk::Msg::Dial(Private("+1 202 555 0101".into()))),
    );
    run.send(
        &mut a,
        &core,
        store(talk::Msg::Link(Private(
            "https://example.org/lake/album".into(),
        ))),
    );
    run.settle(&mut a, &core, SOON);
    run.send(&mut a, &core, Message::Go(Route::Contacts));
    run.send(
        &mut a,
        &core,
        people(contacts_page::Msg::Query(Private("abashidze".into()))),
    );
    run.send(
        &mut a,
        &core,
        people(contacts_page::Msg::Select("c1".into())),
    );
    run.settle(&mut a, &core, SOON);
    let printed = format!(
        "{:?} {:?} {:?} {:?}",
        run.log, a.cx.store.talk, a.pages.messages, a.pages.contacts
    );
    for secret in [
        "secret words",
        "typed not sent",
        "lomidze",
        "Lomidze",
        "abashidze",
        "Abashidze",
        "202 555",
        "2025550",
        "example.org",
        "drawings",
        "Thanks",
        "gate code",
        // the lake picture in thread 1 (its colours, as the data URL spells them)
        "f6c36a",
    ] {
        assert!(!printed.contains(secret), "{secret} in a debug print");
    }
}
