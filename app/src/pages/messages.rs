//! Messages (`src/lib/screens/Messages.svelte`, `Composer.svelte`,
//! `NewMessage.svelte`): the phone's SMS and MMS. Conversations on the left,
//! the open one on the right — below 640 px of pane, one at a time. Names
//! and faces come from the phone's contacts; a message you send shows at
//! once as "Sending…" and settles when the phone reports it sent. The phone
//! does the sending: this is its SMS, at a keyboard.
//!
//! - The conversation list can be thousands long: libewe's `virtual_list`
//!   (only the rows on screen are built; a face asks for its photo when it
//!   comes on screen).
//! - The open conversation is anchored to its end: it opens there, stays
//!   there while messages arrive, and keeps the reader's place when earlier
//!   ones come in above ("Show earlier messages").
//! - The composer grows with its text (six lines, then it scrolls); Enter
//!   sends, Shift+Enter is a new line; one send at a time.
//! - Ctrl+N new message (in reach), Ctrl+F the search field (in one-pane
//!   mode the list comes back first).
//! - Opening the page sends nothing to the phone.

pub mod bleed;
pub mod picker;
pub mod pill;

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use ewe::iced::Pixels;
use ewe::iced::widget::operation::{AbsoluteOffset, RelativeOffset};
use ewe::iced::widget::text::{Span, Wrapping};
use ewe::iced::widget::text_editor::{Action, Binding, Content, Edit, KeyPress};
use ewe::iced::widget::{
    Column, button as iced_button, column, container, responsive, rich_text, row, scrollable, span,
    svg, text,
};
use ewe::iced::{Border, Font, border};
use ewe::prelude::*;
use ewe::selection::{Pick, Selection};
use ewe::theme::{Container, Text as TextClass, TextField, bg, color};
use ewe::widget::{
    AvatarSize, ControlSize, badge_dot, button, ellipsis, icon_button, spinner, virtual_list,
};
use serde_json::{Value, json};

use crate::app::Message;
use crate::cx::Cx;
use crate::demo::Demo;
use crate::format::{clock, number_key, snippet, when};
use crate::pages::{Layers, PageMsg};
use crate::parts::{face, pane};
use crate::pic::Pic;
use crate::store::StoreMsg;
use crate::store::talk::text::{
    Piece, day_key, day_label, is_number, kind_word, linkify, sms_parts,
};
use crate::store::talk::{self, Attachment, Pending, Private, Sending, Sms, thumb_key};
use picker::Picker;

/// The page's own variables (Messages.svelte's and the composer's).
pub struct State {
    /// the search over the conversations
    pub query: String,
    /// the list's keyboard cursor
    pub sel: Selection,
    /// New message, while it is open
    pub picking: Option<Picker>,
    /// the composer's text
    pub composer: Content,
    /// which conversation the composer is for (`{#key}`): another one
    /// starts it empty
    pub composer_key: Option<String>,
    /// the message the composer handed last (busy while it is out)
    pub sent: Option<u64>,
    /// how many messages of ours were shown (more: stick to the end)
    pub pending_seen: usize,
    /// the open thread's pictures were asked for at this length
    pub thumbs_key: String,
    /// The conversation's scroll as it said last: how far from its end,
    /// how tall; the newest message shown (a new one while the reader is
    /// further up keeps their place)
    pub from_end: f32,
    pub content: f32,
    pub tail: String,
    pub keep_place: bool,
    /// one pane at a time (set by the view: the pane's width)
    pub one: Cell<bool>,
}

impl Default for State {
    fn default() -> Self {
        State {
            query: String::new(),
            sel: Selection::single(),
            picking: None,
            composer: Content::new(),
            composer_key: None,
            sent: None,
            pending_seen: 0,
            thumbs_key: String::new(),
            from_end: 0.0,
            content: 0.0,
            tail: String::new(),
            keep_place: false,
            one: Cell::new(false),
        }
    }
}

/// Privacy: what was typed never reaches a `{:?}`.
impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("picking", &self.picking)
            .field("sent", &self.sent)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The search over the conversations.
    Query(Private<String>),
    /// The list: a click (opens) or the keyboard cursor moving.
    List(Pick),
    /// Enter on the cursor's row, or a double click.
    Activate(usize),
    /// The back button (one-pane mode).
    Back,
    /// New message: open (the button, Ctrl+N) and close.
    Pick,
    Unpick,
    PickQuery(Private<String>),
    PickMove(i32),
    PickAt(usize),
    PickEnter,
    PickScrolled(f32),
    /// A number picked: its thread, or a new message.
    Choose(Private<String>),
    /// The composer: an edit, a move, a selection.
    Edit(Private<Action>),
    /// Enter in the composer, the send button.
    Send,
    /// Ctrl+F.
    Find,
    /// The conversation scrolled (or grew): how far from its end, how tall.
    Scrolled(f32, f32),
    /// A scene's later step (`--shot`).
    Scene(&'static str),
}

pub fn m(msg: Msg) -> Message {
    Message::Page(PageMsg::Messages(msg))
}

fn store(msg: talk::Msg) -> Message {
    Message::Store(StoreMsg::Talk(msg))
}

pub fn search_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("messages-search")
}

pub fn conv_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("conversation")
}

pub fn composer_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("composer")
}

fn list_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("threads")
}

/// The conversations the search leaves: by who, by number, by words.
pub fn filtered<'a>(cx: &'a Cx, query: &str) -> Vec<&'a Sms> {
    let q = query.trim().to_lowercase();
    cx.store
        .talk
        .threads
        .iter()
        .filter(|t| {
            q.is_empty()
                || cx.store.title_of(&t.addresses).to_lowercase().contains(&q)
                || t.addresses.iter().any(|a| a.to_lowercase().contains(&q))
                || t.body.to_lowercase().contains(&q)
        })
        .collect()
}

/// Who the open conversation (or the new message) is with.
fn addresses(cx: &Cx) -> Vec<String> {
    let t = &cx.store.talk;
    match &t.compose {
        Some(c) => c.clone(),
        None => t.addresses_of(t.thread),
    }
}

fn is_open(cx: &Cx) -> bool {
    cx.store.talk.thread.is_some() || cx.store.talk.compose.is_some()
}

/// Nearer the end than this is at the end (Messages.svelte's `atEnd`).
const AT_END: f32 = 80.0; // ewe-lint: allow — Messages.svelte's 80 px

/// The conversation at its end (the scroll is anchored there: 0 is the end).
fn to_end() -> Task<Message> {
    ewe::iced::widget::operation::scroll_to(conv_id(), AbsoluteOffset { x: 0.0, y: 0.0 })
}

/// The conversation at its start.
fn to_start() -> Task<Message> {
    ewe::iced::widget::operation::snap_to(conv_id(), RelativeOffset { x: 0.0, y: 1.0 })
}

pub fn open(st: &mut State, cx: &mut Cx) -> Task<Message> {
    follow(st, cx)
}

/// The page's effects: the composer starts over for another conversation
/// (and takes the focus, as its autofocus did); writing sticks to the end;
/// the open thread's pictures are decoded as they come.
pub fn follow(st: &mut State, cx: &mut Cx) -> Task<Message> {
    let t = &cx.store.talk;
    let key = match (&t.compose, t.thread) {
        (Some(c), _) => format!("n{}", c.join(",")),
        (None, Some(th)) => format!("t{th}"),
        _ => String::new(),
    };
    let mut tasks = Vec::new();
    if st.composer_key.as_deref() != Some(key.as_str()) {
        st.composer_key = Some(key.clone());
        st.composer = Content::new();
        st.sent = None;
        st.pending_seen = t.pending_shown().len();
        st.from_end = 0.0;
        st.content = 0.0;
        st.keep_place = false;
        if !key.is_empty() {
            tasks.push(ewe::focus::to(composer_id()));
            tasks.push(to_end());
        }
    }
    // a message came in at the end while the reader is further up: their
    // place stays (the scroll is anchored to the end, so it would move)
    let tail = t
        .thread
        .and_then(|th| t.messages.get(&th))
        .and_then(|l| l.last())
        .map(|m| format!("{key}|{}:{}", m.uid, m.date))
        .unwrap_or_default();
    if tail != st.tail {
        let same = st.tail.split('|').next() == Some(key.as_str()) && !st.tail.is_empty();
        st.keep_place = same && st.from_end > AT_END;
        st.tail = tail;
    }
    let shown = t.pending_shown().len();
    if shown > st.pending_seen {
        tasks.push(to_end());
    }
    st.pending_seen = shown;
    if let Some(th) = t.thread {
        let k = format!("{th}:{}", t.messages.get(&th).map_or(0, Vec::len));
        if k != st.thumbs_key {
            st.thumbs_key = k;
            tasks.push(talk::update(cx, talk::Msg::NeedThumbs(th)));
        }
    }
    Task::batch(tasks)
}

/// The composer is busy while the message it handed is out.
fn busy(st: &State, cx: &Cx) -> bool {
    st.sent.is_some_and(|id| {
        cx.store
            .talk
            .pending
            .iter()
            .any(|p| p.id == id && p.handing)
    })
}

/// Composer.svelte's `submit()`: the box empties at once; nothing to send
/// it to gives the words back.
fn submit(st: &mut State, cx: &mut Cx) -> Task<Message> {
    let text = st.composer.text();
    if text.trim().is_empty() || busy(st, cx) || !cx.store.usable() {
        return Task::none();
    }
    st.composer = Content::new();
    match talk::send_message(cx, &text) {
        Some((id, t)) => {
            st.sent = Some(id);
            t
        }
        None => {
            st.composer = Content::with_text(&text);
            Task::none()
        }
    }
}

fn picker_update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message> {
    let Some(p) = st.picking.as_mut() else {
        return Task::none();
    };
    match msg {
        Msg::PickQuery(Private(q)) => {
            p.query = q;
            p.at = 0;
            Task::none()
        }
        Msg::PickMove(d) => {
            let n = picker::count(cx, p);
            if n == 0 {
                return Task::none();
            }
            p.at = (p.at as i64 + i64::from(d)).rem_euclid(n as i64) as usize;
            match picker::reveal(p, p.at) {
                Some(y) => ewe::iced::widget::operation::scroll_to(
                    picker::list_id(),
                    AbsoluteOffset { x: 0.0, y },
                ),
                None => Task::none(),
            }
        }
        Msg::PickAt(n) => {
            p.at = n;
            Task::none()
        }
        Msg::PickScrolled(y) => {
            p.offset = y;
            Task::none()
        }
        Msg::PickEnter => match picker::number_at(cx, p, p.at) {
            Some(n) => update(st, cx, Msg::Choose(Private(n))),
            None => Task::none(),
        },
        _ => Task::none(),
    }
}

pub fn update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Query(Private(q)) => {
            st.query = q;
            Task::none()
        }
        Msg::List(pick) => {
            st.sel.apply(pick);
            match pick {
                Pick::Click(i, _) => update(st, cx, Msg::Activate(i)),
                _ => Task::none(),
            }
        }
        Msg::Activate(i) => match filtered(cx, &st.query).get(i).map(|t| t.thread) {
            Some(th) => talk::open_thread(cx, th),
            None => Task::none(),
        },
        Msg::Back => talk::update(cx, talk::Msg::Close),
        Msg::Pick => {
            if cx.store.usable() && st.picking.is_none() {
                st.picking = Some(Picker::default());
            }
            Task::none()
        }
        Msg::Unpick => {
            st.picking = None;
            Task::none()
        }
        Msg::PickQuery(_)
        | Msg::PickMove(_)
        | Msg::PickAt(_)
        | Msg::PickEnter
        | Msg::PickScrolled(_) => picker_update(st, cx, msg),
        Msg::Choose(Private(number)) => {
            st.picking = None;
            talk::start_message(cx, &[number])
        }
        Msg::Edit(Private(action)) => {
            // a field that is off takes no words (moving and selecting still work)
            if action.is_edit() && !cx.store.usable() {
                return Task::none();
            }
            st.composer.perform(action);
            Task::none()
        }
        Msg::Send => submit(st, cx),
        Msg::Find => {
            // New message is over the page: its field has the keys
            if st.picking.is_some() {
                return Task::none();
            }
            if st.one.get() && is_open(cx) {
                cx.store.talk.thread = None;
                cx.store.talk.compose = None;
            }
            // the list is back on screen before it takes the focus
            Task::done(Message::Nothing)
                .chain(ewe::focus::to(search_id()))
                .chain(ewe::iced::widget::operation::select_all(search_id()))
        }
        Msg::Scrolled(from_end, content) => {
            let grew = content - st.content;
            let was = st.content;
            st.content = content;
            if st.keep_place && was > 0.0 && grew > 0.0 {
                st.keep_place = false;
                st.from_end = from_end + grew;
                return ewe::iced::widget::operation::scroll_to(
                    conv_id(),
                    AbsoluteOffset {
                        x: 0.0,
                        y: st.from_end,
                    },
                );
            }
            st.from_end = from_end;
            Task::none()
        }
        Msg::Scene(step) => match step {
            "top" => to_start(),
            "earlier" => {
                let have = cx.store.talk.messages.get(&1).map_or(0, Vec::len);
                cx.store.talk.asked.insert(1, have as i32);
                to_start()
            }
            "unconfirmed" => {
                if let Some(p) = cx.store.talk.pending.first_mut() {
                    p.state = Sending::Unconfirmed;
                }
                Task::none()
            }
            _ => Task::none(),
        },
    }
}

pub fn view<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    responsive(move |size| {
        let one = pane::one_pane(size.width);
        st.one.set(one);
        let s = ewe::theme::tokens();
        // the conversation's width: the pane less the list (and its edge)
        let detail_w = if one {
            size.width
        } else {
            size.width - pane::list_width() - s.shape.border_1
        };
        pane::split(
            one,
            is_open(cx),
            list(st, cx),
            detail(st, cx, one, detail_w),
        )
    })
    .into()
}

/// `.split__list`: the head, the search, the conversations.
fn list<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let usable = cx.store.usable();
    let head = pane::listhead(
        "Messages",
        icon_button("message-square-plus", "New message (Ctrl+N)")
            .on_press_maybe(usable.then(|| m(Msg::Pick)))
            .into(),
    );
    let search = pane::search(st.query.as_str(), search_id(), |q| {
        m(Msg::Query(Private(q)))
    });
    let threads = filtered(cx, &st.query);
    let body: Element<'a, Message> = if threads.is_empty() {
        let q = st.query.trim();
        let t = &cx.store.talk;
        pane::list_body(vec![if !t.threads_ready && usable {
            pane::listnote(true, "Reading messages…")
        } else if !q.is_empty() {
            pane::listnote(false, format!("No conversation matches “{q}”."))
        } else if !usable {
            crate::parts::empty(
                "message-square",
                "Nothing read yet",
                "Messages are read from the phone when it is in reach.",
                None,
                true,
            )
        } else {
            crate::parts::empty(
                "message-square",
                "No messages yet",
                "Messages on the phone show up here. If this stays empty, allow KDE Connect to read SMS on the phone.",
                None,
                true,
            )
        }])
    } else {
        let tk = ewe::theme::tokens();
        let s = &tk.size;
        let open = cx.store.talk.thread;
        let n = threads.len();
        let rows = virtual_list(n, move |i| thread_row(cx, threads[i], open))
            .row_height(s.control_2xl + s.space_s + s.space_xxs)
            .radius(tk.shape.primary)
            .selection(&st.sel)
            .on_select(|p| m(Msg::List(p)))
            .on_activate(|i| m(Msg::Activate(i)))
            .id(list_id());
        container(rows)
            .padding(Padding::from([0.0, s.space_s]))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };
    column![head, search, body]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// One conversation in the list (`.thread`): the face, who, when, the
/// newest words; an unread one in weight and with a dot.
fn thread_row<'a>(cx: &'a Cx, t: &'a Sms, open: Option<i64>) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let unread = t.kind == 1 && !t.read;
    let first = t.addresses.first().map_or("", String::as_str);
    let group = t.addresses.len() > 1;
    let who = face::face(cx, face::of(cx, first), "", group, AvatarSize::Md);
    let name = ellipsis(cx.store.title_of(&t.addresses))
        .size(s.font_md)
        .line_height(Pixels(s.line_md))
        .font(if unread {
            pane::semibold()
        } else {
            pane::medium()
        })
        .class(TextClass::Primary)
        .width(Length::Fill);
    let time = text(when(t.date, cx.store.now, &cx.clock))
        .size(s.font_xs)
        .line_height(Pixels(s.line_xs))
        .wrapping(Wrapping::None)
        .class(TextClass::Muted);
    let words = snippet(&t.body, t.attachments.first().map(|a| a.mime.as_str()));
    let words = format!(
        "{}{}",
        if t.mine() { "You: " } else { "" },
        if words.is_empty() { "…" } else { &words }
    );
    let mut snip = ellipsis(words)
        .size(s.font_s)
        .line_height(Pixels(s.line_s))
        .class(if unread {
            TextClass::Primary
        } else {
            TextClass::Muted
        })
        .width(Length::Fill);
    if unread {
        snip = snip.font(pane::medium());
    }
    let mut bottom = row![snip].spacing(s.space_s).align_y(Alignment::Center);
    if unread {
        bottom = bottom.push(badge_dot(Tone::Accent));
    }
    let line = row![
        who,
        column![
            row![name, time]
                .spacing(s.space_s)
                .align_y(Alignment::Center),
            bottom
        ]
        .spacing(s.space_xxs)
        .width(Length::Fill)
    ]
    .spacing(s.space_s + s.space_xs)
    .align_y(Alignment::Center);
    let selected = open == Some(t.thread);
    let mut cell = container(line)
        .padding(Padding::from([s.space_xs, s.space_s]))
        .height(s.control_2xl + s.space_s)
        .align_y(Alignment::Center)
        .width(Length::Fill);
    if selected {
        cell = cell.class(pane::selected_row());
    }
    // the 2 px between rows (`.split__scroll { gap }`) is the row's own
    column![cell].height(Length::Fill).into()
}

/// `.split__detail`: the open conversation, or "Choose a conversation".
fn detail<'a>(st: &'a State, cx: &'a Cx, one: bool, width: f32) -> Element<'a, Message> {
    if !is_open(cx) {
        let usable = cx.store.usable();
        return pane::center_empty(
            "message-square",
            "Choose a conversation",
            "Or start a new one. Your phone sends it as a text message.",
            Some(
                button("New message")
                    .icon("message-square-plus")
                    .on_press_maybe(usable.then(|| m(Msg::Pick)))
                    .into(),
            ),
        );
    }
    column![head(cx, one), conversation(cx, width), composer(st, cx)]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// `.convhead`: the back button (one pane), the face, who and the number,
/// Call and Copy for a number.
fn head<'a>(cx: &'a Cx, one: bool) -> Element<'a, Message> {
    let to = addresses(cx);
    let group = to.len() > 1;
    let first = to.first().cloned().unwrap_or_default();
    let contact = if group { None } else { face::of(cx, &first) };
    let sub = if group {
        format!("{} people", to.len())
    } else {
        match contact {
            None if is_number(&first) => "Not in your contacts".into(),
            None => String::new(),
            Some(c) => match c
                .phones
                .iter()
                .find(|p| number_key(&p.number) == number_key(&first))
            {
                Some(p) => format!("{} · {}", kind_word(&p.kind), p.number),
                None => first.clone(),
            },
        }
    };
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    if one {
        items.push(pane::back("Back to conversations", m(Msg::Back)));
    }
    items.push(face::face(cx, contact, "", group, AvatarSize::Md));
    items.push(pane::head_text(cx.store.title_of(&to), sub));
    if !group && !first.is_empty() && is_number(&first) {
        if cx.store.can(&["share"]) {
            items.push(
                icon_button("phone", "Call on the phone")
                    .on_press_maybe(
                        cx.store
                            .usable()
                            .then(|| store(talk::Msg::Dial(Private(first.clone())))),
                    )
                    .into(),
            );
        }
        items.push(
            icon_button("copy", "Copy number")
                .on_press(store(talk::Msg::Copy(Private(first), "Number copied")))
                .into(),
        );
    }
    pane::head(one, items)
}

/// `.conv__note`: a muted line in the middle of the conversation.
fn conv_note<'a>(busy: bool, words: String) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut line = row![].spacing(s.space_s).align_y(Alignment::Center);
    if busy {
        line = line.push(spinner().size(IconSize::Sm));
    }
    line = line.push(
        text(words)
            .size(s.font_s)
            .line_height(Pixels(s.line_s))
            .align_x(ewe::iced::alignment::Horizontal::Center)
            .class(TextClass::Muted),
    );
    container(line)
        .padding(s.space_s)
        .center_x(Length::Fill)
        .into()
}

/// A run of messages from one side within five minutes reads as one turn.
fn same_turn(a: Option<&Sms>, b: Option<&Sms>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            a.mine() == b.mine()
                && (b.date - a.date).abs() < 300_000
                && (a.mine() || a.addresses.first() == b.addresses.first())
        }
        _ => false,
    }
}

/// What a message of ours the phone reports says about itself.
fn state_word(m: &Sms) -> &'static str {
    match m.kind {
        5 => "Not sent",
        4 | 6 => "Sending…",
        _ => "",
    }
}

/// The open conversation: the days, the bubbles, what is still sending.
fn conversation<'a>(cx: &'a Cx, width: f32) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let t = &cx.store.talk;
    let usable = cx.store.usable();
    let to = addresses(cx);
    let group = to.len() > 1;
    let pending = t.pending_shown();
    // `.bubble { max-width: min(76%, panel-lg) }` of the conversation's width
    let max_w = ((width - 2.0 * s.space_md) * 0.76).min(s.panel_lg).max(0.0);
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    match t.thread {
        Some(th) if t.is_loading(th) => {
            items.push(conv_note(true, "Getting messages from the phone…".into()))
        }
        Some(th) if t.has_earlier(th) => items.push(
            container(
                button("Show earlier messages")
                    .ghost()
                    .size(ControlSize::Sm)
                    .on_press_maybe(usable.then(|| store(talk::Msg::Earlier(th)))),
            )
            .center_x(Length::Fill)
            .into(),
        ),
        Some(_) => {}
        None if pending.is_empty() => items.push(conv_note(
            false,
            format!(
                "This is the start of your conversation with {}.",
                cx.store.title_of(&to)
            ),
        )),
        None => {}
    }
    let msgs: &'a [Sms] = t
        .thread
        .and_then(|th| t.messages.get(&th))
        .map_or(&[], Vec::as_slice);
    // the thread as days, oldest first
    let mut day: Option<String> = None;
    let mut start = 0;
    let mut days: Vec<&'a [Sms]> = Vec::new();
    for (i, msg) in msgs.iter().enumerate() {
        let k = day_key(msg.date, &cx.clock);
        if day.as_deref() != Some(k.as_str()) {
            if i > start {
                days.push(&msgs[start..i]);
            }
            start = i;
            day = Some(k);
        }
    }
    if start < msgs.len() {
        days.push(&msgs[start..]);
    }
    for d in days {
        items.push(day_head(day_label(d[0].date, cx.store.now, &cx.clock)));
        for (i, msg) in d.iter().enumerate() {
            if msg.body.is_empty() && msg.attachments.is_empty() {
                continue;
            }
            let first = !same_turn(i.checked_sub(1).map(|j| &d[j]), Some(msg));
            let last = !same_turn(Some(msg), d.get(i + 1));
            items.push(message(cx, msg, group, first, last, max_w, usable));
        }
    }
    for p in pending {
        items.push(pending_message(p, max_w));
    }
    let content = container(Column::with_children(items).spacing(s.space_xxs))
        .padding(s.space_md)
        .width(Length::Fill);
    // short threads sit at the bottom, by the box you type in; the scroll is
    // anchored to the end: it opens there, stays there as messages arrive,
    // and earlier ones coming in above keep the reader's place
    let scroll = scrollable(content)
        .id(conv_id())
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(s.space_xs)
                .scroller_width(s.space_xs)
                .margin(s.space_xxs),
        ))
        // after the direction: the anchor lives in it
        .anchor_bottom()
        .on_scroll(|v| {
            m(Msg::Scrolled(
                v.absolute_offset().y,
                v.content_bounds().height,
            ))
        })
        .width(Length::Fill)
        .height(Length::Shrink);
    container(scroll)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::End)
        .into()
}

/// `.conv__day`: the day over its messages.
fn day_head<'a>(label: String) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(
        text(label)
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .font(pane::medium())
            .class(TextClass::Muted),
    )
    .padding(Padding {
        top: s.space_md,
        bottom: s.space_s,
        left: 0.0,
        right: 0.0,
    })
    .center_x(Length::Fill)
    .into()
}

/// How a bubble looks (`.bubble`, `--out`, `--pending`, `--failed`, the
/// tight corners inside a turn).
#[derive(Clone, Copy)]
struct Look {
    out: bool,
    first: bool,
    last: bool,
    failed: bool,
    pending: bool,
}

fn bubble_class(look: Look) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        let sh = &tk.shape;
        let r = sh.rounded + tk.size.space_xs;
        let tight = sh.slight;
        let mut radius = border::Radius::new(r);
        if look.out {
            if !look.first {
                radius.top_right = tight;
            }
            if !look.last {
                radius.bottom_right = tight;
            }
        } else {
            if !look.first {
                radius.top_left = tight;
            }
            if !look.last {
                radius.bottom_left = tight;
            }
        }
        let (fill, edge) = if look.failed {
            (c.danger_subtle, c.danger)
        } else if look.out {
            (c.accent_subtle, ewe::theme::Rgba::TRANSPARENT)
        } else {
            (c.surface_overlay, c.border_subtle)
        };
        // `.bubble--pending { opacity: glass }`: its fill and its words
        let alpha = if look.pending && !look.failed {
            tk.opacity.glass
        } else {
            1.0
        };
        let fade = |x: ewe::theme::Rgba| x.with_alpha(x.a * alpha);
        container::Style {
            background: Some(bg(fade(fill))),
            text_color: Some(color(fade(c.text_primary))),
            border: Border {
                color: color(fade(edge)),
                width: sh.border_1,
                radius,
            },
            ..Default::default()
        }
    })
}

/// `.bubble { padding: s (s + xs) }` inside its 1px edge (CSS borders take
/// room, iced's do not).
fn bubble_padding() -> Padding {
    let t = ewe::theme::tokens();
    let s = &t.size;
    Padding::from([
        s.space_s + t.shape.border_1,
        s.space_s + s.space_xs + t.shape.border_1,
    ])
}

/// A message's words, its web links underlined and clickable — glued where
/// a link meets a word (its full stop: `parts::rich::glue`).
fn words<'a>(body: &str) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let spans: Vec<Span<'a, String, Font>> = linkify(body)
        .into_iter()
        .map(|Piece { text, url }| {
            if url.is_empty() {
                span(text)
            } else {
                span(text).link(url).underline(true)
            }
        })
        .collect();
    rich_text(crate::parts::rich::glue(spans))
        .size(s.font_md)
        .line_height(Pixels(s.line_lg))
        .wrapping(Wrapping::WordOrGlyph)
        .on_link_click(|url: String| store(talk::Msg::Link(Private(url))))
        .into()
}

/// One picture of a message (`.bubble__media`): at most the bubble's width
/// and 5 × `control-2xl` tall; a click fetches the full file.
fn picture<'a>(pic: &Pic, a: &Attachment, usable: bool) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let img: Element<'a, Message> = match pic {
        Pic::Raster(h) => ewe::iced::widget::image(h.clone())
            .content_fit(ewe::iced::ContentFit::Contain)
            .into(),
        Pic::Vector(h) => svg(h.clone())
            .width(Length::Shrink)
            .height(Length::Shrink)
            .into(),
    };
    let img = container(img).max_height(5.0 * s.control_2xl);
    iced_button(img)
        .padding(0)
        .class(ewe::theme::Button::custom(|_t: &Theme, _s| {
            ewe::iced::widget::button::Style::default()
        }))
        .on_press_maybe(usable.then(|| store(talk::Msg::Attachment(a.clone()))))
        .into()
}

/// `.bubble__file`: an attachment without a picture.
fn file<'a>(a: &Attachment, usable: bool) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    pane::word_button(
        row![
            icon("paperclip"),
            text("Attachment")
                .size(s.font_md)
                .line_height(Pixels(s.line_lg))
                .font(pane::medium())
        ]
        .spacing(s.space_xs)
        .align_y(Alignment::Center),
        usable.then(|| store(talk::Msg::Attachment(a.clone()))),
    )
}

/// `.msg__meta`: the time (and the state) under a turn.
fn meta<'a>(words: String, danger: bool) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(
        text(words)
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .class(if danger {
                TextClass::Tone(Tone::Danger)
            } else {
                TextClass::Muted
            }),
    )
    .padding(Padding::from([0.0, s.space_xs]))
    .into()
}

/// One message (`.msg`): who (a group's turn), the bubble, the time.
fn message<'a>(
    cx: &'a Cx,
    msg: &'a Sms,
    group: bool,
    first: bool,
    last: bool,
    max_w: f32,
    usable: bool,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let out = msg.mine();
    let word = state_word(msg);
    let mut col = Column::new().spacing(s.space_xxs).width(Length::Fill);
    col = col.align_x(if out {
        Alignment::End
    } else {
        Alignment::Start
    });
    if group && !out && first {
        let who = msg
            .addresses
            .first()
            .map_or(String::new(), |a| cx.store.name_of(a));
        col = col.push(
            container(
                text(who)
                    .size(s.font_xs)
                    .line_height(Pixels(s.line_xs))
                    .class(TextClass::Muted),
            )
            .padding(Padding::from([0.0, s.space_s])),
        );
    }
    let mut inner = Column::new().spacing(s.space_xs);
    for (n, a) in msg.attachments.iter().enumerate() {
        if a.thumb.is_empty() {
            inner = inner.push(file(a, usable));
            continue;
        }
        match cx.store.talk.thumbs.get(&thumb_key(msg, n)) {
            Some(Some(pic)) => inner = inner.push(picture(pic, a, usable)),
            // no picture after all
            Some(None) => inner = inner.push(file(a, usable)),
            // still being decoded
            None => {}
        }
    }
    if !msg.body.is_empty() {
        inner = inner.push(words(&msg.body));
    }
    col = col.push(
        container(inner)
            .padding(bubble_padding())
            .max_width(max_w)
            .class(bubble_class(Look {
                out,
                first,
                last,
                failed: msg.kind == 5,
                pending: false,
            })),
    );
    if last || !word.is_empty() {
        let at = clock(msg.date, &cx.clock);
        let words = if word.is_empty() {
            at
        } else {
            format!("{at} · {word}")
        };
        col = col.push(meta(words, msg.kind == 5));
    }
    container(col)
        .padding(Padding {
            top: if first { s.space_s } else { 0.0 },
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .into()
}

/// A message sent from here the phone has not reported yet: "Sending…",
/// "not confirmed yet" + Hide, "Not sent" + Try again, Discard.
fn pending_message<'a>(p: &'a Pending, max_w: f32) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let failed = p.state == Sending::Failed;
    let body = container(words(&p.body))
        .padding(bubble_padding())
        .max_width(max_w)
        .class(bubble_class(Look {
            out: true,
            first: true,
            last: true,
            failed,
            pending: true,
        }));
    let act = |label: &'static str, msg: talk::Msg| {
        pane::word_button(
            text(label)
                .size(s.font_xs)
                .line_height(Pixels(s.line_xs))
                .font(pane::medium()),
            Some(store(msg)),
        )
    };
    let line: Element<'a, Message> = match p.state {
        Sending::Sending => meta("Sending…".into(), false),
        Sending::Unconfirmed => row![
            meta("Handed to the phone · not confirmed yet".into(), false),
            act("Hide", talk::Msg::Drop(p.id))
        ]
        .spacing(s.space_s - s.space_xs)
        .align_y(Alignment::Center)
        .into(),
        Sending::Failed => {
            let why = if p.error.is_empty() {
                "Not sent".to_string()
            } else {
                format!("Not sent: {}", p.error)
            };
            row![
                meta(why, true),
                act("Try again", talk::Msg::Retry(p.id)),
                act("Discard", talk::Msg::Drop(p.id))
            ]
            .spacing(s.space_s)
            .align_y(Alignment::Center)
            .into()
        }
    };
    let right = container(line).padding(Padding {
        right: if p.state == Sending::Sending {
            0.0
        } else {
            s.space_xs
        },
        ..Padding::ZERO
    });
    container(
        column![body, right]
            .spacing(s.space_xxs)
            .align_x(Alignment::End)
            .width(Length::Fill),
    )
    .padding(Padding {
        top: s.space_s,
        ..Padding::ZERO
    })
    .width(Length::Fill)
    .into()
}

/// Enter sends, Shift+Enter is a new line; Tab leaves the box.
fn keys(press: KeyPress) -> Option<Binding<Message>> {
    use ewe::iced::keyboard::{Key, key::Named};
    match &press.key {
        Key::Named(Named::Tab) => None,
        Key::Named(Named::Enter)
            if !press.modifiers.shift() && !press.modifiers.control() && !press.modifiers.alt() =>
        {
            Some(Binding::Custom(m(Msg::Send)))
        }
        _ => Binding::from_key_press(press),
    }
}

/// The composer (Composer.svelte): the box that grows with the text (six
/// lines, then it scrolls), the send button, and — once a text no longer
/// fits one SMS — how many it becomes (a long Georgian message is several,
/// and the carrier bills each).
fn composer<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let usable = cx.store.usable();
    let placeholder = if usable {
        format!("Message {}", cx.store.title_of(&addresses(cx)))
    } else {
        "The phone isn’t in reach".to_string()
    };
    let text_now = st.composer.text();
    let empty = text_now.trim().is_empty();
    let mut editor = ewe::iced::widget::text_editor(&st.composer)
        .placeholder(placeholder)
        .size(s.font_md)
        .line_height(Pixels(s.line_lg))
        .padding(0)
        .height(Length::Shrink)
        .min_height(s.line_lg)
        .max_height(6.0 * s.line_lg)
        .wrapping(Wrapping::WordOrGlyph)
        .class(TextField::Bare)
        .id(composer_id())
        .key_binding(keys);
    if usable {
        editor = editor.on_action(|a| m(Msg::Edit(Private(a))));
    }
    // CSS borders take room (border-box), iced's do not
    let pad = Padding::from([
        (s.control_lg - s.line_lg) / 2.0,
        s.space_s + s.space_xs + tk.shape.border_1,
    ]);
    let field = pill::pill(editor, pad, s.control_lg).disabled(!usable);
    let send = icon_button("send", "Send")
        .variant(ewe::theme::IconVariant::Primary)
        .size(ControlSize::Lg)
        .round(true)
        .on_press_maybe((!empty && !busy(st, cx) && usable).then(|| m(Msg::Send)));
    let mut col =
        column![row![field, send].spacing(s.space_s).align_y(Alignment::End)].spacing(s.space_s);
    let parts = sms_parts(text_now.strip_suffix('\n').unwrap_or(&text_now)).parts;
    if parts > 1 {
        col = col.push(
            container(
                text(format!("Sends as {parts} messages"))
                    .size(s.font_xs)
                    .line_height(Pixels(s.line_xs))
                    .class(TextClass::Muted),
            )
            .padding(Padding::from([0.0, s.space_s + s.space_xs])),
        );
    }
    container(col)
        .padding(Padding {
            top: s.space_s,
            right: s.space_md,
            bottom: s.space_md,
            left: s.space_md,
        })
        .width(Length::Fill)
        .into()
}

pub fn layers<'a>(st: &'a State, cx: &'a Cx) -> Layers<'a> {
    Layers {
        sheet: None,
        dialog: st.picking.as_ref().map(|p| picker::view(p, cx)),
    }
}

/// Ctrl+N (a new message) and Ctrl+F (the search) while the page shows.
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
        Key::Character(c) if c.eq_ignore_ascii_case("n") => Some(m(Msg::Pick)),
        Key::Character(c) if c.eq_ignore_ascii_case("f") => Some(m(Msg::Find)),
        _ => None,
    }
}

pub fn subscription(_st: &State, _cx: &Cx) -> Subscription<Message> {
    ewe::iced::event::listen_with(page_keys)
}

/// The long text of `messages-composer-long` (two SMS).
const LONG_SMS: &str = "I'm at the gate now but the code doesn't open it. Is it 4812 or 4821? I'll wait by the blue car for a few minutes, then walk round to the back and try that door.";
/// The number the New message scenes type.
const NEW_NUMBER: &str = "+1 202 555 0199";

fn typed(words: &str) -> Message {
    m(Msg::Edit(Private(Action::Edit(Edit::Paste(Arc::new(
        words.to_string(),
    ))))))
}

/// `--shot=<scene>`: what mock-shots.sh's `thread=` opened, then what it
/// clicked and typed.
pub fn scene(_st: &mut State, _cx: &mut Cx, scene: &str) -> Task<Message> {
    let thread = match scene {
        "messages-thread"
        | "messages-thread-top"
        | "messages-earlier"
        | "messages-composer-long" => Some(1),
        "messages-group" => Some(4),
        "messages-unknown" => Some(5),
        "messages-sender" => Some(3),
        "messages-loading" | "messages-sending" | "messages-unconfirmed" | "messages-failed" => {
            Some(2)
        }
        _ => None,
    };
    let mut steps: Vec<Message> = thread.map(Message::OpenThread).into_iter().collect();
    let later = |step: &'static str| {
        // once the conversation is in and laid out
        crate::cx::after(Duration::from_millis(300), m(Msg::Scene(step))) // ewe-lint: allow — a scene's pause
    };
    let mut then = Task::none();
    match scene {
        "messages-thread-top" => then = later("top"),
        "messages-earlier" => then = later("earlier"),
        "messages-composer-long" => steps.push(typed(LONG_SMS)),
        "messages-sending" => steps.extend([typed("Thanks, paid."), m(Msg::Send)]),
        "messages-unconfirmed" => steps.extend([
            typed("Thanks, paid."),
            m(Msg::Send),
            m(Msg::Scene("unconfirmed")),
        ]),
        "messages-failed" => steps.extend([
            typed("Sorry, the payment failed. Trying again tomorrow."),
            m(Msg::Send),
        ]),
        "messages-new" => steps.push(m(Msg::Pick)),
        "messages-new-search" => steps.extend([m(Msg::Pick), pick_query("el")]),
        "messages-new-number" => steps.extend([m(Msg::Pick), pick_query(NEW_NUMBER)]),
        "messages-new-none" => steps.extend([m(Msg::Pick), pick_query("zzq")]),
        "messages-compose" => {
            steps.extend([m(Msg::Pick), pick_query(NEW_NUMBER), m(Msg::PickEnter)])
        }
        "messages-search" => steps.push(m(Msg::Query(Private("giorgi".into())))),
        "messages-search-none" => steps.push(m(Msg::Query(Private("zzq".into())))),
        _ => {}
    }
    let mut t = Task::none();
    for s in steps {
        t = t.chain(Task::done(s));
    }
    t.chain(then)
}

fn pick_query(q: &str) -> Message {
    m(Msg::PickQuery(Private(q.to_string())))
}

/// devmock.js' answers this page owns: a thread's messages come as events
/// after `conversation_load` (then `threadLoaded`); a sent message is
/// reported (thread 1 answers); a text with "fail" in it is refused.
pub fn demo(d: &Demo, cmd: &str, args: &Value) -> Option<Result<Value, String>> {
    match cmd {
        "conversation_load" => {
            if d.extra.get("talk.load").is_some_and(|v| v == "quiet") {
                return Some(Ok(Value::Null));
            }
            let thread = args["thread"].as_i64().unwrap_or(-1);
            let start = args["start"].as_u64().unwrap_or(0) as usize;
            let end = args["end"].as_u64().unwrap_or(0) as usize;
            let list: Vec<Value> = match d.history.lock() {
                Ok(h) => h
                    .get(&thread)
                    .map(|l| {
                        l.iter()
                            .rev()
                            .skip(start)
                            .take(end.saturating_sub(start))
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let count = list.len();
            for msg in list {
                d.emit(json!({ "kind": "message", "device": "mock_pixel", "msg": msg }));
            }
            d.emit(json!({ "kind": "threadLoaded", "device": "mock_pixel", "thread": thread, "count": count }));
            Some(Ok(Value::Null))
        }
        "send_message" => {
            if d.extra.get("talk.send").is_some_and(|v| v == "quiet") {
                return Some(Ok(Value::Null));
            }
            let text = args["text"].as_str().unwrap_or("");
            if text.to_lowercase().contains("fail") {
                return Some(Err("The phone didn’t answer.".into()));
            }
            let Ok(mut h) = d.history.lock() else {
                return Some(Err("mock: history".into()));
            };
            let thread = match args["thread"].as_i64() {
                Some(t) => t,
                None => {
                    let t = h.keys().copied().max().unwrap_or(0) + 1;
                    h.insert(t, Vec::new());
                    t
                }
            };
            let to: Vec<Value> = match args["addresses"].as_array() {
                Some(a) if !a.is_empty() => a.clone(),
                _ => h
                    .get(&thread)
                    .and_then(|l| l.first())
                    .and_then(|m| m["addresses"].as_array().cloned())
                    .unwrap_or_default(),
            };
            let uid = 5000 + h.values().map(Vec::len).sum::<usize>() as i64;
            let now = crate::format::DEMO_NOW_MS;
            let sent = json!({ "event": 1, "body": text, "addresses": to, "date": now, "type": 2,
                "read": true, "thread": thread, "uid": uid, "sub": 1, "attachments": [] });
            h.entry(thread).or_default().push(sent.clone());
            let reply = (thread == 1).then(|| {
                json!({ "event": 1, "body": "Got it. See you soon", "addresses": ["+12025550101"],
                    "date": now + 1, "type": 1, "read": false, "thread": 1, "uid": uid + 1, "sub": 1, "attachments": [] })
            });
            if let Some(r) = &reply {
                h.entry(1).or_default().push(r.clone());
            }
            drop(h);
            d.emit(json!({ "kind": "message", "device": "mock_pixel", "msg": sent }));
            if let Some(r) = reply {
                d.emit(json!({ "kind": "message", "device": "mock_pixel", "msg": r }));
            }
            Some(Ok(Value::Null))
        }
        _ => None,
    }
}

/// A scene's changes to the demo's answers (`pre` in mock-shots.sh).
pub fn demo_scene(d: &mut Demo, scene: &str) {
    match scene {
        // `__shot.mock('conversation_load', () => null)`: the phone never sends them
        "messages-loading" => {
            d.extra.insert("talk.load".into(), json!("quiet"));
        }
        // `__shot.mock('send_message', () => null)`: never reported
        "messages-sending" | "messages-unconfirmed" => {
            d.extra.insert("talk.send".into(), json!("quiet"));
        }
        "messages-reading" => d.hang("conversations"),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sms(kind: i64, date: i64, who: &str) -> Sms {
        Sms {
            kind,
            date,
            addresses: vec![who.into()],
            ..Sms::default()
        }
    }

    #[test]
    fn a_run_from_one_side_within_five_minutes_is_one_turn() {
        let a = sms(1, 0, "+1");
        let b = sms(1, 299_000, "+1");
        let c = sms(1, 299_000, "+2");
        let d = sms(2, 100_000, "+1");
        let e = sms(1, 400_000, "+1");
        assert!(same_turn(Some(&a), Some(&b)));
        assert!(!same_turn(Some(&a), Some(&c)), "another sender in a group");
        assert!(!same_turn(Some(&a), Some(&d)), "the other side");
        assert!(!same_turn(Some(&a), Some(&e)), "too long after");
        assert!(!same_turn(None, Some(&a)));
        // ours: whoever it went to
        assert!(same_turn(Some(&sms(2, 0, "+1")), Some(&sms(2, 1, "+2"))));
        assert_eq!(state_word(&sms(5, 0, "")), "Not sent");
        assert_eq!(state_word(&sms(4, 0, "")), "Sending…");
        assert_eq!(state_word(&sms(2, 0, "")), "");
    }

    #[test]
    fn enter_sends_and_shift_enter_breaks_the_line() {
        use ewe::iced::keyboard::{Key, Modifiers, key::Named};
        let press = |mods: Modifiers| KeyPress {
            key: Key::Named(Named::Enter),
            modified_key: Key::Named(Named::Enter),
            physical_key: ewe::iced::keyboard::key::Physical::Code(
                ewe::iced::keyboard::key::Code::Enter,
            ),
            modifiers: mods,
            text: None,
            status: ewe::iced::widget::text_editor::Status::Focused { is_hovered: false },
        };
        assert!(matches!(
            keys(press(Modifiers::empty())),
            Some(Binding::Custom(_))
        ));
        assert!(matches!(
            keys(press(Modifiers::SHIFT)),
            Some(Binding::Enter)
        ));
    }
}
