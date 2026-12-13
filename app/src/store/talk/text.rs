//! format.js' talk part in Rust: the heading over a day of messages, how
//! many SMS a text becomes, the links in a message, the word beside a
//! number, whether something can be dialled, the letter a contact sorts
//! under. No state; the cases are `tests/format.test.js`'.

use icu_calendar::Date;
use icu_datetime::fieldsets::{MDE, YMDE};
use icu_datetime::input::{DateTime, Time};
use icu_datetime::{DateTimeFormatter, DateTimeFormatterPreferences};

use crate::format::Clock;

/// The local calendar day of `ts` (ms) on the page's clock.
fn day_of(ts: i64, c: &Clock) -> Option<jiff::civil::Date> {
    let t = jiff::Timestamp::from_millisecond(ts).ok()?;
    Some(t.to_zoned_datetime(c.tz.clone()).date())
}

/// `dayKey(ts)`: which day a message is on (the thread's day groups).
pub fn day_key(ts: i64, c: &Clock) -> String {
    day_of(ts, c).map_or_else(String::new, |d| d.to_string())
}

/// `dayLabel(ts, now)`: the heading over a day of messages — Today ·
/// Yesterday · Friday, December 11 (· …, 2025 in another year), as the
/// locale writes a long weekday and date.
pub fn day_label(ts: i64, now: i64, c: &Clock) -> String {
    let (Some(d), Some(n)) = (day_of(ts, c), day_of(now, c)) else {
        return String::new();
    };
    if d == n {
        return "Today".into();
    }
    if n.since(d).map(|s| s.get_days()).unwrap_or(0) == 1 {
        return "Yesterday".into();
    }
    let Ok(date) = Date::try_new_iso(i32::from(d.year()), d.month() as u8, d.day() as u8) else {
        return String::new();
    };
    let Ok(time) = Time::try_new(12, 0, 0, 0) else {
        return String::new();
    };
    let at = DateTime { date, time };
    let prefs: DateTimeFormatterPreferences = (&c.locale).into();
    let out = if d.year() != n.year() {
        DateTimeFormatter::try_new(prefs, YMDE::long()).map(|f| f.format(&at).to_string())
    } else {
        DateTimeFormatter::try_new(prefs, MDE::long()).map(|f| f.format(&at).to_string())
    };
    // like the browsers: U+0020 where CLDR has U+202F
    out.map(|s| s.replace('\u{202f}', " ")).unwrap_or_default()
}

/// GSM 03.38: the letters one SMS carries at 7 bits each…
const GSM: &str = "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà";
/// … and these cost two.
const GSM_EXT: &str = "^{}\\[~]|€";

/// `smsParts(text)`: how many SMS a text becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Parts {
    pub parts: usize,
    pub length: usize,
    pub unicode: bool,
}

/// Plain Latin fits 160 characters (153 a part once it is split); anything
/// else — Georgian, emoji — makes the whole text 16-bit: 70, then 67 a part.
pub fn sms_parts(text: &str) -> Parts {
    if text.is_empty() {
        return Parts::default();
    }
    let mut septets: usize = 0;
    let mut unicode = false;
    for ch in text.chars() {
        if GSM.contains(ch) {
            septets += 1;
        } else if GSM_EXT.contains(ch) {
            septets += 2;
        } else {
            unicode = true;
            break;
        }
    }
    if unicode {
        // UTF-16 code units: what UCS-2 counts
        let units = text.encode_utf16().count();
        return Parts {
            parts: if units <= 70 { 1 } else { units.div_ceil(67) },
            length: units,
            unicode: true,
        };
    }
    Parts {
        parts: if septets <= 160 {
            1
        } else {
            septets.div_ceil(153)
        },
        length: septets,
        unicode: false,
    }
}

/// A piece of a message's text: words, or a web link.
#[derive(Clone, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    /// the link it is ("" for plain words)
    pub url: String,
}

/// Privacy: a message's words never reach a `{:?}`.
impl std::fmt::Debug for Piece {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Piece")
            .field("link", &!self.url.is_empty())
            .finish_non_exhaustive()
    }
}

fn link_char(c: char) -> bool {
    !(c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
}

/// `linkify(text)`: web links become links, nothing else does (no
/// `javascript:`, no `file:`); a sentence's full stop or closing bracket is
/// not part of the link.
pub fn linkify(text: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut last = 0;
    let mut from = 0;
    while from < text.len() {
        let rest = &text[from..];
        let at = [rest.find("http://"), rest.find("https://")]
            .into_iter()
            .flatten()
            .min();
        let Some(at) = at.map(|a| from + a) else {
            break;
        };
        let end = text[at..]
            .char_indices()
            .find(|(_, c)| !link_char(*c))
            .map_or(text.len(), |(i, _)| at + i);
        let url = text[at..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}']);
        if url.is_empty() {
            from = end.max(at + 1);
            continue;
        }
        if at > last {
            out.push(Piece {
                text: text[last..at].to_string(),
                url: String::new(),
            });
        }
        out.push(Piece {
            text: url.to_string(),
            url: url.to_string(),
        });
        last = at + url.len();
        from = last;
    }
    if last < text.len() {
        out.push(Piece {
            text: text[last..].to_string(),
            url: String::new(),
        });
    }
    out
}

/// `kindWord(kind)`: "mobile" → "Mobile" for the label beside a number.
pub fn kind_word(kind: &str) -> &'static str {
    match kind {
        "mobile" => "Mobile",
        "home" => "Home",
        "work" => "Work",
        _ => "Phone",
    }
}

fn dialable(c: char) -> bool {
    c.is_ascii_digit() || c.is_whitespace() || matches!(c, '+' | '(' | ')' | '.' | '#' | '*' | '-')
}

/// `isNumber(s)`: does this look like something that can be dialled?
pub fn is_number(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit()) && s.trim().chars().all(dialable)
}

/// The letter a contact is listed under (Contacts.svelte's sections): its
/// name's first letter, upper case — Georgian as it is (it has no capitals);
/// a name that starts with a digit, a sign or an emoji goes under "#".
pub fn letter_of(name: &str) -> String {
    match name.trim().chars().next() {
        Some(ch) if ch.is_alphabetic() => {
            if ('\u{10D0}'..='\u{10FF}').contains(&ch) {
                ch.to_string()
            } else {
                ch.to_uppercase().collect()
            }
        }
        _ => "#".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::DEMO_NOW_MS;

    const MIN: i64 = 60_000;
    const DAY: i64 = 24 * 60 * MIN;

    fn gb() -> Clock {
        Clock {
            locale: "en-GB".parse().unwrap(),
            ..Clock::new(true)
        }
    }

    #[test]
    fn the_day_over_a_run_of_messages() {
        // tests/format.test.js (en-GB), on the demo's Sunday 13 December 2026
        let c = gb();
        let now = DEMO_NOW_MS;
        assert_eq!(day_label(now - 60 * MIN, now, &c), "Today");
        assert_eq!(day_label(now - DAY, now, &c), "Yesterday");
        assert_eq!(day_label(now - 5 * DAY, now, &c), "Tuesday 8 December");
        assert!(day_label(now - 400 * DAY, now, &c).contains("2025"));
        // the shots' en-US: "Friday, December 11"
        let us = Clock::new(true);
        assert_eq!(day_label(now - 2 * DAY, now, &us), "Friday, December 11");
        assert_eq!(day_key(now, &us), day_key(now - 60 * MIN, &us));
        assert_ne!(day_key(now, &us), day_key(now - DAY, &us));
    }

    #[test]
    fn how_many_sms_a_text_is() {
        assert_eq!(sms_parts(""), Parts::default());
        assert_eq!(sms_parts(&"a".repeat(160)).parts, 1);
        assert_eq!(sms_parts(&"a".repeat(161)).parts, 2);
        assert_eq!(sms_parts(&"a".repeat(306)).parts, 2);
        assert_eq!(sms_parts(&"a".repeat(307)).parts, 3);
        // the euro sign costs two in the 7-bit alphabet
        assert_eq!(sms_parts(&"€".repeat(80)).parts, 1);
        assert_eq!(sms_parts(&"€".repeat(81)).parts, 2);
        // Georgian makes the whole message 16-bit: 70, then 67 a part
        assert_eq!(sms_parts(&"ა".repeat(70)).parts, 1);
        assert_eq!(sms_parts(&"ა".repeat(71)).parts, 2);
        assert!(sms_parts("გამარჯობა").unicode);
        // the composer-long scene's text: two
        let long = "I'm at the gate now but the code doesn't open it. Is it 4812 or 4821? I'll wait by the blue car for a few minutes, then walk round to the back and try that door.";
        assert_eq!(sms_parts(long).parts, 2);
    }

    fn pairs(p: &[Piece]) -> Vec<(&str, &str)> {
        p.iter()
            .map(|x| (x.text.as_str(), x.url.as_str()))
            .collect()
    }

    #[test]
    fn links_are_found_and_only_web_links() {
        assert_eq!(
            pairs(&linkify("see https://example.org/a?b=1.")),
            [
                ("see ", ""),
                ("https://example.org/a?b=1", "https://example.org/a?b=1"),
                (".", "")
            ]
        );
        assert_eq!(pairs(&linkify("no links here")), [("no links here", "")]);
        assert_eq!(
            pairs(&linkify("javascript:alert(1) file:///etc/passwd")),
            [("javascript:alert(1) file:///etc/passwd", "")]
        );
        let two = linkify("(http://a.example) and https://b.example/x)");
        let urls: Vec<&str> = two
            .iter()
            .filter(|p| !p.url.is_empty())
            .map(|p| p.url.as_str())
            .collect();
        assert_eq!(urls, ["http://a.example", "https://b.example/x"]);
        assert_eq!(
            two.iter().map(|p| p.text.as_str()).collect::<String>(),
            "(http://a.example) and https://b.example/x)"
        );
        assert!(linkify("").is_empty());
        assert!(!format!("{two:?}").contains("example"));
    }

    #[test]
    fn numbers_words_and_letters() {
        assert!(is_number("+1 202 555 0101"));
        assert!(is_number("*100#"));
        assert!(!is_number("MyBank"));
        assert!(!is_number(""));
        assert_eq!(kind_word("mobile"), "Mobile");
        assert_eq!(kind_word("work"), "Work");
        assert_eq!(kind_word("other"), "Phone");
        assert_eq!(letter_of("nino"), "N");
        assert_eq!(letter_of("მარიამ"), "მ");
        assert_eq!(letter_of("+1 202"), "#");
        assert_eq!(letter_of("  ana"), "A");
        assert_eq!(letter_of(""), "#");
    }
}
