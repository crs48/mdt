# Security and trust boundaries

MDT is a prototype. An independent external security audit is still pending.

## Report a security issue privately

[Open a private vulnerability report](https://github.com/crs48/mdt/security/advisories/new).
Include the affected version, platform, observed behavior and expected behavior.
Use synthetic data. Keep tokens, signing keys, private files and identifying
information out of reports. Public issues and the in-app feedback channel are
visible to others.

## What the app checks

- Posts, revisions and withdrawals require **both Ed25519 and ML-DSA-44**.
  The author ID commits to both verification keys. A signed Merkle root covers
  the SHA-256 ID of the exact canonical Markdown, including header comments and
  whitespace. A new batch can replace a proof while keeping that ID stable.
  Keep the detached proofs with backups. A later batch proves authorization of
  the same bytes, without establishing when the first signature was made.
- [Community witnesses](docs/WITNESSES.md) use hybrid authorizations and
  checkpoints. Verify pins independently. Two colluding operators can
  backdate receipts. Author dates and local observation times cannot satisfy a
  witnessed deadline. Witnesses receive post text and permanently retain the
  post ID, author ID and observation time.
- Tickets, presence and cache permissions still rely on Ed25519.
  Hybrid document proofs confer no additional protection on transport or
  social accounts. An author's signature cannot establish legal identity or
  the truth of imported claims.
- Public posts and their attached media can be copied and retained by anyone who
  obtains them. There is no recall or guaranteed deletion from other devices.
- Native clients keep author signing seeds in the OS credential store. The
  transport secret remains in the profile. Older profile backups may contain
  author keys. New pairings grant revocable permission to submit a text post for
  review. The primary device signs approved posts. Earlier copies of a shared
  seed retain full authority. Read [Signing keys and recovery](docs/SIGNING_KEYS.md).
- Relay transport is encrypted, but the app is a **public** publishing network.
  A connection ticket advertises network addresses and a signing identity. The
  default iroh configuration uses Number 0's discovery and relay services.
- A peer must supply valid signatures before posts are committed. Media is kept
  in temporary files until its signed size and SHA-256 digest verify. Draft-only
  media stays local. See [Publication and receipts](docs/PUBLICATION.md).
- Web and desktop viewers verify signed size and SHA-256 before opening a preview.
  Preview eligibility depends on both the signed type and the file header.
  Static PNG, JPEG and WebP images are limited to 10 MiB, 8,192 pixels per axis
  and 16 million pixels. MP4, WebM, MP3 and Ogg use bounded header checks.
  These checks do not validate every frame or codec. Keep decoders patched
  and treat files opened in other apps as untrusted.
- The renderer skips HTML, disables trusted KaTeX commands, limits math expansion,
  and uses strict Mermaid settings. SVG diagrams render as images. External image
  references do not fetch automatically. Native APIs are limited to the app window.
- Desktop OAuth uses bounded loopback callbacks with random state and PKCE. Bluesky
  uses Jacquard's OAuth/PAR/DPoP implementation with scoped post/media and MDT identity-record grants. Both providers' access
  and refresh tokens, including Bluesky DPoP keys, are stored in the OS credential store, with no plaintext
  fallback.
- Provider discovery and downloads require public HTTPS. DNS answers are checked
  and pinned to the connection; private addresses and redirects are rejected.
  Responses, ZIP entries, post counts, and attachment sizes are bounded. Archive
  JavaScript is parsed as a JSON assignment and never executed or extracted.
- History imports and their media are local until explicitly shared. Source dates,
  account IDs, and legacy mention IDs from archives are assertions, not independently
  authenticated evidence. Missing media prevents committing an incomplete post.
- An X username hash is a deterministic, enumerable alias key, not anonymization
  or proof of ownership. Local OAuth account mappings are not portable third-party
  attestations. Numeric account mismatches and stale local mappings do not resolve;
  peer alias publication/verification remains unimplemented. See [identity](docs/IDENTITY.md).

## Before releasing

- Read [Vibe data sharing](docs/VIBE.md) before connecting AI providers.
  Signed feedback and opted-in chat excerpts can be retained indefinitely.
- Review the [tracker storage limits](docs/HOSTING.md) and configure external
  storage quotas and alerts. The shared S3 media budget defaults to 512 MiB. Set it to fit the deployment.
- Follow [release verification](docs/SECURITY_REVIEW.md) for manual checks,
  macOS signing, incident response and the outstanding external review.

## Dependency checks

CI audits each JavaScript lockfile and runs an unfiltered RustSec audit on pull requests, before publishing from main and on Mondays. Rust vulnerability findings block release. Review unsound and unmaintained dependency warnings separately. Run `cargo audit` and `python3 scripts/check-rust-patches.py` locally.

The [Rust compatibility patches](vendor/README.md) update the indirect curve and integer dependencies and drop the unused RSA implementation from the lockfile. There are no advisory exceptions.
