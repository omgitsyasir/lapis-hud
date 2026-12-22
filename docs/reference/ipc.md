# IPC messages

The HUD is a client of the Lapis local IPC, version 1, and runs as the engine's companion. The
wire format lives once in `lapis-core` and is linked, not copied:
[lapis-ipc.md](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md)
([finding the engine](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#finding-the-engine),
[framing](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#framing),
[handshake](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#handshake),
[notifications](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#notifications-from-the-engine),
[methods added in IPC 1.1](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#methods-added-in-ipc-11),
[notifications added in IPC 1.2](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#notifications-added-in-ipc-12),
[run attributes added in IPC 1.3](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#run-attributes-added-in-ipc-13),
[sync state on arrival](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#sync-state-on-arrival),
[limits](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#limits),
[reconnecting](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#reconnecting)).
This page says what the HUD itself sends, reads and does. The names are the tables in
`crates/lapis-hud-ipc/src/surface.rs`; every message is read and written through the serde
types of `lapis-ipc-types` (`crates/lapis-hud-ipc/src/wire.rs`), and the conformance tests
check both directions against core's fixtures. IPC 1.3's shapes
([`setRunAttribute`](#setrunattribute), [`runAttributesChanged`](#runattributeschanged),
`hello`'s `protocolMinor` and `sessionInfo`'s `attributes`) come from `lapis-ipc-types` like
the rest, and the conformance tests cover them too.

In the examples `>` is a line the HUD sends and `<` one the engine sends; each line ends with
`\n` on the wire.

## Connection lifecycle

The defaults are `ClientOptions::default()` in `crates/lapis-hud-ipc/src/client.rs`; the
retry rules are in `reconnect.rs`.

| Step | What happens | Client event / stop reason |
| :--- | :--- | :--- |
| Connect | To `LAPIS_IPC_ENDPOINT`, within `hello_timeout` (5 s) | |
| Handshake | `hello` (`id` 0) is the first line; its answer must come within 5 s | `Connected { game_id, platform, protocol_minor }` |
| Arrival end (IPC 1.3, since 0.5.0) | At `protocolMinor` 3 or more the client sends `sessionInfo` (`id` 1) right after the `hello` answer, before any query; its result ends the arrival notices | `ArrivalEnded`, then `MenuAnswer(SessionInfo(..))` |
| Queries | Asked through `ClientHandle::queries()`; `id`s 1, 2, 3... per connection (from 2 after the arrival end's `sessionInfo`); each answer within `request_timeout` (3 s) | `MenuAnswer(..)` |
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
  The open quick menu asks two queries every 10 s. A `setRunAttribute` goes through all of
  this like any query, and on top keeps to the engine's own cap for it, at most 10 a second
  per connection: one is held back (answered `ipc.rateLimited` unsent, as above) if the last
  was sent under 100 ms before (`SET_GAP`).
- A query with no answer within `request_timeout` is answered `TimedOut`; one that waited in
  the queue that long before a connection could send it is answered `TimedOut` unsent. When
  a connection ends every waiting query is answered `Lost` before `Disconnected`, and a query
  asked while there is no connection is answered `Lost` after the next failed attempt. At
  most 8 queries (`QUERY_CAPACITY` in `queries.rs`) wait for the client; past that, and once
  the client has stopped, `IpcQueries::request` returns false.
- A write that fails or takes over `hello_timeout` ends the connection like a read error.
- Where arrival ends (IPC 1.3, since 0.5.0; `crates/lapis-hud-ipc/src/arrival.rs`): the engine
  tells a connection the state of every unsettled dataset right after the `hello` answer, and
  the answer to the connection's next request marks the end of those notices. So at
  `protocolMinor` 3 or more the client sends one `sessionInfo` of its own (`id` 1) right after
  `hello`, before any query, once per connection; below 3 it sends nothing new. The first
  answer with a result on the connection, normally that one, gives `ArrivalEnded` right before
  its `MenuAnswer`. The `sessionInfo` takes one of the 5 of `HUD_BURST`. It is never sent again:
  after an error, a timeout or a lost connection the next result on the connection ends the
  arrival instead. Its failures answer nobody (no `MenuAnswer`), unless the menu asked a
  `sessionInfo` while it waited: that one was merged into it and gets its answer, failure
  included. Should the HUD's own limits ever hold it back, it is sent as soon as they allow.
  Its result fills the quick menu's session values and the private switch before the menu
  first opens. Spec: [sync state on arrival](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#sync-state-on-arrival) ("Where arrival ends").
- A `Stopped(_)` makes the HUD exit at once, without waiting for toasts on screen, with one
  exception (since 0.4.0): when the connection was lost first and the reason is `RunOver` or
  `Unreachable`, the sync toasts ([`syncStateChanged`](#syncstatechanged),
  [`conflictDetected`](#conflictdetected)) on screen or waiting keep the window up, with the
  quick menu closed, until they are gone, and never longer than 3 s after the HUD saw the
  connection close (`POST_EXIT_LINGER` in `crates/lapis-hud-ipc/src/linger.rs`; why 3 s: see
  [platform.md](platform.md#exiting-in-time)). Achievement toasts are dropped at once. A signal
  or the end of the desktop session still ends it at once (`crates/lapis-hud-app/src/app.rs`).
  Exit codes are in [errors.md](errors.md#exit-codes).
- The HUD sends `hello`, (since 0.5.0, IPC 1.3) one `sessionInfo` right after it to end the
  arrival notices and, for the quick menu, `sessionInfo`, `achievementSummary`,
  `takeSnapshot` and (since 0.5.0, IPC 1.3) `setRunAttribute`. `userIdentity`, `achievementUnlocked` (the request), `richPresence`,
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
  the quick menu's title line; an engine before IPC 1.1 leaves it out and nothing is shown.
  `protocolMinor` (optional, since IPC 1.3; read since 0.5.0, as `HelloResult::protocol_minor`)
  is the engine's minor version; absent or `null` means 2 or older. 3 or more shows the quick
  menu's [private switch](quick-menu.md#the-private-switch); it never makes the HUD refuse an
  engine. A malformed one (not a whole number that fits a `u32`) makes the whole answer
  unreadable, like a malformed `platform`: it is ignored and the 5 s run out. A
  `protocolVersion` other than 1 stops the client with `UnsupportedProtocol`; the HUD logs
  `the engine speaks another protocol version` and exits 1.
- **Errors:** `error.data.code` is read. `ipc.tooManyConnections` is retried; `ipc.runOver` and
  `engine.shuttingDown` end the run. Any other code, no code, or the connection closing
  without an answer (how the engine refuses a bad token) is a refusal. See
  [errors.md](errors.md).
- **Events:** `ClientEvent::Connected { game_id, platform, protocol_minor }`, which sets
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
  [handshake](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#handshake);
  `protocolMinor`: [handshake at IPC 1.3](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#handshake).

### `sessionInfo`

- **Since:** 0.3.0
- **Params:** None: always sent as `"params":{}`. `id` from 1, counting up per connection.
- **Result:** `SessionInfoResult`: `startedAt`, `playtimeSeconds`, `totalPlaytimeSeconds` and
  optional `gameName` (empty counts as absent). The quick menu shows `playtimeSeconds` as
  "This session", `totalPlaytimeSeconds` as "Total playtime" and `gameName` as its title.
  Optional `gameIconPath` (since HUD 0.6.0-beta.2 / engines from `lapis-core`
  `gpui-v0.1.5-gpui.1`; empty counts as absent) is the absolute path of the game's cached icon
  file; the quick menu draws it as the header icon and falls back to the crystal gem when it
  is absent or unreadable. A result of another shape is `Unexpected`. Since 0.5.0 `attributes` (IPC 1.3: the run's
  attributes, an object of strings, `{}` when none) is read from
  `SessionInfoResult::attributes` as `RunAttributes` into `SessionInfo::attributes`: it sets
  the private switch. Absent or `null` (an engine before IPC 1.3) it is `None`, and the switch
  shows `Unavailable` and can't be flipped. A malformed one (not an object, or a value that
  is not a string) makes the whole answer `Unexpected`.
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
  < {"jsonrpc":"2.0","id":1,"result":{"startedAt":"2026-01-02T03:04:05Z","playtimeSeconds":754,"totalPlaytimeSeconds":36754,"gameName":"Half-Life","attributes":{}}}
  ```

- **Notes:** Asked when the quick menu opens and every 10 s while it stays open, never while
  it is closed ([quick-menu.md](quick-menu.md#when-it-asks)). Also sent by the client itself,
  once per connection at `protocolMinor` 3 or more (since 0.5.0), as `id` 1 right after
  `hello`: its answer ends the arrival notices (`ArrivalEnded`, see
  [Connection lifecycle](#connection-lifecycle)) and, as a `MenuAnswer`, fills the menu's
  session values and the private switch, open or not; its failures are silent. `encode_query` in
  `crates/lapis-hud-ipc/src/wire.rs`; answers are matched in `rpc.rs`. Spec:
  [sessionInfo](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#sessioninfo).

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
  Spec: [achievementSummary](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#achievementsummary).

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
  query marks it unavailable too. Spec: [takeSnapshot](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#takesnapshot).

### `setRunAttribute`

- **Since:** 0.5.0
- **Params:** `SetRunAttributeParams` of `lapis-ipc-types`: `key`: always `"private"` from
  the quick menu; `value`: `"true"` to make the run private, or `null` to remove the
  attribute. `value` is always written, `null` included. Before anything is sent the HUD
  checks the key with `is_attribute_key` (`^[a-z][A-Za-z0-9.]{0,63}$`) and the value against
  `MAX_ATTRIBUTE_VALUE` (256 bytes); one out of bounds is answered `Unexpected` unsent.
- **Result:** `SetRunAttributeResult`, `{"attributes":{...}}`: every attribute of the run
  after the change, read as `RunAttributes` (any object of strings: the engine keeps the count
  to 32 on writes, the HUD does not count; anything else is `Unexpected`). Only `"true"` makes
  `private` on: `"false"`, `"TRUE"` or any other value is off.
- **Errors:** `ipc.rateLimited`: `Refused`, and the cooldown of every query (see the
  lifecycle); also what a set held back by the HUD's own limits gets. `ipc.runOver`:
  `Refused`, then the engine closes the connection. `run.invalidAttribute`: `Refused`, shown as
  `Refused: run.invalidAttribute` ([errors.md](errors.md#runinvalidattribute)). `-32601`: the
  engine does not take run attributes: `Unsupported`, the switch is hidden until the next
  connection and the IPC 1.1 queries are not affected; it is never sent to an engine whose
  `hello` had no `protocolMinor` of 3 or more. No answer in 3 s: `TimedOut`; the connection
  ending first: `Lost`. Every failure keeps the value last read.
- **Events:** `ClientEvent::MenuAnswer(MenuAnswer::RunAttributes(..))`, or
  `MenuAnswer::Failed { kind: SetRunAttribute, failure }`. A `-32601` is logged once per
  connection as `the engine does not take run attributes`; other failures but `Lost` as
  `query SetRunAttribute failed: ...`. Values never are.
- **Example:**

  ```jsonl
  > {"jsonrpc":"2.0","id":3,"method":"setRunAttribute","params":{"key":"private","value":"true"}}
  < {"jsonrpc":"2.0","id":3,"result":{"attributes":{"private":"true"}}}
  > {"jsonrpc":"2.0","id":4,"method":"setRunAttribute","params":{"key":"private","value":null}}
  < {"jsonrpc":"2.0","id":4,"result":{"attributes":{}}}
  ```

  A refusal:

  ```jsonl
  < {"jsonrpc":"2.0","id":5,"error":{"code":-32000,"message":"run.invalidAttribute","data":{"code":"run.invalidAttribute","paths":["/key"]}}}
  ```

- **Notes:** Only on Enter or Space with the quick menu's switch focused, and never while one
  is waiting for its answer or while the value is unknown. It shares the HUD's request budget
  and is held besides to the engine's own 10 a second per connection on top of the run budget
  (`ATTRIBUTE_REQUESTS_PER_SECOND`: `SET_GAP`, 100 ms, between sets). `encode_query` in
  `crates/lapis-hud-ipc/src/wire.rs`; the answer is read in `rpc.rs`; the switch is
  `private_switch.rs`. Spec: [setRunAttribute](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#setrunattribute).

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
  [notifications](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#notifications-from-the-engine).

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
  with it. With nothing seen yet this run only `error` or `synced` toasts: since IPC 1.3 the
  engine tells the state right after the `hello` answer when it is `syncing`, `error` or
  `offline` (never `synced`), which sets the Saves row at connect; an offline launch or a sync
  under way stays quiet, a failure toasts, and a state told again after a reconnect never
  toasts twice. A `synced` with nothing seen is the end of a pass whose start was missed.
  Arrival notices come in dataset order (wire name ascending, bytewise). At `protocolMinor` 3
  or more, a saves state not told since `hello` is settled (cleared, the Saves row hides) at
  `ArrivalEnded`; settling never toasts. Afterwards nothing is known: a `synced` or an `error`
  toasts, an `offline` stays quiet. The toast says `Saves synced` (`to <remote>`), `Save sync failed` (`<remote>:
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
  [notifications added in IPC 1.2](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#notifications-added-in-ipc-12),
  [sync state on arrival](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#sync-state-on-arrival).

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
  [notifications added in IPC 1.2](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#notifications-added-in-ipc-12).

### `runAttributesChanged`

- **Since:** 0.5.0
- **Params:** Read as `RunAttributesChangedNotice` of `lapis-ipc-types`: `attributes`, every
  attribute of the run (IPC 1.3), the full map, an object of strings (the engine keeps it to
  32; the HUD does not count). Anything else (a member missing, `null` or not an object, a
  value that is not a string) drops the notice.
- **Result:** None: a notification has no answer.
- **Errors:** None: a malformed one is ignored (see Params).
- **Events:** `ClientEvent::RunAttributesChanged(RunAttributes)`. `HudState` ignores it; the
  quick menu keeps it as the current value of its private switch, open or not, without
  opening or redrawing anything. A flip that is waiting for its answer keeps waiting.
- **Example:**

  ```jsonl
  < {"jsonrpc":"2.0","method":"runAttributesChanged","params":{"attributes":{"private":"true"}}}
  ```

- **Notes:** Sent to every connection of the run on any real change, the HUD's own and the
  host's included, so it comes with the HUD's own `setRunAttribute` too, before or after its
  answer. One that arrives before the answer to `hello` is kept like any early notice. Values
  are never logged, and `RunAttributes`'s `Debug` shows the keys only. `notification()` in
  `crates/lapis-hud-ipc/src/wire.rs`. Spec: [runAttributesChanged](https://github.com/omgitsyasir/lapis-core/blob/v0.1.0-beta.10/protocol/v1/lapis-ipc.md#runattributeschanged).
