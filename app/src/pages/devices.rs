//! Devices (`src/lib/screens/Devices.svelte`): which phone this is about,
//! and what it may do. Pair a phone (both sides show the same key — compare
//! them), pick the one in use when there are several, name this computer as
//! phones see it, and switch single features on or off. With no phone
//! linked yet, this page is the welcome: three steps and the list of what is
//! nearby.

use std::time::Duration;

use ewe::iced::widget::{Column, Row as IcedRow, column, container, row, text};
use ewe::prelude::*;
use ewe::theme::Text as TextClass;
use ewe::widget::anchor::Placement;
use ewe::widget::shell::mark;
use ewe::widget::{
    Dialog, MenuAt, alert_dialog, button, icon_button, menu, menu_at, menu_item, spinner, switch,
    text_field,
};
use serde_json::{Value, json};

use crate::app::Message;
use crate::cx::{Cx, Said, after};
use crate::demo::Demo;
use crate::format::device_icon;
use crate::pages::{Layers, PageMsg};
use crate::parts::{self, group, row_of, styled};
use crate::store::{Device, StoreMsg, devices};
use crate::style;

/// What KDE Connect calls a plugin, in the words of what it lets happen. In
/// reading order: what you came for first, the rarely-touched last. A
/// feature the list doesn't know still shows, under its own name.
pub const FEATURES: [(&str, &str, &str); 32] = [
    (
        "sms",
        "Messages",
        "Read and send text messages from this computer.",
    ),
    ("contacts", "Contacts", "Put names and faces to numbers."),
    (
        "notifications",
        "Notifications",
        "Show the phone’s notifications here.",
    ),
    ("telephony", "Calls", "Say who is calling."),
    ("battery", "Battery", "Show the phone’s battery level."),
    (
        "connectivity_report",
        "Mobile signal",
        "Show the phone’s network and signal.",
    ),
    ("share", "Share", "Send files, links and text both ways."),
    (
        "clipboard",
        "Clipboard",
        "Share what you copy between the two.",
    ),
    (
        "sftp",
        "Phone storage",
        "Browse the phone’s files from this computer.",
    ),
    (
        "mprisremote",
        "The phone’s player",
        "Control what plays on the phone.",
    ),
    (
        "findmyphone",
        "Ring the phone",
        "Make the phone ring so you can find it.",
    ),
    ("ping", "Ping", "Send a test notification either way."),
    (
        "remotecontrol",
        "Pointer on the phone",
        "Move the phone’s pointer with this computer’s mouse.",
    ),
    (
        "remotekeyboard",
        "Type on the phone",
        "Type into the phone with this computer’s keyboard.",
    ),
    (
        "mpriscontrol",
        "This computer’s player",
        "Let the phone control what plays here.",
    ),
    (
        "pausemusic",
        "Pause for calls",
        "Pause what plays here while you are on a call.",
    ),
    (
        "systemvolume",
        "Volume",
        "Let the phone change this computer’s volume.",
    ),
    (
        "mousepad",
        "Phone as touchpad",
        "Let the phone move the pointer and type here.",
    ),
    (
        "presenter",
        "Presentation remote",
        "Let the phone flip slides and point at the screen.",
    ),
    (
        "runcommand",
        "Run commands",
        "Let the phone run the commands you set up here.",
    ),
    (
        "sendnotifications",
        "Send notifications",
        "Show this computer’s notifications on the phone.",
    ),
    (
        "findthisdevice",
        "Find this computer",
        "Let the phone make this computer ring.",
    ),
    ("lockdevice", "Lock", "Let either lock the other."),
    (
        "screensaver_inhibit",
        "Stay awake",
        "Keep this computer awake while the phone is near.",
    ),
    (
        "virtualmonitor",
        "Second screen",
        "Use the phone as another display.",
    ),
    (
        "digitizer",
        "Drawing tablet",
        "Draw here with the phone’s pen.",
    ),
    (
        "shareinputdevices",
        "Share mouse and keyboard",
        "Move this computer’s pointer across to the other device.",
    ),
    (
        "shareinputdevicesremote",
        "Take a shared mouse and keyboard",
        "Let the other device’s pointer come across to here.",
    ),
    (
        "mmtelephony",
        "Calls through a modem",
        "Say who is calling on a modem this computer has.",
    ),
    (
        "remotecommands",
        "Commands on the other device",
        "Run commands the other device set up.",
    ),
    (
        "remotesystemvolume",
        "The other device’s volume",
        "Change the volume of the other device.",
    ),
    ("bigscreen", "TV remote", "Drive a Plasma Bigscreen TV."),
];

/// A feature's title and line (`words(id)`).
pub fn words(id: &str) -> (String, &'static str) {
    FEATURES
        .iter()
        .find(|f| f.0 == id)
        .map(|f| (f.1.to_string(), f.2))
        .unwrap_or_else(|| (id.replace('_', " "), ""))
}

fn order(id: &str) -> usize {
    FEATURES.iter().position(|f| f.0 == id).unwrap_or(999)
}

/// One feature of the chosen device and whether this computer allows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feature {
    pub id: String,
    pub enabled: bool,
}

#[derive(Debug, Default)]
pub struct State {
    pub looking: bool,
    pub renaming: bool,
    pub new_name: String,
    pub saving: bool,
    /// the device the Unpair dialog asks about
    pub leaving: Option<(String, String)>,
    /// the device whose ⋯ menu is open
    pub menu: Option<String>,
    pub features: Vec<Feature>,
    /// `featuresFor`: the device and what it supports, the list was read for
    pub features_for: String,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// "Look again" (Nearby).
    Look,
    Rescanned,
    LookDone(u64),
    StartRename,
    Name(String),
    CancelRename,
    SaveName,
    Saved(String, Result<(), String>),
    /// A device's ⋯ (its id), and the menu closing.
    Menu(String),
    CloseMenu,
    /// "Unpair…" from a device's menu.
    Leave(String, String),
    StayPaired,
    Unpair,
    Features {
        key: String,
        r: Result<Vec<Value>, String>,
    },
    SetFeature(String, bool),
    FeatureSet(String, bool, Result<(), String>),
}

fn m(msg: Msg) -> Message {
    Message::Page(PageMsg::Devices(msg))
}

fn dev(msg: devices::Msg) -> Message {
    Message::Store(StoreMsg::Devices(msg))
}

fn more_id(device: &str) -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::from(format!("more-{device}"))
}

fn rename_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("rename")
}

/// `featureKey`: the chosen paired device and what it supports.
fn feature_key(cx: &Cx) -> String {
    match cx.store.device() {
        Some(d) if d.paired => format!("{}:{}", d.id, d.supported.join(",")),
        _ => String::new(),
    }
}

pub fn open(st: &mut State, cx: &mut Cx) -> Task<Message> {
    follow(st, cx)
}

/// The features' effect: read them again when the chosen device (or what it
/// supports) changes.
pub fn follow(st: &mut State, cx: &mut Cx) -> Task<Message> {
    let key = feature_key(cx);
    if key.is_empty() {
        st.features.clear();
        st.features_for.clear();
        return Task::none();
    }
    if key == st.features_for {
        return Task::none();
    }
    st.features_for = key.clone();
    let api = cx.api.clone();
    let id = cx.device_id();
    Task::perform(async move { api.plugins(&id).await }, move |r| {
        m(Msg::Features {
            key: key.clone(),
            r,
        })
    })
}

pub fn update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Look => {
            if st.looking {
                return Task::none();
            }
            st.looking = true;
            let api = cx.api.clone();
            let running = cx.store.running;
            Task::perform(
                async move {
                    if !running {
                        let _ = api.daemon_start().await;
                    }
                    let _ = api.rescan().await;
                },
                |_| m(Msg::Rescanned),
            )
        }
        Msg::Rescanned => {
            // the phones answer over a second or two
            let look = devices::refresh(cx, None);
            Task::batch([
                look,
                after(Duration::from_millis(1500), m(Msg::LookDone(cx.shown))), // ewe-lint: allow — Devices.svelte's 1.5 s
            ])
        }
        Msg::LookDone(shown) => {
            if shown != cx.shown {
                return Task::none();
            }
            st.looking = false;
            devices::refresh(cx, None)
        }
        Msg::StartRename => {
            st.new_name = cx.store.me.name.clone();
            st.renaming = true;
            Task::batch([
                ewe::focus::to(rename_id()),
                ewe::iced::widget::operation::select_all(rename_id()),
            ])
        }
        Msg::Name(n) => {
            // maxlength="32"
            st.new_name = n.chars().take(32).collect();
            Task::none()
        }
        Msg::CancelRename => {
            st.renaming = false;
            Task::none()
        }
        Msg::SaveName => {
            let n = st.new_name.trim().to_string();
            if n.is_empty() || n == cx.store.me.name {
                st.renaming = false;
                return Task::none();
            }
            if st.saving {
                return Task::none();
            }
            st.saving = true;
            let api = cx.api.clone();
            Task::perform(
                {
                    let n = n.clone();
                    async move { api.set_name(&n).await }
                },
                move |r| m(Msg::Saved(n.clone(), r)),
            )
        }
        Msg::Saved(n, r) => {
            st.saving = false;
            match r {
                Ok(()) => {
                    cx.store.me.name = n.clone();
                    st.renaming = false;
                    cx.toast(
                        format!("Phones now see this computer as **{n}**"),
                        Said::Success,
                    );
                }
                Err(e) => cx.fail(&e, "Couldn’t rename this computer."),
            }
            Task::none()
        }
        Msg::Menu(id) => {
            st.menu = if st.menu.as_deref() == Some(id.as_str()) {
                None
            } else {
                Some(id)
            };
            Task::none()
        }
        Msg::CloseMenu => {
            st.menu = None;
            Task::none()
        }
        Msg::Leave(id, name) => {
            st.menu = None;
            st.leaving = Some((id, name));
            Task::none()
        }
        Msg::StayPaired => {
            st.leaving = None;
            Task::none()
        }
        Msg::Unpair => match st.leaving.take() {
            Some((id, _)) => Task::done(dev(devices::Msg::Pair(id, "unpair".into()))),
            None => Task::none(),
        },
        Msg::Features { key, r } => {
            if key != st.features_for {
                return Task::none();
            }
            st.features = match r {
                Ok(list) => {
                    let mut f: Vec<Feature> = list
                        .iter()
                        .map(|v| Feature {
                            id: v["id"].as_str().unwrap_or("").to_string(),
                            enabled: v["enabled"].as_bool().unwrap_or(false),
                        })
                        .collect();
                    f.sort_by_key(|x| order(&x.id));
                    f
                }
                Err(_) => Vec::new(),
            };
            Task::none()
        }
        Msg::SetFeature(id, on) => {
            let Some(f) = st.features.iter_mut().find(|f| f.id == id) else {
                return Task::none();
            };
            if f.enabled == on {
                return Task::none();
            }
            let before = f.enabled;
            f.enabled = on;
            let api = cx.api.clone();
            let device = cx.device_id();
            Task::perform(
                {
                    let id = id.clone();
                    async move { api.set_plugin(&device, &id, on).await }
                },
                move |r| m(Msg::FeatureSet(id.clone(), before, r)),
            )
        }
        Msg::FeatureSet(id, before, r) => {
            if let Err(e) = r {
                if let Some(f) = st.features.iter_mut().find(|f| f.id == id) {
                    f.enabled = before;
                }
                cx.fail(&e, "Couldn’t change that.");
            }
            Task::none()
        }
    }
}

/// `stateWord(x)`.
fn state_word(x: &Device) -> String {
    if !x.reachable {
        return "Not in reach".into();
    }
    match x.battery {
        Some(b) => format!(
            "Connected · {}%{}",
            b.charge,
            if b.charging { " charging" } else { "" }
        ),
        None => "Connected".into(),
    }
}

pub fn view<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let welcome = !cx.store.paired();
    let mine: Vec<&Device> = cx.store.devices.iter().filter(|x| x.paired).collect();
    let nearby: Vec<&Device> = cx
        .store
        .devices
        .iter()
        .filter(|x| !x.paired && (x.reachable || x.pair_state != 0))
        .collect();
    let mut blocks: Vec<Element<'a, Message>> = Vec::new();
    blocks.push(if welcome {
        welcome_head(cx)
    } else {
        parts::header(
            "Devices",
            "The phones and tablets linked to this computer.",
            None,
        )
    });
    // `.page > .ewe-headerbar + .group` has no margin over it; after the
    // welcome (not a header bar) the first group keeps its 8px
    let mut first = !welcome;
    let mut take_first = || std::mem::replace(&mut first, false);

    if !mine.is_empty() {
        let many = mine.len() > 1;
        let rows = mine
            .iter()
            .map(|x| {
                let in_use = x.id == cx.store.device_id;
                let mut r = row_of(x.name.clone())
                    .tile(device_icon(&x.kind))
                    .desc(format!(
                        "{}{}",
                        state_word(x),
                        if in_use && many { " · In use" } else { "" }
                    ))
                    .selected(in_use && many);
                if !in_use {
                    r = r.trail(
                        button("Use this one")
                            .size(ControlSize::Sm)
                            .on_press(dev(devices::Msg::Select(x.id.clone()))),
                    );
                }
                r.trail(
                    container(
                        icon_button("ellipsis", format!("More for {}", x.name))
                            .size(ControlSize::Sm)
                            .selected(st.menu.as_deref() == Some(x.id.as_str()))
                            .on_press(m(Msg::Menu(x.id.clone()))),
                    )
                    .id(more_id(&x.id)),
                )
                .view()
            })
            .collect();
        blocks.push(group("Your devices").first(take_first()).rows(rows).view());
    }

    // the spinner takes the glyph's place while looking (`disabled={looking}`)
    let look = button("Look again")
        .ghost()
        .size(ControlSize::Sm)
        .icon("refresh-cw")
        .loading(st.looking)
        .on_press_maybe((!st.looking).then(|| m(Msg::Look)));
    let nearby_rows: Vec<Element<'a, Message>> = if nearby.is_empty() {
        vec![parts::empty(
            "monitor-smartphone",
            if mine.is_empty() {
                "No devices found yet"
            } else {
                "No other devices nearby"
            },
            if mine.is_empty() {
                "Open KDE Connect on the phone, on the same Wi-Fi, then look again."
            } else {
                "A device shows here when KDE Connect is open on it, on the same network."
            },
            None,
            true,
        )]
    } else {
        nearby.iter().map(|x| nearby_row(x)).collect()
    };
    blocks.push(
        group("Nearby")
            .first(take_first())
            .action(look)
            .rows(nearby_rows)
            .view(),
    );

    blocks.push(
        group("This computer")
            .first(take_first())
            .rows(vec![this_computer(st, cx)])
            .view(),
    );

    if let (Some(d), false) = (
        cx.store.device().filter(|d| d.paired),
        st.features.is_empty(),
    ) {
        let rows = st
            .features
            .iter()
            .map(|f| {
                let (title, desc) = words(&f.id);
                let id = f.id.clone();
                row_of(title)
                    .desc(desc)
                    // the switch is named by its row (libewe ask: a switch's
                    // accessible name without a visible label)
                    .trail(switch(f.enabled).on_toggle(move |v| m(Msg::SetFeature(id.clone(), v))))
                    .view()
            })
            .collect();
        blocks.push(
            group(format!("What {} may do", d.name))
                .first(take_first())
                .rows(rows)
                .block(parts::note(
                    "ewe Mobile uses KDE Connect to talk to the phone. The phone has the same list, for what this computer may do there.",
                ))
                .view(),
        );
    }
    let page = parts::page(false, blocks);
    // the ⋯ menu the page holds (a scene opens it), under its button
    let open = st.menu.as_ref().and_then(|id| {
        let d = cx.store.devices.iter().find(|d| &d.id == id)?;
        let items = menu().item(
            menu_item("Unpair…")
                .icon("unlink")
                .danger()
                .on_press(m(Msg::Leave(d.id.clone(), d.name.clone()))),
        );
        Some((MenuAt::Widget(more_id(id)), items))
    });
    menu_at(page, open)
        .placement(Placement::BelowEnd)
        .on_close(m(Msg::CloseMenu))
        .into()
}

/// `.welcome`: the sheep, "Link your phone", a line, and the three steps.
fn welcome_head<'a>(cx: &'a Cx) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let me = if cx.store.me.name.is_empty() {
        "its name".to_string()
    } else {
        cx.store.me.name.clone()
    };
    let steps = [
        (
            "1",
            "Install KDE Connect on the phone".to_string(),
            "From Google Play or F-Droid; on an iPhone, the App Store.".to_string(),
        ),
        (
            "2",
            "Open it, on the same Wi-Fi as this computer".to_string(),
            format!("This computer shows there as {me}."),
        ),
        (
            "3",
            "Choose the phone below and accept on it".to_string(),
            "Both show the same key. Check that they match.".to_string(),
        ),
    ];
    let mut list = Column::new().spacing(s.space_s + s.space_xs);
    for (n, title, sub) in steps {
        let dot = container(
            text(n)
                .size(s.font_xs)
                .line_height(ewe::iced::Pixels(s.line_xs))
                .font(ewe::font::mono(ewe::iced::font::Weight::Medium))
                .class(TextClass::OnAccent),
        )
        .center(s.control_sm)
        .class(style::step_dot());
        list = list.push(
            row![
                dot,
                column![
                    styled(Type::BodyStrong, title).class(TextClass::Primary),
                    styled(Type::Caption, sub).class(TextClass::Muted),
                ]
            ]
            .spacing(s.space_s)
            .align_y(Alignment::Start),
        );
    }
    container(
        column![
            // ewe-mark.svg in text-primary: the bold cut is what reads like
            // it at 48px (the regular one's strokes fade)
            mark(s.icon_3xl, true, TextClass::Primary),
            container(styled(Type::H1, "Link your phone").class(TextClass::Primary)).padding(
                Padding {
                    top: s.space_s,
                    ..Padding::ZERO
                }
            ),
            styled(
                Type::BodyLg,
                "Messages, contacts, notifications, music and files from your phone, on this computer."
            )
            .class(TextClass::Secondary),
            container(list).padding(Padding {
                top: s.space_md,
                ..Padding::ZERO
            }),
        ]
        .spacing(s.space_s),
    )
    .padding(Padding {
        top: s.space_lg,
        right: 0.0,
        bottom: s.space_s,
        left: 0.0,
    })
    .width(Length::Fill)
    .into()
}

/// A device nearby: its pairing state in words (with the key to compare),
/// and what can be done.
fn nearby_row<'a>(x: &Device) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let key = |words: &'static str, k: &str| -> Element<'a, Message> {
        let chip = container(
            text(k.to_string())
                .size(s.font_s)
                .line_height(ewe::iced::Pixels(s.line_xs))
                .font(ewe::font::mono(ewe::iced::font::Weight::Medium))
                .class(TextClass::Primary),
        )
        .padding(Padding::from([0.0, s.space_xs]))
        .class(style::pairkey());
        IcedRow::new()
            .push(styled(Type::Caption, words).class(TextClass::Muted))
            .push(chip)
            .spacing(s.space_xs)
            .align_y(Alignment::Center)
            .wrap()
            .into()
    };
    let pair = |action: &str| dev(devices::Msg::Pair(x.id.clone(), action.into()));
    let mut r = row_of(x.name.clone()).tile(device_icon(&x.kind));
    match x.pair_state {
        1 => {
            r = r
                .desc_el(key(
                    "Accept on the device. Both should show",
                    &x.verification_key,
                ))
                .trail(spinner().size(IconSize::Sm))
                .trail(
                    button("Cancel")
                        .ghost()
                        .size(ControlSize::Sm)
                        .on_press(pair("cancel")),
                );
        }
        2 => {
            r = r
                .desc_el(key("Asks to pair. Both should show", &x.verification_key))
                .trail(
                    button("Decline")
                        .ghost()
                        .size(ControlSize::Sm)
                        .on_press(pair("cancel")),
                )
                .trail(
                    button("Accept")
                        .primary()
                        .size(ControlSize::Sm)
                        .on_press(pair("accept")),
                );
        }
        _ => {
            r = r.desc("Not paired").trail(
                button("Pair")
                    .primary()
                    .size(ControlSize::Sm)
                    .on_press(pair("request")),
            );
        }
    }
    r.view()
}

/// "This computer": its name as phones see it, renamed in place.
fn this_computer<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    if st.renaming {
        let field = text_field("", st.new_name.clone())
            .id(rename_id())
            .on_input(|v| m(Msg::Name(v)))
            .on_submit(m(Msg::SaveName))
            .on_escape(m(Msg::CancelRename))
            .width(Length::Fill);
        let can = !st.new_name.trim().is_empty() && !st.saving;
        return row_of("")
            .tile("laptop")
            .title_el(Some(
                row![
                    field,
                    button("Cancel")
                        .ghost()
                        .size(ControlSize::Sm)
                        .on_press(m(Msg::CancelRename)),
                    button("Save")
                        .primary()
                        .size(ControlSize::Sm)
                        .on_press_maybe(can.then(|| m(Msg::SaveName))),
                ]
                .spacing(s.space_s)
                .align_y(Alignment::Center)
                .into(),
            ))
            .view();
    }
    let name = if cx.store.me.name.is_empty() {
        "This computer".to_string()
    } else {
        cx.store.me.name.clone()
    };
    row_of(name)
        .tile("laptop")
        .desc("The name phones see")
        .trail(
            button("Rename")
                .ghost()
                .size(ControlSize::Sm)
                .on_press(m(Msg::StartRename)),
        )
        .view()
}

pub fn layers<'a>(st: &'a State, _cx: &'a Cx) -> Layers<'a> {
    let dialog: Option<Dialog<'a, Message>> = st.leaving.as_ref().map(|(_, name)| {
        alert_dialog(format!("Unpair {name}?"))
            .icon("unlink")
            .danger()
            .description("Its messages, notifications and files stop showing here. You can pair it again at any time.")
            .secondary_action("Cancel", m(Msg::StayPaired))
            .primary_action(format!("Unpair {name}"), m(Msg::Unpair))
            .on_close(m(Msg::StayPaired))
    });
    Layers {
        dialog,
        ..Layers::default()
    }
}

pub fn subscription(_st: &State, _cx: &Cx) -> Subscription<Message> {
    Subscription::none()
}

pub fn scene(st: &mut State, cx: &mut Cx, scene: &str) -> Task<Message> {
    match scene {
        "devices-rename" => update(st, cx, Msg::StartRename),
        "devices-unpair" => {
            let d = cx.store.devices.iter().find(|d| d.paired).cloned();
            match d {
                Some(d) => update(st, cx, Msg::Leave(d.id, d.name)),
                None => Task::none(),
            }
        }
        "devices-looking" => {
            st.looking = true;
            Task::none()
        }
        "devices-menu" => {
            let d = cx
                .store
                .devices
                .iter()
                .find(|d| d.paired)
                .map(|d| d.id.clone());
            match d {
                Some(id) => update(st, cx, Msg::Menu(id)),
                None => Task::none(),
            }
        }
        _ => Task::none(),
    }
}

pub fn demo(d: &Demo, cmd: &str, args: &Value) -> Option<Result<Value, String>> {
    match cmd {
        "plugins" => {
            let id = args["device"].as_str().unwrap_or("");
            let dev = d.device(id)?;
            Some(Ok(json!(
                dev.supported
                    .iter()
                    .map(|p| json!({ "id": p, "enabled": d.enabled(id, p) }))
                    .collect::<Vec<_>>()
            )))
        }
        _ => None,
    }
}

pub fn demo_scene(_d: &mut Demo, _scene: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_in_reading_order_and_unknown_ones_by_name() {
        assert_eq!(words("sms").0, "Messages");
        assert_eq!(words("screensaver_inhibit").0, "Stay awake");
        assert_eq!(words("new_thing"), ("new thing".to_string(), ""));
        assert!(order("sms") < order("bigscreen"));
        assert_eq!(order("new_thing"), 999);
    }
}
