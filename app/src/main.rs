//! ewe Mobile on libewe (`docs/MOBILE-LIBEWE.md`). The headless verbs
//! (`--send`, `--send-text`, `--watch-here`, `--watch-on-phone`,
//! `--version`, `--status`, `--apps`, `--open-app`, `--screen`,
//! `--adb-status`) print one JSON line and exit 0 with no window, exactly as
//! the Tauri build did (`mobile_core::launch`, shared by both builds);
//! anything else opens the window — `--page <id>` on a page, also handed to
//! a running one — and `--shot=<scene>` draws a scene on the demo's answers.

fn main() -> ewe::iced::Result {
    ewe_mobile::trace::mark("main");
    let args: Vec<String> = std::env::args().skip(1).collect();
    // before the window, the single instance or the theme: a verb run from
    // ewe Files' menu must not wait for (or hand its arguments to) a window
    if let Some(line) = mobile_core::launch::headless(&args, ewe_mobile::app::version_json()) {
        println!("{line}");
        return Ok(());
    }
    // The software renderer unless the environment chose one: ewe Files
    // measured wgpu at ~250 ms of start-up and ~150 MB of PSS for a window of
    // text and small pictures that tiny-skia draws the same
    // (ewe-apps docs/FILES-LIBEWE.md, "Renderer"). ICED_BACKEND=wgpu turns it on.
    if std::env::var_os("ICED_BACKEND").is_none() {
        // SAFETY: before any thread of ours exists (the headless verbs above
        // returned; mobile-core's runtime starts only when one runs).
        unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") };
    }
    ewe::app::run::<ewe_mobile::Mobile>()
}
