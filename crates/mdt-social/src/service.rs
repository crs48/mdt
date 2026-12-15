use crate::{
    auth::{self, Account, XSession},
    http::{SafeHttp, check_status, decode},
    records::{self, Media, Record},
};
use anyhow::{Context, Result, bail, ensure};
use mdt_core::{Attachment, Store};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use url::Url;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    pub platform: String,
    pub account: String,
    pub status: String,
    pub imported: usize,
    pub duplicates: usize,
    pub failed: usize,
    #[serde(default)]
    pub skipped: usize,
    pub media: usize,
    pub detail: String,
    pub cursor: Option<String>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub x_client_id: String,
    pub accounts: BTreeMap<String, Account>,
    pub jobs: BTreeMap<String, Progress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub substack: Option<crate::substack::Publication>,
}
#[derive(Serialize)]
pub struct SocialSnapshot {
    pub connections: Vec<crate::graph::Job>,
    pub settings: Settings,
    pub busy: bool,
    pub x_callback: &'static str,
}
pub struct Social {
    pub store: Arc<Store>,
    pub http: SafeHttp,
    settings: Mutex<Settings>,
    active: Mutex<Option<CancellationToken>>,
    notify: Arc<dyn Fn(&Progress) + Send + Sync>,
}
pub(crate) struct JobGuard<'a>(&'a Social, pub(crate) CancellationToken);
impl Drop for JobGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut active) = self.0.active.lock() {
            *active = None;
        }
    }
}

impl Social {
    pub fn open(store: Arc<Store>, notify: Arc<dyn Fn(&Progress) + Send + Sync>) -> Result<Self> {
        // Migrate auxiliary indexes before the profile can be treated as file-complete.
        crate::graph::Graph::open(store.root())?;
        crate::contacts::Contacts::open(store.root())?;
        let settings = mdt_core::settings::load(store.root(), "social", || Settings {
            x_client_id: option_env!("MDT_X_CLIENT_ID").unwrap_or_default().into(),
            ..Default::default()
        })?;
        Ok(Self {
            store,
            http: SafeHttp::new()?,
            settings: Mutex::new(settings),
            active: Mutex::new(None),
            notify,
        })
    }
    pub(crate) fn update(&self, f: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut current = self
            .settings
            .lock()
            .map_err(|_| anyhow::anyhow!("Social settings lock poisoned"))?;
        let mut next = current.clone();
        f(&mut next);
        mdt_core::settings::save(self.store.root(), "social", &next)?;
        *current = next;
        Ok(())
    }
    pub fn bluesky_account(&self) -> Result<Option<Account>> {
        let settings = self
            .settings
            .lock()
            .map_err(|_| anyhow::anyhow!("Social settings lock poisoned"))?;
        Ok(settings.accounts.get("bluesky").cloned())
    }
    pub fn snapshot(&self) -> Result<SocialSnapshot> {
        let busy = self
            .active
            .lock()
            .map_err(|_| anyhow::anyhow!("Job lock poisoned"))?
            .is_some();
        let mut settings = self
            .settings
            .lock()
            .map_err(|_| anyhow::anyhow!("Social settings lock poisoned"))?
            .clone();
        if !busy {
            for job in settings.jobs.values_mut() {
                if job.status == "importing" {
                    job.status = "paused".into();
                    job.detail = "Import paused. Resume to continue.".into();
                }
            }
        }
        Ok(SocialSnapshot {
            connections: crate::graph::Graph::open(self.store.root())?.jobs()?,
            settings,
            busy,
            x_callback: auth::X_CALLBACK,
        })
    }
    pub fn configure_x(&self, client_id: String) -> Result<()> {
        let id = client_id.trim();
        ensure!(
            id.len() <= 256 && !id.chars().any(char::is_whitespace),
            "Enter the public OAuth Client ID, without spaces"
        );
        self.update(|s| s.x_client_id = id.into())
    }
    pub fn resolve_x_alias(&self, url: &str) -> Result<crate::aliases::Resolution> {
        let reference = crate::aliases::parse(url)?;
        let settings = self.snapshot()?.settings;
        Ok(crate::aliases::resolve(
            reference,
            settings.accounts.get("x"),
            &self.store.identity().public_key(),
            settings.accounts.get("bluesky"),
            mdt_core::now(),
        ))
    }
    pub(crate) fn start(&self) -> Result<JobGuard<'_>> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| anyhow::anyhow!("Job lock poisoned"))?;
        ensure!(
            active.is_none(),
            "Another provider operation is already running"
        );
        let cancel = CancellationToken::new();
        *active = Some(cancel.clone());
        Ok(JobGuard(self, cancel))
    }
    pub fn cancel(&self) {
        if let Ok(active) = self.active.lock()
            && let Some(cancel) = active.as_ref()
        {
            cancel.cancel();
        }
    }
    pub(crate) fn report(&self, progress: &Progress) -> Result<()> {
        self.update(|s| {
            s.jobs.insert(progress.platform.clone(), progress.clone());
        })?;
        (self.notify)(progress);
        Ok(())
    }
    pub async fn connect_bluesky(&self, handle: &str) -> Result<Account> {
        let guard = self.start()?;
        let author = self.store.identity().public_key();
        let (account, _) = tokio::select! {
            _=guard.1.cancelled()=>bail!("Sign-in cancelled."),
            result=auth::login_bluesky(&self.http,&author,handle,&guard.1)=>result?,
        };
        self.update(|s| {
            s.accounts.insert("bluesky".into(), account.clone());
        })?;
        Ok(account)
    }
    pub async fn connect_x(&self) -> Result<Account> {
        let guard = self.start()?;
        let client_id = self.snapshot()?.settings.x_client_id;
        let session = tokio::select! {
            _=guard.1.cancelled()=>bail!("Sign-in cancelled."),
            result=self.http.login_x(&client_id,&guard.1)=>result?,
        };
        let account = session.account.clone();
        self.save_x(session).await?;
        self.update(|s| {
            s.accounts.insert("x".into(), account.clone());
        })?;
        Ok(account)
    }
    async fn save_x(&self, session: XSession) -> Result<XSession> {
        let author = self.store.identity().public_key();
        tokio::task::spawn_blocking(move || {
            auth::x_vault(&author)?.set_password(&serde_json::to_string(&session)?)?;
            Ok(session)
        })
        .await?
    }
    pub(crate) async fn x_session(&self) -> Result<XSession> {
        let author = self.store.identity().public_key();
        let mut session: XSession = tokio::task::spawn_blocking(move || {
            let raw = auth::x_vault(&author)?
                .get_password()
                .context("Sign in to X to import your history")?;
            Ok::<_, anyhow::Error>(serde_json::from_str(&raw)?)
        })
        .await??;
        if session.expires_at <= mdt_core::now() + 60 {
            self.http.refresh_x(&mut session).await?;
            session = self.save_x(session).await?;
        }
        Ok(session)
    }
    pub async fn disconnect(&self, platform: &str) -> Result<()> {
        let _guard = self.start()?;
        ensure!(matches!(platform, "x" | "bluesky"), "Unknown provider");
        if platform == "x" {
            let author = self.store.identity().public_key();
            tokio::task::spawn_blocking(move || {
                match auth::x_vault(&author)?.delete_credential() {
                    Ok(()) | Err(crate::credentials::Error::NoEntry) => Ok::<(), anyhow::Error>(()),
                    Err(e) => Err(e.into()),
                }
            })
            .await??;
        } else {
            // Always remove local credentials even when remote revocation is unavailable.
            if let Some(account) = self.snapshot()?.settings.accounts.get("bluesky")
                && let Ok(session) = crate::oauth_store::restore(
                    &self.http,
                    &self.store.identity().public_key(),
                    &account.id,
                )
                .await
            {
                let _ = session.logout().await;
            }
            crate::oauth_store::forget(&self.store.identity().public_key()).await?;
        }
        self.update(|s| {
            s.accounts.remove(platform);
        })
    }
    async fn download(&self, media: &Media) -> Result<Attachment> {
        ensure!(
            media.size.is_none_or(|n| n <= mdt_core::media::MAX_BLOB),
            "Source attachment exceeds 50 MiB"
        );
        let mut response = self.http.get(&media.url).await?;
        check_status(&response)?;
        ensure!(
            response
                .content_length()
                .is_none_or(|n| n <= mdt_core::media::MAX_BLOB),
            "Source attachment exceeds 50 MiB"
        );
        let temp = self.store.blobs().temporary()?;
        let mut file = tokio::fs::File::from_std(temp.as_file().try_clone()?);
        let mut digest = Sha256::new();
        let mut size = 0u64;
        while let Some(chunk) = response.chunk().await? {
            size += chunk.len() as u64;
            ensure!(
                size <= mdt_core::media::MAX_BLOB,
                "Source attachment exceeds 50 MiB"
            );
            digest.update(&chunk);
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        drop(file);
        ensure!(
            media.size.is_none_or(|n| n == size),
            "Source media size did not match its manifest"
        );
        let digest = digest.finalize();
        if let Some(cid) = &media.cid {
            let cid: cid::Cid = cid.parse().context("Invalid Bluesky blob CID")?;
            ensure!(
                cid.hash().code() == 0x12 && cid.hash().digest() == digest.as_slice(),
                "Bluesky blob CID did not match downloaded bytes"
            );
        }
        let attachment = Attachment {
            hash: hex::encode(digest),
            name: media.name.clone(),
            mime: media.mime.clone(),
            size,
        };
        let store = self.store.clone();
        let saved = attachment.clone();
        tokio::task::spawn_blocking(move || store.blobs().commit(temp, &saved)).await??;
        Ok(attachment)
    }
    async fn import_record(&self, record: Record) -> Result<Option<usize>> {
        if self.store.has_source(
            &record.source.platform,
            &record.source.account,
            &record.source.post_id,
        )? {
            return Ok(None);
        }
        ensure!(
            record.media.len() <= 8,
            "Source post has more than eight attachments"
        );
        let mut attachments = BTreeMap::new();
        for media in &record.media {
            let file = self.download(media).await?;
            attachments.insert(file.hash.clone(), file);
        }
        let count = attachments.len();
        let store = self.store.clone();
        let imported = tokio::task::spawn_blocking(move || {
            store.import_source_with_media(
                record.body,
                record.source,
                attachments.into_values().collect(),
                record.timestamp,
            )
        })
        .await??;
        Ok(imported.map(|_| count))
    }
    pub async fn import_archive(self: &Arc<Self>, path: std::path::PathBuf) -> Result<Progress> {
        let guard = self.start()?;
        let service = self.clone();
        let cancel = guard.1.clone();
        let account = self
            .snapshot()?
            .settings
            .accounts
            .get("x")
            .map(|a| a.id.clone());
        tokio::task::spawn_blocking(move || {
            crate::archive::import(
                service.store.clone(),
                &path,
                account.as_deref(),
                &cancel,
                |p| service.report(p),
            )
        })
        .await?
    }
    pub async fn import_history(&self, platform: &str, restart: bool) -> Result<Progress> {
        let guard = self.start()?;
        let settings = self.snapshot()?.settings;
        let account = settings
            .accounts
            .get(platform)
            .context("Connect this account first")?
            .clone();
        let previous = settings
            .jobs
            .get(platform)
            .filter(|j| j.account == account.id);
        let mut progress = Progress {
            platform: platform.into(),
            account: account.id.clone(),
            status: "importing".into(),
            cursor: if restart {
                None
            } else {
                previous.and_then(|p| p.cursor.clone())
            },
            ..Default::default()
        };
        self.report(&progress)?;
        let result = tokio::select! {
            _=guard.1.cancelled()=>Err(anyhow::anyhow!("Import paused. Resume to continue.")),
            result=self.import_pages(&account,&mut progress)=>result,
        };
        if let Err(error) = result {
            progress.status = "paused".into();
            progress.detail = error.to_string();
            self.report(&progress)?;
            return Err(error);
        }
        self.report(&progress)?;
        Ok(progress)
    }
    pub async fn import_connections(
        &self,
        platform: &str,
        restart: bool,
    ) -> Result<Vec<crate::graph::Job>> {
        let guard = self.start()?;
        let account = self
            .snapshot()?
            .settings
            .accounts
            .get(platform)
            .context("Connect this account first")?
            .clone();
        let mut graph = crate::graph::Graph::open(self.store.root())?;
        for direction in ["following", "followers"] {
            let mut job = graph.start(platform, &account.id, direction, restart)?;
            if job.status == "complete" {
                continue;
            }
            let result = tokio::select! {
                _=guard.1.cancelled()=>Err(anyhow::anyhow!("Connection import paused. Resume to continue.")),
                result=async {
                    let mut seen=std::collections::HashSet::new();
                    for _ in 0..1000 {
                        if let Some(cursor)=&job.cursor {ensure!(seen.insert(cursor.clone()),"Provider repeated its relationship cursor");}
                        let response:Value=if platform=="bluesky" {
                            let method=if direction=="following"{"getFollows"}else{"getFollowers"};
                            let mut url=Url::parse(&format!("https://public.api.bsky.app/xrpc/app.bsky.graph.{method}"))?;
                            url.query_pairs_mut().extend_pairs([("actor",account.id.as_str()),("limit","100")]);
                            if let Some(cursor)=&job.cursor {url.query_pairs_mut().append_pair("cursor",cursor);}
                            self.http.json(url.as_str()).await?
                        } else {
                            let session=self.x_session().await?;
                            ensure!(session.account.id==account.id,"Connected X account and credential do not match");
                            let mut url=Url::parse(&format!("https://api.x.com/2/users/{}/{direction}",account.id))?;
                            url.query_pairs_mut().extend_pairs([("max_results","1000"),("user.fields","id,name,username")]);
                            if let Some(cursor)=&job.cursor {url.query_pairs_mut().append_pair("pagination_token",cursor);}
                            decode(self.http.0.get(url).bearer_auth(&session.access_token).send().await?).await?
                        };
                        let (people,next)=crate::graph::parse_page(platform,direction,&response)?;
                        graph.apply(&mut job,&people,next)?;
                        if job.status=="complete" {return Ok(());}
                    }
                    anyhow::bail!("Connection import reached its page budget. Resume to continue.")
                }=>result,
            };
            if let Err(error) = result {
                job.status = "paused".into();
                job.detail = error.to_string();
                graph.save(&job)?;
                return Err(error);
            }
        }
        graph.jobs()
    }
    async fn import_pages(&self, account: &Account, progress: &mut Progress) -> Result<()> {
        let bluesky = if account.platform == "bluesky" {
            Some(self.http.bluesky_identity(&account.id).await?)
        } else {
            None
        };
        let mut x = if account.platform == "x" {
            Some(self.x_session().await?)
        } else {
            None
        };
        if let Some(session) = &x {
            ensure!(
                session.account.id == account.id,
                "Connected X account and credential do not match"
            );
        }
        let mut cursor = progress.cursor.clone();
        let mut seen = std::collections::HashSet::new();
        let mut first_failed_page: Option<Option<String>> = None;
        for _ in 0..1000 {
            if let Some(cursor) = &cursor {
                ensure!(
                    seen.insert(cursor.clone()),
                    "Provider repeated its history cursor; retry later"
                );
            }
            let response: Value = if let Some(identity) = &bluesky {
                let mut url = Url::parse(&format!(
                    "{}/xrpc/com.atproto.repo.listRecords",
                    identity.pds
                ))?;
                url.query_pairs_mut().extend_pairs([
                    ("repo", account.id.as_str()),
                    ("collection", "app.bsky.feed.post"),
                    ("limit", "100"),
                ]);
                if let Some(cursor) = &cursor {
                    url.query_pairs_mut().append_pair("cursor", cursor);
                }
                self.http.json(url.as_str()).await?
            } else {
                let session = x.as_mut().context("Unknown provider")?;
                if session.expires_at <= mdt_core::now() + 60 {
                    self.http.refresh_x(session).await?;
                    let copy = serde_json::from_value(serde_json::to_value(&*session)?)?;
                    self.save_x(copy).await?;
                }
                let mut url =
                    Url::parse(&format!("https://api.x.com/2/users/{}/tweets", account.id))?;
                url.query_pairs_mut().extend_pairs([("max_results","100"),("exclude","retweets"),("tweet.fields","id,text,author_id,created_at,entities,attachments,note_tweet,referenced_tweets"),("expansions","attachments.media_keys"),("media.fields","media_key,type,url,variants,alt_text")]);
                if let Some(cursor) = &cursor {
                    url.query_pairs_mut()
                        .append_pair("pagination_token", cursor);
                }
                decode(
                    self.http
                        .0
                        .get(url)
                        .bearer_auth(&session.access_token)
                        .send()
                        .await?,
                )
                .await?
            };
            let items = response[if bluesky.is_some() { "records" } else { "data" }].as_array();
            ensure!(
                items.is_some()
                    || (bluesky.is_none()
                        && response
                            .pointer("/meta/result_count")
                            .and_then(Value::as_u64)
                            == Some(0)),
                "Provider returned an incomplete history page"
            );
            for item in items.into_iter().flatten() {
                let record = if let Some(identity) = &bluesky {
                    records::bluesky(item, &account.id, &identity.pds)
                } else {
                    records::x(item, &account.id, &response["includes"], false)
                };
                let result = match record {
                    Ok(record) => self.import_record(record).await,
                    Err(e) => Err(e),
                };
                match result {
                    Ok(Some(media)) => {
                        progress.imported += 1;
                        progress.media += media;
                    }
                    Ok(None) => progress.duplicates += 1,
                    Err(error) => {
                        progress.failed += 1;
                        progress.detail =
                            format!("{} posts need retry. Latest: {error}", progress.failed);
                        if first_failed_page.is_none() {
                            first_failed_page = Some(cursor.clone());
                        }
                    }
                }
                (self.notify)(progress);
            }
            let next = if bluesky.is_some() {
                response["cursor"].as_str()
            } else {
                response.pointer("/meta/next_token").and_then(Value::as_str)
            }
            .map(str::to_owned);
            progress.cursor = first_failed_page.clone().unwrap_or_else(|| next.clone());
            self.report(progress)?;
            if next.is_none() {
                progress.status = if progress.failed == 0 {
                    "complete"
                } else {
                    "partial"
                }
                .into();
                let scope = if bluesky.is_some() {
                    "Reached the end of current Bluesky post records."
                } else {
                    "Reached the end of X's available timeline (at most 3,200 recent posts). Use your X archive for older history."
                };
                let failures = if progress.failed > 0 {
                    format!(" {}", progress.detail)
                } else {
                    String::new()
                };
                progress.detail = format!("{scope} Imported locally.{failures}");
                return Ok(());
            }
            cursor = next;
        }
        bail!("Import page limit reached. Resume to continue.")
    }
}
