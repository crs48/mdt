use crate::{Attachment, Identity};
use anyhow::{Context, Result, ensure};
use ed25519_dalek::{Signature, VerifyingKey};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

/// v2 supports long-form Markdown while keeping the existing bounded wire frame.
pub const MAX_BODY: usize = 256 * 1024;
pub const MAX_ATTACHMENTS: usize = 32;
pub const MAX_IMPORT_BODY: usize = 256 * 1024;
pub const MAX_FILE: usize = 300 * 1024;
const DOMAIN: &[u8] = b"MDT signed post v1\0";
const DOMAIN_V2: &[u8] = b"MDT signed post v2\0";
const WITHDRAWAL_DOMAIN: &[u8] = b"MDT signed withdrawal v1\0";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Withdrawal {
    pub root: String,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    pub root: String,
    pub parents: Vec<String>,
}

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
pub struct AiCredit {
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub reported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_history: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FeedbackMetadata {
    pub version: String,
    pub area: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_trace: Option<String>,
}

impl AiCredit {
    fn valid(&self) -> bool {
        matches!(
            self.provider.as_str(),
            "local" | "claude" | "codex" | "unknown"
        ) && match self.model.as_deref() {
            None => !self.reported,
            Some(id) => {
                id.len() <= 160
                    && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._:+/-".contains(&b))
                    && !id.contains("..")
                    && !matches!(
                        id.split_once('/')
                            .map(|(root, _)| root.to_ascii_lowercase())
                            .as_deref(),
                        Some("users" | "home" | "tmp" | "private" | "var")
                    )
            }
        }
    }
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<Revision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawal: Option<Withdrawal>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ai: Vec<AiCredit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<FeedbackMetadata>,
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
        Self::create_at(
            identity,
            name,
            body,
            reply_to,
            source,
            attachments,
            now(),
            vec![],
            None,
        )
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
            vec![],
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create_at(
        identity: &Identity,
        name: &str,
        body: String,
        reply_to: Option<String>,
        source: Option<Source>,
        attachments: Vec<Attachment>,
        created_at: u64,
        ai: Vec<AiCredit>,
        feedback: Option<FeedbackMetadata>,
    ) -> Result<Self> {
        let mut nonce = [0; 16];
        rand::rngs::OsRng.fill_bytes(&mut nonce);
        let mut document = Self {
            metadata: Metadata {
                format: "mdt.post.v2".into(),
                author: identity.public_key(),
                name: name.to_owned(),
                created_at,
                nonce: hex::encode(nonce),
                reply_to,
                source,
                attachments,
                revision: None,
                withdrawal: None,
                ai,
                feedback,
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
        ensure!(
            matches!(
                m.format.as_str(),
                "mdt.post.v1" | "mdt.post.v2" | "mdt.withdrawal.v1"
            ),
            "Unsupported document format"
        );
        ensure!(
            (m.format == "mdt.withdrawal.v1") == m.withdrawal.is_some(),
            "Withdrawal metadata requires mdt.withdrawal.v1"
        );
        if let Some(f) = &m.feedback {
            ensure!(
                m.format == "mdt.post.v2"
                    && f.version.len() <= 64
                    && f.area.len() <= 128
                    && f.stack_trace.as_ref().is_none_or(|t| t.len() <= 16 * 1024),
                "Invalid feedback metadata"
            );
        }
        if !m.ai.is_empty() {
            ensure!(
                m.ai.iter()
                    .filter_map(|a| a.chat_history.as_ref())
                    .map(String::len)
                    .sum::<usize>()
                    <= 24 * 1024,
                "Shared conversation is too long"
            );
            ensure!(
                m.format == "mdt.post.v2" && m.ai.len() <= 8 && m.ai.iter().all(AiCredit::valid),
                "Invalid AI attribution"
            );
        }
        if let Some(withdrawal) = &m.withdrawal {
            ensure!(
                valid_id(&withdrawal.root)
                    && withdrawal.root != self.id
                    && withdrawal.scope == "post",
                "Invalid withdrawal target or scope"
            );
            ensure!(
                m.revision.is_none()
                    && m.source.is_none()
                    && m.reply_to.is_none()
                    && m.attachments.is_empty(),
                "Withdrawal records cannot contain post content references"
            );
            ensure!(
                self.body.len() <= 4096,
                "Withdrawal explanation exceeds 4 KiB"
            );
        }
        if let Some(revision) = &m.revision {
            ensure!(m.format == "mdt.post.v2", "Revisions require mdt.post.v2");
            ensure!(
                valid_id(&revision.root) && revision.root != self.id,
                "Invalid revision root"
            );
            ensure!(
                (1..=8).contains(&revision.parents.len())
                    && revision
                        .parents
                        .iter()
                        .all(|p| valid_id(p) && p != &self.id)
                    && revision.parents.windows(2).all(|p| p[0] < p[1]),
                "Revision parents must be one to eight sorted unique IDs"
            );
        }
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
        } else if m.format == "mdt.post.v1" {
            16 * 1024
        } else {
            MAX_BODY
        };
        ensure!(
            (m.withdrawal.is_some() || !self.body.trim().is_empty() || !m.attachments.is_empty())
                && self.body.len() <= limit
                && !self.body.contains('\0'),
            "Post is empty or exceeds the body limit"
        );
        ensure!(
            m.attachments.len()
                <= if m.format == "mdt.post.v1" {
                    8
                } else {
                    MAX_ATTACHMENTS
                },
            "Too many attachments for this document version"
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
                matches!(source.platform.as_str(), "x" | "bluesky" | "substack"),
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
        let mut bytes = match self.metadata.format.as_str() {
            "mdt.post.v1" => DOMAIN,
            "mdt.post.v2" => DOMAIN_V2,
            "mdt.withdrawal.v1" => WITHDRAWAL_DOMAIN,
            _ => anyhow::bail!("Unsupported document format"),
        }
        .to_vec();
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

    pub fn root_id(&self) -> &str {
        if let Some(withdrawal) = &self.metadata.withdrawal {
            return &withdrawal.root;
        }
        self.metadata
            .revision
            .as_ref()
            .map_or(&self.id, |r| &r.root)
    }

    pub fn is_withdrawal(&self) -> bool {
        self.metadata.withdrawal.is_some()
    }

    /// A signed instruction scoped to this key and root, never to another author's records.
    pub fn create_withdrawal(
        identity: &Identity,
        name: &str,
        root: &str,
        reason: String,
    ) -> Result<Self> {
        let mut record = Self::create(identity, name, "Withdrawn".into(), None, None)?;
        record.metadata.format = "mdt.withdrawal.v1".into();
        record.metadata.withdrawal = Some(Withdrawal {
            root: root.into(),
            scope: "post".into(),
        });
        record.body = reason;
        record.validate_payload()?;
        let bytes = record.signing_bytes()?;
        record.id = hex::encode(Sha256::digest(&bytes));
        record.signature = identity.sign(&bytes);
        record.verify()?;
        Ok(record)
    }

    /// Shared posts put the attribution record first in their signed display header.
    pub fn is_collaborative(&self) -> bool {
        self.body.starts_with("<!--mdt-display:{\"credits\":")
    }

    /// The store validates ancestry and authorization against the retained files.
    pub fn create_revision(
        identity: &Identity,
        name: &str,
        body: String,
        original: &Document,
        mut parents: Vec<String>,
        attachments: Vec<Attachment>,
    ) -> Result<Self> {
        original.verify()?;
        ensure!(
            !original.is_collaborative(),
            "Published collaborations are immutable"
        );
        ensure!(
            original.metadata.revision.is_none()
                && !original.is_withdrawal()
                && original.metadata.author == identity.public_key(),
            "Only the original author can revise this post"
        );
        parents.sort();
        let mut post = Self::create_with_attachments(
            identity,
            name,
            body,
            original.metadata.reply_to.clone(),
            original.metadata.source.clone(),
            attachments,
        )?;
        post.metadata
            .feedback
            .clone_from(&original.metadata.feedback);
        post.metadata.ai.clone_from(&original.metadata.ai);
        post.metadata.revision = Some(Revision {
            root: original.id.clone(),
            parents,
        });
        post.validate_payload()?;
        let bytes = post.signing_bytes()?;
        post.id = hex::encode(Sha256::digest(&bytes));
        post.signature = identity.sign(&bytes);
        post.verify()?;
        Ok(post)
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

    /// TOML is a readable representation of the unchanged v1 signed data model.
    /// Missing optional TOML fields become the same canonical JSON null values.
    pub fn to_markdown(&self) -> Result<String> {
        self.verify()?;
        let header = Header {
            metadata: self.metadata.clone(),
            id: self.id.clone(),
            signature: self.signature.clone(),
        };
        let file = crate::frontmatter::render(&header, &self.body)?;
        ensure!(file.len() <= MAX_FILE, "Document file exceeds limit");
        Ok(file)
    }

    pub fn from_markdown(file: &str) -> Result<Self> {
        ensure!(file.len() <= MAX_FILE, "Document file exceeds limit");
        let (header, body) =
            crate::frontmatter::parse::<Header>(file)?.context("Missing MDT signing header")?;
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
