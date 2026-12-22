# Presenters

A presenter puts finished frames on the desktop. It only shows, never taking focus or input,
except while the user has the [quick menu](quick-menu.md) open.
The trait is `Presenter` in `crates/lapis-hud-app/src/present/mod.rs`:

| Method | Does |
| :--- | :--- |
| `pump()` | Handles the desktop's messages; returns `PlatformEvent`s. Called every loop. |
| `surface_info()` | `SurfaceInfo { scale, reduced_motion }`: physical pixels per logical one, and whether the user turned animations off |
| `present(frame)` | Shows a non-empty frame, or returns an error string |
| `hide()` | Takes the window off screen, and leaves it non-interactive as `set_interactive(false)` does |
| `set_interactive(bool)` | `true` makes the window take clicks and the menu keys, only once the quick menu is on screen; `false` makes it click-through again. The focus never moves: on Windows the window stays non-activating and grabs the menu keys as temporary hotkeys; X11 actively grabs the keyboard without setting focus. An error on `true` closes the menu |

`PlatformEvent::SessionEnd` (the user logs off or shuts down) makes the HUD exit 0;
`PlatformEvent::Lost` (the desktop can't be reached) makes it exit 1 with `the display is gone`;
`PlatformEvent::Menu(Toggle | Dismiss | Activate)` (the hotkey; Esc or switching away; Enter)
goes to the quick menu. Each hotkey press is one `Menu(Toggle)`.

`present::platform(hotkey)` takes the quick-menu hotkey (`None`: the menu is off) and picks the presenter of the OS (`WindowsPresenter` on Windows,
`X11Presenter` elsewhere); `--headless` picks `NullPresenter` instead. If the presenter can't be
made, the HUD logs why and exits 1 before it connects to the engine. If `set_interactive(true)`
fails the loop logs `can't open the quick menu: <error>` and closes the menu. A `present` error is
logged once as `can't draw: <error>` (not once a frame) and does not end the HUD. A quick-menu
frame that fails to draw `MENU_DRAW_TRIES` (3) times in a row is logged as
`can't draw the quick menu, closing it: <error>`; the menu closes, input is released and toasts
resume. The loop is
`crates/lapis-hud-app/src/driver.rs`. Platform behaviour in more depth:
[platform.md](platform.md).

### `WindowsPresenter`

- **Since:** 0.1.0
- **Params:** An interactive desktop session, and the quick-menu hotkey (see
  [`LAPIS_HUD_MENU_HOTKEY`](configuration.md#lapis_hud_menu_hotkey)).
- **Result:** A layered, per-pixel-alpha popup window in the corner of the work area of the
  monitor holding the window in front (the primary monitor when the desktop is in front). The
  process is per-monitor DPI aware (v2), so the scale is that monitor's effective DPI / 96.
  Reduced motion follows the client-area animation setting (`SPI_GETCLIENTAREAANIMATION`).
  While toasts are up the window stays where it first appeared. The quick menu covers the whole
  monitor (not only the work area) with the scrim and its panel.
- **Errors:** Construction: `can't register the window class (error <n>)`,
  `can't create the window (error <n>)`, or a font error. Drawing (logged once, the HUD carries
  on): `can't tell which monitor to use`, `can't create a device context (error <n>)`,
  `can't update the window (error <n>)`. A hotkey that can't be registered is logged as
  `can't register the quick-menu hotkey <keys>: can't register the quick-menu hotkey (error <n>)`
  and the HUD runs without a menu. Opening the menu: `can't capture the quick-menu keys (error
  <n>)` closes it again.
- **Events:** `SessionEnd` on `WM_ENDSESSION` (after answering `WM_QUERYENDSESSION` with yes).
  `Menu(Toggle)` once per `WM_HOTKEY` (presses within one poll are not merged). While the menu
  has the input, Esc/Enter/Space/Up/Down arrive as `WM_HOTKEY` too (temporary hotkeys) and map
  to `Menu(Dismiss | Activate | Previous | Next)`; a changed foreground window (the user
  switched away) gives `Menu(Dismiss)`. The hotkey and menu keys are registered with
  `MOD_NOREPEAT`, so holding one is a single press. Never `Lost`.
- **Example:**

  ```text
  PS> lapis-hud --demo
  ```

- **Notes:** Extended styles `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE |
  WS_EX_TOOLWINDOW | WS_EX_TOPMOST` on a `WS_POPUP`; the window class cursor is the arrow
  (`IDC_ARROW`); `WM_MOUSEACTIVATE` always answers `MA_NOACTIVATE`; shown only with
  `SW_SHOWNOACTIVATE` and `SWP_NOACTIVATE`. The hotkey is registered with `RegisterHotKey`
  (`MOD_NOREPEAT`). While the quick menu is open, and only then, `WS_EX_TRANSPARENT` is removed
  (clicks hit the window and are swallowed), `WM_NCHITTEST` answers `HTCLIENT`, Esc, Enter,
  Space, Up and Down are registered as temporary `RegisterHotKey` hotkeys (`MOD_NOREPEAT`) and
  unregistered on close, and the window is kept topmost with `SWP_NOACTIVATE`. The foreground
  window is only read (to notice switching away); nothing calls `SetForegroundWindow`,
  `SetFocus` or `SetActiveWindow`, so the game never loses focus or minimizes. All `unsafe` is
  in the one audited module tree
  `crates/lapis-hud-app/src/present/windows/ffi/` (`mod.rs`, `input.rs`, `monitor.rs`); the
  rest is `present/windows/mod.rs` and `keys.rs`, which also tells auto-repeat.

### `X11Presenter`

- **Since:** 0.1.0
- **Params:** An X server reached through `DISPLAY` (on Wayland: XWayland). The screen needs a
  32-bit TrueColor visual and the SHAPE extension 1.1 or later. The quick-menu hotkey (see
  [`LAPIS_HUD_MENU_HOTKEY`](configuration.md#lapis_hud_menu_hotkey)).
- **Result:** An override-redirect, 32-bit ARGB window of type
  `_NET_WM_WINDOW_TYPE_NOTIFICATION` with an empty input region, in the corner of the primary
  RandR monitor (the first monitor, or the whole screen, when none is primary). The scale comes
  from `Xft.dpi` in the root window's `RESOURCE_MANAGER` (1 without it). Without a compositor
  (nobody owns `_NET_WM_CM_S<screen>`) the window is cut to the cards' shapes and drawn
  without blending, and the quick menu is drawn opaque over the whole monitor. Reduced motion
  is never reported.
- **Errors:** Construction: `X11: <connection error>`, `X11: the screen has no 32-bit visual`,
  `X11: no shape extension, so clicks could not pass through`,
  `X11: the shape extension is too old for input shapes`, or a font error. Drawing and protocol
  errors are logged (`X11: ...`, `X11 error: ...`) and do not end the HUD. A hotkey that can't
  be grabbed is logged as `can't register the quick-menu hotkey <keys>: another program holds
  <keys>` (or `no key on this keyboard makes <keys>`, or `can't read the keyboard map: X11:
  ...`) and the HUD runs without a menu; toasts work as usual. Opening
  the menu: `the keyboard is held by another program` closes it again.
- **Events:** `Lost` when the connection to the X server fails. `Menu(Toggle)` once per
  hotkey press; while the menu has the keyboard, `Menu(Dismiss)` on Escape and `Menu(Activate)` on Return or
  keypad Enter, each only on a new press: an auto-repeated press (a `KeyRelease` and
  `KeyPress` of the same key with the same timestamp) is ignored, and if the hotkey closed the
  menu and is still held, its next press is ignored too (one `QueryKeymap` when the keyboard
  is given back, and at the end of each pump while that key stays down). Never `SessionEnd` (a signal ends the HUD instead).
- **Example:**

  ```text
  $ DISPLAY=:0 lapis-hud --demo
  ```

- **Notes:** Override-redirect keeps the window manager from managing or focusing it; the empty
  `SHAPE` input region lets every click through to the game. The hotkey is a passive `GrabKey`
  on the root window, also with Caps Lock and Num Lock (`Lock`, `Mod2`). While the quick menu
  is open, and only then, the input region is the whole window and the keyboard is actively
  grabbed; on close the grab is released and the empty input region is set again and checked.
  The input focus is never set, so releasing the grab gives the keys back to the game. The
  pointer is never grabbed. `crates/lapis-hud-app/src/present/x11/mod.rs`, `input.rs`,
  `screen.rs` and `setup.rs`; auto-repeat is told in `present/repeat.rs`.

### `NullPresenter`

- **Since:** 0.1.0
- **Params:** None: chosen by `--headless`.
- **Result:** Draws nothing and opens no window; scale 1, no reduced motion. Everything else
  (connecting, queueing toasts, timing them out, exiting) runs as usual. It records whether it
  is interactive and whether the last frame had the quick menu (`is_interactive()`,
  `menu_shown()`); `hide()` clears both.
- **Errors:** None: `present` and `set_interactive` always succeed.
- **Events:** Only those a test queued with `queue(event)`, once each; at run time none, so the
  quick menu never opens.
- **Example:**

  ```text
  $ lapis-hud --demo --headless
  $ lapis-hud --snapshot toasts.png     # draws without any presenter
  ```

- **Notes:** For tests, CI and machines without a display. `--snapshot` does not use a
  presenter at all. `crates/lapis-hud-app/src/present/null.rs`.
