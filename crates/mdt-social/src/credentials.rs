//! Platform-native credential storage. Credentials never fall back to plaintext.
use anyhow::{Context, Result, ensure};
use mdt_core::{Store, identity::SigningKeyStore};
use std::{path::Path, sync::Arc};

#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub use keyring::{Entry, Error};

#[cfg(any(target_os = "ios", target_os = "android"))]
pub use keyring_core::Error;
#[cfg(any(target_os = "ios", target_os = "android"))]
pub struct Entry(keyring_core::Entry);
#[cfg(any(target_os = "ios", target_os = "android"))]
impl Entry {
    pub fn new(service: &str, account: &str) -> keyring_core::Result<Self> {
        #[cfg(target_os = "ios")]
        let store: std::sync::Arc<keyring_core::CredentialStore> =
            apple_native_keyring_store::protected::Store::new()?;
        #[cfg(target_os = "android")]
        let store: std::sync::Arc<keyring_core::CredentialStore> =
            android_native_keyring_store::Store::new_with_configuration(
                &std::collections::HashMap::from([("name", "mdt-oauth")]),
            )?;
        Ok(Self(keyring_core::Entry::new_in_store(
            &store, service, account,
        )?))
    }
    fn get_secret(&self) -> keyring_core::Result<Vec<u8>> {
        self.0.get_secret()
    }
    fn set_secret(&self, value: &[u8]) -> keyring_core::Result<()> {
        self.0.set_secret(value)
    }
    pub fn get_password(&self) -> keyring_core::Result<String> {
        self.0.get_password()
    }
    pub fn set_password(&self, value: &str) -> keyring_core::Result<()> {
        self.0.set_password(value)
    }
    pub fn delete_credential(&self) -> keyring_core::Result<()> {
        self.0.delete_credential()
    }
}

struct NativeSigningKeys;

const SIGNING_SERVICE: &str = "sh.mdt.signing.v1";

impl SigningKeyStore for NativeSigningKeys {
    fn write(&self, id: &str, seed: &[u8; 32]) -> Result<()> {
        Entry::new(SIGNING_SERVICE, id)
            .and_then(|entry| entry.set_secret(seed))
            .context("Could not save the MDT signing key. Unlock the OS credential store and retry")
    }

    fn read(&self, id: &str) -> Result<Vec<u8>> {
        Entry::new(SIGNING_SERVICE, id)
            .and_then(|entry| entry.get_secret())
            .context("Could not read the MDT signing key. Unlock or restore the OS credential store and retry")
    }
}

/// Shared by the CLI and the native app, including explicit profile paths.
/// Smoke tests explicitly select one disposable profile per process.
pub fn open_profile(root: &Path) -> Result<Store> {
    if let Some(disposable) = std::env::var_os("MDT_EPHEMERAL_PROFILE") {
        ensure!(
            root.is_absolute() && root == Path::new(&disposable),
            "MDT_EPHEMERAL_PROFILE must match the absolute test profile path"
        );
        return Store::open(root);
    }
    Store::open_with_keychain(root, Arc::new(NativeSigningKeys))
}

#[cfg(all(
    test,
    any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
mod tests {
    use super::*;
    use mdt_core::Identity;
    use std::fs;

    struct DisposableEntry(Entry);
    impl Drop for DisposableEntry {
        fn drop(&mut self) {
            let _ = self.0.delete_credential();
        }
    }

    #[test]
    #[ignore = "writes one random test credential to the native credential store"]
    fn native_signing_recovery() -> Result<()> {
        ensure!(
            std::env::var_os("MDT_EPHEMERAL_PROFILE").is_none(),
            "Native storage required"
        );
        let source = tempfile::tempdir()?;
        let root = source.path();
        let seed = rand::random::<[u8; 32]>();
        let expected = Identity::from_seed(seed).public_key();
        let legacy = root.join("author.key");
        fs::write(&legacy, [b"MDK1".as_slice(), &seed].concat())?;
        assert_eq!(open_profile(root)?.identity().public_key(), expected);

        let marker = fs::read(root.join("author.keychain"))?;
        let record: serde_json::Value = serde_json::from_slice(&marker)?;
        let id = record["active"]["id"]
            .as_str()
            .context("Missing entry ID")?;
        let credential = DisposableEntry(Entry::new(SIGNING_SERVICE, id)?);
        assert!(!legacy.exists());

        // Resume a migration interrupted just after its record became durable.
        fs::write(&legacy, [b"MDK1".as_slice(), &seed].concat())?;
        assert_eq!(open_profile(root)?.identity().public_key(), expected);
        assert!(!legacy.exists());

        // Restore the profile reference separately from the OS credential.
        let backup = tempfile::tempdir()?;
        let restored = backup.path().join("author.keychain");
        fs::write(&restored, &marker)?;
        credential.0.delete_credential()?;
        assert!(open_profile(backup.path()).is_err());
        credential.0.set_secret(&rand::random::<[u8; 32]>())?;
        assert!(open_profile(backup.path()).is_err());
        assert_eq!(fs::read(&restored)?, marker);
        assert!(!backup.path().join("author.key").exists());

        credential.0.set_secret(&seed)?;
        let recovered = open_profile(backup.path())?;
        let proof = b"MDT native recovery test";
        Identity::verify(&expected, proof, &recovered.identity().sign(proof))?;
        credential.0.delete_credential()?;
        assert!(matches!(credential.0.get_secret(), Err(Error::NoEntry)));
        Ok(())
    }
}
