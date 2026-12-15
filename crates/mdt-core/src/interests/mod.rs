//! Derived, private interests. The only bridge to a public profile is the
//! normal draft editor, which takes plain labels explicitly selected by its author.
mod engine;
mod signals;
mod storage;

use self::{engine::Model, storage::Files};
use crate::{Document, Store, document::valid_id, now};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct Signal {
    post: Document,
    kind: String,
    at: u64,
    text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Evidence {
    pub id: String,
    pub kind: String,
    /// Seconds since the epoch. Old private bookmarks have no date.
    pub at: u64,
}

#[derive(Debug)]
struct Topic {
    key: String,
    label: String,
    score: f32,
    recent: u32,
    previous: u32,
    evidence: Vec<Evidence>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Interest {
    pub key: String,
    /// These two fields are user-editable. The remaining fields are derived.
    pub label: String,
    pub hidden: bool,
    pub original: String,
    pub score: f32,
    pub recent: u32,
    pub previous: u32,
    pub evidence: Vec<Evidence>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub declared: Vec<String>,
    pub expressed: Vec<Interest>,
    pub engaged: Vec<Interest>,
    pub tracking: bool,
    pub read_count: usize,
}

#[derive(Debug, Serialize)]
pub struct Related {
    pub mine: String,
    pub theirs: String,
}

#[derive(Debug, Serialize)]
pub struct Recommendation {
    pub post: Document,
    pub interests: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Comparison {
    pub related: Vec<Related>,
    pub recommendations: Vec<Recommendation>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Expressed,
    Engaged,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Edit {
        group: Group,
        key: String,
        label: Option<String>,
        hidden: bool,
    },
    TrackReads {
        enabled: bool,
    },
    ClearReads,
    Rebuild,
}

const MAX_READS: usize = 128;

impl Store {
    fn with_interests<T>(&self, f: impl FnOnce(&Files<'_>) -> Result<T>) -> Result<T> {
        let _guard = self
            .interest_lock
            .lock()
            .map_err(|_| anyhow::anyhow!("Interest files are unavailable"))?;
        f(&Files {
            root: self.root(),
            author: &self.identity().public_key(),
        })
    }

    /// Reading is opt-in per local identity. Reject external IDs and resolve
    /// revisions before recording. Revisiting refreshes one entry per root.
    pub fn interest_read_enabled(&self) -> Result<bool> {
        self.with_interests(|files| Ok(files.reads()?.enabled))
    }

    pub fn record_interest_read(&self, id: &str) -> Result<bool> {
        self.with_interests(|files| {
            let mut reads = files.reads()?;
            if !reads.enabled || !valid_id(id) {
                return Ok(false);
            }
            let Some(root) = signals::readable_root(self, id)? else {
                return Ok(false);
            };
            if reads.posts.len() == MAX_READS
                && !reads.posts.contains_key(&root)
                && let Some(oldest) = reads
                    .posts
                    .iter()
                    .min_by_key(|(_, at)| **at)
                    .map(|(id, _)| id.clone())
            {
                reads.posts.remove(&oldest);
            }
            reads.posts.insert(root, now());
            files.save_reads(reads)?;
            Ok(true)
        })
    }

    /// Do not trust IDs from a private JSON file. Re-check visibility and load
    /// the signed source at the moment someone opens an explanation.
    pub fn interest_post(&self, id: &str) -> Result<Document> {
        ensure!(
            valid_id(id) && signals::eligible(self, id)?,
            "This post is no longer available"
        );
        self.get(id)?.context("This post is no longer available")
    }

    fn infer(
        &self,
        files: &Files<'_>,
        bookmarks: &[String],
        action: Option<Action>,
    ) -> Result<(Report, Model)> {
        let mut reads = files.reads()?;
        if matches!(action, Some(Action::TrackReads { .. } | Action::ClearReads)) {
            if let Some(Action::TrackReads { enabled }) = action {
                reads.enabled = enabled;
            }
            if !reads.enabled || matches!(action, Some(Action::ClearReads)) {
                reads.posts.clear();
            }
            files.save_reads(reads)?;
            reads = files.reads()?;
        }
        let declared = self.profile_summary(files.author)?.interests;
        let inputs = signals::gather(self, files.author, &reads.posts, bookmarks)?;
        let model = files.model(&inputs, &declared, matches!(action, Some(Action::Rebuild)))?;
        let (writing, interactions): (Vec<_>, Vec<_>) = inputs
            .into_iter()
            .partition(|s| matches!(s.kind.as_str(), "post" | "reply" | "question" | "answer"));
        let at = now();
        let expressed = files.update(
            Group::Expressed,
            model.topics(&writing, at),
            action.as_ref(),
        )?;
        let engaged = files.update(
            Group::Engaged,
            model.topics(&interactions, at),
            action.as_ref(),
        )?;
        Ok((
            Report {
                declared,
                expressed,
                engaged,
                tracking: reads.enabled,
                read_count: reads.posts.len(),
            },
            model,
        ))
    }

    pub fn private_interests(
        &self,
        bookmarks: &[String],
        action: Option<Action>,
    ) -> Result<Report> {
        self.with_interests(|files| {
            self.infer(files, bookmarks, action)
                .map(|(report, _)| report)
        })
    }

    /// Related labels come from the two public profiles. Private signals only
    /// personalize the recommendations shown to the viewer on this device.
    pub fn interest_comparison(&self, author: &str, bookmarks: &[String]) -> Result<Comparison> {
        ensure!(
            valid_id(author) && author != self.identity().public_key(),
            "Select another profile"
        );
        let theirs = self.profile_summary(author)?.interests;
        let (mine, model) = self.with_interests(|files| self.infer(files, bookmarks, None))?;
        let related = model.related(&mine.declared, &theirs);
        let labels = mine.labels();
        let recommendations = if labels.is_empty() {
            vec![]
        } else {
            let posts = signals::gather(self, author, &BTreeMap::new(), &[])?;
            self.suggest(&model, &labels, &posts)
        };
        Ok(Comparison {
            related,
            recommendations,
        })
    }

    /// Keep personal ranking separate from the shareable feed plan and the
    /// chronological cursor. The caller supplies just the currently loaded IDs.
    pub fn interest_picks(
        &self,
        ids: &[String],
        bookmarks: &[String],
        topic: Option<&str>,
    ) -> Result<Picks> {
        let (mine, model) = self.with_interests(|files| self.infer(files, bookmarks, None))?;
        let topics = mine.labels();
        let selected = match topic {
            None => topics.as_slice(),
            Some(label) => topics
                .iter()
                .find(|s| *s == label)
                .map_or(&[][..], std::slice::from_ref),
        };
        let recommendations = if selected.is_empty() {
            vec![]
        } else {
            self.suggest(&model, selected, &signals::candidates(self, ids)?)
        };
        Ok(Picks {
            topics,
            recommendations,
        })
    }

    fn suggest(&self, model: &Model, labels: &[String], posts: &[Signal]) -> Vec<Recommendation> {
        model
            .recommend(labels, posts)
            .into_iter()
            .take(3)
            .filter_map(|(id, interests)| {
                let post = self.interest_post(&id).ok()?;
                Some(Recommendation { post, interests })
            })
            .collect()
    }
}

#[derive(Debug, Serialize)]
pub struct Picks {
    pub topics: Vec<String>,
    pub recommendations: Vec<Recommendation>,
}

impl Report {
    fn labels(self) -> Vec<String> {
        let mut personal: Vec<_> = self
            .expressed
            .into_iter()
            .chain(self.engaged)
            .filter(|topic| !topic.hidden)
            .collect();
        personal.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut labels = self.declared;
        labels.extend(personal.into_iter().map(|topic| topic.label));
        let mut seen = BTreeSet::new();
        labels.retain(|label| seen.insert(label.to_lowercase()));
        labels
    }
}
