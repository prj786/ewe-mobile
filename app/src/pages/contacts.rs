//! Contacts (`src/lib/screens/Contacts.svelte`): the phone's address book,
//! read-only. Pick someone to write to them, have the phone dial them, or
//! copy a number. The book is the copy the phone last shared — it is still
//! here while the phone is away.
//!
//! - The book can be thousands long and its rows are of two heights (a
//!   letter, a person): only the rows on screen are built (the offsets are
//!   known, so the rest is two spacers), the letter of the section scrolled
//!   into stays at the top (`.letter { position: sticky }`), and a face asks
//!   for its photo when it comes on screen.
//! - Names under a letter each, Georgian as it is, "#" last; the search
//!   finds a name, a company, or two or more digits of a number.
//! - Ctrl+F the search (in one-pane mode the list comes back first).
//! - Opening the page sends nothing to the phone.

use std::cell::Cell;

use ewe::iced::Pixels;
use ewe::iced::widget::{
    Column, button as iced_button, column, container, responsive, row, scrollable, space, stack,
    text,
};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Container, Text as TextClass, bg, color, rounded};
use ewe::widget::{AvatarSize, ControlSize, button, ellipsis, icon_button};
use serde_json::{Value, json};

use crate::app::Message;
use crate::cx::Cx;
use crate::demo::Demo;
use crate::format::digits;
use crate::pages::messages::{face, pane};
use crate::pages::{Layers, PageMsg};
use crate::parts::{self, group, row_of};
use crate::store::StoreMsg;
use crate::store::talk::text::{kind_word, letter_of};
use crate::store::talk::{self, Contact, Private};

/// The page's own variables.
pub struct State {
    /// the search
    pub query: String,
    /// the contact shown (its uid; "" for none)
    pub selected: String,
    /// the list's scroll offset and height (what is on screen)
    pub offset: f32,
    pub viewport: f32,
    /// one pane at a time (set by the view)
    pub one: Cell<bool>,
}

impl Default for State {
    fn default() -> Self {
        State {
            query: String::new(),
            selected: String::new(),
            offset: 0.0,
            // until the list says: a tall window's worth
            viewport: 2.0 * 18.0 * ewe::theme::tokens().size.control_2xl,
            one: Cell::new(false),
        }
    }
}

/// Privacy: what was searched for never reaches a `{:?}`.
impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    Query(Private<String>),
    /// A person in the list (a uid).
    Select(String),
    /// The back button (one-pane mode).
    Back,
    /// The list scrolled: its offset and height.
    Scrolled(f32, f32),
    /// Ctrl+F.
    Find,
}

fn m(msg: Msg) -> Message {
    Message::Page(PageMsg::Contacts(msg))
}

fn store(msg: talk::Msg) -> Message {
    Message::Store(StoreMsg::Talk(msg))
}

pub fn search_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("contacts-search")
}

fn list_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("contacts-list")
}

/// The people the search leaves: by name, company, or two or more digits.
pub fn filtered<'a>(contacts: &'a [Contact], query: &str) -> Vec<&'a Contact> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return contacts.iter().collect();
    }
    let qd = digits(&q);
    contacts
        .iter()
        .filter(|c| {
            c.name.to_lowercase().contains(&q)
                || c.org.to_lowercase().contains(&q)
                || (qd.len() >= 2 && c.phones.iter().any(|p| digits(&p.number).contains(&qd)))
        })
        .collect()
}

/// One entry of the list: a letter over its people, or a person.
#[derive(Clone)]
pub enum Item<'a> {
    Letter(String),
    Person(&'a Contact),
}

/// The people under a letter each, in the book's order; names that start
/// with a digit, a sign or an emoji share "#", last. Gathered by letter,
/// not by runs: the book is sorted by code point, so "#" names sit at both
/// ends of it and a letter can come twice.
pub fn sections<'a>(list: &[&'a Contact]) -> Vec<(String, Vec<&'a Contact>)> {
    let mut out: Vec<(String, Vec<&'a Contact>)> = Vec::new();
    for c in list {
        let letter = letter_of(&c.name);
        match out.iter_mut().find(|(l, _)| *l == letter) {
            Some((_, items)) => items.push(c),
            None => out.push((letter, vec![c])),
        }
    }
    if let Some(i) = out.iter().position(|(l, _)| l == "#") {
        let other = out.remove(i);
        out.push(other);
    }
    out
}

fn items<'a>(sections: &[(String, Vec<&'a Contact>)]) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    for (letter, people) in sections {
        out.push(Item::Letter(letter.clone()));
        out.extend(people.iter().map(|c| Item::Person(c)));
    }
    out
}

/// A letter is `.letter` (4 + 14 + 4), a person `.thread--one` (40); 2 apart.
fn height(item: &Item) -> f32 {
    let s = ewe::theme::tokens().size;
    match item {
        Item::Letter(_) => s.line_xs + 2.0 * s.space_xs,
        Item::Person(_) => s.control_xl,
    }
}

/// Where each item starts, and the whole list's height.
fn offsets(items: &[Item]) -> (Vec<f32>, f32) {
    let gap = ewe::theme::tokens().size.space_xxs;
    let mut at = Vec::with_capacity(items.len());
    let mut y = 0.0;
    for (i, it) in items.iter().enumerate() {
        at.push(y);
        y += height(it);
        if i + 1 < items.len() {
            y += gap;
        }
    }
    (at, y)
}

/// The items to build for this much list on screen: those that touch it,
/// a screen's worth either side.
pub fn window(at: &[f32], total: f32, offset: f32, viewport: f32) -> (usize, usize) {
    let from = (offset - viewport).max(0.0);
    let to = (offset + 2.0 * viewport).min(total);
    let a = at.partition_point(|y| *y < from).saturating_sub(1);
    let b = at.partition_point(|y| *y <= to);
    (a, b.max(a))
}

pub fn open(_st: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn follow(_st: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn update(st: &mut State, _cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Query(Private(q)) => {
            st.query = q;
            // another list: from its top (what is built follows the offset)
            st.offset = 0.0;
            ewe::iced::widget::operation::snap_to(
                list_id(),
                ewe::iced::widget::operation::RelativeOffset { x: 0.0, y: 0.0 },
            )
        }
        Msg::Select(uid) => {
            st.selected = uid;
            Task::none()
        }
        Msg::Back => {
            st.selected.clear();
            Task::none()
        }
        Msg::Scrolled(offset, height) => {
            st.offset = offset;
            if height > 0.0 {
                st.viewport = height;
            }
            Task::none()
        }
        Msg::Find => {
            if st.one.get() {
                st.selected.clear();
            }
            Task::done(Message::Nothing)
                .chain(ewe::focus::to(search_id()))
                .chain(ewe::iced::widget::operation::select_all(search_id()))
        }
    }
}

pub fn view<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    responsive(move |size| {
        let one = pane::one_pane(size.width);
        st.one.set(one);
        let person = cx.store.talk.contacts.iter().find(|c| c.uid == st.selected);
        pane::split(one, person.is_some(), list(st, cx), detail(cx, person, one))
    })
    .into()
}

/// `.thread.thread--one`: `surface-hover` under the pointer,
/// `surface-pressed` pressed, `accent-subtle` when it is the one shown.
fn person_class(selected: bool) -> BtnClass<'static> {
    BtnClass::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        use ewe::iced::widget::button::Status;
        let fill = match status {
            _ if selected => Some(c.accent_subtle),
            Status::Pressed => Some(c.surface_pressed),
            Status::Hovered => Some(c.surface_hover),
            _ => None,
        };
        ewe::iced::widget::button::Style {
            background: fill.map(bg),
            text_color: color(c.text_primary),
            border: rounded(tk.shape.primary),
            ..Default::default()
        }
    })
}

/// `.letter`: the section's letter, on the pane's own surface (it stays at
/// the top while its people scroll under it).
fn letter<'a>(l: &str) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(
        text(l.to_string())
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .font(pane::semibold())
            .class(TextClass::Muted),
    )
    .padding(Padding::from([s.space_xs, s.space_s]))
    .width(Length::Fill)
    .class(Container::custom(|t: &Theme| container::Style {
        background: Some(bg(t.tokens().color.surface_raised)),
        ..Default::default()
    }))
    .into()
}

fn person_row<'a>(cx: &'a Cx, c: &'a Contact, selected: bool) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let line = row![
        face::face(cx, Some(c), "", false, AvatarSize::Sm),
        ellipsis(c.name.clone())
            .size(s.font_md)
            .line_height(Pixels(s.line_md))
            .font(pane::medium())
            .class(TextClass::Primary)
            .width(Length::Fill),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    let msg = m(Msg::Select(c.uid.clone()));
    let b = iced_button(
        container(line)
            .height(Length::Fill)
            .align_y(Alignment::Center),
    )
    .padding(Padding::from([s.space_xs, s.space_s]))
    .width(Length::Fill)
    .height(s.control_xl)
    .class(person_class(selected))
    .on_press(msg.clone());
    ewe::focus::focusable(b)
        .on_activate(msg)
        .ring(ewe::focus::Ring::Inside)
        .radius(tk.shape.primary)
        .into()
}

/// `.split__list`: the head, the search, the book, how many.
fn list<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let usable = cx.store.usable();
    let t = &cx.store.talk;
    let head = pane::listhead(
        "Contacts",
        icon_button("refresh-cw", "Ask the phone for its contacts again")
            .on_press_maybe(
                (usable && cx.store.can(&["contacts"])).then(|| store(talk::Msg::SyncContacts)),
            )
            .into(),
    );
    let search = pane::search(st.query.as_str(), search_id(), |q| {
        m(Msg::Query(Private(q)))
    });
    let found = filtered(&t.contacts, &st.query);
    let body: Element<'a, Message> = if found.is_empty() {
        let q = st.query.trim();
        pane::list_body(vec![if !t.contacts_ready {
            pane::listnote(true, "Reading contacts…")
        } else if !q.is_empty() {
            pane::listnote(false, format!("Nobody matches “{q}”."))
        } else {
            parts::empty(
                "contact",
                "No contacts yet",
                "Allow KDE Connect to read contacts on the phone, then ask again.",
                Some(
                    button("Ask the phone")
                        .size(ControlSize::Sm)
                        .on_press_maybe(usable.then(|| store(talk::Msg::SyncContacts)))
                        .into(),
                ),
                true,
            )
        }])
    } else {
        book(st, cx, found)
    };
    let mut col = column![head, search, body]
        .width(Length::Fill)
        .height(Length::Fill);
    if !t.contacts.is_empty() {
        let n = t.contacts.len();
        col = col.push(pane::listfoot(format!(
            "{n} {}",
            if n == 1 { "contact" } else { "contacts" }
        )));
    }
    col.into()
}

/// The book: only what is on screen is built, a spacer for the rest; the
/// letter of the section at the top stays there.
fn book<'a>(st: &'a State, cx: &'a Cx, found: Vec<&'a Contact>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let secs = sections(&found);
    // the items borrow the sections: build them into a column here
    let all = items(&secs);
    let (at, total) = offsets(&all);
    let (a, b) = window(&at, total, st.offset, st.viewport);
    let mut col = Column::new().width(Length::Fill);
    if a > 0 {
        col = col.push(space().height(at[a]));
    }
    for i in a..b {
        let el = match &all[i] {
            Item::Letter(l) => letter(l),
            Item::Person(c) => person_row(cx, c, c.uid == st.selected),
        };
        let gap = if i + 1 < all.len() { s.space_xxs } else { 0.0 };
        col = col.push(container(el).padding(Padding {
            bottom: gap,
            ..Padding::ZERO
        }));
    }
    if b < all.len() {
        col = col.push(space().height(total - at[b]));
    }
    // the section scrolled into: its letter stays at the top
    let sticky = (st.offset > 0.0)
        .then(|| {
            all.iter()
                .zip(&at)
                .take_while(|(_, y)| **y <= st.offset)
                .filter_map(|(it, _)| match it {
                    Item::Letter(l) => Some(l.clone()),
                    Item::Person(_) => None,
                })
                .last()
        })
        .flatten();
    let scroll = scrollable(container(col).padding(Padding {
        top: 0.0,
        right: s.space_s,
        bottom: s.space_s,
        left: s.space_s,
    }))
    .id(list_id())
    .direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(s.space_xs)
            .scroller_width(s.space_xs)
            .margin(s.space_xxs),
    ))
    .on_scroll(|v| m(Msg::Scrolled(v.absolute_offset().y, v.bounds().height)))
    .width(Length::Fill)
    .height(Length::Fill);
    match sticky {
        Some(l) => stack![
            scroll,
            container(letter(&l)).padding(Padding::from([0.0, s.space_s]))
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
        None => scroll.into(),
    }
}

/// `.split__detail`: the person, or "Choose a contact".
fn detail<'a>(cx: &'a Cx, shown: Option<&'a Contact>, one: bool) -> Element<'a, Message> {
    let Some(c) = shown else {
        return pane::center_empty(
            "contact",
            "Choose a contact",
            "Write to them, have the phone dial them, or copy a number.",
            None,
        );
    };
    let s = ewe::theme::tokens().size;
    // `.convhead--bare`: no edge, the back button only in one-pane mode
    let mut head = row![].spacing(s.space_s);
    if one {
        head = head.push(pane::back("Back to contacts", m(Msg::Back)));
    }
    let head = container(head)
        .padding(Padding {
            top: s.space_s,
            right: s.space_s,
            bottom: 0.0,
            left: s.space_s,
        })
        .width(Length::Fill);
    let body = scrollable(container(person(cx, c)).center_x(Length::Fill))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(s.space_xs)
                .scroller_width(s.space_xs)
                .margin(s.space_xxs),
        ))
        .width(Length::Fill)
        .height(Length::Fill);
    column![head, body]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// `.person`: the face, the name, the company, Message and Call, the
/// numbers, the addresses, the note.
fn person<'a>(cx: &'a Cx, c: &'a Contact) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let usable = cx.store.usable();
    let can_message = usable && cx.store.can(&["sms"]);
    let can_dial = usable && cx.store.can(&["share"]);
    let start = |n: &str| store(talk::Msg::Start(Private(vec![n.to_string()])));
    let dial = |n: &str| store(talk::Msg::Dial(Private(n.to_string())));
    let mut col = Column::new()
        .spacing(s.space_s)
        .align_x(Alignment::Center)
        .width(Length::Fill);
    col = col.push(face::face(cx, Some(c), "", false, AvatarSize::Xxl));
    col = col.push(
        container(
            ewe::typography::styled(Type::H2, c.name.clone())
                .class(TextClass::Primary)
                .align_x(ewe::iced::alignment::Horizontal::Center),
        )
        .padding(Padding {
            top: s.space_s,
            ..Padding::ZERO
        }),
    );
    if !c.org.is_empty() {
        col = col.push(
            text(c.org.clone())
                .size(s.font_md)
                .line_height(Pixels(s.line_md))
                .class(TextClass::Secondary),
        );
    }
    if let Some(first) = c.phones.first() {
        let n = first.number.as_str();
        col = col.push(
            container(
                row![
                    button("Message")
                        .primary()
                        .icon("message-square")
                        .on_press_maybe(can_message.then(|| start(n))),
                    button("Call on the phone")
                        .icon("phone")
                        .on_press_maybe(can_dial.then(|| dial(n))),
                ]
                .spacing(s.space_s),
            )
            .padding(Padding::from([s.space_s, 0.0])),
        );
    }
    if !c.phones.is_empty() {
        let rows = c
            .phones
            .iter()
            .map(|p| {
                let n = p.number.as_str();
                row_of(p.number.clone())
                    .plain()
                    .one_line()
                    .desc(kind_word(&p.kind))
                    .trail(pane::small_icon(
                        "message-square",
                        "Message",
                        can_message.then(|| start(n)),
                    ))
                    .trail(pane::small_icon(
                        "phone",
                        "Call on the phone",
                        can_dial.then(|| dial(n)),
                    ))
                    .trail(pane::small_icon(
                        "copy",
                        "Copy number",
                        Some(store(talk::Msg::Copy(
                            Private(p.number.clone()),
                            "Number copied",
                        ))),
                    ))
                    .view()
            })
            .collect();
        col = col.push(group("Phone").rows(rows).view());
    }
    if !c.emails.is_empty() {
        let rows = c
            .emails
            .iter()
            .map(|e| {
                row_of(e.clone())
                    .plain()
                    .one_line()
                    .trail(pane::small_icon(
                        "copy",
                        "Copy address",
                        Some(store(talk::Msg::Copy(Private(e.clone()), "Address copied"))),
                    ))
                    .view()
            })
            .collect();
        col = col.push(group("Email").rows(rows).view());
    }
    if !c.note.is_empty() {
        col = col.push(
            group("Note")
                .block(
                    container(
                        text(c.note.clone())
                            .size(s.font_md)
                            .line_height(Pixels(s.line_lg))
                            .class(TextClass::Secondary),
                    )
                    .padding(Padding::from([0.0, s.space_s]))
                    .width(Length::Fill),
                )
                .view(),
        );
    }
    container(col)
        .padding(Padding {
            top: s.space_md,
            right: s.space_lg,
            bottom: s.space_lg,
            left: s.space_lg,
        })
        .max_width(s.panel_lg + 2.0 * s.space_lg)
        .into()
}

pub fn layers<'a>(_st: &'a State, _cx: &'a Cx) -> Layers<'a> {
    Layers::default()
}

/// Ctrl+F (the search) while the page shows.
fn page_keys(
    e: ewe::iced::Event,
    _status: ewe::iced::event::Status,
    _w: ewe::iced::window::Id,
) -> Option<Message> {
    use ewe::iced::keyboard::{self, Key};
    let ewe::iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = e else {
        return None;
    };
    if !modifiers.control() || modifiers.alt() || modifiers.shift() {
        return None;
    }
    match key.as_ref() {
        Key::Character(c) if c.eq_ignore_ascii_case("f") => Some(m(Msg::Find)),
        _ => None,
    }
}

pub fn subscription(_st: &State, _cx: &Cx) -> Subscription<Message> {
    ewe::iced::event::listen_with(page_keys)
}

/// `--shot=<scene>`: what mock-shots.sh clicked or typed.
pub fn scene(_st: &mut State, _cx: &mut Cx, scene: &str) -> Task<Message> {
    match scene {
        "contacts-person" | "contacts-away" => Task::done(m(Msg::Select("c1".into()))),
        "contacts-person-org" => Task::done(m(Msg::Select("c2".into()))),
        "contacts-search" => Task::done(m(Msg::Query(Private("el".into())))),
        "contacts-search-none" => Task::done(m(Msg::Query(Private("zzq".into())))),
        "contacts-sync" => Task::done(store(talk::Msg::SyncContacts)),
        _ => Task::none(),
    }
}

/// devmock.js' answer this page owns: asked for its contacts again, the
/// phone says so a moment later.
pub fn demo(d: &Demo, cmd: &str, _args: &Value) -> Option<Result<Value, String>> {
    match cmd {
        "contacts_sync" => {
            d.emit(json!({ "kind": "contacts", "device": "mock_pixel" }));
            Some(Ok(Value::Null))
        }
        _ => None,
    }
}

/// A scene's changes to the demo's answers.
pub fn demo_scene(d: &mut Demo, scene: &str) {
    if scene == "contacts-reading" {
        d.hang("contacts");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(uid: &str, name: &str, number: &str, org: &str) -> Contact {
        Contact {
            uid: uid.into(),
            name: name.into(),
            org: org.into(),
            phones: vec![talk::Number {
                number: number.into(),
                kind: "mobile".into(),
            }],
            ..Contact::default()
        }
    }

    #[test]
    fn letters_in_the_books_order_georgian_as_is_and_hash_last() {
        let book = [
            person("1", "+1 202", "+1 202 555 0100", ""),
            person("2", "ana", "+1 202 555 0104", ""),
            person("3", "Dato", "+1 202 555 0105", ""),
            person("4", "მარიამ", "+1 202 555 0103", ""),
            person("5", "Anna", "+1 202 555 0106", ""),
            person("6", "😀 Joy", "+1 202 555 0107", ""),
        ];
        let list: Vec<&Contact> = book.iter().collect();
        let secs = sections(&list);
        let letters: Vec<&str> = secs.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(letters, ["A", "D", "მ", "#"]);
        assert_eq!(secs[0].1.len(), 2, "gathered by letter, not by runs");
        assert_eq!(secs[3].1.len(), 2);
    }

    #[test]
    fn the_search_finds_names_companies_and_digits() {
        let book = [
            person("1", "Giorgi Lomidze", "+1 202 555 0102", "Lomidze Studio"),
            person("2", "Elene Beridze", "+1 202 555 0106", ""),
            person("3", "Vakho", "+1 202 555 0110", "Plumber"),
        ];
        let names = |q: &str| -> Vec<String> {
            filtered(&book, q).iter().map(|c| c.name.clone()).collect()
        };
        assert_eq!(names("el"), ["Elene Beridze"]);
        assert_eq!(names("plumb"), ["Vakho"]);
        assert_eq!(names("0110"), ["Vakho"]);
        // one digit is not a number search
        assert!(names("1").is_empty());
        assert_eq!(names("  ").len(), 3);
    }

    #[test]
    fn only_what_is_on_screen_is_built() {
        let book: Vec<Contact> = (0..5000)
            .map(|i| person(&i.to_string(), &format!("Name {i:05}"), "+1 202", ""))
            .collect();
        let list: Vec<&Contact> = book.iter().collect();
        let secs = sections(&list);
        let all = items(&secs);
        let (at, total) = offsets(&all);
        assert_eq!(all.len(), 5001);
        let (a, b) = window(&at, total, 0.0, 600.0);
        assert_eq!(a, 0);
        assert!(b < 60, "{b} rows for a screen");
        let (a, b) = window(&at, total, 100_000.0, 600.0);
        assert!(a > 2000 && b - a < 60, "{a}..{b}");
        // the end: the last row is in
        let (_, b) = window(&at, total, total - 600.0, 600.0);
        assert_eq!(b, all.len());
    }
}
