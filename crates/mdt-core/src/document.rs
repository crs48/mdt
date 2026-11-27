use crate::{Attachment, Identity};
use anyhow::{Context, Result, ensure};
use ed25519_dalek::{Signature, VerifyingKey};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_BODY: usize = 16 * 1024;
pub const MAX_IMPORT_BODY: usize = 256 * 1024;
pub const MAX_FILE: usize = 300 * 1024;
const DOMAIN: &[u8] = b"MDT signed post v1\0";

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn valid_id(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub platform: String,
    pub account: String,
    pub post_id: String,
    pub url: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub format: String,
    pub author: String,
    pub name: String,
    pub created_at: u64,
    pub nonce: String,
    pub reply_to: Option<String>,
    pub source: Option<Source>,
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub metadata: Metadata,
    pub body: String,
    pub id: String,
    pub signature: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    metadata: Metadata,
    id: String,
    signature: String,
}

#[derive(Serialize)]
struct Payload<'a> {
    metadata: &'a Metadata,
    body: &'a str,
}

impl Document {
    pub fn create(
        identity: &Identity,
        name: &str,
        body: String,
        reply_to: Option<String>,
        source: Option<Source>,
    ) -> Result<Self> {
        Self::create_with_attachments(identity, name, body, reply_to, source, vec![])
    }

    pub fn create_with_attachments(
        identity: &Identity,
        name: &str,
        body: String,
        reply_to: Option<String>,
        source: Option<Source>,
        attachments: Vec<Attachment>,
    ) -> Result<Self> {
        Self::create_at(identity, name, body, reply_to, source, attachments, now())
    }

    pub fn create_import(
        identity: &Identity,
        name: &str,
        body: String,
        source: Source,
        attachments: Vec<Attachment>,
        created_at: u64,
    ) -> Result<Self> {
        Self::create_at(
            identity,
            name,
            body,
            None,
            Some(source),
            attachments,
            created_at,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create_at(
        identity: &Identity,
        name: &str,
        body: String,
        reply_to: Option<String>,
        source: Option<Source>,
        attachments: Vec<Attachment>,
        created_at: u64,
    ) -> Result<Self> {
        let mut nonce = [0; 16];
        rand::rngs::OsRng.fill_bytes(&mut nonce);
        let mut document = Self {
            metadata: Metadata {
                format: "mdt.post.v1".into(),
                author: identity.public_key(),
                name: name.to_owned(),
                created_at,
                nonce: hex::encode(nonce),
                reply_to,
                source,
                attachments,
            },
            body,
            id: String::new(),
            signature: String::new(),
        };
        document.validate_payload()?;
        let bytes = document.signing_bytes()?;
        document.id = hex::encode(Sha256::digest(&bytes));
        document.signature = identity.sign(&bytes);
        Ok(document)
    }

    fn validate_payload(&self) -> Result<()> {
        let m = &self.metadata;
        ensure!(m.format == "mdt.post.v1", "Unsupported document format");
        ensure!(valid_id(&m.author), "Invalid author public key");
        ensure!(
            !m.name.trim().is_empty() && m.name.len() <= 80 && !m.name.contains(['\0', '\n', '\r']),
            "Name must be 1–80 bytes"
        );
        ensure!(
            m.created_at > 0 && m.created_at <= 9_007_199_254_740_991,
            "Invalid timestamp"
        );
        ensure!(
            m.nonce.len() == 32 && m.nonce.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid nonce"
        );
        ensure!(
            m.reply_to.as_ref().is_none_or(|id| valid_id(id)),
            "Invalid reply reference"
        );
        let limit = if m.source.is_some() {
            MAX_IMPORT_BODY
        } else {
            MAX_BODY
        };
        ensure!(
            (!self.body.trim().is_empty() || !m.attachments.is_empty())
                && self.body.len() <= limit
                && !self.body.contains('\0'),
            "Post is empty or exceeds the body limit"
        );
        ensure!(
            m.attachments.len() <= 8,
            "At most eight attachments per post"
        );
        let mut hashes = std::collections::HashSet::new();
        for attachment in &m.attachments {
            attachment.validate()?;
            ensure!(hashes.insert(&attachment.hash), "Duplicate attachment");
        }
        ensure!(
            m.attachments.iter().map(|a| a.size).sum::<u64>() <= crate::media::MAX_MEDIA_PER_POST,
            "Post media exceeds 100 MiB"
        );
        if let Some(source) = &m.source {
            ensure!(
                matches!(source.platform.as_str(), "x" | "bluesky"),
                "Unsupported source"
            );
            ensure!(
                !source.account.is_empty()
                    && source.account.len() <= 512
                    && !source.post_id.is_empty()
                    && source.post_id.len() <= 1024,
                "Invalid source identity"
            );
            ensure!(
                source.url.starts_with("https://")
                    && source.url.len() <= 2048
                    && source.created_at.len() <= 64,
                "Invalid source metadata"
            );
        }
        Ok(())
    }

    pub fn signing_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = DOMAIN.to_vec();
        bytes.extend(serde_jcs::to_vec(&Payload {
            metadata: &self.metadata,
            body: &self.body,
        })?);
        // JSON escaping can expand a short imported body beyond a peer frame.
        ensure!(
            bytes.len() <= MAX_FILE - 1024,
            "Encoded document exceeds the wire limit"
        );
        Ok(bytes)
    }

    pub fn verify(&self) -> Result<()> {
        self.validate_payload()?;
        ensure!(valid_id(&self.id), "Invalid event ID");
        let bytes = self.signing_bytes()?;
        ensure!(
            hex::encode(Sha256::digest(&bytes)) == self.id,
            "Document content does not match its ID"
        );
        let public: [u8; 32] = hex::decode(&self.metadata.author)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("Invalid public key"))?;
        let signature = Signature::from_slice(&hex::decode(&self.signature)?)
            .context("Invalid signature encoding")?;
        VerifyingKey::from_bytes(&public)?
            .verify_strict(&bytes, &signature)
            .context("Invalid author signature")?;
        Ok(())
    }

    /// JSON is the strict subset of YAML used in MDT's front matter. No executable
    /// tags, aliases, duplicate fields, implicit dates, or ambiguous YAML coercions.
    pub fn to_markdown(&self) -> Result<String> {
        self.verify()?;
        let header = Header {
            metadata: self.metadata.clone(),
            id: self.id.clone(),
            signature: self.signature.clone(),
        };
        Ok(format!(
            "---\n{}\n---\n{}",
            serde_json::to_string_pretty(&header)?,
            self.body
        ))
    }

    pub fn from_markdown(file: &str) -> Result<Self> {
        ensure!(file.len() <= MAX_FILE, "Document file exceeds limit");
        let rest = file
            .strip_prefix("---\n")
            .context("Missing MDT signing header")?;
        let (raw, body) = rest
            .split_once("\n---\n")
            .context("Missing header terminator")?;
        ensure!(raw.len() <= 16 * 1024, "Signing header too large");
        let header: Header = serde_json::from_str(raw).context("Invalid MDT signing header")?;
        let document = Self {
            metadata: header.metadata,
            body: body.into(),
            id: header.id,
            signature: header.signature,
        };
        document.verify()?;
        Ok(document)
    }
}
