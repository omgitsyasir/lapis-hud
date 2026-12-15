# lapis-hud

In-game HUD, achievement toasts, and quick-menu overlay for Lapis. It is a borderless,
transparent, always-on-top window (no injection or graphics hooks) that talks to the engine
over the `lapis-rpc` IPC.

- `crates/lapis-hud-ipc/` - renderer-agnostic IPC client and HUD state.
- `crates/lapis-hud-app/` - the overlay window (binary `lapis-hud`).
- `assets/` - fonts and icons. `packaging/` - release manifests and staging scripts.

Run `just verify` for formatting, clippy and tests.

## Documentation

The reference docs live in [`docs/reference/`](docs/reference/README.md). `just docs-check`
checks them against the code. Local development against an unreleased `lapis-core` is in
[`docs/reference/development.md`](docs/reference/development.md).

## Packaging and releases

The package for platform `P` (`windows` or `linux`) is staged at `target/staging/P`:

```
bin/lapis-hud.exe (windows) | bin/lapis-hud (linux)
LICENSE-MIT
LICENSE-APACHE
licenses/Inter-OFL.txt
```

- `just stage <platform>` builds and stages that tree (host platform only).
- `just package <platform>` stages, then packs and verifies `dist/lapis-extension-<platform>.zip`.
  It needs `LAPIS_SIGNING_KEY` and either `LAPIS_EXTPACK` (path to a `lapis-extpack` binary) or
  `lapis-extpack` on `PATH`. Build the tool with `cargo build --release -p lapis-extpack` in
  `lapis-core`, and generate a key with `lapis-extpack keygen --out <private dir>/publisher.key`.
  Keep that key outside this repo. Set `LAPIS_PUBLISHER_KEY` to also pin the publisher on verify.
- The `package-check` workflow packs and verifies both platforms on every push and pull request
  with an ephemeral key that is never kept. The repo variable `LAPIS_CORE_REF` selects the
  `lapis-core` ref used to build `lapis-extpack` (default `v0.1.0-beta.5`, the same tag the release workflow uses).

### Release flow

1. A maintainer creates the `release` environment with the secret `LAPIS_SIGNING_KEY`, and
   optionally the repo variable `LAPIS_PUBLISHER_KEY`.
2. Bump the version in `Cargo.toml` and both `packaging/lapis-extension.*.json` templates (a test
   enforces they match).
3. Push the tag `vX.Y.Z`; it must equal the manifest version. The `release` workflow stages both
   platforms and calls the reusable workflow in `lapis-core`, which publishes a GitHub Release
   with `lapis-extension-windows.zip`, `lapis-extension-linux.zip` and `SHA256SUMS`. A tag
   whose version has a `-` (for example `v0.1.0-beta.1`) is published as a prerelease.

See `lapis-core` `docs/extensions.md` and `protocol/v1/lapis-extension-releases.md`.
