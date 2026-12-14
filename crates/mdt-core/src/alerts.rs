//! Local-only delivery state. The public log is ordered by arrival, not peer clocks.
use crate::{Document, Reaction, Store, conversations::visible_post, document::valid_id};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Default, Debug, PartialEq)]
pub struct Alerts {
    pub replies: usize,
    pub likes: usize,
    pub quotes: usize,
    pub reposts: usize,
    pub bookmarks: usize,
}

impl Alerts {
    pub fn count(&self) -> usize {
        self.replies + self.likes + self.quotes + self.reposts + self.bookmarks
    }

    fn observe(&mut self, db: &Connection, event: Document, me: &str) -> Result<()> {
        let m = &event.metadata;
        if m.author == me || m.source.is_some() || m.revision.is_some() || event.is_withdrawal() {
            return Ok(());
        }
        let body = &event.body;
        let id = if let Some(parent) = &m.reply_to {
            parent.as_str()
        } else if let Some((_, rest)) = body.split_once("](mdt://post/") {
            rest.split(['/', ')']).next().unwrap_or_default()
        } else {
            return Ok(());
        };
        if !valid_id(id) {
            return Ok(());
        }
        let Some(target) = visible_post(db, id)? else {
            return Ok(());
        };
        if target.metadata.author != me {
            return Ok(());
        }
        if m.reply_to.is_some() {
            self.replies += 1;
        } else if body.starts_with(&format!("[Quote](mdt://post/{id})\n\n")) {
            self.quotes += 1;
        } else if m.attachments.is_empty() {
            let (kind, count) = if *body == Reaction::Like.body(&target) {
                ("like", &mut self.likes)
            } else if *body == Reaction::Repost.body(&target) {
                ("repost", &mut self.reposts)
            } else if *body == Reaction::Bookmark.body(&target) {
                ("bookmark", &mut self.bookmarks)
            } else {
                return Ok(());
            };
            *count += db.execute(
                "INSERT OR IGNORE INTO alert_reactions VALUES(?,?,?)",
                params![m.author, id, kind],
            )?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeliveryMode {
    #[default]
    Banner,
    Bell,
    Off,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AlertPreferences {
    pub replies: DeliveryMode,
    pub likes: DeliveryMode,
    pub quotes: DeliveryMode,
    pub reposts: DeliveryMode,
    pub bookmarks: DeliveryMode,
    pub following_only: bool,
    pub while_focused: bool,
    pub private_banners: bool,
    pub quiet: bool,
    pub start: u16,
    pub end: u16,
    pub paused_until: u64,
}

impl Default for AlertPreferences {
    fn default() -> Self {
        use DeliveryMode::Banner;
        Self {
            replies: Banner,
            likes: Banner,
            quotes: Banner,
            reposts: Banner,
            bookmarks: Banner,
            following_only: false,
            while_focused: false,
            private_banners: false,
            quiet: false,
            start: 22 * 60,
            end: 8 * 60,
            paused_until: 0,
        }
    }
}

impl AlertPreferences {
    fn from_db(db: &Connection) -> Result<Self> {
        let value: Option<String> = db
            .query_row("SELECT data FROM alert_preferences WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(value
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or_default())
    }

    fn filter(&self, alerts: &mut Alerts, banners_only: bool) {
        for (mode, count) in [
            (self.replies, &mut alerts.replies),
            (self.likes, &mut alerts.likes),
            (self.quotes, &mut alerts.quotes),
            (self.reposts, &mut alerts.reposts),
            (self.bookmarks, &mut alerts.bookmarks),
        ] {
            if mode == DeliveryMode::Off || (banners_only && mode == DeliveryMode::Bell) {
                *count = 0;
            }
        }
    }

    pub fn banners(&self, mut alerts: Alerts, focused: bool, now: u64, minute: u16) -> Alerts {
        let quiet = if self.start < self.end {
            (self.start..self.end).contains(&minute)
        } else {
            minute >= self.start || minute < self.end
        };
        if (focused && !self.while_focused) || now < self.paused_until || (self.quiet && quiet) {
            return Alerts::default();
        }
        self.filter(&mut alerts, true);
        alerts
    }
}

impl Store {
    pub fn alert_preferences(&self) -> Result<AlertPreferences> {
        let db = self.connection()?;
        AlertPreferences::from_db(&db)
    }

    pub fn save_alert_preferences(&self, prefs: &AlertPreferences) -> Result<()> {
        anyhow::ensure!(
            prefs.start < 1440 && prefs.end < 1440,
            "Choose a valid time"
        );
        self.connection()?.execute(
            "INSERT OR REPLACE INTO alert_preferences(id,data) VALUES(1,?)",
            [serde_json::to_string(prefs)?],
        )?;
        Ok(())
    }
}

fn cursor(db: &Connection) -> rusqlite::Result<Option<i64>> {
    db.query_row("SELECT seq FROM alert_cursor WHERE id=1", [], |r| r.get(0))
        .optional()
}

impl Store {
    pub fn alerts_enabled(&self) -> Result<bool> {
        let db = self.connection()?;
        Ok(cursor(&db)?.is_some())
    }

    pub fn enable_alerts(&self, enabled: bool) -> Result<()> {
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        if enabled {
            tx.execute(
                "INSERT OR IGNORE INTO alert_cursor SELECT 1,coalesce(max(seq),0) FROM public_log",
                [],
            )?;
        } else {
            tx.execute("DELETE FROM alert_cursor", [])?;
            tx.execute("DELETE FROM alert_reactions", [])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Claim a bounded batch before notifying. Multiple readers and restarts cannot replay it.
    pub fn take_alerts(&self) -> Result<Alerts> {
        let mut db = self.connection()?;
        let mut alerts = Alerts::default();
        let Some(after) = cursor(&db)? else {
            return Ok(alerts);
        };
        let through: i64 =
            db.query_row("SELECT coalesce(max(seq),0) FROM public_log", [], |r| {
                r.get(0)
            })?;
        if through <= after {
            return Ok(alerts);
        }
        let tx = db.transaction()?;
        let end: i64 = tx.query_row(
            "SELECT max(seq) FROM (SELECT seq FROM public_log WHERE seq>? ORDER BY seq LIMIT 512)",
            [after],
            |r| r.get(0),
        )?;
        let prefs = AlertPreferences::from_db(&tx)?;
        let me = self.identity().public_key();
        {
            let mut stmt = tx.prepare(&format!(
                "SELECT p.data FROM public_log l CROSS JOIN posts p ON p.id=l.post_id
                 WHERE l.seq>?1 AND l.seq<=?2 AND p.author<>?3 AND (NOT ?4 OR p.author IN (SELECT author FROM follows)) AND {}",
                crate::store::VISIBLE
            ))?;
            for row in stmt.query_map(params![after, end, me, prefs.following_only], |r| {
                r.get::<_, String>(0)
            })? {
                alerts.observe(&tx, serde_json::from_str(&row?)?, &me)?;
            }
        }
        tx.execute("UPDATE alert_cursor SET seq=? WHERE id=1", [end])?;
        tx.commit()?;
        prefs.filter(&mut alerts, false);
        Ok(alerts)
    }
}
