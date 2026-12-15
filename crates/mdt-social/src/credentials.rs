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
