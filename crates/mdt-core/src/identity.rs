use anyhow::{Result, ensure};
use ed25519_dalek::{Signer, SigningKey};
use rand::RngCore;
use std::path::Path;
use zeroize::Zeroizing;

mod keys;
pub(crate) use keys::ProfileKeys;
pub use keys::SigningKeyStore;

/// Signing authority is deliberately separate from the transport endpoint key.
pub struct Identity(SigningKey, std::sync::OnceLock<membership::Credentials>);
mod membership;

impl Identity {
    pub fn generate() -> Self {
        let mut bytes = Zeroizing::new([0; 32]);
        rand::rngs::OsRng.fill_bytes(bytes.as_mut());
        Self(SigningKey::from_bytes(&bytes), Default::default())
    }

    pub fn from_seed(bytes: [u8; 32]) -> Self {
        Self(SigningKey::from_bytes(&bytes), Default::default())
    }

    pub fn public_key(&self) -> String {
        hex::encode(self.0.verifying_key().as_bytes())
    }

    pub fn sign(&self, bytes: &[u8]) -> String {
        hex::encode(self.0.sign(bytes).to_bytes())
    }

    pub(crate) fn seal_for(recipient: &str, bytes: &[u8]) -> Result<Vec<u8>> {
        let raw: [u8; 32] = hex::decode(recipient)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("Invalid recipient key"))?;
        let ed = ed25519_dalek::VerifyingKey::from_bytes(&raw)?;
        ensure!(!ed.is_weak(), "Invalid recipient key");
        crypto_box::PublicKey::from(ed.to_montgomery().to_bytes())
            .seal(&mut rand::rngs::OsRng, bytes)
            .map_err(|_| anyhow::anyhow!("Could not encrypt to recipient"))
    }
    pub(crate) fn unseal(&self, bytes: &[u8]) -> Result<Vec<u8>> {
        crypto_box::SecretKey::from(self.0.to_scalar_bytes())
            .unseal(bytes)
            .map_err(|_| anyhow::anyhow!("Could not open encrypted envelope"))
    }
    pub fn verify(public_key: &str, bytes: &[u8], signature: &str) -> Result<()> {
        let key: [u8; 32] = hex::decode(public_key)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("Invalid public key length"))?;
        let signature = ed25519_dalek::Signature::from_slice(&hex::decode(signature)?)?;
        ed25519_dalek::VerifyingKey::from_bytes(&key)?.verify_strict(bytes, &signature)?;
        Ok(())
    }
}

pub fn private_directory(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
