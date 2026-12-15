//! Public question versions and answers derived from signed posts.
mod index;
mod matches;
mod page;
use crate::{Document, Store, poll_report::Snapshot};
use anyhow::{Context, Result, bail, ensure};
pub(crate) use index::{initialize, refresh};
pub use matches::QuestionMatch;
pub use page::{Comparison, Filter, QuestionPage, QuestionQuery, Scope};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OptionLabel {
    pub id: String,
    pub label: String,
}
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    pub v: u8,
    pub prompt: String,
    pub scope: String,
    /// Optional attribution for a deliberate reuse. A proof of equivalence
    /// always comes from comparing the two signed definitions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reuse_of: Option<String>,
    pub mode: String,
    #[serde(default)]
    pub options: Vec<OptionLabel>,
}
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub v: u8,
    pub profile: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choice_ids: Option<Vec<String>>,
}
/// The interaction is part of the signed TOML and its checked JSON projection.
/// Markdown is presentation, never a source of ballot or question fields.
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Interaction {
    Question(Prompt),
    Answer(Selection),
    PollReport(Snapshot),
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
    pub fingerprint: String,
    pub askers: u64,
    pub instances: u64,
    pub answer_to: String,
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
    pub askers: u64,
    pub instances: u64,
    pub total: u64,
    pub answered: bool,
    pub prompt: Prompt,
    pub title: String,
}

pub(crate) fn valid_option_id(id: &str) -> bool {
    // IDs become keys in report count tables. Every verifier must accept them.
    id != "constructor"
        && id.len() <= 32
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

impl Prompt {
    /// Exact, versioned identity. The Markdown is asker's commentary. Never
    /// collapse case, punctuation, ordering, labels or IDs for voting.
    pub fn fingerprint(&self) -> String {
        use sha2::{Digest, Sha256};
        let definition = serde_jcs::to_vec(&(self.v, &self.prompt, &self.mode, &self.options))
            .expect("a question definition contains only strings, a byte and a list");
        let mut digest = Sha256::new();
        digest.update(b"MDT question definition v1\0");
        digest.update(definition);
        hex::encode(digest.finalize())
    }

    /// Keep explicit independent polls in their own namespace in the index.
    pub fn pool_id(&self, id: &str) -> String {
        if self.scope == "shared" {
            format!("shared:{}", self.fingerprint())
        } else {
            id.to_owned()
        }
    }
}

impl Interaction {
    /// Structural checks must not require the parent: a peer may deliver replies first.
    pub fn validate(&self, body: &str, reply_to: Option<&str>) -> Result<()> {
        ensure!(
            !body.trim().is_empty(),
            "An interaction needs readable Markdown"
        );
        match self {
            Self::Question(q) => {
                ensure!(
                    !q.prompt.is_empty()
                        && q.prompt.len() <= 1200
                        && q.prompt == q.prompt.trim()
                        && !q
                            .prompt
                            .chars()
                            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')),
                    "Use a nonempty, single-line prompt up to 1200 bytes without surrounding whitespace"
                );
                ensure!(
                    matches!(q.scope.as_str(), "shared" | "independent")
                        && q.reuse_of
                            .as_deref()
                            .is_none_or(|id| q.scope == "shared" && crate::document::valid_id(id)),
                    "Choose a shared question or an independent poll without a reuse link"
                );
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
                                    && valid_option_id(&o.id)
                            })
                    }
                    _ => false,
                };
                ensure!(q.v == 1 && valid, "Invalid question metadata");
            }
            Self::Answer(a) => {
                ensure!(
                    a.v == 1 && reply_to.is_some(),
                    "An answer must reply to a question"
                );
                if let Some(ids) = &a.choice_ids {
                    let mut unique = BTreeSet::new();
                    ensure!(
                        (1..=20).contains(&ids.len())
                            && ids
                                .iter()
                                .all(|id| valid_option_id(id) && unique.insert(id)),
                        "Invalid answer choices"
                    );
                }
            }
            Self::PollReport(snapshot) => {
                ensure!(
                    reply_to
                        .is_some_and(|parent| snapshot.question_ids.iter().any(|id| id == parent)),
                    "A report must cover the question it replies to"
                );
                snapshot.validate()?;
            }
        }
        Ok(())
    }
}

impl Selection {
    /// Check the relationship only after the exact signed question is available.
    pub fn matches(&self, prompt: &Prompt) -> bool {
        match &self.choice_ids {
            None => prompt.mode == "text",
            Some(ids) => {
                (prompt.mode == "multiple" || (prompt.mode == "single" && ids.len() == 1))
                    && ids
                        .iter()
                        .all(|id| prompt.options.iter().any(|o| o.id == *id))
            }
        }
    }
}

/// The caller holds the writer lock. Check both draft and composer submissions
/// before insert, after deduplicating retries with their original request key.
pub(crate) fn check_publish(db: &rusqlite::Connection, post: &Document) -> Result<()> {
    match &post.metadata.interaction {
        None => {}
        Some(Interaction::Question(prompt)) => {
            if let Some(id) = &prompt.reuse_of {
                index::refresh(db)?;
                ensure!(
                    index::pool(db, id)? == prompt.pool_id(&post.id),
                    "Reuse requires the same shared prompt, mode and ordered choices"
                );
            }
            if let Some(parent) = &post.metadata.reply_to {
                let visible: bool = db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM question_public_posts WHERE id=?)",
                    [parent],
                    |r| r.get(0),
                )?;
                ensure!(visible, "Parent post unavailable");
            }
        }
        Some(Interaction::Answer(selection)) => {
            let id = post
                .metadata
                .reply_to
                .as_deref()
                .context("Missing question")?;
            index::refresh(db)?;
            let q = index::lookup(db, id)?;
            ensure!(selection.matches(&q), "Invalid answer");
            let answered: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM question_slots WHERE question=? AND author=?)",
                [index::pool(db, id)?, post.metadata.author.clone()],
                |r| r.get(0),
            )?;
            ensure!(
                !answered,
                "Already answered. Reopen the question to edit your answer."
            );
        }
        Some(Interaction::PollReport(_)) => bail!("Create poll reports from the local tally"),
    }
    Ok(())
}
impl Store {
    /// Check the local answer under the same writer lock as the insert.
    /// Remote peers can still produce conflicting roots during offline work.
    pub fn publish_question_post(
        &self,
        body: String,
        parent: Option<String>,
        interaction: Interaction,
        key: &str,
    ) -> Result<Document> {
        use sha2::{Digest, Sha256};
        ensure!(!key.is_empty() && key.len() <= 100, "Invalid request key");
        let request = format!("question:{key}");
        let digest = hex::encode(Sha256::digest(serde_json::to_vec(&(
            &body,
            &parent,
            &interaction,
        ))?));
        let post = Document::create_interactive(
            self.identity(),
            &self.name()?,
            body,
            parent,
            interaction,
        )?;
        self.write(|db| {
            if let Some(saved) = Self::request_in(self.root(), db, &request, &digest)? {
                return Ok(saved);
            }
            check_publish(db, &post)?;
            Self::insert(db, &post)?;
            db.execute(
                "INSERT INTO publish_requests VALUES(?,?,?)",
                rusqlite::params![request, digest, post.id],
            )?;
            self.publish_local(db, &post)?;
            Ok(post)
        })
    }

    pub fn question_prompt(&self, id: &str) -> Result<Prompt> {
        let db = self.connection()?;
        index::refresh(&db)?;
        index::lookup(&db, id)
    }

    /// Count one eligible public response per signer in this local question pool.
    pub fn question_totals(&self, id: &str) -> Result<Totals> {
        let db = self.connection()?;
        index::refresh(&db)?;
        index::totals(&db, id, &index::lookup(&db, id)?)
    }

    /// Capture membership and totals under the same store lock. Never truncate
    /// the membership list and then sign a tally over a larger set of posts.
    pub(crate) fn report_data(&self, id: &str) -> Result<(Prompt, Totals, Vec<String>)> {
        let db = self.connection()?;
        index::refresh(&db)?;
        let prompt = index::lookup(&db, id)?;
        let totals = index::totals(&db, id, &prompt)?;
        let pool = prompt.pool_id(id);
        let mut query = db.prepare_cached(
            "SELECT id FROM available_questions WHERE pool=? ORDER BY id LIMIT ?",
        )?;
        let ids = query
            .query_map(
                rusqlite::params![pool, crate::poll_report::MAX_QUESTIONS as i64 + 1],
                |r| r.get(0),
            )?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        ensure!(
            ids.len() <= crate::poll_report::MAX_QUESTIONS,
            "Too many question versions for a portable report"
        );
        Ok((prompt, totals, ids))
    }

    pub(crate) fn report_prompt(&self, id: &str, covered: &[String]) -> Result<Prompt> {
        let db = self.connection()?;
        index::refresh(&db)?;
        let prompt = index::lookup(&db, id)?;
        let pool = prompt.pool_id(id);
        for version in covered {
            ensure!(
                index::pool(&db, version)
                    .with_context(|| format!("Missing public question version {version}"))?
                    == pool,
                "Report combines unrelated polls"
            );
        }
        Ok(prompt)
    }

    pub fn question_badges(&self, ids: &[String]) -> Result<BTreeMap<String, Badge>> {
        ensure!(ids.len() <= 100, "Request at most 100 questions");
        let db = self.connection()?;
        index::refresh(&db)?;
        let me = self.identity().public_key();
        let mut query = db.prepare(
            "SELECT q.title,q.prompt,coalesce(t.total,0),s.author IS NOT NULL
             FROM available_questions q
             LEFT JOIN question_totals t ON t.question=q.pool
             LEFT JOIN question_slots s ON s.question=q.pool AND s.author=?
             WHERE q.id=?",
        )?;
        let mut badges = BTreeMap::new();
        for id in ids {
            let mut rows = query.query([&me, id])?;
            if let Some(row) = rows.next()? {
                let (askers, instances) = index::stats(&db, id)?;
                badges.insert(
                    id.clone(),
                    Badge {
                        askers,
                        instances,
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
