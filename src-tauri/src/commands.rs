//! The Tauri commands: thin wrappers over `mobile-core`, which holds the back
//! end with no UI toolkit in it (the libewe app builds on the same crate).
//! Every name and parameter is the one the page invokes (`src/lib/api.js`):
//! Tauri turns `replyId` into `reply_id`, so a renamed parameter breaks the
//! page.

use std::path::PathBuf;
use std::sync::Arc;

use mobile_core::api::Backend;
use mobile_core::{adb, clip, contacts, kdc, screen, tools, watch};
use serde_json::Value as Json;
use tauri::State;

type B<'a> = State<'a, Backend>;

#[tauri::command]
pub async fn de_prefs() -> Result<Json, String> {
    tools::de_prefs().await
}
#[tauri::command]
pub async fn theme_tokens() -> Result<Json, String> {
    tools::theme_tokens().await
}

// ── the daemon and its devices ──────────────────────────────────────────────

#[tauri::command]
pub async fn status(b: B<'_>) -> Result<Json, String> {
    kdc::status(&b.link).await
}
#[tauri::command]
pub async fn daemon_start(b: B<'_>) -> Result<bool, String> {
    kdc::daemon_start(&b.link).await
}
#[tauri::command]
pub async fn devices(b: B<'_>) -> Result<Vec<Json>, String> {
    kdc::devices(&b.link).await
}
#[tauri::command]
pub async fn rescan(b: B<'_>) -> Result<(), String> {
    kdc::rescan(&b.link).await
}
#[tauri::command]
pub async fn set_name(b: B<'_>, name: String) -> Result<(), String> {
    kdc::set_name(&b.link, name).await
}
#[tauri::command]
pub async fn pair(b: B<'_>, device: String, action: String) -> Result<(), String> {
    kdc::pair(&b.link, device, action).await
}
#[tauri::command]
pub async fn plugins(b: B<'_>, device: String) -> Result<Vec<Json>, String> {
    kdc::plugins(&b.link, device).await
}
#[tauri::command]
pub async fn set_plugin(
    b: B<'_>,
    device: String,
    plugin: String,
    enabled: bool,
) -> Result<(), String> {
    kdc::set_plugin(&b.link, device, plugin, enabled).await
}

// ── notifications ───────────────────────────────────────────────────────────

#[tauri::command]
pub async fn notifications(b: B<'_>, device: String) -> Result<Vec<Json>, String> {
    kdc::notifications(&b.link, device).await
}
#[tauri::command]
pub async fn notification_dismiss(b: B<'_>, device: String, id: String) -> Result<(), String> {
    kdc::notification_dismiss(&b.link, device, id).await
}
#[tauri::command]
pub async fn notification_reply(
    b: B<'_>,
    device: String,
    reply_id: String,
    text: String,
) -> Result<(), String> {
    kdc::notification_reply(&b.link, device, reply_id, text).await
}

// ── messages ────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn conversations(b: B<'_>, device: String) -> Result<Vec<Json>, String> {
    kdc::conversations(&b.link, device).await
}
#[tauri::command]
pub async fn conversation_load(
    b: B<'_>,
    device: String,
    thread: i64,
    start: i32,
    end: i32,
) -> Result<(), String> {
    kdc::conversation_load(&b.link, device, thread, start, end).await
}
#[tauri::command]
pub async fn send_message(
    b: B<'_>,
    device: String,
    thread: Option<i64>,
    addresses: Vec<String>,
    text: String,
) -> Result<(), String> {
    kdc::send_message(&b.link, device, thread, addresses, text).await
}
#[tauri::command]
pub async fn attachment_fetch(
    b: B<'_>,
    device: String,
    part: i64,
    uid: String,
) -> Result<(), String> {
    kdc::attachment_fetch(&b.link, device, part, uid).await
}

// ── contacts ────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn contacts(device: String) -> Result<Vec<contacts::Contact>, String> {
    kdc::contacts(device).await
}
#[tauri::command]
pub async fn contact_photo(device: String, uid: String) -> Result<String, String> {
    kdc::contact_photo(device, uid).await
}
#[tauri::command]
pub async fn contacts_sync(b: B<'_>, device: String) -> Result<(), String> {
    kdc::contacts_sync(&b.link, device).await
}

// ── what is playing on the phone ────────────────────────────────────────────

#[tauri::command]
pub async fn media(b: B<'_>, device: String) -> Result<Json, String> {
    kdc::media(&b.link, device).await
}
#[tauri::command]
pub async fn media_action(b: B<'_>, device: String, action: String) -> Result<(), String> {
    kdc::media_action(&b.link, device, action).await
}
#[tauri::command]
pub async fn media_set(b: B<'_>, device: String, what: String, value: Json) -> Result<(), String> {
    kdc::media_set(&b.link, device, what, value).await
}
#[tauri::command]
pub async fn watch_here(b: B<'_>, device: String) -> Result<Json, String> {
    watch::watch_here(&b.link, &b.windows, &b.server, device).await
}

// ── sharing, finding, the clipboard ─────────────────────────────────────────

#[tauri::command]
pub async fn share_files(b: B<'_>, device: String, paths: Vec<String>) -> Result<usize, String> {
    kdc::share_files(&b.link, &b.offered, device, paths).await
}

/// ewe's file picker through the dialog plugin (portal), then send.
#[tauri::command]
pub async fn share_pick(app: tauri::AppHandle, b: B<'_>, device: String) -> Result<usize, String> {
    let pick: kdc::Picker = Arc::new(move || {
        let app = app.clone();
        Box::pin(async move {
            use tauri_plugin_dialog::DialogExt;
            tokio::task::spawn_blocking(move || {
                app.dialog()
                    .file()
                    .set_title(kdc::PICK_TITLE)
                    .blocking_pick_files()
            })
            .await
            .ok()
            .flatten()
            .map(|files| {
                files
                    .into_iter()
                    .filter_map(|f| f.into_path().ok())
                    .collect::<Vec<PathBuf>>()
            })
        })
    });
    kdc::share_pick(&b.link, &pick, device).await
}
#[tauri::command]
pub async fn share_text(b: B<'_>, device: String, text: String) -> Result<String, String> {
    kdc::share_text(&b.link, device, text).await
}
#[tauri::command]
pub async fn dial(b: B<'_>, device: String, number: String) -> Result<(), String> {
    kdc::dial(&b.link, device, number).await
}
#[tauri::command]
pub async fn act(b: B<'_>, device: String, action: String) -> Result<(), String> {
    kdc::act(&b.link, device, action).await
}

// ── the phone's storage ─────────────────────────────────────────────────────

#[tauri::command]
pub async fn storage_state(b: B<'_>, device: String) -> Result<Json, String> {
    kdc::storage_state(&b.link, device).await
}
#[tauri::command]
pub async fn storage_open(b: B<'_>, device: String) -> Result<String, String> {
    kdc::storage_open(&b.link, device).await
}
#[tauri::command]
pub async fn storage_close(b: B<'_>, device: String) -> Result<(), String> {
    kdc::storage_close(&b.link, device).await
}

// ── typing and pointing on the phone ────────────────────────────────────────

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn key_send(
    b: B<'_>,
    device: String,
    key: String,
    shift: bool,
    ctrl: bool,
    alt: bool,
    meta: bool,
) -> Result<(), String> {
    kdc::key_send(&b.link, device, key, shift, ctrl, alt, meta).await
}
#[tauri::command]
pub async fn text_send(b: B<'_>, device: String, text: String) -> Result<(), String> {
    kdc::text_send(&b.link, device, text).await
}
#[tauri::command]
pub async fn keyboard_state(b: B<'_>, device: String) -> Result<bool, String> {
    kdc::keyboard_state(&b.link, device).await
}
#[tauri::command]
pub async fn pointer_move(b: B<'_>, device: String, dx: i32, dy: i32) -> Result<(), String> {
    kdc::pointer_move(&b.link, device, dx, dy).await
}
#[tauri::command]
pub async fn pointer_do(
    b: B<'_>,
    device: String,
    action: String,
    dx: Option<f64>,
    dy: Option<f64>,
) -> Result<(), String> {
    kdc::pointer_do(&b.link, device, action, dx, dy).await
}

// ── opening things on this computer ─────────────────────────────────────────

#[tauri::command]
pub async fn open_file(b: B<'_>, path: String, reveal: bool) -> Result<(), String> {
    kdc::open_file(&b.allowed, path, reveal).await
}
#[tauri::command]
pub async fn open_link(url: String) -> Result<(), String> {
    kdc::open_link(url).await
}

// ── the Screen and Apps pages ───────────────────────────────────────────────

#[tauri::command]
pub async fn apps(b: B<'_>, device: String) -> Result<Json, String> {
    screen::apps(&b.link, device).await
}
#[tauri::command]
pub async fn apps_refresh(b: B<'_>, device: String) -> Result<(), String> {
    screen::apps_refresh(&b.link, device).await
}
#[tauri::command]
pub async fn apps_scrcpy(b: B<'_>, device: String, refresh: bool) -> Result<Json, String> {
    screen::apps_scrcpy(&b.link, device, refresh).await
}
#[tauri::command]
pub async fn app_open(
    b: B<'_>,
    device: String,
    package: String,
    r#where: String,
    opts: Option<adb::ScreenOpts>,
) -> Result<Json, String> {
    screen::app_open(
        &b.link, &b.windows, &b.server, device, package, r#where, opts,
    )
    .await
}
#[tauri::command]
pub async fn launcher_setting() -> bool {
    screen::launcher_setting().await
}
#[tauri::command]
pub async fn set_launcher_setting(b: B<'_>, on: bool) -> Result<(), String> {
    screen::set_launcher_setting(&b.link, on).await
}
#[tauri::command]
pub async fn adb_status(b: B<'_>, device: String) -> Result<Json, String> {
    screen::adb_status(&b.link, &b.server, device).await
}
#[tauri::command]
pub async fn adb_services() -> Result<Vec<adb::Service>, String> {
    screen::adb_services().await
}
#[tauri::command]
pub async fn adb_pair(b: B<'_>, host: String, port: u16, code: String) -> Result<String, String> {
    screen::adb_pair(&b.server, host, port, code).await
}
#[tauri::command]
pub async fn adb_connect(b: B<'_>, host: String, port: u16) -> Result<(), String> {
    screen::adb_connect(&b.server, host, port).await
}
#[tauri::command]
pub async fn tools_offer() -> bool {
    screen::tools_offer().await
}
#[tauri::command]
pub async fn screen_start(
    b: B<'_>,
    device: String,
    opts: adb::ScreenOpts,
) -> Result<String, String> {
    screen::screen_start(&b.link, &b.windows, &b.server, device, opts).await
}
#[tauri::command]
pub async fn window_stop(b: B<'_>, class: String, serial: Option<String>) -> Result<bool, String> {
    screen::window_stop(&b.windows, class, serial).await
}
#[tauri::command]
pub async fn windows_state(b: B<'_>) -> Result<Json, String> {
    screen::windows_state(&b.windows).await
}

// ── the clipboard both ways ─────────────────────────────────────────────────

#[tauri::command]
pub async fn clipboard_state(b: B<'_>, device: String) -> Result<Json, String> {
    clip::clipboard_state(&b.link, &b.server, device).await
}
#[tauri::command]
pub async fn clipboard_allow(b: B<'_>, device: String) -> Result<Json, String> {
    clip::clipboard_allow(&b.link, &b.server, device).await
}
#[tauri::command]
pub async fn clipboard_autoshare(b: B<'_>, device: String, on: bool) -> Result<(), String> {
    clip::clipboard_autoshare(&b.link, device, on).await
}
