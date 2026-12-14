//! The Screen and Apps pages' commands, and the headless verbs of C3
//! (`--apps`, `--open-app`, `--screen`, `--adb-status`): what the window
//! asks over `invoke`, and what the dock popup and the launcher entries ask
//! on the command line. The same functions underneath (`apps.rs`, `adb.rs`).
//!
//! A headless verb opens no window, never starts kdeconnectd (a passive bus
//! handle), spawns scrcpy detached and returns at once; it prints one JSON
//! line and exits 0 whatever happened (house rule 5).
//!
//! C3′ (`docs/FEATURE-RICH.md`): "here" is the phone's screen window. There
//! is one mirror per phone; an app opened here starts on the phone's own
//! screen and the mirror comes forward — or opens with the app in it.

use std::sync::Mutex;

use serde_json::{json, Value as Json};

use crate::adb::{self, ScreenOpts, SCREEN_CLASS};
use crate::apps;
use crate::bus::Bus;
use crate::clip;
use crate::kdc::{self, Link};

/// A scrcpy window this process started: a phone's mirrored screen
/// (`serial`: which phone; `package`: the app it was opened for, if one).
struct Win {
    class: String,
    title: String,
    package: Option<String>,
    serial: Option<String>,
    child: std::process::Child,
}

/// The scrcpy windows this app opened, so the page can show which are up
/// and stop them. A window outlives the app; this list does not.
#[derive(Default)]
pub struct Windows(Mutex<Vec<Win>>);

impl Windows {
    fn push(
        &self,
        class: String,
        title: String,
        package: Option<String>,
        serial: Option<String>,
        child: std::process::Child,
    ) {
        if let Ok(mut w) = self.0.lock() {
            // the same phone's mirror again: the old one is no longer listed,
            // but its process is still ours to reap (else it stays a zombie)
            let (gone, keep): (Vec<Win>, Vec<Win>) = std::mem::take(&mut *w)
                .into_iter()
                .partition(|x| x.class == class && x.serial == serial);
            *w = keep;
            for mut old in gone {
                std::thread::spawn(move || {
                    let _ = old.child.wait();
                });
            }
            w.push(Win {
                class,
                title,
                package,
                serial,
                child,
            });
        }
    }
    /// Reap what ended; what is still up, as JSON. `died` carries the last
    /// complaint of a window that ended since the previous look.
    fn state(&self) -> Json {
        let mut died = Vec::new();
        let mut up = Vec::new();
        let mut ours = Vec::new();
        if let Ok(mut w) = self.0.lock() {
            w.retain_mut(|x| match x.child.try_wait() {
                Ok(Some(status)) => {
                    let words = adb::last_words(&x.class);
                    died.push(json!({ "class": x.class, "title": x.title, "package": x.package, "serial": x.serial, "ok": status.success(), "words": words }));
                    false
                }
                Ok(None) => {
                    ours.push(x.child.id());
                    up.push(json!({ "class": x.class, "title": x.title, "package": x.package, "serial": x.serial }));
                    true
                }
                Err(_) => false,
            });
        }
        // a mirror someone else started (a launcher entry, the dock) is the
        // same window to the page: it shows as up and Stop ends it
        for (pid, serial) in adb::mirror_procs() {
            if !ours.contains(&pid) {
                up.push(json!({ "class": SCREEN_CLASS, "title": "", "package": null, "serial": serial, "external": true, "pid": pid }));
            }
        }
        json!({ "windows": up, "died": died })
    }
    /// Stop a window of this class — of this phone when `serial` is given.
    fn stop(&self, class: &str, serial: Option<&str>) -> bool {
        let Ok(mut w) = self.0.lock() else {
            return false;
        };
        let mut found = false;
        let mut ours = Vec::new();
        w.retain_mut(|x| {
            if x.class == class && serial.is_none_or(|s| x.serial.as_deref() == Some(s)) {
                found = true;
                let _ = x.child.kill();
                let _ = x.child.wait();
                false
            } else {
                ours.push(x.child.id());
                true
            }
        });
        drop(w);
        // the mirror another launch started: our own scrcpy, in this
        // session (see `adb::mirror_procs`), asked to end like a window —
        // only when the phone is known by its serial: with none, nothing
        // but this process's own windows is stopped (another phone's
        // scrcpy is never killed, review 4)
        if let (false, true, Some(want)) = (found, class == SCREEN_CLASS, serial) {
            for (pid, s) in adb::mirror_procs() {
                if !ours.contains(&pid) && s.as_deref() == Some(want) {
                    found |= crate::tools::spawn_reaped("kill", &["-TERM", &pid.to_string()]);
                }
            }
        }
        found
    }
    /// A scrcpy of ours still up — this process's, or a mirror another
    /// launch started (it uses the same adb server).
    pub fn any_running(&self) -> bool {
        self.0
            .lock()
            .map(|mut w| w.iter_mut().any(|x| matches!(x.child.try_wait(), Ok(None))))
            .unwrap_or(false)
            || !adb::mirror_procs().is_empty()
    }
}

/// The phone this is about: the one named, else the paired one in reach,
/// else the paired one. `(id, name, reachable)`.
async fn pick_device(
    bus: &Bus,
    wanted: Option<&str>,
) -> Result<(String, String, bool), (String, String)> {
    if !bus.daemon_running().await {
        return Err((
            "no-device".into(),
            "The phone link (KDE Connect) isn’t running.".into(),
        ));
    }
    let list = kdc::devices_of(bus)
        .await
        .map_err(|e| ("no-device".to_string(), e))?;
    let pick = match wanted {
        Some(id) => list.iter().find(|d| d["id"] == id && d["paired"] == true),
        None => list
            .iter()
            .find(|d| d["paired"] == true && d["reachable"] == true)
            .or_else(|| list.iter().find(|d| d["paired"] == true)),
    };
    match pick {
        Some(d) => Ok((
            d["id"].as_str().unwrap_or("").to_string(),
            d["name"].as_str().unwrap_or("").to_string(),
            d["reachable"].as_bool().unwrap_or(false),
        )),
        None => Err((
            "no-device".into(),
            "No phone is paired with this computer.".into(),
        )),
    }
}

fn err(code: &str, msg: &str) -> Json {
    json!({ "ok": false, "error": code, "message": msg })
}

fn cache_rows(rows: &[apps::Cached]) -> Json {
    serde_json::to_value(rows).unwrap_or(Json::Array(vec![]))
}

// ── the Apps page ───────────────────────────────────────────────────────────

/// The phone's apps: live from the phone when it is in reach and runs ewe
/// Mobile (writing C2 and C4 on the way), else from the cache. Icons as
/// `data:` URLs for the page.
pub async fn apps(link: &Link, device: String) -> Result<Json, String> {
    let bus = link.bus().await?;
    let (id, name, reachable) = pick_device(bus, Some(&device)).await.map_err(|(_, m)| m)?;
    let (source, rows, updated) = apps::sync(bus, &id, &name, reachable).await;
    Ok(json!({
        "source": source,
        "updated": updated,
        "apps": rows.iter().map(apps::row_json).collect::<Vec<_>>(),
    }))
}

/// Ask the phone for its list again.
pub async fn apps_refresh(link: &Link, device: String) -> Result<(), String> {
    apps::trigger(link.bus().await?, &device, "ewe:refresh").await
}

/// The fallback list, from `scrcpy --list-apps` (12.5 s a call, so it is
/// kept in the device's cache folder for a day unless `refresh`).
pub async fn apps_scrcpy(link: &Link, device: String, refresh: bool) -> Result<Json, String> {
    let bus = link.bus().await?;
    let (id, name, _) = pick_device(bus, Some(&device)).await.map_err(|(_, m)| m)?;
    let file = apps::device_dir(&apps::cache_base(), &id)
        .ok_or("bad device id")?
        .join("scrcpy-apps.json");
    if !refresh {
        if let Ok(text) = std::fs::read_to_string(&file) {
            if let Ok(v) = serde_json::from_str::<Json>(&text) {
                let age = apps::now_ms().saturating_sub(v["updated"].as_u64().unwrap_or(0));
                if age < 24 * 3600 * 1000 && v["apps"].is_array() {
                    return Ok(v);
                }
            }
        }
    }
    let serial = adb::serial_for(&name).await.map_err(|(_, m)| m)?;
    let list = adb::list_apps(&serial).await?;
    let v = json!({
        "updated": apps::now_ms(),
        "apps": list.iter().map(|(n, p, s)| json!({ "package": p, "name": n, "sys": s, "icon": "" })).collect::<Vec<_>>(),
    });
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // whole or not at all: a reader never sees half a list (review 8)
    let _ = apps::atomic_write(&file, v.to_string().as_bytes());
    Ok(v)
}

/// Open an app: `here` (in the phone's screen window, needs adb), `phone`
/// (on the phone's screen, through C1), or `auto` (here when adb is
/// connected, else phone). `opts`: the Screen page's options, for a mirror
/// opened for the app. Answers `{ where: here | phone, mirror: opened |
/// focused | running | null }`.
pub async fn app_open(
    link: &Link,
    windows: &Windows,
    server: &adb::Server,
    device: String,
    package: String,
    r#where: String,
    opts: Option<ScreenOpts>,
) -> Result<Json, String> {
    let bus = link.bus().await?;
    if r#where != "phone" {
        server.ensure().await;
    }
    let opts = opts.unwrap_or_default();
    match open_app(bus, Some(&device), &package, &r#where, &opts).await {
        Ok(o) => {
            if let Some(child) = o.child {
                windows.push(
                    SCREEN_CLASS.into(),
                    o.title,
                    Some(package),
                    o.serial.clone(),
                    child,
                );
            }
            if let Some(serial) = o.serial {
                grant_later(bus, &o.device, serial);
            }
            Ok(json!({ "where": o.place, "mirror": o.mirror }))
        }
        Err((_, m)) => Err(m),
    }
}

/// C9 on the way: with the link up, the phone's clipboard may come here —
/// granted once, in the background (the window is already opening).
fn grant_later(bus: &Bus, device: &str, serial: String) {
    let bus = bus.clone();
    let device = device.to_string();
    crate::rt::spawn(async move {
        clip::ensure_once(&bus, &device, &serial).await;
    });
}

/// The phone's screen in its window: brought forward when it is up, else
/// opened (C3, C3′, C11). Only THIS phone's mirror counts (by the serial its
/// scrcpy was started with, or its title, the phone's name): with two
/// phones, the other's window is left alone and this one gets its own.
/// With `app`, that app starts on the phone's screen — over adb into the
/// mirror that is up, or by scrcpy as the mirror opens (`--start-app`). The
/// phone is woken first; one that was asleep or locked keeps its own screen
/// dark and stays awake while the window is open. Answers how: `focused`
/// (the window came forward), `running` (a mirror is starting, or it could
/// not be brought forward — no Hyprland, or Hyprland said no) or `opened`
/// (with the scrcpy it started).
pub async fn show_mirror(
    serial: &str,
    title: &str,
    opts: &ScreenOpts,
    app: Option<&str>,
) -> Result<(&'static str, Option<std::process::Child>), (String, String)> {
    let mut o = opts.clone();
    if app.is_some() && adb::wake(serial).await {
        o.screen_off = true;
        o.keep_active = true;
    }
    if let Some(win) = adb::find_window(serial, title).await {
        if let Some(pkg) = app {
            adb::start_app(serial, pkg).await?;
        }
        let how = if adb::focus(&win).await {
            "focused"
        } else {
            "running"
        };
        return Ok((how, None));
    }
    if adb::mirror_pid(serial).is_some() {
        if let Some(pkg) = app {
            adb::start_app(serial, pkg).await?;
        }
        return Ok(("running", None));
    }
    let child =
        adb::spawn(SCREEN_CLASS, &adb::mirror_args(serial, title, &o, app)).map_err(|e| {
            (
                "scrcpy-failed".to_string(),
                format!("scrcpy didn’t start: {e}"),
            )
        })?;
    Ok(("opened", Some(child)))
}

/// Where an app went.
struct Opened {
    /// `here` | `phone`
    place: &'static str,
    /// here: `opened` | `focused` | `running`
    mirror: Option<&'static str>,
    child: Option<std::process::Child>,
    /// the mirror's title: the phone's name
    title: String,
    device: String,
    /// here: the link's serial (for C9)
    serial: Option<String>,
}

/// The shared heart of `app_open` and `--open-app`.
async fn open_app(
    bus: &Bus,
    device: Option<&str>,
    package: &str,
    place: &str,
    opts: &ScreenOpts,
) -> Result<Opened, (String, String)> {
    if !apps::package_ok(package) {
        return Err(("unknown-app".into(), "That isn’t a package name.".into()));
    }
    let (id, name, reachable) = pick_device(bus, device).await?;
    let here = match place {
        "here" => true,
        "phone" => false,
        _ => adb::serial_for(&name).await.is_ok(),
    };
    if here {
        let serial = adb::serial_for(&name).await?;
        let (how, child) = show_mirror(&serial, &name, opts, Some(package)).await?;
        return Ok(Opened {
            place: "here",
            mirror: Some(how),
            child,
            title: name,
            device: id,
            serial: Some(serial),
        });
    }
    if !reachable {
        return Err(("away".into(), format!("{name} isn’t in reach.")));
    }
    let live = apps::apps_live(bus, &id)
        .await
        .map_err(|e| ("away".to_string(), e))?;
    let Some(list) = live else {
        return Err(("unknown-app".into(), format!("{name} runs the stock KDE Connect app, which can’t open apps. Install ewe Mobile on it.")));
    };
    if !list.iter().any(|a| a.package == package) {
        return Err((
            "unknown-app".into(),
            "The phone doesn’t have that app.".into(),
        ));
    }
    apps::trigger(bus, &id, package)
        .await
        .map_err(|e| ("away".to_string(), e))?;
    Ok(Opened {
        place: "phone",
        mirror: None,
        child: None,
        title: name,
        device: id,
        serial: None,
    })
}

pub async fn launcher_setting() -> bool {
    apps::launcher_setting().await
}

/// Flip "Show the phone's apps in the launcher" and rewrite every entry.
pub async fn set_launcher_setting(link: &Link, on: bool) -> Result<(), String> {
    apps::set_launcher_setting(on).await?;
    let bus = link.bus().await?;
    if let Ok(list) = kdc::devices_of(bus).await {
        for d in list.iter().filter(|d| d["paired"] == true) {
            let id = d["id"].as_str().unwrap_or("");
            let name = d["name"].as_str().unwrap_or("");
            if let Some((rows, _, _)) = apps::read_cache(&apps::cache_base(), id) {
                let _ = apps::write_entries(&apps::entries_dir(), id, name, &rows, on);
            }
        }
    }
    Ok(())
}

// ── the Screen page ─────────────────────────────────────────────────────────

/// The Screen page's look at the link: the page that sets it up. With no
/// adb server running one is started (and noted, so the window stops it on
/// its way out) — Wireless debugging cannot be found without one; with one
/// running nothing is started.
pub async fn adb_status(link: &Link, server: &adb::Server, device: String) -> Result<Json, String> {
    let bus = link.bus().await?;
    server.ensure().await;
    let name = pick_device(bus, Some(&device))
        .await
        .map(|(_, n, _)| n)
        .unwrap_or_default();
    Ok(adb::status(&name).await)
}

/// A look at the link that never starts adb's server (the Media and Apps
/// pages: is the screen link up?).
pub async fn adb_look(link: &Link, device: String) -> Result<Json, String> {
    let bus = link.bus().await?;
    let name = pick_device(bus, Some(&device))
        .await
        .map(|(_, n, _)| n)
        .unwrap_or_default();
    Ok(adb::status_passive(&name).await)
}

pub async fn adb_services() -> Result<Vec<adb::Service>, String> {
    adb::services().await
}

pub async fn adb_pair(
    server: &adb::Server,
    host: String,
    port: u16,
    code: String,
) -> Result<String, String> {
    server.ensure().await;
    adb::pair(&host, port, &code).await
}

pub async fn adb_connect(server: &adb::Server, host: String, port: u16) -> Result<(), String> {
    server.ensure().await;
    adb::connect(&host, port).await
}

/// Komble, on the package that is missing. False: no Komble either.
pub async fn tools_offer() -> bool {
    adb::offer_tools(&adb::tools())
}

/// Mirror the screen — or bring the mirror that is up forward. Answers how
/// (`opened` | `focused` | `running`).
pub async fn screen_start(
    link: &Link,
    windows: &Windows,
    server: &adb::Server,
    device: String,
    opts: ScreenOpts,
) -> Result<String, String> {
    let bus = link.bus().await?;
    let (id, name, _) = pick_device(bus, Some(&device)).await.map_err(|(_, m)| m)?;
    server.ensure().await;
    let serial = adb::serial_for(&name).await.map_err(|(_, m)| m)?;
    let (how, child) = show_mirror(&serial, &name, &opts, None)
        .await
        .map_err(|(_, m)| m)?;
    if let Some(child) = child {
        windows.push(SCREEN_CLASS.into(), name, None, Some(serial.clone()), child);
    }
    grant_later(bus, &id, serial);
    Ok(how.into())
}

/// Stop a mirror (this phone's when `serial` is given: the adb serial the
/// page knows).
pub async fn window_stop(
    windows: &Windows,
    class: String,
    serial: Option<String>,
) -> Result<bool, String> {
    Ok(windows.stop(&class, serial.as_deref().filter(|s| !s.is_empty())))
}

/// Which scrcpy windows of ours are up, and which just ended (with words).
pub async fn windows_state(windows: &Windows) -> Result<Json, String> {
    Ok(windows.state())
}

// ── C3: the command line ────────────────────────────────────────────────────

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == flag {
            return it.next().cloned();
        }
        if let Some(v) = a.strip_prefix(&format!("{flag}=")) {
            return Some(v.to_string());
        }
    }
    None
}

/// Is this a headless verb? Then its one JSON line.
pub fn headless(args: &[String]) -> Option<Json> {
    let has = |f: &str| {
        args.iter()
            .any(|a| a == f || a.starts_with(&format!("{f}=")))
    };
    if !(has("--apps") || has("--open-app") || has("--screen") || has("--adb-status")) {
        return None;
    }
    Some(crate::rt::block_on(run(args)))
}

async fn run(args: &[String]) -> Json {
    let has = |f: &str| {
        args.iter()
            .any(|a| a == f || a.starts_with(&format!("{f}=")))
    };
    let device = flag_value(args, "--device");
    let bus = match Bus::connect().await {
        Ok(b) => b.passive(),
        Err(e) => return err("no-device", &e),
    };
    if has("--adb-status") {
        // a status probe only looks: it never changes the phone and never
        // starts adb's server
        let name = pick_device(&bus, device.as_deref())
            .await
            .map(|(_, n, _)| n)
            .unwrap_or_default();
        return adb::status_passive(&name).await;
    }
    if has("--apps") {
        let (id, name, reachable) = match pick_device(&bus, device.as_deref()).await {
            Ok(d) => d,
            Err((c, m)) => return err(&c, &m),
        };
        let (source, rows, updated) = apps::sync(&bus, &id, &name, reachable).await;
        // a list, not an action: the link as it is (no server started)
        let serial = adb::serial_if_up(&name).await;
        let adb_ok = serial.is_some();
        if let Some(serial) = &serial {
            clip::ensure_once(&bus, &id, serial).await;
        }
        return json!({
            "ok": true,
            "device": id,
            "deviceName": name,
            "reachable": reachable,
            "adb": adb_ok,
            "source": source,
            "updated": updated,
            "apps": cache_rows(&rows),
        });
    }
    if has("--screen") {
        let (id, name, _) = match pick_device(&bus, device.as_deref()).await {
            Ok(d) => d,
            Err((c, m)) => return err(&c, &m),
        };
        let serial = match adb::serial_for(&name).await {
            Ok(s) => s,
            Err((c, m)) => return err(&c, &m),
        };
        return match show_mirror(&serial, &name, &ScreenOpts::default(), None).await {
            Ok((how, child)) => {
                let pid = child.map(|c| c.id());
                clip::ensure_once(&bus, &id, &serial).await;
                json!({ "ok": true, "class": SCREEN_CLASS, "title": name, "pid": pid, "mirror": how })
            }
            Err((c, m)) => err(&c, &m),
        };
    }
    // --open-app
    let Some(package) = flag_value(args, "--open-app") else {
        return err("unknown-app", "--open-app needs a package name.");
    };
    let place = if has("--here") {
        "here"
    } else if has("--phone") {
        "phone"
    } else {
        "auto"
    };
    match open_app(
        &bus,
        device.as_deref(),
        &package,
        place,
        &ScreenOpts::default(),
    )
    .await
    {
        Ok(o) => {
            let here = o.place == "here";
            let pid = o.child.map(|c| c.id());
            if let Some(serial) = &o.serial {
                clip::ensure_once(&bus, &o.device, serial).await;
            }
            json!({
                "ok": true,
                "package": package,
                "where": o.place,
                // C3′: an app opened here is in the phone's screen window
                "window": here.then_some("screen"),
                "class": here.then_some(SCREEN_CLASS),
                "mirror": o.mirror,
                "pid": pid,
            })
        }
        Err((c, m)) => err(&c, &m),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_with_no_serial_kills_nothing_another_launch_started() {
        // review 4: a mirror another launch started is stopped only when the
        // phone is known by its serial — with none, it may be another phone's
        let serial = format!("adb-TEST-review4-{}", std::process::id());
        let script =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fakebin/scrcpy");
        let mut child = std::process::Command::new(&script)
            .arg(format!("--serial={serial}"))
            .env("SDL_APP_ID", SCREEN_CLASS)
            .env("FAKE_SCRCPY_SLEEP", "20")
            .env("FAKE_SCRCPY_LOG", "/dev/null")
            .spawn()
            .expect("the stand-in scrcpy");
        let pid = child.id();
        let seen = || adb::mirror_procs().iter().any(|(p, _)| *p == pid);
        for _ in 0..100 {
            if seen() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(seen(), "the stand-in is a mirror to /proc");
        let w = Windows::default();
        assert!(!w.stop(SCREEN_CLASS, None));
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(
            matches!(child.try_wait(), Ok(None)),
            "an unknown phone's mirror was stopped"
        );
        // known by its serial: stopped
        assert!(w.stop(SCREEN_CLASS, Some(&serial)));
        for _ in 0..100 {
            if !matches!(child.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let ended = !matches!(child.try_wait(), Ok(None));
        let _ = child.kill();
        let _ = child.wait();
        assert!(ended);
    }

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flags_are_read_both_ways() {
        assert_eq!(
            flag_value(&a(&["--open-app", "com.x"]), "--open-app").as_deref(),
            Some("com.x")
        );
        assert_eq!(
            flag_value(&a(&["--open-app=com.x", "--here"]), "--open-app").as_deref(),
            Some("com.x")
        );
        assert_eq!(
            flag_value(&a(&["--device", "ab12"]), "--device").as_deref(),
            Some("ab12")
        );
        assert_eq!(flag_value(&a(&["--apps"]), "--device"), None);
    }

    #[test]
    fn only_the_four_verbs_are_headless() {
        // on a private bus with no daemon every verb answers no-device, exit 0
        for args in [&["--page", "apps"][..], &["--version"], &[]] {
            assert!(headless(&a(args)).is_none());
        }
    }
}
