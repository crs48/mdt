# Security and trust boundaries

MDT is a prototype. An independent external security audit is still pending.

## Report a security issue privately

[Open a private vulnerability report](https://github.com/crs48/mdt/security/advisories/new).
Include the affected version, platform, observed behavior and expected behavior.
Use synthetic data. Keep tokens, signing keys, private files and identifying
information out of reports. Public issues and the in-app feedback channel are
visible to others.

## What the app checks

- A valid Ed25519 signature proves that a key signed the exact TOML header and Markdown bytes.
  The document ID hashes the entire file, including its signature. Header comments
  and whitespace are authenticated; no own-ID field is embedded in the file.
  It does not prove a person's legal identity, platform account ownership, or the
  truth of the content. Imported source fields are importer assertions.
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
  storage quotas and alerts. The object store still needs aggregate budgeting.
- Follow [release verification](docs/SECURITY_REVIEW.md) for manual checks,
  macOS signing, incident response and the outstanding external review.

## Dependency follow-up

CI audits each JavaScript lockfile and reports RustSec warnings on pull
requests, main and Mondays. New RustSec vulnerabilities fail the check.
Three exact transitive package versions have temporary exceptions until
**January 14, 2027**. The check prints them on every run and fails on that date
if they remain. A green check does not close these findings.

| Dependency | Remaining work for maintainers |
| --- | --- |
| [crypto-bigint 0.5.5](https://rustsec.org/advisories/RUSTSEC-2026-0387.html) | Track the elliptic-curve and OAuth dependency updates and reassess timing concerns. |
| [curve25519-dalek 4.1.3](https://rustsec.org/advisories/RUSTSEC-2026-0620.html) | Track crypto_box and OAuth updates. Review affected AVX-512 builds. Direct document signatures use the newer 5.1 backend. |
| [rsa 0.9.10](https://rustsec.org/advisories/RUSTSEC-2023-0071.html) | Track jose-jwk through the OAuth dependency and review any use of private RSA operations. |

Run `cargo audit` for the unfiltered report. Check warnings about yanked,
unmaintained and potentially unsound dependencies separately. Investigate
changes to reachability or affected targets before approving a release.
