# Signing keys and device recovery

**Back up the profile and plan how to recover its signing authority before retiring a device.** Posts and attachments can be public. Keep the profile itself private. It also contains transport credentials, local records and drafts.

The CLI and native app store the 32-byte master secret for Ed25519 and ML-DSA-44 in the OS credential store, including when you specify a custom profile. On desktop, [the keyring backend](https://docs.rs/keyring/4.2.0/keyring/v1/index.html) uses macOS Keychain, Windows Credential Manager or Secret Service on Linux. Mobile uses the same native backends as MDT's OAuth credentials. Check actual device support and restore behavior before relying on it. A missing or locked credential store prevents opening a signing profile. An existing app or daemon can still sign with the key already in memory.

The profile's `author.keychain` records the hybrid author ID and a random credential identifier for service `sh.mdt.signing.v1`. A profile that used the older shared-seed pairing scheme also retains its original device reference when available. Keep this file in your encrypted backups. A copy alone cannot restore the signing seed on another machine. Anyone who can run trusted MDT code under your account and access the credentials may be able to sign. The app loads the seed into memory for signatures and inbox decryption.

## Upgrading an existing profile

This release requires a fresh hybrid signing profile. Keep earlier Ed25519-only
profiles and their reader intact. Opening one with this build fails before
the signing key is replaced. A v4 author has a different ID.

For a separate CLI profile, use `mdt --profile /absolute/path/to/new-profile init --name Alice`.
For the desktop app, set `MDT_PROFILE` to the same absolute path before launch.

On first open of a hybrid profile, MDT holds the profile lock and migrates the versioned `MDK1` secret files `author.key` and `linked-author.key` if present. The linked key remains the active author.

```mermaid
flowchart TD
    A[Read the original seed] --> B[Save a new OS credential]
    B --> C{Read back and match public key}
    C -->|Failed| D[Stop and preserve original files]
    C -->|All confirmed| E[Atomically install author.keychain]
    E --> F[Verify credentials and remove matching raw files]
    F --> G[Open the profile]
```

If access fails, unlock the OS store and retry under the original OS account. After interruption, MDT checks for remaining matching seed files and resumes cleanup. A failed save can leave an unused OS entry. Keep the profile intact while recovering. A missing, mismatched or unreadable active credential stops startup, including on paired devices. Never delete the record to fix a startup error. Importing just `library/` and `.mdt/` in a fresh directory creates a different signing identity. Avoid opening a migrated profile with an older build.

Old backups, filesystem snapshots or other copies of the raw seeds grant full signing access. Migration cannot erase those copies.

## Recovering an account

1. Record your full public author key separately and keep an encrypted backup of the [profile files](FILES.md). Verify whether your OS backup actually restores the matching credentials. Avoid assuming they sync between machines.
2. If credentials are available, restore the profile together with its OS credentials under the correct account. Confirm the author key before publishing.
3. Check **Network → Circles → Pair my devices** after restoring. An old backup can restore previously revoked links or dismissed requests. Revoke any stale links before syncing. Each publication still requires your approval. After restoring an old secondary-device backup, forget the primary there, revoke the old grant on the primary and pair again. A fresh grant prevents conflicts with newer requests already sent to the relay.
4. If every copy of the primary seed is gone, create a new profile and notify contacts through a previously verified channel. Existing signed posts remain verifiable. The new key cannot revise or withdraw the old author's posts. A device authorized to send requests cannot recover the primary seed.

## Pairing devices

The primary account keeps its signing key. Each other device uses its own key and can request approval for a public text post.

1. Open **Network → Circles → Pair my devices** on both devices. Compare the complete public keys directly on both screens.
2. On the primary device, authorize the other device’s key for 90 days. Transfer the signed code privately because it links both public keys. On the other device, enter the verified primary key and code under **Link this device to a primary account**.
3. On the other device, write a text post in the pairing panel and select **Queue signed request**. The regular composer still publishes under that device's own key. New requests replace earlier pending ones.
4. Use the same tracker. Sync the sending device first, then the primary with **Sync inbox once**, or wait for enabled background inbox sync. Sync also exchanges circle updates. The tracker can see timing and encrypted slot metadata. It cannot approve a request.
5. Review the entire Markdown on the primary, then dismiss it or select **Approve and publish**. The resulting post is public. An approved post is an ordinary immutable file. A later revocation cannot undo the publication.

```mermaid
sequenceDiagram
    participant P as Primary
    participant D as Other device
    participant R as Encrypted inbox
    P->>D: Signed 90-day authorization
    D->>R: Signed and encrypted text request
    R->>P: Latest request for this grant
    P->>P: Verify current grant and device signature
    alt Owner approves the reviewed text
        P->>P: Sign and publish a new MDT file
    else Owner dismisses or revokes
        P->>P: Discard pending request
    end
```

## Losing or retiring a paired device

- On the primary device, select **Revoke device** for the lost key. This immediately discards its pending request and blocks later arrivals even when the other device is offline. A new pairing gets a different grant. The other device may still queue requests and publish under its own independent key. **Forget primary account** on that device removes its local link and unsent queue entry. The retired code cannot be imported again on that profile. Only the primary can revoke permission.
- Revocation does not erase copies already held by a relay or device. When retiring a trusted device, confirm recovery first, quit the app and daemon, disconnect provider sessions and securely erase the profile and OS credentials.
- **Older shared-seed pairings cannot be individually revoked.** If an old copy or the primary seed may be compromised, treat the author key as compromised. Remotely lock or erase the device where possible, revoke provider sessions and create an independent profile on a trusted device. Verify the new key with contacts through a separate trusted channel, ask them to block the old key and update circle memberships.

## Disposable test profiles

Core tests and the network lab use file-backed fixtures through `Store::open`. CLI and preview smoke tests explicitly set `MDT_EPHEMERAL_PROFILE` to the absolute path of a fresh, disposable profile. This stores raw seeds on disk for the test. Use only synthetic data and remove the directory afterward. A mismatched path or an existing `author.keychain` fails closed. Never use this option for real accounts or join a real account to a test profile.

The core integration tests use an in-memory credential provider. They exercise migration, interruption, pairing, key mismatches and unavailable storage without opening a user's keychain. The [CI recovery jobs](../.github/workflows/check.yml) exercise synthetic signing profiles through native credential stores on macOS, Windows and Linux. Real user-account permissions and full OS backup recovery still need checks on each target platform.
