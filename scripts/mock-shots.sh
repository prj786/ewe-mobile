#!/usr/bin/env bash
# Every page and state of ewe Mobile (feat/feature-rich, the page in src/), as
# the dev mock (src/lib/devmock.js, index.html?mock=1) shows it, screenshotted
# in both themes at the window's size (1040×700, src-tauri/src/lib.rs) plus
# narrow windows: below 720 px of window the rail is icons only, and the two
# split pages (Messages, Contacts) show one pane at a time below 640 px of
# PANE — a window under 836 px with the full rail, under 688 px with the icon
# rail. Hence 820 (one pane, full rail), 700 (icon rail, two panes) and 560
# (icon rail, one pane). Hyprland has no rule for this window: it tiles at
# whatever size its tile has. These are the reference shots: the libewe app's
# `--shot=<scene>` of the same scene is compared with them side by side
# (scripts/side.py).
#
#   scripts/mock-shots.sh <out-dir> [dark|light …]
#   scripts/mock-shots.sh --list            the scene list as Markdown (scripts/scenes.md)
#
# Files: <out-dir>/<scene>-<theme>.png and <out-dir>/shots.log (one JSON line
# per shot: settled = the page stopped changing in time). Every scene says
# what must be on the page (`expect`); a shot whose state did not come is
# taken once more in a fresh session, and the run fails if it still did not.
#
# MOCK_SCENES="phone messages-thread" shoots only those scenes (and adds to
# shots.log instead of starting it again). MOCK_STILL_FOR (seconds, default
# 2) is how long a page must not change before its shot; MOCK_SHOT_DEBUG=1
# logs each change it waited out (.cage-<theme>-<pass>.log). MOCK_PORT
# (default 5196) is the Vite dev server's port: one already listening there
# is used as it is, else one is started for the run
# (scripts/vite.mock.config.js: no file watching, no HMR) and stopped after
# it. The themes are shot side by side (one cage each); MOCK_SERIAL=1 shoots
# them one after the other.
#
# .dev-mock/ (git-ignored) is made the first time (MOCK_REFRESH=1 makes it
# again): what the page's `theme_tokens` command answers — `ewe-theme show
# ewe` for Ewe Dark and Ewe Light, and the same two with every accessibility
# mode on, from a throwaway XDG_CONFIG_HOME — out of the ewe checkout next to
# this repo (EWE_DIR names another). (`ewe-theme build --json` writes the
# tokens FILE the libewe app reads — no css_vars, which the page needs; see
# "Shots (the recipe)" in docs/MOBILE-LIBEWE.md.)
#
# Needs: `npm ci` (Vite), cage, grim, dbus-run-session, python3 with GTK 3 +
# WebKit2 4.1 (gi) and PIL. Nothing appears on the screen: every theme is one
# headless cage session with its own session bus, a private runtime dir and a
# throwaway HOME (env -i: no HYPRLAND_INSTANCE_SIGNATURE, no WAYLAND_DISPLAY),
# the clock is held (2026-12-13 10:30:00, Asia/Tbilisi) and the page is the
# mock — no Tauri, no KDE Connect, no adb, no phone; nothing installed, read
# or changed anywhere. scripts/mock-shot.py is the shooter; its header says
# when a shot is taken.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD

# ── the scenes ──────────────────────────────────────────────────────────────
# scene <name> <query> <page> <description> [js snippet …]
#   query: the dev mock's parameters (devmock.js header: scene=, thread=,
#          adb=, clip=, stock=1, mirror=1, keyboard=1, deaf=1, nosshfs=1,
#          call=1, slow=<command>; `still` and the scheme are added, and
#          scheme=a11y is that theme with every accessibility mode on);
#   page:  the page id the shot is of (- for none): it is opened through the
#          URL's #<id>, the shot expects its rail item selected, and opens it
#          again while it is not;
#   js:    run in order once the page is ready, 0.6 s apart; a snippet that
#          returns a Promise is awaited. The helpers on window.__shot
#          (mock-shot.py): on/nav (the rail), click, clickText, find, text,
#          type, key, scrollEnd, scrollTo, mock/wrap/fail (the mock's
#          answers), emit (a daemon event), st (the page's state module),
#          toast, freeze (timers of one length).
# pre <name> <js>: run at document start, before the page boots (a mock
#   answer the boot already needs, a timer frozen from the start).
# expect <name> <js expression>: what must be true before the shot.
# narrow <name> <width> [height]: the same scene in a window that size,
#   named <name>-w<width> (height 700, or the one given).
names=() queries=() pages=() descs=() scripts=() widths=() heights=()
declare -A expects=() pres=() index=()
scene() {
  local n=$1 q=$2 p=$3 d=$4; shift 4
  index[$n]=${#names[@]}
  names+=("$n") queries+=("$q") pages+=("$p") descs+=("$d") widths+=(1040) heights+=(700)
  local js=""; for s in "$@"; do js+="$s"$'\x1f'; done
  scripts+=("$js")
}
pre() { pres[$1]+="$2"$'\x1f'; }
expect() { expects[$1]=$2; }
narrow() {
  local n=$1 w=$2 h=${3:-700} i=${index[$1]}
  local name="$n-w$w"
  index[$name]=${#names[@]}
  names+=("$name") queries+=("${queries[$i]}") pages+=("${pages[$i]}") scripts+=("${scripts[$i]}")
  descs+=("\`$n\` in a ${w}×${h} window") widths+=("$w") heights+=("$h")
  [ -z "${expects[$n]:-}" ] || expects[$name]=${expects[$n]}
  [ -z "${pres[$n]:-}" ] || pres[$name]=${pres[$n]}
}
P=.ewe-appwin__pane
has() { echo "__shot.text('$1', /$2/)"; }                 # an element of $1 says $2
in_pane() { has "$P" "$1"; }
empty() { has "$P .ewe-empty__title" "$1"; }              # the Empty state's title
toasted() { has ".ewe-toast__text" "$1"; }
click() { echo "__shot.clickText('$1', /$2/)"; }          # click by text
btn() { echo "__shot.clickText('$P button', /$1/)"; }     # click a button in the pane, by its words
hasbtn() { has "$P button" "$1"; }                         # … only look (for expect: it never clicks)
hang() { echo "__shot.mock('$1', () => __shot.HANG)"; }   # never answers
fails() { echo "__shot.mock('$1', () => __shot.fail('$2'))"; }
st() { echo "__shot.st().then((st) => { $1; return true; })"; }
end='__shot.scrollEnd()'
pid=mock_pixel   # the mock's phone
plugin_off() { echo "window.__EWE_MOBILE_MOCK__.invoke('set_plugin', { device: '$pid', plugin: '$1', enabled: false })"; }
# a long text that is two SMS (GSM-7, 160 + rest)
long_sms="I'm at the gate now but the code doesn't open it. Is it 4812 or 4821? I'll wait by the blue car for a few minutes, then walk round to the back and try that door."
# the composer: type, then Enter
compose() { local t=${1//\'/\\\'}; echo "__shot.type('$P .composer textarea', '$t')"; }
send_enter="__shot.key('$P .composer textarea', 'Enter')"
# the headless cage has no keyboard device, so its window is never active and
# an element's focus() fires no `focus` event: the box's own handler (typing)
# gets one dispatched by hand
focus_keys="(() => { const el = document.querySelector('$P .keys__input'); el.focus(); el.dispatchEvent(new FocusEvent('focus')); return true; })()"

# ── the window: start, the daemon, calls, toasts ──
scene boot-starting "" - "Before KDE Connect answers: the spinner and “Connecting to the phone link…”"
pre boot-starting "$(hang status)"
expect boot-starting "$(has "$P .center__text" 'Connecting to the phone link')"
scene boot-failed "" - "The session bus refused: “Couldn’t reach this computer’s session”, the error, Try again"
pre boot-failed "$(fails status 'no session bus: I/O error: No such file or directory (os error 2)')"
expect boot-failed "$(empty 'reach this computer.s session')"
scene not-installed "" - "KDE Connect isn’t installed (install it with Komble)"
pre not-installed "__shot.wrap('status', (r) => ({ ...r, installed: false, running: false }))"
expect not-installed "$(empty 'KDE Connect isn.t installed')"
scene not-running "" - "The daemon isn’t running and did not start: “The phone link isn’t running” + Start it (after the boot's 4 s of looking)"
pre not-running "__shot.wrap('status', (r) => ({ ...r, running: false }))"
pre not-running "__shot.mock('daemon_start', () => false)"
expect not-running "$(empty 'phone link isn.t running')"
scene call "call=1&clip=granted" phone "An incoming call: the info banner “Incoming call · Nino Abashidze” above the Phone page"
expect call "$(has "$P .ewe-alert--banner .ewe-alert__title" 'Incoming call')"
scene call-talking "clip=granted" phone "On a call: the banner “On a call · Giorgi Lomidze”" \
  "__shot.emit({ kind: 'call', device: '$pid', event: 'talking', number: '+1 202 555 0102', name: '' })"
expect call-talking "$(has "$P .ewe-alert--banner .ewe-alert__title" 'On a call')"
scene missed-call "clip=granted" phone "A missed call: the warning toast “Missed call from **Nino Abashidze**”" \
  "__shot.emit({ kind: 'call', device: '$pid', event: 'missedCall', number: '+12025550101', name: '' })"
expect missed-call "$(toasted 'Missed call from')"

# ── Phone ──
scene phone "clip=granted" phone "Phone: Pixel 9 connected (LTE, 64 %), Do (five actions), Clipboard both ways (both on), Playing on the phone, the first messages and notifications"
expect phone "$(has .hero__name 'Pixel 9') && $(has "$P .ewe-row__title" 'Suliko') && document.querySelectorAll('$P .tile').length === 5"
scene phone-end "clip=granted" phone "Phone scrolled to its end: Messages and Notifications side by side" "$end"
expect phone-end "$(in_pane 'Show all') && $(in_pane 'Charging slowly|Dentist|Mail')"
scene phone-away "scene=away&adb=seen&clip=granted" phone "The phone is out of reach: the banner with Look again, “Not in reach”, no actions, the clipboard as last allowed, “Shows when the phone is in reach.”"
expect phone-away "$(has "$P .ewe-alert--banner" 'isn.t in reach') && $(in_pane 'Shows when the phone is in reach')"
scene phone-clip-allowed "clip=missing" phone "The link is up and phone → here was missing: allowed on the way, the success toast (“If the phone asks …, tap Allow.”)"
expect phone-clip-allowed "$(toasted 'pastes here')"
scene phone-clip-nolink "adb=seen&clip=missing" phone "Phone → here not allowed and no debugging link: the explanation and “Screen link”"
expect phone-clip-nolink "$(in_pane 'Switch on the screen link once') && $(hasbtn 'Screen link')"
scene phone-clip-noapp "clip=noapp" phone "The phone runs the stock KDE Connect app: “Needs ewe Mobile for Android on the phone”"
expect phone-clip-noapp "$(in_pane 'Needs ewe Mobile for Android')"
scene phone-clip-error "clip=drop" phone "The debugging link dropped while it was looked at: the error and Try again"
expect phone-clip-error "$(in_pane 'debugging link dropped')"
scene phone-clip-looking "clip=granted" phone "Phone → here being looked at: “Looking…” and a spinner"
pre phone-clip-looking "$(hang clipboard_state)"
expect phone-clip-looking "$(in_pane 'Looking…') && document.querySelector('$P .ewe-row__trail .ewe-spinner')"
scene phone-clip-off "clip=granted" phone "Here → phone switched off: “Off: what you copy here stays here…”, the switch off"
pre phone-clip-off "__shot.wrap('clipboard_state', (r) => ({ ...r, pcToPhone: { ...r.pcToPhone, on: false } }))"
expect phone-clip-off "$(in_pane 'Off: what you copy here stays here')"
scene phone-clip-disabled "clip=granted" phone "The clipboard switched off for this phone under Devices: both rows dimmed with a Devices button, no Send clipboard tile" "$(plugin_off clipboard)"
expect phone-clip-disabled "$(in_pane 'switched off for this phone under Devices') && document.querySelectorAll('$P .tile').length === 4"
scene phone-reading "clip=granted" phone "Phone while messages and notifications are being read: “Reading messages…”, “Reading notifications…”"
pre phone-reading "$(hang conversations)"
pre phone-reading "$(hang notifications)"
expect phone-reading "$(in_pane 'Reading messages') && $(in_pane 'Reading notifications')"
scene phone-empty "scene=empty&clip=granted" phone "A phone with nothing on it: no player, “No messages on the phone.” (after the 4 s the daemon gets), “Nothing waiting on the phone.”"
expect phone-empty "$(in_pane 'No messages on the phone') && $(in_pane 'Nothing waiting on the phone')"
scene phone-battery-low "clip=granted" phone "The battery at 9 %, not charging: the meter in danger"
pre phone-battery-low "__shot.wrap('devices', (r) => r.map((d) => ({ ...d, battery: { charge: 9, charging: false } })))"
expect phone-battery-low "document.querySelector('$P .hero__battery.ewe-meter--danger')"
scene phone-battery-warning "clip=granted" phone "The battery at 18 %, not charging: the meter in warning"
pre phone-battery-warning "__shot.wrap('devices', (r) => r.map((d) => ({ ...d, battery: { charge: 18, charging: false } })))"
expect phone-battery-warning "document.querySelector('$P .hero__battery.ewe-meter--warning')"
scene phone-charging "clip=granted" phone "The battery charging (64 %): “Charging”, the charging glyph, “Connected · 64% charging” in the rail"
pre phone-charging "__shot.wrap('devices', (r) => r.map((d) => ({ ...d, battery: { charge: 64, charging: true } })))"
expect phone-charging "$(has "$P .hero__battery" 'Charging') && $(has .plate__state 'charging')"
scene phone-tablet "scene=two&clip=granted" phone "Two devices, the tablet (Galaxy Tab S9, 91 % charging) in use: no signal, no Messages, its own actions" "$(st "st.selectDevice('mock_tab')")"
expect phone-tablet "$(has .hero__name 'Galaxy Tab S9')"
scene phone-ping "clip=granted" phone "Ping: the success toast “Ping sent to **Pixel 9**”" "$(click "$P .tile" 'Ping')"
expect phone-ping "$(toasted 'Ping sent to')"
scene phone-ring-error "clip=granted" phone "Ring it failed: the danger toast with the daemon's words" "$(click "$P .tile" 'Ring it')"
pre phone-ring-error "$(fails act 'The phone didn’t answer.')"
expect phone-ring-error "document.querySelector('.ewe-toast--danger') && $(toasted 'didn.t answer')"
scene phone-browse-connecting "clip=granted" phone "Browse its files while the storage mounts: the tile disabled, “Connecting…”" "$(click "$P .tile" 'Browse its files')"
pre phone-browse-connecting "$(hang storage_open)"
expect phone-browse-connecting "$(has "$P .tile__desc" 'Connecting')"
scene phone-a11y "scheme=a11y&clip=granted" phone "Phone with every accessibility mode on (Increase contrast, Reduce transparency, text 130 %, Reduce motion): the window in ewe-theme's tokens for them"
expect phone-a11y "$(has .hero__name 'Pixel 9')"

# ── Messages ──
scene messages "" messages "Messages: six conversations (the newest unread: bold, a dot), none open: “Choose a conversation” + New message"
expect messages "document.querySelectorAll('$P .thread').length === 6 && $(empty 'Choose a conversation')"
scene messages-thread "thread=1" messages "A conversation open (Nino Abashidze): bubbles by day, a picture, a link, the composer focused"
expect messages-thread "$(has "$P .convhead__name" 'Nino Abashidze') && document.querySelectorAll('$P .bubble').length >= 9"
scene messages-thread-top "thread=1" messages "The same conversation scrolled to its start (three days ago: the lake)" "document.querySelector('$P .conv').scrollTop = 0"
expect messages-thread-top "$(has "$P .convhead__name" 'Nino Abashidze') && document.querySelector('$P .conv').scrollTop === 0"
scene messages-earlier "thread=1" messages "The conversation's start when the phone may have older ones: “Show earlier messages”" \
  "$(st "st.app.asked[1] = st.app.messages[1].length")" "document.querySelector('$P .conv').scrollTop = 0"
expect messages-earlier "$(has "$P .conv__more" 'Show earlier messages')"
scene messages-group "thread=4" messages "A group conversation (two people, Georgian text): “2 people”, each sender's name over their turn"
expect messages-group "$(has "$P .convhead__sub" '2 people') && document.querySelector('$P .msg__who')"
scene messages-unknown "thread=5" messages "A conversation with a number nobody owns: “Not in your contacts”, Call and Copy number"
expect messages-unknown "$(has "$P .convhead__sub" 'Not in your contacts')"
scene messages-sender "thread=3" messages "A conversation with a named sender (MyBank): no number, so no Call or Copy"
expect messages-sender "$(has "$P .convhead__name" 'MyBank')"
scene messages-loading "thread=2" messages "A conversation the phone is still sending: “Getting messages from the phone…”"
pre messages-loading "__shot.mock('conversation_load', () => null)"
pre messages-loading "__shot.freeze(8000)"
expect messages-loading "$(has "$P .conv__note" 'Getting messages from the phone')"
scene messages-composer-long "thread=1" messages "The composer with a long text (two SMS): it grows, “Sends as 2 messages”" "$(compose "$long_sms")"
expect messages-composer-long "$(has "$P .composer__count" 'Sends as 2 messages')"
scene messages-sending "thread=2" messages "A message just sent: its bubble “Sending…” until the phone reports it" "$(compose 'Thanks, paid.')" "$send_enter"
pre messages-sending "__shot.mock('send_message', () => null)"
pre messages-sending "__shot.freeze(30000)"
expect messages-sending "document.querySelector('$P .bubble--pending') && $(has "$P .msg__meta" 'Sending')"
scene messages-unconfirmed "thread=2" messages "A sent message the phone never reported: “Handed to the phone · not confirmed yet” + Hide" \
  "$(compose 'Thanks, paid.')" "$send_enter" "$(st "st.app.pending[0].state = 'unconfirmed'")"
pre messages-unconfirmed "__shot.mock('send_message', () => null)"
pre messages-unconfirmed "__shot.freeze(30000)"
expect messages-unconfirmed "$(has "$P .msg__meta" 'not confirmed yet')"
scene messages-failed "thread=2" messages "A message the phone refused: “Not sent: The phone didn’t answer.” + Try again, Discard" \
  "$(compose 'Sorry, the payment failed. Trying again tomorrow.')" "$send_enter"
expect messages-failed "document.querySelector('$P .bubble--failed') && $(has "$P .msg__meta" 'Not sent')"
scene messages-new "" messages "New message: the picker over the window, every contact's numbers" "__shot.click('$P .listhead button[aria-label=\"New message\"]')"
expect messages-new "document.querySelector('.picker') && document.querySelectorAll('.picker .picker__row').length >= 10"
scene messages-new-search "" messages "New message with “el” typed: the matching contacts" "__shot.click('$P .listhead button[aria-label=\"New message\"]')" "__shot.type('.picker input', 'el')"
expect messages-new-search "document.querySelector('.picker') && document.querySelectorAll('.picker .picker__row').length >= 2 && document.querySelectorAll('.picker .picker__row').length < 10"
scene messages-new-number "" messages "New message with a new number typed: “Send to this number” first" "__shot.click('$P .listhead button[aria-label=\"New message\"]')" "__shot.type('.picker input', '+1 202 555 0199')"
expect messages-new-number "$(has '.picker .ewe-row__desc' 'Send to this number')"
scene messages-new-none "" messages "New message with a name nobody has: “Nobody by that name…”" "__shot.click('$P .listhead button[aria-label=\"New message\"]')" "__shot.type('.picker input', 'zzq')"
expect messages-new-none "$(has '.picker .picker__none' 'Nobody by that name')"
scene messages-compose "" messages "A new message to a new number (not a thread yet): “This is the start of your conversation with +1 202 555 0199.”" \
  "__shot.click('$P .listhead button[aria-label=\"New message\"]')" "__shot.type('.picker input', '+1 202 555 0199')" "__shot.key('.picker input', 'Enter')"
expect messages-compose "$(has "$P .conv__note" 'start of your conversation')"
scene messages-search "" messages "Searching the conversations (“giorgi”): one left" "__shot.type('$P .listhead__search input', 'giorgi')"
expect messages-search "document.querySelectorAll('$P .thread').length === 1"
scene messages-search-none "" messages "A search that finds no conversation: “No conversation matches “zzq”.”" "__shot.type('$P .listhead__search input', 'zzq')"
expect messages-search-none "$(has "$P .listnote" 'No conversation matches')"
scene messages-empty "scene=empty" messages "No messages on the phone: “No messages yet” (after the daemon's 4 s)"
expect messages-empty "$(empty 'No messages yet')"
scene messages-reading "" messages "The phone's messages being read: “Reading messages…”"
pre messages-reading "$(hang conversations)"
expect messages-reading "$(has "$P .listnote" 'Reading messages')"
scene messages-away "scene=away" messages "The phone out of reach: the banner, “Nothing read yet”, New message disabled"
expect messages-away "$(empty 'Nothing read yet')"

# ── Contacts ──
scene contacts "" contacts "Contacts: ten people under their letters (Georgian last), “Choose a contact”, “10 contacts”"
expect contacts "document.querySelectorAll('$P .thread--one').length === 10 && $(empty 'Choose a contact')"
scene contacts-person "" contacts "A contact open (Nino Abashidze): photo, Message / Call on the phone, two numbers, an email" "$(click "$P .thread--one" 'Nino Abashidze')"
expect contacts-person "$(has "$P .person__name" 'Nino Abashidze')"
scene contacts-person-org "" contacts "A contact with no photo, a company and a note (Giorgi Lomidze)" "$(click "$P .thread--one" 'Giorgi Lomidze')"
expect contacts-person-org "$(has "$P .person__org" 'Lomidze Studio') && $(has "$P .person__note" 'after six')"
scene contacts-search "" contacts "Searching the contacts (“el”)" "__shot.type('$P .listhead__search input', 'el')"
expect contacts-search "document.querySelectorAll('$P .thread--one').length >= 2 && document.querySelectorAll('$P .thread--one').length < 10"
scene contacts-search-none "" contacts "A search that finds nobody: “Nobody matches “zzq”.”" "__shot.type('$P .listhead__search input', 'zzq')"
expect contacts-search-none "$(has "$P .listnote" 'Nobody matches')"
scene contacts-empty "scene=empty" contacts "No contacts shared: “No contacts yet” + Ask the phone"
expect contacts-empty "$(empty 'No contacts yet')"
scene contacts-reading "" contacts "The address book being read: “Reading contacts…”"
pre contacts-reading "$(hang contacts)"
expect contacts-reading "$(has "$P .listnote" 'Reading contacts')"
scene contacts-away "scene=away" contacts "Out of reach: the book is still here (it is on disk), the banner, Message and Call disabled" "$(click "$P .thread--one" 'Nino Abashidze')"
expect contacts-away "$(has "$P .person__name" 'Nino Abashidze') && $(has "$P .ewe-alert--banner" 'isn.t in reach')"
scene contacts-sync "" contacts "Ask the phone for its contacts again: the toast “Asked the phone for its contacts”" "__shot.click('$P .listhead button')"
expect contacts-sync "$(toasted 'Asked the phone for its contacts')"

# ── Notifications ──
scene notifications "" notifications "Notifications by app (Signal ×2, Calendar, Mail), Dismiss 4 on the phone, “2 silent notifications” folded"
expect notifications "document.querySelectorAll('$P .note-row').length === 4 && $(hasbtn 'Dismiss 4 on the phone')"
scene notifications-silent "" notifications "The silent ones unfolded (Weather, System)" "__shot.click('$P .quiet-toggle')"
expect notifications-silent "document.querySelectorAll('$P .note-row').length === 6"
scene notifications-reply "" notifications "Answering a chat message: the reply field under it, text typed" \
  "__shot.click('$P button[aria-label=\"Reply to Elene Beridze\"]')" "__shot.type('$P .note-row__reply input', 'Yes, saw it. Tuesday works.')"
expect notifications-reply "document.querySelector('$P .note-row__reply input')?.value.length > 0"
scene notifications-replied "" notifications "The reply sent: the toast “Reply sent to **Elene Beridze**”" \
  "__shot.click('$P button[aria-label=\"Reply to Elene Beridze\"]')" "__shot.type('$P .note-row__reply input', 'Yes, saw it. Tuesday works.')" \
  "__shot.click('$P .note-row__reply button[type=submit]')"
expect notifications-replied "$(toasted 'Reply sent to')"
scene notifications-empty "scene=empty" notifications "Nothing on the phone: “Nothing waiting”"
expect notifications-empty "$(empty 'Nothing waiting')"
scene notifications-reading "" notifications "Being read: “Reading notifications…”"
pre notifications-reading "$(hang notifications)"
expect notifications-reading "$(has "$P .listnote" 'Reading notifications')"
scene notifications-away "scene=away" notifications "Out of reach: “Nothing read yet”"
expect notifications-away "$(empty 'Nothing read yet')"
scene notifications-off "clip=granted" - "A page whose feature is switched off for this phone (Notifications, under Devices): gone from the rail, “Notifications is turned off for Pixel 9” + Open Devices — the same for every page that needs a feature" \
  "__shot.nav('notifications')" "$(plugin_off notifications)"
expect notifications-off "$(empty 'Notifications is turned off for Pixel 9')"

# ── Media (the clock is held, so the position reads 1:04 of 3:21) ──
scene media "" media "Media: Suliko by Trio Mandili playing in Spotify, the cover, the position, volume 56 %, the players Spotify / YouTube, Watch here (the debugging link is up)"
expect media "$(has "$P .player__title" 'Suliko') && $(hasbtn 'Watch here')"
scene media-paused "" media "Paused: the Play button"
pre media-paused "__shot.wrap('media', (r) => ({ ...r, playing: false }))"
expect media-paused "document.querySelector('$P button[aria-label=\"Play\"]')"
scene media-youtube "" media "YouTube chosen: “How sheep are sheared”, no cover (the disc), Watch here (YouTube needs no link)" "$(click "$P .ewe-seg__item" 'YouTube')"
expect media-youtube "$(has "$P .player__title" 'How sheep are sheared')"
scene media-one-player "" media "One player on the phone: “Playing in Spotify” instead of the choice"
pre media-one-player "__shot.wrap('media', (r) => ({ ...r, players: ['Spotify'] }))"
expect media-one-player "$(has "$P .player__source" 'Playing in Spotify')"
scene media-nolink "adb=seen" media "Spotify without the debugging link: no Watch here"
expect media-nolink "$(has "$P .player__title" 'Suliko') && !$(hasbtn 'Watch here')"
scene media-watch-finding "" media "Watch here on a YouTube video, while it is looked for: “Finding the video…”" "$(click "$P .ewe-seg__item" 'YouTube')" "$(btn 'Watch here')"
pre media-watch-finding "$(hang watch_here)"
expect media-watch-finding "$(in_pane 'Finding the video')"
scene media-watch-opening "" media "Watch here on Spotify, while the screen opens: “Opening the screen…”" "$(btn 'Watch here')"
pre media-watch-opening "$(hang watch_here)"
expect media-watch-opening "$(in_pane 'Opening the screen')"
scene media-watch-web "" media "Watch here moved the YouTube video: “**How sheep are sheared** is playing here. Paused on Pixel 9.”" "$(click "$P .ewe-seg__item" 'YouTube')" "$(btn 'Watch here')"
expect media-watch-web "$(toasted 'is playing here')"
scene media-watch-screen "" media "Watch here on Spotify opened the screen: “Showing **Pixel 9**’s screen here, with its sound”" "$(btn 'Watch here')"
expect media-watch-screen "$(toasted 'screen here, with its sound')"
scene media-nothing "scene=empty" media "Nothing playing: “Nothing is playing on Pixel 9”"
expect media-nothing "$(empty 'Nothing is playing on Pixel 9')"
scene media-away "scene=away" media "Out of reach: “Nothing read yet”"
expect media-away "$(empty 'Nothing read yet')"

# ── Files ──
scene files "" files "Files: Send to the phone (the drop zone, a text or link line), the phone's storage (Open), Received (a picture the phone sent)"
expect files "$(has "$P .ewe-row__title" 'IMG_2041.jpg')"
scene files-text "" files "A line of text typed: “Send to its clipboard”" "__shot.type('$P .sendline input', 'Shopping list: bread, cheese, tomatoes')"
expect files-text "$(hasbtn 'Send to its clipboard') && !document.querySelector('$P .sendline button').disabled"
scene files-link "" files "A link typed: the link glyph, “Open on the phone”" "__shot.type('$P .sendline input', 'https://example.org/lake/album')"
expect files-link "$(hasbtn 'Open on the phone')"
scene files-text-sent "" files "The text sent: the toast “Text sent to the phone’s clipboard”" \
  "__shot.type('$P .sendline input', 'Shopping list: bread, cheese, tomatoes')" "__shot.click('$P .sendline button[type=submit]')"
expect files-text-sent "$(toasted 'Text sent to the phone')"
scene files-sent "" files "Two files chosen and sent: the toast “Sending 2 files to the phone…”" "__shot.click('$P .dropzone')"
expect files-sent "$(toasted 'Sending 2 files')"
scene files-connecting "" files "The storage mounting: “Connecting to the phone…”, Open with a spinner" "$(btn '^\s*Open\s*$')"
pre files-connecting "$(hang storage_open)"
expect files-connecting "$(in_pane 'Connecting to the phone')"
scene files-mounted "" files "The storage mounted: “Connected. It shows in ewe Files like any folder.” + Disconnect"
pre files-mounted "__shot.wrap('storage_state', (r) => ({ ...r, mounted: true }))"
expect files-mounted "$(in_pane 'Connected. It shows in ewe Files') && $(hasbtn 'Disconnect')"
scene files-open-error "" files "Mounting failed: the danger toast with the daemon's reason" "$(btn '^\s*Open\s*$')"
pre files-open-error "$(fails storage_open 'Couldn’t open the phone’s storage. Unlock the phone and allow file access in KDE Connect.')"
expect files-open-error "document.querySelector('.ewe-toast--danger') && $(toasted 'storage')"
scene files-nosshfs "nosshfs=1" files "sshfs missing: the warning “Browsing needs sshfs”, Open disabled"
expect files-nosshfs "$(in_pane 'Browsing needs sshfs')"
scene files-empty "scene=empty" files "Nothing received yet (the empty Received)"
expect files-empty "$(empty 'Nothing received yet')"
scene files-away "scene=away" files "Out of reach: the banner, sending and Open disabled"
expect files-away "$(has "$P .ewe-alert--banner" 'isn.t in reach') && document.querySelector('$P .dropzone').disabled"

# ── Screen (the debugging link; adb=connected unless said) ──
scene screen "clip=granted" screen "Screen with the link up: Mirror screen, the options (screen off, sound here, Quick response, stay awake, quality), the four steps done, the clipboard allowed"
expect screen "$(hasbtn 'Mirror screen') && $(in_pane 'The phone.s clipboard here')"
scene screen-end "clip=granted" screen "Screen scrolled to its end: The link, its steps, the note on the keys" "$end"
expect screen-end "$(in_pane 'Pairing keys stay with adb')"
scene screen-mirroring "mirror=1&clip=granted" screen "The mirror is up: Mirroring + Stop"
expect screen-mirroring "$(has "$P .ewe-badge" 'Mirroring') && $(hasbtn 'Stop')"
scene screen-starting "clip=granted" screen "Mirror screen pressed, scrcpy starting: the button busy" "$(btn 'Mirror screen')"
pre screen-starting "$(hang screen_start)"
expect screen-starting "Array.from(document.querySelectorAll('$P button')).some((b) => /Mirror screen/.test(b.textContent) && b.disabled)"
scene screen-started "clip=granted" screen "The mirror opened: the toast “Mirroring **Pixel 9** in its own window”, Mirroring" "$(btn 'Mirror screen')"
expect screen-started "$(toasted 'in its own window')"
scene screen-options "clip=granted" screen "The options changed: phone screen off on, sound here off (Quick response dimmed), quality High" \
  "__shot.click('$P button[aria-label=\"Phone screen off while mirroring\"]')" "__shot.click('$P button[aria-label=\"Sound on this computer\"]')" "$(click "$P .ewe-seg__item" '^High$')"
expect screen-options "document.querySelector('$P button[aria-label=\"Sound on this computer\"]').getAttribute('aria-checked') === 'false' && $(has "$P .ewe-seg__item.is-selected" 'High')"
scene screen-tools "adb=none" screen "Neither adb nor scrcpy here: “What this takes, honestly”, step 1 now with Install with Komble"
expect screen-tools "$(in_pane 'What this takes, honestly') && $(hasbtn 'Install with Komble')"
scene screen-wireless-off "adb=tools" screen "The tools are here, Wireless debugging is off on the phone: step 2 now, how to switch it on"
expect screen-wireless-off "$(has "$P .step.is-now" 'Wireless debugging on the phone')"
scene screen-seen "adb=seen" screen "Wireless debugging on, not paired: step 3 now (tap Pair device with pairing code), a spinner"
expect screen-seen "$(has "$P .step.is-now" 'Pair this computer')"
scene screen-pairing "adb=pairing" screen "The phone's pairing dialog is open: the six-digit code field"
expect screen-pairing "document.querySelector('$P .codefield input')"
scene screen-pairing-code "adb=pairing" screen "The code typed: Pair enabled" "__shot.type('$P .codefield input', '123456')"
expect screen-pairing-code "document.querySelector('$P .codefield button') && !document.querySelector('$P .codefield button').disabled"
scene screen-pair-wrong "adb=pairing" screen "A wrong code: the danger toast “The phone refused the code…”" "__shot.type('$P .codefield input', '111111')" "__shot.click('$P .codefield button')"
expect screen-pair-wrong "$(toasted 'refused the code')"
scene screen-paired "adb=paired" screen "Paired, not connected: step 4 now with Connect"
expect screen-paired "$(has "$P .step.is-now" 'Connected') && $(hasbtn 'Connect')"
scene screen-looking "" screen "The link being looked at: “Looking…” on the first step"
pre screen-looking "$(hang adb_status)"
expect screen-looking "$(in_pane 'Looking…')"
scene screen-adb-error "" screen "adb did not answer: the warning “adb didn’t answer” with its words"
pre screen-adb-error "$(fails adb_status 'adb didn’t answer in time.')"
expect screen-adb-error "$(in_pane 'adb didn.t answer')"
scene screen-clip-allowing "" screen "The link just came up: “Allowing it over this link…” on the clipboard row (scrolled to the end)" "$end"
pre screen-clip-allowing "$(hang clipboard_state)"
expect screen-clip-allowing "$(in_pane 'Allowing it over this link')"

# ── Apps ──
scene apps "" apps "Apps: 27 of the phone's apps with their icons, search, Hide 3 system apps, “From Pixel 9 · …”; the screen window row and the launcher switch"
expect apps "document.querySelectorAll('$P .appcell').length === 27"
scene apps-end "" apps "Apps scrolled to its end: the two rows under the grid" "$end"
expect apps-end "$(in_pane 'Show the phone.s apps in the launcher')"
scene apps-search "" apps "Searching (“cal”): Calculator, Calendar" "__shot.type('$P .appsbar input', 'cal')"
expect apps-search "document.querySelectorAll('$P .appcell').length === 2"
scene apps-search-none "" apps "A search that finds nothing: “No app matches”" "__shot.type('$P .appsbar input', 'zzq')"
expect apps-search-none "$(empty 'No app matches')"
scene apps-hide-sys "" apps "System apps hidden: 24 left, “Show 3 system apps”" "$(btn 'Hide 3 system apps')"
expect apps-hide-sys "document.querySelectorAll('$P .appcell').length === 24"
scene apps-menu "" apps "An app's ⋯ menu: Open in the screen window, Open on Pixel 9 only" \
  "Array.from(document.querySelectorAll('$P .appcell')).find((c) => /WhatsApp/.test(c.textContent))?.querySelector('.appcell__more button')?.click()"
expect apps-menu "document.querySelectorAll('.ewe-menu .ewe-menu__item').length === 2"
scene apps-nolink "adb=seen" apps "Without the debugging link: apps open on the phone, “Apps open on the phone for now” + Set it up"
expect apps-nolink "$(in_pane 'Apps open on the phone for now')"
scene apps-mirroring "mirror=1" apps "The mirror is up: “Pixel 9’s screen is open”, Open + Stop"
expect apps-mirroring "$(in_pane 'screen is open') && $(hasbtn 'Stop')"
scene apps-opening "" apps "An app picked with the link up: “Opening **WhatsApp** in Pixel 9’s screen window…”" "$(click "$P .appcell__btn" 'WhatsApp')"
expect apps-opening "$(toasted 'Opening WhatsApp')"
scene apps-opened-phone "adb=seen" apps "An app picked without the link: “**WhatsApp** opened on Pixel 9”" "$(click "$P .appcell__btn" 'WhatsApp')"
expect apps-opened-phone "$(toasted 'opened on Pixel 9')"
scene apps-stock "stock=1" apps "The stock KDE Connect app on the phone: “Install ewe Mobile on your phone”, List the apps with scrcpy instead"
expect apps-stock "$(empty 'Install ewe Mobile on your phone') && $(hasbtn 'List the apps with scrcpy instead')"
scene apps-stock-nolink "stock=1&adb=seen" apps "The stock app and no link: … Set up the debugging link"
expect apps-stock-nolink "$(hasbtn 'Set up the debugging link')"
scene apps-scrcpy-loading "stock=1" apps "The first scrcpy listing on its way: the page says “Reading the apps…” (its “about twelve seconds” words only come when re-reading, apps-scrcpy-refresh)" "$(btn 'List the apps with scrcpy')"
pre apps-scrcpy-loading "$(hang apps_scrcpy)"
expect apps-scrcpy-loading "$(has "$P .listnote" 'Reading the apps')"
scene apps-scrcpy "stock=1" apps "scrcpy's list: letter tiles (no icons), “From scrcpy · …”, no launcher switch" "$(btn 'List the apps with scrcpy')"
expect apps-scrcpy "$(has "$P .appsbar__count" 'From scrcpy') && document.querySelector('$P .appcell__letter')"
scene apps-scrcpy-refresh "stock=1" apps "Re-reading scrcpy's list (Read the list again): “Asking scrcpy for the apps — about twelve seconds…”, the refresh button busy" \
  "$(btn 'List the apps with scrcpy')" "$(hang apps_scrcpy)" "__shot.click('$P button[aria-label=\"Read the list again\"]')"
expect apps-scrcpy-refresh "$(has "$P .listnote" 'Asking scrcpy for the apps')"
scene apps-reading "" apps "The list being read: “Reading the apps…”"
pre apps-reading "$(hang apps)"
expect apps-reading "$(in_pane 'Reading the apps')"
scene apps-error "" apps "The list could not be read: “Couldn’t read the apps” + Try again"
pre apps-error "$(fails apps 'KDE Connect didn’t answer.')"
expect apps-error "$(empty 'read the apps')"
scene apps-away "scene=away&adb=seen" apps "Out of reach: the cached list (“Kept from last time · 3 hours ago”), the apps disabled"
expect apps-away "$(has "$P .appsbar__count" 'Kept from last time')"
scene apps-nothing "scene=away&adb=seen" apps "Out of reach with nothing kept: “Nothing read yet”"
pre apps-nothing "__shot.wrap('apps', () => ({ source: 'none', updated: 0, apps: [] }))"
expect apps-nothing "$(empty 'Nothing read yet')"
scene apps-launcher-off "" apps "The launcher switch turned off: “The phone’s apps are hidden from the launcher”" "$end" \
  "__shot.click('$P button[aria-label=\"Show the phone’s apps in the launcher\"]')"
expect apps-launcher-off "$(toasted 'hidden from the launcher')"

# ── Remote ──
scene remote "keyboard=1" remote "Remote, set up: the touchpad, Back / Home / Recents, the keyboard box"
expect remote "$(has "$P .keys__hint" 'Click here, then type')"
scene remote-setup "" remote "The phone has not allowed it yet: “Allow it on Pixel 9 first” (the accessibility service), “Waiting for Pixel 9”"
expect remote-setup "$(in_pane 'Allow it on Pixel 9 first') && $(has "$P .keys__hint" 'Waiting for Pixel 9')"
scene remote-typing "keyboard=1" remote "Typing: the box focused, the keys sent shown (“Hello”)" \
  "$focus_keys" \
  "['H','e','l','l','o'].forEach((k) => __shot.key('$P .keys__input', k, { shiftKey: k === 'H' }))"
expect remote-typing "$(has "$P .keys__echo" 'Hello')"
scene remote-untaken "keyboard=1&deaf=1" remote "Keys the phone answered none of: “Pixel 9 didn’t take that. Tap a text field on the phone first…”" \
  "$focus_keys" \
  "['H','i'].forEach((k) => __shot.key('$P .keys__input', k, { shiftKey: k === 'H' }))"
expect remote-untaken "$(has "$P .note--warning" 'didn.t take that')"
scene remote-away "scene=away" remote "Out of reach: the pad and the keyboard disabled, “The phone isn’t in reach”"
expect remote-away "$(has "$P .keys__hint" 'isn.t in reach')"

# ── Devices ──
scene devices "" devices "Devices: Your devices (Pixel 9), Nearby (none other), This computer (ewe-laptop, Rename), what Pixel 9 may do"
expect devices "$(has "$P .ewe-headerbar__title" '^Devices$') && $(in_pane 'What Pixel 9 may do')"
scene devices-end "" devices "Devices scrolled to its end: the last features and the note" "$end"
expect devices-end "$(in_pane 'The phone has the same list')"
scene devices-two "scene=two" devices "Two devices: the one in use marked, Use this one on the other"
expect devices-two "$(hasbtn 'Use this one') && $(in_pane 'In use')"
scene devices-menu "" devices "A device's ⋯ menu: Unpair…" "__shot.click('$P button[aria-label=\"More for Pixel 9\"]')"
expect devices-menu "$(has '.ewe-menu .ewe-menu__item' 'Unpair')"
scene devices-unpair "" devices "Unpair asks first: the danger dialog “Unpair Pixel 9?”" "__shot.click('$P button[aria-label=\"More for Pixel 9\"]')" "$(click '.ewe-menu .ewe-menu__item' 'Unpair')"
expect devices-unpair "$(has '.ewe-dialog__title' 'Unpair Pixel 9')"
scene devices-rename "" devices "Renaming this computer: the field (its name selected), Cancel, Save" "$(btn 'Rename')"
expect devices-rename "document.querySelector('$P .rename input')"
scene devices-renamed "" devices "Renamed: the toast “Phones now see this computer as **ewe-desk**”" "$(btn 'Rename')" "__shot.type('$P .rename input', 'ewe-desk')" "__shot.click('$P .rename button[type=submit]')"
expect devices-renamed "$(toasted 'Phones now see this computer as')"
scene devices-looking "" devices "Look again pressed: the spinner in the button" "$(btn 'Look again')"
pre devices-looking "__shot.freeze(1500)"
expect devices-looking "document.querySelector('$P .ewe-section .ewe-spinner')"
scene devices-away "scene=away" devices "The phone out of reach: “Not in reach” under its name"
expect devices-away "$(has "$P .ewe-row__desc" '^Not in reach')"
scene welcome "scene=welcome" devices "No phone linked yet: the welcome (Link your phone, three steps), Pixel 9 nearby with Pair, This computer"
expect welcome "$(has "$P .welcome__title" 'Link your phone') && $(hasbtn '^\s*Pair\s*$')"
scene welcome-pairing "scene=pairing" devices "Pairing asked from here: “Accept on the device. Both should show B2F0AC1E”, a spinner, Cancel"
expect welcome-pairing "$(in_pane 'Accept on the device') && document.querySelector('$P .pairkey')"
scene welcome-asks "scene=asks" devices "The phone asks to pair: the key, Decline / Accept"
expect welcome-asks "$(in_pane 'Asks to pair') && $(hasbtn 'Accept')"
scene welcome-none "scene=welcome" devices "Nothing nearby: “No devices found yet”"
pre welcome-none "__shot.wrap('devices', () => [])"
expect welcome-none "$(empty 'No devices found yet')"
scene welcome-pair-error "scene=welcome" devices "Pairing failed: the danger toast “Couldn’t pair with Pixel 9: Timed out.”" \
  "__shot.emit({ kind: 'pairError', device: '$pid', error: 'Timed out' })"
expect welcome-pair-error "$(toasted 'pair with Pixel 9')"

# ── narrow windows ──
# 700 and 560 for every page (the icon rail; 560 is one pane), 820 for the
# pages that lay out by width (the two split pages one pane at a time, the
# Phone columns, the apps grid), and the open conversation / contact, the
# picker and a dialog narrow
for s in phone messages messages-thread contacts contacts-person notifications media files screen apps remote devices welcome; do
  narrow "$s" 700
  narrow "$s" 560
done
for s in phone messages messages-thread contacts contacts-person apps; do narrow "$s" 820; done
narrow messages-new 560
narrow devices-unpair 560
narrow notifications-reply 560

# ── --list: the scene list as Markdown ──
if [ "${1:-}" = "--list" ]; then
  cat <<'MD'
# ewe Mobile — the parity scenes

The reference shots of ewe Mobile at `feat/feature-rich` (the Tauri + Svelte app, `src/`) and the
parity checklist for the libewe port (`docs/MOBILE-LIBEWE.md`). Every scene below is one state of the
window. The reference is `scripts/mock-shots.sh <dir>` (the dev mock, `index.html?mock=1`, in
WebKitGTK, headless), which writes `<dir>/<scene>-dark.png` and `<dir>/<scene>-light.png` (Ewe Dark,
Ewe Light). The libewe app shoots the same scene with `--shot=<scene>`; `scripts/side.py` puts the
two side by side and lists the scenes still without a native shot. This file is
`scripts/mock-shots.sh --list`.

- **Names**: `<page-id>` is a page as it opens (the ten ids `--page` takes: `phone messages contacts
  notifications media files screen apps remote devices`); `<page-id>-<state>` a state of it;
  `welcome*` is the Devices page with nothing paired; `boot-*`, `not-*`, `call*`, `missed-call` are
  the window's own. `<scene>-w<width>` is the same scene in a narrower window (height 700): 820 (the
  full rail; the split pages show one pane), 700 (below 720 px the rail is icons; two panes) and 560
  (the icon rail, one pane). Every other scene is 1040×700 (the Tauri window). Hyprland has no rule
  for this window: it takes any tile's size.
- **Data**: `src/lib/devmock.js` (everyone in it is made up: Pixel 9, ewe-laptop, Nino Abashidze,
  +1 202 555 01xx, example.org), plus what the scene changes — each scene in `mock-shots.sh` says
  which mock answers it changed (`pre`, `__shot.mock`/`wrap`), what it clicked or typed, and what
  must be on the page (`expect`). The clock is held at **2026-12-13 10:30:00, Asia/Tbilisi**
  (`LANG=en_US.UTF-8`: "08:30 AM"; the media position reads 1:04 of 3:21).
- **The page column** is the rail item that is selected (`(none)`: no rail item is — a boot state,
  or a page whose feature is switched off).

MD
  echo "| scene | page | what it shows |"
  echo "|---|---|---|"
  for i in "${!names[@]}"; do
    p=${pages[$i]}; [ "$p" != "-" ] || p="(none)"
    printf '| `%s` | %s | %s |\n' "${names[$i]}" "$p" "${descs[$i]//|/\\|}"
  done
  exit 0
fi

[ $# -ge 1 ] || { echo "usage: $0 <out-dir> [dark|light …] | --list" >&2; exit 1; }
out=$(realpath -m "$1"); shift
themes=("$@"); [ ${#themes[@]} -gt 0 ] || themes=(dark light)
port=${MOCK_PORT:-5196}
mkdir -p "$out"
[ -f node_modules/vite/bin/vite.js ] || { echo "run npm ci first" >&2; exit 1; }
version=$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["version"])' package.json)

# ── .dev-mock/: the theme replies ──
ewe=${EWE_DIR:-}
if [ -z "$ewe" ]; then
  for d in "$repo/../ewe" "$repo/../../ewe"; do [ -x "$d/bin/ewe-theme" ] && { ewe=$(realpath "$d"); break; }; done
fi
if [ ! -f .dev-mock/theme-ewe-light-a11y.json ] || [ -n "${MOCK_REFRESH:-}" ]; then
  [ -n "$ewe" ] && [ -x "$ewe/bin/ewe-theme" ] || { echo "no ewe checkout (EWE_DIR=…/ewe)" >&2; exit 1; }
  echo "making .dev-mock/ from $ewe…" >&2
  mkdir -p .dev-mock
  gen=$(mktemp -d)
  for v in dark light; do
    for mode in plain a11y; do
      mkdir -p "$gen/$v-$mode/ewe"
      printf '[desktop.theme]\nscheme = "ewe-%s"\n' "$v" > "$gen/$v-$mode/ewe/ewe.conf"
      suffix=""
      if [ "$mode" = a11y ]; then
        suffix="-a11y"
        printf '\n[desktop.accessibility]\nincrease_contrast = true\nreduce_transparency = true\nreduce_motion = true\ntext_scale = 130\n' >> "$gen/$v-$mode/ewe/ewe.conf"
      fi
      env -i HOME="$gen" XDG_CONFIG_HOME="$gen/$v-$mode" PATH=/usr/bin:/bin LANG=C.UTF-8 \
        python3 -I "$ewe/bin/ewe-theme" show ewe > ".dev-mock/theme-ewe-$v$suffix.json"
    done
  done
  # the README's `scheme=a11y`
  cp .dev-mock/theme-ewe-dark-a11y.json .dev-mock/theme-a11y.json
  rm -rf "$gen"
fi

# ── the Vite dev server ──
vite_pid=""
stop() {
  if [ -n "$vite_pid" ]; then kill "$vite_pid" 2>/dev/null || true; wait "$vite_pid" 2>/dev/null || true; fi
}
trap stop EXIT
up() { curl -s -o /dev/null -f "http://127.0.0.1:$port/index.html"; }
if ! up; then
  node node_modules/vite/bin/vite.js --config scripts/vite.mock.config.js --port "$port" --strictPort \
    --host 127.0.0.1 > "$out/vite.log" 2>&1 &
  vite_pid=$!
  for _ in $(seq 100); do up && break; sleep 0.2; done
  up || { echo "Vite did not start (see $out/vite.log)" >&2; exit 1; }
  # the first request transforms every module; do it before the clock runs
  curl -s -o /dev/null "http://127.0.0.1:$port/src/main.js" || true
fi

# ── the jobs: one file per theme ──
want=" ${MOCK_SCENES:-} "
log="$out/shots.log"
[ -n "${MOCK_SCENES:-}" ] && touch "$log" || : > "$log"   # a partial run adds to the log
for theme in "${themes[@]}"; do
  jobs="$out/.jobs-$theme.jsonl"; : > "$jobs"
  for i in "${!names[@]}"; do
    [ -z "${MOCK_SCENES:-}" ] || [[ "$want" == *" ${names[$i]} "* ]] || continue
    q=${queries[$i]}
    scheme="ewe-$theme"
    if [[ "&$q&" == *"&scheme=a11y&"* ]]; then
      scheme="ewe-$theme-a11y"
      q=$(echo "&$q&" | sed 's/&scheme=a11y&/\&/; s/^&//; s/&$//')
    fi
    hash=${pages[$i]}; [ "$hash" != "-" ] || hash=""
    url="http://127.0.0.1:$port/?mock=1&still&scheme=$scheme${q:+&$q}${hash:+#$hash}"
    python3 -I -c 'import json, sys
url, out, width, height, page, js, pre, expect, version = sys.argv[1:10]
job = {"url": url, "out": out, "width": int(width), "height": int(height), "version": version,
       "pre": [s for s in pre.split("\x1f") if s], "js": [s for s in js.split("\x1f") if s]}
checks = [expect] if expect else []
if page != "-":
    checks.insert(0, "__shot.on(%s)" % json.dumps(page))
    job["retry"] = ["__shot.nav(%s)" % json.dumps(page)]
if checks:
    job["expect"] = " && ".join("(%s)" % c for c in checks)
print(json.dumps(job, ensure_ascii=False))' \
      "$url" "$out/${names[$i]}-$theme.png" "${widths[$i]}" "${heights[$i]}" "${pages[$i]}" \
      "${scripts[$i]}" "${pres[${names[$i]}]:-}" "${expects[${names[$i]}]:-}" "$version" >> "$jobs"
  done
done

# ── one cage session per theme (side by side unless MOCK_SERIAL) ──
shoot() {
  local theme=$1 jobs="$out/.jobs-$1.jsonl" pass rt
  rm -f "$out/.cage-$theme-1.log" "$out/.cage-$theme-2.log"   # an older run's passes
  [ -s "$jobs" ] || return 0
  # a shot whose state did not come (mock-shot.py says why) gets one more go
  # in a fresh session; the last word on each file is the one that counts
  for pass in 1 2; do
    rt=$(mktemp -d /tmp/ms.XXXXXX); chmod 700 "$rt"
    echo "shooting $(wc -l < "$jobs") scenes in $theme (pass $pass)…" >&2
    env -i HOME="$rt" PATH=/usr/bin:/bin XDG_RUNTIME_DIR="$rt" LANG=en_US.UTF-8 TZ=Asia/Tbilisi \
      NO_AT_BRIDGE=1 XDG_CONFIG_HOME="$rt/config" XDG_DATA_HOME="$rt/data" XDG_CACHE_HOME="$rt/cache" \
      WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
      MOCK_SHOT_DEBUG="${MOCK_SHOT_DEBUG:-}" \
      dbus-run-session -- cage -- python3 -I "$repo/scripts/mock-shot.py" --jobs "$jobs" \
      ${MOCK_STILL_FOR:+--still-for "$MOCK_STILL_FOR"} \
      > "$out/.cage-$theme-$pass.log" 2>&1 || true
    for m in "$rt/doc" "$rt/gvfs"; do fusermount3 -uz "$m" 2>/dev/null || true; done
    rm -rf "$rt"
    python3 -I -c 'import json, sys
failed = {json.loads(l)["out"] for l in open(sys.argv[2]) if l.startswith("{\"out\"") and not json.loads(l).get("ok")}
for l in open(sys.argv[1]):
    if json.loads(l)["out"] in failed: print(l, end="")' "$jobs" "$out/.cage-$theme-$pass.log" > "$jobs.again"
    mv "$jobs.again" "$jobs"
    [ -s "$jobs" ] || break
  done
  rm -f "$jobs"
}
pids=()
for theme in "${themes[@]}"; do
  if [ -n "${MOCK_SERIAL:-}" ]; then shoot "$theme"; else shoot "$theme" & pids+=($!); fi
done
for p in "${pids[@]}"; do wait "$p" || true; done
for theme in "${themes[@]}"; do
  for pass in 1 2; do
    [ ! -f "$out/.cage-$theme-$pass.log" ] || grep '^{"out"' "$out/.cage-$theme-$pass.log" >> "$log" || true
  done
done
python3 -I -c 'import json, sys
rows = list({r["out"]: r for r in (json.loads(l) for l in open(sys.argv[1]) if l.strip())}.values())
bad = [r for r in rows if not r.get("ok")]
loose = [r["out"] for r in rows if r.get("ok") and not r.get("settled")]
print(f"{len(rows) - len(bad)} shots in {sys.argv[2]}", file=sys.stderr)
for r in bad: print("FAILED", r["out"], r.get("error"), file=sys.stderr)
for o in loose: print("never still (last grab kept):", o, file=sys.stderr)
sys.exit(1 if bad else 0)' "$log" "$out"
