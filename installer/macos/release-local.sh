#!/bin/bash
# Builds, signs, notarizes and staples the Clickity disk image on this Mac.
# Output: target/release-local/Clickity-<version>.dmg
#
# Environment:
#   CLICKITY_BUNDLE_ID       Bundle identifier. Use the same value for every build,
#                            or macOS asks for Input Monitoring again.
#   CLICKITY_NOTARY_PROFILE  Keychain profile from `xcrun notarytool store-credentials`.
#   CLICKITY_SIGN_IDENTITY   Optional. SHA-1 hash or name of the Developer ID Application
#                            identity. Default: the only such identity in the keychain.
#   CLICKITY_VERSION         Optional. Default: the version in Cargo.toml.
set -euo pipefail

die() {
  echo "error: $*" >&2
  exit 1
}

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HERE="$ROOT/installer/macos"
TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)

BUNDLE_ID="${CLICKITY_BUNDLE_ID:-}"
[ -n "$BUNDLE_ID" ] || die "CLICKITY_BUNDLE_ID is not set"
[[ "$BUNDLE_ID" =~ ^[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$ ]] || die "CLICKITY_BUNDLE_ID is not a reverse-DNS identifier"

PROFILE="${CLICKITY_NOTARY_PROFILE:-}"
[ -n "$PROFILE" ] || die "CLICKITY_NOTARY_PROFILE is not set"
xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null 2>&1 ||
  die "notarytool cannot use the keychain profile in CLICKITY_NOTARY_PROFILE"

identities="$(security find-identity -v -p codesigning | grep '"Developer ID Application: ' || true)"
IDENTITY="${CLICKITY_SIGN_IDENTITY:-}"
if [ -z "$IDENTITY" ]; then
  count="$(printf '%s' "$identities" | grep -c . || true)"
  [ "$count" -gt 0 ] || die "the keychain has no valid Developer ID Application identity"
  [ "$count" -eq 1 ] || die "the keychain has $count Developer ID Application identities. Set CLICKITY_SIGN_IDENTITY to 1 of them"
  IDENTITY="$(printf '%s' "$identities" | awk '{print $2}')"
else
  printf '%s' "$identities" | grep -qF -- "$IDENTITY" ||
    die "CLICKITY_SIGN_IDENTITY does not match a valid Developer ID Application identity"
fi

installed="$(rustup target list --installed)"
for target in "${TARGETS[@]}"; do
  grep -qx "$target" <<<"$installed" || die "the Rust target $target is missing; run: rustup target add $target"
done

VERSION="${CLICKITY_VERSION:-$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -n 1)}"
[[ "$VERSION" =~ ^[0-9]+(\.[0-9]+){0,2}$ ]] || die "the version '$VERSION' is not 1 to 3 numbers"

# LSMinimumSystemVersion in Info.plist is 26.0.
export MACOSX_DEPLOYMENT_TARGET=26.0
cargo test --locked --manifest-path "$ROOT/Cargo.toml"
for target in "${TARGETS[@]}"; do
  cargo build --locked --release --target "$target" --manifest-path "$ROOT/Cargo.toml"
done

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
APP="$STAGE/dmg/Clickity.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create \
  "$ROOT/target/aarch64-apple-darwin/release/clickity" \
  "$ROOT/target/x86_64-apple-darwin/release/clickity" \
  -output "$APP/Contents/MacOS/Clickity"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@BUNDLE_ID@/$BUNDLE_ID/g" "$HERE/Info.plist" >"$APP/Contents/Info.plist"
plutil -lint -s "$APP/Contents/Info.plist"
cp "$ROOT/assets/clickity-icon.icns" "$APP/Contents/Resources/Clickity.icns"

# Hardened Runtime without entitlements. A listen-only event tap and audio
# output need none.
codesign --force --options runtime --timestamp --sign "$IDENTITY" "$APP"
codesign --verify --strict "$APP"

OUT_DIR="$ROOT/target/release-local"
OUT="$OUT_DIR/Clickity-$VERSION.dmg"
mkdir -p "$OUT_DIR"
ln -s /Applications "$STAGE/dmg/Applications"
hdiutil create -quiet -volname Clickity -srcfolder "$STAGE/dmg" -ov -format UDZO "$OUT"
codesign --force --timestamp --sign "$IDENTITY" "$OUT"

result="$(xcrun notarytool submit "$OUT" --keychain-profile "$PROFILE" --wait --output-format json)"
status="$(plutil -extract status raw - <<<"$result" 2>/dev/null || echo unknown)"
if [ "$status" != Accepted ]; then
  id="$(plutil -extract id raw - <<<"$result" 2>/dev/null || true)"
  [ -n "$id" ] && xcrun notarytool log "$id" --keychain-profile "$PROFILE" >&2
  die "notarization status: $status"
fi
xcrun stapler staple -q "$OUT"
xcrun stapler validate -q "$OUT"
spctl --assess --type open --context context:primary-signature "$OUT"

MOUNT="$STAGE/mount"
mkdir -p "$MOUNT"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$MOUNT" "$OUT"
spctl --assess --type execute "$MOUNT/Clickity.app" || {
  hdiutil detach -quiet "$MOUNT"
  die "Gatekeeper rejects Clickity.app"
}
hdiutil detach -quiet "$MOUNT"

echo "Built, notarized and stapled $OUT"
