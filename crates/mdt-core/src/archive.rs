//! Replaceable evidence for immutable Markdown. All paths for one pack hard-link
//! the same inode. Each name is independently recoverable without the index.
use crate::{Document, Identity, Store, document::valid_id, library, now, proof};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

const DIR: &str = "library/proofs";
const WEEK: u64 = 7 * 86400;
const MAX_PACK: usize = 12 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProofUpdate {
    pub seq: u64,
    pub ids: Vec<String>,
    pub proof: String,
}

pub(crate) fn schema(db: &Connection) -> Result<()> {
    db.execute_batch("
        CREATE TABLE IF NOT EXISTS proof_members(
            post_id TEXT PRIMARY KEY, cert TEXT NOT NULL, position INTEGER NOT NULL,
            total INTEGER NOT NULL, added INTEGER NOT NULL);
        CREATE INDEX IF NOT EXISTS proof_order ON proof_members(cert,position);
        CREATE TABLE IF NOT EXISTS proof_events(seq INTEGER PRIMARY KEY AUTOINCREMENT, cert TEXT UNIQUE NOT NULL);
        CREATE TABLE IF NOT EXISTS proof_cursors(peer TEXT, author TEXT, seq INTEGER, PRIMARY KEY(peer,author));
        CREATE TEMP TABLE IF NOT EXISTS pending_proofs(post_id TEXT PRIMARY KEY,signature TEXT NOT NULL);
    ")?;
    Ok(())
}

fn record(db: &Connection, id: &str, signature: &str) -> Result<()> {
    let (cert, pos, total) = proof::position(signature)?;
    db.execute("INSERT INTO proof_members VALUES(?,?,?,?,?) ON CONFLICT(post_id) DO UPDATE SET cert=excluded.cert,position=excluded.position,total=excluded.total",
        params![id,cert,pos as i64,total as i64,now() as i64])?;
    if total > 1 {
        db.execute(
            "INSERT OR REPLACE INTO proof_events(cert) VALUES(?)",
            [cert],
        )?;
    }
    Ok(())
}

// Only a live journal writer needs pending signatures. Replay already has files.
pub(crate) fn stage(db: &Connection, post: &Document) -> Result<String> {
    record(db, &post.id, &post.signature)?;
    db.execute("INSERT INTO pending_proofs SELECT ?,? WHERE EXISTS(SELECT 1 FROM sqlite_temp_master WHERE name='library_changes')",
        params![post.id,post.signature])?;
    let mut cached = post.clone();
    cached.signature.clear();
    Ok(serde_json::to_string(&cached)?)
}

fn path(root: &Path, id: &str) -> Result<PathBuf> {
    ensure!(valid_id(id), "Invalid proof locator");
    library::checked_path(root, &Path::new(DIR).join(format!("{id}.proof")))
}

fn signature(path: &Path, id: &str) -> Result<String> {
    let data = library::read_bounded(path, MAX_PACK)?;
    unpack(&data, id)
}

fn unpack(data: &[u8], id: &str) -> Result<String> {
    let n = usize::from(*data.first().context("Empty proof pack")?);
    ensure!(
        (1..=128).contains(&n) && data.len() > 1 + 32 * n,
        "Invalid proof manifest"
    );
    let (manifest, raw) = data[1..].split_at(32 * n);
    let ids: Vec<_> = manifest
        .as_chunks::<32>()
        .0
        .iter()
        .map(hex::encode)
        .collect();
    let i = ids
        .iter()
        .position(|v| v == id)
        .context("Missing post in proof pack")?;
    proof::extract_unverified(&ids, raw, i)
}

pub(crate) fn load(root: &Path, id: &str) -> Result<String> {
    signature(&path(root, id)?, id).context("Missing or invalid document proof")
}

/// Load the proof for a cached projection. An imported portable file may still
/// have its proof inline, so consult the authoritative locator in that case.
pub(crate) fn hydrate(root: &Path, db: &Connection, mut post: Document) -> Result<Document> {
    if post.signature.is_empty() {
        if !path(root, &post.id)?.try_exists()? {
            return library::indexed_document(root, db, &post, &post.id);
        }
        post.signature = load(root, &post.id)?;
        post.verify()?;
    }
    Ok(post)
}

fn encoded(ids: &[String], raw: &[u8]) -> Result<Vec<u8>> {
    ensure!((1..=128).contains(&ids.len()), "Invalid pack length");
    let mut data = vec![ids.len() as u8];
    for id in ids {
        ensure!(valid_id(id), "Invalid post in manifest");
        data.extend(hex::decode(id)?);
    }
    data.extend(raw);
    ensure!(data.len() <= MAX_PACK, "Oversize proof pack");
    Ok(data)
}

pub(crate) fn install(root: &Path, post: &Document) -> Result<()> {
    let dest = path(root, &post.id)?;
    if dest.try_exists()? {
        return proof::verify(&post.metadata.author, &post.id, &load(root, &post.id)?);
    }
    let data = encoded(
        std::slice::from_ref(&post.id),
        &B64.decode(&post.signature)?,
    )?;
    library::create_directories(root, Path::new(DIR))?;
    library::atomic_write(&dest, &data, false)
}

/// A portable collection has one content-addressed pack per selected subset.
/// Recompute the witness so omitted records never appear in the manifest.
pub(crate) fn export_pack(destination: &Path, docs: &[Document]) -> Result<String> {
    let data = encoded(&ids(docs), &combined(docs)?)?;
    let digest = hex::encode(Sha256::digest(&data));
    let dir = library::create_directories(destination, Path::new("proofs"))?;
    library::atomic_write(&dir.join(format!("{digest}.pack")), &data, false)?;
    Ok(digest)
}

pub(crate) fn collection_post(path: &Path, rest: &str) -> Result<Document> {
    let (digest, body) = rest
        .split_once("\"\n")
        .context("Invalid collection reference")?;
    ensure!(valid_id(digest), "Invalid collection proof ID");
    let file = format!("+++\n{body}");
    let id = hex::encode(Sha256::digest(file.as_bytes()));
    let parent = path.parent().context("Missing collection directory")?;
    let relative = Path::new("proofs").join(format!("{digest}.pack"));
    let mut pack = library::checked_path(parent, &relative)?;
    if !pack.try_exists()? {
        let base = parent
            .ancestors()
            .find(|p| p.file_name().is_some_and(|s| s == "accounts"))
            .and_then(Path::parent)
            .context("Missing collection pack")?;
        pack = library::checked_path(base, &relative)?;
    }
    let data = library::read_bounded(&pack, MAX_PACK)?;
    ensure!(
        hex::encode(Sha256::digest(&data)) == digest,
        "Corrupt collection pack"
    );
    Document::from_parts(&file, unpack(&data, &id)?)
}

// Stage, fsync, re-read and verify the complete manifest before replacing any
// name. During a crash each member points at a valid old or new proof.
fn replace(root: &Path, db: &Connection, ids: &[String], raw: &[u8]) -> Result<()> {
    let directory = library::create_directories(root, Path::new(DIR))?;
    let staging = tempfile::tempdir_in(&directory)?;
    let pack = staging.path().join("batch");
    let expected = encoded(ids, raw)?;
    library::atomic_write(&pack, &expected, false)?;
    let stored = library::read_bounded(&pack, MAX_PACK)?;
    ensure!(stored == expected, "Incomplete proof write");
    let signatures = proof::expand(ids, &stored[1 + ids.len() * 32..])?;
    for (id, sig) in ids.iter().zip(signatures) {
        let dest = path(root, id)?;
        let tmp = staging.path().join(id);
        // A filesystem without hardlinks can still retain independent proofs.
        if fs::hard_link(&pack, &tmp).is_ok() {
            fs::rename(&tmp, &dest)?;
        } else {
            library::atomic_write(
                &dest,
                &encoded(std::slice::from_ref(id), &B64.decode(&sig)?)?,
                true,
            )?;
        }
        record(db, id, &sig)?;
    }
    library::sync_directory(&directory)
}

fn document(root: &Path, db: &Connection, id: &str) -> Result<Document> {
    let data: String = db.query_row("SELECT data FROM posts WHERE id=?", [id], |r| r.get(0))?;
    library::indexed_document(root, db, &serde_json::from_str(&data)?, id)
}

fn members(root: &Path, db: &Connection, cert: &str, public: bool) -> Result<Vec<Document>> {
    let ids=db.prepare("SELECT m.post_id FROM proof_members m JOIN posts p ON p.id=m.post_id
        WHERE m.cert=? AND (?=0 OR (EXISTS(SELECT 1 FROM public_log WHERE post_id=p.id)
        AND NOT EXISTS(SELECT 1 FROM withdrawn_posts WHERE post_id=p.id)
        AND NOT EXISTS(SELECT 1 FROM blocked WHERE author=p.author))) ORDER BY m.position LIMIT 128")?
        .query_map(params![cert,public],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    ids.iter().map(|id| document(root, db, id)).collect()
}

fn combined(docs: &[Document]) -> Result<Vec<u8>> {
    proof::combine(
        &docs
            .iter()
            .map(|p| (p.id.as_str(), p.signature.as_str()))
            .collect::<Vec<_>>(),
    )
}

fn ids(docs: &[Document]) -> Vec<String> {
    docs.iter().map(|p| p.id.clone()).collect()
}

/// Collapse partial batches as more verified posts arrive in successive pages.
pub(crate) fn finish_pending(root: &Path, db: &Connection) -> Result<()> {
    let certs=db.prepare("SELECT DISTINCT cert FROM pending_proofs JOIN proof_members USING(post_id) WHERE total>1")?
        .query_map([],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    for cert in certs {
        let docs = members(root, db, &cert, false)?;
        if docs.len() > 1 {
            replace(root, db, &ids(&docs), &combined(&docs)?)?;
        }
    }
    db.execute("DELETE FROM pending_proofs", [])?;
    Ok(())
}

fn compact(root: &Path, db: &Connection, identity: &Identity, force: bool) -> Result<usize> {
    let author = identity.public_key();
    let candidates=db.prepare("SELECT m.post_id,m.added FROM public_author_log l JOIN proof_members m ON m.post_id=l.post_id
        JOIN revision_nodes n ON n.id=m.post_id WHERE l.author=? AND m.total=1 AND n.status='verified'
        AND EXISTS(SELECT 1 FROM outbox o WHERE o.post_id=m.post_id AND o.destination='mdt')
        AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=m.post_id)
        AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=l.author)
        ORDER BY l.seq LIMIT 128")?.query_map([&author],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)? as u64)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let n = candidates.len();
    if n < 2 || (!force && n < 128 && (n < 8 || now().saturating_sub(candidates[0].1) < WEEK)) {
        return Ok(0);
    }
    let mut batch = Vec::with_capacity(n);
    for (id, _) in candidates {
        let post = document(root, db, &id)?;
        ensure!(
            post.metadata.author == author && !post.is_withdrawal(),
            "Unexpected batch author or format"
        );
        batch.push(id);
    }
    replace(root, db, &batch, &proof::sign_batch(identity, &batch)?)?;
    Ok(n)
}

impl Store {
    /// Local observation only. This time is private and never counts toward
    /// independent timestamp verification or travels with the document.
    pub fn first_seen_at(&self, id: &str) -> Result<Option<u64>> {
        ensure!(valid_id(id), "Invalid post ID");
        let added = self
            .connection()?
            .query_row(
                "SELECT added FROM proof_members WHERE post_id=?",
                [id],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        Ok(added.map(u64::try_from).transpose()?)
    }

    /// Witnesses must never receive private imports, unapproved replicas, or
    /// withdrawn posts. Check the publication grant and file under one lock.
    pub fn approved_public_post(&self, id: &str) -> Result<Document> {
        ensure!(valid_id(id), "Invalid post ID");
        let db = self.connection()?;
        let author = self.identity().public_key();
        let approved: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM public_author_log l
             JOIN outbox o ON o.post_id=l.post_id AND o.destination='mdt'
             JOIN revision_nodes n ON n.id=l.post_id AND n.status='verified'
             WHERE l.post_id=? AND l.author=?
             AND NOT EXISTS(SELECT 1 FROM blocked WHERE author=l.author)
             AND NOT EXISTS(SELECT 1 FROM withdrawn_posts WHERE post_id=l.post_id))",
            params![id, author],
            |row| row.get(0),
        )?;
        ensure!(
            approved,
            "Witnessing requires an approved local public post"
        );
        let post = document(self.root(), &db, id)?;
        ensure!(
            post.metadata.author == author && !post.is_withdrawal(),
            "Invalid public post"
        );
        Ok(post)
    }

    pub fn compact_proofs(&self) -> Result<usize> {
        let mut count = 0;
        loop {
            let n = self.compact_batch(true)?;
            count += n;
            if n < 128 {
                return Ok(count);
            }
        }
    }

    pub(crate) fn compact_batch(&self, force: bool) -> Result<usize> {
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        let n = compact(self.root(), &tx, self.identity(), force)?;
        tx.commit()?;
        Ok(n)
    }

    pub fn proof_head(&self) -> Result<u64> {
        Ok(self.connection()?.query_row(
            "SELECT coalesce(max(seq),0) FROM proof_events",
            [],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }

    pub fn advance_proof_cursor(&self, peer: &str, author: Option<&str>, seq: u64) -> Result<()> {
        ensure!(
            seq <= i64::MAX as u64 && author.is_none_or(valid_id),
            "Invalid proof cursor"
        );
        self.connection()?.execute("INSERT INTO proof_cursors VALUES(?,?,?) ON CONFLICT(peer,author) DO UPDATE SET seq=max(seq,excluded.seq)",params![peer,author.unwrap_or(""),seq as i64])?;
        Ok(())
    }

    pub fn proof_cursor(&self, peer: &str, author: Option<&str>) -> Result<u64> {
        Ok(self
            .connection()?
            .query_row(
                "SELECT seq FROM proof_cursors WHERE peer=? AND author=?",
                params![peer, author.unwrap_or("")],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .unwrap_or(0) as u64)
    }

    pub fn proof_updates(&self, author: Option<&str>, after: u64) -> Result<Vec<ProofUpdate>> {
        ensure!(
            author.is_none_or(valid_id) && after <= i64::MAX as u64,
            "Invalid proof query"
        );
        let db = self.connection()?;
        let events=db.prepare("SELECT e.seq,e.cert FROM proof_events e WHERE e.seq>?1 AND EXISTS(
            SELECT 1 FROM proof_members m JOIN posts p ON p.id=m.post_id JOIN public_log l ON l.post_id=p.id
            WHERE m.cert=e.cert AND (?2 IS NULL OR p.author=?2)
            AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
            AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author))
            ORDER BY e.seq LIMIT 8")?.query_map(params![after as i64,author],|r|Ok((r.get::<_,i64>(0)? as u64,r.get::<_,String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        events
            .into_iter()
            .map(|(seq, cert)| {
                let docs = members(self.root(), &db, &cert, true)?;
                ensure!(
                    docs.iter()
                        .all(|p| author.is_none_or(|a| a == p.metadata.author)),
                    "Wrong proof scope"
                );
                Ok(ProofUpdate {
                    seq,
                    ids: ids(&docs),
                    proof: B64.encode(combined(&docs)?),
                })
            })
            .collect()
    }

    pub fn ingest_proof_updates(
        &self,
        peer: &str,
        author: Option<&str>,
        updates: &[ProofUpdate],
    ) -> Result<()> {
        ensure!(
            updates.len() <= 8 && author.is_none_or(valid_id),
            "Invalid proof updates"
        );
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        let mut previous = 0;
        let mut accepted = Vec::new();
        let mut seen = BTreeSet::new();
        for update in updates {
            ensure!(
                update.seq > previous
                    && update.seq <= i64::MAX as u64
                    && update.proof.len() <= 8192,
                "Invalid proof update"
            );
            previous = update.seq;
            let raw = B64.decode(&update.proof)?;
            let signer = proof::author(&raw)?;
            ensure!(
                author.is_none_or(|a| a == signer),
                "Unexpected proof author"
            );
            let proofs = proof::expand(&update.ids, &raw)?;
            let (cert, _, total) = proof::position(&proofs[0])?;
            ensure!(total > 1, "Expected an archive proof");
            let mut local = vec![];
            for (id, sig) in update.ids.iter().zip(&proofs) {
                let eligible: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM public_log l JOIN proof_members m USING(post_id)
                    JOIN posts p ON p.id=l.post_id WHERE l.post_id=? AND m.total=1 AND p.author=?
                    AND NOT EXISTS(SELECT 1 FROM blocked WHERE author=p.author)
                    AND NOT EXISTS(SELECT 1 FROM withdrawn_posts WHERE post_id=p.id))",
                    params![id, signer],
                    |r| r.get(0),
                )?;
                if eligible && seen.insert(id.clone()) {
                    ensure!(
                        document(self.root(), &tx, id)?.metadata.author == signer,
                        "Mismatched author"
                    );
                    local.push((id.as_str(), sig.as_str()));
                }
            }
            if !local.is_empty() {
                // A peer may already hold the rest of this batch from a fresh page.
                let existing = members(self.root(), &tx, &cert, true)?;
                local.extend(
                    existing
                        .iter()
                        .map(|p| (p.id.as_str(), p.signature.as_str())),
                );
                local.sort_by_cached_key(|(_, sig)| {
                    proof::position(sig)
                        .map(|(_, pos, _)| pos)
                        .unwrap_or(usize::MAX)
                });
                accepted.push((
                    local
                        .iter()
                        .map(|(id, _)| id.to_string())
                        .collect::<Vec<_>>(),
                    proof::combine(&local)?,
                ));
            }
        }
        for (batch, proof) in accepted {
            replace(self.root(), &tx, &batch, &proof)?;
        }
        if previous > 0 {
            tx.execute("INSERT INTO proof_cursors VALUES(?,?,?) ON CONFLICT(peer,author) DO UPDATE SET seq=max(seq,excluded.seq)",params![peer,author.unwrap_or(""),previous as i64])?;
        }
        tx.commit()?;
        Ok(())
    }
}
