//! One local writer. Keep the private witness directory intact across restarts.
//! SQLite stores observations, complete binary subtrees and the latest signed
//! frontier. No document bytes or author-supplied times enter the log.
use super::{
    Checkpoint, Receipt,
    tree::{self, Hash, Request},
    valid_community,
};
use anyhow::{Context, Result, ensure};
use mdt_core::{Document, Identity, identity::private_directory};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::{
    fs,
    path::Path,
    sync::{Mutex, MutexGuard},
};

pub struct Log {
    identity: Identity,
    community: String,
    interval: u64,
    max_entries: u64,
    state: Mutex<State>,
}

struct State {
    db: Connection,
    size: u64,
    last: u64,
    head: Option<Checkpoint>,
}

const SCHEMA: &str = "
    CREATE TABLE witness (
        one INTEGER PRIMARY KEY CHECK(one=1),
        community TEXT NOT NULL, public_key TEXT NOT NULL, interval INTEGER NOT NULL,
        size INTEGER NOT NULL DEFAULT 0, last INTEGER NOT NULL DEFAULT 0,
        checkpoint BLOB CHECK(length(checkpoint)<=8192)
    );
    CREATE TABLE observations (
        idx INTEGER PRIMARY KEY, post BLOB UNIQUE NOT NULL,
        author BLOB NOT NULL, observed INTEGER NOT NULL
    );
    CREATE TABLE nodes (
        start INTEGER NOT NULL, span INTEGER NOT NULL, digest BLOB NOT NULL,
        PRIMARY KEY(start,span)
    ) WITHOUT ROWID;";

// Only complete, aligned subtrees are stored. A ragged right edge decomposes
// into at most one complete subtree per bit of the requested size.
fn root(db: &Connection, start: u64, n: u64) -> Result<Hash> {
    if n.is_power_of_two() {
        let bytes: Vec<u8> = db
            .prepare_cached("SELECT digest FROM nodes WHERE start=? AND span=?")?
            .query_row(params![start as i64, n as i64], |r| r.get(0))?;
        return Ok(bytes.as_slice().try_into()?);
    }
    let k = tree::split(n);
    Ok(tree::branch(
        root(db, start, k)?,
        root(db, start + k, n - k)?,
    ))
}

fn append(db: &Connection, mut start: u64, mut digest: Hash) -> Result<()> {
    let mut insert = db.prepare_cached("INSERT INTO nodes VALUES(?,?,?)")?;
    let mut span = 1;
    loop {
        insert.execute(params![start as i64, span as i64, digest.as_slice()])?;
        if start & span == 0 {
            return Ok(());
        }
        start -= span;
        digest = tree::branch(root(db, start, span)?, digest);
        span *= 2;
    }
}

impl State {
    fn observation(&self, id: &Hash) -> Result<Option<(u64, Hash, u64)>> {
        let row = self
            .db
            .prepare_cached("SELECT idx,author,observed FROM observations WHERE post=?")?
            .query_row([id.as_slice()], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .optional()?;
        row.map(|(i, author, t)| Ok((i.try_into()?, author.as_slice().try_into()?, t.try_into()?)))
            .transpose()
    }
}

impl Log {
    pub fn open(
        data: &Path,
        community: &str,
        interval_secs: u64,
        max_entries: u64,
    ) -> Result<Self> {
        ensure!(valid_community(community), "Invalid witness community");
        ensure!(
            (1..=9_007_199_254_740_991).contains(&interval_secs)
                && (1..=9_007_199_254_740_991).contains(&max_entries),
            "Invalid witness limits"
        );
        fs::create_dir_all(data)?;
        let dir = data.join("witness");
        let key_file = dir.join("witness.key");
        let db_file = dir.join("log.sqlite3");
        let fresh = !dir.try_exists()?;
        let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        if fresh {
            fs::create_dir(&dir)?;
            private_directory(&dir)?;
            flags |= OpenFlags::SQLITE_OPEN_CREATE;
        } else {
            ensure!(
                dir.symlink_metadata()?.is_dir()
                    && key_file
                        .symlink_metadata()
                        .context("Missing witness key")?
                        .is_file()
                    && db_file
                        .symlink_metadata()
                        .context("Missing witness database")?
                        .is_file(),
                "Invalid witness storage"
            );
        }
        let identity = Identity::load_or_create(&key_file)?;
        let mut db = Connection::open_with_flags(dir.canonicalize()?.join("log.sqlite3"), flags)?;
        db.busy_timeout(std::time::Duration::ZERO)?;
        db.execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA locking_mode=EXCLUSIVE;
             PRAGMA synchronous=FULL; BEGIN EXCLUSIVE; COMMIT;",
        )?;
        if fresh {
            let tx = db.transaction()?;
            tx.execute_batch(SCHEMA)?;
            tx.execute(
                "INSERT INTO witness(one,community,public_key,interval) VALUES(1,?,?,?)",
                params![community, identity.public_key(), interval_secs as i64],
            )?;
            tx.commit()?;
            #[cfg(unix)]
            {
                fs::File::open(&dir)?.sync_all()?;
                fs::File::open(data)?.sync_all()?;
            }
        }
        let (size, last, stored) = db
            .query_row(
                "SELECT size,last,checkpoint FROM witness
                 WHERE one=1 AND community=? AND public_key=? AND interval=?",
                params![community, identity.public_key(), interval_secs as i64],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, Option<Vec<u8>>>(2)?,
                    ))
                },
            )
            .context("Witness key, database, community or interval mismatch")?;
        let size = u64::try_from(size)?;
        let last = u64::try_from(last)?;
        ensure!(
            size <= max_entries,
            "Witness capacity smaller than recorded history"
        );
        let tail = db
            .query_row(
                "SELECT idx, observed FROM observations ORDER BY idx DESC LIMIT 1",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()?;
        ensure!(
            tail == (size > 0).then(|| (size as i64 - 1, last as i64)),
            "Inconsistent witness history"
        );
        let head: Option<Checkpoint> = stored.as_deref().map(serde_json::from_slice).transpose()?;
        if let Some(cp) = &head {
            cp.verify(&identity.public_key(), community, cp.signed_at)?;
            ensure!(
                (1..=size).contains(&cp.size) && cp.root == hex::encode(root(&db, 0, cp.size)?),
                "Witness checkpoint does not match history"
            );
        }
        Ok(Self {
            identity,
            community: community.into(),
            interval: interval_secs,
            max_entries,
            state: Mutex::new(State {
                db,
                size,
                last,
                head,
            }),
        })
    }

    pub fn usage(&self) -> Result<(u64, u64)> {
        let state = self.lock()?;
        Ok((state.size, state.head.as_ref().map_or(0, |cp| cp.size)))
    }

    pub fn key(&self) -> String {
        self.identity.public_key()
    }

    fn lock(&self) -> Result<MutexGuard<'_, State>> {
        self.state
            .lock()
            .map_err(|_| anyhow::anyhow!("Witness lock poisoned"))
    }

    // The first operation after a nonempty UTC window closes signs its prefix
    // once, using the actual signing time. Empty windows cause no writes.
    fn advance(&self, now: u64) -> Result<MutexGuard<'_, State>> {
        let mut state = self.lock()?;
        let (signed, previous) = state
            .head
            .as_ref()
            .map_or((0, 0), |h| (h.size, h.signed_at));
        ensure!(
            now != 0 && now <= 9_007_199_254_740_991 && now >= state.last.max(previous),
            "Witness clock invalid or moved backwards"
        );
        if state.size > signed && now / self.interval > state.last / self.interval {
            let digest = root(&state.db, 0, state.size)?;
            let cp = Checkpoint::sign(
                &self.identity,
                &self.community,
                state.size,
                hex::encode(digest),
                now,
            )?;
            state.db.execute(
                "UPDATE witness SET checkpoint=? WHERE one=1",
                [serde_json::to_vec(&cp)?],
            )?;
            state.head = Some(cp);
        }
        Ok(state)
    }

    /// The caller verifies the complete hybrid document before invoking this.
    /// Observation time always comes from the server's clock.
    pub(crate) fn record(&self, post: &Document, now: u64) -> Result<u64> {
        let id = tree::decode(&post.id)?;
        let author = tree::decode(&post.metadata.author)?;
        let mut state = self.advance(now)?;
        if let Some((_, prior, first)) = state.observation(&id)? {
            ensure!(prior == author, "Conflicting witness author");
            return Ok(first);
        }
        let index = state.size;
        ensure!(index < self.max_entries, "Witness log capacity reached");
        let tx = state.db.transaction()?;
        tx.execute(
            "INSERT INTO observations VALUES(?,?,?,?)",
            params![index as i64, id.as_slice(), author.as_slice(), now as i64],
        )?;
        append(
            &tx,
            index,
            tree::leaf(&post.id, &post.metadata.author, now)?,
        )?;
        tx.execute(
            "UPDATE witness SET size=size+1,last=? WHERE one=1",
            [now as i64],
        )?;
        tx.commit()?;
        state.size += 1;
        state.last = now;
        Ok(now)
    }

    pub fn head(&self, now: u64) -> Result<Option<Checkpoint>> {
        Ok(self.advance(now)?.head.clone())
    }

    /// Internal candidates only. The caller also checks public-cache admission,
    /// current withdrawal state and the receipt before returning a document.
    pub(crate) fn recent_ids(&self, now: u64) -> Result<Vec<String>> {
        let state = self.advance(now)?;
        let signed = state.head.as_ref().map_or(0, |cp| cp.size);
        let mut rows = state
            .db
            .prepare("SELECT post FROM observations WHERE idx < ? ORDER BY idx DESC LIMIT 32")?;
        let ids = rows.query_map([signed as i64], |r| r.get::<_, Vec<u8>>(0).map(hex::encode))?;
        Ok(ids.collect::<rusqlite::Result<_>>()?)
    }

    pub fn receipt(&self, id: &str, now: u64) -> Result<Option<Receipt>> {
        let digest = tree::decode(id)?;
        let state = self.advance(now)?;
        let Some(cp) = state.head.as_ref() else {
            return Ok(None);
        };
        let Some((index, author, observed_at)) = state.observation(&digest)? else {
            return Ok(None);
        };
        if index >= cp.size {
            return Ok(None);
        }
        let path = tree::proof(Request::Inclusion(index), cp.size, |start, n| {
            root(&state.db, start, n)
        })?;
        Ok(Some(Receipt {
            checkpoint: cp.clone(),
            post_id: id.into(),
            author: hex::encode(author),
            observed_at,
            index,
            path,
        }))
    }

    pub fn consistency(&self, from: u64, to: u64) -> Result<Vec<String>> {
        let state = self.lock()?;
        ensure!(
            state.head.as_ref().is_some_and(|cp| to <= cp.size),
            "Unknown witness checkpoint"
        );
        tree::proof(Request::Consistency(from), to, |start, n| {
            root(&state.db, start, n)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(key: &Identity, message: &str) -> Result<Document> {
        Document::create(key, "Author", message.into(), None, None)
    }

    #[test]
    fn one_checkpoint_per_nonempty_window_survives_restart() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let identity = Identity::generate();
        let a = post(
            &identity,
            "Never persist this post body, even in a pending window.",
        )?;
        let b = post(&identity, "Second")?;
        let c = post(&identity, "Third")?;
        let t = mdt_core::now() / 60 * 60;
        let log = Log::open(tmp.path(), "authors", 60, 3)?;
        let key = log.key();
        assert_ne!(key, identity.public_key());
        assert!(log.head(t)?.is_none());
        assert_eq!(log.record(&a, t + 1)?, t + 1);
        assert_eq!(log.record(&a, t + 18)?, t + 1);
        assert!(log.receipt(&a.id, t + 59)?.is_none());
        log.record(&b, t + 59)?;
        assert!(log.record(&c, t + 58).is_err());
        drop(log);
        // The first append after the boundary closes the previous window.
        let log = Log::open(tmp.path(), "authors", 60, 3)?;
        assert_eq!(log.key(), key);
        log.record(&c, t + 61)?;
        let first = log.receipt(&a.id, t + 62)?.unwrap();
        first.verify(&a, &key, "authors", t + 62)?;
        assert_eq!(first.observed_at, t + 1);
        assert_eq!(first.checkpoint.size, 2);
        assert_eq!(first.checkpoint.signed_at, t + 61);
        assert_eq!(
            log.receipt(&b.id, t + 62)?.unwrap().checkpoint,
            first.checkpoint
        );
        assert!(log.receipt(&c.id, t + 62)?.is_none());
        assert!(log.consistency(1, 3).is_err());
        assert!(log.record(&post(&identity, "Full")?, t + 75).is_err());
        assert_eq!(log.record(&b, t + 75)?, t + 59);
        let next = log.receipt(&c.id, t + 180)?.unwrap();
        next.verify(&c, &key, "authors", t + 180)?;
        next.checkpoint
            .extends(&first.checkpoint, &log.consistency(2, 3)?)?;
        assert_eq!(next.checkpoint.size, 3);
        assert_eq!(next.checkpoint.signed_at, t + 180);
        assert_eq!(
            log.receipt(&a.id, t + 188)?.unwrap().checkpoint,
            next.checkpoint
        );
        drop(log);
        let bytes = fs::read(tmp.path().join("witness/log.sqlite3"))?;
        assert!(!bytes.windows(a.body.len()).any(|s| s == a.body.as_bytes()));
        let log = Log::open(tmp.path(), "authors", 60, 3)?;
        assert!(log.record(&a, t + 179).is_err());
        assert_eq!(log.head(t + 3000)?.unwrap(), next.checkpoint);
        assert_eq!(log.record(&a, t + 3001)?, t + 1);
        Ok(())
    }

    #[test]
    fn never_reinitialize_a_partial_or_mismatched_store() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let open = || Log::open(tmp.path(), "local", 60, 100);
        let log = open()?;
        assert!(open().is_err());
        drop(log);
        assert!(Log::open(tmp.path(), "elsewhere", 60, 100).is_err());
        assert!(Log::open(tmp.path(), "local", 10, 100).is_err());
        let dir = tmp.path().join("witness");
        let key = dir.join("witness.key");
        let stored = fs::read(&key)?;
        fs::remove_file(&key)?;
        assert!(open().is_err() && !key.exists());
        Identity::load_or_create(&key)?;
        assert!(open().is_err());
        fs::write(&key, stored)?;
        let db = dir.join("log.sqlite3");
        fs::remove_file(&db)?;
        assert!(open().is_err() && !db.exists());
        Ok(())
    }

    #[test]
    #[ignore = "local cost measurement, runs 1024 durable transactions"]
    fn log_cost() -> Result<()> {
        use std::time::Instant;
        let tmp = tempfile::tempdir()?;
        let log = Log::open(tmp.path(), "measure", 60, 1024)?;
        let file = tmp.path().join("witness/log.sqlite3");
        let before = fs::metadata(&file)?.len();
        let mut input = post(&Identity::generate(), "Synthetic benchmark")?;
        let start = Instant::now();
        // Log::record is called after author verification. Vary just the
        // digest here to isolate persistence and tree costs.
        for i in 0..1024 {
            input.id = format!("{i:064x}");
            log.record(&input, 121)?;
        }
        let append = start.elapsed();
        let start = Instant::now();
        let head = log.head(180)?.unwrap();
        let sign = start.elapsed();
        let start = Instant::now();
        let receipt = log.receipt(&input.id, 180)?.unwrap();
        let include = start.elapsed();
        let path = log.consistency(789, 1024)?;
        assert_eq!(receipt.path.len(), 10);
        assert_eq!(head.size, 1024);
        let bytes = fs::metadata(file)?.len();
        eprintln!(
            "1024 durable appends {append:?}, sign {sign:?}, receipt {include:?}, SQLite {bytes} bytes ({before} empty), inclusion {} bytes, consistency {} bytes, serialized receipt {} bytes, known root {} bytes",
            receipt.path.len() * 32,
            path.len() * 32,
            serde_json::to_vec(&receipt)?.len(),
            serde_json::to_vec(&receipt.for_wire(Some(&head.root)))?.len()
        );
        Ok(())
    }
}
