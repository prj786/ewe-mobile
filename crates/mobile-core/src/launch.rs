//! The command line, shared by both builds (public API, house rule 4):
//! which page a launch asks for, and the headless verbs that print one JSON
//! line and exit 0 without a window.
//!
//! | flag | what | callers |
//! |---|---|---|
//! | `--page <id>`, `--page=<id>` | open the window on that page ([`PAGES`]; an unknown id is ignored), also handed to a running window | the `ewe.phone` plugin (bar glyph, Quick settings, dock), the launcher entries |
//! | `--send <path\|url>… [--device <id>]` | files and links to the phone (`send.rs`, FEATURE-RICH C7) | ewe Files, Viewer, Player, the browser |
//! | `--send-text <text> [--device <id>]` | text into the phone's clipboard | the same |
//! | `--watch-here [--device <id>]` | the phone's video here (`watch.rs`, C8) | the phone's runcommand entry, the plugin |
//! | `--watch-on-phone [--device <id>]` | what plays here, on the phone | the same |
//! | `--version`, `-V` | one JSON line | everyone |
//! | `--status` | the daemon and its devices, one JSON line (never starts the daemon) | the plugin |
//! | `--apps`, `--open-app <pkg> [--here\|--phone]`, `--screen`, `--adb-status` | `screen.rs`, ECOSYSTEM C3 | the dock popup, the launcher entries |
//!
//! The order is the Tauri build's (`run()` in 0.2.x): `--send`/`--send-text`
//! first — `--send-text` may carry any text, `--version` included — then the
//! watch verbs, `--version`, `--status`, the C3 verbs. Anything else opens
//! the window (or hands its arguments to the running one).

use serde_json::Value as Json;

/// The pages `--page` may name. Public: the shell plugin and other apps open
/// them, so an id never changes with its label.
pub const PAGES: [&str; 10] = [
    "phone",
    "messages",
    "contacts",
    "notifications",
    "media",
    "files",
    "screen",
    "apps",
    "remote",
    "devices",
];

/// `--page <id>` / `--page=<id>`: the first one given; an id [`PAGES`] does
/// not know is none.
pub fn page_arg(args: &[String]) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let value = if a == "--page" {
            it.next().map(String::as_str)
        } else {
            a.strip_prefix("--page=")
        };
        if let Some(v) = value {
            return PAGES.contains(&v).then(|| v.to_string());
        }
    }
    None
}

/// A headless verb: what the launch is when it opens no window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    /// `--send-text`
    SendText,
    /// `--send`
    Send,
    /// `--watch-here`
    WatchHere,
    /// `--watch-on-phone`
    WatchOnPhone,
    /// `--version`, `-V`
    Version,
    /// `--status`
    Status,
    /// `--apps`, `--open-app`, `--screen`, `--adb-status`
    Screen,
}

fn has_before_dashes(args: &[String], f: impl Fn(&str) -> bool) -> bool {
    args.iter().take_while(|a| *a != "--").any(|a| f(a))
}

fn is_flag(a: &str, flag: &str) -> bool {
    a == flag || a.strip_prefix(flag).is_some_and(|r| r.starts_with('='))
}

/// Which headless verb these arguments (without the program name) ask for,
/// in the Tauri build's order; `None` opens the window.
pub fn verb(args: &[String]) -> Option<Verb> {
    if has_before_dashes(args, |a| is_flag(a, "--send-text")) {
        return Some(Verb::SendText);
    }
    if has_before_dashes(args, |a| is_flag(a, "--send")) {
        return Some(Verb::Send);
    }
    if has_before_dashes(args, |a| a == "--watch-here") {
        return Some(Verb::WatchHere);
    }
    if has_before_dashes(args, |a| a == "--watch-on-phone") {
        return Some(Verb::WatchOnPhone);
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        return Some(Verb::Version);
    }
    if args.iter().any(|a| a == "--status") {
        return Some(Verb::Status);
    }
    let c3 = |f: &str| {
        args.iter()
            .any(|a| a == f || a.starts_with(&format!("{f}=")))
    };
    if c3("--apps") || c3("--open-app") || c3("--screen") || c3("--adb-status") {
        return Some(Verb::Screen);
    }
    None
}

/// Run the headless verb these arguments ask for: its one JSON line, or
/// `None` when they open the window. `version` is what `--version` prints
/// (the build's own). Exactly the Tauri build's chain, in its order (what
/// [`verb`] names). Blocks: call it from `main`, before any runtime.
pub fn headless(args: &[String], version: Json) -> Option<Json> {
    if let Some(line) = crate::send::headless(args).or_else(|| crate::watch::headless(args)) {
        return Some(line);
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        return Some(version);
    }
    if args.iter().any(|a| a == "--status") {
        return Some(crate::rt::block_on(crate::kdc::status_line()));
    }
    crate::screen::headless(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_page_flag() {
        assert_eq!(
            page_arg(&a(&["--page", "messages"])).as_deref(),
            Some("messages")
        );
        assert_eq!(page_arg(&a(&["--page=files"])).as_deref(), Some("files"));
        assert_eq!(
            page_arg(&a(&["--page", "screen"])).as_deref(),
            Some("screen")
        );
        assert_eq!(page_arg(&a(&["--page=apps"])).as_deref(), Some("apps"));
        assert_eq!(page_arg(&a(&["--page", "nowhere"])), None);
        assert_eq!(page_arg(&a(&["--page"])), None);
        assert_eq!(page_arg(&a(&[])), None);
        // every public id opens its page
        for id in PAGES {
            assert_eq!(page_arg(&a(&["--page", id])).as_deref(), Some(id));
        }
    }

    #[test]
    fn the_verbs_in_the_tauri_builds_order() {
        assert_eq!(verb(&a(&[])), None);
        assert_eq!(verb(&a(&["--page", "apps"])), None);
        assert_eq!(verb(&a(&["--send", "/tmp/a"])), Some(Verb::Send));
        assert_eq!(verb(&a(&["--send=/tmp/a"])), Some(Verb::Send));
        assert_eq!(verb(&a(&["--send-text", "hi"])), Some(Verb::SendText));
        // the text may be any flag at all: it is still text to send
        assert_eq!(
            verb(&a(&["--send-text", "--version"])),
            Some(Verb::SendText)
        );
        assert_eq!(verb(&a(&["--send-text=--status"])), Some(Verb::SendText));
        assert_eq!(verb(&a(&["--watch-here"])), Some(Verb::WatchHere));
        assert_eq!(
            verb(&a(&["--watch-on-phone", "--device", "x"])),
            Some(Verb::WatchOnPhone)
        );
        assert_eq!(verb(&a(&["--version"])), Some(Verb::Version));
        assert_eq!(verb(&a(&["-V"])), Some(Verb::Version));
        assert_eq!(verb(&a(&["--status"])), Some(Verb::Status));
        for v in ["--apps", "--screen", "--adb-status", "--open-app=com.x"] {
            assert_eq!(verb(&a(&[v])), Some(Verb::Screen), "{v}");
        }
        assert_eq!(
            verb(&a(&["--open-app", "com.x", "--here"])),
            Some(Verb::Screen)
        );
        // after `--` a flag is a file name, for --send
        assert_eq!(verb(&a(&["--", "--watch-here"])), None);
        // a page with a verb: the verb wins, as in 0.2.x
        assert_eq!(
            verb(&a(&["--page", "phone", "--status"])),
            Some(Verb::Status)
        );
    }

    #[test]
    fn version_is_what_the_build_passes() {
        let v = crate::tools::version_json("9.9.9");
        let line = headless(&a(&["--version"]), v.clone()).unwrap();
        assert_eq!(line, v);
        assert_eq!(line["name"], "ewe-mobile");
        assert_eq!(line["product"], "ewe Mobile");
        assert!(headless(&a(&["--page", "phone"]), v).is_none());
    }

    #[test]
    fn verb_names_what_headless_runs() {
        // the arguments that reach no bus: the window ones, and --version
        let v = crate::tools::version_json("1");
        for args in [
            &[][..],
            &["--page", "apps"],
            &["--", "--watch-here"],
            &["x"],
        ] {
            assert_eq!(verb(&a(args)), None);
            assert!(headless(&a(args), v.clone()).is_none(), "{args:?}");
        }
        assert_eq!(headless(&a(&["-V"]), v.clone()), Some(v));
    }
}
