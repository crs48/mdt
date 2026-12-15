//! Private custody of exact Markdown bytes, document proofs and independent
//! cache permissions. A private archive is never itself a public HTTP origin.
use crate::protocol::PublicPost;
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use futures_util::TryStreamExt;
use mdt_core::{
    Document,
    document::{MAX_FILE, valid_id},
    proof,
};
use object_store::{ObjectStore, aws::AmazonS3Builder, path::Path};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone)]
pub struct Archive {
    store: Arc<dyn ObjectStore>,
    local: Option<PathBuf>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub format: String,
    pub accepted_at: u64,
    pub publication: PublicPost,
}

/// Replacing the receipt replaces the evidence, never the document. Keep the
/// singleton inline so its bytes disappear when an archive batch supersedes it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredReceipt {
    format: String,
    author: String,
    root: String,
    accepted_at: u64,
    published_at: u64,
    authorization: String,
    evidence: Evidence,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Evidence {
    Single(String),
    Batch { certificate: String, path: String },
}

const STORED_FORMAT: &str = "mdt.tracker.receipt/2";

impl Receipt {
    pub fn verify(&self) -> Result<()> {
        ensure!(
            self.format == "mdt.tracker.receipt/1",
            "Unknown archive receipt format"
        );
        ensure!(
            self.accepted_at > 0 && self.accepted_at <= mdt_core::now().saturating_add(60),
            "Invalid receipt time"
        );
        self.publication.verify(self.accepted_at)
    }
}
impl Archive {
    pub fn local(root: &std::path::Path) -> Result<Self> {
        mdt_core::identity::private_directory(root)?;
        Ok(Self {
            store: Arc::new(object_store::local::LocalFileSystem::new_with_prefix(root)?),
            local: Some(root.into()),
        })
    }
    pub fn from_env(root: &std::path::Path) -> Result<Self> {
        let Ok(bucket) = std::env::var("MDT_S3_BUCKET") else {
            return Self::local(root);
        };
        let virtual_hosted = std::env::var("MDT_S3_VIRTUAL_HOSTED").as_deref() == Ok("true");
        let mut builder = AmazonS3Builder::from_env().with_bucket_name(&bucket);
        if let Ok(endpoint) = std::env::var("MDT_S3_ENDPOINT") {
            let mut endpoint = url::Url::parse(&endpoint)?;
            if virtual_hosted {
                let host = endpoint.host_str().context("S3 endpoint host")?;
                if !host.starts_with(&format!("{bucket}.")) {
                    endpoint.set_host(Some(&format!("{bucket}.{host}")))?;
                }
            }
            builder = builder.with_endpoint(endpoint.to_string());
        }
        if let Ok(region) = std::env::var("MDT_S3_REGION") {
            builder = builder.with_region(region);
        }
        // Standard AWS_ACCESS_KEY_ID / AWS_SECRET_ACCESS_KEY, workload identity,
        // instance profiles and session tokens are handled by object_store.
        let allow_http = std::env::var("MDT_S3_ALLOW_HTTP").as_deref() == Ok("true");
        builder = builder
            .with_allow_http(allow_http)
            .with_virtual_hosted_style_request(virtual_hosted)
            .with_retry(object_store::RetryConfig {
                max_retries: 3,
                retry_timeout: std::time::Duration::from_secs(30),
                ..Default::default()
            })
            .with_client_options(
                object_store::ClientOptions::new()
                    .with_allow_http(allow_http)
                    .with_timeout(std::time::Duration::from_secs(30)),
            );
        let store = builder.build()?;
        Ok(Self {
            store: Arc::new(store),
            local: None,
        })
    }
    pub fn is_remote(&self) -> bool {
        self.local.is_none()
    }
    pub fn document_key(post: &mdt_core::Document) -> String {
        Self::record_key(&post.metadata.author, post.root_id(), &post.id)
    }
    fn record_key(author: &str, root: &str, id: &str) -> String {
        format!("records/{author}/{root}/{id}.mdt")
    }
    async fn put(&self, key: &str, bytes: Bytes) -> Result<()> {
        if let Some(root) = &self.local {
            let path = root.join(key);
            tokio::task::spawn_blocking(move || -> Result<()> {
                use std::io::Write;
                let parent = path.parent().context("Archive object parent")?;
                std::fs::create_dir_all(parent)?;
                let mut temp = tempfile::NamedTempFile::new_in(parent)?;
                temp.write_all(&bytes)?;
                temp.as_file().sync_all()?;
                temp.persist(&path).map_err(|e| e.error)?;
                // Persist new nested directory entries all the way to the archive.
                for directory in parent.ancestors() {
                    std::fs::File::open(directory)?.sync_all()?;
                }
                Ok(())
            })
            .await??;
        } else {
            self.store.put(&Path::from(key), bytes.into()).await?;
        }
        Ok(())
    }
    async fn get(&self, key: &str, max: usize) -> Result<Bytes> {
        let result = self.store.get(&Path::from(key)).await?;
        ensure!(
            result.meta.size <= max as u64,
            "Archive object exceeds its bound"
        );
        let mut stream = result.into_stream();
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.try_next().await? {
            ensure!(
                bytes.len() + chunk.len() <= max,
                "Archive object exceeds its bound"
            );
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes.into())
    }
    pub async fn accept(&self, publication: PublicPost) -> Result<()> {
        let receipt = Receipt {
            format: "mdt.tracker.receipt/1".into(),
            accepted_at: mdt_core::now(),
            publication,
        };
        receipt.verify()?;
        let post = &receipt.publication.post;
        self.put(&Self::document_key(post), post.canonical_markdown()?.into())
            .await?;
        let evidence = match proof::detach(&post.signature)? {
            None => Evidence::Single(post.signature.clone()),
            Some((prefix, path)) => {
                let certificate = hex::encode(Sha256::digest(&prefix));
                let key = format!("certificates/{certificate}");
                // Avoid another write (or object version) for each sibling.
                if !matches!(self.get(&key, prefix.len()).await, Ok(bytes) if bytes.as_ref() == prefix)
                {
                    self.put(&key, prefix.into()).await?;
                }
                Evidence::Batch { certificate, path }
            }
        };
        let stored = StoredReceipt {
            format: STORED_FORMAT.into(),
            author: post.metadata.author.clone(),
            root: post.root_id().into(),
            accepted_at: receipt.accepted_at,
            published_at: receipt.publication.published_at,
            authorization: receipt.publication.signature,
            evidence,
        };
        // Receipt last: files without receipts are uncommitted, never auto-published.
        self.put(
            &format!("receipts/{}.json", post.id),
            serde_json::to_vec(&stored)?.into(),
        )
        .await
    }
    pub async fn receipt(&self, id: &str) -> Result<Receipt> {
        ensure!(valid_id(id), "Invalid receipt ID");
        let stored: StoredReceipt =
            serde_json::from_slice(&self.get(&format!("receipts/{id}.json"), 8 * 1024).await?)?;
        ensure!(
            stored.format == STORED_FORMAT && valid_id(&stored.author) && valid_id(&stored.root),
            "Invalid archive receipt"
        );
        let signature = match stored.evidence {
            Evidence::Single(signature) => {
                ensure!(
                    proof::position(&signature)?.2 == 1,
                    "Expected singleton proof"
                );
                signature
            }
            Evidence::Batch { certificate, path } => {
                ensure!(valid_id(&certificate), "Invalid certificate locator");
                let prefix = self
                    .get(&format!("certificates/{certificate}"), 4096)
                    .await?;
                ensure!(
                    hex::encode(Sha256::digest(&prefix)) == certificate,
                    "Certificate digest mismatch"
                );
                proof::attach(&prefix, &path)?
            }
        };
        let bytes = self
            .get(
                &Self::record_key(&stored.author, &stored.root, id),
                MAX_FILE,
            )
            .await?;
        let post = Document::from_parts(std::str::from_utf8(&bytes)?, signature)?;
        ensure!(
            post.id == id && post.metadata.author == stored.author && post.root_id() == stored.root,
            "Archive record location mismatch"
        );
        let receipt = Receipt {
            format: "mdt.tracker.receipt/1".into(),
            accepted_at: stored.accepted_at,
            publication: PublicPost {
                post,
                published_at: stored.published_at,
                signature: stored.authorization,
            },
        };
        receipt.verify()?;
        Ok(receipt)
    }
    pub fn receipts(
        &self,
    ) -> futures_util::stream::BoxStream<'_, object_store::Result<object_store::ObjectMeta>> {
        self.store.list(Some(&Path::from("receipts")))
    }
    pub async fn has_receipts(&self) -> Result<bool> {
        Ok(self.receipts().try_next().await?.is_some())
    }
    pub async fn ready(&self) -> Result<()> {
        // A bounded LIST probes bucket credentials/network; successful writes are
        // still the only evidence of write permission. No per-probe object writes.
        let _ = self
            .store
            .list(Some(&Path::from("receipts")))
            .try_next()
            .await?;
        Ok(())
    }
    pub async fn put_media(
        &self,
        attachment: &mdt_core::Attachment,
        path: &std::path::Path,
    ) -> Result<()> {
        let attachment = attachment.clone();
        let path = path.to_owned();
        let bytes = tokio::task::spawn_blocking(move || -> Result<_> {
            mdt_core::portable::verify_media(&path, &attachment)?;
            Ok((attachment.hash, std::fs::read(path)?))
        })
        .await??;
        self.put(&format!("media/{}", bytes.0), bytes.1.into())
            .await
    }
    pub async fn media(&self, attachment: &mdt_core::Attachment) -> Result<Bytes> {
        let bytes = self
            .get(
                &format!("media/{}", attachment.hash),
                attachment.size as usize,
            )
            .await?;
        ensure!(
            bytes.len() as u64 == attachment.size
                && hex::encode(sha2::Sha256::digest(&bytes)) == attachment.hash,
            "Archive media hash mismatch"
        );
        Ok(bytes)
    }
}
