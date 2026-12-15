//! Page the compact index first. Fetch full signed bodies only for the selected
//! questions, the viewer, and either one profile or one page of respondents.
use super::{Answer, Interaction, Prompt, Question, index};
use crate::{Document, Store, document::valid_id};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    All,
    Unanswered,
    Asked,
    Answered,
    Featured,
    Compare,
    Detail,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    #[default]
    All,
    Same,
    Different,
    Written,
    OnlyOne,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct QuestionQuery {
    pub scope: Scope,
    pub person: Option<String>,
    pub id: Option<String>,
    pub search: Option<String>,
    pub after: Option<String>,
    pub limit: Option<usize>,
    pub filter: Filter,
}

#[derive(Serialize, Default)]
pub struct Comparison {
    pub same: usize,
    pub different: usize,
    pub written: usize,
    pub only_one: usize,
}

#[derive(Serialize, Default)]
pub struct QuestionPage {
    pub items: Vec<Question>,
    pub total: usize,
    pub next: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comparison: Option<Comparison>,
}

// Signed JSON and prompt bytes are measured directly. Reserve space for
// the page envelope, and for each count map or selection (<=20 32-byte IDs).
const FIELD_BYTES: usize = 1024;
const PAGE_BYTES: usize = 4 * 1024 * 1024 - FIELD_BYTES;
// Eight parents can be merged at once. Return one more to signal excess forks.
const VIEWER_HEADS: i64 = 9;

impl Store {
    pub fn question_page(&self, query: QuestionQuery) -> Result<QuestionPage> {
        let db = self.connection()?;
        let me = self.identity().public_key();
        let limit = query.limit.unwrap_or(20).clamp(1, 50);
        index::refresh(&db)?;
        if matches!(query.scope, Scope::Detail) {
            return detail(&db, &query, &me, limit);
        }
        browse(&db, &query, &me, limit)
    }

    /// Backward-compatible full export for small libraries. Interactive clients
    /// should use question_page, which bounds both message count and bytes.
    pub fn questions(&self) -> Result<Vec<Question>> {
        let db = self.connection()?;
        index::refresh(&db)?;
        let mut stmt =
            db.prepare("SELECT id FROM available_questions ORDER BY created DESC,id DESC")?;
        let mut bytes = 0;
        let mut items = Vec::new();
        for id in stmt.query_map([], |r| r.get::<_, String>(0))? {
            let id = id?;
            let mut question = read_question(&db, &id, &mut bytes)?;
            let mut heads = db.prepare_cached(
                "SELECT h.id,h.id=s.id FROM question_heads h JOIN question_slots s USING(question,author)
                 WHERE h.question=(SELECT pool FROM available_questions WHERE id=?) ORDER BY h.author,h.id"
            )?;
            let mut rows = heads.query([&id])?;
            while let Some(row) = rows.next()? {
                let valid = row.get::<_, Option<bool>>(1)?.unwrap_or(false);
                add_answer(
                    &db,
                    &mut question,
                    &row.get::<_, String>(0)?,
                    valid,
                    &mut bytes,
                )?;
                ensure!(
                    bytes <= 32 * 1024 * 1024,
                    "Question library exceeds the desktop view limit"
                );
            }
            ensure!(
                bytes <= 32 * 1024 * 1024,
                "Question library exceeds the desktop view limit"
            );
            items.push(question);
        }
        Ok(items)
    }
}

fn signed_post(db: &Connection, raw: &str) -> Result<Document> {
    let root = std::path::Path::new(db.path().context("Missing database path")?)
        .parent()
        .context("Missing profile")?;
    crate::archive::hydrate(root, db, serde_json::from_str(raw)?)
}

fn read_question(db: &Connection, id: &str, bytes: &mut usize) -> Result<Question> {
    // A reference cannot redirect an answer to a different definition,
    // a private copy, or a question unavailable on this device.
    let (raw, json, current, fingerprint, answer_to): (String, String, bool, String, String) = db
        .prepare_cached(
            "SELECT p.data,q.prompt,q.current,q.fingerprint,coalesce(target.id,q.id)
             FROM available_questions q JOIN posts p ON p.id=q.id
             LEFT JOIN available_questions target
               ON target.id=json_extract(q.prompt,'$.reuse_of') AND target.pool=q.pool
             WHERE q.id=?",
        )?
        .query_row([id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .optional()?
        .context("Question unavailable")?;
    *bytes += raw.len() + json.len() + crate::proof::MAX_PROOF_TEXT;
    let prompt: Prompt = serde_json::from_str(&json)?;
    let totals = index::totals(db, id, &prompt)?;
    let (askers, instances) = index::stats(db, id)?;
    Ok(Question {
        askers,
        instances,
        fingerprint,
        answer_to,
        post: signed_post(db, &raw)?,
        prompt,
        current,
        totals,
        answers: Vec::new(),
    })
}

fn add_answer(
    db: &Connection,
    q: &mut Question,
    id: &str,
    valid: bool,
    bytes: &mut usize,
) -> Result<()> {
    let raw: String = db
        .prepare_cached("SELECT data FROM posts WHERE id=?")?
        .query_row([id], |r| r.get(0))?;
    *bytes += raw.len() + crate::proof::MAX_PROOF_TEXT;
    let post = signed_post(db, &raw)?;
    let selection = match &post.metadata.interaction {
        Some(Interaction::Answer(a)) if valid && a.matches(&q.prompt) => Some(a.clone()),
        _ => None,
    };
    q.answers.push(Answer { post, selection });
    Ok(())
}

fn viewer(db: &Connection, q: &mut Question, me: &str, bytes: &mut usize) -> Result<()> {
    let mut heads = db.prepare_cached(
        "SELECT h.id,h.id IS s.id AS counted FROM question_heads h JOIN question_slots s USING(question,author)
         WHERE h.question=(SELECT pool FROM available_questions WHERE id=?) AND h.author=?
         ORDER BY counted DESC,h.id LIMIT ?"
    )?;
    let mut rows = heads.query(params![q.post.id, me, VIEWER_HEADS])?;
    while let Some(row) = rows.next()? {
        add_answer(db, q, &row.get::<_, String>(0)?, row.get(1)?, bytes)?;
    }
    Ok(())
}

fn detail(db: &Connection, query: &QuestionQuery, me: &str, limit: usize) -> Result<QuestionPage> {
    let id = query.id.as_deref().context("Missing question ID")?;
    let after = query.after.as_deref().unwrap_or("");
    ensure!(after.is_empty() || valid_id(after), "Invalid answer cursor");
    let mut bytes = 0;
    let mut q = read_question(db, id, &mut bytes)?;
    viewer(db, &mut q, me, &mut bytes)?;
    bytes += FIELD_BYTES * (1 + q.answers.len());
    let total =
        q.totals.total as usize - q.answers.iter().filter(|a| a.selection.is_some()).count();
    let mut stmt = db.prepare_cached(
        "SELECT author,id FROM question_slots
         WHERE question=(SELECT pool FROM available_questions WHERE id=?)
         AND author>? AND author<>? AND id IS NOT NULL ORDER BY author LIMIT ?",
    )?;
    let mut rows = stmt.query(params![id, after, me, limit as i64 + 1])?;
    let mut shown = 0;
    let mut last = None;
    let mut next = None;
    while let Some(row) = rows.next()? {
        if shown == limit {
            next = last;
            break;
        }
        add_answer(db, &mut q, &row.get::<_, String>(1)?, true, &mut bytes)?;
        bytes += FIELD_BYTES;
        // Always allow the first answer to advance the cursor.
        if shown != 0 && bytes > PAGE_BYTES {
            q.answers.pop();
            next = last;
            break;
        }
        last = Some(row.get(0)?);
        shown += 1;
    }
    Ok(QuestionPage {
        items: vec![q],
        total,
        next,
        comparison: None,
    })
}

fn browse(db: &Connection, query: &QuestionQuery, me: &str, limit: usize) -> Result<QuestionPage> {
    let person = query.person.as_deref().unwrap_or(me);
    ensure!(valid_id(person), "Invalid profile");
    let search = query.search.as_deref().unwrap_or("").trim();
    ensure!(search.len() <= 1024, "Search is too long");
    let (time, id) = match query.after.as_deref() {
        Some(cursor) => {
            let (time, id) = cursor.split_once(':').context("Invalid question cursor")?;
            ensure!(valid_id(id), "Invalid question cursor");
            (time.parse::<i64>().context("Invalid question cursor")?, id)
        }
        None => (i64::MAX, "~"),
    };

    // The profile and comparison scopes start with the selected signing keys'
    // compact slots. Never materialize the answers of unrelated participants.
    let scope = match query.scope {
        Scope::All => "q.current",
        Scope::Unanswered => "q.current AND a.author IS NULL",
        Scope::Asked => "q.current AND q.author=?2",
        Scope::Answered => "b.id IS NOT NULL",
        Scope::Featured => "b.id IS NOT NULL AND b.featured",
        Scope::Compare => {
            "q.pool IN (
            SELECT question FROM question_slots WHERE author=?1 AND id IS NOT NULL
            UNION SELECT question FROM question_slots WHERE author=?2 AND id IS NOT NULL
        )"
        }
        Scope::Detail => unreachable!(),
    };
    let category = if matches!(query.scope, Scope::Compare) {
        "CASE WHEN a.id IS NULL OR b.id IS NULL THEN 'only_one'
              WHEN a.choices='[]' THEN 'written'
              WHEN a.choices=b.choices THEN 'same' ELSE 'different' END"
    } else {
        "''"
    };
    let mine = if matches!(query.scope, Scope::Compare | Scope::Unanswered) {
        "LEFT JOIN question_slots a ON a.question=q.pool AND a.author=?1"
    } else {
        ""
    };
    let (profile, theirs) = match query.scope {
        Scope::Answered | Scope::Featured => (
            "JOIN question_slots b ON b.question=q.pool AND b.author=?2",
            "b.id",
        ),
        Scope::Asked | Scope::Compare => (
            "LEFT JOIN question_slots b ON b.question=q.pool AND b.author=?2",
            "b.id",
        ),
        _ => ("", "NULL"),
    };
    // Select the representative before counting and applying the cursor.
    // Asking credits stay with the actual asker. Answered profiles can still
    // reach older versions after an edit changes the definition.
    let askers = if matches!(query.scope, Scope::Asked) {
        "AND candidate.author=?2"
    } else {
        ""
    };
    let base = format!(
        "SELECT q.id,q.created,{theirs} AS theirs,{category} AS category
         FROM available_questions q {mine} {profile}
         WHERE {scope} AND (?3='' OR instr(lower(q.title), lower(?3))>0)
           AND q.id=(
             SELECT candidate.id FROM available_questions candidate
             WHERE candidate.pool=q.pool {askers}
             ORDER BY candidate.current DESC,candidate.created DESC,candidate.id DESC LIMIT 1
           )"
    );
    let mut page = QuestionPage::default();
    let filter = if matches!(query.scope, Scope::Compare) {
        let mut summary = Comparison::default();
        let mut counts = db.prepare_cached(&format!(
            "SELECT category,count(*) FROM ({base}) GROUP BY category"
        ))?;
        let mut rows = counts.query([me, person, search])?;
        while let Some(row) = rows.next()? {
            let n = row.get::<_, u32>(1)? as usize;
            match row.get::<_, String>(0)?.as_str() {
                "same" => summary.same = n,
                "different" => summary.different = n,
                "written" => summary.written = n,
                "only_one" => summary.only_one = n,
                _ => unreachable!(),
            }
            page.total += n;
        }
        let (filter, total) = match query.filter {
            Filter::All => ("", page.total),
            Filter::Same => ("same", summary.same),
            Filter::Different => ("different", summary.different),
            Filter::Written => ("written", summary.written),
            Filter::OnlyOne => ("only_one", summary.only_one),
        };
        page.total = total;
        page.comparison = Some(summary);
        filter
    } else {
        page.total = db
            .prepare_cached(&format!("SELECT count(*) FROM ({base})"))?
            .query_row([me, person, search], |r| r.get::<_, u32>(0))? as usize;
        ""
    };
    let mut stmt = db.prepare_cached(&format!(
        "SELECT id,created,theirs FROM ({base}) WHERE (created,id)<(?4,?5)
         AND (?6='' OR category=?6) ORDER BY created DESC,id DESC LIMIT ?7"
    ))?;
    let mut rows = stmt.query(params![
        me,
        person,
        search,
        time,
        id,
        filter,
        limit as i64 + 1
    ])?;
    let mut last = None;
    let mut bytes = 0;
    while let Some(row) = rows.next()? {
        if page.items.len() == limit || bytes >= PAGE_BYTES {
            page.next = last;
            break;
        }
        let id: String = row.get(0)?;
        let created: i64 = row.get(1)?;
        let mut q = read_question(db, &id, &mut bytes)?;
        viewer(db, &mut q, me, &mut bytes)?;
        if me != person
            && let Some(theirs) = row.get::<_, Option<String>>(2)?
        {
            add_answer(db, &mut q, &theirs, true, &mut bytes)?;
        }
        bytes += FIELD_BYTES * (1 + q.answers.len());
        if !page.items.is_empty() && bytes > PAGE_BYTES {
            page.next = last;
            break;
        }
        last = Some(format!("{created}:{id}"));
        page.items.push(q);
    }
    Ok(page)
}
