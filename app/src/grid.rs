//! CSS grids the page uses, laid out at the width they are given:
//! `repeat(auto-fill, minmax(min, 1fr))` ([`fill`]: empty tracks stay, so a
//! lone tile keeps a tile's width) and `repeat(auto-fit, minmax(min, 1fr))`
//! ([`fit`]: empty tracks collapse, the items share the row).

use ewe::iced::widget::{Column, Row, responsive};
use ewe::prelude::*;

use crate::app::Message;

/// How many `min`-wide tracks `gap` apart fit in `width` (at least one).
pub fn tracks(width: f32, min: f32, gap: f32) -> usize {
    (((width + gap) / (min + gap)).floor() as usize).max(1)
}

fn lay<'a>(
    items: Vec<Element<'a, Message>>,
    cols: usize,
    gap: f32,
    row_gap: f32,
) -> Element<'a, Message> {
    let mut col = Column::new().spacing(row_gap).width(Length::Fill);
    let mut it = items.into_iter().peekable();
    while it.peek().is_some() {
        let mut r = Row::new().spacing(gap).width(Length::Fill);
        let mut n = 0;
        for e in it.by_ref().take(cols) {
            r = r.push(ewe::iced::widget::container(e).width(Length::FillPortion(1)));
            n += 1;
        }
        // auto-fill: the empty tracks keep their share
        for _ in n..cols {
            r = r.push(ewe::iced::widget::space().width(Length::FillPortion(1)));
        }
        col = col.push(r);
    }
    col.into()
}

/// `repeat(auto-fill, minmax(min, 1fr))`, `gap` both ways.
pub fn fill<'a>(
    min: f32,
    gap: f32,
    items: impl Fn() -> Vec<Element<'a, Message>> + 'a,
) -> Element<'a, Message> {
    responsive(move |size| {
        let cols = tracks(size.width, min, gap);
        lay(items(), cols, gap, gap)
    })
    .height(Length::Shrink)
    .into()
}

/// `repeat(auto-fit, minmax(min, 1fr))`, `gap` between columns, no row gap
/// (`.columns { column-gap: space-md }`).
pub fn fit<'a>(
    min: f32,
    gap: f32,
    items: impl Fn() -> Vec<Element<'a, Message>> + 'a,
) -> Element<'a, Message> {
    responsive(move |size| {
        let all = items();
        let cols = tracks(size.width, min, gap).min(all.len().max(1));
        lay(all, cols, gap, 0.0)
    })
    .height(Length::Shrink)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_as_css_counts_them() {
        // the Phone page's tiles: minmax(196px, 1fr), 8px apart, in 720px
        assert_eq!(tracks(720.0, 196.0, 8.0), 3);
        assert_eq!(tracks(812.0, 196.0, 8.0), 4);
        assert_eq!(tracks(100.0, 196.0, 8.0), 1);
        // the two columns: minmax(280px, 1fr), 16px apart
        assert_eq!(tracks(720.0, 280.0, 16.0), 2);
        assert_eq!(tracks(500.0, 280.0, 16.0), 1);
    }
}
