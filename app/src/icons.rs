//! The page's icon names (`src/lib/components/ui/icons.js`: a name → a
//! codepoint of the vendored Lucide 1.40 font) as the Lucide names libewe
//! draws — the same font, the same glyphs. Pages name Lucide icons directly;
//! this table is the bridge for the names the page's data carried
//! (`deviceIcon`, `batteryIcon`, the PAGES table) and the test that every one
//! lands on the codepoint the page drew.

/// `(icons.js name, Lucide name, codepoint)`.
pub const ICONS: &[(&str, &str, u32)] = &[
    ("check", "check", 0xE06C),
    ("caretDown", "chevron-down", 0xE06D),
    ("caretRight", "chevron-right", 0xE06F),
    ("chevronLeft", "chevron-left", 0xE06E),
    ("plus", "plus", 0xE13D),
    ("x", "x", 0xE1B2),
    ("info", "info", 0xE0F9),
    ("alert", "alert-circle", 0xE077),
    ("warning", "alert-triangle", 0xE193),
    ("success", "check-circle-2", 0xE226),
    ("refresh", "refresh-cw", 0xE145),
    ("external", "external-link", 0xE0B9),
    ("copy", "copy", 0xE09E),
    ("pencil", "pencil", 0xE1F9),
    ("trash", "trash-2", 0xE18E),
    ("more", "ellipsis", 0xE0B6),
    ("arrowLeft", "arrow-left", 0xE048),
    ("search", "search", 0xE151),
    ("user", "user", 0xE19F),
    ("users", "users", 0xE1A4),
    ("settings", "settings", 0xE154),
    ("phone", "smartphone", 0xE163),
    ("grid", "layout-grid", 0xE0FF),
    ("appWindow", "app-window", 0xE426),
    ("screenShare", "screen-share", 0xE14F),
    ("cast", "cast", 0xE066),
    ("stop", "circle-stop", 0xE083),
    ("power", "power", 0xE140),
    ("moon", "moon", 0xE11E),
    ("eyeOff", "eye-off", 0xE0BB),
    ("key", "key-round", 0xE4A3),
    ("shieldAlert", "shield-alert", 0xE1FE),
    ("pkg", "package", 0xE129),
    ("rocket", "rocket", 0xE286),
    ("monitorPlay", "monitor-play", 0xE485),
    ("gauge", "gauge", 0xE1BF),
    ("messages", "message-square", 0xE117),
    ("contacts", "contact", 0xE09C),
    ("bell", "bell", 0xE059),
    ("music", "music", 0xE122),
    ("folder", "folder", 0xE0D7),
    ("touchpad", "touchpad", 0xE449),
    ("devices", "monitor-smartphone", 0xE3A2),
    ("tablet", "tablet", 0xE17E),
    ("laptop", "laptop", 0xE1CD),
    ("monitor", "monitor", 0xE11D),
    ("tv", "tv", 0xE195),
    ("battery", "battery", 0xE053),
    ("batteryCharging", "battery-charging", 0xE054),
    ("batteryFull", "battery-full", 0xE055),
    ("batteryMedium", "battery-medium", 0xE057),
    ("batteryLow", "battery-low", 0xE056),
    ("batteryWarning", "battery-warning", 0xE3AC),
    ("signal", "signal", 0xE25F),
    ("signalHigh", "signal-high", 0xE260),
    ("signalMedium", "signal-medium", 0xE262),
    ("signalLow", "signal-low", 0xE261),
    ("signalZero", "signal-zero", 0xE263),
    ("wifiOff", "wifi-off", 0xE1AF),
    ("call", "phone", 0xE133),
    ("callIn", "phone-incoming", 0xE136),
    ("callMissed", "phone-missed", 0xE137),
    ("messagePlus", "message-square-plus", 0xE40C),
    ("send", "send", 0xE152),
    ("reply", "reply", 0xE22A),
    ("ring", "bell-ring", 0xE224),
    ("ping", "radar", 0xE497),
    ("clipboard", "clipboard-copy", 0xE225),
    ("upload", "upload", 0xE19E),
    ("download", "download", 0xE0B2),
    ("folderOpen", "folder-open", 0xE247),
    ("file", "file", 0xE0C0),
    ("image", "image", 0xE0F6),
    ("paperclip", "paperclip", 0xE12D),
    ("link", "link", 0xE102),
    ("unlink", "unlink", 0xE19C),
    ("shield", "shield-check", 0xE1FF),
    ("keyboard", "keyboard", 0xE284),
    ("pointer", "mouse-pointer-2", 0xE1C3),
    ("home", "home", 0xE0F5),
    ("recents", "square", 0xE167),
    ("accessibility", "accessibility", 0xE297),
    ("play", "play", 0xE13C),
    ("pause", "pause", 0xE12E),
    ("next", "skip-forward", 0xE160),
    ("previous", "skip-back", 0xE15F),
    ("volume", "volume-2", 0xE1AB),
    ("volumeLow", "volume-1", 0xE1AA),
    ("volumeOff", "volume-x", 0xE1AC),
    ("disc", "disc-3", 0xE494),
    ("mail", "mail", 0xE10F),
    ("eject", "log-out", 0xE10E),
];

/// The Lucide name of an icons.js name; `circle-help` (libewe's missing
/// glyph) for one the page never had.
pub fn lucide(key: &str) -> &'static str {
    ICONS
        .iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, n, _)| *n)
        .unwrap_or("circle-help")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_the_glyph_the_page_drew() {
        for (key, name, cp) in ICONS {
            assert_eq!(
                ewe::icon::codepoint(name).map(u32::from),
                Some(*cp),
                "{key} → {name}"
            );
        }
        assert_eq!(lucide("phone"), "smartphone");
        assert_eq!(lucide("nope"), "circle-help");
    }
}
