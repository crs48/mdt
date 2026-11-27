use serde::{Deserialize, Serialize};

/// Deployment quotas, independent of protocol validation limits.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub peers: i64,
    pub providers: i64,
    pub providers_per_peer: i64,
    pub bindings: i64,
    pub documents: i64,
    pub document_bytes: i64,
    pub writes_per_minute: u32,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            peers: 10_000,
            providers: 1_000_000,
            providers_per_peer: 100_000,
            bindings: 160_000,
            documents: 100_000,
            document_bytes: 512 * 1024 * 1024,
            writes_per_minute: 120,
        }
    }
}
impl Limits {
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            [
                self.peers,
                self.providers,
                self.providers_per_peer,
                self.bindings,
                self.documents,
                self.document_bytes
            ]
            .into_iter()
            .all(|n| n > 0)
                && self.writes_per_minute > 0,
            "Tracker quotas must be positive"
        );
        Ok(())
    }
}
