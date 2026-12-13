#!/usr/bin/env bash
# The phone's apps, end to end on a private bus: a stand-in kdeconnectd with
# one phone whose `remotecommands` serves the C1 fixture, a fake adb and
# scrcpy on PATH, a throwaway HOME for the cache (C2) and the launcher
# entries (C4). Two halves:
#
#   1. cargo test private_bus_apps — the Rust side reads the list over the
#      bus, writes the cache and the entries, triggers a command, and sees
#      `commandsChanged` as the `apps` event; cargo test
#      private_bus_clipboard — the clipboard both ways (FEATURE-RICH C9):
#      the plugin's auto-share switched through its file and the daemon's
#      signal, the phone's grant given once over the fake adb.
#   2. the built binary's C3/C3′ verbs (--apps, --open-app, --screen,
#      --adb-status): one JSON line each, exit 0, an app opened "here" goes
#      into the phone's screen window (focused when it is up — a fake
#      hyprctl, never the session's — else opened with --start-app), the
#      mirror's sound buffers (C11), the grant on the way (C9), nothing
#      started on the real bus.
#
#   tests/apps.sh [path-to-binary]      default: src-tauri/target/release/ewe-mobile
#
# Needs dbus-run-session and python's dbus + gi; without them it says so and
# exits 0. The binary half is skipped when there is no binary.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v dbus-run-session >/dev/null || { echo "skip  no dbus-run-session"; exit 0; }
python3 -c 'import dbus, gi' 2>/dev/null || { echo "skip  python dbus/gi missing"; exit 0; }
bin="${1:-src-tauri/target/release/ewe-mobile}"
repo="$PWD"

work="$(mktemp -d -t ewe-mobile-apps.XXXXXX)"
export work bin repo
trap 'rm -rf "$work"' EXIT
# cargo and rustup live under the real home; the test's HOME is a throwaway
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export HOME="$work/home" XDG_CACHE_HOME="$work/home/.cache" XDG_DATA_HOME="$work/home/.local/share" XDG_CONFIG_HOME="$work/home/.config" XDG_RUNTIME_DIR="$work/run"
mkdir -p "$HOME/.android" "$XDG_RUNTIME_DIR" "$work/adb-state" "$work/adb-state-cargo"
printf '\n\x13adb-FAKE0001-abcdef' > "$HOME/.android/adb_known_hosts.pb"
export PATH="$repo/tests/fakebin:$PATH"
export FAKE_ADB_LOG="$work/adb.log" FAKE_SCRCPY_LOG="$work/scrcpy.log" FAKE_SCRCPY_SLEEP=3 FAKE_ADB_STATE="$work/adb-state"
# Hyprland is the fake one (tests/fakebin/hyprctl): no window until a test
# names one in FAKE_HYPR_CLIENTS
export HYPRLAND_INSTANCE_SIGNATURE=ewe-mobile-test FAKE_HYPR_LOG="$work/hypr.log"
printf '[]' > "$work/clients-none.json"
# this phone's mirror (minimized) and, focused more recently, another
# phone's: the other one must never be the one brought forward
printf '[{"address":"0x5a5a01","class":"kitty","workspace":{"id":4,"name":"4"},"focusHistoryID":0},{"address":"0x5a5a09","class":"ewe-mobile-screen","title":"Other phone","workspace":{"id":2,"name":"2"},"focusHistoryID":1},{"address":"0x5a5a02","class":"ewe-mobile-screen","initialClass":"ewe-mobile-screen","title":"Pixel 9","workspace":{"id":-98,"name":"special:minimized"},"focusHistoryID":3}]' > "$work/clients-mirror.json"
printf '[{"address":"0x5a5a09","class":"ewe-mobile-screen","title":"Other phone","workspace":{"id":2,"name":"2"},"focusHistoryID":1}]' > "$work/clients-other.json"
export FAKE_HYPR_CLIENTS="$work/clients-none.json"
export EWE_MOBILE_TEST_BUS=private EWE_MOBILE_FIXTURE="$repo/tests/fixtures/c1-apps.json" EWE_MOBILE_TRIGGER_LOG="$work/trigger.log"
export EWE_MOBILE_NO_DAEMON=1
# adb's server: a look asks whether one listens (ANDROID_ADB_SERVER_PORT, as
# adb reads it) before it runs adb at all — a stand-in listener says "up"
# (the fake phone is connected); the port it took is in $work/adb-port
python3 -I -c '
import socket, sys
s = socket.socket(); s.bind(("127.0.0.1", 0)); s.listen(16)
open(sys.argv[1], "w").write(str(s.getsockname()[1]))
while True:
    c, _ = s.accept(); c.close()
' "$work/adb-port" &
adb_server=$!
trap 'kill $adb_server 2>/dev/null; rm -rf "$work"' EXIT
for _ in $(seq 1 50); do [ -s "$work/adb-port" ] && break; sleep 0.1; done
export ANDROID_ADB_SERVER_PORT="$(cat "$work/adb-port")"

fail=0
ok()  { echo "ok    $1"; }
bad() { echo "FAIL  $1"; fail=1; }
json() { python3 -I -c 'import json,sys; v=json.loads(sys.stdin.read()); print(eval(sys.argv[1]))' "$1"; }

# ── 1. the Rust side ────────────────────────────────────────────────────────
if dbus-run-session -- cargo test -p mobile-core private_bus_apps -- --ignored --nocapture 2>&1 | tail -20 | grep -q "test result: ok"; then
  ok "cargo test private_bus_apps"
else
  bad "cargo test private_bus_apps"
fi
: > "$EWE_MOBILE_TRIGGER_LOG"
if FAKE_ADB_STATE="$work/adb-state-cargo" FAKE_ADB_LOG="$work/adb-cargo.log" \
   dbus-run-session -- cargo test -p mobile-core private_bus_clipboard -- --ignored --nocapture > "$work/cargo-clip.log" 2>&1 \
   && tail -20 "$work/cargo-clip.log" | grep -q "test result: ok. 1 passed"; then
  ok "cargo test private_bus_clipboard"
else
  bad "cargo test private_bus_clipboard: $(grep -A12 panicked "$work/cargo-clip.log" | head -20)"
fi
# the next half starts from nothing granted, nothing remembered
rm -rf "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME"; : > "$EWE_MOBILE_TRIGGER_LOG"

# ── 2. the binary's verbs ───────────────────────────────────────────────────
if [ ! -x "$bin" ]; then
  echo "skip  the C3 verbs (no binary at $bin — build it with: npm run tauri build -- --no-bundle)"
  [ "$fail" = 0 ] && echo "all good"
  exit $fail
fi

verbs() {
  # inside dbus-run-session: the stand-in, then each verb
  python3 "$repo/tests/standin-daemon.py" "$EWE_MOBILE_FIXTURE" "$EWE_MOBILE_TRIGGER_LOG" > "$work/standin.log" 2>&1 &
  local pid=$!
  for _ in $(seq 1 50); do grep -q "stand-in up" "$work/standin.log" 2>/dev/null && break; sleep 0.1; done
  # a status probe first: it only looks (no grant, C9) — and with no adb
  # server running it runs no adb at all (a look never starts one)
  ANDROID_ADB_SERVER_PORT=1 FAKE_ADB_LOG="$work/adb-down.log" "$bin" --adb-status > "$work/adb-down.json"
  FAKE_ADB_LOG="$work/adb-status.log" "$bin" --adb-status > "$work/adb-status.json"
  "$bin" --apps                              > "$work/apps.json"
  "$bin" --open-app com.whatsapp --phone     > "$work/open-phone.json"
  "$bin" --open-app nope.not.there --phone   > "$work/open-unknown.json"
  "$bin" --open-app 'bad;name' --here        > "$work/open-bad.json"
  # no mirror of THIS phone yet — another phone's is up (its window and its
  # scrcpy) — and the phone asleep on the desk: a mirror of its own opens
  # with the app in it, the phone woken, its own screen left dark
  SDL_APP_ID=ewe-mobile-screen FAKE_SCRCPY_LOG=/dev/null FAKE_SCRCPY_SLEEP=3 \
    "$repo/tests/fakebin/scrcpy" --serial=adb-OTHER0002-xyz._adb-tls-connect._tcp "--window-title=Other phone" &
  sleep 0.3
  FAKE_HYPR_CLIENTS="$work/clients-other.json" FAKE_ADB_ASLEEP=1 FAKE_ADB_LOG="$work/adb-asleep.log" FAKE_SCRCPY_LOG="$work/scrcpy-asleep.log" \
    "$bin" --open-app org.signal --here      > "$work/open-asleep.json"
  # the mirror is up (Hyprland shows it, minimized): the app starts on the
  # phone over adb and the window comes back and forward — no new scrcpy
  FAKE_HYPR_CLIENTS="$work/clients-mirror.json" "$bin" --open-app com.whatsapp > "$work/open-auto.json"
  FAKE_HYPR_CLIENTS="$work/clients-mirror.json" "$bin" --open-app nope.not.there --here > "$work/open-gone.json"
  FAKE_HYPR_CLIENTS="$work/clients-mirror.json" "$bin" --screen > "$work/screen-up.json"
  # Hyprland says no: the window is up but did not come forward
  FAKE_HYPR_REFUSE=1 FAKE_HYPR_CLIENTS="$work/clients-mirror.json" "$bin" --screen > "$work/screen-refused.json"
  # no Hyprland to ask, but the mirror's scrcpy is running: the app starts
  # in it all the same
  env -u HYPRLAND_INSTANCE_SIGNATURE "$bin" --open-app com.google.android.calculator --here > "$work/open-running.json"
  sleep 3.5 # the fake mirrors end
  "$bin" --screen                            > "$work/screen.json"
  # a phone that answers slowly: the grant's look costs a verb 4 s at most
  t0=$(date +%s%N)
  XDG_CACHE_HOME="$work/cache-slow" XDG_DATA_HOME="$work/data-slow" FAKE_ADB_STATE="$work/adb-state-slow" FAKE_ADB_SLOW_DUMPSYS=8 FAKE_ADB_LOG="$work/adb-slow.log" \
    "$bin" --apps                            > "$work/apps-slow.json"
  echo $(( ($(date +%s%N) - t0) / 1000000 )) > "$work/apps-slow.ms"
  "$bin" --apps --device nobody              > "$work/apps-nobody.json"
  busctl --user list --acquired 2>/dev/null | grep -c "^org.kde.kdeconnect " > "$work/owners" || true
  sleep 3.5 # the fake scrcpy windows end
  kill $pid 2>/dev/null; wait $pid 2>/dev/null || true
}
dbus-run-session -- bash -c "$(declare -f verbs); verbs"

for f in apps adb-status open-phone open-auto open-unknown open-bad open-asleep open-gone open-running screen screen-up screen-refused apps-slow apps-nobody; do
  [ "$(wc -l < "$work/$f.json")" -le 1 ] && ok "--${f%%-*} is one line ($f)" || bad "--$f is one line: $(cat "$work/$f.json")"
done
[ "$(json 'v["ok"] and v["device"]=="abc123" and v["deviceName"]=="Pixel 9" and v["reachable"] and v["adb"] and v["source"]=="phone"' < "$work/apps.json")" = True ] \
  && ok "--apps: the phone, in reach, adb connected, list from the phone" || bad "--apps: $(cat "$work/apps.json")"
[ "$(json '[a["package"] for a in v["apps"]]' < "$work/apps.json")" = "['com.alderbank.mobile', 'com.android.settings', 'org.signal', 'com.webp', 'com.whatsapp']" ] \
  && ok "--apps: five apps, sorted by name, the hostile key dropped (a bad icon costs only the icon)" || bad "--apps packages: $(json '[a["package"] for a in v["apps"]]' < "$work/apps.json")"
icon="$(json '[a["icon"] for a in v["apps"] if a["package"]=="com.whatsapp"][0]' < "$work/apps.json")"
[ "$icon" = "$XDG_CACHE_HOME/ewe-mobile/abc123/icons/com.whatsapp.png" ] && [ -s "$icon" ] && ok "--apps: C2 icon path, file written" || bad "--apps icon: $icon"
[ -f "$XDG_CACHE_HOME/ewe-mobile/abc123/apps.json" ] && ok "C2 apps.json written" || bad "C2 apps.json missing"
[ ! -e "$XDG_CACHE_HOME/ewe-mobile/abc123/icons/com.webp.png" ] && ok "C2: no icon file for a non-PNG icon" || bad "C2 wrote a webp"
e="$XDG_DATA_HOME/applications/ewe-mobile-app-com.whatsapp.desktop"
[ -f "$e" ] && grep -q "^Exec=ewe-mobile --open-app com.whatsapp$" "$e" && ! grep -q "^StartupWMClass=" "$e" \
  && grep -q "^X-Ewe-Mobile-App=abc123$" "$e" && grep -q "^GenericName=On Pixel 9$" "$e" && grep -q "^Icon=$icon$" "$e" \
  && ok "C4: the launcher entry says what C4 says (no StartupWMClass: the app opens in the screen's window)" || bad "C4 entry: $(cat "$e" 2>&1)"
s="$XDG_DATA_HOME/applications/ewe-mobile-screen.desktop"
[ -f "$s" ] && grep -q "^NoDisplay=true$" "$s" && grep -q "^StartupWMClass=ewe-mobile-screen$" "$s" \
  && ok "C4: ewe-mobile-screen.desktop, hidden, the mirror's class" || bad "C4: screen entry: $(cat "$s" 2>&1)"
[ "$(json 'v["ok"] and v["tools"]["adb"] and v["tools"]["scrcpy"] and v["paired"] and v["connected"] and "FAKE0001" in v["serial"]' < "$work/adb-status.json")" = True ] \
  && ok "--adb-status: tools, paired, connected, the serial" || bad "--adb-status: $(cat "$work/adb-status.json")"
! grep -q "shell" "$work/adb-status.log" && ok "--adb-status only looks: nothing run on the phone, no grant" || bad "--adb-status ran: $(grep shell "$work/adb-status.log")"
[ ! -s "$work/adb-down.log" ] && [ "$(json 'v["ok"] and not v["connected"] and v["server"] is False' < "$work/adb-down.json")" = True ] \
  && ok "--adb-status with no adb server: no adb run (none started), not connected" || bad "--adb-status, no server: $(cat "$work/adb-down.log") $(cat "$work/adb-down.json")"
! cat "$work"/adb*.log 2>/dev/null | grep -q "start-server" && ok "no verb started adb's server (one was running)" || bad "start-server run: $(grep -l start-server "$work"/adb*.log)"
[ "$(json 'v["ok"] and v["where"]=="phone" and v["window"] is None' < "$work/open-phone.json")" = True ] && ok "--open-app --phone: went to the phone" || bad "--open-app --phone: $(cat "$work/open-phone.json")"
grep -qx "com.whatsapp" "$work/trigger.log" && ok "… and the daemon got triggerCommand(com.whatsapp)" || bad "no triggerCommand: $(cat "$work/trigger.log" 2>&1)"
[ "$(json 'v["ok"] is False and v["error"]=="unknown-app"' < "$work/open-unknown.json")" = True ] && ok "--open-app of an app the phone lacks: unknown-app" || bad "$(cat "$work/open-unknown.json")"
[ "$(json 'v["ok"] is False and v["error"]=="unknown-app"' < "$work/open-bad.json")" = True ] && ok "--open-app of a non-package: unknown-app" || bad "$(cat "$work/open-bad.json")"

# C3′, no mirror yet: it opens with the app in it
[ "$(json 'v["ok"] and v["where"]=="here" and v["window"]=="screen" and v["class"]=="ewe-mobile-screen" and v["mirror"]=="opened" and bool(v["pid"])' < "$work/open-asleep.json")" = True ] \
  && ok "--open-app --here, only another phone's mirror up: this phone's screen window opens (window: screen)" || bad "--open-app here: $(cat "$work/open-asleep.json")"
! grep -q "0x5a5a09" "$work/hypr.log" && ok "another phone's mirror is never brought forward" || bad "the other phone's window: $(grep 0x5a5a09 "$work/hypr.log")"
sa="$work/scrcpy-asleep.log"
grep -q "^SDL_APP_ID=ewe-mobile-screen$" "$sa" && grep -q "^ARG --start-app=org.signal$" "$sa" && grep -q "^ARG --window-title=Pixel 9$" "$sa" \
  && grep -q "^ARG --serial=adb-FAKE0001-abcdef._adb-tls-connect._tcp$" "$sa" \
  && ok "scrcpy: the mirror (class ewe-mobile-screen, the phone's name) with --start-app=<package>" || bad "scrcpy app args: $(cat "$sa")"
! grep -qE "^ARG (--new-display|--flex-display|--no-vd-system-decorations|--start-app=\+)" "$work/scrcpy.log" "$sa" && ! grep -q "^SDL_APP_ID=ewe-mobile-app-" "$work/scrcpy.log" "$sa" \
  && ok "no virtual display, no force-stop, no ewe-mobile-app-* window" || bad "old per-app window: $(grep -h "new-display\|start-app=+\|ewe-mobile-app-" "$work/scrcpy.log" "$sa")"
grep -q "^adb -s adb-FAKE0001-abcdef._adb-tls-connect._tcp shell input keyevent KEYCODE_WAKEUP$" "$work/adb-asleep.log" \
  && grep -q "^ARG --keep-active$" "$sa" && grep -q "^ARG --turn-screen-off$" "$sa" \
  && ok "the phone asleep: woken first, kept awake, its own screen left dark" || bad "asleep: $(cat "$work/adb-asleep.log" "$sa" 2>&1)"
# C11: the mirror's sound
grep -q "^ARG --audio-buffer=150$" "$sa" && grep -q "^ARG --video-buffer=100$" "$sa" && grep -q "^ARG --audio-buffer=150$" "$work/scrcpy.log" && grep -q "^ARG --video-buffer=100$" "$work/scrcpy.log" \
  && ok "C11: smooth sound by default (--audio-buffer=150 --video-buffer=100)" || bad "sound buffers: $(cat "$work/scrcpy.log" "$sa")"
! grep -qE "^ARG (--no-clipboard-autosync|--audio-source)" "$work/scrcpy.log" "$sa" && ok "C9/C11: never --no-clipboard-autosync, never --audio-source" || bad "clipboard or audio source cut"
# C9 on the way: the first verb that sees the link up (--apps) grants, once
grep -q "shell pm list packages io.github.prj786.ewemobile$" "$work/adb.log" \
  && grep -q "shell dumpsys package io.github.prj786.ewemobile.debug$" "$work/adb.log" \
  && [ "$(grep -c "shell pm grant io.github.prj786.ewemobile.debug android.permission.READ_LOGS$" "$work/adb.log")" = 1 ] \
  && [ "$(grep -c "shell appops set io.github.prj786.ewemobile.debug SYSTEM_ALERT_WINDOW allow$" "$work/adb.log")" = 1 ] \
  && grep -qx "ewe:clipboard" "$work/trigger.log" \
  && ok "C9: the link up → READ_LOGS and the overlay granted (checked first, once), ewe:clipboard sent" || bad "grant: $(grep -h "pm \|appops\|dumpsys package" "$work/adb.log"; cat "$work/trigger.log")"
[ "$(json 'v["v"]==2 and v["state"]=="granted" and v["app"]=="io.github.prj786.ewemobile.debug"' < "$XDG_CACHE_HOME/ewe-mobile/abc123/clipboard.json")" = True ] \
  && ok "C9: what was found kept for the page (clipboard.json)" || bad "clipboard.json: $(cat "$XDG_CACHE_HOME/ewe-mobile/abc123/clipboard.json" 2>&1)"
! grep -q "pm list packages\|dumpsys package\|pm grant\|appops" "$work/adb-asleep.log" && [ "$(grep -cx "ewe:clipboard" "$work/trigger.log")" = 1 ] \
  && ok "C9: done once — later verbs ask the phone nothing more" || bad "asked again: $(grep -h "pm \|appops\|dumpsys package" "$work/adb-asleep.log")"
! grep -q "force-stop" "$work/adb.log" "$work/adb-asleep.log" && ok "never am force-stop" || bad "am force-stop was sent"

# C3′, the mirror up: the app starts over adb, the window comes forward
[ "$(json 'v["ok"] and v["where"]=="here" and v["window"]=="screen" and v["mirror"]=="focused" and v["pid"] is None' < "$work/open-auto.json")" = True ] \
  && ok "--open-app (auto, adb connected) with the mirror up: focused, no new scrcpy" || bad "--open-app auto: $(cat "$work/open-auto.json")"
grep -q "^adb -s adb-FAKE0001-abcdef._adb-tls-connect._tcp shell cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER com.whatsapp$" "$work/adb.log" \
  && grep -q "^adb -s adb-FAKE0001-abcdef._adb-tls-connect._tcp shell am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n com.whatsapp/.Main$" "$work/adb.log" \
  && ok "… the app started on the phone's screen (its launcher activity, as argv)" || bad "no am start: $(cat "$work/adb.log")"
grep -q '^dispatch hl.dsp.window.move({ workspace = 4, window = "address:0x5a5a02", follow = false })$' "$work/hypr.log" \
  && grep -q '^dispatch hl.dsp.focus({ window = "address:0x5a5a02" })$' "$work/hypr.log" \
  && ok "… the minimized mirror brought back to the workspace and focused (Lua dispatch, by address)" || bad "hyprland: $(cat "$work/hypr.log" 2>&1)"
! grep -q "^ARG --start-app=com.whatsapp$" "$work/scrcpy.log" && ok "… and no second mirror for it" || bad "a second scrcpy for com.whatsapp"
[ "$(json 'v["ok"] is False and v["error"]=="unknown-app"' < "$work/open-gone.json")" = True ] && ok "an app the phone lacks, mirror up: unknown-app" || bad "$(cat "$work/open-gone.json")"
[ "$(json 'v["ok"] and v["mirror"]=="focused" and v["pid"] is None' < "$work/screen-up.json")" = True ] && ok "--screen with the mirror up: brought forward, not opened twice" || bad "--screen up: $(cat "$work/screen-up.json")"
[ "$(json 'v["ok"] and v["mirror"]=="running" and v["pid"] is None' < "$work/screen-refused.json")" = True ] && ok "Hyprland refused the focus: said as running, not focused" || bad "--screen refused: $(cat "$work/screen-refused.json")"
[ "$(json 'v["ok"] and v["where"]=="here" and v["mirror"]=="running"' < "$work/open-running.json")" = True ] \
  && grep -q "shell am start .* -n com.google.android.calculator/.Main$" "$work/adb.log" \
  && ok "no Hyprland, the mirror's scrcpy running: the app starts in it (running)" || bad "running: $(cat "$work/open-running.json")"
[ "$(grep -c "^SDL_APP_ID=" "$work/scrcpy-asleep.log")" = 1 ] && [ "$(grep -c "^SDL_APP_ID=" "$work/scrcpy.log")" = 1 ] \
  && ok "one mirror at a time: two scrcpy starts in all (the asleep app, then --screen)" || bad "scrcpy starts: $(grep -c "^SDL_APP_ID=" "$work/scrcpy.log" "$work/scrcpy-asleep.log")"

[ "$(json 'v["ok"] and v["class"]=="ewe-mobile-screen" and v["title"]=="Pixel 9" and v["mirror"]=="opened"' < "$work/screen.json")" = True ] && ok "--screen: class ewe-mobile-screen, the phone's name" || bad "--screen: $(cat "$work/screen.json")"
grep -q "^SDL_APP_ID=ewe-mobile-screen$" "$work/scrcpy.log" && grep -q "^ARG --window-title=Pixel 9$" "$work/scrcpy.log" && ! grep -q "^ARG --start-app" "$work/scrcpy.log" \
  && ok "scrcpy (screen): SDL_APP_ID=ewe-mobile-screen, title = the phone's name, no app" || bad "scrcpy screen args: $(cat "$work/scrcpy.log")"
[ "$(json 'v["ok"] is False and v["error"]=="no-device"' < "$work/apps-nobody.json")" = True ] && ok "--apps --device nobody: no-device" || bad "$(cat "$work/apps-nobody.json")"
[ "$(json 'v["ok"] and v["adb"]' < "$work/apps-slow.json")" = True ] && grep -q "dumpsys package" "$work/adb-slow.log" && [ "$(cat "$work/apps-slow.ms")" -lt 6500 ] \
  && ok "a slow phone: --apps answers in $(cat "$work/apps-slow.ms") ms (the grant's look gets 4 s)" || bad "slow: $(cat "$work/apps-slow.ms") ms, $(cat "$work/apps-slow.json")"
[ ! -e "$work/cache-slow/ewe-mobile/abc123/clipboard.json" ] && ok "… and a look that ran out is not written down" || bad "slow memo: $(cat "$work/cache-slow/ewe-mobile/abc123/clipboard.json")"
grep -q "^adb -s adb-FAKE0001-abcdef._adb-tls-connect._tcp shell dumpsys power" "$work/adb.log" && ok "the phone's screen state asked before an app opens" || bad "no screen-state question: $(cat "$work/adb.log")"
! grep -q "KEYCODE_WAKEUP" "$work/adb.log" && ! grep -q "^ARG --turn-screen-off$" "$work/scrcpy.log" \
  && ok "a phone in use is left alone (no wake key, its screen stays on)" || bad "woke or darkened a phone in use: $(grep -h "WAKEUP\|turn-screen-off" "$work/adb.log" "$work/scrcpy.log")"
! grep -q "kill-server" "$work/adb.log" && ok "a headless verb never kills the adb server" || bad "kill-server from a verb"
[ "$(cat "$work/owners")" = 1 ] && ok "the stand-in was the only kdeconnect on the private bus" || bad "owners: $(cat "$work/owners")"

[ "$fail" = 0 ] && echo "all good"
exit $fail
