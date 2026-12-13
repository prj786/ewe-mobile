//! ewe Mobile — your phone on your desktop.
//!
//! A window over KDE Connect's daemon: the daemon keeps the link to the
//! phone, this app is everything you see of it. Nothing stays behind when
//! the window closes — the bar's phone glyph and the Quick settings page are
//! the ewe.phone plugin's, in the shell (a Tauri window cannot be a layer
//! surface).
//!
//!   ewe-mobile                 open the window (a second launch focuses it)
//!   ewe-mobile --page <id>     … on a page: phone messages contacts
//!                              notifications media files screen apps remote devices
//!   ewe-mobile --status        one JSON line: the daemon and its devices
//!   ewe-mobile --version       one JSON line
//!   ewe-mobile --apps          the phone's apps (C2 rows), one JSON line
//!   ewe-mobile --open-app <package> [--here|--phone]
//!   ewe-mobile --screen        the phone's screen in a window (scrcpy)
//!   ewe-mobile --adb-status    the debugging link
//!   ewe-mobile --send <path|url>...   to the phone (send.rs, FEATURE-RICH C7)
//!   ewe-mobile --send-text <text>     into the phone's clipboard
//!   ewe-mobile --watch-here           the phone's video, here (watch.rs, C8)
//!   ewe-mobile --watch-on-phone       what plays here, on the phone
//!
//! Every verb prints JSON and exits 0, like every ewe tool; the four of
//! `docs/ECOSYSTEM.md` C3 open no window and never start kdeconnectd.
//!
//! The back end is `mobile-core` (the libewe app builds on it too): the
//! commands below are thin wrappers (`commands.rs`), the command line is
//! `mobile_core::launch`.

mod commands;
mod pointer;

use std::sync::Mutex;

use mobile_core::api::Backend;
use mobile_core::{crash, events, launch, tools};

use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};

const MAIN: &str = "main";

/// The page a launch asked for, until the window takes it.
struct Page(Mutex<Option<String>>);

#[tauri::command]
fn take_page(page: State<'_, Page>) -> Option<String> {
    page.0.lock().ok().and_then(|mut p| p.take())
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    // undecorated: Hyprland tiles it and draws the border. No minimum size:
    // Hyprland gives a tiled window the size of its tile whatever the window
    // asks for, and a window that insists on more is drawn squeezed into the
    // tile (cropped on a scale-1 screen) while the pointer is not, so every
    // hover and click lands beside what is drawn. The page takes any size.
    let built = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::default())
        .title("ewe Mobile")
        .inner_size(1040.0, 700.0)
        .center()
        .decorations(false)
        .build();
    match built {
        Ok(w) => pointer::forget_hover_on_leave(&w),
        Err(e) => eprintln!("ewe-mobile: could not open the window: {e}"),
    }
}

pub fn run() {
    crash::log_panics();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // the headless verbs (FEATURE-RICH C7/C8, --version, --status, C3): one
    // JSON line, no window — mobile_core::launch, shared with the libewe app
    if let Some(line) = launch::headless(&args, tools::version_json(env!("CARGO_PKG_VERSION"))) {
        println!("{line}");
        return;
    }
    let page = launch::page_arg(&args);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // a second launch (the launcher, the bar's phone glyph) brings
            // the window forward, on the page it named
            let rest: Vec<String> = argv.into_iter().skip(1).collect();
            if let Some(p) = launch::page_arg(&rest) {
                if let Ok(mut slot) = app.state::<Page>().0.lock() {
                    *slot = Some(p);
                }
                let _ = app.emit("page", ());
            }
            show_main(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(Backend::default())
        .manage(Page(Mutex::new(page)))
        // files dropped on the window are the ones `share_files` may send
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                window.state::<Backend>().offered.offer(paths);
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let b = app.state::<Backend>();
            events::start(
                b.link.clone(),
                b.allowed.clone(),
                std::sync::Arc::new(move |ev| {
                    let _ = handle.emit(events::EVENT, ev);
                }),
            );
            show_main(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            // A2: an adb server this app started goes when the window does —
            // unless a scrcpy window of ours still needs it
            if let WindowEvent::Destroyed = event {
                window.state::<Backend>().shutdown();
            }
        })
        .invoke_handler(tauri::generate_handler![
            take_page,
            commands::de_prefs,
            commands::theme_tokens,
            commands::status,
            commands::daemon_start,
            commands::devices,
            commands::rescan,
            commands::set_name,
            commands::pair,
            commands::plugins,
            commands::set_plugin,
            commands::notifications,
            commands::notification_dismiss,
            commands::notification_reply,
            commands::conversations,
            commands::conversation_load,
            commands::send_message,
            commands::attachment_fetch,
            commands::contacts,
            commands::contact_photo,
            commands::contacts_sync,
            commands::media,
            commands::media_action,
            commands::media_set,
            commands::watch_here,
            commands::share_files,
            commands::share_pick,
            commands::share_text,
            commands::dial,
            commands::act,
            commands::storage_state,
            commands::storage_open,
            commands::storage_close,
            commands::key_send,
            commands::text_send,
            commands::keyboard_state,
            commands::pointer_move,
            commands::pointer_do,
            commands::open_file,
            commands::open_link,
            commands::apps,
            commands::apps_refresh,
            commands::apps_scrcpy,
            commands::app_open,
            commands::launcher_setting,
            commands::set_launcher_setting,
            commands::adb_status,
            commands::adb_services,
            commands::adb_pair,
            commands::adb_connect,
            commands::tools_offer,
            commands::screen_start,
            commands::window_stop,
            commands::windows_state,
            commands::clipboard_state,
            commands::clipboard_allow,
            commands::clipboard_autoshare,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ewe Mobile");
}
