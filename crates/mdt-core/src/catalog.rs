//! Read-only, paginated access for AI clients. Never opens identity or token files.
use crate::{Attachment, Document, FeedCursor, Source};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
        let db = Connection::open_with_flags(
            root.join("mdt.sqlite"),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.busy_timeout(std::time::Duration::from_secs(2))?;
        db.execute_batch("PRAGMA query_only=ON;")?;
        Ok(Self(db, root.into()))
    }
    pub fn search(&self, query: Query, include_private: bool) -> Result<Page> {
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
        let mut stmt = self.0.prepare("SELECT data, EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id) FROM posts p
            WHERE (created,id)<(?1,?2) AND (?3 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id))
            AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author)
            AND (?4 IS NULL OR p.author=?4)
            AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
            AND EXISTS(SELECT 1 FROM revision_nodes n WHERE n.id=p.id AND n.status='verified')
            AND NOT EXISTS(SELECT 1 FROM revision_edges e JOIN revision_nodes n ON n.id=e.child WHERE e.parent=p.id AND n.status='verified' AND (?3 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=n.id)))
            AND (?5='' OR json_extract(data,'$.body') LIKE '%'||?5||'%' ESCAPE '\\')
            ORDER BY created DESC,id DESC LIMIT ?6")?;
        let rows = stmt
            .query_map(
                params![
                    cursor.created_at.min(i64::MAX as u64) as i64,
                    cursor.id,
                    include_private,
                    query.author,
                    text,
                    (limit + 1) as i64
                ],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)),
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let more = rows.len() > limit;
        let posts = rows
            .into_iter()
            .take(limit)
            .map(|(raw, public)| {
                let post: Document = serde_json::from_str(&raw)?;
                Ok(entry(post, public, 4000))
            })
            .collect::<Result<Vec<_>>>()?;
        let next = more
            .then(|| {
                posts.last().map(|p| FeedCursor {
                    created_at: p.created_at,
                    id: p.id.clone(),
                })
            })
            .flatten();
        Ok(Page { posts, next })
    }
    pub fn read(&self, id: &str, include_private: bool) -> Result<Option<Entry>> {
        ensure!(crate::document::valid_id(id), "Invalid post ID");
        let raw = self.0.query_row("SELECT data, EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id) FROM posts p WHERE p.id=?1 AND (?2 OR NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id))
            AND (?2 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id))
            AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author)", params![id,include_private], |r| Ok((r.get::<_,String>(0)?,r.get::<_,bool>(1)?))).optional()?;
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
    pub fn stats(&self, include_private: bool) -> Result<Stats> {
        let (posts,authors,attachments): (i64,i64,i64) = self.0.query_row("SELECT count(*),count(DISTINCT author),coalesce(sum(json_array_length(json_extract(data,'$.metadata.attachments'))),0) FROM posts p
            WHERE (?1 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id)) AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author)", [include_private], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        Ok(Stats {
            posts: posts as u64,
            authors: authors as u64,
            attachments: attachments as u64,
            includes_private: include_private,
        })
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
        source: post.metadata.source,
        attachments: post.metadata.attachments,
        revision: post.metadata.revision,
        public,
    }
}
