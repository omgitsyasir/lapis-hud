# IPC messages

The HUD is a client of the Lapis local IPC, version 1, and runs as the engine's companion. The
wire format lives once in `lapis-core` and is linked, not copied:
[lapis-ipc.md](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md)
([finding the engine](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#finding-the-engine),
[framing](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#framing),
[handshake](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#handshake),
[notifications](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#notifications-from-the-engine),
[methods added in IPC 1.1](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#methods-added-in-ipc-11),
[notifications added in IPC 1.2](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#notifications-added-in-ipc-12),
[limits](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#limits),
[reconnecting](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#reconnecting)).
This page says what the HUD itself sends, reads and does. The names are the tables in
`crates/lapis-hud-ipc/src/surface.rs`; every message is read and written through the serde
types of `lapis-ipc-types` (`crates/lapis-hud-ipc/src/wire.rs`), and the conformance tests
check both directions against core's fixtures.

In the examples `>` is a line the HUD sends and `<` one the engine sends; each line ends with
`\n` on the wire.

## Connection lifecycle

The defaults are `ClientOptions::default()` in `crates/lapis-hud-ipc/src/client.rs`; the
retry rules are in `reconnect.rs`.

| Step | What happens | Client event / stop reason |
| :--- | :--- | :--- |
| Connect | To `LAPIS_IPC_ENDPOINT`, within `hello_timeout` (5 s) | |
| Handshake | `hello` (`id` 0) is the first line; its answer must come within 5 s | `Connected { game_id, platform }` |
| Queries | Asked through `ClientHandle::queries()`; `id`s 1, 2, 3... per connection; each answer within `request_timeout` (3 s) | `MenuAnswer(..)` |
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
  responses with an `id` no query waits for (a late answer, after its time ran out), unknown
  methods, and notifications whose params don't fit the `lapis-ipc-types` shape (a member
  missing or of the wrong type drops the whole notification).
- Queries share the run's request budget with the game (one of its 4 connections; 100 at
  once, then 20/s), so the HUD limits itself (`crates/lapis-hud-ipc/src/rpc.rs`): a burst of 5
  (`HUD_BURST`) then 1 a second (`REFILL`); at most one query of each kind waits, a second
  one is dropped and the first one's answer serves; at most 8 wait at all (`MAX_IN_FLIGHT`).
  After an `ipc.rateLimited` answer nothing is sent for 2 s (`COOLDOWN_FIRST`), doubling
  with each one in a row up to 30 s (`COOLDOWN_LONGEST`) and reset by any result. A query
  held back is answered `Refused { code: "ipc.rateLimited" }` at once, without a line written.
  The open quick menu asks two queries every 10 s.
- A query with no answer within `request_timeout` is answered `TimedOut`; one that waited in
  the queue that long before a connection could send it is answered `TimedOut` unsent. When
  a connection ends every waiting query is answered `Lost` before `Disconnected`, and a query
  asked while there is no connection is answered `Lost` after the next failed attempt. At
  most 8 queries (`QUERY_CAPACITY` in `queries.rs`) wait for the client; past that, and once
  the client has stopped, `IpcQueries::request` returns false.
- A write that fails or takes over `hello_timeout` ends the connection like a read error.
- A `Stopped(_)` makes the HUD exit at once, without waiting for toasts on screen, with one
  exception (since 0.4.0): when the connection was lost first and the reason is `RunOver` or
  `Unreachable`, the sync toasts ([`syncStateChanged`](#syncstatechanged),
  [`conflictDetected`](#conflictdetected)) on screen or waiting keep the window up, with the
  quick menu closed, until they are gone, and never longer than 3 s after the HUD saw the
  connection close (`POST_EXIT_LINGER` in `crates/lapis-hud-ipc/src/linger.rs`; why 3 s: see
  [platform.md](platform.md#exiting-in-time)). Achievement toasts are dropped at once. A signal
  or the end of the desktop session still ends it at once (`crates/lapis-hud-app/src/app.rs`).
  Exit codes are in [errors.md](errors.md#exit-codes).
- The HUD sends `hello` and, for the quick menu, `sessionInfo`, `achievementSummary` and
  `takeSnapshot`. `userIdentity`, `achievementUnlocked` (the request), `richPresence`,
  `saveFlush`, `suspendRequest` and `statsUpdated` are never used.

## Sent

### `hello`

- **Since:** 0.1.0
- **Params:** `token`: the value of `LAPIS_IPC_TOKEN`; `protocolVersion`: `1`
  (`PROTOCOL_VERSION` of `lapis-ipc-types`). Always `id` 0, once per connection, as its first
  line.
- **Result:** `protocolVersion` (number) and `gameId` (string), read as `HelloResult`. Both are
  needed: an answer without either is ignored and the HUD keeps waiting until the 5 s are up.
  `platform` (optional, since IPC 1.1; read since 0.3.0) is the game's own platform, shown in
  the quick menu's title line; an engine before IPC 1.1 leaves it out and nothing is shown. A
  `protocolVersion` other than 1 stops the client with `UnsupportedProtocol`; the HUD logs
  `the engine speaks another protocol version` and exits 1.
- **Errors:** `error.data.code` is read. `ipc.tooManyConnections` is retried; `ipc.runOver` and
  `engine.shuttingDown` end the run. Any other code, no code, or the connection closing
  without an answer (how the engine refuses a bad token) is a refusal. See
  [errors.md](errors.md).
- **Events:** `ClientEvent::Connected { game_id, platform }`, which sets
  `HudState::connection()` to `Connected` and clears the suspend flag; the quick menu forgets
  what the last engine could not answer. The log gets `connected`, or
  `connected (platform steam)`.
- **Example:**

  ```jsonl
  > {"jsonrpc":"2.0","id":0,"method":"hello","params":{"token":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","protocolVersion":1}}
  < {"jsonrpc":"2.0","id":0,"result":{"protocolVersion":1,"gameId":"6f1c2f0e-8a57-4a1c-9b55-0d8f4a2b7c11","platform":"steam"}}
  ```

  A refusal:

  ```jsonl
  < {"jsonrpc":"2.0","id":0,"error":{"code":-32000,"message":"ipc.runOver","data":{"code":"ipc.runOver"}}}
  ```

- **Notes:** `encode_hello` in `crates/lapis-hud-ipc/src/wire.rs`; the handshake is
  `session.rs`. The token is never logged, and `IpcConfig`'s `Debug` hides it. Spec:
  [handshake](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#handshake).

### `sessionInfo`

- **Since:** 0.3.0
- **Params:** None: always sent as `"params":{}`. `id` from 1, counting up per connection.
- **Result:** `SessionInfoResult`: `startedAt`, `playtimeSeconds`, `totalPlaytimeSeconds` and
  optional `gameName` (empty counts as absent). The quick menu shows `playtimeSeconds` as
  "This session", `totalPlaytimeSeconds` as "Total playtime" and `gameName` as its title. A
  result of another shape is `Unexpected`.
- **Errors:** `-32601` (an engine before IPC 1.1): `Unsupported`, and the three queries show
  `Unavailable` and are not asked again until the next connection. `ipc.rateLimited`: a
  cooldown (see the lifecycle). `ipc.runOver`: `Refused`, then the engine closes the
  connection and the run ends as usual. No answer in 3 s: `TimedOut`; the connection ending
  first: `Lost`. A failure keeps the values already shown. See
  [errors.md](errors.md#how-a-query-failure-ends).
- **Events:** `ClientEvent::MenuAnswer(MenuAnswer::SessionInfo(..))`, or
  `MenuAnswer::Failed { kind: SessionInfo, failure }`. Failures other than `Lost` are logged
  as `query SessionInfo failed: ...`; values never are.
- **Example:**

  ```jsonl
  > {"jsonrpc":"2.0","id":1,"method":"sessionInfo","params":{}}
  < {"jsonrpc":"2.0","id":1,"result":{"startedAt":"2026-01-02T03:04:05Z","playtimeSeconds":754,"totalPlaytimeSeconds":36754,"gameName":"Half-Life"}}
  ```

- **Notes:** Asked when the quick menu opens and every 10 s while it stays open, never while
  it is closed ([quick-menu.md](quick-menu.md#when-it-asks)). `encode_query` in
  `crates/lapis-hud-ipc/src/wire.rs`; answers are matched in `rpc.rs`. Spec:
  [sessionInfo](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#sessioninfo).

### `achievementSummary`

- **Since:** 0.3.0
- **Params:** None: always sent as `"params":{}`.
- **Result:** `AchievementSummaryResult`: `unlocked`, `total`, `recent` (newest first, at most
  10; each `apiName`, `unlockedAt`, optional `name`, `rarity`, `iconPath`) and `inProgress`
  (at most 100; each `apiName`, optional `name`, `current`, `max`). Longer lists are cut and
  entries with an empty `apiName` left out. The quick menu shows the progress bar, the recent
  unlocks (instead of the ones the HUD saw itself) and what is in progress.
- **Errors:** As `sessionInfo`.
- **Events:** `ClientEvent::MenuAnswer(MenuAnswer::AchievementSummary(..))`, or
  `MenuAnswer::Failed { kind: AchievementSummary, failure }`.
- **Example:**

  ```jsonl
  > {"jsonrpc":"2.0","id":1,"method":"achievementSummary","params":{}}
  < {"jsonrpc":"2.0","id":1,"result":{"unlocked":2,"total":3,"recent":[{"apiName":"ACH_WIN","name":"Winner","unlockedAt":"2026-01-03T00:00:00Z","rarity":"Rare"},{"apiName":"ACH_FIRST_BLOOD","unlockedAt":"2026-01-02T03:04:05Z"}],"inProgress":[{"apiName":"ACH_COLLECTOR","name":"Collector","current":3,"max":10}]}}
  ```

- **Notes:** `iconPath` is untrusted, as in `achievementUnlocked`. Asked with `sessionInfo`.
  Spec: [achievementSummary](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#achievementsummary).

### `takeSnapshot`

- **Since:** 0.3.0
- **Params:** None from the quick menu: `"params":{}`. A `label` (at most 128 bytes,
  `MAX_LABEL`) is supported by the encoder, and one over the bound is refused before
  anything is sent (`Unexpected`); the menu has no way to type one.
- **Result:** `ScheduledResult`: `{"scheduled":true}`; `false` or another shape is
  `Unexpected`.
- **Errors:** As `sessionInfo`. The button shows the outcome: `Refused: <code>` for a refusal,
  `No answer from Lapis` for a timeout, a lost connection or a full queue, `Unavailable`
  for an engine before IPC 1.1.
- **Events:** `ClientEvent::MenuAnswer(MenuAnswer::SnapshotScheduled)`, or
  `MenuAnswer::Failed { kind: TakeSnapshot, failure }`.
- **Example:**

  ```jsonl
  > {"jsonrpc":"2.0","id":1,"method":"takeSnapshot","params":{}}
  < {"jsonrpc":"2.0","id":1,"result":{"scheduled":true}}
  ```

- **Notes:** Only on Enter in the open quick menu, and never while one is waiting for its
  answer. Never sent to find out whether the engine supports it: a `-32601` to either data
  query marks it unavailable too. Spec: [takeSnapshot](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#takesnapshot).

## Consumed

### `achievementUnlocked`

- **Since:** 0.1.0
- **Params:** Read as `AchievementUnlockedNotice` of `lapis-ipc-types`: `apiName` and
  `unlockedAt` (strings) are required, and `apiName` must not be empty; optional `name`,
  `description`, `rarity` (`Common`, `Uncommon`, `Rare` or `UltraRare`; anything else counts
  as none) and `iconPath`. An optional member that is empty or `null` counts as absent; a
  required member missing, or any member of the wrong type, drops the whole notification
  (since 0.3.0; before, such a member counted as absent).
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
  anything wrong means a toast without an icon. Decoding is `notification()` in
  `crates/lapis-hud-ipc/src/wire.rs` and `AchievementUnlock::from_notice` in `unlock.rs`. Spec:
  [notifications](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#notifications-from-the-engine).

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

### `syncStateChanged`

- **Since:** 0.4.0
- **Params:** Read as `SyncStateChangedNotice` of `lapis-ipc-types` (IPC 1.2): `state`
  (`syncing`, `synced`, `error` or `offline`) is required; `dataset` (`library`, `playtime`,
  `achievements`, `history`, `configProfiles` or `saves`), `remote` (the instance's display
  name) and `code` (a stable code, with `error` only) are optional. The HUD is lenient with
  what it only shows: a `remote` that is empty or over 128 bytes (`MAX_SYNC_NAME`) is left out,
  as is a `code` that is not a stable one (`is_stable_code`) or comes with another state than
  `error`; the notice is kept. Then `Validate::validate` runs: an unknown `state` or `dataset`
  drops the notice, as does a member missing or of the wrong type.
- **Result:** None: a notification has no answer.
- **Errors:** None: a malformed one is ignored (see Params).
- **Events:** `ClientEvent::SyncStateChanged(SyncUpdate)`. Only the `saves` dataset counts: a
  notice for another dataset, or without one, changes nothing. For `saves`, `HudState` keeps
  the latest state (`HudState::saves_sync()`, the quick menu's
  [`Saves` row](quick-menu.md#what-it-shows), kept through reconnects) and queues a toast,
  like an unlock's, when the state is `synced`, `error` or `offline` and differs from the last
  one seen this run (state, remote or code). `syncing` never makes a toast: every sync starts
  with it. The toast says `Saves synced` (`to <remote>`), `Save sync failed` (`<remote>:
  <code>`) or `Saves not synced` (`<remote> is offline`), with a status disc for an icon.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","method":"syncStateChanged","params":{"state":"synced","dataset":"saves","remote":"My bucket"}}
  < {"jsonrpc":"2.0","method":"syncStateChanged","params":{"state":"error","dataset":"saves","code":"remote.auth-required"}}
  ```

- **Notes:** Nothing of a sync notice is logged: the remote is a name the user chose. The sync
  after the game's exit is reported until the connection closes, so these may come after the
  game is gone; their toasts may then keep the HUD up for at most 3 s after the close (see
  [Connection lifecycle](#connection-lifecycle)). Decoding is `update_from_notice` in
  `crates/lapis-hud-ipc/src/sync.rs`; the toast policy is `toasts_saves`; the words are
  `crates/lapis-hud-app/src/sync_text.rs`. Spec:
  [notifications added in IPC 1.2](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#notifications-added-in-ipc-12).

### `conflictDetected`

- **Since:** 0.4.0
- **Params:** Read as `ConflictDetectedNotice` of `lapis-ipc-types` (IPC 1.2): `dataset` (one of
  the six above; always `saves` today) and `conflictId` (1 to 128 bytes), both required. A
  member missing, of the wrong type or out of bounds drops the notice.
- **Result:** None: a notification has no answer.
- **Errors:** None: a malformed one is ignored (see Params).
- **Events:** `ClientEvent::ConflictDetected { dataset }`. Every one queues a toast, `Save
  conflict` / `Your saves differ between devices. Resolve it in Lapis.` (`Sync conflict` for
  another dataset), with a warning-coloured status disc. They are not deduplicated: the engine
  sends one per conflict and never replays them.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","method":"conflictDetected","params":{"dataset":"saves","conflictId":"sc_0f3a9c1d"}}
  ```

- **Notes:** The `conflictId` is never kept, shown or logged; the player resolves the conflict
  in the host, not through the HUD. Like `syncStateChanged` it may arrive after the game exits.
  `conflict_from_notice` in `crates/lapis-hud-ipc/src/sync.rs`. Spec:
  [notifications added in IPC 1.2](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.9/protocol/v1/lapis-ipc.md#notifications-added-in-ipc-12).
