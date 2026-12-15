#!/usr/bin/env bash
set -euo pipefail

[[ "$MDT_VERSION" =~ ^0\.[0-9]+\.[0-9]+$ ]] || { echo 'Expected a 0.x.x desktop version' >&2; exit 1; }
case "${MDT_RELEASE_MODE:?Missing release mode}" in
  signed)
    mac_note='Developer ID signed and notarized by Apple.'
    windows_note='The installer has a verified publisher signature and timestamp.'
    ;;
  preview)
    mac_note='Ad-hoc signed and not notarized by Apple.'
    windows_note='The installer is unsigned.'
    ;;
  *) echo 'Invalid release mode' >&2; exit 1 ;;
esac
tag="v$MDT_VERSION"
header="Built from $GITHUB_SHA on main in $MDT_RELEASE_MODE mode."
marker="<!-- mdt-run:$GITHUB_RUN_ID -->"
[[ -s release-notes.md ]] || { echo 'Missing release notes' >&2; exit 1; }
title="MDT $MDT_VERSION · Desktop preview"
if grep -Fqx '> [!WARNING]' release-notes.md; then
  title="$title · Breaking changes"
fi
files=()
while IFS= read -r file; do
  files+=("$file")
done < <(jq -r '.mac,.windows,.linux,.deb' apps/landing/src/data/downloads.json)
# An unrelated push during packaging is harmless. Never publish over a
# newer desktop change or a rewritten main branch.
head_sha=$(gh api "repos/$GITHUB_REPOSITORY/commits/main" --jq .sha)
if [[ "$head_sha" != "$GITHUB_SHA" ]]; then
  if ! git cat-file -e "$head_sha^{commit}" 2>/dev/null; then
    git fetch --no-tags origin "$head_sha"
  fi
  changed=$(node scripts/desktop-inputs.mjs "$GITHUB_SHA" "$head_sha")
  if [[ "$changed" != false ]] || ! git merge-base --is-ancestor "$GITHUB_SHA" "$head_sha"; then
    echo "Skipping superseded commit $GITHUB_SHA"
    exit 0
  fi
fi

# A retried draft must not take Latest back from a newer version, even
# when both builds used the same sources (for example a signed rebuild).
if [[ "${GITHUB_RUN_ATTEMPT:-1}" != 1 ]]; then
  latest=$(gh api --paginate "repos/$GITHUB_REPOSITORY/releases?per_page=100" |
    jq -sr 'add[] | select(.draft == false and .prerelease == false) |
      .tag_name | select(test("^v0[.][0-9]+[.][0-9]+$"))' |
    sort -V | tail -1)
  if [[ -n "$latest" && "$latest" != "$tag" && $(printf '%s\n' "$latest" "$tag" | sort -V | tail -1) == "$latest" ]]; then
    echo "Skipping $tag because $latest is already published"
    exit 0
  fi
fi

cd release-assets
[[ ${#files[@]} == 4 ]]
for file in "${files[@]}"; do
  [[ "$file" =~ ^MDT-[a-zA-Z0-9_.-]+$ && -s "$file" ]] || { echo "Missing or invalid asset: $file" >&2; exit 1; }
done
sha256sum "${files[@]}" > SHA256SUMS.txt

# gh uploads all assets to a draft before publishing. Re-running a completed
# job verifies the original release without replacing any published files.
if gh release view "$tag" --json isDraft,targetCommitish,body > existing.json; then
  # A rerun retains its version even after the signing setting changes.
  # Never publish a signed label over an earlier preview (or vice versa).
  if ! jq -e --arg sha "$GITHUB_SHA" --arg header "$header" --arg marker "$marker" \
    '.targetCommitish == $sha and (.body | split("\n")[:2] | map(rtrimstr("\r"))) == [$header, $marker]' existing.json >/dev/null; then
    echo 'Release tag belongs to a different build. Check its commit, run and signing mode.' >&2
    exit 1
  fi
  if jq -e '.isDraft' existing.json >/dev/null; then
    gh release upload "$tag" --clobber "${files[@]}" SHA256SUMS.txt
    gh release edit "$tag" --draft=false --latest
  else
    gh release download "$tag" --pattern SHA256SUMS.txt --clobber
  fi
else
  gh release create "$tag" --target "$GITHUB_SHA" --latest \
    --title "$title" \
    --notes "$header
$marker

$(cat ../release-notes.md)

## Installation

- macOS (Apple silicon and Intel) — unzip MDT.app. $mac_note
- Windows x64 — run the EXE installer. $windows_note
- Linux x86_64 — mark the AppImage executable before running it, or install the .deb on Debian or Ubuntu.

Keep a backup of your library. SHA256SUMS.txt contains the SHA-256 digest for each file.
To verify the GitHub build provenance, run gh attestation verify FILE --repo $GITHUB_REPOSITORY --signer-workflow $GITHUB_REPOSITORY/.github/workflows/pages.yml --source-ref refs/heads/main --source-digest $GITHUB_SHA." \
    "${files[@]}" SHA256SUMS.txt
fi

# Exercise the same unauthenticated URLs visitors receive, including redirects.
url="https://github.com/$GITHUB_REPOSITORY/releases/latest/download"
mkdir -p public
for attempt in {1..12}; do
  echo "Verifying latest checksums (attempt $attempt)"
  if curl -fsSL --max-time 30 "$url/SHA256SUMS.txt" -o public/SHA256SUMS.txt &&
     cmp -s SHA256SUMS.txt public/SHA256SUMS.txt; then
    break
  fi
  sleep 10
done
cmp SHA256SUMS.txt public/SHA256SUMS.txt
cd public
for file in "${files[@]}"; do
  curl -fsSL --retry 3 --max-time 180 "$url/$file" -o "$file"
done
sha256sum --check --strict SHA256SUMS.txt
echo 'current=true' >> "$GITHUB_OUTPUT"
