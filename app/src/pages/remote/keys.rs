//! The typing box (`.keys` with its hidden textarea): a focus stop — a
//! click or Tab gives it the keyboard, a click elsewhere takes it away —
//! whose keys go to the phone, not into a field. Each key press is read as
//! the web read it ([`super::touch::key_for`]): a key the phone takes is
//! told to the page and kept from everything else; one that is the
//! window's (Tab, Ctrl+1…9, a modifier alone) is left alone. A paste
//! (Ctrl+V, Shift+Insert, the middle button) and an input method's text
//! come as text. The box keeps nothing: what is typed is on the phone.

use ewe::iced::advanced::input_method::{self, InputMethod};
use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::widget::operation::{self, Operation};
use ewe::iced::advanced::widget::{Id, Tree, tree};
use ewe::iced::advanced::{Clipboard, Shell, Widget, clipboard, mouse, overlay, renderer};
use ewe::iced::{Event, Rectangle, Size, Vector, keyboard, window};
use ewe::prelude::*;
use ewe::{Renderer, Theme};

use super::touch::{KeyOut, key_for, key_in};
use crate::app::Message;

/// What the box tells the page.
pub struct Calls {
    /// the box has the keyboard (and the window is in front), or not
    pub typing: fn(bool) -> Message,
    /// a key the phone takes: its name, its modifiers, the echo's word
    pub key: fn(String, super::touch::Mods, String) -> Message,
    /// text to type as it is (a paste, an input method's)
    pub text: fn(String) -> Message,
}

pub struct KeysBox<'a> {
    content: Element<'a, Message>,
    enabled: bool,
    id: Id,
    calls: Calls,
}

pub fn keys_box<'a>(
    content: impl Into<Element<'a, Message>>,
    enabled: bool,
    id: Id,
    calls: Calls,
) -> KeysBox<'a> {
    KeysBox {
        content: content.into(),
        enabled,
        id,
        calls,
    }
}

#[derive(Debug)]
struct State {
    focused: bool,
    /// the window is in front
    active: bool,
    /// what the page was last told (`typing`)
    told: bool,
    /// an input method is composing
    composing: bool,
}

impl Default for State {
    fn default() -> Self {
        State {
            focused: false,
            active: true,
            told: false,
            composing: false,
        }
    }
}

impl operation::Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
    }
    fn unfocus(&mut self) {
        self.focused = false;
        self.composing = false;
    }
}

impl KeysBox<'_> {
    /// Tell the page when typing started or stopped (a focus operation —
    /// Tab, `focus::to` — changes the state between events).
    fn tell(&self, st: &mut State, shell: &mut Shell<'_, Message>) {
        let typing = st.focused && st.active && self.enabled;
        if typing != st.told {
            st.told = typing;
            shell.publish((self.calls.typing)(typing));
        }
    }
}

impl Widget<Message, Theme, Renderer> for KeysBox<'_> {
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
        let st = tree.state.downcast_mut::<State>();
        if self.enabled || st.focused {
            operation.focusable(Some(&self.id), layout.bounds(), st);
        }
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
        _renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let st = tree.state.downcast_mut::<State>();
        if !self.enabled && st.focused {
            st.focused = false;
        }
        let over = cursor.is_over(layout.bounds());
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(b)) => {
                if self.enabled && over {
                    st.focused = true;
                    if *b == mouse::Button::Middle {
                        // the selection pasted with the middle button
                        if let Some(t) = clipboard.read(clipboard::Kind::Primary) {
                            shell.publish((self.calls.text)(t));
                        }
                    }
                    shell.capture_event();
                } else {
                    st.focused = false;
                    st.composing = false;
                }
            }
            Event::Window(window::Event::Unfocused) => st.active = false,
            Event::Window(window::Event::Focused) => st.active = true,
            Event::Keyboard(keyboard::Event::KeyPressed {
                modified_key,
                modifiers,
                ..
            }) if st.focused && self.enabled && !shell.is_event_captured() => {
                let k = key_in(modified_key, *modifiers, st.composing);
                let paste = ((k.ctrl || k.meta) && !k.alt && k.key.eq_ignore_ascii_case("v"))
                    || (k.key == "Insert" && k.shift);
                if paste && !st.composing {
                    // this computer's paste: the text goes out as typed text
                    if let Some(t) = clipboard.read(clipboard::Kind::Standard) {
                        shell.publish((self.calls.text)(t));
                    }
                    shell.capture_event();
                } else {
                    match key_for(&k) {
                        KeyOut::Window => {}
                        KeyOut::Swallow => shell.capture_event(),
                        KeyOut::Send { key, mods, shown } => {
                            shell.publish((self.calls.key)(key, mods, shown));
                            shell.capture_event();
                        }
                    }
                }
            }
            Event::InputMethod(e) if st.focused && self.enabled => match e {
                input_method::Event::Preedit(t, _) => st.composing = !t.is_empty(),
                input_method::Event::Commit(t) => {
                    st.composing = false;
                    if !t.is_empty() {
                        shell.publish((self.calls.text)(t.clone()));
                    }
                }
                input_method::Event::Closed => st.composing = false,
                input_method::Event::Opened => {}
            },
            _ => {}
        }
        if st.focused && self.enabled {
            // an input method's text lands here (an emoji, a CJK word)
            let b = layout.bounds();
            shell.request_input_method::<&str>(&InputMethod::Enabled {
                cursor: Rectangle::new(b.position(), Size::new(1.0, b.height)),
                purpose: input_method::Purpose::Normal,
                preedit: None,
            });
        }
        self.tell(st, shell);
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
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::default();
        }
        if self.enabled {
            mouse::Interaction::Text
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

impl<'a> From<KeysBox<'a>> for Element<'a, Message> {
    fn from(k: KeysBox<'a>) -> Self {
        Element::new(k)
    }
}
