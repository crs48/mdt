//! Social links are signed Markdown. No new wire format or mutable peer state.
use crate::{Attachment, Document, Store, document::valid_id};
use anyhow::{Result, ensure};
use rusqlite::params;
use sha2::{Digest, Sha256};

impl Store {
    /// Commit a chain in one transaction. Replay uses the same ordered request keys.
    pub fn publish_chain(
        &self,
        parts: Vec<String>,
        parent: Option<String>,
        files: Vec<Vec<Attachment>>,
        key: &str,
    ) -> Result<Vec<Document>> {
        self.publish_chain_with_ai(parts, parent, files, key, vec![])
    }

    /// The writing assistant edits only the first post of a chain.
    pub fn publish_chain_with_ai(
        &self,
        parts: Vec<String>,
        parent: Option<String>,
        files: Vec<Vec<Attachment>>,
        key: &str,
        ai: Vec<crate::AiCredit>,
    ) -> Result<Vec<Document>> {
        ensure!((1..=25).contains(&parts.len()), "Choose 1–25 posts");
        ensure!(
            key.len() <= 100 && !key.is_empty() && !key.chars().any(char::is_control),
            "Invalid request key"
        );
        ensure!(
            files.is_empty() || files.len() == parts.len(),
            "Every attachment group must match a thread post"
        );
        let fingerprint = hex::encode(Sha256::digest(if ai.is_empty() {
            serde_json::to_vec(&(&parts, &parent, &files))?
        } else {
            serde_json::to_vec(&(&parts, &parent, &files, &ai))?
        }));
        let name = self.name()?;
        self.write(|db| {
            let clear_draft = parent.is_none()
                && !parts[0].starts_with("[Quote](mdt://post/")
                && (parts.len() > 1 || parts[0].starts_with("<!--mdt-display:{\"credits\":"));
            let mut inserted = false;
            let mut chain = Vec::new();
            let mut reply = parent.clone();
            for (i, body) in parts.into_iter().enumerate() {
                let request = format!("chain:{key}:{i}");
                let post = if let Some(saved) =
                    Self::request_in(self.root(), db, &request, &fingerprint)?
                {
                    saved
                } else {
                    let attachments = files.get(i).cloned().unwrap_or_default();
                    ensure!(
                        !body.trim().is_empty() || !attachments.is_empty(),
                        "Empty post in thread"
                    );
                    for a in &attachments {
                        ensure!(self.blobs().available(a), "Attachment unavailable");
                    }
                    let post = Document::create_at(
                        self.identity(),
                        &name,
                        crate::draft::embed_attachments(body, &attachments),
                        reply,
                        None,
                        attachments,
                        crate::now(),
                        if i == 0 { ai.clone() } else { vec![] },
                        None,
                    )?;
                    Self::insert(db, &post, true)?;
                    inserted = true;
                    db.execute(
                        "INSERT INTO publish_requests VALUES(?,?,?)",
                        params![request, fingerprint, post.id],
                    )?;
                    db.execute(
                        "INSERT INTO outbox VALUES(?,'mdt','available',NULL)",
                        [&post.id],
                    )?;
                    post
                };
                reply = Some(post.id.clone());
                chain.push(post);
            }
            if inserted && clear_draft {
                db.execute("DELETE FROM settings WHERE key='draft'", [])?;
            }
            Ok(chain)
        })
    }

    /// Resolve exact visible posts and, when inspecting one, its replies and citations.
    pub fn conversation(&self, ids: &[String], related: bool) -> Result<Vec<Document>> {
        ensure!(
            ids.len() <= 100 && ids.iter().all(|id| valid_id(id)),
            "Invalid post references"
        );
        ensure!(!related || ids.len() == 1, "Inspect one post at a time");
        let db = self.connection()?;
        let visible = crate::store::VISIBLE;
        let sql = if related {
            // Include the visible ancestor path and replies across authors and feed pages.
            // Keep the existing fetch budget and stop at inaccessible parents.
            format!(
                "WITH RECURSIVE ancestors(id,parent) AS (
                SELECT p.id,json_extract(p.data,'$.metadata.reply_to') FROM posts p WHERE p.id=?1 AND {visible}
                UNION SELECT p.id,json_extract(p.data,'$.metadata.reply_to') FROM ancestors a JOIN posts p ON p.id=a.parent
                WHERE {visible} LIMIT 100
            ), chain(id,author) AS (
                SELECT p.id,p.author FROM posts p WHERE p.id=?1 AND {visible}
                UNION SELECT p.id,p.author FROM chain c JOIN posts p
                ON json_extract(p.data,'$.metadata.reply_to')=c.id
                WHERE {visible} LIMIT 125
            )
            SELECT p.data FROM posts p WHERE (
                p.id IN (SELECT id FROM chain)
                OR p.id IN (SELECT id FROM ancestors)
                OR json_extract(p.data,'$.body')='[Bookmark](mdt://post/'||?1||')'
                OR substr(json_extract(p.data,'$.body'),1,85)='[Repost](mdt://post/'||?1||')'
                OR substr(json_extract(p.data,'$.body'),1,84)='[Quote](mdt://post/'||?1||')'
                OR substr(json_extract(p.data,'$.body'),1,85) IN (
                  SELECT '[Like](mdt://post/'||id||'/'||substr(author,1,2) FROM chain WHERE id=?1
                )
            ) AND {visible}
            ORDER BY p.id IN (SELECT id FROM ancestors) DESC,p.id IN (SELECT id FROM chain) DESC,p.created DESC,p.id DESC LIMIT 125"
            )
        } else {
            format!(
                "SELECT p.data FROM posts p WHERE p.id IN (SELECT value FROM json_each(?1)) AND {visible}"
            )
        };
        let arg = if related {
            ids[0].clone()
        } else {
            serde_json::to_string(ids)?
        };
        let mut query = db.prepare(&sql)?;
        let rows = query.query_map([arg], |row| row.get::<_, String>(0))?;
        rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
    }

    /// Recent third-party events addressing one of our visible posts.
    pub fn activity(&self) -> Result<Vec<Document>> {
        let db = self.connection()?;
        let visible = crate::store::VISIBLE;
        let sql=format!("WITH mine AS (SELECT p.id,coalesce(json_extract(p.data,'$.metadata.revision.root'),p.id) AS root FROM posts p WHERE p.author=?1 AND {visible})
            SELECT p.data FROM posts p JOIN public_log l ON l.post_id=p.id
            WHERE p.author<>?1 AND {visible} AND (
              json_extract(p.data,'$.metadata.reply_to') IN (SELECT id FROM mine)
              OR json_extract(p.data,'$.body') IN (SELECT '[Bookmark](mdt://post/'||id||')' FROM mine)
              OR substr(json_extract(p.data,'$.body'),1,85) IN (SELECT '[Repost](mdt://post/'||id||')' FROM mine)
              OR substr(json_extract(p.data,'$.body'),1,84) IN (SELECT '[Quote](mdt://post/'||id||')' FROM mine)
              OR (substr(json_extract(p.data,'$.body'),1,85) IN (SELECT '[Like](mdt://post/'||id||'/'||substr(?1,1,2) FROM mine) AND json_extract(p.data,'$.body') IN (SELECT '[Like](mdt://post/'||id||'/'||?1||'/'||root||')' FROM mine))
            ) ORDER BY p.created DESC,p.id DESC LIMIT 100");
        let mut stmt = db.prepare(&sql)?;
        let rows = stmt.query_map([self.identity().public_key()], |r| r.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    pub fn reactions(
        &self,
        ids: &[String],
    ) -> Result<std::collections::HashMap<String, ReactionCounts>> {
        ensure!(
            ids.len() <= 100 && ids.iter().all(|id| valid_id(id)),
            "Invalid reaction targets"
        );
        let db = self.connection()?;
        let mut result = std::collections::HashMap::new();
        let me = self.identity().public_key();
        for id in ids {
            if let Some(target) = visible_post(&db, id)? {
                let replies=db.prepare_cached(&format!(
                    "SELECT count(*) FROM posts p WHERE json_extract(p.data,'$.metadata.reply_to')=? AND {}",
                    crate::store::VISIBLE
                ))?.query_row([id],|r|r.get(0))?;
                let mut stats = ReactionCounts {
                    replies,
                    ..Default::default()
                };
                for kind in [Reaction::Like, Reaction::Repost, Reaction::Bookmark] {
                    let records = active(&db, &target, kind)?;
                    let authors = records
                        .iter()
                        .map(|(author, _)| author)
                        .collect::<std::collections::HashSet<_>>();
                    match kind {
                        Reaction::Like => {
                            stats.likes = authors.len();
                            stats.liked = authors.contains(&me);
                        }
                        Reaction::Bookmark => {
                            stats.bookmarks = authors.len();
                            stats.bookmarked = authors.contains(&me);
                        }
                        Reaction::Repost => {
                            stats.reposts = authors.len();
                            stats.reposted = authors.contains(&me);
                        }
                    }
                }
                result.insert(id.clone(), stats);
            }
        }
        Ok(result)
    }

    /// Set, never toggle. Replaying a request cannot invert the intended state.
    pub fn set_reaction(&self, id: &str, kind: Reaction, enabled: bool) -> Result<Vec<Document>> {
        ensure!(valid_id(id), "Invalid target");
        let me = self.identity().public_key();
        let name = self.name()?;
        self.write(|db| {
            let target =
                visible_post(db, id)?.ok_or_else(|| anyhow::anyhow!("Post unavailable"))?;
            let mine = active(db, &target, kind)?
                .into_iter()
                .filter_map(|(author, event)| (author == me).then_some(event))
                .collect::<Vec<_>>();
            let mut changes = Vec::new();
            if enabled && mine.is_empty() {
                changes.push(Document::create(
                    self.identity(),
                    &name,
                    kind.body(&target),
                    None,
                    None,
                )?);
            } else if !enabled {
                for event in mine {
                    changes.push(Document::create_withdrawal(
                        self.identity(),
                        &name,
                        &event,
                        String::new(),
                    )?);
                }
            }
            for post in &changes {
                Self::insert(db, post, true)?;
                db.execute(
                    "INSERT INTO outbox VALUES(?,'mdt','available',NULL)",
                    [&post.id],
                )?;
            }
            Ok(changes)
        })
    }
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reaction {
    Like,
    Repost,
    Bookmark,
}

#[derive(Default, serde::Serialize, Debug)]
pub struct ReactionCounts {
    pub replies: i64,
    pub likes: usize,
    pub liked: bool,
    pub reposts: usize,
    pub reposted: bool,
    pub bookmarks: usize,
    pub bookmarked: bool,
}

impl Reaction {
    pub(crate) fn body(self, target: &Document) -> String {
        match self {
            Self::Like => format!(
                "[Like](mdt://post/{}/{}/{})",
                target.id,
                target.metadata.author,
                target.root_id()
            ),
            Self::Bookmark => format!("[Bookmark](mdt://post/{})", target.id),
            Self::Repost => format!("[Repost](mdt://post/{})", target.id),
        }
    }
}

pub(crate) fn visible_post(db: &rusqlite::Connection, id: &str) -> Result<Option<Document>> {
    use rusqlite::OptionalExtension;
    let mut query = db.prepare_cached(&format!(
        "SELECT p.data FROM posts p WHERE p.id=? AND {}",
        crate::store::VISIBLE
    ))?;
    let raw: Option<String> = query.query_row([id], |r| r.get(0)).optional()?;
    Ok(raw.map(|v| serde_json::from_str(&v)).transpose()?)
}

fn active(
    db: &rusqlite::Connection,
    target: &Document,
    kind: Reaction,
) -> Result<Vec<(String, String)>> {
    let body = kind.body(target);
    let mut query=db.prepare_cached(&format!("SELECT p.author,p.id FROM posts p JOIN public_log l ON l.post_id=p.id
        WHERE substr(json_extract(p.data,'$.body'),1,85)=?1 AND json_extract(p.data,'$.body')=?2
        AND json_extract(p.data,'$.metadata.reply_to') IS NULL AND json_extract(p.data,'$.metadata.source') IS NULL
        AND json_extract(p.data,'$.metadata.revision') IS NULL AND json_array_length(p.data,'$.metadata.attachments')=0
        AND {}",crate::store::VISIBLE))?;
    Ok(query
        .query_map(params![&body[..85], body], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

impl Document {
    /// These are untrusted address components until matched to the target. Never
    /// infer the signer from the directory containing the record.
    pub(crate) fn like_folder(&self) -> Option<(&str, &str)> {
        let m = &self.metadata;
        if m.reply_to.is_some()
            || m.source.is_some()
            || m.revision.is_some()
            || self.is_withdrawal()
            || !m.attachments.is_empty()
        {
            return None;
        }
        let mut pieces = self
            .body
            .strip_prefix("[Like](mdt://post/")?
            .strip_suffix(')')?
            .split('/');
        let (id, author, root) = (pieces.next()?, pieces.next()?, pieces.next()?);
        (pieces.next().is_none() && [id, author, root].into_iter().all(valid_id))
            .then_some((author, root))
    }
}
