#!/usr/bin/env bash
# Fetch the Karabiner-DriverKit-VirtualHIDDevice client headers the HID helper builds against.
# The client protocol must match the installed driver (v8.x → protocol 7).
set -euo pipefail

TAG="${VHID_TAG:-v8.9.0}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/src-tauri/hidd/third_party/vhid"

if [[ -f "$DEST/.tag" && "$(cat "$DEST/.tag")" == "$TAG" ]]; then
  echo "vhid $TAG already present"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
git -c advice.detachedHead=false clone -q --depth 1 --branch "$TAG" \
  https://github.com/pqrs-org/Karabiner-DriverKit-VirtualHIDDevice.git "$TMP/repo"

rm -rf "$DEST"
mkdir -p "$DEST"
cp -R "$TMP/repo/include" "$DEST/include"
cp -R "$TMP/repo/vendor/vendor/include" "$DEST/vendor-include"
cp "$TMP/repo/LICENSE.md" "$DEST/LICENSE.md"
echo "$TAG" > "$DEST/.tag"
echo "vhid $TAG → $DEST"
