//! Wire compatibility for the deployed encrypted roster relay. These keys
//! and signatures are specific to mailbox operations. They grant no rights
//! over documents, discovery, witness submissions or any other MDT identity.
use anyhow::{Result, ensure};
use ed25519_dalek::{Signature, VerifyingKey};
use mdt_core::document::valid_id;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_CIPHERTEXT: usize = 32 * 1024;
pub(crate) const PAGE: usize = 16;

pub(crate) fn inbox(author: &str) -> String {
    hex::encode(
        Sha256::new()
            .chain_update(b"MDT roster inbox\0")
            .chain_update(author)
            .finalize(),
    )
}

fn verify(key: &str, domain: &[u8], fields: impl Serialize, signature: &str) -> Result<()> {
    ensure!(
        valid_id(key) && signature.len() == 128,
        "Invalid mailbox signature"
    );
    let mut bytes = domain.to_vec();
    bytes.extend(serde_jcs::to_vec(&fields)?);
    let mut public = [0; 32];
    hex::decode_to_slice(key, &mut public)?;
    VerifyingKey::from_bytes(&public)?
        .verify_strict(&bytes, &Signature::from_slice(&hex::decode(signature)?)?)?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Envelope {
    pub inbox: String,
    pub slot: String,
    pub revision: i64,
    ciphertext: String,
    signature: String,
}
impl Envelope {
    pub fn verify(&self) -> Result<()> {
        ensure!(
            valid_id(&self.inbox)
                && self.revision > 0
                && (64..=MAX_CIPHERTEXT).contains(&self.ciphertext.len())
                && self
                    .ciphertext
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')),
            "Invalid encrypted update"
        );
        verify(
            &self.slot,
            b"MDT encrypted slot\0",
            (&self.inbox, &self.slot, self.revision, &self.ciphertext),
            &self.signature,
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReadInbox {
    pub author: String,
    pub after: i64,
    issued: u64,
    signature: String,
}
impl ReadInbox {
    pub fn verify(&self, now: u64) -> Result<()> {
        ensure!(
            self.after >= 0 && self.issued.abs_diff(now) <= 120,
            "Invalid inbox read"
        );
        verify(
            &self.author,
            b"MDT read roster inbox\0",
            (&self.author, self.after, self.issued),
            &self.signature,
        )
    }
}

#[derive(Serialize)]
pub(crate) struct MailItem {
    pub cursor: i64,
    pub envelope: Envelope,
}
