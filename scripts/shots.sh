#!/usr/bin/env bash
# The app's --shot scenes in Ewe Dark and Ewe Light, into one folder — under
# the names of the reference shots (scripts/mock-shots.sh on the mobile/ref
# branch; scripts/scenes.md lists them), so the two sets go side by side
# (side.py: the references as ref/, these as new/).
#
#   scripts/shots.sh <binary> <folder> [scene…]
#
# With no scene: every scene of scenes.md (all ten pages are ported). Some
# scenes settle late on a busy box (their page reads the link, the list or
# the keyboard first): SHOT_WAIT=3–4 for those. <folder> gets
# app-theme-<dark|light>[-a11y]/ (XDG_CONFIG_HOMEs with a
# quickshell/theme-tokens.json from ewe-theme build — every accessibility mode
# on for the -a11y ones), new/ and a throwaway home/. A scene is laid out at
# 1040×700 (the window's size) inside cage's output, <scene>-w<W> at W×700;
# side.py crops to it.
set -euo pipefail
bin=$(realpath "$1"); dir=$(realpath -m "$2"); shift 2
here=$(dirname "$(realpath "$0")")
repo=$(realpath "$here/..")
scenes=("$@")
if [ ${#scenes[@]} -eq 0 ]; then
  # every page: the window's own scenes, Phone, Messages, Contacts,
  # Notifications, Media, Files, Screen, Apps, Remote, Devices (+ welcome)
  mapfile -t scenes < <(sed -n 's/^| `\(\(boot\|not\|call\|missed\|phone\|messages\|contacts\|notifications\|media\|files\|screen\|apps\|remote\|devices\|welcome\)[a-z0-9-]*\)` |.*/\1/p' "$here/scenes.md" 2>/dev/null)
fi
ewe=${EWE_DIR:-}
if [ -z "$ewe" ]; then
  for d in "$repo/../ewe" "$repo/../../ewe"; do [ -x "$d/bin/ewe-theme" ] && { ewe=$(realpath "$d"); break; }; done
fi
mkdir -p "$dir/new" "$dir/home"
for v in dark light; do
  for mode in "" -a11y; do
    t="$dir/app-theme-$v$mode"
    [ -f "$t/quickshell/theme-tokens.json" ] && continue
    [ -n "$ewe" ] || { echo "no ewe checkout for ewe-theme (EWE_DIR=…/ewe)" >&2; exit 1; }
    mkdir -p "$t/quickshell" "$t/ewe"
    printf '[desktop.theme]\nscheme = "ewe-%s"\n' "$v" > "$t/ewe/ewe.conf"
    [ -z "$mode" ] || printf '\n[desktop.accessibility]\nincrease_contrast = true\nreduce_transparency = true\nreduce_motion = true\ntext_scale = 130\n' >> "$t/ewe/ewe.conf"
    env -i HOME="$dir/home" XDG_CONFIG_HOME="$t" PATH=/usr/bin:/bin LANG=C.UTF-8 python3 -I "$ewe/bin/ewe-theme" \
      build --conf "$t/ewe/ewe.conf" --json "$t/quickshell/theme-tokens.json" --css /dev/null >/dev/null
  done
done
for scene in "${scenes[@]}"; do
  base=$scene; w=1040; h=700
  if [[ "$scene" =~ -w([0-9]+)$ ]]; then
    w=${BASH_REMATCH[1]}; base=${scene%-w*}
  fi
  for v in dark light; do
    # the scheme pinned (LIBEWE_SCHEME); the scenes with every accessibility
    # mode on (mock-shots.sh's scheme=a11y) read ewe-theme's tokens for them
    if [[ "$base" == *-a11y ]]; then
      HOME="$dir/home" "$here/shot.sh" "$bin" "$dir/app-theme-$v-a11y" "$dir/new/$scene-$v.png" \
        --shot="$scene" --shot-width="$w" --shot-height="$h" >/dev/null
    else
      HOME="$dir/home" LIBEWE_SCHEME="ewe-$v" "$here/shot.sh" "$bin" "$dir/app-theme-$v" "$dir/new/$scene-$v.png" \
        --shot="$scene" --shot-width="$w" --shot-height="$h" >/dev/null
    fi
    echo "$scene-$v"
  done
done
