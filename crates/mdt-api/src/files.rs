use crate::{Host, PublishInput};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::PathBuf;

impl Host {
    pub(crate) async fn revise(
        &self,
        parents: Vec<String>,
        body: String,
        paths: Vec<PathBuf>,
        keep_media: bool,
        key: Option<String>,
        interaction: Option<mdt_core::questions::Interaction>,
    ) -> Result<Value> {
        ensure!(
            paths.len() <= mdt_core::document::MAX_ATTACHMENTS
                && paths.iter().all(|p| p.is_absolute()),
            "Choose up to 32 absolute attachment paths"
        );
        let store = self.store.clone();
        let attachments = tokio::task::spawn_blocking(move || {
            paths
                .iter()
                .map(|path| store.blobs().import(path))
                .collect::<Result<Vec<_>>>()
        })
        .await??;
        self.revise_prepared(parents, body, attachments, keep_media, key, interaction)
            .await
    }

    async fn revise_prepared(
        &self,
        mut parents: Vec<String>,
        body: String,
        additional: Vec<mdt_core::Attachment>,
        keep_media: bool,
        key: Option<String>,
        interaction: Option<mdt_core::questions::Interaction>,
    ) -> Result<Value> {
        ensure!(
            (1..=8).contains(&parents.len())
                && parents.iter().all(|id| mdt_core::document::valid_id(id)),
            "Choose one to eight parent IDs"
        );
        parents.sort();
        self.check_circle_post(&body, Some(&parents[0])).await?;
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            use mdt_core::questions::Interaction;
            use sha2::{Digest, Sha256};

            let mut media = std::collections::BTreeMap::new();
            if keep_media {
                for id in &parents {
                    let parent = store.get(id)?.context("Parent post not found")?;
                    for attachment in parent.metadata.attachments {
                        media.entry(attachment.hash.clone()).or_insert(attachment);
                    }
                }
            }
            for attachment in additional {
                media.entry(attachment.hash.clone()).or_insert(attachment);
            }
            let attachments: Vec<_> = media.into_values().collect();
            let fingerprint = hex::encode(Sha256::digest(serde_json::to_vec(&json!({
                "operation": "revise", "parents": parents, "body": body,
                "interaction": interaction, "attachments": attachments,
            }))?));
            let request = key.as_deref().map(|key| (key, fingerprint.as_str()));
            let saved = request
                .map(|(key, hash)| store.published_request(key, hash))
                .transpose()?
                .flatten();
            let replayed = saved.is_some();
            let post = if let Some(saved) = saved {
                saved
            } else {
                let first = store.get(&parents[0])?.context("Parent post not found")?;
                let original = store.get(first.root_id())?.context("Original post not found")?;
                match (&original.metadata.interaction, &interaction) {
                    (None, None) | (Some(Interaction::Question(_)), Some(Interaction::Question(_))) => {}
                    (Some(Interaction::Answer(_)), Some(Interaction::Answer(answer))) => {
                        let id = original.metadata.reply_to.as_deref().context("Missing question")?;
                        ensure!(answer.matches(&store.question_prompt(id)?), "Invalid answer for this question");
                    }
                    _ => anyhow::bail!(
                        "Keep the original interaction kind. Use mdt draft edit and mdt publish to edit a question or answer."
                    ),
                }
                store.revise_interactive(parents, body, attachments, request, interaction)?
            };
            let public = mdt_core::catalog::Catalog::open(store.root())?.document(&post.id, false)?.is_some();
            let availability = if store.is_withdrawn(&post.id)? {
                "withdrawn_local"
            } else if public {
                "public_local"
            } else {
                "private_local"
            };
            Ok(json!({
                "path": store.post_path(&post.id)?, "availability": availability, "post": post,
                "replayed": replayed, "delivered": false, "crossposted": false,
                "deliveries": [], "unresolved_mentions": [],
            }))
        }).await?
    }

    pub(crate) async fn publish_file(
        &self,
        path: PathBuf,
        idempotency_key: Option<String>,
        resolve_mentions: bool,
        destinations: Vec<String>,
    ) -> Result<Value> {
        ensure!(path.is_absolute(), "Draft path must be absolute");
        let store = self.store.clone();
        let draft = tokio::task::spawn_blocking(move || {
            mdt_core::draft::prepare(&path, store.blobs(), &store.identity().public_key())
        })
        .await??;
        if !draft.parents.is_empty() {
            ensure!(
                destinations.is_empty(),
                "MDT revisions do not edit other platforms"
            );
            let root = self
                .store
                .get(&draft.parents[0])?
                .context("Parent post not found")?;
            ensure!(
                draft.reply_to == root.metadata.reply_to,
                "A revision cannot change the original reply context"
            );
            return self
                .revise_prepared(
                    draft.parents,
                    draft.body,
                    draft.attachments,
                    true,
                    Some(idempotency_key.unwrap_or(draft.request_id)),
                    draft.interaction,
                )
                .await;
        }
        let mut result = self
            .publish_interactive(
                PublishInput {
                    ai: vec![],
                    feedback: None,
                    circle_id: None,
                    body: draft.body,
                    reply_to: draft.reply_to,
                    attachments: draft.attachments,
                    idempotency_key: Some(idempotency_key.unwrap_or(draft.request_id)),
                    resolve_mentions,
                    destinations,
                },
                draft.interaction,
            )
            .await?;
        let id = result["post"]["id"].as_str().unwrap().to_owned();
        result["path"] = serde_json::to_value(self.store.post_path(&id)?)?;
        result["deliveries"] = self.deliver_queued(&id).await?;
        Ok(result)
    }

    pub(crate) async fn watch_outbox(
        &self,
        account: String,
        destinations: Vec<String>,
    ) -> Result<Value> {
        let queue = mdt_core::queue::Queue::open(&self.store, &account, &destinations)?;
        let jobs = queue.jobs()?;
        let mut results = Vec::new();
        for job in jobs {
            let result = self
                .publish_file(
                    job.file.clone(),
                    Some(job.key.clone()),
                    false,
                    destinations.clone(),
                )
                .await;
            let successful = result.is_ok();
            let summary = match result {
                Ok(value) => {
                    json!({"request_id":job.id,"ok":true,"id":value["post"]["id"],"replayed":value["replayed"],"path":value["path"],"deliveries":value["deliveries"]})
                }
                Err(e) => json!({"request_id":job.id,"ok":false,"error":format!("{e:#}")}),
            };
            queue.finish(&job, &summary, successful)?;
            results.push(summary);
        }
        Ok(json!({"account":account,"destinations":destinations,"processed":results,"limit":16}))
    }
}
