# MDT experimental protocol: signed documents v1/v2 and withdrawals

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
| `format` | New documents: `mdt.post.v2`; legacy `mdt.post.v1` remains valid |
| `author` | Ed25519 public key, 32 bytes as lowercase hex |
| `name` | Nonblank display name, at most 80 UTF-8 bytes |
| `created_at` | Integer Unix seconds, at most JavaScript's safe integer limit |
| `nonce` | 16 random bytes as hex |
| `reply_to` | Referenced post ID; absent in TOML when canonical JSON is `null` |
| `source` | Importer's source attribution table, absent when canonical JSON is `null`; not an account proof |
| `attachments` | Array of `{hash, name, mime, size}` descriptors |
| `revision` | Optional v2 `{root, parents}`; absent for originals, never serialized as JSON null |
| `withdrawal` | Present only on `mdt.withdrawal.v1` records: `{root, scope: "post"}`; omitted entirely from v1/v2 posts |

Canonical bytes are `MDT signed post v1` or `MDT signed post v2`, matching the metadata format, followed by a NUL byte and
RFC 8785 JSON canonicalization of `{metadata, body}`. The ID is SHA-256 of these
bytes as lowercase hex. The signature is strict Ed25519 over the same bytes,
encoded as hex. Neither the ID nor signature is included in the signed payload.

TOML and legacy JSON front matter represent the same typed data. Existing v1
signatures retain their exact encoding; adding revision metadata requires v2. The header root contains `id`, `signature`, and the `[metadata]` table;
media uses `[[metadata.attachments]]`, and imports use `[metadata.source]`.
An empty attachment list is `attachments = []`. Missing `reply_to` and `source` become
the existing canonical JSON `null` fields; do not omit those fields from the
signed JSON. An absent `revision` is omitted from canonical JSON entirely, preserving v1 IDs. `created_at` remains integer Unix seconds for signature compatibility.
Source timestamps remain quoted strings. TOML native dates, floats and strings
are not accepted in integer fields. Equivalent JSON/TOML headers yield identical
IDs, signing bytes and signatures without the private key.

```mermaid
flowchart LR
    TOML[TOML header + Markdown] --> Typed[Validated metadata + exact body]
    JSON[Legacy JSON header + Markdown] --> Typed
    Typed --> JCS[Existing canonical JSON + domain prefix]
    JCS --> Verify[SHA-256 ID and Ed25519 verification]
```

Peer/API document exchange stays JSON under `mdt/posts/1`. Clients, trackers and
web readers must be upgraded to accept v2 documents. Updated clients still verify
and replicate existing v1 records. No existing document is silently converted to v2.

Authorship is one key per profile in this version. Changing a name affects future
documents only. There is no claim that a signature proves factual truth or a
social account identity. `source` fields are assertions signed by the importer.

## Public posts addressed to circles

The signed document's existing `metadata.format` versions the whole file. Circle support is additive. Writers use the unversioned `mdt.audience` directive inside the signed Markdown body. Existing v1 and v2 documents retain their IDs and signatures. An older reader can display the Markdown and verify any document version it already supports. Readers ignore unknown optional audience fields. Changes to required fields or signing rules need a compatible migration and a reader for retained files.

```markdown
<!-- mdt.audience {"id":"K3yq7mV2_nP8sW4x"} -->

Anyone up for a walk?
```

Only the first line carries the directive. The ID represents 96 random bits in 16 unpadded base64url characters. A post addresses one circle. Its ID stays stable through renames. People can correlate public posts sharing an ID, and the post text or its author can give clues about its audience. Earlier experimental posts containing a label remain readable with their original signed bytes.

**Private addresses.** Members can use an address such as `crs.land/o/engineers` from their local roster. The owner’s MDT signing key identifies the creator throughout handle changes. The desktop and agent clients check a named host’s handle against their signing key before accepting an invitation or posting. Slugs are unique per creator, 1–63 lowercase ASCII letters or digits with optional single interior hyphens. Another creator can have an `engineers` group. The full author key also works as the address prefix.

Selecting `crs.land/o/engineers` in the audience picker adds only the circle ID to the post. Typing `#crs.land/o/engineers` in the body publishes a [public tag](#tag-invitations) and leaves the audience selection unchanged.

A personal site can publish a circle page at `https://crs.land/o/engineers` and use `/engineers` for a different page. Publishing that link discloses the group name. Creating a circle in MDT keeps the address private. MDT resolves both the canonical address and a pasted HTTPS circle URL against the device’s joined rosters. The original bare `crs.land/engineers` remains an MDT input alias. Site owners control their own redirects.

**Bluesky verification.** The desktop app and local API require a connected Bluesky account to create or rename circles, manage membership, join, publish, reply, or revise a circle post. MDT checks the stored OAuth grant against the signed-in DID. It verifies the handle in both directions and reads the signed `sh.mdt.actor.identity` record for the MDT key from the account’s personal data server. Each successful check is cached in memory for up to 15 minutes, bounded by the proof’s expiration. Disconnecting removes access to new participation. Reading public posts, syncing encrypted updates, declining and leaving still work.

Discovery can already supply this public identity record. **Verify Bluesky for circles** can create or renew it with permission. The record links a DID to an MDT key. Circle IDs, slugs and rosters stay out of the verification request. The checks govern actions in MDT clients. Public files remain readable by other software, and proof of Bluesky ownership is separate from the signature on a post.

An existing circle with only a signing key keeps its history and ID. Its creator can choose **Save verified address** to share the current handle with members and enable new invitations. The same action updates the roster after a handle change.

**Membership.** In **Network → Circles**, create a group and invite people by MDT author key. Members can inspect the full roster and publish to a joined circle. New invitations appear in the app for acceptance or dismissal. The creator's primary device serializes roster edits and increments the private roster revision. A revision carries the entire current roster, including the creator, up to 64 people. Each current account receives a separate encrypted copy. A removed member receives a removal with an empty roster. Earlier copies on former members' devices remain readable. Copying members into another circle sends new invitations to the selected people. Subsequent edits affect each roster independently.

**Delivery.** Circle sync runs against the configured MDT tracker while the app or agent server is running. Network-enabled profiles check automatically. **Sync circle inbox** enables background delivery on a profile with discovery disabled. **Pause sync** stops polling on that device. The creator must connect once to upload a change. The relay retains the latest update in each recipient slot so members can retrieve it later. Devices using direct exchange can also transfer an encrypted invitation manually.

The owner signs the inner roster with Ed25519. The client seals it separately to each account's converted Curve25519 public key using libsodium-compatible sealed boxes. Subscription choices are signed and sealed to the subscriber's account. The relay accepts signed, monotonically increasing replacements per opaque slot, and requires a recent signature from the receiving account to read its inbox. It stores ciphertext in a separate database table. Public posts, archive receipts, search and peer replication omit circle names and rosters. The relay can observe inbox routing, message size and timing, and can associate an inbox with its account when that account checks for updates. Operators must retain the mailbox database for offline delivery.

**Paired devices.** In **Network → Circles → Pair my devices**, compare the fresh device's MDT public key on both screens. The primary device encrypts the account signing seed for that device. The fresh profile checks the primary account key when importing the capsule. Restart it and sync against the same tracker. Paired devices share the account's signing authority, roster and subscription preferences. This pairing scheme has no individual device revocation. Keep each paired profile protected.

**Feed behavior.** The home feed matches the opaque ID against locally joined rosters and checks the original poster against the current member list. The Following tab additionally applies its author filter. Signed replies and revisions inherit the thread's circle. Ancestry can arrive out of order. Direct reads and public replication remain available, and older clients may show the post in any feed. Circle posts cannot cross-post through MDT to destinations that lack this audience convention.

## Immutable revisions and derived placement

An original identifies its own root through its content ID and omits `revision`.
A v2 revision signs this additional metadata:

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
Original: library/accounts/{author}/posts/{id}/post.mdt
Revision: library/accounts/{author}/posts/{root}/revisions/{id}/post.mdt
Media:    adjacent media/{attachment.hash}
```

The outer hash identifies the original document, not a hash of a changing directory.
Dates, handles, local publication status and revision numbers are not path inputs.
Arbitrary file names and nesting are accepted on import/rebuild; headers select
candidate files even without an MDT extension. Publication authorization lives in
private records and is never inferred from location. A recovered collection without
those records remains private.

## Withdrawal records and retention

[`mdt.withdrawal.v1`](WITHDRAWALS.md) uses a separate signing domain,
`MDT signed withdrawal v1` plus NUL, with the same canonical `{metadata, body}`
envelope. Notices are signed by an author key and scoped to that key plus an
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
| v2 body / imported body / `.mdt` file | 256 / 256 / 300 KiB (v1 native bodies remain 16 KiB) |
| Header | 16 KiB |
| Canonical signed bytes | 299 KiB, including JSON escaping |
| Attachments | 32 for v2, 8 for v1; 50 MiB each; 100 MiB total per post |
| Local post data / media data | 512 MiB each; at most 100,000 posts |
| Peer ticket / request | 16 KiB / 1 KiB |
| Response | 600 KiB maximum; pages target 512 KiB and 32 posts |
| Work per sync | 256 post pages, 100 missing file candidates, 128 MiB media |
| Incoming connections | 2 light / 16 full, maximum 120 seconds each; off refuses new sessions |
| Network operation timeout | 20 seconds; 90 seconds for one media stream |
| Feed page | 50 posts, keyset pagination |

Quota exhaustion stops acceptance with an error. Automatic retention/eviction,
resumable byte-range media transfers, mobile background seeding services,
abuse-resistant distributed discovery, deletion events, and delegated account identity remain
future work. Bounded tracker discovery, provider lookup and social account adapters are implemented separately. Public iroh relay/discovery services are used in normal mode;
`--local-only` binds loopback without external discovery or relays.

## Durable portable storage

Signed documents are retained in metadata-derived author/root/revision directories; legacy dated directories remain readable. The app, CLI, imports and peer downloads use the same file store. A private checksummed JSON transaction journal preserves local visibility, publication requests and delivery state; the core SQLite index can be rebuilt from these files without re-signing documents. Editable settings use TOML. See [FILES.md](FILES.md) for the implemented layout, recovery rules, bounded bundles and explicit draft/outbox lifecycle. The earlier identity proposal does not change this v1 wire protocol.

## Scoped replication and serving budgets

The `mdt/posts/1` request set includes `{"request":"pull_author","author":"<64 hex public key>","after":0}`. Responses retain the existing `SyncPage` shape, with global sequence values filtered through an `(author, seq)` index. A receiver checks that **every** returned post has the requested author before verifying/committing the page. Cursor keys include the requested author, transport endpoint and epoch. Gaps in a global sequence are normal; an empty terminal page leaves the cursor unchanged.

Legacy `pull` is still served within local budgets. Current clients always send `pull_author` and require updated servers; unsupported requests fail rather than falling back to a broad replica dump. Normal sync requests the ticket owner's author key; explicit replica retrieval supplies the original author's key. Media repair during sync is limited to that author. Targeted `get`/`blob` remain available for content-addressed retrieval.

Uploads share node-wide request and byte token buckets, plus per-session byte limits. Exhaustion terminates the request/connection in this protocol version; there is no structured busy/retry-after wire reply yet. Previously committed pages survive, and the next sync resumes from the saved cursor. Media larger than the serving budget remains pending; media transfer still restarts whole files. See [seeding controls](CLI.md#selective-replication-and-seeding).

## Optional contribution-aware retrieval

`mdt/selection/1` provides a bounded availability and contribution-hint probe alongside the unchanged `mdt/posts/1` protocol. New clients rank a randomized provider sample by measured response time and a bounded ratio preference, hedge stalled document requests, and distribute independent attachments across peers. Unknown hints fall back to ordinary retrieval; neither hints nor a positive ratio grant serving permissions or replace signature/hash checks. Local traffic counters are checkpointed to private TOML. See [wire bounds, accounting semantics, and validation](PEER_SELECTION.md).

## Long-form and Substack imports

`metadata.source.platform` accepts `substack`. Its account is the normalized
publication origin; `post_id` is the source article slug, and `url` and
`created_at` retain its original location and date. Slug or publication-domain
changes can create a separate import; a connection does not prove ownership.

Article titles/subtitles are ordinary signed Markdown, not a separate body format.
The v2 limits above support long articles without changing canonical signing bytes,
the 16 KiB header cap, or the 300 KiB file/wire budget. Older clients enforcing
the previous v2 body/media limits or source allowlist require an update to accept
these records. Existing signatures and v1 limits remain unchanged.

Public-feed copies include an excerpt notice. A later full export can create a
private immutable revision, preserving the original source provenance and
ancestry. It never automatically publishes that revision, even if its feed-copy
ancestor was shared. Withdrawn roots cannot be revived by reimport.

Mobile serving additionally requires fresh native power, Wi-Fi, cost, and foreground observations. Saved seeding settings cannot override these requirements. See [mobile policy](MOBILE.md).

## Signed social references

The desktop client uses these Markdown conventions within `mdt.post.v3`.
The existing file signature covers the entire reference. Angle-bracket terms
below stand for lowercase 64-digit hex values. The brackets around the link
labels are literal Markdown.

| Action | Signed representation |
| --- | --- |
| Reply | Set `metadata.reply_to` to the exact parent file ID. |
| Thread | Each part after the first replies to its immediate predecessor. |
| Repost | Entire body `[Repost](mdt://post/<id>)` |
| Quote | Prefix `[Quote](mdt://post/<id>)`, two LF bytes, then the author's Markdown |
| Like | Entire body `[Like](mdt://post/<id>/<target-author>/<target-root>)` |

A like or repost is an original, attachment-free post with no source or reply.
The client counts the distinct signing keys of active public records matching
the exact target, excluding blocked, superseded and withdrawn records. The
target author and root are checked against the target when counting likes.
An unknown target can arrive later. Editing the target creates a new file ID.
References to an unavailable version do not substitute another version.

On disk a like lives under
`library/accounts/<target-author>/posts/<target-root>/likes/<signer>/<like-id>.mdt`.
Placement is a filing convention. The signature establishes the signer. The
public log determines sharing. A received like never makes a private target
public. The client sends signed withdrawals for all of its active matching
records when an author unlikes or undoes a repost. A later like is a new
signed file. A withdrawal cannot erase copies held by others. Counts reflect
the files known to the local peer and can differ until peers synchronize.
Private saves have no public file, signature or network event. Explicit public bookmarks
use `[Bookmark](mdt://post/<post-id>)` and the same signer deduplication, visibility and
withdrawal rules as reposts. Private saves never contribute to public counts.

### Optional signed presentation

A post may start with one single-line HTML comment followed by a blank line.
For a quote this comes immediately after the quote reference and its blank line.
The comment is part of the signed Markdown body and counts toward its byte limit.

```markdown
<!--mdt-display:{"layout":{"name":"example.org/essay","style":"article"},"cards":[{"url":"https://example.org/","title":"An essay"}]}-->

Read [the essay](https://example.org/).
```

Writers escape angle brackets and hyphens inside JSON with Unicode escapes.
Readers may ignore the entire comment. A layout name uses a lowercase namespace
and slash-separated slug. Desktop and web understand default, article, poem
and poster styles. A name specifies a rendering preference, carries no namespace
ownership proof and grants no permission to execute code.

A card applies to the first matching Markdown link in the body. A missing card
means an ordinary link. Readers ignore unmatched cards, unsupported styles and
remote image sources. A card can contain title, site, description, icon and image.
The latter two use small JPEG data URLs. A signature authenticates the author's
snapshot. It does not attest to the contents of a third-party site. Clients
should show the actual URL host and require a gesture before loading an embed.
No provider HTML or iframe source is accepted from the signed metadata.

### Shared drafting and immutable publication

The desktop host and browser guest use the same BlockNote schema and a Yjs
document. An invite points to the configured HTTPS tracker origin with
`#compose=<64 hex characters>`. Its fragment contains a fresh 256-bit AES
key. The SHA-256 digest of the key identifies the room. POST /v1/drafts
relays AES-GCM encrypted envelopes with random 96-bit IVs. Each envelope
contains a participant session ID, a display name and ordered Yjs updates.
The relay sees the room digest, request timing and sizes. The tracker
serves the guest app and must be trusted to serve unmodified code.

The host also keeps an independent random room control token. Clients
poll with a log cursor and retry identical encrypted envelopes on failure.
The relay serializes appends and rejects changes after a host lock. Freeze
requires the current cursor. The host publishes the exact shared Markdown
via the signed chain writer and reports the resulting post ID to the relay.
Publication is local first. If notification fails the published file remains
valid and guests see a locked room until expiry.

Both clients replay accepted changes in relay order. The first member of a
shared post's signed display object is `credits`. Its `authors` array holds
contributor names in order of first change. Each element in `lines` lists
zero-based author indexes for one line of the serialized Markdown, including
empty slots for paragraph separators. Splitting a line carries its existing
credits forward. Combining lines unions their credits. These are the host's
assertions, not independent signatures from each guest. The core rejects
revisions to published shared originals. Withdrawal notices remain possible.

Deploy the updated tracker with the matching web build on the same origin.
The relay is in memory in a single tracker process, with four-hour expiry,
up to 64 simultaneous rooms, 10,000 envelopes and 2 MiB of encrypted history
per room. Restarting the process discards rooms. Use one instance for this
route. Discovery and public post indexing are independent of live drafts.

### Tag invitations

A standalone `#handle/o/slug` in the signed body assigns a public tag.
The desktop client derives the namespace from its connected Bluesky account when
issuing a private invitation. The issuer signs the UTF-8 bytes of
`mdt-tag-v1:<handle>/o/<slug>:<issuer-public-key>:<recipient-public-key>`
and appends a colon and the hex signature. The recipient checks the key with
the issuer out of band. Both acceptance and Activity verify the signature and
recipient. Tokens are stored per local identity outside the public log. This
does not implement a shared roster, revocation service or access control over
the post itself.
