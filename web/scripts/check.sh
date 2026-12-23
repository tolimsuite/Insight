#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

bun install --frozen-lockfile
bun run version:check
bun run typecheck
bun run test
bun run build:api-client
bun run build:apps

snapshot_dir="$(mktemp -d)"
trap 'rm -rf "$snapshot_dir"' EXIT
cp -R packages/api-client/src "$snapshot_dir/src"
cp -R packages/api-client/entry "$snapshot_dir/entry"

bun run openapi:generate
diff -qr "$snapshot_dir/src" packages/api-client/src
diff -qr "$snapshot_dir/entry" packages/api-client/entry

echo "Web verification passed."
