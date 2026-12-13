//! The grammar every page is made of — app.css' page rules (`.scroll`,
//! `.page`, `.ewe-headerbar--page`, `.group`, `.ewe-section`, `.ewe-list`,
//! `.ewe-row--tall`, `.note`, `.center`) and the window's banners — built
//! from libewe components and tokens.
//!
//! - [`page`]: a scroll area with the page column in it: at most 720px of
//!   content (`page--wide`: two panels), 24px sides, 32px under, 8px between
//!   blocks; the header ([`header`]) is its first block and scrolls with it.
//! - [`group`]: an overline section header (an action at its far end) and a
//!   list well of rows 2px apart ([`well`]), or any blocks.
//! - [`Row`]: a lead (a glyph tile, an avatar, an app icon), the title and
//!   a line under it, the trail; 48px tall (`ewe-row--tall`), 32 plain.
//! - [`act`] / [`busy_button`]: a button the page turns off while its action
//!   runs, a small spinner before its words; [`alert`] with a body of its own
//!   (a list: [`bullets`]); [`with_spinner`].
//! - [`rich`]: words in more than one face (`<strong>`, `<code>`, a toast's
//!   `**name**`, links), glued where a face changes inside a word.
//! - [`face`]: Avatar.svelte (a contact's photo, initials, a person, people).
//! - [`pane`]: the two-pane grammar of Messages and Contacts.

use ewe::focus::{Ring, focusable};
use ewe::iced::widget::{
    Column, Row as IcedRow, button as iced_button, container, row, scrollable, space, text,
};
use ewe::iced::{Pixels, widget::Id};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Container, Text as TextClass};
use ewe::typography::apply;
use ewe::widget::{SpinnerTone, ellipsis, empty_state, spinner};

use crate::app::Message;
use crate::pic::Pic;
use crate::style;

pub mod face;
pub mod pane;
pub mod rich;

/// iced has no min-height: a row's minimum height is a strut this wide
/// beside its content (iced_widget 0.14 drops a spacer with a zero side).
pub const STRUT: f32 = 1.0; // ewe-lint: allow — the narrowest spacer iced keeps

/// The page's scroll area (scenes scroll it).
pub fn page_scroll_id() -> Id {
    Id::new("page-scroll")
}

/// `.scroll > .page`: the page column in a scroll area.
pub fn page<'a>(wide: bool, blocks: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let side = s.space_md + s.space_s;
    // `.page { max-width: panel-lg + 5 × space-lg + 2 × side }`;
    // `.page--wide { max-width: 2 × panel-lg + 2 × side }` (border-box)
    let max = if wide {
        2.0 * s.panel_lg + 2.0 * side
    } else {
        s.panel_lg + 5.0 * s.space_lg + 2.0 * side
    };
    let col = Column::with_children(blocks)
        .spacing(s.space_s)
        .width(Length::Fill);
    let body = container(col)
        .padding(Padding {
            top: 0.0,
            right: side,
            bottom: s.space_lg,
            left: side,
        })
        .max_width(max);
    scrollable(body)
        .id(page_scroll_id())
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(s.space_xs)
                .scroller_width(s.space_xs)
                .margin(s.space_xxs),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// `.ewe-headerbar.ewe-headerbar--page`: the title (22/28 semibold) and a
/// line under it, the actions on the right at the foot; 16px over, 12 under.
pub fn header<'a>(
    title: impl Into<String>,
    subtitle: impl Into<String>,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut titles = Column::new().width(Length::Fill);
    titles = titles.push(
        ellipsis(title.into())
            .style(Type::H2)
            .class(TextClass::Primary)
            .width(Length::Fill),
    );
    let sub: String = subtitle.into();
    if !sub.is_empty() {
        titles = titles.push(styled(Type::Body, sub).class(TextClass::Secondary));
    }
    let mut line = row![titles].spacing(s.space_s).align_y(Alignment::End);
    if let Some(a) = action {
        line = line.push(a);
    }
    container(line)
        .padding(Padding {
            top: s.space_md,
            right: 0.0,
            bottom: s.space_s + s.space_xs,
            left: 0.0,
        })
        .width(Length::Fill)
        .into()
}

/// A block of text in a type style.
pub fn styled<'a>(
    style: Type,
    words: impl text::IntoFragment<'a>,
) -> ewe::iced::widget::Text<'a, Theme> {
    apply(text(words), style)
}

/// `.group`: the section header and its well (or any blocks), 8px apart;
/// `first` when it follows the page header directly (no 8px over it).
pub struct Group<'a> {
    title: String,
    action: Option<Element<'a, Message>>,
    lead: Option<Element<'a, Message>>,
    blocks: Vec<Element<'a, Message>>,
    first: bool,
}

pub fn group<'a>(title: impl Into<String>) -> Group<'a> {
    Group {
        title: title.into(),
        action: None,
        lead: None,
        blocks: Vec::new(),
        first: false,
    }
}

impl<'a> Group<'a> {
    /// The header's one action, at its far end (a ghost sm button).
    pub fn action(mut self, e: impl Into<Element<'a, Message>>) -> Self {
        self.action = Some(e.into());
        self
    }
    /// A glyph or picture before the title (Notifications' app icon).
    pub fn lead(mut self, e: impl Into<Element<'a, Message>>) -> Self {
        self.lead = Some(e.into());
        self
    }
    pub fn first(mut self, first: bool) -> Self {
        self.first = first;
        self
    }
    /// A well of these rows.
    pub fn rows(mut self, rows: Vec<Element<'a, Message>>) -> Self {
        self.blocks.push(well(rows));
        self
    }
    pub fn block(mut self, e: impl Into<Element<'a, Message>>) -> Self {
        self.blocks.push(e.into());
        self
    }

    pub fn view(self) -> Element<'a, Message> {
        let s = ewe::theme::tokens().size;
        let mut col = Column::new().spacing(s.space_s).width(Length::Fill);
        if !self.title.is_empty() || self.action.is_some() {
            col = col.push(section(self.title, self.lead, self.action));
        }
        for b in self.blocks {
            col = col.push(b);
        }
        // `.group { margin-top: space-md − space-s }`, none after the header
        let top = if self.first {
            0.0
        } else {
            s.space_md - s.space_s
        };
        container(col)
            .padding(Padding {
                top,
                ..Padding::ZERO
            })
            .width(Length::Fill)
            .into()
    }
}

/// `.ewe-section` with an overline title: at least 24px, the title and the
/// action at the foot (`align-items: flex-end`).
pub fn section<'a>(
    title: String,
    lead: Option<Element<'a, Message>>,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let mut t = row![].spacing(s.space_s).align_y(Alignment::Center);
    if let Some(l) = lead {
        t = t.push(l);
    }
    t = t.push(styled(Type::Overline, title).class(TextClass::Muted));
    let mut line = row![
        space().height(s.control_sm),
        container(t).width(Length::Fill)
    ]
    .spacing(0)
    .align_y(Alignment::End);
    if let Some(a) = action {
        line = line.push(a);
    }
    line.into()
}

/// `.ewe-list`: rows on `surface-overlay` (in the pane), padding 4 inside a
/// 1px edge, rows 2px apart (`.ewe-list > * + .ewe-row`), `rounded`.
pub fn well<'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    container(
        Column::with_children(rows)
            .spacing(s.space_xxs)
            .width(Length::Fill),
    )
    // CSS borders take room (border-box), iced's do not
    .padding(s.space_xs + t.shape.border_1)
    .width(Length::Fill)
    .class(Container::List)
    .into()
}

/// `.note`: a line of help under a group (`**strong**` and `` `code` ``
/// in it are drawn as such: [`rich::note`]).
pub fn note<'a>(words: impl Into<String>) -> Element<'a, Message> {
    let words: String = words.into();
    if rich::has_marks(&words) {
        return rich::note(&words);
    }
    let s = ewe::theme::tokens().size;
    container(styled(Type::Caption, words).class(TextClass::Muted))
        .padding(Padding::from([0.0, s.space_s]))
        .width(Length::Fill)
        .into()
}

/// What leads a row.
pub enum Lead<'a> {
    /// `.ewe-row__lead`: a 16px glyph in `text-secondary`.
    Icon(&'static str),
    /// `.ewe-row__lead--tile`: a 32px tile (`surface-hover`, `primary`
    /// corners) with a 16px glyph in `text-primary`.
    Tile(&'static str),
    /// Anything else: an avatar, an app icon, a cover.
    El(Element<'a, Message>),
}

/// One `.ewe-row`. Build with [`row_of`].
pub struct Row<'a> {
    title: Option<Element<'a, Message>>,
    title_text: String,
    strong: bool,
    desc: Vec<Element<'a, Message>>,
    lead: Option<Lead<'a>>,
    trail: Vec<Element<'a, Message>>,
    tall: bool,
    wrap: bool,
    selected: bool,
    dim: bool,
    top: bool,
    on_press: Option<Message>,
}

/// A row titled `title`, tall, its words wrapping (`.page .ewe-row__title`).
pub fn row_of<'a>(title: impl Into<String>) -> Row<'a> {
    Row {
        title: None,
        title_text: title.into(),
        strong: false,
        desc: Vec::new(),
        lead: None,
        trail: Vec::new(),
        tall: true,
        wrap: true,
        selected: false,
        dim: false,
        top: false,
        on_press: None,
    }
}

impl<'a> Row<'a> {
    /// The line under the title (`.ewe-row__desc`: 11/14 `text-muted`).
    pub fn desc(mut self, d: impl Into<String>) -> Self {
        let d: String = d.into();
        if !d.is_empty() {
            self.desc
                .push(self.line(d, Type::Caption, TextClass::Muted));
        }
        self
    }
    /// Any element under the title (a key in a sentence, a clamped text).
    pub fn desc_el(mut self, e: impl Into<Element<'a, Message>>) -> Self {
        self.desc.push(e.into());
        self
    }
    /// The title as any element (a row without one: `.note-row`).
    pub fn title_el(mut self, e: Option<Element<'a, Message>>) -> Self {
        self.title = e;
        self
    }
    /// `.is-strong`: semibold, `text-primary` (an unread thread).
    pub fn strong(mut self, s: bool) -> Self {
        self.strong = s;
        self
    }
    pub fn icon(mut self, name: &'static str) -> Self {
        self.lead = Some(Lead::Icon(name));
        self
    }
    pub fn tile(mut self, name: &'static str) -> Self {
        self.lead = Some(Lead::Tile(name));
        self
    }
    pub fn lead(mut self, e: impl Into<Element<'a, Message>>) -> Self {
        self.lead = Some(Lead::El(e.into()));
        self
    }
    pub fn trail(mut self, e: impl Into<Element<'a, Message>>) -> Self {
        self.trail.push(e.into());
        self
    }
    /// `.ewe-row` without `--tall`: 32px.
    pub fn plain(mut self) -> Self {
        self.tall = false;
        self
    }
    /// One line each, ending in "…" (`.page .rowbtn`).
    pub fn one_line(mut self) -> Self {
        self.wrap = false;
        self
    }
    /// `.is-selected`: `accent-subtle`.
    pub fn selected(mut self, s: bool) -> Self {
        self.selected = s;
        self
    }
    /// `.is-dim`: the words in `text-disabled`.
    pub fn dim(mut self, d: bool) -> Self {
        self.dim = d;
        self
    }
    /// `.note-row .ewe-row { align-items: flex-start }`.
    pub fn top(mut self, t: bool) -> Self {
        self.top = t;
        self
    }
    /// The whole row is one button (`.rowbtn`, `.ewe-row--interactive`).
    pub fn on_press(mut self, m: Message) -> Self {
        self.on_press = Some(m);
        self
    }

    fn line(&self, words: String, style: Type, class: TextClass) -> Element<'a, Message> {
        let class = if self.dim { TextClass::Disabled } else { class };
        if self.wrap {
            styled(style, words).class(class).width(Length::Fill).into()
        } else {
            ellipsis(words)
                .style(style)
                .class(class)
                .width(Length::Fill)
                .into()
        }
    }

    pub fn view(self) -> Element<'a, Message> {
        let t = ewe::theme::tokens();
        let s = &t.size;
        let min_h = if self.tall {
            s.control_2xl
        } else {
            s.control_lg
        };
        let pad_y = s.space_xs;
        let mut texts = Column::new().width(Length::Fill);
        let title = match self.title {
            Some(e) => Some(e),
            None if self.title_text.is_empty() => None,
            None => {
                let (style, class) = if self.strong {
                    (Type::BodyStrong, TextClass::Primary)
                } else {
                    (Type::Body, TextClass::Primary)
                };
                Some(self.line(self.title_text.clone(), style, class))
            }
        };
        if let Some(e) = title {
            texts = texts.push(e);
        }
        for d in self.desc {
            texts = texts.push(d);
        }
        let mut inner = IcedRow::new()
            .spacing(s.space_s + s.space_xs)
            .align_y(if self.top {
                Alignment::Start
            } else {
                Alignment::Center
            });
        if let Some(l) = self.lead {
            inner = inner.push(lead(l, self.selected));
        }
        inner = inner.push(texts);
        if !self.trail.is_empty() {
            inner = inner.push(
                IcedRow::with_children(self.trail)
                    .spacing(s.space_s)
                    .align_y(Alignment::Center),
            );
        }
        let line = row![space().height(min_h - 2.0 * pad_y), inner]
            .spacing(0)
            .align_y(if self.top {
                Alignment::Start
            } else {
                Alignment::Center
            });
        let pad = Padding::from([pad_y, s.space_s]);
        match self.on_press {
            Some(m) => {
                let b = iced_button(line)
                    .padding(pad)
                    .width(Length::Fill)
                    .class(BtnClass::Row {
                        selected: self.selected,
                    })
                    .on_press(m.clone());
                focusable(b)
                    .on_activate(m)
                    .ring(Ring::Inside)
                    .radius(t.shape.secondary)
                    .into()
            }
            None if self.selected => container(line)
                .padding(pad)
                .width(Length::Fill)
                .class(Container::Tile { accent: true })
                .into(),
            None => container(line).padding(pad).width(Length::Fill).into(),
        }
    }
}

fn lead<'a>(l: Lead<'a>, selected: bool) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    match l {
        Lead::Icon(n) => icon(n)
            .class(if selected {
                TextClass::Accent
            } else {
                TextClass::Secondary
            })
            .into(),
        Lead::Tile(n) => container(icon(n).class(if selected {
            TextClass::Accent
        } else {
            TextClass::Primary
        }))
        .center(s.control_lg)
        .class(Container::Tile { accent: false })
        .into(),
        Lead::El(e) => e,
    }
}

/// A row's trailing words (`.page .ewe-row__trail`: 12/16 `text-secondary`).
pub fn trail_text<'a>(words: impl Into<String>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    text(words.into())
        .size(s.font_s)
        .line_height(Pixels(s.line_s))
        .wrapping(text::Wrapping::None)
        .class(TextClass::Secondary)
        .into()
}

/// `.ewe-empty`: a glyph in a disc, a title, a line, at most one action.
pub fn empty<'a>(
    glyph: &'a str,
    title: impl Into<String>,
    desc: impl Into<String>,
    action: Option<Element<'a, Message>>,
    compact: bool,
) -> Element<'a, Message> {
    let mut e = empty_state(glyph, title).description(desc);
    if let Some(a) = action {
        e = e.action(a);
    }
    if compact {
        e = e.compact();
    }
    container(e).center_x(Length::Fill).into()
}

/// `.page > .ewe-empty`: an Empty that is a block of the page itself has
/// `space-lg` over it (app.css) — Apps, Notifications, Media, Screen.
pub fn page_empty<'a>(
    glyph: &'a str,
    title: impl Into<String>,
    desc: impl Into<String>,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(empty(glyph, title, desc, action, false))
        .padding(Padding {
            top: s.space_lg,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .into()
}

/// `.center`: the pane's one thing, in its middle (`text-secondary`).
pub fn center<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(content)
        .padding(s.space_md)
        .center(Length::Fill)
        .into()
}

/// A picture (a decoded `data:` URL) `side` px square, or `fallback`.
pub fn picture<'a>(
    pic: Option<&Pic>,
    side: f32,
    radius: f32,
    fallback: Element<'a, Message>,
) -> Element<'a, Message> {
    match pic {
        // a cover is cut square when it is decoded (`pic::decode_square`):
        // contained, nothing spills (tiny-skia ignores an image's clip)
        Some(Pic::Raster(h)) => ewe::iced::widget::image(h.clone())
            .width(side)
            .height(side)
            .content_fit(ewe::iced::ContentFit::Contain)
            .border_radius(radius)
            .into(),
        Some(Pic::Vector(h)) => ewe::iced::widget::svg(h.clone())
            .width(side)
            .height(side)
            .into(),
        None => fallback,
    }
}

/// `.cover--none`, `.ewe-row__lead--tile` and the like: a glyph in a
/// `surface-hover` square.
pub fn glyph_box<'a>(name: &'a str, side: f32, radius: f32) -> Element<'a, Message> {
    container(icon(name).class(TextClass::Muted))
        .center(side)
        .class(style::placeholder(radius))
        .into()
}

/// The variants a busy button is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Primary,
    Secondary,
}

/// A button the page turns off while its action runs (`disabled={busy}`, a
/// `.ewe-spinner--sm` before its words) — or, when it is not busy, the
/// button itself.
pub fn act<'a>(
    words: &'a str,
    paint: Paint,
    size: ControlSize,
    busy: bool,
    press: Option<Message>,
) -> Element<'a, Message> {
    if busy {
        return busy_button(words, paint, size);
    }
    let b = ewe::widget::button(words).size(size).on_press_maybe(press);
    match paint {
        Paint::Primary => b.primary().into(),
        Paint::Secondary => b.into(),
    }
}

/// The busy look of [`act`]: the variant's disabled look, a small spinner
/// (`--neutral` in a secondary button, `--on-accent` in a primary one), the
/// words. libewe's `loading` keeps a button's look at rest; 0.2.x showed it
/// off (Open while the storage mounts, Watch here while it moves, Mirror
/// screen while scrcpy starts, Pair, Connect).
pub fn busy_button<'a>(words: &'a str, paint: Paint, size: ControlSize) -> Element<'a, Message> {
    let m = size.button();
    let label = text(words)
        .size(m.font_size)
        .line_height(Pixels(m.line_height))
        .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
        .wrapping(text::Wrapping::None);
    let tone = match paint {
        Paint::Primary => SpinnerTone::OnAccent,
        Paint::Secondary => SpinnerTone::Neutral,
    };
    let content = row![spinner().size(IconSize::Sm).tone(tone), label]
        .spacing(m.gap)
        .align_y(Alignment::Center);
    // no on_press: the button's own disabled look
    iced_button(container(content).center_y(Length::Fill))
        .padding(Padding::from([0.0, m.padding_x]))
        .height(m.height)
        .class(match paint {
            Paint::Primary => BtnClass::Primary,
            Paint::Secondary => BtnClass::Secondary,
        })
        .into()
}

/// Inline: the words, then a small spinner after them.
pub fn with_spinner<'a>(words: Element<'a, Message>) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    IcedRow::new()
        .push(words)
        .push(spinner().size(IconSize::Sm).tone(SpinnerTone::Neutral))
        .spacing(s.space_xs)
        .align_y(Alignment::End)
        .into()
}

/// `.ewe-alert.ewe-alert--<tone>` with a body of its own: the glyph in the
/// tone, the title (medium, in the tone) and any blocks under it,
/// `space-xxs` apart (a list, two paragraphs — libewe's `inline_alert`
/// takes one line of description).
pub fn alert<'a>(
    tone: Tone,
    glyph: &'a str,
    title: impl Into<String>,
    body: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let bw = t.shape.border_1;
    let ink = TextClass::Tone(tone);
    let mut col = Column::new().spacing(s.space_xxs).width(Length::Fill);
    col = col.push(
        styled(Type::Body, title.into())
            .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
            .class(ink),
    );
    for b in body {
        col = col.push(b);
    }
    let glyph = container(icon(glyph).class(ink)).padding(Padding {
        top: bw,
        ..Padding::ZERO
    });
    // CSS borders take room (border-box); iced's do not
    container(row![glyph, col].spacing(s.space_s))
        .padding(Padding::from([s.space_s + bw, s.space_s + s.space_xs + bw]))
        .width(Length::Fill)
        .class(Container::Alert(tone))
        .into()
}

/// `.costs`: a disc before each item (`list-style: disc` in the list's
/// `space-md` of padding), the items `space-xxs` apart; the words marked
/// ([`rich::marked`]).
pub fn bullets<'a>(items: &[&str]) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    // the body's disc: 5 px, on the first line's middle
    let side = s.space_xs + t.shape.border_1;
    let pad = Padding {
        top: (s.line_md - side) / 2.0,
        left: s.space_xxs,
        ..Padding::ZERO
    };
    let rows = items.iter().map(|w| {
        let disc = container(space().width(side).height(side)).class(Container::custom(
            |th: &ewe::Theme| container::Style {
                background: Some(ewe::theme::bg(th.colors().text_primary)),
                border: ewe::iced::Border {
                    radius: th.tokens().shape.full.into(),
                    ..ewe::iced::Border::default()
                },
                ..container::Style::default()
            },
        ));
        row![
            container(disc).padding(pad).width(s.space_md),
            rich::marked(w, Type::Body, TextClass::Primary),
        ]
        .into()
    });
    Column::with_children(rows)
        .spacing(s.space_xxs)
        .width(Length::Fill)
        .into()
}
