#!/usr/bin/env bash
# Builds, signs and publishes one release to GitHub, so every installed copy updates itself.
#
#   tools/publish.sh 0.1.1            what changed is read from docs/releases/0.1.1.md
#   tools/publish.sh 0.1.1 "What changed, in a line or two"
#
# Before running: set the version in crates/artosia/Cargo.toml, commit, and be signed in to
# the GitHub CLI (gh auth status). The private signing key is read from the file named by
# ARTOSIA_KEY_FILE, or ~/.artosia-keys/update-signing.key; it is never printed.
#
# With a code-signing certificate on this PC, set ARTOSIA_SIGN_SHA1 to its thumbprint:
# Artosia's own programs and the setup are then signed, so Windows names the publisher.
# The time stamp comes from Certum's server, as its manual gives it, unless
# ARTOSIA_TIMESTAMP_URL names another. Without the thumbprint the release is unsigned,
# as every release before the certificate was.
# The release is uploaded as a draft and published last, so no copy sees half of it.
set -euo pipefail

version="${1:?Give the version, such as 0.1.1}"
# `--finish` in place of the notes takes up a release that stopped as a draft, because the
# session ended or the PC went off, or that went out while the Mac was off: it builds and
# uploads only what the release still lacks.
finish=0
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
if [ "${2:-}" = "--finish" ]; then finish=1; notes=""; else notes="${2:-$(cat "docs/releases/$version.md")}"; fi
# uv's Python, before Windows' stub that only opens the Store.
export PATH="$HOME/.local/bin:$PATH"
python -c '' || { echo "No Python: uv python install 3.12 --default"; exit 1; }
# Everything this release builds goes under the temp folder tools/build-dir.sh names, never the repo.
builds="$(tools/build-dir.sh)"
echo "This release is built in $builds/$version."

key="${ARTOSIA_KEY_FILE:-$USERPROFILE/.artosia-keys/update-signing.key}"
[ -f "$key" ] || { echo "No signing key at $key"; exit 1; }
files="https://github.com/kengomatsuo/artosia/releases/download/v$version"
windows="$builds/$version/windows.md"
body="$builds/$version/release-notes.md"
# The release page: the Windows part, then a line for each other system that built.
write_body() {
    cat "$windows" "$builds/$version/linux.md" "$builds/$version/macos.md" > "$body" 2>/dev/null || true
}
has_asset() {
    gh release view "v$version" --json assets --jq '.assets[].name' | grep -qx "$1"
}
if [ "$finish" = 1 ]; then
    draft="$(gh release view "v$version" --json isDraft --jq .isDraft 2>/dev/null)" || { echo "No release v$version to finish"; exit 1; }
    # A draft made before windows.md existed kept its Windows part alone in release-notes.md.
    [ -f "$windows" ] || cp "$body" "$windows"
    notes="$(sed '1,/^## What is new$/d' "$windows" | sed '1{/^$/d}')"
    echo "Finishing v$version."
else
    draft=true
    grep -q "^version = \"$version\"" crates/artosia/Cargo.toml || { echo "crates/artosia/Cargo.toml is not at $version"; exit 1; }
    # The shared checkout as committed, with nobody's work open in it.
    . "$HOME/.claude/scripts/at-commit.sh"; at_commit HEAD
    # Only the tag is pushed after the build, so another session's push to main meanwhile stops nothing.
    git fetch -q "$(open_url .)" main && git merge-base --is-ancestor HEAD FETCH_HEAD || { echo "Push first: this commit is not on GitHub's main"; exit 1; }
fi

if [ "$finish" = 0 ]; then
    gst="${GSTREAMER_1_0_ROOT_MSVC_X86_64:-C:/Program Files/gstreamer/1.0/msvc_x86_64}"
    export PKG_CONFIG="$gst/bin/pkg-config.exe" PKG_CONFIG_PATH="$gst/lib/pkgconfig"

    # Speech recognition needs CMake and libclang to build. A release without it would take Listen
    # away from every church that updates, so it goes out that way only when asked.
    # shellcheck source=speech-env.sh
    . "$root/tools/speech-env.sh"
    [ "${ARTOSIA_SPEECH:-0}" = "1" ] || [ "${ARTOSIA_NO_SPEECH:-0}" = "1" ] || { echo "Stopped: no speech recognition (ARTOSIA_NO_SPEECH=1 releases without it)."; exit 1; }
    features="artosia-output/video"
    if [ "${ARTOSIA_SPEECH:-0}" = "1" ]; then
        features="$features,artosia/speech"
        echo "This release is built WITH speech recognition."
    else
        echo "This release is built WITHOUT speech recognition."
    fi

    # Signs the given files with the certificate named by ARTOSIA_SIGN_SHA1 and checks each
    # signature; does nothing when no certificate is named. One call for all files, so a card
    # asks for its PIN once (SignTool: Microsoft's page, read 2026-11-12).
    sign() {
        [ -n "${ARTOSIA_SIGN_SHA1:-}" ] || return 0
        local tool
        tool=$(ls "/c/Program Files (x86)/Windows Kits/10/bin/"*/x64/signtool.exe 2>/dev/null | sort -V | tail -1)
        [ -n "$tool" ] || { echo "No signtool.exe: install the Windows SDK's signing tools"; exit 1; }
        "$tool" sign //sha1 "$ARTOSIA_SIGN_SHA1" //fd SHA256 //tr "${ARTOSIA_TIMESTAMP_URL:-http://time.certum.pl}" //td SHA256 \
            //d "Artosia" //du "https://artosia.matsuokengo.com" "$@"
        "$tool" verify //pa "$@"
    }
    if [ -n "${ARTOSIA_SIGN_SHA1:-}" ]; then
        echo "This release is SIGNED."
    else
        echo "This release is UNSIGNED: no certificate is named."
    fi

    # The programs, and a second projector built without video for a computer with no GStreamer.
    cargo build --release -p artosia -p artosia-output -p artosia-stream --features "$features"
    cargo build --release -p artosia-output --target-dir target/plain
    cargo build --release -p artosia-update --bin artosia-release --target-dir target/release-tool

    programs="$builds/$version/programs"
    feed="$builds/$version/feed"
    rm -rf "$builds/$version"
    mkdir -p "$programs"
    cp target/release/artosia.exe target/release/artosia-output.exe target/release/artosia-stream.exe "$programs/"
    cp target/plain/release/artosia-output.exe "$programs/artosia-output-plain.exe"
    # The part of GStreamer the programs need, so video plays on a computer that has none installed.
    python tools/gstreamer-subset.py --copy "$programs/gstreamer"
    # On those plugins and no others: releases went out in which no file with sound would play,
    # because every computer here has a whole GStreamer.
    tools/check-media.sh "$programs"
    # Our own programs are signed before the feed is built, because the feed records each
    # file's hash. GStreamer's files keep whatever signature they came with.
    sign "$programs/artosia.exe" "$programs/artosia-output.exe" "$programs/artosia-stream.exe" "$programs/artosia-output-plain.exe"

    target/release-tool/release/artosia-release.exe build --dir "$programs" --version "$version" --out "$feed" --notes "$notes" --key-file "$key"

    # The same programs in one file, for a computer with no internet.
    zip="$builds/$version/Artosia-windows.zip"
    powershell -NoProfile -Command "Compress-Archive -Path '$(cygpath -w "$programs")\\*' -DestinationPath '$(cygpath -w "$zip")' -Force"

    # The setup: what a person downloads. Windows trusts an unsigned file by how often that
    # exact file was downloaded, so a release carries the last release's setup unchanged and
    # the trust carries over (docs/setup.md). ARTOSIA_NEW_SETUP=1 ships a newly built one,
    # for a release that changed the setup's own code.
    setup="$builds/$version/Artosia-setup.exe"
    cargo build --profile setup -p artosia-setup
    built="target/setup/Artosia-setup.exe"
    if [ -n "${ARTOSIA_SIGN_SHA1:-}" ]; then
        # A signed setup carries its trust in the certificate, so each release ships a fresh one.
        cp "$built" "$setup"
        sign "$setup"
        echo "This release carries a newly built, signed setup."
    elif [ "${ARTOSIA_NEW_SETUP:-0}" = "1" ]; then
        cp "$built" "$setup"
        echo "This release carries a NEW setup file."
    else
        gh release download --pattern Artosia-setup.exe --dir "$builds/$version" || { echo "Stopped: the last release's setup did not download."; exit 1; }
        if cmp -s "$setup" "$built"; then
            echo "The setup is the last release's file, and a new build gives the same bytes."
        else
            echo "The setup is the last release's file. A new build DIFFERS: if the setup's own code"
            echo "changed, run again with ARTOSIA_NEW_SETUP=1; a new file starts from no trust."
        fi
    fi

    # What a person reads first on the release page: the one file to download. The page lists
    # about a hundred files of the self-update around it, and the owner could not tell which one
    # to take (2026-11-11: "there's not even a clear downloadable in the release").
    megabytes=$(( ($(stat -c %s "$zip") + 524288) / 1048576 ))
    setup_megabytes=$(( ($(stat -c %s "$setup") + 1048575) / 1048576 ))
    {
        echo "**Download: [Artosia for Windows]($files/Artosia-setup.exe)** ($setup_megabytes MB)"
        echo
        echo "Open it. It fetches Artosia, adds it to the desktop and the Start menu, and opens it. Windows may warn about an unknown publisher the first time, because the programs are not code-signed. A copy you already have offers this version by itself, so there is nothing to download again."
        echo
        echo "For a computer with no internet: [Artosia-windows.zip]($files/Artosia-windows.zip) (zip, $megabytes MB), to unzip into a folder of your own and open \`artosia.exe\`."
        echo
        echo "Every other file under Assets belongs to the self-update."
        echo
        echo "## What is new"
        echo
        echo "$notes"
    } > "$windows"

    git tag "v$version"
    git push "$(open_url .)" "v$version"
    write_body
    gh release create "v$version" "$setup" "$zip" --draft --title "Artosia $version" --notes-file "$body"
    # About eighty files: a few at a time, so one slow upload does not fail the whole release.
    find "$feed" -type f -print0 | xargs -0 -n 12 gh release upload "v$version" --clobber
fi
printf '%s' "$notes" > "$builds/$version/notes.txt"
# The Linux edition: built in this PC's Debian from this same checkout, which Windows shows it under
# /mnt, into a build folder of Debian's own (docs/linux.md). A --finish may run on a later commit, so
# the programs' code must still be the release's.
linux="$builds/$version/linux"
in_debian() { MSYS_NO_PATHCONV=1 wsl.exe -d Debian --exec bash -lc "$1"; }
seen_there() { cygpath -m "$1" | sed -E 's|^([A-Za-z]):|/mnt/\L\1|'; }
if [ -f "$builds/$version/linux.md" ] && has_asset Artosia-linux-x86_64.tar.gz; then
    echo "The release already carries the Linux edition."
elif ! git diff --quiet "v$version" -- crates assets Cargo.toml Cargo.lock; then
    echo "The Linux edition is NOT built: the checkout's programs have moved on from v$version."
elif in_debian "XDG_RUNTIME_DIR=/run/user/\$(id -u) systemd-run --user --quiet --wait --collect --pipe --slice=heavy.slice \
        --working-directory='$(seen_there "$root")' --setenv=CARGO_TARGET_DIR=\$HOME/.cache/artosia-target --setenv=CARGO_BUILD_JOBS=6 \
        bash -l tools/package-linux.sh $version --out /tmp/builds/artosia/$version/linux --key-file '$(seen_there "$key")' --notes-file '$(seen_there "$builds/$version/notes.txt")'" \
    && rm -rf "$linux" && mkdir -p "$linux" \
    && in_debian "cp -r /tmp/builds/artosia/$version/linux/feed /tmp/builds/artosia/$version/linux/Artosia-linux-x86_64.tar.gz '$(seen_there "$linux")/'"; then
    gh release upload "v$version" "$linux/Artosia-linux-x86_64.tar.gz" --clobber
    find "$linux/feed" -type f -print0 | xargs -0 -n 12 gh release upload "v$version" --clobber
    linux_megabytes=$(( ($(stat -c %s "$linux/Artosia-linux-x86_64.tar.gz") + 524288) / 1048576 ))
    {
        echo
        echo "**Linux (x86_64):** [Artosia-linux-x86_64.tar.gz]($files/Artosia-linux-x86_64.tar.gz) ($linux_megabytes MB). Unpack it in your home folder and open \`artosia\`. The README inside names the packages that video needs."
    } > "$builds/$version/linux.md"
    write_body
    gh release edit "v$version" --notes-file "$body"
    echo "This release carries the Linux edition."
else
    echo "The Linux edition did NOT build: this release carries no Linux files."
fi

# The Mac edition: built on the Mac, reached from Windows over Tailscale (`Host mac` in
# ~/.ssh/config), from the release's tag (docs/macos.md). The Mac makes its update folder too,
# where each file keeps its mode, under a throwaway key; only the list comes back to be signed
# here, so the real key never leaves this PC. When the Mac cannot be reached, or its build
# fails, the release carries no Mac files and says so.
mac="$builds/$version/macos"
# The Mac builds in its own temp folder; $remote is set once the Mac answers, below.
remote=""
# Tailscale drops an ssh link now and then, and one stream of 260 MB rarely got through: the
# Mac packs one archive, cut into 16 MB parts with their SHA-256 sums, and each part comes home
# on its own, checked and tried up to five times, so a dropped link costs one part. The archive
# is made with COPYFILE_DISABLE=1: macOS's tar otherwise adds a ._ file of attributes beside
# every file that has any, and 0.1.31 and 0.1.34 carried those as "default._" assets.
copy_from_mac() {
    local parts="$mac/parts" sum name try
    rm -rf "$parts" && mkdir -p "$parts" || return 1
    ssh -o BatchMode=yes -o ServerAliveInterval=15 mac "cd '$remote' && rm -rf home && mkdir home && COPYFILE_DISABLE=1 tar -cf - feed Artosia-macos-aarch64.dmg | split -b 16m - home/part. && cd home && shasum -a 256 part.* > sums" || return 1
    ssh -o BatchMode=yes mac "cat '$remote/home/sums'" > "$parts/sums" || return 1
    while read -r sum name; do
        for try in 1 2 3 4 5; do
            if scp -q -o BatchMode=yes -o ServerAliveInterval=15 "mac:$remote/home/$name" "$parts/$name" \
                && [ "$(sha256sum "$parts/$name" | cut -d' ' -f1)" = "$sum" ]; then
                continue 2
            fi
            echo "Part $name of the Mac edition came home damaged or not at all (try $try of 5)."
        done
        return 1
    done < "$parts/sums"
    rm -rf "$mac/feed"
    cat "$parts"/part.* | tar -xf - -C "$mac" && rm -rf "$parts"
}
# A finished build of this version on the Mac (its signed list and disk image) is used again
# by a later --finish instead of being built and notarized a second time.
built_on_mac() {
    [ "$finish" = 1 ] && ssh -o BatchMode=yes mac "test -f '$remote/feed/manifest-macos-aarch64.json' && test -f '$remote/Artosia-macos-aarch64.dmg'"
}
# A Mac edition is there when its signed update list is: a disk image alone updates no copy.
if [ -f "$builds/$version/macos.md" ] && has_asset Artosia-macos-aarch64.dmg && has_asset manifest-macos-aarch64.json; then
    echo "The release already carries the Mac edition."
elif ssh -o BatchMode=yes mac true 2>/dev/null; then
    # The Mac's own build folder, from main's tools/build-dir.sh: the tag built below may predate it.
    # GitHub is the remote `github` there; its `origin` is GitLab.
    mac_builds="$(ssh -o BatchMode=yes mac "cd ~/Repositories/artosia && git fetch -q github && git show github/main:tools/build-dir.sh | bash")"
    remote="$mac_builds/$version/macos"
    echo "The Mac builds in $remote."
    # Built every time: a tool left from an older release may lack a command used below.
    cargo build --release -q -p artosia-update --bin artosia-release --target-dir target/release-tool
    rm -rf "$mac" && mkdir -p "$mac"
    reuse=0
    if built_on_mac; then
        reuse=1
        echo "The Mac already holds the $version build; copying it home."
    fi
    if { [ "$reuse" = 1 ] || { ssh -o BatchMode=yes mac "mkdir -p '$mac_builds'" && scp -q "$builds/$version/notes.txt" "mac:$mac_builds/notes-$version.txt" \
        && ssh -o BatchMode=yes mac "export PATH=\$HOME/.cargo/bin:\$(echo \$HOME/.rustup/toolchains/*-aarch64-apple-darwin/bin | tr ' ' ':'):\$HOME/.bun/bin:/opt/homebrew/bin:\$PATH
            cd ~/Repositories/artosia || exit 1
            git diff --quiet HEAD || { echo The clone on the Mac has changes that are not committed: a release is built from what is committed; exit 1; }
            git fetch -q github --tags --force && git checkout -q --detach v$version \
                && git show github/main:tools/package-macos.sh > tools/package-macos.sh \
                && nice -n 19 bash tools/package-macos.sh $version --out '$remote' \
                && cargo build --release -q -p artosia-update --bin artosia-release \
                && rm -f /tmp/artosia-throwaway.key && target/release/artosia-release keygen /tmp/artosia-throwaway.key >/dev/null \
                && rm -rf '$remote/feed' \
                && target/release/artosia-release build --dir '$remote/Artosia.app/Contents' --version $version --platform macos-aarch64 --out '$remote/feed' --notes-file '$mac_builds/notes-$version.txt' --key-file /tmp/artosia-throwaway.key
            built=\$?; rm -f /tmp/artosia-throwaway.key; git checkout -q -- tools/package-macos.sh; git checkout -q main && git merge -q --ff-only github/main; exit \$built"; }; } \
        && copy_from_mac \
        && target/release-tool/release/artosia-release.exe sign --dir "$mac/feed" --platform macos-aarch64 --key-file "$key"; then
        gh release upload "v$version" "$mac/Artosia-macos-aarch64.dmg" --clobber
        find "$mac/feed" -type f ! -name '._*' -print0 | xargs -0 -n 12 gh release upload "v$version" --clobber
        # A ._ file uploaded by an older run shows on GitHub as "default._<name>": none belongs.
        gh release view "v$version" --json assets --jq '.assets[].name | select(startswith("default._"))' | while read -r junk; do
            gh release delete-asset "v$version" "$junk" -y
        done
        mac_megabytes=$(( ($(stat -c %s "$mac/Artosia-macos-aarch64.dmg") + 524288) / 1048576 ))
        {
            echo
            echo "**Mac (Apple silicon):** [Artosia-macos-aarch64.dmg]($files/Artosia-macos-aarch64.dmg) ($mac_megabytes MB). Drag Artosia to Applications. It is signed with a Developer ID and notarized by Apple."
        } > "$builds/$version/macos.md"
        write_body
        gh release edit "v$version" --notes-file "$body"
        echo "This release carries the Mac edition."
    else
        echo "The Mac edition did NOT build: this release carries no Mac files."
    fi
else
    echo "The Mac cannot be reached over ssh: this release carries no Mac files."
fi

# A release already out may have newer ones after it, so only a draft is made the latest.
if [ "$draft" = "true" ]; then
    gh release edit "v$version" --draft=false --latest
    echo "Published v$version."
fi
# The homepage names the newest version and its size.
tools/publish-site.sh
