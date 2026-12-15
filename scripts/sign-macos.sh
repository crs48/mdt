#!/bin/bash
# Use only on an ephemeral macOS runner. The unsigned build is already complete.
set -euo pipefail
umask 077

: "${APPLE_CERTIFICATE:?Missing Developer ID Application certificate}"
: "${APPLE_CERTIFICATE_PASSWORD:?Missing certificate password}"
: "${APPLE_SIGNING_IDENTITY:?Missing signing identity}"
: "${APPLE_API_KEY:?Missing App Store Connect key ID}"
: "${APPLE_API_ISSUER:?Missing App Store Connect issuer}"
: "${APPLE_API_KEY_BASE64:?Missing App Store Connect key}"
app=${1:?Expected path to MDT.app}
[[ "$APPLE_SIGNING_IDENTITY" == "Developer ID Application: "* ]]
[[ -d "$app" && ! -L "$app" && "$app" == */MDT.app ]]
[[ "$(uname -s)" == Darwin ]]
entitlements="$(dirname "$0")/../apps/desktop/src-tauri/Entitlements.plist"
work=$(mktemp -d)
keychain="$work/signing.keychain-db"
cleanup() {
  security delete-keychain "$keychain" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT

printf '%s' "$APPLE_CERTIFICATE" | base64 -D > "$work/developer.p12"
printf '%s' "$APPLE_API_KEY_BASE64" | base64 -D > "$work/AuthKey.p8"
unset APPLE_CERTIFICATE APPLE_API_KEY_BASE64
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 3600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$work/developer.p12" -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
unset APPLE_CERTIFICATE_PASSWORD
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
unset password
security list-keychains -d user -s "$keychain"

codesign --force --options runtime --timestamp --entitlements "$entitlements" \
  --keychain "$keychain" --sign "$APPLE_SIGNING_IDENTITY" "$app"
codesign --verify --deep --strict --verbose=2 "$app"
codesign -dv --verbose=4 "$app" 2>&1 | grep -F -x "Authority=$APPLE_SIGNING_IDENTITY"
# Verify the exact camera and audio permissions on every architecture before submission.
plutil -convert xml1 -o "$work/expected.plist" "$entitlements"
architectures=$(lipo -archs "$app/Contents/MacOS/mdt-app")
for arch in $architectures; do
  codesign --display --arch "$arch" --xml --entitlements - "$app" | plutil -convert xml1 -o "$work/signed.plist" -
  diff -u "$work/expected.plist" "$work/signed.plist"
done
ditto -c -k --keepParent "$app" "$work/submit.zip"
xcrun notarytool submit "$work/submit.zip" --wait --timeout 30m \
  --key "$work/AuthKey.p8" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" \
  --output-format json > "$work/notary.json"
[[ "$(plutil -extract status raw "$work/notary.json")" == Accepted ]]
xcrun stapler staple "$app"
xcrun stapler validate "$app"
codesign --verify --deep --strict "$app"
spctl --assess --type execute --verbose=2 "$app"

mkdir signed-macos
archive="MDT-macos-$(uname -m).zip"
ditto -c -k --keepParent "$app" "signed-macos/$archive"
(cd signed-macos && shasum -a 256 "$archive" > "$archive.sha256")
