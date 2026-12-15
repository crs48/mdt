# MDT experimental protocol: immutable sealed files

This describes the implemented prototype. It is not a finalized interoperable
standard. The earlier exploration contains longer-term designs that are not yet
implemented, including device delegation and account proofs.

## Sealed Markdown files

New profiles use `mdt.post.v4` and `mdt.withdrawal.v3`. Earlier documents and
Ed25519-only profiles are incompatible. The public viewer can separately
verify [archived links](HOSTING.md#preserve-existing-classic-links) under
their original format. A failed hybrid check never falls back to Ed25519.

The ID is lowercase SHA-256 of the entire canonical UTF-8 Markdown file.

```text
+++\n
<exact TOML metadata header, ending in LF>
+++\n
<exact Markdown body>
```

There is no embedded ID. A portable single-file export adds exactly
`signature = "<unpadded base64url proof>"\n` as the second line. A collection
can instead add `proof_pack = "<lowercase SHA-256 of the pack>"\n`. Remove
only that transport line before computing the ID. Preserve all other bytes.
The retained library uses detached proofs. Require a proof before trusting any file.

The TOML header has one root table, `metadata`. It contains:

| Field | Encoding |
| --- | --- |
| `format` | `mdt.post.v4` or `mdt.withdrawal.v3`; included in the signed bytes |
| `author` | Commitment to both public keys, 32 bytes as lowercase hex |
| `name` | Nonblank display name, at most 80 UTF-8 bytes |
| `created_at` | Positive integer Unix seconds within JavaScript's safe integer range |
| `nonce` | 16 random bytes as hex |
| `reply_to` | Optional referenced post file hash |
| `source` | Optional importer attribution; not proof of account ownership |
| `attachments` | Array of `{hash, name, mime, size}` descriptors |
| `revision` | Optional `{root, parents}` referencing earlier immutable file hashes |
| `withdrawal` | Required only on withdrawals: `{root, scope: "post"}` |

Duplicate/unknown fields and incorrect types are rejected. Missing `reply_to`
and `source` become null in the JSON projection. Missing `revision` and
`withdrawal` stay omitted. Header parsing handles delimiter lines inside TOML
multiline strings. Native dates and floats do not substitute for strings or integers.

## Hybrid proofs and compaction

```mermaid
flowchart LR
    File[Canonical Markdown] --> ID[SHA-256 ID]
    ID --> One[Author signs a one-leaf root]
    ID --> Many[Author signs a batch root]
    One --> Verify[Verify both keys and membership]
    Many --> Verify
    Verify --> Keep[Same ID and file, replaceable evidence]
```

Use SHA-256 throughout the addressing and tree rules below. `||` means binary
concatenation. Quoted literals are ASCII and `\0` is a single zero byte.

- The author ID is the lowercase hex digest of
  `"MDT author v1\0" || "MDP1" || Ed25519 public key || SHA256(ML-DSA-44 public key)`.
- For 1–128 distinct document IDs in batch order, use the
  [RFC 9162 tree shape](https://www.rfc-editor.org/rfc/rfc9162.html#section-2.1).
  Hash `0x00 || raw ID` for a leaf and `0x01 || left || right` for a branch.
  Split at the largest power of two strictly below the subtree size.
- The 69-byte header is `"MDP1" || raw author ID || count (one byte) || root`.
  Require strict Ed25519 and ML-DSA-44 signatures on the identical message
  `"MDT document batch v1\0" || header`. Use pure ML-DSA with empty context.
- A proof carries Ed25519 and ML-DSA public keys (32 and 1,312 bytes), header,
  Ed25519 and ML-DSA signatures (64 and 2,420 bytes), a 16-byte big-endian
  bitmap with leaf zero at the least significant bit, then one 32-byte hash per
  maximal omitted subtree, left to right. A standalone proof selects exactly one
  leaf. A page can select several. Reject missing or extra hashes, positions
  outside the count, a different author, unsupported suites or either failed check.
- A disk pack prepends the number of selected leaves (one byte) and their raw
  file IDs in position order. A full batch of 128 uses 8,010 bytes. A public
  subset omits hidden IDs and supplies only the necessary sibling hashes.

Publication signs one leaf immediately. The author can later sign a new root for
its verified local public posts, in publication order. Readers accept either proof
for the same bytes. A batch carries no trusted publication time or cache permission.
Withdrawals stay independently signed. Media hashes still cover the original bytes.

Peer/API JSON carries `id`, `signature`, `header`, `body` and a parsed `metadata`
projection. Verify the exact TOML against that projection before accepting a
document. Do not normalize line endings or Unicode. Reserve enough wire space for
the longest single-leaf proof (5,516 base64url characters) even at publication.

## Future format changes

Format versions are signed metadata. Unknown versions fail closed; they are never
silently downgraded, rewritten or indexed as the current schema. A future reader
can add explicit version-specific validation while retaining the same exact-byte
hashing rule. An author upgrading an existing post creates a new signed revision
referencing its original and parent hashes. Metadata-only revisions are valid;
old file bytes and references stay unchanged. This prototype intentionally
contains no converter or compatibility reader for its earlier formats.

## Immutable revisions and derived placement

An original identifies its own root through its content ID and omits `revision`.
A revision signs this additional metadata:

```toml
[metadata.revision]
root = "64-character-original-post-id"
parents = ["64-character-parent-version-id"]
```

Parents must be one to eight distinct lowercase content IDs sorted lexicographically.
Self-references are rejected. Each version contains its full Markdown body and
attachment manifests. The original must have no revision field and have the same
author as the revision. Every parent must belong to that same author and root,
with verified ancestry. Reply context and imported source attribution remain those
of the original. Timestamps do not determine ancestry or select a winning branch.

Missing roots/parents leave a signed document **pending**. Inconsistent authors,
roots or provenance make its ancestry **invalid**. Such documents may be retained
and exchanged as signed records, but neither state can supersede verified posts.
Arriving ancestors resolve dependent statuses using indexed reverse edges. These
tables are derived entirely from the documents and rebuilt with the other indexes.

Every verified version without a visible verified child is a current head.
Concurrent children remain separate heads; an explicit merge names multiple
parents. Private revisions cannot hide public versions in public-only queries.
Exact content-ID reads always retrieve the requested version. Peer synchronization
and collection exports retain all versions, not just current heads.

Canonical locations are derived solely from signed metadata and verified IDs:

```text
Original: library/accounts/{author}/posts/{id}/{id}.mdt
Revision: library/accounts/{author}/posts/{root}/{id}.mdt
Media:    adjacent media/{attachment.hash}
```

The outer hash identifies the original document, not a hash of a changing directory.
Dates, handles, local publication status and revision numbers are not path inputs.
Arbitrary file names and nesting are accepted on import/rebuild; headers select
candidate files even without an MDT extension. Publication authorization lives in
private records and is never inferred from location. A recovered collection without
those records remains private.

## Withdrawal records and retention

[`mdt.withdrawal.v3`](WITHDRAWALS.md) uses the same whole-file envelope and
signing domain; its signed format and restricted metadata distinguish it from a post. Notices are signed by an author key and scoped to that key plus an
original root ID. They may arrive before the content. Another key's claim cannot
suppress the author's content. Withdrawal wins over all revisions and timestamps.

Clients retain content by default but remove it from ordinary search, feeds and
public serving. Withdrawal notices remain replicable control records. Explicit
local archival reads/exports may access retained versions; shared media remains
available through another active public reference. SQLite suppression state is
derived from signed files, including after arbitrary flat-file recovery.

Canonical notice path: `library/accounts/{author}/posts/{root}/withdrawals/{id}.mdt`.
Retention is a client choice, and the protocol does not guarantee erasure. New
records require upgraded clients. See the linked specification for constraints,
idempotency, privacy, media, archival access and HTTP caching behavior.

## Media belongs to the post

An image, video, or other file is a blob addressed by SHA-256 of its original
bytes. Its hash, original filename, MIME type, and exact byte length are covered
by the **post's** signature. Blobs do not need their own author signature.
The filename is a label; storage and peer requests use only the validated hash.
No executable or downloaded file is automatically launched.

```mermaid
sequenceDiagram
  participant A as Author
  participant B as Replica
  participant C as Reader
  A->>A: Hash media, sign post + manifests
  B->>A: Pull signed posts
  A-->>B: Post and attachment descriptors
  B->>B: Verify post before committing
  B->>A: Request media by hash
  A-->>B: Stream file bytes
  B->>B: Verify size + SHA-256; atomically retain
  Note over A: Author goes offline
  C->>B: Pull post and media
  B-->>C: Same signed document + original files
  C->>C: Independently verify both
```

The prototype uses 64 KiB copy/download buffers. Temporary downloads are outside
the served directory. File commit checks the size and digest before an atomic
rename. Native text publication requires referenced media to exist locally.
Receiving text does not require every blob to be reachable: the UI shows missing
media, and subsequent peer syncs retry it. Sync never substitutes different bytes
under the same hash. Completed replicas offer both text and media to later peers.

Native export writes `name.md` plus `media/<sha256>` for each locally
available attachment, or a single `.mdt.zip` bundle. Legacy `name.media/` imports remain supported. Keep the folder beside the file when moving it. The single
`.md` verifies text and attachment **references** offline; verifying attachment
contents requires the corresponding files. The prototype reports missing files
in the feed; it does not promise full media retention forever.

## Peer exchange

The iroh ALPN is `mdt/posts/3`. Transport keys are distinct from author signing
keys. `mdt1:` tickets contain base64url JSON with an endpoint address, author key,
name, and persistent database epoch; the author signs the typed JSON encoding
prefixed by `MDT peer ticket v1` and NUL. The ticket signature binds the endpoint
to that author key, not to a verified human or platform account.

The peer opens a bidirectional QUIC stream, writes a JSON request, and finishes
its send half. Requests include `{"request":"pull_author","author":"…","after":0}`,
`{"request":"get","id":"…"}` and `{"request":"blob","hash":"…"}`.
Pull replies contain `posts`, `next`, `more`, and optional `groups` and `proof_head`.
A group carries `posts` with zero-based page indices in leaf order and a shared base64url
proof. Group members have an empty `signature` field until expansion. Require
exactly one source of evidence for every document. Blob replies terminate at FIN.
Only blobs referenced by public, unblocked posts may be served.

Each database has an append-only public log and stable numeric cursor. A cursor
is scoped to the remote endpoint, database epoch and selected author. A whole post batch is
verified before the insert/cursor transaction commits. Repeated delivery is
idempotent by content ID. Accepted public posts may be re-offered by that replica.
Local imports stay out of the public log until explicitly shared.

| Bound | Current value |
| --- | --- |
| Body / imported body / `.mdt` file | 256 / 256 / 300 KiB |
| Header | 16 KiB |
| JSON document envelope | 300 KiB, including the retained header and JSON escaping |
| Attachments | 32; 50 MiB each; 100 MiB total per post |
| Local post data / media data | 512 MiB each; at most 100,000 posts |
| Peer ticket / request | 16 KiB / 1 KiB |
| Response | 600 KiB maximum; pages target 512 KiB and 32 posts |
| Work per sync | 256 post pages, 100 missing file candidates, 128 MiB media |
| Incoming connections | 2 light / 16 full, maximum 120 seconds each; off refuses new sessions |
| Network operation timeout | 20 seconds; 90 seconds for one media stream |
| Feed page | 50 posts, keyset pagination |

The post quota reserves the maximum standalone proof length per entry, even
when physical proof storage is shared. Quota exhaustion stops acceptance with an error. Automatic retention/eviction,
resumable byte-range media transfers, mobile background seeding services,
abuse-resistant distributed discovery, deletion events, and delegated account identity remain
future work. Bounded tracker discovery, provider lookup and social account adapters are implemented separately. Public iroh relay/discovery services are used in normal mode;
`--local-only` binds loopback without external discovery or relays.

## Durable portable storage

Signed documents are retained in metadata-derived author/root directories, with each version named by its own file hash. The app, CLI, imports and peer downloads use the same file store. A private checksummed JSON transaction journal preserves local visibility, publication requests and delivery state; the core SQLite index can be rebuilt from these files without re-signing documents. Editable settings use TOML. See [FILES.md](FILES.md) for the implemented layout, recovery rules, bounded bundles and explicit draft/outbox lifecycle. The earlier identity proposal remains separate future work.

## Scoped replication and serving budgets

After post sync, `pull_proofs` with `author` and `after` returns at most eight
`{seq, ids, proof}` updates. A separate cursor advances only after verified
updates are applied. A complete fresh sync with no duplicate posts can start at
the proof watermark sampled before page one. Each sync attempts at most 32
update pages. Replicas serve these updates even when no post IDs have changed.

Tickets and other control messages still use Ed25519. The unpadded base64url
control signature contains the Ed25519 key, the ML-DSA public key digest and a
64-byte Ed25519 signature over `"MDT control v1\0" || raw author ID || typed message`.
Control signatures cannot substitute for document proofs.

The `mdt/posts/3` request set includes `{"request":"pull_author","author":"<64 hex author ID>","after":0}`. Responses filter global sequence values through an `(author, seq)` index. A receiver checks that **every** returned post has the requested author before verifying/committing the page. Cursor keys include the requested author, transport endpoint and epoch. Gaps in a global sequence are normal; an empty terminal page leaves the cursor unchanged.

Legacy `pull` is still served within local budgets. Current clients always send `pull_author` and require updated servers; unsupported requests fail rather than falling back to a broad replica dump. Normal sync requests the ticket owner's author key; explicit replica retrieval supplies the original author's key. Media repair during sync is limited to that author. Targeted `get`/`blob` remain available for content-addressed retrieval.

Uploads share node-wide request and byte token buckets, plus per-session byte limits. Exhaustion terminates the request/connection in this protocol version; there is no structured busy/retry-after wire reply yet. Previously committed pages survive, and the next sync resumes from the saved cursor. Media larger than the serving budget remains pending; media transfer still restarts whole files. See [seeding controls](CLI.md#selective-replication-and-seeding).

## Optional contribution-aware retrieval

`mdt/selection/1` provides a bounded availability and contribution-hint probe alongside the `mdt/posts/3` document protocol. New clients rank a randomized provider sample by measured response time and a bounded ratio preference, hedge stalled document requests, and distribute independent attachments across peers. Unknown hints fall back to ordinary retrieval; neither hints nor a positive ratio grant serving permissions or replace signature/hash checks. Local traffic counters are checkpointed to private TOML. See [wire bounds, accounting semantics, and validation](PEER_SELECTION.md).

## Long-form and Substack imports

`metadata.source.platform` accepts `substack`. Its account is the normalized
publication origin; `post_id` is the source article slug, and `url` and
`created_at` retain its original location and date. Slug or publication-domain
changes can create a separate import; a connection does not prove ownership.

Article titles/subtitles are ordinary signed Markdown, not a separate body format.
Long articles use the same sealed-file format, 16 KiB header cap and 300 KiB
file/wire budget. Any format upgrade creates new signed bytes and a new file ID.

Public-feed copies include an excerpt notice. A later full export can create a
private immutable revision, preserving the original source provenance and
ancestry. It never automatically publishes that revision, even if its feed-copy
ancestor was shared. Withdrawn roots cannot be revived by reimport.

Mobile serving additionally requires fresh native power, Wi-Fi, cost, and foreground observations. Saved seeding settings cannot override these requirements. See [mobile policy](MOBILE.md).
