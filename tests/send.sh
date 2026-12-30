#!/usr/bin/env bash
# Sending to the phone and Watch here, end to end on a private bus
# (docs/FEATURE-RICH.md C7, C8): the built binary's `--send`, `--send-text`,
# `--watch-here`, `--watch-on-phone`, and the runcommand entry `--apps`
# writes for a phone that runs ewe Mobile for Android.
#
# A stand-in kdeconnectd (tests/standin-daemon.py + standin_extras.py) with
# one phone, stand-in players on this computer (tests/standin-players.py),
# fake curl / ewe-browser / xdg-open / adb / scrcpy on PATH (tests/fakebin:
# no network, nothing opens), a throwaway HOME and XDG_CONFIG_HOME — the real
# ~/.config/kdeconnect is never touched. Every call the daemon, a player or
# a fake got lands in one log, in order.
#
#   tests/send.sh [path-to-binary]      default: target/release/ewe-mobile
#
# Needs dbus-run-session and python's dbus + gi; PySide6 for the Qt check of
# the runcommand file (skipped without it). Exits 0 with "skip" otherwise.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v dbus-run-session >/dev/null || { echo "skip  no dbus-run-session"; exit 0; }
python3 -c 'import dbus, gi' 2>/dev/null || { echo "skip  python dbus/gi missing"; exit 0; }
bin="${1:-target/release/ewe-mobile}"
[ -x "$bin" ] || { echo "skip  no binary at $bin — build it with: cargo build --release -p ewe-mobile"; exit 0; }
bin="$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")"
repo="$PWD"

work="$(mktemp -d -t ewe-mobile-send.XXXXXX)"
export work bin repo
trap 'rm -rf "$work"' EXIT
export HOME="$work/home" XDG_CONFIG_HOME="$work/home/.config" XDG_CACHE_HOME="$work/home/.cache" \
  XDG_DATA_HOME="$work/home/.local/share" XDG_RUNTIME_DIR="$work/run"
mkdir -p "$HOME/.android" "$XDG_RUNTIME_DIR" "$work/files/folder" "$work/out"
printf '\n\x13adb-FAKE0001-abcdef' > "$HOME/.android/adb_known_hosts.pb"
export PATH="$repo/tests/fakebin:$PATH"
export EWE_MOBILE_NO_DAEMON=1 FAKE_BROWSER_PID=4242 FAKE_SCRCPY_SLEEP=1
printf 'a photo' > "$work/files/photo 1.jpg"
printf 'some notes' > "$work/files/notes.txt"
cat > "$work/tabs.json" <<'EOF'
{"ok":true,"running":true,"tabs":[
 {"id":"1","title":"Files","url":"app://files/?path=%2Fhome","kind":"files","audible":false},
 {"id":"2","title":"Suliko - YouTube","url":"https://www.youtube.com/watch?v=aaaaaaaaaaa","kind":"page","audible":true},
 {"id":"3","title":"Mail","url":"https://mail.example/","kind":"page","audible":false}]}
EOF
export FAKE_BROWSER_TABS="$work/tabs.json"

fail=0
ok()  { echo "ok    $1"; }
bad() { echo "FAIL  $1"; fail=1; }
json() { python3 -I -c 'import json,sys; v=json.loads(sys.stdin.read()); print(eval(sys.argv[1]))' "$1"; }
# the calls of one case, one JSON or fake line each
calls() { cat "$work/out/$1.calls" 2>/dev/null || true; }

YT='{"player":"YouTube","title":"Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)","artist":"Rick Astley","position":64000,"isPlaying":true,"length":213000}'
YTM='{"player":"YouTube Music","title":"Never Gonna Give You Up (2022 Remaster)","artist":"Rick Astley","position":5500,"isPlaying":true}'
YT_UNKNOWN='{"player":"YouTube","title":"How sheep are sheared","artist":"Wool Works","position":1000,"isPlaying":true}'
SPOTIFY='{"player":"Spotify","title":"Suliko","artist":"Trio Mandili","position":1000,"isPlaying":true}'

# one case: a fresh stand-in (media JSON, players scene, extra env), one
# verb, its output in out/<name>.json and every call in out/<name>.calls
case_() {
  local name="$1" media="$2" scene="$3"; shift 3
  local envs=() ; while [ "$1" != "--" ]; do envs+=("$1"); shift; done; shift
  dbus-run-session -- env "${envs[@]}" bash -c '
    name="$1"; media="$2"; scene="$3"; shift 3
    export STANDIN_CALL_LOG="$work/out/$name.calls" FAKE_EVENTS="$work/out/$name.calls" STANDIN_MEDIA="$media"
    export FAKE_SCRCPY_LOG="$work/out/$name.scrcpy" FAKE_ADB_LOG="$work/out/$name.adb"
    python3 "$repo/tests/standin-daemon.py" "$repo/tests/fixtures/c1-apps.json" "$work/trigger.log" ${STOCK:+--stock} > "$work/standin.log" 2>&1 &
    d=$!
    python3 "$repo/tests/standin-players.py" "$scene" > "$work/players.log" 2>&1 &
    p=$!
    for _ in $(seq 1 50); do grep -q "stand-in up" "$work/standin.log" 2>/dev/null && grep -q "players up" "$work/players.log" 2>/dev/null && break; sleep 0.1; done
    (cd "$work/files" && "$bin" "$@") > "$work/out/$name.json" 2> "$work/out/$name.err"
    sleep 0.3 # a signal or a fake still writing
    busctl --user list --acquired 2>/dev/null | grep -c "^org.kde.kdeconnect " > "$work/out/$name.owners" || true
    kill $d $p 2>/dev/null; wait $d $p 2>/dev/null || true
  ' _ "$name" "$media" "$scene" "$@"
}

# ── an empty bus: no phone, said in JSON, exit 0, no daemon started ─────────
for verb in "--send notes.txt" "--send-text hi" "--watch-here" "--watch-on-phone"; do
  out="$(cd "$work/files" && dbus-run-session -- "$bin" $verb 2>/dev/null)" && ok "$verb on an empty bus exits 0" || bad "$verb exits 0"
  [ "$(printf '%s' "$out" | json 'v["ok"] is False and v["error"]=="no-device" and bool(v["message"])')" = True ] \
    && ok "$verb on an empty bus: no-device, in words" || bad "$verb on an empty bus: $out"
  out="$(cd "$work/files" && dbus-run-session -- sh -c "\"$bin\" $verb >/dev/null 2>&1; busctl --user list --acquired 2>/dev/null | grep -c org.kde.kdeconnect || true")"
  [ "${out:-0}" = 0 ] && ok "$verb did not start the daemon" || bad "$verb started the daemon"
done

# ── C7: --send, --send-text ─────────────────────────────────────────────────
case_ send '{}' none -- --send "$work/files/photo 1.jpg" notes.txt https://example.org/a?b=1 folder nowhere.txt mailto:you@example.org --device abc123
case_ send-none '{}' none -- --send
case_ send-folder '{}' none -- --send folder
case_ send-text '{}' none -- --send-text "hello, phone — ok?"
case_ send-text-empty '{}' none -- --send-text "   "
case_ send-nobody '{}' none -- --send notes.txt --device nobody
case_ send-away '{}' none STANDIN_AWAY=1 -- --send notes.txt
case_ send-text-away '{}' none STANDIN_AWAY=1 -- --send-text hi
case_ send-dashes '{}' none -- --send -- notes.txt

for f in "$work"/out/send*.json; do
  [ "$(wc -l < "$f")" -eq 1 ] && ok "$(basename "$f" .json): one JSON line" || bad "$(basename "$f"): $(cat "$f")"
done
[ "$(json 'v["ok"] and v["device"]=="abc123" and v["name"]=="Pixel 9" and v["sent"]==[__import__("os").environ["work"] + "/files/photo 1.jpg", "notes.txt", "https://example.org/a?b=1"]' < "$work/out/send.json")" = True ] \
  && ok "--send: the files and the link went, as given, to Pixel 9" || bad "--send: $(cat "$work/out/send.json")"
[ "$(json 'v["failed"]==[{"target":"folder","error":"not-a-file"},{"target":"nowhere.txt","error":"not-a-file"},{"target":"mailto:you@example.org","error":"bad-url"}]' < "$work/out/send.json")" = True ] \
  && ok "--send: a folder and a missing file are not-a-file, mailto: is bad-url" || bad "--send failed: $(cat "$work/out/send.json")"
want="{\"call\": \"shareUrls\", \"sig\": \"as\", \"urls\": [\"file://$work/files/photo%201.jpg\", \"file://$work/files/notes.txt\"]}"
calls send | grep -qxF "$want" && ok "share.shareUrls(as): both files in one call, absolute file:// URLs" || bad "shareUrls: $(calls send)"
calls send | grep -qxF '{"call": "shareUrl", "sig": "s", "url": "https://example.org/a?b=1"}' && ok "share.shareUrl(s): the link" || bad "shareUrl: $(calls send)"
[ "$(calls send | grep -c '"call": "share')" = 2 ] && ok "… and nothing else was shared" || bad "share calls: $(calls send)"
[ "$(json 'v["ok"] is False and v["error"]=="nothing-to-send" and bool(v["message"])' < "$work/out/send-none.json")" = True ] && ok "--send with nothing: nothing-to-send" || bad "$(cat "$work/out/send-none.json")"
[ "$(json 'v["ok"] is False and v["error"]=="nothing-to-send" and v["failed"]==[{"target":"folder","error":"not-a-file"}]' < "$work/out/send-folder.json")" = True ] \
  && [ -z "$(calls send-folder | grep share || true)" ] && ok "--send of a folder alone: nothing-to-send, nothing shared" || bad "$(cat "$work/out/send-folder.json")"
[ "$(json 'v=={"ok":True,"device":"abc123","name":"Pixel 9"}' < "$work/out/send-text.json")" = True ] \
  && [ "$(calls send-text | python3 -I -c 'import json,sys; print([json.loads(l) for l in sys.stdin] == [{"call": "shareText", "sig": "s", "text": "hello, phone \u2014 ok?"}])')" = True ] \
  && ok "--send-text: share.shareText(s), the text as it was" || bad "--send-text: $(cat "$work/out/send-text.json") $(calls send-text)"
[ "$(json 'v["error"]=="nothing-to-send"' < "$work/out/send-text-empty.json")" = True ] && ok "--send-text of spaces: nothing-to-send" || bad "$(cat "$work/out/send-text-empty.json")"
[ "$(json 'v["ok"] is False and v["error"]=="no-device"' < "$work/out/send-nobody.json")" = True ] && ok "--send --device nobody: no-device" || bad "$(cat "$work/out/send-nobody.json")"
for c in send-away send-text-away; do
  [ "$(json 'v["ok"] is False and v["error"]=="away" and "Pixel 9" in v["message"]' < "$work/out/$c.json")" = True ] \
    && [ -z "$(calls $c | grep share || true)" ] && ok "$c: away, nothing shared" || bad "$c: $(cat "$work/out/$c.json") $(calls $c)"
done
[ "$(json 'v["ok"] and v["sent"]==["notes.txt"]' < "$work/out/send-dashes.json")" = True ] && ok "--send -- <file>: after --, names are files" || bad "$(cat "$work/out/send-dashes.json")"

# ── C8, phone → PC: --watch-here ────────────────────────────────────────────
# the stand-in phone stops 3 s after it was read (64 s → 67 s), as a phone
# that plays on until it hears does
case_ wh-yt "$YT" none -- --watch-here
case_ wh-ytm "$YTM" none -- --watch-here --device abc123
case_ wh-yt-lockup "$YT" none FAKE_CURL_PAGE="$repo/tests/fixtures/yt-search-lockup.html" -- --watch-here
case_ wh-unknown-adb "$YT_UNKNOWN" none -- --watch-here
case_ wh-unknown "$YT_UNKNOWN" none FAKE_ADB_OFFLINE=1 -- --watch-here
case_ wh-offline "$YT" none FAKE_CURL_FAIL=1 FAKE_ADB_OFFLINE=1 -- --watch-here
case_ wh-spotify-adb "$SPOTIFY" none -- --watch-here
case_ wh-spotify "$SPOTIFY" none FAKE_ADB_OFFLINE=1 -- --watch-here
case_ wh-nothing '{"player":"","title":""}' none -- --watch-here
case_ wh-away "$YT" none STANDIN_AWAY=1 -- --watch-here
case_ wh-nobrowser "$YT" none FAKE_BROWSER_FAIL=1 -- --watch-here
case_ wh-nopause "$YT" none STANDIN_PAUSE_FAILS=1 -- --watch-here
case_ wh-paused "${YT/\"isPlaying\":true/\"isPlaying\":false}" none -- --watch-here
case_ wh-slow "$YT" none FAKE_BROWSER_HANG=1 -- --watch-here

for c in wh-yt wh-ytm wh-yt-lockup wh-unknown-adb wh-unknown wh-offline wh-spotify-adb wh-spotify wh-nothing wh-away wh-nobrowser wh-nopause wh-paused wh-slow; do
  [ "$(wc -l < "$work/out/$c.json")" -eq 1 ] || bad "$c: not one line: $(cat "$work/out/$c.json")"
done
# what happened, in order: Pause/Play (the phone), curl, open (ewe-browser), xdg-open
steps() {
  calls "$1" | python3 -I -c '
import json, sys
out = []
for l in sys.stdin:
    if l.startswith("{"):
        v = json.loads(l)
        if v.get("call") == "sendAction": out.append(v["action"])
    else:
        out.append({"curl": "curl", "ewe-browser": "open", "xdg-open": "xdg-open"}[l.split()[0]])
print(" ".join(out))'
}
url='https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=67'
title='Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)'
[ "$(json "v=={'ok':True,'via':'web','url':'$url','title':'$title','paused':True}" < "$work/out/wh-yt.json")" = True ] \
  && ok "--watch-here (YouTube): via web, the video where the phone really stopped (67 s), paused" || bad "wh-yt: $(cat "$work/out/wh-yt.json")"
[ "$(steps wh-yt)" = "Pause curl open" ] && calls wh-yt | grep -qxF "ewe-browser open [$url]" \
  && ok "… the phone paused first, then the search, then ewe-browser open <url>" || bad "wh-yt steps: $(steps wh-yt) — $(calls wh-yt)"
c="$(calls wh-yt | grep '^curl')"
[[ "$c" == *"[--max-time] [8]"* && "$c" == *"[--url] [https://www.youtube.com/results?search_query=Rick+Astley+-+Never+Gonna+Give+You+Up+%28Official+Video%29+%284K+Remaster%29+Rick+Astley]"* && "$c" == *"[--proto] [=https]"* && "$c" == *"[--globoff]"* ]] \
  && ok "… curl: argv, 8 s, https only, no globbing, the title and channel percent-encoded" || bad "curl argv: $c"
[ "$(json "v['ok'] and v['via']=='web' and v['url']=='https://music.youtube.com/watch?v=3BFTio5296w&t=8'" < "$work/out/wh-ytm.json")" = True ] \
  && ok "--watch-here (YouTube Music): music.youtube.com, the remaster by its own title" || bad "wh-ytm: $(cat "$work/out/wh-ytm.json")"
[ "$(json "v['ok'] and v['via']=='web' and v['url']=='$url'" < "$work/out/wh-yt-lockup.json")" = True ] \
  && ok "--watch-here on the newer page format (lockupViewModel): the same video" || bad "wh-yt-lockup: $(cat "$work/out/wh-yt-lockup.json")"
[ "$(json 'v=={"ok":True,"via":"screen"}' < "$work/out/wh-unknown-adb.json")" = True ] && [ "$(steps wh-unknown-adb)" = "Pause curl Play" ] \
  && grep -q "^SDL_APP_ID=ewe-mobile-screen$" "$work/out/wh-unknown-adb.scrcpy" \
  && ok "--watch-here (YouTube, no such video, adb up): the phone plays on, the mirror" || bad "wh-unknown-adb: $(cat "$work/out/wh-unknown-adb.json") $(steps wh-unknown-adb)"
s='https://www.youtube.com/results?search_query=How+sheep+are+sheared+Wool+Works'
[ "$(json "v['ok'] is False and v['error']=='cannot-move' and v['via']=='search' and v['url']=='$s' and bool(v['message'])" < "$work/out/wh-unknown.json")" = True ] \
  && [ "$(steps wh-unknown)" = "Pause curl Play open" ] && calls wh-unknown | grep -qxF "ewe-browser open [$s]" \
  && ok "--watch-here (YouTube, no such video, no adb): the phone plays on, cannot-move, the search here" || bad "wh-unknown: $(cat "$work/out/wh-unknown.json") $(steps wh-unknown)"
[ "$(json "v['error']=='cannot-move' and v['via']=='search'" < "$work/out/wh-offline.json")" = True ] && [ "$(steps wh-offline)" = "Pause curl Play open" ] \
  && ok "--watch-here (YouTube unreachable, no adb): the phone plays on, the search page" || bad "wh-offline: $(cat "$work/out/wh-offline.json") $(steps wh-offline)"
[ "$(json 'v=={"ok":True,"via":"screen"}' < "$work/out/wh-spotify-adb.json")" = True ] && [ -z "$(steps wh-spotify-adb)" ] \
  && grep -q "^SDL_APP_ID=ewe-mobile-screen$" "$work/out/wh-spotify-adb.scrcpy" \
  && ok "--watch-here (Spotify, adb up): the mirror; no pause, no search" || bad "wh-spotify-adb: $(cat "$work/out/wh-spotify-adb.json") $(steps wh-spotify-adb)"
[ "$(json 'v["ok"] is False and v["error"]=="cannot-move" and "via" not in v and "YouTube" in v["message"]' < "$work/out/wh-spotify.json")" = True ] \
  && [ -z "$(steps wh-spotify)" ] && ok "--watch-here (Spotify, no adb): cannot-move, nothing done" || bad "wh-spotify: $(cat "$work/out/wh-spotify.json") $(steps wh-spotify)"
[ "$(json 'v["error"]=="nothing-playing"' < "$work/out/wh-nothing.json")" = True ] && ok "--watch-here with nothing playing: nothing-playing" || bad "$(cat "$work/out/wh-nothing.json")"
[ "$(json 'v["error"]=="away"' < "$work/out/wh-away.json")" = True ] && [ -z "$(calls wh-away)" ] && ok "--watch-here, phone away: away, nothing done" || bad "$(cat "$work/out/wh-away.json") $(calls wh-away)"
[ "$(json "v['ok'] and v['via']=='web'" < "$work/out/wh-nobrowser.json")" = True ] && [ "$(steps wh-nobrowser)" = "Pause curl open xdg-open" ] \
  && calls wh-nobrowser | grep -qxF "xdg-open [$url]" \
  && ok "--watch-here, ewe-browser says no: xdg-open" || bad "wh-nobrowser: $(cat "$work/out/wh-nobrowser.json") $(steps wh-nobrowser)"
[ "$(json "v=={'ok':True,'via':'web','url':'https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=65','title':'$title','paused':False}" < "$work/out/wh-nopause.json")" = True ] \
  && [ "$(steps wh-nopause)" = "Pause curl open" ] \
  && ok "--watch-here, the phone refuses Pause: still opens (read again, + 1 s), says paused: false" || bad "wh-nopause: $(cat "$work/out/wh-nopause.json") $(steps wh-nopause)"
[ "$(json "v['ok'] and v['paused'] is True and v['url']=='https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=64'" < "$work/out/wh-paused.json")" = True ] \
  && [ "$(steps wh-paused)" = "curl open" ] \
  && ok "--watch-here, already paused on the phone: no Pause sent, its exact position" || bad "wh-paused: $(cat "$work/out/wh-paused.json") $(steps wh-paused)"
[ "$(json "v['ok'] and v['via']=='web'" < "$work/out/wh-slow.json")" = True ] && [ "$(steps wh-slow)" = "Pause curl open" ] \
  && ok "--watch-here, ewe-browser still busy at the time limit: taken as opening, no xdg-open (no second page)" || bad "wh-slow: $(cat "$work/out/wh-slow.json") $(steps wh-slow)"

# ── C8, PC → phone: --watch-on-phone ────────────────────────────────────────
case_ wop-browser '{}' browser -- --watch-on-phone --device abc123
case_ wop-firefox '{}' firefox -- --watch-on-phone
case_ wop-none '{}' none -- --watch-on-phone
case_ wop-nourl '{}' nourl -- --watch-on-phone
case_ wop-away '{}' browser STANDIN_AWAY=1 -- --watch-on-phone

u='https://www.youtube.com/watch?v=aaaaaaaaaaa&t=61'
[ "$(json "v=={'ok':True,'url':'$u','player':'Chromium'}" < "$work/out/wop-browser.json")" = True ] \
  && ok "--watch-on-phone (the ewe browser playing): its audible tab, at 61 s" || bad "wop-browser: $(cat "$work/out/wop-browser.json")"
[ "$(calls wop-browser | grep -E '"call": "(shareUrl|Pause)"' | tr '\n' ' ')" = "{\"call\": \"shareUrl\", \"sig\": \"s\", \"url\": \"$u\"} {\"call\": \"Pause\", \"player\": \"ewe-browser\", \"sig\": \"\"} " ] \
  && ok "… share.shareUrl to the phone, then Pause on the browser only (not Firefox, not the phone's own player)" || bad "wop-browser calls: $(calls wop-browser)"
[ "$(json "v=={'ok':True,'url':'https://vimeo.com/76979871#t=90s','player':'Mozilla Firefox'}" < "$work/out/wop-firefox.json")" = True ] \
  && calls wop-firefox | grep -qxF '{"call": "Pause", "player": "firefox", "sig": ""}' \
  && ok "--watch-on-phone (Firefox paused on Vimeo): xesam:url, #t=90s, paused" || bad "wop-firefox: $(cat "$work/out/wop-firefox.json") $(calls wop-firefox)"
[ "$(json 'v["ok"] is False and v["error"]=="nothing-playing"' < "$work/out/wop-none.json")" = True ] \
  && calls wop-none | grep -qxF '{"call": "sendPing", "sig": "s", "text": "Nothing on stand-in can move to the phone"}' \
  && ! calls wop-none | grep -q shareUrl \
  && ok "--watch-on-phone with nothing playing: nothing-playing, the phone told so (ping)" || bad "wop-none: $(cat "$work/out/wop-none.json") $(calls wop-none)"
[ "$(json 'v["ok"] is False and v["error"]=="no-url" and "mpv" in v["message"]' < "$work/out/wop-nourl.json")" = True ] \
  && calls wop-nourl | grep -q '"call": "sendPing"' && ! calls wop-nourl | grep -q '"call": "Pause"' \
  && ok "--watch-on-phone (mpv, a file): no-url, pinged, not paused" || bad "wop-nourl: $(cat "$work/out/wop-nourl.json") $(calls wop-nourl)"
[ "$(json 'v["error"]=="away"' < "$work/out/wop-away.json")" = True ] && [ -z "$(calls wop-away)" ] && ok "--watch-on-phone, phone away: away, nothing done" || bad "$(cat "$work/out/wop-away.json")"

# ── the runcommand entry (C8): written by --apps for a phone with ewe Mobile ────
rc="$XDG_CONFIG_HOME/kdeconnect/abc123/kdeconnect_runcommand/config"
case_ rc-first '{}' none -- --apps
[ -f "$rc" ] && ok "--apps wrote the runcommand entry under XDG_CONFIG_HOME" || bad "no $rc"
calls rc-first | grep -qxF '{"signal": "configChanged", "path": "/kdeconnect/abc123/kdeconnect_runcommand"}' \
  && ok "… and said configChanged on /kdeconnect/abc123/kdeconnect_runcommand" || bad "no configChanged: $(calls rc-first)"
case_ rc-again '{}' none -- --apps
! calls rc-again | grep -q configChanged && ok "a second --apps: nothing to change, no signal" || bad "signalled again: $(calls rc-again)"
cp "$rc" "$work/ours.ini"
rm -f "$rc"
case_ rc-stock '{}' none STOCK=1 -- --apps
[ ! -e "$rc" ] && ! calls rc-stock | grep -q configChanged && ok "a phone without ewe Mobile (stock app): no entry" || bad "stock phone got an entry"

if python3 -I -c 'import PySide6.QtCore' 2>/dev/null; then
  # someone's own command, written by Qt itself, must survive our merge
  python3 -I - "$rc" <<'EOF'
import json, sys
from PySide6.QtCore import QSettings, QByteArray
s = QSettings(sys.argv[1], QSettings.IniFormat)
mine = {"lock1": {"name": "Lock — ünïcode", "command": "loginctl lock-session; echo \"done\" \\ ok"}}
s.setValue("commands", QByteArray(json.dumps(mine, ensure_ascii=False, separators=(",", ":")).encode()))
s.sync()
EOF
  case_ rc-merge '{}' none -- --apps
  out="$(python3 -I - "$rc" "$work/ours.ini" "$work/qt.ini" <<'EOF'
import json, sys
from PySide6.QtCore import QSettings, QByteArray
def read(p):
    v = QSettings(p, QSettings.IniFormat).value("commands")
    assert isinstance(v, QByteArray), type(v)
    return json.loads(bytes(v).decode())
merged = read(sys.argv[1])
ours = read(sys.argv[2])
want = {"name": "Watch here (ewe)", "command": "ewe-mobile --watch-on-phone --device abc123"}
assert ours == {"ewe-watch-on-phone": want}, ours
assert merged["ewe-watch-on-phone"] == want, merged
assert merged["lock1"] == {"name": "Lock — ünïcode", "command": "loginctl lock-session; echo \"done\" \\ ok"}, merged
# Qt writing the same JSON gives the same bytes as ours
q = QSettings(sys.argv[3], QSettings.IniFormat)
q.setValue("commands", QByteArray(json.dumps(merged, ensure_ascii=False, separators=(",", ":"), sort_keys=True).encode()))
q.sync()
print(open(sys.argv[1], "rb").read() == open(sys.argv[3], "rb").read())
EOF
)" && [ "$out" = True ] && ok "PySide6 (Qt $(python3 -I -c 'import PySide6.QtCore as q; print(q.qVersion())')) reads our file as a QByteArray; the merge kept Qt's own entry; byte for byte what Qt writes" \
    || bad "Qt check: $out — $(cat "$rc")"
  calls rc-merge | grep -q configChanged && ok "… the merge said configChanged" || bad "merge: no signal"
else
  echo "skip  the Qt check (no PySide6)"
fi
for c in send wh-yt wop-browser rc-first; do
  [ "$(cat "$work/out/$c.owners")" = 1 ] || bad "$c: owners $(cat "$work/out/$c.owners")"
done
ok "the stand-in was the only kdeconnect on each private bus"
# nothing but the config itself (none at all without PySide6: the stock
# phone's case removed it and the Qt merge, skipped, writes it again)
[ -z "$(ls -A "$(dirname "$rc")" | grep -vx config)" ] && ok "no temp file left beside the runcommand config" || bad "left: $(ls -A "$(dirname "$rc")")"

[ "$fail" = 0 ] && echo "all good"
exit $fail
