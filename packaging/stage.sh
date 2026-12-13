#!/usr/bin/env bash
# Stage the release tree for one platform: stage.sh <windows|linux> [out]
set -euo pipefail

platform="${1:?usage: stage.sh <windows|linux> [out]}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="${2:-$root/target/staging/$platform}"

case "$platform" in windows | linux) ;; *) echo "unknown platform '$platform'" >&2; exit 1 ;; esac
case "$(uname -s)" in
  Linux) host=linux ;;
  MINGW* | MSYS* | CYGWIN*) host=windows ;;
  *) echo "unsupported host $(uname -s)" >&2; exit 1 ;;
esac
if [ "$platform" != "$host" ]; then
  echo "cannot stage '$platform' on a $host host (cross-compiling is out of scope)" >&2
  exit 1
fi

cd "$root"
cargo build --release --locked -p lapis-hud-app --bin lapis-hud

case "$out" in /* | ?:*) ;; *) out="$root/$out" ;; esac
rm -rf "$out"
mkdir -p "$out/bin" "$out/licenses"
if [ "$platform" = windows ]; then exe=lapis-hud.exe; else exe=lapis-hud; fi
cp "target/release/$exe" "$out/bin/$exe"
[ "$platform" = linux ] && chmod 755 "$out/bin/$exe"
cp LICENSE-MIT LICENSE-APACHE "$out/"
cp assets/fonts/OFL.txt "$out/licenses/Inter-OFL.txt"

echo "Staged $platform tree at $out:"
(cd "$out" && find . -type f | sort | sed 's#^\./#  #')
