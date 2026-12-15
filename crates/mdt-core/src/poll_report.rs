//! A peer can sign a snapshot of the public answers it currently sees.
//! The signature authenticates the claim. Different peers may see overlapping
//! sets of respondents, so reports must stay separate from every other tally.
use crate::{Document, Store, catalog::Catalog, document::valid_id, now, questions::Prompt};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const PREFIX: &str = "<!--mdt-poll-report:";
const SCOPE: &str = "public_local";
const FILE_LIMIT: usize = 16 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    v: u8,
    scope: String,
    respondents: u64,
    counts: BTreeMap<String, u64>,
    unresolved: u64,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct VerifiedReport {
    pub id: String,
    pub question_id: String,
    pub author: String,
    pub name: String,
    /// Unix seconds asserted by the reporting peer. Show this even for old snapshots.
    pub created_at: u64,
    pub scope: String,
    pub respondents: u64,
    pub counts: BTreeMap<String, u64>,
    pub unresolved: u64,
}

impl Snapshot {
    /// The v1 convention fixes option order in the readable text and sorts
    /// the machine-readable map by ID. Comparing the two also rejects duplicate
    /// keys, unexpected fields and misleading fallback text.
    fn render(&self, prompt: &Prompt) -> Result<String> {
        ensure!(
            self.v == 1 && self.scope == SCOPE,
            "Unsupported report scope or version"
        );
        ensure!(
            matches!(prompt.mode.as_str(), "single" | "multiple"),
            "Only choice questions support poll reports"
        );
        ensure!(
            self.counts.len() == prompt.options.len()
                && prompt
                    .options
                    .iter()
                    .all(|o| self.counts.contains_key(&o.id)),
            "Report choices do not match this question"
        );
        ensure!(
            self.respondents <= 9_007_199_254_740_991
                && self.unresolved <= 9_007_199_254_740_991
                && self.counts.values().all(|&n| n <= self.respondents),
            "Invalid report counts"
        );
        // Up to 20 safe integers fit in a u64.
        let total = self.counts.values().sum::<u64>();
        ensure!(
            total == self.respondents || (prompt.mode == "multiple" && total > self.respondents),
            "Report totals disagree with the response count"
        );
        let header = serde_json::to_string(self)?;
        // Indented Markdown code keeps labels literal. Prompt validation disallows
        // control characters, so a label cannot escape onto a new line.
        let rows = prompt
            .options
            .iter()
            .map(|o| format!("    {}  {}", self.counts[&o.id], o.label))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(format!(
            "{PREFIX}{header}-->\n\n## Poll results from one device\n\nPublic respondents: {}\n\n{rows}\n\nUnresolved responses excluded: {}\n\nOther devices may see different answers. Counts can overlap.",
            self.respondents, self.unresolved
        ))
    }
}

impl Store {
    fn poll_snapshot(&self, question_id: &str) -> Result<Document> {
        let prompt = self.question_prompt(question_id)?;
        let totals = self.question_totals(question_id)?;
        let snapshot = Snapshot {
            v: 1,
            scope: SCOPE.into(),
            respondents: totals.total,
            counts: totals.counts,
            unresolved: totals.unresolved,
        };
        Document::create(
            self.identity(),
            &self.name()?,
            snapshot.render(&prompt)?,
            Some(question_id.into()),
            None,
        )
    }

    /// Create a portable signed file without writing a post, changing the
    /// local feed or advertising the report.
    pub fn sign_poll_report(&self, question_id: &str) -> Result<String> {
        self.poll_snapshot(question_id)?.to_markdown()
    }

    /// Publish an immutable snapshot as an ordinary, attachment-free reply.
    /// Retrying a key keeps the original result even after the tally changes.
    pub fn publish_poll_report(&self, question_id: &str, key: &str) -> Result<Document> {
        ensure!(valid_id(question_id), "Invalid question ID");
        ensure!(
            !key.is_empty() && key.len() <= 100 && !key.chars().any(char::is_control),
            "Invalid report request key"
        );
        let request = format!("poll-report:{key}");
        let post = self.poll_snapshot(question_id)?;
        self.write(|db| {
            // The exact question ID is already a digest of the entire request.
            if let Some(saved) = Self::request_in(self.root(), db, &request, question_id)? {
                ensure!(
                    !crate::withdrawals::contains(db, &saved.id)?,
                    "Report withdrawn"
                );
                return Ok(saved);
            }
            ensure!(
                !crate::withdrawals::contains(db, question_id)?,
                "Question withdrawn"
            );
            Self::insert(db, &post, true)?;
            db.execute(
                "INSERT INTO publish_requests VALUES(?,?,?)",
                rusqlite::params![request, question_id, post.id],
            )?;
            db.execute(
                "INSERT INTO outbox VALUES(?,'mdt','available',NULL)",
                [&post.id],
            )?;
            Ok(post)
        })
    }

    /// Check an explicitly supplied file without retaining it or fetching ballots.
    /// The caller supplies the trusted key separately, never from the file itself.
    pub fn verify_poll_report(
        &self,
        question_id: &str,
        expected_author: &str,
        file: &str,
    ) -> Result<VerifiedReport> {
        ensure!(file.len() <= FILE_LIMIT, "Report exceeds 16 KiB");
        self.check_poll_report(question_id, expected_author, Document::from_markdown(file)?)
    }

    /// Read an exact public report already received through sync or an ID fetch.
    pub fn read_poll_report(
        &self,
        question_id: &str,
        expected_author: &str,
        report_id: &str,
    ) -> Result<VerifiedReport> {
        let post = Catalog::open(self.root())?
            .document(report_id, false)?
            .context("Public report unavailable on this device")?;
        ensure!(
            post.to_markdown()?.len() <= FILE_LIMIT,
            "Report exceeds 16 KiB"
        );
        self.check_poll_report(question_id, expected_author, post)
    }

    fn check_poll_report(
        &self,
        question_id: &str,
        expected_author: &str,
        post: Document,
    ) -> Result<VerifiedReport> {
        let m = &post.metadata;
        ensure!(m.author == expected_author, "Unexpected report signer");
        ensure!(
            m.reply_to.as_deref() == Some(question_id),
            "Report belongs to a different question"
        );
        ensure!(
            m.source.is_none() && m.revision.is_none() && m.attachments.is_empty(),
            "A report must be an original native reply without attachments"
        );
        ensure!(m.created_at <= now() + 300, "Report is dated in the future");
        ensure!(
            !self.is_blocked(expected_author)?,
            "Report signer is blocked"
        );
        ensure!(!self.document_withdrawn(&post)?, "Report withdrawn");
        let prompt = self.question_prompt(question_id)?;
        let (json, _) = post
            .body
            .strip_prefix(PREFIX)
            .and_then(|s| s.split_once("-->\n\n"))
            .context("Missing poll report marker")?;
        let snapshot: Snapshot = serde_json::from_str(json).context("Malformed poll report")?;
        ensure!(
            post.body == snapshot.render(&prompt)?,
            "Inconsistent poll report"
        );
        Ok(VerifiedReport {
            id: post.id,
            question_id: question_id.into(),
            author: post.metadata.author,
            name: post.metadata.name,
            created_at: post.metadata.created_at,
            scope: snapshot.scope,
            respondents: snapshot.respondents,
            counts: snapshot.counts,
            unresolved: snapshot.unresolved,
        })
    }
}
