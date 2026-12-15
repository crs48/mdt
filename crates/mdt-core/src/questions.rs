//! Public question versions and answers derived from signed posts.
mod index;
mod page;
use crate::{Document, Store};
use anyhow::{Result, ensure};
pub(crate) use index::initialize;
pub use page::{Comparison, Filter, QuestionPage, QuestionQuery, Scope};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OptionLabel {
    pub id: String,
    pub label: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    v: u8,
    pub mode: String,
    #[serde(default)]
    pub options: Vec<OptionLabel>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    v: u8,
    profile: bool,
    choice_ids: Option<Vec<String>>,
}
#[derive(Serialize)]
pub struct Answer {
    pub post: Document,
    pub selection: Option<Selection>,
}
#[derive(Serialize)]
pub struct Question {
    pub post: Document,
    pub prompt: Prompt,
    pub answers: Vec<Answer>,
    pub current: bool,
    #[serde(flatten)]
    pub totals: Totals,
}

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Totals {
    pub total: u64,
    pub counts: BTreeMap<String, u64>,
    pub unresolved: u64,
}

#[derive(Serialize)]
pub struct Badge {
    pub total: u64,
    pub answered: bool,
    pub prompt: Prompt,
    pub title: String,
}

fn marker<'a>(body: &'a str, kind: &str) -> Option<(&'a str, &'a str)> {
    let body = if body.starts_with("<!--mdt-display:") {
        body.split_once("-->\n\n")?.1
    } else {
        body
    };
    let (json, text) = body.strip_prefix(kind)?.split_once("-->\n\n")?;
    (json.len() <= 8192
        && !json.contains(['\r', '\n', '<', '>'])
        && !text.trim().is_empty()
        && !text.starts_with("<!--mdt-"))
    .then_some((json, text))
}
fn prompt(body: &str) -> Option<Prompt> {
    let q: Prompt = serde_json::from_str(marker(body, "<!--mdt-question:")?.0).ok()?;
    let mut ids = BTreeSet::new();
    let valid = match q.mode.as_str() {
        "text" => q.options.is_empty(),
        "single" | "multiple" => {
            (2..=20).contains(&q.options.len())
                && q.options.iter().all(|o| {
                    !o.label.trim().is_empty()
                        && o.label.len() <= 120
                        && !o.label.chars().any(char::is_control)
                        && ids.insert(&o.id)
                        && o.id.len() <= 32
                        && o.id.starts_with(|c: char| c.is_ascii_lowercase())
                        && o.id
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                })
        }
        _ => false,
    };
    (q.v == 1 && valid).then_some(q)
}
fn selection(body: &str, q: &Prompt) -> Option<Selection> {
    valid_selection(marker(body, "<!--mdt-answer:")?.0, q)
}
fn valid_selection(json: &str, q: &Prompt) -> Option<Selection> {
    let a: Selection = serde_json::from_str(json).ok()?;
    let valid = match &a.choice_ids {
        None => q.mode == "text",
        Some(ids) => {
            !ids.is_empty()
                && (q.mode == "multiple" || (q.mode == "single" && ids.len() == 1))
                && ids.len() <= q.options.len()
                && ids.iter().collect::<BTreeSet<_>>().len() == ids.len()
                && ids.iter().all(|id| q.options.iter().any(|o| &o.id == id))
        }
    };
    (a.v == 1 && valid).then_some(a)
}
impl Store {
    /// Check the local answer under the same writer lock as the insert.
    /// Remote peers can still produce conflicting roots during offline work.
    pub fn publish_question_post(
        &self,
        body: String,
        parent: Option<String>,
        key: &str,
    ) -> Result<Document> {
        use sha2::{Digest, Sha256};
        ensure!(!key.is_empty() && key.len() <= 100, "Invalid request key");
        let request = format!("question:{key}");
        let digest = hex::encode(Sha256::digest(serde_json::to_vec(&(&body, &parent))?));
        let post = Document::create(self.identity(), &self.name()?, body, parent, None)?;
        self.write(|db| {
            if let Some(saved) = Self::request_in(self.root(), db, &request, &digest)? {
                return Ok(saved);
            }
            if prompt(&post.body).is_some() {
                if let Some(parent) = &post.metadata.reply_to {
                    let visible: bool = db.query_row(
                        "SELECT EXISTS(SELECT 1 FROM question_public_posts WHERE id=?)",
                        [parent],
                        |r| r.get(0),
                    )?;
                    ensure!(visible, "Parent post unavailable");
                }
            } else {
                let id = post
                    .metadata
                    .reply_to
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("Invalid question"))?;
                index::refresh(db)?;
                let q = index::lookup(db, id)?;
                ensure!(selection(&post.body, &q).is_some(), "Invalid answer");
                let answered: bool = db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM question_slots WHERE question=? AND author=?)",
                    [id, &post.metadata.author],
                    |r| r.get(0),
                )?;
                ensure!(
                    !answered,
                    "Already answered. Reopen the question to edit your answer."
                );
            }
            Self::insert(db, &post, true)?;
            db.execute(
                "INSERT INTO publish_requests VALUES(?,?,?)",
                rusqlite::params![request, digest, post.id],
            )?;
            db.execute(
                "INSERT INTO outbox VALUES(?,'mdt','available',NULL)",
                [&post.id],
            )?;
            Ok(post)
        })
    }

    pub fn question_prompt(&self, id: &str) -> Result<Prompt> {
        let db = self.connection()?;
        index::refresh(&db)?;
        index::lookup(&db, id)
    }

    /// Exact for this device's public, unblocked view of one signed version.
    pub fn question_totals(&self, id: &str) -> Result<Totals> {
        let db = self.connection()?;
        index::refresh(&db)?;
        index::totals(&db, id, &index::lookup(&db, id)?)
    }

    pub fn question_badges(&self, ids: &[String]) -> Result<BTreeMap<String, Badge>> {
        ensure!(ids.len() <= 100, "Request at most 100 questions");
        let db = self.connection()?;
        index::refresh(&db)?;
        let me = self.identity().public_key();
        let mut query = db.prepare(
            "SELECT q.title,q.prompt,coalesce(t.total,0),s.author IS NOT NULL
             FROM available_questions q
             LEFT JOIN question_totals t ON t.question=q.id
             LEFT JOIN question_slots s ON s.question=q.id AND s.author=?
             WHERE q.id=?",
        )?;
        let mut badges = BTreeMap::new();
        for id in ids {
            let mut rows = query.query([&me, id])?;
            if let Some(row) = rows.next()? {
                badges.insert(
                    id.clone(),
                    Badge {
                        title: row.get(0)?,
                        prompt: serde_json::from_str(&row.get::<_, String>(1)?)?,
                        total: u64::from(row.get::<_, u32>(2)?),
                        answered: row.get(3)?,
                    },
                );
            }
        }
        Ok(badges)
    }
}
