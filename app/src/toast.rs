//! The window's toasts — toast.svelte.js and Toasts.svelte, drawn as 0.2.x
//! drew them: one at a time (a new one replaces it), bottom centre, as wide
//! as its words up to `panel-lg` (and the window less `space-md` a side),
//! **its words wrapping** onto more lines (libewe's toast keeps one line and
//! ends it in "…" — libewe ask 9), `**name**` in weight 600, the glyph in
//! the toast's tone, an action, the divider, a small ghost ×, and the 2 px
//! `accent` timer line that runs out along the bottom edge and pauses while
//! the pointer is over the toast. 4 s, 8 s for a warning, an error or an
//! action (`cx.rs`). It rises and fades in over `dur-base` (none with
//! Reduce motion) and goes at once (Svelte's `{#key}` swaps it).
//!
//! The clock costs nothing while a toast waits: the timer line draws itself
//! on the clock (`ewe::motion::timeline`); the window gets one tick when the
//! toast runs out and frames only while it comes in. In a `--shot` the
//! toast is held as the reference holds it (its CSS animations off): there,
//! with its line full.

use std::time::{Duration, Instant};

use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::widget::{Operation, Tree};
use ewe::iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use ewe::iced::font::Weight;
use ewe::iced::widget::text::{Span, Wrapping};
use ewe::iced::widget::{
    button as iced_button, column, container, mouse_area, row, space, stack, text,
};
use ewe::iced::{Event, Pixels, Point, Rectangle, Size, Vector};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Container, Rgba, Text as TextClass};
use ewe::widget::icon_button;

use crate::app::Message;
use crate::parts::rich::glue;

/// What the toaster reports (`Message::Toast`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToastEvent {
    /// Time passed.
    Tick(Instant),
    /// The pointer entered or left the toast (pauses its timer).
    Hover(u64, bool),
    /// Its action was pressed.
    Action(u64),
    /// × was pressed.
    Close(u64),
}

/// One toast.
#[derive(Clone)]
pub struct Toast {
    pub words: String,
    pub glyph: &'static str,
    pub tone: Tone,
    pub action: Option<(String, Message)>,
    pub timeout: Duration,
}

/// The toast on screen.
struct Live {
    id: u64,
    toast: Toast,
    born: Instant,
    /// time shown so far, not counting while hovered
    shown: Duration,
    hovered: bool,
}

/// The window's toasts: at most one.
pub struct Toasts {
    live: Option<Live>,
    next: u64,
    now: Instant,
    /// `--shot`: held as the reference holds it (no timer, no motion)
    held: bool,
}

impl Default for Toasts {
    fn default() -> Self {
        Toasts {
            live: None,
            next: 0,
            now: Instant::now(),
            held: false,
        }
    }
}

impl std::fmt::Debug for Toasts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Toasts")
            .field("showing", &self.live.as_ref().map(|l| l.id))
            .finish()
    }
}

impl Toasts {
    pub fn new() -> Self {
        Self::default()
    }

    /// Hold every toast as a still picture (the `--shot` scenes).
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    /// Show `toast` in place of the one showing.
    pub fn push(&mut self, toast: Toast) -> u64 {
        let now = Instant::now();
        self.advance(now);
        self.next += 1;
        self.live = Some(Live {
            id: self.next,
            toast,
            born: now,
            shown: Duration::ZERO,
            hovered: false,
        });
        self.next
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_none()
    }

    /// The words showing (tests).
    pub fn words(&self) -> Option<&str> {
        self.live.as_ref().map(|l| l.toast.words.as_str())
    }

    /// Handle an event; the action's message when it was pressed.
    pub fn update(&mut self, event: ToastEvent) -> Option<Message> {
        let now = match event {
            ToastEvent::Tick(at) => at,
            _ => Instant::now(),
        };
        self.advance(now);
        let out = match event {
            ToastEvent::Tick(_) => None,
            ToastEvent::Hover(id, on) => {
                if let Some(l) = self.live.as_mut().filter(|l| l.id == id) {
                    l.hovered = on;
                }
                None
            }
            ToastEvent::Action(id) => {
                let m = self
                    .live
                    .as_ref()
                    .filter(|l| l.id == id)
                    .and_then(|l| l.toast.action.as_ref())
                    .map(|(_, m)| m.clone());
                if m.is_some() {
                    self.live = None;
                }
                m
            }
            ToastEvent::Close(id) => {
                if self.live.as_ref().is_some_and(|l| l.id == id) {
                    self.live = None;
                }
                None
            }
        };
        self.settle();
        out
    }

    fn advance(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.now);
        self.now = self.now.max(now);
        if let Some(l) = self.live.as_mut()
            && !l.hovered
            && !self.held
        {
            l.shown += dt;
        }
    }

    /// The toast whose time is up goes.
    fn settle(&mut self) {
        if self
            .live
            .as_ref()
            .is_some_and(|l| !self.held && l.shown >= l.toast.timeout)
        {
            self.live = None;
        }
    }

    /// Frames while the toast comes in; one tick when it runs out; nothing
    /// while it waits on a hover (or is held).
    pub fn subscription(&self) -> Subscription<ToastEvent> {
        let Some(l) = &self.live else {
            return Subscription::none();
        };
        if self.held {
            return Subscription::none();
        }
        let base = ewe::theme::tokens().motion.base();
        if self.now.saturating_duration_since(l.born) < base {
            return ewe::motion::frames(true).map(ToastEvent::Tick);
        }
        if l.hovered {
            return Subscription::none();
        }
        let left = l
            .toast
            .timeout
            .saturating_sub(l.shown)
            .max(Duration::from_millis(1)); // ewe-lint: allow — a timer floor, not a design duration
        ewe::iced::time::every(left).map(ToastEvent::Tick)
    }

    /// The toast, bottom centre, at most `max_width` wide; nothing when none.
    pub fn view<'a>(
        &'a self,
        max_width: f32,
        on_event: impl Fn(ToastEvent) -> Message + 'a,
    ) -> Option<Element<'a, Message>> {
        let l = self.live.as_ref()?;
        let m = ewe::theme::tokens().motion;
        let p = if self.held {
            1.0
        } else {
            let d = m.base();
            if d.is_zero() {
                1.0
            } else {
                m.ease_base.apply(
                    self.now.saturating_duration_since(l.born).as_secs_f32() / d.as_secs_f32(),
                )
            }
        };
        let offset = m.slide_offset;
        let dy = offset * (1.0 - p);
        let line = if self.held {
            Line::Still(1.0)
        } else if l.hovered {
            Line::Still(1.0 - l.shown.as_secs_f32() / l.toast.timeout.as_secs_f32().max(0.001))
        } else {
            let start = self.now.checked_sub(l.shown).unwrap_or(self.now);
            Line::Running {
                start,
                end: start + l.toast.timeout,
            }
        };
        let action = l
            .toast
            .action
            .as_ref()
            .map(|_| on_event(ToastEvent::Action(l.id)));
        let close = on_event(ToastEvent::Close(l.id));
        let card = card(&l.toast, p, line, action, close, max_width);
        let slot = container(card).padding(Padding {
            top: dy,
            bottom: offset - dy,
            ..Padding::ZERO
        });
        Some(
            mouse_area(slot)
                .on_enter(on_event(ToastEvent::Hover(l.id, true)))
                .on_exit(on_event(ToastEvent::Hover(l.id, false)))
                .into(),
        )
    }
}

/// The 2 px timer line: still at a fraction left, or running out.
#[derive(Debug, Clone, Copy)]
enum Line {
    Still(f32),
    Running { start: Instant, end: Instant },
}

/// `words` as spans: `**name**` in weight 600, the rest regular, glued
/// where a face changes inside a word.
fn spans<'a>(words: &str, ink: Rgba) -> Vec<Span<'a, (), ewe::iced::Font>> {
    let colour = ewe::theme::color(ink);
    let list = words
        .split("**")
        .enumerate()
        .filter(|(_, part)| !part.is_empty())
        .map(|(i, part)| {
            let w = if i % 2 == 1 {
                Weight::Semibold
            } else {
                Weight::Normal
            };
            Span::new(part.to_string())
                .font(ewe::font::sans(w))
                .color(colour)
        })
        .collect();
    glue(list)
}

/// `.ewe-toast`: `surface-overlay`, a 1px `border-subtle` edge, `rounded`,
/// `shadow-float`, at least `control-xl` tall; 4 px padding (12 on the
/// left) inside the edge; the glyph, the words (wrapping), the action, the
/// divider, ×; the timer line along the bottom inside the edge.
fn card<'a>(
    t: &Toast,
    alpha: f32,
    line: Line,
    on_action: Option<Message>,
    on_close: Message,
    max_width: f32,
) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let sh = &tk.shape;
    let c = &tk.color;
    let fade = move |x: Rgba| x.with_alpha(x.a * alpha);
    let tint = match t.tone {
        Tone::Success | Tone::Warning | Tone::Danger => t.tone.strong(c),
        _ => c.text_secondary,
    };
    let words = ewe::widget::rich_text(spans(&t.words, fade(c.text_primary)))
        .size(s.font_md)
        .line_height(Pixels(s.line_md))
        .wrapping(Wrapping::Word)
        .width(Length::Fill);
    let mut r = row![
        icon(t.glyph)
            .px(s.icon_md)
            .class(TextClass::Role(fade(tint))),
        container(words)
            .padding(Padding::from([s.space_xs, 0.0]))
            .width(Length::Fill),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    if let (Some((label, _)), Some(m)) = (&t.action, on_action) {
        let label = text(label.clone())
            .size(s.font_md)
            .line_height(Pixels(s.line_md))
            .font(ewe::font::sans(Weight::Semibold))
            .wrapping(Wrapping::None);
        r = r.push(
            iced_button(container(label).center_y(Length::Fill))
                .height(s.control_lg)
                .padding(Padding::from([0.0, s.space_s]))
                .class(BtnClass::custom(move |th: &Theme, status| {
                    let k = th.tokens();
                    let cc = &k.color;
                    let fill = match status {
                        ewe::iced::widget::button::Status::Hovered => Some(cc.surface_hover),
                        ewe::iced::widget::button::Status::Pressed => Some(cc.surface_pressed),
                        _ => None,
                    };
                    ewe::iced::widget::button::Style {
                        background: fill.map(|f| ewe::theme::bg(fade(f))),
                        text_color: ewe::theme::color(fade(cc.accent_text)),
                        border: ewe::theme::rounded(k.shape.primary),
                        ..Default::default()
                    }
                }))
                .on_press(m),
        );
    }
    // `.ewe-toast__sep`: always, before ×
    r = r.push(
        container(space().width(sh.border_1).height(s.icon_md))
            .class(Container::fill(fade(c.border_subtle))),
    );
    r = r.push(
        icon_button("x", "Close")
            .size(ControlSize::Sm)
            .on_press(on_close),
    );
    // at least `control-xl` tall (the edge included): a strut beside it
    let r = row![
        space().height(s.control_xl - 2.0 * (s.space_xs + sh.border_1)),
        r
    ]
    .align_y(Alignment::Center);
    let card = container(r)
        .padding(Padding {
            top: s.space_xs + sh.border_1,
            right: s.space_xs + sh.border_1,
            bottom: s.space_xs + sh.border_1,
            left: s.space_s + s.space_xs + sh.border_1,
        })
        .width(Length::Fill)
        .class(Container::custom(move |th: &Theme| {
            let mut st = <Theme as container::Catalog>::style(th, &Container::Toast);
            st.background = st.background.map(|b| match b {
                ewe::iced::Background::Color(col) => {
                    ewe::iced::Background::Color(col.scale_alpha(alpha))
                }
                other => other,
            });
            st.border.color = st.border.color.scale_alpha(alpha);
            st.shadow.color = st.shadow.color.scale_alpha(alpha);
            st
        }));
    // the timer line: inside the edge, along the bottom
    let draw = move |frame: &mut ewe::iced::widget::canvas::Frame, th: &Theme, left: f32| {
        let a = th.colors().accent;
        let w = frame.width() * left.clamp(0.0, 1.0);
        frame.fill_rectangle(
            Point::ORIGIN,
            Size::new(w, frame.height()),
            ewe::theme::color(fade(a)),
        );
    };
    let canvas = match line {
        Line::Still(p) => ewe::motion::still_at(p, draw),
        Line::Running { start, end } => {
            ewe::motion::timeline(start, end, move |f, th, v| draw(f, th, 1.0 - v))
        }
    };
    let timer = container(column![
        space().height(Length::Fill),
        canvas.width(Length::Fill).height(sh.border_2)
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(Padding {
        top: 0.0,
        right: sh.border_1,
        bottom: sh.border_1,
        left: sh.border_1,
    });
    Element::new(MaxContent {
        content: stack![card, timer].into(),
        max_width,
    })
}

/// `width: max-content; max-width: …`: its content as wide as it wants to
/// be, at most `max_width` — measured with `Fill` taken as intrinsic, then
/// laid out again at that width (the words wrap only past it). iced's flex
/// row would give a Fill text everything and the × nothing.
struct MaxContent<'a> {
    content: Element<'a, Message>,
    max_width: f32,
}

impl ewe::iced::advanced::Widget<Message, Theme, ewe::Renderer> for MaxContent<'_> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &ewe::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max_w = limits.max().width.min(self.max_width);
        let max_h = limits.max().height;
        let measure =
            layout::Limits::new(Size::ZERO, Size::new(max_w, max_h)).width(Length::Shrink);
        let natural = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &measure)
            .size()
            .width;
        // whole pixels: a hair less would wrap the last word
        let w = natural.ceil().min(max_w);
        let fit = layout::Limits::new(Size::new(w, 0.0), Size::new(w, max_h));
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &fit);
        layout::Node::with_children(child.size(), vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &ewe::Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(l) = layout.children().next() {
            self.content
                .as_widget_mut()
                .operate(&mut tree.children[0], l, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &ewe::Renderer,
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
        renderer: &mut ewe::Renderer,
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
        renderer: &ewe::Renderer,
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

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &ewe::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, ewe::Renderer>> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(words: &str, timeout: u64) -> Toast {
        Toast {
            words: words.into(),
            glyph: "info",
            tone: Tone::Info,
            action: None,
            timeout: Duration::from_millis(timeout),
        }
    }

    #[test]
    fn one_at_a_time_it_times_out_and_a_hover_pauses_it() {
        let mut ts = Toasts::new();
        let t0 = Instant::now();
        ts.now = t0;
        let a = ts.push(toast("Copied", 4000));
        let b = ts.push(toast("Copied again", 4000));
        assert_ne!(a, b);
        assert_eq!(ts.words(), Some("Copied again"));
        ts.update(ToastEvent::Hover(b, true));
        ts.update(ToastEvent::Tick(t0 + Duration::from_secs(10)));
        assert!(!ts.is_empty(), "paused while hovered");
        ts.update(ToastEvent::Hover(b, false));
        ts.update(ToastEvent::Tick(t0 + Duration::from_secs(30)));
        assert!(ts.is_empty(), "its 4 s ran out");
        // held (a --shot): it stays
        ts.hold(true);
        let c = ts.push(toast("Held", 4000));
        ts.update(ToastEvent::Tick(t0 + Duration::from_secs(60)));
        assert_eq!(ts.words(), Some("Held"));
        ts.update(ToastEvent::Close(c));
        assert!(ts.is_empty());
    }

    #[test]
    fn a_name_in_weight_600() {
        let s = spans(
            "Ping sent to **Pixel 9**",
            ewe::theme::tokens().color.text_primary,
        );
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].text, "Pixel 9");
        assert_eq!(s[1].font.map(|f| f.weight), Some(Weight::Semibold));
    }
}
