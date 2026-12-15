//! Suggestions are advisory. Only a complete signed, shared definition has
//! voting semantics. Neither fuzzy scores nor the local search index sync.
use super::{OptionLabel, Prompt, index};
use crate::Store;
use anyhow::{Result, ensure};
use rusqlite::params;
use serde::Serialize;

#[derive(Serialize)]
pub struct QuestionMatch {
    pub id: String,
    pub name: String,
    pub prompt: Prompt,
    pub total: u64,
    pub askers: u64,
    pub answered: bool,
    pub exact: bool,
}

fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}

impl Store {
    /// Accept partially written choices for discovery. Reuse must still pass
    /// the full equality and visibility checks at publication.
    pub fn question_matches(
        &self,
        text: &str,
        mode: &str,
        options: Vec<OptionLabel>,
    ) -> Result<Vec<QuestionMatch>> {
        ensure!(
            text.len() <= 1200
                && matches!(mode, "text" | "single" | "multiple")
                && options.len() <= 20
                && options
                    .iter()
                    .all(|o| o.id.len() <= 32 && o.label.len() <= 120),
            "Invalid question search"
        );
        let text = text.trim();
        if text.is_empty() {
            return Ok(vec![]);
        }
        let draft = Prompt {
            prompt: text.into(),
            scope: "shared".into(),
            reuse_of: None,
            v: 1,
            mode: mode.into(),
            options,
        };
        let exact = draft.fingerprint();
        let db = self.connection()?;
        index::refresh(&db)?;
        // The content fingerprint is authoritative, even for emoji-only text.
        // Ranking below is only for suggestions. Never use it to assign a vote.
        let mut candidates = vec![exact.clone()];
        let words = tokens(text);
        if !words.is_empty() && text.chars().count() >= 3 {
            // Only word tokens reach MATCH. Punctuation and query operators
            // typed in the composer cannot change the expression.
            let query = words
                .iter()
                .take(12)
                .map(|w| format!("\"{w}\"*"))
                .collect::<Vec<_>>()
                .join(" OR ");
            let mut search = db.prepare_cached(
                "SELECT t.fingerprint,t.title FROM question_search
                 JOIN question_terms t ON t.num=question_search.rowid
                 WHERE question_search MATCH ? AND t.fingerprint<>?
                 ORDER BY rank LIMIT 48",
            )?;
            let mut rows = search.query(params![query, exact])?;
            while let Some(row) = rows.next()? {
                let other = tokens(&row.get::<_, String>(1)?);
                if words == other {
                    candidates.insert(1, row.get(0)?);
                } else if related(&words, &other) {
                    candidates.push(row.get(0)?);
                }
            }
        }

        // Fetch only the chosen representatives. Prefer the original post
        // when available. Re-check visibility even on an exact hit.
        let me = self.identity().public_key();
        let mut details = db.prepare_cached(
            "SELECT q.id, json_extract(p.data,'$.metadata.name'),q.prompt,coalesce(t.total,0),
               s.author IS NOT NULL, stats.askers
             FROM available_questions q JOIN posts p ON p.id=q.id
             JOIN question_pools stats ON stats.pool=q.pool
             LEFT JOIN question_totals t ON t.question=q.pool
             LEFT JOIN question_slots s ON s.question=q.pool AND s.author=?1
             WHERE q.fingerprint=?2 AND q.current=1 AND q.pool<>q.id
             ORDER BY json_extract(q.prompt,'$.reuse_of') IS NOT NULL,q.created,q.id LIMIT 1",
        )?;
        let mut matches = Vec::new();
        for fingerprint in candidates {
            let mut rows = details.query(params![me, fingerprint])?;
            if let Some(row) = rows.next()? {
                matches.push(QuestionMatch {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    prompt: serde_json::from_str(row.get_ref(2)?.as_str()?)?,
                    total: u64::from(row.get::<_, u32>(3)?),
                    answered: row.get(4)?,
                    askers: u64::from(row.get::<_, u32>(5)?),
                    exact: fingerprint == exact,
                });
                if matches.len() == 3 {
                    break;
                }
            }
        }
        Ok(matches)
    }
}

// Common opening words alone ("Would you...") produce too much noise. This
// lexical filter never changes the meaning of an answer or a question.
fn related(words: &[String], other: &[String]) -> bool {
    let mut hits = 0;
    let mut meaningful = false;
    for word in words {
        if other.iter().any(|s| s.starts_with(word.as_str())) {
            hits += 1;
            meaningful |= !matches!(
                word.as_str(),
                "a" | "an"
                    | "and"
                    | "are"
                    | "can"
                    | "do"
                    | "for"
                    | "how"
                    | "i"
                    | "if"
                    | "in"
                    | "is"
                    | "it"
                    | "of"
                    | "on"
                    | "or"
                    | "should"
                    | "the"
                    | "to"
                    | "what"
                    | "when"
                    | "where"
                    | "which"
                    | "who"
                    | "why"
                    | "will"
                    | "would"
                    | "you"
                    | "your"
            );
        }
    }
    meaningful
        && (other.starts_with(words)
            || hits >= 2 && hits * 2 >= words.len()
            || words.len() == 1 && hits == 1 && words[0].chars().count() >= 4)
}
