//! The Remote page's hands (`src/lib/remote.js`): what a press, a drag, a
//! wheel and a key mean, before anything is sent. Plain functions and two
//! small machines — no widget, no runtime — so the tests below (the old
//! `tests/remote.test.js`, case for case) hold them to their word.
//!
//! What the other end makes of the words is KDE Connect's, not ours. On a
//! phone (KDE Connect for Android 1.36+, MouseReceiverPlugin and
//! KdeConnectAccessibilityService):
//!
//! - `singleclick` a tap where the pointer is
//! - `singlehold` the finger goes down, and follows the pointer
//! - `singlerelease` the finger lifts
//! - `backclick` Back · `middleclick` Home · `forwardclick` Recent apps ·
//!   `rightclick` the menu key (Android 16+)
//! - `scroll`: `dy` is added up; past 500 the page turns once, forward when
//!   it is positive

/// A key's modifiers (`{ shift, ctrl, alt, meta }`; mobile-core's
/// `kdc::Mods` when it is sent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl From<Mods> for mobile_core::kdc::Mods {
    fn from(m: Mods) -> Self {
        mobile_core::kdc::Mods {
            shift: m.shift,
            ctrl: m.ctrl,
            alt: m.alt,
            meta: m.meta,
        }
    }
}

/// A phone or a tablet: its pointer is a finger, its buttons are Android's.
pub fn is_touch(kind: &str) -> bool {
    kind == "phone" || kind == "tablet"
}

/// px a press may wander and still count as staying put
pub const SLOP: f64 = 6.0;
/// a press that stays put this long puts the finger down
pub const HOLD_MS: u64 = 450;
/// a small phone under a big desk mouse: faster than 1:1
pub const SPEED: f64 = 1.5;

/// A mouse button, numbered as the web numbers them (`MouseEvent.button`).
pub const LEFT: u8 = 0;
pub const MIDDLE: u8 = 1;
pub const RIGHT: u8 = 2;
pub const BACK: u8 = 3;
pub const FORWARD: u8 = 4;

/// What a mouse button means on the pad — the word to send, or none. On a
/// phone the other buttons are the phone's own, as in scrcpy: right is
/// Back, the wheel button is Home, the thumb buttons are Back and Recent
/// apps.
pub fn button_action(button: u8, touch: bool) -> Option<&'static str> {
    match button {
        LEFT => Some("singleclick"),
        MIDDLE => Some("middleclick"),
        RIGHT | BACK if touch => Some("backclick"),
        FORWARD if touch => Some("forwardclick"),
        RIGHT => Some("rightclick"),
        _ => None,
    }
}

/// What the pad says: the pointer moved (whole pixels), or one of the words.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Move { dx: i32, dy: i32 },
    Do(&'static str),
}

/// What the pad should look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    pub held: bool,
    pub dragging: bool,
}

/// The pad (`createPad`): presses and drags in, [`Act`]s out.
///
/// A press that stays put turns into the finger going down after
/// [`HOLD_MS`] — that one gesture is both the long press and the start of a
/// swipe. Moves are gathered until the next frame ([`Pad::flush`]), and
/// always go out before the click or the lift that ended them. The timer is
/// the caller's: [`Pad::down`] hands out a token, [`Pad::hold`] with it is
/// the timer firing (a token from an earlier press, or one the press
/// outran, does nothing).
#[derive(Debug, Default)]
pub struct Pad {
    held: bool,
    dragging: bool,
    button: u8,
    from: (f64, f64),
    last: (f64, f64),
    /// the farthest the press got from where it began
    far: f64,
    /// movement not sent yet
    acc: (f64, f64),
    /// a frame is asked for (moves wait for it)
    frame: bool,
    /// the hold timer that counts, if any
    hold: Option<u64>,
    holds: u64,
}

impl Pad {
    pub fn look(&self) -> Look {
        Look {
            held: self.held,
            dragging: self.dragging,
        }
    }

    /// Is a frame wanted (moves are waiting for it)?
    pub fn wants_frame(&self) -> bool {
        self.frame
    }

    /// A button went down at (x, y). The token of the hold timer to start
    /// ([`HOLD_MS`]), for the main button.
    pub fn down(&mut self, x: f64, y: f64, button: u8) -> Option<u64> {
        if self.held {
            // a second button while one is down changes nothing
            return None;
        }
        self.held = true;
        self.dragging = false;
        self.button = button;
        self.from = (x, y);
        self.last = (x, y);
        self.far = 0.0;
        self.acc = (0.0, 0.0);
        if button == LEFT {
            self.holds += 1;
            self.hold = Some(self.holds);
            return self.hold;
        }
        None
    }

    /// The pointer moved to (x, y). True when this asks for a frame (the
    /// caller then calls [`Pad::flush`] at the next one).
    pub fn moved(&mut self, x: f64, y: f64) -> bool {
        if !self.held {
            return false;
        }
        self.acc.0 += (x - self.last.0) * SPEED;
        self.acc.1 += (y - self.last.1) * SPEED;
        self.last = (x, y);
        self.far = self.far.max((x - self.from.0).hypot(y - self.from.1));
        if self.far >= SLOP {
            // it went somewhere: this press is a move
            self.hold = None;
        }
        let ask = !self.frame;
        self.frame = true;
        ask
    }

    /// The frame came: the whole pixels gathered so far go out, the rest is
    /// kept for the next one.
    pub fn flush(&mut self) -> Option<Act> {
        self.frame = false;
        let dx = self.acc.0.trunc();
        let dy = self.acc.1.trunc();
        if dx == 0.0 && dy == 0.0 {
            return None;
        }
        self.acc.0 -= dx;
        self.acc.1 -= dy;
        Some(Act::Move {
            dx: dx as i32,
            dy: dy as i32,
        })
    }

    /// The hold timer `token` fired: a press that stayed put puts the
    /// finger down.
    pub fn hold(&mut self, token: u64) -> Vec<Act> {
        if self.hold != Some(token) {
            return Vec::new();
        }
        self.hold = None;
        if !self.held || self.far >= SLOP {
            return Vec::new();
        }
        self.dragging = true;
        vec![Act::Do("singlehold")]
    }

    /// The button came up: a click, the end of a swipe, or just the end.
    pub fn up(&mut self, touch: bool) -> Vec<Act> {
        self.end(true, touch)
    }

    /// The press was taken away (the window lost it): never a click.
    pub fn cancel(&mut self, touch: bool) -> Vec<Act> {
        self.end(false, touch)
    }

    fn end(&mut self, click: bool, touch: bool) -> Vec<Act> {
        if !self.held {
            return Vec::new();
        }
        self.hold = None;
        let mut out: Vec<Act> = self.flush().into_iter().collect();
        if self.dragging {
            out.push(Act::Do("singlerelease"));
        } else if click && self.far < SLOP {
            // it stayed put and ended before the hold: a click, however unhurried
            if let Some(a) = button_action(self.button, touch) {
                out.push(Act::Do(a));
            }
        }
        self.held = false;
        self.dragging = false;
        self.acc = (0.0, 0.0);
        out
    }
}

/// wheel travel that turns the phone's page: one notch (111 in WebKitGTK)
pub const STEP_PX: f64 = 100.0;
/// what one turn says: past the phone's 500
pub const PAGE: f64 = 600.0;
/// … and no sooner than this after the last, or a flick empties a list
pub const GAP_MS: f64 = 180.0;
/// a wheel that rested starts from nothing
const STALE_MS: f64 = 400.0;
/// One notch of a mouse wheel in pixels, as WebKitGTK reported it to the
/// page (winit reports a notch as one line).
pub const NOTCH_PX: f64 = 111.0;

/// A wheel event's travel in pixels, whatever unit it came in (the web's
/// `deltaMode`: 0 pixels, 1 lines, 2 pages).
pub fn wheel_pixels(mode: u8, dx: f64, dy: f64) -> (f64, f64) {
    let k = match mode {
        1 => 40.0,
        2 => 800.0,
        _ => 1.0,
    };
    (dx * k, dy * k)
}

/// iced's wheel as the web's: lines are notches (WebKitGTK's 111 px each),
/// pixels stay pixels, and down is positive (iced's up is).
pub fn wheel_of(delta: ewe::iced::mouse::ScrollDelta) -> (f64, f64) {
    match delta {
        ewe::iced::mouse::ScrollDelta::Lines { x, y } => {
            (-f64::from(x) * NOTCH_PX, -f64::from(y) * NOTCH_PX)
        }
        ewe::iced::mouse::ScrollDelta::Pixels { x, y } => (-f64::from(x), -f64::from(y)),
    }
}

/// `Math.sign`
fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// The wheel (`createWheel`): travel in, scroll messages out. A phone only
/// turns whole pages: one per [`STEP_PX`] of travel, forward when the wheel
/// goes down, and never two within [`GAP_MS`]. Anything else gets the
/// travel itself, the way a wheel reports it (up is positive).
#[derive(Debug, Clone, Copy)]
pub struct Wheel {
    sum: f64,
    /// the last travel
    at: f64,
    /// the last page turn
    turned: f64,
}

impl Default for Wheel {
    fn default() -> Self {
        Wheel {
            sum: 0.0,
            at: f64::NEG_INFINITY,
            turned: f64::NEG_INFINITY,
        }
    }
}

impl Wheel {
    /// `add(x, y)` at `now` (ms): the `(dx, dy)` scrolls to send.
    pub fn add(&mut self, x: f64, y: f64, touch: bool, now: f64) -> Vec<(f64, f64)> {
        if !touch {
            if x == 0.0 && y == 0.0 {
                return Vec::new();
            }
            let dx = if x != 0.0 { -x / 4.0 } else { 0.0 };
            let dy = if y != 0.0 { -y / 4.0 } else { 0.0 };
            return vec![(dx, dy)];
        }
        if now - self.at > STALE_MS || sign(y) != sign(self.sum) {
            self.sum = 0.0;
        }
        self.at = now;
        self.sum += y;
        if self.sum.abs() < STEP_PX {
            return Vec::new();
        }
        let way = sign(self.sum);
        if now - self.turned < GAP_MS {
            // too soon: stay ready, don't pile up
            self.sum = way * STEP_PX;
            return Vec::new();
        }
        self.turned = now;
        self.sum = 0.0;
        vec![(0.0, way * PAGE)]
    }
}

/// keys with a name that the phone takes (kdc.rs, special_key), and the
/// echo line's word for each
const NAMED: [(&str, &str); 13] = [
    ("Enter", "⏎"),
    ("Backspace", "⌫"),
    ("Delete", "⌦"),
    ("Tab", "⇥"),
    ("Escape", "⎋"),
    ("ArrowLeft", "←"),
    ("ArrowUp", "↑"),
    ("ArrowRight", "→"),
    ("ArrowDown", "↓"),
    ("PageUp", "⇞"),
    ("PageDown", "⇟"),
    ("Home", "⇱"),
    ("End", "⇲"),
];

/// on their own these are no key at all
const SILENT: [&str; 11] = [
    "Shift",
    "Control",
    "Alt",
    "AltGraph",
    "Meta",
    "CapsLock",
    "NumLock",
    "Dead",
    "Compose",
    "Process",
    "Unidentified",
];

/// A keydown, as the web names it (`KeyboardEvent.key` and its modifiers).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyIn {
    pub key: String,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
    pub composing: bool,
}

/// What a keydown in the typing box means (`keyFor`).
#[derive(Debug, Clone, PartialEq)]
pub enum KeyOut {
    /// not this box's: the window, or the key itself, deals with it
    Window,
    /// swallowed — nothing the phone takes
    Swallow,
    /// to the phone; `shown` is what the echo line says ("" for a key
    /// combination)
    Send {
        key: String,
        mods: Mods,
        shown: String,
    },
}

/// `keyFor(e)`.
pub fn key_for(e: &KeyIn) -> KeyOut {
    let k = e.key.as_str();
    if e.composing || SILENT.contains(&k) {
        return KeyOut::Window;
    }
    // the window's pages
    if e.ctrl && k.len() == 1 && k.as_bytes()[0].is_ascii_digit() && k != "0" {
        return KeyOut::Window;
    }
    // Tab leaves the box, as everywhere
    if k == "Tab" && !e.ctrl {
        return KeyOut::Window;
    }
    // Ctrl+V and Shift+Insert are this computer's paste: left alone, the
    // text lands in the box and goes out from there
    if (e.ctrl || e.meta) && !e.alt && k.to_lowercase() == "v" {
        return KeyOut::Window;
    }
    if k == "Insert" && e.shift {
        return KeyOut::Window;
    }
    let mods = Mods {
        shift: e.shift,
        ctrl: e.ctrl,
        alt: e.alt,
        meta: e.meta,
    };
    // … so Ctrl+Tab is how Tab reaches the phone: the next field there
    if k == "Tab" {
        return KeyOut::Send {
            key: k.into(),
            mods: Mods {
                ctrl: false,
                ..mods
            },
            shown: "⇥".into(),
        };
    }
    let named = NAMED.iter().find(|(n, _)| *n == k).map(|(_, s)| *s);
    if named.is_none() && k.chars().count() != 1 {
        // F5, the media keys …
        return KeyOut::Swallow;
    }
    let combo = mods.ctrl || mods.alt || mods.meta;
    let shown = if combo {
        String::new()
    } else {
        named.map_or_else(|| k.to_string(), str::to_string)
    };
    KeyOut::Send {
        key: k.into(),
        mods,
        shown,
    }
}

/// An iced key press as the web names it.
pub fn key_in(
    key: &ewe::iced::keyboard::Key,
    m: ewe::iced::keyboard::Modifiers,
    composing: bool,
) -> KeyIn {
    use ewe::iced::keyboard::Key;
    use ewe::iced::keyboard::key::Named;
    let name = match key {
        Key::Character(c) => c.to_string(),
        Key::Named(Named::Space) => " ".into(),
        Key::Named(Named::Super | Named::Meta | Named::Hyper) => "Meta".into(),
        Key::Named(n) => format!("{n:?}"),
        // a dead key too (winit's `Dead` reaches iced as Unidentified)
        Key::Unidentified => "Unidentified".into(),
    };
    KeyIn {
        key: name,
        shift: m.shift(),
        ctrl: m.control(),
        alt: m.alt(),
        meta: m.logo(),
        composing,
    }
}

/// one packet's worth (kdc.rs, TEXT_MAX)
pub const TEXT_MAX: usize = mobile_core::kdc::TEXT_MAX;
pub const PASTE_MAX: usize = 4000;

/// A piece of a paste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// a run of characters, typed as one piece
    Text(String),
    /// a line break
    Enter,
}

/// Pasted text as what to send, in order (`pasteParts`): runs of text and
/// the Enter key between lines. Tabs become spaces — on the phone Tab
/// leaves the field — and what cannot be typed goes.
pub fn paste_parts(text: &str, max: usize) -> Vec<Part> {
    let clean: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', " ")
        .chars()
        .filter(|ch| *ch == '\n' || !ch.is_control())
        .take(PASTE_MAX)
        .collect();
    let mut out = Vec::new();
    for (i, line) in clean.split('\n').enumerate() {
        if i > 0 {
            out.push(Part::Enter);
        }
        let chars: Vec<char> = line.chars().collect();
        for piece in chars.chunks(max.max(1)) {
            out.push(Part::Text(piece.iter().collect()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a pad with a clock, its hold timer and frames turned by hand
    struct Bench {
        pad: Pad,
        out: Vec<String>,
        touch: bool,
        t: u64,
        /// the hold timer: (token, when)
        timer: Option<(u64, u64)>,
    }

    impl Bench {
        fn new(touch: bool) -> Bench {
            Bench {
                pad: Pad::default(),
                out: Vec::new(),
                touch,
                t: 0,
                timer: None,
            }
        }
        fn emit(&mut self, acts: Vec<Act>) {
            for a in acts {
                self.out.push(match a {
                    Act::Move { dx, dy } => format!("move {dx},{dy}"),
                    Act::Do(w) => w.to_string(),
                });
            }
        }
        fn down(&mut self, x: f64, y: f64, b: u8) {
            if let Some(tok) = self.pad.down(x, y, b) {
                self.timer = Some((tok, self.t + HOLD_MS));
            }
        }
        fn mv(&mut self, x: f64, y: f64) {
            self.pad.moved(x, y);
        }
        fn up(&mut self) {
            let a = self.pad.up(self.touch);
            self.emit(a);
        }
        fn cancel(&mut self) {
            let a = self.pad.cancel(self.touch);
            self.emit(a);
        }
        /// let time pass: the timer fires when due
        fn wait(&mut self, ms: u64) {
            self.t += ms;
            if let Some((tok, at)) = self.timer
                && at <= self.t
            {
                self.timer = None;
                let a = self.pad.hold(tok);
                self.emit(a);
            }
        }
        /// the next animation frame
        fn paint(&mut self) {
            if self.pad.wants_frame() {
                let a = self.pad.flush().into_iter().collect();
                self.emit(a);
            }
        }
    }

    fn mv(dx: f64, dy: f64) -> String {
        format!("move {},{}", dx as i32, dy as i32)
    }

    #[test]
    fn phones_and_tablets_are_touch() {
        assert!(is_touch("phone"));
        assert!(is_touch("tablet"));
        assert!(!is_touch("desktop"));
        assert!(!is_touch("laptop"));
        assert!(!is_touch(""));
    }

    #[test]
    fn a_mouses_buttons_are_the_phones_own_buttons() {
        assert_eq!(button_action(0, true), Some("singleclick"));
        assert_eq!(button_action(1, true), Some("middleclick")); // Home
        assert_eq!(button_action(2, true), Some("backclick"));
        assert_eq!(button_action(3, true), Some("backclick"));
        assert_eq!(button_action(4, true), Some("forwardclick")); // Recent apps
        // another computer keeps a mouse's own meanings
        assert_eq!(button_action(0, false), Some("singleclick"));
        assert_eq!(button_action(2, false), Some("rightclick"));
        assert_eq!(button_action(3, false), None);
        assert_eq!(button_action(9, true), None);
    }

    #[test]
    fn a_short_press_that_stays_put_is_a_tap() {
        let mut b = Bench::new(true);
        b.down(100.0, 100.0, 0);
        b.wait(120);
        b.up();
        assert_eq!(b.out, ["singleclick"]);
        assert_eq!(b.pad.look(), Look::default());
    }

    #[test]
    fn a_drag_moves_the_pointer_and_is_never_a_click() {
        let mut b = Bench::new(true);
        b.down(100.0, 100.0, 0);
        b.mv(110.0, 100.0);
        b.mv(120.0, 104.0);
        assert!(b.out.is_empty(), "moves wait for the frame");
        b.paint();
        assert_eq!(b.out, [mv(20.0 * SPEED, 4.0 * SPEED)]);
        // it went somewhere: no finger down however long it lasts
        b.wait(HOLD_MS + 100);
        b.up();
        assert_eq!(b.out, [mv(20.0 * SPEED, 4.0 * SPEED)]);
    }

    #[test]
    fn movement_that_did_not_reach_a_whole_pixel_is_kept_for_the_next_frame() {
        let mut b = Bench::new(true);
        b.down(0.0, 0.0, 0);
        b.mv(0.2, 0.0); // × 1.5 = 0.3
        b.paint();
        assert!(b.out.is_empty());
        b.mv(0.6, 0.0); // 0.9 so far
        b.paint();
        assert!(b.out.is_empty());
        b.mv(0.8, 0.0); // 1.2
        b.paint();
        assert_eq!(b.out, ["move 1,0"]);
    }

    #[test]
    fn the_move_that_led_to_a_click_goes_out_before_it() {
        let mut b = Bench::new(true);
        b.down(50.0, 50.0, 0);
        b.mv(52.0, 50.0); // inside the slop: still a click
        b.up(); // no frame came in between
        assert_eq!(b.out, ["move 3,0", "singleclick"]);
    }

    #[test]
    fn holding_still_puts_the_finger_down_the_drag_swipes_letting_go_lifts_it() {
        let mut b = Bench::new(true);
        b.down(100.0, 100.0, 0);
        b.wait(HOLD_MS);
        assert_eq!(b.out, ["singlehold"]);
        assert_eq!(
            b.pad.look(),
            Look {
                held: true,
                dragging: true
            }
        );
        b.mv(100.0, 60.0);
        b.paint();
        b.up();
        assert_eq!(
            b.out,
            [
                "singlehold".to_string(),
                mv(0.0, -40.0 * SPEED),
                "singlerelease".to_string()
            ]
        );
        assert!(!b.pad.look().dragging);
    }

    #[test]
    fn a_long_press_that_never_moves_is_finger_down_finger_up_never_a_tap_as_well() {
        let mut b = Bench::new(true);
        b.down(10.0, 10.0, 0);
        b.wait(HOLD_MS + 600);
        b.up();
        assert_eq!(b.out, ["singlehold", "singlerelease"]);
    }

    #[test]
    fn an_unhurried_click_is_still_a_click_right_up_to_the_hold() {
        let mut b = Bench::new(true);
        b.down(10.0, 10.0, 0);
        b.wait(HOLD_MS - 1);
        b.up();
        assert_eq!(b.out, ["singleclick"]);
        // and the hold it nearly became never fires
        b.wait(HOLD_MS);
        assert_eq!(b.out, ["singleclick"]);
    }

    #[test]
    fn a_press_that_is_taken_away_lifts_the_finger_and_clicks_nothing() {
        let mut b = Bench::new(true);
        b.down(10.0, 10.0, 0);
        b.cancel();
        assert!(b.out.is_empty());
        b.down(10.0, 10.0, 0);
        b.wait(HOLD_MS);
        b.cancel(); // the window lost the pointer mid-swipe
        assert_eq!(b.out, ["singlehold", "singlerelease"]);
        // and no timer is left to fire later
        b.wait(HOLD_MS * 2);
        assert_eq!(b.out, ["singlehold", "singlerelease"]);
    }

    #[test]
    fn a_hold_timer_from_an_earlier_press_does_nothing() {
        let mut p = Pad::default();
        let first = p.down(1.0, 1.0, 0).unwrap();
        p.up(true);
        let second = p.down(1.0, 1.0, 0).unwrap();
        assert!(p.hold(first).is_empty());
        assert_eq!(p.hold(second), vec![Act::Do("singlehold")]);
    }

    #[test]
    fn the_other_buttons_click_only_the_main_one_holds() {
        let mut b = Bench::new(true);
        b.down(10.0, 10.0, 2);
        b.wait(50);
        b.up();
        assert_eq!(b.out, ["backclick"]);
        b.down(10.0, 10.0, 2);
        b.wait(HOLD_MS + 50);
        b.up();
        assert_eq!(
            b.out,
            ["backclick", "backclick"],
            "a held right button is no finger: it is Back, late"
        );
        let mut pc = Bench::new(false);
        pc.down(1.0, 1.0, 2);
        pc.up();
        assert_eq!(pc.out, ["rightclick"]);
    }

    #[test]
    fn moves_outside_a_press_are_not_the_pads() {
        let mut b = Bench::new(true);
        b.mv(5.0, 5.0);
        b.paint();
        b.up();
        assert!(b.out.is_empty());
    }

    #[test]
    fn a_wheel_is_measured_in_pixels_whatever_it_reports() {
        assert_eq!(wheel_pixels(0, 0.0, 40.0), (0.0, 40.0));
        assert_eq!(wheel_pixels(1, 0.0, 3.0), (0.0, 120.0));
        assert_eq!(wheel_pixels(2, 0.0, -1.0), (0.0, -800.0));
        // iced: a notch down is one line, negative; WebKitGTK said +111 px
        use ewe::iced::mouse::ScrollDelta;
        assert_eq!(
            wheel_of(ScrollDelta::Lines { x: 0.0, y: -1.0 }),
            (0.0, NOTCH_PX)
        );
        assert_eq!(
            wheel_of(ScrollDelta::Pixels { x: 0.0, y: 30.0 }),
            (0.0, -30.0)
        );
    }

    #[test]
    fn on_a_phone_the_wheel_turns_whole_pages_forward_when_it_goes_down() {
        let mut t = 0.0;
        let mut w = Wheel::default();
        assert!(w.add(0.0, STEP_PX / 2.0, true, t).is_empty());
        assert_eq!(w.add(0.0, STEP_PX / 2.0, true, t), vec![(0.0, PAGE)]);
        assert!(
            PAGE >= 500.0,
            "one message is enough for the phone to turn the page"
        );
        assert!(
            NOTCH_PX >= STEP_PX,
            "one notch of a wheel (111px in WebKitGTK) is one page"
        );
        // the other way starts from nothing
        t += GAP_MS;
        assert_eq!(w.add(0.0, -STEP_PX, true, t), vec![(0.0, -PAGE)]);
        // a wheel that rested forgets its half step
        t += GAP_MS;
        assert!(w.add(0.0, STEP_PX - 1.0, true, t).is_empty());
        t += 1000.0;
        assert!(w.add(0.0, STEP_PX - 1.0, true, t).is_empty());
    }

    #[test]
    fn a_flick_turns_a_few_pages_not_the_whole_list() {
        let mut t = 0.0;
        let mut w = Wheel::default();
        let mut pages = 0;
        // a touchpad flick: 3000px of travel in half a second
        for _ in 0..100 {
            pages += w.add(0.0, 30.0, true, t).len();
            t += 5.0;
        }
        assert_eq!(pages, (500.0 / GAP_MS).ceil() as usize);
        // still going when the gap is over: the next page comes at once
        t += GAP_MS;
        assert_eq!(w.add(0.0, 1.0, true, t).len(), 1);
        // one notch at a time, unhurried: a page each
        t += 1000.0;
        assert_eq!(w.add(0.0, 111.0, true, t).len(), 1);
        t += GAP_MS;
        assert_eq!(w.add(0.0, 111.0, true, t).len(), 1);
    }

    #[test]
    fn another_computer_gets_the_wheels_own_travel() {
        let mut w = Wheel::default();
        assert_eq!(w.add(0.0, 120.0, false, 0.0), vec![(0.0, -30.0)]);
        assert!(w.add(0.0, 0.0, false, 0.0).is_empty());
    }

    fn key(k: &str) -> KeyOut {
        key_for(&KeyIn {
            key: k.into(),
            ..KeyIn::default()
        })
    }
    fn key_with(k: &str, f: impl FnOnce(&mut KeyIn)) -> KeyOut {
        let mut e = KeyIn {
            key: k.into(),
            ..KeyIn::default()
        };
        f(&mut e);
        key_for(&e)
    }
    fn sent(o: KeyOut) -> (String, Mods, String) {
        match o {
            KeyOut::Send { key, mods, shown } => (key, mods, shown),
            other => panic!("not sent: {other:?}"),
        }
    }

    #[test]
    fn letters_and_named_keys_go_to_the_phone() {
        assert_eq!(
            key("a"),
            KeyOut::Send {
                key: "a".into(),
                mods: Mods::default(),
                shown: "a".into()
            }
        );
        assert!(sent(key_with("A", |e| e.shift = true)).1.shift);
        assert_eq!(sent(key("ქ")).2, "ქ");
        // one character, however many code units
        assert!(matches!(key("😀"), KeyOut::Send { .. }));
        assert_eq!(sent(key("Enter")).2, "⏎");
        assert_eq!(sent(key("Backspace")).2, "⌫");
        assert!(matches!(key("ArrowLeft"), KeyOut::Send { .. }));
    }

    #[test]
    fn a_combination_is_sent_but_not_echoed_as_text() {
        let (_, mods, shown) = sent(key_with("c", |e| e.ctrl = true));
        assert!(mods.ctrl);
        assert_eq!(shown, "");
    }

    #[test]
    fn what_belongs_to_the_window_stays_the_windows() {
        assert_eq!(key("Shift"), KeyOut::Window);
        assert_eq!(key("Dead"), KeyOut::Window);
        assert_eq!(key_with("a", |e| e.composing = true), KeyOut::Window);
        assert_eq!(key_with("3", |e| e.ctrl = true), KeyOut::Window); // the pages
        assert_eq!(key("Tab"), KeyOut::Window); // leaves the box
        assert_eq!(key_with("v", |e| e.ctrl = true), KeyOut::Window); // this computer's paste
        assert_eq!(
            key_with("V", |e| {
                e.ctrl = true;
                e.shift = true;
            }),
            KeyOut::Window
        );
        assert_eq!(key_with("Insert", |e| e.shift = true), KeyOut::Window);
        assert_eq!(key("Insert"), KeyOut::Swallow);
    }

    #[test]
    fn ctrl_tab_is_the_phones_tab() {
        let (k, mods, _) = sent(key_with("Tab", |e| e.ctrl = true));
        assert_eq!(k, "Tab");
        assert!(!mods.ctrl);
        let (_, mods, _) = sent(key_with("Tab", |e| {
            e.ctrl = true;
            e.shift = true;
        }));
        assert!(mods.shift);
    }

    #[test]
    fn keys_the_phone_has_no_use_for_are_swallowed_not_sent() {
        assert_eq!(key("F5"), KeyOut::Swallow);
        assert_eq!(key("AudioVolumeUp"), KeyOut::Swallow);
    }

    #[test]
    fn iceds_keys_are_named_as_the_web_names_them() {
        use ewe::iced::keyboard::key::Named;
        use ewe::iced::keyboard::{Key, Modifiers};
        let named = |n: Named| key_in(&Key::Named(n), Modifiers::empty(), false).key;
        assert_eq!(named(Named::ArrowLeft), "ArrowLeft");
        assert_eq!(named(Named::Enter), "Enter");
        assert_eq!(named(Named::PageDown), "PageDown");
        assert_eq!(named(Named::F5), "F5");
        assert_eq!(named(Named::AudioVolumeUp), "AudioVolumeUp");
        assert_eq!(named(Named::Space), " ");
        assert_eq!(named(Named::Super), "Meta");
        assert_eq!(named(Named::Shift), "Shift");
        assert_eq!(named(Named::Insert), "Insert");
        let k = key_in(&Key::Character("A".into()), Modifiers::SHIFT, false);
        assert_eq!((k.key.as_str(), k.shift), ("A", true));
        let k = key_in(&Key::Character("c".into()), Modifiers::CTRL, false);
        assert!(k.ctrl);
    }

    #[test]
    fn a_paste_is_runs_of_text_and_enter_keys() {
        let t = |s: &str| Part::Text(s.into());
        assert_eq!(paste_parts("hello", TEXT_MAX), vec![t("hello")]);
        assert_eq!(
            paste_parts("a\r\nb\rc\n", TEXT_MAX),
            vec![
                t("a"),
                Part::Enter,
                t("b"),
                Part::Enter,
                t("c"),
                Part::Enter
            ]
        );
        assert_eq!(
            paste_parts("\n\n", TEXT_MAX),
            vec![Part::Enter, Part::Enter]
        );
        assert_eq!(paste_parts("a\tb\u{7}c", TEXT_MAX), vec![t("a bc")]);
        assert!(paste_parts("", TEXT_MAX).is_empty());
    }

    #[test]
    fn a_long_paste_is_cut_into_packets_never_through_a_character() {
        let parts = paste_parts(&"😀".repeat(TEXT_MAX + 5), TEXT_MAX);
        assert_eq!(parts.len(), 2);
        match &parts[0] {
            Part::Text(s) => assert_eq!(s.chars().count(), TEXT_MAX),
            p => panic!("{p:?}"),
        }
        assert_eq!(parts[1], Part::Text("😀".repeat(5)));
        let all = paste_parts(&"x".repeat(PASTE_MAX + 100), TEXT_MAX);
        let n: usize = all
            .iter()
            .map(|p| match p {
                Part::Text(s) => s.chars().count(),
                Part::Enter => 0,
            })
            .sum();
        assert_eq!(n, PASTE_MAX);
    }
}
