#!/usr/bin/env bash
# Plays one file of every kind Artosia offers to open, picture and sound, with the programs and
# the plugins of a release and nothing else, and fails when one does not play. No window opens
# and nothing is heard: the sound goes out at no volume.
#
#   tools/check-media.sh <folder with artosia-output.exe and gstreamer>
#
# A computer with a whole GStreamer plays what a release cannot, so the installed one is kept
# out of the way, as `with_gstreamer` in crates/artosia/src/link.rs does for the real programs.
set -euo pipefail

programs="$(cd "${1:?Give the folder of the built programs}" && pwd)"
root="$(cd "$(dirname "$0")/.." && pwd)"
samples="$root/tools/media-check"

# Every ending the program lists has a sample here.
for ending in $(sed -n 's/^pub const \(VIDEO\|AUDIO\)_FILES: .*= &\[\(.*\)\];$/\2/p' "$root/crates/artosia-core/src/import.rs" | tr -d '",'); do
    ls "$samples"/*."$ending" > /dev/null 2>&1 || { echo "tools/media-check has no .$ending file"; exit 1; }
done

native() { if command -v cygpath > /dev/null; then cygpath -m "$1"; else echo "$1"; fi; }
bundle="$programs/gstreamer"
[ -d "$bundle/lib/gstreamer-1.0" ] || { echo "No GStreamer in $programs"; exit 1; }
registry="$(mktemp -d)"
trap 'rm -rf "$registry"' EXIT
files=()
for file in "$samples"/sample*; do files+=("$(native "$file")"); done
program="$programs/artosia-output"
[ -f "$program" ] || program="$program.exe"

env -u GST_PLUGIN_PATH -u GSTREAMER_1_0_ROOT_MSVC_X86_64 \
    PATH="$bundle/bin:/usr/bin:/c/Windows/System32:/c/Windows" \
    GST_PLUGIN_SYSTEM_PATH_1_0="$(native "$bundle/lib/gstreamer-1.0")" GST_PLUGIN_PATH_1_0="" \
    GST_REGISTRY_1_0="$(native "$registry")/registry.bin" \
    "$program" --check-media "${files[@]}" || { echo "A release with these plugins cannot play every file it offers to open."; exit 1; }
