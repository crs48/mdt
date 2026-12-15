//! A bounded shared projection. Writes serialize under one advisory transaction
//! lock to preserve quotas and ancestry; this is not a partitioned global index.
use crate::{
    limits::{self, Limits, RootUsage},
    protocol::{AccountQuery, Announcement, Binding, Match, SearchPage},
};
use anyhow::{Context, Result, ensure};
use mdt_core::circle_mail::{Envelope, MailItem, PAGE, ReadInbox, inbox};
use mdt_core::{Document, document::valid_id};
use postgres_native_tls::MakeTlsConnector;
use r2d2_postgres::{
    PostgresConnectionManager,
    postgres::{self, GenericClient, Transaction},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

type Pool = r2d2::Pool<PostgresConnectionManager<MakeTlsConnector>>;
pub struct Postgres {
    pool: Option<Pool>,
    limits: Limits,
}
const WRITER: i64 = 0x4d445401;
impl Postgres {
    pub fn open(url: &str, size: u32, limits: Limits) -> Result<Self> {
        limits.validate()?;
        ensure!(
            size >= 2,
            "PostgreSQL requires at least two pool connections"
        );
        let mut config: postgres::Config = url.parse().context("Invalid MDT_DATABASE_URL")?;
        if let Ok(mode) = std::env::var("MDT_PG_TLS") {
            config.ssl_mode(match mode.as_str() {
                "disable" => postgres::config::SslMode::Disable,
                "require" => postgres::config::SslMode::Require,
                _ => anyhow::bail!("MDT_PG_TLS must be disable or require"),
            });
        }
        config.connect_timeout(std::time::Duration::from_secs(10));
        config.options("-c statement_timeout=15000 -c lock_timeout=5000");
        // Verification stays enabled. Private plaintext networks must explicitly
        // request sslmode=disable; certificate checks are never silently bypassed.
        let mut tls = native_tls::TlsConnector::builder();
        if let Some(path) = std::env::var_os("MDT_PG_CA") {
            let pem = std::fs::read(path)?;
            for certificate in rustls_pemfile::certs(&mut &pem[..]) {
                tls.add_root_certificate(native_tls::Certificate::from_der(&certificate?)?);
            }
        }
        let manager = PostgresConnectionManager::new(config, MakeTlsConnector::new(tls.build()?));
        let pool = Pool::builder()
            .max_size(size)
            .min_idle(Some(1))
            .connection_timeout(std::time::Duration::from_secs(10))
            .build(manager)?;
        let mut db = pool.get()?;
        let mut tx = db.transaction()?;
        lock(&mut tx)?;
        tx.batch_execute(include_str!("postgres.sql"))?;
        tx.batch_execute(include_str!("admission.sql"))?;
        ensure!(
            tx.query_one("SELECT max(version) FROM tracker_schema", &[])?
                .get::<_, i32>(0)
                == 1,
            "Unsupported tracker PostgreSQL schema version"
        );
        tx.commit()?;
        Ok(Self {
            pool: Some(pool),
            limits,
        })
    }
    fn pool(&self) -> &Pool {
        self.pool.as_ref().expect("PostgreSQL pool is live")
    }

    pub fn put_mail(&self, m: &Envelope) -> Result<()> {
        crate::circle_mail::verify_envelope(m)?;
        let data = serde_json::to_string(m)?;
        let mut db = self.pool().get()?;
        let mut tx = db.transaction()?;
        lock(&mut tx)?;
        serving(&mut tx)?;
        let previous: Option<i64> = tx
            .query_opt(
                "SELECT revision FROM circle_mail WHERE inbox=$1 AND slot=$2",
                &[&m.inbox, &m.slot],
            )?
            .map(|r| r.get(0));
        if previous.is_some_and(|rev| rev >= m.revision) {
            return Ok(());
        }
        if previous.is_none() {
            let count: i64 = tx
                .query_one(
                    "SELECT count(*) FROM (SELECT 1 FROM circle_mail WHERE inbox=$1 LIMIT 512) t",
                    &[&m.inbox],
                )?
                .get(0);
            let total: i64 = tx
                .query_one("SELECT count(*) FROM circle_mail", &[])?
                .get(0);
            // Reserve the maximum envelope size for each occupied slot.
            let capacity = (self.limits.document_bytes / 34000).min(self.limits.documents);
            ensure!(
                count < 512 && total < capacity,
                "Encrypted mailbox capacity reached"
            );
        }
        tx.execute(
            "DELETE FROM circle_mail WHERE inbox=$1 AND slot=$2",
            &[&m.inbox, &m.slot],
        )?;
        tx.execute(
            "INSERT INTO circle_mail(inbox,slot,revision,data) VALUES($1,$2,$3,$4)",
            &[&m.inbox, &m.slot, &m.revision, &data],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn read_mail(&self, r: &ReadInbox) -> Result<Vec<MailItem>> {
        crate::circle_mail::verify_read(r, mdt_core::now())?;
        let address = inbox(&r.author);
        let rows: Vec<(i64, String)> = self.pool().get()?
            .query("SELECT cursor,data FROM circle_mail WHERE inbox=$1 AND cursor>$2 ORDER BY cursor LIMIT $3",
                    &[&address, &r.after, &(PAGE as i64)])?
            .into_iter().map(|row| (row.get(0), row.get(1))).collect();
        rows.into_iter()
            .map(|(cursor, data)| {
                Ok(MailItem {
                    cursor,
                    envelope: serde_json::from_str(&data)?,
                })
            })
            .collect()
    }
    pub fn ready(&self) -> Result<()> {
        ensure!(
            self.pool()
                .get()?
                .query_one("SELECT ready FROM tracker_control", &[])?
                .get::<_, bool>(0),
            "Tracker recovery in progress"
        );
        Ok(())
    }
    pub fn begin_recovery(&self) -> Result<RecoveryGuard> {
        let mut connection = self.pool().get()?;
        let acquired: bool = connection
            .query_one("SELECT pg_try_advisory_lock($1)", &[&(WRITER + 1)])?
            .get(0);
        ensure!(acquired, "Another recovery is already running");
        let mut guard = RecoveryGuard {
            connection: Some(connection),
        };
        let mut tx = guard.connection.as_mut().unwrap().transaction()?;
        lock(&mut tx)?;
        tx.execute("UPDATE tracker_control SET ready=false", &[])?;
        tx.commit()?;
        Ok(guard)
    }
    pub fn set_ready(&self, ready: bool) -> Result<()> {
        self.pool()
            .get()?
            .execute("UPDATE tracker_control SET ready=$1", &[&ready])?;
        Ok(())
    }
    pub fn document_count(&self) -> Result<i64> {
        Ok(self
            .pool()
            .get()?
            .query_one("SELECT documents FROM registry_usage", &[])?
            .get(0))
    }
    pub fn write_budget(&self) -> Result<()> {
        let limit = i64::from(self.limits.writes_per_minute);
        let result = self.pool().get()?.query_opt("UPDATE tracker_control SET budget_used=CASE WHEN budget_start <= extract(epoch FROM now())::bigint-60 THEN 1 ELSE budget_used+1 END, budget_start=CASE WHEN budget_start <= extract(epoch FROM now())::bigint-60 THEN extract(epoch FROM now())::bigint ELSE budget_start END WHERE ready AND (budget_start <= extract(epoch FROM now())::bigint-60 OR budget_used < $1) RETURNING singleton", &[&limit])?;
        ensure!(
            result.is_some(),
            "Tracker write capacity reached or recovery in progress"
        );
        Ok(())
    }
    pub fn announce(&self, value: &Announcement, now: u64) -> Result<()> {
        value.verify(now)?;
        let p = &value.presence;
        let mut db = self.pool().get()?;
        let mut tx = db.transaction()?;
        lock(&mut tx)?;
        serving(&mut tx)?;
        let previous = tx.query_opt("SELECT issued FROM presence WHERE author=$1", &[&p.author])?;
        ensure!(
            previous
                .as_ref()
                .is_none_or(|r| r.get::<_, i64>(0) <= p.issued_at as i64),
            "Stale presence replay"
        );
        let last: i64 = tx
            .query_one("SELECT last_gc FROM registry_usage", &[])?
            .get(0);
        if now.saturating_sub(last as u64) >= 60 {
            let cutoff = now.saturating_sub(86400) as i64;
            let removed = tx.query("DELETE FROM providers WHERE (post_id,author) IN (SELECT r.post_id,r.author FROM providers r JOIN presence p ON p.author=r.author WHERE p.expires<$1 LIMIT 2048) RETURNING author", &[&cutoff])?;
            let mut by_author = BTreeMap::<String, i64>::new();
            for row in &removed {
                *by_author.entry(row.get(0)).or_default() += 1;
            }
            for (author, count) in by_author {
                tx.execute(
                    "UPDATE provider_usage SET entries=entries-$1 WHERE author=$2",
                    &[&count, &author],
                )?;
            }
            tx.execute("DELETE FROM provider_usage WHERE entries=0", &[])?;
            let peers = tx.execute("DELETE FROM presence WHERE author IN (SELECT p.author FROM presence p WHERE p.expires<$1 AND NOT EXISTS(SELECT 1 FROM providers r WHERE r.author=p.author) LIMIT 128)", &[&cutoff])? as i64;
            tx.execute(
                "UPDATE registry_usage SET providers=providers-$1,peers=peers-$2,last_gc=$3",
                &[&(removed.len() as i64), &peers, &(now as i64)],
            )?;
        }
        let inserted = tx.execute(
            "INSERT INTO presence VALUES($1,$2,$3,$4) ON CONFLICT DO NOTHING",
            &[
                &p.author,
                &(p.issued_at as i64),
                &(p.expires_at as i64),
                &serde_json::to_string(value)?,
            ],
        )? as i64;
        tx.execute(
            "UPDATE presence SET issued=$2,expires=$3,data=$4 WHERE author=$1",
            &[
                &p.author,
                &(p.issued_at as i64),
                &(p.expires_at as i64),
                &serde_json::to_string(value)?,
            ],
        )?;
        let mut count = 0i64;
        for id in &p.posts {
            count += tx.execute(
                "INSERT INTO providers VALUES($1,$2) ON CONFLICT DO NOTHING",
                &[id, &p.author],
            )? as i64;
        }
        tx.execute("INSERT INTO provider_usage VALUES($1,$2) ON CONFLICT(author) DO UPDATE SET entries=provider_usage.entries+excluded.entries", &[&p.author,&count])?;
        let row = tx.query_one("UPDATE registry_usage SET peers=peers+$1,providers=providers+$2 RETURNING peers,providers", &[&inserted,&count])?;
        ensure!(
            row.get::<_, i64>(0) <= self.limits.peers
                && row.get::<_, i64>(1) <= self.limits.providers,
            "Tracker peer or inventory capacity reached"
        );
        let own: i64 = tx
            .query_one(
                "SELECT entries FROM provider_usage WHERE author=$1",
                &[&p.author],
            )?
            .get(0);
        ensure!(
            own <= self.limits.providers_per_peer,
            "Tracker inventory capacity reached"
        );
        tx.commit()?;
        Ok(())
    }
    pub fn bind_verified(&self, binding: &Binding) -> Result<()> {
        AccountQuery {
            platform: binding.platform.clone(),
            account: binding.account.clone(),
        }
        .validate()?;
        ensure!(
            valid_id(&binding.author) && binding.handle.len() <= 253,
            "Invalid verified binding"
        );
        let mut db = self.pool().get()?;
        let mut tx = db.transaction()?;
        lock(&mut tx)?;
        serving(&mut tx)?;
        let removed=tx.execute("DELETE FROM bindings WHERE (platform,account,author) IN (SELECT platform,account,author FROM bindings WHERE expires<=$1 LIMIT 512)", &[&(mdt_core::now() as i64)])? as i64;
        tx.execute(
            "UPDATE registry_usage SET bindings=bindings-$1",
            &[&removed],
        )?;
        let inserted=tx.execute("INSERT INTO bindings VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(platform,account,author) DO NOTHING", &[&binding.platform,&binding.account,&binding.author,&binding.alias,&(binding.expires_at as i64),&serde_json::to_string(binding)?])? as i64;
        let total: i64 = tx
            .query_one(
                "UPDATE registry_usage SET bindings=bindings+$1 RETURNING bindings",
                &[&inserted],
            )?
            .get(0);
        let own: i64 = tx
            .query_one(
                "SELECT count(*) FROM bindings WHERE platform=$1 AND account=$2",
                &[&binding.platform, &binding.account],
            )?
            .get(0);
        ensure!(
            total <= self.limits.bindings && own <= 16,
            "Tracker account capacity reached"
        );
        tx.execute("UPDATE bindings SET alias=$4,expires=$5,data=$6 WHERE platform=$1 AND account=$2 AND author=$3", &[&binding.platform,&binding.account,&binding.author,&binding.alias,&(binding.expires_at as i64),&serde_json::to_string(binding)?])?;
        tx.commit()?;
        Ok(())
    }
    pub fn presence(&self, author: &str, now: u64) -> Result<Option<Announcement>> {
        ensure!(valid_id(author), "Invalid author");
        decode_optional(self.pool().get()?.query_opt(
            "SELECT data FROM presence WHERE author=$1 AND expires>$2",
            &[&author, &(now as i64)],
        )?)
    }
    pub fn providers(&self, id: &str, now: u64) -> Result<Vec<Announcement>> {
        ensure!(valid_id(id), "Invalid post ID");
        decode_rows(self.pool().get()?.query("SELECT p.data FROM providers r JOIN presence p ON p.author=r.author WHERE r.post_id=$1 AND p.expires>$2 AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=$1) ORDER BY p.issued DESC LIMIT 20", &[&id,&(now as i64)])?)
    }
    pub fn lookup(&self, accounts: &[AccountQuery], now: u64) -> Result<Vec<Match>> {
        ensure!(
            !accounts.is_empty() && accounts.len() <= 100,
            "Look up between 1 and 100 public accounts"
        );
        let mut db = self.pool().get()?;
        let mut bindings = BTreeMap::new();
        for account in accounts {
            account.validate()?;
            let rows = if account.platform == "x_alias" {
                db.query("SELECT data FROM bindings WHERE platform='x' AND alias=$1 AND expires>$2 LIMIT 16", &[&account.account,&(now as i64)])?
            } else {
                db.query("SELECT data FROM bindings WHERE platform=$1 AND account=$2 AND expires>$3 LIMIT 16", &[&account.platform,&account.account,&(now as i64)])?
            };
            for binding in decode_rows::<Binding>(rows)? {
                bindings.insert(
                    (
                        binding.platform.clone(),
                        binding.account.clone(),
                        binding.author.clone(),
                    ),
                    binding,
                );
            }
        }
        drop(db);
        bindings
            .into_values()
            .map(|binding| {
                Ok(Match {
                    presence: self.presence(&binding.author, now)?,
                    binding,
                })
            })
            .collect()
    }
    pub fn cache_document(&self, post: &Document) -> Result<()> {
        self.project_document(post, false, || Ok(()))
    }
    pub(crate) fn pending_publications(&self) -> Result<bool> {
        let mut db = self.pool().get()?;
        let mut tx = db.transaction()?;
        lock(&mut tx)?;
        Ok(tx
            .query_one("SELECT EXISTS(SELECT 1 FROM pending_publications)", &[])?
            .get(0))
    }
    pub(crate) fn initialize_media(&self, archived: i64) -> Result<()> {
        self.pool()
            .get()?
            .execute(limits::INITIALIZE_MEDIA, &[&archived])?;
        Ok(())
    }
    pub(crate) fn media_usage(&self) -> Result<i64> {
        Ok(self
            .pool()
            .get()?
            .query_one(limits::MEDIA_USAGE, &[])?
            .get(0))
    }
    pub(crate) fn reserve_media(&self, hash: &str, bytes: i64) -> Result<()> {
        let mut db = self.pool().get()?;
        let mut tx = db.transaction()?;
        lock(&mut tx)?;
        serving(&mut tx)?;
        if tx.execute(limits::RESERVE_MEDIA, &[&hash])? == 1 {
            ensure!(
                tx.execute(limits::CHARGE_MEDIA, &[&bytes, &self.limits.s3_media_bytes])? == 1,
                "S3 media capacity reached"
            );
        }
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn finish_replay(&self, archived: Option<i64>) -> Result<()> {
        let mut db = self.pool().get()?;
        let mut tx = db.transaction()?;
        lock(&mut tx)?;
        let row = tx.query_one(limits::RESTORED_USAGE, &[])?;
        self.limits.check_usage(row.get(0), row.get(1))?;
        tx.execute("DELETE FROM pending_publications", &[])?;
        if let Some(bytes) = archived {
            tx.execute("DELETE FROM s3_media_reservations", &[])?;
            tx.execute("DELETE FROM s3_media_usage", &[])?;
            tx.execute(limits::INITIALIZE_MEDIA, &[&bytes])?;
        }
        tx.execute("UPDATE tracker_control SET ready=true", &[])?;
        tx.commit()?;
        Ok(())
    }
    fn root_usage(db: &mut impl GenericClient, post: &Document) -> Result<RootUsage> {
        let row = db.query_one(
            limits::ROOT_USAGE,
            &[&post.metadata.author, &post.root_id()],
        )?;
        Ok(RootUsage {
            present: row.get(0),
            largest_notice: row.get(1),
        })
    }
    pub(crate) fn project_document(
        &self,
        post: &Document,
        restoring: bool,
        archive: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        post.verify()?;
        let raw = serde_json::to_string(post)?;
        let bytes = raw.len() as i64;
        let mut db = self.pool().get()?;
        let mut tx = db.transaction()?;
        lock(&mut tx)?;
        if !restoring {
            serving(&mut tx)?;
        }
        if tx
            .query_opt("SELECT id FROM documents WHERE id=$1", &[&post.id])?
            .is_some()
        {
            return Ok(());
        }
        if !restoring
            && tx
                .query_opt(
                    "SELECT 1 FROM pending_publications WHERE id=$1",
                    &[&post.id],
                )?
                .is_none()
        {
            let root = Self::root_usage(&mut tx, post)?;
            let row = tx.query_one(
                limits::ADMISSION_USAGE,
                &[&post.metadata.author, &post.root_id()],
            )?;
            let usage = (row.get(0), row.get(1), row.get(2));
            let charge = self
                .limits
                .charge(usage, &root, post.is_withdrawal(), bytes)?;
            tx.execute(
                "INSERT INTO pending_publications VALUES($1,$2,$3,$4)",
                &[&post.id, &post.metadata.author, &post.root_id(), &charge],
            )?;
            tx.commit()?;
            // A replica may have completed this ID or started recovery between transactions.
            tx = db.transaction()?;
            lock(&mut tx)?;
            serving(&mut tx)?;
            if tx
                .query_opt("SELECT 1 FROM documents WHERE id=$1", &[&post.id])?
                .is_some()
            {
                return Ok(());
            }
            ensure!(
                tx.query_opt(
                    "SELECT 1 FROM pending_publications WHERE id=$1",
                    &[&post.id]
                )?
                .is_some(),
                "Tracker recovery interrupted admission"
            );
        }
        let root = Self::root_usage(&mut tx, post)?;
        tx.execute(
            "INSERT INTO documents VALUES($1,$2,$3,$4,$5,to_tsvector('simple',$6))",
            &[
                &post.id,
                &post.metadata.author,
                &(post.metadata.created_at as i64),
                &raw,
                &bytes,
                &post.body,
            ],
        )?;
        tx.execute(
            "UPDATE registry_usage SET documents=documents+1,bytes=bytes+$1",
            &[&bytes],
        )?;
        index(&mut tx, post)?;
        // Retain bodies, but remove withdrawn content from the full-text projection.
        tx.execute("UPDATE documents SET body=''::tsvector WHERE author=$1 AND id IN (SELECT n.id FROM revision_nodes n WHERE n.root=$2 AND n.author=$1 AND EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=n.id)) AND body<>''::tsvector", &[&post.metadata.author,&post.root_id()])?;
        if post.is_withdrawal() {
            tx.execute(
                "UPDATE documents SET body=''::tsvector WHERE id=$1",
                &[&post.id],
            )?;
        }
        for a in &post.metadata.attachments {
            tx.execute(
                "INSERT INTO public_attachments VALUES($1,$2,$3,$4,$5)",
                &[
                    &post.id,
                    &a.hash,
                    &(a.size as i64),
                    &a.mime,
                    &serde_json::to_string(a)?,
                ],
            )?;
        }
        let (records, credit) = root.credit(post.is_withdrawal(), bytes);
        if credit > 0 {
            tx.execute(limits::CREDIT, &[&records, &credit])?;
        }
        tx.execute("DELETE FROM pending_publications WHERE id=$1", &[&post.id])?;
        archive()?;
        tx.commit()?;
        Ok(())
    }
    pub fn document(&self, id: &str) -> Result<Document> {
        ensure!(valid_id(id), "Invalid post ID");
        decode_optional(self.pool().get()?.query_opt("SELECT data FROM documents d WHERE id=$1 AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=d.id)", &[&id])?)?.context("Post not found")
    }
    pub fn media(&self, hash: &str) -> Result<mdt_core::Attachment> {
        ensure!(valid_id(hash), "Invalid media hash");
        decode_optional(
            self.pool()
                .get()?
                .query_opt(crate::registry::MEDIA_BOUND, &[&hash])?,
        )?
        .context("Public attachment not found")
    }
    pub(crate) fn media_exact(
        &self,
        hash: &str,
        size: u64,
        mime: &str,
    ) -> Result<mdt_core::Attachment> {
        decode_optional(self.pool().get()?.query_opt(
            crate::registry::MEDIA_EXACT,
            &[&hash, &(size as i64), &mime],
        )?)?
        .context("Public attachment not found")
    }
    pub fn search(&self, query: mdt_core::catalog::Query) -> Result<SearchPage> {
        ensure!(query.text.len() <= 512, "Search is limited to 512 bytes");
        ensure!(
            query.author.as_ref().is_none_or(|id| valid_id(id)),
            "Invalid author"
        );
        let cursor = query.cursor.unwrap_or(mdt_core::FeedCursor {
            created_at: 9_007_199_254_740_991,
            id: "~".into(),
        });
        let limit = query.limit.unwrap_or(20).clamp(1, 50);
        let rows=self.pool().get()?.query("SELECT d.data FROM documents d WHERE (d.created,d.id)<($1,$2) AND ($3::text IS NULL OR d.author=$3) AND ($4='' OR d.body @@ phraseto_tsquery('simple',$4)) AND EXISTS(SELECT 1 FROM revision_nodes n WHERE n.id=d.id AND n.status='verified') AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=d.id) AND NOT EXISTS(SELECT 1 FROM revision_edges e JOIN revision_nodes n ON n.id=e.child WHERE e.parent=d.id AND n.status='verified') ORDER BY d.created DESC,d.id DESC LIMIT $5", &[&(cursor.created_at.min(i64::MAX as u64) as i64),&cursor.id,&query.author,&query.text.trim(),&((limit+1) as i64)])?;
        let available = rows.len();
        let mut posts = Vec::new();
        let mut bytes = 0;
        for row in rows {
            let raw: String = row.get(0);
            if posts.len() == limit || bytes + raw.len() > 512 * 1024 {
                break;
            }
            bytes += raw.len();
            posts.push(serde_json::from_str::<Document>(&raw)?);
        }
        let next = if posts.len() < available {
            posts.last().map(|p| mdt_core::FeedCursor {
                created_at: p.metadata.created_at,
                id: p.id.clone(),
            })
        } else {
            None
        };
        Ok(SearchPage { posts, next })
    }
}
pub struct RecoveryGuard {
    connection: Option<r2d2::PooledConnection<PostgresConnectionManager<MakeTlsConnector>>>,
}
impl Drop for RecoveryGuard {
    fn drop(&mut self) {
        if let Some(mut connection) = self.connection.take() {
            let _ = std::thread::spawn(move || {
                let _ = connection.query_one("SELECT pg_advisory_unlock($1)", &[&(WRITER + 1)]);
            })
            .join();
        }
    }
}
fn serving(db: &mut impl GenericClient) -> Result<()> {
    ensure!(
        db.query_one("SELECT ready FROM tracker_control", &[])?
            .get::<_, bool>(0),
        "Tracker recovery in progress"
    );
    Ok(())
}

impl Drop for Postgres {
    fn drop(&mut self) {
        if let Some(pool) = self.pool.take() {
            // postgres owns blocking runtimes. Router shutdown can drop the last
            // Arc on a Tokio worker, so close connections on a plain OS thread.
            let _ = std::thread::spawn(move || drop(pool)).join();
        }
    }
}

fn lock(tx: &mut Transaction<'_>) -> Result<()> {
    tx.query_one("SELECT pg_advisory_xact_lock($1)", &[&WRITER])?;
    Ok(())
}
fn decode_optional<T: serde::de::DeserializeOwned>(
    row: Option<postgres::Row>,
) -> Result<Option<T>> {
    row.map(|r| Ok(serde_json::from_str(&r.get::<_, String>(0))?))
        .transpose()
}
fn decode_rows<T: serde::de::DeserializeOwned>(rows: Vec<postgres::Row>) -> Result<Vec<T>> {
    rows.into_iter()
        .map(|r| Ok(serde_json::from_str(&r.get::<_, String>(0))?))
        .collect()
}
fn cached(db: &mut impl GenericClient, id: &str) -> Result<Option<Document>> {
    decode_optional(db.query_opt("SELECT data FROM documents WHERE id=$1", &[&id])?)
}
fn classify(db: &mut impl GenericClient, post: &Document) -> Result<(&'static str, &'static str)> {
    if post.is_withdrawal() {
        return Ok(("withdrawal", ""));
    }
    let Some(revision) = &post.metadata.revision else {
        return Ok(("verified", ""));
    };
    let Some(root) = cached(db, &revision.root)? else {
        return Ok(("pending", "Original post is missing"));
    };
    if root.is_withdrawal()
        || root.metadata.revision.is_some()
        || root.metadata.author != post.metadata.author
    {
        return Ok((
            "invalid",
            "Original post has a different author or is itself a revision",
        ));
    }
    if root.metadata.reply_to != post.metadata.reply_to
        || root.metadata.source != post.metadata.source
    {
        return Ok((
            "invalid",
            "Revision changes the original reply or import provenance",
        ));
    }
    let mut pending = false;
    for id in &revision.parents {
        let Some(row) = db.query_opt(
            "SELECT root,author,status FROM revision_nodes WHERE id=$1",
            &[id],
        )?
        else {
            pending = true;
            continue;
        };
        let status: String = row.get(2);
        if row.get::<_, String>(0) != revision.root
            || row.get::<_, String>(1) != post.metadata.author
            || matches!(status.as_str(), "invalid" | "withdrawal")
        {
            return Ok((
                "invalid",
                "Parent ancestry does not belong to this author and original post",
            ));
        }
        pending |= status != "verified";
    }
    Ok(if pending {
        ("pending", "Parent ancestry is incomplete")
    } else {
        ("verified", "")
    })
}
fn index(db: &mut impl GenericClient, post: &Document) -> Result<()> {
    db.execute(
        "INSERT INTO revision_nodes VALUES($1,$2,$3,'new','') ON CONFLICT DO NOTHING",
        &[&post.id, &post.root_id(), &post.metadata.author],
    )?;
    if let Some(revision) = &post.metadata.revision {
        for parent in &revision.parents {
            db.execute(
                "INSERT INTO revision_edges VALUES($1,$2) ON CONFLICT DO NOTHING",
                &[&post.id, parent],
            )?;
        }
        for parent in revision
            .parents
            .iter()
            .chain(std::iter::once(&revision.root))
        {
            db.execute(
                "INSERT INTO revision_dependencies VALUES($1,$2) ON CONFLICT DO NOTHING",
                &[&post.id, parent],
            )?;
        }
    }
    let mut queue = VecDeque::from([post.id.clone()]);
    let mut queued = BTreeSet::from([post.id.clone()]);
    while let Some(id) = queue.pop_front() {
        queued.remove(&id);
        let post = cached(db, &id)?.context("Missing revision document")?;
        let (status, reason) = classify(db, &post)?;
        if db.execute("UPDATE revision_nodes SET status=$1,reason=$2 WHERE id=$3 AND (status<>$1 OR reason<>$2)", &[&status,&reason,&id])?>0 {
            for row in db.query("SELECT child FROM revision_dependencies WHERE parent=$1", &[&id])? { let child:String=row.get(0); if queued.insert(child.clone()) {queue.push_back(child);} }
        }
    }
    Ok(())
}
