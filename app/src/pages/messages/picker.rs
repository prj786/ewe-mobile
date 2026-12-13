//! New message (NewMessage.svelte): who is it to? Type a name or a number;
//! the phone's contacts answer as you type (one row per number — someone
//! with two phones is two choices), and a number nobody owns can be used as
//! it is ("Send to this number", first). Up/Down move, Enter picks, Esc
//! closes; choosing opens the thread with that person when there is one.

use ewe::iced::Pixels;
use ewe::iced::widget::{
    Column, button as iced_button, column, container, mouse_area, row, scrollable, space, text,
};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Text as TextClass, bg, color, rounded};
use ewe::widget::{AvatarSize, ControlSize, Dialog, dialog, ellipsis, text_field};

use super::bleed::bleed;
use super::{Msg, face, m, pane};
use crate::app::Message;
use crate::cx::Cx;
use crate::format::digits;
use crate::store::talk::text::{is_number, kind_word};
use crate::store::talk::{Contact, Number, Private};

/// At most this many people answer a query.
pub const MAX: usize = 40;

/// The picker while it is open.
#[derive(Default, Clone)]
pub struct Picker {
    pub query: String,
    /// the row Enter picks
    pub at: usize,
    /// the list's scroll offset (to keep the row Enter picks in view)
    pub offset: f32,
}

/// Privacy: what was typed never reaches a `{:?}`.
impl std::fmt::Debug for Picker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picker")
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

pub fn field_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("picker-field")
}

pub fn list_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("picker-list")
}

/// The contacts' numbers that answer `query`: by name, or by two or more of
/// its digits.
pub fn matches<'a>(contacts: &'a [Contact], query: &str) -> Vec<(&'a Contact, &'a Number)> {
    let q = query.trim().to_lowercase();
    let qd = digits(&q);
    let mut rows = Vec::new();
    for c in contacts {
        let by_name = q.is_empty() || c.name.to_lowercase().contains(&q);
        for p in &c.phones {
            if by_name || (qd.len() >= 2 && digits(&p.number).contains(&qd)) {
                rows.push((c, p));
            }
        }
        if rows.len() >= MAX {
            break;
        }
    }
    rows.truncate(MAX);
    rows
}

/// A typed number that is nobody's yet.
pub fn typed(query: &str, matches: &[(&Contact, &Number)]) -> Option<String> {
    let qd = digits(query);
    (is_number(query) && qd.len() >= 3 && !matches.iter().any(|(_, p)| digits(&p.number) == qd))
        .then(|| query.trim().to_string())
}

/// How many rows there are to move over.
pub fn count(cx: &Cx, p: &Picker) -> usize {
    let found = matches(&cx.store.talk.contacts, &p.query);
    found.len() + usize::from(typed(&p.query, &found).is_some())
}

/// The number row `i` stands for.
pub fn number_at(cx: &Cx, p: &Picker, i: usize) -> Option<String> {
    let found = matches(&cx.store.talk.contacts, &p.query);
    let typed = typed(&p.query, &found);
    match (typed, i) {
        (Some(t), 0) => Some(t),
        (Some(_), i) => found.get(i - 1).map(|(_, n)| n.number.clone()),
        (None, i) => found.get(i).map(|(_, n)| n.number.clone()),
    }
}

/// A row is 40 px (`.ewe-row` with two lines), 2 apart.
fn pitch() -> f32 {
    let s = ewe::theme::tokens().size;
    s.control_xl + s.space_xxs
}

/// The list's height when it is as tall as it gets: the picker is at most
/// 18 × `control-md` tall, less its title, field and the gaps (libewe's
/// dialog: `space-md` padding and under the head, 12 in the body).
fn list_max() -> f32 {
    let s = ewe::theme::tokens().size;
    18.0 * s.control_md
        - 2.0 * s.space_md
        - s.line_xl
        - s.space_md
        - s.control_lg
        - (s.space_s + s.space_xs)
}

/// The offset that shows row `at` whole, moving the least.
pub fn reveal(p: &Picker, at: usize) -> Option<f32> {
    let top = at as f32 * pitch();
    let bottom = top + ewe::theme::tokens().size.control_xl;
    let h = list_max();
    if top < p.offset {
        Some(top)
    } else if bottom > p.offset + h {
        Some(bottom - h)
    } else {
        None
    }
}

/// `.ewe-row.ewe-row--interactive.picker__row`: `surface-hover` when it is
/// the one Enter picks (or under the pointer), `secondary` corners.
fn row_class(active: bool) -> BtnClass<'static> {
    BtnClass::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let fill = match status {
            ewe::iced::widget::button::Status::Pressed => Some(c.surface_pressed),
            ewe::iced::widget::button::Status::Hovered => Some(c.surface_hover),
            _ if active => Some(c.surface_hover),
            _ => None,
        };
        ewe::iced::widget::button::Style {
            background: fill.map(bg),
            text_color: color(c.text_primary),
            border: rounded(tk.shape.secondary),
            ..Default::default()
        }
    })
}

fn row_of<'a>(
    lead: Element<'a, Message>,
    title: String,
    desc: String,
    active: bool,
    n: usize,
    number: String,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let title = ellipsis(title)
        .size(s.font_md)
        .line_height(Pixels(s.line_md))
        .class(TextClass::Primary)
        .width(Length::Fill);
    // `.ewe-row.is-active .ewe-row__title`: 500
    let title = if active {
        title.font(pane::medium())
    } else {
        title
    };
    let words = column![
        title,
        ellipsis(desc)
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .class(TextClass::Muted)
            .width(Length::Fill),
    ]
    .width(Length::Fill);
    // iced has no min-height: a strut beside the row keeps it 32 tall at least
    let line = row![
        space()
            .height(s.control_lg - 2.0 * s.space_xs)
            .width(crate::parts::STRUT),
        row![lead, words]
            .spacing(s.space_s + s.space_xs)
            .align_y(Alignment::Center)
    ]
    .spacing(0)
    .align_y(Alignment::Center);
    let b = iced_button(line)
        .padding(Padding::from([s.space_xs, s.space_s]))
        .width(Length::Fill)
        .class(row_class(active))
        .on_press(m(Msg::Choose(Private(number))));
    mouse_area(b).on_enter(m(Msg::PickAt(n))).into()
}

/// The picker: a dialog over the window.
pub fn view<'a>(p: &'a Picker, cx: &'a Cx) -> Dialog<'a, Message> {
    let s = ewe::theme::tokens().size;
    let found = matches(&cx.store.talk.contacts, &p.query);
    let typed = typed(&p.query, &found);
    let count = found.len() + usize::from(typed.is_some());
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    if let Some(t) = &typed {
        rows.push(row_of(
            face::face(cx, None, "", false, AvatarSize::Sm),
            t.clone(),
            "Send to this number".into(),
            p.at == 0,
            0,
            t.clone(),
        ));
    }
    let skip = usize::from(typed.is_some());
    for (i, (c, n)) in found.iter().enumerate() {
        let at = i + skip;
        rows.push(row_of(
            face::face(cx, Some(c), "", false, AvatarSize::Sm),
            c.name.clone(),
            format!("{} · {}", kind_word(&n.kind), n.number),
            p.at == at,
            at,
            n.number.clone(),
        ));
    }
    if count == 0 {
        let words = if cx.store.talk.contacts.is_empty() && p.query.trim().is_empty() {
            "Type a number. The phone’s contacts show up here once it shares them."
        } else {
            "Nobody by that name. Type the full number to send to it."
        };
        rows.push(
            container(
                text(words)
                    .size(s.font_md)
                    .line_height(Pixels(s.line_md))
                    .class(TextClass::Muted),
            )
            .padding(Padding::from([s.space_md, s.space_s]))
            .width(Length::Fill)
            .into(),
        );
    }
    // `.picker__list`: at least four rows tall, at most what the picker leaves
    let natural = if count == 0 {
        0.0
    } else {
        count as f32 * pitch() - s.space_xxs
    };
    let height = natural.clamp(4.0 * s.control_xl, list_max());
    let list = scrollable(Column::with_children(rows).spacing(s.space_xxs))
        .id(list_id())
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(s.space_xs)
                .scroller_width(s.space_xs)
                .margin(s.space_xxs),
        ))
        .on_scroll(|v| m(Msg::PickScrolled(v.absolute_offset().y)))
        .width(Length::Fill)
        .height(height);
    let field = text_field("Name or number", p.query.as_str())
        .icon("search")
        .size(ControlSize::Lg)
        .on_input(|q| m(Msg::PickQuery(Private(q))))
        .on_submit(m(Msg::PickEnter))
        .on_key(|key, mods| {
            use ewe::iced::keyboard::{Key, key::Named};
            if mods.control() || mods.alt() {
                return None;
            }
            match key {
                Key::Named(Named::ArrowDown) => Some(m(Msg::PickMove(1))),
                Key::Named(Named::ArrowUp) => Some(m(Msg::PickMove(-1))),
                _ => None,
            }
        })
        .id(field_id());
    dialog("New message")
        .close_button(true)
        .on_close(m(Msg::Unpick))
        .push(field)
        // the rows reach past the dialog's padding (`margin: 0 -space-s`)
        .push(bleed(list, s.space_s))
}
