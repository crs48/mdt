use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    Loopback,
    Netem,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub format: String,
    pub name: String,
    pub backend: Backend,
    pub seed: u64,
    pub readers: usize,
    pub providers: usize,
    pub posts: usize,
    pub rounds: usize,
    pub concurrency: usize,
    pub media_bytes: usize,
    pub pause_ms: u64,
    pub timeout_seconds: u64,
    pub request_timeout_seconds: u64,
    pub recovery: bool,
    pub delay_ms: u32,
    pub loss_percent: f64,
    pub rate_kbit: u32,
}

impl Scenario {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.format == "mdt.lab.v1", "Unsupported scenario format");
        ensure!(
            !self.name.is_empty() && self.name.len() <= 80,
            "Invalid scenario name"
        );
        ensure!(
            (1..=1024).contains(&self.readers) && (2..=8).contains(&self.providers),
            "Choose 1..1024 readers and 2..8 providers"
        );
        ensure!(
            (1..=128).contains(&self.posts) && (1..=1000).contains(&self.rounds),
            "Invalid post/round count"
        );
        ensure!(
            self.readers * self.posts * self.rounds <= 32768,
            "At most 32768 reader post copies"
        );
        ensure!(
            (1..=32).contains(&self.concurrency) && self.concurrency <= self.readers,
            "Invalid concurrency"
        );
        ensure!(
            self.media_bytes <= 1024 * 1024
                && self.media_bytes * self.posts * self.rounds <= 256 * 1024 * 1024,
            "Media exceeds per-file or per-profile lab budget"
        );
        ensure!(
            (1..=7200).contains(&self.timeout_seconds)
                && (1..=90).contains(&self.request_timeout_seconds),
            "Invalid time budget"
        );
        ensure!(
            self.pause_ms <= 60000
                && self.delay_ms <= 1000
                && self.loss_percent.is_finite()
                && (0.0..=20.0).contains(&self.loss_percent)
                && (64..=1_000_000).contains(&self.rate_kbit),
            "Invalid link or pause settings"
        );
        ensure!(
            self.backend == Backend::Netem || (self.delay_ms == 0 && self.loss_percent == 0.),
            "Link impairments require the netem backend"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scenarios_are_bounded_and_impairments_cannot_be_silently_ignored() {
        let mut scenario: Scenario =
            toml::from_str(include_str!("../../../tests/network/quick.toml")).unwrap();
        scenario.validate().unwrap();
        scenario.readers = 1024;
        scenario.rounds = 1000;
        assert!(scenario.validate().is_err());
        scenario.readers = 8;
        scenario.rounds = 1;
        scenario.loss_percent = 1.;
        assert!(scenario.validate().is_err());
        scenario.backend = Backend::Netem;
        scenario.validate().unwrap();
        scenario.loss_percent = f64::NAN;
        assert!(scenario.validate().is_err());
    }
}
