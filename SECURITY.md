# Security and trust boundaries

MDT is an early prototype, not a security-audited release.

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
- Native author and transport keys are separate. Exposure of the author master
  secret compromises both signing keys. This prototype stores secrets in
  profile files (Unix mode `0600`, directory `0700`). OS-keystore integration,
  recovery, revocation, and device delegation remain open work. Windows ACL
  enforcement has not been verified. Do not use a production identity yet.
- Relay transport is encrypted, but the app is a **public** publishing network.
  A connection ticket advertises network addresses and a signing identity. The
  default iroh configuration uses Number 0's discovery and relay services.
- A peer must supply valid signatures before posts are committed. Media is kept
  in temporary files until its signed size and SHA-256 digest verify. Draft-only
  media is not served. Downloaded files are never executed by MDT.
- The renderer skips HTML, disables trusted KaTeX commands, limits math expansion,
  and uses strict Mermaid settings. SVG diagrams render as images. External image
  references do not fetch automatically. Native APIs are limited to the app window.
- Desktop OAuth uses bounded loopback callbacks with random state and PKCE. Bluesky
  uses Jacquard's OAuth/PAR/DPoP implementation with scoped post/media and MDT identity-record grants. Both providers' access
  and refresh tokens, including Bluesky DPoP keys, are stored in the OS credential store, with no plaintext
  fallback. This does not change author-key storage described above.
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

There is no hosted MDT service or public reporting inbox configured in this local
repository yet. Once a public forge is configured, enable private vulnerability
reports before accepting public users. Avoid including private keys, access tokens,
or private profile data in public issues.
