# Portable MDT files and a rebuildable filesystem

**Status: design proposal, November 27, 2026.** This document proposes the next format and storage architecture. It does not change the implemented `mdt.post.v1` protocol. The examples below are illustrative, with deliberately incomplete IDs/signatures; they are not valid signed posts.

**Implementation update:** The v1 filesystem, private journal, rebuild, bundles, drafts and opt-in publishing queue are now implemented. See [the maintained file documentation](../FILES.md) and [rollout plan](../plans/portable-files/README.md). The v2 envelope, YAML and delegated identity sections below remain proposals.

## Problem and recommendation

An MDT post should survive the app, its database, its tracker, and the company maintaining any of them. A person or agent should be able to open a Markdown file, understand its content and provenance, verify its signature, and import it without finding a separate database row.

Make **portable, immutable signed files the durable content store**. Use SQLite as the transactional query index, full-text search index and working cache. Store editable drafts separately. Publish through the same signing/outbox pipeline whether the author uses the app, CLI, or an explicitly enabled directory watcher.

The user has chosen **Markdown + adjacent media + an optional bundle**. A single Markdown file contains the text, signed media manifest, signing key, identity material and available provenance evidence. Media bytes live beside it. A standard ZIP bundle carries both when a literal single downloadable file is needed.

Recommended decisions:

| Question | Recommendation |
| --- | --- |
| File extension | Ordinary `.md`; use `post.md` within a post directory |
| Metadata | Conventional front matter, using a tightly specified YAML subset that maps to JSON |
| Signature input | Canonical typed metadata plus the exact Markdown body, using JCS and Ed25519 |
| Post identifier | SHA-256 of the signed payload, independent of location and filename |
| Account identifier | Stable identifier derived from an account's genesis identity document; public keys are signers, handles are labels |
| UUID | Optional account convenience identifier; never the sole ownership proof |
| Primary directories | Stable account ID, UTC date, immutable post content ID |
| Handle-based organization | Generated browse/export view; renaming a handle never changes a signed post |
| Database | Rebuildable projection of retained files and durable local state |
| Agent publication | Explicit CLI publish; optional watched `outbox/`, with drafts elsewhere |
| Crossposting | Separately authorized local delivery targets; never inferred from arbitrary imported metadata |
| Existing files | Keep verifying and serving v1 exactly; introduce incompatible semantics under a new version |

```mermaid
flowchart LR
    Human[Text editor] --> Draft[Editable Markdown draft]
    Agent[Agent] --> Draft
    UI[MDT composer] --> Draft
    Draft --> Publish[Validate · resolve · hash media · sign]
    Publish --> Files[Immutable post.md + media]
    Files --> Index[SQLite / FTS projection]
    Index --> UI
    Files <--> Peers[Peers / public cache]
    Files --> Bundle[Portable ZIP bundle]
    Intent[Durable local publication intent] --> Publish
```

## What exists today

First-hand inspection of the repository found:

- `crates/mdt-core/src/document.rs` already exports `---`, a pretty-printed JSON header, `---`, then the exact Markdown body. JSON is a restricted YAML subset. The header contains metadata, ID and an Ed25519 signature. v1 does not parse general YAML.
- Signatures cover a domain-separated JCS representation of `{metadata, body}`. The content ID is SHA-256 of the same bytes. Header formatting can change; body bytes cannot.
- v1 identifies the author directly by an Ed25519 key. Display names and imported source fields are signed assertions. It does not yet have a stable account root, delegated device keys or portable proof of historical provider authorship.
- SQLite currently owns the canonical documents, publication log, import deduplication and delivery state. Markdown is an export, not the primary store.
- Media already has signed hashes, lengths, filenames and MIME types. Exported media is adjacent to the Markdown file.
- Public imports and private local archive copies are distinct. Importing a signed document does not itself authorize making the local copy available to peers.
- Publication already has durable idempotency keys and an atomic social outbox. A filesystem implementation must preserve those properties.
- The new tracker verifies Bluesky account bindings against the authoritative PDS. A cached HTTPS verification result is not, by itself, a portable offline proof of that social identity.

Relevant maintained documentation: [current wire format](../PROTOCOL.md), [identity rules](../IDENTITY.md), [tracker behavior](../TRACKER.md), [agent CLI](../CLI.md).

## Markdown compatibility

Front matter between `---` lines is a familiar convention supported by tools such as Jekyll. It is an extension, however, rather than a universal CommonMark metadata feature. A basic Markdown renderer can display the header as text/headings instead of hiding it. The body remains ordinary Markdown. We should promise **text and Markdown readability**, not identical rendering in every reader. [Jekyll front matter](https://jekyllrb.com/docs/front-matter/), [CommonMark specification](https://spec.commonmark.org/0.31.2/).

| Encoding | Strength | Cost |
| --- | --- | --- |
| JSON inside front matter, as today | One unambiguous parser and excellent agent interoperability | Verbose for hand editing |
| Restricted YAML front matter | Familiar, compact, easy to inspect | Requires an explicitly constrained parser and cross-language fixtures |
| Metadata in an HTML comment | Usually hidden by ordinary Markdown renderers | Less integration with front-matter tooling; comment escaping needs care |
| Sidecar metadata only | Leaves the Markdown body untouched | A lone `.md` loses signature and identity context |

Recommend restricted YAML for the human-facing next version, with JSON as an equally valid encoding of the same metadata model. Retain JSON-only v1 parsing. Do not silently make the old signature domain accept a different data model.

The parser must reject duplicate mapping keys at every depth, custom tags, anchors, aliases, merge keys, non-string mapping keys, nonfinite/floating-point numbers and implicit date objects. Schema fields determine types; timestamps are quoted strings. Integers must fit the interoperable JSON safe range. Unknown core fields are rejected; named extensions have their own explicit rules.

JCS supplies deterministic JSON serialization, including object-key order, while retaining Unicode strings without normalization. It does not define a Markdown normalization rule. [RFC 8785](https://www.rfc-editor.org/rfc/rfc8785.html).

Use UTF-8 without a BOM. Newly authored files use LF. The body begins immediately after the closing delimiter's LF. Preserve its trailing newline, spaces and Unicode exactly. Normalize an **unsigned draft** if desired before signing; never normalize an existing signed body during verification. Header comments/spacing are outside the semantic model and are not authenticated content.

MDT extensions remain optional rendering features: Mermaid stays in fenced code, math stays literal text when unsupported, and media uses ordinary relative Markdown links. Do not execute MDX, HTML scripts, or plugins just because a file requests them.

## The proposed post envelope

An example of the human-facing shape follows. `format: mdt.post.v2-draft` makes its proposal status explicit; the final version string and complete schema require a separate implementation step.

````yaml
---
format: mdt.post.v2-draft
id: "sha256:<post-content-id>"
metadata:
  account: "mdt:<genesis-document-hash>"
  signer: "ed25519:<public-key>"
  created_at: "2026-11-27T05:40:00.000Z"
  signed_at: "2026-11-27T05:40:00.000Z"
  nonce: "<16-random-bytes-as-lowercase-hex>"
  distribution: public
  author:
    name: "Chris"
    bluesky:
      did: "did:plc:fvfdugmhgbbvxjppo2kkveq2"
      handle: "crs.land"
  identity:
    genesis: "<embedded structured genesis document, not a URL>"
    authorization: [] # Empty only when the genesis key signs directly.
  relations:
    reply_to: null
    revises: null
    root: null
  provenance:
    kind: native
  attachments:
    - hash: "sha256:<media-digest>"
      path: "media/<media-digest>.png"
      name: "diagram.png"
      media_type: "image/png"
      size: 18241
      alt: "A diagram of the MDT file flow"
  evidence: []
  extensions: {}
signature:
  algorithm: ed25519
  value: "<128-lowercase-hex-characters>"
---
A post is a document you can keep.

![A diagram of the MDT file flow](media/<media-digest>.png)

```mermaid
flowchart LR
  File --> Index
  File --> Peer
```
````

The outer example is schematic: the `genesis` placeholder becomes a validated object, not a string, in actual files. A complete signed fixture with real hashes must accompany the implemented schema.

### Field semantics

| Field | Meaning |
| --- | --- |
| `format` | Exact version/schema discriminator; included in signed bytes |
| `id` | Digest of the signed payload; excluded from that payload to avoid self-reference |
| `account` | Stable MDT account identity, independent of current device key and handle |
| `signer` | Key that actually signed this document |
| `created_at` | Author-claimed content creation time; never a trusted external timestamp |
| `signed_at` | Signer-claimed signing time; useful for imports but also not an external timestamp |
| `nonce` | Distinguishes deliberate repeated posts with identical text and times |
| `distribution` | Signed intent: `public` permits redistribution; `local` is an archival artifact and does not grant it |
| `author` | Display snapshot and optional social identity claims at signing time |
| `identity` | Embedded genesis and signer authorization material needed to verify account control |
| `relations` | Immutable content-ID references; references do not embed an entire conversation |
| `provenance` | Native authorship or an explicitly described import/derivation |
| `attachments` | Signed media hashes, lengths, relative paths, display names and descriptions |
| `evidence` | Typed, bounded, embedded evidence with independently specified verification rules |
| `extensions` | Namespaced signed data; unknown critical extensions prevent acceptance |
| `signature` | Algorithm and signature over the defined payload |

`distribution: local` does not encrypt anything. Anyone holding the file can read it. It prevents an ordinary importer or tracker from mistaking an archive signature for public distribution authorization. All posts admitted to the public MDT network use `public`. Sharing a local archival artifact creates a new signed public event with a derivation reference; it does not silently alter the old file.

Filesystem location, relative paths to other **posts**, tracker hosts, download progress, local read state, moderation preferences and OAuth secrets do not belong in the signed post. Attachment paths are an exception: they are portable paths within this post's own directory and make ordinary Markdown media rendering work.

### Signing and content addressing

For this proposed version:

```text
payload = {format, metadata, body}
bytes   = UTF8("MDT signed post v2\0") || JCS(payload)
id      = "sha256:" || lowercase_hex(SHA256(bytes))
sig     = Ed25519.sign(signing_key, bytes)
```

The draft format marker above is for documentation only; implementations must not sign it under the final v2 domain. Freeze the final discriminator/domain together with test vectors.

The signature algorithm must match the signer's key type. Reject an altered body, a metadata change, an ID mismatch or an unsupported required algorithm. Verify before indexing as valid or offering the file to peers. All embedded identity/provenance objects in metadata are covered by this signature, but their **meaning** still depends on their own evidence checks.

Do not put a post's own ID in its signed body or attachment URL. That creates a circular hash dependency. Store `post.md` inside a directory named after the ID instead; its links can simply use `media/HASH.png`.

Published posts are immutable. An edit creates another signed event, with `revises` pointing to the previous event and `root` to the original event. An original has `root: null`, interpreted as its own computed ID. Verify an edit's authority against the referenced account before treating it as a replacement. If the prior event is unavailable, retain the new document with an unresolved relation. Concurrent edits remain branches rather than silently trusting the latest claimed timestamp.

Deletion needs a separate signed tombstone event. Removing a local file evicts that copy; it does not revoke an author key or guarantee deletion from replicas.

## Identity: stable accounts, keys and handles

Bluesky remains the canonical **social identity and mention namespace**. An account with Bluesky uses its DID for stable social references and its current verified handle for display. Handles can change; the AT Protocol requires checking their relationship to DIDs in both directions. [AT Protocol handles](https://atproto.com/specs/handle), [DID documents](https://atproto.com/specs/did).

An MDT account must also work without Bluesky. Recommend a self-certifying account identifier derived from a small immutable genesis document:

```json
{
  "format": "mdt.identity-genesis.v1-draft",
  "root_key": "ed25519:<public-key>",
  "nonce": "<random-account-nonce>"
}
```

Its canonical, domain-separated digest becomes `mdt:<hash>`. A file embeds this genesis document, so it can validate the ID independently. Signing directly with the genesis key is the minimal form. Later, a root-signed authorization certificate grants a device key permission to sign posts for that account. The certificate binds the account ID, device key, allowed event kinds, validity interval and serial. An unverified self-asserted UUID cannot supply that authorization.

A UUID may be assigned as a convenience identifier in profile metadata or local APIs. It must be paired with the account's genesis hash when used for lookup. It cannot replace the cryptographic identity: someone else can put the same UUID in a file. Avoid giving every post both a UUID and a content ID unless a concrete feature needs both.

This separates:

```mermaid
flowchart TD
    Root[Genesis document] --> Account[Stable MDT account ID]
    Root --> Authority[Authorized device signing keys]
    Authority --> Post[Signed post]
    Proof[Verified provider binding] --> DID[Bluesky DID]
    Proof --> Account
    DID --> Handle[Current handle, e.g. crs.land]
    Account --> Folder[Stable storage directory]
    Handle --> Browse[Human-friendly browse / export view]
```

A handle rename does not move the primary identity or change old files. An old file's handle is a historical display claim, not proof that the same person owns that hostname today. X account IDs and hashed aliases remain supplemental, separately verified links. They never become the default mention identity.

### What one file can prove

| Claim | Available from one file? |
| --- | --- |
| This exact text/metadata was signed by this key | Yes, with a valid embedded key/signature |
| This key is authorized by the embedded MDT account root | Yes, with a valid authorization chain |
| These are the expected media bytes | The expected digest/length is known; checking bytes needs the media |
| This is the original text of an imported provider post | Only with sufficient independently verifiable source evidence; an importer's assertion is weaker |
| This key currently belongs to `crs.land` | Requires authoritative current identity verification, or a specifically trusted attestation with freshness limits |
| The post really existed at the claimed time | Not from an author-controlled timestamp alone; an external timestamp/receipt supplies a different guarantee |
| No key revocation or newer correction exists anywhere | No; an offline file cannot prove the absence of later events |
| The complete reply thread is available | No; IDs identify related posts but do not create their contents |

Self-contained verification means the file needs no hidden database row. It cannot mean omniscient current identity, guaranteed truth, or infinite embedded history. The UI should distinguish **signature valid**, **account authorization valid**, **social binding verified as of a time**, **source asserted**, and **media missing**.

Bound identity bundles and reject loops, excessive chains and unsupported certificates. Root recovery/rotation and revocation require their own reviewed identity-event rules before shipping delegated identity. For the first filesystem phase, preserve the existing key identity rather than inventing a partial recovery system.

## Provenance and imported history

Native content and imported content must remain distinguishable. An import should preserve:

- Provider namespace and stable account ID (Bluesky DID or X numeric ID).
- Provider record URI/ID, original URL and source creation time.
- Import time, importer MDT account and transformation name/version.
- Hash of the original record; optional embedded original record/evidence when size permits.
- A derivation relation if converted from an existing MDT event.

The importer signs **its representation and attribution**. That does not manufacture the original author's signature. A source-record hash without the record establishes a reference, not authenticity. A copied DID document or unsigned API JSON response is not sufficient proof of account ownership merely because it appears in the front matter.

For a verified Bluesky import, define a separate evidence profile for repository signatures, record inclusion and historical identity keys, or a clearly identified trusted attestation. Do not label an ordinary OAuth import as a cryptographically proven historical statement. Stronger evidence can be carried later in separate evidence events without mutating the original post.

Provider delivery receipts live outside the original event: a post cannot contain a receipt for a crosspost that has not happened yet. Durable local receipts link the MDT ID to provider record IDs/URLs and distinguish pending, sent, failed and uncertain delivery.

## Filesystem layout

Recommended canonical tree:

```text
MDT/
├── library/                         # Durable public, signed content
│   ├── accounts/
│   │   └── <account-id>/
│   │       ├── identity/            # Versioned immutable identity records
│   │       └── posts/
│   │           └── 2026/11/27/
│   │               └── <post-content-id>/
│   │                   ├── post.md
│   │                   └── media/
│   │                       └── <sha256>.png
│   └── aliases.json                 # Generated convenience index; not authority
├── drafts/                         # Editable, unsigned working files
│   └── <account-id>/my-next-post.md
├── outbox/                         # Optional explicitly enabled publish queue
│   └── <request-uuid>/
│       ├── post.md
│       └── media/photo.png
└── .mdt/                           # Local state; excluded from shared exports/Git
    ├── config.json
    ├── private/imports/            # Local archive copies, not publicly served
    ├── state/                      # Durable private intent/preferences/receipts
    │   ├── publish/
    │   ├── deliveries/
    │   ├── follows/
    │   └── blocks/
    ├── cache/                      # Disposable, rebuildable
    │   ├── index.sqlite
    │   ├── thumbnails/
    │   └── scans/
    ├── tmp/
    └── quarantine/
```

Represent IDs in paths using a single portable encoding, such as lowercase hexadecimal digests without URI prefixes. File/directory names are routing hints. Verify metadata rather than trusting a path to identify its author. Shard by the signed UTC creation date for browsing; never use an imported locale-formatted date or arbitrary user input as a path.

A post directory avoids a self-reference in media links, allows copying one directory to carry a complete post, and permits generic Markdown readers to show nearby media. Copying just `post.md` retains the verifiable document and manifest; missing media remains explicit and can be retrieved by hash.

For handle-oriented browsing, the app and `mdt path @crs.land` resolve the verified handle to the canonical account directory. An optional export view can use `people/crs.land/YYYY/MM/DD/<id>/post.md`. It is a view/copy, not a second authority. Avoid mandatory symlinks: Windows permissions, mobile sandboxes and archive extraction make them a poor interoperability requirement.

A local content-addressed blob pool may deduplicate media across posts. Adjacent media paths must still be usable by ordinary tools: materialize copies or hardlinks when supported. Do not require a symlink outside the exported post directory. Changed hardlinked bytes fail hash verification and must be marked invalid, not re-signed implicitly.

Keys remain in protected device storage, with an explicit recovery/backup mechanism later. OAuth credentials and private contacts are never placed in the public tree. Backing up `library/` preserves retained content, not the ability to sign as an account or recover private contacts.

### Bundles

Use a standard ZIP with an explicit extension such as `.mdt.zip`:

```text
post.md
media/<sha256>.png
```

Optional bundle manifests list contents but do not replace per-document signatures. A collection bundle preserves the public library tree. Verify documents after extraction; reject path traversal, absolute paths, symlinks, duplicates, oversized expansion and digest mismatches. Missing optional files produce a partial-import report rather than silently substituting content.

## Rebuilding SQLite

Define the rebuild guarantee precisely: **given all retained signed files plus durable local state, MDT can recreate its local content index and local preferences without provider access.** It cannot recreate missing attachments, deleted files, OAuth tokens, private keys, or unrecorded provider delivery outcomes.

A full rebuild should:

1. Open a fresh temporary database with the current schema.
2. Traverse permitted roots without following symlinks outside them.
3. Parse bounded files, verify signatures and account authorization, and index valid records by immutable ID.
4. Deduplicate by ID; preserve revisions/relations even when their targets have not arrived.
5. Check local attachment presence and hashes, recording missing/corrupt media.
6. Apply durable follows, blocks, publication intent and delivery receipts from private local state.
7. Build feed and full-text indexes in bounded batches, then atomically switch to the new index after completion.
8. Report corrupt, unsupported and unresolved files separately; never quietly publish them while rebuilding.

Normal UI reads use SQLite. The app does not reread every Markdown file on every render. Filesystem notifications trigger incremental indexing; startup and periodic bounded scans reconcile missed events. Fingerprints, file IDs, size and modification time can skip unchanged files in a trusted local scan, but new/imported bytes always require cryptographic verification before becoming trusted.

```mermaid
sequenceDiagram
    participant Writer as App / CLI / watcher
    participant Disk as Durable files and intent
    participant DB as SQLite projection
    participant Peer as Network
    Writer->>Disk: Record intent and staged signed bytes
    Writer->>Disk: Verify media; atomically install immutable post directory
    Writer->>DB: Commit index and delivery state
    Writer->>Disk: Record committed publication result
    Writer->>Peer: Announce / deliver authorized public event
    Note over Disk,DB: After a crash, reconcile durable intent and files by request ID
    Note over DB,Peer: Reindexing never blindly repeats uncertain provider sends
```

There is no atomic transaction spanning arbitrary filesystem writes and SQLite. Use a durable write-ahead publication intent and recovery procedure, stage files on the destination filesystem, flush required files/directories, atomically rename, then index. Treat installed files plus intent as recoverable even if the SQLite commit failed. Only report success after the durable event and its local publication decision are recoverable.

Keep delivery ambiguity conservative: if a provider may have accepted a send before the process died, rebuilding must preserve `uncertain`, not retry automatically. Do not lose a successfully signed event's ID/nonce when retrying the same request.

## Agents and optional watched publication

Proposed commands below are **not implemented yet**:

```sh
mdt library init ~/MDT
mdt draft new --account @crs.land
mdt publish ~/MDT/drafts/<account-id>/my-next-post.md --idempotency-key agent-job-42
mdt ingest /path/to/post.md
mdt ingest /path/to/post.mdt.zip
mdt index rebuild --root ~/MDT
mdt path @crs.land
mdt watch --root ~/MDT --publish-outbox
```

The existing `mdt post`, `import`, `verify`, `query` and `fetch` commands remain supported; new commands can be aliases/extensions once the lifecycle is defined. JSON output should expose request ID, post ID, verification details, missing media and publication/delivery status. An agent should never need to calculate a signature or access a private key itself.

Default behavior:

- Saving or editing a file in `drafts/` does not publish it.
- Ingesting a file indexes it without escalating a local artifact to public distribution.
- Editing a sealed `library/` file produces a verification error and recovery option; the watcher never automatically re-signs it.
- Only an explicitly enabled `outbox/` for an explicitly configured local account can request automatic signing/publication.
- The watcher ignores temporary files and consumes a completed directory by atomic rename or an explicit `.ready` marker. Debouncing alone is not a reliable completion signal.
- The outbox request directory UUID is the idempotency key. Reusing it with changed content is a conflict, not an instruction to post twice.
- Validation checks media/path limits, account ownership, body size and publishing policy before signing.
- The default watcher destination is MDT. X/Bluesky delivery requires an explicit allowed destination policy; arbitrary signed or imported content cannot grant that permission.
- No shell command, hook, package install, remote include, plugin execution or secret-file read is triggered by metadata.

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Ready: explicit CLI/UI action or outbox readiness
    Ready --> Rejected: invalid input / missing media / policy
    Ready --> Sealed: validate, resolve, hash and sign once
    Sealed --> Indexed: durable files and local index
    Indexed --> Available: authorized public distribution
    Available --> DeliveryPending: separately authorized crosspost
    DeliveryPending --> Sent: provider receipt
    DeliveryPending --> Failed: definite failure
    DeliveryPending --> Uncertain: response lost / crash after send
    Uncertain --> Sent: reconcile provider receipt
    Available --> Draft: create an editable revision copy
```

Watching an outbox is a standing publishing capability. The app should show when it is enabled and which account/destinations it controls. An agent granted write access to that queue can cause publication; placing content elsewhere cannot. Filesystem permissions and agent workspace access therefore matter more than trusting a `publish: true` field in an arbitrary document.

## Git and portability

The public library is suitable for Git: immutable text files, ordinary media files and deterministic paths. Git commits are optional transport/history; Git is not the author-signature authority. Users should not need Git to run MDT.

Exclude private state, contacts, credentials, caches, drafts and publication queues from public repositories by default. Configure signed `post.md` files to avoid automatic line-ending conversion (`-text` in `.gitattributes`); a formatter or CRLF conversion changes signed body bytes. Media is binary. Large media can use a separate store, but an LFS pointer is not the signed media bytes and must not be reported as a complete attachment.

A private local block/follow list belongs in durable private state, not a public post. Rebuilding the DB should preserve it. Deleting the cache directory should be safe; deleting the state directory has a different, explicit meaning.

## Migration and limits

Implement this in stages instead of changing file syntax, identity, storage and publication simultaneously:

1. Mirror existing v1 documents and media into an immutable directory tree. Add export/rebuild fixtures and compare the reconstructed public/private catalog against SQLite.
2. Persist publication intent, follows/blocks and delivery receipts independently of the disposable index. Make the write pipeline crash-recoverable.
3. Switch retained document reads/writes to the file-authoritative model after parity and interruption tests pass. Preserve v1 signatures and IDs exactly.
4. Finalize the v2 schema and identity evidence rules with real cross-language fixtures, then add dual-format readers. Do not re-sign somebody else's v1 post as a v2 original.
5. Add the opt-in outbox watcher using the existing idempotent publish API. Expand supported events only after their authority and conflict rules are specified.

Existing imported copies stay local during migration. Moving a directory, rebuilding a cache, reconnecting a provider or upgrading a parser must not implicitly publish private history. Imported source-date preservation, blocked authors and uncertain delivery records need explicit parity checks.

Start with existing body/media limits. Evaluate a bounded larger metadata header only after measuring embedded identity evidence. Do not promise arbitrary proof-history sizes or unbounded nested metadata. An unknown future version may be retained as an opaque file, but it is not a verified/servable MDT post until a compatible verifier exists.

## Implementation checklist

- [x] Inspect the current signed document, identity, storage and publication paths.
- [x] Compare Markdown front matter, identity and canonicalization conventions.
- [x] Confirm Markdown + adjacent media + optional bundle with the user.
- [x] Specify file authority, identity boundaries, provenance guarantees and publication lifecycle in this proposal.
- [ ] Agree on restricted YAML vs the existing JSON-only front matter for the next version.
- [ ] Freeze identity genesis, delegation and revocation rules separately from convenience UUIDs.
- [ ] Define exact schemas, version domains, extensions and size/depth limits.
- [ ] Produce genuine signed interoperability fixtures and media bundles.
- [x] Implement the v1 file mirror and deterministic rebuild tool.
- [x] Implement durable local intent/preferences/receipts and crash recovery.
- [x] Verify optional public circle IDs and labels with the existing file signature, and rebuild private subscriptions from local state. [Circle format](../PROTOCOL.md#public-posts-addressed-to-circles)
- [ ] Implement dual-format verification and migration parity checks.
- [x] Add the explicit publish-outbox watcher and agent command schemas.
- [ ] Validate desktop/mobile filesystem behavior and document recovery workflows.

## Validation checklist

- [ ] A generic text editor opens the file, and a Markdown reader renders its body and relative media.
- [ ] Rust and JavaScript produce the same IDs and signatures for Unicode, nulls, timestamps and extensions.
- [ ] YAML key reordering/spacing leaves signatures valid; body changes, duplicate fields and metadata tampering fail.
- [ ] A single copied `post.md` verifies without the source database and reports missing media accurately.
- [ ] A ZIP round-trip carries all bytes and rejects traversal, symlinks, duplicate members and expansion bombs.
- [ ] Handle changes, account-key delegation and two conflicting identity claims do not rewrite history or silently change ownership.
- [ ] Provider imports distinguish source assertions from independently verified evidence.
- [ ] Rebuild produces the same feed, search, visibility, follows, blocks and delivery uncertainty from retained files/state.
- [ ] Crashes at every file/DB boundary recover without duplicate IDs or automatic duplicate provider sends.
- [ ] Watcher duplicate events, partial writes, atomic renames and mutated request IDs behave predictably.
- [ ] Reindexing, sync downloads and editing sealed files cannot trigger new publication.
- [ ] No private identifiers, keys, OAuth tokens or local paths leak into public exports.
- [ ] Benchmark cold rebuild and incremental indexing at 1k, 10k and 100k posts on desktop and mobile.

## References

- [Implemented MDT protocol](../PROTOCOL.md) and [tracker trust model](../TRACKER.md).
- [CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/): standard Markdown parsing.
- [Jekyll front matter](https://jekyllrb.com/docs/front-matter/): a widely used metadata convention.
- [RFC 8785](https://www.rfc-editor.org/rfc/rfc8785.html): JSON canonicalization.
- [AT Protocol handles](https://atproto.com/specs/handle) and [DIDs](https://atproto.com/specs/did): mutable names versus stable social identity.

The v1 file store and rebuild parity tests are implemented. A future wire-format revision should build on those results without changing the signatures or IDs of retained v1 documents.
