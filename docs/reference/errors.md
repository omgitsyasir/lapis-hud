# Errors

The HUD sends [`hello`](ipc.md#hello) and, for the quick menu, four queries
([`sessionInfo`](ipc.md#sessioninfo), [`achievementSummary`](ipc.md#achievementsummary),
[`takeSnapshot`](ipc.md#takesnapshot) and, since 0.5.0,
[`setRunAttribute`](ipc.md#setrunattribute)), so the error codes it acts on come from the answers to
`hello` and to queries. It reads `error.data.code`, and of the JSON-RPC codes only `-32601`
([spec: errors](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#errors)). For `hello`, any other code, an answer without one (such as
`-326xx`), and a connection that closes without an answer all count as a refusal. The names
are `ERROR_CODES_HANDLED` in `crates/lapis-hud-ipc/src/surface.rs`.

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

The HUD exits as soon as the client stops, with one exception (since 0.4.0): a `RunOver` or
`Unreachable` after a lost connection, with sync toasts still on screen or waiting, keeps the
window up until they are gone, at most 3 s after the connection closed
([ipc.md](ipc.md#connection-lifecycle), [platform.md](platform.md#exiting-in-time)). The log
and the exit code are the same, only later.

## How a query failure ends

A query never ends the run by itself: what fails is one value of the quick menu, and what was
shown before stays (stale beats blank). The `QueryFailure` is in
`crates/lapis-hud-ipc/src/query.rs`; the mapping from the answer is `rpc.rs`; what the menu
does with it is `menu.rs` (`MenuAnswers::apply`). Every failure but `Lost` is logged as
`query <kind> failed: <failure>`; `Unsupported` once per connection, as
`the engine predates IPC 1.1: quick-menu queries unavailable`, or for `setRunAttribute` as
`the engine does not take run attributes`. The private switch shows its own captions under it
([quick-menu.md](quick-menu.md#the-private-switch)): `Refused: <code>` and
`No answer from Lapis` as the snapshot button does.

| What happened | `QueryFailure` | The quick menu |
| :--- | :--- | :--- |
| `-32601`: the engine predates IPC 1.1 | `Unsupported` | The three engine-fed values and the snapshot button say `Unavailable`; nothing more is asked until the next connection |
| `-32601` to `setRunAttribute`: the engine predates IPC 1.3 | `Unsupported` | The private switch is hidden until the next connection; the other values are not affected |
| `run.invalidAttribute`, to `setRunAttribute` | `Refused { code: "run.invalidAttribute" }` | The switch keeps its value and says `Refused: run.invalidAttribute` |
| `-32000` with `data.code`, such as `ipc.runOver` | `Refused { code }` | Values already known stay; the snapshot button says `Refused: <code>` |
| `ipc.rateLimited`, from the engine or held back by the HUD | `Refused { code: "ipc.rateLimited" }` | As any refusal; the client sends nothing for 2 s, doubling up to 30 s |
| Any other error code | `Refused { code: "<number>" }` | As any refusal |
| No answer within 3 s, or queued that long without a connection | `TimedOut` | Values stay; the snapshot button says `No answer from Lapis` |
| The connection ended first, there was none, or the queue was full | `Lost` | As `TimedOut`; the menu closes on `Disconnected` anyway |
| A result of the wrong shape, `scheduled: false`, a label over 128 bytes, or an attribute key or value out of bounds | `Unexpected` | As `TimedOut` |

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
  < {"jsonrpc":"2.0","id":0,"error":{"code":-32000,"message":"ipc.tooManyConnections","data":{"code":"ipc.tooManyConnections"}}}
  ```

- **Notes:** `crates/lapis-hud-ipc/src/session.rs` (`handshake`), `reconnect.rs` (`failed`).

### `ipc.runOver`

- **Since:** 0.1.0
- **Params:** None.
- **Result:** The run has ended. In answer to `hello` the client stops at once, without
  another attempt. In answer to a query (since 0.3.0) the query fails as
  `Refused { code: "ipc.runOver" }`; the engine then closes the connection, the attempts to
  reconnect are refused, and the run ends as below.
- **Errors:** None.
- **Events:** `ClientEvent::Stopped(StopReason::RunOver)`; the HUD exits 0 at once without
  waiting for toasts on screen, unless sync toasts are left after a lost connection (see
  [How a failure ends](#how-a-failure-ends)). For a query, first
  `ClientEvent::MenuAnswer(MenuAnswer::Failed { .., failure: Refused { .. } })` and
  `Disconnected`.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","id":0,"error":{"code":-32000,"message":"ipc.runOver","data":{"code":"ipc.runOver"}}}
  < {"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"ipc.runOver","data":{"code":"ipc.runOver"}}}
  ```

- **Notes:** `crates/lapis-hud-ipc/src/session.rs` (`handshake`), `reconnect.rs` (`failed`),
  `rpc.rs` for a query.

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
  < {"jsonrpc":"2.0","id":0,"error":{"code":-32000,"message":"engine.shuttingDown","data":{"code":"engine.shuttingDown"}}}
  ```

- **Notes:** An engine code, not one of `ipc.*`
  ([spec: errors](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#errors)).
  `crates/lapis-hud-ipc/src/session.rs` (`handshake`).

### `ipc.rateLimited`

- **Since:** 0.3.0
- **Params:** None.
- **Result:** A query went over the run's request budget, which the HUD shares with the game.
  The query fails as `Refused { code: "ipc.rateLimited" }` and the client holds back every
  query for a cooldown: 2 s, doubled for each `ipc.rateLimited` in a row up to 30 s, reset by
  any result. A query asked during the cooldown, or past the HUD's own limit (a burst of 5,
  then 1 a second), is answered the same way at once, without a line written.
- **Errors:** None.
- **Events:** `ClientEvent::MenuAnswer(MenuAnswer::Failed { kind, failure: Refused { .. } })`.
  The quick menu keeps what it showed; a snapshot button says `Refused: ipc.rateLimited`.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","id":4,"error":{"code":-32000,"message":"ipc.rateLimited","data":{"code":"ipc.rateLimited"}}}
  ```

- **Notes:** `crates/lapis-hud-ipc/src/rpc.rs` (`Calls::admit`, `Calls::resolve`). The open
  menu asks two queries every 10 s, far below the 20 a second the run may make. A
  `setRunAttribute` (since 0.5.0) counts against the run's budget and against its own cap of
  10 a second per connection; the engine answers `ipc.rateLimited` for either, and the HUD
  holds a set back the same way when the last was sent under 100 ms before.

### `run.invalidAttribute`

- **Since:** 0.5.0
- **Params:** None.
- **Result:** A `setRunAttribute` (IPC 1.3) was refused for its key or value: `-32000` with
  `data.code` `run.invalidAttribute` and `data.paths` (`["/key"]` or `["/value"]`), which the
  HUD ignores. The HUD checks both before sending, so this means the engine's rules differ
  from the HUD's. The query fails as `Refused { code: "run.invalidAttribute" }`; nothing is
  retried.
- **Errors:** None.
- **Events:** `ClientEvent::MenuAnswer(MenuAnswer::Failed { kind: SetRunAttribute, failure:
  Refused { .. } })`. The private switch keeps the value last read and says
  `Refused: run.invalidAttribute`. Logged as `query SetRunAttribute failed: refused
  (run.invalidAttribute)`, without the value.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","id":3,"error":{"code":-32000,"message":"run.invalidAttribute","data":{"code":"run.invalidAttribute","paths":["/key"]}}}
  ```

- **Notes:** `ERROR_INVALID_ATTRIBUTE` in `surface.rs` is `RUN_INVALID_ATTRIBUTE` of
  `lapis-ipc-types`; `data.paths` is read by its `ErrorData` and ignored.
  `crates/lapis-hud-ipc/src/rpc.rs` (`failure`). Spec: [errors](https://github.com/omgitsyasir/lapis-core/blob/c778ca9097a85b2817578a26a18c829c4971c279/protocol/v1/lapis-ipc.md#errors).

### `-32601`

- **Since:** 0.3.0
- **Params:** None.
- **Result:** JSON-RPC's "method not found", in answer to a query: the engine predates IPC 1.1.
  As the three queries came together in IPC 1.1, any one answered so marks all three as
  unsupported, `takeSnapshot` included without ever being sent. To `setRunAttribute` (since
  0.5.0) it means the engine predates IPC 1.3: only the private switch is hidden, until the
  next connection; the IPC 1.1 queries go on.
- **Errors:** None.
- **Events:** `ClientEvent::MenuAnswer(MenuAnswer::Failed { kind, failure: Unsupported })`.
  The quick menu says `Unavailable` for total playtime, progress, in progress and the snapshot
  button, and asks nothing more until the next `Connected`. Toasts, the menu itself and the
  session clock keep working. Logged once per connection.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"method not found"}}
  ```

- **Notes:** Read as `lapis_ipc_types::METHOD_NOT_FOUND`; `ERROR_METHOD_NOT_FOUND` in
  `surface.rs` is its name here. `crates/lapis-hud-ipc/src/rpc.rs`, `menu.rs`, `refresh.rs`.

## Exit codes

From `crates/lapis-hud-app/src/main.rs`:

| Code | When |
| :--- | :--- |
| 0 | A normal end: the run is over or unreachable or the token refused, a signal, the desktop session ending, a finished `--demo`, `--version`, `--snapshot`, or no Lapis variables at all (logs `running without Lapis`) |
| 1 | A failure, logged: bad variables (`LAPIS_IPC_TOKEN is not set`, `LAPIS_IPC_ENDPOINT is not a local Lapis endpoint`, ...), no presenter (see [presenters.md](presenters.md)), `the display is gone`, `the engine speaks another protocol version`, `can't start: ...`, `can't write the snapshot: ...` |
| 2 | A bad command line; the usage line is printed to stderr, never to `hud.log` (see [configuration.md](configuration.md#command-line)) |
