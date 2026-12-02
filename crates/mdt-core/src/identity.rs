use anyhow::{Context, Result, ensure};
use ed25519_dalek::{Signer, SigningKey};
use rand::RngCore;
use std::{fs::OpenOptions, io::Write, path::Path};

/// Signing authority is deliberately separate from the transport endpoint key.
/// The prototype stores a restricted local key file; OS-keystore integration is pending.
pub struct Identity(SigningKey);

impl Identity {
    pub fn generate() -> Self {
        let mut bytes = [0; 32];
        rand::rngs::OsRng.fill_bytes(&mut bytes);
        Self::from_seed(bytes)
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
        let mut payload = b"MDT trusted device pairing\0".to_vec();
        payload.extend_from_slice(self.0.as_bytes());
        Ok(hex::encode(Self::seal_for(device, &payload)?))
    }
    pub(crate) fn paired_identity(&self, capsule: &str, expected: &str) -> Result<[u8; 32]> {
        ensure!(capsule.len() < 512, "Invalid pairing capsule");
        let payload = self.unseal(&hex::decode(capsule)?)?;
        let seed: [u8; 32] = payload
            .strip_prefix(b"MDT trusted device pairing\0")
            .context("Invalid pairing purpose")?
            .try_into()
            .context("Invalid account key")?;
        ensure!(
            Self::from_seed(seed).public_key() == expected,
            "Pairing capsule belongs to a different account"
        );
        Ok(seed)
    }

    pub fn verify(public_key: &str, bytes: &[u8], signature: &str) -> Result<()> {
        let key: [u8; 32] = hex::decode(public_key)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("Invalid public key length"))?;
        let signature = ed25519_dalek::Signature::from_slice(&hex::decode(signature)?)?;
        ed25519_dalek::VerifyingKey::from_bytes(&key)?.verify_strict(bytes, &signature)?;
        Ok(())
    }

    pub fn load_or_create(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => {
                ensure!(
                    bytes.len() == 32,
                    "Invalid signing key; refusing to replace it"
                );
                Ok(Self::from_seed(bytes.try_into().unwrap()))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let identity = Self::generate();
                let mut options = OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                let mut file = options.open(path).context("Create signing key")?;
                file.write_all(&identity.0.to_bytes())?;
                file.sync_all()?;
                Ok(identity)
            }
            Err(error) => Err(error).context("Read signing key"),
        }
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
