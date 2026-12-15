use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as BASE64};
use ed25519_dalek::{self as ed, Signer as _};
use ml_dsa::{self as ml, MlDsa44, Signer, Verifier};
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::{fs::OpenOptions, io::Write, path::Path};

pub(crate) const SUITE: &[u8; 4] = b"MDP1";
const MAGIC: &[u8; 4] = b"MDK1";
const CONTROL: &[u8] = b"MDT control v1\0";

const MEMBERSHIP: &[u8] = b"MDT membership v2\0";
pub(crate) const HYBRID_KEY: usize = 32 + 1312;
const MEMBERSHIP_BYTES: usize = HYBRID_KEY + 64 + 2420;

pub(crate) fn verify_hybrid(key: &[u8], message: &[u8], signatures: &[u8]) -> Result<()> {
    ensure!(
        key.len() == HYBRID_KEY && signatures.len() == 64 + 2420,
        "Invalid hybrid proof size"
    );
    let vk = ed::VerifyingKey::from_bytes(key[..32].try_into()?)?;
    // Match the web verifier's prime-order, canonical key requirements.
    let point = vk.to_edwards();
    ensure!(
        point.compress().as_bytes() == vk.as_bytes() && point.is_torsion_free(),
        "Invalid Ed25519 public key"
    );
    vk.verify_strict(message, &ed::Signature::from_slice(&signatures[..64])?)?;
    let pk = ml::EncodedVerifyingKey::<MlDsa44>::try_from(&key[32..])?;
    let sig = ml::Signature::<MlDsa44>::try_from(&signatures[64..])?;
    ml::VerifyingKey::<MlDsa44>::decode(&pk).verify(message, &sig)?;
    Ok(())
}

pub(crate) fn author_id(ed_key: &[u8], pq_digest: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(b"MDT author v1\0")
        .chain_update(SUITE)
        .chain_update(ed_key)
        .chain_update(pq_digest)
        .finalize()
        .into()
}

/// Signing authority is deliberately separate from the transport endpoint key.
/// The prototype stores a restricted local key file; OS-keystore integration is pending.
pub struct Identity {
    ed: ed::SigningKey,
    pq: ml::SigningKey<MlDsa44>,
    pq_digest: [u8; 32],
    author: [u8; 32],
}

impl Identity {
    fn fresh() -> [u8; 32] {
        let mut master = [0; 32];
        rand::rngs::OsRng.fill_bytes(&mut master);
        master
    }

    pub fn generate() -> Self {
        Self::from_seed(Self::fresh())
    }

    /// Accepts a fresh master secret. Never supply a seed used by another suite.
    pub fn from_seed(master: [u8; 32]) -> Self {
        let derive = |label: &[u8]| -> [u8; 32] {
            Sha256::new()
                .chain_update(label)
                .chain_update(master)
                .finalize()
                .into()
        };
        let ed = ed::SigningKey::from_bytes(&derive(b"MDT Ed25519 seed v1\0"));
        let pq = ml::SigningKey::from_seed(&derive(b"MDT ML-DSA-44 seed v1\0").into());
        let pq_digest: [u8; 32] = Sha256::digest(pq.as_ref().encode()).into();
        let author = author_id(ed.verifying_key().as_bytes(), &pq_digest);
        Self {
            ed,
            pq,
            pq_digest,
            author,
        }
    }

    /// Commitment to the Ed25519 and ML-DSA-44 keys.
    pub fn public_key(&self) -> String {
        hex::encode(self.author)
    }

    pub(crate) fn document_certificate(&self, count: u8, root: &[u8; 32]) -> Result<Vec<u8>> {
        let header = [SUITE.as_slice(), &self.author, &[count], root].concat();
        let message = [crate::proof::DOMAIN, &header].concat();
        self.hybrid_certificate(&message, &header)
    }

    fn hybrid_certificate(&self, message: &[u8], header: &[u8]) -> Result<Vec<u8>> {
        Ok([
            self.ed.verifying_key().as_bytes().as_slice(),
            self.pq.as_ref().encode().as_slice(),
            header,
            &self.ed.sign(message).to_bytes(),
            self.pq.try_sign(message)?.encode().as_slice(),
        ]
        .concat())
    }

    /// Bind both public keys and require both signatures for membership actions.
    pub fn sign_membership(&self, bytes: &[u8]) -> Result<String> {
        let message = [MEMBERSHIP, &self.author, bytes].concat();
        Ok(BASE64.encode(self.hybrid_certificate(&message, &[])?))
    }

    pub fn verify_membership(author: &str, bytes: &[u8], signature: &str) -> Result<()> {
        ensure!(
            signature.len() == (MEMBERSHIP_BYTES * 4).div_ceil(3),
            "Invalid membership signature length"
        );
        let raw = BASE64.decode(signature)?;
        ensure!(raw.len() == MEMBERSHIP_BYTES, "Invalid membership proof");
        let (key, signatures) = raw.split_at(HYBRID_KEY);
        let id = author_id(&key[..32], &Sha256::digest(&key[32..]));
        ensure!(hex::encode(id) == author, "Membership author mismatch");
        verify_hybrid(key, &[MEMBERSHIP, &id, bytes].concat(), signatures)
    }

    /// Only for non-membership, non-document control messages (classical authentication).
    /// Include the PQ key digest to let a verifier reconstruct the author ID.
    pub fn sign(&self, bytes: &[u8]) -> String {
        let message = [CONTROL, &self.author, bytes].concat();
        BASE64.encode(
            [
                self.ed.verifying_key().as_bytes().as_slice(),
                &self.pq_digest,
                &self.ed.sign(&message).to_bytes(),
            ]
            .concat(),
        )
    }

    pub fn verify(public_key: &str, bytes: &[u8], signature: &str) -> Result<()> {
        ensure!(signature.len() == 171, "Invalid control signature length");
        let raw: [u8; 128] = BASE64
            .decode(signature)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("Invalid control signature"))?;
        let key = ed::VerifyingKey::from_bytes(raw[..32].try_into()?)?;
        let author = author_id(key.as_bytes(), &raw[32..64]);
        ensure!(hex::encode(author) == public_key, "Control author mismatch");
        let message = [CONTROL, &author, bytes].concat();
        key.verify_strict(&message, &ed::Signature::from_slice(&raw[64..])?)?;
        Ok(())
    }

    pub fn load_or_create(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => {
                ensure!(
                    bytes.len() != 32,
                    "Legacy Ed25519 profile. Use a fresh profile for hybrid identities."
                );
                ensure!(
                    bytes.len() == 36 && bytes.starts_with(MAGIC),
                    "Invalid signing key; refusing to replace it"
                );
                Ok(Self::from_seed(bytes[4..].try_into()?))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let master = Self::fresh();
                let mut options = OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                let mut file = options.open(path).context("Create signing key")?;
                file.write_all(MAGIC)?;
                file.write_all(&master)?;
                file.sync_all()?;
                Ok(Self::from_seed(master))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_master_is_distinct_from_both_keys_and_legacy_seeds_are_rejected() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("author.key");
        let signer = Identity::load_or_create(&path)?;
        let data = std::fs::read(&path)?;
        assert_eq!(&data[..4], MAGIC);
        assert_ne!(data[4..], signer.ed.to_bytes());
        assert_ne!(&data[4..], signer.pq.as_seed().as_slice());
        assert_ne!(signer.ed.to_bytes(), signer.pq.to_seed().as_slice());
        assert_eq!(
            signer.public_key(),
            Identity::load_or_create(&path)?.public_key()
        );
        std::fs::write(&path, [7; 32])?;
        assert!(Identity::load_or_create(&path).is_err());
        assert_eq!(std::fs::read(&path)?, [7; 32]);
        Ok(())
    }

    #[test]
    fn membership_requires_both_keys_and_both_signatures() -> Result<()> {
        let signer = Identity::from_seed([19; 32]);
        let author = signer.public_key();
        let message = b"offer";
        let proof = signer.sign_membership(message)?;
        Identity::verify_membership(&author, message, &proof)?;
        assert!(Identity::verify_membership(&author, b"accept", &proof).is_err());
        assert!(Identity::verify_membership(&author, message, &signer.sign(message)).is_err());
        assert!(Identity::verify(&author, message, &proof).is_err());
        let raw = BASE64.decode(&proof)?;
        for offset in [0, 32, HYBRID_KEY, HYBRID_KEY + 64] {
            let mut corrupted = raw.clone();
            corrupted[offset] ^= 1;
            assert!(
                Identity::verify_membership(&author, message, &BASE64.encode(corrupted)).is_err()
            );
        }
        let other = Identity::from_seed([20; 32]);
        let substitute = author_id(&raw[..32], &other.pq_digest);
        let mut hybrid = raw;
        hybrid[32..HYBRID_KEY].copy_from_slice(other.pq.as_ref().encode().as_slice());
        assert!(
            Identity::verify_membership(&hex::encode(substitute), message, &BASE64.encode(hybrid))
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn control_signatures_bind_both_keys() -> Result<()> {
        let signer = Identity::from_seed([7; 32]);
        let author = signer.public_key();
        let proof = signer.sign(b"control");
        Identity::verify(&author, b"control", &proof)?;
        assert!(Identity::verify(&author, b"other", &proof).is_err());
        let mut raw = BASE64.decode(proof)?;
        raw[32] ^= 1;
        let substitute = hex::encode(author_id(&raw[..32], &raw[32..64]));
        let altered = BASE64.encode(raw);
        assert!(Identity::verify(&author, b"control", &altered).is_err());
        assert!(Identity::verify(&substitute, b"control", &altered).is_err());
        Ok(())
    }
}
