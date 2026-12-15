# Local development

Not entry-checked by `just docs-check`.

## Commands

| Command | Does |
| :--- | :--- |
| `just verify` | `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` (what CI requires) |
| `just docs-check` | Checks `docs/reference/` against the code (see [README.md](README.md#checking)); non-blocking in CI until P2 |
| `just stage <platform>` | Builds and stages the release tree for `windows` or `linux` (host platform only) under `target/staging/<platform>` |
| `just package <platform>` | Stages, then packs and verifies `dist/lapis-extension-<platform>.zip` (needs `lapis-extpack`: `LAPIS_EXTPACK` or `PATH`) |
| `cargo run -p lapis-hud-app -- --demo` | Shows the demo toasts without an engine |

Rust 1.90 is the minimum (`rust-version` in `Cargo.toml`).

## The lapis-core pin

Every writable Lapis repo builds against one `lapis-core` tag: **`v0.1.0-beta.6`**. In this
repo it appears in:

- `.github/workflows/release.yml`: `uses: omgitsyasir/lapis-core/.github/workflows/extension-release.yml@v0.1.0-beta.6`
  and `core-ref: 'v0.1.0-beta.6'` (the `lapis-extpack` that packs and verifies releases).
- `.github/workflows/package-check.yml`: the default of `LAPIS_CORE_REF`. The repo variable
  `LAPIS_CORE_REF` overrides it, for package-check only.
- The spec links in `docs/reference/` (`blob/v0.1.0-beta.6/...`).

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
- `lapis-hud` uses no `lapis-core` crate today, so there is nothing to uncomment yet;
  `lapis-ipc-types` arrives with P2-core-04 / P2-hud-01.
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
