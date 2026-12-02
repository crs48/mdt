//! The relay retains opaque, recipient-encrypted snapshots. Only the recipient can read its inbox.
use crate::{Identity, document::valid_id};
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_CIPHERTEXT: usize = 32 * 1024;
pub const PAGE: usize = 16;

pub fn domain_bytes<T: Serialize>(domain: &[u8], value: &T) -> Result<Vec<u8>> {
    let mut bytes = domain.to_vec();
    bytes.extend(serde_jcs::to_vec(value)?);
    Ok(bytes)
}

pub fn inbox(author: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"MDT roster inbox\0");
    hash.update(author);
    hex::encode(hash.finalize())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub inbox: String,
    pub slot: String,
    pub revision: i64,
    pub ciphertext: String,
    pub signature: String,
}

impl Envelope {
    fn bytes(&self) -> Result<Vec<u8>> {
        domain_bytes(
            b"MDT encrypted slot\0",
            &(&self.inbox, &self.slot, self.revision, &self.ciphertext),
        )
    }
    pub fn seal(
        account: &Identity,
        recipient: &str,
        channel: &str,
        revision: i64,
        data: &[u8],
    ) -> Result<Self> {
        let derived = account.sign(&domain_bytes(
            b"MDT private slot key\0",
            &(recipient, channel),
        )?);
        let writer = Identity::from_seed(Sha256::digest(derived.as_bytes()).into());
        let mut mail = Self {
            inbox: inbox(recipient),
            slot: writer.public_key(),
            revision,
            ciphertext: B64.encode(Identity::seal_for(recipient, data)?),
            signature: String::new(),
        };
        ensure!(
            mail.ciphertext.len() <= MAX_CIPHERTEXT,
            "Roster update too large"
        );
        mail.signature = writer.sign(&mail.bytes()?);
        Ok(mail)
    }
    pub fn verify(&self) -> Result<()> {
        ensure!(
            valid_id(&self.inbox)
                && valid_id(&self.slot)
                && self.revision > 0
                && (64..=MAX_CIPHERTEXT).contains(&self.ciphertext.len())
                && self.signature.len() == 128,
            "Invalid encrypted update"
        );
        Identity::verify(&self.slot, &self.bytes()?, &self.signature)
    }
    pub fn open(&self, account: &Identity) -> Result<Vec<u8>> {
        self.verify()?;
        ensure!(
            self.inbox == inbox(&account.public_key()),
            "Update addressed to a different inbox"
        );
        account.unseal(&B64.decode(&self.ciphertext)?)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadInbox {
    pub author: String,
    pub after: i64,
    pub issued: u64,
    pub signature: String,
}
impl ReadInbox {
    fn bytes(&self) -> Result<Vec<u8>> {
        domain_bytes(
            b"MDT read roster inbox\0",
            &(&self.author, self.after, self.issued),
        )
    }
    pub fn new(identity: &Identity, after: i64) -> Result<Self> {
        let mut r = Self {
            author: identity.public_key(),
            after,
            issued: crate::now(),
            signature: String::new(),
        };
        r.signature = identity.sign(&r.bytes()?);
        Ok(r)
    }
    pub fn verify(&self, now: u64) -> Result<()> {
        ensure!(
            valid_id(&self.author)
                && self.after >= 0
                && self.issued.abs_diff(now) <= 120
                && self.signature.len() == 128,
            "Invalid inbox read"
        );
        Identity::verify(&self.author, &self.bytes()?, &self.signature)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailItem {
    pub cursor: i64,
    pub envelope: Envelope,
}
