//! `.appsbar`: `display: flex; flex-wrap: wrap; align-items: center` — the
//! search field grows from its basis (`flex: 1 1 calc(10 * control-md)`),
//! the others keep their own width, and what does not fit on a line goes to
//! the next (a 560 px window puts "From Pixel 9 · just now" under the
//! search). iced's wrapping row has no grow, so this lays it out as CSS does.

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::widget::{Operation, Tree};
use ewe::iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use ewe::iced::{Event, Point, Rectangle, Size, Vector};
use ewe::prelude::*;
use ewe::{Renderer, Theme};

use crate::app::Message;

/// A wrapping line of items: the first grows from `basis`, the rest keep
/// their width; `gap` between items and between lines.
pub struct Flex<'a> {
    items: Vec<Element<'a, Message>>,
    basis: f32,
    gap: f32,
}

pub fn flex<'a>(items: Vec<Element<'a, Message>>, basis: f32, gap: f32) -> Flex<'a> {
    Flex { items, basis, gap }
}

/// Lines of `widths` in `width`, `gap` apart: where each line starts (CSS
/// flex-wrap: an item that does not fit starts a new line; one alone on a
/// line stays there whatever its width).
pub fn lines(widths: &[f32], width: f32, gap: f32) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut used = 0.0;
    for (i, w) in widths.iter().enumerate() {
        if i == 0 || used + gap + w > width {
            starts.push(i);
            used = *w;
        } else {
            used += gap + w;
        }
    }
    starts
}

impl Widget<Message, Theme, Renderer> for Flex<'_> {
    fn children(&self) -> Vec<Tree> {
        self.items.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.items);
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
        let n = self.items.len();
        let loose = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
        // the widths the items want (the first: its basis)
        let widths: Vec<f32> = (0..n)
            .map(|i| {
                if i == 0 {
                    self.basis.min(width)
                } else {
                    self.items[i]
                        .as_widget_mut()
                        .layout(&mut tree.children[i], renderer, &loose)
                        .size()
                        .width
                }
            })
            .collect();
        let starts = lines(&widths, width, self.gap);
        let mut nodes: Vec<Option<layout::Node>> = (0..n).map(|_| None).collect();
        let mut y = 0.0;
        for (li, start) in starts.iter().enumerate() {
            let end = starts.get(li + 1).copied().unwrap_or(n);
            let used: f32 =
                widths[*start..end].iter().sum::<f32>() + self.gap * (end - start - 1) as f32;
            let spare = (width - used).max(0.0);
            // lay each item out at its final width (the first grows)
            let laid: Vec<layout::Node> = (*start..end)
                .map(|i| {
                    let w = if i == 0 { widths[i] + spare } else { widths[i] };
                    let l = layout::Limits::new(Size::new(w, 0.0), Size::new(w, f32::INFINITY));
                    self.items[i]
                        .as_widget_mut()
                        .layout(&mut tree.children[i], renderer, &l)
                })
                .collect();
            let tall = laid.iter().map(|n| n.size().height).fold(0.0, f32::max);
            let mut x = 0.0;
            for (k, node) in laid.into_iter().enumerate() {
                let sz = node.size();
                let at = Point::new(x, y + (tall - sz.height) / 2.0);
                x += sz.width + self.gap;
                nodes[start + k] = Some(node.move_to(at));
            }
            y += tall + if li + 1 < starts.len() { self.gap } else { 0.0 };
        }
        layout::Node::with_children(
            Size::new(width, y),
            nodes
                .into_iter()
                .map(|n| n.unwrap_or_else(|| layout::Node::new(Size::ZERO)))
                .collect(),
        )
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
                .items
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
            .items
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
        self.items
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
        for ((c, t), l) in self.items.iter().zip(&tree.children).zip(layout.children()) {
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
            &mut self.items,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<Flex<'a>> for Element<'a, Message> {
    fn from(f: Flex<'a>) -> Self {
        Element::new(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_that_do_not_fit_go_to_the_next_line() {
        // the search's 280 basis, "Hide 3 system apps", the count
        assert_eq!(lines(&[280.0, 120.0, 130.0], 800.0, 8.0), vec![0]);
        assert_eq!(lines(&[280.0, 120.0, 130.0], 470.0, 8.0), vec![0, 2]);
        assert_eq!(lines(&[280.0, 120.0, 130.0], 300.0, 8.0), vec![0, 1]);
        assert_eq!(lines(&[280.0, 120.0, 130.0], 200.0, 8.0), vec![0, 1, 2]);
        // one alone on its line stays, however wide
        assert_eq!(lines(&[500.0], 300.0, 8.0), vec![0]);
        assert!(lines(&[], 300.0, 8.0).is_empty());
    }
}
