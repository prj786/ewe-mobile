//! The composer's box (`.ewe-input.composer__field`): the input box every
//! field draws — `surface-sunken`, a 1px `border-strong` edge, `text-muted`
//! under the pointer, `focus-ring` while the text inside has the keyboard
//! (`:focus-within`), `surface-raised` + `border-subtle` when disabled — but
//! with the composer's round ends (`control-lg / 2`), which libewe's
//! textarea box has no way to say. It asks its content after every event
//! whether something in it holds focus (libewe's input frame does the same)
//! and gives a click on its padding to the text inside.

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::renderer;
use ewe::iced::advanced::widget::operation::Focusable;
use ewe::iced::advanced::widget::{Operation, Tree, Widget, tree};
use ewe::iced::advanced::{Clipboard, Shell, mouse, overlay};
use ewe::iced::{Event, Length, Padding, Rectangle, Size, Vector, window};
use ewe::theme::{Theme, bg, outline};
use ewe::{Element, Renderer};

/// The box around `content`.
pub struct Pill<'a, Message> {
    content: Element<'a, Message>,
    padding: Padding,
    radius: f32,
    min_height: f32,
    disabled: bool,
    last: Option<(bool, bool)>,
}

/// A pill-ended input box around `content` (a text editor), at least
/// `min_height` tall.
pub fn pill<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    padding: Padding,
    min_height: f32,
) -> Pill<'a, Message> {
    Pill {
        content: content.into(),
        padding,
        radius: min_height / 2.0,
        min_height,
        disabled: false,
        last: None,
    }
}

impl<Message> Pill<'_, Message> {
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[derive(Default)]
struct State {
    focused: bool,
}

/// Is anything in the visited subtree focused?
struct FocusWithin(bool);

impl Operation for FocusWithin {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
    fn focusable(
        &mut self,
        _id: Option<&ewe::iced::advanced::widget::Id>,
        _bounds: Rectangle,
        state: &mut dyn Focusable,
    ) {
        self.0 |= state.is_focused();
    }
}

/// Focus the first focusable in the visited subtree (the text editor).
#[derive(Default)]
struct FocusFirst(bool);

impl Operation for FocusFirst {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
    fn focusable(
        &mut self,
        _id: Option<&ewe::iced::advanced::widget::Id>,
        _bounds: Rectangle,
        state: &mut dyn Focusable,
    ) {
        if !self.0 {
            state.focus();
            self.0 = true;
        }
    }
}

impl<'a, Message: Clone + 'a> Widget<Message, Theme, Renderer> for Pill<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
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
        let inner = layout::Limits::new(
            Size::ZERO,
            Size::new(
                (width - self.padding.x()).max(0.0),
                (limits.max().height - self.padding.y()).max(0.0),
            ),
        )
        .width(Length::Fill);
        let content = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &inner);
        let cs = content.size();
        let height = (cs.height + self.padding.y()).max(self.min_height);
        // the text sits at the foot of a box taller than it (`align-items: flex-end`)
        let y = height - self.padding.bottom - cs.height;
        layout::Node::with_children(
            Size::new(width, height),
            vec![content.move_to(ewe::iced::Point::new(self.padding.left, y))],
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
        let bounds = layout.bounds();
        let content_layout = layout.children().next().expect("content layout");
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            content_layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if !self.disabled
            && !shell.is_event_captured()
            && matches!(
                event,
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            )
            && cursor.is_over(bounds)
        {
            let mut op = FocusFirst::default();
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                content_layout,
                renderer,
                &mut op,
            );
            shell.capture_event();
        }
        // :focus-within
        let mut op = FocusWithin(false);
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            content_layout,
            renderer,
            &mut op,
        );
        let state = tree.state.downcast_mut::<State>();
        if state.focused != op.0 {
            state.focused = op.0;
            shell.request_redraw();
        }
        let status = (cursor.is_over(bounds), state.focused);
        if let Event::Window(window::Event::RedrawRequested(_)) = event {
            self.last = Some(status);
        } else if self.last.is_some_and(|s| s != status) {
            shell.request_redraw();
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
        use ewe::iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let t = theme.tokens();
        let c = &t.color;
        let hovered = cursor.is_over(bounds) && !self.disabled;
        // `.ewe-input`'s cascade: hover, focus, disabled — later wins
        let (fill, line) = if self.disabled {
            (c.surface_raised, c.border_subtle)
        } else if state.focused {
            (c.surface_sunken, c.focus_ring)
        } else if hovered {
            (c.surface_sunken, c.text_muted)
        } else {
            (c.surface_sunken, c.border_strong)
        };
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: outline(line, t.shape.field_border_width, self.radius),
                ..renderer::Quad::default()
            },
            bg(fill),
        );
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
        if let Some(l) = layout.children().next() {
            let it = self.content.as_widget().mouse_interaction(
                &tree.children[0],
                l,
                cursor,
                viewport,
                renderer,
            );
            if it != mouse::Interaction::None {
                return it;
            }
        }
        if cursor.is_over(layout.bounds()) && !self.disabled {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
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
            if let Some(l) = layout.children().next() {
                self.content
                    .as_widget_mut()
                    .operate(&mut tree.children[0], l, renderer, operation);
            }
        });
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

impl<'a, Message: Clone + 'a> From<Pill<'a, Message>> for Element<'a, Message> {
    fn from(p: Pill<'a, Message>) -> Self {
        Element::new(p)
    }
}
