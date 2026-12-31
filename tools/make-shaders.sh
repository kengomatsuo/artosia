#!/usr/bin/env bash
# Compiles every shader Artosia draws with, so none is compiled while it runs (Windows).
#   tools/make-shaders.sh            after a change to a shader, or to Rune or wgpu
#   tools/make-shaders.sh --check    only says which are missing, and fails when any is
# Each program draws all its scenes and leaves the text of a shader it does not have.
set -euo pipefail
cd "$(dirname "$0")/.."
folder="$PWD/target/shaders"
rm -rf "$PWD/target/shaders" && mkdir -p "$folder" "$PWD/target/shaders-pictures"
[ "${1:-}" = "--check" ] || { find crates/artosia-warp/shaders -name '*.dxbc' -delete; printf 'static TABLE: &[(&str, &[u8])] = &[];\n' > crates/artosia-warp/shaders/table.rs; }
cargo build -q -p artosia -p artosia-output
export ARTOSIA_KEEP_SHADERS
ARTOSIA_KEEP_SHADERS="$(cygpath -m "$folder" 2>/dev/null || echo "$folder")"
scenes=$(target/debug/artosia --list-scenes | tr -s ' \r\n' ' ')
# shellcheck disable=SC2086
printf '%s\n' $scenes | xargs -P 4 -I{} sh -c 'target/debug/artosia --practice --scene "$1" --snap "target/shaders-pictures/$1.png" >/dev/null 2>&1 || echo "failed: $1"' _ {}
shown=$(target/debug/artosia-output --list-scenes 2>/dev/null | tr -s ' \r\n' ' ')
# shellcheck disable=SC2086
printf '%s\n' $shown | xargs -P 4 -I{} sh -c 'target/debug/artosia-output --window audience --scene "$1" --snap "target/shaders-pictures/out-$1.png" --size 640x360 --scale 1 >/dev/null 2>&1 || true' _ {}
if [ "${1:-}" = "--check" ]; then
  cargo test -q -p artosia-warp no_shader_of_ours
  missing=$(find "$folder" -name '*.hlsl' | wc -l)
  echo "$missing shaders would be compiled while Artosia runs"
  [ "$missing" -eq 0 ]
else
  cargo run -q --release -p artosia-warp --example shaders -- "$ARTOSIA_KEEP_SHADERS"
fi
