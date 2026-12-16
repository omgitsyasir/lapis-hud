# Configuration

Everything the HUD reads from its environment and command line, and the files it writes. The
names are the tables in `crates/lapis-hud-ipc/src/surface.rs` (`ENV_VARS`) and
`crates/lapis-hud-app/src/surface.rs` (`ENV_VARS`, `CLI_FLAGS`, `FILES`). A companion is
started by the engine with no arguments and a cleared environment
([spec: what it is given](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-companion.md#what-it-is-given)).

Not entries: `LAPIS_EXTENSION_ID` is given by the engine but not read. `DISPLAY` and
`XAUTHORITY` are read by the X11 library on Linux, not by the HUD itself; see
[platform.md](platform.md#linux-x11-wayland-and-compositors).

## Environment

### `LAPIS_IPC_ENDPOINT`

- **Since:** 0.1.0
- **Params:** On Windows a local named pipe `\\.\pipe\lapis-<name>`, where `<name>` is not
  empty and has no `\` or `/`. Elsewhere an absolute path to a Unix domain socket. Must be
  valid Unicode. Unset and empty are the same.
- **Result:** Where the HUD connects. If neither this nor `LAPIS_IPC_TOKEN` is set, the HUD
  logs `running without Lapis` and exits 0 without opening a window.
- **Errors:** Exit 1 with one of `LAPIS_IPC_ENDPOINT is not set` (only the token is set),
  `LAPIS_IPC_ENDPOINT is not valid Unicode`, `LAPIS_IPC_ENDPOINT is not a local Lapis endpoint`.
  No message shows the value.
- **Events:** None.
- **Example:**

  ```text
  LAPIS_IPC_ENDPOINT=\\.\pipe\lapis-0a1b                 (Windows)
  LAPIS_IPC_ENDPOINT=/run/user/1000/lapis/0a1b.sock      (Linux)
  ```

- **Notes:** Set by the engine
  ([spec: what it is given](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-companion.md#what-it-is-given),
  [finding the engine](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#finding-the-engine)).
  The check keeps the token from being sent to a remote pipe. Never logged.
  `crates/lapis-hud-ipc/src/config.rs`.

### `LAPIS_IPC_TOKEN`

- **Since:** 0.1.0
- **Params:** The run's secret, sent as is in [`hello`](ipc.md#hello). Must be valid Unicode.
  Unset and empty are the same.
- **Result:** Authenticates every connection of this run.
- **Errors:** Exit 1 with `LAPIS_IPC_TOKEN is not set` (only the endpoint is set) or
  `LAPIS_IPC_TOKEN is not valid Unicode`. A token the engine refuses is not an error here: see
  [errors.md](errors.md).
- **Events:** None.
- **Example:**

  ```text
  LAPIS_IPC_TOKEN=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
  ```

- **Notes:** Set by the engine, the same token as the game's
  ([spec](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-companion.md#what-it-is-given)).
  Never logged; `Debug` shows `Token(..)`. `crates/lapis-hud-ipc/src/config.rs`.

### `LAPIS_EXTENSION_DATA_DIR`

- **Since:** 0.1.0
- **Params:** A folder; created if needed. Unset or empty means none.
- **Result:** The HUD writes [`hud.log`](#hudlog) there. Without it, log lines go to stderr.
- **Errors:** None: if the log can't be opened, `can't open the log: <error>` goes to stderr and
  the HUD carries on.
- **Events:** None.
- **Example:**

  ```text
  LAPIS_EXTENSION_DATA_DIR=C:\Users\ada\AppData\Local\Lapis\extension-data\lapis-hud
  ```

- **Notes:** Set by the engine; it is also the companion's working folder
  ([spec](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-companion.md#what-it-is-given)).
  Read in `crates/lapis-hud-app/src/main.rs`.

### `LAPIS_HUD_MENU_HOTKEY`

- **Since:** 0.1.0
- **Params:** A hotkey: modifiers and one key joined by `+`, in any case, such as
  `Ctrl+Shift+L` (the default), `Alt+F9` or `Ctrl+Alt+M`; or `off` (also `none`). Modifiers
  are `Ctrl` (`Control`), `Shift`, `Alt` and `Super` (`Win`, `Meta`), each at most once. Keys
  are `A`–`Z`, `0`–`9`, `F1`–`F24`, `Tab`, `Space`, `` ` `` (`Backquote`), `Insert`,
  `Delete`, `Home`, `End`, `PageUp`, `PageDown` and `Pause`. A key needs at least one
  modifier unless it is an F key or `Pause`. Unset means the default.
- **Result:** The hotkey that opens and closes the [quick menu](quick-menu.md); `off` turns the
  menu off. It is registered system-wide while the HUD runs (`RegisterHotKey` on Windows, a
  passive grab on the X root window), so the combination does not reach other programs.
- **Errors:** None: a value that isn't a hotkey is logged as
  `ignoring LAPIS_HUD_MENU_HOTKEY: not a hotkey` and the default is used. A hotkey another
  program holds is logged as `can't register the quick-menu hotkey <keys>: <error>` and the HUD
  runs without a menu.
- **Events:** None.
- **Example:**

  ```text
  LAPIS_HUD_MENU_HOTKEY=Ctrl+Alt+M
  LAPIS_HUD_MENU_HOTKEY=off
  ```

- **Notes:** Added with P7-hud-01 part 1. [`--menu-hotkey`](#--menu-hotkey) wins over it. The
  engine starts a companion with a cleared environment, so this is for manual runs and testing
  until per-user configuration comes with extension config (P2-core-03). Read through
  `surface::MENU_HOTKEY_VARIABLE` in `crates/lapis-hud-app/src/main.rs`; parsed in
  `crates/lapis-hud-app/src/hotkey.rs`.

## Command line

```text
usage: lapis-hud [--demo | --snapshot <file.png> | --version] [--headless] [--menu-hotkey <keys|off>]
```

With no arguments the HUD runs as a companion. At most one of `--demo`, `--snapshot` and
`--version` may be given; anything else prints the usage line to stderr and exits 2. The
command line is read before the log is set up, so the usage line never goes to `hud.log`
(a companion, whose stderr is closed, is never given arguments). Parsed in `crates/lapis-hud-app/src/args.rs`.

### `--demo`

- **Since:** 0.1.0
- **Params:** None. May be combined with `--headless`.
- **Result:** Shows eight made-up unlocks (one of each rarity, one without a description, a
  missing icon, a very long title): 1 s before each of the first three, 2 s before the fourth,
  then the other four at once. Then, 1 s apart, three sync toasts (since 0.4.0): saves synced
  to `My bucket`, a failed sync with the code `remote.auth-required`, and a save conflict. It
  exits once all are gone. Needs no engine and no Lapis variables.
- **Errors:** Exit 1 if no presenter can be made or `can't write the icon: <error>`; exit 2 on a
  bad command line.
- **Events:** Feeds `ClientEvent::AchievementUnlocked`, then `ClientEvent::SyncStateChanged`
  and `ClientEvent::ConflictDetected`, into the HUD as the engine would.
- **Example:**

  ```text
  $ lapis-hud --demo
  $ echo $?
  0
  ```

- **Notes:** Writes a temporary icon `lapis-hud-demo-<pid>.png` to the temp folder and removes
  it at the end. `crates/lapis-hud-app/src/demo.rs`.

### `--snapshot`

- **Since:** 0.1.0
- **Params:** `<file.png>`: where to write the picture; required.
- **Result:** Draws the demo toasts, settled, at scale 1 into a PNG and exits: the eight
  unlocks, then the three sync toasts (since 0.4.0). Opens no window and needs no display.
- **Errors:** Exit 1 with `can't write the snapshot: <error>`, `can't write the icon: <error>`
  or a font error; exit 2 (usage) without a file name.
- **Events:** None.
- **Example:**

  ```text
  $ lapis-hud --snapshot toasts.png
  $ echo $?
  0
  ```

- **Notes:** Handy for reviewing styling against `docs/design-tokens.md`. `--headless` is
  accepted and changes nothing. `crates/lapis-hud-app/src/demo.rs` (`snapshot`).

### `--version`

- **Since:** 0.1.0
- **Params:** None.
- **Result:** Prints `lapis-hud <version>` to stdout and exits 0.
- **Errors:** Exit 1 if stdout can't be written; exit 2 (usage) with `--demo` or `--snapshot`.
- **Events:** None.
- **Example:**

  ```text
  $ lapis-hud --version
  lapis-hud 0.1.0
  ```

- **Notes:** The version is the crate's (`CARGO_PKG_VERSION`), which a test keeps equal to the
  packaging manifests'. `crates/lapis-hud-app/src/main.rs`.

### `--headless`

- **Since:** 0.1.0
- **Params:** None. Combines with companion mode or `--demo`.
- **Result:** Uses the [`NullPresenter`](presenters.md#nullpresenter): no window, nothing drawn,
  everything else as usual (connecting, queueing, exiting).
- **Errors:** None of its own; with `--version` or `--snapshot` it is accepted and ignored.
- **Events:** None of its own; the `NullPresenter` reports no desktop events.
- **Example:**

  ```text
  $ lapis-hud --demo --headless
  $ echo $?
  0
  ```

- **Notes:** For tests and machines without a display. `crates/lapis-hud-app/src/main.rs`
  (`presenter`).

### `--menu-hotkey`

- **Since:** 0.1.0
- **Params:** `<keys|off>`: a hotkey as for [`LAPIS_HUD_MENU_HOTKEY`](#lapis_hud_menu_hotkey),
  or `off`; required. May be combined with any mode.
- **Result:** The quick-menu hotkey for this run, over `LAPIS_HUD_MENU_HOTKEY` and the default
  `Ctrl+Shift+L`.
- **Errors:** Exit 2 (usage) with no value, a value that isn't a hotkey, or the flag given
  twice.
- **Events:** None of its own; the presenter reports the hotkey as a quick-menu toggle.
- **Example:**

  ```text
  $ lapis-hud --demo --menu-hotkey ctrl+alt+m
  ```

- **Notes:** Added with P7-hud-01 part 1. With `--headless` there is no hotkey to press, so the
  menu never opens. `crates/lapis-hud-app/src/args.rs`.

## Files

### `hud.log`

- **Since:** 0.1.0
- **Params:** Lives in `LAPIS_EXTENSION_DATA_DIR`.
- **Result:** Appended to, one line per event: `<unix seconds> [<pid>] <message>`. A log over
  256 KiB at start is started over. Holds connection changes (`connected`, `disconnected`,
  `stopped: <reason>`), the exit reason, errors, draw failures (once each) and panics; never
  the token, the endpoint or what the player unlocked.
- **Errors:** None: if it can't be opened, lines go to stderr.
- **Events:** None.
- **Example:**

  ```text
  1765800000 [4242] connected
  1765800042 [4242] stopped: RunOver
  1765800042 [4242] exiting: Stopped(RunOver)
  ```

- **Notes:** A companion's stderr is closed, so this is where to look. The Inter font is
  embedded, so no other file is read at run time (save an achievement icon).
  `crates/lapis-hud-app/src/log.rs`.
