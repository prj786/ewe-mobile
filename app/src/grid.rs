//! CSS grids the page uses, laid out at the width they are given:
//! `repeat(auto-fill, minmax(min, 1fr))` ([`fill`]: empty tracks stay, so a
//! lone tile keeps a tile's width) and `repeat(auto-fit, minmax(min, 1fr))`
//! ([`fit`]: empty tracks collapse, the items share the row). A grid row's
//! cells stretch to its tallest (`align-items: stretch`) in [`fill`]; [`fit`]'s
//! sit at the top (`.columns { align-items: start }`).

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::widget::{Operation, Tree};
use ewe::iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use ewe::iced::widget::{Column, responsive};
use ewe::iced::{Event, Point, Rectangle, Size, Vector};
use ewe::prelude::*;
use ewe::{Renderer, Theme};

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
    stretch: bool,
) -> Element<'a, Message> {
    let mut col = Column::new().spacing(row_gap).width(Length::Fill);
    let mut it = items.into_iter().peekable();
    while it.peek().is_some() {
        let cells: Vec<Element<'a, Message>> = it.by_ref().take(cols).collect();
        col = col.push(Tracks {
            cells,
            cols,
            gap,
            stretch,
        });
    }
    col.into()
}

/// One row of a grid: `cols` equal tracks `gap` apart (the empty ones stay
/// empty), its cells at the top — or, with `stretch` (`align-items:
/// stretch`, a grid's default), every cell as tall as the tallest.
struct Tracks<'a> {
    cells: Vec<Element<'a, Message>>,
    cols: usize,
    gap: f32,
    stretch: bool,
}

impl Widget<Message, Theme, Renderer> for Tracks<'_> {
    fn children(&self) -> Vec<Tree> {
        self.cells.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.cells);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let width = limits.max().width;
        let n = self.cols.max(1) as f32;
        let w = ((width - self.gap * (n - 1.0)) / n).max(0.0);
        let count = self.cells.len();
        let mut lay = |i: usize, h: Option<f32>| {
            let limits = match h {
                Some(h) => layout::Limits::new(Size::new(w, h), Size::new(w, h)),
                None => layout::Limits::new(Size::new(w, 0.0), Size::new(w, f32::INFINITY)),
            };
            self.cells[i]
                .as_widget_mut()
                .layout(&mut tree.children[i], renderer, &limits)
        };
        let mut nodes: Vec<layout::Node> = (0..count).map(|i| lay(i, None)).collect();
        let tallest = nodes.iter().map(|n| n.size().height).fold(0.0, f32::max);
        if self.stretch {
            nodes = (0..count).map(|i| lay(i, Some(tallest))).collect();
        }
        let nodes = nodes
            .into_iter()
            .enumerate()
            .map(|(i, node)| node.move_to(Point::new(i as f32 * (w + self.gap), 0.0)))
            .collect();
        layout::Node::with_children(Size::new(width, tallest), nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((c, t), l) in self
                .cells
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                c.as_widget_mut().operate(t, l, renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        for ((c, t), l) in self
            .cells
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            c.as_widget_mut()
                .update(t, event, l, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.cells
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((c, t), l)| {
                c.as_widget()
                    .mouse_interaction(t, l, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        for ((c, t), l) in self.cells.iter().zip(&tree.children).zip(layout.children()) {
            c.as_widget()
                .draw(t, renderer, theme, style, l, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(
            &mut self.cells,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<Tracks<'a>> for Element<'a, Message> {
    fn from(t: Tracks<'a>) -> Self {
        Element::new(t)
    }
}

/// `repeat(auto-fill, minmax(min, 1fr))`, `gap` both ways.
pub fn fill<'a>(
    min: f32,
    gap: f32,
    items: impl Fn() -> Vec<Element<'a, Message>> + 'a,
) -> Element<'a, Message> {
    responsive(move |size| {
        let cols = tracks(size.width, min, gap);
        lay(items(), cols, gap, gap, true)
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
        lay(all, cols, gap, 0.0, false)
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
