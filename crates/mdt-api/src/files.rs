use crate::{Host, PublishInput};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::path::PathBuf;

impl Host {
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
        let mut result = self
            .publish(PublishInput {
                body: draft.body,
                reply_to: draft.reply_to,
                attachments: draft.attachments,
                idempotency_key: Some(idempotency_key.unwrap_or(draft.request_id)),
                resolve_mentions,
                destinations,
            })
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
