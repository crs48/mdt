# Security release checks

## Trust boundaries

```mermaid
flowchart LR
    Draft[Draft or import] -->|Explicit publish| Record[Signed document]
    Peer[Remote peer] --> Verify[Verify signature and whole file ID]
    Verify --> Record
    Record --> Claim[Signed hash, size and type]
    Claim --> Check[Check media bytes and publication receipt]
    Check --> Serve[Public peer or tracker]
    Serve --> VerifyAgain[Check size and digest in viewer]
    VerifyAgain --> Download[Download]
    VerifyAgain -->|Recognized and bounded header| Preview[User requests preview]
```

Authorization to share a file and integrity of its bytes are separate decisions.
A local copy alone is insufficient for public distribution. Publishing a
revision creates a new document. A withdrawal can stop participating services
from offering a post but cannot revoke copies.

## Reproducible checks

Use an isolated machine with disposable profiles and synthetic media. Never put
a production signing key, profile or tracker data directory into CI. The
`MDT_EPHEMERAL_PROFILE` test override selects file-based storage for one exact
absolute profile path. Leave it unset for normal use.

```sh
pnpm install --frozen-lockfile
pnpm build
pnpm build:web
node --test scripts/check-web-media.mjs
cargo build --locked -p mdt-cli
node scripts/check-web-signatures.mjs
cargo test --locked -p mdt-core -p mdt-net -p mdt-social -p mdt-api -p mdt-vibe -p mdt-lab
cargo test --locked -p mdt-tracker --features server
cargo check --locked -p mdt-app
pnpm audit
pnpm --dir apps/landing audit
npm --prefix deploy/pulumi audit
npm --prefix apps/site audit
python3 scripts/check-rust-patches.py
cargo audit
```

Install cargo-audit to run the Rust check. Read [the dependency policy](../SECURITY.md#dependency-checks)
and the full audit output. On an isolated Docker host, run
`scripts/check-hosting.sh` to exercise two tracker replicas and disposable
PostgreSQL and S3-compatible storage. This removes its Compose project afterward.

After the desktop build, run the scripts in `tests/desktop` named
`workspace.cjs`, `devices.cjs`, `compose-ai.cjs`, `feedback.cjs`, `dock.cjs`, `vibe-feed.cjs`
and `morning-chat.cjs` with Playwright Chromium, playwright-core on NODE_PATH
and ffmpeg available. These tests use synthetic data and mocked app commands.

## Desktop release gates

Every desktop release runs the same test, dependency and hosting workflows on the release commit. The tracker image also requires all three workflows. On main the desktop job waits for all four packages, the website and every gate before preparing the downloads. A failed check stops publication.

```mermaid
flowchart LR
    Main[Main commit] --> Checks[Tests, audits and hosting]
    Main --> Apps[Native packages and site]
    Checks --> Prepare
    Apps --> Prepare
    Prepare -->|Preview| Attest[Attest exact download files]
    Prepare -->|macos| Apple[Sign and notarize Mac]
    Apple --> Attest
    Prepare -->|signed| Sign[Notarize Mac and sign Windows]
    Sign --> Verify[Verify publisher and timestamp]
    Verify --> Attest
    Attest --> Publish[Check main and publish]
    Publish --> Download[Verify public downloads and deploy site]
```

Choose the repository variable `MDT_RELEASE_MODE` after testing the candidate. Keep each signing environment restricted to main with release-owner review. Missing credentials and unsuccessful signatures stop publication. Every mode includes GitHub provenance. Start a new run when changing modes. A retry keeps its original release tag.

| Mode | macOS app | Windows installer |
| --- | --- | --- |
| `preview` (default) | Ad-hoc signed | Unsigned |
| `macos` | Developer ID signed and notarized | Unsigned |
| `signed` | Developer ID signed and notarized | Authenticode signed |

1. Configure `macos-signing` as described below. The automated flow signs the universal bundle, verifies the Apple notarization and performs a smoke test of the final archive.
2. In `windows-signing`, configure [Azure Artifact Signing](https://github.com/Azure/artifact-signing-action) with a federated identity limited to this repository and environment. Grant only the certificate profile signing role. Set secrets `AZURE_CLIENT_ID`, `AZURE_TENANT_ID` and `AZURE_SUBSCRIPTION_ID`. Set variables `SIGNING_ENDPOINT`, `SIGNING_ACCOUNT`, `SIGNING_PROFILE` and `WINDOWS_PUBLISHER_SUBJECT`. Use the complete expected certificate subject string. The workflow verifies the installer’s Authenticode status, publisher and timestamp.
3. Check the release commit separately. With a current GitHub CLI, run `gh attestation verify FILE --repo crs48/mdt --signer-workflow crs48/mdt/.github/workflows/pages.yml --source-ref refs/heads/main --source-digest COMMIT_SHA` for each downloaded file. Provenance links the artifact to the workflow and revision. It does not certify the software’s behavior.

### Native recovery

The Check workflow uses disposable runners to write and remove one random OS credential on Windows, macOS and Linux. On a disposable desktop account, run `cargo test --locked -p mdt-social --lib credentials::tests::native_signing_recovery -- --ignored --exact`. On Linux, start a session with an unlocked Secret Service. The test exercises an interrupted migration, missing and incorrect credentials, and a signature after restoration. Locked-account and full backup recovery still require testing with the intended OS backup product.

## macOS distribution

The **Sign macOS candidate** workflow runs manually from main. It creates
a universal app for Intel and Apple silicon, launches the notarized candidate with a disposable profile, and saves the ZIP and checksum in a seven-day Actions artifact. It does not publish
a release or change the download page.

1. Restrict the `macos-signing` environment to main, require release-owner
   review, and keep signing material in environment secrets. Use a dedicated
   Apple team key with permission to submit notarization requests.
2. Set `APPLE_CERTIFICATE` to the base64 PKCS#12 Developer ID Application
   identity with its private key, `APPLE_CERTIFICATE_PASSWORD` to its password,
   and `APPLE_SIGNING_IDENTITY` to its exact Developer ID Application name.
   Set `APPLE_API_KEY` to the App Store Connect key ID, `APPLE_API_ISSUER`
   to the issuer ID and `APPLE_API_KEY_BASE64` to the base64 private .p8 key.
3. Review the main commit and dispatch the workflow. Only the signing step
   receives credentials. It uses a temporary keychain on a disposable runner,
   verifies the signing identity, submits the app to Apple, waits for acceptance,
   staples the ticket and runs Gatekeeper before packaging.
4. Verify the checksum and open the extracted candidate on a clean Mac.
   Confirm the expected developer and test an offline first launch. Preserve
   the exact verified ZIP if a release is approved.

See [Apple’s notarization guide](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).
Existing preview downloads have their own signing status. This workflow
does not change those binaries.

## Manual and independent review

Record the commit, supported OS versions, outcomes and unresolved risks in
the private review record. An internal engineering pass cannot certify a build.

- [ ] Test [credential migration and recovery](SIGNING_KEYS.md) with a disposable
  OS account on each supported platform, including locked and interrupted cases.
  Confirm key continuity after restart and backup restoration. Verify that pairing keeps the two author keys distinct and that revoking a device cancels pending requests.
- [ ] Check a clean peer, offline replica and tracker against the publication,
  withdrawal and repair rules in [PUBLICATION.md](PUBLICATION.md).
- [ ] Confirm download-only behavior, decoder resource usage and accessibility
  on target devices. Include high resolution video, cancellation and cleanup.
- [ ] Confirm the exact payload seen by a controlled model endpoint for a
  regular prompt, explicit library access, an edited draft and opted-in feedback.
  Verify that withdrawn content and local imports follow the selected scope.
- [ ] Have an independent reviewer assess key management, document identity,
  network admission, attachment handling, AI consent and update authenticity.
  Resolve or explicitly disposition the dependency findings and operational
  limits before broad distribution.

If an incident occurs, restrict affected publishing or serving services,
preserve minimal redacted evidence, remove compromised credentials from use,
and coordinate fixes in a private advisory. Revoke a lost device in the primary profile.
Treat any loss of the primary seed, including a legacy shared copy, as an account compromise. Follow the recovery guide
and communicate affected versions and remediation through the release channel.
