#!/usr/bin/env bash
# Exercise publisher decisions using local files and mock commands on Linux.
set -euo pipefail
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
export MDT_VERSION=0.1.99 GITHUB_REPOSITORY=example/test GITHUB_SHA=fixture GITHUB_RUN_ID=123
export GITHUB_OUTPUT="$fixture/output"
mkdir -p "$fixture/apps/landing/src/data" "$fixture/release-assets"
cp apps/landing/src/data/downloads.json "$fixture/apps/landing/src/data/"
cp scripts/publish-desktop.sh "$fixture/"
cd "$fixture"
printf '%s\n' '> [!WARNING]' '## Breaking changes' '- Export a backup before upgrading.' > release-notes.md
for file in $(jq -r '.[]' apps/landing/src/data/downloads.json); do
  echo "$file" > "release-assets/$file"
done

gh() {
  case "$1 $2" in
    'api '*) echo "${HEAD_OVERRIDE:-fixture}" ;;
    'release view') cat release.json 2>/dev/null ;;
    'release create')
      while [[ "$1" != --notes ]]; do shift; done
      jq -n --arg body "$2" '{body:$body,isDraft:false,targetCommitish:"fixture"}' > release.json ;;
    'release download') test -f SHA256SUMS.txt ;;
    *) return 2 ;;
  esac
}
curl() {
  while [[ "$1" != -o ]]; do shift; done
  cp "$fixture/release-assets/$(basename "$2")" "$2"
}
export -f gh curl
export fixture
if MDT_RELEASE_MODE=unsupported bash publish-desktop.sh; then exit 1; fi
MDT_RELEASE_MODE=preview HEAD_OVERRIDE=newer bash publish-desktop.sh
test ! -e release-assets/release.json
for mode in preview signed; do
  rm -f release-assets/release.json
  MDT_RELEASE_MODE=$mode bash publish-desktop.sh
  grep -Fxq 'current=true' "$GITHUB_OUTPUT"
  grep -Fq 'Export a backup before upgrading.' release-assets/release.json
  grep -Fq '<!-- mdt-run:123 -->' release-assets/release.json
  if [[ "$mode" == preview ]]; then
    grep -Fq 'installer is unsigned' release-assets/release.json
  else
    grep -Fq 'verified publisher signature' release-assets/release.json
  fi
  MDT_RELEASE_MODE=$mode bash publish-desktop.sh
done
# A preview retry on an existing signed tag must fail before updating the site.
if MDT_RELEASE_MODE=preview bash publish-desktop.sh; then exit 1; fi
# A different run cannot silently reuse the same version.
if MDT_RELEASE_MODE=signed GITHUB_RUN_ID=999 bash publish-desktop.sh; then exit 1; fi
