//! Looks the Screen, Apps and Remote pages share that no part has: words
//! with `<strong>` and `<code>` in them, the `.ewe-alert` with a body of
//! its own (a list, two paragraphs), a button busy the way the page drew
//! one (disabled, a spinner before its words), the steps' numbers. All from
//! tokens.

use ewe::iced::font::Weight;
use ewe::iced::widget::text::Span;
use ewe::iced::widget::{Column, Row, button as iced_button, column, container, row, text};
use ewe::iced::{Font, Pixels};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Container, Text as TextClass};
use ewe::widget::{SpinnerTone, spinner};

use crate::app::Message;
use crate::parts;

/// `words` in a type style, `**strong**` in bold (`<strong>`: bolder) and
/// `` `code` `` in the mono face (`<code>`).
pub fn marked<'a>(words: &str, ty: Type, class: TextClass) -> ewe::widget::Rich<'a, (), Message> {
    let st = ty.style();
    let base = ewe::font::for_style(&st);
    let strong = Font {
        weight: Weight::Bold,
        ..base
    };
    let code = ewe::font::mono(Weight::Normal);
    let mut spans: Vec<Span<'a, (), Font>> = Vec::new();
    let mut rest = words;
    while !rest.is_empty() {
        let next = [("**", strong), ("`", code)]
            .into_iter()
            .filter_map(|(m, f)| rest.find(m).map(|i| (i, m, f)))
            .min_by_key(|(i, _, _)| *i);
        let Some((i, mark, font)) = next else {
            spans.push(Span::new(rest.to_string()));
            break;
        };
        let after = &rest[i + mark.len()..];
        let Some(end) = after.find(mark) else {
            spans.push(Span::new(rest.to_string()));
            break;
        };
        if i > 0 {
            spans.push(Span::new(rest[..i].to_string()));
        }
        spans.push(Span::new(after[..end].to_string()).font(font));
        rest = &after[end + mark.len()..];
    }
    ewe::widget::rich_text(spans)
        .size(st.size)
        .line_height(Pixels(st.line_height))
        .font(base)
        .class(class)
        .width(Length::Fill)
}

/// `.note` with marked words (`~/.android` in code).
pub fn note<'a>(words: &str) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(marked(words, Type::Caption, TextClass::Muted))
        .padding(Padding::from([0.0, s.space_s]))
        .width(Length::Fill)
        .into()
}

/// `.ewe-alert.ewe-alert--<tone>`: the glyph in the tone, the title (medium,
/// in the tone) and a body of any blocks, `space-xxs` apart.
pub fn alert<'a>(
    tone: Tone,
    glyph: &'a str,
    title: impl Into<String>,
    body: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let bw = t.shape.border_1;
    let ink = TextClass::Tone(tone);
    let mut col = Column::new().spacing(s.space_xxs).width(Length::Fill);
    col = col.push(
        parts::styled(Type::Body, title.into())
            .font(ewe::font::sans(Weight::Medium))
            .class(ink),
    );
    for b in body {
        col = col.push(b);
    }
    let glyph = container(icon(glyph).class(ink)).padding(Padding {
        top: bw,
        ..Padding::ZERO
    });
    // CSS borders take room (border-box); iced's do not
    container(row![glyph, col].spacing(s.space_s))
        .padding(Padding::from([s.space_s + bw, s.space_s + s.space_xs + bw]))
        .width(Length::Fill)
        .class(Container::Alert(tone))
        .into()
}

/// `.costs`: a disc before each item, the items `space-xxs` apart.
pub fn bullets<'a>(items: &[&str]) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let rows = items.iter().map(|w| {
        row![
            container(parts::styled(Type::Body, "•").class(TextClass::Primary))
                .width(s.space_md)
                .center_x(s.space_md),
            marked(w, Type::Body, TextClass::Primary),
        ]
        .into()
    });
    Column::with_children(rows)
        .spacing(s.space_xxs)
        .width(Length::Fill)
        .into()
}

/// The variants a busy button is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Primary,
    Secondary,
}

/// A button the page disabled while its action runs (`disabled={starting}`
/// with a spinner before the words): the variant's disabled look, the
/// spinner, the words — or, when it is not busy, the button itself.
pub fn act<'a>(
    words: &'a str,
    paint: Paint,
    size: ControlSize,
    busy: bool,
    press: Option<Message>,
) -> Element<'a, Message> {
    if !busy {
        let b = ewe::widget::button(words).size(size).on_press_maybe(press);
        return match paint {
            Paint::Primary => b.primary().into(),
            Paint::Secondary => b.into(),
        };
    }
    let m = size.button();
    let label = text(words)
        .size(m.font_size)
        .line_height(Pixels(m.line_height))
        .font(ewe::font::sans(Weight::Medium))
        .wrapping(text::Wrapping::None);
    let content = row![
        spinner().size(size.icon_size()).tone(SpinnerTone::Neutral),
        label
    ]
    .spacing(m.gap)
    .align_y(Alignment::Center);
    iced_button(container(content).center_y(Length::Fill))
        .padding(Padding::from([0.0, m.padding_x]))
        .height(m.height)
        .class(match paint {
            Paint::Primary => BtnClass::Primary,
            Paint::Secondary => BtnClass::Secondary,
        })
        .into()
}

/// `.step__num`: a `control-sm` square (the page's `--full` radius names no
/// token, so it has none), the number — or a check once done; done in
/// `success`, now in `accent`, else `surface-sunken`.
pub fn step_num<'a>(n: u8, done: bool, now: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let inner: Element<'a, Message> = if done {
        icon("check").class(TextClass::Tone(Tone::Success)).into()
    } else {
        text(n.to_string())
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .font(ewe::font::sans(Weight::Semibold))
            .class(if now {
                TextClass::Accent
            } else {
                TextClass::Secondary
            })
            .into()
    };
    container(inner)
        .center(s.control_sm)
        .class(Container::custom(move |th: &ewe::Theme| {
            let c = th.colors();
            let bg = if done {
                c.success_subtle
            } else if now {
                c.accent_subtle
            } else {
                c.surface_sunken
            };
            container::Style {
                background: Some(ewe::theme::bg(bg)),
                ..container::Style::default()
            }
        }))
        .into()
}

/// A row's lines as one column (title, then any number of blocks).
pub fn lines<'a>(blocks: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    column(blocks).width(Length::Fill).into()
}

/// Inline: the words, then a small spinner after them.
pub fn with_spinner<'a>(words: Element<'a, Message>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    Row::new()
        .push(words)
        .push(spinner().size(IconSize::Sm).tone(SpinnerTone::Neutral))
        .spacing(s.space_xs)
        .align_y(Alignment::End)
        .into()
}
