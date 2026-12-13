//! devmock.js' answers for the screen + apps slice — the debugging link
//! (`adb=none|tools|seen|pairing|paired|connected`), the mirror (`mirror=1`),
//! the stock app (`stock=1`), the keys (`keyboard=1`, `deaf=1`) — and the
//! scenes' queries and `pre` changes (`scripts/mock-shots.sh`). The
//! Screen, Apps and Remote pages share these answers; they live here once.
//!
//! What the mock changes as it is used (a mirror opened, the code taken, the
//! launcher switch) is kept per demo in [`LIVE`], found by the number the
//! scene put in the demo's `extra` (the demo answers through `&self`).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

use crate::demo::{Demo, apps};
use crate::format::DEMO_NOW_MS;
use crate::store::screen::SCREEN_CLASS;

/// The demo's `extra` keys this slice reads.
const LIVE_KEY: &str = "screen.live";
const KEYBOARD: &str = "remote.keyboard";
const DEAF: &str = "remote.deaf";

/// What the mock keeps between answers (devmock.js' `windows`, `paired`,
/// `connected`, `launcherApps`).
#[derive(Debug)]
struct Live {
    windows: Vec<Value>,
    paired: bool,
    connected: bool,
    launcher: bool,
}

static LIVE: Mutex<BTreeMap<u64, Live>> = Mutex::new(BTreeMap::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

fn mirror_of(package: Option<&str>) -> Value {
    json!({ "class": SCREEN_CLASS, "title": "Pixel 9", "package": package })
}

/// `f` on the demo's live state, made from its query the first time (a demo
/// built without a scene answers from its query and keeps nothing).
fn with<R>(d: &Demo, f: impl FnOnce(&mut Live) -> R) -> R {
    let fresh = || Live {
        windows: if d.mirror {
            vec![mirror_of(None)]
        } else {
            Vec::new()
        },
        paired: d.adb == "paired" || d.adb == "connected",
        connected: d.adb == "connected",
        launcher: true,
    };
    match d.extra.get(LIVE_KEY).and_then(Value::as_u64) {
        Some(id) => {
            let mut map = LIVE.lock().unwrap_or_else(|e| e.into_inner());
            f(map.entry(id).or_insert_with(fresh))
        }
        None => f(&mut fresh()),
    }
}

fn flag(d: &Demo, key: &str) -> bool {
    d.extra.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// `adbStatus()`.
fn adb_status(d: &Demo) -> Value {
    let (paired, connected) = with(d, |l| (l.paired, l.connected));
    let mode = d.adb.as_str();
    let tools = mode != "none";
    let mut services = Vec::new();
    if ["seen", "pairing", "paired", "connected"].contains(&mode) {
        services.push(json!({ "name": "adb-0A1B2C3D4E5F6G-AbCdEf", "kind": "connect", "host": "192.168.1.5", "port": 39855 }));
    }
    if mode == "pairing" && !paired {
        services.push(json!({ "name": "adb-0A1B2C3D4E5F6G-AbCdEf", "kind": "pairing", "host": "192.168.1.5", "port": 41021 }));
    }
    json!({
        "ok": true,
        "tools": { "adb": tools, "scrcpy": tools },
        "paired": paired,
        "connected": connected,
        "serial": if connected { "adb-0A1B2C3D4E5F6G-AbCdEf._adb-tls-connect._tcp" } else { "" },
        "model": if connected { "Pixel 9" } else { "" },
        "services": services,
        "devices": [],
    })
}

/// The slice's answers (`None`: the demo's own, or another page's).
pub fn answer(d: &Demo, cmd: &str, a: &Value) -> Option<Result<Value, String>> {
    let v = match cmd {
        "adb_status" | "adb_look" => adb_status(d),
        "adb_services" => adb_status(d)["services"].clone(),
        "adb_pair" => {
            if a["code"] != "123456" {
                return Some(Err("The phone refused the code. Read the six digits again — each attempt gets a new code.".into()));
            }
            with(d, |l| {
                l.paired = true;
                l.connected = true;
            });
            json!("adb-0A1B2C3D4E5F6G-AbCdEf")
        }
        "adb_connect" => {
            with(d, |l| l.connected = true);
            Value::Null
        }
        "tools_offer" => json!(true),
        "screen_start" => with(d, |l| {
            if l.windows.iter().any(|w| w["class"] == SCREEN_CLASS) {
                json!("focused")
            } else {
                l.windows.push(mirror_of(None));
                json!("opened")
            }
        }),
        "window_stop" => with(d, |l| {
            let before = l.windows.len();
            l.windows.retain(|w| w["class"] != a["class"]);
            json!(l.windows.len() != before)
        }),
        "windows_state" => with(d, |l| json!({ "windows": l.windows, "died": [] })),
        // C3′: "here" is the phone's screen window — brought forward when it
        // is up, else opened with the app in it
        "app_open" => {
            let place = a["where"].as_str().unwrap_or("auto");
            let package = a["package"].as_str().unwrap_or("");
            let connected = with(d, |l| l.connected);
            if !connected && place == "here" {
                return Some(Err("The phone isn’t connected for debugging.".into()));
            }
            if place == "phone" || (place == "auto" && !connected) {
                if d.stock {
                    return Some(Err("Pixel 9 runs the stock KDE Connect app, which can’t open apps. Install ewe Mobile on it.".into()));
                }
                json!({ "where": "phone", "mirror": null })
            } else {
                with(d, |l| {
                    if l.windows.iter().any(|w| w["class"] == SCREEN_CLASS) {
                        json!({ "where": "here", "mirror": "focused" })
                    } else {
                        l.windows.push(mirror_of(Some(package)));
                        json!({ "where": "here", "mirror": "opened" })
                    }
                })
            }
        }
        "apps_scrcpy" => json!({
            "updated": DEMO_NOW_MS,
            "apps": scrcpy_list(),
        }),
        "apps_refresh" => {
            d.emit(json!({ "kind": "apps", "device": "mock_pixel" }));
            Value::Null
        }
        "launcher_setting" => json!(with(d, |l| l.launcher)),
        "set_launcher_setting" => {
            let on = a["on"].as_bool().unwrap_or(true);
            with(d, |l| l.launcher = on);
            Value::Null
        }
        "keyboard_state" => json!(flag(d, KEYBOARD)),
        // a phone that types what it is sent says so; `deaf=1` is one with
        // no text field open — it takes the key and answers nothing
        "key_send" | "text_send" => {
            if !flag(d, DEAF) {
                d.emit(json!({ "kind": "keyEcho", "device": "mock_pixel" }));
            }
            Value::Null
        }
        _ => return None,
    };
    Some(Ok(v))
}

/// scrcpy's list: the apps without their icons.
pub fn scrcpy_list() -> Vec<Value> {
    apps()
        .into_iter()
        .map(|mut a| {
            a["icon"] = json!("");
            a
        })
        .collect()
}

/// The slice's scenes: the mock's query (mock-shots.sh's second column).
const QUERIES: &[(&str, &str)] = &[
    ("screen", "clip=granted"),
    ("screen-end", "clip=granted"),
    ("screen-mirroring", "mirror=1&clip=granted"),
    ("screen-starting", "clip=granted"),
    ("screen-started", "clip=granted"),
    ("screen-options", "clip=granted"),
    ("screen-tools", "adb=none"),
    ("screen-wireless-off", "adb=tools"),
    ("screen-seen", "adb=seen"),
    ("screen-pairing", "adb=pairing"),
    ("screen-pairing-code", "adb=pairing"),
    ("screen-pair-wrong", "adb=pairing"),
    ("screen-paired", "adb=paired"),
    ("apps-nolink", "adb=seen"),
    ("apps-mirroring", "mirror=1"),
    ("apps-opened-phone", "adb=seen"),
    ("apps-stock", "stock=1"),
    ("apps-stock-nolink", "stock=1&adb=seen"),
    ("apps-scrcpy-loading", "stock=1"),
    ("apps-scrcpy", "stock=1"),
    ("apps-scrcpy-refresh", "stock=1"),
    ("apps-away", "scene=away&adb=seen"),
    ("apps-nothing", "scene=away&adb=seen"),
    ("remote", "keyboard=1"),
    ("remote-typing", "keyboard=1"),
    ("remote-untaken", "keyboard=1&deaf=1"),
    ("remote-away", "scene=away"),
];

/// A scene's query and its `pre` (`__shot.mock` / `fail` / `wrap`).
pub fn scene(d: &mut Demo, scene: &str) {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    d.extra.insert(LIVE_KEY.into(), json!(id));
    if let Some((_, q)) = QUERIES.iter().find(|(n, _)| *n == scene) {
        d.query(q);
        for kv in q.split('&') {
            match kv {
                "keyboard=1" => {
                    d.extra.insert(KEYBOARD.into(), json!(true));
                }
                "deaf=1" => {
                    d.extra.insert(DEAF.into(), json!(true));
                }
                _ => {}
            }
        }
    }
    match scene {
        "screen-starting" => d.hang("screen_start"),
        "screen-looking" => d.hang("adb_status"),
        "screen-adb-error" => d.fail("adb_status", "adb didn’t answer in time."),
        "screen-clip-allowing" => d.hang("clipboard_state"),
        // the first listing is the scene's own (the page's Apps scene)
        "apps-scrcpy-loading" | "apps-scrcpy-refresh" => d.hang("apps_scrcpy"),
        "apps-reading" => d.hang("apps"),
        "apps-error" => d.fail("apps", "KDE Connect didn’t answer."),
        "apps-nothing" => {
            d.wraps.insert(
                "apps".into(),
                json!({ "source": "none", "updated": 0, "apps": [] }),
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mobile_core::api::Fake;

    #[test]
    fn the_link_answers_as_devmock_did() {
        let d = Demo::for_scene("screen-pairing", true);
        let st = d
            .invoke("adb_status", &json!({ "device": "mock_pixel" }))
            .unwrap();
        assert_eq!(st["services"].as_array().unwrap().len(), 2);
        assert_eq!(st["paired"], false);
        assert!(d.invoke("adb_pair", &json!({ "code": "111111" })).is_err());
        assert!(d.invoke("adb_pair", &json!({ "code": "123456" })).is_ok());
        let st = d
            .invoke("adb_status", &json!({ "device": "mock_pixel" }))
            .unwrap();
        assert_eq!(st["paired"], true);
        assert_eq!(st["services"].as_array().unwrap().len(), 1);
        // the mirror opens once, then comes forward
        assert_eq!(d.invoke("screen_start", &json!({})).unwrap(), "opened");
        assert_eq!(d.invoke("screen_start", &json!({})).unwrap(), "focused");
        assert_eq!(
            d.invoke("windows_state", &json!({})).unwrap()["windows"][0]["class"],
            SCREEN_CLASS
        );
        assert_eq!(
            d.invoke("window_stop", &json!({ "class": SCREEN_CLASS }))
                .unwrap(),
            true
        );
        // no link: an app opens on the phone; the stock app can't
        let d = Demo::for_scene("apps-stock-nolink", true);
        assert!(
            d.invoke(
                "app_open",
                &json!({ "where": "auto", "package": "com.whatsapp" })
            )
            .is_err()
        );
        let d = Demo::for_scene("apps-opened-phone", true);
        assert_eq!(
            d.invoke(
                "app_open",
                &json!({ "where": "auto", "package": "com.whatsapp" })
            )
            .unwrap()["where"],
            "phone"
        );
        assert_eq!(d.invoke("keyboard_state", &json!({})).unwrap(), false);
        assert_eq!(
            Demo::for_scene("remote", true)
                .invoke("keyboard_state", &json!({}))
                .unwrap(),
            true
        );
        assert!(Demo::for_scene("screen-looking", true).hangs("adb_status", &json!({})));
    }
}
