# Signing keys and device recovery

**Back up the profile and plan how to recover its signing authority before retiring a device.** Posts and attachments can be public. Keep the profile itself private. It also contains transport credentials, local records and drafts.

The CLI and native app store the Ed25519 seed in the OS credential store, including when you specify a custom profile. On desktop, [the keyring backend](https://docs.rs/keyring/4.2.0/keyring/v1/index.html) uses macOS Keychain, Windows Credential Manager or Secret Service on Linux. Mobile uses the same native backends as MDT's OAuth credentials. Check actual device support and restore behavior before relying on it. A missing or locked credential store prevents opening a signing profile. An existing app or daemon can still sign with the key already in memory.

The profile's `author.keychain` records the public key and a random credential identifier for service `sh.mdt.signing.v1`. A paired profile also retains its original device reference when available. Keep this file in your encrypted backups. A copy alone cannot restore the signing seed on another machine. Anyone who can run trusted MDT code under your account and access the credentials may be able to sign. This design still loads the seed into memory for signatures, circle decryption and device pairing.

## Upgrading an existing profile

On first open, MDT holds the profile lock and migrates both `author.key` and `linked-author.key` if present. The linked key remains the active author.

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
3. If another trusted device can still sign, open **Pair my devices** on that device and on a fresh profile. Compare the complete public keys directly on both devices. Authorize the new key, transfer the encrypted code privately, supply the original account key on the new device, then restart MDT. Verify the original author key before publishing. Pairing restores signing ability. It does not restore files, social connections or primary-device circle administration.
4. If every copy of the seed is gone, create a new profile and notify contacts through a previously verified channel. Existing signed posts remain verifiable. The new key cannot revise or withdraw the old author's posts.

## Losing or retiring a paired device

**Pairing copies the same signing seed. MDT cannot revoke one device independently.** A former device can retain the ability to sign and decrypt circle messages even if you stop syncing. Deleting its local data or removing a peer cannot invalidate a copied seed.

- When retiring a trusted device, confirm recovery first. Quit the app and daemon, disconnect provider sessions, and erase the profile and its credentials as part of securely erasing the device. Removing only the profile directory leaves OS credentials behind.
- If a device or backup may have been compromised, stop trusting the entire author key. Remotely lock or erase the device where possible. Revoke connected account sessions at each provider. Create an independent profile on a trusted device. Verify the new author key with contacts through a separate trusted channel, ask them to block the old key and update circle memberships, then pair only verified devices. Avoid using the compromised key as the sole proof of the change.
- Independent revocation requires a future protocol with distinct device keys, signed delegations and a way for peers to learn and enforce revocations. Existing signatures carry no device identifier.

## Disposable test profiles

Core tests and the network lab use file-backed fixtures through `Store::open`. CLI and preview smoke tests explicitly set `MDT_EPHEMERAL_PROFILE` to the absolute path of a fresh, disposable profile. This stores raw seeds on disk for the test. Use only synthetic data and remove the directory afterward. A mismatched path or an existing `author.keychain` fails closed. Never use this option for real accounts or join a real account to a test profile.

The integration tests use an in-memory credential provider. They exercise migration, interruption, pairing, key mismatches and unavailable storage without opening a user's keychain. Native account permissions and backup recovery still need checks on each supported OS.
