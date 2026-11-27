# MDT experimental protocol v1

This describes the implemented prototype. It is not a finalized interoperable
standard. The earlier exploration contains longer-term designs that are not yet
implemented, including device delegation and account proofs.

## Signed Markdown

A new document is UTF-8: `+++` plus LF, a TOML 1.1 header, LF plus `+++` plus LF,
and the exact Markdown body. Legacy JSON headers surrounded by `---` plus LF
remain accepted. The opening delimiter selects the encoding; arbitrary YAML is
not accepted. New writes and exports use TOML. Existing retained files are not
rewritten on open or rebuild.

The first closing delimiter after a syntactically complete TOML header ends the
header; a delimiter line inside a multiline TOML string is part of that string.
Headers remain limited to 16 KiB. Duplicate/unknown fields and values of the
wrong type are rejected. Comments and header whitespace are not authenticated.
Body bytes must not change, including line endings, trailing spaces, and Unicode
normalization. Ordinary Markdown readers can show the text, but front-matter
hiding depends on the reader.

The header contains `metadata`, `id`, and `signature`. Metadata contains:

| Field | Encoding |
| --- | --- |
| `format` | `mdt.post.v1` |
| `author` | Ed25519 public key, 32 bytes as lowercase hex |
| `name` | Nonblank display name, at most 80 UTF-8 bytes |
| `created_at` | Integer Unix seconds, at most JavaScript's safe integer limit |
| `nonce` | 16 random bytes as hex |
| `reply_to` | Referenced post ID; absent in TOML when canonical JSON is `null` |
| `source` | Importer's source attribution table, absent when canonical JSON is `null`; not an account proof |
| `attachments` | Array of `{hash, name, mime, size}` descriptors |

Canonical bytes are `MDT signed post v1` followed by a NUL byte, followed by
RFC 8785 JSON canonicalization of `{metadata, body}`. The ID is SHA-256 of these
bytes as lowercase hex. The signature is strict Ed25519 over the same bytes,
encoded as hex. Neither the ID nor signature is included in the signed payload.

TOML is another representation of this same **v1** data model, not a new signing
protocol. The header root contains `id`, `signature`, and the `[metadata]` table;
media uses `[[metadata.attachments]]`, and imports use `[metadata.source]`.
An empty attachment list is `attachments = []`. Missing optional fields become
the existing canonical JSON `null` fields; do not omit those fields from the
signed JSON. `created_at` remains integer Unix seconds for signature compatibility.
Source timestamps remain quoted strings. TOML native dates, floats and strings
are not accepted in integer fields. Equivalent JSON/TOML headers yield identical
IDs, signing bytes and signatures without the private key.

```mermaid
flowchart LR
    TOML[TOML header + Markdown] --> Typed[Validated v1 metadata + exact body]
    JSON[Legacy JSON header + Markdown] --> Typed
    Typed --> JCS[Existing canonical JSON + domain prefix]
    JCS --> Verify[SHA-256 ID and Ed25519 verification]
```

Peer/API document exchange stays JSON, so this file-encoding change does not
change `mdt/posts/1`. Older applications that only parse JSON front matter need
an upgrade to open new TOML files directly.

Authorship is one key per profile in this version. Changing a name affects future
documents only. There is no claim that a signature proves factual truth or a
social account identity. `source` fields are assertions signed by the importer.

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

The iroh ALPN is `mdt/posts/1`. Transport keys are distinct from author signing
keys. `mdt1:` tickets contain base64url JSON with an endpoint address, author key,
name, and persistent database epoch; the author signs the typed JSON encoding
prefixed by `MDT peer ticket v1` and NUL. The ticket signature binds the endpoint
to that author key, not to a verified human or platform account.

The peer opens a bidirectional QUIC stream, writes a JSON request, and finishes
its send half. Requests include `{"request":"pull_author","author":"…","after":0}`,
`{"request":"get","id":"…"}` and `{"request":"blob","hash":"…"}`.
Legacy `pull` is still served for older clients. Pull replies are JSON
`{posts,next,more}`; blob replies are original bytes terminated by stream FIN.
Only blobs referenced by public, unblocked posts may be served.

Each database has an append-only public log and stable numeric cursor. A cursor
is scoped to the remote endpoint, database epoch and selected author. A whole post batch is
verified before the insert/cursor transaction commits. Repeated delivery is
idempotent by content ID. Accepted public posts may be re-offered by that replica.
Local imports stay out of the public log until explicitly shared.

| Bound | Current value |
| --- | --- |
| New body / imported body / `.md` file | 16 / 256 / 300 KiB |
| Header | 16 KiB |
| Canonical signed bytes | 299 KiB, including JSON escaping |
| Attachments | 8; 50 MiB each; 100 MiB total per post |
| Local post data / media data | 512 MiB each; at most 100,000 posts |
| Peer ticket / request | 16 KiB / 1 KiB |
| Response | 600 KiB maximum; pages target 512 KiB and 32 posts |
| Work per sync | 256 post pages, 100 missing file candidates, 128 MiB media |
| Incoming connections | 2 light / 16 full, maximum 120 seconds each; off refuses new sessions |
| Network operation timeout | 20 seconds; 90 seconds for one media stream |
| Feed page | 50 posts, keyset pagination |

Quota exhaustion stops acceptance with an error. Automatic retention/eviction,
resumable byte-range media transfers, native mobile background lifecycle,
abuse-resistant distributed discovery, deletion events, and delegated account identity remain
future work. Bounded tracker discovery, provider lookup and social account adapters are implemented separately. Public iroh relay/discovery services are used in normal mode;
`--local-only` binds loopback without external discovery or relays.

## Durable portable storage

Signed v1 files are now retained automatically in account/date/content-ID directories. The app, CLI, imports and peer downloads use the same file store. A private checksummed JSON transaction journal preserves local visibility, publication requests and delivery state; the core SQLite index can be rebuilt from these files without re-signing documents. Editable settings use TOML. See [FILES.md](FILES.md) for the implemented layout, recovery rules, bounded bundles and explicit draft/outbox lifecycle. The earlier identity proposal does not change this v1 wire protocol.

## Scoped replication and serving budgets

The `mdt/posts/1` request set includes `{"request":"pull_author","author":"<64 hex public key>","after":0}`. Responses retain the existing `SyncPage` shape, with global sequence values filtered through an `(author, seq)` index. A receiver checks that **every** returned post has the requested author before verifying/committing the page. Cursor keys include the requested author, transport endpoint and epoch. Gaps in a global sequence are normal; an empty terminal page leaves the cursor unchanged.

Legacy `pull` is still served within local budgets. Current clients always send `pull_author` and require updated servers; unsupported requests fail rather than falling back to a broad replica dump. Normal sync requests the ticket owner's author key; explicit replica retrieval supplies the original author's key. Media repair during sync is limited to that author. Targeted `get`/`blob` remain available for content-addressed retrieval.

Uploads share node-wide request and byte token buckets, plus per-session byte limits. Exhaustion terminates the request/connection in this protocol version; there is no structured busy/retry-after wire reply yet. Previously committed pages survive, and the next sync resumes from the saved cursor. Media larger than the serving budget remains pending; media transfer still restarts whole files. See [seeding controls](CLI.md#selective-replication-and-seeding).
