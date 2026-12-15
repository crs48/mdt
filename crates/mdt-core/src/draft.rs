//! Unsigned, editable input. Signing authority is supplied by the local account.
use crate::{Attachment, BlobStore, Store, document, library};
use anyhow::{Context, Result, ensure};
use pulldown_cmark::{Event, Parser, Tag};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub format: String,
    pub request_id: String,
    pub account: String,
    #[serde(default)]
    pub reply_to: Option<String>,
    #[serde(default)]
    pub attachments: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parents: Vec<String>,
}

#[derive(Serialize)]
pub struct Prepared {
    pub body: String,
    pub reply_to: Option<String>,
    pub attachments: Vec<Attachment>,
    pub request_id: String,
    pub parents: Vec<String>,
}

fn label(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]")
        .replace(['\n', '\r'], " ")
}

/// New native/imported posts carry ordinary Markdown media references. Existing
/// signed documents are never passed through this transformation during import.
pub fn embed_attachments(mut body: String, attachments: &[Attachment]) -> String {
    let linked = Parser::new(&body)
        .filter_map(|event| match event {
            Event::Start(Tag::Image { dest_url, .. } | Tag::Link { dest_url, .. }) => {
                Some(dest_url.into_string())
            }
            _ => None,
        })
        .collect::<std::collections::BTreeSet<_>>();
    for attachment in attachments {
        let relative = format!("media/{}", attachment.hash);
        if !linked.contains(&relative) {
            body.push_str(&format!(
                "\n\n{}[{}]({relative})\n",
                if attachment.mime.starts_with("image/") {
                    "!"
                } else {
                    ""
                },
                label(&attachment.name)
            ));
        }
    }
    body
}
fn local_media(root: &Path, url: &str, blobs: &BlobStore) -> Result<Attachment> {
    ensure!(
        url.starts_with("media/") && url.len() <= 1024,
        "Draft attachments must be relative paths beneath media/"
    );
    let path = library::checked_path(root, Path::new(url))?;
    ensure!(
        path.symlink_metadata()?.is_file(),
        "Expected a regular attachment"
    );
    blobs.import(&path)
}

pub fn prepare(file: &Path, blobs: &BlobStore, account: &str) -> Result<Prepared> {
    let raw = String::from_utf8(library::read_bounded(file, document::MAX_BODY + 16 * 1024)?)?;
    let (header, text) = if let Some((header, body)) = crate::frontmatter::parse::<Header>(&raw)
        .context("Use MDT draft TOML/legacy JSON front matter, or plain Markdown")?
    {
        ensure!(
            matches!(header.format.as_str(), "mdt.draft.v1" | "mdt.draft.v2"),
            "Only unsigned MDT draft files can be published as drafts"
        );
        ensure!(
            header.parents.len() <= 8
                && header.parents.iter().all(|id| document::valid_id(id))
                && (header.parents.is_empty() || header.format == "mdt.draft.v2"),
            "Invalid draft revision parents"
        );
        ensure!(
            header.account == account,
            "Draft belongs to another MDT account"
        );
        ensure!(
            !header.request_id.is_empty()
                && header.request_id.len() <= 128
                && !header.request_id.chars().any(char::is_control),
            "Invalid draft request ID"
        );
        ensure!(
            header.attachments.len() <= document::MAX_ATTACHMENTS,
            "At most 32 attachments"
        );
        ensure!(
            header.reply_to.as_deref().is_none_or(document::valid_id),
            "Invalid reply ID"
        );
        (Some(header), body.to_owned())
    } else {
        (None, raw)
    };
    ensure!(
        text.len() <= document::MAX_BODY,
        "Draft body exceeds 256 KiB"
    );
    let root = file.parent().context("Draft has no directory")?;
    let events = Parser::new(&text).into_offset_iter().collect::<Vec<_>>();
    let mut replacements = Vec::new();
    let mut attachments = BTreeMap::new();
    for (index, (event, range)) in events.iter().enumerate() {
        let (url, image) = match event {
            Event::Start(Tag::Image { dest_url, .. }) => (dest_url.as_ref(), true),
            Event::Start(Tag::Link { dest_url, .. }) => (dest_url.as_ref(), false),
            _ => continue,
        };
        if url.contains(':') || url.starts_with(['#', '/']) {
            continue;
        }
        let attachment = local_media(root, url, blobs)?;
        let mut depth = 1;
        let mut text_label = String::new();
        for (event, _) in &events[index + 1..] {
            match event {
                Event::Start(_) => depth += 1,
                Event::End(_) => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                Event::Text(s) | Event::Code(s) => text_label.push_str(s),
                Event::SoftBreak | Event::HardBreak => text_label.push(' '),
                _ => {}
            }
        }
        let rendered = format!(
            "{}[{}](media/{})",
            if image { "!" } else { "" },
            label(&text_label),
            attachment.hash
        );
        replacements.push((range.clone(), rendered));
        attachments
            .entry(attachment.hash.clone())
            .or_insert(attachment);
    }
    ensure!(
        attachments.len() <= document::MAX_ATTACHMENTS,
        "At most 32 attachments"
    );
    replacements.sort_by_key(|(range, _)| range.start);
    ensure!(
        replacements.windows(2).all(|w| w[0].0.end <= w[1].0.start),
        "Nested local media links are unsupported; use separate links"
    );
    let mut body = text.clone();
    for (range, replacement) in replacements.into_iter().rev() {
        body.replace_range(range, &replacement);
    }
    if let Some(header) = &header {
        for relative in &header.attachments {
            let a = local_media(root, relative, blobs)?;
            if !attachments.contains_key(&a.hash) {
                body.push_str(&format!(
                    "\n\n{}[{}](media/{})\n",
                    if a.mime.starts_with("image/") {
                        "!"
                    } else {
                        ""
                    },
                    label(&a.name),
                    a.hash
                ));
                attachments.insert(a.hash.clone(), a);
            }
        }
    }
    ensure!(
        attachments.len() <= document::MAX_ATTACHMENTS
            && attachments.values().map(|a| a.size).sum::<u64>()
                <= crate::media::MAX_MEDIA_PER_POST,
        "Draft media exceeds post limits"
    );
    ensure!(
        body.len() <= document::MAX_BODY,
        "Prepared draft exceeds 256 KiB"
    );
    let request_id = header
        .as_ref()
        .map(|h| h.request_id.clone())
        .unwrap_or_else(|| {
            let input = serde_json::json!({"path":file,"body":body,"attachments":attachments});
            format!(
                "draft:{}",
                hex::encode(Sha256::digest(serde_json::to_vec(&input).unwrap()))
            )
        });
    Ok(Prepared {
        body,
        parents: header
            .as_ref()
            .map(|h| h.parents.clone())
            .unwrap_or_default(),
        reply_to: header.and_then(|h| h.reply_to),
        attachments: attachments.into_values().collect(),
        request_id,
    })
}

impl Store {
    pub fn create_draft(&self, destination: Option<&Path>) -> Result<PathBuf> {
        let request_id = hex::encode(rand::random::<[u8; 16]>());
        let account = self.identity().public_key();
        let path = if let Some(path) = destination {
            path.to_path_buf()
        } else {
            library::create_directories(self.root(), &Path::new("drafts").join(&account))?
                .join(format!("{request_id}.md"))
        };
        let parent = path.parent().context("Draft has no directory")?;
        std::fs::create_dir_all(parent)?;
        let header = Header {
            format: "mdt.draft.v2".into(),
            request_id,
            account,
            reply_to: None,
            attachments: vec![],
            parents: vec![],
        };
        let raw = crate::frontmatter::render(&header, "Write your post here.\n")?;
        library::atomic_write(&path, raw.as_bytes(), false)?;
        Ok(path)
    }

    pub fn create_revision_draft(&self, id: &str, destination: Option<&Path>) -> Result<PathBuf> {
        let post = self.get(id)?.context("Post not found")?;
        ensure!(
            post.metadata.author == self.identity().public_key(),
            "Only your own posts can be revised"
        );
        let path = self.create_draft(destination)?;
        let raw = std::fs::read_to_string(&path)?;
        let (mut header, _) =
            crate::frontmatter::parse::<Header>(&raw)?.context("Missing draft header")?;
        header.parents = vec![post.id.clone()];
        header.reply_to = post.metadata.reply_to;
        let parent = path.parent().unwrap();
        let media = library::create_directories(parent, Path::new("media"))?;
        for attachment in &post.metadata.attachments {
            ensure!(
                self.media_available_for(&post.id, attachment)?,
                "Attachment unavailable"
            );
            crate::portable::copy_verified(
                &self.blobs().path(&attachment.hash)?,
                &media.join(&attachment.hash),
                attachment,
            )?;
            header
                .attachments
                .push(format!("media/{}", attachment.hash));
        }
        library::atomic_write(
            &path,
            crate::frontmatter::render(&header, &post.body)?.as_bytes(),
            true,
        )?;
        Ok(path)
    }
}
