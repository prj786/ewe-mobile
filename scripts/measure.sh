#!/usr/bin/env bash
# How fast a build of ewe Mobile paints its window, and how much memory it
# holds once it has — and after every page has been opened. Works for any
# binary that opens one window and takes `--page <id>` (the Tauri app,
# /usr/bin/ewe-mobile, or the libewe one): it only looks at the screen and
# at /proc. ewe Settings' scripts/measure.sh (ewe-settings, tag tauri-final;
# Komble's before it), with ewe Mobile's world fenced off.
#
#   scripts/measure.sh <binary> <xdg-config-dir> [app args…]
#
# <xdg-config-dir> is an XDG_CONFIG_HOME holding quickshell/theme-tokens.json
# (make one with `ewe/bin/ewe-theme build --conf /nonexistent --scheme
# ewe-dark --json <dir>/quickshell/theme-tokens.json --css /dev/null`). It is
# COPIED into the fixture home and never written; when it has no ewe/ewe.conf
# the copy gets one naming the tokens' scheme, so a build that asks
# `ewe-theme show` (the Tauri app) wears the same theme as one that reads the
# tokens file.
#
# THE PHONE IS NEVER REACHED. Every run is the app launched:
#   - in its own network namespace (`unshare --user --map-current-user
#     --net`: no network at all, loopback down) — no KDE Connect discovery
#     packet, no adb mDNS, nothing leaves this computer;
#   - on a private session bus (dbus-run-session with a config that has NO
#     service directories: nothing can be D-Bus-activated — not kdeconnectd,
#     not a portal) that never sees the desktop's bus, where the real
#     kdeconnectd lives;
#   - with the repo's stand-in daemon (tests/standin-daemon.py) owning
#     `org.kde.kdeconnect` on that bus before the app starts: one paired
#     "Pixel 9" in reach, running ewe Mobile for Android (the C1 apps list
#     of tests/fixtures/c1-apps.json), so both builds paint the Phone page
#     with something on it rather than an error;
#   - with EWE_MOBILE_NO_DAEMON=1 (the app's own guard: never start
#     kdeconnectd, not even by talking to its name);
#   - in a headless cage (nothing on the screen) with `env -i` and a
#     throwaway home: HOME=$PERF_HOME, XDG_CONFIG_HOME, _DATA_, _CACHE_ and
#     _STATE_HOME inside it (the C2 apps cache, the C4 launcher entries and
#     the runcommand entry the app writes land there), a fresh short
#     XDG_RUNTIME_DIR, no HYPRLAND_INSTANCE_SIGNATURE, no WAYLAND_DISPLAY but
#     cage's own;
#   - with stand-ins first on PATH that print "refused in a measurement run"
#     and exit 1: adb scrcpy sshfs kdeconnectd kdeconnect-cli kdeconnect-app
#     kdeconnect-settings pkexec sudo qs hyprctl systemctl curl xdg-open
#     ewe-browser ewe-files-app komble notify-send gio — no debugging link,
#     no adb server (whose mDNS would look for phones), no browser, no shell;
#   - with the ewe tools ewe Mobile looks up in ~/.config/quickshell/../../bin
#     (= the fixture's bin/) before /usr/bin as Python stand-ins (the app
#     runs them as `python3 <tool>`): ewe-theme passes `show` and
#     `scheme list|show` (read-only) to the real one, ewe-conf passes `get`;
#     every other verb is refused (the launcher setting is never written).
# PERF_PHONE picks what the stand-in daemon is: `here` (default, the phone
# paired and in reach), `away` (paired, out of reach), `stock` (the stock
# KDE Connect app: no apps list), `none` (no daemon on the bus: "The phone
# link isn't running" after the boot's 4 s of looking). Both builds see the
# same, which is what makes the numbers comparable. Click nothing in a real
# build — it is the real app.
#
# What a run measures, in ms from the moment the binary is started:
#   first    the first frame that is not one flat colour (something drawn);
#   painted  the first frame that already looks like the settled window: it
#            differs from the frame at +PERF_SETTLE s in at most 2 % of its
#            pixels;
# and at +PERF_SETTLE s the RSS and PSS (kB, /proc/<pid>/smaps_rollup) of the
# app and every process under it (WebKitWebProcess, WebKitNetworkProcess,
# bwrap, a helper still running…), each and in total — the stand-in daemon
# is not under it and never counted. With PERF_PAGES set, every page is then
# opened the way the shell opens one — a second `<binary> --page <id>`
# handed to the running instance — PERF_PAGE_SECS (default 2) apart, and the
# memory is read again 2 s after the last ("pages"). A frame is grim's grab
# of the whole output, taken back to back as fast as grim goes; its time is
# when grim returned (the frame was on screen by then), so a mark can be late
# by one grab (the median grab time is printed).
#
# Env: PERF_RUNS (default 7) measured runs after PERF_WARMUP (default 1)
# unmeasured ones; PERF_HOME (default: a new temp dir, printed) the fixture
# home — keep it between invocations to measure warm; PERF_SETTLE (default 5)
# seconds; PERF_PAGES="all" (the ten page ids of src/lib/state.svelte.js
# PAGES) or a list of ids; PERF_PHONE (above); PERF_KEEP=<dir> keeps each
# run's app log, its first/painted/settled frames and the frame after each
# page as PNGs there; PERF_STUBS=<dir> goes on PATH right after the
# stand-ins (logging stubs of your own); PERF_EWE_BIN the real ewe tools
# (default: the ewe checkout next to this repo, else /usr/bin);
# PERF_NO_NETNS=1 runs without the network namespace (only where
# unprivileged user namespaces are off — the other fences still hold).
#
# Needs: cage, grim, dbus-run-session + dbus-send, unshare (util-linux, with
# --map-current-user), python3 with PIL, and for the stand-in daemon
# python's dbus + gi (as tests/apps.sh). Nothing is installed or changed
# outside the fixture home (and PERF_KEEP).
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)   # paths given are the caller's: no cd
[ $# -ge 2 ] || { echo "usage: $0 <binary> <xdg-config-dir> [app args…]" >&2; exit 1; }
bin=$(command -v "$1" || true); cfg_src=$2; shift 2
[ -n "$bin" ] && [ -x "$bin" ] || { echo "no binary $1" >&2; exit 1; }
bin=$(realpath "$bin")
[ -d "$cfg_src" ] || { echo "no config dir $cfg_src" >&2; exit 1; }
runs=${PERF_RUNS:-7}
warmup=${PERF_WARMUP:-1}
settle=${PERF_SETTLE:-5}
pages=${PERF_PAGES:-}
[ "$pages" != all ] || pages="phone messages contacts notifications media files screen apps remote devices"
page_secs=${PERF_PAGE_SECS:-2}
phone=${PERF_PHONE:-here}
case "$phone" in here|away|stock|none) ;; *) echo "PERF_PHONE: here, away, stock or none" >&2; exit 1 ;; esac
home=${PERF_HOME:-}
if [ -z "$home" ]; then home=$(mktemp -d /tmp/perf-home.XXXXXX); echo "fixture home: $home" >&2; fi
mkdir -p "$home"
home=$(realpath "$home")
keep=${PERF_KEEP:-}
[ -z "$keep" ] || { mkdir -p "$keep"; keep=$(realpath "$keep"); }
ewe_bin=${PERF_EWE_BIN:-}
if [ -z "$ewe_bin" ]; then
  for d in "$repo/../ewe/bin" "$repo/../../ewe/bin" /usr/bin; do [ -f "$d/ewe-theme" ] && { ewe_bin=$(realpath "$d"); break; }; done
fi
[ -n "$ewe_bin" ] && [ -f "$ewe_bin/ewe-theme" ] || { echo "no ewe-theme (PERF_EWE_BIN=…)" >&2; exit 1; }

# the fence that matters most: no network. Refuse to run without it unless asked.
netns=(unshare --user --map-current-user --net)
if [ -n "${PERF_NO_NETNS:-}" ]; then
  netns=()
  echo "PERF_NO_NETNS: running WITH the network (the bus, the stand-ins and EWE_MOBILE_NO_DAEMON still fence the phone off)" >&2
elif ! "${netns[@]}" true 2>/dev/null; then
  echo "no unprivileged network namespace here (unshare --user --net failed); PERF_NO_NETNS=1 to run without one" >&2
  exit 1
fi

# ── the fixture home ──
mkdir -p "$home/.local/share" "$home/.cache" "$home/.local/state" "$home/bin"
cfg="$home/.config"
rm -rf "$cfg"
cp -a "$(realpath "$cfg_src")" "$cfg"
mkdir -p "$cfg/quickshell"   # ewe_tool's $HOME/.config/quickshell/../../bin needs it to exist
if [ ! -e "$cfg/ewe/ewe.conf" ] && [ -f "$cfg/quickshell/theme-tokens.json" ]; then
  slug=$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["input"]["scheme_slug"])' \
    "$cfg/quickshell/theme-tokens.json" 2>/dev/null || true)
  if [ -n "$slug" ]; then
    mkdir -p "$cfg/ewe"
    printf '[desktop.theme]\nscheme = "%s"\n' "$slug" > "$cfg/ewe/ewe.conf"
  fi
fi
shims="$home/.measure-shims"
mkdir -p "$shims"
for t in adb scrcpy sshfs kdeconnectd kdeconnect-cli kdeconnect-app kdeconnect-settings pkexec sudo qs \
         hyprctl systemctl curl xdg-open ewe-browser ewe-files-app komble notify-send gio; do
  printf '#!/bin/sh\necho "%s: refused in a measurement run" >&2\nexit 1\n' "$t" > "$shims/$t"
  chmod +x "$shims/$t"
done
# the ewe tools ewe Mobile looks up in ~/bin first (run as `python3 <tool>`);
# a verb not on the read-only list is refused
for t in ewe-theme ewe-conf; do
  cat > "$home/bin/$t" <<PY
#!/usr/bin/env python3
import os, sys
tool, args = "$t", sys.argv[1:]
ok = (tool == "ewe-theme" and (args[:1] == ["show"] or args[:2] in (["scheme", "list"], ["scheme", "show"]))) \\
    or (tool == "ewe-conf" and args[:1] == ["get"])
if not ok:
    print(f"{tool} {' '.join(args)}: refused in a measurement run", file=sys.stderr)
    sys.exit(1)
real = "$ewe_bin/" + tool
os.execv(sys.executable, [sys.executable, "-I", real, *args])
PY
  chmod +x "$home/bin/$t"
done
# a session bus on which nothing can be activated: no <servicedir> at all
cat > "$home/.measure-bus.conf" <<'XML'
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <keep_umask/>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
XML

# ── one run: the stand-in daemon, then launch, grab frames until +settle,
#    read memory, open the pages, read memory again, close (runs inside
#    cage; $FRAMES is a tmpfs dir) ──
driver='
set -u
mkdir -p "$FRAMES"
standin=""
if [ "$PHONE" != none ]; then
  extra=""; [ "$PHONE" != stock ] || extra="--stock"
  [ "$PHONE" != away ] || export STANDIN_AWAY=1
  python3 "$STANDIN" "$FIXTURE" "$FRAMES/standin-calls.log" $extra > "$FRAMES/standin.log" 2>&1 &
  standin=$!
  for _ in $(seq 100); do
    dbus-send --session --print-reply --dest=org.freedesktop.DBus / org.freedesktop.DBus.NameHasOwner \
      string:org.kde.kdeconnect 2>/dev/null | grep -q "boolean true" && break
    sleep 0.05
  done
  unset STANDIN_AWAY
fi
start=${EPOCHREALTIME/./}
"$0" "$@" > "$FRAMES/app.log" 2>&1 &
app=$!
end=$((start + SETTLE * 1000000))
i=0
while :; do
  ts=${EPOCHREALTIME/./}
  grim -t ppm "$FRAMES/$i.ppm" 2>/dev/null || rm -f "$FRAMES/$i.ppm"
  te=${EPOCHREALTIME/./}
  [ -e "$FRAMES/$i.ppm" ] && echo "$i $((ts - start)) $((te - start))" >> "$FRAMES/index"
  [ "$te" -ge "$end" ] && break
  i=$((i + 1))
done
descendants() { for c in $(pgrep -P "$1"); do echo "$c"; descendants "$c"; done; }
memory() {
  for p in $app $(descendants $app); do
    [ -r /proc/$p/smaps_rollup ] || continue
    rss=$(awk "/^Rss:/ {print \$2}" /proc/$p/smaps_rollup)
    pss=$(awk "/^Pss:/ {print \$2}" /proc/$p/smaps_rollup)
    name=$(tr "\0" " " < /proc/$p/cmdline | cut -c1-90)
    printf "%s\t%s\t%s\t%s\t%s\n" "$p" "$(cat /proc/$p/comm)" "$rss" "$pss" "$name" >> "$FRAMES/$1"
  done
}
memory memory
if [ -n "$PAGES" ]; then
  for pg in $PAGES; do
    "$0" --page "$pg" > /dev/null 2>&1 &
    second=$!
    sleep "$PAGE_SECS"
    kill $second 2>/dev/null || true
    grim -t ppm "$FRAMES/page-$pg.ppm" 2>/dev/null || true
  done
  sleep 2
  memory memory-pages
fi
kids=$(descendants $app)
kill $app 2>/dev/null
for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 $app 2>/dev/null || break; sleep 0.2; done
kill -9 $app 2>/dev/null
wait $app 2>/dev/null
for k in $kids; do kill $k 2>/dev/null; done
[ -z "$standin" ] || kill $standin 2>/dev/null
true
'

# reads a run's frames: prints one JSON line {first, painted, grab, frames, memory, memory_pages}
cat > "$home/.measure-analyse.py" <<'PY'
import glob, json, os, shutil, sys
from PIL import Image, ImageChops
d, keep, tag = sys.argv[1], sys.argv[2], sys.argv[3]
frames = [(int(i), int(ts) / 1000, int(te) / 1000) for i, ts, te in (l.split() for l in open(os.path.join(d, "index")))]
load = lambda i: Image.open(os.path.join(d, f"{i}.ppm")).convert("RGB")
def changed(a, b):
    diff = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v else 0)
    return diff.histogram()[255] / (a.width * a.height)
last = frames[-1]
settled = load(last[0])
first = painted = None
for i, ts, te in frames:
    im = load(i)
    if first is None:
        lo, hi = zip(*im.getextrema())
        if lo != hi:
            first = (i, te)
    if first is not None and changed(im, settled) <= 0.02:
        painted = (i, te)
        break
grabs = sorted(te - ts for _, ts, te in frames)
def mem(name):
    out = []
    p = os.path.join(d, name)
    if os.path.exists(p):
        for l in open(p):
            pid, comm, rss, pss, cmd = l.rstrip("\n").split("\t")
            out.append({"pid": int(pid), "comm": comm, "rss": int(rss), "pss": int(pss), "cmd": cmd})
    return out
if keep:
    for name, f in (("first", first), ("painted", painted), ("settled", (last[0], last[2]))):
        if f:
            load(f[0]).save(os.path.join(keep, f"{tag}-{name}.png"))
    for p in sorted(glob.glob(os.path.join(d, "page-*.ppm"))):
        Image.open(p).convert("RGB").save(os.path.join(keep, f"{tag}-{os.path.basename(p)[:-4]}.png"))
    for log in ("app.log", "standin.log"):
        if os.path.exists(os.path.join(d, log)):
            shutil.copy(os.path.join(d, log), os.path.join(keep, f"{tag}-{log}"))
print(json.dumps({"first": round(first[1]) if first else None,
                  "painted": round(painted[1]) if painted else None,
                  "settled_at": round(last[2]), "frames": len(frames),
                  "grab": round(grabs[len(grabs) // 2]), "memory": mem("memory"),
                  "memory_pages": mem("memory-pages")}))
PY
# prints a run (one JSON line of the results file), or with --medians all of them
cat > "$home/.measure-report.py" <<'PY'
import json, statistics, sys
mb = lambda kb: f"{kb / 1024:.1f} MB"
tot = lambda m, k: sum(p[k] for p in m)
def per_comm(mem):
    out = {}
    for p in mem:
        o = out.setdefault(p["comm"], {"rss": 0, "pss": 0, "n": 0})
        o["rss"] += p["rss"]; o["pss"] += p["pss"]; o["n"] += 1
    return out
if sys.argv[1] != "--medians":
    r = json.loads(sys.argv[1]); d = r["data"]
    if "error" in d:
        print(f"{r['run']:8} {d['error']}"); sys.exit()
    m, mp = d["memory"], d.get("memory_pages") or []
    print(f"{r['run']:8} first {d['first']} ms  painted {d['painted']} ms  "
          f"pss {mb(tot(m, 'pss'))}  rss {mb(tot(m, 'rss'))}"
          + (f"  after the pages: pss {mb(tot(mp, 'pss'))}  rss {mb(tot(mp, 'rss'))}" if mp else "")
          + f"  ({d['frames']} frames, a grab {d['grab']} ms)")
    for p in m:
        print(f"           pid {p['pid']:<8} {p['comm']:<16} rss {p['rss']:>8} kB  pss {p['pss']:>8} kB  {p['cmd'][:70]}")
    sys.exit()
rows = [json.loads(l) for l in open(sys.argv[2])]
rows = [r["data"] for r in rows if r["run"].startswith("run") and "error" not in r["data"]]
if not rows:
    print("no measured run"); sys.exit(1)
med = lambda xs: statistics.median(xs) if xs else None
first = [r["first"] for r in rows if r["first"] is not None]
painted = [r["painted"] for r in rows if r["painted"] is not None]
print(f"\n{len(rows)} runs of {sys.argv[3]}")
print(f"  first   {first} -> median {med(first)} ms")
print(f"  painted {painted} -> median {med(painted)} ms")
print(f"  total   pss median {mb(med([tot(r['memory'], 'pss') for r in rows]))}, "
      f"rss median {mb(med([tot(r['memory'], 'rss') for r in rows]))}")
pg = [r["memory_pages"] for r in rows if r.get("memory_pages")]
if pg:
    ps = sorted(tot(m, "pss") for m in pg)
    print(f"  after every page: pss median {mb(med(ps))} ({mb(ps[0])}–{mb(ps[-1])}), "
          f"rss median {mb(med([tot(m, 'rss') for m in pg]))}")
comms = {}
for r in rows:
    for c, v in per_comm(r["memory"]).items():
        comms.setdefault(c, []).append(v)
for c, vs in comms.items():
    print(f"    {c:<16} in {len(vs)}/{len(rows)} runs: pss median {mb(med([v['pss'] for v in vs]))}, "
          f"rss median {mb(med([v['rss'] for v in vs]))}")
print(f"  a grab  median {med([r['grab'] for r in rows])} ms (the marks' resolution)")
PY

results="$home/.measure-results.jsonl"; : > "$results"
total=$((warmup + runs))
for n in $(seq 1 "$total"); do
  rt=$(mktemp -d /tmp/pm.XXXXXX); chmod 700 "$rt"
  if [ "$n" -le "$warmup" ]; then tag="warmup$n"; else tag="run$((n - warmup))"; fi
  "${netns[@]}" env -i HOME="$home" PATH="$shims${PERF_STUBS:+:$PERF_STUBS}:/usr/bin:/bin" LANG="${LANG:-C.UTF-8}" \
    XDG_RUNTIME_DIR="$rt" XDG_CONFIG_HOME="$cfg" XDG_DATA_HOME="$home/.local/share" \
    XDG_CACHE_HOME="$home/.cache" XDG_STATE_HOME="$home/.local/state" NO_AT_BRIDGE=1 \
    EWE_MOBILE_NO_DAEMON=1 \
    WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
    FRAMES="$rt/frames" SETTLE="$settle" PAGES="$pages" PAGE_SECS="$page_secs" \
    PHONE="$phone" STANDIN="$repo/tests/standin-daemon.py" FIXTURE="$repo/tests/fixtures/c1-apps.json" \
    dbus-run-session --config-file="$home/.measure-bus.conf" -- cage -- bash -c "$driver" "$bin" "$@" \
    > "$rt/cage.log" 2>&1 || true
  if [ -s "$rt/frames/index" ]; then
    line=$(python3 -I "$home/.measure-analyse.py" "$rt/frames" "$keep" "$tag")
  else
    line='{"error": "no frames"}'
    [ -z "$keep" ] || cp "$rt/cage.log" "$keep/$tag-cage.log"
  fi
  # a document portal or gvfs would mount fuse dirs inside the run's runtime
  # dir (none can be activated on this bus; kept from Settings' script)
  for m in "$rt/doc" "$rt/gvfs"; do fusermount3 -uz "$m" 2>/dev/null || true; done
  rm -rf "$rt"
  echo "{\"run\": \"$tag\", \"data\": $line}" >> "$results"
  python3 -I "$home/.measure-report.py" "$(tail -1 "$results")"
done

# ── the medians of the measured runs ──
python3 -I "$home/.measure-report.py" --medians "$results" "$bin"
echo "every run: $results" >&2
