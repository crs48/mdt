use crate::limits::Limits;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub data: PathBuf,
    /// Keep public links from earlier formats readable on upgraded single-writer trackers.
    pub preserve_classic: bool,
    pub host: std::net::IpAddr,
    pub port: u16,
    pub web: PathBuf,
    pub content: bool,
    pub media: bool,
    pub database_pool: u32,
    pub database_jobs: usize,
    pub uploads: usize,
    pub limits: Limits,
    pub witness: Option<WitnessConfig>,
    pub communities: Vec<crate::communities::Community>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            data: ".local/tracker".into(),
            preserve_classic: false,
            host: "127.0.0.1".parse().unwrap(),
            port: 8787,
            web: "dist-web".into(),
            content: true,
            media: true,
            database_pool: 8,
            database_jobs: 16,
            uploads: 2,
            limits: Limits::default(),
            witness: None,
            communities: vec![],
        }
    }
}
impl Config {
    pub fn load() -> Result<Self> {
        let mut config: Self = match std::env::var_os("MDT_TRACKER_CONFIG") {
            Some(path) => {
                toml::from_str(&std::fs::read_to_string(path).context("Read tracker TOML")?)?
            }
            None => Self::default(),
        };
        for (name, path) in [
            ("MDT_TRACKER_DATA", &mut config.data),
            ("MDT_WEB_DIR", &mut config.web),
        ] {
            if let Some(value) = std::env::var_os(name) {
                *path = value.into();
            }
        }
        if let Ok(value) = std::env::var("HOST") {
            config.host = value.parse()?;
        }
        if let Ok(value) = std::env::var("PORT") {
            config.port = value.parse()?;
        }
        if let Ok(value) = std::env::var("MDT_CONTENT") {
            config.content = value.parse()?;
        }
        if let Ok(value) = std::env::var("MDT_MEDIA") {
            config.media = value.parse()?;
        }
        if let Ok(value) = std::env::var("MDT_WRITES_PER_MINUTE") {
            config.limits.writes_per_minute = value.parse()?;
        }
        if let Ok(value) = std::env::var("MDT_S3_MEDIA_BYTES") {
            config.limits.s3_media_bytes = value.parse()?;
        }
        if let Ok(slug) = std::env::var("MDT_COMMUNITY") {
            let scope = config.witness.get_or_insert_with(WitnessConfig::default);
            scope.community = slug;
            if let Ok(description) = std::env::var("MDT_COMMUNITY_DESCRIPTION") {
                scope.description = description;
            }
            if let Ok(tag) = std::env::var("MDT_COMMUNITY_TAG") {
                scope.required_tag = (!tag.is_empty()).then_some(tag);
            }
            if let Ok(ids) = std::env::var("MDT_COMMUNITY_AUTHORS") {
                scope.authors = ids
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            if let Ok(only) = std::env::var("MDT_WITNESS_ONLY") {
                scope.only = only.parse()?;
                if scope.only {
                    config.content = false;
                    config.media = false;
                }
            }
        }
        config.validate()?;
        Ok(config)
    }
    pub fn archive_path(&self) -> PathBuf {
        self.data.join(if self.preserve_classic {
            "archive-v5"
        } else {
            "archive"
        })
    }
    pub fn at(root: &Path) -> Self {
        Self {
            data: root.into(),
            ..Self::default()
        }
    }
    pub fn validate(&self) -> Result<()> {
        self.limits.validate()?;
        crate::communities::validate_directory(&self.communities)?;
        if let Some(witness) = &self.witness {
            witness.validate()?;
        }
        ensure!(
            (1..=64).contains(&self.database_pool),
            "Database pool must be 1–64"
        );
        ensure!(
            (1..=256).contains(&self.database_jobs),
            "Database jobs must be 1–256"
        );
        ensure!((1..=32).contains(&self.uploads), "Uploads must be 1–32");
        ensure!(
            self.content || !self.media,
            "Media custody requires content custody"
        );
        Ok(())
    }
}

/// An explicitly selected community. No crawl, discovery, media or custody is
/// necessary to witness posts. Admission is independent of cache permissions.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WitnessConfig {
    pub community: String,
    pub description: String,
    pub only: bool,
    pub interval_secs: u64,
    pub max_entries: u64,
    pub authors: std::collections::BTreeSet<String>,
    pub required_tag: Option<String>,
    pub peers: Vec<crate::witness::Endpoint>,
}
impl Default for WitnessConfig {
    fn default() -> Self {
        Self {
            community: String::new(),
            description: String::new(),
            only: false,
            interval_secs: 60,
            max_entries: 100_000,
            authors: Default::default(),
            required_tag: None,
            peers: Vec::new(),
        }
    }
}

impl WitnessConfig {
    pub(crate) fn validate(&self) -> Result<()> {
        use crate::witness::valid_community;
        crate::communities::validate_description(&self.description)?;
        ensure!(
            valid_community(&self.community),
            "Expected a lowercase witness community slug"
        );
        ensure!(
            (1..=3600).contains(&self.interval_secs)
                && (1..=1_000_000_000).contains(&self.max_entries),
            "Invalid witness interval or capacity"
        );
        ensure!(
            self.authors.len() <= 100_000
                && self
                    .authors
                    .iter()
                    .all(|id| mdt_core::document::valid_id(id)),
            "Invalid witness author allowlist"
        );
        ensure!(
            self.required_tag.as_deref().is_none_or(valid_community),
            "Invalid required tag"
        );
        ensure!(
            self.peers.len() <= 2,
            "Configure up to two checkpoint peers"
        );
        let mut keys = std::collections::BTreeSet::new();
        let mut origins = std::collections::BTreeSet::new();
        for peer in &self.peers {
            peer.validate()?;
            ensure!(
                keys.insert(&peer.key) && origins.insert(peer.origin.trim_end_matches('/')),
                "Duplicate checkpoint peer"
            );
        }
        Ok(())
    }

    pub(crate) fn accepts(&self, post: &mdt_core::Document) -> bool {
        (self.authors.is_empty() || self.authors.contains(&post.metadata.author))
            && self.required_tag.as_ref().is_none_or(|tag| {
                post.body
                    .split_whitespace()
                    .any(|word| word.strip_prefix('#') == Some(tag.as_str()))
            })
    }
}
