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

/// Joins a mark to the word it sits in: cosmic-text (0.15) shapes an
/// all-ASCII word in one run, so a face that changes inside one —
/// `(~/.android)`, `debugging**,**` — is lost; a word joiner (zero width,
/// no break) makes the word take the path that follows every span.
const JOIN: char = '\u{2060}';

/// `words` as spans: `**strong**` in bold (`<strong>`: bolder), `` `code` ``
/// in the mono face at `font-size-s` (app.css' `code`), the rest in `base`.
pub fn spans_of<'a>(words: &str, base: Font) -> Vec<Span<'a, (), Font>> {
    let s = ewe::theme::tokens().size;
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
        let span = Span::new(format!("{JOIN}{}{JOIN}", &after[..end])).font(font);
        spans.push(if mark == "`" {
            span.size(s.font_s)
        } else {
            span
        });
        rest = &after[end + mark.len()..];
    }
    spans
}

/// `words` in a type style, with their marks ([`spans_of`]).
pub fn marked<'a>(words: &str, ty: Type, class: TextClass) -> ewe::widget::Rich<'a, (), Message> {
    let st = ty.style();
    let base = ewe::font::for_style(&st);
    ewe::widget::rich_text(spans_of(words, base))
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

/// `.costs`: a disc before each item (`list-style: disc` in the list's
/// `space-md` of padding), the items `space-xxs` apart.
pub fn bullets<'a>(items: &[&str]) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    // the body's disc: 5 px, on the first line's middle
    let side = s.space_xs + t.shape.border_1;
    let pad = Padding {
        top: (s.line_md - side) / 2.0,
        left: s.space_xxs,
        ..Padding::ZERO
    };
    let rows = items.iter().map(|w| {
        let disc = container(ewe::iced::widget::space().width(side).height(side)).class(
            Container::custom(|th: &ewe::Theme| container::Style {
                background: Some(ewe::theme::bg(th.colors().text_primary)),
                border: ewe::iced::Border {
                    radius: th.tokens().shape.full.into(),
                    ..ewe::iced::Border::default()
                },
                ..container::Style::default()
            }),
        );
        row![
            container(disc).padding(pad).width(s.space_md),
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

#[cfg(test)]
mod tests {
    use ewe::iced::advanced::graphics::text::{Paragraph, font_system};
    use ewe::iced::advanced::text::{self, Paragraph as _, Span};
    use ewe::iced::{Font, Pixels, Size};

    fn width(spans: &[Span<'_, (), Font>]) -> f32 {
        Paragraph::with_spans(text::Text {
            content: spans,
            bounds: Size::new(1000.0, 100.0),
            size: Pixels(11.0),
            line_height: text::LineHeight::default(),
            font: ewe::font::SANS,
            align_x: text::Alignment::Left,
            align_y: ewe::iced::alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        })
        .min_bounds()
        .width
    }

    #[test]
    fn a_mark_inside_a_word_keeps_its_face() {
        {
            let mut fs = font_system().write().unwrap_or_else(|e| e.into_inner());
            for f in ewe::font::FILES {
                fs.load_font(std::borrow::Cow::Borrowed(f));
            }
        }
        let plain = width(&super::spans_of("adb (~/.android), never", ewe::font::SANS));
        let coded = width(&super::spans_of(
            "adb (`~/.android`), never",
            ewe::font::SANS,
        ));
        // Geist Mono is wider than Geist: the code is in its own face
        assert!(coded > plain + 5.0, "{coded} vs {plain}");
        let spans = super::spans_of("tap **Pair**. Then", ewe::font::SANS);
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[1].text.trim_matches(super::JOIN), "Pair");
        assert_eq!(spans[2].text, ". Then");
    }
}
