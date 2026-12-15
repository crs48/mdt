use serde::{Deserialize, Serialize};

// One withdrawal for each retained (author, root) has dedicated capacity.
// Use the largest notice as the credit so replay is independent of listing order.
pub(crate) const ROOT_USAGE: &str = "
    SELECT EXISTS(SELECT 1 FROM revision_nodes WHERE author=$1 AND root=$2 AND status<>'withdrawal'),
        coalesce((SELECT max(d.bytes) FROM revision_nodes n JOIN documents d ON d.id=n.id
                  WHERE n.author=$1 AND n.root=$2 AND n.status='withdrawal'),0)";
pub(crate) const ADMISSION_USAGE: &str = "
    SELECT u.documents-c.records+(SELECT count(*) FROM pending_publications WHERE charge>0),
           u.bytes-c.bytes+coalesce((SELECT CAST(sum(charge) AS BIGINT) FROM pending_publications),0),
           EXISTS(SELECT 1 FROM pending_publications WHERE author=$1 AND root=$2 AND charge=0)
    FROM registry_usage u CROSS JOIN withdrawal_credit c";
#[cfg(feature = "server")]
pub(crate) const RESTORED_USAGE: &str = "
    SELECT u.documents-c.records,u.bytes-c.bytes FROM registry_usage u CROSS JOIN withdrawal_credit c";
pub(crate) const CREDIT: &str = "
    UPDATE withdrawal_credit SET records=records+$1,bytes=bytes+$2";

#[cfg(feature = "server")]
pub(crate) const INITIALIZE_MEDIA: &str =
    "INSERT INTO s3_media_usage VALUES(1,$1) ON CONFLICT(singleton) DO NOTHING";
#[cfg(feature = "server")]
pub(crate) const MEDIA_USAGE: &str = "SELECT bytes FROM s3_media_usage WHERE singleton=1";
#[cfg(feature = "server")]
pub(crate) const RESERVE_MEDIA: &str =
    "INSERT INTO s3_media_reservations VALUES($1) ON CONFLICT(hash) DO NOTHING";
#[cfg(feature = "server")]
pub(crate) const CHARGE_MEDIA: &str =
    "UPDATE s3_media_usage SET bytes=bytes+$1 WHERE singleton=1 AND bytes<=CAST($2 AS BIGINT)-$1";

pub(crate) struct RootUsage {
    pub present: bool,
    pub largest_notice: i64,
}
impl RootUsage {
    pub fn credit(&self, notice: bool, bytes: i64) -> (i64, i64) {
        match (self.present, notice) {
            (true, true) => (
                i64::from(self.largest_notice == 0),
                (bytes - self.largest_notice).max(0),
            ),
            (false, false) if self.largest_notice > 0 => (1, self.largest_notice),
            _ => (0, 0),
        }
    }
}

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
    pub s3_media_bytes: i64,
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
            s3_media_bytes: 512 * 1024 * 1024,
            writes_per_minute: 120,
        }
    }
}
impl Limits {
    pub(crate) fn check_usage(&self, records: i64, bytes: i64) -> anyhow::Result<()> {
        anyhow::ensure!(
            records <= self.documents && bytes <= self.document_bytes,
            "Public document cache capacity reached"
        );
        Ok(())
    }
    pub(crate) fn charge(
        &self,
        usage: (i64, i64, bool),
        root: &RootUsage,
        notice: bool,
        bytes: i64,
    ) -> anyhow::Result<i64> {
        let (used, size, reserved) = usage;
        if notice && root.present && root.largest_notice == 0 && !reserved {
            return Ok(0);
        }
        self.check_usage(used + 1, size + bytes)?;
        Ok(bytes)
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            [
                self.peers,
                self.providers,
                self.providers_per_peer,
                self.bindings,
                self.documents,
                self.document_bytes,
                self.s3_media_bytes,
            ]
            .into_iter()
            .all(|n| n > 0)
                && self.writes_per_minute > 0,
            "Tracker quotas must be positive"
        );
        Ok(())
    }
}
