use crate::{
    backend::{NetworkLab, Peer},
    config::Scenario,
};
use anyhow::{Context, Result, ensure};
use mdt_core::{Document, Store, catalog::Catalog};
use rand::{RngCore, SeedableRng, rngs::StdRng};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub struct Events(Mutex<BufWriter<File>>, Instant);
impl Events {
    pub fn new(root: &Path) -> Result<Self> {
        Ok(Self(
            Mutex::new(BufWriter::new(
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(root.join("events.jsonl"))?,
            )),
            Instant::now(),
        ))
    }
    pub fn write(&self, event: &str, data: Value) -> Result<()> {
        let mut file = self.0.lock().unwrap();
        serde_json::to_writer(
            &mut *file,
            &json!({"elapsed_ms":self.1.elapsed().as_secs_f64()*1000.,"event":event,"data":data}),
        )?;
        writeln!(file)?;
        // Preserve the event trail when a timeout/process failure interrupts the run.
        file.flush()?;
        Ok(())
    }
}

#[derive(Serialize)]
struct Sample {
    round: usize,
    reader: usize,
    post: String,
    queue_ms: f64,
    fetch_ms: f64,
    verify_ms: f64,
    success: bool,
    error: Option<String>,
    document_peer: Option<String>,
    candidates: usize,
    media_received: usize,
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn percentile(values: &mut [f64], fraction: f64) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    (!values.is_empty()).then(|| {
        values[((values.len() as f64 * fraction).ceil() as usize)
            .saturating_sub(1)
            .min(values.len() - 1)]
    })
}

fn verify(store: &Store, post: &Document) -> Result<()> {
    let saved = mdt_core::library::read_post(&store.post_path(&post.id)?)?;
    saved.verify()?;
    ensure!(
        saved == *post,
        "Stored document differs from expected signed data"
    );
    for attachment in &post.metadata.attachments {
        let bytes = std::fs::read(store.blobs().path(&attachment.hash)?)?;
        ensure!(
            bytes.len() as u64 == attachment.size
                && hex::encode(Sha256::digest(&bytes)) == attachment.hash,
            "Media failed independent hash verification"
        );
    }
    Ok(())
}

async fn fixture(
    providers: &[Peer],
    count: usize,
    bytes: usize,
    seed: u64,
    round: usize,
) -> Result<Vec<Document>> {
    let stores: Vec<_> = providers.iter().map(|p| p.store.clone()).collect();
    tokio::task::spawn_blocking(move || {
        let mut rng = StdRng::seed_from_u64(seed.wrapping_add(round as u64));
        let mut posts = Vec::new();
        for index in 0..count {
            let attachments = if bytes > 0 {
                let path = stores[0].root().join("fixture.bin");
                let mut payload = vec![0; bytes];
                rng.fill_bytes(&mut payload);
                std::fs::write(&path, payload)?;
                let media = stores[0].blobs().import(&path)?;
                std::fs::remove_file(path)?;
                for store in stores.iter().skip(1) {
                    let mut tmp = store.blobs().temporary()?;
                    std::io::copy(
                        &mut File::open(stores[0].blobs().path(&media.hash)?)?,
                        &mut tmp,
                    )?;
                    store.blobs().commit(tmp, &media)?;
                }
                vec![media]
            } else {
                Vec::new()
            };
            let post = stores[0].publish_with_attachments(
                format!(
                    "MDT lab seed {seed}, round {round}, post {index}.\n\n{}",
                    "Signed Markdown. ".repeat(64)
                ),
                None,
                attachments,
            )?;
            for store in stores.iter().skip(1) {
                store.receive_public(&post)?;
            }
            posts.push(post);
        }
        Ok::<_, anyhow::Error>(posts)
    })
    .await?
}

pub async fn run(config: &Scenario, root: &Path, events: Arc<Events>) -> Result<Value> {
    let started = Instant::now();
    let lab = NetworkLab::new(config).await?;
    let profiles = root.join("profiles");
    std::fs::create_dir(&profiles)?;
    events.write(
        "setup_started",
        json!({"peers":config.providers+config.readers}),
    )?;
    let mut providers = Vec::new();
    for i in 0..config.providers {
        providers.push(
            lab.peer(
                &format!("provider-{i}"),
                &profiles.join(format!("provider-{i}")),
                true,
            )
            .await?,
        );
    }
    let mut readers = Vec::new();
    for i in 0..config.readers {
        readers.push(
            lab.peer(
                &format!("reader-{i}"),
                &profiles.join(format!("reader-{i}")),
                false,
            )
            .await?,
        );
    }
    let setup_ms = ms(started);
    events.write("setup_finished", json!({"setup_ms":setup_ms}))?;
    let tickets: Vec<_> = providers
        .iter()
        .map(|p| p.node.ticket())
        .collect::<Result<_>>()?;
    let mut samples = Vec::new();
    let mut expected = Vec::new();
    let mut fixture_ms = 0.;
    let mut transfer_ms = 0.;
    for round in 0..config.rounds {
        let start = Instant::now();
        let posts = fixture(
            &providers,
            config.posts,
            config.media_bytes,
            config.seed,
            round,
        )
        .await?;
        fixture_ms += ms(start);
        expected.extend(posts.clone());
        std::fs::write(
            root.join("expected.json"),
            serde_json::to_vec_pretty(&expected)?,
        )?;
        events.write("round_started", json!({"round":round,"posts":posts.len()}))?;
        eprintln!(
            "mdt-lab: round {}/{}; {} readers, concurrency {}",
            round + 1,
            config.rounds,
            config.readers,
            config.concurrency
        );
        let queue_start = Instant::now();
        let permits = Arc::new(tokio::sync::Semaphore::new(config.concurrency));
        let mut jobs = tokio::task::JoinSet::new();
        for (reader, peer) in readers.iter().cloned().enumerate() {
            let tickets = tickets.clone();
            let posts = posts.clone();
            let permits = permits.clone();
            let events = events.clone();
            let seconds = config.request_timeout_seconds;
            jobs.spawn(async move {
                let _permit = permits.acquire().await?;
                let queue_ms = ms(queue_start);
                let mut samples = Vec::new();
                for (index, post) in posts.into_iter().enumerate() {
                    let start = Instant::now();
                    let result = peer.fetch(tickets.clone(), post.id.clone(), seconds).await;
                    let fetch_ms = ms(start);
                    let (document_peer, candidates, media_received) = result
                        .as_ref()
                        .map(|r| {
                            (
                                r.selection.document_peer.clone(),
                                r.selection.candidates.len(),
                                r.media_received,
                            )
                        })
                        .unwrap_or_default();
                    let start = Instant::now();
                    let result = match result {
                        Ok(result) => {
                            let store = peer.store.clone();
                            let expected = post.clone();
                            tokio::task::spawn_blocking(move || {
                                ensure!(result.post == expected, "Wrong document returned");
                                verify(&store, &expected)
                            })
                            .await?
                        }
                        Err(error) => Err(error),
                    };
                    let sample = Sample {
                        round,
                        reader,
                        post: post.id,
                        queue_ms: if index == 0 { queue_ms } else { 0. },
                        fetch_ms,
                        verify_ms: ms(start),
                        success: result.is_ok(),
                        error: result.err().map(|e| format!("{e:#}")),
                        document_peer,
                        candidates,
                        media_received,
                    };
                    events.write("fetch", serde_json::to_value(&sample)?)?;
                    samples.push(sample);
                }
                Ok::<_, anyhow::Error>(samples)
            });
        }
        while let Some(result) = jobs.join_next().await {
            samples.extend(result??);
        }
        transfer_ms += ms(queue_start);
        events.write("round_finished", json!({"round":round}))?;
        if round + 1 < config.rounds {
            tokio::time::sleep(Duration::from_millis(config.pause_ms)).await;
        }
    }
    let failures = samples.iter().filter(|s| !s.success).count();
    let recovery_start = Instant::now();
    let mut recovery = json!({"enabled":false});
    if config.recovery && failures == 0 {
        recovery = recover(
            &lab,
            &mut providers,
            &mut readers,
            &expected,
            config,
            root,
            &events,
        )
        .await?;
    }
    let recovery_ms = ms(recovery_start);
    let source_traffic: Vec<_> = providers.iter().map(|p| p.node.transfer_status()).collect();
    let mut source_counts = BTreeMap::<String, usize>::new();
    for sample in &samples {
        if let Some(peer) = &sample.document_peer {
            *source_counts.entry(peer.clone()).or_default() += 1;
        }
    }
    for peer in readers.iter().chain(providers.iter()) {
        peer.close().await?;
    }
    let mut latencies: Vec<_> = samples
        .iter()
        .filter(|s| s.success)
        .map(|s| s.fetch_ms)
        .collect();
    let p50 = percentile(&mut latencies, 0.5);
    let p95 = percentile(&mut latencies, 0.95);
    let p99 = percentile(&mut latencies, 0.99);
    let max_queue = samples.iter().map(|s| s.queue_ms).fold(0., f64::max);
    let report = json!({
        "format":"mdt.lab.result.v1", "status":if failures == 0 { "passed" } else { "failed" },
        "scenario":config, "isolation":{"public_discovery":false,"public_relays":false},
        "workload":"bounded closed-loop reader batches; queue wait recorded separately",
        "planned":config.readers*config.posts*config.rounds, "completed":samples.len(), "successful":samples.len()-failures,"failed":failures,
        "setup_ms":setup_ms,"fixture_ms":fixture_ms,"transfer_ms":transfer_ms,"recovery_ms":recovery_ms,"total_ms":ms(started),
        "fetch_p50_ms":p50,"fetch_p95_ms":p95,"fetch_p99_ms":p99,"max_reader_queue_ms":max_queue,
        "verified_copies_per_second":(samples.len()-failures) as f64/(transfer_ms/1000.),
        "document_source_counts":source_counts,"provider_traffic":source_traffic,"recovery":recovery,
        "limitations":["Shared host, filesystem and runtime","No public tracker, NAT traversal or relay fallback in this version","Kernel/network runs are not deterministic from the workload seed","Counters are payload hints, not transport receipts"]
    });
    events.write("finished", json!({"status":report["status"]}))?;
    Ok(report)
}

async fn recover(
    lab: &NetworkLab,
    providers: &mut [Peer],
    readers: &mut Vec<Peer>,
    expected: &[Document],
    config: &Scenario,
    root: &Path,
    events: &Events,
) -> Result<Value> {
    events.write("recovery_started", json!({}))?;
    let tickets = providers
        .iter()
        .map(|p| p.node.ticket())
        .collect::<Result<Vec<_>>>()?;
    let extra = fixture(providers, 2, config.media_bytes, config.seed, config.rounds).await?;
    std::fs::write(
        root.join("recovery-expected.json"),
        serde_json::to_vec_pretty(&extra)?,
    )?;
    providers[0]
        .offline(true)
        .await
        .context("Take provider offline")?;
    events.write("provider_offline", json!({"provider":0}))?;
    let fallback = readers[0]
        .fetch(
            tickets.clone(),
            extra[0].id.clone(),
            config.request_timeout_seconds,
        )
        .await;
    // Restore even if fallback failed, so a failed experiment is easy to inspect.
    providers[0]
        .offline(false)
        .await
        .context("Restore provider link")?;
    let fallback = fallback.context("Fetch while first provider was offline")?;
    ensure!(
        fallback.selection.document_peer.as_deref()
            != Some(&mdt_net::decode_ticket(&tickets[0])?.address.id.to_string()),
        "Offline provider unexpectedly served content"
    );
    events.write("provider_restored", json!({"provider":0}))?;
    readers[0]
        .fetch(
            vec![tickets[0].clone()],
            extra[1].id.clone(),
            config.request_timeout_seconds,
        )
        .await
        .context("Restored provider cannot serve")?;

    let downloaded = readers[0].node.transfer_status().traffic.downloaded_bytes;
    let path: PathBuf = readers[0].store.root().to_owned();
    let old = readers.remove(0);
    old.close().await?;
    let released = Arc::downgrade(&old.store);
    drop(old);
    tokio::time::timeout(Duration::from_secs(5), async {
        while released.strong_count() > 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .context("Stopped peer still owns its profile")?;
    // Discard only this synthetic profile's disposable index, preserving files
    // and journal; a fresh profile open must reconstruct its data.
    for name in ["mdt.sqlite", "mdt.sqlite-wal", "mdt.sqlite-shm"] {
        match std::fs::remove_file(path.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let restarted = lab.peer("restarted-reader", &path, false).await?;
    ensure!(
        restarted.node.transfer_status().traffic.downloaded_bytes == downloaded,
        "Transfer counters did not survive restart"
    );
    readers.insert(0, restarted);
    let store = readers[0].store.clone();
    let all: Vec<_> = expected.iter().chain(extra.iter()).cloned().collect();
    let checked = all.len();
    tokio::task::spawn_blocking(move || {
        let rebuilt = store.rebuild_index()?;
        ensure!(
            rebuilt.invalid.is_empty(),
            "Rebuild found invalid source files"
        );
        for post in &all {
            verify(&store, post)?;
        }
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    let source = providers[0].store.clone();
    let withdrawn = expected[0].id.clone();
    let id = withdrawn.clone();
    tokio::task::spawn_blocking(move || source.withdraw(&id, "Synthetic lab withdrawal".into()))
        .await??;
    readers[0].sync(tickets[0].clone()).await?;
    let store = readers[0].store.clone();
    tokio::task::spawn_blocking(move || {
        store.rebuild_index()?;
        ensure!(
            Catalog::open(store.root())?
                .document(&withdrawn, false)?
                .is_none(),
            "Withdrawal returned in public view after rebuilding"
        );
        ensure!(
            store.get(&withdrawn)?.is_some(),
            "Retained withdrawn document disappeared"
        );
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    events.write(
        "recovery_finished",
        json!({"verified_files":checked,"withdrawal_hidden":true}),
    )?;
    Ok(
        json!({"enabled":true,"provider_outage":true,"provider_restored":true,"reader_restart":true,"counter_persistence":true,"rebuild_verified_files":checked,"withdrawal_hidden_after_rebuild":true,"power_loss_tested":false}),
    )
}
