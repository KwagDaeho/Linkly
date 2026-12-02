#!/usr/bin/env bash
# Build the HID helper and place it where Tauri bundles it (externalBin → Contents/MacOS).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"

bash "$ROOT/scripts/fetch-vhid.sh"
cargo build --release --manifest-path "$ROOT/src-tauri/hidd/Cargo.toml"
mkdir -p "$ROOT/src-tauri/binaries"
cp "$ROOT/src-tauri/hidd/target/release/linkly-hidd" "$ROOT/src-tauri/binaries/linkly-hidd-$TRIPLE"
echo "linkly-hidd → src-tauri/binaries/linkly-hidd-$TRIPLE"
