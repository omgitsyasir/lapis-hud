# Quick menu

A panel over the game, opened and closed with a hotkey: how this session is going and what
can be done about it. Not entry-checked by `just docs-check`. The look follows the launcher's
pure-black OLED palette: a black scrim over the whole monitor and one panel (`bg-panel`, 1 px
`border-subtle`, radius 16) in its middle, with the game's icon (a rounded square; the crystal
gem in the game's accent when the engine has no cached icon) beside the kicker and the game's
name, three stat tiles
(`Session`, `Total playtime`, `Achievements` with its progress bar), the lists, the private
switch, and the snapshot button.

The whole panel, close hint included, always fits on the monitor. When it would be too tall,
the recent-unlock and in-progress lists show fewer rows (at least one each); if that is not
enough, the panel is drawn at a smaller scale.

## Keys

| Key | Does |
| :--- | :--- |
| The hotkey (`Ctrl+Shift+L` unless [`--menu-hotkey`](configuration.md#--menu-hotkey) or [`LAPIS_HUD_MENU_HOTKEY`](configuration.md#lapis_hud_menu_hotkey) say otherwise) | Opens the menu, or closes it. Each press counts: two quick presses open and close it. Holding it does not repeat: one toggle per press |
| Esc | Closes it |
| Up / Down (keypad too on X11) | Moves the focus between the [private switch](#the-private-switch) (above) and the snapshot button (below); no wrap. The focus is on the button each time the menu opens, and always while the switch is hidden |
| Enter or Space | Does what the focused item does: takes a snapshot, when the engine can (see the button below), or flips the private switch. Holding it does it once: key auto-repeat is ignored, so release and press it again for another. A key already held when the menu opens does nothing until pressed again |
| Alt+F4 (Windows) | Goes straight to the game: the menu never takes the focus, so the game closes as usual. The HUD window itself is never closed by it |

Switching to another window (Windows), a lost connection and the end of the run close it too.
If the menu can't be drawn three times in a row it closes and toasts resume; the log says
`can't draw the quick menu, closing it: <error>`.

The menu takes the keyboard and the mouse only while it is open, and stops taking them when it
closes. The input focus never moves on either platform: on Windows the game stays in front (so
it never minimizes) while the menu swallows clicks without activating itself and takes Esc,
Enter, Space, Up and Down as temporary global hotkeys; on X11 the keyboard is actively grabbed
and the input focus is never set. See [platform.md](platform.md#never-taking-focus). Clicks on
it are swallowed: there is no mouse control yet (TODO).

While it is open, toasts are not drawn and their time stands still, as while the game is
suspended; new unlocks show in the menu's list and get their toast once it closes.

## What it shows

| Value | Where it comes from |
| :--- | :--- |
| Icon | `gameIconPath` from [`sessionInfo`](ipc.md#sessioninfo): the game's cached icon file drawn as a rounded square at the left of the header, with the kicker and title aligned on a shared edge beside it. The crystal gem in the game's accent when the engine sent no path or the file can't be read |
| Title | `gameName` from [`sessionInfo`](ipc.md#sessioninfo). The raw game id from the answer to `hello` is never shown in its place: before the engine answers (or when it has no name) the heading reads `In game`. The game's `platform` from the answer to `hello` (IPC 1.1) is a chip at the top right when the engine sent one |
| This session | `playtimeSeconds` from `sessionInfo`; before its first answer, the HUD's own clock since its first successful `hello` in this run (a reconnect does not restart it). In whole minutes (`< 1 min`, `42 min`, `1 h 05 min`); `Not connected` before the first connection |
| Total playtime | `totalPlaytimeSeconds` from `sessionInfo`, in whole minutes |
| Progress (unlocked / total, with a bar) | `unlocked` and `total` from [`achievementSummary`](ipc.md#achievementsummary) |
| Recent unlocks | `recent` from `achievementSummary`; before its first answer, the [`achievementUnlocked`](ipc.md#achievementunlocked) notifications seen this run, newest first: 10 kept, 5 shown; one unlocked again moves to the top. `No unlocks yet this session` when there are none |
| In progress | `inProgress` from `achievementSummary`; `Nothing in progress` when empty |
| Play privately (this session) | The run attribute `private`, from `attributes` in `sessionInfo`, [`runAttributesChanged`](ipc.md#runattributeschanged) or the answer to [`setRunAttribute`](ipc.md#setrunattribute); only `"true"` is on. Shown only from IPC 1.3 (see [the private switch](#the-private-switch)) |
| Take snapshot | [`takeSnapshot`](ipc.md#takesnapshot), on Enter (see below) |
| Saves | The latest [`syncStateChanged`](ipc.md#syncstatechanged) for the `saves` dataset this run, as a row under the stat tiles: `Syncing…` / `Syncing to <remote>…`, `Synced` / `Synced to <remote>`, `Error` / `Error: <code>` (in the error colour), `Offline` / `Offline (<remote>)`. Shown only once such a notice has arrived (the engine sends one on a change; since IPC 1.3 it also tells the current state right after the connection when it is syncing, error or offline, so the row can show from the start), and kept through reconnects. Since IPC 1.3 (0.5.0) it is cleared, and the row hidden, right after connecting when the engine's answer to the HUD's own `sessionInfo` after `hello` arrives with no saves notice before it: the state is settled ([where arrival ends](ipc.md#connection-lifecycle)). The value is cleaned and shortened with an ellipsis to fit beside its label |

An engine-fed value is drawn as `…` while it is being asked for for the first time on this
connection, and as `Unavailable` when it can't be had: no engine (`--demo`), an engine before
IPC 1.1, or a failed query with nothing known before. Once known, a value stays through later
failures and disconnects: stale beats blank.

The snapshot button:

| State | Drawn as |
| :--- | :--- |
| Unavailable (no engine, or one before IPC 1.1) | `Take snapshot`, disabled, with `Unavailable` beside it |
| Ready | `Take snapshot`, focused |
| Requested | `Taking snapshot…`, disabled: Enter does nothing until the answer |
| Scheduled | `Take snapshot`, focused, with `Snapshot scheduled` |
| Refused | `Take snapshot`, focused, with `Refused: <code>` in the error colour (the code cleaned and cut to 48 characters) |
| No answer | `Take snapshot`, focused, with `No answer from Lapis` in the error colour (timed out, lost, or not sent) |

"Focused" means drawn with the focus ring when the button has the focus; with the switch
focused the button is drawn the same, without the ring.

## The private switch

A row above the snapshot button: the label `Play privately (this session)` with a switch at
its right, the hint `Hides what you're playing from presence services like Discord.` under it
(cut with an ellipsis if the panel is narrow), and a caption line under that when there is
something to say. The switch sets the run attribute `private` (IPC 1.3), which presence
services such as `lapis-discord` read; the HUD can't tell whether any is installed, so the
switch is shown whenever the engine has run attributes. The words are the app's
(`crates/lapis-hud-app/src/render/menu/toggle.rs`): `lapis-hud-ipc` only knows the attribute.

| State | Drawn as |
| :--- | :--- |
| Hidden | No row: no engine (`--demo`), an engine whose `hello` had no `protocolMinor` of 3 or more, one that answered `-32601` to `setRunAttribute` (until the next connection), or not connected |
| Loading | Off, dimmed, with `…`: `sessionInfo` not answered yet on this connection |
| Unavailable | Off, dimmed, with `Unavailable`: `sessionInfo` failed, had no `attributes` or had malformed ones (the answer is then `Unexpected`), and no `runAttributesChanged` came |
| Off | Off (`bg-active` track, `text-primary` thumb at the left) |
| On | On (`accent` track, `accent-fg` thumb at the right) |
| Updating… | The value last read, dimmed, with `Updating…`: Enter and Space do nothing until the answer |
| Refused | The value last read, with `Refused: <code>` in the error colour (cleaned, cut to 48 characters) |
| No answer | The value last read, with `No answer from Lapis` in the error colour (timed out, lost, an unexpected answer, or not sent) |

A dimmed switch can't be flipped; focused, it shows the focus ring dimmed like the rest of it. The value is only what the
engine said on the current connection: it is forgotten on every reconnect and read again, so
a value left from an earlier engine never decides which way a press flips it; a flip still
waiting when the connection ends shows `No answer from Lapis`.
## When it asks

`MenuRefresh` (`crates/lapis-hud-ipc/src/refresh.rs`) decides, and `MenuController`
(`crates/lapis-hud-app/src/menu.rs`) asks:

- Opening the menu asks `sessionInfo` and `achievementSummary`, each unless it was asked in
  the last 2 s (`REASK_AFTER`), so pressing the hotkey over and over asks once.
- While the menu stays open, each is asked again every 10 s (`REFRESH_EVERY`). Frames come at
  least every 100 ms while it is open, and each frame checks.
- Nothing is asked while the menu is closed, and never a second one of a kind while the first
  waits for its answer, unless that has taken over 5 s (`STUCK_AFTER`). From IPC 1.3 the client
  itself asks `sessionInfo` once right after each connection (to end the arrival notices, see
  [ipc.md](ipc.md#connection-lifecycle)); its answer fills the session values and the private
  switch, so they may already be known when the menu first opens. A menu opened while it
  waits gets its answer instead of asking again.
- `takeSnapshot` only on a new press of Enter or Space with the button focused (not key
  auto-repeat), never two at once.
- `setRunAttribute` (`{"key":"private","value":"true"}` when off, `"value":null` when on) only
  on a new press of Enter or Space with the switch focused, never two at once, never to an
  engine below IPC 1.3 and never while the value is unknown (`Loading`, `Unavailable`). The
  value is read with `sessionInfo` when the menu opens and kept current by
  `runAttributesChanged`, open or not; it is cleared on every reconnect until read again. At
  most 10 a second, on top of the limits below.
- An engine before IPC 1.1 answers `-32601`: all three are then `Unavailable` and nothing is
  asked again until the next connection.
- The client's own limits apply on top (a burst of 5, then 1 a second, a cooldown after
  `ipc.rateLimited`): see [ipc.md](ipc.md#connection-lifecycle).
- A lost connection closes the menu; the queries waiting are answered as lost first. An
  answer that arrives after the menu closed only updates the values; it never opens the menu
  or takes input. The end of the run ends the HUD at once: nothing waits for an answer.
  When sync toasts keep the HUD up a little after the run's connection closed (see
  [ipc.md](ipc.md#connection-lifecycle)), the menu stays closed and the hotkey does nothing
  meanwhile.

## The seam for engine data

`lapis-hud-ipc` holds the menu's model, apart from any window (`crates/lapis-hud-ipc/src/menu.rs`,
`query.rs`, `refresh.rs`):

- `QuickMenuSource`: says which `MenuRequest`s it `supports` (`SessionInfo`,
  `AchievementSummary`, `TakeSnapshot { label }`, `SetRunAttribute { key, value }`) and sends
  them without blocking; `request` returns false when it could not even queue one. In
  companion mode the HUD uses `IpcQueries` (from `ClientHandle::queries()`), which supports
  all four; `--demo` uses `NoQueries`, which supports none.
- `MenuAnswer`: what comes back (`SessionInfo`, `AchievementSummary`, `SnapshotScheduled`,
  `RunAttributes`, or `Failed { kind, failure }` with a `QueryFailure`), as
  `ClientEvent::MenuAnswer` on the client's own channel. `ClientEvent::RunAttributesChanged`
  brings the attributes the engine announces; `ClientEvent::Connected` brings
  `protocol_minor`.
- `RunAttributes` (`attributes.rs`): the run's attributes; `is_private()` is true only for
  `private` = `"true"`. `PrivateSwitch` (`private_switch.rs`): the switch as `QuickMenu::private`
  shows it, `None` when hidden; `MenuAnswers::private_requested()` gives the
  `MenuRequest::SetRunAttribute` that flips it, when it may be flipped.
- `MenuAnswers` keeps them; `QuickMenu::build` makes the values above from the HUD's state and
  the answers so far, with `Fetched::{Loading, Known, Unavailable}` for what only the engine
  knows.

The renderer and the presenters know nothing of the IPC.
