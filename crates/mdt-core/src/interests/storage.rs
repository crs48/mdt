//! Separate editable local documents from the disposable embedding index.
//! The profile directory has a single Store writer. The Store's interest lock
//! serializes read/modify/write across Tauri tasks without holding SQLite.
use super::{Action, Group, Interest, Model, Signal, Topic};
use crate::{document::valid_id, library};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

const ROOT: &str = ".mdt/private/interests";
const VECTOR_LIMIT: usize = 4 * 1024 * 1024;
const FILE_LIMIT: usize = 1024 * 1024;
const VERSION: u8 = 1;

#[derive(Serialize, Deserialize)]
struct Snapshot {
    version: u8,
    author: String,
    topics: Vec<Interest>,
    // Preserve explicit corrections if the supporting posts drop out of
    // the rolling window. Never retain their previous evidence or scores.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    inactive: BTreeMap<String, Correction>,
}

#[derive(Serialize, Deserialize)]
struct Correction {
    label: Option<String>,
    hidden: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Reads {
    pub enabled: bool,
    pub posts: BTreeMap<String, u64>,
}

#[derive(Serialize, Deserialize)]
struct History {
    version: u8,
    author: String,
    #[serde(flatten)]
    reads: Reads,
}

#[derive(Serialize, Deserialize)]
struct Index {
    fingerprint: String,
    model: Model,
}

pub(super) struct Files<'a> {
    pub root: &'a Path,
    pub author: &'a str,
}

fn valid_label(label: &str) -> bool {
    !label.trim().is_empty()
        && label.trim() == label
        && label.chars().count() <= 32
        && !label.contains([',', '\u{2028}', '\u{2029}'])
        && !label.chars().any(char::is_control)
}

impl Files<'_> {
    fn read<T: DeserializeOwned>(&self, name: &str, limit: usize) -> Result<Option<T>> {
        let path = library::checked_path(self.root, &Path::new(ROOT).join(name))?;
        if !path.try_exists()? {
            return Ok(None);
        }
        let bytes = library::read_bounded(&path, limit)?;
        Ok(Some(serde_json::from_slice(&bytes).with_context(|| {
            format!("Invalid {name}. Check the JSON in {ROOT} before refreshing.")
        })?))
    }

    fn save(&self, name: &str, value: &impl Serialize, limit: usize) -> Result<()> {
        let relative = Path::new(ROOT).join(name);
        let path = library::checked_path(self.root, &relative)?;
        let mut bytes = if name == "vectors.json" {
            serde_json::to_vec(value)?
        } else {
            serde_json::to_vec_pretty(value)?
        };
        bytes.push(b'\n');
        ensure!(bytes.len() <= limit, "Interest file exceeds size limit");
        if path.try_exists()? && library::read_bounded(&path, limit).is_ok_and(|v| v == bytes) {
            return Ok(());
        }
        library::create_directories(self.root, Path::new(ROOT))?;
        library::atomic_write(&path, &bytes, true)
    }

    pub fn reads(&self) -> Result<Reads> {
        let Some(history) = self.read::<History>("reads.json", FILE_LIMIT)? else {
            return Ok(Reads::default());
        };
        ensure!(
            history.version == VERSION && history.author == self.author,
            "Reading history belongs to a different identity or format"
        );
        ensure!(
            history.reads.posts.len() <= super::MAX_READS
                && history.reads.posts.keys().all(|id| valid_id(id)),
            "Invalid interest reading history"
        );
        Ok(if history.reads.enabled {
            history.reads
        } else {
            Reads::default()
        })
    }

    pub fn save_reads(&self, reads: Reads) -> Result<()> {
        self.save(
            "reads.json",
            &History {
                version: VERSION,
                author: self.author.to_owned(),
                reads,
            },
            FILE_LIMIT,
        )
    }

    pub fn model(&self, signals: &[Signal], declared: &[String], rebuild: bool) -> Result<Model> {
        // Signed IDs commit to the contents. Interaction kind and time can change
        // without changing the target, e.g. a later reply or a removed bookmark.
        let mut hash = Sha256::new();
        hash.update(b"mdt.interests.v1");
        hash.update(self.author);
        hash.update(serde_json::to_vec(declared)?);
        for signal in signals {
            hash.update(&signal.post.id);
            hash.update(&signal.kind);
            hash.update(signal.at.to_le_bytes());
            hash.update(Sha256::digest(signal.text.as_bytes()));
        }
        let fingerprint = hex::encode(hash.finalize());
        if !rebuild
            && let Ok(Some(index)) = self.read::<Index>("vectors.json", VECTOR_LIMIT)
            && index.fingerprint == fingerprint
        {
            return Ok(index.model);
        }
        let index = Index {
            fingerprint,
            model: Model::train(signals, declared),
        };
        self.save("vectors.json", &index, VECTOR_LIMIT)?;
        Ok(index.model)
    }

    pub fn update(
        &self,
        group: Group,
        topics: Vec<Topic>,
        action: Option<&Action>,
    ) -> Result<Vec<Interest>> {
        let name = match group {
            Group::Expressed => "expressed.json",
            Group::Engaged => "engaged.json",
        };
        let mut edits = BTreeMap::new();
        if let Some(previous) = self.read::<Snapshot>(name, FILE_LIMIT)? {
            ensure!(
                previous.version == VERSION && previous.author == self.author,
                "{name} belongs to a different identity or format"
            );
            edits = previous.inactive;
            for t in previous.topics {
                let label = (t.label != t.original).then_some(t.label);
                if label.is_some() || t.hidden {
                    edits.insert(
                        t.key,
                        Correction {
                            label,
                            hidden: t.hidden,
                        },
                    );
                }
            }
        }
        if let Some(Action::Edit {
            group: target,
            key,
            label,
            hidden,
        }) = action
            && *target == group
        {
            ensure!(
                topics.iter().any(|t| &t.key == key),
                "This topic changed. Refresh and try again."
            );
            edits.insert(
                key.clone(),
                Correction {
                    label: label.as_deref().map(|s| s.trim().to_string()),
                    hidden: *hidden,
                },
            );
        }
        ensure!(
            edits
                .values()
                .all(|v| v.label.as_deref().is_none_or(valid_label)),
            "Use one name with 1 to 32 characters and no commas"
        );
        let topics = topics
            .into_iter()
            .map(|t| {
                let edit = edits.remove(&t.key);
                let hidden = edit.as_ref().is_some_and(|e| e.hidden);
                let label = edit
                    .and_then(|e| e.label)
                    .unwrap_or_else(|| t.label.clone());
                Interest {
                    key: t.key,
                    original: t.label,
                    label,
                    hidden,
                    score: t.score,
                    recent: t.recent,
                    previous: t.previous,
                    evidence: t.evidence,
                }
            })
            .collect();
        let file = Snapshot {
            version: VERSION,
            author: self.author.to_owned(),
            topics,
            inactive: edits,
        };
        self.save(name, &file, FILE_LIMIT)?;
        Ok(file.topics)
    }
}
