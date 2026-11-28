//! Sending to the phone from anywhere (FEATURE-RICH C7): `--send` and
//! `--send-text`, what ewe Files, Viewer, Player and the browser run from
//! their **Send to <phone>** menu items.
//!
//! ```text
//! ewe-mobile --send <path|url>... [--device <id>]
//!   {"ok":true,"device":"<id>","name":"<phone name>","sent":["<as given>"],
//!    "failed":[{"target":"…","error":"not-a-file|bad-url"}]}
//! ewe-mobile --send-text <text> [--device <id>]
//!   {"ok":true,"device":"<id>","name":"<phone name>"}       (the phone's clipboard)
//! a failure: {"ok":false,"error":"no-device|away|nothing-to-send","message":"<words>"}
//! ```
//!
//! A file goes as a `file://` URL through the device's `share.shareUrls`, an
//! `http(s)` link through `share.shareUrl` (the phone opens it), text through
//! `share.shareText`. Like every headless verb: one JSON line, exit 0, never
//! a window, never starts kdeconnectd (a passive bus handle — calls go to the
//! daemon's own address, which the bus never starts anything for).

use std::path::{Path, PathBuf};

use serde_json::{json, Value as Json};

use crate::bus::Bus;
use crate::kdc::{self, dev_path};
use crate::tools;

const SHARE: &str = "org.kde.kdeconnect.device.share";

pub fn err(code: &str, msg: &str) -> Json {
    json!({ "ok": false, "error": code, "message": msg })
}

/// The phone this is about: the one named (it must be paired), else the
/// paired one in reach, else the paired one — the rule of `--apps`.
/// `(id, name, reachable)`, or a C3 error code and words.
pub async fn phone(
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
        None if wanted.is_some() => Err((
            "no-device".into(),
            "That phone isn’t paired with this computer.".into(),
        )),
        None => Err((
            "no-device".into(),
            "No phone is paired with this computer.".into(),
        )),
    }
}

/// The phone, in reach — or the error JSON.
pub async fn phone_in_reach(bus: &Bus, wanted: Option<&str>) -> Result<(String, String), Json> {
    match phone(bus, wanted).await {
        Ok((id, name, true)) => Ok((id, name)),
        Ok((_, name, false)) => Err(err("away", &format!("{name} isn’t in reach."))),
        Err((c, m)) => Err(err(&c, &m)),
    }
}

// ── the command line ────────────────────────────────────────────────────────

fn is_flag(a: &str, flag: &str) -> bool {
    a == flag || a.strip_prefix(flag).is_some_and(|r| r.starts_with('='))
}

pub fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--" {
            return None;
        }
        if a == flag {
            return it.next().cloned();
        }
        if let Some(v) = a.strip_prefix(flag).and_then(|r| r.strip_prefix('=')) {
            return Some(v.to_string());
        }
    }
    None
}

/// What `--send` was given: every argument that is not a flag (or the value
/// of `--device`), plus `--send=<x>`; after `--`, everything.
pub fn targets(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--" {
            out.extend(it.by_ref().cloned());
            break;
        }
        if a == "--device" {
            it.next();
            continue;
        }
        if let Some(v) = a.strip_prefix("--send=") {
            out.push(v.to_string());
            continue;
        }
        if a.starts_with("--") {
            continue;
        }
        out.push(a.clone());
    }
    out
}

/// What one target is.
#[derive(Debug, PartialEq)]
pub enum Target {
    File(PathBuf),
    Link(String),
    /// `not-a-file` or `bad-url`
    Bad(&'static str),
}

/// A web link the phone may open: http(s), a host, one line, no spaces.
pub fn web_link_ok(s: &str) -> bool {
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"));
    let Some(rest) = rest else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && s.len() <= 4096 && !s.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// `scheme:` at the start (RFC 3986), the way a URL begins and a path does not.
fn has_scheme(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once(':') else {
        return false;
    };
    let mut b = scheme.bytes();
    b.next().is_some_and(|c| c.is_ascii_alphabetic())
        && b.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
}

/// A path (relative ones against `cwd`) that is a regular file, a web link,
/// a `file://` URL of a regular file — or what is wrong with it.
pub fn classify(target: &str, cwd: &Path) -> Target {
    let t = target.trim();
    if t.is_empty() {
        return Target::Bad("not-a-file");
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return if web_link_ok(t) {
            Target::Link(t.to_string())
        } else {
            Target::Bad("bad-url")
        };
    }
    let path = if lower.starts_with("file://") {
        match tools::path_of_url(t) {
            Some(p) => p,
            None => return Target::Bad("bad-url"),
        }
    } else {
        let p = PathBuf::from(target);
        let p = if p.is_absolute() { p } else { cwd.join(p) };
        // `mailto:x`, `tel:1`, `ftp://…`: a URL this cannot send — unless
        // a file of that very name is here (`a:b.txt`)
        if has_scheme(t) && !p.exists() {
            return Target::Bad("bad-url");
        }
        p
    };
    // follows a link to its file; a folder, a socket, a missing path: no
    match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => Target::File(path),
        _ => Target::Bad("not-a-file"),
    }
}

/// Is this a `--send`/`--send-text` run? Then its one JSON line.
pub fn headless(args: &[String]) -> Option<Json> {
    let before_dashes = || args.iter().take_while(|a| *a != "--");
    if before_dashes().any(|a| is_flag(a, "--send-text")) {
        return Some(tauri::async_runtime::block_on(send_text_cli(args)));
    }
    if before_dashes().any(|a| is_flag(a, "--send")) {
        return Some(tauri::async_runtime::block_on(send_cli(args)));
    }
    None
}

async fn passive_bus() -> Result<Bus, Json> {
    Bus::connect()
        .await
        .map(Bus::passive)
        .map_err(|e| err("no-device", &e))
}

async fn send_cli(args: &[String]) -> Json {
    let given = targets(args);
    if given.is_empty() {
        return err("nothing-to-send", "Name a file or a web link to send.");
    }
    let device = flag_value(args, "--device");
    let bus = match passive_bus().await {
        Ok(b) => b,
        Err(e) => return e,
    };
    let (id, name) = match phone_in_reach(&bus, device.as_deref()).await {
        Ok(p) => p,
        Err(e) => return e,
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    send(&bus, &id, &name, &given, &cwd).await
}

/// Send what can be sent; say what went and what did not.
pub async fn send(bus: &Bus, id: &str, name: &str, given: &[String], cwd: &Path) -> Json {
    let mut files: Vec<(String, String)> = Vec::new(); // (as given, file URL)
    let mut links: Vec<String> = Vec::new();
    let mut failed: Vec<Json> = Vec::new();
    for t in given {
        match classify(t, cwd) {
            Target::File(p) => files.push((t.clone(), tools::file_url(&p))),
            Target::Link(_) => links.push(t.clone()),
            Target::Bad(why) => failed.push(json!({ "target": t, "error": why })),
        }
    }
    if files.is_empty() && links.is_empty() {
        let mut e = err(
            "nothing-to-send",
            if given.len() == 1 {
                "That isn’t a file or a web link. Folders can’t be sent."
            } else {
                "None of those is a file or a web link. Folders can’t be sent."
            },
        );
        e["failed"] = Json::Array(failed);
        return e;
    }
    let path = match dev_path(id) {
        Ok(p) => format!("{p}/share"),
        Err(m) => return err("no-device", &m),
    };
    let mut sent: Vec<String> = Vec::new();
    let mut refused: Option<String> = None;
    if !files.is_empty() {
        let urls: Vec<&str> = files.iter().map(|(_, u)| u.as_str()).collect();
        match bus.call(&path, SHARE, "shareUrls", &(urls,)).await {
            Ok(_) => sent.extend(files.iter().map(|(t, _)| t.clone())),
            Err(e) => {
                failed.extend(
                    files
                        .iter()
                        .map(|(t, _)| json!({ "target": t, "error": "away" })),
                );
                refused = Some(e);
            }
        }
    }
    for l in &links {
        match bus.call(&path, SHARE, "shareUrl", &(l.trim(),)).await {
            Ok(_) => sent.push(l.clone()),
            Err(e) => {
                failed.push(json!({ "target": l, "error": "away" }));
                refused.get_or_insert(e);
            }
        }
    }
    if sent.is_empty() {
        // the phone link refused everything: nothing went
        let mut e = err(
            "away",
            &format!(
                "{name} didn’t take it: {}",
                refused.unwrap_or_else(|| "no answer".into())
            ),
        );
        e["failed"] = Json::Array(failed);
        return e;
    }
    json!({ "ok": true, "device": id, "name": name, "sent": sent, "failed": failed })
}

async fn send_text_cli(args: &[String]) -> Json {
    let text = flag_value(args, "--send-text").unwrap_or_default();
    if text.trim().is_empty() {
        return err("nothing-to-send", "Write some text to send.");
    }
    let device = flag_value(args, "--device");
    let bus = match passive_bus().await {
        Ok(b) => b,
        Err(e) => return e,
    };
    let (id, name) = match phone_in_reach(&bus, device.as_deref()).await {
        Ok(p) => p,
        Err(e) => return e,
    };
    let path = match dev_path(&id) {
        Ok(p) => format!("{p}/share"),
        Err(m) => return err("no-device", &m),
    };
    match bus.call(&path, SHARE, "shareText", &(text.as_str(),)).await {
        Ok(_) => json!({ "ok": true, "device": id, "name": name }),
        Err(e) => err("away", &format!("{name} didn’t take it: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn what_send_was_given() {
        assert_eq!(
            targets(&a(&[
                "--send",
                "a.jpg",
                "b c.pdf",
                "--device",
                "ab1",
                "https://x.org"
            ])),
            ["a.jpg", "b c.pdf", "https://x.org"]
        );
        assert_eq!(
            targets(&a(&["--device=ab1", "--send=one.txt"])),
            ["one.txt"]
        );
        assert_eq!(
            targets(&a(&["--send", "--", "--weird name", "--device"])),
            ["--weird name", "--device"]
        );
        assert!(targets(&a(&["--send"])).is_empty());
        assert_eq!(
            flag_value(&a(&["--send", "--device", "ab1"]), "--device").as_deref(),
            Some("ab1")
        );
        assert_eq!(
            flag_value(&a(&["--send", "--", "--device", "x"]), "--device"),
            None
        );
        assert_eq!(
            flag_value(&a(&["--send-text", "--device"]), "--send-text").as_deref(),
            Some("--device")
        );
    }

    #[test]
    fn only_these_runs_are_ours() {
        assert!(headless(&a(&["--page", "media"])).is_none());
        assert!(headless(&a(&["--sender"])).is_none());
        assert!(headless(&a(&["--screen", "--", "--send"])).is_none());
        // `--send-text` is not `--send`, and `--send` alone says what is missing
        assert_eq!(
            headless(&a(&["--send"])).unwrap()["error"],
            "nothing-to-send"
        );
        assert_eq!(
            headless(&a(&["--send-text", "  "])).unwrap()["error"],
            "nothing-to-send"
        );
    }

    #[test]
    fn files_links_and_the_rest() {
        let dir = std::env::temp_dir().join(format!("ewe-mobile-send-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        std::fs::write(dir.join("photo 1.jpg"), b"x").unwrap();
        std::fs::write(dir.join("a:b.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(dir.join("photo 1.jpg"), dir.join("link.jpg")).unwrap();

        assert_eq!(
            classify("photo 1.jpg", &dir),
            Target::File(dir.join("photo 1.jpg"))
        );
        let abs = dir.join("photo 1.jpg").display().to_string();
        assert_eq!(
            classify(&abs, Path::new("/")),
            Target::File(dir.join("photo 1.jpg"))
        );
        assert_eq!(
            classify("link.jpg", &dir),
            Target::File(dir.join("link.jpg"))
        );
        assert_eq!(classify("a:b.txt", &dir), Target::File(dir.join("a:b.txt")));
        let url = tools::file_url(&dir.join("photo 1.jpg"));
        assert_eq!(
            classify(&url, Path::new("/")),
            Target::File(dir.join("photo 1.jpg"))
        );

        assert_eq!(classify("folder", &dir), Target::Bad("not-a-file"));
        assert_eq!(classify("nowhere.jpg", &dir), Target::Bad("not-a-file"));
        assert_eq!(classify("", &dir), Target::Bad("not-a-file"));
        assert_eq!(classify("/dev/null", &dir), Target::Bad("not-a-file"));

        assert_eq!(
            classify("https://example.org/a?b=1#c", &dir),
            Target::Link("https://example.org/a?b=1#c".into())
        );
        assert_eq!(classify("http://x", &dir), Target::Link("http://x".into()));
        assert_eq!(classify("https://", &dir), Target::Bad("bad-url"));
        assert_eq!(classify("https://a b", &dir), Target::Bad("bad-url"));
        assert_eq!(
            classify("mailto:you@example.org", &dir),
            Target::Bad("bad-url")
        );
        assert_eq!(
            classify("javascript:alert(1)", &dir),
            Target::Bad("bad-url")
        );
        assert_eq!(
            classify("ftp://example.org/x", &dir),
            Target::Bad("bad-url")
        );
        assert_eq!(classify("file://relative", &dir), Target::Bad("bad-url"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
