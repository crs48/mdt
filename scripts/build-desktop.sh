#!/usr/bin/env bash
# Run from the checkout root, using the native toolchain on each Actions runner.
set -euo pipefail

[[ "$MDT_VERSION" =~ ^0\.[0-9]+\.[0-9]+$ ]] || { echo 'Expected a 0.x.x desktop version' >&2; exit 1; }
mkdir -p release-assets
asset() {
  node -p "'release-assets/' + require('./apps/landing/src/data/downloads.json').$1"
}

build() {
  pnpm tauri build --ci --config apps/desktop/src-tauri/tauri.conf.json \
    --config "{\"version\":\"$MDT_VERSION\"}" "$@" -- --locked
}

case "$RUNNER_OS" in
  macOS)
    build --target universal-apple-darwin --bundles app
    app=target/universal-apple-darwin/release/bundle/macos/MDT.app
    codesign --force --deep --sign - "$app"
    archive=$(asset mac)
    ditto -c -k --keepParent "$app" "$archive"
    python3 apps/landing/scripts/check-preview.py "$archive"
    ;;
  Windows)
    build --bundles nsis
    cp target/release/bundle/nsis/*-setup.exe "$(asset windows)"
    ;;
  Linux)
    export APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=true
    build --bundles deb,appimage
    cp target/release/bundle/appimage/*.AppImage "$(asset linux)"
    cp target/release/bundle/deb/*.deb "$(asset deb)"
    dpkg-deb --info "$(asset deb)"
    test "$(dpkg-deb --field "$(asset deb)" Architecture)" = amd64
    test "$(dpkg-deb --field "$(asset deb)" Version)" = "$MDT_VERSION"
    ;;
  *) echo "Unsupported runner $RUNNER_OS" >&2; exit 1 ;;
esac
