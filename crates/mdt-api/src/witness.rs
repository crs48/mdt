//! Witness policy and receipt files stay on the local side of the agent bridge.
use anyhow::{Context, Result, ensure};
use mdt_core::{Store, document::valid_id, library::read_bounded, now};
use mdt_tracker::{
    client::Client,
    witness::{Policy, Receipt, local, witnessed_at},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

const MAX_POLICY: usize = 32 * 1024;
const MAX_BUNDLE: usize = 1024 * 1024;

fn read_json<T: DeserializeOwned>(path: &Path, limit: usize) -> Result<T> {
    ensure!(path.is_absolute(), "Witness paths must be absolute");
    let bytes = read_bounded(path, limit)?;
    serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("Invalid witness JSON"))
}

fn read_policy(path: &Path) -> Result<Policy> {
    let policy: Policy = read_json(path, MAX_POLICY).context("Read witness policy")?;
    policy.validate()?;
    Ok(policy)
}

async fn load(id: String, path: PathBuf) -> Result<(String, Policy)> {
    ensure!(valid_id(&id), "Invalid post ID");
    tokio::task::spawn_blocking(move || read_policy(&path).map(|p| (id, p))).await?
}

/// Resolve the opt-in before creating any local publication. Keep these pins
/// in memory so changes to the file cannot redirect a submission after saving.
pub(super) async fn prepare(path: Option<PathBuf>) -> Result<Option<Policy>> {
    let Some(path) = path else { return Ok(None) };
    tokio::task::spawn_blocking(move || read_policy(&path).map(Some)).await?
}

/// Only send a verified, publicly approved post retrieved from the store.
/// The publication has already succeeded, even if all witnesses are offline.
pub(super) async fn after_publish(
    store: &Store,
    mut saved: Value,
    policy: Option<Policy>,
) -> Value {
    let Some(policy) = policy else { return saved };
    let id = saved["post"]["id"].as_str().unwrap_or_default();
    let report = if saved["availability"] == "public_local" {
        local::check(store, &policy, id, true).await.ok()
    } else {
        None
    };
    saved["witness"] = match report {
        Some(report) => {
            let possible = report
                .observations
                .iter()
                .filter(|o| o.observed_at.is_some() || o.pending)
                .count();
            let mut value = json!(report);
            value["status"] = json!(if report.witnessed_at.is_some() {
                "witnessed"
            } else if possible >= 2 {
                "pending"
            } else {
                "failed"
            });
            value
        }
        None => json!({
            "post_id": id,
            "community": policy.community,
            "created_at": saved["post"]["metadata"]["created_at"],
            "first_seen_at": store.first_seen_at(id).ok().flatten(),
            "witnessed_at": null,
            "observations": [],
            "status": "failed",
            "error": if saved["availability"] == "public_local" {
                "Witness submission failed. Retry with witness submit."
            } else {
                "Witness submission requires an active public post."
            }
        }),
    };
    saved
}

fn export_bundle(path: &Path, receipts: &[Receipt]) -> Result<()> {
    ensure!(path.is_absolute(), "Witness export path must be absolute");
    let parent = path.parent().context("Missing export directory")?;
    let bytes = serde_json::to_vec(receipts)?;
    ensure!(bytes.len() <= MAX_BUNDLE, "Witness proof exceeds 1 MiB");
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)
        .context("Export witness proof to a new file")?;
    #[cfg(unix)]
    std::fs::File::open(parent)?.sync_all()?;
    Ok(())
}

/// A successful request may have insufficient evidence. Never substitute the
/// author's claimed creation time for independently witnessed time.
fn status(mut report: Value, observed: Option<u64>, by: Option<u64>) -> Value {
    report["status"] = json!(if observed.is_some() {
        "witnessed"
    } else {
        "insufficient_evidence"
    });
    if let Some(deadline) = by {
        report["witnessed_by_deadline"] = json!(observed.is_some_and(|t| t <= deadline));
    }
    report
}

pub(super) async fn info(origin: &str) -> Result<Value> {
    // Client::info sends an unauthenticated public GET, including when the
    // local tracker has configured a bearer token.
    let info = Client::anonymous(origin)?.info().await?;
    ensure!(
        serde_json::to_vec(&info["witness"])?.len() <= MAX_POLICY,
        "Oversized witness descriptor"
    );
    Ok(json!({"origin": origin, "witness": info["witness"], "trusted": false}))
}

pub(super) async fn submit(store: &Store, id: String, policy: PathBuf) -> Result<Value> {
    let (id, policy) = load(id, policy).await?;
    let report = local::check(store, &policy, &id, true).await?;
    Ok(status(
        serde_json::to_value(&report)?,
        report.witnessed_at,
        None,
    ))
}

pub(super) async fn check(
    store: &Arc<Store>,
    id: String,
    policy: PathBuf,
    offline: bool,
    export: Option<PathBuf>,
    by: Option<u64>,
) -> Result<Value> {
    if let Some(path) = &export {
        ensure!(path.is_absolute(), "Witness export path must be absolute");
        ensure!(
            !path.try_exists()?,
            "Witness export destination already exists"
        );
    }
    let (id, policy) = load(id, policy).await?;
    let report = if offline {
        let store = store.clone();
        tokio::task::spawn_blocking(move || local::offline(&store, &policy, &id)).await??
    } else {
        local::check(store, &policy, &id, false).await?
    };
    let mut result = status(serde_json::to_value(&report)?, report.witnessed_at, by);
    if let Some(path) = export {
        result["export"] = json!(path);
        tokio::task::spawn_blocking(move || export_bundle(&path, &report.receipts)).await??;
    }
    Ok(result)
}

pub(super) fn verify(
    store: &Store,
    id: &str,
    policy: &Path,
    proof: &Path,
    by: Option<u64>,
) -> Result<Value> {
    ensure!(valid_id(id), "Invalid post ID");
    let policy = read_policy(policy)?;
    let receipts: Vec<Receipt> = read_json(proof, MAX_BUNDLE).context("Read witness proof")?;
    let post = store.get(id)?.context("Post not found in local library")?;
    let observed = witnessed_at(&post, &policy, &receipts, now())?;
    Ok(status(
        json!({
            "post_id": post.id,
            "community": policy.community,
            "created_at": post.metadata.created_at,
            "first_seen_at": store.first_seen_at(id)?,
            "witnessed_at": observed,
        }),
        observed,
        by,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadlines_require_witnesses_and_are_inclusive() {
        let at = |t, by| status(json!({"created_at": 1}), t, by);
        assert_eq!(at(None, Some(50))["witnessed_by_deadline"], false);
        assert_eq!(at(Some(51), Some(50))["witnessed_by_deadline"], false);
        assert_eq!(at(Some(50), Some(50))["witnessed_by_deadline"], true);
        assert!(at(Some(20), None).get("witnessed_by_deadline").is_none());
    }

    #[test]
    fn local_receipts_are_bounded_and_exports_never_clobber() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("proof.json");
        export_bundle(&path, &[])?;
        let receipts: Vec<Receipt> = read_json(&path, MAX_BUNDLE)?;
        assert!(receipts.is_empty());
        assert!(read_json::<Value>(&path, 1).is_err());
        std::fs::write(&path, b"preserve")?;
        assert!(export_bundle(&path, &[]).is_err());
        assert_eq!(std::fs::read(&path)?, b"preserve");
        assert!(read_json::<Value>(Path::new("proof.json"), MAX_BUNDLE).is_err());
        Ok(())
    }

    #[tokio::test]
    async fn bridge_checks_the_pinned_quorum_without_network_access() -> Result<()> {
        use crate::{Host, Request, listen, remote};
        use mdt_core::Identity;
        use mdt_tracker::witness::{Checkpoint, Endpoint, tree};
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let store = Arc::new(Store::open(root)?);
        let post = store.publish("Public post".into(), None)?;
        let social = Arc::new(mdt_social::Social::open(store.clone(), Arc::new(|_| {}))?);
        let host = Arc::new(Host::new(store, social, true)?);
        let _server = listen(host.clone()).await?;
        let witnesses = [11, 12, 13].map(|b| Identity::from_seed([b; 32]));
        let policy = Policy {
            community: "test".into(),
            witnesses: witnesses
                .iter()
                .enumerate()
                .map(|(i, k)| Endpoint {
                    origin: format!("http://127.0.0.1:{}", 31000 + i),
                    key: k.public_key(),
                })
                .collect(),
        };
        let pins = root.join("policy.json");
        let bundle = root.join("proof.json");
        std::fs::write(&pins, serde_json::to_vec(&policy)?)?;
        let report = remote(
            root,
            &Request::WitnessCheck {
                id: post.id.clone(),
                policy: pins.clone(),
                offline: true,
                export: Some(root.join("empty.json")),
                by: Some(now() + 1),
            },
        )
        .await?
        .unwrap();
        assert_eq!(report["data"]["witnessed_by_deadline"], false, "{report}");
        assert!(report["data"].get("receipts").is_none());
        let t = now();
        let receipts = witnesses[..2]
            .iter()
            .zip([t - 1, t])
            .map(|(key, observed_at)| {
                let root = tree::leaf(&post.id, &post.metadata.author, observed_at)?;
                Ok(Receipt {
                    checkpoint: Checkpoint::sign(key, &policy.community, 1, hex::encode(root), t)?,
                    post_id: post.id.clone(),
                    author: post.metadata.author.clone(),
                    observed_at,
                    index: 0,
                    path: Vec::new(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        export_bundle(&bundle, &receipts)?;
        let verify = |by| Request::WitnessVerify {
            id: post.id.clone(),
            policy: pins.clone(),
            proof: bundle.clone(),
            by: Some(by),
        };
        let verified = remote(root, &verify(t)).await?.unwrap();
        assert_eq!(verified["data"]["witnessed_at"], t);
        assert_eq!(
            verified["data"]["first_seen_at"],
            report["data"]["first_seen_at"]
        );
        assert!(verified["data"]["first_seen_at"].is_number());
        assert_eq!(verified["data"]["witnessed_by_deadline"], true);
        assert_eq!(
            host.call(verify(t - 1)).await?["witnessed_by_deadline"],
            false
        );
        let mut wrong = policy;
        wrong.community = "other".into();
        std::fs::write(&pins, serde_json::to_vec(&wrong)?)?;
        assert!(host.call(verify(t)).await.is_err());
        Ok(())
    }
}
