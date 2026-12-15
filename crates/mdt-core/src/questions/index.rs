//! Parse candidate posts once. The dirty queue lets a sync batch, a merge,
//! or an out-of-order dependency chain invalidate each answer slot only once.
use super::{Prompt, Selection, Totals, marker, prompt, valid_selection};
use crate::Document;
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

pub(crate) fn initialize(db: &Connection) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    // Earlier indexes resolved availability with a join on every read. Only
    // discard our derived state when upgrading. Rebuild from the same posts.
    let initialized: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('question_docs') WHERE name='current')",
        [],
        |row| row.get(0),
    )?;
    if !initialized {
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS question_queue;
             DROP TRIGGER IF EXISTS question_forget;
             DROP TRIGGER IF EXISTS question_revision;
             DROP TRIGGER IF EXISTS question_public;
             DROP TRIGGER IF EXISTS question_private;
             DROP TRIGGER IF EXISTS question_block;
             DROP TRIGGER IF EXISTS question_unblock;
             DROP VIEW IF EXISTS available_questions;
             DROP VIEW IF EXISTS question_versions;
             DROP VIEW IF EXISTS question_public_posts;
             DROP TABLE IF EXISTS question_docs;
             DROP TABLE IF EXISTS question_pending;
             DROP TABLE IF EXISTS question_changed;
             DROP TABLE IF EXISTS question_dirty;
             DROP TABLE IF EXISTS question_heads;
             DROP TABLE IF EXISTS question_slots;
             DROP TABLE IF EXISTS question_totals;
             DROP TABLE IF EXISTS question_counts;",
        )?;
    }
    tx.execute_batch(include_str!("schema.sql"))?;
    if !initialized {
        tx.execute(
            "INSERT INTO question_pending SELECT id FROM posts
                    WHERE instr(data,'<!--mdt-question:') OR instr(data,'<!--mdt-answer:')",
            [],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Hold the store lock from refresh through the read. An interrupted refresh
/// leaves the transactional dirty queue intact for the next reader.
pub(super) fn refresh(db: &Connection) -> Result<()> {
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
        let mut insert = db.prepare("INSERT INTO question_docs VALUES(?,?,?,?,?,?,?,?,NULL)")?;
        for raw in docs.query_map([], |r| r.get::<_, String>(0))? {
            let post: Document = serde_json::from_str(&raw?)?;
            if post.metadata.source.is_some() || post.is_withdrawal() {
                continue;
            }
            let ballot = post
                .metadata
                .reply_to
                .as_ref()
                .and_then(|_| marker(&post.body, "<!--mdt-answer:"))
                .map(|(json, _)| json);
            let prompt = prompt(&post.body);
            if ballot.is_none() && prompt.is_none() {
                continue;
            }
            let title = marker(&post.body, "<!--mdt-question:").map(|(_, text)| {
                text.trim()
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(300)
                    .collect::<String>()
            });
            insert.execute(params![
                post.id,
                post.metadata.author,
                post.metadata.created_at as i64,
                post.metadata.reply_to,
                post.root_id(),
                title,
                prompt.as_ref().map(serde_json::to_string).transpose()?,
                ballot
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
         INSERT OR IGNORE INTO question_dirty SELECT d.parent,d.author
             FROM question_changed c CROSS JOIN question_docs d ON d.id=c.root
             WHERE d.id=d.root AND d.ballot IS NOT NULL;
         DELETE FROM question_changed;",
    )?;
    {
        let mut dirty = db.prepare("SELECT d.question,d.author,q.prompt FROM question_dirty d
                                    LEFT JOIN question_docs q ON q.id=d.question ORDER BY d.question,d.author")?;
        let mut rows = dirty.query([])?;
        let mut last_question = String::new();
        let mut prompt: Option<Prompt> = None;
        while let Some(row) = rows.next()? {
            let question: String = row.get(0)?;
            let author: String = row.get(1)?;
            if question != last_question {
                prompt = row
                    .get::<_, Option<String>>(2)?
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
        "SELECT d.ballot,p.id,h.ballot FROM question_docs d
         JOIN question_public_posts p ON p.root=d.id AND p.author=d.author AND p.current
         LEFT JOIN question_docs h ON h.id=p.id
         WHERE d.parent=? AND d.author=? AND d.id=d.root AND d.ballot IS NOT NULL",
    )?;
    let mut rows = candidates.query([question, author])?;
    let mut insert = db.prepare_cached("INSERT INTO question_heads VALUES(?,?,?)")?;
    let mut count = 0;
    let mut chosen = None;
    while let Some(row) = rows.next()? {
        let root: String = row.get(0)?;
        if valid_selection(&root, prompt).is_none() {
            continue;
        }
        let id: String = row.get(1)?;
        insert.execute([question, author, &id])?;
        count += 1;
        // Never pick a winner by timestamp when two roots or heads collide.
        chosen = if count == 1 {
            row.get::<_, Option<String>>(2)?
                .and_then(|json| valid_selection(&json, prompt))
                .map(|s| (id, s))
        } else {
            None
        };
    }
    if count != 0 {
        let (id, choices, featured) = match chosen {
            Some((
                id,
                Selection {
                    profile,
                    choice_ids,
                    ..
                },
            )) => {
                let mut ids = choice_ids.unwrap_or_default();
                ids.sort_unstable();
                (Some(id), Some(serde_json::to_string(&ids)?), profile)
            }
            None => (None, None, false),
        };
        db.prepare_cached("INSERT INTO question_slots VALUES(?,?,?,?,?)")?
            .execute(params![question, author, id, choices, featured])?;
    }
    Ok(())
}

pub(super) fn lookup(db: &Connection, id: &str) -> Result<Prompt> {
    let json: String = db
        .prepare_cached("SELECT prompt FROM available_questions WHERE id=?")?
        .query_row([id], |r| r.get(0))
        .optional()?
        .context("Question unavailable")?;
    Ok(serde_json::from_str(&json)?)
}

pub(super) fn totals(db: &Connection, id: &str, prompt: &Prompt) -> Result<Totals> {
    let (total, unresolved) = db
        .prepare_cached("SELECT total,unresolved FROM question_totals WHERE question=?")?
        .query_row([id], |r| {
            Ok((
                u64::from(r.get::<_, u32>(0)?),
                u64::from(r.get::<_, u32>(1)?),
            ))
        })
        .optional()?
        .unwrap_or_default();
    let mut counts = prompt
        .options
        .iter()
        .map(|o| (o.id.clone(), 0))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut stmt =
        db.prepare_cached("SELECT choice,votes FROM question_counts WHERE question=?")?;
    let mut rows = stmt.query([id])?;
    while let Some(row) = rows.next()? {
        counts.insert(row.get(0)?, u64::from(row.get::<_, u32>(1)?));
    }
    Ok(Totals {
        total,
        counts,
        unresolved,
    })
}
