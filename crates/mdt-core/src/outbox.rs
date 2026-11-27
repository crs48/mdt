//! A post and its selected delivery plans share a durable journal transaction.
use crate::Store;
use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Destination {
    pub platform: String,
    pub account: String,
    pub payload: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingDelivery {
    pub post_id: String,
    pub platform: String,
    pub account: String,
    #[serde(skip_serializing)]
    pub payload: String,
    pub status: String,
    pub detail: Option<String>,
    pub url: Option<String>,
    pub attempts: u32,
}

pub(crate) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS social_outbox(
        post_id TEXT NOT NULL, platform TEXT NOT NULL,
        account TEXT NOT NULL, payload TEXT NOT NULL, status TEXT NOT NULL,
        detail TEXT, url TEXT, attempts INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY(post_id,platform));",
    )?;
    Ok(())
}

pub(crate) fn recover(db: &Connection) -> Result<()> {
    db.execute_batch("UPDATE social_outbox SET status='failed',detail='Interrupted before publishing; safe to retry.' WHERE status='preparing';
        UPDATE social_outbox SET status='uncertain',detail='The app stopped while publishing. Check the provider before retrying.' WHERE status='sending';")?;
    Ok(())
}

pub(crate) fn enqueue(db: &Connection, post_id: &str, destinations: &[Destination]) -> Result<()> {
    ensure!(destinations.len() <= 2, "At most two social destinations");
    let mut seen = std::collections::BTreeSet::new();
    for destination in destinations {
        ensure!(
            matches!(destination.platform.as_str(), "bluesky" | "x")
                && seen.insert(&destination.platform),
            "Invalid or repeated destination"
        );
        ensure!(
            !destination.account.is_empty() && destination.account.len() <= 2048,
            "Invalid destination account"
        );
        ensure!(
            destination.payload.len() <= 65536,
            "Delivery plan exceeds limit"
        );
        db.execute("INSERT INTO social_outbox(post_id,platform,account,payload,status) VALUES(?,?,?,?,'queued')",
            params![post_id,destination.platform,destination.account,destination.payload])?;
    }
    Ok(())
}

impl Store {
    pub fn social_outbox(&self) -> Result<Vec<PendingDelivery>> {
        self.social_deliveries(None)
    }
    pub fn social_post_outbox(&self, id: &str) -> Result<Vec<PendingDelivery>> {
        self.social_deliveries(Some(id))
    }
    fn social_deliveries(&self, id: Option<&str>) -> Result<Vec<PendingDelivery>> {
        let db = self.connection()?;
        Ok(db.prepare("SELECT post_id,platform,account,payload,status,detail,url,attempts FROM social_outbox WHERE (?1 IS NULL OR post_id=?1) ORDER BY rowid DESC LIMIT 200")?
            .query_map([id], |row| Ok(PendingDelivery { post_id: row.get(0)?,platform:row.get(1)?,account:row.get(2)?,payload:row.get(3)?,status:row.get(4)?,detail:row.get(5)?,url:row.get(6)?,attempts:row.get(7)? }))?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn delivery_state(
        &self,
        id: &str,
        platform: &str,
        status: &str,
        detail: Option<&str>,
        url: Option<&str>,
    ) -> Result<()> {
        ensure!(
            matches!(
                status,
                "preparing" | "sending" | "sent" | "failed" | "uncertain"
            ),
            "Invalid delivery state"
        );
        ensure!(
            detail.is_none_or(|v| v.len() <= 4096) && url.is_none_or(|v| v.len() <= 2048),
            "Delivery result exceeds limit"
        );
        self.write(|db| {
        if matches!(status, "failed" | "uncertain") && db.query_row("SELECT EXISTS(SELECT 1 FROM social_outbox WHERE post_id=? AND platform=? AND status='cancelled')", params![id,platform], |r| r.get::<_, bool>(0))? {
            return Ok(());
        }
        if matches!(status, "preparing" | "sending") {
            ensure!(!crate::withdrawals::contains(db, id)?, "Withdrawn content cannot be crossposted");
        }
        let changed = db.execute("UPDATE social_outbox SET status=?,detail=?,url=?,attempts=attempts+CASE WHEN ?='preparing' THEN 1 ELSE 0 END WHERE post_id=? AND platform=? AND status!='sent'",
            params![status,detail,url,status,id,platform])?;
        ensure!(changed == 1, "Delivery already completed or not found");
        Ok(())
        })
    }
}
