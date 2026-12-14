//! A negative side margin (`.picker__list { margin: 0 calc(-1 * space-s) }`):
//! the content is laid out `side` px wider on each side than the room it is
//! given, and drawn reaching past it — the New message list's rows reach
//! past the dialog's padding, so their words line up with the title while
//! their wash is wider. iced has no negative margin; libewe's dialog no
//! way to say it.

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::renderer;
use ewe::iced::advanced::widget::{Operation, Tree, Widget};
use ewe::iced::advanced::{Clipboard, Shell, mouse, overlay};
use ewe::iced::{Event, Length, Point, Rectangle, Size, Vector};
use ewe::theme::Theme;
use ewe::{Element, Renderer};

pub struct Bleed<'a, Message> {
    content: Element<'a, Message>,
    side: f32,
}

/// `content`, `side` px wider than its room on the left and on the right.
pub fn bleed<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    side: f32,
) -> Bleed<'a, Message> {
    Bleed {
        content: content.into(),
        side,
    }
}

impl<'a, Message: 'a> Widget<Message, Theme, Renderer> for Bleed<'a, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, self.content.as_widget().size().height)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let width = limits.max().width;
        let wide = layout::Limits::new(
            Size::ZERO,
            Size::new(width + 2.0 * self.side, limits.max().height),
        )
        .width(Length::Fill);
        let node = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &wide);
        let h = node.size().height;
        layout::Node::with_children(
            Size::new(width, h),
            vec![node.move_to(Point::new(-self.side, 0.0))],
        )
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
        if let Some(l) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                l,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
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
        if let Some(l) = layout.children().next() {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                l,
                cursor,
                viewport,
            );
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
        layout
            .children()
            .next()
            .map_or(mouse::Interaction::None, |l| {
                self.content.as_widget().mouse_interaction(
                    &tree.children[0],
                    l,
                    cursor,
                    viewport,
                    renderer,
                )
            })
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(l) = layout.children().next() {
            self.content
                .as_widget_mut()
                .operate(&mut tree.children[0], l, renderer, operation);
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
        let l = layout.children().next()?;
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            l,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<Bleed<'a, Message>> for Element<'a, Message> {
    fn from(b: Bleed<'a, Message>) -> Self {
        Element::new(b)
    }
}
