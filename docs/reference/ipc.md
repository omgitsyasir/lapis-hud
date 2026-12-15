# IPC messages

The HUD is a client of the Lapis local IPC, version 1, and runs as the engine's companion. The
wire format lives once in `lapis-core` and is linked, not copied:
[lapis-ipc.md](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.5/protocol/v1/lapis-ipc.md)
([finding the engine](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.5/protocol/v1/lapis-ipc.md#finding-the-engine),
[framing](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.5/protocol/v1/lapis-ipc.md#framing),
[handshake](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.5/protocol/v1/lapis-ipc.md#handshake),
[notifications](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.5/protocol/v1/lapis-ipc.md#notifications-from-the-engine),
[limits](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.5/protocol/v1/lapis-ipc.md#limits),
[reconnecting](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.5/protocol/v1/lapis-ipc.md#reconnecting)).
This page says what the HUD itself sends, reads and does. The names are the tables in
`crates/lapis-hud-ipc/src/surface.rs`.

In the examples `>` is a line the HUD sends and `<` one the engine sends; each line ends with
`\n` on the wire.

## Connection lifecycle

The defaults are `ClientOptions::default()` in `crates/lapis-hud-ipc/src/client.rs`; the
retry rules are in `reconnect.rs`.

| Step | What happens | Client event / stop reason |
| :--- | :--- | :--- |
| Connect | To `LAPIS_IPC_ENDPOINT`, within `hello_timeout` (5 s) | |
| Handshake | `hello` is the first line; its answer must come within 5 s | `Connected { game_id }` |
| Before the first accepted connection | Retried with backoff (250 ms doubling to 10 s) for up to `give_up_after` (30 s); 3 refusals (`max_rejections`) end it | `Stopped(Unreachable)` / `Stopped(Rejected)` |
| A connection ends | Retried for `reconnect_window` (1.5 s): at once if it lasted `stable_after` (5 s) or more, else after a flap backoff of 100 ms doubling to 10 s; failed attempts in the window are spaced 100 ms doubling to 400 ms; 2 refusals (`rejections_after_loss`) mean the run is over | `Disconnected`, then `Connected` again, `Stopped(RunOver)` or `Stopped(Unreachable)` |
| The engine speaks another version | No retry | `Stopped(UnsupportedProtocol)` |

- Up to 64 notifications that arrive before the answer to `hello` (`MAX_EARLY` in
  `session.rs`) are kept and delivered right after `Connected`; later ones are dropped.
- At most 64 events (`event_capacity`) wait for the HUD to take them.
- Notifications sent while the HUD is disconnected are lost.
- A line over 65536 bytes (`MAX_LINE` in `frame.rs`), or an end inside a line, closes the
  connection; that counts as a lost connection.
- Ignored without a word: lines that are not JSON objects, `jsonrpc` other than `"2.0"`,
  responses with an `id` other than 1, unknown methods, malformed notifications.
- Any `Stopped(_)` makes the HUD exit at once, without waiting for toasts on screen
  (`crates/lapis-hud-app/src/app.rs`). Exit codes are in [errors.md](errors.md#exit-codes).
- The HUD sends no request but `hello`: `userIdentity`, `achievementUnlocked` (the request),
  `richPresence`, `saveFlush` and `suspendRequest` are never used.

## Sent

### `hello`

- **Since:** 0.1.0
- **Params:** `token`: the value of `LAPIS_IPC_TOKEN`; `protocolVersion`: `1`
  (`PROTOCOL_VERSION`). Always `id` 1, once per connection, as its first line.
- **Result:** `protocolVersion` (number) and `gameId` (string). Both are needed: an answer
  without either is ignored and the HUD keeps waiting until the 5 s are up. A
  `protocolVersion` other than 1 stops the client with `UnsupportedProtocol`; the HUD logs
  `the engine speaks another protocol version` and exits 1.
- **Errors:** `error.data.code` is read. `ipc.tooManyConnections` is retried; `ipc.runOver` and
  `engine.shuttingDown` end the run. Any other code, no code, or the connection closing
  without an answer (how the engine refuses a bad token) is a refusal. See
  [errors.md](errors.md).
- **Events:** `ClientEvent::Connected { game_id }`, which sets `HudState::connection()` to
  `Connected` and clears the suspend flag. The log gets `connected`.
- **Example:**

  ```jsonl
  > {"jsonrpc":"2.0","id":1,"method":"hello","params":{"token":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","protocolVersion":1}}
  < {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"gameId":"6f1c2f0e-8a57-4a1c-9b55-0d8f4a2b7c11"}}
  ```

  A refusal:

  ```jsonl
  < {"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"ipc.runOver","data":{"code":"ipc.runOver"}}}
  ```

- **Notes:** `encode_hello` in `crates/lapis-hud-ipc/src/protocol.rs`; the handshake is
  `session.rs`. The token is never logged, and `IpcConfig`'s `Debug` hides it. Spec:
  [handshake](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.5/protocol/v1/lapis-ipc.md#handshake).

## Consumed

### `achievementUnlocked`

- **Since:** 0.1.0
- **Params:** `apiName` (required, a non-empty string, or the whole notification is ignored);
  optional `unlockedAt`, `name`, `description`, `rarity` (`Common`, `Uncommon`, `Rare` or
  `UltraRare`; anything else counts as none) and `iconPath`. A member of the wrong type, empty
  or `null` counts as absent.
- **Result:** None: a notification has no answer.
- **Errors:** None: a malformed one is ignored (see Notes).
- **Events:** `ClientEvent::AchievementUnlocked(AchievementUnlock)`. `HudState` queues a toast:
  at most 3 on screen (`max_visible`), 32 waiting (`max_pending`; the oldest waiting one is
  dropped past that and counted in `dropped()`), each shown for 6 s (`toast_duration`). Its
  title is `name`, else `apiName`. Nothing is logged about it.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","method":"achievementUnlocked","params":{"apiName":"ACH_FIRST_BLOOD","unlockedAt":"2026-01-02T03:04:05Z","name":"First blood","description":"Win a fight","rarity":"Rare","iconPath":"/home/ada/.lapis/media/6f1c2f0e-8a57-4a1c-9b55-0d8f4a2b7c11/achievements/icon.png"}}
  < {"jsonrpc":"2.0","method":"achievementUnlocked","params":{"apiName":"ACH_FIRST_BLOOD","unlockedAt":"2026-01-02T03:04:05Z"}}
  ```

- **Notes:** `iconPath` is untrusted. `crates/lapis-hud-app/src/icon.rs` opens only a regular
  local file of at most 4 MiB whose image is at most 2048 px a side; a decoder panic is caught;
  anything wrong means a toast without an icon. Decoding is `unlock()` in
  `crates/lapis-hud-ipc/src/protocol.rs`. Spec:
  [notifications](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.5/protocol/v1/lapis-ipc.md#notifications-from-the-engine).

### `suspended`

- **Since:** 0.1.0
- **Params:** None: `params` is ignored.
- **Result:** None: a notification has no answer.
- **Errors:** None: a malformed one is ignored (see Notes).
- **Events:** `ClientEvent::Suspended`, which sets `HudState::is_suspended()`. While suspended
  the toasts on screen stay there and keep their remaining time (the clock stops for them),
  and new unlocks still queue and fill free places on screen.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","method":"suspended","params":{}}
  ```

- **Notes:** The flag is also cleared by `Connected`, `Disconnected` and `Stopped`, as whether
  the game is still suspended can no longer be known. Lines that are not JSON-RPC 2.0 are
  ignored. `crates/lapis-hud-ipc/src/state.rs`.

### `resumed`

- **Since:** 0.1.0
- **Params:** None: `params` is ignored.
- **Result:** None: a notification has no answer.
- **Errors:** None: a malformed one is ignored (see Notes).
- **Events:** `ClientEvent::Resumed`, which clears `HudState::is_suspended()`; the toasts on
  screen count down again from where they stopped.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","method":"resumed","params":{}}
  ```

- **Notes:** A `resumed` without a `suspended` before it changes nothing. Lines that are not
  JSON-RPC 2.0 are ignored. `crates/lapis-hud-ipc/src/state.rs`.
