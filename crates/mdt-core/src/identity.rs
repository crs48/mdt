use anyhow::{Context, Result, ensure};
use ed25519_dalek::{Signer, SigningKey};
use rand::RngCore;
use std::path::Path;
use zeroize::Zeroizing;

mod keys;
pub(crate) use keys::ProfileKeys;
pub use keys::SigningKeyStore;

/// Signing authority is deliberately separate from the transport endpoint key.
pub struct Identity(SigningKey);

impl Identity {
    pub fn generate() -> Self {
        let mut bytes = Zeroizing::new([0; 32]);
        rand::rngs::OsRng.fill_bytes(bytes.as_mut());
        Self(SigningKey::from_bytes(&bytes))
    }

    pub fn from_seed(bytes: [u8; 32]) -> Self {
        Self(SigningKey::from_bytes(&bytes))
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
    /// Only the trusted native pairing UI exposes this operation.
    pub fn pair_capsule(&self, device: &str) -> Result<String> {
        ensure!(device != self.public_key(), "Choose the new device's key");
        let mut payload = Zeroizing::new(b"MDT trusted device pairing\0".to_vec());
        payload.extend_from_slice(self.0.as_bytes());
        Ok(hex::encode(Self::seal_for(device, &payload)?))
    }
    pub(crate) fn paired_identity(&self, capsule: &str, expected: &str) -> Result<Self> {
        ensure!(capsule.len() < 512, "Invalid pairing capsule");
        let payload = Zeroizing::new(self.unseal(&hex::decode(capsule)?)?);
        let seed: &[u8; 32] = payload
            .strip_prefix(b"MDT trusted device pairing\0")
            .context("Invalid pairing purpose")?
            .try_into()
            .context("Invalid account key")?;
        let identity = Self(SigningKey::from_bytes(seed));
        ensure!(
            identity.public_key() == expected,
            "Pairing capsule belongs to a different account"
        );
        Ok(identity)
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
