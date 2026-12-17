# Discover

Open **Discover** in the sidebar. Pick a source, tune the feed and compare **For you** with **Latest**. The local pilot opens on **My X likes**. Choose **Try my topics** for a preview based on your private imports. **Apply** saves five suggested topics. **Discard** forgets the preview.

## Where the results come from

| Source | Coverage | What leaves the device |
| --- | --- | --- |
| Public on device | The public MDT catalog, including posts replicated from peers | Nothing on refresh. Opening the original uses the regular reader. |
| MDT tracker | Recent or phrase-matched signed documents from the configured public index | Only explicit reads send the phrase, cursor and page size to the displayed tracker. The operator can see connection metadata. |
| Community Archive | A 30-day window, an @handle timeline, a phrase or an @handle and phrase | A cache miss or manual refresh sends the query or date window, pagination and a personal credential to the Archive API. Local hits use no API requests. |
| My X posts | Private X imports signed by this profile | Local only. Requires an import. |
| My X likes | An optional test sample prepared from the ZIP, up to 2,000 texts | Local only. The export lacks reliable writer attribution. |

MDT tracker previews stay in memory. Community Archive results use a private local cache. Both render as text. No automatic media downloads, publication, seeding, follow lookups or sending past searches to a new source. Search results can be incomplete. An MDT signature authenticates a signing key. Community Archive supplies external records with separate IDs. Its authors do not sign MDT documents. Unknown X follow relationships stay unknown.

**Around you** uses public replies, quotes and reposts where both ends are present in the loaded sample. **People** requires positive matches from two separate conversations. **Surprise me** shuffles eligible results and prioritizes neutral scores. **Latest** ignores boosts and includes followed writers and your own posts. The regular Home timeline is unchanged.

## Community Archive on this device

Use an empty search for recent posts, `@handle` for a timeline, words for full-text search, or `@handle words` to narrow a search. The Community shortcut opens the recent page once. Changing sources, re-ranking, and revealing more already loaded results use no Archive requests.

**Saved on device** means MDT fetched and cached the page. **From device** means it read the files without contacting the Archive. Matching pages, including continuations and empty results, can be reused for 24 hours from the original fetch. **Refresh from Archive** requests the first page of the submitted search again. A successful refresh replaces that search’s previous pages. A failed refresh leaves the last results in place. Archive deletions or opt-outs may take up to that window to appear on a new read. There is no background polling.

**Tune feed → Clear cache** removes all Community Archive pages and their files from this profile after confirmation. It leaves the key, preferences, Discover saves, and personal X imports in place. The separate **Reset** control resets reader settings.

Each tweet has one private `.mdt` file in `.mdt/private/community-archive/`, outside the library, peer sync and import journal. The tweet text and X source live in the file. A disposable cache identity signs the copy so a standard MDT reader can verify it. This signature provides no proof of who authored the tweet. The reader retains the original `ca:` identity, attribution, and plain-text rendering. The private `pages.json` index records display names, account and reply IDs, document IDs, ordered page membership, fetch times and continuations. The index uses hashes of search terms for lookup. These hashes are not encryption. The cache is readable by your OS account. Keep the whole profile private.

The cache retains at most 200 pages. Expired pages and files no longer referenced are pruned on cache access. If a file is missing or fails validation, MDT requests the page again. If saving fails, the page remains usable and the UI warns that another request may be needed.

## What the feed learns

The initial classifier uses English patterns and explicit question metadata. Inspect the reason under a post to see its evidence or correct an intent. Local MDT corrections persist. Corrections to remote or private test items last for the sample. More and Less target the first topic or intent. You can specify another phrase in **Tune feed**. Private Discover saves store IDs and times independently of Home bookmarks. With learning enabled, a different saved post in the same sample can add up to one point for a related topic. The effect halves weekly and ends after 28 days.

The X scan counts recurring topics from a fixed vocabulary across up to 5,000 imports or 120 pages. It does not infer identity or send a profile to a service. Results are suggestions. A match count measures word overlap and says nothing about satisfaction.

Click the purple sparkles in the bottom right or use **⌘K → New AI chat** to open Vibe. The model picker in **Tune feed** opens the same chat controls. Vibe receives the Discover view name. Search terms, results, and private samples stay out of the chat context. Drafting sends only the instruction you enter and the feed rubric. For a public native post stored on the device, the reason panel can request a second reading of up to 4 KB of text. Only loopback models may classify posts from other writers. A CLI or LAN model can classify only your own individually authored public MDT posts. An installed CLI may contact a cloud service. No automatic model jobs run. Private imports, liked tweets and remote previews are excluded from these classification requests.

The private SQLite file `.mdt/private/discover.sqlite` stores preferences, corrections and bounded model results with evidence excerpts. **Reset** clears them without deleting posts, the X test sample or Home saves. No annotation exchange is enabled.

## Local pilot on macOS

The regular MDT desktop app includes Discover and the floating Vibe chat. On macOS, the default launch detects older library manifests and opens a separate sibling profile ending in `-v5`. The first launch explains where both profiles live. Older identities and signed posts stay in their original folders. An explicit `MDT_PROFILE` always selects that exact folder and must use the current format.

The optional local pilot starts in Discover, skips the CLI server and background discovery, and keeps a separate profile. A Finder launcher contains only the profile path and launch flags. Build it for this Mac and keep it local. Supply `--community` only to opt into opening the recent Archive page on each launch. A cache miss uses the Archive API.

MDT can read an existing `CA_API_KEY` from its native launch environment. On macOS, it also supports the personal Keychain entry for `com.mdt.app.community-archive`. Only the Community pilot shortcut checks for a one-time, owner-only provisioning file in the user’s private temporary directory. MDT removes it after verifying the Keychain entry. If Keychain storage fails, the shortcut uses the staged key for the session and leaves the file for a retry. A locally signed rebuild may trigger a macOS Keychain prompt. Keep credentials out of the repository, search box, shell history and frontend environment. The pilot uses an isolated profile and skips the local CLI server and background discovery jobs.

To reproduce with a fresh test profile, use Node 24, the workspace Rust toolchain and an absolute path to an X ZIP in `X_ZIP`. The commands below prepare local data without signing in to X.

~~~sh
umask 077
export MDT_PROFILE="$PWD/.local/discover-pilot"
export CARGO_TARGET_DIR="$PWD/.local/discover-target"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
pnpm tauri build --bundles app --config apps/desktop/src-tauri/tauri.conf.json
cargo build --locked -p mdt-cli
mdt="$CARGO_TARGET_DIR/debug/mdt"
"$mdt" --profile "$MDT_PROFILE" init --name "Discovery Pilot"
printf '%s\n' '{"method":"onboarding_complete","provider":null,"join_network":false,"import_history":false}' | "$mdt" --profile "$MDT_PROFILE" rpc -
"$mdt" --profile "$MDT_PROFILE" import-x-archive "$X_ZIP"
python3 scripts/discover-likes.py "$MDT_PROFILE" "$X_ZIP"
python3 scripts/package-discover-macos.py "$CARGO_TARGET_DIR/release/bundle/macos/MDT.app" "$MDT_PROFILE" .local/MDT-Community.app
~~~

The optional sample contains private text in plaintext, just like the other imported files. Keep the test profile out of source control and shared folders. The original ZIP is read-only. Retweets are excluded from authored history.

## Verification

- Run `cargo test --locked -p mdt-app --lib community_archive` for offline request, cache, document and credential tests.
- After opening the recent page, run `MDT_DISCOVER_TEST_PROFILE="$MDT_PROFILE" cargo test --locked -p mdt-app --lib verify_pilot_cache_offline -- --ignored --nocapture` to verify the saved documents without a network request.

- Run `node --test tests/desktop/discover-rank.mjs` for scoring, time decay and diversity.
- Build the desktop frontend, then run `node tests/desktop/discover.cjs` with the Playwright and FFmpeg setup described in the desktop test harness. It uses synthetic native responses.
- Run `cargo test --locked -p mdt-app -p mdt-social -p mdt-vibe --lib` for native commands, provider boundaries, importer and cache. Several tests bind loopback listeners.
- On a disposable file-backed test copy containing only private X imports and a likes sample, run `MDT_DISCOVER_TEST_PROFILE="$MDT_PROFILE" cargo test --locked -p mdt-app --lib private_pilot_pagination_and_search -- --ignored --nocapture` to check real-data coverage and absence of public posts.

Community Archive integration follows the [v1 API](https://www.community-archive.org/docs) and [OpenAPI schema](https://analytics.community-archive.org/v1/openapi.json). When citing data from a live query, credit Carvalho, F. (2024). Community Archive [Data set]. https://www.community-archive.org and include the date of access.
