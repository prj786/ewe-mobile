//! The phone's own **Watch here** (FEATURE-RICH C8, PC → phone): one entry in
//! `kdeconnectd`'s runcommand list, so ewe Mobile for Android can ask this PC
//! to send what it plays over.
//!
//! The runcommand plugin keeps its list in
//! `$XDG_CONFIG_HOME/kdeconnect/<deviceId>/kdeconnect_runcommand/config`, a
//! QSettings INI file whose `[General] commands=` holds a JSON object as a
//! QByteArray (`@ByteArray(…)`). It re-reads the file and sends the list to
//! the phone when the signal `org.kde.kdeconnect.config.configChanged` comes
//! from `/kdeconnect/<deviceId>/kdeconnect_runcommand` (kdeconnect 26.08.3,
//! `KdeConnectPluginConfig`: the path is `"/kdeconnect/" + deviceId + "/" +
//! pluginName`, the plugin's id `kdeconnect_runcommand` — the same name its
//! config folder carries).
//!
//! Written whenever ewe Mobile sees a paired phone that runs ewe Mobile for
//! Android (C1's `"ewe"` marker, `apps::sync`), like the C4 launcher entries.
//! A **merge**: every entry that is not ours stays as it was; ours is set;
//! nothing is written (and no signal sent) when ours is already there.
//!
//! The daemon runs a command with `/bin/sh -c <command>`, so the command
//! string is built here from a device id checked to be `[A-Za-z0-9_]` and
//! nothing else ever goes into it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Map, Value as Json};

use crate::bus::Bus;
use crate::tools;

/// The key the phone looks for (FEATURE-RICH C8). Public: never rename.
pub const KEY: &str = "ewe-watch-on-phone";
/// What the stock runcommand list would show (the ewe face hides `ewe-` keys).
pub const NAME: &str = "Watch here (ewe)";
const PLUGIN: &str = "kdeconnect_runcommand";
const CONFIG_IFACE: &str = "org.kde.kdeconnect.config";

/// A device id as kdeconnectd writes them; the only thing that goes into
/// the command line the daemon hands to `/bin/sh`.
pub fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The command the phone triggers.
pub fn command_for(id: &str) -> Option<String> {
    id_ok(id).then(|| format!("ewe-mobile --watch-on-phone --device {id}"))
}

/// `$XDG_CONFIG_HOME`, else `~/.config` — where kdeconnectd's
/// `QStandardPaths::GenericConfigLocation` points.
pub fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| tools::home().join(".config"))
}

pub fn config_path(config_home: &Path, id: &str) -> Option<PathBuf> {
    id_ok(id).then(|| {
        config_home
            .join("kdeconnect")
            .join(id)
            .join(PLUGIN)
            .join("config")
    })
}

/// Where the daemon listens for `configChanged`.
pub fn signal_path(id: &str) -> Option<String> {
    id_ok(id).then(|| format!("/kdeconnect/{id}/{PLUGIN}"))
}

// ── QSettings' INI encoding ─────────────────────────────────────────────────

/// A QByteArray value exactly as Qt 6 writes it (`QSettingsPrivate::
/// variantToString` → `iniEscapedString`): `@ByteArray(` + the bytes read
/// as Latin-1 + `)`; `"` and `\` escaped; control bytes and every byte
/// ≥ 0x7F as `\x<hex>`, and a hex digit right after such an escape escaped
/// too (Qt's reader takes hex digits greedily); the whole value in quotes
/// when it holds `;`, `,` or `=`, or starts or ends with a space. Checked
/// byte for byte against PySide6 6.12 (`tests/send.sh`).
pub fn qt_bytearray_value(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() + 12);
    units.extend_from_slice(b"@ByteArray(");
    units.extend_from_slice(bytes);
    units.push(b')');
    let mut out = String::with_capacity(units.len() + units.len() / 4 + 2);
    let mut needs_quotes = false;
    let mut escape_next_if_digit = false;
    for &ch in &units {
        if matches!(ch, b';' | b',' | b'=') {
            needs_quotes = true;
        }
        if escape_next_if_digit && ch.is_ascii_hexdigit() {
            out.push_str(&format!("\\x{ch:x}"));
            continue;
        }
        escape_next_if_digit = false;
        match ch {
            0 => {
                out.push_str("\\0");
                escape_next_if_digit = true;
            }
            0x07 => out.push_str("\\a"),
            0x08 => out.push_str("\\b"),
            0x0c => out.push_str("\\f"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x0b => out.push_str("\\v"),
            b'"' | b'\\' => {
                out.push('\\');
                out.push(ch as char);
            }
            c if c <= 0x1f || c >= 0x7f => {
                out.push_str(&format!("\\x{c:x}"));
                escape_next_if_digit = true;
            }
            c => out.push(c as char),
        }
    }
    if needs_quotes || out.starts_with(' ') || out.ends_with(' ') {
        out.insert(0, '"');
        out.push('"');
    }
    out
}

/// One INI value as Qt 6 reads it (`iniUnescapedStringList`): quotes,
/// backslash escapes (named, `\x` hex taken greedily, octal), UTF-8 text
/// between them, trailing spaces of an unquoted value dropped. None for a
/// string list (an unquoted comma) — not a value this file ever holds.
fn qt_unescape(raw: &[u8]) -> Option<Vec<char>> {
    let mut out: Vec<char> = Vec::new();
    let mut in_quotes = false;
    let mut quoted = false;
    let mut chop_limit = 0usize;
    let mut i = 0usize;
    let skip_spaces = |i: &mut usize| {
        while *i < raw.len() && (raw[*i] == b' ' || raw[*i] == b'\t') {
            *i += 1;
        }
    };
    let unit = |v: u32| char::from_u32(v & 0xFFFF).unwrap_or('\u{FFFD}');
    skip_spaces(&mut i);
    while i < raw.len() {
        match raw[i] {
            b'\\' => {
                i += 1;
                let Some(&ch) = raw.get(i) else { break };
                i += 1;
                let named = match ch {
                    b'a' => Some('\x07'),
                    b'b' => Some('\x08'),
                    b'f' => Some('\x0c'),
                    b'n' => Some('\n'),
                    b'r' => Some('\r'),
                    b't' => Some('\t'),
                    b'v' => Some('\x0b'),
                    b'"' | b'?' | b'\'' | b'\\' => Some(ch as char),
                    _ => None,
                };
                if let Some(c) = named {
                    out.push(c);
                } else if ch == b'x' {
                    let mut v: u32 = 0;
                    let mut any = false;
                    while let Some(d) = raw.get(i).and_then(|b| (*b as char).to_digit(16)) {
                        v = (v << 4).wrapping_add(d) & 0xFFFF;
                        any = true;
                        i += 1;
                    }
                    if any {
                        out.push(unit(v));
                    }
                } else if (b'0'..=b'7').contains(&ch) {
                    let mut v: u32 = (ch - b'0') as u32;
                    while let Some(d) = raw.get(i).filter(|b| (b'0'..=b'7').contains(*b)) {
                        v = ((v << 3) + (d - b'0') as u32) & 0xFFFF;
                        i += 1;
                    }
                    out.push(unit(v));
                }
                chop_limit = out.len();
            }
            b'"' => {
                i += 1;
                quoted = true;
                in_quotes = !in_quotes;
                if !in_quotes {
                    skip_spaces(&mut i);
                }
            }
            b',' if !in_quotes => return None,
            _ => {
                let start = i;
                while i < raw.len() && !matches!(raw[i], b'\\' | b'"' | b',') {
                    i += 1;
                }
                if i < raw.len() && raw[i] == b',' && in_quotes {
                    i += 1;
                }
                out.extend(String::from_utf8_lossy(&raw[start..i]).chars());
            }
        }
    }
    if !quoted {
        while out.len() > chop_limit && out.last().is_some_and(|c| *c == ' ' || *c == '\t') {
            out.pop();
        }
    }
    Some(out)
}

/// The bytes Qt's `QVariant::toByteArray()` gives for a stored value: a
/// `@ByteArray(…)` as Latin-1, a plain string as UTF-8. None for any other
/// `@Type(…)`.
fn value_bytes(chars: &[char]) -> Option<Vec<u8>> {
    let s: String = chars.iter().collect();
    if let Some(inner) = s
        .strip_prefix("@ByteArray(")
        .and_then(|r| r.strip_suffix(')'))
    {
        return Some(
            inner
                .chars()
                .map(|c| u8::try_from(c as u32).unwrap_or(b'?'))
                .collect(),
        );
    }
    if let Some(rest) = s.strip_prefix("@@") {
        return Some(format!("@{rest}").into_bytes());
    }
    if s.starts_with('@') && s.ends_with(')') {
        return None;
    }
    Some(s.into_bytes())
}

/// What a merge comes to.
#[derive(Debug, PartialEq)]
pub enum Merge {
    /// our entry is there as it should be: touch nothing
    Same,
    /// the whole new file
    Write(String),
    /// a `commands` value this code cannot read back faithfully: leave the
    /// file alone rather than lose someone's commands
    Unreadable,
}

fn is_root_header(line: &str) -> bool {
    line.eq_ignore_ascii_case("[general]")
}

/// Set our entry in the file's text (None: no file yet), keeping every
/// other entry, key, section and comment as it was.
pub fn merge(existing: Option<&str>, id: &str) -> Merge {
    let Some(command) = command_for(id) else {
        return Merge::Unreadable;
    };
    let ours = json!({ "name": NAME, "command": command });
    let text = existing.unwrap_or("");
    let lines: Vec<&str> = text.lines().collect();

    // the root section: lines before any header, and [General]
    let mut in_root = true;
    let mut general_at: Option<usize> = None;
    let mut commands_at: Option<usize> = None;
    for (n, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_root = is_root_header(t);
            if in_root && general_at.is_none() {
                general_at = Some(n);
            }
            continue;
        }
        if !in_root || t.starts_with(';') || t.starts_with('#') {
            continue;
        }
        if let Some((k, _)) = t.split_once('=') {
            if k.trim() == "commands" {
                commands_at = Some(n); // a later one wins, as in Qt
            }
        }
    }

    let mut list: Map<String, Json> = Map::new();
    if let Some(n) = commands_at {
        let line = lines[n].trim_start();
        let raw = &line[line.find('=').map(|p| p + 1).unwrap_or(line.len())..];
        let Some(bytes) = qt_unescape(raw.as_bytes()).and_then(|c| value_bytes(&c)) else {
            return Merge::Unreadable;
        };
        if !bytes.iter().all(u8::is_ascii_whitespace) {
            match serde_json::from_slice::<Json>(&bytes) {
                Ok(Json::Object(m)) => list = m,
                _ => return Merge::Unreadable,
            }
        }
    }
    if list.get(KEY) == Some(&ours) {
        return Merge::Same;
    }
    list.insert(KEY.into(), ours);
    // keys sorted, compact — what the KCM writes (QJsonDocument::Compact)
    let Ok(body) = serde_json::to_vec(&Json::Object(list)) else {
        return Merge::Unreadable;
    };
    let entry = format!("commands={}", qt_bytearray_value(&body));

    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match (commands_at, general_at) {
        (Some(n), _) => out[n] = entry,
        (None, Some(g)) => out.insert(g + 1, entry),
        (None, None) if out.iter().all(|l| l.trim().is_empty()) => {
            out = vec!["[General]".into(), entry];
        }
        (None, None) => {
            // other sections only: [General] goes first, as Qt writes it
            let mut head = vec!["[General]".to_string(), entry, String::new()];
            head.append(&mut out);
            out = head;
        }
    }
    let mut s = out.join("\n");
    s.push('\n');
    Merge::Write(s)
}

/// Where the bytes really go: a symlinked config is written through to its
/// target (the link stays a link); a link that points nowhere is refused.
fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    match std::fs::canonicalize(path) {
        Ok(real) => Ok(real),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if std::fs::symlink_metadata(path).is_ok() {
                return Err(std::io::Error::other(
                    "a link that points nowhere; left as it is",
                ));
            }
            let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
                return Err(std::io::Error::other("no folder"));
            };
            std::fs::create_dir_all(dir)?;
            Ok(std::fs::canonicalize(dir)?.join(name))
        }
        Err(e) => Err(e),
    }
}

/// Whole file or nothing (QSettings itself saves through QSaveFile, the same
/// way): a temp file with a name nobody else has (created exclusively, beside
/// the real file), the old file's mode, flushed, then renamed over it.
fn atomic_write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQ: AtomicU32 = AtomicU32::new(0);

    let target = real_path(path)?;
    let dir = target
        .parent()
        .ok_or_else(|| std::io::Error::other("no folder"))?;
    let mode = std::fs::metadata(&target)
        .ok()
        .map(|m| m.permissions().mode() & 0o7777);
    let mut made = None;
    for _ in 0..16 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let tmp = dir.join(format!(
            ".config.ewe-{}-{nanos:08x}-{}.tmp",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(f) => {
                made = Some((tmp, f));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    let (tmp, mut f) = made.ok_or_else(|| std::io::Error::other("no free temp name"))?;
    let written = (|| {
        f.write_all(data)?;
        if let Some(m) = mode {
            f.set_permissions(std::fs::Permissions::from_mode(m))?;
        }
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, &target)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// What `ensure` did.
#[derive(Debug, PartialEq)]
pub enum Done {
    Same,
    Written,
}

/// Write the entry into `config_home` (merge) — no signal.
pub fn ensure_file(config_home: &Path, id: &str) -> Result<Done, String> {
    let path = config_path(config_home, id).ok_or("bad device id")?;
    let existing = match std::fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    match merge(existing.as_deref(), id) {
        Merge::Same => Ok(Done::Same),
        Merge::Unreadable => Err(format!(
            "{}: its commands are not readable here; left as they are",
            path.display()
        )),
        Merge::Write(text) => atomic_write(&path, text.as_bytes())
            .map(|_| Done::Written)
            .map_err(|e| format!("{}: {e}", path.display())),
    }
}

/// Tell the daemon to re-read the file (and send the list to the phone).
pub async fn announce(bus: &Bus, id: &str) -> Result<(), String> {
    let path = signal_path(id).ok_or("bad device id")?;
    let emit = bus.conn().emit_signal(
        None::<&str>,
        path.as_str(),
        CONFIG_IFACE,
        "configChanged",
        &(),
    );
    match tokio::time::timeout(Duration::from_secs(5), emit).await {
        Ok(r) => r.map_err(|e| e.to_string()),
        Err(_) => Err("the bus didn’t take the signal".into()),
    }
}

/// The entry for a phone that runs ewe Mobile for Android: written when it
/// is missing or not ours any more, then announced. Quiet and idempotent —
/// every run that sees the phone calls it.
pub async fn ensure(bus: &Bus, id: &str) {
    match ensure_file(&config_home(), id) {
        Ok(Done::Same) => {}
        Ok(Done::Written) => {
            if let Err(e) = announce(bus, id).await {
                eprintln!("ewe-mobile: runcommand: {e}");
            }
        }
        Err(e) => eprintln!("ewe-mobile: runcommand: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What PySide6 6.12's QSettings wrote for
    /// `{"ewe-watch-on-phone":{…ab12_CD…},"t":{"command":"é9","name":"tab\there\nnl"},
    ///   "x1":{"command":"echo \"hi\" \\\\ back; a=b","name":"Ünïcode ☃ 1a"}}` — the
    /// greedy-hex guard (`é9` → `\xc3\xa9\x39`, `ïc` → `\xc3\xaf\x63`), JSON's
    /// own backslashes doubled, quotes for the commas.
    const QT_WROTE: &str = r#"[General]
commands="@ByteArray({\"ewe-watch-on-phone\":{\"command\":\"ewe-mobile --watch-on-phone --device ab12_CD\",\"name\":\"Watch here (ewe)\"},\"t\":{\"command\":\"\xc3\xa9\x39\",\"name\":\"tab\\there\\nnl\"},\"x1\":{\"command\":\"echo \\\"hi\\\" \\\\\\\\ back; a=b\",\"name\":\"\xc3\x9cn\xc3\xaf\x63ode \xe2\x98\x83 1a\"}})"
"#;

    fn qt_json() -> Json {
        json!({
            "ewe-watch-on-phone": { "command": "ewe-mobile --watch-on-phone --device ab12_CD", "name": "Watch here (ewe)" },
            "t": { "command": "é9", "name": "tab\there\nnl" },
            "x1": { "command": "echo \"hi\" \\\\ back; a=b", "name": "Ünïcode ☃ 1a" },
        })
    }

    fn read_back(text: &str) -> Json {
        let line = text
            .lines()
            .find(|l| l.starts_with("commands="))
            .expect("a commands line");
        let chars = qt_unescape(&line.as_bytes()["commands=".len()..]).expect("one value");
        serde_json::from_slice(&value_bytes(&chars).expect("bytes")).expect("JSON")
    }

    #[test]
    fn the_value_is_written_byte_for_byte_as_qt_writes_it() {
        let body = serde_json::to_vec(&qt_json()).unwrap();
        let ours = format!("[General]\ncommands={}\n", qt_bytearray_value(&body));
        assert_eq!(ours, QT_WROTE);
    }

    #[test]
    fn what_qt_wrote_is_read_back() {
        assert_eq!(read_back(QT_WROTE), qt_json());
    }

    #[test]
    fn escapes_and_quoting() {
        assert_eq!(qt_bytearray_value(b"{}"), "@ByteArray({})");
        assert_eq!(qt_bytearray_value(b"a,b"), "\"@ByteArray(a,b)\"");
        assert_eq!(qt_bytearray_value(b"x=1"), "\"@ByteArray(x=1)\"");
        assert_eq!(qt_bytearray_value(b"\x01\x02z"), "@ByteArray(\\x1\\x2z)");
        assert_eq!(
            qt_bytearray_value(b"\xffab)"),
            "@ByteArray(\\xff\\x61\\x62))"
        );
        assert_eq!(qt_bytearray_value(b"\x00\x31"), "@ByteArray(\\0\\x31)");
        // every byte survives the round trip
        let all: Vec<u8> = (0u8..=255).collect();
        let v = qt_bytearray_value(&all);
        assert_eq!(
            value_bytes(&qt_unescape(v.as_bytes()).unwrap()).unwrap(),
            all
        );
    }

    #[test]
    fn a_new_file_holds_only_our_entry() {
        let Merge::Write(text) = merge(None, "5a6b7c8d") else {
            panic!("a new file is written")
        };
        assert_eq!(
            text,
            "[General]\ncommands=\"@ByteArray({\\\"ewe-watch-on-phone\\\":{\\\"command\\\":\\\"ewe-mobile --watch-on-phone --device 5a6b7c8d\\\",\\\"name\\\":\\\"Watch here (ewe)\\\"}})\"\n"
        );
        assert_eq!(
            read_back(&text),
            json!({ "ewe-watch-on-phone": { "name": "Watch here (ewe)", "command": "ewe-mobile --watch-on-phone --device 5a6b7c8d" } })
        );
        // the same again: nothing to do
        assert_eq!(merge(Some(&text), "5a6b7c8d"), Merge::Same);
        assert_eq!(merge(Some(""), "5a6b7c8d"), Merge::Write(text));
    }

    #[test]
    fn someone_elses_commands_stay() {
        // the PySide6 file, for another device id: x1 and t stay, ours changes
        let Merge::Write(text) = merge(Some(QT_WROTE), "zz9") else {
            panic!("ours changed")
        };
        let mut want = qt_json();
        want["ewe-watch-on-phone"]["command"] = json!("ewe-mobile --watch-on-phone --device zz9");
        assert_eq!(read_back(&text), want);
        assert_eq!(text.lines().count(), 2);

        // other keys and sections are kept, the line is replaced in place
        let other =
            "; a note\n[General]\nfoo=bar\ncommands=@ByteArray({})\n\n[Other]\ncommands=keep\n";
        let Merge::Write(text) = merge(Some(other), "ab1") else {
            panic!()
        };
        assert!(text.starts_with("; a note\n[General]\nfoo=bar\ncommands=\"@ByteArray({"));
        assert!(text.ends_with("\n\n[Other]\ncommands=keep\n"));

        // no [General] yet: it goes first
        let Merge::Write(text) = merge(Some("[Other]\nx=1\n"), "ab1") else {
            panic!()
        };
        assert!(text.starts_with("[General]\ncommands="));
        assert!(text.ends_with("\n\n[Other]\nx=1\n"));

        // a plain-string value (hand-written) is read as UTF-8
        let plain = "[General]\ncommands=\"{\\\"k\\\":{\\\"name\\\":\\\"Lock\\\",\\\"command\\\":\\\"loginctl lock-session\\\"}}\"\n";
        let Merge::Write(text) = merge(Some(plain), "ab1") else {
            panic!()
        };
        assert_eq!(read_back(&text)["k"]["command"], "loginctl lock-session");
    }

    #[test]
    fn what_cannot_be_read_is_left_alone() {
        // an unquoted list, broken JSON, JSON that is not an object, a bad id
        assert_eq!(
            merge(Some("[General]\ncommands=a,b\n"), "ab1"),
            Merge::Unreadable
        );
        assert_eq!(
            merge(Some("[General]\ncommands=@ByteArray({)\n"), "ab1"),
            Merge::Unreadable
        );
        assert_eq!(
            merge(Some("[General]\ncommands=@ByteArray([])\n"), "ab1"),
            Merge::Unreadable
        );
        assert_eq!(merge(None, "ab; rm -rf ~"), Merge::Unreadable);
        assert_eq!(merge(None, ""), Merge::Unreadable);
    }

    #[test]
    fn only_a_plain_id_reaches_the_command() {
        assert_eq!(
            command_for("0f1e2d3c4b5a69788796a5b4c3d2e1f0").as_deref(),
            Some("ewe-mobile --watch-on-phone --device 0f1e2d3c4b5a69788796a5b4c3d2e1f0")
        );
        for bad in ["", "a b", "a;b", "$(x)", "a/b", "ä", "a\nb"] {
            assert_eq!(command_for(bad), None, "{bad:?}");
            assert_eq!(signal_path(bad), None);
        }
        assert_eq!(
            signal_path("ab1").as_deref(),
            Some("/kdeconnect/ab1/kdeconnect_runcommand")
        );
    }

    #[test]
    fn a_link_stays_a_link_and_the_mode_stays() {
        use std::os::unix::fs::PermissionsExt;
        let home = std::env::temp_dir().join(format!("ewe-mobile-rc-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let p = config_path(&home, "ab1").unwrap();
        let dir = p.parent().unwrap();
        std::fs::create_dir_all(dir).unwrap();
        // the config is a link into a dotfiles folder, private to its owner
        let real = home.join("dotfiles-runcommand.ini");
        std::fs::write(&real, "[General]\ncommands=@ByteArray({})\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&real, &p).unwrap();
        assert_eq!(ensure_file(&home, "ab1"), Ok(Done::Written));
        assert!(std::fs::symlink_metadata(&p)
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(std::fs::read_to_string(&real)
            .unwrap()
            .contains("ewe-watch-on-phone"));
        let mode = std::fs::metadata(&real).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(ensure_file(&home, "ab1"), Ok(Done::Same));
        // nothing left behind, beside the link or beside the target
        let names = |d: &Path| {
            let mut v: Vec<String> = std::fs::read_dir(d)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        };
        assert_eq!(names(dir), ["config"]);
        assert!(names(&home).iter().all(|n| !n.contains(".tmp")));
        // a link to nowhere is left alone
        std::fs::remove_file(&real).unwrap();
        assert!(ensure_file(&home, "ab1").is_err());
        assert!(std::fs::symlink_metadata(&p)
            .unwrap()
            .file_type()
            .is_symlink());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_file_is_merged_on_disk() {
        let home = std::env::temp_dir().join(format!("ewe-mobile-rc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(ensure_file(&home, "ab1"), Ok(Done::Written));
        let p = config_path(&home, "ab1").unwrap();
        assert!(p.ends_with("kdeconnect/ab1/kdeconnect_runcommand/config"));
        assert_eq!(ensure_file(&home, "ab1"), Ok(Done::Same));
        std::fs::write(&p, "[General]\ncommands=a,b\n").unwrap();
        assert!(ensure_file(&home, "ab1").is_err());
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            "[General]\ncommands=a,b\n"
        );
        assert!(ensure_file(&home, "../x").is_err());
        std::fs::remove_dir_all(&home).unwrap();
    }
}
