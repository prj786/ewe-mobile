//! The debugging link to the phone (RFC-012 §3.4, A2–A4): `adb` over Wi-Fi
//! and `scrcpy` on top of it — the phone's screen in a window (C3, C4 in
//! `docs/ECOSYSTEM.md`). Since C3′ (`docs/FEATURE-RICH.md`) a phone app
//! opens INSIDE that window: started on the phone's own screen, the mirror
//! focused (or opened for it). The per-app virtual displays are gone — the
//! owner: "running installed apps not really working".
//!
//! What this file never does: keep a key (adb's stays adb's, in
//! `~/.android`), pair without the six digits the person read off the phone,
//! run anything through a shell, or wait for good — every call has a limit.
//! Both tools are optional: when they are missing, the page offers them
//! through Komble (`komble --search=…`, the house's way).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value as Json};
use tokio::process::Command;

use crate::tools;

/// adb answers from its server in milliseconds; a network call (pair,
/// connect) can take a few seconds. `scrcpy --list-apps` took 12.5 s on the
/// owner's phone.
pub const QUICK: Duration = Duration::from_secs(10);
const NETWORK: Duration = Duration::from_secs(25);
const LIST_APPS: Duration = Duration::from_secs(60);

pub const SCREEN_CLASS: &str = "ewe-mobile-screen";

// ── the tools ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct Tools {
    pub adb: Option<PathBuf>,
    pub scrcpy: Option<PathBuf>,
}

fn find(bin: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join(bin))
            .find(|p| p.is_file())
    })
}

pub fn tools() -> Tools {
    Tools {
        adb: find("adb"),
        scrcpy: find("scrcpy"),
    }
}

pub fn tools_json(t: &Tools) -> Json {
    json!({
        "adb": t.adb.is_some(),
        "scrcpy": t.scrcpy.is_some(),
        "packages": ["android-tools", "scrcpy"],
    })
}

/// Hand the missing package to Komble (what every ewe app does for a
/// package it wants). False: Komble is not installed either.
pub fn offer_tools(t: &Tools) -> bool {
    let want = if t.adb.is_none() {
        "android-tools"
    } else {
        "scrcpy"
    };
    Path::new("/usr/bin/komble").is_file()
        && tools::spawn_reaped("/usr/bin/komble", &[&format!("--search={want}")])
}

// ── running adb ─────────────────────────────────────────────────────────────

pub struct Out {
    pub stdout: String,
    pub stderr: String,
}

/// Run adb with these arguments and a time limit; a run past the limit is
/// killed and reported as such.
pub async fn adb(args: &[&str], limit: Duration) -> Result<Out, String> {
    let Some(bin) = tools().adb else {
        return Err("no-adb-tools".into());
    };
    let child = Command::new(&bin)
        .args(args)
        .env("LANG", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(limit, child).await {
        Ok(Ok(o)) => Ok(Out {
            stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
        }),
        Ok(Err(e)) => Err(format!("adb didn’t start: {e}")),
        Err(_) => Err("adb didn’t answer in time.".into()),
    }
}

pub const LINK_LOST: &str = "The debugging link dropped. Try again.";

/// Did adb itself fail — the phone offline, unauthorized, not found, the
/// connection closed — rather than the command run on the phone? adb says
/// so on stderr in lower case (`error: device offline`); a phone's own
/// commands write `Error:` or an exception.
pub fn link_lost(out: &Out) -> bool {
    out.stderr
        .lines()
        .map(str::trim)
        .any(|l| l.starts_with("error:") || l.starts_with("adb: error"))
}

/// `adb -s <serial> shell <words>` — an error when the link is gone, never
/// the empty answer of a phone that wasn't there.
pub async fn shell(serial: &str, words: &[&str], limit: Duration) -> Result<Out, String> {
    let mut args = vec!["-s", serial, "shell"];
    args.extend_from_slice(words);
    let out = adb(&args, limit).await?;
    if link_lost(&out) {
        return Err(LINK_LOST.into());
    }
    Ok(out)
}

// ── what adb says, parsed ───────────────────────────────────────────────────

/// A phone found by mDNS: `_adb-tls-connect` (ready to connect once paired)
/// or `_adb-tls-pairing` (its pairing dialog is open right now).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Service {
    pub name: String,
    /// `connect` | `pairing`
    pub kind: String,
    pub host: String,
    pub port: u16,
}

/// `adb mdns services`:
/// ```text
/// List of discovered mdns services
/// adb-0A1B2C3D4E5F6G-AbCdEf    _adb-tls-connect._tcp    192.168.1.5:39855
/// ```
pub fn parse_services(text: &str) -> Vec<Service> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut parts = line.split(['\t', ' ']).filter(|s| !s.is_empty());
        let (Some(name), Some(kind), Some(addr)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let kind = if kind.starts_with("_adb-tls-connect") {
            "connect"
        } else if kind.starts_with("_adb-tls-pairing") {
            "pairing"
        } else {
            continue;
        };
        let Some((host, port)) = split_addr(addr) else {
            continue;
        };
        if !name_ok(name) {
            continue;
        }
        out.push(Service {
            name: name.to_string(),
            kind: kind.into(),
            host,
            port,
        });
    }
    out
}

/// `host:port` or `[v6]:port`.
fn split_addr(addr: &str) -> Option<(String, u16)> {
    let (h, p) = addr.rsplit_once(':')?;
    let port: u16 = p.parse().ok()?;
    let host = h.trim_matches(['[', ']']);
    host_ok(host).then(|| (host.to_string(), port))
}

/// A host adb will take and nothing else can hide in: an IPv4/IPv6 literal
/// or a hostname (letters, digits, `.`, `-`, `%` for a v6 scope).
pub fn host_ok(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'%' | b'_'))
        && !h.starts_with('-')
}

fn name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 128
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// One line of `adb devices -l`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Device {
    pub serial: String,
    /// `device` | `offline` | `unauthorized` | …
    pub state: String,
    pub model: String,
    pub product: String,
}

/// ```text
/// List of devices attached
/// adb-0A1B2C3D4E5F6G-AbCdEf._adb-tls-connect._tcp device product:komodo model:Pixel_9_Pro_XL device:komodo transport_id:3
/// ```
pub fn parse_devices(text: &str) -> Vec<Device> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with("List of devices") || line.starts_with('*') {
            continue; // the heading; "* daemon started successfully"
        }
        let mut parts = line.split_whitespace();
        let (Some(serial), Some(state)) = (parts.next(), parts.next()) else {
            continue;
        };
        let mut d = Device {
            serial: serial.into(),
            state: state.into(),
            model: String::new(),
            product: String::new(),
        };
        for kv in parts {
            if let Some(m) = kv.strip_prefix("model:") {
                d.model = m.into();
            } else if let Some(p) = kv.strip_prefix("product:") {
                d.product = p.into();
            }
        }
        out.push(d);
    }
    out
}

/// `adb pair` → the guid it paired with, or adb's words for what went wrong.
pub fn parse_pair(out: &Out) -> Result<String, String> {
    let text = format!("{}\n{}", out.stdout, out.stderr);
    if let Some(l) = text.lines().find(|l| l.contains("Successfully paired")) {
        let guid = l
            .split("guid=")
            .nth(1)
            .map(|g| g.trim_end_matches(']').trim().to_string());
        return Ok(guid.unwrap_or_default());
    }
    let msg = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("adb said nothing");
    Err(
        if msg.contains("protocol fault") || msg.contains("failed") && msg.contains("pair") {
            "The phone refused the code. Read the six digits again — each attempt gets a new code."
                .into()
        } else {
            msg.to_string()
        },
    )
}

/// `adb connect` → ok when connected (or already was).
pub fn parse_connect(out: &Out) -> Result<(), String> {
    let text = format!("{}\n{}", out.stdout, out.stderr);
    if text.contains("connected to")
        && !text.contains("cannot connect")
        && !text.contains("failed to connect")
    {
        return Ok(());
    }
    Err(text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("adb said nothing")
        .to_string())
}

/// Letters and digits only, lower-case: how "Pixel 9 Pro XL" and
/// `Pixel_9_Pro_XL` become the same word.
fn squash(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .flat_map(char::to_lowercase)
        .collect()
}

/// Which adb device is this KDE Connect phone? By model against the
/// phone's name (people rarely rename a Pixel); failing that, the only one
/// there is. None: several and none of them says so.
pub fn match_device<'a>(devices: &'a [Device], phone_name: &str) -> Option<&'a Device> {
    let ready: Vec<&Device> = devices.iter().filter(|d| d.state == "device").collect();
    let name = squash(phone_name);
    if !name.is_empty() {
        if let Some(d) = ready.iter().find(|d| {
            let m = squash(&d.model);
            !m.is_empty() && (m == name || name.contains(&m) || m.contains(&name))
        }) {
            return Some(d);
        }
    }
    (ready.len() == 1).then(|| ready[0])
}

/// Has adb ever paired with this phone (or any)? adb keeps its TLS pairings
/// in `~/.android/adb_known_hosts.pb`, one guid per phone — the same guid
/// the mDNS service is named after. Read, never written.
pub fn known_hosts() -> Vec<u8> {
    std::fs::read(tools::home().join(".android/adb_known_hosts.pb")).unwrap_or_default()
}

pub fn is_known(hosts: &[u8], guid: &str) -> bool {
    !guid.is_empty() && hosts.windows(guid.len()).any(|w| w == guid.as_bytes())
}

// ── the link, as a whole ────────────────────────────────────────────────────

/// The port adb's server listens on (`ANDROID_ADB_SERVER_PORT`, as adb reads
/// it; 5037).
pub fn server_port() -> u16 {
    std::env::var("ANDROID_ADB_SERVER_PORT")
        .ok()
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or(5037)
}

/// Is an adb server listening on `port` (this machine)? Asks nothing of it.
pub async fn server_up_at(port: u16) -> bool {
    let probe = tokio::net::TcpStream::connect(("127.0.0.1", port));
    matches!(
        tokio::time::timeout(Duration::from_millis(500), probe).await,
        Ok(Ok(_))
    )
}

/// Is adb's server running? Every adb command that talks to it (`devices`,
/// `mdns services`) starts one when there is none — a look that must not
/// leave a server behind asks this first.
pub async fn server_up() -> bool {
    server_up_at(server_port()).await
}

/// [`status`] that never starts adb's server (a look: the Media page, the
/// Apps page, the clipboard's state, `--adb-status`). With no server
/// running there is no link: the tools and whether adb has ever paired.
pub async fn status_passive(phone_name: &str) -> Json {
    if tools().adb.is_some() && !server_up().await {
        return not_running();
    }
    status(phone_name).await
}

/// What a look says with adb's server down: no link, no services.
fn not_running() -> Json {
    let t = tools();
    json!({
        "ok": true,
        "tools": tools_json(&t),
        "paired": known_hosts().len() > 8,
        "connected": false,
        "serial": "",
        "model": "",
        "services": [],
        "devices": [],
        "server": false,
    })
}

/// Everything the Screen page says: the tools, what mDNS sees, whether this
/// computer is paired, which device is the phone. Talks to adb's server —
/// which starts one when none runs: looks go through [`status_passive`].
pub async fn status(phone_name: &str) -> Json {
    let t = tools();
    let mut v = json!({
        "ok": true,
        "tools": tools_json(&t),
        "paired": false,
        "connected": false,
        "serial": "",
        "model": "",
        "services": [],
        "devices": [],
    });
    if t.adb.is_none() {
        return v;
    }
    let hosts = known_hosts();
    let services = match adb(&["mdns", "services"], QUICK).await {
        Ok(o) => parse_services(&o.stdout),
        Err(e) => {
            v["error"] = Json::from(e);
            Vec::new()
        }
    };
    let devices = match adb(&["devices", "-l"], QUICK).await {
        Ok(o) => parse_devices(&o.stdout),
        Err(e) => {
            v["error"] = Json::from(e);
            Vec::new()
        }
    };
    // paired: a phone in reach whose guid adb knows, or — with none in reach
    // right now — any pairing adb has at all
    let paired = services
        .iter()
        .any(|s| s.kind == "connect" && is_known(&hosts, &s.name))
        || devices
            .iter()
            .any(|d| d.state == "device" && d.serial.contains("_adb-tls-connect"))
        || (services.iter().all(|s| s.kind != "connect") && hosts.len() > 8);
    v["paired"] = Json::Bool(paired);
    if let Some(d) = match_device(&devices, phone_name) {
        v["connected"] = Json::Bool(true);
        v["serial"] = Json::from(d.serial.clone());
        v["model"] = Json::from(d.model.replace('_', " "));
    }
    v["services"] = serde_json::to_value(&services).unwrap_or(Json::Array(vec![]));
    v["devices"] = serde_json::to_value(&devices).unwrap_or(Json::Array(vec![]));
    v
}

/// The serial of the phone when the link is up, from a look that starts no
/// server (`--apps`: a list, not an action). None: no link right now.
pub async fn serial_if_up(phone_name: &str) -> Option<String> {
    let st = status_passive(phone_name).await;
    (st["connected"] == true).then(|| st["serial"].as_str().unwrap_or("").to_string())
}

/// The serial to hand scrcpy, or why there is none (a C3 error code).
pub async fn serial_for(phone_name: &str) -> Result<String, (String, String)> {
    let t = tools();
    if t.adb.is_none() || t.scrcpy.is_none() {
        return Err((
            "no-adb-tools".into(),
            "adb and scrcpy are needed for this. Install android-tools and scrcpy.".into(),
        ));
    }
    let st = status(phone_name).await;
    if st["connected"].as_bool() == Some(true) {
        return Ok(st["serial"].as_str().unwrap_or("").to_string());
    }
    if st["paired"].as_bool() != Some(true) {
        return Err(("adb-not-paired".into(), "This computer isn’t paired with the phone for debugging yet. Open ewe Mobile → Screen to pair.".into()));
    }
    // paired, not connected: try the connect service once
    if let Some(s) = parse_services_json(&st["services"])
        .into_iter()
        .find(|s| s.kind == "connect")
    {
        if connect(&s.host, s.port).await.is_ok() {
            let again = status(phone_name).await;
            if again["connected"].as_bool() == Some(true) {
                return Ok(again["serial"].as_str().unwrap_or("").to_string());
            }
        }
    }
    Err(("adb-not-connected".into(), "The phone isn’t connected for debugging. Switch on Wireless debugging on the phone, on this Wi-Fi.".into()))
}

fn parse_services_json(v: &Json) -> Vec<Service> {
    #[derive(Deserialize)]
    struct S {
        name: String,
        kind: String,
        host: String,
        port: u16,
    }
    serde_json::from_value::<Vec<S>>(v.clone())
        .map(|l| {
            l.into_iter()
                .map(|s| Service {
                    name: s.name,
                    kind: s.kind,
                    host: s.host,
                    port: s.port,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Pair with the six digits the phone shows (Developer options → Wireless
/// debugging → Pair device with pairing code). The phone's pairing service
/// is found by `services`; the person types only the code.
pub async fn pair(host: &str, port: u16, code: &str) -> Result<String, String> {
    if !host_ok(host) {
        return Err("That address isn’t one adb takes.".into());
    }
    let code = code.trim();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err("The pairing code is six digits.".into());
    }
    let addr = format!("{host}:{port}");
    let out = adb(&["pair", &addr, code], NETWORK).await?;
    parse_pair(&out)
}

pub async fn connect(host: &str, port: u16) -> Result<(), String> {
    if !host_ok(host) {
        return Err("That address isn’t one adb takes.".into());
    }
    let addr = format!("{host}:{port}");
    let out = adb(&["connect", &addr], NETWORK).await?;
    parse_connect(&out)
}

pub async fn services() -> Result<Vec<Service>, String> {
    Ok(parse_services(
        &adb(&["mdns", "services"], QUICK).await?.stdout,
    ))
}

/// Was the adb server started by us? `adb start-server` says so once. We
/// stop it on the way out only if we started it and no scrcpy window of
/// ours still needs it (A2: "keeps nothing resident").
pub struct Server(Mutex<bool>);

impl Default for Server {
    fn default() -> Self {
        Self(Mutex::new(false))
    }
}

impl Server {
    /// A server for an action (the mirror, an app opened here, pairing,
    /// connecting, the clipboard's Allow): started — and noted, so the
    /// window stops it on its way out — only when none is running.
    pub async fn ensure(&self) {
        if tools().adb.is_none() || server_up().await {
            return;
        }
        if let Ok(o) = adb(&["start-server"], QUICK).await {
            if o.stderr.contains("daemon started successfully")
                || o.stdout.contains("daemon started successfully")
            {
                if let Ok(mut s) = self.0.lock() {
                    *s = true;
                }
            }
        }
    }
    pub fn started_here(&self) -> bool {
        self.0.lock().map(|s| *s).unwrap_or(false)
    }
}

// ── scrcpy ──────────────────────────────────────────────────────────────────

/// What the Screen page offers. Honest options only: each is one scrcpy flag
/// (or one pair). Every field has a serde default, so a caller that knows
/// only some of them (an older page, `--watch-here`'s fallback) still works.
#[derive(Debug, Clone, Deserialize)]
pub struct ScreenOpts {
    /// the phone's own screen off while it is mirrored (`-S`)
    #[serde(default)]
    pub screen_off: bool,
    /// the phone's sound on this computer (default on; `--no-audio` off)
    #[serde(default = "yes")]
    pub audio: bool,
    /// the phone stays awake while plugged in (`-w`)
    #[serde(default)]
    pub stay_awake: bool,
    /// `low` | `balanced` | `high` (size and bit rate)
    #[serde(default)]
    pub quality: String,
    /// "Quick response" (C11): a shorter sound buffer and no picture buffer —
    /// less delay for games and typing, at the risk of stutter on a busy
    /// Wi-Fi. Off (the default) is the smooth one.
    #[serde(default)]
    pub quick: bool,
    /// keep the phone awake by simulating activity (`--keep-active`): set
    /// when an app opens in a mirror of a phone that was asleep, so the
    /// window does not go black when the phone's screen timeout runs out.
    #[serde(default)]
    pub keep_active: bool,
}

fn yes() -> bool {
    true
}

impl Default for ScreenOpts {
    fn default() -> Self {
        Self {
            screen_off: false,
            audio: true,
            stay_awake: false,
            quality: "balanced".into(),
            quick: false,
            keep_active: false,
        }
    }
}

/// The mirror's sound over Wi-Fi (C11). scrcpy's own 50 ms audio buffer
/// underruns on a Wi-Fi link (choppy sound): smooth holds 150 ms of sound
/// and 100 ms of picture, so the picture stays within ~50 ms of it; quick
/// holds 100 ms of sound and shows each frame as it comes.
pub const AUDIO_BUFFER_SMOOTH: &str = "--audio-buffer=150";
pub const VIDEO_BUFFER_SMOOTH: &str = "--video-buffer=100";
pub const AUDIO_BUFFER_QUICK: &str = "--audio-buffer=100";

/// The window title scrcpy may be given: one line, no control characters.
fn title_ok(t: &str) -> String {
    let s: String = t.chars().filter(|c| !c.is_control()).collect();
    let s = s.trim();
    if s.is_empty() {
        "Phone".into()
    } else {
        s.chars().take(120).collect()
    }
}

/// Arguments for the mirrored screen (its class is set by `SDL_APP_ID`, not
/// an argument — see `spawn`). Kept for callers that open the bare mirror
/// themselves (`--watch-here`'s fallback); `screen::show_mirror` is the way
/// that also brings an open one forward.
#[allow(dead_code)]
pub fn screen_args(serial: &str, title: &str, o: &ScreenOpts) -> Vec<String> {
    mirror_args(serial, title, o, None)
}

/// The mirror, optionally starting one app on the phone's screen as it
/// opens (`--start-app=<package>`, no `+`: an app already open there is
/// brought forward, never force-stopped). Never `--no-clipboard-autosync`:
/// while the screen is mirrored scrcpy carries the clipboard both ways (C9).
/// Never `--audio-source`: its default (`output`) plays the sound here.
pub fn mirror_args(
    serial: &str,
    title: &str,
    o: &ScreenOpts,
    start_app: Option<&str>,
) -> Vec<String> {
    let mut a = vec![
        format!("--serial={serial}"),
        format!("--window-title={}", title_ok(title)),
    ];
    match o.quality.as_str() {
        "low" => a.extend([
            "--max-size=1024".into(),
            "--video-bit-rate=2M".into(),
            "--max-fps=30".into(),
        ]),
        "high" => a.extend(["--video-bit-rate=12M".into()]),
        _ => a.extend(["--max-size=1600".into(), "--video-bit-rate=6M".into()]),
    }
    if o.audio {
        // the picture is held back only to stay with the sound: with no
        // sound there is nothing to wait for
        if o.quick {
            a.push(AUDIO_BUFFER_QUICK.into());
        } else {
            a.extend([AUDIO_BUFFER_SMOOTH.into(), VIDEO_BUFFER_SMOOTH.into()]);
        }
    } else {
        a.push("--no-audio".into());
    }
    if o.screen_off {
        a.push("--turn-screen-off".into());
    }
    if o.stay_awake {
        a.push("--stay-awake".into());
    }
    if o.keep_active {
        a.push("--keep-active".into());
    }
    if let Some(p) = start_app.filter(|p| crate::apps::package_ok(p)) {
        a.push(format!("--start-app={p}"));
    }
    a
}

// ── starting an app on the phone's screen ───────────────────────────────────

const LAUNCHER: [&str; 4] = [
    "-a",
    "android.intent.action.MAIN",
    "-c",
    "android.intent.category.LAUNCHER",
];

/// `cmd package resolve-activity --brief …` → the launcher activity
/// (`com.app/.Main`), None when the phone has none for it. The answer is the
/// phone's: only a component of that very package, in letters, digits,
/// `.`, `_` and one `/`, goes back into its shell (adb hands `shell`
/// arguments to the phone's `sh`; a `$` would be expanded there).
pub fn parse_resolved(text: &str, package: &str) -> Option<String> {
    let line = text.lines().map(str::trim).rfind(|l| !l.is_empty())?;
    let (pkg, class) = line.split_once('/')?;
    let ok = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
    };
    (pkg == package && ok(class) && line.len() <= 512).then(|| line.to_string())
}

/// Did `am start` start it? (`Starting: Intent { … }`, or the app was
/// already in front: "Warning: Activity not started, intent has been
/// delivered to currently running top-most instance.")
pub fn parse_am_start(text: &str) -> bool {
    text.lines().any(|l| l.starts_with("Starting:"))
        && !text.lines().any(|l| l.starts_with("Error"))
}

/// Start an app on the phone's own screen, over adb (C3′): its launcher
/// activity as a launcher starts it (an app already open is brought
/// forward), else `monkey`'s one launch event. The package is checked
/// before it gets anywhere near the phone's shell.
pub async fn start_app(serial: &str, package: &str) -> Result<(), (String, String)> {
    let lost = |e: String| {
        let words = if e == LINK_LOST {
            e
        } else {
            format!("The phone didn’t answer over the debugging link: {e}")
        };
        ("adb-not-connected".to_string(), words)
    };
    if !crate::apps::package_ok(package) {
        return Err(("unknown-app".into(), "That isn’t a package name.".into()));
    }
    let mut ask = vec!["cmd", "package", "resolve-activity", "--brief"];
    ask.extend(LAUNCHER);
    ask.push(package);
    let resolved = shell(serial, &ask, QUICK).await.map_err(lost)?;
    if let Some(component) = parse_resolved(&resolved.stdout, package) {
        let mut start = vec!["am", "start"];
        start.extend(LAUNCHER);
        start.extend(["-n", component.as_str()]);
        let out = shell(serial, &start, QUICK).await.map_err(lost)?;
        if parse_am_start(&format!("{}\n{}", out.stdout, out.stderr)) {
            return Ok(());
        }
    }
    // no launcher activity it would name (or `am` refused): monkey finds it
    // the way the phone's launcher would, or says there is none
    let out = shell(
        serial,
        &[
            "monkey",
            "-p",
            package,
            "-c",
            "android.intent.category.LAUNCHER",
            "1",
        ],
        QUICK,
    )
    .await
    .map_err(lost)?;
    let text = format!("{}\n{}", out.stdout, out.stderr);
    if text.contains("Events injected: 1") {
        Ok(())
    } else {
        Err((
            "unknown-app".into(),
            "The phone doesn’t have that app.".into(),
        ))
    }
}

// ── the mirror's window ─────────────────────────────────────────────────────

/// A Hyprland window: its address, the name of its workspace, its title
/// and the process that drew it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub address: String,
    pub workspace: String,
    pub title: String,
    pub pid: Option<u32>,
}

/// `0x` and hex — the only thing of a window that goes into a dispatch.
fn address_ok(a: &str) -> bool {
    a.len() > 2
        && a.len() <= 18
        && a.starts_with("0x")
        && a[2..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// `hyprctl -j clients` → the windows of this class, the one focused most
/// recently first. A window whose address isn't hex is no window of ours.
pub fn parse_clients(text: &str, class: &str) -> Vec<Client> {
    let Ok(Json::Array(list)) = serde_json::from_str::<Json>(text) else {
        return Vec::new();
    };
    let mut hits: Vec<&Json> = list
        .iter()
        .filter(|c| c["class"] == class || c["initialClass"] == class)
        .filter(|c| c["address"].as_str().is_some_and(address_ok))
        .collect();
    hits.sort_by_key(|c| c["focusHistoryID"].as_i64().unwrap_or(i64::MAX));
    hits.into_iter()
        .map(|c| Client {
            address: c["address"].as_str().unwrap_or("").to_string(),
            workspace: c["workspace"]["name"].as_str().unwrap_or("").to_string(),
            title: c["title"].as_str().unwrap_or("").to_string(),
            pid: c["pid"]
                .as_u64()
                .and_then(|p| u32::try_from(p).ok())
                .filter(|p| *p > 0),
        })
        .collect()
}

/// The phone a scrcpy was started for: its `--serial=` (or `--serial X`,
/// `-s X`) argument, from a `/proc/<pid>/cmdline`.
pub fn serial_in(cmdline: &[u8]) -> Option<String> {
    let args: Vec<&[u8]> = cmdline.split(|b| *b == 0).collect();
    for (i, a) in args.iter().enumerate() {
        if let Some(s) = a.strip_prefix(b"--serial=") {
            return Some(String::from_utf8_lossy(s).into_owned());
        }
        if (*a == b"--serial" || *a == b"-s") && i + 1 < args.len() {
            return Some(String::from_utf8_lossy(args[i + 1]).into_owned());
        }
    }
    None
}

fn cmdline_of(pid: u32) -> Option<Vec<u8>> {
    std::fs::read(format!("/proc/{pid}/cmdline")).ok()
}

/// Is this window THIS phone's mirror? By the `--serial=` of the process
/// that drew it (Hyprland names the pid); a window whose process can't be
/// read goes by its title, which is the phone's name. With two phones,
/// opening an app of one must never bring the other's window forward.
pub fn window_is(c: &Client, serial: &str, phone_name: &str, cmdline: Option<&[u8]>) -> bool {
    match cmdline.and_then(serial_in) {
        Some(s) => s == serial,
        None => c.title == title_ok(phone_name),
    }
}

/// Ask Hyprland (only inside a Hyprland session, three seconds at most).
async fn hyprctl(args: &[&str]) -> Option<String> {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let bin = find("hyprctl")?;
    let run = Command::new(bin)
        .args(args)
        .env("LANG", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(Duration::from_secs(3), run).await {
        Ok(Ok(o)) => Some(String::from_utf8_lossy(&o.stdout).into_owned()),
        _ => None,
    }
}

/// This phone's mirror window, if Hyprland shows one (the one focused most
/// recently, should there be two).
pub async fn find_window(serial: &str, phone_name: &str) -> Option<Client> {
    parse_clients(&hyprctl(&["-j", "clients"]).await?, SCREEN_CLASS)
        .into_iter()
        .find(|c| {
            let cmd = c.pid.and_then(cmdline_of);
            window_is(c, serial, phone_name, cmd.as_deref())
        })
}

/// The dispatch that focuses a window — Lua, as ewe's Hyprland config
/// takes it (`hyprctl dispatch` evaluates its argument there; the old
/// `focuswindow class:…` syntax is refused). The address is hex.
pub fn focus_dispatch(address: &str) -> Option<String> {
    address_ok(address).then(|| format!("hl.dsp.focus({{ window = \"address:{address}\" }})"))
}

/// Bring a window forward: one minimized (Super+Z, `special:minimized`; the
/// retired Pen's `special:pen`) first comes back to the workspace you are
/// on, as the dock's restore does; focusing it switches to its workspace.
/// True when Hyprland said `ok`.
pub async fn focus(c: &Client) -> bool {
    let Some(dispatch) = focus_dispatch(&c.address) else {
        return false;
    };
    if c.workspace == "special:minimized" || c.workspace == "special:pen" {
        let here = hyprctl(&["-j", "activeworkspace"])
            .await
            .and_then(|t| serde_json::from_str::<Json>(&t).ok())
            .and_then(|w| w["id"].as_i64());
        if let Some(ws) = here {
            let back = format!(
                "hl.dsp.window.move({{ workspace = {ws}, window = \"address:{}\", follow = false }})",
                c.address
            );
            let _ = hyprctl(&["dispatch", &back]).await;
        }
    }
    hyprctl(&["dispatch", &dispatch])
        .await
        .is_some_and(|o| o.trim() == "ok")
}

/// Is this process our mirror? scrcpy itself (by its argv: `scrcpy`, or a
/// script of that name — the tests' stand-in), started with our class, in
/// this session (its `XDG_RUNTIME_DIR`, when we have one). The adb and
/// helpers scrcpy starts carry the same environment, not the same argv.
pub fn is_mirror_process(environ: &[u8], cmdline: &[u8], runtime_dir: Option<&[u8]>) -> bool {
    let vars: Vec<&[u8]> = environ.split(|b| *b == 0).collect();
    let class = format!("SDL_APP_ID={SCREEN_CLASS}");
    if !vars.contains(&class.as_bytes()) {
        return false;
    }
    if let Some(rt) = runtime_dir {
        let want = [&b"XDG_RUNTIME_DIR="[..], rt].concat();
        if !vars.contains(&want.as_slice()) {
            return false;
        }
    }
    let base = |a: &[u8]| a.rsplit(|b| *b == b'/').next().unwrap_or(a).to_vec();
    cmdline
        .split(|b| *b == 0)
        .take(2)
        .any(|a| base(a) == b"scrcpy")
}

/// Every mirror's scrcpy running in this session — whoever started it
/// (this window, a launcher entry, the dock) — with the phone it shows (its
/// `--serial=`). What makes "is the mirror open?" true before its window is
/// up, and outside Hyprland.
pub fn mirror_procs() -> Vec<(u32, Option<String>)> {
    let rt = std::env::var_os("XDG_RUNTIME_DIR").map(|v| v.as_encoded_bytes().to_vec());
    let me = std::process::id();
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    rd.flatten()
        .filter_map(|e| {
            let pid: u32 = e.file_name().to_str()?.parse().ok()?;
            if pid == me {
                return None;
            }
            let dir = e.path();
            let cmdline = std::fs::read(dir.join("cmdline")).ok()?;
            // cheap first: only processes whose argv names scrcpy
            if !cmdline.windows(6).any(|w| w == b"scrcpy") {
                return None;
            }
            let environ = std::fs::read(dir.join("environ")).ok()?;
            is_mirror_process(&environ, &cmdline, rt.as_deref()).then(|| (pid, serial_in(&cmdline)))
        })
        .collect()
}

/// THIS phone's mirror scrcpy, if one runs in this session.
pub fn mirror_pid(serial: &str) -> Option<u32> {
    mirror_procs()
        .into_iter()
        .find(|(_, s)| s.as_deref() == Some(serial))
        .map(|(pid, _)| pid)
}

/// What the phone's screen is doing, from one `adb shell` (the line below
/// is a constant: nothing of ours is ever put into the phone's shell):
/// ```text
///   mWakefulness=Dozing
///     isKeyguardShowing=true
/// ```
/// `(asleep, locked)`. Asleep = Asleep, Dozing or Dreaming. A phone that
/// answers neither line reads as awake and unlocked: nothing is done to it.
pub fn parse_screen_state(text: &str) -> (bool, bool) {
    let mut asleep = false;
    let mut locked = false;
    for l in text.lines().map(str::trim) {
        if let Some(v) = l.strip_prefix("mWakefulness=") {
            if matches!(v, "Asleep" | "Dozing" | "Dreaming") {
                asleep = true;
            }
        } else if l == "isKeyguardShowing=true" {
            locked = true;
        }
    }
    (asleep, locked)
}

const SCREEN_STATE: &str =
    "dumpsys power | grep mWakefulness=; dumpsys window | grep isKeyguardShowing";

/// Before an app opens in the mirror: the phone has to be awake, or its
/// screen is off and the window stays black (the phone asleep on the desk,
/// 2026-11-27). Wakes it when it sleeps; answers whether its own screen may
/// stay dark (asleep or locked: nobody is using the phone). Best effort:
/// when adb cannot tell, nothing is done and the answer is no.
pub async fn wake(serial: &str) -> bool {
    let Ok(out) = adb(&["-s", serial, "shell", SCREEN_STATE], QUICK).await else {
        return false;
    };
    let (asleep, locked) = parse_screen_state(&out.stdout);
    if asleep {
        let _ = adb(
            &["-s", serial, "shell", "input", "keyevent", "KEYCODE_WAKEUP"],
            QUICK,
        )
        .await;
    }
    asleep || locked
}

/// Where a scrcpy window's complaints go (the page reads them back when a
/// window dies): `$XDG_RUNTIME_DIR/ewe-mobile/<class>.log`.
pub fn log_path(class: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(std::env::temp_dir)
        .join("ewe-mobile");
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("{class}.log"))
}

/// Start scrcpy as its own process group — it outlives this app (the
/// window is the person's, not ours) — with `SDL_APP_ID` for its Wayland
/// class (scrcpy 5 is SDL3) and stderr in a log file. No shell anywhere.
pub fn spawn(class: &str, args: &[String]) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    let bin = tools()
        .scrcpy
        .ok_or_else(|| std::io::Error::other("scrcpy is not installed"))?;
    let log = std::fs::File::create(log_path(class))?;
    std::process::Command::new(bin)
        .args(args)
        .env("SDL_APP_ID", class)
        .env("SDL_VIDEODRIVER", "wayland")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .process_group(0)
        .spawn()
}

/// The last thing scrcpy said before it ended (for the page), or "".
pub fn last_words(class: &str) -> String {
    let text = std::fs::read_to_string(log_path(class)).unwrap_or_default();
    text.lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with("ERROR") || l.starts_with("WARN") || l.contains("error"))
        .map(|l| {
            l.trim_start_matches("ERROR:")
                .trim_start_matches("WARN:")
                .trim()
                .to_string()
        })
        .unwrap_or_default()
}

/// `scrcpy --list-apps`:
/// ```text
/// List of apps:
///  - Calculator                        com.google.android.calculator
///  * Settings                          com.android.settings
/// ```
/// `-` is an app someone installed, `*` a system app.
pub fn parse_list_apps(text: &str) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim_start();
        let Some((mark, rest)) = l.split_at_checked(1) else {
            continue;
        };
        let sys = match mark {
            "-" => false,
            "*" => true,
            _ => continue,
        };
        let rest = rest.trim();
        let Some((name, pkg)) = rest.rsplit_once(char::is_whitespace) else {
            continue;
        };
        let pkg = pkg.trim();
        // an Android package has at least two segments
        if !crate::apps::package_ok(pkg) || !pkg.contains('.') {
            continue;
        }
        let name = crate::apps::clean_name(name);
        out.push((
            if name.is_empty() {
                pkg.to_string()
            } else {
                name
            },
            pkg.to_string(),
            sys,
        ));
    }
    out.sort_by(|a, b| {
        a.0.to_lowercase()
            .cmp(&b.0.to_lowercase())
            .then_with(|| a.1.cmp(&b.1))
    });
    out
}

/// The apps scrcpy knows (the fallback while the phone runs the stock app).
/// Twelve seconds a call: the caller caches it.
pub async fn list_apps(serial: &str) -> Result<Vec<(String, String, bool)>, String> {
    let bin = tools().scrcpy.ok_or_else(|| "no-adb-tools".to_string())?;
    let run = Command::new(bin)
        .args([format!("--serial={serial}"), "--list-apps".into()])
        .env("LANG", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(LIST_APPS, run).await {
        Ok(Ok(o)) if o.status.success() => Ok(parse_list_apps(&String::from_utf8_lossy(&o.stdout))),
        Ok(Ok(o)) => Err(String::from_utf8_lossy(&o.stderr)
            .lines()
            .last()
            .unwrap_or("scrcpy failed")
            .to_string()),
        Ok(Err(e)) => Err(format!("scrcpy didn’t start: {e}")),
        Err(_) => Err("scrcpy took too long to list the apps.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_asks_whether_adbs_server_listens_before_running_adb() {
        // review 2: a look must never start adb's server (every adb command
        // that talks to it starts one): it probes the port first
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        assert!(crate::rt::block_on(server_up_at(port)));
        drop(l);
        assert!(!crate::rt::block_on(server_up_at(port)));
        // the server down: no link, nothing asked of adb, what adb knows kept
        let v = not_running();
        assert_eq!(v["connected"], false);
        assert_eq!(v["server"], false);
        assert_eq!(v["services"], json!([]));
    }

    const SERVICES: &str = "List of discovered mdns services\n\
        adb-0A1B2C3D4E5F6G-AbCdEf\t_adb-tls-connect._tcp\t192.168.1.5:39855\n\
        adb-0A1B2C3D4E5F6G-AbCdEf\t_adb-tls-pairing._tcp\t192.168.1.5:41021\n\
        other-thing\t_googlecast._tcp\t192.168.1.9:8009\n\
        bad line\n\
        evil$name\t_adb-tls-connect._tcp\t192.168.1.7:1\n\
        v6\t_adb-tls-connect._tcp\t[fe80::1%wlan0]:5555\n";

    #[test]
    fn mdns_services_are_read() {
        let s = parse_services(SERVICES);
        assert_eq!(s.len(), 3);
        assert_eq!(
            s[0],
            Service {
                name: "adb-0A1B2C3D4E5F6G-AbCdEf".into(),
                kind: "connect".into(),
                host: "192.168.1.5".into(),
                port: 39855
            }
        );
        assert_eq!(s[1].kind, "pairing");
        assert_eq!(s[1].port, 41021);
        assert_eq!(s[2].host, "fe80::1%wlan0");
        assert!(parse_services("List of discovered mdns services\n").is_empty());
    }

    #[test]
    fn devices_are_read_and_matched() {
        let d = parse_devices(
            "* daemon not running; starting now at tcp:5037\n* daemon started successfully\n\
             List of devices attached\n\
             adb-0A1B2C3D4E5F6G-AbCdEf._adb-tls-connect._tcp device product:komodo model:Pixel_9_Pro_XL device:komodo transport_id:3\n\
             192.168.1.20:5555      offline transport_id:4\n\
             emulator-5554          device product:sdk_gphone64 model:sdk_gphone64_x86_64 device:emu64x transport_id:5\n",
        );
        assert_eq!(d.len(), 3);
        assert_eq!(d[0].model, "Pixel_9_Pro_XL");
        assert_eq!(d[1].state, "offline");
        let m = match_device(&d, "Pixel 9 Pro XL").unwrap();
        assert!(m.serial.starts_with("adb-0A1B2"));
        // an unknown name with two ready devices: nobody
        assert!(match_device(&d, "My phone").is_none());
        // one ready device and no name match: the only one
        assert_eq!(
            match_device(&d[..2], "Whatever").unwrap().model,
            "Pixel_9_Pro_XL"
        );
        assert!(
            match_device(&d[1..2], "x").is_none(),
            "an offline device is not a match"
        );
        assert!(parse_devices("List of devices attached\n\n").is_empty());
    }

    #[test]
    fn pair_and_connect_answers() {
        let ok = Out {
            stdout: "Successfully paired to 192.168.1.5:41021 [guid=adb-0A1B2C3D4E5F6G-AbCdEf]\n"
                .into(),
            stderr: String::new(),
        };
        assert_eq!(parse_pair(&ok).unwrap(), "adb-0A1B2C3D4E5F6G-AbCdEf");
        let bad = Out {
            stdout: "Failed: Unable to start pairing client.\n".into(),
            stderr: String::new(),
        };
        assert!(parse_pair(&bad).is_err());
        let wrong = Out {
            stdout: String::new(),
            stderr: "failed to pair to 192.168.1.5:41021\n".into(),
        };
        assert!(parse_pair(&wrong).unwrap_err().contains("six digits"));
        assert!(parse_connect(&Out {
            stdout: "connected to 192.168.1.5:39855\n".into(),
            stderr: String::new()
        })
        .is_ok());
        assert!(parse_connect(&Out {
            stdout: "already connected to 192.168.1.5:39855\n".into(),
            stderr: String::new()
        })
        .is_ok());
        assert!(parse_connect(&Out {
            stdout: "failed to connect to '192.168.1.5:39855': Connection refused\n".into(),
            stderr: String::new()
        })
        .is_err());
        assert!(parse_connect(&Out {
            stdout: "cannot connect to 192.168.1.5:1: Connection refused\n".into(),
            stderr: String::new()
        })
        .is_err());
    }

    #[test]
    fn hosts_and_known_guids() {
        assert!(host_ok("192.168.1.5"));
        assert!(host_ok("fe80::1%wlan0"));
        assert!(host_ok("my-phone.local"));
        assert!(!host_ok(""));
        assert!(!host_ok("-x"));
        assert!(!host_ok("a b"));
        assert!(!host_ok("x;rm"));
        let hosts = b"\n\x1badb-0A1B2C3D4E5F6G-AbCdEf\x12\x00".to_vec();
        assert!(is_known(&hosts, "adb-0A1B2C3D4E5F6G-AbCdEf"));
        assert!(!is_known(&hosts, "adb-OTHER"));
        assert!(!is_known(&hosts, ""));
    }

    #[test]
    fn scrcpy_arguments() {
        let o = ScreenOpts {
            screen_off: true,
            audio: false,
            stay_awake: true,
            quality: "low".into(),
            ..Default::default()
        };
        let a = screen_args("adb-X._adb-tls-connect._tcp", "Pixel 9 Pro XL", &o);
        assert_eq!(a[0], "--serial=adb-X._adb-tls-connect._tcp");
        assert_eq!(a[1], "--window-title=Pixel 9 Pro XL");
        assert!(a.contains(&"--turn-screen-off".to_string()));
        assert!(a.contains(&"--stay-awake".to_string()));
        assert!(a.contains(&"--no-audio".to_string()));
        assert!(a.contains(&"--max-size=1024".to_string()));
        let d = screen_args("s", "a\nb\u{7}", &ScreenOpts::default());
        assert_eq!(d[1], "--window-title=ab");
        assert!(!d.iter().any(|x| x == "--no-audio"), "sound on by default");
        assert!(d.contains(&"--max-size=1600".to_string()));
        assert!(!screen_args(
            "s",
            "t",
            &ScreenOpts {
                quality: "high".into(),
                ..Default::default()
            }
        )
        .iter()
        .any(|x| x.starts_with("--max-size")));
    }

    #[test]
    fn the_mirrors_sound() {
        let has = |a: &[String], x: &str| a.iter().any(|y| y == x);
        // smooth by default — also when a caller knows only the old fields
        let d = screen_args("s", "t", &ScreenOpts::default());
        assert!(has(&d, "--audio-buffer=150") && has(&d, "--video-buffer=100"));
        let old: ScreenOpts =
            serde_json::from_value(serde_json::json!({ "screen_off": false, "audio": true }))
                .unwrap();
        assert!(!old.quick && !old.keep_active);
        let d = screen_args("s", "t", &old);
        assert!(has(&d, "--audio-buffer=150") && has(&d, "--video-buffer=100"));
        let none: ScreenOpts = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(none.audio && !none.quick);
        // quick response: a shorter sound buffer, no picture buffer
        let q = screen_args(
            "s",
            "t",
            &ScreenOpts {
                quick: true,
                ..Default::default()
            },
        );
        assert!(has(&q, "--audio-buffer=100"));
        assert!(!q.iter().any(|x| x.starts_with("--video-buffer")));
        // no sound: nothing held back for it
        let mute = screen_args(
            "s",
            "t",
            &ScreenOpts {
                audio: false,
                ..Default::default()
            },
        );
        assert!(has(&mute, "--no-audio"));
        assert!(!mute
            .iter()
            .any(|x| x.starts_with("--audio-buffer") || x.starts_with("--video-buffer")));
        // the clipboard is never cut, the sound never sent back to the phone
        for a in [&d, &q, &mute] {
            assert!(!a
                .iter()
                .any(|x| x == "--no-clipboard-autosync" || x.starts_with("--audio-source")));
        }
    }

    #[test]
    fn an_app_opens_in_the_mirror() {
        let a = mirror_args("s", "Pixel 9", &ScreenOpts::default(), Some("com.whatsapp"));
        assert_eq!(a[0], "--serial=s");
        assert_eq!(a[1], "--window-title=Pixel 9");
        assert_eq!(a.last().unwrap(), "--start-app=com.whatsapp");
        // no virtual display, no force-stop
        assert!(!a
            .iter()
            .any(|x| x.starts_with("--new-display") || x.contains("=+") || x == "--flex-display"));
        let dark = mirror_args(
            "s",
            "t",
            &ScreenOpts {
                screen_off: true,
                keep_active: true,
                ..Default::default()
            },
            Some("org.signal"),
        );
        assert!(dark.contains(&"--turn-screen-off".to_string()));
        assert!(dark.contains(&"--keep-active".to_string()));
        // a package that isn't one never reaches scrcpy
        let bad = mirror_args("s", "t", &ScreenOpts::default(), Some("x;rm -rf"));
        assert!(!bad.iter().any(|x| x.starts_with("--start-app")));
        assert!(!screen_args("s", "t", &ScreenOpts::default())
            .iter()
            .any(|x| x.starts_with("--start-app")));
    }

    #[test]
    fn a_dropped_link_is_not_an_answer() {
        let out = |stdout: &str, stderr: &str| Out {
            stdout: stdout.into(),
            stderr: stderr.into(),
        };
        assert!(link_lost(&out("", "error: device offline\n")));
        assert!(link_lost(&out(
            "",
            "error: device 'adb-X._adb-tls-connect._tcp' not found\n"
        )));
        assert!(link_lost(&out(
            "",
            "error: device unauthorized.\nThis adb server's $ADB_VENDOR_KEYS is not set\n"
        )));
        assert!(link_lost(&out("", "error: closed\n")));
        // what a phone's own command says is its answer, not a lost link
        assert!(!link_lost(&out(
            "",
            "Exception occurred while executing 'grant':\njava.lang.SecurityException: …\n"
        )));
        assert!(!link_lost(&out("Error: Activity not started\n", "")));
        assert!(!link_lost(&out(
            "package:io.github.prj786.ewemobile.debug\n",
            ""
        )));
    }

    #[test]
    fn the_launcher_activity() {
        let out = "priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=false\n\
                   com.google.android.calculator/com.android.calculator2.Calculator\n";
        assert_eq!(
            parse_resolved(out, "com.google.android.calculator").as_deref(),
            Some("com.google.android.calculator/com.android.calculator2.Calculator")
        );
        assert_eq!(
            parse_resolved("x\ncom.whatsapp/.Main\n\n", "com.whatsapp").as_deref(),
            Some("com.whatsapp/.Main")
        );
        assert_eq!(parse_resolved("No activity found\n", "com.x"), None);
        assert_eq!(parse_resolved("", "com.x"), None);
        // the phone's words go back into its shell only when they are a
        // component of that very package, and nothing a shell would expand
        assert_eq!(parse_resolved("com.x/.Main$Inner\n", "com.x"), None);
        assert_eq!(parse_resolved("com.x/.Main;reboot\n", "com.x"), None);
        assert_eq!(parse_resolved("com.other/.Main\n", "com.x"), None);
        assert_eq!(parse_resolved("com.x/a/b\n", "com.x"), None);
        assert!(parse_am_start(
            "Starting: Intent { act=android.intent.action.MAIN cmp=com.x/.Main }\n"
        ));
        assert!(parse_am_start(
            "Starting: Intent { cmp=com.x/.Main }\nWarning: Activity not started, intent has been delivered to currently running top-most instance.\n"
        ));
        assert!(!parse_am_start(
            "Starting: Intent { cmp=com.x/.Main }\nError type 3\nError: Activity class {com.x/.Main} does not exist.\n"
        ));
        assert!(!parse_am_start(""));
    }

    #[test]
    fn the_mirrors_window() {
        let clients = r#"[
          {"address":"0x55aa01","class":"kitty","workspace":{"id":3,"name":"3"},"focusHistoryID":0},
          {"address":"0x55aa02","class":"ewe-mobile-screen","title":"Pixel 9","pid":4242,"workspace":{"id":5,"name":"5"},"focusHistoryID":4},
          {"address":"0x55aa03","class":"ewe-mobile-screen","title":"Other phone","workspace":{"id":-99,"name":"special:minimized"},"focusHistoryID":2},
          {"address":"evil\" })","class":"ewe-mobile-screen","workspace":{"name":"1"},"focusHistoryID":1}
        ]"#;
        let found = parse_clients(clients, SCREEN_CLASS);
        assert_eq!(
            found.iter().map(|c| c.address.as_str()).collect::<Vec<_>>(),
            ["0x55aa03", "0x55aa02"],
            "the one focused last first, and never an address that isn't hex"
        );
        assert_eq!(found[0].workspace, "special:minimized");
        assert_eq!(
            (found[1].pid, found[1].title.as_str()),
            (Some(4242), "Pixel 9")
        );
        assert!(parse_clients(clients, "ewe-mobile-app-x").is_empty());
        assert!(parse_clients("not json", SCREEN_CLASS).is_empty());
        assert!(parse_clients("[]", SCREEN_CLASS).is_empty());
        // which phone a window shows: its process's --serial= first …
        let a = b"/usr/bin/scrcpy\0--serial=adb-A._adb-tls-connect._tcp\0--window-title=Pixel 9\0";
        let b = b"/usr/bin/scrcpy\0--serial=adb-B._adb-tls-connect._tcp\0--window-title=Pixel 9\0";
        let serial_a = "adb-A._adb-tls-connect._tcp";
        assert!(window_is(&found[1], serial_a, "Pixel 9", Some(a)));
        assert!(
            !window_is(&found[1], serial_a, "Pixel 9", Some(b)),
            "the same name, another phone: not this one's mirror"
        );
        // … its title (the phone's name) when the process can't be read
        assert!(window_is(&found[1], serial_a, "Pixel 9", None));
        assert!(!window_is(&found[0], serial_a, "Pixel 9", None));
        assert!(window_is(&found[1], serial_a, "Pixel 9", Some(b"bash\0")));
        assert_eq!(serial_in(a).as_deref(), Some(serial_a));
        assert_eq!(
            serial_in(b"scrcpy\0-s\0emulator-5554\0").as_deref(),
            Some("emulator-5554")
        );
        assert_eq!(serial_in(b"scrcpy\0--serial\0x\0").as_deref(), Some("x"));
        assert_eq!(serial_in(b"scrcpy\0--no-audio\0"), None);
        assert_eq!(
            focus_dispatch("0x55aa02").as_deref(),
            Some("hl.dsp.focus({ window = \"address:0x55aa02\" })")
        );
        assert_eq!(focus_dispatch("0x55\" }) os.exit() --"), None);
        assert_eq!(focus_dispatch("55aa02"), None);
    }

    #[test]
    fn the_mirrors_process() {
        let env = b"HOME=/home/you\0SDL_APP_ID=ewe-mobile-screen\0XDG_RUNTIME_DIR=/run/user/1000\0";
        let scrcpy = b"/usr/bin/scrcpy\0--serial=s\0";
        let fake = b"bash\0/repo/tests/fakebin/scrcpy\0--serial=s\0";
        let adb = b"adb\0-s\0s\0shell\0CLASSPATH=/data/local/tmp/scrcpy-server.jar\0";
        let rt = Some(&b"/run/user/1000"[..]);
        assert!(is_mirror_process(env, scrcpy, rt));
        assert!(is_mirror_process(env, fake, rt));
        assert!(is_mirror_process(env, scrcpy, None));
        assert!(
            !is_mirror_process(env, adb, rt),
            "scrcpy's own adb is not the mirror"
        );
        assert!(!is_mirror_process(env, scrcpy, Some(b"/tmp/other-session")));
        assert!(!is_mirror_process(
            b"SDL_APP_ID=ewe-mobile-screen-not\0",
            scrcpy,
            None
        ));
        assert!(!is_mirror_process(b"", scrcpy, None));
    }

    #[test]
    fn screen_state() {
        // a phone asleep on the desk (a Pixel on Android 17)
        assert_eq!(
            parse_screen_state(
                "  mWakefulness=Dozing\nmWakefulness=3\n    isKeyguardShowing=true\n"
            ),
            (true, true)
        );
        assert_eq!(
            parse_screen_state("  mWakefulness=Asleep\n    isKeyguardShowing=false\n"),
            (true, false)
        );
        // awake on the lock screen
        assert_eq!(
            parse_screen_state(
                "  mWakefulness=Awake\nmWakefulness=1\n    isKeyguardShowing=true\n"
            ),
            (false, true)
        );
        // in someone's hand
        assert_eq!(
            parse_screen_state("  mWakefulness=Awake\n    isKeyguardShowing=false\n"),
            (false, false)
        );
        // a phone that says neither: leave it alone
        assert_eq!(parse_screen_state(""), (false, false));
        assert_eq!(parse_screen_state("error: closed\n"), (false, false));
    }

    #[test]
    fn list_apps_output() {
        let l = parse_list_apps(
            "INFO: Connected to adb\nList of apps:\n \
             - Calculator                        com.google.android.calculator\n \
             * Settings                          com.android.settings\n \
             - Alder Bank  mBank                 com.alderbank.mobile\n \
             - Broken line\n \
             - Evil                              not a package!\n",
        );
        assert_eq!(l.len(), 3);
        assert_eq!(
            l[0],
            (
                "Alder Bank mBank".into(),
                "com.alderbank.mobile".into(),
                false
            )
        );
        assert_eq!(
            l[1],
            (
                "Calculator".into(),
                "com.google.android.calculator".into(),
                false
            )
        );
        assert_eq!(
            l[2],
            ("Settings".into(), "com.android.settings".into(), true)
        );
    }

    #[test]
    fn classes_and_logs() {
        assert_eq!(SCREEN_CLASS, "ewe-mobile-screen");
        assert!(log_path("ewe-mobile-screen").ends_with("ewe-mobile/ewe-mobile-screen.log"));
    }
}
