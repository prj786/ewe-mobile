//! Words in more than one face: app.css' `<strong>` and `<code>` inside a
//! sentence, a toast's `**name**`, a message's links. Every rich text of the
//! app goes through [`glue`], so a span that starts or ends inside a word
//! keeps its face.
//!
//! cosmic-text (0.15) shapes an all-ASCII word in one run, with the face of
//! the span the word starts in: a face that changes inside one —
//! `(~/.android)`, `debugging**,**`, a link followed by its full stop — is
//! lost (the code drawn in the body face, the full stop underlined and
//! clickable). A word joiner (U+2060: zero width, no break) at each such
//! boundary makes the word take the path that follows every span.

use std::borrow::Cow;

use ewe::iced::font::Weight;
use ewe::iced::widget::container;
use ewe::iced::widget::text::Span;
use ewe::iced::{Font, Pixels};
use ewe::prelude::*;
use ewe::theme::Text as TextClass;

use crate::app::Message;

/// The word joiner [`glue`] puts where a span meets the next inside a word.
pub const JOIN: char = '\u{2060}';

/// `spans` with a word joiner wherever one ends and the next begins inside
/// the same word (neither side white space). Nothing else changes.
pub fn glue<'a, L, F>(mut spans: Vec<Span<'a, L, F>>) -> Vec<Span<'a, L, F>> {
    for i in 1..spans.len() {
        let ends = spans[i - 1]
            .text
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace() && c != JOIN);
        let starts = spans[i]
            .text
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace());
        if ends && starts {
            let t = &mut spans[i - 1].text;
            *t = Cow::Owned(format!("{t}{JOIN}"));
        }
    }
    spans
}

/// `words` as spans: `**strong**` in `strong` (`<strong>`: bolder; a
/// toast's `<b>`: semibold), `` `code` `` in the mono face at
/// `font-size-s` (app.css' `code`), the rest in `base` — glued ([`glue`]).
pub fn spans_of<'a>(words: &str, base: Font, strong: Weight) -> Vec<Span<'a, (), Font>> {
    let s = ewe::theme::tokens().size;
    let bold = Font {
        weight: strong,
        ..base
    };
    let code = ewe::font::mono(Weight::Normal);
    let mut spans: Vec<Span<'a, (), Font>> = Vec::new();
    let mut rest = words;
    while !rest.is_empty() {
        let next = [("**", bold), ("`", code)]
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
        let span = Span::new(after[..end].to_string()).font(font);
        spans.push(if mark == "`" {
            span.size(s.font_s)
        } else {
            span
        });
        rest = &after[end + mark.len()..];
    }
    glue(spans)
}

/// Whether `words` carry a mark [`spans_of`] reads.
pub fn has_marks(words: &str) -> bool {
    words.contains("**") || words.contains('`')
}

/// `words` in a type style, with their marks ([`spans_of`]; `<strong>` is
/// bold).
pub fn marked<'a>(words: &str, ty: Type, class: TextClass) -> ewe::widget::Rich<'a, (), Message> {
    let st = ty.style();
    let base = ewe::font::for_style(&st);
    ewe::widget::rich_text(spans_of(words, base, Weight::Bold))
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

#[cfg(test)]
mod tests {
    use ewe::iced::advanced::graphics::text::{Paragraph, font_system};
    use ewe::iced::advanced::text::{self, Paragraph as _, Span};
    use ewe::iced::font::Weight;
    use ewe::iced::{Font, Pixels, Size};

    use super::{JOIN, glue, spans_of};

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

    fn fonts() {
        let mut fs = font_system().write().unwrap_or_else(|e| e.into_inner());
        for f in ewe::font::FILES {
            fs.load_font(std::borrow::Cow::Borrowed(f));
        }
    }

    #[test]
    fn a_mark_inside_a_word_keeps_its_face() {
        fonts();
        let plain = width(&spans_of(
            "adb (~/.android), never",
            ewe::font::SANS,
            Weight::Bold,
        ));
        let coded = width(&spans_of(
            "adb (`~/.android`), never",
            ewe::font::SANS,
            Weight::Bold,
        ));
        // Geist Mono is wider than Geist: the code is in its own face
        assert!(coded > plain + 5.0, "{coded} vs {plain}");
        let spans = spans_of("tap **Pair**. Then", ewe::font::SANS, Weight::Bold);
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].text, "tap ");
        assert_eq!(spans[1].text.trim_matches(JOIN), "Pair");
        assert_eq!(spans[2].text, ". Then");
    }

    #[test]
    fn glue_joins_only_inside_a_word() {
        let spans: Vec<Span<'_, (), Font>> = vec![
            Span::new("Uploading here: "),
            Span::new("https://example.org/lake/album"),
            Span::new("."),
        ];
        let g = glue(spans);
        // a space before the link: nothing to join; its full stop: joined
        assert_eq!(g[0].text, "Uploading here: ");
        assert_eq!(g[1].text, format!("https://example.org/lake/album{JOIN}"));
        assert_eq!(g[2].text, ".");
        // a span that ends in a space, or before one, is left alone
        let g = glue::<(), Font>(vec![Span::new("Missed call from "), Span::new("Nino")]);
        assert!(!g[0].text.contains(JOIN));
        let g = glue::<(), Font>(vec![Span::new("Pixel 9"), Span::new("’s screen")]);
        assert_eq!(g[0].text, format!("Pixel 9{JOIN}"));
    }
}
