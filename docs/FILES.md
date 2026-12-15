# Portable MDT files

MDT stores retained posts as signed Markdown with adjacent media. The app, CLI, provider imports and peer downloads all use this storage. Signed files, adjacent media, private JSON journals and editable TOML configuration are the system of record. The four top-level SQLite databases are rebuildable query indexes. The optional [witness log for this profile](WITNESSES.md#publish-and-verify) holds durable receipts and checkpoint history. Each document ID is the SHA-256 of the canonical Markdown bytes. Keep the detached proofs with the library.

New posts use **`mdt.post.v5`**, with signed revision metadata and TOML front matter. Signed withdrawal notices use **`mdt.withdrawal.v3`** and suppress public availability while retaining local content by default; see [withdrawal and retention](WITHDRAWALS.md). Earlier prototype document formats are not supported. Ordinary `.md` files are recommended for editor compatibility; `.mdt` filenames contain the same text. `.mdt.zip` is a standard single-post ZIP bundle. Stable account roots with delegated keys and historical provider evidence remain separate future protocol work. Arbitrary YAML is not supported.

A [genuine signed example](../examples/portable-post/post.md) and [complete ZIP bundle](../examples/portable-post.mdt.zip) are included in the repository. Their disposable signing key makes no social identity claim.

## Using a development build alongside Mac Preview 3

Mac Preview 3 writes an earlier signed format. Keep that library intact and use a separate profile with the current build. Run `mdt --profile /absolute/path/to/new-profile init`, then pass that same `--profile` option before each command. Rebuilding an index cannot convert a signed file or preserve its ID after a format change.

## Quick start

The default CLI profile is the desktop app's profile. These commands work through the running app or daemon:

```sh
mdt library
mdt draft new
# Edit the returned Markdown file, then:
mdt draft validate /absolute/path/to/draft.md
mdt publish /absolute/path/to/draft.md --literal
mdt path POST_ID
mdt export POST_ID /absolute/path/to/post.mdt.zip
mdt verify /absolute/path/to/post.mdt.zip
mdt ingest /absolute/path/to/post.mdt.zip
mdt index rebuild
mdt library compact
```

`--literal` keeps mentions unchanged and avoids identity lookups. Omit it to use normal Bluesky mention resolution. `publish --to bluesky --to x` uses explicitly selected connected accounts and the existing durable delivery pipeline. Inspect the returned `deliveries`; saving a post does not guarantee remote delivery.

For a separate agent library, use `mdt library init /absolute/path/to/MDT --name Alice`, then pass `--profile /absolute/path/to/MDT` to subsequent commands. Initializing a different path does not move the desktop profile.

## Signed documents and drafts

Use a fresh profile for v5 and upgrade peers and trackers together. There is no automatic conversion of older signed posts or draft versions. The journal manifest records the post format. Opening an older profile stops before key loading, index writes or journal replay. Keep backups of existing profiles with their original reader.

The authoritative `.mdt` file starts with `+++` and contains exact TOML and
Markdown bytes. Its SHA-256 is stable across changes of proof. Single exports
carry a detachable proof line so they can be verified on their own. Archived
collections can refer to a shared `proofs/<digest>.pack` instead. Keep that
directory with the collection. See the [proof format](PROTOCOL.md#hybrid-proofs-and-compaction).

Run `mdt library compact` to sign batches of 2–128 eligible public posts.
Opening a profile, publishing a post or public revision, and sharing a local
import also check for 128 eligible records or at least eight with a week-old
pending record. There is no timer running while MDT is closed. The author verifies the prior
signatures and source files first. Compaction never changes a reply, revision
or withdrawal target. A replica can accept a verified update from another peer.
Approval to publish or cache remains separate.

### Proof size for 128 posts

These byte counts follow from the [binary layout](PROTOCOL.md#hybrid-proofs-and-compaction).
They include both public keys. They exclude Markdown, attachments, filesystem
metadata, indexes, JSON framing and group indices.

| Evidence | At publication | After compaction |
| --- | ---: | ---: |
| Binary proof storage with hardlinks | 505,088 | 8,010 |
| Base64url proof fields in four aligned 32-post pages | 667,904 | 21,212 |
| Base64url proof field in a single offline export | 5,218 | 5,516 |

The full pack stores the shared evidence once plus 128 raw IDs. Each page
needs two sibling hashes to prove its 32 posts. A single export needs seven,
so it grows by 298 encoded bytes. Sparse timelines and mixed authors save
less. A reader who already fetched the original posts pays for one more
proof transfer, without downloading those bodies again.

TOML has no `null`: omit absent `reply_to` and `source`. The decoder restores null
only in the JSON metadata projection. The transport also carries the original
header bytes and rejects any mismatch with that projection. Import, export,
replication and index rebuild preserve sealed bytes instead of reformatting TOML.
Unknown document versions fail closed. Future metadata upgrades use new signed
revisions, leaving earlier files unchanged.

A plain Markdown file can be passed directly to `publish`. `draft new` creates an editable file with this unsigned header (illustrative placeholders):

```markdown
+++
format = "mdt.draft.v3"
request_id = "generated-stable-request-id"
account = "your-64-character-author-id"
attachments = []
# Optional: reply_to = "64-character-post-id"
+++
My **Markdown** post.

![A diagram](media/diagram.png)
```

Draft attachment paths must be inside the draft's adjacent `media/` directory; traversal and symbolic links are rejected. Inline and reference-style local Markdown media links are resolved, hashed and rewritten to `media/<sha256>` before signing. The optional `attachments` header array lists additional relative `media/...` paths to include. A draft for another account is rejected. A signed document must be ingested, rather than passed to the draft publisher.

The generated request ID makes retries return the original post. Changing content while retaining that ID is a conflict. To deliberately create another post, create another draft/request ID. Plain Markdown without a draft header uses a deterministic request key derived from its path, prepared body and media; `--idempotency-key` can override it.

New posts made through the composer, CLI or provider importer also gain relative Markdown links for attachments that are not already linked. Existing signed files are never rewritten to add those links.

A signature proves the signing key and exact content. Imported source fields remain the importer's attribution, not the provider author's cryptographic signature. The account directory uses the commitment to both signing keys. Bluesky handles remain independently verified social labels; renaming a handle does not move these files.

## Where to put data

| Information | Location | Reason |
| --- | --- | --- |
| Context, explanation, readable fallback | Markdown body, up to 256 KiB | Ordinary readers can follow the conversation. |
| Prompt, scope, choice IDs, labels, selections and report counts | Signed TOML, up to 64 KiB | Clients can validate, compare and count without interpreting prose. |
| Survey dataset, original chart, custom HTML view | File under `media/` referenced by hash | Peers can verify the post before downloading large assets. |
| Public profile and declared interests | Signed profile post and revisions | The author controls which details they publish. |
| Inferred interests and corrections | Private JSON files | You can inspect the evidence and edit or hide a suggestion locally. |
| Current tally, comparison and learned topic vectors | Rebuildable local index | A new answer changes no one else's file. A signed report can share a snapshot. |

```mermaid
flowchart LR
  D[Draft TOML and Markdown] --> S[Sign one post]
  M[Local data or view] --> H[Hash and store media]
  H -->|descriptor| S
  S --> P[Replicate signed file]
  P --> I[Index interaction]
  P --> R[Read Markdown]
  P -->|on demand| B[Fetch media and verify hash]
```

For example, create a draft with `mdt draft new`, keep the generated account and request ID and insert this table immediately before the closing `+++`. Add any context and a readable version of the question below the fence.

```toml
[interaction]
kind = "question"
v = 1
prompt = "What makes a good first date?"
scope = "shared"
mode = "single"
options = [{ id = "walk", label = "A walk" }, { id = "dinner", label = "Dinner" }]
```

Choose `scope = "shared"` to count one response per signing key across matching versions. Choose `scope = "independent"` for a fresh vote. To reuse an existing question, include `reuse_of = "<source file ID>"` on a shared definition and preserve the exact wording, mode, option IDs, labels and order. The [reuse and voting rules](QUESTIONS.md#ask-once-or-run-a-separate-poll) describe how offline duplicates resolve.

Publishing puts the table under `[metadata.interaction]`. See [answers and reports](QUESTIONS.md#one-optional-toml-table) for the other shapes. Use `mdt draft edit POST_ID` and publish the resulting draft to change a selection. A retry with changed metadata and an old request ID fails even when the body is identical.

Use ordinary links such as `[Dataset](media/results.json)` or `[View source](media/chart.html)`. The signed descriptor commits to the bytes. An attached HTML file is inert data. Opening a custom interface requires a separate, explicitly scoped [Vibe preview](VIBE.md). A valid signature does not grant code execution or access to a library.

Headers use UTF-8 with an opening `+++` line, LF delimiters and no byte order mark. Older draft versions and JSON front matter are rejected. The 64 KiB budget includes the header's final LF. Each array and table has at most 256 entries. A header allows 1,024 keys across tables and eight levels of arrays and tables counting the root. Both the portable file and its JSON projection must fit 512 KiB with room reserved for the largest proof. JSON escaping can make the wire limit bind first. See [protocol bounds](PROTOCOL.md) for the individual limits.

## Verification cost

The 64 KiB header is a ceiling. A poll revision with 20 maximal labels and 32 long attachment names used 16,882 bytes of TOML, enough to exceed the old 16 KiB ceiling. An ordinary test post used 210 bytes. Both pay for the bytes actually present. Keep datasets and executable content in separate media files.

These measurements used an Apple M1 Max under variable concurrent load. Each row summarizes 100 in-memory validations after ten warmups. The [optimized Rust test](../crates/mdt-core/tests/header_limits.rs) reads a portable file and verifies its ID and hybrid proof. The [TypeScript test](../scripts/check-web-signatures.mjs) runs the web verifier on a decoded JSON document under Node 24. It uses a different fixture. The padded headers add TOML comments to isolate byte cost. The poll revision exercises named tables and real option and media descriptors.

| Reader and input | TOML bytes | Body bytes | Median | 95th percentile |
| --- | ---: | ---: | ---: | ---: |
| Rust, ordinary post | 210 | 100 | 0.274 ms | 0.518 ms |
| Rust, padded | 16,384 | 100 | 0.444 ms | 1.265 ms |
| Rust, poll revision | 16,882 | 25 | 0.513 ms | 0.944 ms |
| Rust, padded | 65,536 | 100 | 0.869 ms | 1.816 ms |
| Rust, padded and full body | 65,536 | 262,144 | 2.410 ms | 3.963 ms |
| Web, poll | 508 | 13 | 10.95 ms | 46.12 ms |
| Web, padded | 65,536 | 13 | 13.43 ms | 80.95 ms |
| Web, padded and full body | 65,536 | 262,144 | 15.98 ms | 44.20 ms |

These samples exclude network, disk, media hashing, aggregate indexing and rendering. Scheduling load can move the tail substantially. In particular, avoid verifying a whole page of large posts synchronously on a browser's main thread. For local aggregate query costs see [question indexing](QUESTIONS.md#storage-and-performance).

To repeat the measurements from the repository root, run

```sh
CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 cargo test -p mdt-core --release --test header_limits -- --include-ignored --nocapture --test-threads=1
node scripts/check-web-signatures.mjs --fixtures-only --benchmark
```

## On disk

```text
PROFILE/
├── library/proofs/<id>.proof      # Shared binary packs, one link per member
├── library/accounts/<author-key>/posts/<original-id>/
│   ├── <original-id>.mdt
│   ├── <revision-id>.mdt
│   ├── media/<sha256>
│   └── withdrawals/<withdrawal-id>.mdt
├── drafts/<author-key>/<request-id>.md
├── outbox/<request-id>/
│   ├── post.md
│   ├── media/...
│   └── .ready
├── .mdt/
│   ├── private/interests/         # Editable local topics, optional reads and disposable vectors
│   ├── private/imports/...        # Legacy import locations, still readable
│   ├── private/witnesses/receipts.sqlite  # Retained receipts and signed checkpoints
│   ├── private/state/contacts/    # Private versioned contact records
│   ├── private/state/social_graph/ # Relationship pages and resumable jobs
│   ├── private/state/discovery/   # Tracker settings, matches and progress
│   ├── state/journal/             # Private durable transactions and checksums
│   ├── state/watch/               # Claims, receipts, processed/failed requests
│   ├── tmp/                       # Disposable staging
│   └── quarantine/                # Preserved damaged indexes
├── blobs/<sha256>                 # Verified pool; reconstructable from adjacent media
├── mdt.sqlite                    # Disposable core projection; WAL/SHM companions
├── social-graph.sqlite           # Disposable relationship projection
├── private-contacts.sqlite       # Disposable address-book projection
├── discovery.sqlite              # Disposable discovery projection
├── social.toml                   # Authoritative provider settings and import progress
├── vibe-config.toml              # Authoritative local AI configuration, when present
├── vibe-workspace.toml           # Authoritative AI workspace, when present
├── *.json.migrated               # Original settings retained after TOML migration
├── author.keychain               # Public keys and native credential references
└── transport.key                 # Private transport identity, when created
```

All new locations derive from author, original ID and version ID. Dates and handles do not affect placement. Versions share the original's directory and adjacent media; back up the entire library including `proofs/`. Use a hardlink-preserving backup to keep the space savings. On filesystems without hardlinks, members retain individual proofs. Use a collection export to share only approved posts. Files arriving under `library/` become visible after `index rebuild` (`index refresh` is an alias). Legacy dated and private-import directories remain readable. Basenames and locations are not trusted: `.md`/`.mdt` extensions are recognized case-insensitively, and other regular files with an MDT front-matter prefix are inspected too.

**The content library now contains both public and private records.** Use `library export` for a public-only collection; copying the entire profile/library directory may include private imports. Visibility is retained only in the private journal.

Library media uses hardlinks to the verified blob pool where supported, with verified copies as a fallback. Treat retained media as immutable: editing a hardlinked file changes all links to those bytes and invalidates its digest. Exports always copy media independently. Fallback copies and exports use additional disk space beyond the blob-pool quota.

The app reads SQLite during normal feed/search operations. It does not traverse the library on every render. Explicit document reads, publication retries and peer serving load and verify the signed source file; a missing or damaged source is not replaced by its cached body. File locators are derived index data, so moving a signed file within the retained trees is supported after `index rebuild`. Rebuild holds the core writer lock, stages a replacement index, and replaces its contents in one transaction so concurrent WAL readers retain consistent snapshots.

## Flat collections and immutable history

These locations represent the same records when accompanied by their proofs.

```text
flat/<any-name>.mdt + flat/media/<hash>
accounts/<author>/posts/<root>/<root>.mdt + adjacent media/
accounts/<author>/posts/<root>/<id>.mdt + adjacent media/
```

```sh
mdt library import /absolute/path/to/unordered-files
mdt library export /absolute/path/to/new-flat-directory --flat
mdt library export /absolute/path/to/new-organized-directory --include-private
mdt library organize
mdt history POST_ID --include-private
mdt draft edit POST_ID
# Edit the resulting draft, then use the normal publish/watch workflow.
mdt revise POST_ID revised.md --idempotency-key correction-1
mdt revise LEFT_ID merged.md --parent RIGHT_ID --idempotency-key merge-1
```

Collection import verifies documents/media and copies valid records into canonical
locations. It reports per-file errors and missing media, is repeatable, and never
publishes. A flat `library/` also rebuilds without an import receipt or database.
Public collection exports contain visible versions, withdrawal notices and adjacent media; withdrawn bodies are excluded. Explicit archival exports with `--include-private` retain withdrawn bodies too. Exports create a
new directory atomically, default to public-only data, and report missing media.
`--include-private` is explicit. Existing export destinations are never overwritten.

`library organize` first rebuilds indexes, then materializes canonical paths while
retaining original source files. It preserves exact signed input bytes, verifies
existing destinations and never removes old copies or publishes anything. Once
canonical copies exist, the rebuilt index prefers them. Keep private journals when
restoring your own profile; documents alone do not carry local publication grants.

`mdt.draft.v3` optionally includes `parents = ["version-id"]`. `draft edit` fills
this field, copies editable media and preserves reply context. Only v3 TOML drafts are accepted. Revision publication is idempotent, retains inherited media, and
inherits privacy from the root and parents. `revise --replace-media --attach FILE`
replaces inherited attachments; ordinary `--attach` adds to them. Revision text is
literal Markdown. MDT edits do not change posts on other platforms.

Each signed revision includes `[metadata.revision]` with `root` and sorted `parents`.
Ancestry must match the original author and provenance. Missing ancestors stay
pending; invalid ancestry cannot replace a post. Current feeds/search show verified
heads, including concurrent branches. The app's History control reads old versions,
creates edits and lets authors explicitly merge branches. History is paginated;
`history --after CURSOR` continues. Replies and exact-ID reads still reference the
specific version they originally identified.

```mermaid
flowchart LR
    Flat[Unordered signed files + media] --> Verify[Verify content and signatures]
    Verify --> Paths[Derive canonical paths]
    Verify --> DAG[Resolve signed ancestry]
    Paths --> Library[Organized view]
    DAG --> SQLite[Disposable revision index]
    Private[Private publication records] --> SQLite
    SQLite --> Feed[Current heads and history]
```

## Interest files

The desktop app recomputes suggestions when you open **Interests**, **Compare**
or **Interest picks**. Your declared interests are in your signed
[public profile](PROTOCOL.md#public-profiles). Everything below is local to
one identity in `.mdt/private/interests/`. Treat these files and their
backups as private. They are plaintext and never enter the public log.

| File | Contents |
| --- | --- |
| `expressed.json` | Topics from your public writing, replies, questions and answers |
| `engaged.json` | Topics from posts you liked, saved, reposted, replied to or opted to record as read |
| `reads.json` | Consent and up to 128 distinct post roots with last read times |
| `vectors.json` | Disposable 128-dimensional word vectors learned from the local sample and a cache fingerprint |

Back up both topic files to retain corrections. With MDT closed, you can
edit `label` and `hidden` in a topic, leaving `key` and `original` intact.
Names use up to 32 characters without commas. Set the label back to its
original value and hidden to false to reset a suggestion. Inactive edits
survive when sources leave the sample. A refresh replaces computed fields
and rebuilds the vector index. A malformed editable file stops the update
so you can repair it. **Copy JSON** copies a portable snapshot including
hidden labels, source IDs and dates. Review it before sharing.

The model considers the latest 384 author events, with up to 128 authored
posts, 128 signed actions, 96 local bookmarks and 128 recorded reads, within
a 4 MiB sample. The analysis uses current verified public documents available
here. It excludes circles, private imports, profile records, feedback,
withdrawals and blocked authors. Clearing or disabling reading history
removes read records and refreshes suggestions. An independent like or
bookmark can still contribute. Undated bookmarks have a timestamp of zero
and do not contribute to either 30-day count.

Each group shows up to 24 ranked terms with up to eight recent examples per
term. The score weights recency, the type of interaction and how the term
was found. Tags and recognized phrases count immediately. Unfamiliar words
need at least two distinct posts. Related terms come from English aliases
and cosine similarity between learned context vectors. Small libraries
may have few learned matches. No model download or remote analysis is needed.

## Editable settings and migration

Opening the upgraded app/profile migrates `social.json` to `social.toml`. Opening Vibe migrates `vibe-config.json` and `vibe-workspace.json` to TOML. Each conversion checks that every typed value round-trips unchanged, flushes the new file atomically, then archives the original as `*.json.migrated`. Migration does not contact providers, change credentials, or publish anything. New profiles create TOML settings directly. These files are private. The Vibe workspace allows 64 MiB for active and archived history. Other settings have a 1 MiB limit each.

Once present, TOML is authoritative. A malformed file fails explicitly rather than loading stale JSON. A missing TOML file with a migration backup also fails; restore the desired data explicitly. Keep backups private: they may contain social connections, import cursors, or AI conversations. OAuth secrets stay in the OS credential store.

Edit settings with the app/daemon closed, then reopen it to load changes. TOML comments are accepted; app saves regenerate formatting and do not preserve comments. Signed posts use TOML. Unsigned drafts use TOML or plain Markdown. Rebuilding preserves the exact canonical bytes. Upgraded peers exchange JSON envelopes with hybrid proofs. CLI output and private transaction histories also use JSON.

## Visibility and recovery

```mermaid
sequenceDiagram
    participant Writer as App / CLI / peer importer
    participant Files as Canonical files, proofs and media
    participant Journal as Private journal
    participant Index as SQLite index
    Writer->>Index: Validate and stage transaction
    Writer->>Files: Install and flush immutable files
    Writer->>Journal: Persist checksummed transaction
    Writer->>Index: Commit projection and journal cursor
    Note over Journal,Index: Startup replays a durable transaction missing from the index
```

Only after the durable transaction commits does normal publication offer the post or send its selected crossposts. Files left behind by an interruption before journal commit are uncommitted copies; scanning them does not publish them.

The journal records public visibility, publication order, follows, blocks, name/draft settings, import deduplication, request IDs, peer cursors and provider delivery plans/receipts. It contains private information and is never included in an ordinary post export. A lost index is automatically reconstructed when the app/daemon opens the profile. A corrupt index is preserved in quarantine before reconstruction. Journal checksum/sequence damage causes an explicit failure rather than an invented partial history.

`index rebuild` verifies retained documents and media and returns counts plus bounded diagnostics for invalid or missing content. Invalid posts are excluded from the rebuilt feed and public serving. Missing-media counts are per post attachment reference. Existing private imports remain private. Arbitrarily copied documents are indexed locally even if placed under `library/`; public distribution decisions come from the durable local journal.

Rebuild retains publication request IDs and delivery receipts even when a post file is missing. Retrying that request fails until the file is restored; it never signs another copy. Restart changes interrupted pre-send delivery attempts to `failed` and interrupted sends to `uncertain`. Rebuilding never initiates provider sends. A new peer-sync epoch prevents stale cursors from skipping entries after reconstruction.

Back up `library/` **and `.mdt/`**, drafts/outbox work, and the authoritative TOML configuration files listed above (JSON settings until migrated). Keep `author.keychain` and `transport.key` securely with the profile. Restoring signing authority requires the matching credentials. Device grants, pending requests and revocations follow the private journal. Review them after restoring a backup because the backup may predate a revocation. Protect older backups containing raw `author.key` or `linked-author.key` seeds. See [signing key recovery](SIGNING_KEYS.md). The four top-level SQLite databases and their WAL/SHM companions are optional caches after migration. Stop MDT before copying the private witness database and its companion files. An index rebuild cannot reconstruct verified witness history. Adjacent media can rebuild `blobs/`; if an attachment is missing from every retained post directory, a blob-pool copy or another peer is still needed. Copying only signed files preserves content, not signing authority, publication permission, private preferences or crosspost history.

OAuth grants, refresh tokens and some provider signing material remain in the OS credential store. A filesystem backup retains their account references, not those secrets; restoring on another device may require signing in again. `agent-endpoint.json`, locks and temporary files are runtime state and must not be treated as transferable credentials.

Do not publish the whole profile or its raw `library/` tree as a Git repository: the library contains private imports too. Use `mdt library export DIR` to produce a public-only collection first. A repository of exported documents can use `*.md -text` and `*.mdt -text` in `.gitattributes` to disable automatic line-ending conversion. Never format sealed bodies in place.

## Private records and complete index recovery

Contacts, imported follower/following relationships and device discovery state are retained as private JSON transaction histories:

```text
.mdt/private/state/<contacts|social_graph|discovery>/
├── ready.json                    # mdt.state.v1 + collection descriptors and schema hash
├── head.json                     # Last committed sequence and checksum
├── transactions/000000/
│   └── 00000000000000000001.json  # mdt.state.transaction.v1
└── writer.lock                   # Runtime coordination, not data
```

Each transaction records its namespace, sequence, previous checksum, and a list of collection upserts/deletes. Collection descriptors specify fields, primary-key fields and JSON columns. JSON columns use `{"json": ...}` to distinguish a structured JSON value from a SQL-null scalar. The checksum is SHA-256 over the JCS canonical transaction object; the outer envelope stores `record` and `checksum`. This is local integrity checking, **not an author signature or a public network format**. No file contains executable SQL; readers apply a fixed collection allowlist.

| Namespace | Collections | Preserved data |
| --- | --- | --- |
| `contacts` | `contacts` | Private address-book entries and stable local deduplication IDs |
| `social_graph` | `jobs`, `edges` | Relationship records, import cursors, generations and completion state |
| `discovery` | `settings`, `matches`, `cached_posts` | Tracker preferences, verified public bindings, seen notifications, synchronization and cache receipts |

Private email addresses and phone numbers remain private even though their authoritative representation is now JSON. These directories are never included in a post bundle, tracker announcement or public library export.

```mermaid
sequenceDiagram
    participant Client as App / agent operation
    participant Files as Private JSON history
    participant Cache as SQLite projection
    Client->>Cache: Validate one bounded transaction
    Client->>Files: Flush versioned changes and commit head
    Client->>Cache: Commit derived rows and cursor
    Note over Files,Cache: On interruption, replay committed files into the cache
    Client->>Files: Read manifests and complete history for rebuild
    Files->>Cache: Recreate contacts, graph, and discovery projections
```

App/daemon startup migrates existing auxiliary databases before treating the profile as file-complete. Migration snapshots existing records in bounded batches and writes `ready.json` last; a temporary `migration.json` marks resumable migration. Existing database files retain their names for compatibility but become disposable. **Open the upgraded app or run `mdt library` once before discarding any legacy databases.** Files cannot restore data that has not yet been migrated.

`mdt index rebuild` / `index refresh` and the `index_rebuild` RPC rebuild all four local projections, returning the usual post report plus `rebuilt_indexes`. A lost index rebuilds when its owning subsystem opens. Corrupt SQLite files are quarantined, then reconstructed from the source files. Missing manifests or corrupt record chains cause an explicit error; the app refuses to silently promote a cache into a new source of truth. Restore damaged source files from backup to recover. Rebuilds do not publish, contact social providers or retry external sends.

Transactions are limited to 32 MiB and histories to four million transactions per namespace, with 1,000 sequence slots per directory. They retain only one bounded transaction in memory during replay. Import pages are batched into one durable record rather than one flushed file per relationship. Large transactions fail atomically before modifying the projection. Histories are append-only; automatic compaction and pruning are not implemented. Keep `ready.json`, `head.json` and every transaction together.

## Editing and moving files

- Edit unsigned drafts or create an explicit ready-outbox request to publish a new signed post.
- Treat signed post bodies and media as immutable; edits invalidate their signatures/hashes.
- Run `mdt index refresh` after moving, adding or removing retained signed files. Feed/search caches may remain stale until refresh; explicit reads and peer serving fail if the source is missing or invalid.
- A moved post remains identified by its signed ID. The rebuilt locator recognizes signed headers throughout `library/` and legacy private import trees, regardless of filename, and supports adjacent media at the new location.
- Public visibility and local intent live in the private journal. Copying a document into a public-looking folder alone does not authorize publication, crossposting or plugin execution.
- Use CLI/RPC operations to modify private state. Editing a sealed transaction in place breaks its checksum chain; this is not a general editable JSON configuration directory.

The source of truth is therefore the **complete file layout**, not one public Markdown file containing every private account detail. Public posts remain independently readable and portable. The tracker directory caches expiring claims and authorized public copies. A community witness keeps its own durable `witness/log.sqlite3` and key. See [witness backups](WITNESSES.md#cost-and-backups).

## Bundles

A single-post ZIP contains exactly:

```text
post.md
media/<sha256>
```

`export ID post.md` writes adjacent `media/`. `export ID post.mdt.zip` packages the same data. Export never overwrites a different signed document or an existing ZIP. `ingest` accepts a Markdown file, a post directory or a ZIP; a retained root directory selects its `<root>.mdt` original. Use `library import` to import every version in a directory. Legacy adjacent `name.media/<sha256>` exports remain readable. Missing media is reported, while present media must match its signed digest and length. Ingest does not publish or crosspost, and re-importing an already public post does not make it private.

Limits are 32 attachments, 50 MiB per attachment, 100 MiB total media and a 512 KiB document. ZIP input is bounded, single-volume, non-ZIP64, with at most 34 entries including an optional `media/` directory. Duplicate names, overlapping entries, unexpected files, special files, symlinks and unsafe paths are rejected. Collection bundles are not implemented.

## Opt-in outbox watcher

An agent can prepare a directory under the profile's `outbox/`, containing plain Markdown or a draft header in `post.md`, and adjacent media. Create an empty `.ready` file only after all content is complete. Request directory IDs are 1–64 ASCII letters/digits, hyphens or underscores.

```sh
mdt status
# Use the full author key returned by status:
mdt watch --publish-outbox --account AUTHOR_KEY
# Or process one bounded batch and exit:
mdt watch --publish-outbox --account AUTHOR_KEY --once
```

The default destination is MDT. Add `--to bluesky` and/or `--to x` to authorize those destinations for this watcher. Metadata in a draft cannot authorize a provider send. The account and destination policy is recorded before a request is claimed. A restart with a different policy refuses the old claim. The watcher keeps mentions literal; use the explicit publisher when network mention resolution is desired.

Each request is claimed by atomic rename into private working storage. Successful/failed inputs move into `state/watch/processed/` or `failed/`, with a receipt. A crash leaves a resumable working request. Requeueing the same directory ID and content replays its saved publication; changed content conflicts. Move a corrected failed request back into `outbox/<original-id>/` to retry a validation failure, or use a new ID for a new publication.

The watcher exclusively locks the queue, processes at most 16 requests per call, and bounds pending directory scans to 1,000 entries. Continuous mode polls once per second and emits JSON only when work occurs (plus its initial ready record). `--once` returns the batch; inspect every `processed[].ok` for partial failures. Closing the process stops watching. Mobile background watching is not promised.

A writer with access to an enabled outbox has publishing authority for its configured account and destinations. Saving drafts, ingesting received files, editing sealed files, or rebuilding the index does not activate that authority. Files do not execute scripts, plugins or hooks.

## Validation and performance

Automated tests cover legacy migration, recovery after deleting all four SQLite indexes and the blob pool, private contact deduplication, relationship-import progress, discovery preferences, journal/index interruption, corrupt caches, missing source manifests, moved/missing/tampered documents, preserved idempotency and uncertain deliveries, bundle path/duplicate checks, account-bound drafts, and ready-queue retries. `scripts/check-agent-cli.py` exercises these workflows against the actual CLI and a running local daemon.

The earlier local file-store benchmark measured 1,000 short text posts: 47.4 seconds to create and durably flush individually, 0.76 seconds to rebuild, and 7 milliseconds for 100 first-page matching queries. See [PERFORMANCE.md](PERFORMANCE.md) for the later scaling measurements; those predate the auxiliary-record and source-read changes described here. This is a small synthetic, warm-cache run without media, not a mobile or network throughput claim. Per-post flush cost is material for bulk imports. Rebuild stores file paths rather than all document bodies in memory, and its disposable staging database avoids per-record disk flushes. Larger-scale and mobile runtime benchmarks remain to be done.

Substack articles use the same file layout and reconstruction path. Titles and
subtitles are Markdown text covered by the signature; media references use
`media/<sha256>`. Publication connection settings live in `social.toml`, outside
public post exports. See [Substack](SUBSTACK.md) for import semantics and limits.
