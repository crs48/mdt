# Portable MDT files

MDT stores retained posts as signed Markdown with adjacent media. The app, CLI, provider imports and peer downloads all use this storage. The core SQLite database is a rebuildable query index. Existing v1 signatures and post IDs remain unchanged.

The implemented format is **`mdt.post.v1`**, with JSON front matter. Ordinary `.md` files are recommended for editor compatibility; `.mdt` filenames contain the same text. `.mdt.zip` is a standard single-post ZIP bundle. General YAML, stable account roots with delegated keys, signed revisions/tombstones, and historical provider evidence remain separate future protocol work.

A [genuine signed example](../examples/portable-post/post.md) and [complete ZIP bundle](../examples/portable-post.mdt.zip) are included in the repository. Their disposable signing key makes no social identity claim.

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
```

`--literal` keeps mentions unchanged and avoids identity lookups. Omit it to use normal Bluesky mention resolution. `publish --to bluesky --to x` uses explicitly selected connected accounts and the existing durable delivery pipeline. Inspect the returned `deliveries`; saving a post does not guarantee remote delivery.

For a separate agent library, use `mdt library init /absolute/path/to/MDT --name Alice`, then pass `--profile /absolute/path/to/MDT` to subsequent commands. Initializing a different path does not move the desktop profile.

## Signed documents and drafts

A signed file contains `---`, a JSON header, another `---`, and the exact Markdown body. The header carries metadata, the Ed25519 signature and the SHA-256 content ID. [The protocol](PROTOCOL.md) defines the exact signed bytes. Formatting the header can preserve the signature; changing body whitespace, line endings or Unicode changes the signed content.

A plain Markdown file can be passed directly to `publish`. `draft new` creates an editable file with this unsigned header (illustrative placeholders):

```markdown
---
{
  "format": "mdt.draft.v1",
  "request_id": "generated-stable-request-id",
  "account": "your-64-character-signing-public-key",
  "reply_to": null,
  "attachments": []
}
---
My **Markdown** post.

![A diagram](media/diagram.png)
```

Draft attachment paths must be inside the draft's adjacent `media/` directory; traversal and symbolic links are rejected. Inline and reference-style local Markdown media links are resolved, hashed and rewritten to `media/<sha256>` before signing. The optional `attachments` header array lists additional relative `media/...` paths to include. A draft for another account is rejected. A signed document must be ingested, rather than passed to the draft publisher.

The generated request ID makes retries return the original post. Changing content while retaining that ID is a conflict. To deliberately create another post, create another draft/request ID. Plain Markdown without a draft header uses a deterministic request key derived from its path, prepared body and media; `--idempotency-key` can override it.

New posts made through the composer, CLI or provider importer also gain relative Markdown links for attachments that are not already linked. Existing signed files are never rewritten to add those links.

A signature proves the signing key and exact content. Imported source fields remain the importer's attribution, not the provider author's cryptographic signature. The current account directory uses the signing public key. Bluesky handles remain independently verified social labels; renaming a handle does not move these files.

## On disk

```text
PROFILE/
├── library/accounts/<author-key>/posts/YYYY/MM/DD/<post-id>/
│   ├── post.md
│   └── media/<sha256>
├── drafts/<author-key>/<request-id>.md
├── outbox/<request-id>/
│   ├── post.md
│   ├── media/...
│   └── .ready
├── .mdt/
│   ├── private/imports/<author-key>/posts/YYYY/MM/DD/<post-id>/...
│   ├── state/journal/             # Private durable transactions and checksums
│   ├── state/watch/               # Claims, receipts, processed/failed requests
│   ├── tmp/                       # Disposable staging
│   └── quarantine/                # Preserved damaged indexes
├── blobs/<sha256>                 # Verified media pool
├── mdt.sqlite                    # Rebuildable core index; WAL/SHM companions
├── author.key                    # Private signing key; never share
└── ...                           # Independent provider/contact/discovery state
```

Dates use signed UTC timestamps; valid v1 dates outside the directory date range use `undated/`. IDs and author keys come from verified document metadata, not from trusting folder names. Each post directory can be copied independently. Files arriving outside the application become visible after `index rebuild` (`index refresh` is an alias for the same full scan).

Library media uses hardlinks to the verified blob pool where supported, with verified copies as a fallback. Treat retained media as immutable: editing a hardlinked file changes all links to those bytes and invalidates its digest. Exports always copy media independently. Fallback copies and exports use additional disk space beyond the blob-pool quota.

The app reads SQLite during normal feed/search operations. It does not traverse the library on every render. Rebuild holds the core writer lock, stages a replacement index, and replaces its contents in one transaction so concurrent WAL readers retain consistent snapshots.

## Visibility and recovery

```mermaid
sequenceDiagram
    participant Writer as App / CLI / peer importer
    participant Files as Signed files and media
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

`index rebuild` verifies retained documents and media and returns counts plus bounded diagnostics for invalid or missing content. Invalid posts are excluded from the rebuilt feed and public serving. Missing-media counts are per post attachment reference. Existing private imports remain private. Arbitrarily copied documents are indexed locally even if placed under `library/`; v1 public distribution decisions come from the durable local journal.

Rebuild retains publication request IDs and delivery receipts even when a post file is missing. Retrying that request fails until the file is restored; it never signs another copy. Restart changes interrupted pre-send delivery attempts to `failed` and interrupted sends to `uncertain`. Rebuilding never initiates provider sends. A new peer-sync epoch prevents stale cursors from skipping entries after reconstruction.

Back up `library/` **and `.mdt/`** to retain public/private content and the core local history. Back up signing keys separately and securely. Provider sessions, `social.json`, imported relationship/contact databases and `discovery.sqlite` are independent state; they cannot be recreated from public Markdown. Copying only the public library preserves content, not your signing authority, private preferences or crosspost history.

Do not publish the whole profile as a Git repository. A repository containing only the public `library/` tree can use `**/post.md -text` in `.gitattributes` to disable automatic line-ending conversion. Never format sealed bodies in place.

## Bundles

A single-post ZIP contains exactly:

```text
post.md
media/<sha256>
```

`export ID post.md` writes adjacent `media/`. `export ID post.mdt.zip` packages the same data. Export never overwrites a different signed document or an existing ZIP. `ingest` accepts a Markdown file, a post directory or a ZIP; legacy adjacent `name.media/<sha256>` exports remain readable. Missing media is reported, while present media must match its signed digest and length. Ingest does not publish or crosspost, and re-importing an already public post does not make it private.

Limits are the existing v1 limits: eight attachments, 50 MiB per attachment, 100 MiB total media and a 300 KiB document. ZIP input is bounded, single-volume, non-ZIP64, with at most ten entries including an optional `media/` directory. Duplicate names, overlapping entries, unexpected files, special files, symlinks and unsafe paths are rejected. Collection bundles are not implemented.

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

Automated tests cover legacy migration, fresh-profile reconstruction, journal/index interruption, missing/tampered documents, preserved idempotency and uncertain deliveries, bundle path/duplicate checks, account-bound drafts, and ready-queue retries. `scripts/check-agent-cli.py` exercises these workflows against the actual CLI and a running local daemon.

A local optimized build on the development Mac measured 1,000 short text posts: 47.4 seconds to create and durably flush individually, 0.76 seconds to rebuild, and 7 milliseconds for 100 first-page matching queries. This is a small synthetic, warm-cache run without media, not a mobile or network throughput claim. Per-post flush cost is material for bulk imports. Rebuild stores file paths rather than all document bodies in memory, and its disposable staging database avoids per-record disk flushes. Larger-scale and mobile runtime benchmarks remain to be done.
