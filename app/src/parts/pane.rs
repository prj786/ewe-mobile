//! The two-pane grammar Messages and Contacts share (app.css' `.split`,
//! `.listhead`, `.listnote`, `.listfoot`, `.thread`, `.convhead`): a list on
//! the left, what was chosen from it on the right — one at a time below 640
//! px of *pane* (`container: split / inline-size`), the detail with a back
//! button. From tokens only; the looks no part has are here (`Container::
//! custom` / `Button::custom`).

use ewe::iced::Pixels;
use ewe::iced::widget::{Column, button as iced_button, column, container, row, space, text};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Container, Text as TextClass, bg, color, rounded};
use ewe::widget::{ControlSize, ellipsis, icon_button, spinner, text_field};

use crate::app::Message;
use crate::parts;

/// Below this much pane the two panes are one (`@container split
/// (max-width: 640px)`).
pub const ONE_PANE: f32 = 640.0; // ewe-lint: allow — app.css' container query

/// Whether a pane this wide shows one pane at a time.
pub fn one_pane(width: f32) -> bool {
    width <= ONE_PANE
}

/// `.split__list { width: 11 × control-md }`.
pub fn list_width() -> f32 {
    11.0 * ewe::theme::tokens().size.control_md
}

/// A 1px `border-subtle` line, down (`border-right`) or across.
pub fn edge_v<'a>() -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    container(space().width(t.shape.border_1).height(Length::Fill))
        .class(crate::style::edge())
        .into()
}

pub fn edge_h<'a>() -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    container(space().width(Length::Fill).height(t.shape.border_1))
        .class(crate::style::edge())
        .into()
}

/// `.split`: the list and the detail side by side, or the one in view.
pub fn split<'a>(
    one: bool,
    detail_open: bool,
    list: Element<'a, Message>,
    detail: Element<'a, Message>,
) -> Element<'a, Message> {
    if one {
        let shown = if detail_open { detail } else { list };
        return container(shown)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }
    row![
        container(list).width(list_width()).height(Length::Fill),
        edge_v(),
        container(detail).width(Length::Fill).height(Length::Fill),
    ]
    .height(Length::Fill)
    .into()
}

/// `.listhead`: the page's title (h3) and one icon button; 16 over and on
/// the left, 8 under and on the right.
pub fn listhead<'a>(title: &'a str, action: Element<'a, Message>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(
        row![
            ewe::typography::styled(Type::H3, title)
                .class(TextClass::Primary)
                .width(Length::Fill),
            action
        ]
        .spacing(s.space_s)
        .align_y(Alignment::Center),
    )
    .padding(Padding {
        top: s.space_md,
        right: s.space_s,
        bottom: s.space_s,
        left: s.space_md,
    })
    .width(Length::Fill)
    .into()
}

/// `.listhead__search`: the list's search field, 8 from the sides.
pub fn search<'a>(
    value: &'a str,
    id: ewe::iced::widget::Id,
    on_input: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(
        text_field("Search", value)
            .icon("search")
            .on_input(on_input)
            .id(id),
    )
    .padding(Padding {
        top: 0.0,
        right: s.space_s,
        bottom: s.space_s,
        left: s.space_s,
    })
    .width(Length::Fill)
    .into()
}

/// `.listnote`: a line of muted words in the list (a spinner before it
/// while something is read).
pub fn listnote<'a>(busy: bool, words: impl Into<String>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut line = row![].spacing(s.space_s).align_y(Alignment::Center);
    if busy {
        line = line.push(spinner().size(IconSize::Sm));
    }
    line = line.push(
        text(words.into())
            .size(s.font_md)
            .line_height(Pixels(s.line_md))
            .class(TextClass::Muted),
    );
    container(line)
        .padding(Padding::from([s.space_md, s.space_s]))
        .width(Length::Fill)
        .into()
}

/// `.split__scroll`'s content when the list has nothing to list: the
/// padding (0 8 8) around it; it takes the list's height (`flex: 1`), so a
/// foot under it stays at the bottom.
pub fn list_body<'a>(blocks: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(Column::with_children(blocks).spacing(s.space_xxs))
        .padding(Padding {
            top: 0.0,
            right: s.space_s,
            bottom: s.space_s,
            left: s.space_s,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// `.listfoot`: a count under the list, an edge over it.
pub fn listfoot<'a>(words: String) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    column![
        edge_h(),
        container(
            text(words)
                .size(s.font_xs)
                .line_height(Pixels(s.line_xs))
                .class(TextClass::Muted)
        )
        .padding(Padding::from([s.space_xs, s.space_md]))
        .width(Length::Fill)
    ]
    .into()
}

/// `.thread.is-selected`: `accent-subtle`, `primary` corners.
pub fn selected_row() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.accent_subtle)),
            border: rounded(tk.shape.primary),
            ..Default::default()
        }
    })
}

/// The back button of the detail in one-pane mode (`.convhead__back`).
pub fn back<'a>(label: &'a str, msg: Message) -> Element<'a, Message> {
    icon_button("arrow-left", label).on_press(msg).into()
}

/// `.convhead`: a 56 px head over the open conversation (or person),
/// `space-md` on the sides (`space-s` on the left in one-pane mode), a 1px
/// edge under it.
pub fn head<'a>(one: bool, items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let line = ewe::iced::widget::Row::with_children(items)
        .spacing(s.space_s)
        .align_y(Alignment::Center);
    column![
        container(line)
            .padding(Padding {
                top: s.space_xs,
                bottom: s.space_xs,
                left: if one { s.space_s } else { s.space_md },
                right: s.space_md,
            })
            .height(s.control_2xl + s.space_s - t.shape.border_1)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        edge_h(),
    ]
    .into()
}

/// The words of `.convhead__text`: the name (15/20 semibold) and a line
/// under it (11/14 muted).
pub fn head_text<'a>(name: String, sub: String) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut col = Column::new().width(Length::Fill).push(
        ellipsis(name)
            .size(s.font_lg)
            .line_height(Pixels(s.line_lg))
            .font(semibold())
            .class(TextClass::Primary)
            .width(Length::Fill),
    );
    if !sub.is_empty() {
        col = col.push(
            ellipsis(sub)
                .size(s.font_xs)
                .line_height(Pixels(s.line_xs))
                .class(TextClass::Muted)
                .width(Length::Fill),
        );
    }
    col.into()
}

/// Geist at 600.
pub fn semibold() -> ewe::iced::Font {
    ewe::iced::Font {
        weight: ewe::iced::font::Weight::Semibold,
        ..ewe::font::SANS
    }
}

/// Geist at 500.
pub fn medium() -> ewe::iced::Font {
    ewe::iced::Font {
        weight: ewe::iced::font::Weight::Medium,
        ..ewe::font::SANS
    }
}

/// `.msg__act` and `.bubble__file`: words that are a button — `accent-text`
/// at 500, no box; underlined under the pointer is left out (iced draws no
/// underline on a button).
pub fn word_button<'a>(
    content: impl Into<Element<'a, Message>>,
    msg: Option<Message>,
) -> Element<'a, Message> {
    iced_button(content)
        .padding(0)
        .class(BtnClass::custom(|t: &Theme, status| {
            let tk = t.tokens();
            let c = &tk.color;
            let ink = if matches!(status, ewe::iced::widget::button::Status::Disabled) {
                c.text_disabled
            } else {
                c.accent_text
            };
            ewe::iced::widget::button::Style {
                background: None,
                text_color: color(ink),
                ..Default::default()
            }
        }))
        .on_press_maybe(msg)
        .into()
}

/// A `ghost` icon button, `sm` (the person's number rows).
pub fn small_icon<'a>(
    glyph: &'a str,
    label: impl Into<String>,
    msg: Option<Message>,
) -> Element<'a, Message> {
    icon_button(glyph, label)
        .size(ControlSize::Sm)
        .on_press_maybe(msg)
        .into()
}

/// `.center` with one Empty in it.
pub fn center_empty<'a>(
    glyph: &'a str,
    title: &'a str,
    desc: &'a str,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    parts::center(parts::empty(glyph, title, desc, action, false))
}
