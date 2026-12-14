//! The rail (Sidebar.svelte, the Side navigation card): the sheep mark and
//! the app name, the phone in use with its state written under its name
//! (the "plate", which opens Devices), the pages — Messages and
//! Notifications with a count when something is waiting — and the version.
//! Up and Down move between pages; Ctrl+1 … 9 jump (the window's keys).
//! At 720px of window and below the rail is icons only and the labels
//! become tooltips.

use ewe::focus::{Axis, Ring, focusable};
use ewe::iced::Vector;
use ewe::iced::widget::{Column, button as iced_button, column, container, row, space, text};
use ewe::iced::{Pixels, widget::Id};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Text as TextClass};
use ewe::widget::paint::{Corner, anchored};
use ewe::widget::shell::mark;
use ewe::widget::{badge, ellipsis, tooltip};

use crate::app::Message;
use crate::cx::Cx;
use crate::format::device_icon;
use crate::pages::Route;
use crate::style;

/// A page's rail item (focus comes back to it).
pub fn nav_id(r: Route) -> Id {
    Id::from(format!("nav-{}", r.id()))
}

/// The plate's words: the state, the dot only repeats it.
pub fn state_word(cx: &Cx) -> (String, bool) {
    let Some(d) = cx.store.device() else {
        return ("No phone linked".into(), false);
    };
    if !d.reachable {
        return ("Not in reach".into(), false);
    }
    match d.battery {
        None => ("Connected".into(), true),
        Some(b) => (
            format!(
                "Connected · {}%{}",
                b.charge,
                if b.charging { " charging" } else { "" }
            ),
            true,
        ),
    }
}

/// A page's count: Messages' unread threads, Notifications' waiting ones.
fn count(cx: &Cx, r: Route) -> usize {
    match r {
        Route::Messages => cx.store.unread(),
        Route::Notifications => cx.store.alerts(),
        _ => 0,
    }
}

pub fn view<'a>(cx: &'a Cx, pages: &[Route], compact: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let mut col = Column::new().spacing(s.space_md).height(Length::Fill);

    // the brand: the bold sheep (its strokes hold at 24px) and the name
    let brand: Element<'a, Message> = if compact {
        container(mark(s.icon_xl, true, TextClass::Primary))
            .center_x(Length::Fill)
            .center_y(s.control_lg)
            .into()
    } else {
        container(
            row![
                mark(s.icon_xl, true, TextClass::Primary),
                styled(Type::H4, "ewe Mobile")
                    .class(TextClass::Primary)
                    .wrapping(text::Wrapping::None)
            ]
            .spacing(s.space_s)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([0.0, s.space_s]))
        .center_y(s.control_lg)
        .into()
    };
    col = col.push(brand);
    col = col.push(plate(cx, compact));

    // every page in one roving focus group: Up and Down walk them, and the
    // page follows (Sidebar.svelte's navKey)
    let mut items = Column::new().spacing(s.space_xxs);
    for r in pages {
        items = items.push(nav_item(cx, *r, compact));
    }
    let order: Vec<Route> = pages.to_vec();
    let group = ewe::focus::group(items)
        .axis(Axis::Vertical)
        .on_move(move |i| Message::Go(order[i % order.len().max(1)]));
    col = col.push(container(group).height(Length::Fill));

    if !compact {
        col = col.push(
            container(
                text(format!("ewe Mobile {}", env!("CARGO_PKG_VERSION")))
                    .size(s.font_xs)
                    .line_height(Pixels(s.line_xs))
                    .font(ewe::font::MONO)
                    .class(TextClass::Muted),
            )
            .padding(Padding {
                top: s.space_xs,
                right: s.space_s,
                bottom: 0.0,
                left: s.space_s,
            }),
        );
    }

    let width = if compact {
        s.control_2xl
    } else {
        7.0 * s.control_md
    };
    let pad = Padding::from([
        s.space_s + s.space_xs,
        if compact { s.space_xs } else { s.space_s },
    ]);
    container(col)
        .width(width)
        .height(Length::Fill)
        .padding(pad)
        .into()
}

/// The phone in use: its glyph with the state's dot, its name and state;
/// a click opens Devices.
fn plate<'a>(cx: &'a Cx, compact: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let d = cx.store.device();
    let (word, online) = state_word(cx);
    let selected = cx.store.route == Route::Devices;
    let glyph_name = d.map_or("smartphone", |d| device_icon(&d.kind));
    let glyph = container(icon(glyph_name).class(if selected {
        TextClass::Accent
    } else {
        TextClass::Primary
    }))
    .center(s.control_lg)
    .class(style::plate_glyph());
    // `.plate__glyph .ewe-avatar__status`: an 8px dot 2px out of the
    // corner, its 2px `surface-base` ring OUTSIDE it (a box-shadow) — iced
    // draws a border inside, so the box is the ring's size
    let ring = t.shape.border_2;
    let dot = container(space())
        .width(s.space_s + 2.0 * ring)
        .height(s.space_s + 2.0 * ring)
        .class(style::status_dot(online));
    let glyph = anchored(
        glyph,
        dot,
        Corner::BottomRight,
        Vector::new(s.space_xxs + ring, s.space_xxs + ring),
    );
    let mut line = row![glyph].spacing(s.space_s).align_y(Alignment::Center);
    if !compact {
        let name = d.map_or("Link a phone".to_string(), |d| d.name.clone());
        line = line.push(
            column![
                ellipsis(name)
                    .style(Type::BodyStrong)
                    .class(TextClass::Primary)
                    .width(Length::Fill),
                ellipsis(word.clone())
                    .style(Type::Caption)
                    .class(TextClass::Muted)
                    .width(Length::Fill),
            ]
            .width(Length::Fill),
        );
    }
    let min = s.control_2xl - 2.0 * s.space_xs - 2.0 * t.shape.border_1;
    let content = row![space().height(min), line]
        .spacing(0)
        .align_y(Alignment::Center);
    let content: Element<'a, Message> = if compact {
        container(content).center_x(Length::Fill).into()
    } else {
        content.into()
    };
    let pad = if compact {
        Padding::from(s.space_xs)
    } else {
        Padding::from([s.space_xs + t.shape.border_1, s.space_s + t.shape.border_1])
    };
    let b = iced_button(content)
        .padding(pad)
        .width(Length::Fill)
        .class(style::plate(selected, compact))
        .on_press(Message::Go(Route::Devices));
    let b = focusable(b)
        .on_activate(Message::Go(Route::Devices))
        .ring(Ring::Inside)
        .radius(t.shape.primary);
    let tip = if compact {
        match d {
            Some(d) => format!("{} · {word}", d.name),
            None => "No phone linked".into(),
        }
    } else {
        "Devices".into()
    };
    tooltip(b, tip).into()
}

/// One page in the rail: its glyph and label (wide), or its glyph (narrow,
/// with the label as a tooltip); a count when something waits.
fn nav_item<'a>(cx: &'a Cx, r: Route, compact: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let selected = cx.store.route == r;
    let n = count(cx, r);
    let glyph = icon(r.info().icon).class(if selected {
        TextClass::Accent
    } else {
        TextClass::Inherit
    });
    let label = if n > 99 {
        "99+".to_string()
    } else {
        n.to_string()
    };
    let content: Element<'a, Message> = if compact {
        container(glyph).center(Length::Fill).into()
    } else {
        let mut line = row![
            glyph,
            ellipsis(r.label())
                .style(if selected {
                    Type::BodyStrong
                } else {
                    Type::Body
                })
                .width(Length::Fill)
        ]
        .spacing(s.space_s)
        .align_y(Alignment::Center);
        if n > 0 {
            line = line.push(badge(label.clone()).tone(Tone::Accent).solid());
        }
        container(line).center_y(Length::Fill).into()
    };
    let b = iced_button(content)
        .padding(Padding::from([0.0, if compact { 0.0 } else { s.space_s }]))
        .height(s.control_md)
        .width(Length::Fill)
        .class(BtnClass::Nav { selected })
        .on_press(Message::Go(r));
    let b = focusable(b)
        .id(nav_id(r))
        .on_activate(Message::Go(r))
        .ring(Ring::Inside)
        .radius(t.shape.secondary);
    let el: Element<'a, Message> = if compact && n > 0 {
        // `.nav-count`: on the item's corner, 2px out
        anchored(
            b,
            badge(label).tone(Tone::Accent).solid(),
            Corner::TopRight,
            Vector::new(s.space_xxs, -s.space_xxs),
        )
        .into()
    } else {
        b.into()
    };
    if compact {
        tooltip(el, r.label()).into()
    } else {
        el
    }
}
