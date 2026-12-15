use crate::limits::Limits;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub data: PathBuf,
    pub host: std::net::IpAddr,
    pub port: u16,
    pub web: PathBuf,
    pub content: bool,
    pub media: bool,
    pub database_pool: u32,
    pub database_jobs: usize,
    pub uploads: usize,
    pub limits: Limits,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            data: ".local/tracker".into(),
            host: "127.0.0.1".parse().unwrap(),
            port: 8787,
            web: "dist-web".into(),
            content: true,
            media: true,
            database_pool: 8,
            database_jobs: 16,
            uploads: 2,
            limits: Limits::default(),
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
        config.validate()?;
        Ok(config)
    }
    pub fn at(root: &Path) -> Self {
        Self {
            data: root.into(),
            ..Self::default()
        }
    }
    pub fn validate(&self) -> Result<()> {
        self.limits.validate()?;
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
