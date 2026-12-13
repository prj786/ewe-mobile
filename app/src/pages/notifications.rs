//! Notifications (`src/lib/screens/Notifications.svelte`): what the phone is
//! showing right now, by app. Dismiss one here and it leaves the phone too;
//! answer the ones that take a reply (a chat message) without picking the
//! phone up. The quiet ones Android marks silent wait behind a switch at
//! the bottom.

use ewe::iced::Pixels;
use ewe::iced::widget::{Column, container, row, text};
use ewe::prelude::*;
use ewe::theme::Text as TextClass;
use ewe::widget::{button, icon_button, spinner, text_field};
use serde_json::Value;

use crate::app::Message;
use crate::cx::Cx;
use crate::demo::Demo;
use crate::pages::{Layers, PageMsg};
use crate::parts::{self, group, row_of, styled};
use crate::pic::Pic;
use crate::store::notes::{self, Note};
use crate::store::{Private, StoreMsg};
use crate::style;

#[derive(Default)]
pub struct State {
    /// the notification being answered
    pub replying: String,
    pub reply: String,
    pub sending: bool,
    pub show_silent: bool,
}

/// Privacy: the reply being typed never reaches a `{:?}`.
impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("replying", &self.replying)
            .field("sending", &self.sending)
            .field("show_silent", &self.show_silent)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    StartReply(String),
    /// The reply being typed.
    Reply(Private<String>),
    CancelReply,
    Send(String),
    Sent {
        id: String,
        shown: u64,
        /// who it went to (the toast's words)
        to: Private<String>,
        r: Result<(), String>,
    },
    Silent,
}

fn m(msg: Msg) -> Message {
    Message::Page(PageMsg::Notifications(msg))
}

fn reply_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("reply")
}

pub fn open(_st: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn follow(_st: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::StartReply(id) => {
            st.replying = if st.replying == id { String::new() } else { id };
            st.reply.clear();
            if st.replying.is_empty() {
                Task::none()
            } else {
                ewe::focus::to(reply_id())
            }
        }
        Msg::Reply(Private(t)) => {
            st.reply = t;
            Task::none()
        }
        Msg::CancelReply => {
            st.replying.clear();
            Task::none()
        }
        Msg::Send(id) => {
            let text = st.reply.trim().to_string();
            if text.is_empty() || st.sending {
                return Task::none();
            }
            let Some(n) = cx.store.notes.list.iter().find(|n| n.id == id) else {
                return Task::none();
            };
            st.sending = true;
            let to = if n.title.is_empty() {
                n.app.clone()
            } else {
                n.title.clone()
            };
            let reply_to = n.reply_id.clone();
            let api = cx.api.clone();
            let device = cx.device_id();
            let shown = cx.shown;
            Task::perform(
                async move { api.notification_reply(&device, &reply_to, &text).await },
                move |r| {
                    m(Msg::Sent {
                        id: id.clone(),
                        shown,
                        to: Private(to.clone()),
                        r,
                    })
                },
            )
        }
        Msg::Sent {
            id,
            shown,
            to: Private(to),
            r,
        } => {
            let ok = notes::replied(cx, &to, &r);
            // the page shown again since: it starts over, nothing to clear
            if shown == cx.shown {
                st.sending = false;
                if ok && st.replying == id {
                    st.replying.clear();
                    st.reply.clear();
                }
            }
            Task::none()
        }
        Msg::Silent => {
            st.show_silent = !st.show_silent;
            Task::none()
        }
    }
}

/// One app's notifications, and the icon they are drawn with: the app's own
/// launcher icon (C2, by the package), else the picture the phone sent with
/// one of them — never a letter.
struct AppGroup<'a> {
    app: String,
    icon: Option<&'a Pic>,
    items: Vec<&'a Note>,
}

fn icon_for<'a>(cx: &'a Cx, n: &'a Note) -> Option<&'a Pic> {
    cx.store.app_icon(&n.package).or(n.pic.as_ref())
}

fn by_app<'a>(cx: &'a Cx, list: &[&'a Note]) -> Vec<AppGroup<'a>> {
    let mut groups: Vec<AppGroup<'a>> = Vec::new();
    for n in list {
        let name = if n.app.is_empty() {
            "Phone".to_string()
        } else {
            n.app.clone()
        };
        let i = match groups.iter().position(|g| g.app == name) {
            Some(i) => i,
            None => {
                groups.push(AppGroup {
                    app: name,
                    icon: icon_for(cx, n),
                    items: Vec::new(),
                });
                groups.len() - 1
            }
        };
        let g = &mut groups[i];
        if g.icon.is_none() {
            g.icon = icon_for(cx, n);
        }
        g.items.push(n);
    }
    groups
}

pub fn view<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let usable = cx.store.usable();
    let phone = cx.store.phone_name("the phone").to_string();
    let loud: Vec<&Note> = cx.store.notes.list.iter().filter(|n| !n.silent).collect();
    let silent: Vec<&Note> = cx.store.notes.list.iter().filter(|n| n.silent).collect();
    let clearable = notes::dismissable(&loud);

    let action = (clearable.len() > 1).then(|| {
        let n = clearable.len();
        button(format!("Dismiss {n} on the phone"))
            .on_press_maybe(usable.then(|| {
                Message::Store(StoreMsg::Notes(notes::Msg::DismissAll(clearable.clone())))
            }))
            .into()
    });
    let mut blocks: Vec<Element<'a, Message>> = vec![parts::header(
        "Notifications",
        format!("What {phone} is showing right now."),
        action,
    )];
    let empty_page = |glyph, title: &str, desc: String| -> Element<'a, Message> {
        container(parts::empty(glyph, title.to_string(), desc, None, false))
            .padding(Padding {
                top: s.space_lg,
                ..Padding::ZERO
            })
            .width(Length::Fill)
            .into()
    };
    let mut first = true;
    if !cx.store.notes.ready && usable {
        blocks.push(
            container(
                row![
                    spinner().size(IconSize::Sm),
                    text("Reading notifications…")
                        .size(s.font_md)
                        .line_height(Pixels(s.line_md))
                        .class(TextClass::Muted)
                ]
                .spacing(s.space_s)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([s.space_md, s.space_s]))
            .into(),
        );
    } else if !cx.store.can(&["notifications"]) && usable {
        blocks.push(empty_page(
            "bell",
            "Notifications are turned off",
            format!("Turn them on under Devices, in what {phone} may do."),
        ));
    } else if loud.is_empty() && !usable {
        blocks.push(empty_page(
            "bell",
            "Nothing read yet",
            "Notifications are read from the phone when it is in reach.".into(),
        ));
    } else if loud.is_empty() {
        blocks.push(empty_page(
            "bell",
            "Nothing waiting",
            "New notifications from the phone show up here as they arrive.".into(),
        ));
    } else {
        for g in by_app(cx, &loud) {
            blocks.push(app_group(
                st,
                g,
                usable,
                std::mem::replace(&mut first, false),
            ));
        }
    }

    if !silent.is_empty() {
        let n = silent.len();
        let words = format!(
            "{n} silent {}",
            if n == 1 {
                "notification"
            } else {
                "notifications"
            }
        );
        blocks.push(
            group("")
                .first(std::mem::replace(&mut first, false))
                .block(
                    button(words)
                        .ghost()
                        .size(ControlSize::Sm)
                        .icon(if st.show_silent {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        })
                        .on_press(m(Msg::Silent)),
                )
                .view(),
        );
        if st.show_silent {
            for g in by_app(cx, &silent) {
                blocks.push(app_group(st, g, usable, false));
            }
        }
    }
    parts::page(false, blocks)
}

/// `.apphead`: the app's icon (24px, `slight` corners) and its name.
fn app_head<'a>(pic: Option<&'a Pic>) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    parts::picture(
        pic,
        s.control_sm,
        t.shape.slight,
        container(icon("bell").size(IconSize::Sm).class(TextClass::Muted))
            .center(s.control_sm)
            .class(style::apphead_none())
            .into(),
    )
}

fn app_group<'a>(
    st: &'a State,
    g: AppGroup<'a>,
    usable: bool,
    first: bool,
) -> Element<'a, Message> {
    let rows = g.items.iter().map(|n| note_row(st, n, usable)).collect();
    group(g.app)
        .first(first)
        .lead(app_head(g.icon))
        .rows(rows)
        .view()
}

/// `.note-row`: the title, the text (its first four lines), reply and
/// dismiss; the reply box under it while answering.
fn note_row<'a>(st: &'a State, n: &'a Note, usable: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let who = if n.title.is_empty() { &n.app } else { &n.title };
    let body = |words: String| -> Element<'a, Message> {
        // `-webkit-line-clamp: 4`: the phone has the rest
        container(
            text(words)
                .size(s.font_md)
                .line_height(Pixels(s.line_md))
                .class(TextClass::Secondary)
                .width(Length::Fill),
        )
        .max_height(4.0 * s.line_md)
        .clip(true)
        .width(Length::Fill)
        .into()
    };
    let mut r = row_of("")
        .top(true)
        .title_el((!n.title.is_empty()).then(|| {
            styled(Type::BodyStrong, n.title.clone())
                .class(TextClass::Primary)
                .width(Length::Fill)
                .into()
        }));
    if !n.text.is_empty() {
        r = r.desc_el(body(n.text.clone()));
    }
    if n.title.is_empty() && n.text.is_empty() {
        let words = if n.ticker.is_empty() {
            "No details".to_string()
        } else {
            n.ticker.clone()
        };
        r = r.desc_el(body(words));
    }
    if !n.reply_id.is_empty() {
        r = r.trail(
            icon_button("reply", "Reply")
                .size(ControlSize::Sm)
                .selected(st.replying == n.id)
                .on_press_maybe(usable.then(|| m(Msg::StartReply(n.id.clone())))),
        );
    }
    if n.dismissable {
        r =
            r.trail(
                icon_button("x", "Dismiss on the phone")
                    .size(ControlSize::Sm)
                    .on_press_maybe(usable.then(|| {
                        Message::Store(StoreMsg::Notes(notes::Msg::Dismiss(n.id.clone())))
                    })),
            );
    }
    let mut col = Column::new().width(Length::Fill).push(r.view());
    if st.replying == n.id {
        let id = n.id.clone();
        let can = !st.reply.trim().is_empty() && !st.sending;
        let field = text_field(format!("Reply to {who}"), st.reply.clone())
            .id(reply_id())
            .on_input(|v| m(Msg::Reply(Private(v))))
            .on_submit(m(Msg::Send(id.clone())))
            .on_escape(m(Msg::CancelReply))
            .width(Length::Fill);
        col = col.push(
            container(
                row![
                    field,
                    button("Send")
                        .primary()
                        .on_press_maybe(can.then(|| m(Msg::Send(id.clone()))))
                ]
                .spacing(s.space_s)
                .align_y(Alignment::Center),
            )
            .padding(Padding {
                top: 0.0,
                right: s.space_s,
                bottom: s.space_s,
                left: s.space_s,
            }),
        );
    }
    col.into()
}

pub fn layers<'a>(_st: &'a State, _cx: &'a Cx) -> Layers<'a> {
    Layers::default()
}

pub fn subscription(_st: &State, _cx: &Cx) -> Subscription<Message> {
    Subscription::none()
}

pub fn scene(st: &mut State, cx: &mut Cx, scene: &str) -> Task<Message> {
    match scene {
        "notifications-silent" => update(st, cx, Msg::Silent),
        "notifications-reply" => {
            let id = cx
                .store
                .notes
                .list
                .iter()
                .find(|n| !n.reply_id.is_empty() && !n.silent)
                .map(|n| n.id.clone());
            match id {
                Some(id) => update(st, cx, Msg::StartReply(id)),
                None => Task::none(),
            }
        }
        _ => Task::none(),
    }
}

pub fn demo(_d: &Demo, _cmd: &str, _args: &Value) -> Option<Result<Value, String>> {
    None
}

pub fn demo_scene(_d: &mut Demo, _scene: &str) {}
