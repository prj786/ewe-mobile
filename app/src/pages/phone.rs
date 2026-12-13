//! Phone (`src/lib/screens/Phone.svelte`): the device at a glance. Who it is
//! and how it is doing (battery, mobile signal), the things you do to a
//! phone from a desk — ring it, hand it the clipboard or a file, open its
//! storage — and the newest of what is waiting on it. Every block leads to
//! the page that has the rest.
//!
//! "Clipboard both ways" (FEATURE-RICH C9): copy here, paste on the phone —
//! KDE Connect's auto-share, switchable; copy on the phone, paste here —
//! Android allows that only to an app a computer has allowed over the
//! debugging link, which ewe Mobile does by itself once the link is up.

use ewe::iced::widget::{button as iced_button, column, container, row};
use ewe::prelude::*;
use ewe::theme::Text as TextClass;
use ewe::widget::{Thresholds, avatar, badge, button, icon_button, meter, spinner, switch};
use serde_json::Value;

use crate::app::Message;
use crate::cx::{Cx, Said};
use crate::demo::Demo;
use crate::format::{battery_icon, device_icon, signal_icon, snippet, when};
use crate::pages::{Layers, PageMsg, Route};
use crate::parts::{self, group, row_of};
use crate::pic::Pic;
use crate::store::{StoreMsg, files, media, screen, talk};
use crate::style;

#[derive(Debug, Default)]
pub struct State {
    /// `clipKey` when the clipboard was last looked at.
    pub clip_key: String,
    /// an action is out (ring, ping, the clipboard): one at a time each
    pub busy: Vec<&'static str>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// A tile: ring | clip | files | browse | ping.
    Act(&'static str),
    Acted(&'static str, Result<(), String>),
}

fn m(msg: Msg) -> Message {
    Message::Page(PageMsg::Phone(msg))
}

fn store(msg: StoreMsg) -> Message {
    Message::Store(msg)
}

/// `signalWord(s)`.
pub fn signal_word(s: i64) -> &'static str {
    [
        "No signal",
        "Weak signal",
        "Fair signal",
        "Good signal",
        "Strong signal",
    ][s.clamp(0, 4) as usize]
}

/// The tiles of "Do": what the phone offers, in this order.
pub fn actions(cx: &Cx) -> Vec<(&'static str, &'static str, &'static str, &'static str)> {
    let s = &cx.store;
    let mut a = Vec::new();
    if s.can(&["findmyphone"]) {
        a.push((
            "ring",
            "bell-ring",
            "Ring it",
            "Plays a sound so you can find it",
        ));
    }
    if s.can(&["clipboard"]) {
        a.push((
            "clip",
            "clipboard-copy",
            "Send clipboard",
            "What you copied here, on the phone",
        ));
    }
    if s.can(&["share"]) {
        a.push((
            "files",
            "upload",
            "Send files…",
            "Pictures, documents, anything",
        ));
    }
    if s.can(&["sftp"]) {
        a.push((
            "browse",
            "folder-open",
            "Browse its files",
            "Opens the phone in ewe Files",
        ));
    }
    if s.can(&["ping"]) {
        a.push(("ping", "radar", "Ping", "A test notification on the phone"));
    }
    a
}

/// `clipShown`: the phone has the clipboard feature at all.
fn clip_shown(cx: &Cx) -> bool {
    cx.store
        .device()
        .is_some_and(|d| d.paired && d.supported.iter().any(|p| p == "clipboard"))
}

/// `clipKey`: look at the clipboard again on the way in, and whenever the
/// phone comes into reach or another one is picked.
fn clip_key(cx: &Cx) -> String {
    match cx.store.device() {
        Some(d) if clip_shown(cx) && !d.id.is_empty() => format!("{}/{}", d.id, cx.store.usable()),
        _ => String::new(),
    }
}

pub fn open(st: &mut State, cx: &mut Cx) -> Task<Message> {
    follow(st, cx)
}

/// The page's effects: the clipboard's look (keyed on a string — a fresh
/// devices list for the same phone is no reason), and the photos of the
/// threads shown (Avatar's "when it first scrolls into view").
pub fn follow(st: &mut State, cx: &mut Cx) -> Task<Message> {
    let mut t = Vec::new();
    let key = clip_key(cx);
    if key != st.clip_key {
        st.clip_key = key.clone();
        if !key.is_empty() {
            t.push(screen::load_clip(cx, false));
        }
    }
    t.push(need_photos(cx, 4));
    Task::batch(t)
}

/// Ask for the photos of the first `n` threads' people, once each.
pub fn need_photos(cx: &mut Cx, n: usize) -> Task<Message> {
    let device = cx.device_id();
    let want: Vec<String> = cx
        .store
        .talk
        .threads
        .iter()
        .take(n)
        .filter(|t| t.addresses.len() == 1)
        .filter_map(|t| cx.store.contact(&t.addresses[0]))
        .filter(|c| c.has_photo && !cx.store.talk.photos.contains_key(&c.uid))
        .filter(|c| {
            !cx.store
                .talk
                .photo_asked
                .contains(&format!("{device}/{}", c.uid))
        })
        .map(|c| c.uid.clone())
        .collect();
    Task::batch(
        want.into_iter()
            .map(|uid| talk::update(cx, talk::Msg::NeedPhoto(uid))),
    )
}

pub fn update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Act("files") => Task::done(store(StoreMsg::Files(files::Msg::Pick))),
        Msg::Act("browse") => Task::done(store(StoreMsg::Files(files::Msg::Open))),
        Msg::Act(what) => {
            if st.busy.contains(&what) {
                return Task::none();
            }
            st.busy.push(what);
            let action = match what {
                "ring" => "ring",
                "clip" => "clipboard",
                _ => "ping",
            };
            let api = cx.api.clone();
            let device = cx.device_id();
            Task::perform(async move { api.act(&device, action).await }, move |r| {
                m(Msg::Acted(what, r))
            })
        }
        Msg::Acted(what, r) => {
            st.busy.retain(|b| *b != what);
            let phone = cx.store.device().map(|d| d.name.clone());
            match (what, r) {
                ("ring", Ok(())) => cx.toast(
                    format!(
                        "**{}** is ringing. Stop it on the phone.",
                        phone.unwrap_or_else(|| "The phone".into())
                    ),
                    Said::Success,
                ),
                ("ring", Err(e)) => cx.fail(&e, "Couldn’t ring the phone."),
                ("clip", Ok(())) => cx.toast("Clipboard sent to the phone", Said::Success),
                ("clip", Err(e)) => cx.fail(&e, "Couldn’t send the clipboard."),
                (_, Ok(())) => cx.toast(
                    format!(
                        "Ping sent to **{}**",
                        phone.unwrap_or_else(|| "the phone".into())
                    ),
                    Said::Success,
                ),
                (_, Err(e)) => cx.fail(&e, "Couldn’t reach the phone."),
            }
            Task::none()
        }
    }
}

pub fn view<'a>(_st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut blocks: Vec<Element<'a, Message>> = vec![hero(cx)];
    let on = cx.store.usable();

    let acts = actions(cx);
    if !acts.is_empty() {
        let busy = cx.store.files.storage.busy;
        let tiles = crate::grid::fill(7.0 * s.control_md, s.space_s, move || {
            acts.iter()
                .map(|(id, glyph, title, desc)| tile(id, glyph, title, desc, on, busy))
                .collect()
        });
        // `.group { margin-top }` after the hero (only a header bar takes it away)
        blocks.push(group("Do").block(tiles).view());
    }

    if clip_shown(cx) {
        blocks.push(clipboard(cx));
    }

    if let Some(p) = cx
        .store
        .media
        .now
        .as_ref()
        .filter(|p| !p.title.is_empty() || p.playing)
        .filter(|_| cx.store.can(&["mprisremote"]))
    {
        blocks.push(playing(p, on));
    }

    let msgs = cx.store.can(&["sms"])
        || !cx.store.talk.threads.is_empty()
        || (!on && cx.store.supports("sms"));
    let notes = cx.store.can(&["notifications"])
        || !cx.store.notes.list.is_empty()
        || (!on && cx.store.supports("notifications"));
    if msgs || notes {
        let cols = crate::grid::fit(10.0 * s.control_md, s.space_md, move || {
            let mut c = Vec::new();
            if msgs {
                c.push(threads(cx, on));
            }
            if notes {
                c.push(notifications(cx, on));
            }
            c
        });
        blocks.push(cols);
    }
    parts::page(true, blocks)
}

/// `.hero`: the glyph, the name and its state, the battery.
fn hero<'a>(cx: &'a Cx) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let d = cx.store.device();
    let on = cx.store.usable();
    let glyph = container(
        icon(device_icon(d.map_or("", |d| d.kind.as_str())))
            .size(IconSize::Xxl)
            .class(TextClass::Accent),
    )
    .center(s.icon_4xl)
    .class(style::hero_glyph());
    let mut state = row![if on {
        badge("Connected").tone(Tone::Success)
    } else {
        badge("Not in reach")
    }]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    if let (true, Some(sig)) = (on, d.and_then(|d| d.signal.as_ref())) {
        state = state.push(
            row![
                icon(signal_icon(sig.strength))
                    .size(IconSize::Sm)
                    .class(TextClass::Secondary),
                ewe::iced::widget::text(format!("{} · {}", sig.kind, signal_word(sig.strength)))
                    .size(s.font_s)
                    .line_height(ewe::iced::Pixels(s.line_s))
                    .class(TextClass::Secondary),
            ]
            .spacing(s.space_xs)
            .align_y(Alignment::Center),
        );
    }
    let text = column![
        ewe::widget::ellipsis(d.map_or(String::new(), |d| d.name.clone()))
            .style(Type::H2)
            .class(TextClass::Primary)
            .width(Length::Fill),
        state,
    ]
    .spacing(s.space_xs)
    .width(Length::Fill);
    let mut line = row![glyph, text]
        .spacing(s.space_md)
        .align_y(Alignment::Center);
    if let Some(b) = d.and_then(|d| d.battery) {
        let th = if b.charging {
            Thresholds::low(-1.0, -1.0)
        } else {
            // `<= 20` warning, `<= 10` danger (whole percents)
            Thresholds::low(21.0, 11.0)
        };
        let m = meter(
            if b.charging { "Charging" } else { "Battery" },
            b.charge as f32,
        )
        .icon(battery_icon(b.charge, b.charging))
        .value_text(format!("{}%", b.charge))
        .thresholds(th);
        line = line.push(container(m).width(6.0 * s.control_md));
    }
    container(line)
        .padding(Padding {
            top: s.space_md + s.space_s,
            right: 0.0,
            bottom: s.space_s,
            left: 0.0,
        })
        .width(Length::Fill)
        .into()
}

/// One tile of "Do" (`.ewe-card--compact.ewe-card--interactive.tile`).
fn tile<'a>(
    id: &'static str,
    glyph: &'static str,
    title: &'static str,
    desc: &'static str,
    on: bool,
    busy: bool,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let disabled = !on || (id == "browse" && busy);
    let words = if id == "browse" && busy {
        "Connecting…"
    } else {
        desc
    };
    let ink = if disabled {
        TextClass::Disabled
    } else {
        TextClass::Primary
    };
    // `.tile__title`, `.tile__desc`: they wrap (a narrow tile is taller)
    let content = row![
        container(icon(glyph).class(if disabled {
            TextClass::Disabled
        } else {
            TextClass::Primary
        }))
        .center(s.control_lg)
        .class(style::card_icon()),
        column![
            ewe::typography::styled(Type::BodyStrong, title)
                .class(ink)
                .width(Length::Fill),
            ewe::typography::styled(Type::Caption, words)
                .class(if disabled {
                    TextClass::Disabled
                } else {
                    TextClass::Muted
                })
                .width(Length::Fill),
        ]
        .width(Length::Fill),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    // stretched to its grid row (grid::fill), the card keeps its content in
    // the middle (`.tile { align-items: center }`)
    let content = container(content).align_y(Alignment::Center);
    let msg = (!disabled).then_some(m(Msg::Act(id)));
    let b = iced_button(content)
        .padding(s.space_s + s.space_xs + t.shape.border_1)
        .width(Length::Fill)
        .class(style::tile())
        .on_press_maybe(msg.clone());
    ewe::focus::focusable(b)
        .on_activate_maybe(msg)
        .ring(ewe::focus::Ring::Outside)
        .radius(t.shape.rounded)
        .into()
}

/// "Clipboard both ways": two rows and the note.
fn clipboard<'a>(cx: &'a Cx) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let on = cx.store.usable();
    let clip = &cx.store.screen.clip;
    let off = on && !cx.store.can(&["clipboard"]);
    let here = &clip.pc_to_phone;
    let there = &clip.phone_to_pc;
    let off_words = "The clipboard is switched off for this phone under Devices.";
    let here_desc = if off {
        off_words.to_string()
    } else if here.on {
        "On: what you copy on this computer is on the phone’s clipboard too.".into()
    } else {
        "Off: what you copy here stays here. Send clipboard hands it over once.".into()
    };
    let sw = switch(here.on && !off).on_toggle_maybe(
        (!off && clip.ready).then_some(|v| store(StoreMsg::Screen(screen::Msg::AutoShare(v)))),
    );
    let first = row_of("Copy here, paste on the phone")
        .icon("clipboard-copy")
        .desc(here_desc)
        .dim(off)
        .trail(sw)
        .view();

    let there_desc = if off {
        off_words.to_string()
    } else if there.state == "granted" {
        format!(
            "On{}. The phone may ask once, “Allow access to all device logs?” — tap Allow.",
            if there.remembered {
                ", allowed over the screen link"
            } else {
                ""
            }
        )
    } else if there.state == "no-app" {
        "Needs ewe Mobile for Android on the phone; the stock KDE Connect app can’t.".into()
    } else if there.state == "missing" || there.state == "error" {
        if there.error.is_empty() {
            "The phone didn’t take it.".into()
        } else {
            there.error.clone()
        }
    } else if !clip.ready || clip.busy {
        "Looking…".into()
    } else {
        "Android lets a phone app read its clipboard only when a computer allows it. Switch on the screen link once to allow it.".into()
    };
    let mut second = row_of("Copy on the phone, paste here")
        .icon("smartphone")
        .desc(there_desc)
        .dim(off);
    if clip.busy {
        second = second.trail(spinner().size(IconSize::Sm));
    } else if off {
        second = second.trail(
            button("Devices")
                .ghost()
                .size(ControlSize::Sm)
                .on_press(Message::Go(Route::Devices)),
        );
    } else if there.state == "granted" {
        second = second.trail(badge("On").tone(Tone::Success));
    } else if there.state == "missing" || there.state == "error" {
        // the link was up when it was looked at: try it again (a link gone
        // since reads as no-link)
        second = second.trail(
            button("Try again")
                .size(ControlSize::Sm)
                .on_press(store(StoreMsg::Screen(screen::Msg::LoadClip(true)))),
        );
    } else if there.state == "no-link" {
        second = second.trail(
            button("Screen link")
                .size(ControlSize::Sm)
                .on_press(Message::Go(Route::Screen)),
        );
    }
    let _ = s;
    group("Clipboard both ways")
        .rows(vec![first, second.view()])
        .block(parts::note(
            "While the phone’s screen is mirrored here, the clipboard goes both ways by itself.",
        ))
        .view()
}

/// "Playing on the phone": the cover, the title, the three controls.
fn playing<'a>(p: &'a media::Playing, on: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let cover = parts::picture(
        p.art_small.as_ref(),
        s.control_xl,
        t.shape.primary,
        parts::glyph_box("music", s.control_xl, t.shape.primary),
    );
    let act = |a: &str| store(StoreMsg::Media(media::Msg::Do(a.into())));
    let desc: Vec<&str> = [p.artist.as_str(), p.player.as_str()]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect();
    let title = if p.title.is_empty() {
        "Nothing playing".to_string()
    } else {
        p.title.clone()
    };
    let r = row_of(title)
        .lead(cover)
        .desc(desc.join(" · "))
        .trail(icon_button("skip-back", "Previous").on_press_maybe(on.then(|| act("Previous"))))
        .trail(
            icon_button(
                if p.playing { "pause" } else { "play" },
                if p.playing { "Pause" } else { "Play" },
            )
            .variant(ewe::theme::IconVariant::Secondary)
            .round(true)
            .on_press_maybe(on.then(|| act("PlayPause"))),
        )
        .trail(icon_button("skip-forward", "Next").on_press_maybe(on.then(|| act("Next"))))
        .view();
    group("Playing on the phone")
        .action(
            button("Open Media")
                .ghost()
                .size(ControlSize::Sm)
                .on_press(Message::Go(Route::Media)),
        )
        .rows(vec![r])
        .view()
}

/// An avatar (Avatar.svelte): the contact's photo, else their initials,
/// else a person; a group shows people.
pub fn face<'a>(cx: &'a Cx, address: &str, group: bool) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let who = cx.store.contact(address);
    let photo = who
        .filter(|_| !group)
        .and_then(|c| cx.store.talk.photos.get(&c.uid))
        .and_then(Option::as_ref);
    match photo {
        Some(Pic::Raster(h)) => avatar("").image(h.clone()).into(),
        Some(Pic::Vector(h)) => ewe::iced::widget::svg(h.clone())
            .width(s.control_lg)
            .height(s.control_lg)
            .into(),
        None if group => avatar("").icon("users").into(),
        None => {
            let name = who.map_or("", |c| c.name.as_str());
            let letters = crate::format::initials(name);
            if letters.is_empty() {
                avatar("").icon("user").neutral().into()
            } else {
                avatar(name).label(letters).into()
            }
        }
    }
}

/// The Messages column: the four newest threads.
fn threads<'a>(cx: &'a Cx, on: bool) -> Element<'a, Message> {
    let list = &cx.store.talk.threads;
    let rows: Vec<Element<'a, Message>> = if list.is_empty() {
        let words = if !on {
            "Shows when the phone is in reach."
        } else if cx.store.talk.threads_ready {
            "No messages on the phone."
        } else {
            "Reading messages…"
        };
        vec![row_of("").plain().desc(words).view()]
    } else {
        list.iter()
            .take(4)
            .map(|t| {
                let first = t.addresses.first().map(String::as_str).unwrap_or("");
                let you = if t.kind == 1 { "" } else { "You: " };
                row_of(cx.store.title_of(&t.addresses))
                    .one_line()
                    .strong(t.kind == 1 && !t.read)
                    .lead(face(cx, first, t.addresses.len() > 1))
                    .desc(format!(
                        "{you}{}",
                        snippet(&t.body, t.attachments.first().map(|a| a.mime.as_str()))
                    ))
                    .trail(parts::trail_text(when(t.date, cx.store.now, &cx.clock)))
                    .on_press(Message::OpenThread(t.thread))
                    .view()
            })
            .collect()
    };
    group("Messages")
        .action(
            button("Show all")
                .ghost()
                .size(ControlSize::Sm)
                .on_press(Message::Go(Route::Messages)),
        )
        .rows(rows)
        .view()
}

/// The Notifications column: the four newest that are not silent.
fn notifications<'a>(cx: &'a Cx, on: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let list: Vec<_> = cx
        .store
        .notes
        .list
        .iter()
        .filter(|n| !n.silent)
        .take(4)
        .collect();
    let rows: Vec<Element<'a, Message>> = if list.is_empty() {
        let words = if !on {
            "Shows when the phone is in reach."
        } else if cx.store.notes.ready {
            "Nothing waiting on the phone."
        } else {
            "Reading notifications…"
        };
        vec![row_of("").plain().desc(words).view()]
    } else {
        list.into_iter()
            .map(|n| {
                let lead = parts::picture(
                    n.pic.as_ref(),
                    s.control_lg,
                    t.shape.primary,
                    container(icon("bell"))
                        .center(s.control_lg)
                        .class(ewe::theme::Container::Tile { accent: false })
                        .into(),
                );
                let title = if n.title.is_empty() { &n.app } else { &n.title };
                let desc: Vec<&str> = [
                    if n.title.is_empty() {
                        ""
                    } else {
                        n.app.as_str()
                    },
                    n.text.as_str(),
                ]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect();
                row_of(title.clone())
                    .one_line()
                    .lead(lead)
                    .desc(desc.join(" · "))
                    .on_press(Message::Go(Route::Notifications))
                    .view()
            })
            .collect()
    };
    group("Notifications")
        .action(
            button("Show all")
                .ghost()
                .size(ControlSize::Sm)
                .on_press(Message::Go(Route::Notifications)),
        )
        .rows(rows)
        .view()
}

pub fn layers<'a>(_st: &'a State, _cx: &'a Cx) -> Layers<'a> {
    Layers::default()
}

pub fn subscription(_st: &State, _cx: &Cx) -> Subscription<Message> {
    Subscription::none()
}

pub fn scene(_st: &mut State, _cx: &mut Cx, _scene: &str) -> Task<Message> {
    Task::none()
}

pub fn demo(_d: &Demo, _cmd: &str, _args: &Value) -> Option<Result<Value, String>> {
    None
}

pub fn demo_scene(_d: &mut Demo, _scene: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_in_words() {
        assert_eq!(signal_word(3), "Good signal");
        assert_eq!(signal_word(-1), "No signal");
        assert_eq!(signal_word(9), "Strong signal");
    }
}
