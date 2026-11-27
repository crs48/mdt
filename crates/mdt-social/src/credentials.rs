//! Platform-native credential storage. Credentials never fall back to plaintext.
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
