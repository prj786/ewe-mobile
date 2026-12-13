//! Media (`src/lib/screens/Media.svelte`): what is playing on the phone,
//! driven from the desk — play, pause, skip, seek and volume, and which of
//! the phone's players to drive when more than one is open. The position
//! counts on by itself between the phone's reports (a 500 ms clock while
//! something plays, only while this page is shown), so the bar moves like
//! the phone's own. Watch here (C8) moves a YouTube video to the browser
//! here, anything else as the phone's screen (the debugging link, read once
//! when it matters).

use std::time::{Duration, Instant};

use ewe::iced::widget::{Column, container, responsive, row, scrollable, space, text};
use ewe::iced::{Pixels, widget::text::Wrapping};
use ewe::prelude::*;
use ewe::theme::{Container as ContainerClass, IconVariant, Text as TextClass, bg, rounded};
use ewe::widget::{Segment, button, icon_button, segmented, slider, tooltip};
use serde_json::{Value, json};

use crate::app::Message;
use crate::cx::Cx;
use crate::demo::Demo;
use crate::format::{duration, now_ms};
use crate::pages::{Layers, PageMsg};
use crate::parts;
use crate::store::media::{self, Playing, Set, watch};

/// The clock behind the bar while something plays.
const TICK: Duration = Duration::from_millis(500); // ewe-lint: allow — Media.svelte's 500 ms
/// How long the volume slider holds a value the phone never reports back.
const HOLD: Duration = Duration::from_secs(6); // ewe-lint: allow — SliderRow's 6 s

/// The volume slider between the drag and the phone's report (Settings'
/// `SliderHold`): the value under the pointer while dragging, then the value
/// sent until the phone reports it (or 6 s pass) — a report from before the
/// write never pulls the thumb back.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Hold {
    pub live: Option<i64>,
    pub committed: Option<(i64, Instant)>,
}

impl Hold {
    /// What the slider shows for the phone's `value`.
    pub fn shown(&self, value: i64) -> i64 {
        self.live.or(self.committed.map(|c| c.0)).unwrap_or(value)
    }

    /// The drag ended: the value to send — none when it is the value shown
    /// before the drag (re-picking it sends nothing).
    pub fn released(&mut self, value: i64) -> Option<i64> {
        let v = self.live.take()?;
        if v == self.committed.map_or(value, |c| c.0) {
            return None;
        }
        self.committed = Some((v, Instant::now()));
        Some(v)
    }

    /// The phone reported `value`: let go once it says what was sent, or
    /// when the hold ran out.
    pub fn settle(&mut self, value: i64) {
        if let Some((c, at)) = self.committed
            && (c == value || at.elapsed() >= HOLD)
        {
            self.committed = None;
        }
    }
}

#[derive(Debug, Default)]
pub struct State {
    /// ms: the clock behind the bar (ticks only while something plays)
    pub now: i64,
    /// ms: where the position thumb is while it is held
    pub seeking: Option<i64>,
    pub volume: Hold,
    /// the phone's reports seen (`store.media.reports`)
    pub reports: u64,
    /// the phone the debugging link was asked for (once per showing)
    pub adb_for: String,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Tick,
    Seek(f32),
    Seeked,
    Volume(f32),
    VolumeSet,
    Player(String),
    Do(&'static str),
    Watch,
}

fn m(msg: Msg) -> Message {
    Message::Page(PageMsg::Media(msg))
}

/// Something to drive: a title, or players open.
fn something(p: Option<&Playing>) -> bool {
    p.is_some_and(|p| !p.title.is_empty() || !p.players.is_empty())
}

pub fn open(st: &mut State, cx: &mut Cx) -> Task<Message> {
    st.now = now_ms(cx.demo);
    st.reports = cx.store.media.reports;
    Task::none()
}

pub fn follow(st: &mut State, cx: &mut Cx) -> Task<Message> {
    // the clock never stands before the last report (Play pressed between
    // two ticks counts from the press)
    if st.now < cx.store.media.at {
        st.now = cx.store.media.at;
    }
    if st.reports != cx.store.media.reports {
        st.reports = cx.store.media.reports;
        if let Some(p) = &cx.store.media.now {
            st.volume.settle(p.volume);
        }
    }
    // anything but YouTube moves here only as the phone's screen: is the
    // debugging link up? (asked once, when it matters)
    let p = cx.store.media.now.as_ref();
    let youtube = p.is_some_and(|p| watch::is_youtube(&p.player));
    let device = cx.device_id();
    if cx.store.usable()
        && something(p)
        && !youtube
        && cx.store.screen.adb.is_none()
        && st.adb_for != device
    {
        st.adb_for = device;
        return crate::store::screen::look_adb(cx);
    }
    Task::none()
}

pub fn update(st: &mut State, cx: &mut Cx, msg: Msg) -> Task<Message> {
    let store = |cx: &mut Cx, msg: media::Msg| media::update(cx, msg);
    match msg {
        Msg::Tick => {
            st.now = now_ms(cx.demo);
            Task::none()
        }
        Msg::Seek(v) => {
            st.seeking = Some(v.round() as i64);
            Task::none()
        }
        Msg::Seeked => match st.seeking.take() {
            Some(v) if v != media::position(cx, st.now) => {
                st.now = now_ms(cx.demo);
                store(cx, media::Msg::Set(Set::Position(v)))
            }
            _ => Task::none(),
        },
        Msg::Volume(v) => {
            st.volume.live = Some(v.round() as i64);
            Task::none()
        }
        Msg::VolumeSet => {
            let Some(was) = cx.store.media.now.as_ref().map(|p| p.volume) else {
                st.volume.live = None;
                return Task::none();
            };
            match st.volume.released(was) {
                Some(v) => store(cx, media::Msg::Set(Set::Volume(v))),
                None => Task::none(),
            }
        }
        Msg::Player(p) => {
            // picking the player shown sends nothing
            if cx.store.media.now.as_ref().is_none_or(|m| m.player == p) {
                return Task::none();
            }
            store(cx, media::Msg::Set(Set::Player(p)))
        }
        Msg::Do(action) => store(cx, media::Msg::Do(action.into())),
        Msg::Watch => store(cx, media::Msg::Watch),
    }
}

/// `volIcon(v)`.
fn volume_glyph(v: i64) -> &'static str {
    if v <= 0 {
        "volume-x"
    } else if v < 50 {
        "volume-1"
    } else {
        "volume-2"
    }
}

/// `.page.page--center`: the page's one thing in the middle of the pane
/// (`min-height: 100%`: a strut as tall as the pane, the content centred
/// beside it), scrolling when it is taller.
fn centred<'a>(build: impl Fn() -> Element<'a, Message> + 'a) -> Element<'a, Message> {
    responsive(move |size| {
        let s = ewe::theme::tokens().size;
        let side = s.space_md + s.space_s;
        let tall = (size.height - 2.0 * s.space_lg).max(parts::STRUT);
        let line = row![
            space().width(parts::STRUT).height(tall),
            container(build()).center_x(Length::Fill)
        ]
        .align_y(Alignment::Center);
        scrollable(container(line).padding(Padding {
            top: s.space_lg,
            right: side,
            bottom: s.space_lg,
            left: side,
        }))
        .id(parts::page_scroll_id())
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(s.space_xs)
                .scroller_width(s.space_xs)
                .margin(s.space_xxs),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    })
    .into()
}

pub fn view<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    centred(move || body(st, cx))
}

fn body<'a>(st: &'a State, cx: &'a Cx) -> Element<'a, Message> {
    let s = ewe::theme::tokens().size;
    let on = cx.store.usable();
    let p = cx.store.media.now.as_ref();
    let empty = |title: String, desc: &str| -> Element<'a, Message> {
        // `.page > .ewe-empty { margin-top: space-lg }`
        container(parts::empty("music", title, desc.to_string(), None, false))
            .padding(Padding {
                top: s.space_lg,
                ..Padding::ZERO
            })
            .width(Length::Fill)
            .into()
    };
    match p {
        Some(p) if something(Some(p)) => player(st, cx, p, on),
        _ if !on => empty(
            "Nothing read yet".into(),
            "What the phone is playing shows when it is in reach.",
        ),
        _ => empty(
            format!("Nothing is playing on {}", cx.store.phone_name("the phone")),
            "Start music, a podcast or a video on the phone and control it from here.",
        ),
    }
}

/// `.cover.cover--lg`: 5 × control-2xl, `rounded`, `shadow-float`, on
/// `surface-hover` (what shows round a picture with corners of its own, or
/// behind the disc when there is none).
fn cover<'a>(p: &'a Playing) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let side = 5.0 * s.control_2xl;
    let inner: Element<'a, Message> = match p.art_large.as_ref() {
        Some(pic) => parts::picture(Some(pic), side, t.shape.rounded, space().into()),
        None => icon("disc-3").px(s.icon_4xl).class(TextClass::Muted).into(),
    };
    container(inner)
        .center(side)
        .class(ContainerClass::custom(|th: &Theme| {
            let tk = th.tokens();
            container::Style {
                background: Some(bg(tk.color.surface_hover)),
                border: rounded(tk.shape.rounded),
                shadow: ewe::theme::shadow(tk.shadow.float),
                ..Default::default()
            }
        }))
        .into()
}

/// `.player__times` / `.player__source`: 11/14 in `text-muted`.
fn small<'a>(words: String, mono: bool) -> ewe::iced::widget::Text<'a, Theme> {
    let s = ewe::theme::tokens().size;
    text(words)
        .size(s.font_xs)
        .line_height(Pixels(s.line_xs))
        .font(if mono {
            ewe::font::MONO
        } else {
            ewe::font::SANS
        })
        .class(TextClass::Muted)
}

fn player<'a>(st: &'a State, cx: &'a Cx, p: &'a Playing, on: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let phone = cx.store.phone_name("the phone");
    let mut col = Column::new()
        .spacing(s.space_md)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .max_width(s.panel_sm)
        .padding(Padding {
            bottom: s.space_lg,
            ..Padding::ZERO
        });
    col = col.push(cover(p));

    // the titles
    let mut titles = Column::new()
        .spacing(s.space_xs)
        .align_x(Alignment::Center)
        .width(Length::Fill);
    let title = if p.title.is_empty() {
        "Nothing playing".to_string()
    } else {
        p.title.clone()
    };
    titles = titles.push(
        parts::styled(Type::H3, title)
            .class(TextClass::Primary)
            .align_x(Alignment::Center)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill),
    );
    let by: Vec<&str> = [p.artist.as_str(), p.album.as_str()]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect();
    if !by.is_empty() {
        titles = titles.push(
            parts::styled(Type::Body, by.join(" · "))
                .class(TextClass::Secondary)
                .align_x(Alignment::Center)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill),
        );
    }
    col = col.push(titles);

    // the position: the thumb follows the pointer while held, the phone
    // hears of it on release
    let pos = media::position(cx, st.now);
    let shown = st.seeking.unwrap_or(pos);
    let mut seek = slider(0.0..=p.length.max(1) as f32, shown as f32).step(1000.0); // ewe-lint: allow — Media.svelte's step: a second
    if on && p.can_seek && p.length > 0 {
        seek = seek
            .on_change(|v| m(Msg::Seek(v)))
            .on_release(m(Msg::Seeked));
    } else {
        seek = seek.disabled(true);
    }
    let end = if p.length > 0 {
        duration(p.length)
    } else {
        "Live".into()
    };
    // `.slider-hit` is control-sm tall: the band and 2px over and under it
    let band = Padding::from([s.space_xxs, 0.0]);
    col = col.push(
        Column::new()
            .width(Length::Fill)
            .push(container(seek).padding(band))
            .push(row![
                small(duration(shown), true),
                space().width(Length::Fill),
                small(end, true)
            ]),
    );

    // previous, play/pause, next
    let act = |a: &'static str| on.then(|| m(Msg::Do(a)));
    let (glyph, label) = if p.playing {
        ("pause", "Pause")
    } else {
        ("play", "Play")
    };
    col = col.push(
        row![
            icon_button("skip-back", "Previous")
                .size(ControlSize::Xl)
                .on_press_maybe(act("Previous")),
            icon_button(glyph, label)
                .variant(IconVariant::Primary)
                .size(ControlSize::Xxl)
                .round(true)
                .on_press_maybe(act("PlayPause")),
            icon_button("skip-forward", "Next")
                .size(ControlSize::Xl)
                .on_press_maybe(act("Next")),
        ]
        .spacing(s.space_md)
        .align_y(Alignment::Center),
    );

    // Watch here (C8)
    let youtube = watch::is_youtube(&p.player);
    let ready = media::adb_ready(cx).unwrap_or(false);
    if on && watch::can_watch_here(Some(p), ready) {
        let b: Element<'a, Message> = if cx.store.media.watching.is_some() {
            parts::busy_button(
                if youtube {
                    "Finding the video…"
                } else {
                    "Opening the screen…"
                },
                parts::Paint::Secondary,
                ControlSize::Md,
            )
        } else {
            button("Watch here")
                .icon("monitor-play")
                .on_press(m(Msg::Watch))
                .into()
        };
        col = col.push(tooltip(b, watch::hint(&p.player, phone)));
    }

    // the volume on the phone: the thumb holds its value until the phone
    // reports it
    let vol = st.volume.shown(p.volume);
    let mut volume = slider(0.0..=100.0, vol as f32) // ewe-lint: allow — the volume's 0–100 %
        .step(1.0)
        .start_icon(volume_glyph(vol))
        .value_label(format!("{vol}%"));
    if on {
        volume = volume
            .on_change(|v| m(Msg::Volume(v)))
            .on_release(m(Msg::VolumeSet));
    } else {
        volume = volume.disabled(true);
    }
    col = col.push(container(volume).padding(band).width(Length::Fill));

    // which player
    if p.players.len() > 1 {
        let segs = p.players.iter().map(|x| Segment::new(x.clone(), x.clone()));
        let mut choice = segmented(segs, p.player.clone());
        if on {
            choice = choice.on_change(|v| m(Msg::Player(v)));
        }
        col = col.push(choice);
    } else if !p.player.is_empty() {
        col = col.push(small(format!("Playing in {}", p.player), false));
    }
    col.into()
}

pub fn layers<'a>(_st: &'a State, _cx: &'a Cx) -> Layers<'a> {
    Layers::default()
}

/// The position's clock: every 500 ms while something plays — only while
/// this page is shown (a page off screen runs no subscription).
pub fn subscription(_st: &State, cx: &Cx) -> Subscription<Message> {
    if cx.store.media.now.as_ref().is_some_and(|p| p.playing) {
        ewe::iced::time::every(TICK).map(|_| m(Msg::Tick))
    } else {
        Subscription::none()
    }
}

pub fn scene(st: &mut State, cx: &mut Cx, scene: &str) -> Task<Message> {
    match scene {
        "media-youtube" => update(st, cx, Msg::Player("YouTube".into())),
        // the second click once the first is answered (not 0.6 s on: a
        // loaded box shoots before a second timer)
        "media-watch-finding" | "media-watch-web" => {
            update(st, cx, Msg::Player("YouTube".into())).chain(Task::done(m(Msg::Watch)))
        }
        "media-watch-opening" | "media-watch-screen" => update(st, cx, Msg::Watch),
        _ => Task::none(),
    }
}

/// devmock.js' player: the controls change what it plays and say so (a
/// `media` event), Watch here as C8 answers.
pub fn demo(d: &Demo, cmd: &str, args: &Value) -> Option<Result<Value, String>> {
    if !["media_action", "media_set", "watch_here"].contains(&cmd) {
        return None;
    }
    let changed = || d.emit(json!({ "kind": "media", "device": "mock_pixel" }));
    let mut media = match d.media.lock() {
        Ok(g) => g,
        Err(e) => return Some(Err(e.to_string())),
    };
    match cmd {
        "media_action" => {
            match args["action"].as_str().unwrap_or("") {
                "PlayPause" => {
                    let on = media["playing"].as_bool().unwrap_or(false);
                    media["playing"] = json!(!on);
                }
                "Next" => {
                    media["title"] = json!("Tsintskaro");
                    media["artist"] = json!("Hamlet Gonashvili");
                    media["album"] = json!("Georgian Voices");
                    media["position"] = json!(0);
                    media["length"] = json!(187_000);
                }
                "Previous" => media["position"] = json!(0),
                _ => {}
            }
            drop(media);
            changed();
            Some(Ok(Value::Null))
        }
        "media_set" => {
            let what = args["what"].as_str().unwrap_or("");
            let value = args["value"].clone();
            if !what.is_empty() {
                media[what] = value.clone();
            }
            if what == "player" {
                if value == "YouTube" {
                    media["title"] = json!("How sheep are sheared");
                    media["artist"] = json!("Wool Works");
                    media["album"] = json!("");
                    media["art"] = json!("");
                } else {
                    media["title"] = json!("Suliko");
                    media["artist"] = json!("Trio Mandili");
                    media["album"] = json!("With Love");
                    media["art"] = d.extra.get(COVER).cloned().unwrap_or_default();
                }
            }
            drop(media);
            changed();
            Some(Ok(Value::Null))
        }
        "watch_here" => {
            let player = media["player"].as_str().unwrap_or("").to_string();
            let title = media["title"].as_str().unwrap_or("").to_string();
            if watch::is_youtube(&player) && !title.is_empty() {
                media["playing"] = json!(false);
                let t = media["position"].as_i64().unwrap_or(0) / 1000 + 1;
                drop(media);
                changed();
                return Some(Ok(json!({
                    "ok": true, "via": "web",
                    "url": format!("https://www.youtube.com/watch?v=aaaaaaaaaaa&t={t}"),
                    "title": title,
                })));
            }
            drop(media);
            if title.is_empty() {
                return Some(Ok(
                    json!({ "ok": false, "error": "nothing-playing", "message": "Nothing is playing on Pixel 9." }),
                ));
            }
            if d.adb == "connected" {
                return Some(Ok(json!({ "ok": true, "via": "screen" })));
            }
            Some(Ok(json!({
                "ok": false, "error": "cannot-move",
                "message": "Only YouTube can move here; switch on the screen link to watch anything else here.",
            })))
        }
        _ => None,
    }
}

/// `d.extra`: the mock's cover, for Spotify chosen again.
const COVER: &str = "media.cover";

pub fn demo_scene(d: &mut Demo, scene: &str) {
    if let Ok(mut media) = d.media.lock() {
        if scene.starts_with("media") {
            // the mock's square cover, cut by `.cover--lg`'s `rounded`
            // corners at 240 px: the demo draws them into the picture
            // (tiny-skia clips no image), 10 of 240 px is 12.5 of its 300
            let art = media["art"]
                .as_str()
                .unwrap_or("")
                .replace("rx%3D%2224%22", "rx%3D%2212.5%22");
            media["art"] = Value::from(art);
        }
        let art = media["art"].clone();
        d.extra.insert(COVER.into(), art);
    }
    match scene {
        "media-paused" => {
            d.wraps.insert("media".into(), json!({ "playing": false }));
        }
        "media-one-player" => {
            d.wraps
                .insert("media".into(), json!({ "players": ["Spotify"] }));
        }
        "media-nolink" => d.query("adb=seen"),
        "media-watch-finding" | "media-watch-opening" => d.hang("watch_here"),
        "media-nothing" => d.query("scene=empty"),
        "media-away" => d.query("scene=away"),
        _ => {}
    }
}
