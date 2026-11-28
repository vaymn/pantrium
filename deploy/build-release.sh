#!/usr/bin/env bash
# Builds a release archive: binaries, built frontend and deployment files.
# Build on the same Debian release as the LXC container (glibc compatibility).
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(git describe --tags --always --dirty)
# Honour a shared target dir (e.g. git worktrees pointing at one build cache).
target=$(realpath -m "${CARGO_TARGET_DIR:-target}")
out="$target/pantrium-$version"

cargo build --release -p pantrium-server -p pantrium-mcp
(cd frontend && npm ci && npm run build)

rm -rf "$out" && mkdir -p "$out/bin"
cp "$target/release/pantrium-server" "$target/release/pantrium-mcp" "$out/bin/"
cp -r frontend/dist "$out/static"
cp -r deploy "$out/deploy"
echo "$version" > "$out/VERSION"
tar -czf "$out.tar.gz" -C "$target" "pantrium-$version"
echo "$out.tar.gz"
