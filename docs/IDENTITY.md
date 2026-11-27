# Canonical identity and legacy X aliases

**Bluesky is the canonical social identity.** A full handle resolves to a stable DID with bidirectional handle verification. The MDT Ed25519 author key signs documents. A valid document signature proves key authorship, not factual truth or independent ownership of a social account.

New Markdown posts recognize full Bluesky handles in prose. Successful resolution writes a `https://bsky.app/profile/<DID>` Markdown link before signing. Short X-style handles, emails, existing links/images, escaped mentions, math, and code are not rewritten. Up to 16 distinct handles resolve concurrently with bounded timeouts; offline or unresolved handles remain plain text and are reported.

## Deterministic X alias keys

Imported X usernames remain useful through a separate namespace. Every implementation computes exactly:

```text
normalized = ASCII lowercase(trim(username) with one optional leading @ removed)
alias_hash = lowercase_hex(SHA-256(UTF8("mdt.alias.x.v1") || 0x00 || UTF8(normalized)))
```

Reject anything outside 1–15 ASCII letters, digits, and underscores. No per-user salt: different importers must produce the same key. `Alice`, `@ALICE`, and `alice` all produce:

```text
cb97956934ca35752f7c5413853e88d53333ba0131d7261804438edea316c754
```

An imported reference is ordinary signed Markdown:

```markdown
[@Alice](mdt://alias/x/cb97956934ca35752f7c5413853e88d53333ba0131d7261804438edea316c754?account=123)
```

The optional `account` is X's immutable numeric user ID supplied by the source mention entity. The visible text can retain its original casing. The app labels these links **X alias** and resolves them internally. The hash is a lookup key, not anonymization: a username can be hashed by anyone.

```mermaid
flowchart LR
  Imported[Imported @Alice] --> Normalize[Normalize X username]
  Normalize --> Hash[Domain-separated SHA-256]
  Login[X OAuth /users/me] --> Link[MDT account stores alias hash + numeric X ID]
  Hash --> Lookup[Alias lookup]
  Link --> Lookup
  Lookup --> Match{Account ID and evidence match?}
  Match -->|Yes| Canonical[MDT author key + linked Bluesky DID]
  Match -->|No or unknown| Unresolved[Keep visible legacy alias]
```

X sign-in stores the same hash in the connected account's `legacy_alias`. It does not mint a Bluesky identity, guess a matching Bluesky handle, or let an imported archive claim ownership. Reconnecting X replaces the current alias, so a renamed handle is not silently retained as a current verified mapping. Disconnect removes the local mapping. Local verification older than 30 days requires sign-in again; that age limit does not prove a handle has never changed in between.

If a reference carries a numeric account ID, resolution refuses a different account even when the username hash matches. Without that ID, the result is explicitly a username-only match with unverified historical ownership. A hash alone cannot distinguish two successive owners of the same username.

```sh
mdt x-alias @Alice
mdt accounts
mdt resolve-alias 'mdt://alias/x/cb97956934ca35752f7c5413853e88d53333ba0131d7261804438edea316c754?account=123'
```

## Current implementation and distributed lookup

The portable hash/reference format, imported mentions, account hash storage, CLI, and local OAuth-backed resolution are implemented. Unknown aliases remain unresolved and can be resolved later without rewriting a signed post. **Finding another person's account by alias across peers is not implemented yet.** A local client knowing its own OAuth result does not provide portable proof for other peers.

The distributed extension must exchange signed alias claims binding namespace/hash, immutable provider ID, MDT author key, canonical Bluesky DID when present, validity interval, and revocation/rotation state. The receiving peer must verify ownership evidence, not merely the claimant's self-signature. Options include a public account proof published by its owner, or an explicitly trusted OAuth attestor at `mdt.sh` that signs time-bounded claims. A tracker can index these claims but must not turn arbitrary hash advertisements into verified identities. Conflicting valid claims remain ambiguous rather than selecting the first arrival.

- [x] Versioned normalization, namespace, hash, and interoperability vector.
- [x] Preserve source numeric account IDs when available.
- [x] Record the alias on the locally authenticated X account.
- [x] Display and resolve legacy links without changing canonical Bluesky mentions.
- [x] Refuse numeric-ID mismatches and expired local mappings; label missing historical evidence.
- [ ] Portable ownership proof and signed claim verification/revocation.
- [ ] P2P/tracker alias discovery, conflict handling, and offline claim caching.
- [ ] Handle-history records that preserve old username-to-account bindings across renames.
