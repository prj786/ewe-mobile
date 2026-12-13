//! A launch, as the window acts on it: the page asked for (`--page <id>`,
//! `mobile_core::launch` — public API, shared with the Tauri build) and the
//! screenshot flags. The headless verbs never get here (`main` ran them).

use ewe::app::Args;

use crate::pages::Route;

/// What a launch asks for.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Launch {
    /// `--page <id>` / `--page=<id>`; an id the window does not know is
    /// ignored.
    pub page: Option<Route>,
    /// `--shot=<scene>` (scripts/shot.sh): the demo's answers, that scene.
    pub shot: Option<String>,
    /// `--shot-width=` / `--shot-height=`: the root laid out at that size
    /// inside cage's output (scripts/shots.sh crops to it).
    pub shot_width: Option<f32>,
    pub shot_height: Option<f32>,
}

impl Launch {
    pub fn parse(args: &Args) -> Launch {
        let num = |k: &str| {
            args.value(k)
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| *v > 0.0)
        };
        Launch {
            page: mobile_core::launch::page_arg(&args.raw).and_then(|id| Route::from_id(&id)),
            shot: args.value("--shot").map(String::from),
            shot_width: num("--shot-width"),
            shot_height: num("--shot-height"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn launch(raw: &[&str]) -> Launch {
        Launch::parse(&Args::parse(
            raw.iter().map(|s| s.to_string()).collect(),
            PathBuf::from("/home/a"),
        ))
    }

    #[test]
    fn the_page_flag_in_both_spellings_and_the_shot_flags() {
        assert_eq!(launch(&["--page", "messages"]).page, Some(Route::Messages));
        assert_eq!(launch(&["--page=files"]).page, Some(Route::Files));
        assert_eq!(launch(&["--page=nowhere"]).page, None);
        assert_eq!(launch(&[]).page, None);
        let l = launch(&["--shot=phone", "--shot-width=700"]);
        assert_eq!(l.shot.as_deref(), Some("phone"));
        assert_eq!(l.shot_width, Some(700.0));
        // every public id opens its page
        for id in mobile_core::launch::PAGES {
            assert_eq!(launch(&["--page", id]).page.map(Route::id), Some(id));
        }
    }
}
