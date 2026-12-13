//! `src/lib/api.js` in Rust: every command the page invoked, as one typed
//! async method each, over one [`Api::invoke`] — the same names and the same
//! argument objects (`{ device, replyId, text }`) the Tauri bridge carried.
//!
//! [`Api`] is either the real back end ([`Backend`]: the session bus, the
//! files the daemon reported, the files the person handed the window, the
//! scrcpy windows, the adb server — what the Tauri build kept as managed
//! state) or a [`Fake`]: the demo for `--shot` scenes, a test's recorder.
//! Because a call is a command name and a JSON object either way, a test can
//! hold what a flow asked of the back end against what the old page's
//! JavaScript asked of Tauri's `invoke` — call for call.
//!
//! Nothing here blocks: the window runs every method inside a `Task`. The
//! daemon's own events come through [`Api::listen`].

use std::path::PathBuf;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::events::Emit;
use crate::kdc::{Allowed, Link, Offered, Picker};
use crate::{adb, clip, events, kdc, screen, watch};

/// What the Tauri build managed (`.manage(…)`), in one place: every command
/// that took a `State<'_, T>` takes these.
pub struct Backend {
    /// The session bus, opened on first use.
    pub link: Arc<Link>,
    /// Files the daemon itself reported: `open_file` opens only these.
    pub allowed: Arc<Allowed>,
    /// Files the person handed the window (a drop, the picker): `share_files`
    /// sends only these.
    pub offered: Offered,
    /// The scrcpy windows this process started.
    pub windows: screen::Windows,
    /// Whether this process started the adb server.
    pub server: adb::Server,
    /// "Send files…"'s picker (the window's portal call).
    pub picker: Option<Picker>,
}

impl Default for Backend {
    fn default() -> Self {
        Backend::new(None)
    }
}

impl Backend {
    pub fn new(picker: Option<Picker>) -> Backend {
        Backend {
            link: Arc::default(),
            allowed: Arc::default(),
            offered: Offered::default(),
            windows: screen::Windows::default(),
            server: adb::Server::default(),
            picker,
        }
    }

    /// The window is gone (A2): an adb server this process started goes with
    /// it — unless a scrcpy window of ours still needs it. The scrcpy windows
    /// themselves outlive the app, as they always did.
    pub fn shutdown(&self) -> bool {
        if self.server.started_here() && !self.windows.any_running() {
            return crate::tools::spawn_reaped("adb", &["kill-server"]);
        }
        false
    }
}

/// Answers in place of the back end: the demo, a test's recorder.
pub trait Fake: Send + Sync {
    /// What `cmd` with `args` answers (the JSON the command would return).
    fn invoke(&self, cmd: &str, args: &Value) -> Result<Value, String>;

    /// Whether `cmd` never answers (a page's "Reading…" state, held for a
    /// screenshot).
    fn hangs(&self, _cmd: &str, _args: &Value) -> bool {
        false
    }

    /// How long `cmd` takes before it answers (a slow phone, in a test: the
    /// answer comes, late).
    fn delay(&self, _cmd: &str, _args: &Value) -> Option<std::time::Duration> {
        None
    }

    /// The daemon's events from now on go to `emit` (the demo's scripted
    /// moments: a pairing that completes, a call that rings).
    fn listen(&self, _emit: Emit) {}

    /// Files the person handed the window (a drop): what `share_files` may
    /// send.
    fn offer(&self, _paths: &[PathBuf]) {}

    /// The window closed.
    fn shutdown(&self) {}
}

#[derive(Clone)]
enum Inner {
    Real(Arc<Backend>),
    Fake(Arc<dyn Fake>),
}

/// The back end, real or fake. Cheap to clone into a task.
#[derive(Clone)]
pub struct Api(Inner);

impl std::fmt::Debug for Api {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.is_real() {
            "Api::Real"
        } else {
            "Api::Fake"
        })
    }
}

impl Api {
    /// This machine: the commands run here, on the caller's runtime.
    pub fn real(backend: Arc<Backend>) -> Api {
        Api(Inner::Real(backend))
    }

    /// Answers from `fake` (never the system).
    pub fn fake(fake: Arc<dyn Fake>) -> Api {
        Api(Inner::Fake(fake))
    }

    pub fn is_real(&self) -> bool {
        matches!(self.0, Inner::Real(_))
    }

    /// Tauri's `invoke(cmd, args)`.
    pub async fn invoke(&self, cmd: &str, args: Value) -> Result<Value, String> {
        match &self.0 {
            Inner::Real(b) => real(b, cmd, args).await,
            Inner::Fake(f) => {
                if f.hangs(cmd, &args) {
                    std::future::pending::<()>().await;
                }
                if let Some(d) = f.delay(cmd, &args) {
                    tokio::time::sleep(d).await;
                }
                f.invoke(cmd, &args)
            }
        }
    }

    /// The daemon's events (`listen("kdc", …)`), for the window's whole life.
    pub fn listen(&self, emit: Emit) {
        match &self.0 {
            Inner::Real(b) => events::start(b.link.clone(), b.allowed.clone(), emit),
            Inner::Fake(f) => f.listen(emit),
        }
    }

    /// Files dropped on the window: the ones `share_files` may send (the
    /// Tauri build's `DragDrop` handler).
    pub fn offer(&self, paths: &[PathBuf]) {
        match &self.0 {
            Inner::Real(b) => b.offered.offer(paths),
            Inner::Fake(f) => f.offer(paths),
        }
    }

    /// The window closed: what the Tauri build did on `Destroyed`.
    pub fn shutdown(&self) {
        match &self.0 {
            Inner::Real(b) => {
                b.shutdown();
            }
            Inner::Fake(f) => f.shutdown(),
        }
    }

    async fn call<T: DeserializeOwned>(&self, cmd: &str, args: Value) -> Result<T, String> {
        let v = self.invoke(cmd, args).await?;
        serde_json::from_value(v).map_err(|e| format!("{cmd}: unexpected answer: {e}"))
    }

    async fn done(&self, cmd: &str, args: Value) -> Result<(), String> {
        self.invoke(cmd, args).await.map(|_| ())
    }

    // ── the daemon and its devices ──────────────────────────────────────

    /// `{ installed, running, name, id }`
    pub async fn status(&self) -> Result<Value, String> {
        self.call("status", json!({})).await
    }
    pub async fn daemon_start(&self) -> Result<bool, String> {
        self.call("daemon_start", json!({})).await
    }
    pub async fn devices(&self) -> Result<Vec<Value>, String> {
        self.call("devices", json!({})).await
    }
    pub async fn rescan(&self) -> Result<(), String> {
        self.done("rescan", json!({})).await
    }
    pub async fn set_name(&self, name: &str) -> Result<(), String> {
        self.done("set_name", json!({ "name": name })).await
    }
    /// action: request | accept | cancel | unpair
    pub async fn pair(&self, device: &str, action: &str) -> Result<(), String> {
        self.done("pair", json!({ "device": device, "action": action }))
            .await
    }
    pub async fn plugins(&self, device: &str) -> Result<Vec<Value>, String> {
        self.call("plugins", json!({ "device": device })).await
    }
    pub async fn set_plugin(
        &self,
        device: &str,
        plugin: &str,
        enabled: bool,
    ) -> Result<(), String> {
        self.done(
            "set_plugin",
            json!({ "device": device, "plugin": plugin, "enabled": enabled }),
        )
        .await
    }

    // ── notifications ───────────────────────────────────────────────────

    pub async fn notifications(&self, device: &str) -> Result<Vec<Value>, String> {
        self.call("notifications", json!({ "device": device }))
            .await
    }
    pub async fn notification_dismiss(&self, device: &str, id: &str) -> Result<(), String> {
        self.done(
            "notification_dismiss",
            json!({ "device": device, "id": id }),
        )
        .await
    }
    pub async fn notification_reply(
        &self,
        device: &str,
        reply_id: &str,
        text: &str,
    ) -> Result<(), String> {
        self.done(
            "notification_reply",
            json!({ "device": device, "replyId": reply_id, "text": text }),
        )
        .await
    }

    // ── messages ────────────────────────────────────────────────────────

    pub async fn conversations(&self, device: &str) -> Result<Vec<Value>, String> {
        self.call("conversations", json!({ "device": device }))
            .await
    }
    pub async fn conversation_load(
        &self,
        device: &str,
        thread: i64,
        start: i32,
        end: i32,
    ) -> Result<(), String> {
        self.done(
            "conversation_load",
            json!({ "device": device, "thread": thread, "start": start, "end": end }),
        )
        .await
    }
    pub async fn send_message(
        &self,
        device: &str,
        thread: Option<i64>,
        addresses: &[String],
        text: &str,
    ) -> Result<(), String> {
        self.done(
            "send_message",
            json!({ "device": device, "thread": thread, "addresses": addresses, "text": text }),
        )
        .await
    }
    pub async fn attachment_fetch(&self, device: &str, part: i64, uid: &str) -> Result<(), String> {
        self.done(
            "attachment_fetch",
            json!({ "device": device, "part": part, "uid": uid }),
        )
        .await
    }

    // ── contacts ────────────────────────────────────────────────────────

    /// `[{ uid, name, phones: [{ number, kind }], emails, org, note, hasPhoto }]`
    pub async fn contacts(&self, device: &str) -> Result<Vec<Value>, String> {
        self.call("contacts", json!({ "device": device })).await
    }
    pub async fn contact_photo(&self, device: &str, uid: &str) -> Result<String, String> {
        self.call("contact_photo", json!({ "device": device, "uid": uid }))
            .await
    }
    pub async fn contacts_sync(&self, device: &str) -> Result<(), String> {
        self.done("contacts_sync", json!({ "device": device }))
            .await
    }

    // ── what is playing on the phone ────────────────────────────────────

    pub async fn media(&self, device: &str) -> Result<Value, String> {
        self.call("media", json!({ "device": device })).await
    }
    /// action: Play | Pause | PlayPause | Next | Previous | Stop
    pub async fn media_action(&self, device: &str, action: &str) -> Result<(), String> {
        self.done(
            "media_action",
            json!({ "device": device, "action": action }),
        )
        .await
    }
    /// what: volume | position | player
    pub async fn media_set(&self, device: &str, what: &str, value: Value) -> Result<(), String> {
        self.done(
            "media_set",
            json!({ "device": device, "what": what, "value": value }),
        )
        .await
    }
    /// The `--watch-here` JSON: `{ ok, via: web | screen | search, … }`
    pub async fn watch_here(&self, device: &str) -> Result<Value, String> {
        self.call("watch_here", json!({ "device": device })).await
    }

    // ── sharing ─────────────────────────────────────────────────────────

    /// Files dropped on the window (only those offered are sent): how many
    /// went. The paths go to the back end as they are (a name that is not
    /// UTF-8 is not mangled on the way: JSON is only the fake's transport).
    pub async fn share_files(&self, device: &str, paths: &[PathBuf]) -> Result<usize, String> {
        match &self.0 {
            Inner::Real(b) => {
                kdc::share_paths(&b.link, &b.offered, device.to_string(), paths.to_vec()).await
            }
            Inner::Fake(_) => {
                let paths: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
                self.call("share_files", json!({ "device": device, "paths": paths }))
                    .await
            }
        }
    }
    /// ewe's file picker, then send: how many went (0 = cancelled).
    pub async fn share_pick(&self, device: &str) -> Result<usize, String> {
        self.call("share_pick", json!({ "device": device })).await
    }
    /// `link` or `text`
    pub async fn share_text(&self, device: &str, text: &str) -> Result<String, String> {
        self.call("share_text", json!({ "device": device, "text": text }))
            .await
    }
    pub async fn dial(&self, device: &str, number: &str) -> Result<(), String> {
        self.done("dial", json!({ "device": device, "number": number }))
            .await
    }
    /// action: ring | ping | clipboard
    pub async fn act(&self, device: &str, action: &str) -> Result<(), String> {
        self.done("act", json!({ "device": device, "action": action }))
            .await
    }

    // ── the phone's storage ─────────────────────────────────────────────

    /// `{ mounted, sshfs }`
    pub async fn storage_state(&self, device: &str) -> Result<Value, String> {
        self.call("storage_state", json!({ "device": device }))
            .await
    }
    pub async fn storage_open(&self, device: &str) -> Result<String, String> {
        self.call("storage_open", json!({ "device": device })).await
    }
    pub async fn storage_close(&self, device: &str) -> Result<(), String> {
        self.done("storage_close", json!({ "device": device }))
            .await
    }

    // ── typing and pointing on the phone ────────────────────────────────

    pub async fn key_send(&self, device: &str, key: &str, mods: kdc::Mods) -> Result<(), String> {
        self.done(
            "key_send",
            json!({ "device": device, "key": key, "shift": mods.shift, "ctrl": mods.ctrl,
                    "alt": mods.alt, "meta": mods.meta }),
        )
        .await
    }
    pub async fn text_send(&self, device: &str, text: &str) -> Result<(), String> {
        self.done("text_send", json!({ "device": device, "text": text }))
            .await
    }
    pub async fn keyboard_state(&self, device: &str) -> Result<bool, String> {
        self.call("keyboard_state", json!({ "device": device }))
            .await
    }
    pub async fn pointer_move(&self, device: &str, dx: i32, dy: i32) -> Result<(), String> {
        self.done(
            "pointer_move",
            json!({ "device": device, "dx": dx, "dy": dy }),
        )
        .await
    }
    /// action: singleclick | middleclick | rightclick | backclick |
    /// forwardclick | singlehold | singlerelease | scroll (dx, dy)
    pub async fn pointer_do(
        &self,
        device: &str,
        action: &str,
        dx: Option<f64>,
        dy: Option<f64>,
    ) -> Result<(), String> {
        self.done(
            "pointer_do",
            json!({ "device": device, "action": action, "dx": dx, "dy": dy }),
        )
        .await
    }

    // ── this computer ───────────────────────────────────────────────────

    pub async fn open_file(&self, path: &str, reveal: bool) -> Result<(), String> {
        self.done("open_file", json!({ "path": path, "reveal": reveal }))
            .await
    }
    pub async fn open_link(&self, url: &str) -> Result<(), String> {
        self.done("open_link", json!({ "url": url })).await
    }

    // ── the phone's apps and the debugging link ─────────────────────────

    /// `{ source: phone | cache | none, updated, apps: [{ package, name, sys, icon }] }`
    pub async fn apps(&self, device: &str) -> Result<Value, String> {
        self.call("apps", json!({ "device": device })).await
    }
    pub async fn apps_refresh(&self, device: &str) -> Result<(), String> {
        self.done("apps_refresh", json!({ "device": device })).await
    }
    pub async fn apps_scrcpy(&self, device: &str, refresh: bool) -> Result<Value, String> {
        self.call(
            "apps_scrcpy",
            json!({ "device": device, "refresh": refresh }),
        )
        .await
    }
    /// where: here | phone | auto; opts: the Screen page's options as
    /// api.js' `screenOptsArg` names them, or null. `{ where, mirror }`
    pub async fn app_open(
        &self,
        device: &str,
        package: &str,
        place: &str,
        opts: Option<Value>,
    ) -> Result<Value, String> {
        self.call(
            "app_open",
            json!({ "device": device, "package": package, "where": place, "opts": opts }),
        )
        .await
    }
    pub async fn launcher_setting(&self) -> Result<bool, String> {
        self.call("launcher_setting", json!({})).await
    }
    pub async fn set_launcher_setting(&self, on: bool) -> Result<(), String> {
        self.done("set_launcher_setting", json!({ "on": on })).await
    }
    /// The Screen page's look (starts adb's server when none runs).
    pub async fn adb_status(&self, device: &str) -> Result<Value, String> {
        self.call("adb_status", json!({ "device": device })).await
    }
    /// A look that never starts adb's server (Media, Apps).
    pub async fn adb_look(&self, device: &str) -> Result<Value, String> {
        self.call("adb_look", json!({ "device": device })).await
    }
    pub async fn adb_services(&self) -> Result<Vec<Value>, String> {
        self.call("adb_services", json!({})).await
    }
    pub async fn adb_pair(&self, host: &str, port: u16, code: &str) -> Result<String, String> {
        self.call(
            "adb_pair",
            json!({ "host": host, "port": port, "code": code }),
        )
        .await
    }
    pub async fn adb_connect(&self, host: &str, port: u16) -> Result<(), String> {
        self.done("adb_connect", json!({ "host": host, "port": port }))
            .await
    }
    pub async fn tools_offer(&self) -> Result<bool, String> {
        self.call("tools_offer", json!({})).await
    }
    /// opts as api.js' `screenOptsArg`: `opened` | `focused` | `running`
    pub async fn screen_start(&self, device: &str, opts: Value) -> Result<String, String> {
        self.call("screen_start", json!({ "device": device, "opts": opts }))
            .await
    }
    pub async fn window_stop(&self, class: &str, serial: Option<&str>) -> Result<bool, String> {
        self.call(
            "window_stop",
            json!({ "class": class, "serial": serial.filter(|s| !s.is_empty()) }),
        )
        .await
    }
    /// `{ windows: [..], died: [..] }`
    pub async fn windows_state(&self) -> Result<Value, String> {
        self.call("windows_state", json!({})).await
    }

    // ── the clipboard both ways ─────────────────────────────────────────

    pub async fn clipboard_state(&self, device: &str) -> Result<Value, String> {
        self.call("clipboard_state", json!({ "device": device }))
            .await
    }
    pub async fn clipboard_allow(&self, device: &str) -> Result<Value, String> {
        self.call("clipboard_allow", json!({ "device": device }))
            .await
    }
    pub async fn clipboard_autoshare(&self, device: &str, on: bool) -> Result<(), String> {
        self.done("clipboard_autoshare", json!({ "device": device, "on": on }))
            .await
    }
}

/// An argument of the call, as the Tauri bridge would have parsed it.
fn arg<T: DeserializeOwned>(a: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(a.get(key).cloned().unwrap_or(Value::Null))
        .map_err(|e| format!("invalid args `{key}`: {e}"))
}

fn to(v: impl serde::Serialize) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// The real back end: the Tauri handler list, one arm per command.
async fn real(b: &Backend, cmd: &str, a: Value) -> Result<Value, String> {
    let l = &*b.link;
    let dev = || arg::<String>(&a, "device");
    Ok(match cmd {
        "status" => to(kdc::status(l).await?),
        "daemon_start" => to(kdc::daemon_start(l).await?),
        "devices" => to(kdc::devices(l).await?),
        "rescan" => to(kdc::rescan(l).await?),
        "set_name" => to(kdc::set_name(l, arg(&a, "name")?).await?),
        "pair" => to(kdc::pair(l, dev()?, arg(&a, "action")?).await?),
        "plugins" => to(kdc::plugins(l, dev()?).await?),
        "set_plugin" => {
            to(kdc::set_plugin(l, dev()?, arg(&a, "plugin")?, arg(&a, "enabled")?).await?)
        }
        "notifications" => to(kdc::notifications(l, dev()?).await?),
        "notification_dismiss" => to(kdc::notification_dismiss(l, dev()?, arg(&a, "id")?).await?),
        "notification_reply" => {
            to(kdc::notification_reply(l, dev()?, arg(&a, "replyId")?, arg(&a, "text")?).await?)
        }
        "conversations" => to(kdc::conversations(l, dev()?).await?),
        "conversation_load" => to(kdc::conversation_load(
            l,
            dev()?,
            arg(&a, "thread")?,
            arg(&a, "start")?,
            arg(&a, "end")?,
        )
        .await?),
        "send_message" => to(kdc::send_message(
            l,
            dev()?,
            arg(&a, "thread")?,
            arg(&a, "addresses")?,
            arg(&a, "text")?,
        )
        .await?),
        "attachment_fetch" => {
            to(kdc::attachment_fetch(l, dev()?, arg(&a, "part")?, arg(&a, "uid")?).await?)
        }
        "contacts" => to(kdc::contacts(dev()?).await?),
        "contact_photo" => to(kdc::contact_photo(dev()?, arg(&a, "uid")?).await?),
        "contacts_sync" => to(kdc::contacts_sync(l, dev()?).await?),
        "media" => to(kdc::media(l, dev()?).await?),
        "media_action" => to(kdc::media_action(l, dev()?, arg(&a, "action")?).await?),
        "media_set" => to(kdc::media_set(l, dev()?, arg(&a, "what")?, arg(&a, "value")?).await?),
        "watch_here" => to(watch::watch_here(l, &b.windows, &b.server, dev()?).await?),
        "share_files" => to(kdc::share_files(l, &b.offered, dev()?, arg(&a, "paths")?).await?),
        "share_pick" => match &b.picker {
            Some(p) => to(kdc::share_pick(l, p, dev()?).await?),
            None => return Err("No file picker here.".into()),
        },
        "share_text" => to(kdc::share_text(l, dev()?, arg(&a, "text")?).await?),
        "dial" => to(kdc::dial(l, dev()?, arg(&a, "number")?).await?),
        "act" => to(kdc::act(l, dev()?, arg(&a, "action")?).await?),
        "storage_state" => to(kdc::storage_state(l, dev()?).await?),
        "storage_open" => to(kdc::storage_open(l, dev()?).await?),
        "storage_close" => to(kdc::storage_close(l, dev()?).await?),
        "key_send" => to(kdc::key_send(
            l,
            dev()?,
            arg(&a, "key")?,
            arg(&a, "shift")?,
            arg(&a, "ctrl")?,
            arg(&a, "alt")?,
            arg(&a, "meta")?,
        )
        .await?),
        "text_send" => to(kdc::text_send(l, dev()?, arg(&a, "text")?).await?),
        "keyboard_state" => to(kdc::keyboard_state(l, dev()?).await?),
        "pointer_move" => to(kdc::pointer_move(l, dev()?, arg(&a, "dx")?, arg(&a, "dy")?).await?),
        "pointer_do" => to(kdc::pointer_do(
            l,
            dev()?,
            arg(&a, "action")?,
            arg(&a, "dx")?,
            arg(&a, "dy")?,
        )
        .await?),
        "open_file" => to(kdc::open_file(&b.allowed, arg(&a, "path")?, arg(&a, "reveal")?).await?),
        "open_link" => to(kdc::open_link(arg(&a, "url")?).await?),
        "apps" => to(screen::apps(l, dev()?).await?),
        "apps_refresh" => to(screen::apps_refresh(l, dev()?).await?),
        "apps_scrcpy" => to(screen::apps_scrcpy(l, dev()?, arg(&a, "refresh")?).await?),
        "app_open" => to(screen::app_open(
            l,
            &b.windows,
            &b.server,
            dev()?,
            arg(&a, "package")?,
            arg(&a, "where")?,
            arg(&a, "opts")?,
        )
        .await?),
        "launcher_setting" => to(screen::launcher_setting().await),
        "set_launcher_setting" => to(screen::set_launcher_setting(l, arg(&a, "on")?).await?),
        "adb_status" => to(screen::adb_status(l, &b.server, dev()?).await?),
        "adb_look" => to(screen::adb_look(l, dev()?).await?),
        "adb_services" => to(screen::adb_services().await?),
        "adb_pair" => to(screen::adb_pair(
            &b.server,
            arg(&a, "host")?,
            arg(&a, "port")?,
            arg(&a, "code")?,
        )
        .await?),
        "adb_connect" => {
            to(screen::adb_connect(&b.server, arg(&a, "host")?, arg(&a, "port")?).await?)
        }
        "tools_offer" => to(screen::tools_offer().await),
        "screen_start" => {
            to(screen::screen_start(l, &b.windows, &b.server, dev()?, arg(&a, "opts")?).await?)
        }
        "window_stop" => {
            to(screen::window_stop(&b.windows, arg(&a, "class")?, arg(&a, "serial")?).await?)
        }
        "windows_state" => to(screen::windows_state(&b.windows).await?),
        "clipboard_state" => to(clip::clipboard_state(l, &b.server, dev()?).await?),
        "clipboard_allow" => to(clip::clipboard_allow(l, &b.server, dev()?).await?),
        "clipboard_autoshare" => to(clip::clipboard_autoshare(l, dev()?, arg(&a, "on")?).await?),
        _ => return Err(format!("command {cmd} not found")),
    })
}

/// A function that answers one command.
pub type Answer = Arc<dyn Fn(&Value) -> Result<Value, String> + Send + Sync>;

/// A [`Fake`] that writes every call down and answers what it was told to
/// (null for a command it knows nothing of).
#[derive(Default)]
pub struct Recorder {
    calls: std::sync::Mutex<Vec<(String, Value)>>,
    answers: std::sync::Mutex<Vec<(String, Answer)>>,
}

impl Recorder {
    pub fn new() -> Arc<Recorder> {
        Arc::new(Recorder::default())
    }

    /// `cmd` answers `value` from now on.
    pub fn answer(&self, cmd: &str, value: Value) {
        self.answer_with(cmd, move |_| Ok(value.clone()));
    }

    /// `cmd` fails with `error` from now on.
    pub fn fail(&self, cmd: &str, error: &str) {
        let e = error.to_string();
        self.answer_with(cmd, move |_| Err(e.clone()));
    }

    /// `cmd` answers what `f` makes of its arguments.
    pub fn answer_with(
        &self,
        cmd: &str,
        f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static,
    ) {
        if let Ok(mut a) = self.answers.lock() {
            a.retain(|(c, _)| c != cmd);
            a.push((cmd.to_string(), Arc::new(f)));
        }
    }

    /// Every call so far, in order.
    pub fn calls(&self) -> Vec<(String, Value)> {
        self.calls.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// The command names called, in order.
    pub fn names(&self) -> Vec<String> {
        self.calls().into_iter().map(|(c, _)| c).collect()
    }
}

impl Fake for Recorder {
    fn invoke(&self, cmd: &str, args: &Value) -> Result<Value, String> {
        if let Ok(mut c) = self.calls.lock() {
            c.push((cmd.to_string(), args.clone()));
        }
        let answer = self
            .answers
            .lock()
            .ok()
            .and_then(|a| a.iter().find(|(c, _)| c == cmd).map(|(_, f)| f.clone()));
        match answer {
            Some(f) => f(args),
            None => Ok(Value::Null),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn a_call_is_api_js_call() {
        let r = Recorder::new();
        r.answer("status", json!({ "installed": true, "running": true }));
        r.answer("share_text", json!("link"));
        r.fail("pair", "no");
        let api = Api::fake(r.clone());
        rt().block_on(async {
            assert_eq!(api.status().await.unwrap()["running"], true);
            assert_eq!(api.pair("abc", "request").await, Err("no".into()));
            api.notification_reply("abc", "r9", "on my way")
                .await
                .unwrap();
            assert_eq!(
                api.share_text("abc", "https://x.org").await.unwrap(),
                "link"
            );
            api.window_stop("ewe-mobile-screen", Some("")).await.ok();
            api.key_send("abc", "a", kdc::Mods::default())
                .await
                .unwrap();
        });
        assert_eq!(
            r.names(),
            [
                "status",
                "pair",
                "notification_reply",
                "share_text",
                "window_stop",
                "key_send"
            ]
        );
        let calls = r.calls();
        assert_eq!(calls[1].1, json!({ "device": "abc", "action": "request" }));
        // the page's names: replyId, not reply_id
        assert_eq!(
            calls[2].1,
            json!({ "device": "abc", "replyId": "r9", "text": "on my way" })
        );
        // an empty serial is none, as api.js sent it
        assert_eq!(
            calls[4].1,
            json!({ "class": "ewe-mobile-screen", "serial": null })
        );
        assert_eq!(
            calls[5].1,
            json!({ "device": "abc", "key": "a", "shift": false, "ctrl": false, "alt": false, "meta": false })
        );
    }

    #[test]
    fn the_real_table_refuses_what_it_does_not_know() {
        // nothing here reaches a bus: an unknown command and a bad argument
        // are refused before any call
        let b = Backend::default();
        let rt = rt();
        let e = rt
            .block_on(real(&b, "no_such_command", json!({})))
            .unwrap_err();
        assert_eq!(e, "command no_such_command not found");
        let e = rt
            .block_on(real(&b, "open_link", json!({ "url": 5 })))
            .unwrap_err();
        assert!(e.starts_with("invalid args `url`"), "{e}");
        // a link that is not a web link never reaches xdg-open
        let e = rt
            .block_on(real(
                &b,
                "open_link",
                json!({ "url": "file:///etc/passwd" }),
            ))
            .unwrap_err();
        assert_eq!(e, "Only web links can be opened.");
        // no picker in this back end: Send files… says so
        let e = rt
            .block_on(real(&b, "share_pick", json!({ "device": "abc" })))
            .unwrap_err();
        assert_eq!(e, "No file picker here.");
    }

    #[test]
    fn a_fresh_backend_started_nothing_to_stop() {
        assert!(!Backend::default().shutdown());
    }
}
