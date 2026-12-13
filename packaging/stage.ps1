param(
    [Parameter(Mandatory)][ValidateSet('windows', 'linux')][string]$Platform,
    [string]$Out
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$onWindows = ($env:OS -eq 'Windows_NT')
$host_platform = if ($onWindows) { 'windows' } else { 'linux' }
if ($Platform -ne $host_platform) {
    Write-Error "cannot stage '$Platform' on a $host_platform host (cross-compiling is out of scope)"
    exit 1
}

Push-Location $root
try {
    cargo build --release --locked -p lapis-hud-app --bin lapis-hud
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }

    if (-not $Out) { $Out = Join-Path $root "target/staging/$Platform" }
    elseif (-not [System.IO.Path]::IsPathRooted($Out)) { $Out = Join-Path $root $Out }
    if (Test-Path $Out) { Remove-Item -Recurse -Force $Out }
    New-Item -ItemType Directory -Force (Join-Path $Out 'bin'), (Join-Path $Out 'licenses') | Out-Null

    $exe = if ($Platform -eq 'windows') { 'lapis-hud.exe' } else { 'lapis-hud' }
    Copy-Item (Join-Path $root "target/release/$exe") (Join-Path $Out "bin/$exe")
    Copy-Item (Join-Path $root 'LICENSE-MIT') $Out
    Copy-Item (Join-Path $root 'LICENSE-APACHE') $Out
    Copy-Item (Join-Path $root 'assets/fonts/OFL.txt') (Join-Path $Out 'licenses/Inter-OFL.txt')

    Write-Host "Staged $Platform tree at ${Out}:"
    Get-ChildItem -Recurse -File $Out | ForEach-Object { Write-Host ('  ' + $_.FullName.Substring($Out.Length + 1)) }
}
finally {
    Pop-Location
}
