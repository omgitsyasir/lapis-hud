# Errors

The HUD sends one request, [`hello`](ipc.md#hello), so the only error codes it acts on are
those in the answer to `hello`. It reads `error.data.code`
([spec: errors](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.6/protocol/v1/lapis-ipc.md#errors)).
Any other code, an answer without one (such as `-326xx`), and a connection that closes without
an answer all count as a refusal. The names are `ERROR_CODES_HANDLED` in
`crates/lapis-hud-ipc/src/surface.rs`.

## How a failure ends

`Failure` is in `crates/lapis-hud-ipc/src/session.rs`, the retry rules in `reconnect.rs`, the
exit in `crates/lapis-hud-app/src/main.rs` (`finish`). Every stop is logged as
`stopped: <reason>` and then `exiting: Stopped(<reason>)`, unless it exits 1.

| What happened | `Failure` | Then | `StopReason` | Exit |
| :--- | :--- | :--- | :--- | :--- |
| Can't connect, or no answer within 5 s | `Transient` | Retried with backoff (250 ms to 10 s before the first connection, 100 to 400 ms after a lost one) until the time is up (30 s first, 1.5 s after a lost connection) | `Unreachable` | 0 |
| `ipc.tooManyConnections` | `Transient` | Retried with backoff | `Unreachable` once the time is up | 0 |
| `ipc.runOver`, `engine.shuttingDown` | `Over` | No retry | `RunOver` | 0 |
| Any other code, none, or closed without an answer | `Rejected` | Retried; 3 refusals before any accepted connection, 2 after one was lost | `Rejected` / `RunOver` | 0 |
| `protocolVersion` is not 1 | `Unsupported` | No retry | `UnsupportedProtocol` | 1, log `the engine speaks another protocol version` |

## Codes

### `ipc.tooManyConnections`

- **Since:** 0.1.0
- **Params:** None.
- **Result:** The run already has 4 connections. The attempt counts as transient, not as a
  refusal, and the HUD tries again after a backoff. Before the first accepted connection the
  backoff is 250 ms doubling to 10 s, for up to 30 s (`give_up_after`). After a connection was
  lost it is 100 ms doubling to 400 ms, each wait cut to what is left of the 1.5 s
  `reconnect_window`.
- **Errors:** None.
- **Events:** None while retrying. If the time for trying runs out first:
  `ClientEvent::Stopped(StopReason::Unreachable)`, and the HUD exits 0.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"ipc.tooManyConnections","data":{"code":"ipc.tooManyConnections"}}}
  ```

- **Notes:** `crates/lapis-hud-ipc/src/session.rs` (`handshake`), `reconnect.rs` (`failed`).

### `ipc.runOver`

- **Since:** 0.1.0
- **Params:** None.
- **Result:** The run has ended. The client stops at once, without another attempt.
- **Errors:** None.
- **Events:** `ClientEvent::Stopped(StopReason::RunOver)`; the HUD exits 0 at once without
  waiting for toasts on screen.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"ipc.runOver","data":{"code":"ipc.runOver"}}}
  ```

- **Notes:** `crates/lapis-hud-ipc/src/session.rs` (`handshake`), `reconnect.rs` (`failed`).

### `engine.shuttingDown`

- **Since:** 0.1.0
- **Params:** None.
- **Result:** The engine is shutting down. Treated like `ipc.runOver`: the client stops at
  once.
- **Errors:** None.
- **Events:** `ClientEvent::Stopped(StopReason::RunOver)`; the HUD exits 0 at once. (The engine
  also kills its companions when it shuts down, so this is rarely seen.)
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"engine.shuttingDown","data":{"code":"engine.shuttingDown"}}}
  ```

- **Notes:** An engine code, not one of `ipc.*`
  ([spec: errors](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.6/protocol/v1/lapis-ipc.md#errors)).
  `crates/lapis-hud-ipc/src/session.rs` (`handshake`).

## Exit codes

From `crates/lapis-hud-app/src/main.rs`:

| Code | When |
| :--- | :--- |
| 0 | A normal end: the run is over or unreachable or the token refused, a signal, the desktop session ending, a finished `--demo`, `--version`, `--snapshot`, or no Lapis variables at all (logs `running without Lapis`) |
| 1 | A failure, logged: bad variables (`LAPIS_IPC_TOKEN is not set`, `LAPIS_IPC_ENDPOINT is not a local Lapis endpoint`, ...), no presenter (see [presenters.md](presenters.md)), `the display is gone`, `the engine speaks another protocol version`, `can't start: ...`, `can't write the snapshot: ...` |
| 2 | A bad command line; the usage line is printed to stderr, never to `hud.log` (see [configuration.md](configuration.md#command-line)) |
