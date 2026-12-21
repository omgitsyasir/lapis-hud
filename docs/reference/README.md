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
- **Since** is the `lapis-hud` version that introduced the entry; today's surface is `0.1.0`
  except the `0.3.0` entries (the quick menu's queries and the errors they bring) and the
  `0.4.0` ones (the sync notices of IPC 1.2) and the `0.5.0` ones (the run attributes of
  IPC 1.3: `setRunAttribute`, `runAttributesChanged`, `run.invalidAttribute`).
- Other `###` headings are not allowed on a checked page; use `##` for sections.
- Cross-repo protocols live once in `lapis-core` and are linked, not copied:
  [lapis-ipc.md](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md)
  and
  [lapis-companion.md](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-companion.md),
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
and this page are not entry-checked. The check is a required CI job (`docs-check` in
`.github/workflows/verify.yml`) and is not part of `just verify`.

## Index

### IPC messages: [ipc.md](ipc.md)

| Entry | |
| :--- | :--- |
| [`hello`](ipc.md#hello) | The handshake the HUD sends on every connection, and its answer |
| [`sessionInfo`](ipc.md#sessioninfo) | Query: the session's playtimes and the game's name, for the quick menu |
| [`achievementSummary`](ipc.md#achievementsummary) | Query: achievement counts, recent unlocks and progress, for the quick menu |
| [`takeSnapshot`](ipc.md#takesnapshot) | Query: a snapshot of the save, on Enter in the quick menu |
| [`setRunAttribute`](ipc.md#setrunattribute) | Query (IPC 1.3): flips the run attribute `private` from the quick menu's switch |
| [`achievementUnlocked`](ipc.md#achievementunlocked) | Notification: queue a toast |
| [`suspended`](ipc.md#suspended) | Notification: the game is suspended; toasts keep their time |
| [`resumed`](ipc.md#resumed) | Notification: the game runs again |
| [`syncStateChanged`](ipc.md#syncstatechanged) | Notification (IPC 1.2): how the saves' sync stands; a toast when it finishes, fails, or goes offline after something was known; nothing on arrival unless it failed; cleared once arrival ends without one (IPC 1.3) |
| [`conflictDetected`](ipc.md#conflictdetected) | Notification (IPC 1.2): the saves diverged between devices; always a toast |
| [`runAttributesChanged`](ipc.md#runattributeschanged) | Notification (IPC 1.3): every attribute of the run; keeps the private switch current |

### Errors: [errors.md](errors.md)

| Entry | |
| :--- | :--- |
| [`ipc.tooManyConnections`](errors.md#ipctoomanyconnections) | `hello` refused for now: retried |
| [`ipc.runOver`](errors.md#ipcrunover) | The run is over: the HUD exits |
| [`engine.shuttingDown`](errors.md#engineshuttingdown) | The engine is going away: the HUD exits |
| [`ipc.rateLimited`](errors.md#ipcratelimited) | A query over the run's budget: the client cools down |
| [`run.invalidAttribute`](errors.md#runinvalidattribute) | A `setRunAttribute` refused for its key or value: the switch says so |
| [`-32601`](errors.md#-32601) | An engine before IPC 1.1: the quick menu's queries are unavailable |

Also there: how every failure ends, how a query failure ends, and the
[exit codes](errors.md#exit-codes).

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
| Title | `sessionInfo` (game name), never the raw game id (`In game` until answered), with its `platform` as a chip |
| Session playtime | `sessionInfo`, else the HUD's clock since the first connection |
| Recent unlocks | `achievementSummary`, else the `achievementUnlocked` seen this run |
| Total playtime | `sessionInfo` |
| Progress | `achievementSummary` |
| In progress | `achievementSummary` |
| Play privately (this session) | `sessionInfo` (`attributes`), `runAttributesChanged`, set with `setRunAttribute`; shown from IPC 1.3 (`hello`'s `protocolMinor`) |
| Take snapshot | `takeSnapshot` |
| Saves | `syncStateChanged` (dataset `saves`) |

### Other pages

| Page | |
| :--- | :--- |
| [quick-menu.md](quick-menu.md) | What the quick menu shows, where each value comes from, its keys |
| [platform.md](platform.md) | Focus, window model, exiting in time, Linux/Wayland, Wine/Proton, Windows, macOS |
| [development.md](development.md) | Commands, the `lapis-core` pin, building against a local `lapis-core` |
| Conformance tests (`crates/lapis-hud-ipc/src/conformance_tests.rs`, `replay_tests.rs`) | Every core IPC fixture decoded and the HUD's sends compared; the HUD-relevant ones replayed against the real client. The fixtures are read from the `lapis-ipc-types` checkout ([development.md](development.md#lapis-ipc-types-and-the-fixtures)) |
| Rust API of `lapis-hud-ipc` (`spawn`, `ClientEvent`, `ClientOptions`, `StopReason`, `HudState`, ...) | TODO: crate-internal for now; rustdoc only (`cargo doc -p lapis-hud-ipc --open`) |

## Gaps (TODO)

- TODO: mouse input in the quick menu; quick-menu hotkey via extension config (P2-core-03).
- TODO: a macOS presenter (none; the manifests ship `windows` and `linux` only).
- TODO: a native Wayland presenter (XWayland only today).
