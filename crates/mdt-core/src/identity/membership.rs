//! A membership ID commits to the existing post verification key and a
//! domain-separated ML-DSA key. The profile credential stays in its original store.
use super::Identity;
use anyhow::{Result, ensure};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as BASE64};
use ed25519_dalek as ed;
use ml_dsa::{self as ml, MlDsa44, Signer, Verifier};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

const SUITE: &[u8; 4] = b"MDP1";
const MEMBERSHIP: &[u8] = b"MDT membership v2\0";
const HYBRID_KEY: usize = 32 + 1312;
const MEMBERSHIP_BYTES: usize = HYBRID_KEY + 64 + 2420;

fn verify_hybrid(key: &[u8], message: &[u8], signatures: &[u8]) -> Result<()> {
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

fn author_id(ed_key: &[u8], pq_digest: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(b"MDT author v1\0")
        .chain_update(SUITE)
        .chain_update(ed_key)
        .chain_update(pq_digest)
        .finalize()
        .into()
}

pub(super) struct Credentials {
    pq: ml::SigningKey<MlDsa44>,
    id: [u8; 32],
}

impl Identity {
    fn credentials(&self) -> &Credentials {
        self.1.get_or_init(|| {
            let seed = Zeroizing::new(<[u8; 32]>::from(
                Sha256::new()
                    .chain_update(b"MDT membership ML-DSA-44 seed v2\0")
                    .chain_update(self.0.as_bytes())
                    .finalize(),
            ));
            let pq = ml::SigningKey::from_seed((&*seed).into());
            let id = author_id(
                self.0.verifying_key().as_bytes(),
                &Sha256::digest(pq.as_ref().encode()),
            );
            Credentials { pq, id }
        })
    }

    pub fn membership_key(&self) -> String {
        hex::encode(self.credentials().id)
    }

    /// Extract the post key from a proof that has already been verified.
    pub fn membership_post_key(signature: &str) -> Result<String> {
        ensure!(
            signature.len() == (MEMBERSHIP_BYTES * 4).div_ceil(3),
            "Invalid membership proof"
        );
        let prefix = BASE64.decode(&signature.as_bytes()[..44])?;
        Ok(hex::encode(&prefix[..32]))
    }

    pub fn sign_membership(&self, bytes: &[u8]) -> Result<String> {
        let keys = self.credentials();
        let message = [MEMBERSHIP, &keys.id, bytes].concat();
        Ok(BASE64.encode(
            [
                self.0.verifying_key().as_bytes().as_slice(),
                keys.pq.as_ref().encode().as_slice(),
                &self.0.sign(&message).to_bytes(),
                keys.pq.try_sign(&message)?.encode().as_slice(),
            ]
            .concat(),
        ))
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
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn membership_requires_both_keys_and_both_signatures() -> Result<()> {
        let signer = Identity::from_seed([19; 32]);
        let author = signer.membership_key();
        let message = b"offer";
        let proof = signer.sign_membership(message)?;
        Identity::verify_membership(&author, message, &proof)?;
        assert!(Identity::verify_membership(&author, b"accept", &proof).is_err());
        assert!(Identity::verify_membership(&author, message, &signer.sign(message)).is_err());
        assert!(Identity::verify(&author, message, &proof).is_err());
        assert_eq!(Identity::membership_post_key(&proof)?, signer.public_key());
        let raw = BASE64.decode(&proof)?;
        for offset in [0, 32, HYBRID_KEY, HYBRID_KEY + 64] {
            let mut corrupted = raw.clone();
            corrupted[offset] ^= 1;
            assert!(
                Identity::verify_membership(&author, message, &BASE64.encode(corrupted)).is_err()
            );
        }
        let other = Identity::from_seed([20; 32]);
        let substitute = author_id(
            &raw[..32],
            &Sha256::digest(other.credentials().pq.as_ref().encode()),
        );
        let mut hybrid = raw;
        hybrid[32..HYBRID_KEY].copy_from_slice(other.credentials().pq.as_ref().encode().as_slice());
        assert!(
            Identity::verify_membership(&hex::encode(substitute), message, &BASE64.encode(hybrid))
                .is_err()
        );
        Ok(())
    }
}
