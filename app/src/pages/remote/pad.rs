//! The touchpad's surface (`.pad` with its pointer events): a press on it
//! takes the pointer until the button comes up — anywhere in the window, as
//! `setPointerCapture` did — and its moves reach the page at most once a
//! frame (the latest position: the page's [`super::touch::Pad`] measures
//! from the last one), always before the release that ends them. The
//! window losing focus takes the press away (`lostpointercapture`). The
//! wheel over the pad is the phone's (`preventDefault`), in the web's
//! pixels, gathered per frame too. Nothing goes to the page while the
//! pointer only passes over.

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::widget::{Operation, Tree, tree};
use ewe::iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use ewe::iced::{Event, Point, Rectangle, Size, Vector, window};
use ewe::prelude::*;
use ewe::{Renderer, Theme};

use super::touch::{self, BACK, FORWARD, LEFT, MIDDLE, RIGHT};
use crate::app::Message;

/// What the surface tells the page.
pub struct Calls {
    pub press: fn(f32, f32, u8) -> Message,
    pub motion: fn(f32, f32) -> Message,
    pub release: Message,
    pub lost: Message,
    pub wheel: fn(f32, f32) -> Message,
}

pub struct PadArea<'a> {
    content: Element<'a, Message>,
    enabled: bool,
    /// the page says a press is on (the surface may have been made anew
    /// since: a banner came in above it)
    held: bool,
    calls: Calls,
}

pub fn pad_area<'a>(
    content: impl Into<Element<'a, Message>>,
    enabled: bool,
    held: bool,
    calls: Calls,
) -> PadArea<'a> {
    PadArea {
        content: content.into(),
        enabled,
        held,
        calls,
    }
}

#[derive(Debug, Default)]
struct State {
    /// the button that started the press, while it is down
    pressed: Option<mouse::Button>,
    /// the latest position not told yet
    moved: Option<Point>,
    /// wheel travel not told yet (web pixels)
    wheel: (f64, f64),
}

/// A mouse button as the web numbers it.
fn number(b: mouse::Button) -> Option<u8> {
    Some(match b {
        mouse::Button::Left => LEFT,
        mouse::Button::Middle => MIDDLE,
        mouse::Button::Right => RIGHT,
        mouse::Button::Back => BACK,
        mouse::Button::Forward => FORWARD,
        mouse::Button::Other(_) => return None,
    })
}

impl PadArea<'_> {
    /// What waits goes out now (a frame came, or the press ends).
    fn flush(&self, st: &mut State, shell: &mut Shell<'_, Message>) {
        if let Some(p) = st.moved.take() {
            shell.publish((self.calls.motion)(p.x, p.y));
        }
        let (x, y) = std::mem::take(&mut st.wheel);
        if x != 0.0 || y != 0.0 {
            shell.publish((self.calls.wheel)(x as f32, y as f32));
        }
    }
}

impl Widget<Message, Theme, Renderer> for PadArea<'_> {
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
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout.children().next().unwrap_or(layout),
                renderer,
                operation,
            );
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
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().unwrap_or(layout),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let st = tree.state.downcast_mut::<State>();
        let over = cursor.is_over(layout.bounds());
        let capturing = st.pressed.is_some() || self.held;
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(b)) if self.enabled && over => {
                if st.pressed.is_some() {
                    // a second button while one is down changes nothing
                    shell.capture_event();
                    return;
                }
                let (Some(n), Some(p)) = (number(*b), cursor.position()) else {
                    return;
                };
                st.pressed = Some(*b);
                st.moved = None;
                shell.publish((self.calls.press)(p.x, p.y, n));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if capturing => {
                st.moved = Some(*position);
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(b))
                if capturing && st.pressed.is_none_or(|p| p == *b) =>
            {
                // the move that led here goes out first
                self.flush(st, shell);
                st.pressed = None;
                shell.publish(self.calls.release.clone());
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if self.enabled && over => {
                let (x, y) = touch::wheel_of(*delta);
                st.wheel.0 += x;
                st.wheel.1 += y;
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Window(window::Event::RedrawRequested(_)) => self.flush(st, shell),
            Event::Window(window::Event::Unfocused) if capturing => {
                st.pressed = None;
                st.moved = None;
                shell.publish(self.calls.lost.clone());
            }
            _ => {}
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout.children().next().unwrap_or(layout),
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let st = tree.state.downcast_ref::<State>();
        if st.pressed.is_some() || self.held {
            return mouse::Interaction::Grabbing;
        }
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::default();
        }
        if self.enabled {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::NotAllowed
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
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next().unwrap_or(layout),
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<PadArea<'a>> for Element<'a, Message> {
    fn from(p: PadArea<'a>) -> Self {
        Element::new(p)
    }
}
