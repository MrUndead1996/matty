# Changelog

Every release of Matty, newest first. A release PR adds the entry and bumps
`version` in `Cargo.toml` in the same commit; merging it publishes the
release ([docs/releasing.md](docs/releasing.md)). The entry becomes the top
of the GitHub release notes. Headings follow
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/): Added, Changed,
Fixed, Removed.

## [Unreleased]

## [0.1.0-beta.34] - 2026-12-03

A long stretch toward parity with Mattermost: editing like the web app,
Drafts and Scheduled cards, channel info and moderation, shared channels,
licensed-server features, richer integration dialogs, and Matty following
many more of the server's settings. Plus a fix for the top bar on macOS.

### Added

- Editing: complete @, ~ and : while editing, attach and remove files, an
  emoji button and formatting row in the edit box, and a note that an
  @mention in an edit notifies nobody (#1173, #1174, #1184, #1189, #1190,
  #1213).
- Message menu: each item shows its key and runs from the open menu;
  Move to, Follow message, Quote, Copy image, remove your own link preview,
  report a message to content reviewers, and move a thread on servers with
  Move Thread (#1167, #1204, #1232, #1233, #1236, #1257, #1268, #1355).
- Burn-on-read messages: send them, reveal to read, a countdown and delete
  now (#1269, #1270).
- Channel info: the header, files count, channel ID, Notifications, Copy
  link, Add a purpose and Add a header; a Channel files button and a
  Downloads list in the header; set a channel's banner, which shows under
  the header on Enterprise Advanced servers (#1171, #1180, #1197, #1203,
  #1245, #1259, #1345).
- Members: Manage mode, Manage members, add members from a sidebar row,
  and Invite them to the team when nobody is found (#1170, #1177, #1218,
  #1239).
- Drafts and Scheduled: cards headed In: and To:, Drafts lists and counts
  its drafts, schedule a draft, copy a scheduled message, and ask before
  Send and Delete (#1172, #1243, #1244, #1246, #1247, #1293).
- Threads: offer to catch up on unread threads, the list ends with where to
  find older conversations, Back names where it goes, and Jump opens a
  reply's thread (#1182, #1214, #1240, #1295).
- Integrations: OAuth 2.0 applications and outgoing OAuth connections;
  dialogs gain date and date-time fields, multi-select, multi-step forms,
  dynamic lookups, refresh on change and clearing an optional choice
  (#1220, #1324, #1332, #1335, #1338, #1339, #1341, #1360).
- Shared channels: marked in the sidebar and header, people from other
  servers tagged, and notes where the server doesn't allow it (#1261,
  #1262, #1292, #1309, #1352).
- Licensed servers: custom terms of service, custom profile attributes,
  group-synced channels and teams, the license in About, and multi-factor
  setup when required (#1258, #1264, #1288, #1296, #1307).
- Profile cards: custom status emoji beside names, Edit profile, Set a
  status, admin tags, and how far ahead a person's clock is (#1175, #1200,
  #1211, #1226, #1235, #1238).
- Custom statuses clear at a date and time you pick (#1237); custom user
  groups can be joined, left, archived and restored (#1281, #1283).
- Invite people as guests with a custom message, and see which invites
  went out (#1280, #1348, #1350).
- Settings: Check spelling with Add to Dictionary, Reset to default in a
  channel's notifications, mobile notifications that follow desktop ones,
  and a test notification (#1170, #1208, #1248, #1249, #1254).
- Security shows the sign-in method, when the password changed, and
  authorized OAuth apps with Deauthorize (#1298, #1300).
- Search: archived channels, and people and channels after -from: and -in:
  (#1222, #1255).
- Pick several sidebar channels with Ctrl or Cmd and a click (#1224).
- Ctrl+Shift+E for the emoji picker and Ctrl+Alt+T for the formatting bar
  (#1230).
- Bounce the Dock icon or flash the taskbar on a background notification
  (#1205).
- System Console in the team menu for system admins, and About in the Help
  menu (#1206, #1210).

### Changed

- Matty follows more of the server's settings and the user's roles: channel
  moderation, guest tags, custom groups, SVGs, join and leave messages,
  grouped unreads, the primary team, typing notices, statuses, persistent
  notifications, profile fields managed by the sign-in service, and create,
  browse and invite rights (#1260, #1263, #1267, #1272, #1273, #1274, #1276,
  #1285, #1315, #1316, #1318, #1319, #1320, #1322).
- Many messages and labels read like the web app: thread dates, relative
  reply footers, Edited after a message's words, "You were added", channel
  intros, who can see a channel, DND and late-hour warnings, mentions of
  large groups and time zones, and empty attachments (#1169, #1173, #1191,
  #1193, #1216, #1217, #1219, #1252, #1290, #1312, #1326, #1327).
- The quick switcher shows usernames, bot and deactivated tags and a draft
  pencil; @ suggestions match word starts and group under Mattermost's
  headings; ~ suggests the team's other channels (#1172, #1187, #1188,
  #1199, #1223, #1227, #1343).
- Emoji such as ✅ show in color in messages (#1229).
- The sign-in page shows the server's brand and its admin's names for
  sign-in buttons (#1265, #1266).
- gpuicn 0.13.23.

### Fixed

- macOS: the docked sidebar's Toggle sidebar sits on one line with Back and
  Forward instead of 8 px above them, and Channel has guests no longer draws
  over the header buttons (#1329).
- The launch channel's messages show in the same frame as the first
  sidebar (#1168).
- Thread previews decode entities and show HTML as text (#1178, #1196).
- Pasted images arrive whole and are named like the web client's (#1328).
- Town Square hides Leave, Archive and Convert; removing guests leaves your
  own membership alone (#1207, #1304).

## [0.1.0-beta.33] - 2026-12-01

User groups, Integrations, threads that behave like Mattermost's, a much
more capable web app, and Matty following the server's own settings.

### Added

- Create and edit custom user groups, browse them, and add a group to a
  channel (#1066, #1070).
- Integrations in the team menu: incoming and outgoing webhooks, slash
  commands and bot accounts (#1072, #1074, #1076).
- Team settings: team icon and allowed email domains (#1087).
- The system announcement banner shows (#1078).
- Search all teams at once (#1108).
- Search results, Saved and Recent mentions show a root's reply count and
  Follow; the count opens the thread with a Back arrow to the list (#1145).
- Highlight your mention keywords in messages, and search terms in results
  (#1133).
- Threads list: mark a thread unread, or save it, from its menu (#1113).
  Threads in direct messages show in every team's Threads view (#1137), and
  thread mentions count in team badges (#1135).
- Thread pane: Follow state, closed chats and automatic replies (#1139).
- Right-click a file for Download and Copy public link, also from the image
  viewer (#1080, #1091).
- Go Away automatically when the computer is idle (#1083).
- Deactivate your own account from Security (#1094).
- The Help menu links to the server's own help pages (#1112).
- Web: attach files with Attach, drop and paste (#1116); the browser tab is
  named after the channel and what is unread, its icon gets an unread dot,
  and the address bar follows the open channel (#1120, #1129, #1131).
- Demo and offline: Unreads, Mentions, member counts, Browse, New message and
  message search work from the cache (#1124, #1126).
- Arch Linux: the community `matty-bin` package in the AUR is listed in the
  README (#1155).

### Changed

- Matty follows the server's settings: name display, the emoji picker
  switch, file attachments and custom statuses, invite by email, the edit
  time limit, the emoji reaction limit and password rules (#1085, #1090,
  #1097, #1100, #1102, #1107, #1123).
- New message lists everyone the server lets you message (#1104).
- Listed posts (search, Saved, Mentions) show names, threads, teams and
  cards the way Mattermost does (#1141); Channel info lists members like
  Mattermost (#1143).
- Toggle sidebar stays in the docked sidebar's own header, so pinning a
  peeked sidebar leaves the button under the pointer (#1163).
- gpuicn 0.13.8 (#1088).

### Fixed

- Linux and Windows: closing to the tray keeps sync and notifications
  running (#1127).
- Posts deleted while Matty was closed disappear once it catches up (#1110).
- Browse lists channels again when the team has an archived one (#1115).
- The default picture shows once someone removes theirs (#1118).
- Web on a Mac: Cmd+Option shortcuts work in the browser (#1121).

## [0.1.0-beta.32] - 2026-11-25

Group messages, @group mentions, GIFs in the composer, every emoji the
official client knows, and a long run of settings and menus from
Mattermost's own app.

### Added

- Group messages: tick several people in New message and press Go. A group
  message is named by the other people, in your name format, and Add
  members reopens New message with them ticked (#977, #1041, #1043).
- Mention a user group with @group (#1058).
- A GIFs tab in the composer's emoji picker (#1060).
- React to the latest message by sending `+:emoji:` (#1050).
- Emoticons such as :) and <3 show as emoji, and a message of only emoji
  shows large (#1037, #1047).
- Plugin posts show, @channel asks before it notifies everyone, and a
  message's edit history can be viewed (#976).
- Browse, read and unarchive archived channels; Browse channels filters
  private channels and can hide the ones you joined (#982, #1011).
- Invite people to a team, create a team, view and manage team members,
  and Team settings for team admins (#978, #980, #989, #990).
- Security: multi-factor authentication on and off, and personal access
  tokens can be made, turned off and deleted (#980, #1051, #1055).
- Out of office replies, turned off again from the status menu (#980,
  #1039).
- Settings for push and email notifications, thread replies (mobile push,
  email, and with collapsed reply threads off), link previews, email
  frequency, message formatting, draft syncing, click to open threads,
  centered message width, join/leave messages, the DM count and time zone
  (#978, #980, #985, #986, #991, #1001, #1009, #1019, #1027).
- Name Matty's sessions and mute sidebar categories (#985).
- A channel intro at the start of a channel's history, and a New messages
  line when an unread channel opens (#997, #1033).
- BOT and GUEST tags, and threads you start or reply to are followed
  automatically (#996).
- Text and code attachments preview in the app, and search and channel
  files filter by type (#1003, #1007).
- Mark a message unread with Alt+click, or a read channel from its
  sidebar menu (#1005, #1029).
- Ctrl+Up and Ctrl+Down bring back sent messages in the composer (#1024).
- An options menu on each row of the Threads list (#1017).
- Add-to-channel links, a fuller channel name menu and custom reminders
  (#1022).
- A direct message's header shows the person's picture and presence;
  profile cards show the email address and when the person was last
  online, which you can stop sharing (#1013, #1045, #1053).
- Forgot your password and Create an account links on the sign-in card
  (#1031, #1035).

### Changed

- Matty knows every emoji the official client knows (#975).
- Unread channels can be grouped in their own sidebar section (#981).
- Deactivated people's direct messages are hidden (#996, #1001).
- Matty sends this device's time zone to the server (#1019).
- Built on gpuicn 0.13.6 (#1060, #1062).

### Fixed

- New message can open a direct message the sidebar hides past its DM
  limit (#956).
- Open in channel from Threads lands on the thread's root (#1025).
- A menu with no entries stays closed instead of showing an empty panel
  (#1062).

## [0.1.0-beta.31] - 2026-11-17

Bold text and channel headers read the way Mattermost shows them, and
team dialogs and menus answer the keyboard again.

### Changed

- Bold and channel headers are parsed the way Mattermost's own app shows
  them (#937).
- An empty Favorites section is hidden until a channel is starred, as in
  Mattermost (#951).
- Built on gpuicn 0.13.4 (#947).

### Fixed

- Join a team now closes with Escape or a click outside when no list
  shows (#942).
- A team tab's menu takes the keyboard, and Escape closes the Leave team
  confirm while keeping the team (#944, #952).
- Starring a channel puts it in the server's Favorites instead of a second
  Favorites section (#946).
- Leaving the team on screen opens the next team's channel instead of
  leaving the old team's channel showing (#949).

## [0.1.0-beta.30] - 2026-11-16

Matty keeps syncing and notifying with its window closed, GPUI Kit 0.10,
and a new address for the website and web app.

### Changed

- On macOS, closing the main window (its close button or Cmd+W) hides
  Matty instead of closing the window, as the official desktop app does.
  New messages and notifications keep arriving, and the dock or a
  notification brings the same window back (#931).
- Built on GPUI Kit 0.10 (gpuicn 0.13.0). Typing moves and deletes whole
  emoji and accented letters in one step, a long pasted line shows the
  caret, GIF previews animate, and text fields tell screen readers what
  they hold (#928).
- Matty's website moved to <https://karyalabs.dev/matty/> and the web app
  to <https://karyalabs.dev/matty/app/>, the same origin as before, so
  servers need no new CORS setting and the browser keeps your session.
  matty.karyalabs.dev and the app's old links redirect (#930).

### Fixed

- New messages were not stored, and so never showed or notified, after
  the main window had been closed and opened again: two connections fought
  over the local cache and one lost every batch with "database is locked".
  Writes now wait their turn (#931).

## [0.1.0-beta.29] - 2026-11-15

Notifications that follow Mattermost's rules, notifications on the web,
and a round of polish.

### Added

- The web build shows notifications and plays their sound. The first click
  or key press asks the browser for permission, and clicking a
  notification opens the post or thread (#914).
- A thread's reply box has a preview, from its button or
  Cmd/Ctrl+Option+P, like the channel's composer (#921).

### Changed

- Notifications follow Mattermost's rules. The sound plays with every
  notification, and a channel's own sound setting wins over yours. Linux
  and Windows now play a sound too. You are notified when someone adds you
  to a channel and when a webhook posts as you. Out of office holds
  notifications back like Do not disturb (#911).
- Tooltips sit centered above their target, and flip below only when there
  is no room. The server switcher's rows have more room (#913, gpuicn
  0.11.10).
- The web build no longer offers shortcuts the browser keeps for itself
  (Close window, Create channel, Switch to server 1–9) in Settings ›
  Keyboard or in tooltips, unless it runs as an installed app (#923).

### Fixed

- Typing with focus resting on split view's second pane goes to that
  pane's composer (#921).
- The "no open teams" note in Join a team, and the empty notes in Browse
  channels, New message and Add members, wrap instead of being clipped
  (#913).
- Truncated labels in controls keep the bottoms of g, p and y (gpuicn
  0.11.11, #922).

## [0.1.0-beta.28] - 2026-11-13

Shortcuts that work wherever focus is, a sidebar button that brings the
sidebar back, and a window that redraws less.

### Added

- Cmd/Ctrl+B shows or hides the sidebar from anywhere outside a text field.
  While typing it stays Bold, and Cmd/Ctrl+Shift+D toggles the sidebar from
  everywhere, as before (#904).

### Changed

- Matty redraws only what changed. A click, a tooltip, a focus change or a
  switch between keyboard and mouse used to redraw the whole window; typing,
  moving through the sidebar with the keyboard and sitting idle now cost
  less CPU. Scrolling is unchanged. Matty builds GPUI from Karya Labs' fork
  for this (#895, part of #784).
- While the sidebar is hidden, the peek that slides in from the left edge
  hangs under the header, so Toggle sidebar, Back and Forward stay in reach
  (#904).

### Fixed

- A hidden sidebar comes back with the button that hid it. Resting on
  Toggle sidebar peeked the sidebar over the button, so the click that
  should pin it landed on the sidebar and nothing in the window could bring
  it back (#904).
- Shortcuts work wherever focus is. With the caret in the composer, Back
  and Forward (Cmd+[ and Cmd+] on macOS, Alt+Left and Alt+Right on the web)
  indented or moved the caret, and Previous and Next team added a cursor;
  from a sidebar row, Channel info (Ctrl+Shift+I) did nothing (#904).
- Shortcuts that hold Shift with a symbol key now work on a real keyboard:
  Expand right pane (Cmd/Ctrl+Shift+.), React to last message
  (Cmd/Ctrl+Shift+\) and Zoom in with Cmd/Ctrl+Shift+= (#904).
- The right pane's Expand button expands it over the channel, and Collapse
  is where Expand was. The button and its shortcut did nothing (#904).
- Typing after a click on a header button or on the right pane goes to the
  message box in reach instead of nowhere (#904).
- Opening a thread to reply, with Shift+Up, its reply count or Reply, puts
  the caret in the reply box (#904).

## [0.1.0-beta.27] - 2026-11-13

Join and leave teams, reorder servers, and Nix.

### Added

- Join and leave teams from inside Matty. "Join another team…" opens a
  dialog of the server's open teams, with search and a field for an invite
  link, and Matty shows the team once it has joined. "Leave team…" is in each
  team's ⋯ menu in Settings › Servers and in a team tab's right-click menu,
  and asks first (#745).
- Drag saved servers into a new order in Settings › Servers; the sidebar's
  server switcher follows it (#744).
- Run Matty with Nix: `nix run github:karyalabs/matty` (#894).

### Fixed

- Keyboard users can reach a sidebar section's + and ⋯ buttons: they show
  while focus is on the section header or on them, not only on mouse hover
  (#901, gpuicn 0.11.9).

## [0.1.0-beta.26] - 2026-11-12

Link previews laid out like Mattermost's.

### Fixed

- A link preview no longer starts with an empty row holding only the
  collapse arrow. The arrow sits on the image's top-left corner, as in
  Mattermost, and a hidden image leaves "Show image preview" in its place.
  The image keeps its own size, up to 392 × 240, instead of stretching
  across the card (#891, gpuicn 0.11.8).

## [0.1.0-beta.25] - 2026-11-12

A sidebar header that switches servers, and teams as tabs.

### Changed

- The sidebar header is a server switcher. It shows the current server
  and how many mentions wait on your other servers, and its menu lists
  only servers, with Add a server and Manage servers (#887).
- Teams are named tabs under the header, each with its own mention count
  or unread dot. Teams that don't fit go under "More", the team you're on
  always keeps a tab, and with one team there is no tab row. The tile
  strip and the team popover are gone (#887).

### Fixed

- The whole account row at the bottom of the sidebar opens the account
  menu, not just the name and avatar (#887).

## [0.1.0-beta.24] - 2026-11-12

Images that stayed blank after launch, notifications that look like
Mattermost's, and a tidier Direct messages list.

### Fixed

- Images on screen when Matty starts load again. Matty asked for them
  before your account had loaded, dropped the requests and never asked
  again, so any image not yet cached stayed an empty box until a restart
  (#882).
- Notifications are laid out exactly as the official app lays them out
  (#880).

### Changed

- The sidebar is a list of places with exactly one row selected. The
  Unreads, Mentions and Saved rows are gone: Recent mentions and Saved
  messages are buttons in the sidebar header, Threads opens with no
  thread picked, and the unread filter is a visible toggle (#883).

### Added

- Direct messages sort by recent activity, and you can message yourself
  (#876).

## [0.1.0-beta.23] - 2026-11-12

Images that never loaded, and post headers that didn't line up.

### Fixed

- An image attachment no longer stays an empty box when the server has no
  usable preview of it. Matty now loads the file itself, as Mattermost's
  own clients do, and when even that fails the tile becomes a card that
  says "Image didn't load" and opens the file (#872).
- A post's name, time and its Saved or Pinned marker sit on one line.
  The time and the marker sat a few pixels high (#872, gpuicn 0.11.6).
- Settings pages keep a readable width in wide windows (#867). On the web,
  Settings fills the page and clicks no longer reach the workspace behind
  it (#865), and a reload shows the latest deploy (#863).

## [0.1.0-beta.22] - 2026-11-11

A fix for the theme editor's preview.

### Fixed

- The theme editor's preview fits the Settings window at its default
  size. The "Not sent" label and the longest channel name were cut off
  there (#855).

## [0.1.0-beta.21] - 2026-11-11

Themes, worked out again from the contrast rules (#855).

### Added

- Five more built-in themes beside Graphite and Porcelain: Harbor (a navy
  sidebar beside a white page), Linen (warm paper), Tide (sea-tinted),
  Dusk (violet-tinted) and Ember (a dark sidebar with an orange accent).
  Each has a light and a dark mode.
- The theme editor shows the theme you are editing in light and in dark,
  side by side, as you change it. New choices: the sidebar's fill (Soft,
  Tinted, Dark or Accent), contrast (Standard or High), and a hex field
  for the accent, for a brand color. A Readability line says how many
  color pairs were checked and which is the closest to its minimum.

### Changed

- Every theme's colors now come from one set of rules: surfaces step in
  lightness so panels can be told apart, text is moved until it reaches
  its contrast on every surface it sits on, and a selected row is a step
  of grey while the accent is kept for buttons, links and counts
  (docs/DESIGN.md §2). In dark mode the page is a dark grey and no longer
  near-black, and text no longer glares.
- A mention of you is amber in every theme, links are their own color and
  no longer the button color, and the outlines of fields and switches are
  stronger.
- A muted channel's name stays readable: it was dimmed to 60% opacity.
- Settings → Appearance says "Theme" where it said "Style", and "Mode" for
  light or dark. Choices such as Light or Dark are drawn as one segmented
  control, so the choice shows at a glance.
- The gallery's cards are small drawings of the window in each theme's
  colors.

### Fixed

- On a theme with a dark sidebar beside a light page, the sidebar's
  buttons, the account button, presence dots and the title bar are drawn
  in the sidebar's own colors. They used the page's, and vanished.
- A Mattermost theme's quiet text and status text are moved to 4.5:1 when
  the theme's own colors fall short.

## [0.1.0-beta.20] - 2026-11-11

Notifications and messages that look like the official Mattermost client's.

### Changed

- Desktop notifications follow Mattermost's layout: the channel or the
  direct message partner is the title, the sender is the subtitle ("Ada
  replied in a thread" for replies), and the body is the message as plain
  text with emoji drawn. A post with only files says "Sent a file". On
  Linux and Windows the sender stays in the body, and the notification now
  shows the sender's profile picture. The macOS app bundle ships the
  full-size app icon (#850).
- A post that mentions you no longer gets a tinted row with a left bar.
  Only your own mention (and `@here`, `@channel` or `@all` when they notify
  you) is filled; other people's mentions read as plain links (#853).
- Reactions sit above the "N replies · Following" line (#853).
- A post's "Add reaction" button opens the emoji picker right beside it,
  and clicking it again closes it (#853).
- Matty is built on gpuicn 0.11.4 (#853).

### Fixed

- Clicking blank space in a message no longer starts a text selection
  (#853).
- A link preview for a page without a site name no longer leaves a blank
  row at the top of the card, and its title is in the link color (#853).

## [0.1.0-beta.19] - 2026-11-10

Peek at an unread channel from the sidebar without opening it.

### Added

- Hovering an unread channel row in the sidebar for a moment, or pressing
  Space on a focused row, opens a peek card with the channel's three newest
  posts and **Mark read** and **Open** buttons. Escape closes it and returns
  focus to the row; muted, read and selected rows never peek (#843).

### Changed

- Matty is built on gpuicn 0.11.3 (#841, #843).
- The README has current screenshots, the supported platforms and the
  benchmark numbers (#846, #847).
- Releases publish faster: release PRs skip CI, the Windows build reuses
  CI's nightly cache and the web bundle builds alongside the apps (#845).

## [0.1.0-beta.18] - 2026-11-10

A new sidebar and a full-height window with no title bar.

### Changed

- The sidebar follows the classic layout: the team header with a tile for
  each other team and server, a "Jump to…" row (Ctrl K / ⌘K), fixed rows
  for Unreads, Threads, Mentions, Drafts and Saved, sentence-case section
  headers with an unread count when collapsed, "Show unread only" in each
  section's menu, "N unread above/below" pills, and a footer with the
  account, Do not disturb, Help and Settings (#839).
- The main window has no title bar on any platform. The pane headers hold
  Toggle sidebar, Back and Forward, drag the window, and carry the window
  controls where the platform does not draw its own. While the sidebar is
  hidden, its toggle shows unreads and the window's left edge slides it in
  (#839).
- Matty is built on gpuicn 0.11.1 (#839).

## [0.1.0-beta.17] - 2026-11-10

Matty on the web starts faster and keeps up while typing, and the app
moves to the latest GPUI.

### Changed

- Matty is built on GPUI Kit 0.9.1, gpui-pre 0.3.12 and gpuicn 0.11.0
  (#830).
- Matty web caches the app in the browser and serves the page from that
  copy, with fewer round trips before the first channel (#817, #822).
- Matty web shows the first channel's counts and purpose at once (#826)
  and runs its startup constructors once (#827).
- Matty web uses the Mac keymap in Apple browsers (#815).
- The local time zone is looked up once a minute, not on every call
  (#820).

### Fixed

- Matty web decodes pictures in a worker and keeps messages laid out
  while typing (#819, #825).
- Matty web keeps the first sign-in when the browser quits soon after
  (#824).

## [0.1.0-beta.16] - 2026-11-09

The performance round from the beta.15 audit (#784): idle CPU, memory and
latency, with no change to what is on screen.

### Added

- The sign-in screen is laid out like the official clients (#779).

### Changed

- Memory stays bounded while reading back through history: posts beyond
  the window around the view are let go and loaded again when scrolled
  to (#786).
- Images drop their encoded bytes once decoded, and the lightbox decodes
  at the window's size; a memory-pressure warning flushes decoded images
  (#789, #794).
- Starting up: the launch server's sync begins before the window opens,
  and the system font list is gathered off the UI thread (#791).

### Fixed

- Presence and unread changes that alter nothing on screen no longer
  rebuild the sidebar, the switcher or the directory (#787).
- Each message body's Markdown source is made once, not every frame
  (#788).
- Transcript rows extend on append instead of being rebuilt, and
  profiles are looked up by name (#790).
- Idle repaints are gone: image passes wait for a frame, the caret stops
  blinking when idle, and the macOS sleep check runs less often (#795).
- Spinners and skeletons redraw 12 times a second instead of every frame
  (#792).
- The quick switcher gathers and lowercases its rows once per sidebar
  change, and does no row work in the switch frame or on an unchanged
  reopen (#793).
- The caret returns to the composer after a quick-switcher pick, so
  typing and Shift+Up work right away (#782).
- The add-reaction button on a message's reactions row shows only on
  hover, so a row of reactions costs nothing while idle (#796).

## [0.1.0-beta.15] - 2026-11-09

Fixes from the first benchmark against the official desktop app (#764).

### Added

- Code blocks are syntax highlighted (#777).

### Changed

- Messages show the way Mattermost shows them: line breaks stay as typed,
  tables are as wide as their content with a bold header, and headings,
  quotes and code blocks are spaced like the webapp (#773).

### Fixed

- Images take far less memory: they are decoded at the size they are
  shown, and ones off screen are let go, so a channel of photos no longer
  holds gigabytes (#774).
- Typing right after Cmd+K always reaches the quick switcher, and it no
  longer opens with the last pick's matches (#771).
- A code fence closed on a line with text after it no longer swallows
  the rest of the message (#773).

### Fixed

- Messages read the way Mattermost shows them (#773): each typed line
  break stays a line break, code blocks are syntax-highlighted, tables are
  as wide as their content with a bold header and cell rules, headings sit
  closer to their text, quotes are no longer faded, and a code fence with
  text after it (```` ``` #783 ````) ends the block.

## [0.1.0-beta.14] - 2026-11-09

### Changed

- Graphite is the default theme again, and the sign-in screen is no
  longer navy when the Mattermost theme is chosen (#768).

### Fixed

- Shortcuts such as Cmd+, keep working after a menu, popover or dialog
  closes, without a click in the composer first (#766).

## [0.1.0-beta.13] - 2026-11-08

### Fixed

- Link previews show their image when it redirects to another site or
  comes without an image type, as Figma's does (#756).

## [0.1.0-beta.12] - 2026-11-08

Fixes for the paper-cuts found in beta.11 (#748).

### Added

- Right-click a link to open it or copy its address; right-clicking no
  longer opens the link (#757).
- The sidebar channel menu has "Copy link" (#754).

### Fixed

- Clicking a control in a message (code block copy, Show more, a reaction,
  an image, a mention) no longer opens the thread (#749).
- Clicking the root of the open thread no longer empties the thread pane
  (#750).
- Pressing a reaction and moving the mouse no longer starts a text
  selection (#758).
- In Settings, the selected row keeps its look on hover (#751).
- Tooltips follow the theme instead of always being light (#752).
- The status tooltip in the sidebar is the same card as a reaction's (#753).
- SVG files preview (#755).
- Link previews show images that the site gives without a size, such as
  Figma's (#756).

## [0.1.0-beta.11] - 2026-11-08

A new Settings window, and a team switcher in place of the team rail.

### Added

- Settings opens in its own window (Cmd/Ctrl+,) with a search field and
  seven sections: General, Appearance, Messages, Notifications, Servers,
  Keyboard and Advanced. Keyboard lists every shortcut; Advanced can cap and
  clear the image and file cache (#740).
- Settings › Servers lists your servers and teams: switch to one, reorder
  servers, sign out or remove one, or join another team (#741).
- Appearance shows your styles as a gallery of cards. Changing a preset or
  your Mattermost theme saves your own copy; rename, delete and share saved
  styles from the gallery (#742).

### Changed

- The team rail is gone. Click the team name at the top of the sidebar to
  switch teams and servers; a badge there counts what waits in the others,
  and Cmd/Ctrl+Alt+1–9 and Cmd/Ctrl+1–9 still jump to a team or server (#741).
- Preferences is now Settings, and the keyboard shortcuts dialog is its
  Keyboard page (#740).

## [0.1.0-beta.10] - 2026-11-08

Matty now looks like your other Mattermost apps.

### Changed

- Matty uses your account's Mattermost theme by default, and Mattermost's
  Denim until your account's theme has loaded. Your saved choice in
  Preferences › Appearance stays as it was.

### Fixed

- Text on macOS no longer looks bold or semi-bold next to the official
  Mattermost client. Matty draws text without macOS font smoothing, as
  Mattermost does (#726).

## [0.1.0-beta.9] - 2026-11-07

Styles you can save and share, and any font you like.

### Added

- Choose any interface and code font installed on your computer, or add
  your own font files.
- Save several named styles and switch between them in Preferences ›
  Appearance › Styles. Share a style by copying it as text or saving it to a
  file, and paste or open one someone shared. Pasting a Mattermost theme's
  colors turns it into your own style, and "Make it my own" does the same
  for your account's Mattermost theme (#707). Saved and shared styles carry
  their interface and code fonts.

### Changed

- Windows uses the Matty icon for the app, its windows and the installer.
- gpuicn 0.9.13: "Show more" works everywhere, dragging and scrolling
  redraw less, and the shortcut sheet and delete dialog are built only
  while open.

## [0.1.0-beta.8] - 2026-11-07

A new look, and styles you can make your own (#698).

### Added

- Appearance's Colors is a gallery: Graphite, Porcelain, Your own and My
  Mattermost theme, each drawn as a small window in its colors. Your own
  opens an editor for the accent (swatches or a color picker), the greys
  and the corners, with a guard that keeps text readable.
- Matty > Check for updates… and a Check now row under Preferences >
  Advanced > Updates.

### Changed

- Matty is set in IBM Plex Sans and Mono, with Graphite and Porcelain
  color presets.
- "Overlap" is Matty's new app icon.
- The channel and the thread pane share one message row, so they look
  and behave the same.
- gpuicn 0.9.12.
- Matty on the web moved to <https://karyalabs.dev/matty/>, which opens the
  sign-in card for your own server, and the demo workspace to
  <https://demo.karyalabs.dev/matty/>. matty.jha.sh redirects to the demo.
  Mattermost servers that allowed `https://matty.jha.sh` for CORS need
  `https://karyalabs.dev` instead.

## [0.1.0-beta.7] - 2026-11-07

The jank and paper-cut review (#670): smoother scrolling, and the rough
edges found when comparing Matty with the official Mattermost clients.

### Added

- Clicking a message opens its thread. Links, buttons, reactions,
  attachments and selecting text work as before.
- Long messages collapse behind "Show more", and code blocks have a copy
  button.
- The thread pane's React button opens the full emoji picker, as in the
  channel.

### Changed

- Quick reactions are a row of your three most-used emoji in the hover
  toolbar, starting from 👍 😀 👋, instead of a named menu of six.
- Hovering a reaction shows the emoji large, who reacted, and whether a
  click adds or removes yours.
- The typing line sits under the composer, so no empty strip is kept above
  it.
- Scrolling is smoother: panes that didn't change are reused instead of
  rebuilt every frame, message menus and the hover toolbar are built only
  when used, and release builds optimize the drawing crates for speed.
- Matty on the web is faster, no longer freezes, and has a much bigger
  demo.
- gpuicn 0.9.11.

### Fixed

- The image viewer closes with Escape or a click outside the image.
- Emoji shortcodes such as `:clown_face:` show as emoji.
- A DM's custom status sits after the name, and hovering it shows the
  status text, so the "more" button no longer covers it.
- Sending while scrolled up jumps to your message.
- In the thread pane, linked images open in the image viewer, preview
  images shrink with the column, and the reply composer has the
  formatting row.

## [0.1.0-beta.6] - 2026-11-07

The first release cut through a release PR, and the first from the
karyalabs organization.

### Added

- Jumping to a permalink for a channel you're not in offers to join it.
- Groundwork for translations: the sidebar, channel view, right pane,
  threads, Preferences, slash commands, embeds and pop-out windows read
  their text from Fluent files (English only for now; #225).

### Changed

- The Threads header's "Mark all as read" is an icon with a tooltip.
- gpuicn 0.9.7, with its built-in strings following the app's locale.
- Repository, release and update links point at `karyalabs/matty`.
- Releases are cut by merging a release PR instead of pushing a tag; the
  version in `Cargo.toml` now carries the pre-release suffix.

## [0.1.0-beta.5] - 2026-11-05

The beta 3 review fixes (#612). Earlier betas: see the
[GitHub releases](https://github.com/karyalabs/matty/releases).

[Unreleased]: https://github.com/karyalabs/matty/compare/v0.1.0-beta.33...HEAD
[0.1.0-beta.34]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.34
[0.1.0-beta.33]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.33
[0.1.0-beta.32]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.32
[0.1.0-beta.31]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.31
[0.1.0-beta.30]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.30
[0.1.0-beta.29]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.29
[0.1.0-beta.28]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.28
[0.1.0-beta.27]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.27
[0.1.0-beta.26]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.26
[0.1.0-beta.25]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.25
[0.1.0-beta.24]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.24
[0.1.0-beta.23]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.23
[0.1.0-beta.22]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.22
[0.1.0-beta.21]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.21
[0.1.0-beta.20]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.20
[0.1.0-beta.19]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.19
[0.1.0-beta.18]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.18
[0.1.0-beta.17]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.17
[0.1.0-beta.16]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.16
[0.1.0-beta.15]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.15
[0.1.0-beta.14]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.14
[0.1.0-beta.13]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.13
[0.1.0-beta.12]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.12
[0.1.0-beta.11]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.11
[0.1.0-beta.10]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.10
[0.1.0-beta.9]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.9
[0.1.0-beta.8]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.8
[0.1.0-beta.7]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.7
[0.1.0-beta.6]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.6
[0.1.0-beta.5]: https://github.com/karyalabs/matty/releases/tag/v0.1.0-beta.5
