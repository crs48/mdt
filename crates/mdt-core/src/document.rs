pub use crate::frontmatter::{MAX_COLLECTION, MAX_DEPTH, MAX_FIELDS, MAX_HEADER};
use crate::{Attachment, Identity, proof::MAX_PROOF_TEXT, questions::Interaction};
use anyhow::{Context, Result, ensure};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

/// Published files and their JSON transport envelopes are both bounded.
pub const MAX_BODY: usize = 256 * 1024;
pub const MAX_ATTACHMENTS: usize = 32;
pub const MAX_IMPORT_BODY: usize = 256 * 1024;
pub const MAX_FILE: usize = 512 * 1024;
pub const POST_FORMAT: &str = "mdt.post.v5";
pub const WITHDRAWAL_FORMAT: &str = "mdt.withdrawal.v3";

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
    pub interaction: Option<Interaction>,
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
    /// Exact unsigned TOML header, including its final LF. Never reserialize on receipt.
    /// `metadata` is a checked projection of these signed bytes for clients and indexes.
    pub header: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    metadata: Metadata,
}

impl Document {
    /// Visible text only. MDT's display metadata, attachment labels and
    /// internal references are rendered separately in compact previews.
    pub fn plain_text(&self) -> String {
        use pulldown_cmark::{Event, Parser, Tag, TagEnd};
        let mut text = String::new();
        let mut skip_depth = 0;
        for event in Parser::new(&self.body) {
            if skip_depth > 0 {
                match event {
                    Event::Start(_) => skip_depth += 1,
                    Event::End(_) => skip_depth -= 1,
                    _ => {}
                }
                continue;
            }
            match event {
                Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. })
                    if dest_url.starts_with("mdt://") || dest_url.starts_with("media/") =>
                {
                    skip_depth = 1;
                }
                Event::Text(part) | Event::Code(part) => text.push_str(&part),
                Event::SoftBreak
                | Event::HardBreak
                | Event::Rule
                | Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item) => {
                    text.push(' ')
                }
                _ => {}
            }
        }
        text
    }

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
            None,
            None,
        )
    }

    pub fn create_interactive(
        identity: &Identity,
        name: &str,
        body: String,
        reply_to: Option<String>,
        interaction: Interaction,
    ) -> Result<Self> {
        Self::create_post(identity, name, body, reply_to, vec![], Some(interaction))
    }

    pub(crate) fn create_post(
        identity: &Identity,
        name: &str,
        body: String,
        reply_to: Option<String>,
        attachments: Vec<Attachment>,
        interaction: Option<Interaction>,
    ) -> Result<Self> {
        Self::create_at(
            identity,
            name,
            body,
            reply_to,
            None,
            attachments,
            now(),
            vec![],
            None,
            interaction,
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
            None,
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
        interaction: Option<Interaction>,
        revision: Option<Revision>,
    ) -> Result<Self> {
        let mut nonce = [0; 16];
        rand::rngs::OsRng.fill_bytes(&mut nonce);
        let mut document = Self {
            metadata: Metadata {
                format: POST_FORMAT.into(),
                author: identity.public_key(),
                name: name.to_owned(),
                created_at,
                nonce: hex::encode(nonce),
                reply_to,
                source,
                attachments,
                interaction,
                revision,
                withdrawal: None,
                ai,
                feedback,
            },
            body,
            id: String::new(),
            signature: String::new(),
            header: String::new(),
        };
        document.seal(identity)?;
        Ok(document)
    }

    fn validate_payload(&self) -> Result<()> {
        let m = &self.metadata;
        ensure!(
            matches!(m.format.as_str(), POST_FORMAT | WITHDRAWAL_FORMAT),
            "Unsupported document format"
        );
        ensure!(
            (m.format == WITHDRAWAL_FORMAT) == m.withdrawal.is_some(),
            "Withdrawal metadata requires the withdrawal format"
        );
        if let Some(f) = &m.feedback {
            ensure!(
                m.format == POST_FORMAT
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
                    <= 12 * 1024,
                "Shared conversation is too long"
            );
            ensure!(
                m.format == POST_FORMAT && m.ai.len() <= 8 && m.ai.iter().all(AiCredit::valid),
                "Invalid AI attribution"
            );
        }
        if let Some(interaction) = &m.interaction {
            ensure!(
                m.withdrawal.is_none() && m.source.is_none(),
                "Only native posts support interactions"
            );
            if let Interaction::Question(prompt) = interaction {
                ensure!(
                    prompt.reuse_of.as_deref() != Some(self.id.as_str()),
                    "A question cannot reuse itself"
                );
            }
            if matches!(interaction, Interaction::PollReport(_)) {
                ensure!(
                    m.attachments.is_empty() && m.revision.is_none(),
                    "Reports must be original and attachment-free"
                );
            }
            interaction.validate(&self.body, m.reply_to.as_deref())?;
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
            ensure!(m.format == POST_FORMAT, "Revisions require the post format");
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
            m.attachments.len() <= MAX_ATTACHMENTS,
            "Too many attachments"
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

    pub fn canonical_markdown(&self) -> Result<String> {
        self.validate_payload()?;
        ensure!(
            self.header.len() <= crate::frontmatter::MAX_HEADER && self.header.ends_with('\n'),
            "Invalid signed header length or terminator"
        );
        let header_file = format!("+++\n{}+++\n", self.header);
        let (header, remainder) =
            crate::frontmatter::parse::<Header>(&header_file)?.context("Missing signed header")?;
        ensure!(
            remainder.is_empty() && header.metadata == self.metadata,
            "Metadata differs from the signed header"
        );
        Ok(header_file + &self.body)
    }

    /// Only creation/revision paths call this. Receiving, indexing and exporting
    /// preserve the original header bytes and never re-sign or normalize them.
    fn seal(&mut self, identity: &Identity) -> Result<()> {
        ensure!(
            self.metadata.author == identity.public_key(),
            "Wrong signing key"
        );
        self.header = toml::to_string_pretty(&Header {
            metadata: self.metadata.clone(),
        })?;
        let file = self.canonical_markdown()?;
        self.id = hex::encode(Sha256::digest(file.as_bytes()));
        self.signature = crate::proof::sign(identity, std::slice::from_ref(&self.id))?.remove(0);
        self.verify_evidence(file.len())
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
        record.metadata.format = WITHDRAWAL_FORMAT.into();
        record.metadata.withdrawal = Some(Withdrawal {
            root: root.into(),
            scope: "post".into(),
        });
        record.body = reason;
        record.seal(identity)?;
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
        parents: Vec<String>,
        attachments: Vec<Attachment>,
    ) -> Result<Self> {
        Self::create_interactive_revision(
            identity,
            name,
            body,
            original,
            parents,
            attachments,
            None,
        )
    }

    pub fn create_interactive_revision(
        identity: &Identity,
        name: &str,
        body: String,
        original: &Document,
        mut parents: Vec<String>,
        attachments: Vec<Attachment>,
        interaction: Option<Interaction>,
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
        Self::create_at(
            identity,
            name,
            body,
            original.metadata.reply_to.clone(),
            original.metadata.source.clone(),
            attachments,
            now(),
            original.metadata.ai.clone(),
            original.metadata.feedback.clone(),
            interaction,
            Some(Revision {
                root: original.id.clone(),
                parents,
            }),
        )
    }

    pub fn verify(&self) -> Result<()> {
        ensure!(valid_id(&self.id), "Invalid event ID");
        let file = self.canonical_markdown()?;
        ensure!(
            hex::encode(Sha256::digest(file.as_bytes())) == self.id,
            "File bytes do not match the document ID"
        );
        self.verify_evidence(file.len())
    }

    // Call only after validating the payload and deriving or checking the ID
    // against the exact bytes. A freshly parsed file needs no second TOML pass.
    fn verify_evidence(&self, canonical_len: usize) -> Result<()> {
        ensure!(self.signature.len() <= MAX_PROOF_TEXT, "Oversized proof");
        // Reserve the longest archive path now, even for a one-leaf certificate.
        ensure!(
            canonical_len + MAX_PROOF_TEXT + 15 <= MAX_FILE
                && serde_json::to_vec(self)?.len() - self.signature.len() + MAX_PROOF_TEXT
                    <= MAX_FILE,
            "Document exceeds the file or wire limit"
        );
        crate::proof::verify(&self.metadata.author, &self.id, &self.signature)
    }

    /// Self-contained export. The detachable second line is outside the file ID.
    pub fn to_markdown(&self) -> Result<String> {
        self.verify()?;
        Ok(format!(
            "+++\nsignature = \"{}\"\n{}+++\n{}",
            self.signature, self.header, self.body
        ))
    }

    pub fn from_markdown(file: &str) -> Result<Self> {
        ensure!(file.len() <= MAX_FILE, "Document file exceeds limit");
        let (signature, rest) = file
            .strip_prefix("+++\nsignature = \"")
            .context("Missing MDT proof. Open the library or a portable export.")?
            .split_once("\"\n")
            .context("Invalid MDT signature line")?;
        Self::from_parts(&format!("+++\n{rest}"), signature.into())
    }

    pub fn from_parts(file: &str, signature: String) -> Result<Self> {
        ensure!(
            file.len() <= MAX_FILE && file.starts_with("+++\n"),
            "Invalid MDT file"
        );
        let (header, body) =
            crate::frontmatter::parse::<Header>(file)?.context("Missing MDT signing header")?;
        let document = Self {
            metadata: header.metadata,
            body: body.into(),
            id: hex::encode(Sha256::digest(file.as_bytes())),
            signature,
            header: file[4..file.len() - body.len() - 4].into(),
        };
        document.validate_payload()?;
        document.verify_evidence(file.len())?;
        Ok(document)
    }
}
