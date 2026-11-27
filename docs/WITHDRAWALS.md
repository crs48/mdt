# Withdrawal and retention

An MDT withdrawal removes a post and all of its revisions from ordinary indexing,
feeds, discovery and public content serving. **It does not delete retained files,
media or cached document bodies.** Retention is a client policy independent of the
author's signed request to withdraw public availability.

The default client retains content for local verification and archival reads. Other
implementations may discard it, but should keep the small withdrawal record so an
old replica cannot revive the post. Neither action guarantees erasure from other
devices, archives, already downloaded caches or in-flight transfers.

## Signed record

Withdrawals use the existing TOML-header/Markdown-body envelope with format
`mdt.withdrawal.v1`. They have their own content ID, author signature, timestamp,
display name and nonce. The only additional metadata is:

```toml
[metadata.withdrawal]
root = "64-character-original-post-id"
scope = "post"
```

The original post is not modified. `revision` is absent. `source` and `reply_to`
are null in canonical JSON and omitted in TOML; `attachments` must be empty.
The body is an optional public explanation, limited to 4 KiB, and may be empty.
It does not embed the withdrawn text or media. Original v1/v2 posts omit the new
`withdrawal` field entirely from their canonical signed payload, preserving IDs
and signatures.

Signing bytes are `MDT signed withdrawal v1` followed by NUL and RFC 8785 canonical
JSON for `{metadata, body}`. The content ID is SHA-256 of those bytes; the Ed25519
signature covers the same bytes. Header formatting is not part of the ID.

A verified withdrawal by key A for root R applies only to records whose verified
author is A and whose original/root ID is R. Signing a withdrawal that names
someone else's root cannot hide their content or establish authorship of it.
A withdrawal can be verified and retained before the original arrives; it is an
instruction within the signer's namespace, not independent proof that the target
exists. No old body is required to retain that instruction.

Withdrawal is terminal for that root. It covers all branches and later revisions,
regardless of timestamps or arrival order. Republishing creates a new original.
There is no restoration event, version-only withdrawal or delegated signing-key
support in this version.

## Derived folders

```text
library/accounts/<author>/posts/<original-hash>/
├── post.mdt
├── media/<hash>
├── revisions/<revision-hash>/
│   ├── post.mdt
│   └── media/<hash>
└── withdrawals/<withdrawal-hash>.mdt
```

The original's hash names the group; it does not hash a changing directory.
Flattening every document to `<id>.mdt` with shared adjacent `media/` preserves
all relationships. Import, rebuild and organization derive grouping from verified
metadata even when filenames are arbitrary. A collection consisting only of a
withdrawal can retain suppression instructions for content encountered later.

```mermaid
flowchart LR
  W[Signed withdrawal] --> V[Verify key and root scope]
  V --> D[Derived suppression index]
  D --> F[Exclude public feeds and search]
  D --> P[Refuse public body and unshared media requests]
  W --> N[Replicate withdrawal notice]
  R[Retained files and cached bodies] --> A[Explicit local archival reads]
```

## Client behavior

- Normal local and public search omit withdrawn content, even when private imports
  are included in the query. Withdrawal notices are control records, not feed posts.
- The tracker removes affected full-text entries, but retains signed document rows
  and media bytes. Reopening it does not reindex withdrawn bodies.
- Peer synchronization and public collection export include withdrawal notices and
  omit withdrawn content. Exact public content-ID reads and provider lookups for
  known withdrawn documents are unavailable. Peers that have not received the
  withdrawal can still expose old content.
- Media remains publicly available if another active public post references it.
  Withdrawal does not ban a blob globally, and shared bytes are not deleted.
- Public HTTP API responses use `Cache-Control: no-store`; older deployments'
  cached responses cannot be retroactively recalled.
- Signed withdrawal imports apply locally immediately, even when imported as
  private records. Publication permission controls distribution of the notice,
  not whether this client respects a verified instruction it already has.
- Local withdrawal of a publicly shared post publishes the notice locally for
  synchronization. Withdrawing a private-only post retains a private notice.
  This is not a remote delivery receipt.
- Queued/preparing social deliveries are cancelled and new sending attempts are
  refused. Previously sent posts on other platforms are not deleted; an external
  request already in flight can complete.

The file-backed record remains authoritative; SQLite suppression views are
disposable. Deleting databases cannot restore a withdrawn post to public search.
Retained files can still be read and verified deliberately. Library statistics
count retained records, including withdrawal notices; they are not a feed count.

## CLI and app

```sh
mdt withdraw POST_OR_REVISION_ID
mdt withdraw POST_OR_REVISION_ID --reason 'Optional public explanation'
mdt history ORIGINAL_ID --include-private
mdt read VERSION_ID --include-private
mdt library export /absolute/path/to/public-collection --flat
mdt library export /absolute/path/to/private-archive --flat --include-private
```

Repeating withdrawal for the same root with the same explanation returns the
existing record. A changed explanation is a conflict, not an amendment to the
sealed notice. The RPC method is `withdraw`, with `id` and optional `reason`.
The response includes `withdrawal`, `path`, `replayed`, `content_retained: true`,
`public_suppressed: true` and `delivered: false`.

The author's History panel offers **Withdraw post** with an explicit confirmation
explaining retention and permanent root suppression. History includes `withdrawn`,
`withdrawals` (up to 100 notice IDs), and `withdrawals_truncated`; withdrawn roots
have no visible heads, while their retained versions remain available locally.

`--include-private` is an explicit local archival capability for reads/history and
collection exports. Such an export can contain withdrawn material and private
imports; it is not suitable for a public mirror. Single-ID export is also an
explicit local archival operation and can preserve a withdrawn record.

Physical purge/garbage collection is not implemented. Do not remove individual
files from a profile's durable history and assume it becomes a valid purged
profile; a future purge operation needs its own durable bookkeeping. Other clients
may choose deletion as long as they preserve withdrawal enforcement.

Updated clients, trackers and browser verifiers understand withdrawal records.
Older clients need upgrading; they may reject the new format or continue to show
content. No hosted deployment or global erasure is implied by this implementation.
