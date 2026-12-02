#!/usr/bin/env bash
# Downloads the pinned Linux Ludusavi build into .tools/ (used for the cross-platform fixture
# round-trip in CI) and verifies SHA-256 (trust-on-first-use hash, see fetch-tools.ps1).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)/.tools"
mkdir -p "$root"
archive="$root/ludusavi-v0.31.0-linux.tar.gz"
[ -f "$archive" ] || curl -fsSL -o "$archive" https://github.com/mtkennerly/ludusavi/releases/download/v0.31.0/ludusavi-v0.31.0-linux.tar.gz
echo "7322ff45d41eae7ae064a80d8c9ecccc5b8fb6fc090a603a66369cd4b054068d  $archive" | sha256sum -c -
tar -xzf "$archive" -C "$root"
echo "ludusavi: $root/ludusavi"
