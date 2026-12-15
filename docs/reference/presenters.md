# Presenters

A presenter puts finished frames on the desktop. It only shows: it never takes focus or input.
The trait is `Presenter` in `crates/lapis-hud-app/src/present/mod.rs`:

| Method | Does |
| :--- | :--- |
| `pump()` | Handles the desktop's messages; returns `PlatformEvent`s. Called every loop. |
| `surface_info()` | `SurfaceInfo { scale, reduced_motion }`: physical pixels per logical one, and whether the user turned animations off |
| `present(frame)` | Shows a non-empty frame, or returns an error string |
| `hide()` | Takes the window off screen |

`PlatformEvent::SessionEnd` (the user logs off or shuts down) makes the HUD exit 0;
`PlatformEvent::Lost` (the desktop can't be reached) makes it exit 1 with `the display is gone`.

`present::platform()` picks the presenter of the OS (`WindowsPresenter` on Windows,
`X11Presenter` elsewhere); `--headless` picks `NullPresenter` instead. If the presenter can't be
made, the HUD logs why and exits 1 before it connects to the engine. A `present` error is
logged once as `can't draw: <error>` (not once a frame) and does not end the HUD. The loop is
`crates/lapis-hud-app/src/driver.rs`. Platform behaviour in more depth:
[platform.md](platform.md).

### `WindowsPresenter`

- **Since:** 0.1.0
- **Params:** An interactive desktop session. Nothing to configure.
- **Result:** A layered, per-pixel-alpha popup window in the corner of the work area of the
  monitor holding the window in front (the primary monitor when the desktop is in front). The
  process is per-monitor DPI aware (v2), so the scale is that monitor's effective DPI / 96.
  Reduced motion follows the client-area animation setting (`SPI_GETCLIENTAREAANIMATION`).
  While toasts are up the window stays where it first appeared.
- **Errors:** Construction: `can't register the window class (error <n>)`,
  `can't create the window (error <n>)`, or a font error. Drawing (logged once, the HUD carries
  on): `can't tell which monitor to use`, `can't create a device context (error <n>)`,
  `can't update the window (error <n>)`.
- **Events:** `SessionEnd` on `WM_ENDSESSION` (after answering `WM_QUERYENDSESSION` with yes).
  Never `Lost`.
- **Example:**

  ```text
  PS> lapis-hud --demo
  ```

- **Notes:** Extended styles `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE |
  WS_EX_TOOLWINDOW | WS_EX_TOPMOST` on a `WS_POPUP`; `WM_NCHITTEST` answers `HTTRANSPARENT`
  and `WM_MOUSEACTIVATE` answers `MA_NOACTIVATE`; shown only with `SW_SHOWNOACTIVATE` and
  `SWP_NOACTIVATE`. Nothing calls `SetForegroundWindow`, `SetFocus` or `SetActiveWindow`. All
  `unsafe` is in the one audited module `crates/lapis-hud-app/src/present/windows/ffi.rs`; the
  rest is `present/windows/mod.rs`.

### `X11Presenter`

- **Since:** 0.1.0
- **Params:** An X server reached through `DISPLAY` (on Wayland: XWayland). The screen needs a
  32-bit TrueColor visual and the SHAPE extension 1.1 or later.
- **Result:** An override-redirect, 32-bit ARGB window of type
  `_NET_WM_WINDOW_TYPE_NOTIFICATION` with an empty input region, in the corner of the primary
  RandR monitor (the first monitor, or the whole screen, when none is primary). The scale comes
  from `Xft.dpi` in the root window's `RESOURCE_MANAGER` (1 without it). Without a compositor
  (nobody owns `_NET_WM_CM_S<screen>`) the window is cut to the cards' shapes and drawn
  without blending. Reduced motion is never reported.
- **Errors:** Construction: `X11: <connection error>`, `X11: the screen has no 32-bit visual`,
  `X11: no shape extension, so clicks could not pass through`,
  `X11: the shape extension is too old for input shapes`, or a font error. Drawing and protocol
  errors are logged (`X11: ...`, `X11 error: ...`) and do not end the HUD.
- **Events:** `Lost` when the connection to the X server fails. Never `SessionEnd` (a signal
  ends the HUD instead).
- **Example:**

  ```text
  $ DISPLAY=:0 lapis-hud --demo
  ```

- **Notes:** Override-redirect keeps the window manager from managing or focusing it; the empty
  `SHAPE` input region lets every click through to the game; it never grabs the pointer or the
  keyboard. `crates/lapis-hud-app/src/present/x11/mod.rs` and `setup.rs`.

### `NullPresenter`

- **Since:** 0.1.0
- **Params:** None: chosen by `--headless`.
- **Result:** Draws nothing and opens no window; scale 1, no reduced motion. Everything else
  (connecting, queueing toasts, timing them out, exiting) runs as usual.
- **Errors:** None: `present` always succeeds.
- **Events:** None.
- **Example:**

  ```text
  $ lapis-hud --demo --headless
  $ lapis-hud --snapshot toasts.png     # draws without any presenter
  ```

- **Notes:** For tests, CI and machines without a display. `--snapshot` does not use a
  presenter at all. `crates/lapis-hud-app/src/present/null.rs`.
