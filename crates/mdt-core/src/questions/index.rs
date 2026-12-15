//! Parse candidate posts once. The dirty queue lets a sync batch, a merge,
//! or an out-of-order dependency chain invalidate each answer slot only once.
use super::{Interaction, Prompt, Selection, Totals};
use crate::Document;
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

pub(crate) fn initialize(db: &Connection) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    // Earlier per-document slots cannot represent shared answer pools.
    // Rebuild the disposable projection from the checked signed documents.
    let initialized: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('question_docs') WHERE name='pool')
          AND EXISTS(SELECT 1 FROM sqlite_schema WHERE type='trigger' AND name='question_queue_v5')
          AND EXISTS(SELECT 1 FROM pragma_table_info('question_terms') WHERE name='fingerprint')
          AND EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='question_pools')",
        [],
        |row| row.get(0),
    )?;
    if !initialized {
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS question_queue;
             DROP TRIGGER IF EXISTS question_queue_v5;
             DROP TRIGGER IF EXISTS question_forget;
             DROP TRIGGER IF EXISTS question_revision;
             DROP TRIGGER IF EXISTS question_public;
             DROP TRIGGER IF EXISTS question_private;
             DROP TRIGGER IF EXISTS question_block;
             DROP TRIGGER IF EXISTS question_unblock;
             DROP TRIGGER IF EXISTS question_terms_add;
             DROP TRIGGER IF EXISTS question_terms_remove;
             DROP TRIGGER IF EXISTS question_terms_forget;
             DROP TRIGGER IF EXISTS question_search_forget;
             DROP TABLE IF EXISTS question_search;
             DROP TABLE IF EXISTS question_terms;
             DROP VIEW IF EXISTS available_questions;
             DROP VIEW IF EXISTS question_versions;
             DROP VIEW IF EXISTS question_public_posts;
             DROP TABLE IF EXISTS question_docs;
             DROP TABLE IF EXISTS question_pending;
             DROP TABLE IF EXISTS question_changed;
             DROP TABLE IF EXISTS question_dirty;
             DROP TABLE IF EXISTS question_pools;
             DROP TABLE IF EXISTS question_heads;
             DROP TABLE IF EXISTS question_slots;
             DROP TABLE IF EXISTS question_totals;
             DROP TABLE IF EXISTS question_counts;",
        )?;
    }
    tx.execute_batch(include_str!("schema.sql"))?;
    tx.execute_batch(include_str!("matches.sql"))?;
    if !initialized {
        tx.execute(
            "INSERT INTO question_pending SELECT id FROM posts
                    WHERE json_extract(data,'$.metadata.interaction.kind') IN ('question','answer')",
            [],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Hold the store lock from refresh through the read. An interrupted refresh
/// leaves the transactional dirty queue intact for the next reader.
pub(crate) fn refresh(db: &Connection) -> Result<()> {
    let pending: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM question_pending) OR EXISTS(SELECT 1 FROM question_dirty)
         OR EXISTS(SELECT 1 FROM question_changed)",
        [],
        |row| row.get(0),
    )?;
    if !pending {
        return Ok(());
    }
    // Publishing may already have a transaction open.
    let tx = db
        .is_autocommit()
        .then(|| db.unchecked_transaction())
        .transpose()?;
    {
        let mut docs =
            db.prepare("SELECT p.data FROM question_pending m CROSS JOIN posts p ON p.id=m.id")?;
        let mut insert = db.prepare(
            "INSERT INTO question_docs(id,author,created,parent,root,title,prompt,ballot,written,fingerprint,pool)
             VALUES(?,?,?,?,?,?,?,?,?,?,?)"
        )?;
        for raw in docs.query_map([], |r| r.get::<_, String>(0))? {
            let post: Document = serde_json::from_str(&raw?)?;
            if post.metadata.source.is_some() || post.is_withdrawal() {
                continue;
            }
            let (prompt, ballot) = match &post.metadata.interaction {
                Some(Interaction::Question(q)) => (Some(q), None),
                Some(Interaction::Answer(a)) => (None, Some(a)),
                _ => continue,
            };
            // Exact written responses can collapse across distinct parents
            // without retaining or re-reading Markdown in the projection.
            let written = ballot
                .filter(|a| a.choice_ids.is_none())
                .map(|_| Sha256::digest(post.body.as_bytes()).to_vec());
            insert.execute(params![
                post.id,
                post.metadata.author,
                post.metadata.created_at as i64,
                post.metadata.reply_to,
                post.root_id(),
                prompt.map(|q| &q.prompt),
                prompt.map(serde_json::to_string).transpose()?,
                ballot.map(serde_json::to_string).transpose()?,
                written,
                prompt.map(Prompt::fingerprint),
                prompt.map(|q| q.pool_id(&post.id))
            ])?;
        }
    }
    // CROSS JOIN keeps the sparse change queues on the outside of the
    // indexed lookups, even on new profiles without SQLite statistics.
    db.execute_batch(
        "DELETE FROM question_pending;
         UPDATE question_docs AS q SET current=(
             SELECT p.current FROM question_public_posts p
             WHERE p.id=q.id AND NOT EXISTS(
                 SELECT 1 FROM question_docs r WHERE r.id=p.root AND r.ballot IS NOT NULL
             )
         ) WHERE q.id IN (
             SELECT d.id FROM question_changed c CROSS JOIN question_docs d ON d.root=c.root
             WHERE d.prompt IS NOT NULL
         );
         INSERT OR IGNORE INTO question_dirty SELECT d.pool,d.author
             FROM question_changed c CROSS JOIN question_docs d ON d.id=c.root
             WHERE d.id=d.root AND d.ballot IS NOT NULL AND d.pool IS NOT NULL;
         DELETE FROM question_changed;",
    )?;
    {
        let mut dirty =
            db.prepare("SELECT question,author FROM question_dirty ORDER BY question,author")?;
        let mut lookup =
            db.prepare("SELECT prompt FROM available_questions WHERE pool=? LIMIT 1")?;
        let mut rows = dirty.query([])?;
        let mut last_question = String::new();
        let mut prompt: Option<Prompt> = None;
        while let Some(row) = rows.next()? {
            let question: String = row.get(0)?;
            let author: String = row.get(1)?;
            if question != last_question {
                prompt = lookup
                    .query_row([&question], |r| r.get::<_, String>(0))
                    .optional()?
                    .as_deref()
                    .map(serde_json::from_str)
                    .transpose()?;
                last_question.clone_from(&question);
            }
            refresh_slot(db, &question, &author, prompt.as_ref())?;
        }
    }
    db.execute("DELETE FROM question_dirty", [])?;
    if let Some(tx) = tx {
        tx.commit()?;
    }
    Ok(())
}

/// One representative for a signing key across independently published
/// copies. Prefer a copy the author featured, breaking ties by immutable ID.
struct Response {
    id: String,
    choices: Vec<String>,
    written: Option<Vec<u8>>,
    featured: bool,
}

impl Response {
    fn agrees(&self, other: &Self) -> bool {
        self.choices == other.choices && self.written == other.written
    }

    fn preferred_to(&self, other: &Self) -> bool {
        (!self.featured, &self.id) < (!other.featured, &other.id)
    }
}

fn refresh_slot(
    db: &Connection,
    question: &str,
    author: &str,
    prompt: Option<&Prompt>,
) -> Result<()> {
    db.prepare_cached("DELETE FROM question_heads WHERE question=? AND author=?")?
        .execute([question, author])?;
    db.prepare_cached("DELETE FROM question_slots WHERE question=? AND author=?")?
        .execute([question, author])?;
    let Some(prompt) = prompt else {
        return Ok(());
    };
    let mut candidates = db.prepare_cached(
        "SELECT d.id,d.ballot,p.id,h.ballot,h.written FROM question_docs d
         JOIN question_public_posts p ON p.root=d.id AND p.author=d.author AND p.current
         LEFT JOIN question_docs h ON h.id=p.id
         WHERE d.pool=? AND d.author=? AND d.id=d.root AND d.ballot IS NOT NULL
         ORDER BY d.id",
    )?;
    let mut rows = candidates.query([question, author])?;
    let mut insert = db.prepare_cached("INSERT INTO question_heads VALUES(?,?,?)")?;
    let mut previous_root = None;
    let mut chosen: Option<Response> = None;
    let mut conflict = false;
    while let Some(row) = rows.next()? {
        let root: String = row.get(1)?;
        if !serde_json::from_str::<Selection>(&root)?.matches(prompt) {
            continue;
        }
        let root_id: String = row.get(0)?;
        let id: String = row.get(2)?;
        insert.execute([question, author, &id])?;
        // Multiple devices may reply to the same original via different
        // reuses. Identical shared responses collapse across signed roots.
        // Divergent edits of one root still need an explicit resolution.
        if previous_root
            .as_ref()
            .is_some_and(|id| prompt.scope == "independent" || id == &root_id)
        {
            conflict = true;
        }
        previous_root = Some(root_id);
        if conflict {
            continue;
        }
        let Some(selection) = row
            .get::<_, Option<String>>(3)?
            .as_deref()
            .map(serde_json::from_str::<Selection>)
            .transpose()?
            .filter(|s| s.matches(prompt))
        else {
            conflict = true;
            continue;
        };
        let mut choices = selection.choice_ids.unwrap_or_default();
        choices.sort_unstable();
        let response = Response {
            id,
            choices,
            written: row.get(4)?,
            featured: selection.profile,
        };
        match &chosen {
            Some(first) if !first.agrees(&response) => conflict = true,
            Some(first) if !response.preferred_to(first) => {}
            _ => chosen = Some(response),
        }
    }
    if previous_root.is_some() {
        let (id, choices, featured) = match chosen.filter(|_| !conflict) {
            Some(r) => (
                Some(r.id),
                Some(serde_json::to_string(&r.choices)?),
                r.featured,
            ),
            None => (None, None, false),
        };
        db.prepare_cached("INSERT INTO question_slots VALUES(?,?,?,?,?)")?
            .execute(params![question, author, id, choices, featured])?;
    }
    Ok(())
}

pub(crate) fn lookup(db: &Connection, id: &str) -> Result<Prompt> {
    let json: String = db
        .prepare_cached("SELECT prompt FROM available_questions WHERE id=?")?
        .query_row([id], |r| r.get(0))
        .optional()?
        .context("Question unavailable")?;
    Ok(serde_json::from_str(&json)?)
}

pub(crate) fn pool(db: &Connection, id: &str) -> Result<String> {
    db.prepare_cached("SELECT pool FROM available_questions WHERE id=?")?
        .query_row([id], |r| r.get(0))
        .optional()?
        .context("Question unavailable")
}

fn counts(row: &rusqlite::Row<'_>) -> rusqlite::Result<(u64, u64)> {
    Ok((
        u64::from(row.get::<_, u32>(0)?),
        u64::from(row.get::<_, u32>(1)?),
    ))
}

pub(crate) fn stats(db: &Connection, id: &str) -> Result<(u64, u64)> {
    db.prepare_cached(
        "SELECT askers,instances FROM available_questions JOIN question_pools USING(pool) WHERE id=?",
    )?
    .query_row([id], counts)
    .optional()?
    .context("Question unavailable")
}

pub(crate) fn totals(db: &Connection, id: &str, prompt: &Prompt) -> Result<Totals> {
    let pool = pool(db, id)?;
    let (total, unresolved) = db
        .prepare_cached("SELECT total,unresolved FROM question_totals WHERE question=?")?
        .query_row([&pool], counts)
        .optional()?
        .unwrap_or_default();
    let mut counts = prompt
        .options
        .iter()
        .map(|o| (o.id.clone(), 0))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut stmt =
        db.prepare_cached("SELECT choice,votes FROM question_counts WHERE question=?")?;
    let mut rows = stmt.query([pool])?;
    while let Some(row) = rows.next()? {
        counts.insert(row.get(0)?, u64::from(row.get::<_, u32>(1)?));
    }
    Ok(Totals {
        total,
        counts,
        unresolved,
    })
}
