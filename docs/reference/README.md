# lapis-hud reference

The reference for every public surface of `lapis-hud`: what it sends and reads over the IPC,
the errors it acts on, its configuration, its presenters and how it behaves on each platform.

## The standard

Every entry is a heading `` ### `name` `` followed by these fields, as list items, in order:

```md
### `name`

- **Since:** 0.1.0
- **Params:** ...
- **Result:** ...
- **Errors:** ...
- **Events:** ...
- **Example:**

  (a fenced block)

- **Notes:** ...
```

- A field that does not apply says `None.` (or `None:` and why).
- **Since** is the `lapis-hud` version that introduced the entry; all of today's surface is
  `0.1.0`.
- Other `###` headings are not allowed on a checked page; use `##` for sections.
- Cross-repo protocols live once in `lapis-core` and are linked, not copied:
  [lapis-ipc.md](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.6/protocol/v1/lapis-ipc.md)
  and
  [lapis-companion.md](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.6/protocol/v1/lapis-companion.md),
  at the pinned tag.
- The docs change in the same change as the code (lapis-program roadmap §0, rule 5).

## Checking

`just docs-check` (that is, `cargo run -q -p xtask -- docs-check`, in `xtask/`) compares these
pages with the code, both ways. The names come from the code itself:

| Page | Names from |
| :--- | :--- |
| [ipc.md](ipc.md) | `lapis_hud_ipc::surface::METHODS_SENT`, `NOTIFICATIONS_CONSUMED` |
| [errors.md](errors.md) | `lapis_hud_ipc::surface::ERROR_CODES_HANDLED` |
| [configuration.md](configuration.md) | `lapis_hud_ipc::surface::ENV_VARS`, `lapis_hud_app::surface::ENV_VARS`, `CLI_FLAGS`, `FILES` |
| [presenters.md](presenters.md) | every `impl Presenter for` in `crates/lapis-hud-app/src/present/` |

It fails on a name the code has but the page lacks, an entry for a name the code no longer has,
a duplicate entry, a `###` heading that is not `` ### `name` ``, an entry missing one of the
seven fields, a name missing from the index below, and an environment variable read by a
literal name instead of a `surface` constant. `platform.md`, `quick-menu.md`, `development.md`
and this page are not entry-checked. The check is non-blocking in CI until P2 and is not part of `just verify`.

## Index

### IPC messages: [ipc.md](ipc.md)

| Entry | |
| :--- | :--- |
| [`hello`](ipc.md#hello) | The handshake the HUD sends on every connection, and its answer |
| [`achievementUnlocked`](ipc.md#achievementunlocked) | Notification: queue a toast |
| [`suspended`](ipc.md#suspended) | Notification: the game is suspended; toasts keep their time |
| [`resumed`](ipc.md#resumed) | Notification: the game runs again |

### Errors: [errors.md](errors.md)

| Entry | |
| :--- | :--- |
| [`ipc.tooManyConnections`](errors.md#ipctoomanyconnections) | `hello` refused for now: retried |
| [`ipc.runOver`](errors.md#ipcrunover) | The run is over: the HUD exits |
| [`engine.shuttingDown`](errors.md#engineshuttingdown) | The engine is going away: the HUD exits |

Also there: how every failure ends, and the [exit codes](errors.md#exit-codes).

### Configuration: [configuration.md](configuration.md)

| Entry | |
| :--- | :--- |
| [`LAPIS_IPC_ENDPOINT`](configuration.md#lapis_ipc_endpoint) | Where the engine answers |
| [`LAPIS_IPC_TOKEN`](configuration.md#lapis_ipc_token) | The run's secret |
| [`LAPIS_EXTENSION_DATA_DIR`](configuration.md#lapis_extension_data_dir) | Where the log goes |
| [`LAPIS_HUD_MENU_HOTKEY`](configuration.md#lapis_hud_menu_hotkey) | The quick-menu hotkey, or `off` |
| [`--demo`](configuration.md#--demo) | Show made-up unlocks, then exit |
| [`--snapshot`](configuration.md#--snapshot) | Draw the demo toasts into a PNG |
| [`--version`](configuration.md#--version) | Print the version |
| [`--headless`](configuration.md#--headless) | Open no window |
| [`--menu-hotkey`](configuration.md#--menu-hotkey) | The quick-menu hotkey for this run, or `off` |
| [`hud.log`](configuration.md#hudlog) | The log in the data folder |

### Presenters: [presenters.md](presenters.md)

| Entry | |
| :--- | :--- |
| [`WindowsPresenter`](presenters.md#windowspresenter) | Click-through layered window on Windows |
| [`X11Presenter`](presenters.md#x11presenter) | Override-redirect window with an empty input region on X11 / XWayland |
| [`NullPresenter`](presenters.md#nullpresenter) | No window, for `--headless` |

### Quick menu: [quick-menu.md](quick-menu.md)

| Value | Comes from |
| :--- | :--- |
| Session playtime | The HUD's clock since the first connection |
| Recent unlocks | The HUD: `achievementUnlocked` seen this run |
| Total playtime | TODO (P2-hud-01, contract p2-core-apis) |
| Progress | TODO (P2-hud-01, contract p2-core-apis) |
| In progress | TODO (P2-hud-01, contract p2-core-apis) |
| Take snapshot | TODO (P2-hud-01, contract p2-core-apis) |

### Other pages

| Page | |
| :--- | :--- |
| [quick-menu.md](quick-menu.md) | What the quick menu shows, where each value comes from, its keys |
| [platform.md](platform.md) | Focus, window model, exiting in time, Linux/Wayland, Wine/Proton, Windows, macOS |
| [development.md](development.md) | Commands, the `lapis-core` pin, building against a local `lapis-core` |
| Rust API of `lapis-hud-ipc` (`spawn`, `ClientEvent`, `ClientOptions`, `StopReason`, `HudState`, ...) | TODO: crate-internal for now; rustdoc only (`cargo doc -p lapis-hud-ipc --open`) |

## Gaps (TODO)

- TODO: engine-fed quick-menu data and the snapshot action (P2-hud-01, contract p2-core-apis);
  mouse input in the quick menu; quick-menu hotkey via extension config (P2-core-03).
- TODO: conformance tests against `lapis-core` `protocol/v1/fixtures/` (P0-core-01).
- TODO: replace the hand-parsed protocol with `lapis-ipc-types` (P2-core-04 / P2-hud-01).
- TODO: sync toasts (P7-hud-02).
- TODO: a macOS presenter (none; the manifests ship `windows` and `linux` only).
- TODO: a native Wayland presenter (XWayland only today).
