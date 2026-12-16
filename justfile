set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

# Check every crate file is reached by a mod and every dependency license is allowed, then run formatting, lints, and tests
[windows]
verify:
    @if ((Get-ChildItem -Path crates -Filter Cargo.toml -Recurse -ErrorAction SilentlyContinue).Count -gt 0) { \
        cargo fetch --locked; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; \
        cargo run -q -p xtask -- mod-check; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; \
        just licenses; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; \
        cargo fmt --all -- --check; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; \
        cargo clippy --workspace --all-targets -- -D warnings; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; \
        cargo test --workspace; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; \
    } else { \
        Write-Host "No workspace crates yet — scaffold check OK."; \
    }

# Check every crate file is reached by a mod and every dependency license is allowed, then run formatting, lints, and tests
[unix]
verify:
    cargo fetch --locked
    cargo run -q -p xtask -- mod-check
    just licenses
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

# Check that docs/reference/ documents every public surface, and nothing that is gone (a required CI job)
docs-check:
    cargo run -q -p xtask -- docs-check

# Check that every .rs file under crates/*/ and xtask/ is reached by a mod or #[path] (cfg ignored)
mod-check:
    cargo run -q -p xtask -- mod-check

# Check every dependency's license against the permissive allow-list in deny.toml (needs cargo-deny)
[windows]
licenses:
    @if (-not (Get-Command cargo-deny -ErrorAction SilentlyContinue)) { Write-Error "cargo-deny not found: cargo install --locked cargo-deny"; exit 1 }; \
    cargo deny check licenses; exit $LASTEXITCODE

# Check every dependency's license against the permissive allow-list in deny.toml (needs cargo-deny)
[unix]
licenses:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v cargo-deny >/dev/null || { echo "cargo-deny not found: cargo install --locked cargo-deny" >&2; exit 1; }
    cargo deny check licenses

# Stage the release tree for a platform (windows|linux) under target/staging
[windows]
stage platform out="":
    @$a = @('-NoProfile','-ExecutionPolicy','Bypass','-File','packaging/stage.ps1','-Platform','{{platform}}'); \
    if ('{{out}}' -ne '') { $a += @('-Out','{{out}}') }; \
    powershell.exe @a; exit $LASTEXITCODE

# Stage the release tree for a platform (windows|linux) under target/staging
[unix]
stage platform out="":
    bash packaging/stage.sh {{platform}} {{out}}

# Stage, pack, and verify dist/lapis-extension-<platform>.zip (needs LAPIS_EXTPACK or lapis-extpack on PATH)
[windows]
package platform:
    @$tool = $env:LAPIS_EXTPACK; \
    if (-not $tool) { $c = Get-Command lapis-extpack -ErrorAction SilentlyContinue; if ($c) { $tool = $c.Source } }; \
    if (-not $tool) { Write-Error "lapis-extpack not found: set LAPIS_EXTPACK or put it on PATH"; exit 1 }; \
    just stage {{platform}}; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; \
    Remove-Item -Force -ErrorAction SilentlyContinue "dist/lapis-extension-{{platform}}.zip"; \
    & $tool pack --manifest "packaging/lapis-extension.{{platform}}.json" --platform {{platform}} --root "target/staging/{{platform}}" --out dist; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; \
    & $tool verify --zip "dist/lapis-extension-{{platform}}.zip" --platform {{platform}}; exit $LASTEXITCODE

# Stage, pack, and verify dist/lapis-extension-<platform>.zip (needs LAPIS_EXTPACK or lapis-extpack on PATH)
[unix]
package platform:
    #!/usr/bin/env bash
    set -euo pipefail
    tool="${LAPIS_EXTPACK:-$(command -v lapis-extpack || true)}"
    [ -n "$tool" ] || { echo "lapis-extpack not found: set LAPIS_EXTPACK or put it on PATH" >&2; exit 1; }
    just stage {{platform}}
    rm -f "dist/lapis-extension-{{platform}}.zip"
    "$tool" pack --manifest "packaging/lapis-extension.{{platform}}.json" --platform {{platform}} --root "target/staging/{{platform}}" --out dist
    "$tool" verify --zip "dist/lapis-extension-{{platform}}.zip" --platform {{platform}}

# Print a ready-to-paste Worker handoff prompt from .lapis/plan.json
prompt-worker:
    @if (-not (Test-Path ".lapis/plan.json")) { Write-Error "Missing .lapis/plan.json"; exit 1 }
    @Write-Host "Implement the verified plan in .lapis/plan.json following CLAUDE.md. Run 'just verify' until green, write .lapis/change.json, and stop without committing."

# Print a ready-to-paste Auditor handoff prompt
prompt-auditor:
    @if (-not (Test-Path ".lapis/change.json")) { Write-Error "Missing .lapis/change.json"; exit 1 }
    @Write-Host "Audit git diff against .lapis/plan.json, .lapis/change.json, and CLAUDE.md. Run 'just verify' independently and write the verdict to .lapis/audit.json."

# Verify audit pass, re-run checks, clean transient .lapis files, commit, and push to dev
ship-push message:
    @if (-not (Test-Path ".lapis/audit.json")) { Write-Error "Missing .lapis/audit.json"; exit 1 }
    @$audit = Get-Content ".lapis/audit.json" -Raw | ConvertFrom-Json; \
    if ($audit.verdict -ne "pass") { Write-Error "Audit verdict is '$($audit.verdict)', refusing to ship."; exit 1 }
    just verify
    Remove-Item -Force -ErrorAction SilentlyContinue .lapis/plan.json, .lapis/change.json, .lapis/audit.json
    git add -A
    git commit -m "{{message}}"
    git push -u origin dev