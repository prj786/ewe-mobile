//! Apps (`src/lib/screens/Apps.svelte`): the phone's apps on this computer.
//! The list comes from ewe Mobile for Android (C1), is kept while the phone
//! is away (C2), and each app opens with one click — in the phone's screen
//! window here when the debugging link is up (C3′: it starts on the phone
//! and the mirror comes forward, or opens with it), on the phone otherwise;
//! the ⋯ menu offers both. A phone running the stock KDE Connect app sends
//! no list; with adb connected, scrcpy's list stands in (names only, so
//! letter tiles).
//!
//! While the page is shown its windows are looked at every 3 s. Opening it
//! only looks (the link, the windows): an app opens, the list is asked for
//! again, scrcpy lists, the launcher switch flips — each only when the
//! person says so.

pub mod flex;

use std::time::Duration;

use ewe::focus::{Ring, focusable};
use ewe::iced::font::Weight;
use ewe::iced::widget::{button as iced_button, column, container, mouse_area, row, stack, text};
use ewe::iced::{Pixels, widget::Id};
use ewe::prelude::*;
use ewe::theme::{Button as BtnClass, Container, Text as TextClass};
use ewe::widget::anchor::Placement;
use ewe::widget::{
    MenuAt, SpinnerTone, badge, button, ellipsis, icon_button, menu, menu_at, menu_item,
    search_field, spinner, switch,
};
use serde_json::Value;

use crate::app::Message;
use crate::cx::Cx;
use crate::demo::Demo;
use crate::pages::{Layers, PageMsg, Route};
use crate::parts::{self, group, row_of};
use crate::store::screen::{self as store, Apps, PhoneApp, SCREEN_CLASS};
use crate::store::{Private, StoreMsg, screen as screen_store};

/// The windows looked at while the page is shown.
const POLL_WINDOWS: Duration = Duration::from_secs(3); // ewe-lint: allow — Apps.svelte's 3 s

#[derive(Default)]
pub struct State {
    pub query: String,
    pub hide_sys: bool,
    /// the package being opened
    pub busy: String,
    pub refreshing: bool,
    /// the app whose ⋯ menu is open
    pub menu: Option<String>,
    /// the app the pointer is over (`.appcell:hover`)
    pub hover: Option<String>,
    /// the phone the page last looked at the link for
    pub looked_for: String,
}

/// Privacy: the search typed never reaches a `{:?}`.
impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("hide_sys", &self.hide_sys)
            .field("busy", &self.busy)
            .field("refreshing", &self.refreshing)
            .field("menu", &self.menu)
            .field("hover", &self.hover)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    Query(Private<String>),
    HideSys,
    /// An app, and where: auto | here | phone.
    Open(String, &'static str),
    Opened(u64),
    Menu(String),
    CloseMenu,
    Hover(String),
    Unhover(String),
    /// "Read the list again", its middle and its end.
    Refresh,
    RefreshMore(u64),
    Refreshed(u64),
    /// "List the apps with scrcpy instead".
    Scrcpy,
    /// "Try again" (the list could not be read).
    TryAgain,
    Stop,
    Launcher(bool),
    PollWindows,
    /// `--shot`: the scene's steps once the list and the link are read.
    Scene(String),
}

fn m(msg: Msg) -> Message {
    Message::Page(PageMsg::Apps(msg))
}

/// The ⋯ of an app (the menu's anchor).
fn more_id(package: &str) -> Id {
    Id::from(format!("app-more-{package}"))
}

/// The search field.
pub fn search_id() -> Id {
    Id::new("apps-search")
}

/// The look on the way in: the link and the windows (never the phone).
fn look(st: &mut State, cx: &mut Cx) -> Task<Message> {
    st.looked_for = cx.device_id();
    Task::batch([store::look_adb(cx), store::load_windows(cx)])
}

pub fn open(st: &mut State, cx: &mut Cx) -> Task<Message> {
    look(st, cx)
}

/// The link looked at for the phone in use once there is one (the boot
/// found it after the page opened, or another one was chosen).
pub fn follow(st: &mut State, cx: &mut Cx) -> Task<Message> {
    let device = cx.device_id();
    if !device.is_empty() && device != st.looked_for {
        return look(st, cx);
    }
    Task::none()
}

pub fn update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message> {
    let here = |shown: u64, cx: &Cx| shown == cx.shown;
    match msg {
        Msg::Query(Private(q)) => {
            st.query = q;
            Task::none()
        }
        Msg::HideSys => {
            st.hide_sys = !st.hide_sys;
            Task::none()
        }
        Msg::Open(package, place) => {
            st.menu = None;
            if !st.busy.is_empty() {
                return Task::none();
            }
            let Some(a) = cx
                .store
                .screen
                .apps
                .list
                .iter()
                .find(|a| a.package == package)
            else {
                return Task::none();
            };
            let name = a.name.clone();
            st.busy = package.clone();
            store::open_app(cx, &package, &name, place).chain(Task::done(m(Msg::Opened(cx.shown))))
        }
        Msg::Opened(shown) => {
            if here(shown, cx) {
                st.busy.clear();
            }
            Task::none()
        }
        Msg::Menu(p) => {
            st.menu = if st.menu.as_deref() == Some(p.as_str()) {
                None
            } else {
                Some(p)
            };
            Task::none()
        }
        Msg::CloseMenu => {
            st.menu = None;
            Task::none()
        }
        Msg::Hover(p) => {
            st.hover = Some(p);
            Task::none()
        }
        Msg::Unhover(p) => {
            if st.hover.as_deref() == Some(p.as_str()) {
                st.hover = None;
            }
            Task::none()
        }
        Msg::Refresh => {
            if st.refreshing {
                return Task::none();
            }
            st.refreshing = true;
            let shown = cx.shown;
            let first = if cx.store.screen.apps.fallback {
                store::load_scrcpy(cx, true)
            } else if cx.store.usable() && cx.store.screen.ewe_on_phone() {
                store::refresh_apps(cx)
            } else {
                Task::none()
            };
            first.chain(Task::done(m(Msg::RefreshMore(shown))))
        }
        Msg::RefreshMore(shown) => store::load_apps(cx).chain(Task::done(m(Msg::Refreshed(shown)))),
        Msg::Refreshed(shown) => {
            if here(shown, cx) {
                st.refreshing = false;
            }
            Task::none()
        }
        Msg::Scrcpy => store::load_scrcpy(cx, false),
        Msg::TryAgain => store::load_apps(cx),
        Msg::Stop => Task::done(Message::Store(StoreMsg::Screen(
            screen_store::Msg::StopWindow(SCREEN_CLASS.into()),
        ))),
        Msg::Launcher(on) => Task::done(Message::Store(StoreMsg::Screen(
            screen_store::Msg::SetLauncher(on),
        ))),
        Msg::PollWindows => store::load_windows(cx),
        Msg::Scene(name) => scene(st, cx, &name),
    }
}

/// lower-case, accents folded, so "whats" finds "WhatsApp" and "éle" finds
/// "Élève" (the page's `normalize("NFD")` and its marks dropped: the Latin
/// letters with marks, and any combining mark).
pub fn fold(s: &str) -> String {
    s.chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(base_letter)
        .collect::<String>()
        .to_lowercase()
}

/// A Latin letter with a mark, as its letter (what NFD leaves of it).
fn base_letter(c: char) -> char {
    const LATIN1: &str = "AAAAAA\u{c6}CEEEEIIII\u{d0}NOOOOO\u{d7}\u{d8}UUUUY\u{de}\u{df}aaaaaa\u{e6}ceeeeiiii\u{f0}nooooo\u{f7}\u{f8}uuuuy\u{fe}y";
    const EXT_A: &str = "AaAaAaCcCcCcCcDd\u{110}\u{111}EeEeEeEeEeGgGgGgGgHh\u{126}\u{127}IiIiIiIiI\u{131}\u{132}\u{133}JjKk\u{138}LlLlLl\u{13f}\u{140}\u{141}\u{142}NnNnNn\u{149}\u{14a}\u{14b}OoOoOo\u{152}\u{153}RrRrRrSsSsSsSsTtTt\u{166}\u{167}UuUuUuUuUuUuWwYyYZzZzZz\u{17f}";
    let n = c as u32;
    let pick = |table: &str, from: u32| table.chars().nth((n - from) as usize).unwrap_or(c);
    match n {
        0xC0..=0xFF => pick(LATIN1, 0xC0),
        0x100..=0x17F => pick(EXT_A, 0x100),
        _ => c,
    }
}

/// `filterApps(list, query)`: by name (every word must appear), or by
/// package when the query looks like one (has a dot). An empty query is
/// the whole list, as given.
pub fn filter_apps<'a>(list: &'a [PhoneApp], query: &str) -> Vec<&'a PhoneApp> {
    let q = fold(query);
    let q = q.trim();
    if q.is_empty() {
        return list.iter().collect();
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    list.iter()
        .filter(|a| {
            let name = fold(&a.name);
            let pkg = fold(&a.package);
            if q.contains('.') && pkg.contains(q) {
                return true;
            }
            words
                .iter()
                .all(|w| name.contains(w) || pkg.split('.').any(|part| part.starts_with(w)))
        })
        .collect()
}

/// `letterOf(name)`: the one letter a tile shows while an app has no icon
/// (the scrcpy list).
pub fn letter_of(name: &str) -> String {
    let s = name.trim();
    let Some(first) = s.chars().next() else {
        return "?".into();
    };
    if !first.is_alphanumeric() {
        return "#".into();
    }
    // Georgian has capitals (Mtavruli) nobody writes with: keep the letter
    let georgian = matches!(first as u32, 0x10A0..=0x10FF | 0x1C90..=0x1CBF | 0x2D00..=0x2D2F);
    if georgian {
        first.to_string()
    } else {
        first.to_uppercase().collect()
    }
}

/// `packageOf(internalId)`: the package in a notification's `internalId`
/// (`0|com.whatsapp|…`, the second `|` field), or "".
pub fn package_of(internal_id: &str) -> String {
    let p = internal_id.split('|').nth(1).unwrap_or("");
    let ok = (1..=255).contains(&p.len())
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
        && !p.starts_with('.')
        && !p.contains("..");
    if ok { p.to_string() } else { String::new() }
}

/// `readWhen(updated, now)`: "5 min ago"-style words for when the list was
/// read.
pub fn read_when(updated: i64, now: i64) -> String {
    if updated == 0 {
        return String::new();
    }
    let d = (now - updated).max(0) as f64;
    let round = |unit: f64| (d / unit).round() as i64;
    if d < 60_000.0 {
        "just now".into()
    } else if d < 3_600_000.0 {
        format!("{} min ago", round(60_000.0))
    } else if d < 86_400_000.0 {
        format!("{} h ago", round(3_600_000.0))
    } else {
        format!("{} days ago", round(86_400_000.0))
    }
}

pub fn view<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let d = cx.store.device();
    let name = d.map_or("the phone", |d| d.name.as_str());
    let on = cx.store.usable();
    let screen = &cx.store.screen;
    let adb_ready = screen.adb_ready();
    let apps = &screen.apps;
    let subtitle = if adb_ready {
        format!("An app you pick opens in {name}’s screen window on this computer.")
    } else {
        format!(
            "Open {name}’s apps on the phone from here — or in its screen window here, once the Screen page’s link is set up."
        )
    };
    let refresh: Element<'a, Message> = if st.refreshing {
        let side = ControlSize::Md.icon_button().0;
        container(spinner().size(IconSize::Sm).tone(SpinnerTone::Neutral))
            .center(side)
            .into()
    } else {
        icon_button("refresh-cw", "Read the list again")
            .on_press_maybe((on || apps.fallback).then(|| m(Msg::Refresh)))
            .into()
    };
    let mut blocks: Vec<Element<'a, Message>> =
        vec![parts::header("Apps", subtitle, Some(refresh))];

    if !d.is_some_and(|d| d.paired) {
        blocks.push(parts::empty(
            "layout-grid",
            "Link a phone first",
            "Its apps show here once it is paired under Devices.",
            None,
            false,
        ));
        return parts::page(true, blocks);
    }
    if !apps.ready {
        let words = if apps.fallback || apps.source == "scrcpy" {
            "Asking scrcpy for the apps — about twelve seconds…"
        } else {
            "Reading the apps…"
        };
        blocks.push(
            container(
                row![
                    spinner().size(IconSize::Sm),
                    text(words)
                        .size(s.font_md)
                        .line_height(Pixels(s.line_md))
                        .class(TextClass::Muted)
                ]
                .spacing(s.space_s)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([s.space_md, s.space_s]))
            .into(),
        );
        return parts::page(true, blocks);
    }
    let list = &apps.list;
    if !apps.error.is_empty() && list.is_empty() {
        blocks.push(parts::empty(
            "alert-circle",
            "Couldn’t read the apps",
            apps.error.clone(),
            Some(button("Try again").on_press(m(Msg::TryAgain)).into()),
            false,
        ));
        return parts::page(true, blocks);
    }
    if list.is_empty() && !on {
        blocks.push(parts::empty(
            "layout-grid",
            "Nothing read yet",
            "The phone’s apps arrive when it is in reach; after that they stay here while it is away.",
            None,
            false,
        ));
        return parts::page(true, blocks);
    }
    if list.is_empty() {
        let action = if adb_ready {
            button("List the apps with scrcpy instead").on_press(m(Msg::Scrcpy))
        } else {
            button("Set up the debugging link").on_press(Message::Go(Route::Screen))
        };
        blocks.push(parts::empty(
            "smartphone",
            "Install ewe Mobile on your phone",
            format!(
                "{name} runs the stock KDE Connect app, which sends no list of its apps. ewe Mobile for Android does — with icons, and it opens them on the phone from here."
            ),
            Some(action.into()),
            false,
        ));
        return parts::page(true, blocks);
    }

    blocks.push(bar(st, apps, name, cx.store.now));
    let shown: Vec<&PhoneApp> = filter_apps(list, &st.query)
        .into_iter()
        .filter(|a| !st.hide_sys || !a.sys)
        .collect();
    if shown.is_empty() {
        blocks.push(parts::well(vec![parts::empty(
            "search",
            "No app matches",
            "Try another word, or the package name.",
            None,
            true,
        )]));
    } else {
        let can = adb_ready || (on && !apps.fallback);
        let cells: Vec<(String, String, bool, Option<crate::pic::Pic>)> = shown
            .iter()
            .map(|a| (a.package.clone(), a.name.clone(), a.sys, a.icon.clone()))
            .collect();
        blocks.push(crate::grid::fill(
            3.0 * s.control_md,
            s.space_xs,
            move || {
                cells
                    .iter()
                    .map(|(p, n, sys, pic)| cell(st, p, n, *sys, pic.as_ref(), can))
                    .collect()
            },
        ));
    }
    blocks.push(below(cx, name, adb_ready, apps.fallback));
    let page = parts::page(true, blocks);

    // the ⋯ menu the page holds, under its button (the reference's lies in
    // the row: `menu-floating` had no CSS — Known differences)
    let open = st.menu.as_ref().and_then(|p| {
        let a = list.iter().find(|a| &a.package == p)?;
        let here = if adb_ready {
            "Open in the screen window".to_string()
        } else {
            "Open in the screen window (needs the debugging link)".to_string()
        };
        let items = menu()
            .item(
                menu_item(here)
                    .icon("screen-share")
                    .disabled(!adb_ready)
                    .on_press_maybe(adb_ready.then(|| m(Msg::Open(a.package.clone(), "here")))),
            )
            .item({
                let ok = on && !apps.fallback;
                menu_item(format!("Open on {name} only"))
                    .icon("smartphone")
                    .disabled(!ok)
                    .on_press_maybe(ok.then(|| m(Msg::Open(a.package.clone(), "phone"))))
            });
        Some((MenuAt::Widget(more_id(p)), items))
    });
    menu_at(page, open)
        .placement(Placement::BelowEnd)
        .on_close(m(Msg::CloseMenu))
        .into()
}

/// `.appsbar`: the search, "Hide N system apps", where the list is from.
fn bar<'a>(st: &'a State, apps: &'a Apps, name: &str, now: i64) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let list = &apps.list;
    let sys = list.iter().filter(|a| a.sys).count();
    let mut items: Vec<Element<'a, Message>> = vec![
        search_field(format!("Search {} apps", list.len()), st.query.clone())
            .id(search_id())
            .on_input(|q| m(Msg::Query(Private(q))))
            .width(Length::Fill)
            .into(),
    ];
    if sys > 0 {
        items.push(
            button(if st.hide_sys {
                format!("Show {sys} system apps")
            } else {
                format!("Hide {sys} system apps")
            })
            .ghost()
            .size(ControlSize::Sm)
            .on_press(m(Msg::HideSys))
            .into(),
        );
    }
    let from = if apps.fallback {
        "From scrcpy".to_string()
    } else if apps.source == "cache" {
        "Kept from last time".to_string()
    } else {
        format!("From {name}")
    };
    let when = read_when(apps.updated, now);
    let count = if when.is_empty() {
        from
    } else {
        format!("{from} · {when}")
    };
    items.push(
        text(count)
            .size(s.font_xs)
            .line_height(Pixels(s.line_xs))
            .wrapping(text::Wrapping::None)
            .class(TextClass::Muted)
            .into(),
    );
    flex::flex(items, 10.0 * s.control_md, s.space_s).into()
}

/// `.appcell`: the app's button (its icon or letter, its name) and its ⋯.
fn cell<'a>(
    st: &'a State,
    package: &str,
    name: &str,
    sys: bool,
    pic: Option<&crate::pic::Pic>,
    can: bool,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let side = s.control_lg + s.space_s;
    let busy = st.busy == package;
    let enabled = can && !busy;
    let tile: Element<'a, Message> = match pic {
        Some(p) => parts::picture(Some(p), side, t.shape.rounded, letter(name, sys, side)),
        None => letter(name, sys, side),
    };
    let label = ellipsis(name.to_string())
        .style(Type::Caption)
        .width(Length::Fill)
        .align_x(ewe::iced::alignment::Horizontal::Center);
    let content = column![tile, label]
        .spacing(s.space_xs)
        .align_x(Alignment::Center)
        .width(Length::Fill);
    let press = enabled.then(|| m(Msg::Open(package.to_string(), "auto")));
    let b = iced_button(content)
        .padding(Padding::from([s.space_s, s.space_xs]))
        .width(Length::Fill)
        .class(BtnClass::custom(move |th: &ewe::Theme, status| {
            let c = th.colors();
            let pressed = status == ewe::iced::widget::button::Status::Pressed;
            ewe::iced::widget::button::Style {
                background: pressed.then(|| ewe::theme::bg(c.surface_pressed)),
                text_color: ewe::theme::color(
                    if status == ewe::iced::widget::button::Status::Disabled {
                        c.text_disabled
                    } else {
                        c.text_primary
                    },
                ),
                border: ewe::iced::Border {
                    radius: th.tokens().shape.primary.into(),
                    ..ewe::iced::Border::default()
                },
                ..ewe::iced::widget::button::Style::default()
            }
        }))
        .on_press_maybe(press.clone());
    let b = focusable(b)
        .on_activate_maybe(press)
        .ring(Ring::Outside)
        .radius(t.shape.primary);
    let open = st.menu.as_deref() == Some(package);
    let hovered = st.hover.as_deref() == Some(package);
    let more = container(more_button(package, name, open || hovered, open))
        .id(more_id(package))
        .padding(s.space_xxs)
        .align_right(Length::Fill)
        .align_top(Length::Shrink);
    let lit = open || hovered;
    let cell = container(stack![b, more])
        .width(Length::Fill)
        .class(Container::custom(move |th: &ewe::Theme| {
            let c = th.colors();
            container::Style {
                background: lit.then(|| ewe::theme::bg(c.surface_hover)),
                border: ewe::iced::Border {
                    radius: th.tokens().shape.primary.into(),
                    ..ewe::iced::Border::default()
                },
                ..container::Style::default()
            }
        }));
    mouse_area(cell)
        .on_enter(m(Msg::Hover(package.to_string())))
        .on_exit(m(Msg::Unhover(package.to_string())))
        .into()
}

/// `.appcell__letter`: the app's first letter on `accent-subtle` (a system
/// app's on `surface-sunken`), `rounded`.
fn letter<'a>(name: &str, sys: bool, side: f32) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    container(
        text(letter_of(name))
            .size(s.font_xl)
            .line_height(Pixels(s.line_xl))
            .font(ewe::font::sans(Weight::Semibold))
            .class(if sys {
                TextClass::Secondary
            } else {
                TextClass::Accent
            }),
    )
    .center(side)
    .class(Container::custom(move |th: &ewe::Theme| {
        let c = th.colors();
        container::Style {
            background: Some(ewe::theme::bg(if sys {
                c.surface_sunken
            } else {
                c.accent_subtle
            })),
            border: ewe::iced::Border {
                radius: th.tokens().shape.rounded.into(),
                ..ewe::iced::Border::default()
            },
            ..container::Style::default()
        }
    }))
    .into()
}

/// The ⋯ of a cell (a ghost sm icon button): there to Tab to always, seen
/// while the pointer is over its cell or its menu is open.
fn more_button<'a>(package: &str, name: &str, seen: bool, open: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let (side, glyph) = ControlSize::Sm.icon_button();
    let press = m(Msg::Menu(package.to_string()));
    let b = iced_button(container(icon("ellipsis").px(glyph)).center(side))
        .padding(0)
        .class(BtnClass::custom(move |th: &ewe::Theme, status| {
            use ewe::iced::widget::button::Status;
            let c = th.colors();
            let lit = open || matches!(status, Status::Hovered | Status::Pressed);
            ewe::iced::widget::button::Style {
                background: (seen && lit).then(|| ewe::theme::bg(c.surface_hover)),
                text_color: if seen {
                    ewe::theme::color(c.text_secondary)
                } else {
                    ewe::iced::Color::TRANSPARENT
                },
                border: ewe::iced::Border {
                    radius: th.tokens().shape.secondary.into(),
                    ..ewe::iced::Border::default()
                },
                ..ewe::iced::widget::button::Style::default()
            }
        }))
        .on_press(press.clone());
    let _ = (s, name);
    focusable(b)
        .on_activate(press)
        .ring(Ring::Outside)
        .radius(t.shape.secondary)
        .into()
}

/// The rows under the grid: where apps open, the launcher switch.
fn below<'a>(cx: &'a Cx, name: &str, adb_ready: bool, fallback: bool) -> Element<'a, Message> {
    let mirroring = cx.store.screen.mirroring();
    let mut rows = Vec::new();
    if !adb_ready {
        rows.push(
            row_of("Apps open on the phone for now")
                .plain()
                .icon("screen-share")
                .desc("With the debugging link set up, an app opens in the phone’s screen window on this computer — the window comes up with the app in it.")
                .trail(
                    button("Set it up")
                        .size(ControlSize::Sm)
                        .on_press(Message::Go(Route::Screen)),
                )
                .view(),
        );
    } else {
        let mut r = row_of(if mirroring {
            format!("{name}’s screen is open")
        } else {
            "Apps open in the phone’s screen window".to_string()
        })
        .plain()
        .icon("screen-share")
        .desc(if mirroring {
            "An app you pick starts on the phone and shows in that window, which comes to the front."
        } else {
            "The first app you pick opens the window with the app in it; the next ones show up in the same window."
        });
        if mirroring {
            r = r.trail(badge("Open").tone(Tone::Success)).trail(
                button("Stop")
                    .icon("circle-stop")
                    .size(ControlSize::Sm)
                    .on_press(m(Msg::Stop)),
            );
        }
        rows.push(r.view());
    }
    if !fallback {
        rows.push(
            row_of("Show the phone’s apps in the launcher")
                .plain()
                .icon("rocket")
                .desc(format!(
                    "Each one as “WhatsApp · On {name}” in Super+D. It opens in the phone’s screen window while the link is up, else on the phone."
                ))
                .trail(switch(cx.store.screen.launcher_apps).on_toggle(|v| m(Msg::Launcher(v))))
                .view(),
        );
    }
    group("").rows(rows).view()
}

pub fn layers<'a>(_st: &'a State, _cx: &'a Cx) -> Layers<'a> {
    Layers::default()
}

/// While shown: the windows every 3 s.
pub fn subscription(_st: &State, _cx: &Cx) -> Subscription<Message> {
    ewe::iced::time::every(POLL_WINDOWS).map(|_| m(Msg::PollWindows))
}

/// `--shot=<scene>`: what mock-shots.sh clicked and typed.
pub fn scene(st: &mut State, cx: &mut Cx, scene: &str) -> Task<Message> {
    const STEPS: [&str; 11] = [
        "apps-end",
        "apps-search",
        "apps-search-none",
        "apps-hide-sys",
        "apps-menu",
        "apps-opening",
        "apps-opened-phone",
        "apps-scrcpy-loading",
        "apps-scrcpy",
        "apps-scrcpy-refresh",
        "apps-launcher-off",
    ];
    if !STEPS.contains(&scene) {
        return Task::none();
    }
    let s = &cx.store.screen;
    if cx.device_id().is_empty() || !s.apps.ready || s.adb.is_none() {
        return crate::cx::after(
            crate::pages::screen::SCENE_RETRY,
            m(Msg::Scene(scene.into())),
        );
    }
    match scene {
        "apps-end" => crate::demo::scroll_end(),
        "apps-search" => update(st, cx, Msg::Query(Private("cal".into()))),
        "apps-search-none" => update(st, cx, Msg::Query(Private("zzq".into()))),
        "apps-hide-sys" => update(st, cx, Msg::HideSys),
        "apps-menu" => update(st, cx, Msg::Menu("com.whatsapp".into())),
        "apps-opening" | "apps-opened-phone" => {
            update(st, cx, Msg::Open("com.whatsapp".into(), "auto"))
        }
        "apps-scrcpy-loading" | "apps-scrcpy" => update(st, cx, Msg::Scrcpy),
        "apps-scrcpy-refresh" => {
            // the first listing answered (the mock's scrcpy hangs from here
            // on: mock-shots.sh's `hang(apps_scrcpy)` between the clicks)
            let list = crate::pages::screen::mock::scrcpy_list()
                .into_iter()
                .filter_map(|v| serde_json::from_value::<PhoneApp>(v).ok())
                .collect();
            cx.store.screen.apps = Apps {
                source: "scrcpy".into(),
                list,
                ready: true,
                updated: crate::format::DEMO_NOW_MS,
                fallback: true,
                error: String::new(),
            };
            update(st, cx, Msg::Refresh)
        }
        "apps-launcher-off" => crate::demo::scroll_end().chain(Task::done(m(Msg::Launcher(false)))),
        _ => Task::none(),
    }
}

/// The slice's answers live with the Screen page (`screen::mock`).
pub fn demo(_d: &Demo, _cmd: &str, _args: &Value) -> Option<Result<Value, String>> {
    None
}

pub fn demo_scene(_d: &mut Demo, _scene: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(package: &str, name: &str, sys: bool) -> PhoneApp {
        PhoneApp {
            package: package.into(),
            name: name.into(),
            sys,
            ..PhoneApp::default()
        }
    }

    fn list() -> Vec<PhoneApp> {
        vec![
            app("com.whatsapp", "WhatsApp", false),
            app("com.android.settings", "Settings", true),
            app("com.alderbank.mobile", "Alder Bank", false),
            app("org.mozilla.firefox", "Firefox", false),
            app("com.example.accent", "Élève", false),
        ]
    }

    fn found(q: &str) -> Vec<String> {
        let l = list();
        filter_apps(&l, q)
            .into_iter()
            .map(|a| a.package.clone())
            .collect()
    }

    #[test]
    fn an_empty_query_is_the_whole_list() {
        assert_eq!(found("").len(), 5);
        assert_eq!(found("   ").len(), 5);
    }

    #[test]
    fn search_by_name_every_word_any_case_accents_folded() {
        assert_eq!(found("whats"), ["com.whatsapp"]);
        assert_eq!(found("bank alder"), ["com.alderbank.mobile"]);
        assert_eq!(found("alder bank"), ["com.alderbank.mobile"]);
        assert_eq!(found("ele"), ["com.example.accent"]);
        assert_eq!(found("ÉLE"), ["com.example.accent"]);
        assert!(found("nothing here").is_empty());
    }

    #[test]
    fn search_by_package_when_the_query_has_a_dot_and_by_a_package_part() {
        assert_eq!(found("org.mozilla"), ["org.mozilla.firefox"]);
        assert_eq!(found("mozilla"), ["org.mozilla.firefox"]);
        assert_eq!(found("alderbank"), ["com.alderbank.mobile"]);
    }

    #[test]
    fn the_letter_of_an_app_without_an_icon() {
        assert_eq!(letter_of("WhatsApp"), "W");
        assert_eq!(letter_of("  firefox"), "F");
        assert_eq!(letter_of("მარიამ"), "მ");
        assert_eq!(letter_of("1Password"), "1");
        assert_eq!(letter_of("…"), "#");
        assert_eq!(letter_of(""), "?");
    }

    #[test]
    fn the_package_behind_a_notification() {
        assert_eq!(
            package_of("0|com.instagram.android|64278|direct|1523925756;thread_id:3"),
            "com.instagram.android"
        );
        assert_eq!(package_of("0|com.whatsapp|1"), "com.whatsapp");
        assert_eq!(package_of("0|../etc|1"), "");
        assert_eq!(package_of("0|has space|1"), "");
        assert_eq!(package_of("plain"), "");
        assert_eq!(package_of(""), "");
    }

    #[test]
    fn when_the_list_was_read_in_words() {
        let now = 1_000_000_000_000;
        assert_eq!(read_when(0, now), "");
        assert_eq!(read_when(now - 10_000, now), "just now");
        assert_eq!(read_when(now - 5 * 60_000, now), "5 min ago");
        assert_eq!(read_when(now - 3 * 3_600_000, now), "3 h ago");
        assert_eq!(read_when(now - 2 * 86_400_000, now), "2 days ago");
    }

    #[test]
    fn latin_marks_fold_to_their_letters() {
        assert_eq!(fold("Élève Ñandú Łódź Šťastný"), "eleve nandu łodz stastny");
        assert_eq!(fold("e\u{301}"), "e");
    }
}
