//! Verification and durable, per-community witness history. No HTTP request
//! holds a SQLite transaction. A concurrent head change forces revalidation.
use super::{Checkpoint, Endpoint, Policy, Receipt, Submission, witnessed_at};
use crate::client::Client;
use anyhow::{Context, Result, bail, ensure};
use mdt_core::{Document, Store, catalog::Catalog, identity, library, now};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use std::{path::Path, time::Duration};

#[derive(Debug, Serialize)]
pub struct Report {
    pub post_id: String,
    pub community: String,
    pub created_at: u64,
    pub first_seen_at: Option<u64>,
    pub witnessed_at: Option<u64>,
    pub observations: Vec<Observation>,
    #[serde(skip_serializing)]
    pub receipts: Vec<Receipt>,
}

#[derive(Debug, Serialize)]
pub struct Observation {
    pub witness: String,
    pub origin: String,
    pub observed_at: Option<u64>,
    pub checkpoint_size: Option<u64>,
    pub cached: bool,
    pub pending: bool,
    pub error: Option<String>,
}

fn database(store: &Store) -> Result<Connection> {
    // macOS aliases /var and /tmp. Resolve the existing profile root only.
    // Keep symlinks disallowed inside it, including at SQLite open time.
    let root = store.root().canonicalize()?;
    let dir = library::checked_path(&root, Path::new(".mdt/private/witnesses"))?;
    identity::private_directory(&dir)?;
    let path = library::checked_path(&dir, Path::new("receipts.sqlite"))?;
    let db =
        Connection::open_with_flags(path, OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    db.busy_timeout(Duration::from_secs(2))?;
    db.execute_batch("
        PRAGMA trusted_schema=OFF;
        PRAGMA foreign_keys=ON;
        CREATE TABLE IF NOT EXISTS checkpoints(
            community TEXT, witness TEXT, size INTEGER, signed TEXT NOT NULL,
            PRIMARY KEY(community,witness,size)
        ) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS receipts(
            community TEXT, witness TEXT, post_id TEXT, size INTEGER NOT NULL,
            author TEXT NOT NULL, observed INTEGER NOT NULL, leaf INTEGER NOT NULL, path TEXT NOT NULL,
            PRIMARY KEY(community,witness,post_id),
            FOREIGN KEY(community,witness,size) REFERENCES checkpoints
        ) WITHOUT ROWID;
        CREATE INDEX IF NOT EXISTS receipts_by_checkpoint ON receipts(community,witness,size);
    ")?;
    Ok(db)
}

fn head(db: &Connection, community: &str, key: &str) -> Result<Option<Checkpoint>> {
    let row = db.query_row(
        "SELECT size,signed FROM checkpoints WHERE community=? AND witness=? ORDER BY size DESC LIMIT 1",
        params![community, key],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
    ).optional()?;
    row.map(|(size, signed)| {
        let checkpoint: Checkpoint = serde_json::from_str(&signed)?;
        ensure!(
            checkpoint.size == u64::try_from(size)?,
            "Stored checkpoint size mismatch"
        );
        Ok(checkpoint)
    })
    .transpose()
}

fn cached(
    db: &Connection,
    community: &str,
    key: &str,
    post: &Document,
    at: u64,
) -> Result<Option<Receipt>> {
    let row = db.query_row(
        "SELECT size,signed,author,observed,leaf,path FROM receipts
         JOIN checkpoints USING(community,witness,size) WHERE community=? AND witness=? AND post_id=?",
        params![community, key, post.id],
        |r| Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, String>(5)?,
        )),
    ).optional()?;
    row.map(|(size, signed, author, observed_at, index, path)| {
        let receipt: Receipt = Receipt {
            checkpoint: serde_json::from_str(&signed)?,
            post_id: post.id.clone(),
            author,
            observed_at: observed_at.try_into()?,
            index: index.try_into()?,
            path: serde_json::from_str(&path)?,
        };
        ensure!(
            receipt.checkpoint.size == u64::try_from(size)?,
            "Stored receipt size mismatch"
        );
        receipt.verify_for(post, key, community, at)?;
        Ok(receipt)
    })
    .transpose()
}

fn save(db: &mut Connection, previous: Option<&Checkpoint>, receipt: &Receipt) -> Result<bool> {
    let cp = &receipt.checkpoint;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if head(&tx, &cp.community, &cp.witness)?.as_ref() != previous {
        return Ok(false);
    }
    let size = i64::try_from(cp.size)?;
    let observed = i64::try_from(receipt.observed_at)?;
    let index = i64::try_from(receipt.index)?;
    tx.execute(
        "INSERT INTO checkpoints VALUES(?,?,?,?) ON CONFLICT DO UPDATE SET signed=excluded.signed",
        params![cp.community, cp.witness, size, serde_json::to_string(cp)?],
    )?;
    // Keep the first verified inclusion. A later checkpoint may cover the
    // same leaf, but cannot change its position, author or observation time.
    let inserted = tx.execute(
        "INSERT INTO receipts VALUES(?,?,?,?,?,?,?,?) ON CONFLICT DO NOTHING",
        params![
            cp.community,
            cp.witness,
            receipt.post_id,
            size,
            receipt.author,
            observed,
            index,
            serde_json::to_string(&receipt.path)?
        ],
    )?;
    if inserted == 0 {
        let same: bool = tx.query_row(
            "SELECT author=? AND observed=? AND leaf=? FROM receipts
             WHERE community=? AND witness=? AND post_id=?",
            params![
                receipt.author,
                observed,
                index,
                cp.community,
                cp.witness,
                receipt.post_id
            ],
            |row| row.get(0),
        )?;
        ensure!(same, "Witness changed a previous observation");
    }
    // Only the former head can have become unnecessary. Keep it if a
    // retained inclusion still uses its signature, otherwise reclaim it.
    if let Some(prior) = previous.filter(|p| p.size < cp.size) {
        tx.execute(
            "DELETE FROM checkpoints WHERE community=?1 AND witness=?2 AND size=?3
             AND NOT EXISTS(SELECT 1 FROM receipts WHERE community=?1 AND witness=?2 AND size=?3)",
            params![cp.community, cp.witness, i64::try_from(prior.size)?],
        )?;
    }
    tx.commit()?;
    Ok(true)
}

enum State {
    Offline,
    Absent,
    Pending,
    Verified,
}

async fn poll(
    store: &Store,
    policy: &Policy,
    endpoint: &Endpoint,
    post: &Document,
    submit: bool,
) -> Result<State> {
    let client = Client::anonymous(&endpoint.origin)?;
    if submit {
        let request = Submission::create(
            store.identity(),
            post.clone(),
            &policy.community,
            &endpoint.key,
        )?;
        client.submit_witness(&request).await?;
    }
    let mut db = database(store)?;
    let verified_head = |db: &Connection| -> Result<Option<Checkpoint>> {
        let stored = head(db, &policy.community, &endpoint.key)?;
        if let Some(prior) = &stored {
            prior.verify(&endpoint.key, &policy.community, now())?;
        }
        Ok(stored)
    };
    let mut previous = verified_head(&db)?;
    let Some(receipt) = client.witness_receipt(&post.id, previous.as_ref()).await? else {
        return Ok(if submit {
            State::Pending
        } else {
            State::Absent
        });
    };
    receipt.verify(post, &endpoint.key, &policy.community, now())?;
    let cp = &receipt.checkpoint;
    for _ in 0..3 {
        if let Some(prior) = &previous {
            ensure!(cp.size >= prior.size, "Witness checkpoint rollback");
            let path = if cp.size > prior.size {
                client.witness_consistency(prior.size, cp.size).await?
            } else {
                Vec::new()
            };
            cp.extends(prior, &path)?;
        }
        if save(&mut db, previous.as_ref(), &receipt)? {
            return Ok(State::Verified);
        }
        previous = verified_head(&db)?;
    }
    bail!("Witness checkpoint changed during verification. Retry the check.")
}

fn report(
    store: &Store,
    policy: &Policy,
    post: &Document,
    states: [Result<State>; 3],
) -> Result<Report> {
    let db = database(store)?;
    let at = now();
    let mut receipts = Vec::new();
    let mut observations = Vec::new();
    for (endpoint, result) in policy.witnesses.iter().zip(states) {
        let mut error = result.as_ref().err().map(ToString::to_string);
        let receipt = match cached(&db, &policy.community, &endpoint.key, post, at) {
            Ok(receipt) => receipt,
            Err(e) => {
                error = Some(format!("Invalid cached receipt: {e}"));
                None
            }
        };
        if receipt.is_some() && matches!(result, Ok(State::Absent | State::Pending)) {
            error = Some("Witness did not return its previously verified receipt".into());
        }
        observations.push(Observation {
            witness: endpoint.key.clone(),
            origin: endpoint.origin.clone(),
            observed_at: receipt.as_ref().map(|r| r.observed_at),
            checkpoint_size: receipt.as_ref().map(|r| r.checkpoint.size),
            cached: receipt.is_some() && !matches!(result, Ok(State::Verified)),
            pending: matches!(result, Ok(State::Pending)),
            error,
        });
        receipts.extend(receipt);
    }
    Ok(Report {
        post_id: post.id.clone(),
        community: policy.community.clone(),
        created_at: post.metadata.created_at,
        first_seen_at: store.first_seen_at(&post.id)?,
        witnessed_at: witnessed_at(post, policy, &receipts, at)?,
        observations,
        receipts,
    })
}

/// The caller explicitly selects the post and community. Looking up even
/// a bare ID sends information, so only query public, active posts online.
pub async fn check(store: &Store, policy: &Policy, id: &str, submit: bool) -> Result<Report> {
    policy.validate()?;
    let [a, b, c] = policy.witnesses.as_slice() else {
        bail!("Expected three witnesses")
    };
    let post = if submit {
        store.approved_public_post(id)?
    } else {
        Catalog::open(store.root())?
            .document(id, false)?
            .context("Public post not found")?
    };
    ensure!(
        post.id == id && !post.is_withdrawal() && !store.document_withdrawn(&post)?,
        "Witnessing requires an active post"
    );
    ensure!(
        !submit || post.metadata.author == store.identity().public_key(),
        "Only the author may submit a post"
    );
    post.verify()?;
    let request = |endpoint| poll(store, policy, endpoint, &post, submit);
    let (first, second, third) = tokio::join!(request(a), request(b), request(c));
    report(store, policy, &post, [first, second, third])
}

/// No network access. Recheck signatures against the caller's current pins,
/// even if another policy previously observed the same post.
pub fn offline(store: &Store, policy: &Policy, id: &str) -> Result<Report> {
    policy.validate()?;
    let post = store.get(id)?.context("Post not found")?;
    ensure!(post.id == id, "Post ID mismatch");
    post.verify()?;
    report(
        store,
        policy,
        &post,
        std::array::from_fn(|_| Ok(State::Offline)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::witness::tree;
    use mdt_core::Identity;

    #[test]
    fn cache_keeps_referenced_checkpoints_and_rejects_stale_writers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path())?;
        let post = store.publish("First post".into(), None)?;
        let witness = Identity::generate();
        let key = witness.public_key();
        let at = now();
        let mut root = tree::leaf(&post.id, &post.metadata.author, at)?;
        let mut receipt = Receipt {
            checkpoint: Checkpoint::sign(&witness, "town", 1, hex::encode(root), at)?,
            author: post.metadata.author.clone(),
            post_id: post.id.clone(),
            observed_at: at,
            index: 0,
            path: vec![],
        };
        let mut db = database(&store)?;
        receipt.verify(&post, &key, "town", at)?;
        // A root reference is never evidence on its own. Even a known
        // checkpoint must match the root and authenticate this exact leaf.
        let reference = || Receipt {
            checkpoint: super::super::WireCheckpoint::Reference(receipt.checkpoint.root.clone()),
            post_id: post.id.clone(),
            author: post.metadata.author.clone(),
            observed_at: at,
            index: 0,
            path: vec![],
        };
        assert!(reference().expand(None).is_err());
        let mut other = receipt.checkpoint.clone();
        other.root = "22".repeat(32);
        assert!(reference().expand(Some(&other)).is_err());
        let mut expanded = reference().expand(Some(&receipt.checkpoint))?;
        assert_eq!(expanded, receipt);
        expanded.observed_at -= 1;
        assert!(expanded.verify(&post, &key, "town", at).is_err());
        assert!(save(&mut db, None, &receipt)?);
        let first = receipt.clone();
        for size in [2, 4, 8] {
            let previous = receipt.checkpoint.clone();
            let sibling = [size as u8; 32];
            root = tree::branch(root, sibling);
            receipt.checkpoint = Checkpoint::sign(&witness, "town", size, hex::encode(root), at)?;
            receipt.path.push(hex::encode(sibling));
            receipt.verify(&post, &key, "town", at)?;
            receipt
                .checkpoint
                .extends(&previous, &[hex::encode(sibling)])?;
            assert!(save(&mut db, Some(&previous), &receipt)?);
        }
        assert!(!save(
            &mut database(&store)?,
            Some(&first.checkpoint),
            &first
        )?);
        assert_eq!(head(&db, "town", &key)?, Some(receipt.checkpoint));
        let count: i64 = db.query_row("SELECT count(*) FROM checkpoints", [], |r| r.get(0))?;
        assert_eq!(count, 2);
        drop(db);
        store.publish("Second post".into(), None)?;
        assert_eq!(store.compact_proofs()?, 2);
        drop(store);
        let reopened = Store::open(dir.path())?;
        let db = database(&reopened)?;
        let local = reopened.get(&post.id)?.unwrap();
        assert_ne!(local.signature, post.signature);
        assert_eq!(cached(&db, "town", &key, &local, at)?, Some(first));
        assert_eq!(cached(&db, "other", &key, &local, at)?, None);
        db.execute("UPDATE receipts SET observed=observed-1", [])?;
        assert!(cached(&db, "town", &key, &local, at).is_err());
        Ok(())
    }
}
