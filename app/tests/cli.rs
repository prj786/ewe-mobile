//! The command line as the Tauri build had it: every headless verb prints
//! one JSON line and exits 0 with no window, before the single instance or
//! the theme are touched. Run against the built binary with nothing to talk
//! to — an empty environment, a throwaway runtime dir (so no session bus is
//! found, not even the real one at `$XDG_RUNTIME_DIR/bus`), no display, and
//! the repo's stand-in tools first on PATH (`tests/fakebin`: never the real
//! adb, scrcpy or curl).

use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

fn run(args: &[&str]) -> (Value, usize, i32) {
    let tmp = std::env::temp_dir().join(format!(
        "ewe-mobile-cli-{}-{}",
        std::process::id(),
        args.join("_").replace(['/', ' '], "")
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    let fakebin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fakebin");
    let path = format!("{}:/usr/bin:/bin", fakebin.display());
    let out = Command::new(env!("CARGO_BIN_EXE_ewe-mobile-next"))
        .args(args)
        .env_clear()
        .env("PATH", path)
        .env("HOME", &tmp)
        .env("XDG_RUNTIME_DIR", &tmp)
        .env("EWE_MOBILE_NO_DAEMON", "1")
        .env("LANG", "C.UTF-8")
        .output()
        .expect("the binary runs");
    let _ = std::fs::remove_dir_all(&tmp);
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let lines = stdout.lines().count();
    let v = serde_json::from_str(stdout.trim()).unwrap_or(Value::Null);
    (v, lines, out.status.code().unwrap_or(-1))
}

#[test]
fn version_is_one_json_line() {
    let (v, lines, code) = run(&["--version"]);
    assert_eq!((lines, code), (1, 0));
    assert_eq!(v["ok"], true);
    assert_eq!(v["name"], "ewe-mobile");
    assert_eq!(v["product"], "ewe Mobile");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
    assert!(v["toolkit"].as_str().unwrap_or("").starts_with("libewe "));
    let (w, _, _) = run(&["-V"]);
    assert_eq!(w, v);
}

#[test]
fn the_verbs_answer_no_device_without_a_bus() {
    for args in [
        &["--send-text", "hi"][..],
        &["--send-text", "--version"],
        &["--send-text", "hi", "--device", "abc"],
        &["--send", "/etc/hostname"],
        &[
            "--send",
            "/etc/hostname",
            "https://example.org",
            "--device",
            "abc",
        ],
        &["--send=https://example.org/x"],
        &["--watch-here"],
        &["--watch-here", "--device", "abc"],
        &["--watch-on-phone"],
        &["--watch-on-phone", "--device", "abc"],
        &["--apps"],
        &["--apps", "--device", "abc"],
        &["--open-app", "com.whatsapp"],
        &["--open-app", "com.whatsapp", "--device", "abc", "--here"],
        &["--open-app=com.whatsapp", "--phone"],
        &["--screen"],
        &["--screen", "--device", "abc"],
        // a page with a verb: the verb, as in 0.2.x — still no window
        &["--page", "phone", "--screen"],
    ] {
        let (v, lines, code) = run(args);
        assert_eq!((lines, code), (1, 0), "{args:?}");
        assert_eq!(v["ok"], false, "{args:?}: {v}");
        assert_eq!(v["error"], "no-device", "{args:?}: {v}");
        assert!(
            v["message"].as_str().is_some_and(|m| !m.is_empty()),
            "{args:?}"
        );
    }
    // --status says what the bus said (0.2.x's shape)
    let (v, lines, code) = run(&["--status"]);
    assert_eq!((lines, code), (1, 0));
    assert_eq!(v["ok"], false);
    assert!(
        v["error"]
            .as_str()
            .unwrap_or("")
            .starts_with("no session bus"),
        "{v}"
    );
    // nothing to send is said before any bus is looked for
    let (v, _, code) = run(&["--send"]);
    assert_eq!(code, 0);
    assert_eq!(v["error"], "nothing-to-send");
}
