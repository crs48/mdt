//! Compact an ordinary sync page without changing the order of its public log.
//! Standalone fetches still carry the entire portable proof.
use super::activity::{Direction, Kind, Subject};
use super::{MAX_RESPONSE, Node, Request, TIMEOUT};
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mdt_core::{
    Document, ProofUpdate, Store, proof,
    store::{MAX_SYNC_POSTS, SyncPage},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tokio::{task::spawn_blocking, time::timeout};

const MAX_UPDATES: usize = 8;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    posts: Vec<Document>,
    next: u64,
    more: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proof_head: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    groups: Vec<Group>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    // Page indices in certificate order. IDs are already in posts.
    posts: Vec<usize>,
    proof: String,
}

pub(super) fn author_page(
    store: &Store,
    author: &str,
    after: u64,
) -> Result<(Vec<u8>, bool, Option<Subject>)> {
    // Sample before collecting posts. A concurrent replacement must still be
    // discoverable even if we already read that member of the page.
    let head = (after == 0).then(|| store.proof_head()).transpose()?;
    pack(store.public_author_page(author, after)?, head)
}

pub(super) fn pack(page: SyncPage, head: Option<u64>) -> Result<(Vec<u8>, bool, Option<Subject>)> {
    let subject = Subject::posts(&page.posts);
    let SyncPage {
        mut posts,
        next,
        more,
    } = page;
    let mut by_certificate = BTreeMap::<_, Vec<_>>::new();
    for (index, post) in posts.iter().enumerate() {
        let (certificate, position, total) = proof::position(&post.signature)?;
        if total > 1 {
            by_certificate
                .entry(certificate)
                .or_default()
                .push((position, index));
        }
    }
    let mut groups = Vec::new();
    for mut members in by_certificate.into_values().filter(|v| v.len() > 1) {
        members.sort_unstable();
        let indices: Vec<_> = members.into_iter().map(|(_, i)| i).collect();
        let items: Vec<_> = indices
            .iter()
            .map(|&i| (posts[i].id.as_str(), posts[i].signature.as_str()))
            .collect();
        let proof = URL_SAFE_NO_PAD.encode(proof::combine(&items)?);
        for &i in &indices {
            posts[i].signature.clear();
        }
        groups.push(Group {
            posts: indices,
            proof,
        });
    }
    let payload = !posts.is_empty();
    Ok((
        serde_json::to_vec(&Page {
            posts,
            next,
            more,
            proof_head: head.filter(|&seq| payload && seq > 0),
            groups,
        })?,
        payload,
        subject,
    ))
}

pub(super) fn unpack(bytes: &[u8], author: &str, after: u64) -> Result<(SyncPage, Option<u64>)> {
    let Page {
        mut posts,
        next,
        more,
        proof_head,
        groups,
    } = serde_json::from_slice(bytes)?;
    ensure!(
        posts.len() <= MAX_SYNC_POSTS && groups.len() <= posts.len() / 2,
        "Invalid proof page"
    );
    ensure!(
        posts.iter().all(|post| post.metadata.author == author),
        "Peer returned posts outside requested author"
    );
    ensure!(
        proof_head.is_none_or(|seq| after == 0 && !posts.is_empty() && seq <= i64::MAX as u64),
        "Invalid initial proof cursor"
    );
    // A post has either a standalone proof or exactly one reference from a group.
    let mut covered: Vec<_> = posts.iter().map(|p| !p.signature.is_empty()).collect();
    for group in groups {
        ensure!(
            (2..=posts.len()).contains(&group.posts.len()),
            "Invalid proof group length"
        );
        let mut ids = Vec::with_capacity(group.posts.len());
        for &i in &group.posts {
            ensure!(
                i < posts.len() && !covered[i],
                "Invalid or repeated proof reference"
            );
            covered[i] = true;
            ids.push(posts[i].id.clone());
        }
        let signatures = proof::expand(&ids, &URL_SAFE_NO_PAD.decode(&group.proof)?)?;
        ensure!(signatures.len() == ids.len(), "Incomplete group proof");
        for (i, signature) in group.posts.into_iter().zip(signatures) {
            posts[i].signature = signature;
        }
    }
    ensure!(covered.into_iter().all(|yes| yes), "Missing post proof");
    Ok((SyncPage { posts, next, more }, proof_head))
}

pub(super) fn updates(store: &Store, author: &str, after: u64) -> Result<(Vec<u8>, bool)> {
    ensure!(mdt_core::document::valid_id(author), "Invalid proof author");
    let mut updates = store.proof_updates(Some(author), after)?;
    updates.truncate(MAX_UPDATES);
    Ok((serde_json::to_vec(&updates)?, !updates.is_empty()))
}

impl Node {
    /// The proof cursor advances independently of the post log, including on idle polls.
    /// Cap work per session and resume from the last verified update next time.
    pub(super) async fn pull_proofs(
        &self,
        connection: &iroh::endpoint::Connection,
        peer: &str,
        author: &str,
        initial_head: Option<u64>,
    ) -> Result<bool> {
        let store = self.store.clone();
        let key = peer.to_owned();
        let expected = author.to_owned();
        let mut after = spawn_blocking(move || {
            if let Some(seq) = initial_head {
                store.advance_proof_cursor(&key, Some(&expected), seq)?;
            }
            store.proof_cursor(&key, Some(&expected))
        })
        .await??;
        for _ in 0..32 {
            let (mut send, mut recv) = timeout(TIMEOUT, connection.open_bi()).await??;
            let request = Request::PullProofs {
                author: author.into(),
                after,
            };
            timeout(TIMEOUT, send.write_all(&serde_json::to_vec(&request)?)).await??;
            send.finish()?;
            let transfer = self.activity.begin(
                connection.remote_id(),
                Direction::Download,
                Kind::Proofs,
                None,
            );
            let bytes = timeout(TIMEOUT, recv.read_to_end(MAX_RESPONSE)).await??;
            let updates: Vec<ProofUpdate> = serde_json::from_slice(&bytes)?;
            if updates.is_empty() {
                transfer.empty();
                return Ok(true);
            }
            ensure!(updates.len() <= MAX_UPDATES, "Too many proof updates");
            transfer.progress(bytes.len() as u64);
            for update in &updates {
                ensure!(
                    update.seq > after && (1..=128).contains(&update.ids.len()),
                    "Invalid peer proof update"
                );
                after = update.seq;
            }
            let store = self.store.clone();
            let key = peer.to_owned();
            let expected = author.to_owned();
            spawn_blocking(move || store.ingest_proof_updates(&key, Some(&expected), &updates))
                .await??;
            self.accounting.download(bytes.len() as u64);
            transfer.complete();
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_groups_keep_log_order_and_reject_invalid_coverage() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path())?;
        let author = store.identity().public_key();
        for i in 0..5 {
            store.publish(format!("Post {i}"), None)?;
        }
        assert_eq!(store.compact_proofs()?, 5);
        store.publish("Still standalone".into(), None)?;
        let mut page = store.public_page(0)?;
        page.posts.remove(2);
        page.posts.reverse();
        let (raw, _, _) = pack(page.clone(), Some(42))?;
        assert!(raw.len() < serde_json::to_vec(&page)?.len() * 2 / 3);
        let (unpacked, head) = unpack(&raw, &author, 0)?;
        assert_eq!(head, Some(42));
        assert!(unpack(&raw, &author, 1).is_err());
        assert_eq!(unpacked.next, page.next);
        assert_eq!(unpacked.more, page.more);
        assert_eq!(unpacked.posts, page.posts);
        let mut wire: Page = serde_json::from_slice(&raw)?;
        assert_eq!(wire.groups.len(), 1);
        assert_eq!(wire.groups[0].posts.len(), 4);
        assert!(!wire.posts[0].signature.is_empty());
        assert!(wire.posts[1..].iter().all(|post| post.signature.is_empty()));
        let invalid = |wire: &Page| unpack(&serde_json::to_vec(wire).unwrap(), &author, 0).is_err();
        let original = wire.groups[0].posts[0];
        for index in [0, wire.groups[0].posts[1], wire.posts.len()] {
            wire.groups[0].posts[0] = index;
            assert!(invalid(&wire));
        }
        wire.groups[0].posts[0] = original;
        wire.groups[0].posts.swap(0, 1);
        assert!(invalid(&wire));
        wire.groups.clear();
        assert!(invalid(&wire));
        Ok(())
    }
}
