//! `src/lib/format.js` in Rust: phone numbers, times, message text, the
//! glyphs a battery or a signal is drawn with. No state, no system reads but
//! [`now_ms`] and the zone — tests hold them to `tests/format.test.js`.
//!
//! Times are written the way a region writes them, from CLDR through ICU4X
//! (the data WebKit's `Intl` used): `{ hour: "2-digit", minute: "2-digit" }`
//! is `T::hm()` with column alignment ("09:05 AM" in en-US, "09:05" in
//! en-GB), `{ weekday: "short" }` is `E::short()`, `{ day, month: "short"
//! [, year] }` is `MD`/`YMD` medium ("Nov 17", "17 Nov", "Nov 17, 2025").
//! Like the browsers, a date or time says U+0020 where CLDR has U+202F.

use icu_calendar::Date;
use icu_datetime::fieldsets::{E, MD, T, YMD};
use icu_datetime::input::{DateTime, Time};
use icu_datetime::options::Alignment;
use icu_datetime::{DateTimeFormatter, DateTimeFormatterPreferences};
use icu_locale_core::Locale;

/// The shots' pinned clock: 2026-12-13 10:30 in Tbilisi (UTC+4), as ms since
/// the epoch — what the dev mock's `Date.now()` said in the reference shots.
pub const DEMO_NOW_MS: i64 = 1_797_143_400_000;
/// The demo's zone: Asia/Tbilisi, UTC+4 all year.
const DEMO_OFFSET_HOURS: i8 = 4;

/// `Date.now()`: the demo's pinned clock in `--shot` and tests, never the
/// machine's there.
pub fn now_ms(demo: bool) -> i64 {
    if demo {
        return DEMO_NOW_MS;
    }
    jiff::Timestamp::now().as_millisecond()
}

/// The zone the page's `Date` read times in.
pub fn zone(demo: bool) -> jiff::tz::TimeZone {
    if demo {
        jiff::tz::TimeZone::fixed(jiff::tz::offset(DEMO_OFFSET_HOURS))
    } else {
        jiff::tz::TimeZone::system()
    }
}

/// The page's locale (`navigator.language`, what `undefined` meant): en-US in
/// the demo (the shots ran with `LANG=en_US.UTF-8`), else the session's.
pub fn locale(demo: bool) -> Locale {
    let tag = if demo {
        "en-US".to_string()
    } else {
        ["LC_ALL", "LC_TIME", "LANG"]
            .iter()
            .filter_map(|k| std::env::var(k).ok())
            .find(|v| !v.is_empty() && v != "C" && v != "POSIX")
            .map(|v| bcp47(&v))
            .unwrap_or_else(|| "en-US".into())
    };
    tag.parse()
        .unwrap_or_else(|_| "en-US".parse().expect("en-US"))
}

/// A glibc locale name as Intl takes it: "en_GB.UTF-8" → "en-GB".
pub fn bcp47(code: &str) -> String {
    let base = code.split(['.', '@']).next().unwrap_or("");
    base.replace('_', "-")
}

/// Where times are read: the zone, the locale.
#[derive(Debug, Clone)]
pub struct Clock {
    pub tz: jiff::tz::TimeZone,
    pub locale: Locale,
}

impl Clock {
    pub fn new(demo: bool) -> Clock {
        Clock {
            tz: zone(demo),
            locale: locale(demo),
        }
    }

    fn local(&self, ms: i64) -> Option<jiff::civil::DateTime> {
        let ts = jiff::Timestamp::from_millisecond(ms).ok()?;
        Some(ts.to_zoned_datetime(self.tz.clone()).datetime())
    }
}

fn input(d: jiff::civil::DateTime) -> Option<DateTime<icu_calendar::Iso>> {
    Some(DateTime {
        date: Date::try_new_iso(i32::from(d.year()), d.month() as u8, d.day() as u8).ok()?,
        time: Time::try_new(d.hour() as u8, d.minute() as u8, d.second() as u8, 0).ok()?,
    })
}

macro_rules! fmt {
    ($loc:expr, $set:expr, $at:expr) => {{
        let prefs: DateTimeFormatterPreferences = ($loc).into();
        match (DateTimeFormatter::try_new(prefs, $set), input($at)) {
            (Ok(f), Some(dt)) => f.format(&dt).to_string().replace('\u{202f}', " "),
            _ => String::new(),
        }
    }};
}

/// `clock(ts)`: the time of day, by the locale (12 or 24 hours).
pub fn clock(ts: i64, c: &Clock) -> String {
    c.local(ts).map_or_else(String::new, |d| {
        fmt!(&c.locale, T::hm().with_alignment(Alignment::Column), d)
    })
}

/// `when(ts, now)`: a short "when" for a list row — now · 5 min · 14:20 ·
/// Yesterday · Mon · Nov 17 · Nov 17, 2025.
pub fn when(ts: i64, now: i64, c: &Clock) -> String {
    if ts == 0 {
        return String::new();
    }
    let mins = (now - ts).div_euclid(60_000);
    if mins < 1 && mins > -5 {
        return "now".into();
    }
    if (1..60).contains(&mins) {
        return format!("{mins} min");
    }
    let (Some(d), Some(n)) = (c.local(ts), c.local(now)) else {
        return String::new();
    };
    if d.date() == n.date() {
        return clock(ts, c);
    }
    let days = n.date().since(d.date()).map(|s| s.get_days()).unwrap_or(0);
    if days == 1 {
        return "Yesterday".into();
    }
    if days > 1 && days < 7 {
        return fmt!(&c.locale, E::short(), d);
    }
    if d.year() != n.year() {
        fmt!(&c.locale, YMD::medium(), d)
    } else {
        fmt!(&c.locale, MD::medium(), d)
    }
}

/// `digits(s)`.
pub fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

fn dialable_char(c: char) -> bool {
    c.is_ascii_digit() || c.is_whitespace() || matches!(c, '+' | '(' | ')' | '.' | '#' | '*' | '-')
}

/// `numberKey(address)`: what two spellings of one number share — the last
/// 9 digits once there are 7; a short code is all of its digits; a sender
/// written in letters ("MyBank") is itself, lower case.
pub fn number_key(address: &str) -> String {
    let raw = address.trim();
    if raw.chars().any(|c| !dialable_char(c)) {
        return raw.to_lowercase();
    }
    let d = digits(raw);
    if d.is_empty() {
        return raw.to_lowercase();
    }
    if d.len() >= 7 {
        d[d.len() - 9.min(d.len())..].to_string()
    } else {
        d
    }
}

/// `initials(name)`: the first letter of the first two words; never upper
/// case by force in Georgian (it has no capitals); a number has none.
pub fn initials(name: &str) -> String {
    let n = name.trim();
    if n.is_empty() || n.starts_with(|c: char| c == '+' || c == '(' || c.is_ascii_digit()) {
        return String::new();
    }
    n.split_whitespace()
        .filter(|w| w.chars().any(char::is_alphabetic))
        .take(2)
        .filter_map(|w| w.chars().find(|c| c.is_alphabetic()))
        .map(|ch| {
            let georgian =
                ('\u{10A0}'..='\u{10FF}').contains(&ch) || ('\u{1C90}'..='\u{1CBF}').contains(&ch);
            if georgian {
                ch.to_string()
            } else {
                ch.to_uppercase().collect()
            }
        })
        .collect()
}

/// `snippet(msg)`: one line of a message for a list row.
pub fn snippet(body: &str, first_mime: Option<&str>) -> String {
    let b = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if !b.is_empty() {
        return b;
    }
    match first_mime {
        None => String::new(),
        Some(m) if m.starts_with("image/") => "Photo".into(),
        Some(m) if m.starts_with("video/") => "Video".into(),
        Some(m) if m.starts_with("audio/") => "Voice message".into(),
        Some(_) => "Attachment".into(),
    }
}

/// `duration(ms)`: 4413541 → "1:13:33"; 201000 → "3:21".
pub fn duration(ms: i64) -> String {
    let total = (ms.max(0)) / 1000;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// `batteryIcon(charge, charging)`, as a Lucide name.
pub fn battery_icon(charge: i64, charging: bool) -> &'static str {
    if charging {
        "battery-charging"
    } else if charge < 0 {
        "battery"
    } else if charge <= 10 {
        "battery-warning"
    } else if charge <= 35 {
        "battery-low"
    } else if charge <= 75 {
        "battery-medium"
    } else {
        "battery-full"
    }
}

/// `signalIcon(strength)` (0–4 from the phone), as a Lucide name.
pub fn signal_icon(strength: i64) -> &'static str {
    match strength {
        i64::MIN..=0 => "signal-zero",
        1 => "signal-low",
        2 => "signal-medium",
        3 => "signal-high",
        _ => "signal",
    }
}

/// `deviceIcon(type)`, as a Lucide name.
pub fn device_icon(kind: &str) -> &'static str {
    match kind {
        "tablet" => "tablet",
        "laptop" => "laptop",
        "desktop" => "monitor",
        "tv" => "tv",
        _ => "smartphone",
    }
}

/// `baseName(path)`.
pub fn base_name(path: &str) -> &str {
    path.split('/').rfind(|s| !s.is_empty()).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    fn demo() -> Clock {
        Clock::new(true)
    }

    #[test]
    fn the_pinned_clock_is_ten_thirty_in_tbilisi() {
        assert_eq!(clock(DEMO_NOW_MS, &demo()), "10:30 AM");
    }

    #[test]
    fn when_a_row_happened() {
        let c = demo();
        let now = DEMO_NOW_MS;
        assert_eq!(when(0, now, &c), "");
        assert_eq!(when(now, now, &c), "now");
        assert_eq!(when(now + 2 * MIN, now, &c), "now");
        assert_eq!(when(now - 12 * MIN, now, &c), "12 min");
        assert_eq!(when(now - 95 * MIN, now, &c), "08:55 AM");
        assert_eq!(when(now - 26 * 60 * MIN, now, &c), "Yesterday");
        // three days back from Sunday: Thursday
        assert_eq!(when(now - 3 * 24 * 60 * MIN, now, &c), "Thu");
        assert_eq!(when(now - 9 * 24 * 60 * MIN, now, &c), "Dec 4");
        assert_eq!(when(now - 400 * 24 * 60 * MIN, now, &c), "Nov 8, 2025");
    }

    #[test]
    fn numbers_and_names() {
        // tests/format.test.js
        assert_eq!(number_key("+1 202 555 0101"), number_key("(202) 555-0101"));
        assert_eq!(number_key("+1 202 555 0101"), "025550101");
        assert_eq!(number_key("MyBank"), "mybank");
        assert_eq!(number_key("2020"), "2020");
        assert_eq!(initials("Nino Abashidze"), "NA");
        assert_eq!(initials("მარიამ კაპანაძე"), "მკ");
        assert_eq!(initials("+1 202 555 0101"), "");
        assert_eq!(initials("giorgi"), "G");
        assert_eq!(snippet("  see \n you ", None), "see you");
        assert_eq!(snippet("", Some("image/jpeg")), "Photo");
        assert_eq!(snippet("", Some("text/x-vcard")), "Attachment");
        assert_eq!(duration(4_413_541), "1:13:33");
        assert_eq!(duration(201_000), "3:21");
        assert_eq!(base_name("/home/you/Downloads/a b.jpg"), "a b.jpg");
    }

    #[test]
    fn glyphs_for_battery_signal_and_kind() {
        assert_eq!(battery_icon(64, false), "battery-medium");
        assert_eq!(battery_icon(91, true), "battery-charging");
        assert_eq!(battery_icon(9, false), "battery-warning");
        assert_eq!(signal_icon(3), "signal-high");
        assert_eq!(signal_icon(0), "signal-zero");
        assert_eq!(device_icon("phone"), "smartphone");
        assert_eq!(device_icon("tablet"), "tablet");
        assert_eq!(device_icon(""), "smartphone");
    }

    #[test]
    fn glibc_names_become_tags() {
        assert_eq!(bcp47("en_GB.UTF-8"), "en-GB");
        assert_eq!(bcp47("de_DE"), "de-DE");
    }
}
