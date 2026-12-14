//! Files (`src/lib/screens/Files.svelte`, and App.svelte's drop veil): both
//! directions. Send — drop files anywhere on the window or pick them, or hand
//! over a line of text or a link. Browse — the phone's storage opens in ewe
//! Files like any folder (a mount can take 45 s: Open is busy meanwhile).
//! Received — what the phone sent while this window was open, one click from
//! opening.
//!
//! **The drop veil** ("Drop to send to {phone}"): the whole window is a
//! libewe `drop_target` inside its `drag_area` (app.rs: [`window_target`],
//! under the shell where it is never seen, and the veil's own over the
//! pane), so a system drag anywhere over it — the rail too — is answered
//! "take it" and its drop reaches `store::files::Msg::Dropped`. libewe's
//! `drag_area` has no "a drag is over the window" message (libewe ask 6),
//! so the veil is drawn by a widget of its own ([`Gate`]) that reads
//! `ewe::transfer::hovering` on each frame — the runtime redraws after
//! every transfer event — and draws nothing otherwise (it takes no pointer,
//! so the page under it works as before). It covers the pane only, while
//! the drag is anywhere over the window, as App.svelte's did.

use ewe::focus::{Ring, focusable};
use ewe::iced::advanced::layout::{self, Layout};
use ewe::iced::advanced::widget::{Tree, Widget};
use ewe::iced::advanced::{mouse, renderer};
use ewe::iced::widget::canvas::{self, Frame, Geometry, LineCap, LineDash, LineJoin, Path, Stroke};
use ewe::iced::widget::{button as iced_button, column, container, row, space, stack, text};
use ewe::iced::{Event, Pixels, Point, Rectangle, Size, border, font::Weight};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Container as ContainerClass, Text as TextClass, bg, outline};
use ewe::widget::{button, drop_target, inline_alert, text_field};
use serde_json::Value;

use crate::app::Message;
use crate::cx::Cx;
use crate::demo::Demo;
use crate::format::{base_name, when};
use crate::pages::{Layers, PageMsg};
use crate::parts::{self, group, row_of};
use crate::store::StoreMsg;
use crate::store::files::{self, Received};

#[derive(Default)]
pub struct State {
    /// the line of text or the link to send
    pub text: String,
    /// sending it
    pub busy: bool,
}

/// Privacy: the line of text or the link being typed never reaches a `{:?}`.
impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("busy", &self.busy)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub enum Msg {
    Text(String),
    /// Send the line (Enter or the button).
    Submit,
    TextSent {
        shown: u64,
        r: Result<String, String>,
    },
    /// Received → Open (`reveal`: Show in folder).
    OpenFile {
        path: String,
        reveal: bool,
    },
    FileOpened(Result<(), String>),
}

/// Privacy: the words typed and the paths opened never reach a log.
impl std::fmt::Debug for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Msg::Text(_) => f.write_str("Text"),
            Msg::Submit => f.write_str("Submit"),
            Msg::TextSent { shown, r } => f
                .debug_struct("TextSent")
                .field("shown", shown)
                .field("ok", &r.is_ok())
                .finish(),
            Msg::OpenFile { reveal, .. } => f
                .debug_struct("OpenFile")
                .field("reveal", reveal)
                .finish_non_exhaustive(),
            Msg::FileOpened(r) => f.debug_tuple("FileOpened").field(&r.is_ok()).finish(),
        }
    }
}

fn m(msg: Msg) -> Message {
    Message::Page(PageMsg::Files(msg))
}

fn store(msg: files::Msg) -> Message {
    Message::Store(StoreMsg::Files(msg))
}

/// `/^https?:\/\/\S+$/` on the trimmed line.
pub fn is_link(text: &str) -> bool {
    let t = text.trim();
    let rest = t
        .strip_prefix("https://")
        .or_else(|| t.strip_prefix("http://"));
    rest.is_some_and(|r| !r.is_empty() && !r.chars().any(char::is_whitespace))
}

/// The folder a received file is in (`path.replace(/\/[^/]*$/, "")`).
fn folder(path: &str) -> &str {
    path.rfind('/').map_or(path, |i| &path[..i])
}

pub fn open(_st: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn follow(_st: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Text(t) => {
            st.text = t;
            Task::none()
        }
        Msg::Submit => {
            if st.text.trim().is_empty() || st.busy || !cx.store.usable() {
                return Task::none();
            }
            st.busy = true;
            let api = cx.api.clone();
            let device = cx.device_id();
            let text = st.text.clone();
            let shown = cx.shown;
            Task::perform(
                async move { api.share_text(&device, &text).await },
                move |r| m(Msg::TextSent { shown, r }),
            )
        }
        Msg::TextSent { shown, r } => {
            let ok = files::text_sent(cx, &r);
            // the page shown again since starts over: nothing to clear
            if shown == cx.shown {
                st.busy = false;
                if ok {
                    st.text.clear();
                }
            }
            Task::none()
        }
        Msg::OpenFile { path, reveal } => {
            let api = cx.api.clone();
            Task::perform(async move { api.open_file(&path, reveal).await }, |r| {
                m(Msg::FileOpened(r))
            })
        }
        Msg::FileOpened(Ok(())) => Task::none(),
        Msg::FileOpened(Err(e)) => {
            cx.fail(&e, "Couldn’t open that file.");
            Task::none()
        }
    }
}

pub fn view<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let on = cx.store.usable();
    let name = cx.store.phone_name("the phone");
    let mut blocks: Vec<Element<'a, Message>> = vec![parts::header(
        "Files",
        format!("Move things between this computer and {name}."),
        None,
    )];
    let mut first = true;
    let mut take_first = || std::mem::replace(&mut first, false);

    if cx.store.can(&["share"]) || !on {
        let link = is_link(&st.text);
        let field = text_field("Text or a link", st.text.clone())
            .icon(if link { "link" } else { "clipboard-copy" })
            .on_input(|v| m(Msg::Text(v)))
            .on_submit(m(Msg::Submit))
            .disabled(!on)
            .width(Length::Fill);
        let can = on && !st.text.trim().is_empty() && !st.busy;
        let send = button(if link {
            "Open on the phone"
        } else {
            "Send to its clipboard"
        })
        .on_press_maybe(can.then(|| m(Msg::Submit)));
        blocks.push(
            group("Send to the phone")
                .first(take_first())
                .block(dropzone(on))
                .block(
                    row![field, send]
                        .spacing(s.space_s)
                        .align_y(Alignment::Center),
                )
                .view(),
        );
    }

    if cx.store.can(&["sftp"]) || !on {
        let st = &cx.store.files.storage;
        let desc = if st.busy {
            "Connecting to the phone…"
        } else if st.mounted {
            "Connected. It shows in ewe Files like any folder."
        } else {
            "Opens its photos, downloads and documents in ewe Files."
        };
        let mut r = row_of(format!("Browse {name}"))
            .tile("folder-open")
            .desc(desc);
        if st.mounted {
            r =
                r.trail(button("Disconnect").ghost().on_press_maybe(
                    (on && !cx.store.files.closing).then(|| store(files::Msg::Close)),
                ));
        }
        r = r.trail(if st.busy {
            parts::busy_button("Open", parts::Paint::Secondary, ControlSize::Md)
        } else {
            button("Open")
                .on_press_maybe((on && st.sshfs).then(|| store(files::Msg::Open)))
                .into()
        });
        let mut g = group("The phone’s storage")
            .first(take_first())
            .rows(vec![r.view()]);
        if !st.sshfs {
            g = g.block(
                inline_alert(Tone::Warning, "Browsing needs sshfs").description(
                    "Install sshfs with Komble, then open this page again. Sending files works without it.",
                ),
            );
        }
        blocks.push(g.view());
    }

    let received = &cx.store.files.received;
    let g = group("Received").first(take_first());
    blocks.push(
        if received.is_empty() {
            g.block(parts::well(vec![parts::empty(
                "download",
                "Nothing received yet",
                "Share something to this computer from the phone and it shows up here.",
                None,
                true,
            )]))
        } else {
            g.rows(received.iter().map(|f| received_row(cx, f)).collect())
        }
        .view(),
    );
    parts::page(false, blocks)
}

fn received_row<'a>(cx: &'a Cx, f: &'a Received) -> Element<'a, Message> {
    let open = |reveal| {
        m(Msg::OpenFile {
            path: f.path.clone(),
            reveal,
        })
    };
    row_of(base_name(&f.path))
        .plain()
        .tile("file")
        .desc(format!(
            "{} · {}",
            when(f.at, cx.store.now, &cx.clock),
            folder(&f.path)
        ))
        .trail(
            button("Show in folder")
                .ghost()
                .size(ControlSize::Sm)
                .on_press(open(true)),
        )
        .trail(button("Open").size(ControlSize::Sm).on_press(open(false)))
        .view()
}

/// `.ewe-drop.dropzone`: a button that is the drop zone — the picker on a
/// click (`chooseAndSendFiles`); dropping works anywhere on the window.
fn dropzone<'a>(on: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let words = |w: &'a str, size: f32, line: f32, strong: bool, class: TextClass| {
        text(w)
            .size(size)
            .line_height(Pixels(line))
            .font(if strong {
                ewe::font::sans(Weight::Medium)
            } else {
                ewe::font::SANS
            })
            .align_x(Alignment::Center)
            .class(class)
    };
    let (title, hint) = if on {
        (TextClass::Primary, TextClass::Muted)
    } else {
        (TextClass::Disabled, TextClass::Disabled)
    };
    let col = column![
        container(icon("upload").px(s.icon_xl).class(TextClass::Muted)).padding(Padding {
            bottom: s.space_xs,
            ..Padding::ZERO
        }),
        words(
            "Drop files here, or choose them…",
            s.font_md,
            s.line_md,
            true,
            title
        ),
        words(
            "Dropping them anywhere on this window works too.",
            s.font_xs,
            s.line_xs,
            false,
            hint
        ),
    ]
    .spacing(s.space_xs)
    .align_x(Alignment::Center)
    .width(Length::Fill);
    let pad = s.space_md;
    // at least 3 × control-2xl tall: a strut beside the words
    let content = container(
        row![
            space()
                .width(parts::STRUT)
                .height(3.0 * s.control_2xl - 2.0 * pad),
            col
        ]
        .align_y(Alignment::Center),
    )
    .padding(pad)
    .width(Length::Fill);
    let frame = canvas::Canvas::new(ZoneFrame)
        .width(Length::Fill)
        .height(Length::Fill);
    let zone = stack![content].push_under(frame);
    let press = on.then(|| store(files::Msg::Pick));
    let b = iced_button(zone)
        .padding(0)
        .width(Length::Fill)
        .class(BtnClass::custom(|th: &Theme, _| {
            ewe::iced::widget::button::Style {
                background: None,
                text_color: ewe::theme::color(th.tokens().color.text_secondary),
                ..Default::default()
            }
        }))
        .on_press_maybe(press.clone());
    focusable(b)
        .on_activate_maybe(press)
        .ring(Ring::Outside)
        .radius(t.shape.rounded)
        .into()
}

/// `.ewe-drop`'s fill and dashed edge (a container draws no dashes):
/// `surface-sunken`, 1px `border-strong`, `text-muted` under the pointer.
struct ZoneFrame;

impl canvas::Program<Message, Theme> for ZoneFrame {
    type State = bool;

    fn update(
        &self,
        hovered: &mut bool,
        _event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let over = cursor.is_over(bounds);
        (over != *hovered).then(|| {
            *hovered = over;
            canvas::Action::request_redraw()
        })
    }

    fn draw(
        &self,
        hovered: &bool,
        renderer: &ewe::iced::Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let t = theme.tokens();
        let c = &t.color;
        let w = t.shape.border_1;
        let mut frame = Frame::new(renderer, bounds.size());
        // the stroke is centred on the path: inset by half its width
        let path = Path::rounded_rectangle(
            Point::new(w / 2.0, w / 2.0),
            Size::new(bounds.width - w, bounds.height - w),
            border::radius(t.shape.rounded - w / 2.0),
        );
        frame.fill(&path, ewe::theme::color(c.surface_sunken));
        let dash = [t.size.space_xs, t.size.space_xs];
        frame.stroke(
            &path,
            Stroke {
                style: canvas::Style::Solid(ewe::theme::color(if *hovered {
                    c.text_muted
                } else {
                    c.border_strong
                })),
                width: w,
                line_cap: LineCap::Butt,
                line_join: LineJoin::Miter,
                line_dash: LineDash {
                    segments: &dash,
                    offset: 0,
                },
            },
        );
        vec![frame.into_geometry()]
    }
}

pub fn layers<'a>(_st: &'a State, _cx: &'a Cx) -> Layers<'a> {
    Layers::default()
}

pub fn subscription(_st: &State, _cx: &Cx) -> Subscription<Message> {
    Subscription::none()
}

pub fn scene(st: &mut State, cx: &mut Cx, scene: &str) -> Task<Message> {
    let typed = |st: &mut State, cx: &mut Cx, words: &str| update(st, cx, Msg::Text(words.into()));
    match scene {
        "files-text" => typed(st, cx, "Shopping list: bread, cheese, tomatoes"),
        "files-link" => typed(st, cx, "https://example.org/lake/album"),
        "files-text-sent" => {
            let t = typed(st, cx, "Shopping list: bread, cheese, tomatoes");
            Task::batch([t, update(st, cx, Msg::Submit)])
        }
        "files-sent" => Task::done(store(files::Msg::Pick)),
        "files-connecting" | "files-open-error" => Task::done(store(files::Msg::Open)),
        // not a reference scene (the mock could raise no drag): the veil as a
        // drag over the pane's middle draws it, for a look at it
        "files-veil" => ewe::iced::window::latest().map(|id| {
            if let Some(id) = id {
                ewe::transfer::simulate_hover(
                    id,
                    ewe::iced::Point::new(300.0, 350.0), // ewe-lint: allow — a point in the pane at every width
                    vec![ewe::transfer::URI_LIST.into()],
                );
            }
            Message::Nothing
        }),
        _ => Task::none(),
    }
}

pub fn demo(_d: &Demo, _cmd: &str, _args: &Value) -> Option<Result<Value, String>> {
    None
}

pub fn demo_scene(d: &mut Demo, scene: &str) {
    match scene {
        "files-connecting" => d.hang("storage_open"),
        "files-mounted" => {
            d.wraps
                .insert("storage_state".into(), serde_json::json!({ "mounted": true }));
        }
        "files-open-error" => d.fail(
            "storage_open",
            "Couldn’t open the phone’s storage. Unlock the phone and allow file access in KDE Connect.",
        ),
        "files-nosshfs" => d.query("nosshfs=1"),
        "files-empty" => d.query("scene=empty"),
        "files-away" => d.query("scene=away"),
        _ => {}
    }
}

/// App.svelte's drop veil ("Drop to send to {phone}") over the pane while
/// something is dragged over it — only while the phone in use is in reach
/// and takes files (`dropping`); otherwise there is no target and a drop is
/// refused.
pub fn veil<'a>(cx: &'a Cx) -> Option<Element<'a, Message>> {
    if !cx.store.usable() || !cx.store.can(&["share"]) {
        return None;
    }
    let t = ewe::theme::tokens();
    let s = &t.size;
    let name = cx.store.phone_name("the phone");
    // the pane's corners, inside its 1px edge
    let radius = (t.shape.rounded - t.shape.border_1).max(0.0);
    let words = column![
        container(icon("upload").px(s.icon_xl).class(TextClass::Accent)).padding(Padding {
            bottom: s.space_xs,
            ..Padding::ZERO
        }),
        text(format!("Drop to send to {name}"))
            .size(s.font_md)
            .line_height(Pixels(s.line_md))
            .font(ewe::font::sans(Weight::Medium))
            .align_x(Alignment::Center)
            .class(TextClass::Primary),
    ]
    .spacing(s.space_xs)
    .align_x(Alignment::Center);
    // `.ewe-drop.is-dragover`: `accent-subtle`, a solid `focus-ring` edge
    let zone = container(words)
        .padding(s.space_md)
        .center(Length::Fill)
        .class(ContainerClass::custom(|th: &Theme| {
            let tk = th.tokens();
            container::Style {
                background: Some(bg(tk.color.accent_subtle)),
                border: outline(tk.color.focus_ring, tk.shape.border_1, tk.shape.rounded),
                ..Default::default()
            }
        }));
    // `.dropveil`: the scrim over the pane, the zone `space-md` inside it
    let veil = container(zone)
        .padding(s.space_md)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(ContainerClass::custom(move |th: &Theme| {
            let tk = th.tokens();
            container::Style {
                background: Some(bg(tk.color.scrim)),
                border: ewe::theme::rounded(radius),
                ..Default::default()
            }
        }));
    Some(
        drop_target::<(), Message>(
            Gate {
                content: veil.into(),
            },
            (),
        )
        .radius(radius)
        .into(),
    )
}

/// The whole window as a drop target while the phone takes files: laid
/// under the shell (app.rs) and never drawn (its drop look would wash the
/// window), but a drag over the rail finds it, so a drop there goes to the
/// phone too. The same key as the veil's: a drag over either lights both,
/// so the pane shows the veil wherever the drag is.
pub fn window_target<'a>(cx: &Cx) -> Element<'a, Message> {
    let on = cx.store.usable() && cx.store.can(&["share"]);
    Unseen {
        content: drop_target::<(), Message>(space().width(Length::Fill).height(Length::Fill), ())
            .accept(on)
            .into(),
    }
    .into()
}

/// Lays out and is found like its content, and draws nothing.
struct Unseen<'a> {
    content: Element<'a, Message>,
}

impl Widget<Message, Theme, ewe::Renderer> for Unseen<'_> {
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
        renderer: &ewe::Renderer,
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
        renderer: &ewe::Renderer,
        operation: &mut dyn ewe::iced::advanced::widget::Operation,
    ) {
        if let Some(l) = layout.children().next() {
            self.content
                .as_widget_mut()
                .operate(&mut tree.children[0], l, renderer, operation);
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut ewe::Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}

impl<'a> From<Unseen<'a>> for Element<'a, Message> {
    fn from(u: Unseen<'a>) -> Self {
        Element::new(u)
    }
}

/// Draws its content only while a system drag is over the window, and
/// never takes the pointer: the page under it works as if it were not
/// there.
struct Gate<'a> {
    content: Element<'a, Message>,
}

/// A system drag is over the window (anywhere: the rail takes drops too).
fn dragging(_bounds: Rectangle) -> bool {
    ewe::transfer::hovering(None).is_some()
}

impl Widget<Message, Theme, ewe::Renderer> for Gate<'_> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &ewe::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }

    // no `update`: the runtime redraws after every transfer event (an enter,
    // each move, the leave, the drop), and `draw` reads where the drag is

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &ewe::Renderer,
        operation: &mut dyn ewe::iced::advanced::widget::Operation,
    ) {
        // its words are there (to a search, a screen reader) only while shown
        if !dragging(layout.bounds()) {
            return;
        }
        if let Some(l) = layout.children().next() {
            operation.traverse(&mut |op| {
                self.content
                    .as_widget_mut()
                    .operate(&mut tree.children[0], l, renderer, op);
            });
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
        if !dragging(layout.bounds()) {
            return;
        }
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
}

impl<'a> From<Gate<'a>> for Element<'a, Message> {
    fn from(g: Gate<'a>) -> Self {
        Element::new(g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_one_web_address_and_nothing_else() {
        assert!(is_link("https://example.org/lake/album"));
        assert!(is_link("  http://x.org  "));
        assert!(!is_link("https://"));
        assert!(!is_link("see https://x.org"));
        assert!(!is_link("https://x.org and more"));
        assert!(!is_link("Shopping list: bread, cheese, tomatoes"));
        assert!(!is_link("ftp://x.org"));
    }

    #[test]
    fn a_received_files_folder() {
        assert_eq!(
            folder("/home/you/Downloads/IMG_2041.jpg"),
            "/home/you/Downloads"
        );
        assert_eq!(folder("IMG_2041.jpg"), "IMG_2041.jpg");
    }
}
