#!/usr/bin/env bash
# Puts the phones' relay online at live.artosia.matsuokengo.com (docs/remote.md, "Without the same
# Wi-Fi"). Run on the release PC after the phone page or relay/src changed:
#   tools/publish-relay.sh
# The page is written from this checkout, so it must match the Artosia that churches run.
# wrangler runs on the Mac with its own sign-in or CLOUDFLARE_API_TOKEN, as in tools/publish-site.sh.
# RELAY_DRY_RUN=1 bundles everything and deploys nothing.
set -euo pipefail
cd "$(dirname "$0")/.."

rm -rf relay/public
cargo run -q -p artosia-remote --example page -- relay/public

# The PC's Debian reaches the Mac; Git Bash does where its own ssh knows the host.
mac() { if ssh -n -o BatchMode=yes -o ConnectTimeout=8 mac true 2> /dev/null; then ssh -o BatchMode=yes mac "$1"; else MSYS_NO_PATHCONV=1 wsl.exe -d Debian --exec bash -lc "ssh -o BatchMode=yes mac $(printf '%q' "$1")"; fi; }

tar -C relay -czf - src public wrangler.jsonc package.json bun.lock | base64 -w0 > target/relay.b64
mac 'rm -rf ~/artosia-relay && mkdir -p ~/artosia-relay && base64 -d | tar -xzf - -C ~/artosia-relay' < target/relay.b64
rm target/relay.b64
mac 'set -eo pipefail
export PATH=$HOME/.bun/bin:/opt/homebrew/bin:$PATH
env_file=$HOME/Repositories/artosia/.env
if [ -z "${CLOUDFLARE_API_TOKEN:-}" ] && [ -f "$env_file" ]; then set -a; . "$env_file"; set +a; fi
cd ~/artosia-relay && bun install --silent --frozen-lockfile && bunx --no-install wrangler deploy '"${RELAY_DRY_RUN:+--dry-run}"' 2>&1 | tail -12'
