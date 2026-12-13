//! Watch here (`docs/FEATURE-RICH.md` C8, `src/lib/watch.js`): when the Media
//! page offers it, what its button says it will do, and what to say about
//! its answer (the `--watch-here` JSON). Plain functions, tested against
//! `tests/watch.test.js`' cases.

use serde_json::Value;

use super::Playing;
use crate::cx::Said;

/// `isYouTube(player)`: YouTube and YouTube Music move as a web page.
pub fn is_youtube(player: &str) -> bool {
    player.to_lowercase().contains("youtube")
}

/// `canWatchHere(media, adbReady)`: something must be on the phone's player;
/// YouTube moves as a page, anything else only as the phone's mirrored
/// screen, which needs the debugging link.
pub fn can_watch_here(media: Option<&Playing>, adb_ready: bool) -> bool {
    let Some(m) = media else { return false };
    if m.player.is_empty() || m.title.trim().is_empty() {
        return false;
    }
    is_youtube(&m.player) || adb_ready
}

/// `watchHint(media, phone)`: what the button says it will do.
pub fn hint(player: &str, phone: &str) -> String {
    if is_youtube(player) {
        format!("Open this video in the browser here, where {phone} is, and pause it there")
    } else {
        format!("Show {phone}’s screen here, with its sound")
    }
}

/// `watchWords(r, phone)`: a `watch_here` answer as one toast.
pub fn words(r: &Value, phone: &str) -> (String, Said) {
    let ok = r["ok"].as_bool().unwrap_or(false);
    let via = r["via"].as_str().unwrap_or("");
    let message = r["message"].as_str().filter(|s| !s.is_empty());
    if ok && via == "web" {
        let title = match r["title"].as_str().filter(|s| !s.is_empty()) {
            Some(t) => format!("**{t}**"),
            None => "The video".into(),
        };
        return (
            format!("{title} is playing here. Paused on {phone}."),
            Said::Success,
        );
    }
    if ok && via == "screen" {
        return (
            format!("Showing **{phone}**’s screen here, with its sound"),
            Said::Success,
        );
    }
    if via == "search" {
        return (
            message
                .unwrap_or("Couldn’t tell which video that is. Its search is open here.")
                .to_string(),
            Said::Warning,
        );
    }
    let error = r["error"].as_str().unwrap_or("");
    let plain = match error {
        "nothing-playing" => Some(format!("Nothing is playing on {phone}.")),
        "away" => Some(format!("{phone} isn’t in reach.")),
        "no-device" => Some("No phone is paired with this computer.".into()),
        "cannot-move" => Some(
            "Only YouTube can move here; switch on the screen link to watch anything else here."
                .into(),
        ),
        _ => None,
    };
    let words = message
        .map(str::to_string)
        .or(plain)
        .unwrap_or_else(|| "That didn’t work. Try again.".into());
    let tone = if error == "cannot-move" {
        Said::Warning
    } else {
        Said::Danger
    };
    (words, tone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn playing(player: &str, title: &str) -> Playing {
        Playing {
            player: player.into(),
            title: title.into(),
            ..Playing::default()
        }
    }

    #[test]
    fn youtube_is_recognised_by_the_players_name_any_case() {
        assert!(is_youtube("YouTube"));
        assert!(is_youtube("YouTube Music"));
        assert!(is_youtube("youtube"));
        assert!(!is_youtube("Spotify"));
        assert!(!is_youtube(""));
    }

    #[test]
    fn youtube_always_anything_else_only_with_the_screen_link() {
        let yt = playing("YouTube", "How sheep are sheared");
        let music = playing("YouTube Music", "Suliko");
        let spotify = playing("Spotify", "Suliko");
        assert!(can_watch_here(Some(&yt), false));
        assert!(can_watch_here(Some(&music), false));
        assert!(!can_watch_here(Some(&spotify), false));
        assert!(can_watch_here(Some(&spotify), true));
    }

    #[test]
    fn not_without_something_on_the_player() {
        assert!(!can_watch_here(None, true));
        assert!(!can_watch_here(Some(&playing("", "x")), true));
        assert!(!can_watch_here(Some(&playing("YouTube", "  ")), true));
    }

    #[test]
    fn the_hint_says_what_will_happen() {
        assert!(hint("YouTube", "Pixel 9").contains("browser here"));
        assert!(hint("Spotify", "Pixel 9").contains("Pixel 9’s screen here"));
    }

    #[test]
    fn each_answer_reads_as_one_toast() {
        assert_eq!(
            words(
                &json!({ "ok": true, "via": "web", "url": "https://www.youtube.com/watch?v=x&t=1", "title": "Suliko" }),
                "Pixel 9"
            ),
            (
                "**Suliko** is playing here. Paused on Pixel 9.".to_string(),
                Said::Success
            )
        );
        assert_eq!(
            words(&json!({ "ok": true, "via": "web" }), "Pixel 9").0,
            "The video is playing here. Paused on Pixel 9."
        );
        let screen = words(&json!({ "ok": true, "via": "screen" }), "Pixel 9");
        assert_eq!(screen.1, Said::Success);
        assert!(screen.0.contains("Pixel 9"));
        assert_eq!(
            words(
                &json!({ "ok": false, "error": "cannot-move", "via": "search", "url": "https://…", "message": "Its search is open here." }),
                "the phone"
            ),
            ("Its search is open here.".to_string(), Said::Warning)
        );
        assert_eq!(
            words(
                &json!({ "ok": false, "error": "cannot-move", "message": "Only YouTube can move here." }),
                "the phone"
            )
            .1,
            Said::Warning
        );
        assert_eq!(
            words(&json!({ "ok": false, "error": "away" }), "Pixel 9").0,
            "Pixel 9 isn’t in reach."
        );
        assert_eq!(
            words(
                &json!({ "ok": false, "error": "away", "message": "Pixel 9 isn’t in reach." }),
                "the phone"
            )
            .1,
            Said::Danger
        );
        assert_eq!(words(&Value::Null, "the phone").1, Said::Danger);
        assert_eq!(
            words(&Value::Null, "the phone").0,
            "That didn’t work. Try again."
        );
    }
}
