#!/usr/bin/env bash
# Puts the phones' relay online at live.artosia.matsuokengo.com (docs/remote.md, "Without the same
# Wi-Fi"). Run on the release PC after the phone page or relay/src changed:
#   tools/publish-relay.sh
# The page is written from this checkout, so it must match the Artosia that churches run.
# wrangler uses this PC's own Cloudflare sign-in (`wrangler login`) or CLOUDFLARE_API_TOKEN, and
# runs under bun because it refuses the PC's older Node.
# RELAY_DRY_RUN=1 bundles everything and deploys nothing.
set -euo pipefail
cd "$(dirname "$0")/.."

rm -rf relay/public
cargo run -q -p artosia-remote --example page -- relay/public

cd relay
bun install --silent --frozen-lockfile
WRANGLER_HIDE_BANNER=true bun --bun node_modules/wrangler/bin/wrangler.js deploy ${RELAY_DRY_RUN:+--dry-run}
