# Quick menu

A panel over the game, opened and closed with a hotkey: how this session is going and what
can be done about it. Not entry-checked by `just docs-check`. The look follows
[design tokens §6](../design-tokens.md#6-toasts-and-quick-menu-proposed): the scrim over the
whole monitor, and one modal-style panel (`bg-elevated`, 1 px `border-subtle`, radius 8) in
its middle.

The whole panel, close hint included, always fits on the monitor. When it would be too tall,
the recent-unlock and in-progress lists show fewer rows (at least one each); if that is not
enough, the panel is drawn at a smaller scale.

## Keys

| Key | Does |
| :--- | :--- |
| The hotkey (`Ctrl+Shift+L` unless [`--menu-hotkey`](configuration.md#--menu-hotkey) or [`LAPIS_HUD_MENU_HOTKEY`](configuration.md#lapis_hud_menu_hotkey) say otherwise) | Opens the menu, or closes it. Each press counts: two quick presses open and close it |
| Esc | Closes it |
| Enter | Takes a snapshot, when the engine can (today it can't) |

Switching to another window (Windows), a lost connection and the end of the run close it too.
If the menu can't be drawn three times in a row it closes and toasts resume; the log says
`can't draw the quick menu, closing it: <error>`.

The menu takes the keyboard and the mouse only while it is open, and stops taking them when it
closes. On Windows the window that was in front when it opened is brought back only if the menu
is still in front: if the user switched elsewhere, focus stays where they put it. On X11 the
input focus never moves, so keys go back to whichever window has it. See
[platform.md](platform.md#never-taking-focus). Clicks on it are swallowed: there is no mouse
control yet (TODO).

While it is open, toasts are not drawn and their time stands still, as while the game is
suspended; new unlocks show in the menu's list and get their toast once it closes.

## What it shows

| Value | Where it comes from today |
| :--- | :--- |
| Title | The game's id from the answer to `hello` |
| This session | The HUD's own clock since its first successful `hello` in this run; a reconnect does not restart it. Approximate, in whole minutes (`< 1 min`, `42 min`, `1 h 05 min`); `Not connected` before the first connection |
| Recent unlocks | The [`achievementUnlocked`](ipc.md#achievementunlocked) notifications seen this run, newest first: 10 kept, 5 shown; one unlocked again moves to the top. `No unlocks yet this session` when there are none |
| Total playtime | `Unavailable`. TODO (P2-hud-01, contract p2-core-apis): `sessionInfo` |
| Game name (as the title) | TODO (P2-hud-01, contract p2-core-apis): `sessionInfo` |
| Progress (unlocked / total, with a bar) | `Unavailable`. TODO (P2-hud-01, contract p2-core-apis): `achievementSummary` |
| In progress | `Unavailable`. TODO (P2-hud-01, contract p2-core-apis): `achievementSummary` |
| Take snapshot | A disabled button with `Not available yet`. TODO (P2-hud-01, contract p2-core-apis): `takeSnapshot` |
| Platform | Not shown. TODO (P2-hud-01, contract p2-core-apis): `platform?` in the answer to `hello` |

Once the engine answers, its values replace the HUD's own: its playtime, its game name as the
title and its list of recent unlocks.

## The seam for engine data

`lapis-hud-ipc` holds the menu's model, apart from any window (`crates/lapis-hud-ipc/src/menu.rs`):

- `QuickMenuSource`: says which `MenuRequest`s it `supports` (`SessionInfo`,
  `AchievementSummary`, `TakeSnapshot { label }`) and sends them without blocking. Today the
  HUD uses `NoQueries`, which supports none, so nothing is sent and no wire message is new.
- `MenuAnswer`: what comes back (`SessionInfo`, `AchievementSummary`, `SnapshotScheduled`,
  `SnapshotFailed`), fed to the HUD as `Msg::MenuAnswer`.
- `QuickMenu::build`: the values above, from the HUD's state and the answers so far.

Opening the menu asks for session info and the achievement summary when the source supports
them. Enter asks for a snapshot once until an answer comes (`Taking snapshot…`, then
`Snapshot scheduled` or `Snapshot failed`). P2-hud-01 implements `QuickMenuSource` over the
IPC with `lapis-ipc-types`; the renderer and the presenters do not change. The types for the
answers (`SessionInfo`, `AchievementSummary`, `InProgress`) are provisional mirrors of the
drafted contract.
