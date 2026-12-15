//! Read-only, paginated access for AI clients. Never opens identity or token files.
use crate::{Attachment, Document, FeedCursor, Source, document::MAX_FILE, questions::Interaction};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod agent;
pub use agent::agent_tools;

// The same visibility rule applies to every node of a thread and both ends
// of an exchange. A private edit must not hide its public parent from a
// public-only reader. Parameter ?1 is always the host-controlled data scope.
const VISIBLE: &str = "visible AS NOT MATERIALIZED (
    SELECT p.* FROM posts p
    WHERE (?1 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id))
      AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author)
      AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
      AND EXISTS(SELECT 1 FROM revision_nodes n WHERE n.id=p.id AND n.status='verified')
      AND NOT EXISTS(
        SELECT 1 FROM revision_edges e JOIN revision_nodes n ON n.id=e.child
        WHERE e.parent=p.id AND n.status='verified'
          AND (?1 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=n.id)))
)";

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    #[serde(default)]
    pub text: String,
    pub cursor: Option<FeedCursor>,
    pub author: Option<String>,
    pub limit: Option<usize>,
}
#[derive(Debug, Serialize)]
pub struct Entry {
    pub id: String,
    pub author: String,
    pub name: String,
    pub created_at: u64,
    pub body: String,
    pub body_truncated: bool,
    pub reply_to: Option<String>,
    pub interaction: Option<Interaction>,
    pub source: Option<Source>,
    pub attachments: Vec<Attachment>,
    pub revision: Option<crate::document::Revision>,
    pub public: bool,
}
#[derive(Serialize)]
pub struct Page {
    pub posts: Vec<Entry>,
    pub next: Option<FeedCursor>,
}
#[derive(Serialize)]
pub struct Stats {
    pub posts: u64,
    pub authors: u64,
    pub attachments: u64,
    pub includes_private: bool,
}

pub struct Catalog(Connection, PathBuf);
impl Catalog {
    pub fn open(root: &Path) -> Result<Self> {
        crate::journal::check_profile_format(root)?;
        let db = Connection::open_with_flags(
            root.join("mdt.sqlite"),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.busy_timeout(std::time::Duration::from_secs(2))?;
        db.execute_batch("PRAGMA query_only=ON;")?;
        Ok(Self(db, root.into()))
    }
    pub fn search(&self, query: Query, include_private: bool) -> Result<Page> {
        self.search_range(query, include_private, 0, i64::MAX)
    }
    fn search_range(
        &self,
        query: Query,
        include_private: bool,
        since: i64,
        before: i64,
    ) -> Result<Page> {
        ensure!(query.text.len() <= 512, "Search is limited to 512 bytes");
        ensure!(
            query
                .author
                .as_ref()
                .is_none_or(|id| crate::document::valid_id(id)),
            "Invalid author key"
        );
        let cursor = query.cursor.unwrap_or(FeedCursor {
            created_at: 9_007_199_254_740_991,
            id: "~".into(),
        });
        let limit = query.limit.unwrap_or(20).clamp(1, 50);
        let text = query
            .text
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let mut stmt = self.0.prepare(&format!(
            "WITH {VISIBLE}
             SELECT data, EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id) FROM visible p
             WHERE (created,id)<(?2,?3) AND (?4 IS NULL OR p.author=?4)
             AND (?5='' OR json_extract(data,'$.body') LIKE '%'||?5||'%' ESCAPE '\\')
             AND p.created>=?6 AND p.created<?7
             ORDER BY created DESC,id DESC LIMIT ?8"
        ))?;
        let mut rows = stmt.query(params![
            include_private,
            cursor.created_at.min(i64::MAX as u64) as i64,
            cursor.id,
            query.author,
            text,
            since,
            before,
            (limit + 1) as i64
        ])?;
        // Bound the projected JSON, including attachments and interaction
        // metadata, while leaving room for the agent envelope and cursor.
        let mut posts = Vec::new();
        let mut bytes = 0;
        let mut more = false;
        while let Some(row) = rows.next()? {
            if posts.len() == limit {
                more = true;
                break;
            }
            let post = serde_json::from_str(row.get_ref(0)?.as_str()?)?;
            let item = entry(post, row.get(1)?, 4000);
            let size = serde_json::to_vec(&item)?.len();
            ensure!(size <= MAX_FILE, "Oversized catalog entry");
            if bytes + size > MAX_FILE {
                more = true;
                break;
            }
            bytes += size;
            posts.push(item);
        }
        let next = posts.last().filter(|_| more).map(|p| FeedCursor {
            created_at: p.created_at,
            id: p.id.clone(),
        });
        Ok(Page { posts, next })
    }
    pub fn read(&self, id: &str, include_private: bool) -> Result<Option<Entry>> {
        ensure!(crate::document::valid_id(id), "Invalid post ID");
        // Explicit CLI archive reads use document(). Model access to imported
        // history never authorizes reading a withdrawn post.
        let raw = self
            .0
            .query_row(
                "SELECT data, EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id)
             FROM posts p WHERE p.id=?1
              AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
              AND EXISTS(SELECT 1 FROM revision_nodes n WHERE n.id=p.id AND n.status='verified')
              AND (?2 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id))
              AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author)",
                params![id, include_private],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)),
            )
            .optional()?;
        raw.map(|(raw, public)| {
            Ok(entry(
                crate::library::indexed_document(
                    &self.1,
                    &self.0,
                    &serde_json::from_str(&raw)?,
                    id,
                )?,
                public,
                crate::document::MAX_IMPORT_BODY,
            ))
        })
        .transpose()
    }
    pub fn document(&self, id: &str, include_private: bool) -> Result<Option<Document>> {
        ensure!(crate::document::valid_id(id), "Invalid post ID");
        let raw:Option<String>=self.0.query_row("SELECT data FROM posts p WHERE p.id=?1 AND (?2 OR NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)) AND (?2 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id)) AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author)",params![id,include_private],|r|r.get(0)).optional()?;
        raw.map(|raw| {
            crate::library::indexed_document(&self.1, &self.0, &serde_json::from_str(&raw)?, id)
        })
        .transpose()
    }
    /// Recheck public visibility of an already verified immutable document
    /// without reading its body or re-verifying its signature on every poll.
    pub fn is_public(&self, id: &str) -> Result<bool> {
        Ok(self
            .0
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM public_log l JOIN posts p ON p.id=l.post_id
             WHERE l.post_id=?1
             AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
             AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author))",
            )?
            .query_row([id], |row| row.get(0))?)
    }

    /// One currently public post referencing this blob and whether there are
    /// other possible sources. A hash alone cannot identify a unique author.
    pub fn public_media_source(&self, hash: &str) -> Result<Option<(String, bool)>> {
        let mut lookup = self.0.prepare_cached(
            "SELECT p.id FROM attachments a JOIN public_log l ON l.post_id=a.post_id
             JOIN posts p ON p.id=a.post_id WHERE a.hash=?1
             AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
             AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author) LIMIT 2",
        )?;
        let mut rows = lookup.query([hash])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let first = row.get(0)?;
        Ok(Some((first, rows.next()?.is_some())))
    }

    /// Model-facing counts use exactly the same visible heads as search.
    pub fn agent_stats(&self, include_private: bool) -> Result<Stats> {
        self.count(&format!("WITH {VISIBLE}"), include_private)
    }
    /// Archive statistics include historical versions.
    pub fn stats(&self, include_private: bool) -> Result<Stats> {
        self.count(
            "WITH visible AS (SELECT p.* FROM posts p
             WHERE (?1 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id))
               AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author))",
            include_private,
        )
    }
    fn count(&self, scope: &str, include_private: bool) -> Result<Stats> {
        Ok(self.0.query_row(
            &format!(
                "{scope} SELECT count(*), count(DISTINCT author),
              coalesce(sum(json_array_length(data,'$.metadata.attachments')),0) FROM visible"
            ),
            [include_private],
            |row| {
                Ok(Stats {
                    posts: row.get::<_, i64>(0)? as u64,
                    authors: row.get::<_, i64>(1)? as u64,
                    attachments: row.get::<_, i64>(2)? as u64,
                    includes_private: include_private,
                })
            },
        )?)
    }
    pub fn history(
        &self,
        id: &str,
        include_private: bool,
        after: Option<&str>,
    ) -> Result<crate::revisions::History> {
        let post = self
            .document(id, include_private)?
            .ok_or_else(|| anyhow::anyhow!("Post not found"))?;
        crate::revisions::history(&self.0, &post, include_private, after)
    }
}
fn entry(post: Document, public: bool, max_body: usize) -> Entry {
    let mut length = post.body.len().min(max_body);
    while !post.body.is_char_boundary(length) {
        length -= 1;
    }
    Entry {
        id: post.id,
        author: post.metadata.author,
        name: post.metadata.name,
        created_at: post.metadata.created_at,
        body: post.body[..length].into(),
        body_truncated: length < post.body.len(),
        reply_to: post.metadata.reply_to,
        interaction: post.metadata.interaction,
        source: post.metadata.source,
        attachments: post.metadata.attachments,
        revision: post.metadata.revision,
        public,
    }
}
