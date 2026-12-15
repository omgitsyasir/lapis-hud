# Local development

Not entry-checked by `just docs-check`.

## Commands

| Command | Does |
| :--- | :--- |
| `just verify` | `cargo fetch --locked` (every platform's packages, since the fixture tests read `cargo metadata --offline`), `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` (what CI requires) |
| `just docs-check` | Checks `docs/reference/` against the code (see [README.md](README.md#checking)); a required CI job |
| `just stage <platform>` | Builds and stages the release tree for `windows` or `linux` (host platform only) under `target/staging/<platform>` |
| `just package <platform>` | Stages, then packs and verifies `dist/lapis-extension-<platform>.zip` (needs `lapis-extpack`: `LAPIS_EXTPACK` or `PATH`) |
| `cargo run -p lapis-hud-app -- --demo` | Shows the demo toasts without an engine |

Rust 1.90 is the minimum (`rust-version` in `Cargo.toml`).

## The lapis-core pin

Every writable Lapis repo builds against one `lapis-core` tag: **`v0.1.0-beta.7`**. In this
repo it appears in:

- `.github/workflows/release.yml`: `uses: omgitsyasir/lapis-core/.github/workflows/extension-release.yml@v0.1.0-beta.7`
  and `core-ref: 'v0.1.0-beta.7'` (the `lapis-extpack` that packs and verifies releases).
- `.github/workflows/package-check.yml`: the default of `LAPIS_CORE_REF`. The repo variable
  `LAPIS_CORE_REF` overrides it, for package-check only.
- The spec links in `docs/reference/` (`blob/v0.1.0-beta.7/...`).
- `crates/lapis-hud-ipc/Cargo.toml`: the `lapis-ipc-types` git dependency, and its entry in
  `Cargo.lock` (pinned by tag).

## lapis-ipc-types and the fixtures

`lapis-hud-ipc` reads and writes every IPC message through `lapis-ipc-types` (serde only), a
git dependency on `lapis-core`. `lapis-hud-app` doesn't depend on it.

The conformance tests (`conformance_tests.rs`, `replay_tests.rs` in `crates/lapis-hud-ipc/src/`)
need core's fixtures, `protocol/v1/fixtures/ipc/`. Nothing is vendored and CI checks out
nothing extra: `fixtures.rs` runs `cargo metadata --locked --offline`, takes the
`manifest_path` of the `lapis-ipc-types` package Cargo.lock names and reads the fixtures beside
it, in the checkout cargo made (`$CARGO_HOME/git/checkouts/lapis-core-*/<rev>/`) or in the
local path of a `[patch]`. So the types and the fixtures are always one revision. The tests
fail loudly when the folder is missing or has fewer than 30 fixtures.

A `[patch]` (below) only works on top of a git source cargo can resolve: it can't stand in for
a tag that isn't pushed yet (cargo resolves the original source first; checked with cargo
1.90). That is why the dependency is a revision until the tag exists.

## Building against an unreleased lapis-core

Roadmap §4.3. To try changes in a local `lapis-core` checkout before they are tagged:

```sh
cp .cargo/config.toml.example .cargo/config.toml          # sh
Copy-Item .cargo/config.toml.example .cargo/config.toml   # PowerShell
```

Then, in `.cargo/config.toml`, list each `lapis-core` crate the build uses:

```toml
[patch."https://github.com/omgitsyasir/lapis-core"]
lapis-ipc-types = { path = "../lapis-core/crates/lapis-ipc-types" }
# or absolute: { path = "F:/Projects/lapis-core/crates/lapis-ipc-types" }
```

- `.cargo/config.toml` is gitignored; only the `.example` is committed. CI always builds the
  pinned tag.
- `lapis-hud-ipc` uses `lapis-ipc-types`, so the patch line applies; the conformance tests
  then read the fixtures of the local checkout too.
- A line that names a crate not in the dependency graph makes cargo warn that the patch
  `was not used`; remove it or check the crate name.

## Bumping the pin

1. Change the tag in `release.yml` (`uses:` and `core-ref`) and `package-check.yml`
   (`LAPIS_CORE_REF` default).
2. Check that the reusable workflow's inputs did not change:
   `git diff <old> <new> -- .github/workflows/extension-release.yml` in `lapis-core`.
3. Update the tag in the root `README.md`, in `.cargo/config.toml.example`, on this page and in
   the spec links of `docs/reference/`.
4. Run the `package-check` workflow (or `just package <platform>` locally) and `just docs-check`.
