//! Withdrawals are retained signed records. Suppression is a disposable projection;
//! neither accepting nor creating a withdrawal deletes content or media.
use crate::{Document, Store};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};

pub fn root_withdrawn(db: &Connection, author: &str, root: &str) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM revision_nodes WHERE root=? AND author=? AND status='withdrawal')", params![root, author], |r| r.get(0))?)
}

pub fn contains(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM withdrawn_posts WHERE post_id=?)",
        [id],
        |r| r.get(0),
    )?)
}

impl Store {
    pub fn is_withdrawn(&self, id: &str) -> Result<bool> {
        let db = self.connection()?;
        contains(&db, id)
    }

    /// Also covers verified remote records that have not been retained locally.
    pub fn document_withdrawn(&self, record: &Document) -> Result<bool> {
        let db = self.connection()?;
        Ok(!record.is_withdrawal()
            && root_withdrawn(&db, &record.metadata.author, record.root_id())?)
    }

    /// Root-scoped idempotency: repeating the same explanation returns the first
    /// retained withdrawal. A different explanation requires a new public post.
    pub fn withdraw(&self, id: &str, reason: String) -> Result<(Document, bool)> {
        let target = self.get(id)?.context("Post not found")?;
        ensure!(!target.is_withdrawal(), "A withdrawal cannot be withdrawn");
        ensure!(
            target.metadata.author == self.identity().public_key(),
            "Only the author can withdraw this post"
        );
        let author = &target.metadata.author;
        let root = target.root_id();
        let name = self.name()?;
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        let existing: Option<String> = tx.query_row("SELECT p.data FROM revision_nodes n JOIN posts p ON p.id=n.id WHERE n.root=? AND n.author=? AND n.status='withdrawal' ORDER BY n.id LIMIT 1", params![root, author], |r| r.get(0)).optional()?;
        let public: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM revision_nodes n JOIN public_log l ON l.post_id=n.id WHERE n.root=? AND n.author=?)", params![root, author], |r| r.get(0))?;
        let replayed = existing.is_some();
        let withdrawal = if let Some(raw) = existing {
            let cached: Document = serde_json::from_str(&raw)?;
            let record = crate::library::indexed_document(self.root(), &tx, &cached, &cached.id)?;
            ensure!(
                record.body == reason,
                "This post is already withdrawn with a different explanation"
            );
            record
        } else {
            Document::create_withdrawal(self.identity(), &name, root, reason)?
        };
        Self::insert(&tx, &withdrawal, public)?;
        if public {
            tx.execute(
                "INSERT OR IGNORE INTO outbox VALUES(?,'mdt','available',NULL)",
                [&withdrawal.id],
            )?;
        }
        self.finish(tx)?;
        Ok((withdrawal, replayed))
    }
}
