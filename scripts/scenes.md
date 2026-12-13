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

| scene | page | what it shows |
|---|---|---|
| `boot-starting` | (none) | Before KDE Connect answers: the spinner and “Connecting to the phone link…” |
| `boot-failed` | (none) | The session bus refused: “Couldn’t reach this computer’s session”, the error, Try again |
| `not-installed` | (none) | KDE Connect isn’t installed (install it with Komble) |
| `not-running` | (none) | The daemon isn’t running and did not start: “The phone link isn’t running” + Start it (after the boot's 4 s of looking) |
| `call` | phone | An incoming call: the info banner “Incoming call · Nino Abashidze” above the Phone page |
| `call-talking` | phone | On a call: the banner “On a call · Giorgi Lomidze” |
| `missed-call` | phone | A missed call: the warning toast “Missed call from **Nino Abashidze**” |
| `phone` | phone | Phone: Pixel 9 connected (LTE, 64 %), Do (five actions), Clipboard both ways (both on), Playing on the phone, the first messages and notifications |
| `phone-end` | phone | Phone scrolled to its end: Messages and Notifications side by side |
| `phone-away` | phone | The phone is out of reach: the banner with Look again, “Not in reach”, no actions, the clipboard as last allowed, “Shows when the phone is in reach.” |
| `phone-clip-allowed` | phone | The link is up and phone → here was missing: allowed on the way, the success toast (“If the phone asks …, tap Allow.”) |
| `phone-clip-nolink` | phone | Phone → here not allowed and no debugging link: the explanation and “Screen link” |
| `phone-clip-noapp` | phone | The phone runs the stock KDE Connect app: “Needs ewe Mobile for Android on the phone” |
| `phone-clip-error` | phone | The debugging link dropped while it was looked at: the error and Try again |
| `phone-clip-looking` | phone | Phone → here being looked at: “Looking…” and a spinner |
| `phone-clip-off` | phone | Here → phone switched off: “Off: what you copy here stays here…”, the switch off |
| `phone-clip-disabled` | phone | The clipboard switched off for this phone under Devices: both rows dimmed with a Devices button, no Send clipboard tile |
| `phone-reading` | phone | Phone while messages and notifications are being read: “Reading messages…”, “Reading notifications…” |
| `phone-empty` | phone | A phone with nothing on it: no player, “No messages on the phone.” (after the 4 s the daemon gets), “Nothing waiting on the phone.” |
| `phone-battery-low` | phone | The battery at 9 %, not charging: the meter in danger |
| `phone-battery-warning` | phone | The battery at 18 %, not charging: the meter in warning |
| `phone-charging` | phone | The battery charging (64 %): “Charging”, the charging glyph, “Connected · 64% charging” in the rail |
| `phone-tablet` | phone | Two devices, the tablet (Galaxy Tab S9, 91 % charging) in use: no signal, no Messages, its own actions |
| `phone-ping` | phone | Ping: the success toast “Ping sent to **Pixel 9**” |
| `phone-ring-error` | phone | Ring it failed: the danger toast with the daemon's words |
| `phone-browse-connecting` | phone | Browse its files while the storage mounts: the tile disabled, “Connecting…” |
| `phone-a11y` | phone | Phone with every accessibility mode on (Increase contrast, Reduce transparency, text 130 %, Reduce motion): the window in ewe-theme's tokens for them |
| `messages` | messages | Messages: six conversations (the newest unread: bold, a dot), none open: “Choose a conversation” + New message |
| `messages-thread` | messages | A conversation open (Nino Abashidze): bubbles by day, a picture, a link, the composer focused |
| `messages-thread-top` | messages | The same conversation scrolled to its start (three days ago: the lake) |
| `messages-earlier` | messages | The conversation's start when the phone may have older ones: “Show earlier messages” |
| `messages-group` | messages | A group conversation (two people, Georgian text): “2 people”, each sender's name over their turn |
| `messages-unknown` | messages | A conversation with a number nobody owns: “Not in your contacts”, Call and Copy number |
| `messages-sender` | messages | A conversation with a named sender (MyBank): no number, so no Call or Copy |
| `messages-loading` | messages | A conversation the phone is still sending: “Getting messages from the phone…” |
| `messages-composer-long` | messages | The composer with a long text (two SMS): it grows, “Sends as 2 messages” |
| `messages-sending` | messages | A message just sent: its bubble “Sending…” until the phone reports it |
| `messages-unconfirmed` | messages | A sent message the phone never reported: “Handed to the phone · not confirmed yet” + Hide |
| `messages-failed` | messages | A message the phone refused: “Not sent: The phone didn’t answer.” + Try again, Discard |
| `messages-new` | messages | New message: the picker over the window, every contact's numbers |
| `messages-new-search` | messages | New message with “el” typed: the matching contacts |
| `messages-new-number` | messages | New message with a new number typed: “Send to this number” first |
| `messages-new-none` | messages | New message with a name nobody has: “Nobody by that name…” |
| `messages-compose` | messages | A new message to a new number (not a thread yet): “This is the start of your conversation with +1 202 555 0199.” |
| `messages-search` | messages | Searching the conversations (“giorgi”): one left |
| `messages-search-none` | messages | A search that finds no conversation: “No conversation matches “zzq”.” |
| `messages-empty` | messages | No messages on the phone: “No messages yet” (after the daemon's 4 s) |
| `messages-reading` | messages | The phone's messages being read: “Reading messages…” |
| `messages-away` | messages | The phone out of reach: the banner, “Nothing read yet”, New message disabled |
| `contacts` | contacts | Contacts: ten people under their letters (Georgian last), “Choose a contact”, “10 contacts” |
| `contacts-person` | contacts | A contact open (Nino Abashidze): photo, Message / Call on the phone, two numbers, an email |
| `contacts-person-org` | contacts | A contact with no photo, a company and a note (Giorgi Lomidze) |
| `contacts-search` | contacts | Searching the contacts (“el”) |
| `contacts-search-none` | contacts | A search that finds nobody: “Nobody matches “zzq”.” |
| `contacts-empty` | contacts | No contacts shared: “No contacts yet” + Ask the phone |
| `contacts-reading` | contacts | The address book being read: “Reading contacts…” |
| `contacts-away` | contacts | Out of reach: the book is still here (it is on disk), the banner, Message and Call disabled |
| `contacts-sync` | contacts | Ask the phone for its contacts again: the toast “Asked the phone for its contacts” |
| `notifications` | notifications | Notifications by app (Signal ×2, Calendar, Mail), Dismiss 4 on the phone, “2 silent notifications” folded |
| `notifications-silent` | notifications | The silent ones unfolded (Weather, System) |
| `notifications-reply` | notifications | Answering a chat message: the reply field under it, text typed |
| `notifications-replied` | notifications | The reply sent: the toast “Reply sent to **Elene Beridze**” |
| `notifications-empty` | notifications | Nothing on the phone: “Nothing waiting” |
| `notifications-reading` | notifications | Being read: “Reading notifications…” |
| `notifications-away` | notifications | Out of reach: “Nothing read yet” |
| `notifications-off` | (none) | A page whose feature is switched off for this phone (Notifications, under Devices): gone from the rail, “Notifications is turned off for Pixel 9” + Open Devices — the same for every page that needs a feature |
| `media` | media | Media: Suliko by Trio Mandili playing in Spotify, the cover, the position, volume 56 %, the players Spotify / YouTube, Watch here (the debugging link is up) |
| `media-paused` | media | Paused: the Play button |
| `media-youtube` | media | YouTube chosen: “How sheep are sheared”, no cover (the disc), Watch here (YouTube needs no link) |
| `media-one-player` | media | One player on the phone: “Playing in Spotify” instead of the choice |
| `media-nolink` | media | Spotify without the debugging link: no Watch here |
| `media-watch-finding` | media | Watch here on a YouTube video, while it is looked for: “Finding the video…” |
| `media-watch-opening` | media | Watch here on Spotify, while the screen opens: “Opening the screen…” |
| `media-watch-web` | media | Watch here moved the YouTube video: “**How sheep are sheared** is playing here. Paused on Pixel 9.” |
| `media-watch-screen` | media | Watch here on Spotify opened the screen: “Showing **Pixel 9**’s screen here, with its sound” |
| `media-nothing` | media | Nothing playing: “Nothing is playing on Pixel 9” |
| `media-away` | media | Out of reach: “Nothing read yet” |
| `files` | files | Files: Send to the phone (the drop zone, a text or link line), the phone's storage (Open), Received (a picture the phone sent) |
| `files-text` | files | A line of text typed: “Send to its clipboard” |
| `files-link` | files | A link typed: the link glyph, “Open on the phone” |
| `files-text-sent` | files | The text sent: the toast “Text sent to the phone’s clipboard” |
| `files-sent` | files | Two files chosen and sent: the toast “Sending 2 files to the phone…” |
| `files-connecting` | files | The storage mounting: “Connecting to the phone…”, Open with a spinner |
| `files-mounted` | files | The storage mounted: “Connected. It shows in ewe Files like any folder.” + Disconnect |
| `files-open-error` | files | Mounting failed: the danger toast with the daemon's reason |
| `files-nosshfs` | files | sshfs missing: the warning “Browsing needs sshfs”, Open disabled |
| `files-empty` | files | Nothing received yet (the empty Received) |
| `files-away` | files | Out of reach: the banner, sending and Open disabled |
| `screen` | screen | Screen with the link up: Mirror screen, the options (screen off, sound here, Quick response, stay awake, quality), the four steps done, the clipboard allowed |
| `screen-end` | screen | Screen scrolled to its end: The link, its steps, the note on the keys |
| `screen-mirroring` | screen | The mirror is up: Mirroring + Stop |
| `screen-starting` | screen | Mirror screen pressed, scrcpy starting: the button busy |
| `screen-started` | screen | The mirror opened: the toast “Mirroring **Pixel 9** in its own window”, Mirroring |
| `screen-options` | screen | The options changed: phone screen off on, sound here off (Quick response dimmed), quality High |
| `screen-tools` | screen | Neither adb nor scrcpy here: “What this takes, honestly”, step 1 now with Install with Komble |
| `screen-wireless-off` | screen | The tools are here, Wireless debugging is off on the phone: step 2 now, how to switch it on |
| `screen-seen` | screen | Wireless debugging on, not paired: step 3 now (tap Pair device with pairing code), a spinner |
| `screen-pairing` | screen | The phone's pairing dialog is open: the six-digit code field |
| `screen-pairing-code` | screen | The code typed: Pair enabled |
| `screen-pair-wrong` | screen | A wrong code: the danger toast “The phone refused the code…” |
| `screen-paired` | screen | Paired, not connected: step 4 now with Connect |
| `screen-looking` | screen | The link being looked at: “Looking…” on the first step |
| `screen-adb-error` | screen | adb did not answer: the warning “adb didn’t answer” with its words |
| `screen-clip-allowing` | screen | The link just came up: “Allowing it over this link…” on the clipboard row (scrolled to the end) |
| `apps` | apps | Apps: 27 of the phone's apps with their icons, search, Hide 3 system apps, “From Pixel 9 · …”; the screen window row and the launcher switch |
| `apps-end` | apps | Apps scrolled to its end: the two rows under the grid |
| `apps-search` | apps | Searching (“cal”): Calculator, Calendar |
| `apps-search-none` | apps | A search that finds nothing: “No app matches” |
| `apps-hide-sys` | apps | System apps hidden: 24 left, “Show 3 system apps” |
| `apps-menu` | apps | An app's ⋯ menu: Open in the screen window, Open on Pixel 9 only |
| `apps-nolink` | apps | Without the debugging link: apps open on the phone, “Apps open on the phone for now” + Set it up |
| `apps-mirroring` | apps | The mirror is up: “Pixel 9’s screen is open”, Open + Stop |
| `apps-opening` | apps | An app picked with the link up: “Opening **WhatsApp** in Pixel 9’s screen window…” |
| `apps-opened-phone` | apps | An app picked without the link: “**WhatsApp** opened on Pixel 9” |
| `apps-stock` | apps | The stock KDE Connect app on the phone: “Install ewe Mobile on your phone”, List the apps with scrcpy instead |
| `apps-stock-nolink` | apps | The stock app and no link: … Set up the debugging link |
| `apps-scrcpy-loading` | apps | The first scrcpy listing on its way: the page says “Reading the apps…” (its “about twelve seconds” words only come when re-reading, apps-scrcpy-refresh) |
| `apps-scrcpy` | apps | scrcpy's list: letter tiles (no icons), “From scrcpy · …”, no launcher switch |
| `apps-scrcpy-refresh` | apps | Re-reading scrcpy's list (Read the list again): “Asking scrcpy for the apps — about twelve seconds…”, the refresh button busy |
| `apps-reading` | apps | The list being read: “Reading the apps…” |
| `apps-error` | apps | The list could not be read: “Couldn’t read the apps” + Try again |
| `apps-away` | apps | Out of reach: the cached list (“Kept from last time · 3 hours ago”), the apps disabled |
| `apps-nothing` | apps | Out of reach with nothing kept: “Nothing read yet” |
| `apps-launcher-off` | apps | The launcher switch turned off: “The phone’s apps are hidden from the launcher” |
| `remote` | remote | Remote, set up: the touchpad, Back / Home / Recents, the keyboard box |
| `remote-setup` | remote | The phone has not allowed it yet: “Allow it on Pixel 9 first” (the accessibility service), “Waiting for Pixel 9” |
| `remote-typing` | remote | Typing: the box focused, the keys sent shown (“Hello”) |
| `remote-untaken` | remote | Keys the phone answered none of: “Pixel 9 didn’t take that. Tap a text field on the phone first…” |
| `remote-away` | remote | Out of reach: the pad and the keyboard disabled, “The phone isn’t in reach” |
| `devices` | devices | Devices: Your devices (Pixel 9), Nearby (none other), This computer (ewe-laptop, Rename), what Pixel 9 may do |
| `devices-end` | devices | Devices scrolled to its end: the last features and the note |
| `devices-two` | devices | Two devices: the one in use marked, Use this one on the other |
| `devices-menu` | devices | A device's ⋯ menu: Unpair… |
| `devices-unpair` | devices | Unpair asks first: the danger dialog “Unpair Pixel 9?” |
| `devices-rename` | devices | Renaming this computer: the field (its name selected), Cancel, Save |
| `devices-renamed` | devices | Renamed: the toast “Phones now see this computer as **ewe-desk**” |
| `devices-looking` | devices | Look again pressed: the spinner in the button |
| `devices-away` | devices | The phone out of reach: “Not in reach” under its name |
| `welcome` | devices | No phone linked yet: the welcome (Link your phone, three steps), Pixel 9 nearby with Pair, This computer |
| `welcome-pairing` | devices | Pairing asked from here: “Accept on the device. Both should show B2F0AC1E”, a spinner, Cancel |
| `welcome-asks` | devices | The phone asks to pair: the key, Decline / Accept |
| `welcome-none` | devices | Nothing nearby: “No devices found yet” |
| `welcome-pair-error` | devices | Pairing failed: the danger toast “Couldn’t pair with Pixel 9: Timed out.” |
| `phone-w700` | phone | `phone` in a 700×700 window |
| `phone-w560` | phone | `phone` in a 560×700 window |
| `messages-w700` | messages | `messages` in a 700×700 window |
| `messages-w560` | messages | `messages` in a 560×700 window |
| `messages-thread-w700` | messages | `messages-thread` in a 700×700 window |
| `messages-thread-w560` | messages | `messages-thread` in a 560×700 window |
| `contacts-w700` | contacts | `contacts` in a 700×700 window |
| `contacts-w560` | contacts | `contacts` in a 560×700 window |
| `contacts-person-w700` | contacts | `contacts-person` in a 700×700 window |
| `contacts-person-w560` | contacts | `contacts-person` in a 560×700 window |
| `notifications-w700` | notifications | `notifications` in a 700×700 window |
| `notifications-w560` | notifications | `notifications` in a 560×700 window |
| `media-w700` | media | `media` in a 700×700 window |
| `media-w560` | media | `media` in a 560×700 window |
| `files-w700` | files | `files` in a 700×700 window |
| `files-w560` | files | `files` in a 560×700 window |
| `screen-w700` | screen | `screen` in a 700×700 window |
| `screen-w560` | screen | `screen` in a 560×700 window |
| `apps-w700` | apps | `apps` in a 700×700 window |
| `apps-w560` | apps | `apps` in a 560×700 window |
| `remote-w700` | remote | `remote` in a 700×700 window |
| `remote-w560` | remote | `remote` in a 560×700 window |
| `devices-w700` | devices | `devices` in a 700×700 window |
| `devices-w560` | devices | `devices` in a 560×700 window |
| `welcome-w700` | devices | `welcome` in a 700×700 window |
| `welcome-w560` | devices | `welcome` in a 560×700 window |
| `phone-w820` | phone | `phone` in a 820×700 window |
| `messages-w820` | messages | `messages` in a 820×700 window |
| `messages-thread-w820` | messages | `messages-thread` in a 820×700 window |
| `contacts-w820` | contacts | `contacts` in a 820×700 window |
| `contacts-person-w820` | contacts | `contacts-person` in a 820×700 window |
| `apps-w820` | apps | `apps` in a 820×700 window |
| `messages-new-w560` | messages | `messages-new` in a 560×700 window |
| `devices-unpair-w560` | devices | `devices-unpair` in a 560×700 window |
| `notifications-reply-w560` | notifications | `notifications-reply` in a 560×700 window |
