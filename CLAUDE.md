# CLAUDE.md — `lapis-hud`

## Repo Purpose & Layout
In-game HUD, achievement toasts, and quick-menu overlay for Lapis.
- `crates/lapis-hud-ipc/` — Renderer-agnostic `lapis-rpc` client (`6i` JSON-RPC 2.0 over Windows Named Pipes / Linux Unix domain sockets) and HUD state/toast queue.
- `crates/lapis-hud-app/` — v1 borderless transparent always-on-top overlay window (`winit` / `egui` or `wgpu`), consuming `lapis-hud-ipc`.
- `assets/` — Fonts, notification sounds, and default icons.
- `packaging/` — Scripts to bundle unsigned release archives (manifest v2) for `lapis-core`; integrity is per-file hashes.

## Engineering Guardrails
- **v1 Architecture (Borderless Transparent Window):** Do **not** implement DLL injection or DirectX/Vulkan/OpenGL graphics hooks in v1. Keep `lapis-hud-ipc` completely decoupled from the windowing/rendering backend so a future hook or layer-shell renderer can swap in without touching IPC or state logic.
- **Never steal game focus:** Toast notifications must be click-through (`cursor_hittest = false`) and non-activating (`NOACTIVATE`) so they never minimize or disrupt borderless-windowed games. Only capture input when the user explicitly toggles the interactive quick-menu, and restore focus cleanly on dismiss.
- **IPC contract is authoritative:** Connect to `LAPIS_IPC_ENDPOINT` and authenticate with `LAPIS_IPC_TOKEN` per `lapis-core/protocol/`. Handle reconnects, dropped notifications, and engine shutdown gracefully without crashing or leaving orphan windows behind.
- **MSRV & Lints:** Maintain Rust 1.90 compatibility (`rust-version = "1.90"`) and workspace `unsafe_code = "forbid"` + `clippy::all = "deny"`. (If a platform-specific `NOACTIVATE` window flag strictly requires `unsafe`, isolate it in a single audited module with `#[allow(unsafe_code)]` and a `SAFETY` comment.)
- **Keep files focused:** Target ~300 lines per source/test file.

## Workflow (Planner → Worker → Auditor)
Every non-trivial change follows the Full Track workflow on `dev`:

1. **Planner (fresh session):**
   - Inspect current code and `lapis-core/protocol/` (`6i` IPC wire spec).
   - Write the concrete, file-level implementation and verification plan to `.lapis/plan.json`.
   - Run `just prompt-worker` to generate the Worker handoff prompt.
   - Do **not** edit source files during planning.

2. **Worker (fresh session):**
   - Implement `.lapis/plan.json` strictly within scope.
   - Run `just verify` until formatting, clippy, and all tests pass.
   - Record a concise summary of changed files and test results in `.lapis/change.json`.
   - Do **not** commit or push.

3. **Auditor (fresh session):**
   - Review `git diff` against `.lapis/plan.json`, `.lapis/change.json`, and this `CLAUDE.md`.
   - Run `just verify` independently.
   - Write `.lapis/audit.json` with `{ "verdict": "pass" | "fail", "findings": [...] }`.

4. **Ship (human or explicit approval only):**
   - Only when `.lapis/audit.json` has `"verdict": "pass"`, run `just ship-push "<commit message>"` to re-verify, clean `.lapis/` transient files, commit, and push to `dev`.
   
 - **Visual consistency with `lapis-launcher`:** Follow the palette, typography, spacing, and card/toast styling extracted from `../lapis-launcher` (see `docs/design-tokens.md`) so toasts and the quick-menu feel native to Lapis.