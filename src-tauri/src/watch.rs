//! **Watch here**, both ways (FEATURE-RICH C8).
//!
//! Phone → PC, `--watch-here` and the Media page's button: what the phone's
//! player shows moves to this computer. YouTube (and YouTube Music): the
//! phone is paused first, the video found on YouTube's search page by the
//! title and channel the phone reports, and opened in the browser where the
//! phone stopped (when nothing moves, the phone plays on);
//! anything else (or a video that cannot be told apart) opens the phone's
//! mirrored screen when the debugging link is up — the sound plays here.
//!
//! ```text
//! ewe-mobile --watch-here [--device <id>]
//!   {"ok":true,"via":"web","url":"https://www.youtube.com/watch?v=<id>&t=<s>","title":"…","paused":true}
//!     ("paused":false: the phone refused Pause and plays on; the page then
//!      starts a second past the phone's position, read again just before)
//!   {"ok":true,"via":"screen"}
//!   {"ok":false,"error":"cannot-move","via":"search","url":"<the search>","message":"…"}
//!   errors: no-device, away, nothing-playing, cannot-move
//! ```
//!
//! PC → phone, `--watch-on-phone`: what plays here (an MPRIS player on the
//! session bus — a browser with `xesam:url`, or the ewe browser, whose
//! Chromium MPRIS has no URL, through `ewe-browser tabs`) is shared to the
//! phone at its position and paused here. The phone's own Watch here runs it
//! through kdeconnectd's runcommand (`runcommand.rs`).
//!
//! ```text
//! ewe-mobile --watch-on-phone [--device <id>]
//!   {"ok":true,"url":"…","player":"…"}
//!   errors: no-device, away, nothing-playing, no-url
//! ```
//!
//! The phone's titles and a web page's text are data someone else wrote:
//! the search goes out percent-encoded in curl's argv (no shell, 8 s), the
//! page is read as JSON with limits, a video id must look like one, and
//! only `https://` URLs built here are opened.

use std::time::Duration;

use serde_json::{json, Map, Value as Json};
use tauri::State;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use zbus::zvariant::OwnedValue;

use crate::bus::{to_json, Bus};
use crate::kdc::{self, dev_path, Link};
use crate::send::{err, flag_value, phone_in_reach, web_link_ok};
use crate::{screen, tools};

const MPRIS_REMOTE: &str = "org.kde.kdeconnect.device.mprisremote";
const SHARE: &str = "org.kde.kdeconnect.device.share";
const PING: &str = "org.kde.kdeconnect.device.ping";
const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const MPRIS_ROOT: &str = "org.mpris.MediaPlayer2";
const MPRIS_PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPS: &str = "org.freedesktop.DBus.Properties";

/// curl's own limit for the search page (the contract's 8 s) …
const SEARCH_SECS: u64 = 8;
/// … and ours around it, in case curl itself hangs.
const SEARCH_LIMIT: Duration = Duration::from_secs(SEARCH_SECS + 2);
/// A search page is ~0.6 MB of which ytInitialData is most; more is not one.
const PAGE_MAX: u64 = 8 * 1024 * 1024;
/// A player on the bus gets this long to answer.
const PLAYER_LIMIT: Duration = Duration::from_secs(2);
/// `ewe-browser` and `xdg-open` get this long.
const TOOL_LIMIT: Duration = Duration::from_secs(10);

const NOT_HERE: &str =
    "Only YouTube can move here; switch on the screen link to watch anything else here.";

// ── YouTube: the search page and the video ──────────────────────────────────

/// One result of the search page.
#[derive(Debug, Clone, PartialEq)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel: String,
}

pub fn is_youtube(player: &str) -> bool {
    player.to_lowercase().contains("youtube")
}

pub fn is_youtube_music(player: &str) -> bool {
    let p = player.to_lowercase();
    p.contains("youtube") && p.contains("music")
}

/// One line of the phone's text, without control characters, capped.
fn clean(s: &str, max: usize) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max)
        .collect();
    s.trim().to_string()
}

/// `application/x-www-form-urlencoded`: unreserved bytes kept, a space `+`,
/// every other byte `%XX`.
pub fn query_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// YouTube's own search for the phone's title and channel.
pub fn search_url(title: &str, artist: &str) -> String {
    let q = format!("{} {}", clean(title, 300), clean(artist, 120));
    format!(
        "https://www.youtube.com/results?search_query={}",
        query_escape(q.trim())
    )
}

pub fn video_id_ok(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The video at a second (`t`), on YouTube or YouTube Music.
pub fn watch_url(id: &str, music: bool, secs: i64) -> String {
    let host = if music {
        "music.youtube.com"
    } else {
        "www.youtube.com"
    };
    format!("https://{host}/watch?v={id}&t={}", secs.max(0))
}

/// `{"runs":[{"text":"a"},{"text":"b"}]}` or `{"simpleText":"ab"}` → "ab".
fn text_of(v: &Json) -> String {
    if let Some(runs) = v.get("runs").and_then(Json::as_array) {
        return runs
            .iter()
            .take(64)
            .filter_map(|r| r.get("text").and_then(Json::as_str))
            .collect::<String>()
            .chars()
            .take(500)
            .collect();
    }
    v.get("simpleText")
        .and_then(Json::as_str)
        .map(|s| s.chars().take(500).collect())
        .unwrap_or_default()
}

/// The `ytInitialData` object of a YouTube page (`var ytInitialData = {…};`
/// or `window["ytInitialData"] = {…};`), read as one JSON value from its
/// first brace — whatever follows it does not matter.
pub fn initial_data(html: &str) -> Option<Json> {
    const MARK: &str = "ytInitialData";
    let mut from = 0;
    while let Some(at) = html[from..].find(MARK) {
        let after = from + at + MARK.len();
        from = after;
        let rest = html[after..].trim_start_matches(['"', ']']).trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        if !rest.starts_with('{') {
            continue;
        }
        let mut values = serde_json::Deserializer::from_str(rest).into_iter::<Json>();
        if let Some(Ok(v @ Json::Object(_))) = values.next() {
            return Some(v);
        }
    }
    None
}

/// A `videoRenderer` (YouTube's long-standing result): `videoId`, `title`
/// runs, the channel in `ownerText` runs.
fn from_renderer(r: &Map<String, Json>) -> Option<Video> {
    let id = r
        .get("videoId")
        .and_then(Json::as_str)
        .filter(|id| video_id_ok(id))?;
    let channel = ["ownerText", "longBylineText", "shortBylineText"]
        .iter()
        .filter_map(|k| r.get(*k))
        .map(text_of)
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    Some(Video {
        id: id.to_string(),
        title: r.get("title").map(text_of).unwrap_or_default(),
        channel,
    })
}

/// A `lockupViewModel` (the newer result YouTube serves to some visitors,
/// seen 2026-11-28): only `LOCKUP_CONTENT_TYPE_VIDEO` (not a channel or a
/// mix); `contentId`, the title's `content`, the channel as the first part
/// of the byline row.
fn from_lockup(l: &Map<String, Json>) -> Option<Video> {
    if l.get("contentType").and_then(Json::as_str) != Some("LOCKUP_CONTENT_TYPE_VIDEO") {
        return None;
    }
    let id = l
        .get("contentId")
        .and_then(Json::as_str)
        .filter(|id| video_id_ok(id))?;
    let meta = l
        .get("metadata")
        .and_then(|m| m.get("lockupMetadataViewModel"))?;
    let cap = |s: &str| s.chars().take(500).collect::<String>();
    let title = meta
        .pointer("/title/content")
        .and_then(Json::as_str)
        .map(cap)
        .unwrap_or_default();
    let rows = meta
        .pointer("/metadata/contentMetadataViewModel/metadataRows")
        .and_then(Json::as_array);
    let byline = rows.and_then(|rows| {
        rows.iter()
            .find(|r| {
                r.pointer("/lockupContentMetadataRowExtension/contentType")
                    .and_then(Json::as_str)
                    == Some("METADATA_ROW_CONTENT_TYPE_BYLINE")
            })
            .or_else(|| rows.first())
    });
    let channel = byline
        .and_then(|r| r.pointer("/metadataParts/0"))
        .and_then(|p| {
            p.pointer("/avatarStack/avatarStackViewModel/text/content")
                .or_else(|| p.pointer("/text/content"))
        })
        .and_then(Json::as_str)
        .map(cap)
        .unwrap_or_default();
    Some(Video {
        id: id.to_string(),
        title,
        channel,
    })
}

/// The video results, in page order (`videoRenderer` or `lockupViewModel`,
/// whichever this visit got): the main results
/// (`twoColumnSearchResultsRenderer.primaryContents`) when the page has
/// them, else anywhere. Bounded: a page is data, not a reason to loop.
pub fn videos(data: &Json) -> Vec<Video> {
    const NODES: usize = 400_000;
    const MAX: usize = 60;
    let root = data
        .pointer("/contents/twoColumnSearchResultsRenderer/primaryContents")
        .unwrap_or(data);
    let mut out = Vec::new();
    let mut stack: Vec<&Json> = vec![root];
    let mut seen = 0usize;
    while let Some(v) = stack.pop() {
        seen += 1;
        if seen > NODES || out.len() >= MAX {
            break;
        }
        match v {
            Json::Object(m) => {
                if let Some(v) = m
                    .get("videoRenderer")
                    .and_then(Json::as_object)
                    .and_then(from_renderer)
                    .or_else(|| {
                        m.get("lockupViewModel")
                            .and_then(Json::as_object)
                            .and_then(from_lockup)
                    })
                {
                    out.push(v);
                }
                // children last-first, so the first is looked at first; a
                // result is not looked into
                let kids: Vec<&Json> = m
                    .iter()
                    .filter(|(k, _)| !matches!(k.as_str(), "videoRenderer" | "lockupViewModel"))
                    .map(|(_, x)| x)
                    .collect();
                stack.extend(kids.into_iter().rev());
            }
            Json::Array(a) => stack.extend(a.iter().rev()),
            _ => {}
        }
    }
    out
}

pub fn parse_results(html: &str) -> Vec<Video> {
    initial_data(html).map(|d| videos(&d)).unwrap_or_default()
}

/// Case and spacing do not count.
fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// … nor YouTube's " - Topic" on an artist's music channel.
fn norm_channel(s: &str) -> String {
    let n = norm(s);
    n.strip_suffix(" - topic").map(str::to_string).unwrap_or(n)
}

/// The video the phone plays: the first result whose title is the phone's
/// — the one on the phone's channel if several are; failing that, the first
/// result if its title contains the phone's AND it is on the phone's channel
/// (a short title is part of many others); else none.
pub fn pick<'a>(results: &'a [Video], title: &str, artist: &str) -> Option<&'a Video> {
    let t = norm(title);
    if t.is_empty() {
        return None;
    }
    let a = norm_channel(artist);
    let same: Vec<&Video> = results.iter().filter(|v| norm(&v.title) == t).collect();
    if let Some(v) = same
        .iter()
        .find(|v| !a.is_empty() && norm_channel(&v.channel) == a)
    {
        return Some(v);
    }
    if let Some(v) = same.first() {
        return Some(v);
    }
    results
        .first()
        .filter(|v| !a.is_empty() && norm_channel(&v.channel) == a && norm(&v.title).contains(&t))
}

/// The language this computer reads, as an `Accept-Language` header.
fn accept_language() -> String {
    let lang = std::env::var("LC_ALL")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("LANG").ok())
        .unwrap_or_default();
    let code = lang.split(['.', '@']).next().unwrap_or("");
    let ok = !code.is_empty()
        && code.len() <= 12
        && code.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_')
        && !matches!(code, "C" | "POSIX");
    if !ok {
        return "en-US,en;q=0.9".into();
    }
    let tag = code.replace('_', "-");
    let base = tag.split('-').next().unwrap_or("en");
    if base == "en" {
        format!("{tag},en;q=0.9")
    } else {
        format!("{tag},{base};q=0.9,en;q=0.5")
    }
}

/// The search page, through curl (argv, no shell, its own 8 s limit and
/// ours around it, at most `PAGE_MAX` bytes kept).
async fn fetch(url: &str) -> Result<String, String> {
    let mut child = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--location",
            "--globoff",
            "--compressed",
            "--max-redirs",
            "3",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            &SEARCH_SECS.to_string(),
            "--user-agent",
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36",
            "--header",
            &format!("Accept-Language: {}", accept_language()),
            // no consent page in between (what a browser that said "reject all" sends)
            "--cookie",
            "SOCS=CAI",
            "--url",
            url,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("curl: {e}"))?;
    let mut page = Vec::new();
    let Some(stdout) = child.stdout.take() else {
        return Err("curl: no output".into());
    };
    let mut capped = stdout.take(PAGE_MAX);
    let read = capped.read_to_end(&mut page);
    match tokio::time::timeout(SEARCH_LIMIT, read).await {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => return Err(format!("curl: {e}")),
        Err(_) => return Err("YouTube didn’t answer in time".into()),
    }
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
    if page.is_empty() {
        return Err("YouTube sent nothing".into());
    }
    Ok(String::from_utf8_lossy(&page).into_owned())
}

// ── this computer: open a page, run a tool ──────────────────────────────────

/// How a tool answered.
#[derive(Debug, PartialEq)]
enum Answer {
    /// not on PATH, or it would not start
    Missing,
    /// its JSON
    Json(Json),
    /// still at it when the time was up
    Slow,
    /// it ended without a readable answer; true when its exit said success
    Silent(bool),
}

/// Run a tool that prints one JSON line (the ewe house rule). One still at
/// it after `TOOL_LIMIT` is killed — unless `keep_if_slow` (it may be busy
/// doing what it was asked; tokio reaps it when it ends).
async fn tool_run(bin: &str, args: &[&str], keep_if_slow: bool) -> Answer {
    if !tools::which(bin) {
        return Answer::Missing;
    }
    let spawned = Command::new(bin)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(!keep_if_slow)
        .spawn();
    let Ok(mut child) = spawned else {
        return Answer::Missing;
    };
    let Some(stdout) = child.stdout.take() else {
        return Answer::Silent(false);
    };
    let mut out = Vec::new();
    let mut capped = stdout.take(PAGE_MAX);
    match tokio::time::timeout(TOOL_LIMIT, capped.read_to_end(&mut out)).await {
        Err(_) => return Answer::Slow,
        Ok(Err(_)) => return Answer::Silent(false),
        Ok(Ok(_)) => {}
    }
    let success = matches!(
        tokio::time::timeout(Duration::from_secs(1), child.wait()).await,
        Ok(Ok(status)) if status.success()
    );
    let text = String::from_utf8_lossy(&out);
    // one JSON line by the house rule; a whole pretty-printed answer is read too
    serde_json::from_str::<Json>(text.trim())
        .ok()
        .or_else(|| {
            text.lines()
                .rev()
                .find_map(|l| serde_json::from_str::<Json>(l).ok())
        })
        .map(Answer::Json)
        .unwrap_or(Answer::Silent(success))
}

/// A tool's JSON answer, None for anything else.
async fn tool_json(bin: &str, args: &[&str]) -> Option<Json> {
    match tool_run(bin, args, false).await {
        Answer::Json(v) => Some(v),
        _ => None,
    }
}

/// After `ewe-browser open`: hand the page to `xdg-open` as well? Only when
/// the browser is not there, said no, or failed. One still busy is most
/// likely opening it — a second opener would show the page twice.
fn try_another(a: &Answer) -> bool {
    match a {
        Answer::Missing => true,
        Answer::Json(v) => v["ok"] != true,
        Answer::Slow => false,
        Answer::Silent(success) => !success,
    }
}

/// Open a web page here: the ewe browser (`ewe-browser open <url>`), else
/// whatever `xdg-open` picks. Only links built or checked here come in.
async fn open_here(url: &str) -> bool {
    if !web_link_ok(url) {
        return false;
    }
    if !try_another(&tool_run("ewe-browser", &["open", url], true).await) {
        return true;
    }
    tools::spawn_reaped("xdg-open", &[url])
}

// ── phone → PC ──────────────────────────────────────────────────────────────

/// What the phone's player says.
#[derive(Debug, Default)]
struct PhoneMedia {
    player: String,
    title: String,
    artist: String,
    /// ms, as the daemon reckons it now
    position: i64,
    playing: bool,
}

async fn phone_media(bus: &Bus, id: &str) -> Result<PhoneMedia, String> {
    let path = format!("{}/mprisremote", dev_path(id)?);
    let p = bus.get_all(&path, MPRIS_REMOTE).await?;
    let text = |k: &str| p.get(k).and_then(Json::as_str).unwrap_or("").to_string();
    Ok(PhoneMedia {
        player: text("player"),
        title: text("title"),
        artist: text("artist"),
        position: p.get("position").and_then(Json::as_i64).unwrap_or(0),
        playing: p.get("isPlaying").and_then(Json::as_bool).unwrap_or(false),
    })
}

/// The position once the phone has stopped: its own report of where it
/// paused (the daemon counts on from the last report while it believes the
/// phone plays). At most ~1 s of asking; the last reading if it never says.
async fn stopped_at(bus: &Bus, id: &str) -> Option<i64> {
    let mut last = None;
    for _ in 0..7 {
        tokio::time::sleep(Duration::from_millis(150)).await;
        if let Ok(m) = phone_media(bus, id).await {
            last = Some(m.position);
            if !m.playing {
                break;
            }
        }
    }
    last
}

/// Undo our pause: nothing moved, so the phone plays on as it was.
async fn play_again(bus: &Bus, id: &str, we_paused: bool) {
    if we_paused {
        let _ = phone_action(bus, id, "Play").await;
    }
}

async fn phone_action(bus: &Bus, id: &str, action: &str) -> Result<(), String> {
    let path = format!("{}/mprisremote", dev_path(id)?);
    bus.call(&path, MPRIS_REMOTE, "sendAction", &(action,))
        .await
        .map(|_| ())
}

/// What to do when the page could not be moved: try the mirror, and if it
/// does not open, this.
#[derive(Debug, PartialEq)]
pub enum Otherwise {
    /// YouTube, but which video was not certain: its search, here
    Search(String),
    CannotMove,
}

pub enum Next {
    Done(Json),
    /// the phone's screen in its window (the `--screen` path, default
    /// options), else `Otherwise`
    Mirror {
        device: String,
        otherwise: Otherwise,
    },
}

/// Everything up to the mirror.
pub async fn plan(bus: &Bus, wanted: Option<&str>) -> Next {
    let (id, name) = match phone_in_reach(bus, wanted).await {
        Ok(p) => p,
        Err(e) => return Next::Done(e),
    };
    let m = match phone_media(bus, &id).await {
        Ok(m) => m,
        Err(_) => {
            return Next::Done(err(
                "nothing-playing",
                &format!("{name} isn’t sharing what it plays."),
            ))
        }
    };
    if m.player.is_empty() || m.title.trim().is_empty() {
        return Next::Done(err(
            "nothing-playing",
            &format!("Nothing is playing on {name}."),
        ));
    }
    if !is_youtube(&m.player) {
        return Next::Mirror {
            device: id,
            otherwise: Otherwise::CannotMove,
        };
    }
    // The phone stops first — the search takes seconds, and a position read
    // before it would be that far behind — and the page opens exactly where
    // the phone stopped. A pause that fails leaves the phone playing: then
    // the position is read again just before the page opens, a second ahead
    // as the contract has it, and the answer says `"paused": false`.
    let search = search_url(&m.title, &m.artist);
    let paused = !m.playing || phone_action(bus, &id, "Pause").await.is_ok();
    let we_paused = m.playing && paused;
    let mut position = if we_paused {
        stopped_at(bus, &id).await.unwrap_or(m.position)
    } else {
        m.position
    };
    let found = match fetch(&search).await {
        Ok(page) => pick(&parse_results(&page), &m.title, &m.artist).cloned(),
        Err(e) => {
            eprintln!("ewe-mobile: watch here: {e}");
            None
        }
    };
    let Some(v) = found else {
        // nothing moved: the phone plays on (the mirror, if it comes, shows it)
        play_again(bus, &id, we_paused).await;
        return Next::Mirror {
            device: id,
            otherwise: Otherwise::Search(search),
        };
    };
    if !paused {
        position = phone_media(bus, &id)
            .await
            .map(|m| m.position)
            .unwrap_or(position)
            + 1000;
    }
    let url = watch_url(&v.id, is_youtube_music(&m.player), position.max(0) / 1000);
    if open_here(&url).await {
        return Next::Done(
            json!({ "ok": true, "via": "web", "url": url, "title": v.title, "paused": paused }),
        );
    }
    play_again(bus, &id, we_paused).await;
    Next::Done(err("cannot-move", "No browser here would open the video."))
}

/// The last resort, once the mirror did not open.
pub async fn otherwise(o: Otherwise) -> Json {
    match o {
        Otherwise::Search(url) if open_here(&url).await => json!({
            "ok": false,
            "error": "cannot-move",
            "via": "search",
            "url": url,
            "message": "Couldn’t tell which YouTube video that is. Its search is open here.",
        }),
        _ => err("cannot-move", NOT_HERE),
    }
}

/// The Media page's **Watch here**. The mirror, when it comes to that, is the
/// Screen page's own (`screen_start`, default options), so the page lists
/// and stops it like any other.
#[tauri::command]
pub async fn watch_here(
    link: State<'_, Link>,
    windows: State<'_, screen::Windows>,
    device: String,
) -> Result<Json, String> {
    let next = plan(link.bus().await?, Some(&device)).await;
    match next {
        Next::Done(v) => Ok(v),
        Next::Mirror {
            device,
            otherwise: o,
        } => {
            let opts = crate::adb::ScreenOpts::default();
            match screen::screen_start(link, windows, device, opts).await {
                Ok(how) => Ok(json!({ "ok": true, "via": "screen", "mirror": how })),
                Err(_) => Ok(otherwise(o).await),
            }
        }
    }
}

fn watch_here_cli(args: &[String]) -> Json {
    let device = flag_value(args, "--device");
    let next = tauri::async_runtime::block_on(async {
        match Bus::connect().await {
            Ok(b) => plan(&b.passive(), device.as_deref()).await,
            Err(e) => Next::Done(err("no-device", &e)),
        }
    });
    match next {
        Next::Done(v) => v,
        Next::Mirror {
            device,
            otherwise: o,
        } => {
            // exactly what `ewe-mobile --screen --device <id>` does
            let mirror = screen::headless(&["--screen".into(), "--device".into(), device]);
            if mirror.is_some_and(|m| m["ok"] == true) {
                json!({ "ok": true, "via": "screen" })
            } else {
                tauri::async_runtime::block_on(otherwise(o))
            }
        }
    }
}

// ── PC → phone ──────────────────────────────────────────────────────────────

/// One MPRIS player on the session bus.
#[derive(Debug, Clone, Default)]
pub struct Player {
    /// `org.mpris.MediaPlayer2.<name>`
    pub name: String,
    /// its unique address — every call goes there, never to a name the bus
    /// could start something for
    pub owner: String,
    pub identity: String,
    /// Playing | Paused | Stopped
    pub status: String,
    pub title: String,
    pub url: String,
    /// µs
    pub position: i64,
    /// the process that owns it
    pub pid: Option<u32>,
}

async fn limited<T, E: std::fmt::Display>(
    call: impl std::future::Future<Output = Result<T, E>>,
) -> Option<T> {
    match tokio::time::timeout(PLAYER_LIMIT, call).await {
        Ok(Ok(v)) => Some(v),
        _ => None,
    }
}

async fn player_props(bus: &Bus, owner: &str, iface: &str) -> Option<Map<String, Json>> {
    let reply =
        limited(
            bus.conn()
                .call_method(Some(owner), MPRIS_PATH, Some(PROPS), "GetAll", &(iface,)),
        )
        .await?;
    let props: std::collections::HashMap<String, OwnedValue> = reply.body().deserialize().ok()?;
    Some(props.iter().map(|(k, v)| (k.clone(), to_json(v))).collect())
}

async fn player_prop(bus: &Bus, owner: &str, iface: &str, prop: &str) -> Option<Json> {
    let reply = limited(bus.conn().call_method(
        Some(owner),
        MPRIS_PATH,
        Some(PROPS),
        "Get",
        &(iface, prop),
    ))
    .await?;
    let v: OwnedValue = reply.body().deserialize().ok()?;
    Some(to_json(&v))
}

/// The players on the bus — not kdeconnectd's own (the phone's players,
/// mirrored onto this bus) and not playerctld (a copy of another).
pub async fn players(bus: &Bus) -> Vec<Player> {
    let Some(dbus) = limited(zbus::fdo::DBusProxy::new(bus.conn())).await else {
        return Vec::new();
    };
    let Some(names) = limited(dbus.list_names()).await else {
        return Vec::new();
    };
    let daemon = bus.owner().await;
    let mut out = Vec::new();
    for n in names.iter().map(|n| n.as_str().to_string()) {
        if !n.starts_with(MPRIS_PREFIX)
            || n.starts_with("org.mpris.MediaPlayer2.kdeconnect")
            || n == "org.mpris.MediaPlayer2.playerctld"
        {
            continue;
        }
        let Ok(bus_name) = zbus::names::BusName::try_from(n.as_str()) else {
            continue;
        };
        let Some(owner) = limited(dbus.get_name_owner(bus_name.clone())).await else {
            continue;
        };
        let owner = owner.as_str().to_string();
        if daemon.as_deref() == Some(owner.as_str()) {
            continue;
        }
        let Some(p) = player_props(bus, &owner, MPRIS_PLAYER).await else {
            continue;
        };
        let meta = p.get("Metadata").cloned().unwrap_or(Json::Null);
        let position = match p.get("Position").and_then(Json::as_i64) {
            Some(x) => x,
            None => player_prop(bus, &owner, MPRIS_PLAYER, "Position")
                .await
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
        };
        let identity = player_prop(bus, &owner, MPRIS_ROOT, "Identity")
            .await
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_default();
        let pid = limited(dbus.get_connection_unix_process_id(bus_name)).await;
        out.push(Player {
            name: n.clone(),
            owner,
            identity,
            status: p
                .get("PlaybackStatus")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string(),
            title: meta
                .get("xesam:title")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string(),
            url: meta
                .get("xesam:url")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string(),
            position,
            pid,
        });
        if out.len() >= 32 {
            break;
        }
    }
    out
}

/// The order to try them in: what plays, else what is paused — the most
/// recent first (playerctld's order when it runs, else the newest
/// connection to the bus).
pub fn candidates(players: &[Player], recent: &[String]) -> Vec<Player> {
    let serial = |p: &Player| {
        p.owner
            .rsplit('.')
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0)
    };
    let rank = |p: &Player| {
        recent
            .iter()
            .position(|r| *r == p.name)
            .unwrap_or(usize::MAX)
    };
    let mut playing: Vec<Player> = players
        .iter()
        .filter(|p| p.status == "Playing")
        .cloned()
        .collect();
    if playing.is_empty() {
        playing = players
            .iter()
            .filter(|p| p.status == "Paused")
            .cloned()
            .collect();
    }
    playing.sort_by(|a, b| rank(a).cmp(&rank(b)).then(serial(b).cmp(&serial(a))));
    playing
}

/// playerctld's `PlayerNames`, most recent first, when it runs.
async fn recent_players(bus: &Bus) -> Vec<String> {
    const CTL: &str = "org.mpris.MediaPlayer2.playerctld";
    let Some(dbus) = limited(zbus::fdo::DBusProxy::new(bus.conn())).await else {
        return Vec::new();
    };
    let Ok(name) = zbus::names::BusName::try_from(CTL) else {
        return Vec::new();
    };
    let Some(owner) = limited(dbus.get_name_owner(name)).await else {
        return Vec::new();
    };
    player_prop(
        bus,
        owner.as_str(),
        "com.github.altdesktop.playerctld",
        "PlayerNames",
    )
    .await
    .and_then(|v| v.as_array().cloned())
    .map(|a| {
        a.iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect()
    })
    .unwrap_or_default()
}

/// `org.mpris.MediaPlayer2.chromium.instance2936` → 2936.
pub fn chromium_pid(name: &str) -> Option<u32> {
    name.strip_prefix("org.mpris.MediaPlayer2.chromium.instance")?
        .parse()
        .ok()
}

/// Is this player the ewe browser? Its Chromium MPRIS is named after the
/// browser's pid (`ewe-browser status` → `pid`), or it says so.
pub fn is_ewe_browser(p: &Player, browser_pid: Option<u32>) -> bool {
    let by_pid = browser_pid.is_some_and(|b| chromium_pid(&p.name) == Some(b) || p.pid == Some(b));
    by_pid || p.identity.to_lowercase().contains("ewe")
}

/// The tab that plays, from `ewe-browser tabs`: the audible one; of several,
/// the one whose title holds the player's title; with none audible (paused),
/// a tab whose title holds it.
pub fn tab_url(tabs: &Json, title: &str) -> Option<String> {
    let t = norm(title);
    let holds =
        |tab: &Json| !t.is_empty() && norm(tab["title"].as_str().unwrap_or("")).contains(&t);
    let web: Vec<&Json> = tabs["tabs"]
        .as_array()?
        .iter()
        .filter(|x| x["url"].as_str().is_some_and(web_link_ok))
        .collect();
    let audible: Vec<&Json> = web
        .iter()
        .copied()
        .filter(|x| x["audible"] == true)
        .collect();
    let pick = match audible.len() {
        1 => Some(audible[0]),
        0 => web.iter().copied().find(|x| holds(x)),
        _ => audible
            .iter()
            .copied()
            .find(|x| holds(x))
            .or(audible.first().copied()),
    }?;
    pick["url"].as_str().map(String::from)
}

/// The host of an http(s) URL, lower case, without port or user.
fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or("");
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = auth.rsplit('@').next().unwrap_or("");
    host.split(':').next().unwrap_or("").to_ascii_lowercase()
}

fn on(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

/// The URL that starts at `secs`: YouTube `t=<s>`, Vimeo `#t=<s>s`; any
/// other page as it is.
pub fn with_seek(url: &str, secs: i64) -> String {
    if secs <= 0 {
        return url.to_string();
    }
    let host = host_of(url);
    let (base, frag) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    if on(&host, "youtube.com") || on(&host, "youtu.be") || on(&host, "youtube-nocookie.com") {
        let (path, query) = base.split_once('?').unwrap_or((base, ""));
        let mut params: Vec<&str> = query
            .split('&')
            .filter(|p| !p.is_empty() && *p != "t" && !p.starts_with("t="))
            .collect();
        let t = format!("t={secs}");
        params.push(&t);
        let mut out = format!("{path}?{}", params.join("&"));
        if let Some(f) = frag {
            out.push('#');
            out.push_str(f);
        }
        return out;
    }
    if on(&host, "vimeo.com") {
        return format!("{base}#t={secs}s");
    }
    url.to_string()
}

/// `--watch-on-phone`: send what plays here to the phone and pause it here.
pub async fn watch_on_phone(bus: &Bus, wanted: Option<&str>) -> Json {
    let (id, name) = match phone_in_reach(bus, wanted).await {
        Ok(p) => p,
        Err(e) => return e,
    };
    let all = players(bus).await;
    let recent = recent_players(bus).await;
    let list = candidates(&all, &recent);
    if list.is_empty() {
        nothing_to_move(bus, &id).await;
        return err("nothing-playing", "Nothing is playing on this computer.");
    }
    // the ewe browser is asked only when one of them may be it
    let mut browser: Option<Option<u32>> = None;
    let mut tabs: Option<Option<Json>> = None;
    for p in &list {
        let mut url = Some(p.url.clone()).filter(|u| web_link_ok(u));
        if url.is_none()
            && (chromium_pid(&p.name).is_some() || p.identity.to_lowercase().contains("ewe"))
        {
            if browser.is_none() {
                browser = Some(
                    tool_json("ewe-browser", &["status"])
                        .await
                        .filter(|v| v["running"] == true)
                        .and_then(|v| v["pid"].as_u64())
                        .and_then(|n| u32::try_from(n).ok()),
                );
            }
            if is_ewe_browser(p, browser.flatten()) {
                if tabs.is_none() {
                    tabs = Some(tool_json("ewe-browser", &["tabs"]).await);
                }
                url = tabs
                    .as_ref()
                    .and_then(|t| t.as_ref())
                    .and_then(|t| tab_url(t, &p.title));
            }
        }
        let Some(url) = url else { continue };
        let url = with_seek(&url, p.position.max(0) / 1_000_000);
        let path = match dev_path(&id) {
            Ok(d) => format!("{d}/share"),
            Err(m) => return err("no-device", &m),
        };
        if let Err(e) = bus.call(&path, SHARE, "shareUrl", &(url.as_str(),)).await {
            return err("away", &format!("{name} didn’t take it: {e}"));
        }
        // here it stops once the phone has it
        let _ = limited(bus.conn().call_method(
            Some(p.owner.as_str()),
            MPRIS_PATH,
            Some(MPRIS_PLAYER),
            "Pause",
            &(),
        ))
        .await;
        let player = if p.identity.is_empty() {
            p.name.trim_start_matches(MPRIS_PREFIX).to_string()
        } else {
            p.identity.clone()
        };
        return json!({ "ok": true, "url": url, "player": player });
    }
    nothing_to_move(bus, &id).await;
    let who = list
        .first()
        .map(|p| {
            if p.identity.is_empty() {
                "The player".to_string()
            } else {
                p.identity.clone()
            }
        })
        .unwrap_or_default();
    err(
        "no-url",
        &format!("{who} doesn’t say which page it plays, so it can’t move to the phone."),
    )
}

/// The phone shows why nothing came: "Nothing on <this PC> can move to the phone".
async fn nothing_to_move(bus: &Bus, id: &str) {
    let me = kdc::status_of(bus).await["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("this computer")
        .to_string();
    if let Ok(d) = dev_path(id) {
        let text = format!("Nothing on {me} can move to the phone");
        let _ = bus
            .call(&format!("{d}/ping"), PING, "sendPing", &(text.as_str(),))
            .await;
    }
}

// ── the command line ────────────────────────────────────────────────────────

/// Is this a `--watch-here`/`--watch-on-phone` run? Then its one JSON line.
pub fn headless(args: &[String]) -> Option<Json> {
    let has = |f: &str| args.iter().take_while(|a| *a != "--").any(|a| a == f);
    if has("--watch-here") {
        return Some(watch_here_cli(args));
    }
    if has("--watch-on-phone") {
        let device = flag_value(args, "--device");
        return Some(tauri::async_runtime::block_on(async {
            match Bus::connect().await {
                Ok(b) => watch_on_phone(&b.passive(), device.as_deref()).await,
                Err(e) => err("no-device", &e),
            }
        }));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = include_str!("../../tests/fixtures/yt-search.html");
    const PAGE_LOCKUP: &str = include_str!("../../tests/fixtures/yt-search-lockup.html");

    fn v(id: &str, title: &str, channel: &str) -> Video {
        Video {
            id: id.into(),
            title: title.into(),
            channel: channel.into(),
        }
    }

    #[test]
    fn the_saved_search_page_reads_in_order() {
        // a real search page, trimmed (tests/fixtures/yt-search.html): the
        // shorts shelf and the lockup are skipped, the decoy mention of
        // ytInitialData before the real one too
        let r = parse_results(PAGE);
        let ids: Vec<&str> = r.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "dQw4w9WgXcQ",
                "3BFTio5296w",
                "RrESvSRNpeo",
                "XGxIE1hr0w4",
                "rTga41r3a4s"
            ]
        );
        assert_eq!(
            r[0].title,
            "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)"
        );
        assert_eq!(r[0].channel, "Rick Astley");
        assert_eq!(
            r[2].title,
            "【日本語字幕】Rick Astley - Never Gonna Give You Up"
        );
        assert_eq!(r[3].channel, "BBC");
    }

    /// A whole search page, saved by hand, read the same way — for checking
    /// the parser against what YouTube sends today:
    ///   curl -sL --compressed -b SOCS=CAI 'https://www.youtube.com/results?search_query=…' > page.html
    ///   EWE_MOBILE_YT_PAGE=page.html cargo test a_whole_saved_page -- --ignored --nocapture
    #[test]
    #[ignore = "needs EWE_MOBILE_YT_PAGE, a search page saved by hand"]
    fn a_whole_saved_page() {
        let path = std::env::var("EWE_MOBILE_YT_PAGE").expect("EWE_MOBILE_YT_PAGE");
        let page = std::fs::read_to_string(path).expect("the page");
        let r = parse_results(&page);
        for x in r.iter().take(5) {
            println!("{} | {} | {}", x.id, x.title, x.channel);
        }
        println!("{} results", r.len());
        assert!(!r.is_empty());
    }

    /// The real search, over the network, as `--watch-here` makes it (curl
    /// with its argv and limits), for a public video:
    ///   cargo test live_search -- --ignored --nocapture
    #[test]
    #[ignore = "fetches YouTube's search page over the network"]
    fn live_search() {
        let title = "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)";
        let page = tauri::async_runtime::block_on(fetch(&search_url(title, "Rick Astley")))
            .expect("the search page");
        if let Ok(to) = std::env::var("EWE_MOBILE_YT_SAVE") {
            std::fs::write(to, &page).expect("the copy");
        }
        let r = parse_results(&page);
        println!("{} bytes, {} results", page.len(), r.len());
        let found = pick(&r, title, "Rick Astley").expect("the video");
        println!("found {} | {} | {}", found.id, found.title, found.channel);
        assert_eq!(found.id, "dQw4w9WgXcQ");
    }

    #[test]
    fn the_newer_page_reads_the_same() {
        // the same search on a visit that got lockupViewModel results
        // (tests/fixtures/yt-search-lockup.html, trimmed from a real fetch):
        // a channel and a mix among them are not videos
        let r = parse_results(PAGE_LOCKUP);
        let ids: Vec<&str> = r.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "dQw4w9WgXcQ",
                "LLFhKaqnWwk",
                "3BFTio5296w",
                "RrESvSRNpeo",
                "XGxIE1hr0w4"
            ]
        );
        assert_eq!(r[0].channel, "Rick Astley");
        assert_eq!(r[4].channel, "BBC");
        let title = "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)";
        assert_eq!(pick(&r, title, "Rick Astley").unwrap().id, "dQw4w9WgXcQ");
        assert_eq!(
            pick(&r, "Never Gonna Give You Up (2022 Remaster)", "Rick Astley")
                .unwrap()
                .id,
            "3BFTio5296w"
        );
    }

    #[test]
    fn the_phone_s_video_is_found() {
        let r = parse_results(PAGE);
        let id = |t: &str, a: &str| pick(&r, t, a).map(|x| x.id.clone());
        // its own title, as the phone says it
        assert_eq!(
            id(
                "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)",
                "Rick Astley"
            )
            .as_deref(),
            Some("dQw4w9WgXcQ")
        );
        // case and spaces do not count
        assert_eq!(
            id("  never gonna give you up   (2022 REMASTER)", "rick astley").as_deref(),
            Some("3BFTio5296w")
        );
        // no title equal: the first result, when it contains the phone's
        // title and is on the phone's channel — not on another channel, not
        // without one (a short title is part of many others)
        assert_eq!(
            id("Never Gonna Give You Up", "Rick Astley").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(id("Never Gonna Give You Up", "Someone Else"), None);
        assert_eq!(id("Never Gonna Give You Up", ""), None);
        assert_eq!(id("Up", "Rick Astley").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(id("Up", "BBC"), None);
        // nothing like it: none (the search page is opened instead)
        assert_eq!(id("How sheep are sheared", "Wool Works"), None);
        assert_eq!(id("", "Rick Astley"), None);
    }

    #[test]
    fn the_channel_decides_between_equal_titles() {
        let r = [
            v("aaaaaaaaaaa", "Suliko", "Someone Else"),
            v("bbbbbbbbbbb", "suliko", "Trio Mandili"),
            v("ccccccccccc", "Suliko", "Trio Mandili - Topic"),
        ];
        assert_eq!(
            pick(&r, "Suliko", "Trio Mandili").unwrap().id,
            "bbbbbbbbbbb"
        );
        assert_eq!(pick(&r, "Suliko", "").unwrap().id, "aaaaaaaaaaa");
        assert_eq!(pick(&r, "Suliko", "Nobody").unwrap().id, "aaaaaaaaaaa");
        let topic = [
            v("aaaaaaaaaaa", "Suliko", "X"),
            v("ccccccccccc", "Suliko", "Trio Mandili - Topic"),
        ];
        assert_eq!(
            pick(&topic, "Suliko", "Trio Mandili").unwrap().id,
            "ccccccccccc"
        );
    }

    #[test]
    fn a_page_is_only_data() {
        // no ytInitialData, a broken one, one too short to be anything
        assert!(parse_results("<html>nothing</html>").is_empty());
        assert!(parse_results("var ytInitialData = {\"contents\": [").is_empty());
        assert!(parse_results("ytInitialData").is_empty());
        // window["…"] spelling, ids that are not ids, a title made of runs
        let page = r#"<script>window["ytInitialData"] = {"contents":[
            {"videoRenderer":{"videoId":"../../etc/x","title":{"runs":[{"text":"a"}]}}},
            {"videoRenderer":{"videoId":"abcdefghijk","title":{"runs":[{"text":"Part "},{"text":"two"}]},
              "longBylineText":{"simpleText":"Chan"}}},
            {"videoRenderer":{"videoId":42}}
        ]};</script>"#;
        assert_eq!(parse_results(page), [v("abcdefghijk", "Part two", "Chan")]);
        // deep nesting past serde's limit is refused, not followed
        let deep = format!(
            "var ytInitialData = {}1{};",
            "{\"a\":".repeat(400),
            "}".repeat(400)
        );
        assert!(parse_results(&deep).is_empty());
    }

    #[test]
    fn urls_built_here() {
        assert_eq!(
            search_url("Never Gonna Give You Up", "Rick Astley"),
            "https://www.youtube.com/results?search_query=Never+Gonna+Give+You+Up+Rick+Astley"
        );
        assert_eq!(
            search_url("a&b=c#d\n", "ა"),
            "https://www.youtube.com/results?search_query=a%26b%3Dc%23d+%E1%83%90"
        );
        assert_eq!(
            watch_url("dQw4w9WgXcQ", false, 65),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=65"
        );
        assert_eq!(
            watch_url("dQw4w9WgXcQ", true, 1),
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&t=1"
        );
        assert!(is_youtube("YouTube") && is_youtube("YouTube Music") && !is_youtube("Spotify"));
        assert!(is_youtube_music("YouTube Music") && !is_youtube_music("YouTube"));
        assert!(
            video_id_ok("dQw4w9WgXcQ") && !video_id_ok("dQw4w9WgXc") && !video_id_ok("dQw4w9WgXc/")
        );
    }

    #[test]
    fn the_seek_goes_where_the_site_reads_it() {
        assert_eq!(
            with_seek("https://www.youtube.com/watch?v=dQw4w9WgXcQ", 42),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42"
        );
        assert_eq!(
            with_seek(
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10s&list=x#c",
                42
            ),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=x&t=42#c"
        );
        assert_eq!(
            with_seek("https://youtu.be/dQw4w9WgXcQ", 7),
            "https://youtu.be/dQw4w9WgXcQ?t=7"
        );
        assert_eq!(
            with_seek("https://music.youtube.com/watch?v=dQw4w9WgXcQ", 3),
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&t=3"
        );
        assert_eq!(
            with_seek("https://vimeo.com/76979871", 90),
            "https://vimeo.com/76979871#t=90s"
        );
        assert_eq!(
            with_seek("https://vimeo.com/76979871#t=5s", 90),
            "https://vimeo.com/76979871#t=90s"
        );
        assert_eq!(
            with_seek("https://example.org/v?t=1", 90),
            "https://example.org/v?t=1"
        );
        assert_eq!(
            with_seek("https://notyoutube.com/watch", 90),
            "https://notyoutube.com/watch"
        );
        assert_eq!(
            with_seek("https://www.youtube.com/watch?v=x", 0),
            "https://www.youtube.com/watch?v=x"
        );
    }

    fn player(name: &str, owner: &str, status: &str) -> Player {
        Player {
            name: name.into(),
            owner: owner.into(),
            status: status.into(),
            ..Player::default()
        }
    }

    #[test]
    fn what_plays_goes_first_then_the_newest_paused() {
        let ps = [
            player("org.mpris.MediaPlayer2.a", ":1.10", "Paused"),
            player("org.mpris.MediaPlayer2.b", ":1.90", "Paused"),
            player("org.mpris.MediaPlayer2.c", ":1.50", "Stopped"),
        ];
        let names = |l: Vec<Player>| l.into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(
            names(candidates(&ps, &[])),
            ["org.mpris.MediaPlayer2.b", "org.mpris.MediaPlayer2.a"]
        );
        // playerctld knows better
        assert_eq!(
            names(candidates(&ps, &["org.mpris.MediaPlayer2.a".into()])),
            ["org.mpris.MediaPlayer2.a", "org.mpris.MediaPlayer2.b"]
        );
        let mut playing = ps.to_vec();
        playing[0].status = "Playing".into();
        assert_eq!(
            names(candidates(&playing, &[])),
            ["org.mpris.MediaPlayer2.a"]
        );
        assert!(candidates(
            &[player("org.mpris.MediaPlayer2.c", ":1.5", "Stopped")],
            &[]
        )
        .is_empty());
    }

    #[test]
    fn the_ewe_browser_and_its_tab() {
        let mut p = player(
            "org.mpris.MediaPlayer2.chromium.instance2936",
            ":1.7",
            "Playing",
        );
        assert_eq!(chromium_pid(&p.name), Some(2936));
        assert!(is_ewe_browser(&p, Some(2936)));
        assert!(!is_ewe_browser(&p, Some(1)));
        assert!(!is_ewe_browser(&p, None));
        p.pid = Some(1);
        assert!(is_ewe_browser(&p, Some(1)));
        let vscode = player(
            "org.mpris.MediaPlayer2.chromium.instance77",
            ":1.8",
            "Playing",
        );
        assert!(!is_ewe_browser(&vscode, Some(2936)));

        let tabs = json!({ "tabs": [
            { "title": "Files", "url": "app://files/", "audible": true },
            { "title": "Suliko - YouTube", "url": "https://www.youtube.com/watch?v=aaaaaaaaaaa", "audible": false },
            { "title": "Radio", "url": "https://radio.example/live", "audible": true },
        ]});
        // one audible web tab: it, whatever the title
        assert_eq!(
            tab_url(&tabs, "Suliko").as_deref(),
            Some("https://radio.example/live")
        );
        let two = json!({ "tabs": [
            { "title": "Radio", "url": "https://radio.example/live", "audible": true },
            { "title": "Suliko - YouTube", "url": "https://www.youtube.com/watch?v=aaaaaaaaaaa", "audible": true },
        ]});
        assert_eq!(
            tab_url(&two, "suliko").as_deref(),
            Some("https://www.youtube.com/watch?v=aaaaaaaaaaa")
        );
        assert_eq!(
            tab_url(&two, "something else").as_deref(),
            Some("https://radio.example/live")
        );
        // paused (nothing audible): the tab whose title holds the player's
        let paused = json!({ "tabs": [
            { "title": "Mail", "url": "https://mail.example/", "audible": false },
            { "title": "Suliko - YouTube", "url": "https://www.youtube.com/watch?v=aaaaaaaaaaa", "audible": false },
        ]});
        assert_eq!(
            tab_url(&paused, "Suliko").as_deref(),
            Some("https://www.youtube.com/watch?v=aaaaaaaaaaa")
        );
        assert_eq!(tab_url(&paused, ""), None);
        assert_eq!(tab_url(&json!({ "ok": false }), "x"), None);
    }

    #[test]
    fn a_slow_browser_is_not_asked_twice() {
        // xdg-open only when the ewe browser is not there or said no
        assert!(try_another(&Answer::Missing));
        assert!(try_another(&Answer::Json(
            json!({ "ok": false, "error": "not-installed" })
        )));
        assert!(try_another(&Answer::Json(json!({ "weird": 1 }))));
        assert!(try_another(&Answer::Silent(false)));
        assert!(!try_another(&Answer::Json(json!({ "ok": true }))));
        assert!(!try_another(&Answer::Slow));
        assert!(!try_another(&Answer::Silent(true)));
    }

    #[test]
    fn the_language_header_is_well_formed() {
        // whatever the environment says, the header is one plain line
        let h = accept_language();
        assert!(!h.is_empty() && h.bytes().all(|b| b.is_ascii_graphic() || b == b' '));
    }

    #[test]
    fn only_these_runs_are_ours() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(headless(&a(&["--page", "media"])).is_none());
        assert!(headless(&a(&["--send-text", "--", "--watch-here"])).is_none());
    }
}
