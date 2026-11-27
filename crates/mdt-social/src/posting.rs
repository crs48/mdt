//! Provider-specific projection and durable delivery. MDT keeps the original Markdown and media.
use crate::{
    Social,
    http::{check_status, decode},
    oauth_store, xrpc,
};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use jacquard_common::{
    bos::DefaultStr,
    xrpc::{CallOptions, XrpcClient},
};
use mdt_core::{
    Attachment, Document,
    outbox::{Destination, PendingDelivery},
};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preview {
    pub platform: String,
    pub text: String,
    pub facets: Vec<Value>,
    pub attachments: Vec<Attachment>,
    pub count: usize,
    pub limit: usize,
    pub issues: Vec<String>,
}

fn newline(text: &mut String) {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
}

fn plaintext(markdown: &str, platform: &str) -> (String, Vec<Value>) {
    let mut text = String::new();
    let mut facets = Vec::new();
    let mut links: Vec<(usize, String)> = Vec::new();
    for event in Parser::new_ext(markdown, Options::all()) {
        match event {
            Event::Text(value)
            | Event::Code(value)
            | Event::InlineMath(value)
            | Event::DisplayMath(value) => text.push_str(&value),
            Event::SoftBreak | Event::HardBreak | Event::Rule => newline(&mut text),
            Event::Start(Tag::Link { dest_url, .. }) => {
                links.push((text.len(), dest_url.into_string()))
            }
            Event::End(TagEnd::Link) => {
                if let Some((start, url)) = links.pop() {
                    if let Some(did) = url
                        .strip_prefix("https://bsky.app/profile/")
                        .filter(|did| crate::identity::valid_did(did))
                    {
                        if platform == "bluesky" {
                            facets.push(json!({"index":{"byteStart":start,"byteEnd":text.len()},"features":[{"$type":"app.bsky.richtext.facet#mention","did":did}]}));
                        } else {
                            text.truncate(start);
                            text.push_str(&url);
                        }
                    } else if url.starts_with("https://") || url.starts_with("http://") {
                        if platform == "bluesky" {
                            facets.push(json!({"index":{"byteStart":start,"byteEnd":text.len()},"features":[{"$type":"app.bsky.richtext.facet#link","uri":url}]}));
                        } else if text.get(start..) != Some(url.as_str()) {
                            text.push_str(" (");
                            text.push_str(&url);
                            text.push(')');
                        }
                    }
                }
            }
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::CodeBlock
                | TagEnd::TableRow,
            ) => newline(&mut text),
            Event::TaskListMarker(checked) => text.push_str(if checked { "[x] " } else { "[ ] " }),
            _ => {}
        }
    }
    while text.ends_with('\n') {
        text.pop();
    }
    (text, facets)
}

// Conservative X weighting: ASCII/basic Latin weigh one, other graphemes at most
// two; URLs are charged their full weight (never under-counted). The preview shows
// the actual projection and rejects overflow instead of truncating a signed post.
fn x_weight(text: &str) -> usize {
    text.graphemes(true).map(|cluster| {
        if cluster.chars().all(|c| matches!(c as u32, 0..=0x10ff | 0x2000..=0x200d | 0x2010..=0x201f | 0x2032..=0x2037)) { cluster.chars().count() } else { 2 }
    }).sum()
}

/// app.bsky.feed.post requires a TID record key. Derive a stable microsecond and
/// clock component from the signed post ID so retries use the same 13-character key.
pub fn record_key(post: &Document) -> String {
    const ALPHABET: &[u8; 32] = b"234567abcdefghijklmnopqrstuvwxyz";
    let entropy = Sha256::digest(post.id.as_bytes());
    let offset = u32::from_be_bytes(entropy[..4].try_into().unwrap()) as u64 % 1_000_000;
    let clock = u16::from_be_bytes(entropy[4..6].try_into().unwrap()) as u64 & 1023;
    let mut value = ((post.metadata.created_at * 1_000_000 + offset) << 10) | clock;
    let mut encoded = [b'2'; 13];
    for character in encoded.iter_mut().rev() {
        *character = ALPHABET[(value & 31) as usize];
        value >>= 5;
    }
    String::from_utf8(encoded.to_vec()).unwrap()
}

pub fn preview(markdown: &str, attachments: &[Attachment], platform: &str) -> Result<Preview> {
    ensure!(matches!(platform, "bluesky" | "x"), "Unknown destination");
    ensure!(
        markdown.len() <= mdt_core::document::MAX_BODY
            && attachments.len() <= mdt_core::document::MAX_ATTACHMENTS,
        "Post exceeds limits"
    );
    for attachment in attachments {
        attachment.validate()?;
    }
    let (text, facets) = plaintext(markdown, platform);
    let limit = if platform == "bluesky" { 300 } else { 280 };
    let count = if platform == "bluesky" {
        text.graphemes(true).count()
    } else {
        x_weight(&text)
    };
    let mut issues = Vec::new();
    if count > limit {
        issues.push(format!(
            "This version uses {count}/{limit} characters. Shorten the post to crosspost it."
        ));
    }
    if text.trim().is_empty() && attachments.is_empty() {
        issues.push("Add text or media.".into());
    }
    let special = attachments
        .iter()
        .filter(|a| a.mime == "video/mp4" || a.mime == "image/gif")
        .count();
    if attachments.len() > 4 || (special > 0 && attachments.len() > 1) {
        issues
            .push("Choose up to four images, or a single video/GIF, for this destination.".into());
    }
    for attachment in attachments {
        let supported = matches!(
            attachment.mime.as_str(),
            "image/jpeg" | "image/png" | "image/webp" | "video/mp4"
        ) || (platform == "x" && attachment.mime == "image/gif");
        if !supported {
            issues.push(format!(
                "{} cannot be attached on {platform}. It remains available in MDT.",
                attachment.name
            ));
        }
        let max = if attachment.mime.starts_with("image/") {
            if platform == "bluesky" {
                2_000_000
            } else if attachment.mime == "image/gif" {
                15_000_000
            } else {
                5_000_000
            }
        } else {
            mdt_core::media::MAX_BLOB
        };
        if attachment.size > max {
            issues.push(format!(
                "{} exceeds this destination's {} MB media limit.",
                attachment.name,
                max / 1_000_000
            ));
        }
    }
    Ok(Preview {
        platform: platform.into(),
        text,
        facets,
        attachments: attachments.to_vec(),
        count,
        limit,
        issues,
    })
}

impl Social {
    pub fn destinations(
        &self,
        body: &str,
        attachments: &[Attachment],
        platforms: &[String],
    ) -> Result<Vec<Destination>> {
        ensure!(platforms.len() <= 2, "At most two destinations");
        let settings = self.snapshot()?.settings;
        let mut seen = std::collections::BTreeSet::new();
        platforms
            .iter()
            .map(|platform| {
                ensure!(seen.insert(platform), "Repeated destination");
                let account = settings
                    .accounts
                    .get(platform)
                    .context(format!("Sign in to {platform} before posting"))?;
                let plan = preview(body, attachments, platform)?;
                ensure!(plan.issues.is_empty(), "{}", plan.issues.join(" "));
                Ok(Destination {
                    platform: platform.clone(),
                    account: account.id.clone(),
                    payload: serde_json::to_string(&plan)?,
                })
            })
            .collect()
    }

    pub async fn deliver(
        &self,
        id: &str,
        platform: &str,
        retry_uncertain: bool,
    ) -> Result<PendingDelivery> {
        let _guard = self.start()?;
        let delivery = self
            .store
            .social_post_outbox(id)?
            .into_iter()
            .find(|d| d.post_id == id && d.platform == platform)
            .context("Delivery not found")?;
        if delivery.status == "sent" {
            return Ok(delivery);
        }
        ensure!(
            !matches!(delivery.status.as_str(), "sending" | "preparing"),
            "Delivery is already in progress"
        );
        ensure!(
            delivery.status != "uncertain" || platform == "bluesky" || retry_uncertain,
            "X may have accepted this post. Check your X timeline before explicitly retrying an uncertain delivery."
        );
        ensure!(
            !self.store.is_withdrawn(id)?,
            "Withdrawn content cannot be crossposted"
        );
        let post = self.store.get(id)?.context("Post not found")?;
        ensure!(
            post.metadata.author == self.store.identity().public_key(),
            "Only your own posts can be crossposted"
        );
        let current = self
            .snapshot()?
            .settings
            .accounts
            .get(platform)
            .cloned()
            .context("Sign in to the destination again")?;
        ensure!(
            current.id == delivery.account,
            "This delivery belongs to another account. Reconnect the original account."
        );
        self.store
            .delivery_state(id, platform, "preparing", None, None)?;
        let plan: Preview = serde_json::from_str(&delivery.payload)?;
        let result = if platform == "bluesky" {
            self.send_bluesky(&post, &delivery, &plan).await
        } else {
            self.send_x(&post, &plan).await
        };
        match result {
            Ok(url) => self
                .store
                .delivery_state(id, platform, "sent", None, Some(&url))?,
            Err(error) => {
                let state = self
                    .store
                    .social_post_outbox(id)?
                    .into_iter()
                    .find(|d| d.post_id == id && d.platform == platform)
                    .context("Delivery not found")?;
                let status = if state.status == "sending" {
                    "uncertain"
                } else {
                    "failed"
                };
                let message = format!("{error:#}");
                let message = message.chars().take(1000).collect::<String>();
                self.store
                    .delivery_state(id, platform, status, Some(&message), None)?;
            }
        }
        self.store
            .social_post_outbox(id)?
            .into_iter()
            .find(|d| d.post_id == id && d.platform == platform)
            .context("Delivery not found")
    }

    async fn media_bytes(&self, attachment: &Attachment) -> Result<Vec<u8>> {
        ensure!(
            self.store.blobs().available(attachment),
            "Attachment is missing; restore it before posting"
        );
        let bytes = tokio::fs::read(self.store.blobs().path(&attachment.hash)?).await?;
        ensure!(
            bytes.len() as u64 == attachment.size
                && hex::encode(Sha256::digest(&bytes)) == attachment.hash,
            "Attachment failed integrity verification"
        );
        Ok(bytes)
    }

    async fn send_bluesky(
        &self,
        post: &Document,
        delivery: &PendingDelivery,
        plan: &Preview,
    ) -> Result<String> {
        let session = oauth_store::restore(
            &self.http,
            &self.store.identity().public_key(),
            &delivery.account,
        )
        .await?;
        let mut record = json!({"$type":"app.bsky.feed.post","text":plan.text,"createdAt":chrono::DateTime::from_timestamp(post.metadata.created_at as i64,0).context("Invalid post time")?.to_rfc3339_opts(chrono::SecondsFormat::Secs,true)});
        if !plan.facets.is_empty() {
            record["facets"] = json!(plan.facets);
        }
        let mut images = Vec::new();
        for attachment in &plan.attachments {
            let options = CallOptions {
                extra_headers: vec![(http::header::CONTENT_TYPE, attachment.mime.parse()?)],
                ..Default::default()
            };
            let output = session
                .send_with_opts(
                    xrpc::UploadBlob(self.media_bytes(attachment).await?),
                    options,
                )
                .await?
                .parse::<DefaultStr>()?;
            let blob = output
                .get("blob")
                .context("Bluesky returned no media reference")?
                .clone();
            ensure!(
                blob.get("size").and_then(Value::as_u64) == Some(attachment.size),
                "Bluesky media size mismatch"
            );
            if attachment.mime == "video/mp4" {
                record["embed"] =
                    json!({"$type":"app.bsky.embed.video","video":blob,"alt":attachment.name});
            } else {
                images.push(json!({"image":blob,"alt":attachment.name}));
            }
        }
        if !images.is_empty() {
            record["embed"] = json!({"$type":"app.bsky.embed.images","images":images});
        }
        let key = record_key(post);
        let query = json!({"repo":delivery.account,"collection":"app.bsky.feed.post","rkey":key});
        let url = format!("https://bsky.app/profile/{}/post/{key}", delivery.account);
        if let Ok(response) = session.send(xrpc::GetRecord(query.clone())).await
            && response.status().is_success()
        {
            let existing = response.parse::<DefaultStr>()?;
            ensure!(
                existing.get("value") == Some(&record),
                "The existing Bluesky record differs from the queued post; refusing to overwrite it"
            );
            return Ok(url);
        }
        self.store
            .delivery_state(&post.id, "bluesky", "sending", None, None)?;
        let input = json!({"repo":delivery.account,"collection":"app.bsky.feed.post","rkey":key,"record":record,"validate":true});
        let response = session.send(xrpc::CreateRecord(input)).await?;
        if response.status().is_client_error() {
            self.store
                .delivery_state(&post.id, "bluesky", "failed", None, None)?;
        }
        response.parse::<DefaultStr>()?;
        Ok(url)
    }

    async fn x_json(&self, token: &str, path: &str, body: Value) -> Result<Value> {
        decode(
            self.http
                .0
                .post(format!("https://api.x.com/2/{path}"))
                .bearer_auth(token)
                .json(&body)
                .send()
                .await?,
        )
        .await
    }

    async fn send_x(&self, post: &Document, plan: &Preview) -> Result<String> {
        let session = self.x_session().await?;
        let mut media_ids = Vec::new();
        for attachment in &plan.attachments {
            let bytes = self.media_bytes(attachment).await?;
            let category = match attachment.mime.as_str() {
                "video/mp4" => "tweet_video",
                "image/gif" => "tweet_gif",
                _ => "tweet_image",
            };
            let initialized = self.x_json(&session.access_token,"media/upload/initialize",json!({"media_type":attachment.mime,"media_category":category,"total_bytes":bytes.len()})).await?;
            let id = initialized
                .pointer("/data/id")
                .and_then(Value::as_str)
                .context("X returned no media ID")?;
            ensure!(
                !id.is_empty() && id.len() <= 32 && id.bytes().all(|c| c.is_ascii_digit()),
                "Invalid X media ID"
            );
            for (index, chunk) in bytes.chunks(4 * 1024 * 1024).enumerate() {
                let response = self
                    .http
                    .0
                    .post(format!("https://api.x.com/2/media/upload/{id}/append"))
                    .bearer_auth(&session.access_token)
                    .json(&json!({"media":STANDARD.encode(chunk),"segment_index":index}))
                    .send()
                    .await?;
                check_status(&response)?;
            }
            let mut processed = self
                .x_json(
                    &session.access_token,
                    &format!("media/upload/{id}/finalize"),
                    json!({}),
                )
                .await?;
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(120);
            while let Some(info) = processed.pointer("/data/processing_info") {
                match info["state"].as_str() {
                    Some("succeeded") => break,
                    Some("failed") => bail!("X could not process {}", attachment.name),
                    Some("pending" | "in_progress") => {}
                    _ => bail!("Unrecognized X media processing status"),
                }
                ensure!(
                    tokio::time::Instant::now() < deadline,
                    "X media processing is still pending; retry later"
                );
                tokio::time::sleep(std::time::Duration::from_secs(
                    info["check_after_secs"].as_u64().unwrap_or(2).clamp(1, 10),
                ))
                .await;
                processed = decode(
                    self.http
                        .0
                        .get("https://api.x.com/2/media/upload")
                        .query(&[("media_id", id)])
                        .bearer_auth(&session.access_token)
                        .send()
                        .await?,
                )
                .await?;
            }
            media_ids.push(id.to_owned());
        }
        let mut body = json!({"text":plan.text});
        if !media_ids.is_empty() {
            body["media"] = json!({"media_ids":media_ids});
        }
        self.store
            .delivery_state(&post.id, "x", "sending", None, None)?;
        let response = self
            .http
            .0
            .post("https://api.x.com/2/tweets")
            .bearer_auth(&session.access_token)
            .json(&body)
            .send()
            .await?;
        if response.status().is_client_error() {
            self.store
                .delivery_state(&post.id, "x", "failed", None, None)?;
        }
        let result: Value = decode(response).await?;
        let id = result
            .pointer("/data/id")
            .and_then(Value::as_str)
            .context("X returned no post ID; check your timeline before retrying")?;
        ensure!(
            id.len() <= 32 && !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()),
            "X returned an invalid post ID"
        );
        Ok(format!("https://x.com/i/status/{id}"))
    }
}
