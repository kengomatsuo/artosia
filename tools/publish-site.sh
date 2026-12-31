#!/usr/bin/env bash
# Builds the homepage and deploys it to Cloudflare, which serves it at
# artosia.matsuokengo.com.
#   tools/publish-site.sh
# The version and the files' sizes are read from the newest release, so the page
# never names a version nobody can download. The Mac row appears only when the release
# holds the Mac disk image.
#
# The site is a Cloudflare Worker that only serves files (site/deploy/wrangler.jsonc);
# its custom domain made the DNS record and the certificate. wrangler deploys from the computer this runs
# on, with CLOUDFLARE_API_TOKEN or that computer's own sign-in, under bun: it refuses an older Node.
# SITE_DRY_RUN=1 builds and bundles everything and deploys nothing.
set -euo pipefail
export PATH="$HOME/.local/bin:$PATH"
cd "$(dirname "$0")/.."

repo=kengomatsuo/artosia
read -r tag setup zip < <(gh api "repos/$repo/releases/latest" --jq '[.tag_name,
  (.assets | map(select(.name == "Artosia-setup.exe")) | .[0].size // "-"),
  (.assets | map(select(.name == "Artosia-windows.zip")) | .[0].size // "-")] | join(" ")')
# A file the release lacks reads as "-", so the fields after it keep their places.
[ "${setup:--}" != - ] && [ "${zip:--}" != - ] || { echo "the newest release lacks the setup or the zip" >&2; exit 1; }
# The Linux and Mac files come from the newest release that carries each: a release goes out
# without one when that system's machine could not be reached, and its row must not vanish.
newest_with() {
    gh api "repos/$repo/releases?per_page=30" --jq "[.[] | select((.draft or .prerelease) | not) | select(any(.assets[]; .name == \"$1\"))][0] | [.tag_name, (.assets[] | select(.name == \"$1\") | .size)] | join(\" \")"
}
read -r linux_tag linux < <(newest_with Artosia-linux-x86_64.tar.gz)
read -r mac_tag mac < <(newest_with Artosia-macos-aarch64.dmg) || true
[ -n "${linux:-}" ] || { echo "no release carries the Linux package" >&2; exit 1; }

out=target/site
# The Mac has only python3; Git Bash on the PC has python.
py="$(command -v python || command -v python3)"
# SITE_LANGS=en,id publishes only those languages, for a language whose pictures are not rendered yet.
"$py" -I tools/build-site.py --version "${tag#v}" --setup-bytes "$setup" --zip-bytes "$zip" \
    --linux-bytes "$linux" --linux-version "${linux_tag#v}" \
    $([ -z "${mac:-}" ] || echo "--mac-bytes $mac --mac-version ${mac_tag#v}") --out "$out" ${SITE_LANGS:+--langs "$SITE_LANGS"}

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
cp -R "$out" "$stage/public"
cp site/deploy/wrangler.jsonc site/deploy/package.json "$stage/"
cd "$stage"
bun install --silent
WRANGLER_HIDE_BANNER=true bun --bun node_modules/wrangler/bin/wrangler.js deploy ${SITE_DRY_RUN:+--dry-run}
[ -z "${SITE_DRY_RUN:-}" ] || { echo "Site for ${tag#v} built and bundled; SITE_DRY_RUN deployed nothing."; exit 0; }
echo "Site for ${tag#v} is at https://artosia.matsuokengo.com."
