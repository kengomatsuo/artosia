#!/usr/bin/env bash
# Runs a script where the login keychain is open:
#
#   tools/macos/in-login-session.sh <script> [arguments]
#
# A shell that came in over SSH cannot use the keychain: `codesign` ends with
# errSecInternalComponent and `notarytool` with keychainLocked (both read on 2026-11-13), and
# opening it would take the Mac's password, which is typed by nobody but its owner. The login
# session of the person who is signed in has it open, so launchd runs the script there as a
# job, with no window, and this shell waits for it. macOS lets such a job read no external
# drive, so the script's folder is copied to the temporary folder first, and the arguments are
# absolute paths outside such a drive. Run inside that session, the script runs here.
set -euo pipefail

script="${1:?Give the script}"; shift
if security show-keychain-info "$HOME/Library/Keychains/login.keychain-db" > /dev/null 2>&1; then
    exec bash "$script" "$@"
fi

pgrep -x loginwindow > /dev/null || { echo "Nobody is signed in at this Mac, so its keychain is closed."; exit 1; }
work="$(mktemp -d "${TMPDIR:-/tmp}/artosia-login.XXXXXX")"
run="$work/run.sh"; job="app.artosia.signing.$$"
trap 'launchctl bootout "gui/$UID/$job" 2>/dev/null; rm -rf "$work"' EXIT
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
plutil -create xml1 "$work/job.plist"
plutil -insert Label -string "$job" "$work/job.plist"
plutil -insert ProgramArguments -json "[\"/bin/bash\", \"$run\"]" "$work/job.plist"
plutil -insert RunAtLoad -bool true "$work/job.plist"
launchctl bootstrap "gui/$UID" "$work/job.plist"
read -r -t 6000 code <&3 || { echo "The signing did not finish in 100 minutes."; cat "$work/log" 2>/dev/null | tail -20; exit 1; }
cat "$work/log"
exit "$code"
