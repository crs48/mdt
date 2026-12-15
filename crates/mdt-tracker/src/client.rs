use crate::protocol::{
    AccountQuery, Announcement, Binding, BlueskyLink, Lookup, Match, PublicPost,
};
use crate::witness::{Checkpoint, KNOWN_ROOT, Receipt, Submission, WireCheckpoint};
use anyhow::{Context, Result, ensure};
use mdt_core::circle_mail::{Envelope, MailItem, PAGE, ReadInbox, inbox};
use mdt_core::document::MAX_FILE;
use mdt_social::http::{SafeHttp, check_status, decode, public_url, read_limited};
use serde_json::Value;
use url::Url;

#[derive(Clone)]
pub struct Client {
    base: Url,
    http: reqwest::Client,
    token: Option<String>,
}
impl Client {
    pub fn new(base: &str) -> Result<Self> {
        let mut client = Self::anonymous(base)?;
        client.token = std::env::var("MDT_TRACKER_TOKEN")
            .ok()
            .filter(|s| !s.is_empty());
        Ok(client)
    }
    /// A witness origin may have no relationship to the configured tracker.
    pub fn anonymous(base: &str) -> Result<Self> {
        let base = Url::parse(base)?;
        ensure!(
            base.path() == "/"
                && base.query().is_none()
                && base.fragment().is_none()
                && base.username().is_empty()
                && base.password().is_none(),
            "Tracker URL must be an origin without a path or credentials"
        );
        let loopback = base.scheme() == "http"
            && match base.host() {
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                _ => false,
            };
        let http = if loopback {
            reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(20))
                .build()?
        } else {
            public_url(base.as_str())?;
            SafeHttp::new()?.0
        };
        Ok(Self {
            base,
            http,
            token: None,
        })
    }
    fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.token {
            Some(token) => request.bearer_auth(token),
            None => request,
        }
    }
    pub fn is_loopback(&self) -> bool {
        match self.base.host() {
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            _ => false,
        }
    }
    pub async fn put_mail(&self, m: &Envelope) -> Result<()> {
        decode(
            self.authorize(self.http.post(self.base.join("v1/circle-mail/put")?))
                .json(m)
                .send()
                .await?,
        )
        .await
    }
    pub async fn read_mail(&self, r: &ReadInbox) -> Result<Vec<MailItem>> {
        let rows: Vec<MailItem> = decode(
            self.http
                .post(self.base.join("v1/circle-mail/read")?)
                .json(r)
                .send()
                .await?,
        )
        .await?;
        let address = inbox(&r.author);
        ensure!(
            rows.len() <= PAGE
                && rows
                    .iter()
                    .all(|m| m.cursor > r.after && m.envelope.inbox == address)
                && rows.windows(2).all(|w| w[0].cursor < w[1].cursor),
            "Invalid mailbox page"
        );
        Ok(rows)
    }
    pub(crate) async fn community_get<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        limit: usize,
    ) -> Result<T> {
        let response = self
            .http
            .get(self.base.join(path)?)
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await?;
        ensure!(
            response.status().is_success(),
            "Community request returned HTTP {}",
            response.status()
        );
        serde_json::from_slice(&read_limited(response, limit).await?)
            .context("Invalid community response")
    }
    pub async fn info(&self) -> Result<Value> {
        decode(self.http.get(self.base.join("v1/info")?).send().await?).await
    }
    pub(crate) async fn submit_witness(&self, submission: &Submission) -> Result<()> {
        let request = self
            .http
            .post(self.base.join("v1/witness")?)
            .json(submission);
        // An acknowledgment is only a hint. Only a signed receipt can count.
        #[derive(serde::Deserialize)]
        struct Acknowledgment {
            #[serde(rename = "observed_at")]
            _observed_at: u64,
        }
        let _: Acknowledgment = witness_response(request).await?;
        Ok(())
    }
    #[cfg(feature = "server")]
    pub(crate) async fn witness_heads(&self) -> Result<Vec<crate::witness::Checkpoint>> {
        witness_response(self.http.get(self.base.join("v1/witness/heads")?)).await
    }
    pub(crate) async fn witness_receipt(
        &self,
        id: &str,
        known: Option<&Checkpoint>,
    ) -> Result<Option<Receipt>> {
        ensure!(mdt_core::document::valid_id(id), "Invalid post ID");
        let url = self.base.join(&format!("v1/witness/receipts/{id}"))?;
        let mut request = self.http.get(url);
        if let Some(cp) = known {
            request = request.header(KNOWN_ROOT, &cp.root);
        }
        let receipt: Option<Receipt<WireCheckpoint>> = witness_response(request).await?;
        receipt.map(|r| r.expand(known)).transpose()
    }
    pub(crate) async fn witness_consistency(&self, from: u64, to: u64) -> Result<Vec<String>> {
        ensure!(from > 0 && from < to, "Invalid checkpoint range");
        let url = self
            .base
            .join(&format!("v1/witness/consistency/{from}/{to}"))?;
        witness_response(self.http.get(url)).await
    }
    pub async fn announce(&self, announcement: &Announcement) -> Result<()> {
        announcement.verify(mdt_core::now())?;
        let _: Value = decode(
            self.authorize(self.http.post(self.base.join("v1/announce")?))
                .json(announcement)
                .send()
                .await?,
        )
        .await?;
        Ok(())
    }
    pub async fn link_bluesky(&self, did: &str, author: &str) -> Result<Binding> {
        let binding: Binding = decode(
            self.authorize(self.http.post(self.base.join("v1/accounts/bluesky")?))
                .json(&BlueskyLink {
                    did: did.into(),
                    author: author.into(),
                })
                .send()
                .await?,
        )
        .await?;
        ensure!(
            binding.platform == "bluesky" && binding.account == did && binding.author == author,
            "Tracker returned a different identity"
        );
        validate_binding(&binding)?;
        Ok(binding)
    }
    pub async fn lookup(&self, accounts: Vec<AccountQuery>) -> Result<Vec<Match>> {
        ensure!(
            !accounts.is_empty() && accounts.len() <= 100,
            "Look up 1–100 public profiles"
        );
        for query in &accounts {
            query.validate()?;
        }
        let matches: Vec<Match> = decode(
            self.http
                .post(self.base.join("v1/lookup")?)
                .json(&Lookup {
                    accounts: accounts.clone(),
                })
                .send()
                .await?,
        )
        .await?;
        ensure!(
            matches.len() <= 1600,
            "Tracker match response exceeds limit"
        );
        for found in &matches {
            validate_binding(&found.binding)?;
            ensure!(
                accounts
                    .iter()
                    .any(|query| query.platform == found.binding.platform
                        && query.account == found.binding.account
                        || query.platform == "x_alias"
                            && found.binding.alias.as_ref() == Some(&query.account)),
                "Tracker returned an unsolicited match"
            );
            if let Some(presence) = &found.presence {
                presence.verify(mdt_core::now())?;
                ensure!(
                    presence.presence.author == found.binding.author,
                    "Matched ticket belongs to another key"
                );
            }
        }
        Ok(matches)
    }
    pub async fn providers(&self, id: &str) -> Result<Vec<Announcement>> {
        ensure!(mdt_core::document::valid_id(id), "Invalid post ID");
        let result: Vec<Announcement> = decode(
            self.http
                .get(self.base.join(&format!("v1/providers/{id}"))?)
                .send()
                .await?,
        )
        .await?;
        ensure!(
            result.len() <= 20,
            "Tracker provider response exceeds limit"
        );
        for announcement in &result {
            announcement.verify(mdt_core::now())?;
        }
        Ok(result)
    }
    pub async fn presence(&self, author: &str) -> Result<Option<Announcement>> {
        ensure!(mdt_core::document::valid_id(author), "Invalid author");
        let result: Option<Announcement> = decode(
            self.http
                .get(self.base.join(&format!("v1/peers/{author}"))?)
                .send()
                .await?,
        )
        .await?;
        if let Some(announcement) = &result {
            announcement.verify(mdt_core::now())?;
            ensure!(
                announcement.presence.author == author,
                "Tracker returned the wrong peer"
            );
        }
        Ok(result)
    }
    pub async fn cache_post(&self, post: &PublicPost) -> Result<()> {
        post.verify(mdt_core::now())?;
        let _: Value = decode(
            self.authorize(self.http.post(self.base.join("v1/posts")?))
                .json(post)
                .send()
                .await?,
        )
        .await?;
        Ok(())
    }
    pub async fn read_post(&self, id: &str) -> Result<mdt_core::Document> {
        ensure!(mdt_core::document::valid_id(id), "Invalid post ID");
        let response = self
            .http
            .get(self.base.join(&format!("v1/posts/{id}"))?)
            .send()
            .await?;
        check_status(&response)?;
        let post: mdt_core::Document =
            serde_json::from_slice(&read_limited(response, MAX_FILE).await?)?;
        ensure!(post.id == id, "Tracker returned a different post");
        post.verify()?;
        Ok(post)
    }
    pub async fn search(
        &self,
        query: mdt_core::catalog::Query,
    ) -> Result<crate::protocol::SearchPage> {
        let response = self
            .http
            .post(self.base.join("v1/search")?)
            .json(&query)
            .send()
            .await?;
        check_status(&response)?;
        // The tracker spends one document budget per page, plus a cursor
        // and up to 50 separators. Bound this before decoding untrusted JSON.
        let page: crate::protocol::SearchPage =
            serde_json::from_slice(&read_limited(response, MAX_FILE + 1024).await?)?;
        ensure!(
            page.posts.len() <= query.limit.unwrap_or(20).clamp(1, 50),
            "Search response exceeds limit"
        );
        if let Some(next) = &page.next {
            ensure!(
                page.posts.last().is_some_and(|post| {
                    post.id == next.id && post.metadata.created_at == next.created_at
                }) && query.cursor.as_ref().is_none_or(|previous| {
                    (next.created_at, &next.id) < (previous.created_at, &previous.id)
                }),
                "Invalid search cursor"
            );
        }
        for post in &page.posts {
            post.verify()?;
            ensure!(
                query
                    .author
                    .as_ref()
                    .is_none_or(|a| a == &post.metadata.author),
                "Search returned the wrong author"
            );
        }
        Ok(page)
    }
    pub async fn download_media(
        &self,
        store: &mdt_core::Store,
        attachment: &mdt_core::Attachment,
    ) -> Result<()> {
        use tokio::io::AsyncWriteExt;
        attachment.validate()?;
        if store.public_media_available(attachment)? {
            return Ok(());
        }
        let mut response = self
            .http
            .get(self.base.join(&format!("v1/media/{}", attachment.hash))?)
            .send()
            .await?
            .error_for_status()?;
        if let Some(size) = response.content_length() {
            ensure!(
                size == attachment.size,
                "Media length differs from signed manifest"
            );
        }
        let tmp = store.blobs().temporary()?;
        let mut file = tokio::fs::File::from_std(tmp.reopen()?);
        let mut received = 0u64;
        while let Some(chunk) = response.chunk().await? {
            received += chunk.len() as u64;
            ensure!(received <= attachment.size, "Oversized attachment");
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        drop(file);
        store.receive_public_media(tmp, attachment)
    }
    pub async fn upload_media(
        &self,
        store: &mdt_core::Store,
        attachment: &mdt_core::Attachment,
    ) -> Result<()> {
        use tokio::io::AsyncReadExt;
        attachment.validate()?;
        let (file, size) = store.open_public_media(&attachment.hash)?;
        ensure!(size == attachment.size, "Unexpected media length");
        let file = tokio::fs::File::from_std(file).take(size);
        let body = reqwest::Body::wrap_stream(tokio_util::io::ReaderStream::new(file));
        let _: Value = decode(
            self.authorize(
                self.http
                    .put(self.base.join(&format!("v1/media/{}", attachment.hash))?),
            )
            .header(reqwest::header::CONTENT_LENGTH, attachment.size)
            .body(body)
            .send()
            .await?,
        )
        .await?;
        Ok(())
    }
}

async fn witness_response<T: serde::de::DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<T> {
    let response = request
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await?;
    ensure!(
        response.status().is_success(),
        "Witness returned HTTP {}",
        response.status()
    );
    let bytes = read_limited(response, 32 * 1024).await?;
    serde_json::from_slice(&bytes).context("Invalid witness response")
}

fn validate_binding(binding: &Binding) -> Result<()> {
    let now = mdt_core::now();
    AccountQuery {
        platform: binding.platform.clone(),
        account: binding.account.clone(),
    }
    .validate()?;
    ensure!(
        mdt_core::document::valid_id(&binding.author)
            && binding.handle.len() <= 253
            && binding.verified_at <= now + 60
            && binding.expires_at > now
            && binding.expires_at <= binding.verified_at + 86400,
        "Tracker returned an invalid or expired account binding"
    );
    if binding.platform == "bluesky" {
        let proof = binding
            .proof
            .as_ref()
            .context("Missing Bluesky ownership evidence")?;
        proof.verify(now)?;
        ensure!(
            proof.claim.did == binding.account && proof.claim.author == binding.author,
            "Mismatched identity evidence"
        );
    }
    Ok(())
}
