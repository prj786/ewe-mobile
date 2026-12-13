# ewe Mobile on libewe — the port (2026-12-13)

Owner, 2026-12-13: "yes start mobile and the three spikes". RFC-014 §6 orders the ports
"Settings, Komble, Safe, Mobile, then Files/Viewer; Mail and Player last". Files, Sync, Komble
and Settings are done; Safe's window is in progress beside this one (`ewe-safe`
`docs/SAFE-LIBEWE.md`). **ewe Mobile is the sixth.**

ewe Mobile (`ewe-mobile`, Tauri v2 + Svelte 5 over KDE Connect's daemon, adb and scrcpy; private
repo, not in `[ewe]`) becomes a native Rust app on **libewe** (`github.com/prj786/libewe`,
RFC-014). The templates are the finished ports — read `ewe-settings/docs/SETTINGS-LIBEWE.md`
first (the newest: phases, shared parts, the parity harness, the review's lessons) and
`komble-arch/docs/KOMBLE-LIBEWE.md`.

**The base is `feat/feature-rich` (`4e3f1a4`), not the released 0.2.2-beta** (lead decision,
2026-12-13): it is 0.2.2 + 10 reviewed but unreleased commits (FEATURE-RICH C1–C8: phone apps in
the screen window, smooth mirror sound, the clipboard both ways, Watch here / Watch on phone,
`--send`/`--send-text`, the runcommand entry; plan in the main checkout's untracked
`docs/FEATURE-RICH.md`). Porting 0.2.2 and then those 5.6k lines again would be double work.
Never tested against a real phone — the port changes nothing about that; the owner decides
before any release whether they ship.

## The three rules of this port

1. **The design does not change.** Same pages, sizes, spacing, colours (tokens), words, icons,
   states, keys and behaviour as `feat/feature-rich`'s page (`src/`). English verbatim.
   Reference shots from the dev mock (`src/lib/devmock.js`), both themes, every page and state,
   narrow widths; side by side before a page is done; tokens only (`cargo ewe lint`).
2. **Faster and sturdier, measured** against a build of the Tauri app at the same commit. No
   blocking call on the UI thread (KDE Connect's D-Bus, adb, scrcpy, sshfs, file transfers are
   all slow or can hang); every answer tagged so a late one never lands on a page shown again.
3. **Same contracts.** Binary + app id `ewe-mobile` (`ewe-mobile-next` until the switch), the
   desktop entry, single instance, the public flags (`--page <id>` with the ten ids, `--send`,
   `--send-text`, `--watch-here`, `--watch-on-phone` and the rest in `src-tauri/src/lib.rs`'s
   header), the scrcpy windows' classes (`ewe-mobile-screen`, `ewe-mobile-app-<package>` —
   hyprland.lua floats the screen), the shared cache `~/.cache/ewe-mobile/<device>/` the
   `ewe.phone` plugin reads, the runcommand entries, everything KDE Connect and the Android app
   (`ewe-connector-android`, RFC-012) see. Nothing in ewe, the plugin or the Android app changes.

## Decisions (lead, 2026-12-13)

| question | decision |
|---|---|
| libewe rev | main `0fa4886`, pinned by rev (+ the `iced_tiny_skia` patch at the same rev, opt-level 3 for tiny-skia) |
| layout | a root Cargo workspace: `crates/mobile-core` (the back end moved out of `src-tauri/src` with `git mv`, no Tauri types — Komble's `Ctx`/events pattern) + `app/` (the libewe app); `src-tauri` excluded and still building on mobile-core until the switch |
| renderer | tiny-skia |
| words | English verbatim |

## Phases

| phase | what | who |
|---|---|---|
| 0 | contract inventory; reference shots of `feat/feature-rich` from the dev mock (both themes, every page and state, narrow); `scripts/{mock-shots.sh,mock-shot.py,side.py,measure.sh,scenes.md}` — branch `mobile/ref` | agent |
| 1 | foundation (`feat/mobile-libewe`): mobile-core split (Tauri build still on it), the app — window, sidebar, devices + pairing state, live KDE Connect events, toasts, live theme, single instance + flags (`--page`, and the headless verbs `--send`/`--send-text`/`--watch-*` that must not open a window when 0.2.2 didn't), `--version`, `--shot=` on a demo back end — and the **Devices**, **Phone** and **Notifications** pages; a module per page | agent |
| 2 | slices in parallel: **talk** (Messages, Contacts, Composer/New message), **files + media** (Files, Media, Watch here), **screen + apps** (Screen, Apps, Remote) | agents |
| 3 | merge, parity shots, measurements, a read-only review (Fable), fixes, switch checklist | lead + agents |
| 4 | switch + release — **only when the owner says** (the repo is private; ewe Mobile is not in `[ewe]`) | lead |

## The contract inventory

(phase 0.)

## Shots (the recipe)

## Measured

## Known differences

## Gotchas

## Status

- 2026-12-13: plan written; worktree `.wt/mobile-libewe` (`feat/mobile-libewe` from
  `feat/feature-rich` `4e3f1a4`); phases 0 and 1 started.
