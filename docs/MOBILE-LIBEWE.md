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

## Layout (as built, phase 1)

```
Cargo.toml           the native workspace: crates/mobile-core + app (src-tauri excluded: its own
                     lock and target, so the Tauri CLI, the PKGBUILD and tests/*.sh build it as
                     before). [patch.crates-io] iced_tiny_skia = libewe's, same rev; release: fat
                     LTO, opt-level "s", tiny-skia/-path/iced_tiny_skia at 3; profile `fast`.
crates/mobile-core   mobile-core: no UI toolkit. Moved out of src-tauri/src with git mv: adb, apps,
                     bus, clip, contacts, crash, events, kdc, runcommand, screen, send, tools, watch
                     (their tests with them: 87 + 8 ignored private-bus/live ones, run by tests/*.sh
                     with `cargo test -p mobile-core`). State<'_, T> → &T; events go to a callback
                     (events::Emit, Komble's Ctx pattern); share_pick takes a Picker (the window's
                     portal call). New: api (api.js as typed methods over one invoke, real =
                     Backend — the bus, Allowed, Offered, the scrcpy windows, the adb server, the
                     picker — or a Fake; a Recorder), launch (--page, the headless verbs in the
                     Tauri build's order — both builds call launch::headless), rt (spawn on the
                     caller's runtime or the crate's own; block_on for the verbs).
src-tauri/           the Tauri build, on mobile-core: commands.rs (thin #[tauri::command]
                     wrappers, the same names and parameters), lib.rs (launch::headless, one
                     managed Backend, events::start with an emit to the web view), pointer.rs.
app/                 the libewe app: package + binary `ewe-mobile-next` (lib `ewe_mobile`) until the
                     switch. app/demo/pictures.json: the mock's picture colours (data, kept out of
                     the code the token lint reads).
scripts/             (phase 0, mobile/ref) mock-shot.py, mock-shots.sh, vite.mock.config.js,
                     side.py, measure.sh, scenes.md; (phase 1) shot.sh, shots.sh — the app's
                     --shot scenes in a headless cage on a private bus, LIBEWE_SCHEME pinned.
```

## Architecture (phase 1)

### The module map (`app/src`)

```
main.rs        mobile_core::launch::headless first (one JSON line, exit 0, no window, no single
               instance, no theme — before anything else); tiny-skia unless ICED_BACKEND says
               otherwise; ewe::app::run::<Mobile> (single instance org.ewe.ewe_mobile_next with the
               arguments handed over, the live theme)
app.rs         Mobile (the App): Cx + Pages + Launch + the event Feed; Message; update (then
               store::follow and the page's follow: App.svelte's effects); view (the rail; the
               call and away banners; the boot states, the welcome, "X is turned off", or the
               page; the page's dialog/sheet; the toasts; the window-wide drop area; the root
               sized for --shot-width/height); Ctrl+1…9 (the n-th page the rail shows);
               window_closed → api.shutdown(); App::ID "ewe-mobile-next", title "ewe Mobile",
               1040 × 700, no minimum, not remembered
cx.rs          Cx, what every page shares: api, demo, clock (format::Clock: the zone and the
               locale; the demo's are Tbilisi and en-US), store, toasts (toast.rs, phase 3;
               + said, for tests),
               tier, shown (which showing of the page on screen this is); toast/toast_with/fail
               (toast.svelte.js: 4 s, 8 s for a warning, an error or an action); after(d, msg)
store/mod.rs   Store (state.svelte.js `app`): boot, installed, running, me, devices, device_id,
               route, now, call + one part per area; view's getters (device, usable, can,
               supports, paired, contact, name_of, title_of, unread, alerts, app_icon);
               reset_device; StoreMsg (one variant per area); load_device (loadDevice); follow
               (App.svelte's three effects: the welcome/Phone route, the device key → reset +
               contacts + apps, usable → loadDevice)
store/devices  refreshDevices (numbered), devicesSoon (200 ms), boot() as a state machine (first
               look → daemon_start → up to ten looks 400 ms apart), chooseDevice (the remembered
               one: $XDG_STATE_HOME/ewe-mobile-next/device.json, never in the demo),
               selectDevice, pairing, lookAgain
store/notes    notifications: load (numbered, icons decoded in the job), soon (150 ms), dismiss,
               dismiss all, replied (the toast)
store/talk     threads, messages, contacts, photos: load, ingest, settle, openThread/askThread
               (+ the 8 s give-up), needPhoto; the events' arms (message, threadRemoved,
               threadLoaded, attachment); the talk slice adds the rest
store/media    the phone's player: load (numbered, the art decoded square, small and large),
               soon (120 ms), mediaDo (PlayPause answers at once), position
store/files    storage: load, open (busy-guarded), Send files… (the picker in the back end),
               files dropped on the window (offered, then share_files), received, storage events
store/screen   apps (icons decoded), appsSoon (300 ms), the launcher setting, the clipboard both
               ways (numbered; a switch flipped meanwhile stands), the keyboard, keyEcho
store/events   onEvent: one arm per kind into its area; `mine` (the phone in use) gates the
               per-device ones; the call banner's 45 s / 12 s
pages/mod.rs   Route (the ten public ids, PAGES order, label, Lucide glyph, needs), the registry
               macro: Pages, PageMsg, Layers (sheet + dialog), open/follow/update/view/layers/
               scene/reset/subscription, demo/demo_scene; visible() (App.svelte's `pages`)
pages/*.rs     one module per page (all ten since phase 2; their own submodules:
               messages/{picker,pill,bleed}, remote/{keys,pad,touch}, apps/flex, screen/mock)
parts.rs       the page grammar: page (`.scroll > .page`, `--wide`), header
               (`.ewe-headerbar--page`), group (`.group`: the overline section, its action, its
               lead glyph; `.first` after a header), section, well (`.ewe-list`: rows 2 px apart,
               padding inside the 1 px edge), Row (`.ewe-row--tall`: icon/tile/any lead, title,
               desc lines, trail, strong, one_line, selected, dim, top, on_press), trail_text,
               note, empty, center, picture (a decoded Pic, contained), glyph_box, placeholder
grid.rs        fill (`repeat(auto-fill, minmax(..))`: the Do tiles) and fit (`auto-fit`: the two
               columns), laid out at the width they get (iced's responsive)
rail.rs        the rail: brand, the plate (the phone in use, its state's dot, Devices), the
               visible pages with their counts (solid accent badges; on the icon's corner when
               narrow), the version; the icon rail at ≤ 720 px with tooltips; Up/Down move and go
style.rs       the app's own looks from tokens (plate, plate glyph, status dot, hero glyph, tile,
               card icon, pairkey, step dot, placeholder, apphead none, banner, edge)
format.rs      format.js: when, clock (ICU4X: the locale's 12/24 h, "Nov 17", "Thu"),
               number_key, initials, snippet, duration, battery/signal/device glyphs, base_name;
               the demo's held clock (2026-12-13 10:30 Tbilisi)
pic.rs         `data:` URLs → pictures, decoded (and scaled, or cut square) in the job that read
               them; an SVG (the demo's) stays a vector
icons.rs       icons.js' names → Lucide names, each tested to be the codepoint the page drew
demo.rs        Demo (devmock.js' answers as a Fake; its query per scene, `pre` changes, `wrap`s,
               HANG and fail), the scenes (scene_start: the page 600 ms before the steps; scene:
               the clicks, typing and events), base/page_of, scroll_end
launch.rs      Launch: --page, --shot, --shot-width/height
trace.rs       start-up marks (EWE_APPS_TRACE=1): main, window, painted
toast.rs       (phase 3) the window's toaster, 0.2.x's card: words that wrap, the divider, ×
parts/         (phase 3) face.rs (Avatar.svelte), pane.rs (the two-pane grammar), rich.rs
               (words in more than one face, glued inside a word)
```

### The Message tree

```rust
Message::Go(Route) | Nth(usize) | OpenThread(i64)     // the rail, buttons, Ctrl+1…9, Phone's thread rows
Message::Page(PageMsg)                                 // PageMsg::<Page>(<page>::Msg) — one variant per page
Message::Store(StoreMsg)                               // StoreMsg::<Area>(<area>::Msg) — answers and actions of the reading
Message::Kdc(Value)                                    // a daemon event (the Feed subscription)
Message::Toast(ToastEvent) | Activated(Box<Launch>) | Tick | CallOver(u64) | HideCall
Message::Boot | LookAgain | Shot | Painted | Nothing
```

### What makes it sturdy (the review's lessons, built in)

- **Nothing blocks the UI thread.** Every back-end call is a `Task` over `mobile_core::api::Api`
  (D-Bus, adb, scrcpy, sshfs, the portal); pictures are decoded in the job that read them; the
  headless verbs run before the window on mobile-core's own runtime.
- **Every answer is tagged.** A per-device read carries the device it asked for (a phone chosen
  meanwhile drops it) and, where it may be asked again before it answers, a sequence number (an
  older answer never overwrites a newer one): devices, notifications, threads, contacts, media,
  apps, the clipboard. A page's own answers carry `cx.shown` — a page shown again starts from
  `State::default()` and a late answer of the earlier showing lands nowhere.
- **Re-picking the value shown sends nothing** (a feature switch, the clipboard switch); **busy
  guards** on actions (Browse its files while mounting, Send files…, a reply, rename, Look again,
  the tiles' acts).
- **Child processes**: scrcpy windows are the Backend's (reaped as in 0.2.x; they outlive the
  window as they always did); the window closing runs `Backend::shutdown` (adb kill-server only for
  a server this process started and only when no scrcpy of ours runs) — `App::window_closed`.
- **Never the real phone in tests or shots**: the demo is devmock.js as a Fake; shots and
  measurements run on a private bus with `EWE_MOBILE_NO_DAEMON=1`, the stand-in tools first on PATH.

## Architecture (phase 3: one app)

Phase 3 (`int/mobile-phase2`) merged the three slices and turned their local copies into one set
of parts; the slices' `pages/messages/{face,pane}.rs`, `pages/screen/look.rs`, `files::busy`,
Phone's own `face` and Media's `load_adb`/`load_windows` are gone. Every page builds from these
and libewe's components only (`cargo ewe lint`: no raw colour, size or duration).

### The parts (`app/src/parts.rs` and `parts/`, one copy each)

| part | what it is (0.2.x) | used by |
|---|---|---|
| `page(wide, blocks)`, `header`, `group(..)…view()` (`.first`, `.action`, `.lead`, `.rows`, `.block`), `section`, `well` | `.scroll > .page`, `.ewe-headerbar--page`, `.group`, `.ewe-section` overline, `.ewe-list` (rows 2 px apart, padding inside the 1 px edge) | every page |
| `row_of` → `Row` (`.icon`, `.tile`, `.lead`, `.desc`, `.desc_el`, `.title_el`, `.trail`, `.plain`, `.one_line`, `.strong`, `.selected`, `.dim`, `.top`, `.on_press`), `trail_text`, `STRUT` | `.ewe-row--tall` (48/32 px), `.rowbtn`, `.ewe-row__trail` | every page |
| `note(words)` | `.note` (marks in it drawn: `` `code` ``, `**strong**`) | Phone, Screen, Files, Remote |
| `empty`, `center`, `picture`, `glyph_box` | `.ewe-empty`, `.center`, a decoded `data:` picture, `.cover--none` | Notifications, Media, Files, Apps, the boot states |
| `act(words, Paint, size, busy, press)`, `busy_button` | a button the page turns off while its action runs, `.ewe-spinner--sm` before its words (`--on-accent` in a primary one) | Files (Open), Media (Watch here), Screen (Mirror, Pair, Connect) |
| `alert(tone, glyph, title, body)`, `bullets(items)`, `with_spinner` | `.ewe-alert` with a body of its own (a list, two paragraphs), `.costs` (disc list), words then a spinner | Screen, Remote |
| `rich::{glue, spans_of, marked, note}` | words in more than one face — `<strong>`, `<code>`, a toast's `**name**`, a message's links — **glued** (U+2060) wherever a face changes inside a word (cosmic-text shapes an all-ASCII word in one run: `(~/.android)`, `debugging**,**`, a link's full stop) | Screen, Remote, toasts, Messages' links |
| `face::{face, of}` | Avatar.svelte: the contact's photo (asked when it comes on screen: iced `sensor`), initials, a person, people | Phone, Messages, Contacts, New message |
| `pane::*` (`split`, `one_pane`, `listhead`, `search`, `listnote`, `list_body`, `listfoot`, `head`, `head_text`, `back`, `word_button`, `small_icon`, `selected_row`, `center_empty`) | the two-pane grammar (`.split` one pane below 640 px of pane, `.listhead`, `.convhead`, …) | Messages, Contacts |

Page-only looks stay with their page: `pages/messages/{pill,bleed,picker}.rs` (the composer's
round-ended box, New message's negative margin, the picker — nobody else uses them), Screen's
`step_num`, Apps' `flex.rs`, Remote's `keys.rs`/`pad.rs`/`touch.rs`, Files' `ZoneFrame` (the
dashed drop zone), `Gate`/`Unseen` (the veil, the window-wide drop target). `grid.rs`, `rail.rs`,
`style.rs` and `format.rs` are shared as in phase 1.

### Shared plumbing (phase 3)

- **Toasts** (`app/src/toast.rs`, not libewe's toaster): 0.2.x's card — as wide as its words up
  to `panel-lg` (the window less `space-md` a side), **wrapping** onto more lines, the divider
  and a small ×, the timer line along the bottom; held still in a `--shot`. `cx.toast` /
  `toast_with` / `fail` as before.
- **One `dial`** (`store::talk::Msg::Dial`, usable-gated) for Contacts, Messages' head and the
  rest; **one link look** (`store::screen::load_adb` on the Screen page, `look_adb` elsewhere —
  it never starts adb's server, review 2) and **one `load_windows`** (Media asks it 800 ms after
  Watch here opened the screen).
- **Drops**: the drag area wraps the whole shell; a window-sized drop target lies under it
  (never drawn), so files dropped on the rail go to the phone too, and the veil shows over the
  pane wherever the drag is (lead decision).
- **`Private<T>`** (`store::Private`): what the phone holds or the person types prints
  `Private(…)` — every message type, the store and every page's state print ids and counts only
  (`tests/pages.rs` holds it across all ten pages).
- **The Remote line** (`pages::remote::Line`): one task per call, each waiting its turn on a fair
  lock; it outlives the page as 0.2.x's promise chain did; the finger is up only once a release
  went through (review 1).
- **Tests**: `Tap::slow(cmd, d)` (`Fake::delay`: an answer that comes late, on the paused
  clock) beside `Tap::hang`; `tests/pages.rs` holds the window across all ten pages.

## How to add a page (what a phase-2 slice does)

Every page is registered already (`app/src/pages/mod.rs`); a slice replaces its placeholder file(s)
`app/src/pages/<id>.rs` and fills its store area `app/src/store/<area>.rs`, and touches no other
shared file. A page module has:

```rust
#[derive(Default)] pub struct State { … }               // the Svelte component's own variables
#[derive(Debug, Clone)] pub enum Msg { … }
fn m(msg: Msg) -> Message { Message::Page(PageMsg::<Page>(msg)) }
pub fn open(st, cx) -> Task<Message>          // onMount: its own reads; runs every time it is shown
pub fn follow(st, cx) -> Task<Message>        // after EVERY update: its $effects (keyed on strings)
pub fn update(st, cx, msg) -> Task<Message>
pub fn view<'a>(st, cx) -> Element<'a, Message>          // parts::page(wide, blocks)
pub fn layers<'a>(st, cx) -> Layers<'a>       // its Sheet and Dialog (libewe's), or Layers::default()
pub fn subscription(st, cx) -> Subscription<Message>     // timers while shown (Media's position)
pub fn scene(st, cx, scene) -> Task<Message>  // --shot=<scene>: what mock-shots.sh clicked/typed
pub fn demo(d: &Demo, cmd, args) -> Option<Result<Value, String>>   // devmock.js' answers it owns
pub fn demo_scene(d: &mut Demo, scene)        // a scene's changes to them (d.extra["…"] = …)
```

- **Back end**: never call mobile-core from `update`/`view`. `let api = cx.api.clone();
  Task::perform(async move { api.<command>(…).await }, move |r| m(Msg::…{ device, seq, r }))` —
  every method of `mobile_core::api::Api` is an api.js command with the same name and argument
  object (`api.notification_reply(device, reply_id, text)` sends `{ device, replyId, text }`).
  Tag the answer: the device (`cx.device_id()` when asked; drop it when `cx.store.device_id`
  differs), a sequence number when it can be asked again, `cx.shown` when it belongs to the page.
- **The reading** (state.svelte.js) is `cx.store`; the shared parts are already there: the
  device (`store.device()`, `usable()`, `can(&[..])`, `supports(..)`), names (`contact`,
  `name_of`, `title_of`), counts, `app_icon(package)`, `store.talk` (threads, messages, contacts,
  photos), `store.media.now`, `store.files.storage` / `received`, `store.screen` (apps, adb,
  windows, clip, keyboard, key_acks, launcher_apps). Your area's file (`store/<area>.rs`) has a
  doc comment listing what it holds and what the slice adds; add its `Msg` variants and functions
  there. Toasts: `cx.toast(words, Said::…)`, `cx.fail(&e, "fallback")` — the words verbatim.
- **The page**: `parts::page(wide, vec![parts::header(title, subtitle, action), parts::group("…")
  .first(true).action(..).rows(vec![row_of("…").tile("…").desc("…").trail(..).view()]).view(), …])`;
  `parts::empty(glyph, title, desc, action, compact)`, `parts::note(..)`, `parts::center(..)`,
  `parts::picture(pic, side, radius, fallback)`; Phone's `pages::phone::face(cx, address, group)` is
  Avatar.svelte. Grids: `grid::fill` / `grid::fit`. Sizes and colours from tokens only (`cargo ewe
  lint`); a look no part has goes in your page file as a `Container::custom` / `Button::custom`
  from tokens (style.rs is shared: add to it only at the merge). Icons: Lucide names
  (`crate::icons::lucide("<icons.js name>")` maps the page's).
- **Pure logic** (remote.js, apps.js, watch.js, format.js' talk part) goes in your page's module
  or a new file of yours (`pages/<id>/…` or `store/<area>/…`), tested against the old
  `tests/*.test.js` cases.
- **Scenes**: implement every scene of yours in `scripts/scenes.md` (exact names): its query in
  your `demo_scene` (`if scene == "screen-tools" { d.query("adb=none") }` — `Demo::query` takes
  mock-shots.sh's second column; the demo has `scene`, `adb`, `clip`, `stock`, `mirror`, `nosshfs`,
  `moments`, `hang(cmd)`, `fail(cmd, words)`, `wraps`, `extra`), its `pre` there too, its clicks and
  typing in your `scene` (run 600 ms after the page opened, after the demo's scripted events); the
  data is devmock.js'. `PATH=$PWD/tests/fakebin:$PATH
  scripts/shots.sh target/debug/ewe-mobile <dir> <scene…>` shoots them (both themes,
  `-w<W>`), `python3 -I scripts/side.py <dir> <scene-theme…>` puts them beside the references
  (`<dir>/ref`). Look at every pair.
- **Tests**: a new `app/tests/<slice>.rs` with `mod common;` (`Tap::new(Demo::for_scene(..))`,
  `started(&tap, &core, &mut run)`, `run.send(..)`, `run.settle(..)`, `tap.names()`, `tap.of(cmd)`,
  `tap.hang(cmd)`, `tap.offered`): what each control asks of the back end, in order, with its
  argument object; that opening your pages writes nothing; the view's words
  (`ewe::test::app(&a, &core).has_text(..)`). The Runner's clock is paused: timers pass at once.
- **Checks** before every commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo test --workspace`, `cargo-ewe ewe lint` in `app/`
  (`~/Projects/ewe/libewe/target/debug/cargo-ewe`), and `cargo check` in `src-tauri` if you
  touched mobile-core.

## Phase 2: the split

Base: `feat/mobile-libewe` (see Status for the SHA). Each slice branches off it (`mobile/<slice>` in
its own worktree `.wt/mobile-<slice>`), touches only its files, and commits locally. The shared API
(`parts::*`, `Cx`, `Store`'s shared getters, the registry, `PageMsg`, `StoreMsg`, `Demo`'s fields,
`tests/common`) changes only additively; anything else a slice needs goes in its own files or the
lead's merge.

| slice | pages (`app/src/pages/`) | store (`app/src/store/`) | back-end calls (api.js names) | scenes (scenes.md) |
|---|---|---|---|---|
| **talk** | `messages.rs` (Messages.svelte + Composer.svelte; NewMessage.svelte as its sheet or dialog — `layers`), `contacts.rs` (Contacts.svelte) | `talk.rs`: sendMessage + `pending` (sending → unconfirmed after 30 s, failed, retry, drop), startMessage/`compose`, loadEarlier (MORE = 60), closeThread, openAttachment + `on_attachment` (`wanted`), syncContacts, copyText | conversations, conversation_load, send_message, attachment_fetch, contacts, contact_photo, contacts_sync, dial, open_file, open_link | `messages*`, `contacts*` (+ `-w700`, `-w560`, `-w820`; `messages-new-w560`) |
| **files + media** | `media.rs` (Media.svelte), `files.rs` (Files.svelte) + the window's drop veil ("Drop to send to {phone}": `files::veil`, drawn over the pane while files are dragged — the drop itself is wired: `store::files::Msg::Dropped`) | `media.rs`: mediaSet (volume, position, player), watchHere (+ watch.js' words), the position ticking; `files.rs`: closeStorage, sendText, sendFiles from the page, dial | media, media_action, media_set, watch_here, storage_state, storage_open, storage_close, share_files (+ `api.offer`), share_pick, share_text, open_file | `media*`, `files*` (+ widths) |
| **screen + apps** | `screen.rs` (Screen.svelte), `apps.rs` (Apps.svelte), `remote.rs` (Remote.svelte + remote.js) | `screen.rs`: loadAdb, pairAdb, connectAdb, offerTools, loadWindows (+ its poll while Screen/Apps show), startScreen, stopWindow, openApp, refreshApps, loadScrcpyApps, setLauncherApps, the Screen options (`$XDG_STATE_HOME/<app id>/screen.json`, was localStorage `ewe-mobile.screen`) | adb_status, adb_services, adb_pair, adb_connect, tools_offer, screen_start, window_stop, windows_state, apps, apps_refresh, apps_scrcpy, app_open, launcher_setting, set_launcher_setting, clipboard_allow, key_send, text_send, keyboard_state, pointer_move, pointer_do | `screen*`, `apps*`, `remote*` (+ widths) |

Shared by all three (append-only): `app/tests/<slice>.rs` (new), `app/src/format.rs` (functions
added at its end), `app/demo/` (new data files). Nothing else outside your files — not app.rs,
cx.rs, parts.rs, rail.rs, style.rs, grid.rs, demo.rs' shared fields, pages/mod.rs, store/mod.rs,
store/events.rs, shots.sh.

What to watch, per slice:

- **talk**: the thread list and the address book can be thousands long — libewe's `virtual_list`,
  not a Column; photos are asked when a face is on screen (`needPhoto`; `pages::phone::need_photos`
  is the pattern) and decoded square in the job. `settle()` matches a sent message by body, people
  and the phone's own clock (`after`), never by the local clock. The thread opens at its end and
  "Show earlier messages" keeps the reader's place. Words to port from format.js: `dayLabel`
  (Today · Yesterday · Monday, 17 November — ICU `MDE::long`/`YMDE::long`), `smsParts` (GSM-7 vs
  UCS-2: "Sends as 2 messages"), `linkify`, `kindWord`, `isNumber`; keep their node tests as Rust
  cases. Georgian sorts last in Contacts (`localeCompare`), initials never upper-case Georgian. The
  composer grows (textarea); Enter sends, Shift+Enter breaks. The split pages go to one pane below
  **640 px of pane** (`container: split / inline-size` — the pane's width, not the window's: 820
  is one pane with the full rail, 700 two panes with the icon rail, 560 one pane). Risk: the attachment
  event matches the uid by name or file name; one wanted at a time opens.
- **files + media**: the position moves while playing — a subscription on the Media page only
  (`media::position(cx, now)`), never a per-frame message; the volume slider holds its value until
  the phone's report (Settings' `SliderHold`); picking the player shown sends nothing; Watch here is
  long ("Finding the video…" / "Opening the screen…" while it runs, one at a time) and its answer is
  the `--watch-here` JSON → watch.js' words. The drop veil needs a "system drag is over the window"
  state — libewe's `drag_area` reports drops, not hover (ask the lead / libewe if it is missing).
  `sshfs` missing: "Browsing needs sshfs", Open disabled. Received files open with `open_file`
  (reveal: ewe Files `--select`). Never run real sshfs/xdg-open in tests (the Tap).
- **screen + apps**: never real adb/scrcpy anywhere but the owner's desktop — tests on the Tap,
  shots on the demo, scripts with `tests/fakebin` first on PATH (`tests/smoke.sh`'s `--adb-status`
  started a real adb server once in this phase: run it with `PATH=tests/fakebin:$PATH`). The
  mirror's scrcpy is the Backend's child (reaped; outlives the window); `windows_state` is polled
  while Screen/Apps show (0.2.x: after starts and stops — keep its timing). The Remote touchpad:
  pointer capture, hold-to-drag, the wheel's 500-per-page rule, key names → KDE Connect's specials
  (remote.js: port it with its tests); typing gets `keyEcho` acknowledgements (`key_acks`) and "didn't
  take that" after none. The pairing code field (six digits), Wireless debugging's four steps, the
  apps grid (search, hide system apps, a ⋯ `menu_at` per app, letter tiles for scrcpy's list), the
  launcher switch. The Apps page's ⋯ menu floats under its button (see Known differences: the
  reference's lies in the row).

## The contract inventory (who calls ewe Mobile, what it reads, writes and runs)

Checked 2026-12-13 (phase 0) against `feat/feature-rich` + the plan (`649c9f1`: `src/`,
`src-tauri/src/`, `packaging/`, `PKGBUILD`) and with `git grep` on HEAD of ewe (`92ffdeb`, 0.56),
ewe-plugin-phone (`6dbd861`, 1.2.1 — the same files as ewe's `plugins/ewe.phone/`), ewe-apps
(`5971cb2`), ewe-web (`5e76b38`), ewe-browser (`4c92978` + its unmerged `feat/send-to-phone`),
ewe-browser-next, ewe-companion (`c13e451`), ewe-connector-android (`main` `ce3f5be1` +
`feat/feature-rich`), eep (`main`), ewe-repo (`426efd6`), ewe-os (`286872b`), the site
(`271d711`), libewe (`0fa4886`), ewe-settings, Komble. Line numbers are those files at those
commits.

**The binary and the window**

| contract | who relies on it | the libewe app |
|---|---|---|
| `/usr/bin/ewe-mobile` (package `ewe-mobile`; PKGBUILD: depends `webkit2gtk-4.1 gtk3 kdeconnect sshfs`, optdepends `ewe ewe-apps android-tools scrcpy`, `conflicts=('eep<0.4.1beta')` — older eep made an `~/Applications` card of every C4 entry; hicolor 32/64/128/256 PNG + `io.github.prj786.ewe-mobile.svg`) | ewe.phone bridge `kdeconnect-bridge.py:518` (`shutil.which("ewe-mobile")` → the `tools` event → `Phone.eweMobileInstalled`; the dock popup's Mirror screen / Open ewe Mobile only show then, `Popup.qml:212-219`); ewe-apps Files `apps/files/src/services/phone.rs` (on `PATH`?); ewe-repo `publish.yml:27,110,170-179` (opt-in like ewe-safe: the release asset, a warning while the repo is private); ewe-os `installer/src/lib/firstparty.js:15` (offered from the repo) | binary `ewe-mobile-next` → `ewe-mobile` at the switch; drop `webkit2gtk-4.1` from depends then; keep `conflicts eep<0.4.1beta` |
| desktop entry `io.github.prj786.ewe-mobile.desktop`: `Name=ewe Mobile`, `GenericName=Phone`, `Exec=ewe-mobile`, `Icon=io.github.prj786.ewe-mobile`, `Categories=Utility;`, `Keywords=phone;mobile;android;sms;…;kdeconnect;ewe;ewe-mobile;`, **`StartupWMClass=ewe-mobile`** | the shell: `Globals.qml:260/272` `entryForClass("ewe-mobile")` = "is ewe Mobile installed" (a phone notification's click goes to the app only then) and its icon is the fallback for phone notification cards without a picture (`phoneAppIcon`); `Page.qml:46` (Quick settings' Mobile page shows its "open" button only then) | unchanged file; the app id must stay `ewe-mobile` |
| Wayland app id = `ewe-mobile` (Tauri's `app.enableGTKAppId` is off, so GTK takes the program name — the binary's; a binary named `ewe-mobile-next` is `ewe-mobile-next`) | `Shell.focusApp(["ewe-mobile"])` right after every exec (`Page.qml:39`, `Phone.qml:283`) | `App::ID = "ewe-mobile"` at the switch |
| window: title **`ewe Mobile`**, 1040×700, centred, **undecorated**, no minimum size (`lib.rs:88-110`: a tiled window smaller than its minimum drew squeezed with the pointer off) | Hyprland has **no rule** for this window (`hyprland.lua` matches only `^ewe-mobile-screen$`): it tiles at its tile's size — the narrow layouts are the everyday ones | same; no min size; the narrow tiers below |
| one instance (`tauri-plugin-single-instance` 2, D-Bus): a second launch shows, unminimizes and focuses the window; a `--page` on it is stored and the page told (`page` event → `take_page`) (`lib.rs:135-146`) | every `ewe-mobile --page <id>` below execs blindly and relies on the hand-off | libewe's single instance with the argv; the running app goes to the page |
| no tray, no autostart, quits when the window closes; on close, `adb kill-server` **only if this app started the adb server and no mirror of ours runs** (`lib.rs:164-176`) | — | same (see "Child processes") |
| panics go to the journal: `journalctl -t ewe-mobile -p crit` (`crash.rs`, native journal datagram) | the owner's debugging | keep |
| `--version` → `{"ok":true,"name":"ewe-mobile","product":"ewe Mobile","version":…}` | `tests/smoke.sh`; house rule 5 | libewe's (adds `"toolkit"`) |
| the rail's foot: `ewe Mobile <version>` (Tauri `getVersion()`, the package's version) | — | same words |

**Launch flags** (public API, house rule 4; `lib.rs:9-27` is the list). Dispatch order (`lib.rs:112-133`):
`--send-text`/`--send` (`send::headless`, first: a text may look like any flag), `--watch-here`/
`--watch-on-phone`, `--version`/`-V`, `--status`, then `--apps`/`--open-app`/`--screen`/`--adb-status`
(`screen::headless`); only then the window. **Every verb before the window prints one JSON line and
exits 0, opens no window, never starts kdeconnectd (a passive bus handle: calls go to the daemon's
unique name, which nothing is activated for), and does not go through the single instance** — any
number may run beside a window. Failures: `{"ok":false,"error":"<code>","message":"<words>"}`.

| flag | does | callers |
|---|---|---|
| `ewe-mobile` | the window (Phone, or Devices = the welcome when nothing is paired) | the launcher (desktop entry) |
| `--page <id>` / `--page=<id>` (the first wins; an unknown id is no page) | the window on that page; ids (`lib.rs:52-63`, the page's `PAGES` in `state.svelte.js:14-25`; rail order, Ctrl+1…9 = the first nine *visible*): `phone messages contacts notifications media files screen apps remote devices` | **`phone`**: ewe.phone Popup "Open ewe Mobile" (`Phone.openEweMobile("phone")`, `Popup.qml:219`; `Phone.qml:281-283`) and Quick settings' Mobile page while it shows the phone (`Page.qml:80`); **`messages`**: the same button while the page shows messages (`Page.qml:80`); **`notifications`**: a click on a phone notification card — banner or Quick settings list — when the entry exists (`Globals.qml:268-280`); the site documents `--page messages` (`docs/apps/mobile/+page.svelte:116-118`). The other seven have no caller found; they are public by declaration (the lib.rs comment) — keep all ten |
| `--status` | `{"ok":true,"installed","running","name","id","devices":[{id,name,type,reachable,paired,pairState,pairRequested,pairRequestedByPeer,verificationKey,supported,loaded,battery,signal}]}` (`kdc.rs:243-257`); `{"ok":false,"error":"no session bus: …"}` | **ewe-apps Files** (main, libewe): "Send to <phone>" asks when a menu opens (6 s limit), keeps `paired && reachable` with an id `[A-Za-z0-9_]{…}` (`phone.rs:75-110`, `menus.rs:222`); ewe-browser `feat/send-to-phone` (unmerged, `phones.ts:21-39`); ewe-apps `feat/send-to-phone` (the Tauri Files/Viewer/Player, unmerged); the site |
| `--send <path\|url>… [--device <id>] [--]`, `--send=<x>` (C7) | files as `file://` URLs through `share.shareUrls`, `http(s)` links through `share.shareUrl`; `{"ok":true,"device","name","sent":[…],"failed":[{"target","error":"not-a-file\|bad-url"}]}`; errors `no-device away nothing-to-send` (`send.rs`) | **Files** `phone.rs:195-205`: `--send <paths…> --device <id>`, 90 s limit (`menus.rs:423`); browser branch: `--send <url> --device <id>` (`page-menu.ts:56`) |
| `--send-text <text> [--device <id>]` (C7) | `share.shareText` (the phone's clipboard); `{"ok":true,"device","name"}` | none found |
| `--watch-here [--device <id>]` (C8) | `{"ok":true,"via":"web","url","title","paused"}` / `{"ok":true,"via":"screen"}` / `{"ok":false,"error":"cannot-move","via":"search","url","message"}`; errors `no-device away nothing-playing cannot-move` (`watch.rs:11-19`) | none outside (the Media page's button runs the same code in-process) |
| `--watch-on-phone [--device <id>]` (C8) | the PC's playing MPRIS player → `share.shareUrl` to the phone at its position, then `Pause` here; `{"ok":true,"url","player"}`; errors `no-device away nothing-playing no-url`; nothing to move → `ping.sendPing("Nothing on <PC> can move to the phone")` | **kdeconnectd**, from the runcommand entry ewe Mobile writes (below), when the phone's ewe Mobile for Android Media screen asks (`EweCommandKeys.kt`, `WatchHere.kt` on its `feat/feature-rich`) — run with `/bin/sh -c` |
| `--apps [--device <id>]` (C3) | `{"ok":true,"device","deviceName","reachable","adb","source","updated","apps":[C2 rows]}`; **writes C2, C4 and the runcommand entry, and when the adb link is up grants the phone's clipboard permission (`clip::ensure_once`)** — not a read-only verb | none found |
| `--open-app <package> [--here\|--phone] [--device <id>]` (C3′) | here = in the phone's screen window (the app started over adb, the mirror focused — or the mirror opened with `--start-app=`); phone = C1 `triggerCommand(<package>)`; neither = here when adb is connected; JSON gains `"window":"screen"`; errors `no-device away no-adb-tools adb-not-paired adb-not-connected unknown-app scrcpy-failed` | **ewe.phone bridge** `open_app` (`kdeconnect-bridge.py:552-560`: `--open-app <pkg> --device <id>` + `--here` for "here"; "phone" triggers C1 itself, never `--phone`; 25 s limit, reads the LAST JSON line, `ok`/`error`(≤40)/`message`, no JSON → the exit code); the **C4 launcher entries** `Exec=ewe-mobile --open-app <pkg>` (written by ewe Mobile) |
| `--screen [--device <id>]` (C3) | the mirror: `{"ok":true,"class":"ewe-mobile-screen","title":<phone name>,"pid","mirror":"opened\|focused\|running"}`; grants the clipboard like `--apps` | **ewe.phone bridge** `mirror` (`:562-567`, the dock popup's Mirror screen); `ewe-mobile-screen.desktop` `Exec=ewe-mobile --screen` (NoDisplay) |
| `--adb-status [--device <id>]` (C3) | `{"ok":true,"tools":{adb,scrcpy,packages},"paired","connected","serial","model","services":[…],"devices":[…]}` (`adb.rs:332-380`); only looks | none found |

**Windows that are not the main one** (scrcpy, SDL3: the class is `SDL_APP_ID`, `adb.rs:969-985`)

| class / title | who relies on it | the libewe app |
|---|---|---|
| `ewe-mobile-screen`, title = the phone's name (one line, ≤120 chars, no control chars; `"Phone"` when empty) | `hyprland.lua:853-864`: `float`, `center`, `size = {"monitor_h*0.36", "monitor_h*0.8"}`; the C4 `ewe-mobile-screen.desktop` (`StartupWMClass=ewe-mobile-screen`) gives it the dock/Overview icon; the app finds it with `hyprctl -j clients` (3 s, only with `HYPRLAND_INSTANCE_SIGNATURE`) and focuses it with the Lua dispatch `hl.dsp.focus({ window = "address:…" })` (bringing it back from `special:minimized`/`special:pen` first, `adb.rs:819-850`) | same env, same args, same dispatch |
| ~~`ewe-mobile-app-<package>`~~ | gone since C3′ (an app opens inside the mirror); `hyprland.lua:855-856` and ewe's `CLAUDE.md:688` still mention it — no rule matches it | nothing to keep |
| the mirror is found by `/proc`: a process whose argv[0..1] base is `scrcpy`, whose environ has `SDL_APP_ID=ewe-mobile-screen` and this session's `XDG_RUNTIME_DIR`; its `--serial=` says which phone (`adb.rs:853-913`) — "is the mirror open?" holds before its window maps and outside Hyprland, for mirrors anyone started (the dock, a launcher entry) | the Screen/Apps pages' Mirroring/Stop, `--open-app`'s focus-or-open | same |

scrcpy arguments (`adb.rs:569-632`): `--serial=<s> --window-title=<t>`; quality low `--max-size=1024
--video-bit-rate=2M --max-fps=30` / balanced (default) `--max-size=1600 --video-bit-rate=6M` / high
`--video-bit-rate=12M`; sound on: smooth `--audio-buffer=150 --video-buffer=100` or Quick response
`--audio-buffer=100`; off `--no-audio`; `--turn-screen-off`, `--stay-awake`, `--keep-active` (an app
opened on a phone that was asleep), `--start-app=<package>` (no `+`: never force-stops). Never
`--no-clipboard-autosync`, never `--audio-source`. Env `SDL_APP_ID=<class>`, `SDL_VIDEODRIVER=wayland`;
stderr to `$XDG_RUNTIME_DIR/ewe-mobile/<class>.log` (its last ERROR/WARN line is what the page says
when a window dies). The Screen page's options persist in WebKit localStorage `ewe-mobile.screen`
(`{screenOff, audio, stayAwake, quality, quick}`); the mirror an app opens wears them too.

**Files on disk** (`$XDG_*` with their defaults; "C<n>" = `docs/ECOSYSTEM.md` / `FEATURE-RICH.md`)

| file | ewe Mobile | others |
|---|---|---|
| `$XDG_CACHE_HOME/ewe-mobile/<deviceId>/apps.json` + `icons/<package>.png` (C2: `{v:1, device, deviceName, updated, apps:[{package,name,sys,icon}]}`, sorted by name, atomic temp+rename, icons rewritten only when the bytes change, a package that left loses its icon; device id `[A-Za-z0-9_]{1,128}`) | writes on every look at a phone in reach that sends an ewe list (the window, `--apps`, the `apps`/`devices` events' housekeeping); reads (Apps page, away) | **the ewe.phone bridge writes the same files** (`phone_apps.py:8-40`, whoever sees `commandsChanged` first) and reads them for the dock popup's grid; the C4 entries point their `Icon=` at the icons |
| `$XDG_CACHE_HOME/ewe-mobile/<deviceId>/clipboard.json` (`{v:2, state: granted\|missing\|no-app, app, at}`: "granted" stands a day, the others ten minutes; a dropped link is never written) | reads/writes (`clip.rs:121-160`) | — |
| `$XDG_DATA_HOME/applications/ewe-mobile-app-<package>.desktop` (C4: `Name=<app>`, `GenericName=On <phone>`, `Comment=Opens on this PC from your phone`, `Icon=<C2 icon>` or `io.github.prj786.ewe-mobile`, `Exec=ewe-mobile --open-app <package>`, `Categories=X-EweMobilePhone;`, `X-Ewe-Mobile-App=<deviceId>`, `X-Eep-Skip=true`, `NoDisplay=` the launcher setting) + `ewe-mobile-screen.desktop` (`Name=<phone> screen`, `Exec=ewe-mobile --screen`, `StartupWMClass=ewe-mobile-screen`, `NoDisplay=true`) — `apps.rs:403-530` | writes with C2; deletes entries of packages that left; all of a phone's go when it is unpaired (`prune`); only files named `ewe-mobile-*.desktop` **carrying the mark** are ever written over or deleted | the launcher (Super+D: "WhatsApp · On Pixel 9"); **eep skips them** (`X-Eep-Skip`, `crates/eep/src/system/mod.rs:47-48`, eep ≥ 0.4.1) |
| `$XDG_CONFIG_HOME/kdeconnect/<deviceId>/kdeconnect_runcommand/config` (C8: QSettings INI, `[General] commands=@ByteArray(<JSON>)`; **merged**: every other entry kept, ours set — `"ewe-watch-on-phone": {"name":"Watch here (ewe)","command":"ewe-mobile --watch-on-phone --device <id>"}`; nothing written when already there) then the signal `org.kde.kdeconnect.config.configChanged` on `/kdeconnect/<id>/kdeconnect_runcommand` | writes when it sees a paired phone sending an ewe list (`runcommand.rs`, from `apps::sync`) | kdeconnectd re-reads and sends the list to the phone; ewe Mobile for Android hides `ewe-` keys |
| `$XDG_CONFIG_HOME/kdeconnect/<deviceId>/kdeconnect_clipboard/config` (key `autoShare`, default on) + `configChanged` on `/kdeconnect/<id>/kdeconnect_clipboard` | reads (here → phone on/off), writes from the Phone page's switch (`clip.rs:245-420`) | kdeconnectd's clipboard plugin |
| `$XDG_DATA_HOME/kpeoplevcard/kdeconnect-<deviceId>/*.vcf` | reads (Contacts, the names in Messages; readable while the phone is away) — `contacts.rs` | kdeconnectd writes them |
| `~/.config/quickshell/user-theme.json` | reads as a whole, every 4 s and on focus, as the theme's change key (`App.svelte:26,109`) | the shell / ewe Settings |
| `ewe.conf` key **`mobile.launcher_apps`** (bool, default true) | via `ewe-conf get` / `ewe-conf set --no-hooks` only (rule 1; `apps.rs:532-575`; 15 s limit); without ewe-conf the setting cannot be changed ("has nowhere to live") | libewe's ewe-conf schema knows it (`schema.rs:238,438,719`) |
| `~/.android/adb_known_hosts.pb` | read only (`adb.rs:320`: is this phone paired with adb?) — adb's keys stay adb's | adb |
| `$XDG_RUNTIME_DIR/ewe-mobile/<class>.log` | scrcpy's stderr (written by scrcpy, read back) | — |
| `/proc/*/{cmdline,environ}` | read (the mirror, above; the scrcpy pids `window_stop` may kill) | — |
| WebKit localStorage (`~/.local/share/io.github.prj786.ewe-mobile/…`): `ewe-mobile.device` (the phone in use, when several) and `ewe-mobile.screen` (the Screen options) | read/write | the native app needs a small state file (or reads these once) |

**Programs it runs** (argv only, never a shell; `tools.rs`, `adb.rs`; `ewe-theme`/`ewe-conf` are found by
`ewe_tool`: `$EWE_REPO/bin`, `~/.local/share/ewe/bin`, `~/.config/quickshell/../../bin`, `/usr/bin` —
and run as `python3 <tool>`; the others on `PATH`)

| program | for | limit |
|---|---|---|
| `python3 ewe-theme show ewe` (`LANG=C`) | the look: at start, on window focus, when `user-theme.json` changes; only the newest answer lands (a sequence number) | none (!) |
| `python3 ewe-conf get\|set --no-hooks mobile.launcher_apps …` | the launcher setting (read at every window start) | 15 s |
| `adb start-server`, `adb mdns services`, `adb devices -l`, `adb pair <host>:<port> <code>`, `adb connect <host>:<port>`, `adb -s <serial> shell …` (only constants and checked ids reach the phone's shell: `cmd package resolve-activity --brief …`, `am start`/`monkey`, `dumpsys power\|window`, `input keyevent KEYCODE_WAKEUP`, `pm list packages`, `dumpsys package`, `appops get\|set`, `pm grant … READ_LOGS`), `adb kill-server` | the debugging link (Screen, Apps, `--open-app`, the clipboard grant) | 10 s (QUICK), 25 s (pair/connect), 60 s (`scrcpy --list-apps`, which took 12.5 s on the owner's phone) |
| `scrcpy …` (above), `scrcpy --list-apps` | the mirror; the Apps fallback list for the stock app (cached a day) | detached / 60 s |
| `hyprctl -j clients`, `-j activeworkspace`, `dispatch <Lua>` | finding and focusing the mirror (only inside Hyprland) | 3 s |
| `kill -TERM <pid>` | Stop (this phone's mirror only, by its `--serial=`) | — |
| `curl` (argv, `https://www.youtube.com/results?search_query=…`, ≤ 8 MB) | Watch here: find the YouTube video | 8 s (+2) |
| `ewe-browser open <url>` (fallback `xdg-open`), `ewe-browser status`, `ewe-browser tabs` | Watch here (open the video); `--watch-on-phone` (the ewe browser's MPRIS has no URL) | 10 s |
| `ewe-files-app <dir>` / `ewe-files-app --select=<path>`, else `xdg-open` | open the mounted storage; Received → Open / Show in folder; an attachment once saved | detached |
| `/usr/bin/komble --search=<android-tools\|scrcpy>` | "Install with Komble" (`false` = no Komble → a warning toast) | detached |
| `/usr/bin/kdeconnectd` (only when D-Bus activation of `org.kde.kdeconnect` failed, never with `EWE_MOBILE_NO_DAEMON`) | Start it / boot | detached |
| the file chooser (`tauri-plugin-dialog`, GTK/portal, title "Send to phone", several files) | Send files… | blocking, off the UI thread |

**D-Bus** (session bus; every call 20 s at most — `ANSWER`, `bus.rs:74-77` — but `sftp.mountAndWait` 45 s;
`EWE_MOBILE_NO_DAEMON=1` = never start kdeconnectd, not even by addressing its name)

- `org.kde.kdeconnect` `/modules/kdeconnect` (`org.kde.kdeconnect.daemon`): `devices`, `announcedName`,
  `selfId`, `setAnnouncedName`, `forceOnNetworkChange` (Look again).
- `…/devices/<id>` (`org.kde.kdeconnect.device`): properties via `GetAll` (`name type isReachable
  isPaired pairState isPairRequested isPairRequestedByPeer verificationKey supportedPlugins`),
  `loadedPlugins`, `requestPairing acceptPairing cancelPairing unpair`, `isPluginEnabled
  setPluginEnabled("kdeconnect_<id>", b)`; sub-objects: `battery`, `connectivity_report`,
  `notifications` (`activeNotifications`; `/notifications/<id>`: `dismiss`, `sendReply`),
  `conversations` (`activeConversations requestAllConversationThreads requestConversation(thread,
  start, end) replyToConversation sendWithoutConversation requestAttachmentFile`), `contacts`
  (`synchronizeRemoteWithLocal`), `mprisremote` (properties; `sendAction`; `Set` volume / position /
  player), `share` (`shareUrl shareUrls shareText`; `tel:` URLs dial), `findmyphone.ring`,
  `ping.sendPing`, `clipboard.sendClipboard` (+ `isAutoShareDisabled`), `sftp` (`isMounted mountAndWait
  getMountError getDirectories mountPoint unmount`), `remotekeyboard` (`sendKeyPress` with seven
  arguments incl. sendAck; the `remoteState` property), `remotecontrol` (`moveCursor (ii)`,
  `sendCommand a{sv}`), `remotecommands` (`commands` bytes = C1, `triggerCommand`: `<package>`,
  `ewe:refresh`, `ewe:clipboard`).
- Signals: ONE match rule for the whole `/modules/kdeconnect` tree; a signal counts only when its
  sender is the current owner of `org.kde.kdeconnect` (`events.rs:118-180`); `NameOwnerChanged` for the
  daemon coming and going. Events the page gets (`kind`): `daemon self devices pairError battery signal
  notifications message threadRemoved threadLoaded attachment contacts media apps call received
  storage keyboard keyEcho`. `apps`/`devices` also trigger the C2/C4 housekeeping (and `prune` of
  unpaired phones); `received` counts only for a file written just now (a shared link can name any
  file); `attachment`/`received` paths are added to the set `open_file` may open.
- Emitted by ewe Mobile: `org.kde.kdeconnect.config.configChanged` (runcommand, clipboard, above).
- MPRIS (`--watch-on-phone`): every `org.mpris.MediaPlayer2.*` but `…kdeconnect` and `…playerctld`;
  `Position`, `Metadata`, `PlaybackStatus`, `Pause`; 2 s per player.
- `org.freedesktop.DBus`: `GetNameOwner`, `StartServiceByName`, `NameOwnerChanged`.

**Env**: `EWE_MOBILE_NO_DAEMON` (above), `XDG_CACHE_HOME XDG_CONFIG_HOME XDG_DATA_HOME XDG_RUNTIME_DIR
HOME PATH`, `HYPRLAND_INSTANCE_SIGNATURE` (hyprctl only with it), `EWE_REPO` (the ewe tools), `LANG`/
`LC_ALL` (YouTube's search language); tests only: `EWE_MOBILE_TEST_BUS EWE_MOBILE_FIXTURE
EWE_MOBILE_TRIGGER_LOG EWE_MOBILE_YT_PAGE EWE_MOBILE_YT_SAVE FAKE_ADB_LOG`.

**The clipboard** (C9): here → phone is kdeconnectd's clipboard plugin (`autoShare`, above; "Send
clipboard" hands it over once); phone → here needs `READ_LOGS` for ewe Mobile for Android
(`io.github.prj786.ewemobile[.debug]`), granted only over adb: `pm grant … READ_LOGS` + `appops set …
SYSTEM_ALERT_WINDOW allow`, then `triggerCommand("ewe:clipboard")`; checked first, done once, within 4 s
(`clip::BUDGET`); never `am force-stop` (Android would switch the app's accessibility service off).
While mirrored, scrcpy carries the clipboard both ways. In the page: Copy number / Copy address
(`navigator.clipboard`). **Notifications**: ewe Mobile posts none (the phone's own reach the desktop
through kdeconnectd, C5 — the shell's); everything is an in-window toast.

**Child processes**: scrcpy runs in **its own process group and outlives the window** (the window is the
person's); adb's server outlives it unless this app started it (then `adb kill-server` at close, unless
a mirror runs); everything else is reaped off-thread (`spawn_reaped`). A run that hangs is killed at
its limit (`kill_on_drop`). The libewe app must not kill scrcpy when it quits.

**Privacy**: SMS bodies, attachments (thumbnails as data), contacts (names, numbers, e-mails, photos as
`data:` URLs), notifications and the call banner are held **in memory only**, while the window is open;
all of it is dropped when another phone is chosen (`resetDevice`). On disk ewe Mobile writes only the
apps cache, the clipboard memo, the launcher entries and the two kdeconnect configs. A page may open a
file only if the daemon just saved it (`Allowed`) or it was dropped on the window (`Offered`, for
`share_files`). Phone strings (app names, keys, icons, titles) are data: checked (package
`[A-Za-z0-9._]{1,255}`, name ≤ 200, PNG ≤ 256 KB, 16–512 px, never WebP) and never put into a shell.

**Dead code / not to port**: `pointer.rs` (a WebKit hover workaround); `adb::screen_args` (kept for
callers that no longer exist); the `ewe-mobile-app-<package>` class (C3′ removed it); the drop veil's
Tauri drag-drop plumbing becomes libewe's file drop.

**Behaviour of the page** (not look — what the Rust `update` must do)

- *Boot* (`state.svelte.js:194-216`): `status` → `devices`; installed but not running → start it, then
  look 10 × 400 ms; "Connecting to the phone link…" until then; bus failure → "Couldn't reach this
  computer's session" + Try again; not installed → "KDE Connect isn't installed"; not running → "The
  phone link isn't running" + Start it. Nothing paired → only Devices (the welcome) is in the rail; the
  first phone paired leads to Phone. The phone in use: the remembered one, else the first paired in
  reach, else the first paired.
- *Rail* (`App.svelte:28-37`): a page shows when the phone offers a feature it needs (`loaded` while in
  reach, `supported` while away); a page whose feature is switched off on this computer shows "<Page> is
  turned off for <phone>" + Open Devices. Messages and Notifications carry a count (99+). The plate
  under the brand: the phone and its state in words ("Connected · 64% charging"). Below **720 px** of
  window the rail is icons only (labels become tooltips; the plate's name and state go).
- *Two panes* (Messages, Contacts): below **640 px of pane** one pane at a time, the detail with a back
  button (`app.css:1266`). That is a window under 836 px with the full rail (196 px), under 688 px with
  the icon rail (48 px).
- *Keys*: Ctrl+1…9 the n-th visible page; Up/Down on a rail item move and open (wrapping); Messages
  Ctrl+N (new message, only in reach), Ctrl+F (find; in one-pane mode closes the thread first);
  Contacts Ctrl+F; the composer Enter sends, Shift+Enter is a new line (not while composing an IME
  text); New message Esc, Up/Down, Enter (on a button: that button), Tab stays inside; the reply field
  and Rename Esc cancel; dialogs Esc = Cancel, Tab trapped, Cancel focused first; menus
  Up/Down/Home/End/Esc/Tab, focus back to the trigger; Remote: every key goes to the phone (paste and IME
  text as `text_send`, ≤ 500 characters a piece).
- *Live data*: events, not polling, for the phone; polling only: the theme key every 4 s (also while
  hidden — no `active()` given), "x min" labels every 30 s, the media position every 500 ms while
  playing, the Screen page's adb status every 3 s until up then 10 s and its windows every 2 s, the Apps
  page's windows every 3 s. Debounces: devices 200 ms, notifications 150 ms, media 120 ms, apps 300 ms.
- *Messages*: a thread opens with its newest 40 (`FIRST_LOAD`), "Show earlier messages" asks 60 more;
  a thread that never says it loaded stops spinning after 8 s (and is asked again next time); an empty
  answer is "no messages" only after 4 s; a sent message is "Sending…" at once, "Handed to the phone ·
  not confirmed yet" + Hide after 30 s, "Not sent: <why>" + Try again / Discard on a refusal; it settles
  when the phone reports a message of ours with the same text to the same people, newer than the thread
  was (the phone's clock); a run within 5 minutes from one side reads as one turn; the list keeps its
  place when earlier messages arrive and sticks to the end otherwise; Georgian/Unicode SMS parts are
  counted ("Sends as 2 messages").
- *Calls*: ringing / talking → the banner (gone after 45 s / 12 s: the daemon never says a call ended);
  a missed call → a warning toast.
- *Media*: the position counts on between reports; Play/Pause answers at once; sliders write on release;
  Watch here (YouTube → the browser, else the mirror if the link is up) busy while it works.
- *Remote*: every call queued in order (a click never overtakes its move); "didn't take that" when no
  key echo comes within 1.5 s; one failure toast per 5 s; a finger left down is lifted when the page goes.
- *Toasts* (`toast.svelte.js`): one at a time (a new one replaces it), bottom centre, 4 s (info,
  success) or 8 s (warning, danger, or with an action), the 2 px timer pauses while hovered or focused,
  Esc closes, `**name**` in weight 600.
- *Answers that come late*: every per-device answer is dropped when another phone was chosen meanwhile
  (`id !== app.deviceId`); devices, the clipboard and the theme carry sequence numbers; the clipboard
  switch flipped while a look was out keeps the flip.

**Risky for the port**

1. Everything slow is slow for real: a hung kdeconnectd answers nothing for 20 s a call (45 s a
   mount); `adb pair/connect` 25 s; `scrcpy --list-apps` 12+ s; `curl` 8 s; `ewe-conf` 15 s; the
   file chooser blocks. Nothing on the UI thread; every answer tagged with the device (and a sequence)
   so a late one never lands on a page shown again or on another phone.
2. `ewe-theme show ewe` (a Python start, ~0.1–0.2 s) has no limit and runs on every focus — the
   libewe runtime reads `theme-tokens.json` instead (Komble's way).
3. The verbs `--apps` and `--screen` change things (C2/C4 files, the runcommand entry, the phone's
   clipboard grant over adb) — a "status" call must not be built on them.
4. The two kdeconnect config files are Qt's (QSettings INI, `@ByteArray(…)`): `runcommand.rs`'s writer
   is round-trip tested with a real Qt reader (`tests/send.sh`, PySide6) — move it to mobile-core as is.
5. Single instance: the headless verbs must keep running **before** it (they never hand over); the
   window's `--page` must hand over.
6. Signals: keep the owner check — anything on the session bus can emit a `kdeconnect`-looking signal.
7. The mirror outlives the app; `adb kill-server` only for a server this app started.

## Shots (the recipe)

Since the switch (0.3.0-beta) the page, `src-tauri/` and `mock-shots.sh` are gone: shoot the
references from a checkout of the tag `tauri-final` (`git worktree add ../mobile-tauri-final
tauri-final`, then the old page's commands below in it).

```sh
S=<scratch folder>      # ref/ new/ side/ theme-dark/ theme-light/ (XDG_CONFIG_HOMEs) perf-home/
npm ci                  # Vite + the page, for the dev mock (node_modules stays in the worktree)
# the old page (feat/feature-rich) from the dev mock in WebKitGTK, headless, both themes
# (16 min on 2026-12-13, a median 4.8 s a shot: one cage per theme, side by side; the clock is
# held, so two runs give the same pixels). .dev-mock/ is made on the first run
# from the ewe checkout beside this repo (EWE_DIR=… names another): `ewe-theme show ewe` for
# Ewe Dark / Light, and both with every accessibility mode on.
scripts/mock-shots.sh $S/ref
MOCK_SCENES="messages-thread apps-menu" scripts/mock-shots.sh $S/ref   # only those
scripts/mock-shots.sh --list > scripts/scenes.md                       # the scene table
# the theme dirs for the libewe app and measure.sh (`build --json` writes the TOKENS FILE the
# libewe runtime reads; the page's `theme_tokens` wants `show ewe`'s css_vars — two shapes)
EWE=../ewe              # the ewe checkout (../../ewe from a .wt/ worktree)
for v in dark light; do mkdir -p $S/theme-$v/quickshell
  $EWE/bin/ewe-theme build --conf /nonexistent --scheme ewe-$v \
    --json $S/theme-$v/quickshell/theme-tokens.json --css /dev/null; done
# the app: every --shot scene in both themes into $S/new/<scene>-<theme>.png (phase 1 writes
# scripts/shots.sh as Settings' did: -w<W> scenes at W×700, a11y scenes in an a11y theme dir)
cargo build --profile fast -p ewe-mobile
scripts/shots.sh target/fast/ewe-mobile $S
python3 -I scripts/side.py $S                 # $S/side/<scene>-<theme>.png: old | new, the diff below
python3 -I scripts/side.py $S phone-dark messages-thread-w560-light   # some
# speed and memory, back to back (no network, a private bus with a stand-in daemon, a throwaway
# home, every tool that could reach the phone refused — see the script's header)
PERF_PAGES=all scripts/measure.sh /usr/bin/ewe-mobile $S/theme-dark        # or a Tauri build at 649c9f1
PERF_PAGES=all scripts/measure.sh target/release/ewe-mobile $S/theme-dark
```

**The scenes** are `scripts/scenes.md` (generated by `scripts/mock-shots.sh --list`; the scene
definitions, their mock changes and their checks live in `mock-shots.sh`): **143 scenes at
1040×700** (the ten pages as they open + their states + the window's own states) **+ 35
size variants = 178 scenes, 356 shots**. Names: `<page-id>` is the page as it opens,
`<page-id>-<state>` a state (kebab-case), `welcome…` the Devices page with nothing paired, `boot-…`,
`not-…`, `call…` the window's own states, `<scene>-w<width>` the same scene in a narrower window: 700
(the icon rail, two panes) and 560 (the icon rail, one pane) for every page, 820 (the full rail, one
pane) for the pages that lay out by width (Phone's columns, the two split pages, the apps grid), plus
the open conversation / contact, the New message picker, the Unpair dialog and a reply at 560. Files
`<scene>-<theme>.png` (`-dark`, `-light`). The libewe app's `--shot=<scene>` must set up the same
state from the same data — each description in `scenes.md` says what is on screen, and
`mock-shots.sh` says exactly which mock answers changed (`pre`/`__shot.mock`/`wrap`) and what was
clicked or typed.

**How a shot is taken** (`scripts/mock-shot.py`, Settings' and Komble's shooter): a GTK 3 window with
one WebKitGTK 4.1 view inside a headless `cage` (pixman, 1280×720 output, its own session bus, a
throwaway HOME and runtime dir, `env -i`: no `HYPRLAND_INSTANCE_SIGNATURE`, no `WAYLAND_DISPLAY` but
cage's, nothing reaches the desktop); the view sits at the output's top left at the scene's size and
the grab is cropped to it. The page is `index.html?mock=1&still&scheme=ewe-<theme>&<query>#<page>`
(`main.js`: `?mock=1` outside Tauri installs `src/lib/devmock.js`; `still` turns CSS transitions and
animations off — which also holds every toast, its timer is a CSS animation — and makes the mock's
delays 0; `#<page>` opens that page). The clock is **held at 2026-12-13 10:30:00.000 Asia/Tbilisi** —
it does not tick (a user script replaces `Date`; `TZ=Asia/Tbilisi`, `LANG=en_US.UTF-8`: times read
"08:30 AM"): the mock dates everything from "now" and the page measures from "now" (the thread's days,
"12 min", "3 hours ago", the media position 1:04 of 3:21 — a ticking clock made that 1:02…1:04 by the
luck of the timing), so the app's demo clock must be the same held instant. Timers still run. The rail's foot says `ewe Mobile <package.json version>`: the browser has no Tauri, so once
the mock is installed a stand-in `__TAURI_INTERNALS__` answers `getVersion()` (nothing else). Every
job starts with empty localStorage (the view's storage lives as long as the session: the phone in use
and the Screen options would leak from one scene into the next) and a URL of its own (`&shot=<n>`: two
URLs that differ only in `#page` are one document to WebKit — no reload). A shot waits for the fonts
(Geist, Geist Mono, Lucide), runs the scene's `pre` snippets at document start (mock answers the boot
already needs; timers frozen from the start), then its steps 0.6 s apart (awaiting promises), checks
its `expect` (never a click: `hasbtn`, not `btn`), waits for images, then for 2 s without a changed
pixel (≤ 12 s). Timers that would end a state are frozen per scene (`__shot.freeze(ms)`: the 8 s
"thread never loaded", the 30 s "not confirmed", Look again's 1.5 s).
A failed check retries the shot once in a fresh session; the run fails if it still fails.

**The data** (`src/lib/devmock.js`, "everyone in here is made up"): the phone **Pixel 9** (`mock_pixel`,
LTE good signal, 64 %, every plugin), this computer **ewe-laptop**; `scene=two` adds a **Galaxy Tab
S9** (91 % charging); six conversations (Nino Abashidze — the lake, a picture, a link, the gate code,
unread; Giorgi Lomidze; MyBank; a Georgian group with მარიამ კაპანაძე; a parcel number; a code from
2020), ten contacts (+1 202 555 01xx, example.org), six notifications (Signal ×2 with reply, Calendar,
Mail, and silent Weather and System), Spotify playing "Suliko" (Trio Mandili) with YouTube as a second
player, 27 apps (3 system), one received file `IMG_2041.jpg`, the debugging link connected
(`adb-0A1B2C3D4E5F6G-AbCdEf` at 192.168.1.5); KDE Connect's pairing key `B2F0AC1E`. Per-scene
changes are in `mock-shots.sh` (made-up words only: "Thanks, paid.", "+1 202 555 0199", "ewe-desk", …). Nothing in the mock or the
scenes looks like the owner's (no real name, number, e-mail or the hostname).

**Gotchas of the shooter** (each cost a run): a script WebKit evaluates has no base URL —
`import('/src/…')` throws "does not resolve to a valid URL"; `__shot.st()` takes the state module the
mock hands out (`__EWE_MOBILE_MOCK__.state`, the page's own instance) or imports by its whole URL;
Tauri rejects a failed command with the back end's **string**, so `__shot.fail(msg)` rejects with a
string too (the page prints `String(e)` in places); the headless cage has **no keyboard device**, so
its window is never active and `element.focus()` fires no `focus` event — the Remote scenes dispatch
one by hand, and no field in any shot shows a focus ring (the composer's autofocus, the search fields).

**Quirks the reference shows as they are** (bugs in `feat/feature-rich`; "the design does not change"
— the lead decides whether the port keeps them, then they go under Known differences): (1) the ⋯ menu's
class `menu-floating` has **no CSS rule** anywhere in `src/`, so the open menu is not floating — it lies
in the row's flow beside its trigger, its computed `top/left` unused (`devices-menu`, `apps-menu`); the
component's comment and placement code mean a menu below the trigger, right-aligned. (2) The first
scrcpy listing says "Reading the apps…" — "Asking scrcpy for the apps — about twelve seconds…" shows
only when re-reading (`apps-scrcpy-loading` / `-refresh`: `app.apps.fallback` is set only after the
first answer). (3) Ctrl+1…9 counts the *visible* rail items (a tablet without Messages shifts them).

**Not shot** (and why): the drop veil "Drop to send to Pixel 9" — it shows only on Tauri's drag-drop
event, which the browser mock has no way to raise (`api.onFileDrop` is a no-op under the mock); the
file chooser behind Send files… (GTK/portal); the mirror's and scrcpy's own windows (`ewe-mobile-screen`
— scrcpy's, not the page); motion: the touchpad held/dragging (pointer capture and a hold timer), a
slider mid-drag, the media position moving, toasts' timers, spinners turning, hover and keyboard focus
(above); a real KDE Connect / phone (never, by rule). Check those by hand against the behaviour notes.

The phase-0 set (356 PNGs + `shots.log`) is in the session scratch folder
`…/scratchpad/mobile-port/ref/` (not committed: regenerate with the command above).

**measure.sh, checked once** (2026-12-13, against the installed `/usr/bin/ewe-mobile` 0.2.2-beta,
`PERF_RUNS=1 PERF_WARMUP=0 PERF_PAGES="messages apps"`, a loaded box — a check of the script, not a
measurement): the Phone page painted against the stand-in Pixel 9 inside the network namespace (first
frame 1.6 s, painted 1.9 s, PSS 224 MB over ewe-mobile + WebKitWebProcess + WebKitNetworkProcess);
both `--page` hand-overs reached the window (Messages: "turned off" — the stand-in offers no `sms`;
Apps: the fixture's five apps). The real numbers are phase 3's, with a Tauri build at `649c9f1`.

**The app's shots (phase 1, `scripts/shot.sh` + `shots.sh`).** Each `--shot=<scene>` runs in a
headless cage (pixman, 1280×720) under `dbus-run-session` with a throwaway HOME and runtime dir,
`env -i`, `EWE_MOBILE_NO_DAEMON=1`, `TZ=Asia/Tbilisi`, `LANG=en_US.UTF-8` and
`LIBEWE_SCHEME=ewe-<theme>` (libewe's built-in scheme; the `-a11y` scenes read an
`ewe-theme build` tokens file with every accessibility mode on); the root is laid out at the scene's
size at the output's top left (`--shot-width/-height`) and `side.py` crops to it. The app's demo is
devmock.js (`app/src/demo.rs`): the same query per scene, the same `pre`, the same clicks, the clock
held at the reference's instant. Put the stand-in tools first: `PATH=$PWD/tests/fakebin:$PATH
scripts/shots.sh target/debug/ewe-mobile $S <scene…>` (no scene: every scene of `scenes.md`, all 178 since phase 3; ~3 s a shot on the debug build;
SHOT_WAIT=8 for `messages-empty`, `phone-empty`, `not-running`).

## Measured

**Phase 3, 2026-12-13** — `scripts/measure.sh`, headless cage 1280×720, Ewe Dark, a fixture home
each, no network (`unshare --net`), a private bus with the stand-in daemon (one paired Pixel 9 in
reach), every phone-reaching tool refused, `PERF_PAGES=all` (the ten ids handed to the running
window with `--page`, 2 s apart), 1 warm-up + 5 runs each, back to back on a box at load ~18 (the
other agents' builds — the Tauri numbers suffer more from it than phase 1's): the Tauri release
build of this branch (`npm ci && npm run tauri build -- --no-bundle` at `abf9f06`, mobile-core
inside) against `target/release/ewe-mobile-next` at `abf9f06` (all ten pages; fat LTO,
opt-level "s", tiny-skia at 3, stripped).

| | Tauri + WebKitGTK (this branch) | ewe-mobile-next (libewe, tiny-skia) |
|---|---|---|
| first frame | 672 ms (476–966) | **77 ms** (74–125) |
| painted (settled look) | 1038 ms (721–1522) | **120 ms** (106–148) |
| PSS at +5 s | 279.3 MB (ewe-mobile 109.3 + WebKitWebProcess 150.8 + WebKitNetworkProcess 19.2) | **19.3 MB** (one process) |
| RSS at +5 s | 481.0 MB | 26.1 MB |
| PSS after all ten pages | 287.3 MB (273.9–288.8) | **20.1 MB** (19.8–20.2) |
| RSS after all ten pages | 489.1 MB | 26.9 MB |
| processes | 3 | 1 |
| binary | 7.0 MB + webkit2gtk-4.1 + gtk3 | 18.5 MB stripped (no WebKit; the ICU data for dates and times compiled in) |

Both builds painted the same pages from the stand-in (`PERF_KEEP` frames: Phone with Send
clipboard and "Screen link", Messages and Media "turned off for Pixel 9" — the stand-in offers no
`sms`/`mprisremote` — Apps with the fixture's five apps, Screen's four steps, Devices), and every
`--page` hand-over reached the running window. Visiting all ten pages costs the libewe window
0.8 MB of PSS (WebKit: 8 MB).

**Phase 1, 2026-12-13** — `scripts/measure.sh`, headless cage 1280×720, Ewe Dark
(`…/mobile-port/theme-dark`), a fixture home each, no network (`unshare --net`), a private bus with
no activation and the repo's stand-in daemon (one paired Pixel 9 in reach), every phone-reaching
tool refused, `PERF_PAGES=all` (the ten ids handed to the running window with `--page`, 2 s apart),
1 warm-up + 5 runs each, back to back on a box at load ~5 (the other agents' builds): the Tauri
release build of this branch (`npm ci && npm run tauri build -- --no-bundle`, mobile-core inside)
against `target/release/ewe-mobile-next` (fat LTO, opt-level "s", tiny-skia at 3, stripped).

| | Tauri + WebKitGTK (this branch) | ewe-mobile-next (libewe, tiny-skia) |
|---|---|---|
| first frame | 315 ms (285–416) | **56 ms** (55–72) |
| painted (settled look) | 451 ms (383–518) | **73 ms** (72–88) |
| PSS at +5 s | 263.8 MB (ewe-mobile 102.0 + WebKitWebProcess 143.5 + WebKitNetworkProcess 18.7) | **23.6 MB** (one process) |
| RSS at +5 s | 483.5 MB | 30.6 MB |
| PSS after all ten pages | 273.5 MB (271.6–275.0) | **23.8 MB** (23.6–24.0; seven pages are placeholders) |
| processes | 3 | 1 |
| binary | 7.0 MB + webkit2gtk-4.1 + gtk3 | 17.9 MB stripped (no WebKit) |

Both builds painted the same Phone page from the stand-in (`PERF_KEEP` frames: Pixel 9 connected,
Send clipboard, Clipboard both ways with "Screen link", "Nothing waiting on the phone.") and every
`--page` hand-over reached the running window; the Devices frames of the two builds differ in 1.6 %
of pixels. The after-pages number says little until the slices fill their pages; phase 3 measures
again.

## Known differences (final, phase 3)

Every scene of `scripts/scenes.md` shot in both themes beside `feat/feature-rich`'s page and looked
at (the per-scene table: `…/scratchpad/mobile-port/int/report.md`: 140 parity, 22 fixed in phase 3,
16 with a difference below; the largest 9.0 % of pixels). What still differs, deduplicated across
the slices:

**Intended (decided)**
- **The ⋯ menus float** under their button, right-aligned (libewe `menu_at`, `Placement::BelowEnd`)
  — 0.2.x has no CSS for `menu-floating`, so its open menu lies in the row's flow (`devices-menu`,
  `apps-menu`). *Lead decision (a).*
- **The clipboard's look grants nothing** (review 2, *lead decision*): opening Phone or Screen with
  the link up and phone → here missing says "Not allowed yet." with an **Allow** button (new word;
  "Try again" stays for a grant that failed); 0.2.x's look granted on the way. Only the Screen
  page's look may start adb's server (the setup page); Media and Apps look without one; a server is
  started for actions only.
- **Files dropped on the rail go to the phone too** (*lead decision*), and the veil shows over the
  pane wherever the drag is over the window (0.2.x: the same window-wide drop).
- **Remote's line outlives the page** and the finger is up only once a release went through
  (review 1) — 0.2.x's chain did the first; the second is a fix.
- **Fixes of feature-rich behaviour** (review 3–8): an attachment opens only when it is the one
  asked for; Stop with no serial ends only this window's mirrors, another launch's mirror of an
  unknown phone is not "Mirroring"; one attachment fetch at a time; Try again only in reach.
- **No `ewe-theme show` on every focus, no 4 s poll of `user-theme.json`**: libewe's runtime follows
  `theme-tokens.json` live, so App.svelte's `watchTheme` and the back end's `de_prefs`/
  `theme_tokens` are not called by the libewe app.
- **The phone in use and the Screen options are remembered** in `$XDG_STATE_HOME/<app id>/`
  (`device.json`, `screen.json`; were WebKit's localStorage `ewe-mobile.device`/`.screen`).
- **The app id is `ewe-mobile-next`** until the switch (*lead decision (c)*); `--version` adds
  `"toolkit": "libewe …"`.
- **The welcome's step dots** are the solid accent the reference draws (a lower cascade layer),
  and its sheep is libewe's bold cut.
- **A growing composer keeps the end of the conversation in view** (`messages-composer-long`):
  0.2.x's list kept its scroll offset and let the composer cover the last message.

**Accepted (the toolkit)**
- **Text** is rasterised by tiny-skia/cosmic-text, not WebKit: glyphs sit ~1 px higher and
  antialias differently (most of the 1–3 % of pixels that differ), and run ~2 % wider, so a line
  near its edge wraps a word earlier ("It usually starts by itself when you sign in." in two
  lines at 1040). No letter-spacing: the pairing code's six digits are not spread
  (`screen-pairing*`). No text selection anywhere.
- **Scrollbars** are iced's, shown while a list overflows (Contacts, New message, the apps grid,
  a long page), not WebKit's overlay.
- **Focus rings and carets** show at once on programmatic focus — Unpair's Cancel, New message's
  field, the composer, Rename (its name shown selected): the headless reference window never had
  focus.
- **libewe's slider** draws its fill left of the thumb (Media's position and volume).
- **A notification's text** is cut after four lines (no `line-clamp`: no "…" on the fourth).
- **Pictures**: a contact's photo and the album art are cut square when decoded (tiny-skia ignores
  an image's clip and corner radius — libewe ask 2); the demo's made-up faces are drawn round in
  their SVG, and the demo's SVG app icons' inner glyphs come out smaller than WebKit draws them
  (`apps-w560`, demo data only: real icons are PNGs).
- **A busy primary button's spinner** (Mirror screen while scrcpy starts) is `--on-accent` but not
  dimmed with the disabled button (`screen-starting`).
- **New message**: the dialog is ~24 px wider and its field ~4 px taller (libewe's dialog and
  field).
- The toast's divider, × and wrap are 0.2.x's (`app/src/toast.rs`); its rise is libewe's motion.

## Gotchas

Phase 3 (one app):
- **Three scenes need SHOT_WAIT ≥ 6** (`messages-empty`, `phone-empty`: "no messages" only after
  the page's 4 s; `not-running`: the boot's ten looks 400 ms apart) — at 4 they show "Reading
  messages…" / "Connecting to the phone link…".
- **`.page > .ewe-empty` has `space-lg` over it** in app.css: an Empty that is a block of the page
  is `parts::page_empty`, not `parts::empty` (Apps' and Screen's states sat 32 px high).
- **A list's body takes the list's height** (`.split__scroll { flex: 1 }`): an empty list body
  is `Length::Fill` or the foot rides up under it.
- **Every adb command that talks to the server starts one** (`adb devices`, `adb mdns services`,
  `adb pair`): a look must probe the port first (`adb::status_passive`, `ANDROID_ADB_SERVER_PORT`);
  `tests/apps.sh` runs a stand-in listener so its verbs see a server "up".
- **iced's flex row gives a `Fill` text everything** and the controls after it nothing: a
  max-content box (the toast) is measured with `Fill` taken as intrinsic, then laid out at that
  width (`toast::MaxContent`; libewe's `FitColumn` is crate-private).
- **A drop target under the shell** (never drawn) makes the whole window take a system drop; the
  drop look of a target that is hovered would otherwise wash what it covers (`files::Unseen`).
- **The Runner runs no subscriptions**: a test of something a subscription's drop does (Remote's
  lift guard) drops the guard by hand; a late answer is `Tap::slow(cmd, d)` (`Fake::delay`), and a
  task spawned on the runner's runtime needs a sleeping task pushed to let the paused clock run.
- **`ewe::test::app(..).has_text` matches a whole text**: "Pixel 9 isn’t in reach", not a part.

Phase 1:
- **`tests/smoke.sh`'s `--adb-status` starts a real adb server** (its `adb start-server` runs whatever
  `adb` is on PATH, with the test's throwaway HOME): run it as `PATH=$PWD/tests/fakebin:$PATH
  tests/smoke.sh <binary>`. It happened once in this phase (killed by pid at once); every script of
  the port puts `tests/fakebin` first.
- **A demo event sent before the boot is lost**: an event's `mine` (`device == app.deviceId`) is
  false until the devices are read. The demo sends its scripted moments (`call=1`, the received
  file) with the scene's steps, 600 ms on — never from `listen`.
- **CSS grid's `align-items: stretch`** has no iced equivalent: `Fill` heights in a `Shrink` row
  collapse to nothing. `grid::Tracks` lays a row's cells out twice (natural, then all at the
  tallest); a cell that should fill keeps `Shrink` and is forced by its limits' minimum, its content
  centred by a `container(..).align_y(Center)` (also Shrink).
- **iced borders take no room; CSS's do** (`box-sizing: border-box`): the well's padding is
  `space-xs + border-1`, the pane is padded by its border; a CSS `box-shadow` ring sits *outside*
  (the plate's status dot is drawn 12 px with its 2 px ring as a border).
- **The overline section titles are not upper case** (`.ewe-section__title--overline` sets size,
  weight and tracking only).
- **A layered CSS rule loses to an unlayered one**: app.css' rules are in `@layer components`,
  components.css is not — when the two disagree the reference shows components.css (the welcome's
  dots). Read the reference shot, not only the rule.
- **`rustfmt` moves an `// ewe-lint: allow` off the line it covers** when it reflows a call: name the
  duration as a `const` with the comment on its line.
- **The token lint reads every colour string in `app/src`**, the demo's data included: the mock's
  picture colours live in `app/demo/pictures.json`.
- **The test runtime's clock is paused** (`start_paused`): timers (200 ms looks, the 4 s "no messages
  yet") pass at once when nothing else is to do; a 45 s call banner does not pass within `SOON`.
- **libewe's `switch(..).label(..)` draws the label** beside the switch: a row's switch takes no
  label (its row names it; libewe ask: an accessible name without a visible label).

## libewe asks (deduplicated, phase 3 — for the lead)

Built app-side for now (libewe stays at `0fa4886`); most are Settings' or Komble's asks too:

1. **switch**: an accessible name without a visible label (`.label()` draws it) — Settings' ask 13.
2. **image**: a corner radius and a clip tiny-skia honours (a raster photo in a round avatar, an app
   icon's corners) — Settings' ask 19; photos and covers are cut square when decoded meanwhile.
3. **A grid with `align-items: stretch`** and auto-fill/auto-fit tracks (`grid::Tracks` here,
   `grid::fill_grid` in Settings).
4. **side_nav**: a slot between the brand and the items (the plate — the phone in use) and a count
   badge on the icon in the compact rail (`rail.rs`).
5. **text**: a line clamp ("the first four lines, then …").
6. **drag_area**: a system drag *over* the window (enter/leave) for a veil, and an area-level
   "take drops anywhere" — meanwhile `Gate` reads `transfer::hovering` per frame and a drop target
   under the shell (`Unseen`) takes them.
7. **list well**: rows 2 px apart without dividers, padding inside the edge (`parts::well`) —
   Settings' ask 3.
8. **status dot** with its ring outside (CSS box-shadow), so `avatar`'s `Presence` can serve the
   plate; `menu_at` with `Placement::BelowEnd` works as asked.
9. **toast**: words that wrap onto more lines (max-content up to `panel-lg`), the divider before ×
   with or without an action, a small × — and a hold for shots (Settings' ask 15) — `toast.rs`.
10. **rich text**: a span that starts or ends inside a word keeps its face (cosmic-text 0.15 shapes
    an all-ASCII word in one run) — `parts::rich::glue` puts U+2060 there meanwhile (an iced /
    cosmic-text fix upstream would make it go).
11. **button**: a busy look — disabled with a small spinner before the words (`parts::busy_button`;
    Settings' ask 10).
12. **A max-content / fit wrapper** (`FitColumn` is `pub(crate)`): `toast::MaxContent` meanwhile.
13. **textarea / field**: round ends (the composer's pill, `pill.rs`), a negative side margin for a
    dialog's list (`bleed.rs`), a dashed edge (Files' drop zone, Settings' ask 11).
14. **Pointer capture and a key sink**: Remote's pad takes the pointer until the button comes up
    (`pad.rs`) and its typing box sends keys, not text, to the phone (`keys.rs`).
15. **Focus**: programmatic focus without a ring until a key is pressed (Settings' ask 17).
16. **slider**: no fill left of the thumb (a plain track), as 0.2.x drew Media's.

## Review (Fable, phase 3) — what was fixed

A read-only review of the merge (`0524ce6`, frozen at `.wt/mobile-review`): nothing leaks, nothing
acts on a stale answer, a double click or the wrong phone. Fixed on `int/mobile-phase2`, each with
a regression test:

| # | finding | fix | commit |
|---|---|---|---|
| 1 | MED Remote: a finger held down was not lifted when the page was left with its release still queued (the finger counted as up when the release was *queued*; the queue died with the page); keys typed behind a call that was out were dropped on leaving (0.2.x kept sending) | the line (`pages::remote::Line`) outlives the page: one task per call on a fair lock; the finger is up only when a release is *answered* ok; the lift guard sends one through the line unless one is in it, and once more if that one fails after the page went | `8b883ac` |
| 2 | MED (lead decision) a status read granted: `clipboard_state` ran `pm grant … READ_LOGS`, `appops set …` and `ewe:clipboard`; every look at the link ran adb commands that start adb's server | `clipboard_state` looks only (`clip::Ask::Look`); the grant is the row's **Allow** (`clipboard_allow`) or a verb that opened the link; `adb::status_passive` probes the server's port before any adb command; a server is started (and stopped with the window) only for actions — mirror, Watch here's mirror, an app here, pair, connect, Allow — and the Screen page's own look (the page that sets the link up: Wireless debugging cannot be found without one) | `1707a74` |
| 3 | LOW an attachment event opened another requester's file when one was wanted | open only on `name == uid` or a file named after it | `c23b5ab` |
| 4 | LOW with no serial, Stop killed any mirror in the session; another launch's mirror of unknown phone showed "Mirroring" | Stop with no serial ends only this process's windows; an external mirror counts only when both serials are known and equal | `052c702` |
| 5 | LOW phone pictures decoded without bounds | `ImageReader` + `Limits` (4096 px a side, the allocation bounded) | `763d01b` |
| 6 | LOW the C2/C4 housekeeping ran once per `apps`/`devices` event | once per phone per burst (300 ms, the page's appsSoon) | `c781ccc` |
| 7 | LOW a phone-named path checked on the signal pump (`just_written`) and in `storage_open` (`is_dir`) — a dead mount stalls them | `tokio::fs` on its own task, 5 s at most | `c781ccc` |
| 8 | LOW gaps: one attachment fetch at a time; `Retry` and the dial usable-gated; non-UTF-8 dropped paths; `scrcpy-apps.json` written in place; Remote's typed text in `{:?}` | per-uid fetch guard, gates; `Api::share_files(&[PathBuf])` straight to `kdc::share_paths`; temp + rename; `Private` for typed/pasted text, a reply, a code, a search, and the typed fields of five pages' state — `tests/pages.rs` holds the privacy test across every page | `c23b5ab`, `c83af86`, `a55a5dc` (`21e8043`: the screen store's `{:?}`) |

Not done (optional, the review's perf notes): the open conversation as a virtual list instead of a
rebuilt `Column` (`pages/messages.rs`), and the threads' and contacts' search lower-casing every
row on each frame while a search is typed (`filtered()`) — both only cost while a long thread is
open or a search is typed.

## Phase 4: the switch — checklist

The merged app is `ewe-mobile-next` beside the Tauri build. The switch makes it `ewe-mobile` in
the same package with the same contracts (the inventory above). In order (Settings'
`docs/SETTINGS-LIBEWE.md` "Phase 4" is the model):

**Before**

1. The owner's go — and **the owner's call on the feature-rich features**, which have never met a
   real phone (the port changed nothing about that): the phone's apps in the screen window (C3′,
   `--open-app`), smooth mirror sound / Quick response (C11), the clipboard both ways (C9, now
   with the lead's look-only Allow), Watch here / Watch on phone (C8, the runcommand entry),
   `--send` / `--send-text` (C7). Ship them, or hold them, before the switch release.
2. Tag the last Tauri commit **`tauri-final`** (the 0.2.x references and the dev mock are
   regenerated from it: `scripts/mock-shots.sh`).
3. A real pass **by the owner on his own phone** (agents never talk to it): every page against the
   real kdeconnectd; pairing from the welcome; a reply, a message (Sending → sent), an attachment;
   Media's sliders and Watch here; Files' Open (sshfs), a drop on the rail and on the pane, Send
   files… (the portal picker); Screen's four steps and Allow; Apps here/on the phone; Remote's pad,
   hold-to-drag, wheel and typing; the ewe.phone plugin's calls (below). Fix what it finds on a
   `mobile/real-fixes` branch.
4. The lead's calls still open: the Screen page's look may start adb's server while the link is
   not up (review 2); the Allow button's word (new); the two optional perf notes above.

**The names**

- `app/Cargo.toml`: package and `[[bin]]` `ewe-mobile-next` → `ewe-mobile` (the lib stays
  `ewe_mobile`); `app.rs` `App::ID` `"ewe-mobile-next"` → `"ewe-mobile"` — the Wayland app id =
  `StartupWMClass=ewe-mobile` (the shell's `focusApp`/`entryForClass`), the single-instance bus
  name (`org.ewe.ewe_mobile`), the journal tag (`journalctl -t ewe-mobile -p crit`: libewe logs
  panics under `App::ID`) and the state folder. `App::NAME` stays **`ewe Mobile`**.
- The state folder moves with the id: `$XDG_STATE_HOME/ewe-mobile-next/{device.json,screen.json}`
  → `$XDG_STATE_HOME/ewe-mobile/` (only dev boxes have the `-next` one). 0.2.x kept both in WebKit
  localStorage (`~/.local/share/io.github.prj786.ewe-mobile/`, keys `ewe-mobile.device`,
  `ewe-mobile.screen`): not carried over — the first start picks the phone as 0.2.x did with none
  remembered, the Screen options start at their defaults (say so in the release notes, or read
  the two keys once: lead's call).
- The scripts and this file's recipes: `target/*/ewe-mobile-next` → `ewe-mobile` (`shot.sh`'s
  header, `shots.sh`, `measure.sh`); `tests/*.sh`' default binary
  `src-tauri/target/release/ewe-mobile` → `target/release/ewe-mobile`.

**The package** (`PKGBUILD`)

- `build()`: `cargo build --release --locked -p ewe-mobile` from the workspace root — no `npm ci`,
  no Tauri CLI (the "never bare cargo build" comment goes). Keep `options=(!lto !debug)`.
- `package()`: `install -Dm755 target/release/ewe-mobile "$pkgdir/usr/bin/ewe-mobile"`;
  `packaging/io.github.prj786.ewe-mobile.desktop` (unchanged), `packaging/ewe-mobile.svg`,
  LICENSE. The PNG icons come from `src-tauri/icons/{32,64,128,256}x*.png` today: move them to
  `packaging/icons/` first. The Geist and Lucide licences come from `src/assets/` today: the faces
  are libewe's now (compiled in) — take the licence files from libewe (or move them to
  `packaging/licenses/`).
- `depends`: drop `webkit2gtk-4.1`, `gtk3`; add `wayland`, `libxkbcommon` (winit opens them with
  dlopen, as ewe Files' and ewe Settings' PKGBUILDs list them); keep `kdeconnect`, `sshfs`, the
  `optdepends` (ewe, ewe-apps, android-tools, scrcpy) and `conflicts=('eep<0.4.1beta')`.
- `makedepends`: `rust cargo git` (libewe is a git dependency) — no `nodejs`, `npm`.
- `release.yml`: the Arch container's `pacman -S` list loses `nodejs npm webkit2gtk-4.1 gtk3
  librsvg`; the `_tag`/`pkgver` rewrite and the release asset's name (ewe-repo's `publish.yml`
  fetches it by name, opt-in) stay.

**CI** (`.github/workflows/ci.yml`): no WebKit stack, no Node, no "Tauri npm and Rust versions
agree" step; `rust-cache` on the workspace root; `cargo fmt --all --check`, `cargo clippy
--workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` with
`tests/fakebin` first on PATH, the token lint (`cargo ewe lint` in `app/`), `bash -n PKGBUILD`;
the private-bus scripts (`tests/{apps,origin,remote,send}.sh`) keep `dbus-daemon python3-dbus
python3-gi` (and PySide6 for `send.sh`'s Qt round trip).

**What goes, what stays**

- Goes: `src-tauri/` (and the workspace's `exclude`; its dead `pointer.rs` with it), `src/`,
  `index.html`, `package.json`, `package-lock.json`, `vite.config.js`, `svelte.config.js`,
  `jsconfig.json`, `tests/*.test.js` (their cases are Rust tests now: `format.test.js` →
  `store/talk/text.rs` and `format.rs`, `remote.test.js` → `pages/remote/touch.rs`,
  `watch.test.js` → `store/media/watch.rs`, `apps.test.js` → `pages/apps.rs`),
  `scripts/{mock-shots.sh,mock-shot.py,vite.mock.config.js}` (the references stay in the scratch
  folders; regenerate from `tauri-final`). In mobile-core, what only the Tauri build called:
  `tools::de_prefs`/`theme_tokens`, `adb::screen_args` (with their tests), the commands only
  `src-tauri/src/commands.rs` wraps.
- Stays: `crates/mobile-core`, `app/`, `packaging/`, `scripts/{shots.sh,shot.sh,side.py,
  measure.sh,scenes.md,gen-icons.sh}`, `tests/{*.sh,fakebin,fixtures,standin-*.py}`, `docs/`.

**What ewe, the plugin and the Android app need: nothing.** Same `/usr/bin/ewe-mobile`, the same
desktop entry, app id `ewe-mobile`, title `ewe Mobile`, the same flags and JSON, the same files
and classes. Check each caller after the switch: the ewe.phone plugin — `ewe-mobile --page
phone|messages` (`Phone.qml:282`, `Page.qml:38`) then `Shell.focusApp(["ewe-mobile"])`,
`entryForClass("ewe-mobile")` (`Page.qml:46`, `Globals.qml`), a phone notification's click
(`--page notifications`), the bridge's `shutil.which("ewe-mobile")`, `--open-app <pkg> --device
<id> [--here]` and `--screen --device <id>` (`kdeconnect-bridge.py:552-567`); ewe-apps Files'
`--status` and `--send` (Send to <phone>); the C4 launcher entries (`Exec=ewe-mobile --open-app
<pkg>`); the runcommand entry (`ewe-mobile --watch-on-phone --device <id>`) from the phone;
hyprland.lua's float rule for `ewe-mobile-screen`.

**Stale mentions** (ewe's lane, not this repo): ewe `dotfiles/hypr/hyprland.lua:855` (the comment)
and `CLAUDE.md:688` still name the `ewe-mobile-app-<package>` class that C3′ removed — no rule
matches it.

**Vault** (same change): `03-Components` (ewe Mobile: native on libewe, the measured numbers),
`01-Overview/Roadmap and Status.md` + `Version Ledger.md`, the Decision Index for the intended
changes under Known differences (the look-only clipboard and the passive adb look; drops on the
rail; the window-wide toasts' wrap), `Troubleshooting Knowledge.md` (the gotchas below),
`ewe-facts.json` (ewe-mobile's toolkit); the AGENTS.md line on ewe Mobile; `vault-check.sh` green.

## Status

- 2026-12-13: plan written; worktree `.wt/mobile-libewe` (`feat/mobile-libewe` from
  `feat/feature-rich` `4e3f1a4`); phases 0 and 1 started.
- 2026-12-13: **phase 0 done** on `mobile/ref` (worktree `.wt/mobile-ref`, from `649c9f1`): the
  contract inventory above; `scripts/mock-shot.py`, `mock-shots.sh`, `vite.mock.config.js`, `side.py`,
  `measure.sh`, `scenes.md`; **178 scenes, 356 reference shots** (both themes) in the session scratch
  folder; `measure.sh` checked against the installed 0.2.2-beta. Found on the way: the unstyled
  `menu-floating` (⋯ menus lie in the row), the scrcpy first-listing wording, `--apps`/`--screen`
  being verbs that change things, `ewe-mobile-app-<package>` still named in ewe's `hyprland.lua`
  comment and `CLAUDE.md` though C3′ removed it.
- 2026-12-13: **phase 1 done** on `feat/mobile-libewe` (worktree `.wt/mobile-libewe`): mobile-core
  split (`4034235`; the Tauri build on it through `src-tauri/src/commands.rs`, `cargo check` and
  `clippy -D warnings` clean there; `tests/smoke.sh` green on `ewe-mobile-next`); the app
  `ewe-mobile-next` (`6f86a00` …): the window, the rail with the phone in use, the boot states, the
  call and away banners, a feature turned off, live KDE Connect events (the Feed subscription), toasts,
  the live theme, single instance with the arguments handed over, the headless verbs before all of it
  (`mobile_core::launch`), `--version`, `--shot=` on devmock.js' answers, the window-wide drop;
  **Devices** (welcome, pairing, rename, the features, Unpair), **Phone** and **Notifications** at
  parity; seven placeholders. Tests: mobile-core 87 (+ 8 ignored private-bus/live), the app's 18
  unit + 14 flow + 2 command-line (every verb on the built binary). Shots: the 60 phase-1 scenes
  (`boot|not|call|missed|phone|notifications|devices|welcome`, widths included) × 2 themes = 120
  pairs beside the references (`side.py`), all within 4 % of pixels (font rasterisation); ~25
  pairs looked at closely (every page and state kind, both themes, 700 and 560), the rest ranked by
  their diff — the visible differences are under Known differences. Measured (above): first frame
  56 ms vs 315, PSS 23.6 MB vs 263.8, and on the real back end (the stand-in daemon) both builds
  paint the same page. Merged `mobile/ref` (`90a8171`,
  `bb06e98`). Phase 2's three slices can start from here (see "Phase 2: the split").
- 2026-12-13: **phase 2 merged** into `int/mobile-phase2` (`0524ce6`: talk, files + media, screen +
  apps; 243 tests).
- 2026-12-13: **phase 3 (integration) done** on `int/mobile-phase2`: one app instead of three
  slices' copies (`21e8043`: parts::{face,pane,rich}, one busy button, one dial, the screen store's
  loaders; `abf9f06`: the window's toaster that wraps, one rich-text glue, shots.sh shoots all 178;
  `b5edb0f`: drops on the rail; `c2494ba`: the page's Empty and the list foot from the shots); the
  Fable review's eight findings fixed with regression tests (`8b883ac`, `1707a74`, `c23b5ab`,
  `052c702`, `763d01b`, `c781ccc`, `c83af86`, `a55a5dc` — see "Review"); `tests/pages.rs` (every
  `--page` hand-over, all ten pages send nothing, privacy across every page, a phone that leaves
  mid-action on every page, drops on the rail). Shots: all 178 scenes × 2 themes beside the
  references, every side-by-side looked at (contact sheets, then close crops): 140 parity, 22 fixed
  in phase 3, 16 known; none worse than the merge's. Measured (above): first frame 77 ms vs 672,
  PSS 19.3 MB vs 279.3, 20.1 vs 287.3 after all ten pages, 18.5 MB binary. Checks: fmt, clippy
  `-D warnings`, `cargo test --workspace` (mobile-core 91 + 8 ignored, the app 82 unit + 87 flow +
  2 command-line), the token lint, `cargo check` in `src-tauri`, `tests/{smoke,apps,origin,remote,
  send}.sh` on the merged binary with the stand-ins first on PATH. Next: the lead's calls and the
  owner's (Phase 4 "Before").
- 2026-12-14: **the switch, 0.3.0-beta** (`feat/libewe-switch`; the owner: "release everything
  that's missing, I will test it on my laptop" — the feature-rich features ship). The last
  commit with the Tauri build (`7afb871`: 0.2.2 + the feature-rich features + the libewe app
  beside it + `mock-shots.sh`) is the tag **`tauri-final`**. The app is `ewe-mobile`: package,
  binary and app id (bus `org.ewe.ewe_mobile`, the state folder `$XDG_STATE_HOME/ewe-mobile/`, a
  panic's journal tag); libewe pinned at `ddb04cb` (one Wayland data device per app, so Hyprland
  offers drops — on the window and the rail — and the selection: `[patch.crates-io]` gains
  `clipboard_wayland` beside `iced_tiny_skia`, same rev). Gone: `src-tauri/`, `src/`, the npm
  and Vite files, `tests/*.test.js`, `scripts/{mock-shots.sh,mock-shot.py,vite.mock.config.js}`,
  and in mobile-core what only the Tauri build called (`tools::de_prefs`/`theme_tokens`,
  `crash` — libewe logs a panic under the app id —, `adb::screen_args`, its tests kept on
  `mirror_args`). The icons in `packaging/icons/`, the faces' licences in
  `packaging/licenses/`. PKGBUILD: `cargo build --release --locked -p ewe-mobile`, depends
  `wayland libxkbcommon` (no `webkit2gtk-4.1 gtk3`), makedepends `rust cargo git`; release.yml
  without Node/WebKit/GTK; CI: fmt, clippy `-D warnings`, `cargo test --workspace` with the fakes
  first on PATH, the token lint at the pinned rev, the private-bus scripts on the debug binary.
  0.2.x's remembered phone and Screen options (WebKit localStorage) are not carried over: the
  first start picks the phone as 0.2.x did with none remembered; the Screen options start at
  their defaults (the release notes say so). The owner's real-phone pass (Before 3) did not run
  before this release: the owner tests on the laptop.
