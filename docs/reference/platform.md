# Platform notes

Free-form notes on how the HUD behaves on each system. Not entry-checked by `just docs-check`.
The companion rules are the engine's:
[lapis-companion.md](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.6/protocol/v1/lapis-companion.md).

## Never taking focus

The HUD must never minimize, pause or otherwise disturb a game, so its window never takes
focus or input, save while the user has the quick menu open:

- **Windows:** a layered popup with `WS_EX_TRANSPARENT` (clicks pass through) and
  `WS_EX_NOACTIVATE` (never activated), `WM_NCHITTEST` → `HTTRANSPARENT`,
  `WM_MOUSEACTIVATE` → `MA_NOACTIVATE`, and only ever shown with `SW_SHOWNOACTIVATE` /
  `SWP_NOACTIVATE`. See [`WindowsPresenter`](presenters.md#windowspresenter).
- **X11:** an override-redirect window (the window manager neither manages nor focuses it) with
  an empty SHAPE input region (clicks pass through) and the notification window type. No grabs
  but the passive one of the quick-menu hotkey. See [`X11Presenter`](presenters.md#x11presenter).
- **The quick menu (the only exception):** it opens only when the user presses its hotkey.
  Input is captured only while it is open. Esc, the hotkey again, switching to another window
  (Windows), a lost connection, the end of the run or a menu that can't be drawn close it. On
  Windows the window that was in front when it opened is brought back only if the menu is
  still in front; on X11 the input focus never moves, so keys go back to whichever window has
  it. While it is open toasts are not drawn and keep their time. A hotkey
  another program holds leaves the menu off. See [quick-menu.md](quick-menu.md).

## Quick menu and games

- Like the toasts, the menu does not show over a game in exclusive fullscreen (see the window
  model below).
- The hotkey is registered system-wide while the HUD runs, so on Windows (and on X11) the
  combination is swallowed and never reaches the game or another program. Pick another with
  [`--menu-hotkey`](configuration.md#--menu-hotkey) or turn the menu off.

## Window model

v1 is a borderless, transparent, always-on-top window: no DLL injection and no
DirectX/Vulkan/OpenGL hooks. That works over windowed and borderless-windowed games. It does
**not** show over a game in exclusive fullscreen, which owns the display; that is a known
limitation of v1. `lapis-hud-ipc` knows nothing of windows, so a later hook or layer-shell
renderer can replace the presenter without touching the IPC or the state.

## Exiting in time

When the game exits the HUD has
[5 seconds to exit](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.6/protocol/v1/lapis-companion.md#lifecycle)
before the engine kills it. The engine closes the run's connections only once its clean-up
after the game is done, so a long clean-up leaves less of that time, or none.

After the connection ends the client looks for the engine for at most 1.5 s
(`reconnect_window`); 2 refusals in that time (the engine has forgotten the run and closes
without a word) mean `Stopped(RunOver)`, and running out of time means `Stopped(Unreachable)`.
On any `Stopped` the HUD exits at once, without waiting for toasts on screen. So it is normally
gone well within the budget.

- **Signals:** SIGTERM, SIGINT and SIGHUP on Unix; Ctrl-C, Ctrl-Break, close, logoff and
  shutdown console events on Windows. Each ends the HUD with exit code 0.
- **Windows sessions:** `WM_ENDSESSION` → `PlatformEvent::SessionEnd` → exit 0.
- **Engine shutdown:** the engine kills its companions at once, although the game keeps
  running.
- **Engine crash:** a companion left behind
  [reconnects](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.6/protocol/v1/lapis-ipc.md#reconnecting)
  with the same token, within the 1.5 s window; a later engine starts no new companion for a
  game that is still running.

## Standard streams

A companion's standard streams are closed, so everything goes to
[`hud.log`](configuration.md#hudlog) in `LAPIS_EXTENSION_DATA_DIR`, panics included. Only
without a data folder (for example when run by hand) does the log go to stderr. `--version`
prints to stdout, and a bad command line prints the usage line to stderr (it is read before the
log is set up).

## Linux: X11, Wayland and compositors

- The HUD speaks X11 only. On a Wayland desktop it works through XWayland, found through
  `DISPLAY` (and `XAUTHORITY`), which the engine passes on when it has them. TODO: a native
  Wayland (layer-shell) presenter.
- With no X server the presenter can't be made and the HUD exits 1 at start, before it
  connects; the engine does not start a companion again.
- Without a compositing manager nothing blends: the window is cut to the cards' shapes and
  drawn opaque.
- The scale comes from `Xft.dpi` (1 without it). Reduced motion is not detected.

## Wine and Proton

The HUD is a native program. A companion is started beside a game run through Wine or Proton
too, and gets `LAPIS_IPC_ENDPOINT` and `LAPIS_IPC_TOKEN` although the game gets neither
([spec](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.6/protocol/v1/lapis-companion.md#what-it-is-given)).

## Windows

- Per-monitor DPI aware (v2): toasts are sized for the monitor they are on.
- Toasts go to the monitor of the window in front (the primary monitor when the desktop is in
  front), and stay there while any are up.
- The "Animate controls and elements inside windows" setting (`SPI_GETCLIENTAREAANIMATION`)
  off means reduced motion: toasts appear and go at once, without fading or sliding.

## macOS

Not supported: there is no presenter, and the packaging manifests ship `windows` and `linux`
only. TODO.
