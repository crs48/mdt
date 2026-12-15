# MDT experimental protocol: immutable sealed files

This describes the implemented prototype. It is not a finalized interoperable
standard. The earlier exploration contains longer-term designs that are not yet
implemented, including autonomous publication by delegated devices and account proofs.

## Sealed Markdown files

New profiles use `mdt.post.v5` and `mdt.withdrawal.v3`. Earlier documents and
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
| `format` | `mdt.post.v5` or `mdt.withdrawal.v3`; included in the signed bytes |
| `author` | Commitment to both public keys, 32 bytes as lowercase hex |
| `name` | Nonblank display name, at most 80 UTF-8 bytes |
| `created_at` | Positive integer Unix seconds within JavaScript's safe integer range |
| `nonce` | 16 random bytes as hex |
| `reply_to` | Optional referenced post file hash |
| `source` | Optional importer attribution; not proof of account ownership |
| `attachments` | Array of `{hash, name, mime, size}` descriptors |
| `ai` | Optional array of up to eight credits with provider, optional model ID, reported flag and optional reviewed chat history |
| `feedback` | Optional version, area and optional stack trace for feedback posts |
| `interaction` | Optional [question, answer or poll report](QUESTIONS.md#how-the-files-fit-together) on a native post |
| `revision` | Optional `{root, parents}` referencing earlier immutable file hashes |
| `withdrawal` | Required only on withdrawals: `{root, scope: "post"}` |

Duplicate/unknown fields and incorrect types are rejected. Missing `reply_to`
and `source` become null in the JSON projection. Missing `interaction`, `revision` and
`withdrawal` stay omitted. Header parsing handles delimiter lines inside TOML
multiline strings. Native dates and floats do not substitute for strings or integers.

A native post can carry one interaction. `reply_to` identifies an exact signed
version, including when a question is itself a reply. Validate the shape of an
answer on receipt. Check its choices against the matching question once that
version is available. Only typed answer replies can enter the tally. Changing
the signed metadata changes the post ID even if the prose is identical.

## Shared question identity

A `kind = "question"` interaction has `v = 1`, a single-line `prompt` (1–1,200 UTF-8 bytes, no leading or trailing whitespace, control characters or Unicode line/paragraph separators), a `scope`, a response `mode` and an ordered array of `options`. Text questions may omit the array, which defaults to empty. These fields are required for the current question schema. Earlier experimental question files without a prompt or scope cannot be inferred from Markdown.

Compute the lowercase hexadecimal SHA-256 of the ASCII domain `MDT question definition v1`, one zero byte and the UTF-8 JCS serialization of `[v, prompt, mode, options]`. Each option has exactly `id` and `label` keys. Preserve all case, punctuation, spacing, option order and Unicode code points. Use the following tally keys.

| Signed scope | Local tally key |
| --- | --- |
| `shared` | `shared:` followed by the definition fingerprint |
| `independent` | Exact signed document ID |

The optional `reuse_of` field on shared questions names a source document. It is signed attribution. Comparing the definitions establishes equivalence. A client may direct a reply to that source only if it can verify availability and a matching shared tally key. `reply_to` on the question remains available for ordinary threading. Each answer's exact parent determines its eligibility.

A poll report includes `question_ids`, a sorted list of 1–128 distinct hashes covering all locally visible question versions in the tally, including its reply parent. The verifier checks that every referenced question belongs to the same tally and that the selected version is covered. A signed claim does not establish global completeness. See [response resolution and report validation](QUESTIONS.md#what-counts).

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
old files, references and signatures stay unchanged. The tracker viewer verifies
archived links separately. New profiles do not ingest earlier formats.

## Public posts addressed to circles

Circle posts use the same sealed `mdt.post.v5` files as other posts. The unversioned `mdt.audience` directive is part of the signed Markdown body. Readers that understand the file format can verify its bytes even if they ignore the audience hint. Changing the circle ID requires a new signature and a new file ID. Readers ignore unknown optional audience fields.

```markdown
<!-- mdt.audience {"id":"K3yq7mV2_nP8sW4x"} -->

Anyone up for a walk?
```

Only the first line carries the directive. The ID represents 96 random bits in 16 unpadded base64url characters. A post addresses one circle. Its ID stays stable through renames. People can correlate public posts sharing an ID, and the post text or its author can give clues about its audience.

**Private addresses.** Members can use an address such as `crs.land/o/engineers` from their local roster. The owner’s MDT signing key identifies the creator throughout handle changes. The desktop and agent clients check a named host’s handle against their signing key before accepting an invitation or posting. Slugs are unique per creator, 1–63 lowercase ASCII letters or digits with optional single interior hyphens. Another creator can have an `engineers` group. The full author key also works as the address prefix.

Selecting `crs.land/o/engineers` in the audience picker adds only the circle ID to the post. Typing `#crs.land/o/engineers` in the body publishes a [public tag](#tag-invitations) and leaves the audience selection unchanged.

A personal site can publish a circle page at `https://crs.land/o/engineers` and use `/engineers` for a different page. Publishing that link discloses the group name. Creating a circle in MDT keeps the address private. MDT resolves both the canonical address and a pasted HTTPS circle URL against the device’s joined rosters. The original bare `crs.land/engineers` remains an MDT input alias. Site owners control their own redirects.

**Bluesky verification.** The desktop app and local API require a connected Bluesky account to create or rename circles, manage membership, join, publish, reply, or revise a circle post. MDT checks the stored OAuth grant against the signed-in DID. It verifies the handle in both directions and reads the signed `sh.mdt.actor.identity` record for the MDT key from the account’s personal data server. Each successful check is cached in memory for up to 15 minutes, bounded by the proof’s expiration. Disconnecting removes access to new participation. Reading public posts, syncing encrypted updates, declining and leaving still work.

Discovery can already supply this public identity record. **Verify Bluesky for circles** can create or renew it with permission. The record links a DID to an MDT key. Circle IDs, slugs and rosters stay out of the verification request. The checks govern actions in MDT clients. Public files remain readable by other software, and proof of Bluesky ownership is separate from the signature on a post.

An existing circle with only a signing key keeps its history and ID. Its creator can choose **Save verified address** to share the current handle with members and enable new invitations. The same action updates the roster after a handle change.

**Membership.** In **Network → Circles**, create a group and invite people by public invitation address or a previously resolved author ID. Members can inspect the full roster and publish to a joined circle. New invitations appear in the app for acceptance or dismissal. The creator's primary device serializes roster edits and increments the private roster revision. A revision carries the entire current roster, including the creator, up to 64 people. Each current account receives a separate encrypted copy. A removed member receives a removal with an empty roster. Earlier copies on former members' devices remain readable. Copying members into another circle sends new invitations to the selected people. Subsequent edits affect each roster independently.

**Delivery.** Circle sync runs against the configured MDT tracker while the app or agent server is running. Network-enabled profiles check automatically. **Sync circle inbox** enables background delivery on a profile with discovery disabled. **Pause sync** stops polling on that device. The creator must connect once to upload a change. The relay retains the latest update in each recipient slot so members can retrieve it later. Devices using direct exchange can also transfer an encrypted invitation manually.

An invitation address is `mdt-mail-v1:` followed by the unpadded base64url encoding of the 32-byte Ed25519 key and 32-byte ML-DSA public-key digest. Verify the author commitment before using the key for encryption. The owner signs the inner roster with Ed25519. The client seals it separately to each account's converted Curve25519 public key using libsodium-compatible sealed boxes. Subscription choices are signed and sealed to the subscriber's account. The relay accepts signed, monotonically increasing replacements per opaque slot, and requires a recent signature from the receiving account to read its inbox. It stores ciphertext in a separate database table. Public posts, archive receipts, search and peer replication omit circle names and rosters. The relay can observe inbox routing, message size and timing, and can associate an inbox with its account when that account checks for updates. Operators must retain the mailbox database for offline delivery.

**Paired devices.** The primary issues a 90-day grant to propose text posts. It signs the JCS array `[account,device,nonce,expires_at]` with the domain prefix `MDT device text proposal grant v1` followed by NUL. The two keys and random 32-byte nonce use lowercase hex. Expiry is in Unix seconds. The code carries the grant fields and signature as unpadded base64url JSON. It contains no private key.

Each device signs a `device_post_v1` message within the existing encrypted inbox protocol. It binds the primary account, grant signature, increasing positive revision and exact proposed Markdown (up to 8 KiB). Each grant has one relay slot and one pending request. Only a newer signed revision for the same active grant can replace a pending request. The relay can delay or drop requests. A recipient can revoke a device without contacting the relay.

The primary checks the grant, request signature and reviewed revision again in the transaction that publishes a new, ordinary `mdt.post.v5` file. Approval signs only the reviewed text using the primary account's key, display name and publication time. No attachment, crosspost, revision, withdrawal, membership or other account authority is transferred. A dismissed or approved revision stays consumed. Offline peers verify the published file normally and need no device list. See [device operation and recovery](SIGNING_KEYS.md).


**Feed behavior.** The home feed matches the opaque ID against locally joined rosters and checks the original poster against the current member list. The Following tab additionally applies its author filter. Signed replies and revisions inherit the thread's circle. Ancestry can arrive out of order. Direct reads and public replication remain available, and older clients may show the post in any feed. Circle posts cannot cross-post through MDT to destinations that lack this audience convention.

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

[`mdt.withdrawal.v3`](WITHDRAWALS.md) uses the same hybrid proof format and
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

The iroh ALPN is `mdt/posts/4`. Transport keys are distinct from author signing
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
| Body / imported body / `.mdt` file | 256 / 256 / 512 KiB |
| Signed TOML header | 64 KiB including final LF, excluding fences and detachable proof |
| Header structure | 8 nested containers including root, 1,024 table keys total, 256 entries per array or table |
| JSON document envelope | 512 KiB, including the retained header and JSON escaping |
| Attachments | 32; 50 MiB each; 100 MiB total per post |
| Local post data / media data | 512 MiB each; at most 100,000 posts |
| Peer ticket / request | 16 KiB / 1 KiB |
| Response | 600 KiB maximum; pages target 512 KiB and 32 posts |
| Work per sync | 256 post pages, 100 missing file candidates, 128 MiB media |
| Incoming connections | 2 light / 16 full, maximum 120 seconds each; off refuses new sessions |
| Network operation timeout | 20 seconds; 90 seconds for one media stream |
| Feed page | 50 posts, keyset pagination |

Both byte limits apply independently. The file and wire budgets reserve room
for the longest standalone proof, including after compaction. The JSON projection
repeats some header values and escapes control characters. A valid-sized Markdown
body can therefore still be too expensive to transmit. Validate these budgets
before publishing. The TOML lexer looks only in the bounded header window and
recognizes a closing fence outside strings. The decoder checks structural bounds
before applying schema defaults. Field-specific bounds can be smaller.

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

The `mdt/posts/4` request set includes `{"request":"pull_author","author":"<64 hex author ID>","after":0}`. Responses filter global sequence values through an `(author, seq)` index. A receiver checks that **every** returned post has the requested author before verifying/committing the page. Cursor keys include the requested author, transport endpoint and epoch. Gaps in a global sequence are normal; an empty terminal page leaves the cursor unchanged.

Legacy `pull` is still served within local budgets. Current clients always send `pull_author` and require updated servers; unsupported requests fail rather than falling back to a broad replica dump. Normal sync requests the ticket owner's author key; explicit replica retrieval supplies the original author's key. Media repair during sync is limited to that author. Targeted `get`/`blob` remain available for content-addressed retrieval.

Uploads share node-wide request and byte token buckets, plus per-session byte limits. Exhaustion terminates the request/connection in this protocol version; there is no structured busy/retry-after wire reply yet. Previously committed pages survive, and the next sync resumes from the saved cursor. Media larger than the serving budget remains pending; media transfer still restarts whole files. See [seeding controls](CLI.md#selective-replication-and-seeding).

## Optional contribution-aware retrieval

`mdt/selection/1` provides a bounded availability and contribution-hint probe alongside the `mdt/posts/4` document protocol. New clients rank a randomized provider sample by measured response time and a bounded ratio preference, hedge stalled document requests, and distribute independent attachments across peers. Unknown hints fall back to ordinary retrieval; neither hints nor a positive ratio grant serving permissions or replace signature/hash checks. Local traffic counters are checkpointed to private TOML. See [wire bounds, accounting semantics, and validation](PEER_SELECTION.md).

## Long-form and Substack imports

`metadata.source.platform` accepts `substack`. Its account is the normalized
publication origin; `post_id` is the source article slug, and `url` and
`created_at` retain its original location and date. Slug or publication-domain
changes can create a separate import; a connection does not prove ownership.

Article titles/subtitles are ordinary signed Markdown, not a separate body format.
Long articles use the same sealed-file format, 64 KiB header cap and 512 KiB
file/wire budget. Any format upgrade creates new signed bytes and a new file ID.

Public-feed copies include an excerpt notice. A later full export can create a
private immutable revision, preserving the original source provenance and
ancestry. It never automatically publishes that revision, even if its feed-copy
ancestor was shared. Withdrawn roots cannot be revived by reimport.

Mobile serving additionally requires fresh native power, Wi-Fi, cost, and foreground observations. Saved seeding settings cannot override these requirements. See [mobile policy](MOBILE.md).

## Signed social references

The desktop client uses these Markdown conventions within `mdt.post.v5`.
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

### Public profiles

Publishing a profile signs one top-level MDT post. Edits are ordinary signed
revisions. The display name and account come from its signed metadata.
The versioned display hint carries the rest of the profile. Older readers
can show the Markdown underneath it.

```markdown
<!--mdt-display:{"profile_v1":{"bio":"I record birds","now":"","interests":["Field recording"],"url":"","theme":"meadow","featured":[],"following":null}}-->

**Profile**

I record birds

Field recording
```

The desktop reader matches the exact encoding and Markdown fallback produced by
`ProfileDraft::body` in `crates/mdt-core/src/public_profile.rs`. Both the root
and current version must carry the profile marker. The reader considers only
verified public versions, excluding imports, replies, circles, blocked accounts
and withdrawals. Concurrent versions sort by descending signed creation time,
then descending file ID. Profile records are omitted from the profile's posts
and from the personal website's post picker.

The ordered `featured` list holds up to three objects with `id` (an original
post ID) and `caption`. Each resolves to the latest available public version
by the same signing key. A missing target stays unavailable until it arrives.
The list never grants access to a post. Featured answers use the separate
signed answer flag.

A `null` following list makes no assertion. An array discloses a snapshot
of up to 1,000 distinct MDT author IDs in ascending order. An empty array
explicitly shares a count of zero. The publisher checks that the selected IDs
match the current unblocked follows, excluding self. Private contact names
stay local. Following someone does not update this public snapshot. Changing
or removing a list leaves earlier signed versions readable.

Followers are the distinct authors whose current profiles on this device
declare the viewed key. Mutuals on your own page are reciprocal follows.
On another page they are accounts you both follow. Results depend on which
profiles have synced and which lists their authors chose to share.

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
