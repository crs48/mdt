//! Disposable indexes of signed ancestry. Arrival order and folder names confer no authority.
use crate::{Document, Store, library};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::{BTreeSet, VecDeque};

/// Requires a `posts` table/view exposing verified `id,data` records. Derived only.
pub fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS revision_nodes(id TEXT PRIMARY KEY,root TEXT NOT NULL,author TEXT NOT NULL,status TEXT NOT NULL,reason TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS revision_roots ON revision_nodes(root,author,id);
        CREATE TABLE IF NOT EXISTS revision_edges(child TEXT NOT NULL,parent TEXT NOT NULL,PRIMARY KEY(child,parent));
        CREATE INDEX IF NOT EXISTS revision_parents ON revision_edges(parent,child);
        CREATE TABLE IF NOT EXISTS revision_dependencies(child TEXT NOT NULL,parent TEXT NOT NULL,PRIMARY KEY(child,parent));
        CREATE INDEX IF NOT EXISTS revision_dependents ON revision_dependencies(parent,child);
        CREATE INDEX IF NOT EXISTS withdrawal_roots ON revision_nodes(root,author,id) WHERE status='withdrawal';
        CREATE VIEW IF NOT EXISTS withdrawn_posts AS
            SELECT n.id AS post_id,w.id AS withdrawal_id FROM revision_nodes n
            JOIN revision_nodes w ON w.root=n.root AND w.author=n.author
            WHERE w.status='withdrawal' AND n.status<>'withdrawal';")?;
    let raw = db
        .prepare("SELECT data FROM posts WHERE id NOT IN (SELECT id FROM revision_nodes)")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for raw in raw {
        index(db, &serde_json::from_str(&raw)?)?;
    }
    Ok(())
}

fn cached(db: &Connection, id: &str) -> Result<Option<Document>> {
    let raw: Option<String> = db
        .query_row("SELECT data FROM posts WHERE id=?", [id], |r| r.get(0))
        .optional()?;
    raw.map(|raw| Ok(serde_json::from_str(&raw)?)).transpose()
}

fn classify(db: &Connection, post: &Document) -> Result<(&'static str, &'static str)> {
    if post.is_withdrawal() {
        return Ok(("withdrawal", ""));
    }
    let Some(revision) = &post.metadata.revision else {
        return Ok(("verified", ""));
    };
    let Some(root) = cached(db, &revision.root)? else {
        return Ok(("pending", "Original post is missing"));
    };
    if root.is_collaborative() {
        return Ok(("invalid", "Published collaborations are immutable"));
    }
    if root.is_withdrawal()
        || root.metadata.revision.is_some()
        || root.metadata.author != post.metadata.author
    {
        return Ok((
            "invalid",
            "Original post has a different author or is itself a revision",
        ));
    }
    if root.metadata.reply_to != post.metadata.reply_to
        || root.metadata.source != post.metadata.source
    {
        return Ok((
            "invalid",
            "Revision changes the original reply or import provenance",
        ));
    }
    let mut pending = false;
    for id in &revision.parents {
        let node: Option<(String, String, String)> = db
            .query_row(
                "SELECT root,author,status FROM revision_nodes WHERE id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((parent_root, author, status)) = node else {
            pending = true;
            continue;
        };
        if parent_root != revision.root
            || author != post.metadata.author
            || matches!(status.as_str(), "invalid" | "withdrawal")
        {
            return Ok((
                "invalid",
                "Parent ancestry does not belong to this author and original post",
            ));
        }
        pending |= status != "verified";
    }
    Ok(if pending {
        ("pending", "Parent ancestry is incomplete")
    } else {
        ("verified", "")
    })
}

/// Call inside the same transaction that retains the already-verified document.
pub fn index(db: &Connection, post: &Document) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO revision_nodes VALUES(?,?,?,'new','')",
        params![post.id, post.root_id(), post.metadata.author],
    )?;
    if let Some(revision) = &post.metadata.revision {
        for parent in &revision.parents {
            db.execute(
                "INSERT OR IGNORE INTO revision_edges VALUES(?,?)",
                params![post.id, parent],
            )?;
        }
        for dependency in revision
            .parents
            .iter()
            .chain(std::iter::once(&revision.root))
        {
            db.execute(
                "INSERT OR IGNORE INTO revision_dependencies VALUES(?,?)",
                params![post.id, dependency],
            )?;
        }
    }
    let mut queue = VecDeque::from([post.id.clone()]);
    let mut queued = BTreeSet::from([post.id.clone()]);
    while let Some(id) = queue.pop_front() {
        queued.remove(&id);
        let document = cached(db, &id)?.context("Revision index refers to a missing document")?;
        let (status, reason) = classify(db, &document)?;
        let changed = db.execute(
            "UPDATE revision_nodes SET status=?,reason=? WHERE id=? AND (status<>? OR reason<>?)",
            params![status, reason, id, status, reason],
        )?;
        if changed > 0 {
            let children = db
                .prepare_cached("SELECT child FROM revision_dependencies WHERE parent=?")?
                .query_map([&id], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for child in children {
                if queued.insert(child.clone()) {
                    queue.push_back(child);
                }
            }
        }
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Version {
    pub id: String,
    pub created_at: u64,
    pub parents: Vec<String>,
    pub status: String,
    pub reason: String,
    pub public: bool,
}
#[derive(Serialize)]
pub struct History {
    pub root: String,
    pub author: String,
    pub heads: Vec<String>,
    pub heads_truncated: bool,
    pub versions: Vec<Version>,
    pub next: Option<String>,
    pub withdrawn: bool,
    pub withdrawals: Vec<String>,
    pub withdrawals_truncated: bool,
}

pub(crate) fn history(
    db: &Connection,
    post: &Document,
    include_private: bool,
    after: Option<&str>,
) -> Result<History> {
    ensure!(
        after.is_none_or(crate::document::valid_id),
        "Invalid history cursor"
    );
    let root = post.root_id();
    let author = &post.metadata.author;
    let mut withdrawals = db.prepare("SELECT id FROM revision_nodes WHERE root=?1 AND author=?2 AND status='withdrawal' AND (?3 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=id)) ORDER BY id LIMIT 101")?
        .query_map(params![root, author, include_private], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let withdrawals_truncated = withdrawals.len() > 100;
    withdrawals.truncate(100);
    let withdrawn = crate::withdrawals::root_withdrawn(db, author, root)?;
    let mut heads = db
        .prepare(
            "SELECT n.id FROM revision_nodes n
        WHERE n.root=?1 AND n.author=?2 AND n.status='verified'
        AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=n.id)
        AND (?3 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=n.id))
        AND NOT EXISTS(SELECT 1 FROM revision_edges e JOIN revision_nodes child ON child.id=e.child
            WHERE e.parent=n.id AND child.status='verified'
            AND (?3 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=child.id)))
        ORDER BY n.id LIMIT 101",
        )?
        .query_map(params![root, author, include_private], |r| {
            r.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let heads_truncated = heads.len() > 100;
    heads.truncate(100);
    let rows = db.prepare("SELECT p.data,n.status,n.reason,EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id)
        FROM revision_nodes n JOIN posts p ON p.id=n.id WHERE n.root=?1 AND n.author=?2 AND n.id>?3 AND n.status<>'withdrawal'
        AND (?4 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id)) ORDER BY n.id LIMIT 51")?
        .query_map(params![root,author,after.unwrap_or(""),include_private], |r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,bool>(3)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let more = rows.len() > 50;
    let versions = rows
        .into_iter()
        .take(50)
        .map(|(raw, status, reason, public)| {
            let post: Document = serde_json::from_str(&raw)?;
            Ok(Version {
                id: post.id,
                created_at: post.metadata.created_at,
                parents: post.metadata.revision.map_or_else(Vec::new, |r| r.parents),
                status,
                reason,
                public,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let next = if more {
        versions.last().map(|v| v.id.clone())
    } else {
        None
    };
    Ok(History {
        root: root.into(),
        author: author.clone(),
        heads,
        heads_truncated,
        versions,
        next,
        withdrawn,
        withdrawals,
        withdrawals_truncated,
    })
}

impl Store {
    pub fn revision_history(&self, id: &str, after: Option<&str>) -> Result<History> {
        let post = self.get(id)?.context("Post not found")?;
        let db = self.connection()?;
        history(&db, &post, true, after)
    }

    /// Full immutable snapshot. Private ancestors keep the revision private.
    pub fn revise(
        &self,
        parents: Vec<String>,
        body: String,
        attachments: Vec<crate::Attachment>,
        request: Option<(&str, &str)>,
    ) -> Result<Document> {
        self.revise_interactive(parents, body, attachments, request, None)
    }

    pub fn revise_interactive(
        &self,
        parents: Vec<String>,
        body: String,
        attachments: Vec<crate::Attachment>,
        request: Option<(&str, &str)>,
        interaction: Option<crate::questions::Interaction>,
    ) -> Result<Document> {
        self.revise_visibility(parents, body, attachments, request, true, interaction)
    }

    /// Imported updates stay private even when an earlier version was shared.
    pub fn revise_locally(
        &self,
        parents: Vec<String>,
        body: String,
        attachments: Vec<crate::Attachment>,
    ) -> Result<Document> {
        self.revise_visibility(parents, body, attachments, None, false, None)
    }

    fn revise_visibility(
        &self,
        mut parents: Vec<String>,
        body: String,
        attachments: Vec<crate::Attachment>,
        request: Option<(&str, &str)>,
        allow_public: bool,
        interaction: Option<crate::questions::Interaction>,
    ) -> Result<Document> {
        parents.sort();
        ensure!(
            (1..=8).contains(&parents.len()) && parents.windows(2).all(|p| p[0] < p[1]),
            "Choose one to eight distinct parent versions"
        );
        if let Some((key, fingerprint)) = request
            && let Some(post) = self.published_request(key, fingerprint)?
        {
            return Ok(post);
        }
        let first = self.get(&parents[0])?.context("Parent post not found")?;
        let original = self
            .get(first.root_id())?
            .context("Original post not found")?;
        let body = match crate::circles::Audience::read(&original.body) {
            Some(_) if !body.starts_with(crate::circles::PREFIX) => {
                // Preserve optional audience fields this reader does not understand.
                let directive = original.body.lines().next().unwrap_or_default();
                let raw = directive
                    .trim_end_matches('\r')
                    .strip_prefix(crate::circles::PREFIX)
                    .and_then(|line| line.strip_suffix(" -->"))
                    .context("Invalid audience directive")?;
                let mut fields: serde_json::Map<String, serde_json::Value> =
                    serde_json::from_str(raw)?;
                if fields.remove("label").is_some() {
                    let json = serde_json::to_string(&fields)?
                        .replace('<', "\\u003c")
                        .replace('>', "\\u003e");
                    format!("{}{json} -->\n\n{body}", crate::circles::PREFIX)
                } else {
                    format!("{directive}\n\n{body}")
                }
            }
            expected => {
                ensure!(
                    crate::circles::Audience::read(&body) == expected,
                    "A revision cannot change its circle"
                );
                body
            }
        };
        let post = Document::create_interactive_revision(
            self.identity(),
            &self.name()?,
            crate::draft::embed_attachments(body, &attachments),
            &original,
            parents,
            attachments,
            interaction,
        )?;
        for attachment in &post.metadata.attachments {
            ensure!(
                self.blobs().available(attachment),
                "Attachment is not available locally"
            );
        }
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        ensure!(
            !crate::withdrawals::root_withdrawn(&tx, &original.metadata.author, &original.id)?,
            "This post has been withdrawn; publish a new original instead"
        );
        // Recheck idempotency under the writer lock.
        if let Some((key, fingerprint)) = request
            && let Some(post) = Self::request_in(self.root(), &tx, key, fingerprint)?
        {
            return Ok(post);
        }
        let (status, reason) = classify(&tx, &post)?;
        ensure!(
            status == "verified",
            "Cannot revise incomplete or invalid ancestry: {reason}"
        );
        // Check source files, not merely cache metadata, before signing an authorized edit.
        let mut public = allow_public;
        for id in post
            .metadata
            .revision
            .as_ref()
            .unwrap()
            .parents
            .iter()
            .chain(std::iter::once(&original.id))
        {
            let parent = cached(&tx, id)?.context("Parent post not found")?;
            library::indexed_document(self.root(), &tx, &parent, id)?;
            public &= tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM public_log WHERE post_id=?)",
                [id],
                |r| r.get::<_, bool>(0),
            )?;
        }
        Self::insert(&tx, &post)?;
        if let Some((key, fingerprint)) = request {
            tx.execute(
                "INSERT INTO publish_requests VALUES(?,?,?)",
                params![key, fingerprint, post.id],
            )?;
        }
        if public {
            self.publish_local(&tx, &post)?;
        }
        self.finish(tx)?;
        drop(db);
        if public {
            let _ = self.compact_batch(false);
        }
        Ok(post)
    }
}
