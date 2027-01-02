#!/usr/bin/env bash
# Runs a script where the login keychain is open:
#
#   tools/macos/in-login-session.sh <script> [arguments]
#
# A shell that came in over SSH cannot use the keychain: `codesign` ends with
# errSecInternalComponent and `notarytool` with keychainLocked (both read on 2026-11-13), and
# opening it would take the Mac's password, which is typed by nobody but its owner. The session
# of the person who is signed in has it open, so launchd runs the script there, with no window,
# and this shell waits for it. macOS lets such a job read no external drive, so the script's
# folder is copied to the temporary folder first, and the arguments are absolute paths outside
# such a drive. Run from a Terminal of that session, the script runs here.
set -euo pipefail

script="${1:?Give the script}"; shift
if security show-keychain-info "$HOME/Library/Keychains/login.keychain-db" > /dev/null 2>&1; then
    exec bash "$script" "$@"
fi

pgrep -x loginwindow > /dev/null || { echo "Nobody is signed in at this Mac, so its keychain is closed."; exit 1; }
work="$(mktemp -d "${TMPDIR:-/tmp}/artosia-login.XXXXXX")"
run="$work/run.sh"
cp -R "$(dirname "$script")" "$work/scripts"; script="$work/scripts/$(basename "$script")"
{
    echo '#!/bin/bash'
    printf 'cd %q\n' "$work"
    printf 'export PATH=%q\n' "$PATH"
    for name in ARTOSIA_MAC_IDENTITY ARTOSIA_NOTARY_PROFILE; do
        [ -n "${!name:-}" ] && printf 'export %s=%q\n' "$name" "${!name}"
    done
    printf 'bash %q' "$script"; printf ' %q' "$@"; printf ' > %q 2>&1\n' "$work/log"
    printf 'echo $? > %q\n' "$work/done"
} > "$run"
# The job writes the exit code into this pipe, and the read below ends with it.
mkfifo "$work/done"; exec 3<>"$work/done"
label="com.artosia.signing.$$"; job="$work/$label.plist"
plutil -create xml1 "$job"
plutil -insert Label -string "$label" "$job"
plutil -insert RunAtLoad -bool true "$job"
plutil -insert ProgramArguments -json '["/bin/bash"]' "$job"
plutil -insert ProgramArguments.1 -string "$run" "$job"
launchctl bootstrap "gui/$(id -u)" "$job"
trap 'launchctl bootout "gui/$(id -u)/$label" 2> /dev/null || true' EXIT
read -r -t 6000 code <&3 || { echo "The signing did not finish in 100 minutes."; cat "$work/log" 2>/dev/null | tail -20; exit 1; }
cat "$work/log"
rm -rf "$work"
exit "$code"
