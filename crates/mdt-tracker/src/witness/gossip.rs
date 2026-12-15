//! Only exchange signed heads with configured origins. Never fetch leaf
//! records, submit posts, or follow origins supplied by a remote log.
use super::{Checkpoint, Endpoint, log::Log};
use crate::{client::Client, config::WitnessConfig};
use anyhow::{Context, Result, ensure};
use mdt_core::{library, now};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub struct Witness {
    pub log: Log,
    pub scope: WitnessConfig,
    data: PathBuf,
    peers: Mutex<BTreeMap<String, Checkpoint>>,
    syncing: tokio::sync::Mutex<()>,
}

fn path(key: &str) -> PathBuf {
    Path::new("witness").join(format!("peer-{key}.json"))
}

impl Witness {
    pub fn open(data: &Path, scope: &WitnessConfig) -> Result<Self> {
        scope.validate()?;
        let log = Log::open(
            data,
            &scope.community,
            scope.interval_secs,
            scope.max_entries,
        )?;
        let mut peers = BTreeMap::new();
        for peer in &scope.peers {
            ensure!(peer.key != log.key(), "Witness cannot be its own peer");
            let file = library::checked_path(data, &path(&peer.key))?;
            if file.try_exists()? {
                let cp: Checkpoint = serde_json::from_slice(&library::read_bounded(&file, 8192)?)?;
                cp.verify(&peer.key, &scope.community, now())?;
                peers.insert(peer.key.clone(), cp);
            }
        }
        Ok(Self {
            log,
            scope: scope.clone(),
            data: data.to_owned(),
            peers: Mutex::new(peers),
            syncing: Default::default(),
        })
    }

    pub fn descriptor(&self) -> Value {
        json!({"format":"mdt.witness/1", "community":self.scope.community,
            "key":self.log.key(),"only":self.scope.only,"interval_secs":self.scope.interval_secs,
            "max_entries":self.scope.max_entries, "members_only":!self.scope.authors.is_empty(),
            "required_tag":self.scope.required_tag})
    }

    fn pins(&self) -> Result<std::sync::MutexGuard<'_, BTreeMap<String, Checkpoint>>> {
        self.peers
            .lock()
            .map_err(|_| anyhow::anyhow!("Witness peer lock unavailable"))
    }

    pub fn heads(&self, at: u64) -> Result<Vec<Checkpoint>> {
        let mut heads: Vec<_> = self.log.head(at)?.into_iter().collect();
        heads.extend(self.pins()?.values().cloned());
        Ok(heads)
    }

    async fn remember(&self, peer: &Endpoint, head: Checkpoint, direct: bool) -> Result<()> {
        head.verify(&peer.key, &self.scope.community, now())?;
        let previous = self.pins()?.get(&peer.key).cloned();
        if let Some(prior) = previous {
            if head.size == prior.size {
                ensure!(
                    prior.root == head.root,
                    "Witness supplied conflicting roots at one size"
                );
                return Ok(());
            }
            // A relayed head may be stale. Verify its prefix even then, so
            // different lengths cannot conceal a conflicting view.
            ensure!(
                !direct || head.size > prior.size,
                "Witness rolled back its log"
            );
            let (small, large) = if head.size > prior.size {
                (&prior, &head)
            } else {
                (&head, &prior)
            };
            let proof = Client::anonymous(&peer.origin)?
                .witness_consistency(small.size, large.size)
                .await?;
            large.extends(small, &proof)?;
            if head.size < prior.size {
                return Ok(());
            }
        }
        library::write_private_json(&self.data, &path(&peer.key), &head, 8192)?;
        self.pins()?.insert(peer.key.clone(), head);
        Ok(())
    }

    async fn pull(&self, source: &Endpoint) -> Result<()> {
        let heads = Client::anonymous(&source.origin)?.witness_heads().await?;
        ensure!(heads.len() <= 3, "Too many relayed witness checkpoints");
        if self.pins()?.contains_key(&source.key) {
            ensure!(
                heads.iter().any(|h| h.witness == source.key),
                "Peer omitted its prior checkpoint"
            );
        }
        for head in heads {
            if head.witness == self.log.key() {
                head.verify(&self.log.key(), &self.scope.community, now())?;
                let current = self
                    .log
                    .head(now())?
                    .context("Missing own witnessed history")?;
                current.extends(&head, &self.log.consistency(head.size, current.size)?)?;
            } else if let Some(peer) = self.scope.peers.iter().find(|p| p.key == head.witness) {
                self.remember(peer, head, peer.key == source.key).await?;
            }
        }
        Ok(())
    }

    /// A failed consistency check never replaces the last trusted head.
    pub async fn exchange(&self) -> Result<()> {
        let _guard = self
            .syncing
            .try_lock()
            .context("Witness exchange already running")?;
        let mut errors = Vec::new();
        for peer in &self.scope.peers {
            if let Err(error) = self.pull(peer).await {
                errors.push(format!("{}: {error}", peer.key));
            }
        }
        ensure!(
            errors.is_empty(),
            "Checkpoint exchange failed: {}",
            errors.join(", ")
        );
        Ok(())
    }
}
