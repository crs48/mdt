use super::{
    ALPN, MAX_RESPONSE, Node, PeerInfo, Request, ServingConnection, TIMEOUT,
    activity::{Direction, Kind, Subject},
    decode_ticket, selection,
};
use anyhow::{Context, Result, ensure};
use futures_util::{FutureExt, StreamExt, future::BoxFuture, stream::FuturesUnordered};
use rand::{Rng, seq::SliceRandom};
use std::{
    collections::{HashSet, VecDeque},
    time::Duration,
};
use tokio::time::{Instant, sleep_until, timeout};

struct Peer {
    info: PeerInfo,
    candidate: selection::Candidate,
}

impl Node {
    /// Select among providers of one object. Hints only affect scheduling: every
    /// document and attachment still passes the usual local verification.
    pub async fn fetch_from(&self, tickets: &[String], id: &str) -> Result<selection::Fetch> {
        timeout(Duration::from_secs(90), self.fetch_from_inner(tickets, id))
            .await
            .context("Peer fetch deadline exceeded")?
    }

    async fn fetch_from_inner(&self, tickets: &[String], id: &str) -> Result<selection::Fetch> {
        ensure!(mdt_core::document::valid_id(id), "Invalid post ID");
        ensure!(tickets.len() <= 20, "Too many provider candidates");
        let _guard = self
            .sync_lock
            .try_lock()
            .context("A peer sync is already running")?;
        let peers = self.rank_providers(tickets, id).await;
        ensure!(!peers.is_empty(), "No available peer providers");
        let mut report = selection::Report {
            candidates: peers.iter().map(|peer| peer.candidate.clone()).collect(),
            ..selection::Report::default()
        };
        let store = self.store.clone();
        let local_id = id.to_owned();
        let local = tokio::task::spawn_blocking(move || {
            mdt_core::catalog::Catalog::open(store.root())?.document(&local_id, false)
        })
        .await??;
        let post = match local {
            Some(post) => post,
            None => {
                let (index, post) = timeout(
                    Duration::from_secs(30),
                    self.fetch_document_ranked(&peers, id),
                )
                .await
                .context("Peer document deadline exceeded")??;
                report.document_peer = Some(peers[index].candidate.endpoint.clone());
                post
            }
        };
        ensure!(!self.store.document_withdrawn(&post)?, "Post is withdrawn");
        let mut hashes = HashSet::new();
        let mut pending = VecDeque::new();
        for item in &post.metadata.attachments {
            if hashes.insert(item.hash.clone()) && !self.store.public_media_available(item)? {
                pending.push_back(item.clone());
            }
        }
        let mut work: FuturesUnordered<BoxFuture<'_, (usize, Result<usize>)>> =
            FuturesUnordered::new();
        let mut active = vec![0usize; peers.len()];
        let mut assigned = vec![0u64; peers.len()];
        let mut media_received = 0;
        while !pending.is_empty() || !work.is_empty() {
            while work.len() < selection::CONCURRENCY {
                let Some(attachment) = pending.pop_front() else {
                    break;
                };
                let index = (0..peers.len())
                    .min_by(|&a, &b| {
                        let cost = |i: usize| {
                            peers[i].candidate.score
                                * (1. + active[i] as f64)
                                * (1. + 0.1 * (1. + assigned[i] as f64 / 65536.).log2().min(5.))
                        };
                        cost(a).total_cmp(&cost(b))
                    })
                    .unwrap();
                active[index] += 1;
                assigned[index] = assigned[index].saturating_add(attachment.size);
                let peers = &peers;
                work.push(
                    async move {
                        (
                            index,
                            self.fetch_media_ranked(peers, index, attachment).await,
                        )
                    }
                    .boxed(),
                );
            }
            if let Some((index, result)) = work.next().await {
                active[index] -= 1;
                if let Ok(source) = result {
                    media_received += 1;
                    report
                        .media_peers
                        .push(peers[source].candidate.endpoint.clone());
                }
            }
        }
        Ok(selection::Fetch {
            post,
            media_received,
            selection: report,
        })
    }

    async fn rank_providers(&self, tickets: &[String], id: &str) -> Vec<Peer> {
        let mut endpoints = HashSet::new();
        let mut peers: Vec<_> = tickets
            .iter()
            .filter_map(|ticket| decode_ticket(ticket).ok())
            .filter(|peer| {
                peer.address.id != self.endpoint.id() && endpoints.insert(peer.address.id)
            })
            .collect();
        peers.shuffle(&mut rand::thread_rng());
        peers.truncate(selection::MAX_CANDIDATES);
        let mut probes = FuturesUnordered::new();
        for (index, peer) in peers.iter().enumerate() {
            probes.push(async move { (index, self.probe_provider(peer, id).await) });
        }
        let mut observations = vec![None; peers.len()];
        let mut deadline = Instant::now() + Duration::from_millis(750);
        // Do not hold fast peers behind an offline/slow candidate. Once a willing
        // source answers, allow only a short window for other nearby sources.
        while !probes.is_empty() {
            tokio::select! {
                result = probes.next() => {
                    if let Some((index, Ok((latency, hint)))) = result {
                        observations[index] = Some((latency, hint));
                        if hint.has_post { deadline = deadline.min(Instant::now() + Duration::from_millis(20)); }
                    }
                }
                _ = sleep_until(deadline) => break,
            }
        }
        drop(probes); // Drops connection guards, including canceled probes.
        let mut rng = rand::thread_rng();
        let mut ranked: Vec<_> = peers
            .into_iter()
            .zip(observations)
            .filter_map(|(info, observation)| {
                if observation.is_some_and(|(_, hint)| !hint.has_post) {
                    return None;
                }
                let latency_ms = observation.map(|(latency, _)| latency);
                let ratio_milli = observation.map(|(_, hint)| hint.ratio_milli);
                let dedicated = observation.is_some_and(|(_, hint)| hint.dedicated);
                let score =
                    selection::score(f64::from(latency_ms.unwrap_or(250)), ratio_milli, dedicated)
                        * rng.gen_range(0.9..1.1);
                Some(Peer {
                    candidate: selection::Candidate {
                        endpoint: info.address.id.to_string(),
                        latency_ms,
                        ratio_milli,
                        dedicated,
                        score,
                    },
                    info,
                })
            })
            .collect();
        ranked.sort_by(|a, b| a.candidate.score.total_cmp(&b.candidate.score));
        ranked
    }

    async fn probe_provider(&self, peer: &PeerInfo, id: &str) -> Result<(u32, selection::Hint)> {
        let start = Instant::now();
        let connection = ServingConnection(
            self.endpoint
                .connect(peer.address.clone(), selection::ALPN)
                .await?,
        );
        let (mut send, mut recv) = connection.0.open_bi().await?;
        send.write_all(id.as_bytes()).await?;
        send.finish()?;
        let hint: selection::Hint = serde_json::from_slice(&recv.read_to_end(256).await?)?;
        ensure!(hint.ratio_milli <= 4000, "Invalid peer ratio hint");
        Ok((
            start.elapsed().as_millis().min(u32::MAX as u128) as u32,
            hint,
        ))
    }

    async fn fetch_document_ranked(
        &self,
        peers: &[Peer],
        id: &str,
    ) -> Result<(usize, mdt_core::Document)> {
        let mut work: FuturesUnordered<BoxFuture<'_, (usize, Result<mdt_core::Document>)>> =
            FuturesUnordered::new();
        let job = |index: usize| {
            async move { (index, self.fetch_document(&peers[index].info, id).await) }.boxed()
        };
        work.push(job(0));
        let mut next = 1;
        let hedge = Instant::now()
            + Duration::from_millis((peers[0].candidate.score * 2.).clamp(25., 150.) as u64);
        let mut last = anyhow::anyhow!("No peer returned the requested document");
        while !work.is_empty() {
            tokio::select! {
                result = work.next() => {
                    if let Some((index, result)) = result {
                        match result {
                            Ok(post) => return Ok((index, post)),
                            Err(error) => last = error,
                        }
                        if next < peers.len() { work.push(job(next)); next += 1; }
                    }
                }
                _ = sleep_until(hedge), if work.len() < selection::CONCURRENCY && next < peers.len() => {
                    work.push(job(next)); next += 1;
                }
            }
        }
        Err(last)
    }

    async fn fetch_document(&self, peer: &PeerInfo, id: &str) -> Result<mdt_core::Document> {
        timeout(TIMEOUT, async {
            let connection =
                ServingConnection(self.endpoint.connect(peer.address.clone(), ALPN).await?);
            let (mut send, mut recv) = connection.0.open_bi().await?;
            send.write_all(&serde_json::to_vec(&Request::Get { id: id.into() })?)
                .await?;
            send.finish()?;
            let transfer = self.activity.begin(
                connection.0.remote_id(),
                Direction::Download,
                Kind::Posts,
                None,
            );
            let bytes = recv.read_to_end(MAX_RESPONSE).await?;
            let post: mdt_core::Document =
                serde_json::from_slice::<Option<_>>(&bytes)?.context("Post not found on peer")?;
            ensure!(post.id == id, "Peer returned a different post");
            transfer.progress(bytes.len() as u64);
            let store = self.store.clone();
            let accounting = self.accounting.clone();
            // Verification and durable file/index writes must not stall other
            // connections on the async networking worker.
            let post = tokio::task::spawn_blocking(move || {
                store.receive_public(&post)?;
                ensure!(!store.document_withdrawn(&post)?, "Post is withdrawn");
                accounting.download(bytes.len() as u64);
                Ok::<_, anyhow::Error>(post)
            })
            .await??;
            transfer.describe(Subject::posts(std::slice::from_ref(&post)));
            transfer.complete();
            Ok(post)
        })
        .await
        .context("Peer document request timed out")?
    }

    async fn fetch_media_ranked(
        &self,
        peers: &[Peer],
        preferred: usize,
        attachment: mdt_core::Attachment,
    ) -> Result<usize> {
        for index in std::iter::once(preferred).chain((0..peers.len()).filter(|&i| i != preferred))
        {
            let result = timeout(Duration::from_secs(90), async {
                let connection = ServingConnection(
                    timeout(
                        TIMEOUT,
                        self.endpoint
                            .connect(peers[index].info.address.clone(), ALPN),
                    )
                    .await??,
                );
                self.download_attachment(&connection.0, attachment.clone())
                    .await
            })
            .await;
            if matches!(result, Ok(Ok(()))) {
                return Ok(index);
            }
        }
        anyhow::bail!("Media unavailable from the selected peers")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[tokio::test]
    async fn stalled_first_source_is_hedged_and_losing_connection_is_closed() {
        let source_root = tempfile::tempdir().unwrap();
        let reader_root = tempfile::tempdir().unwrap();
        let source_store = Arc::new(mdt_core::Store::open(source_root.path()).unwrap());
        let post = source_store
            .publish("Hedged retrieval".into(), None)
            .unwrap();
        let source = Node::start(source_store, true).await.unwrap();
        let reader = Node::start(
            Arc::new(mdt_core::Store::open(reader_root.path()).unwrap()),
            true,
        )
        .await
        .unwrap();
        let stalled = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .relay_mode(iroh::RelayMode::Disabled)
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .unwrap()
            .alpns(vec![ALPN.to_vec()])
            .bind()
            .await
            .unwrap();
        let accept = stalled.clone();
        let task = tokio::spawn(async move {
            let connection = accept.accept().await.unwrap().await.unwrap();
            let (_send, mut recv) = connection.accept_bi().await.unwrap();
            recv.read_to_end(1024).await.unwrap();
            // Deliberately never respond; cancellation must release the socket.
            connection.closed().await;
        });
        let good = decode_ticket(&source.ticket().unwrap()).unwrap();
        let bad = PeerInfo {
            address: stalled.addr(),
            ..good.clone()
        };
        let peers: Vec<_> = [bad, good]
            .into_iter()
            .enumerate()
            .map(|(index, info)| Peer {
                candidate: selection::Candidate {
                    endpoint: info.address.id.to_string(),
                    latency_ms: Some(1),
                    ratio_milli: Some(1000),
                    dedicated: false,
                    score: 1. + index as f64,
                },
                info,
            })
            .collect();
        let (selected, found) = timeout(
            Duration::from_secs(3),
            reader.fetch_document_ranked(&peers, &post.id),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(selected, 1);
        assert_eq!(found, post);
        timeout(Duration::from_secs(2), task)
            .await
            .expect("losing hedge must close its connection")
            .unwrap();
        source.close().await;
        reader.close().await;
        stalled.close().await;
    }
}
