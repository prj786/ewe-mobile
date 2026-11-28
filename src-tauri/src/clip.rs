//! The clipboard both ways — contract C9 of `docs/FEATURE-RICH.md`, this
//! computer's half.
//!
//! - **Here → phone** is kdeconnectd's clipboard plugin: whatever is copied
//!   here goes to the phone while its auto-share is on (its own config,
//!   `~/.config/kdeconnect/<device>/kdeconnect_clipboard/config`, key
//!   `autoShare`, default on). The plugin's D-Bus face only reads
//!   (`isAutoShareDisabled`); the switch is that file plus the daemon's own
//!   "config changed" signal, the way its settings module does it.
//! - **Phone → here** is ewe Mobile for Android's: Android 10+ lets no
//!   background app read the clipboard, except one that holds `READ_LOGS`
//!   (it watches the log for its own "denied" line and reads through an
//!   invisible window — upstream KDE Connect's way). Only a computer can
//!   grant that, over the debugging link: `pm grant … READ_LOGS` and
//!   `appops set … SYSTEM_ALERT_WINDOW allow`, then the C1 trigger
//!   `ewe:clipboard` so the app starts watching. The state is checked first
//!   (`dumpsys package`, `appops get`), so the grant is done once. Never
//!   `am force-stop` (Android would switch the app's accessibility service
//!   off).
//! - While the screen is mirrored, scrcpy carries the clipboard both ways on
//!   its own (`adb.rs` never passes `--no-clipboard-autosync`).
//!
//! Every adb line that reaches the phone's shell is made of constants and of
//! the two app ids below — nothing the phone or the page said.

use std::path::{Path, PathBuf};

use serde_json::{json, Value as Json};
use tauri::State;

use crate::adb;
use crate::apps;
use crate::bus::Bus;
use crate::kdc::{self, Link};

/// ewe Mobile for Android: the release id and the debug build's.
pub const APP_IDS: [&str; 2] = [
    "io.github.prj786.ewemobile",
    "io.github.prj786.ewemobile.debug",
];
const READ_LOGS: &str = "android.permission.READ_LOGS";
const OVERLAY: &str = "SYSTEM_ALERT_WINDOW";
pub const TRIGGER: &str = "ewe:clipboard";
const PLUGIN: &str = "kdeconnect_clipboard";
const CLIPBOARD: &str = "org.kde.kdeconnect.device.clipboard";

// ── what the phone says, parsed ─────────────────────────────────────────────

/// `pm list packages io.github.prj786.ewemobile` → which of OUR ids are
/// installed (the filter is a substring match; only exact lines count).
pub fn parse_installed(text: &str) -> Vec<&'static str> {
    APP_IDS
        .iter()
        .copied()
        .filter(|id| {
            text.lines()
                .any(|l| l.trim().strip_prefix("package:") == Some(*id))
        })
        .collect()
}

/// `dumpsys package <id>`: `android.permission.READ_LOGS: granted=true`
/// under its install or runtime permissions (the "requested permissions"
/// list names it without a state).
pub fn parse_read_logs(text: &str) -> bool {
    text.lines().map(str::trim).any(|l| {
        l.strip_prefix(READ_LOGS)
            .and_then(|r| r.strip_prefix(':'))
            .is_some_and(|r| r.trim_start().starts_with("granted=true"))
    })
}

/// `appops get <id> SYSTEM_ALERT_WINDOW` → `SYSTEM_ALERT_WINDOW: allow; …`.
/// "default", "ignore" or "No operations." are not allowed.
pub fn parse_overlay(text: &str) -> bool {
    text.lines().map(str::trim).any(|l| {
        l.strip_prefix(OVERLAY)
            .and_then(|r| r.strip_prefix(':'))
            .map(|r| r.split([';', ' ']).find(|w| !w.is_empty()) == Some("allow"))
            .unwrap_or(false)
    })
}

// ── the phone's side, over adb ──────────────────────────────────────────────

/// Our app ids installed on the phone, each with whether it may read the
/// clipboard from the background already.
pub async fn phone_state(serial: &str) -> Result<Vec<(String, bool)>, String> {
    let list = adb::adb(
        &["-s", serial, "shell", "pm", "list", "packages", APP_IDS[0]],
        adb::QUICK,
    )
    .await?;
    let mut out = Vec::new();
    for id in parse_installed(&list.stdout) {
        out.push((id.to_string(), granted(serial, id).await?));
    }
    Ok(out)
}

async fn granted(serial: &str, id: &str) -> Result<bool, String> {
    let perms = adb::adb(
        &["-s", serial, "shell", "dumpsys", "package", id],
        adb::QUICK,
    )
    .await?;
    if !parse_read_logs(&perms.stdout) {
        return Ok(false);
    }
    let ops = adb::adb(
        &["-s", serial, "shell", "appops", "get", id, OVERLAY],
        adb::QUICK,
    )
    .await?;
    Ok(parse_overlay(&ops.stdout))
}

/// The two grants. Their output is not trusted to say whether they worked:
/// the caller reads the state again.
async fn grant(serial: &str, id: &str) -> Result<(), String> {
    adb::adb(
        &["-s", serial, "shell", "pm", "grant", id, READ_LOGS],
        adb::QUICK,
    )
    .await?;
    adb::adb(
        &["-s", serial, "shell", "appops", "set", id, OVERLAY, "allow"],
        adb::QUICK,
    )
    .await?;
    Ok(())
}

// ── what was found, kept ────────────────────────────────────────────────────

/// `$XDG_CACHE_HOME/ewe-mobile/<device>/clipboard.json`: what the last look
/// over the link found, so the page can say "on" while the link is down and
/// a verb does not ask the phone again each time. Pruned with the device's
/// cache when it is unpaired.
fn memo_path(dev_id: &str) -> Option<PathBuf> {
    apps::device_dir(&apps::cache_base(), dev_id).map(|d| d.join("clipboard.json"))
}

fn memo_read(dev_id: &str) -> Option<Json> {
    let v: Json = serde_json::from_str(&std::fs::read_to_string(memo_path(dev_id)?).ok()?).ok()?;
    (v["v"] == 1).then_some(v)
}

fn memo_write(dev_id: &str, app: &str, granted: bool) {
    let Some(p) = memo_path(dev_id) else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let doc = json!({ "v": 1, "app": app, "granted": granted, "at": apps::now_ms() });
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    if std::fs::write(&tmp, doc.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}

// ── phone → here, as a whole ────────────────────────────────────────────────

/// Look over the link, grant what is missing (always, with `force`), look
/// again, and tell the app when something was granted just now. The answer
/// is the page's `phoneToPc`:
/// `{ state: granted | missing | no-app | error, app, fresh, error }`.
pub async fn ensure(bus: Option<&Bus>, dev_id: &str, serial: &str, force: bool) -> Json {
    let fail = |e: String| json!({ "state": "error", "app": "", "fresh": false, "error": e });
    let before = match phone_state(serial).await {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    if before.is_empty() {
        return json!({ "state": "no-app", "app": "", "fresh": false, "error": "" });
    }
    let mut fresh = false;
    for (id, ok) in &before {
        if force || !ok {
            if let Err(e) = grant(serial, id).await {
                return fail(e);
            }
            fresh = true;
        }
    }
    let after = if fresh {
        match phone_state(serial).await {
            Ok(s) => s,
            Err(e) => return fail(e),
        }
    } else {
        before
    };
    let (app, ok) = after
        .iter()
        .find(|(_, ok)| *ok)
        .or_else(|| after.first())
        .cloned()
        .unwrap_or_default();
    memo_write(dev_id, &app, ok);
    if fresh && ok {
        // the app starts its watcher only when told (or when it comes to the
        // front); a phone out of KDE Connect's reach hears it next time
        if let Some(bus) = bus {
            let _ = apps::trigger(bus, dev_id, TRIGGER).await;
        }
    }
    json!({
        "state": if ok { "granted" } else { "missing" },
        "app": app,
        "fresh": fresh && ok,
        "error": if ok { "" } else { "The phone didn’t take the permission. Is ewe Mobile for Android up to date?" },
    })
}

/// What a verb does once it has the link up (`--screen`, `--open-app`): the
/// grant, unless the phone already has it by the last look. Best effort and
/// bounded — the window is already opening.
pub async fn ensure_once(bus: &Bus, dev_id: &str, serial: &str) {
    if memo_read(dev_id).is_some_and(|m| m["granted"] == true) {
        return;
    }
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        ensure(Some(bus), dev_id, serial, false),
    )
    .await;
}

// ── here → phone: the plugin's auto-share ───────────────────────────────────

fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| crate::tools::home().join(".config"))
}

/// The plugin's settings file (QSettings, INI), one per paired device.
pub fn config_path(base: &Path, dev_id: &str) -> Result<PathBuf, String> {
    kdc::dev_path(dev_id)?; // the id is a path element: checked
    Ok(base
        .join("kdeconnect")
        .join(dev_id)
        .join(PLUGIN)
        .join("config"))
}

/// `[General]` values of a QSettings INI file, as text.
fn ini_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut general = true; // keys before any group are General's
    for l in text.lines().map(str::trim) {
        if l.starts_with('[') {
            general = l == "[General]";
            continue;
        }
        if general {
            if let Some((k, v)) = l.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim());
                }
            }
        }
    }
    None
}

/// Is auto-share on? The plugin reads `autoShare`, falling back to the old
/// key `sendUnknown`, and is on when neither is there.
pub fn parse_autoshare(text: &str) -> bool {
    let off = |v: &str| matches!(v, "false" | "0");
    match ini_value(text, "autoShare").or_else(|| ini_value(text, "sendUnknown")) {
        Some(v) => !off(v),
        None => true,
    }
}

/// The file with `autoShare` set in `[General]` (or among the keys before
/// any group, which QSettings reads as General's), everything else kept as
/// it was. QSettings writes `true`/`false` for a bool and reads them back.
pub fn with_autoshare(text: &str, on: bool) -> String {
    let line = format!("autoShare={on}");
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let is_group = |l: &str| l.trim_start().starts_with('[');
    let is_key = |l: &str| {
        l.split_once('=')
            .is_some_and(|(k, _)| k.trim() == "autoShare")
    };
    // General's lines: after its header up to the next group, else the
    // lines before the first group when they hold any key
    let first_group = lines
        .iter()
        .position(|l| is_group(l))
        .unwrap_or(lines.len());
    let section = match lines.iter().position(|l| l.trim() == "[General]") {
        Some(h) => {
            let end = lines[h + 1..]
                .iter()
                .position(|l| is_group(l))
                .map_or(lines.len(), |i| h + 1 + i);
            Some((h + 1, end))
        }
        None if lines[..first_group].iter().any(|l| l.contains('=')) => Some((0, first_group)),
        None => None,
    };
    match section {
        Some((start, end)) => {
            let hits: Vec<usize> = (start..end).filter(|&i| is_key(&lines[i])).collect();
            if let Some(&first) = hits.first() {
                lines[first] = line;
                for &i in hits[1..].iter().rev() {
                    lines.remove(i);
                }
            } else {
                // after the section's last line that isn't blank
                let at = (start..end)
                    .rev()
                    .find(|&i| !lines[i].trim().is_empty())
                    .map_or(start, |i| i + 1);
                lines.insert(at, line);
            }
        }
        None => {
            let mut head = vec!["[General]".to_string(), line];
            if lines.iter().any(|l| !l.trim().is_empty()) {
                head.push(String::new());
            }
            head.append(&mut lines);
            lines = head;
        }
    }
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

/// Here → phone: on or off, and whether the plugin is loaded right now.
pub async fn pc_to_phone(bus: &Bus, dev_id: &str) -> Json {
    let on = config_path(&config_home(), dev_id)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| parse_autoshare(&t))
        .unwrap_or(true);
    let loaded = match kdc::dev_path(dev_id) {
        Ok(p) => bus
            .get_all(&format!("{p}/clipboard"), CLIPBOARD)
            .await
            .is_ok(),
        Err(_) => false,
    };
    json!({ "on": on, "loaded": loaded })
}

/// Switch auto-share, as kdeconnectd's own settings do: write the file
/// (whole or nothing), then `org.kde.kdeconnect.config.configChanged` on
/// `/kdeconnect/<device>/kdeconnect_clipboard` — the daemon re-reads it.
pub async fn set_autoshare(bus: &Bus, dev_id: &str, on: bool) -> Result<(), String> {
    let path = config_path(&config_home(), dev_id)?;
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let new = with_autoshare(&old, on);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, new).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    bus.conn()
        .emit_signal(
            None::<&str>,
            format!("/kdeconnect/{dev_id}/{PLUGIN}").as_str(),
            "org.kde.kdeconnect.config",
            "configChanged",
            &(),
        )
        .await
        .map_err(|e| e.to_string())
}

// ── the window's commands ───────────────────────────────────────────────────

/// The adb serial of this phone when the link is up (the server started
/// through `Server`, so the window stops it again on its way out).
async fn link_up(server: &adb::Server, name: &str) -> Option<String> {
    adb::tools().adb?;
    server.ensure().await;
    let st = adb::status(name).await;
    (st["connected"] == true).then(|| st["serial"].as_str().unwrap_or("").to_string())
}

async fn state(
    link: &Link,
    server: &adb::Server,
    device: &str,
    force: bool,
) -> Result<Json, String> {
    let bus = link.bus().await?;
    let name = kdc::devices_of(bus)
        .await
        .ok()
        .and_then(|l| l.into_iter().find(|d| d["id"] == device))
        .and_then(|d| d["name"].as_str().map(String::from))
        .unwrap_or_default();
    let here = pc_to_phone(bus, device).await;
    let phone = match link_up(server, &name).await {
        Some(serial) => ensure(Some(bus), device, &serial, force).await,
        None => {
            // the link is down: what the last look found, if any
            let m = memo_read(device);
            let granted = m.as_ref().is_some_and(|m| m["granted"] == true);
            json!({
                "state": if granted { "granted" } else { "no-link" },
                "app": m.as_ref().and_then(|m| m["app"].as_str()).unwrap_or(""),
                "fresh": false,
                "error": "",
                "remembered": granted,
            })
        }
    };
    Ok(json!({ "pcToPhone": here, "phoneToPc": phone }))
}

/// Both directions; with the link up, phone → here is granted on the way
/// when it is missing.
#[tauri::command]
pub async fn clipboard_state(
    link: State<'_, Link>,
    server: State<'_, adb::Server>,
    device: String,
) -> Result<Json, String> {
    state(&link, &server, &device, false).await
}

/// "Allow again": grant even when the phone says it has it, and tell the app.
#[tauri::command]
pub async fn clipboard_allow(
    link: State<'_, Link>,
    server: State<'_, adb::Server>,
    device: String,
) -> Result<Json, String> {
    state(&link, &server, &device, true).await
}

#[tauri::command]
pub async fn clipboard_autoshare(
    link: State<'_, Link>,
    device: String,
    on: bool,
) -> Result<(), String> {
    set_autoshare(link.bus().await?, &device, on).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_of_our_apps_is_there() {
        assert_eq!(
            parse_installed("package:io.github.prj786.ewemobile.debug\n"),
            vec!["io.github.prj786.ewemobile.debug"]
        );
        assert_eq!(
            parse_installed(
                "package:io.github.prj786.ewemobile\npackage:io.github.prj786.ewemobile.debug\n"
            ),
            APP_IDS.to_vec()
        );
        // the filter is a substring: someone else's lookalike is not ours
        assert!(parse_installed("package:io.github.prj786.ewemobile.evil\n").is_empty());
        assert!(parse_installed("").is_empty());
    }

    #[test]
    fn the_grants_as_android_prints_them() {
        let granted = "  requested permissions:\n    android.permission.READ_LOGS\n\
                       install permissions:\n      android.permission.READ_LOGS: granted=true\n";
        assert!(parse_read_logs(granted));
        let runtime = "    runtime permissions:\n      android.permission.READ_LOGS: granted=true, flags=[ USER_SET ]\n";
        assert!(parse_read_logs(runtime));
        assert!(!parse_read_logs(
            "  requested permissions:\n    android.permission.READ_LOGS\n"
        ));
        assert!(!parse_read_logs(
            "      android.permission.READ_LOGS: granted=false\n"
        ));
        assert!(!parse_read_logs(
            "      android.permission.READ_LOGS_EXTRA: granted=true\n"
        ));
        assert!(parse_overlay(
            "SYSTEM_ALERT_WINDOW: allow; time=+1h2m ago\n"
        ));
        assert!(parse_overlay("SYSTEM_ALERT_WINDOW: allow\n"));
        assert!(!parse_overlay("SYSTEM_ALERT_WINDOW: default\n"));
        assert!(!parse_overlay("SYSTEM_ALERT_WINDOW: ignore\n"));
        assert!(!parse_overlay("No operations.\n"));
        assert!(!parse_overlay(""));
    }

    #[test]
    fn auto_share_in_the_plugins_file() {
        assert!(parse_autoshare(""), "no file: the plugin's default is on");
        assert!(!parse_autoshare("[General]\nautoShare=false\n"));
        assert!(parse_autoshare("[General]\nautoShare=true\n"));
        assert!(!parse_autoshare("[General]\nsendUnknown=false\n"));
        assert!(parse_autoshare(
            "[General]\nsendUnknown=false\nautoShare=true\n"
        ));
        assert!(parse_autoshare("[Other]\nautoShare=false\n"));

        assert_eq!(with_autoshare("", false), "[General]\nautoShare=false\n");
        assert_eq!(
            with_autoshare("[General]\nautoShare=false\nsendPassword=true\n", true),
            "[General]\nautoShare=true\nsendPassword=true\n"
        );
        assert_eq!(
            with_autoshare("[General]\nsendPassword=false\n", false),
            "[General]\nsendPassword=false\nautoShare=false\n"
        );
        // another group after General: the key stays in General
        let t = with_autoshare("[General]\nsendPassword=true\n\n[Extra]\nx=1\n", false);
        assert_eq!(
            t,
            "[General]\nsendPassword=true\nautoShare=false\n\n[Extra]\nx=1\n"
        );
        assert!(!parse_autoshare(&t));
        assert_eq!(ini_value(&t, "sendPassword"), Some("true"));
        // keys before any group are General's; a doubled key goes
        assert_eq!(
            with_autoshare("autoShare=true\nautoShare=true\n[Extra]\nx=1\n", false),
            "autoShare=false\n[Extra]\nx=1\n"
        );
        // only another group: General is put first
        let t = with_autoshare("[Extra]\nx=1\n", false);
        assert!(t.starts_with("[General]\nautoShare=false\n"));
        assert!(t.contains("[Extra]\nx=1"));
        // round trip
        assert!(parse_autoshare(&with_autoshare(
            &with_autoshare("", false),
            true
        )));
    }

    /// Both directions against the stand-in daemon on a private bus and the
    /// fake adb (`tests/apps.sh` sets up the bus, a throwaway HOME and
    /// XDG_CONFIG_HOME, the fakes on PATH and FAKE_ADB_STATE).
    #[test]
    #[ignore = "run through tests/apps.sh (a private session bus)"]
    fn private_bus_clipboard() {
        use std::process::{Command, Stdio};
        assert_eq!(
            std::env::var("EWE_MOBILE_TEST_BUS").as_deref(),
            Ok("private"),
            "run tests/apps.sh — this must never run on the real session bus"
        );
        let cfg = std::env::var("XDG_CONFIG_HOME").expect("a throwaway XDG_CONFIG_HOME");
        assert!(
            Path::new(&cfg).starts_with(std::env::var("HOME").unwrap()),
            "XDG_CONFIG_HOME must be inside the test's throwaway HOME"
        );
        let fixture = std::env::var("EWE_MOBILE_FIXTURE").expect("EWE_MOBILE_FIXTURE");
        let log = std::env::var("EWE_MOBILE_TRIGGER_LOG").expect("EWE_MOBILE_TRIGGER_LOG");
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/standin-daemon.py");
        let mut daemon = Command::new("python3")
            .arg(&script)
            .arg(&fixture)
            .arg(&log)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .expect("python3 with dbus and gi");
        tauri::async_runtime::block_on(async {
            let bus = Bus::connect().await.unwrap().passive();
            for _ in 0..50 {
                if bus.owner().await.is_some() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            assert!(
                bus.owner().await.is_some(),
                "the stand-in never took its name"
            );
            let read_log = || std::fs::read_to_string(&log).unwrap_or_default();

            // here → phone: on by default, the plugin loaded; off and on again
            let st = pc_to_phone(&bus, "abc123").await;
            assert_eq!(st, json!({ "on": true, "loaded": true }));
            set_autoshare(&bus, "abc123", false).await.unwrap();
            let file = config_path(Path::new(&cfg), "abc123").unwrap();
            assert_eq!(
                std::fs::read_to_string(&file).unwrap(),
                "[General]\nautoShare=false\n"
            );
            assert_eq!(pc_to_phone(&bus, "abc123").await["on"], false);
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            assert!(
                read_log().contains("configChanged /kdeconnect/abc123/kdeconnect_clipboard\n"),
                "the daemon was not told: {:?}",
                read_log()
            );
            set_autoshare(&bus, "abc123", true).await.unwrap();
            assert_eq!(pc_to_phone(&bus, "abc123").await["on"], true);
            assert!(set_autoshare(&bus, "../x", true).await.is_err());

            // phone → here: granted once over the link, the app told once
            let serial = "adb-FAKE0001-abcdef._adb-tls-connect._tcp";
            let first = ensure(Some(&bus), "abc123", serial, false).await;
            assert_eq!(first["state"], "granted", "{first}");
            assert_eq!(first["app"], "io.github.prj786.ewemobile.debug");
            assert_eq!(first["fresh"], true);
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            assert_eq!(read_log().matches("ewe:clipboard\n").count(), 1);
            assert_eq!(memo_read("abc123").unwrap()["granted"], true);
            let again = ensure(Some(&bus), "abc123", serial, false).await;
            assert_eq!(again["state"], "granted");
            assert_eq!(again["fresh"], false, "granted already: nothing done");
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            assert_eq!(read_log().matches("ewe:clipboard\n").count(), 1);
            // "Allow again" grants and tells even so
            let forced = ensure(Some(&bus), "abc123", serial, true).await;
            assert_eq!(forced["fresh"], true);
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            assert_eq!(read_log().matches("ewe:clipboard\n").count(), 2);
            // a verb with the grant on record asks the phone nothing
            let adb_log = std::env::var("FAKE_ADB_LOG").unwrap();
            let before = std::fs::read_to_string(&adb_log)
                .unwrap_or_default()
                .lines()
                .count();
            ensure_once(&bus, "abc123", serial).await;
            let after = std::fs::read_to_string(&adb_log)
                .unwrap_or_default()
                .lines()
                .count();
            assert_eq!(before, after);
            let all = std::fs::read_to_string(&adb_log).unwrap_or_default();
            assert!(!all.contains("force-stop"), "never am force-stop: {all}");
        });
        let _ = daemon.kill();
        let _ = daemon.wait();
    }

    #[test]
    fn the_plugins_file_is_where_kdeconnectd_reads_it() {
        let base = Path::new("/home/you/.config");
        assert_eq!(
            config_path(base, "ab38d75f").unwrap(),
            Path::new("/home/you/.config/kdeconnect/ab38d75f/kdeconnect_clipboard/config")
        );
        assert!(config_path(base, "../evil").is_err());
    }
}
