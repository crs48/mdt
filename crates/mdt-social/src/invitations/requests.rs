//! Private asks live entirely in the URL fragment. A public ask is valid only
//! in the requesting DID's authoritative repository. Neither is an endorsement.
use super::{BlueskyIdentity, Social, valid_did, valid_id};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mdt_core::{Identity, community::sponsorship::Listing, now};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use url::Url;

const NS: &str = "sh.mdt.community.request";
const PREFIX: &str = "https://mdt.sh/request/#";
const LIFETIME: u64 = 30 * 86400;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Ask {
    author: String,
    account: Option<String>,
    to: Option<String>,
    intro: String,
    issued: u64,
    signature: String,
}
impl Ask {
    fn message(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(&(
            "mdt.invite-request/2",
            &self.author,
            &self.account,
            &self.to,
            &self.intro,
            self.issued,
        ))?)
    }
    fn id(&self) -> String {
        hex::encode(Sha256::digest(self.signature.as_bytes()))
    }
    fn create(
        id: &Identity,
        account: Option<String>,
        to: Option<String>,
        intro: &str,
    ) -> Result<Self> {
        let mut ask = Self {
            author: id.membership_key(),
            account,
            to,
            intro: intro.trim().into(),
            issued: now(),
            signature: String::new(),
        };
        ask.signature = id.sign_membership(&ask.message()?)?;
        ask.verify(ask.account.as_deref(), now())?;
        Ok(ask)
    }
    fn verify(&self, owner: Option<&str>, at: u64) -> Result<()> {
        ensure!(
            valid_id(&self.author)
                && self.account.as_deref() == owner
                && owner.is_none_or(valid_did),
            "Wrong request owner"
        );
        ensure!(
            self.to
                .as_deref()
                .is_none_or(|did| owner.is_some() && Some(did) != owner && valid_did(did)),
            "Invalid recipient"
        );
        ensure!(
            self.intro.chars().count() <= 200 && !self.intro.chars().any(char::is_control),
            "Use a single line of up to 200 characters"
        );
        ensure!(
            self.issued <= at + 300 && at < self.issued.saturating_add(LIFETIME),
            "Expired or future request"
        );
        Identity::verify_membership(&self.author, &self.message()?, &self.signature)
    }
    fn link(&self) -> Result<String> {
        let suffix = if let Some(did) = &self.account {
            format!("{did}/{}", self.id())
        } else {
            // Keep the already encoded proof out of the base64 JSON envelope.
            let metadata = serde_json::to_vec(&(&self.author, self.issued, &self.intro))?;
            format!("{}.{}", URL_SAFE_NO_PAD.encode(metadata), self.signature)
        };
        Ok(format!("{PREFIX}{suffix}"))
    }
    fn row(&self, handle: Option<&str>) -> Result<Value> {
        Ok(
            json!({"id":self.id(),"author":self.author,"post_key":Identity::membership_post_key(&self.signature)?,"handle":handle,"intro":self.intro,"expires":self.issued+LIFETIME,"to":self.to,"link":self.link()?}),
        )
    }
}
fn private_ask(raw: &str) -> Result<Ask> {
    ensure!(raw.len() <= 6400, "Request too large");
    let (metadata, signature) = raw.split_once('.').context("Invalid request link")?;
    let (author, issued, intro) = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(metadata)?)?;
    let ask = Ask {
        author,
        issued,
        intro,
        account: None,
        to: None,
        signature: signature.into(),
    };
    ask.verify(None, now())?;
    Ok(ask)
}
fn active(record: &Value, did: &str) -> Result<Vec<Ask>> {
    let asks: Vec<Ask> = serde_json::from_value(record["asks"].clone())?;
    ensure!(asks.len() <= 4, "Too many requests");
    let mut targets = BTreeSet::new();
    let mut result = Vec::new();
    for ask in asks {
        if ask.issued.saturating_add(LIFETIME) <= now() {
            continue;
        }
        ask.verify(Some(did), now())?;
        ensure!(targets.insert(ask.to.clone()), "Duplicate requests");
        result.push(ask);
    }
    ensure!(
        targets.iter().flatten().count() <= 3,
        "Too many direct requests"
    );
    Ok(result)
}
fn add(asks: &mut Vec<Ask>, ask: Ask) -> Result<Ask> {
    if let Some(previous) = asks.iter().find(|a| a.to == ask.to) {
        ensure!(
            previous.author == ask.author,
            "Another device already requested this invitation"
        );
        ensure!(
            previous.intro == ask.intro,
            "Withdraw your previous request before changing the introduction"
        );
        return Ok(previous.clone());
    }
    ensure!(
        ask.to.is_none() || asks.iter().filter(|a| a.to.is_some()).count() < 3,
        "Withdraw a request first. Three direct requests are already pending."
    );
    asks.push(ask.clone());
    Ok(ask)
}
impl Social {
    pub fn private_request(&self, intro: &str) -> Result<Value> {
        Ask::create(self.store.identity(), None, None, intro)?.row(None)
    }
    async fn requests_at(&self, owner: &BlueskyIdentity) -> Result<(Vec<Ask>, Value)> {
        let Some((value, cid)) = self.record(owner, NS, "self").await? else {
            return Ok((vec![], Value::Null));
        };
        ensure!(cid.is_string(), "Missing request version");
        let did = owner.did.clone();
        Ok((self.membership(move |_| active(&value, &did)).await?, cid))
    }
    async fn sponsor_at(&self, owner: &BlueskyIdentity) -> Result<Option<Value>> {
        let Some(v) = self.read_invite_record(owner, NS, "inbox").await? else {
            return Ok(None);
        };
        if v["listing"].is_null() {
            return Ok(None);
        }
        let listing: Listing = serde_json::from_value(v["listing"].clone())?;
        let author = listing.author.clone();
        let post_key = listing.post_key()?;
        let did = owner.did.clone();
        let root = self.membership(move |_| listing.verify(&did)).await?;
        Ok(Some(
            json!({"did":owner.did,"handle":owner.handle,"author":author,"post_key":post_key,"root":root}),
        ))
    }
    pub async fn find_sponsor(&self, handle: &str) -> Result<Value> {
        let owner = self.http.bluesky_identity(handle).await?;
        self.sponsor_at(&owner)
            .await?
            .context("No open MDT inbox for this account. Share a request link instead.")
    }
    pub async fn request_inbox(&self, enabled: Option<bool>) -> Result<Value> {
        let did = self.invite_account()?;
        let author = self.store.identity().membership_key();
        let open = if let Some(enabled) = enabled {
            let listing = if enabled {
                let account = did.clone();
                Some(
                    self.membership(move |store| store.sponsor_listing(&account))
                        .await?,
                )
            } else {
                None
            };
            self.write_record(&did, NS, "inbox", json!({"listing":listing}), None)
                .await?;
            enabled
        } else {
            let owner = self.http.bluesky_identity(&did).await?;
            self.sponsor_at(&owner)
                .await?
                .is_some_and(|v| v["author"] == author)
        };
        Ok(json!({"enabled":open}))
    }
    pub async fn post_request(&self, target: Option<String>, intro: &str) -> Result<Value> {
        let did = self.invite_account()?;
        let owner = self.http.bluesky_identity(&did).await?;
        if let Some(to) = &target {
            ensure!(valid_did(to) && to != &did, "Choose another account");
            self.find_sponsor(to).await?;
        }
        let (mut asks, cid) = self.requests_at(&owner).await?;
        let previous = asks.len();
        let account = did.clone();
        let intro = intro.to_owned();
        let signed = self
            .membership(move |store| Ask::create(store.identity(), Some(account), target, &intro))
            .await?;
        let ask = add(&mut asks, signed)?;
        if asks.len() != previous {
            self.write_record(&did, NS, "self", json!({"asks":asks}), Some(cid))
                .await?;
        }
        ask.row(Some(&owner.handle))
    }
    pub async fn withdraw_request(&self, id: Option<&str>) -> Result<Value> {
        let did = self.invite_account()?;
        let owner = self.http.bluesky_identity(&did).await?;
        let (mut asks, cid) = self.requests_at(&owner).await?;
        let before = asks.len();
        let author = self.store.identity().membership_key();
        asks.retain(|a| a.author != author || id.is_some_and(|key| key != a.id()));
        if before != asks.len() {
            self.write_record(&did, NS, "self", json!({"asks":asks}), Some(cid))
                .await?;
        }
        Ok(Value::Null)
    }
    pub async fn compose_request(&self) -> Result<Value> {
        let did = self.invite_account()?;
        let owner = self.http.bluesky_identity(&did).await?;
        let ask = self
            .requests_at(&owner)
            .await?
            .0
            .into_iter()
            .find(|a| a.to.is_none() && a.author == self.store.identity().membership_key())
            .context("Create a public request first")?;
        let mut url = Url::parse("https://bsky.app/intent/compose")?;
        url.query_pairs_mut().append_pair(
            "text",
            &format!(
                "I’d love to join MDT. Does anyone have an invitation? {}",
                ask.link()?
            ),
        );
        webbrowser::open(url.as_str())?;
        Ok(Value::Null)
    }
    async fn resolve_ask(&self, link: &str) -> Result<(Ask, Option<String>)> {
        let raw = link
            .trim()
            .strip_prefix(PREFIX)
            .context("Paste an MDT request link")?;
        let (ask, handle) = if let Some((did, id)) = raw.split_once('/') {
            ensure!(valid_did(did) && valid_id(id), "Invalid public request");
            let owner = self.http.bluesky_identity(did).await?;
            let ask = self
                .requests_at(&owner)
                .await?
                .0
                .into_iter()
                .find(|a| a.id() == id)
                .context("Request expired or withdrawn")?;
            if let Some(target) = &ask.to {
                ensure!(
                    target == &self.invite_account()?,
                    "Request addressed to someone else"
                );
            }
            (ask, Some(owner.handle))
        } else {
            let raw = raw.to_owned();
            (self.membership(move |_| private_ask(&raw)).await?, None)
        };
        ensure!(
            ask.author != self.store.identity().membership_key()
                && !self
                    .store
                    .is_blocked(&Identity::membership_post_key(&ask.signature)?)?,
            "Unavailable requester"
        );
        Ok((ask, handle))
    }
    pub async fn review_request(&self, link: &str, approve: bool) -> Result<Value> {
        let (ask, handle) = self.resolve_ask(link).await?;
        if !approve {
            return ask.row(handle.as_deref());
        }
        if ask.to.is_some() {
            ensure!(
                self.request_inbox(None).await?["enabled"] == true,
                "Your public inbox is closed"
            );
        }
        let id = ask.id();
        let grant = self
            .membership(move |store| store.sponsor(&ask.author))
            .await?;
        if let Some(to) = &ask.to {
            self.write_record(
                to,
                NS,
                &format!("answer-{id}"),
                json!({"grant":grant}),
                None,
            )
            .await?;
            return Ok(json!({"delivered":true}));
        }
        Ok(json!({"grant":grant}))
    }
    pub async fn my_requests(&self, answer: Option<&str>) -> Result<Value> {
        let did = self.invite_account()?;
        let me = self.http.bluesky_identity(&did).await?;
        let mut rows = Vec::new();
        for ask in self.requests_at(&me).await?.0 {
            if ask.author != self.store.identity().membership_key()
                || answer.is_some_and(|id| id != ask.id())
            {
                continue;
            }
            let mut row = ask.row(None)?;
            if let Some(to) = &ask.to {
                let response = async {
                    let owner = self.http.bluesky_identity(to).await?;
                    let record = self
                        .read_invite_record(&owner, NS, &format!("answer-{}", ask.id()))
                        .await?;
                    Ok::<_, anyhow::Error>((owner.handle, record))
                }
                .await;
                match response {
                    Ok((handle, record)) => {
                        row["handle"] = json!(handle);
                        row["ready"] = json!(record.is_some());
                        if answer.is_some() {
                            let record = record.context("No invitation yet")?;
                            let grant = record["grant"].as_str().context("Missing invitation")?;
                            return Ok(json!({"grant":grant}));
                        }
                    }
                    Err(e) if answer.is_some() => return Err(e),
                    Err(_) => row["unavailable"] = json!(true),
                }
            }
            rows.push(row)
        }
        ensure!(answer.is_none(), "No matching request");
        Ok(json!(rows))
    }
}

// Deliberately bounded and on demand. The public graph supplies candidates
// only. Look up each account's authoritative repository before showing it.
impl Social {
    async fn contacts_for_requests(&self, me: &str, following: bool) -> Result<Vec<String>> {
        let (method, direction) = if following {
            ("getFollows", "following")
        } else {
            ("getFollowers", "followers")
        };
        let mut url = Url::parse(&format!(
            "https://public.api.bsky.app/xrpc/app.bsky.graph.{method}"
        ))?;
        url.query_pairs_mut()
            .extend_pairs([("actor", me), ("limit", "100")]);
        let data: Value = self.http.json(url.as_str()).await?;
        Ok(crate::graph::parse_page("bluesky", direction, &data)?
            .0
            .into_iter()
            .take(100)
            .map(|p| p.id)
            .collect())
    }

    pub async fn request_connections(
        self: &std::sync::Arc<Self>,
        inbox: bool,
        offset: usize,
    ) -> Result<Value> {
        let me = self.invite_account()?;
        if inbox {
            ensure!(
                self.request_inbox(None).await?["enabled"] == true,
                "Open your public inbox first"
            );
        }
        let (following, followers) = tokio::try_join!(
            self.contacts_for_requests(&me, true),
            self.contacts_for_requests(&me, false)
        )?;
        let mut seen = BTreeSet::new();
        let mut candidates: Vec<_> = following
            .iter()
            .chain(followers.iter())
            .filter(|did| **did != me && seen.insert(*did))
            .map(|did| {
                let relation = if !following.contains(did) {
                    "Follower"
                } else if followers.contains(did) {
                    "Mutual follow"
                } else {
                    "Following"
                };
                (did, relation)
            })
            .filter(|(_, relation)| inbox || *relation != "Follower")
            .collect();
        candidates.sort_by_key(|(_, relation)| *relation != "Mutual follow");
        let mut rows = Vec::new();
        let mut failed = 0;
        let end = offset.saturating_add(16).min(candidates.len());
        for chunk in candidates.get(offset..end).unwrap_or_default().chunks(4) {
            let mut jobs = tokio::task::JoinSet::new();
            for &(did, relation) in chunk {
                let did = did.clone();
                let social = self.clone();
                let me = me.clone();
                jobs.spawn(async move {
                    let owner = social.http.bluesky_identity(&did).await?;
                    let mut row = if inbox {
                        let Some(ask) = social
                            .requests_at(&owner)
                            .await?
                            .0
                            .into_iter()
                            .find(|a| a.to.as_deref() == Some(&me))
                        else {
                            return Ok::<_, anyhow::Error>(None);
                        };
                        ask.row(Some(&owner.handle))?
                    } else {
                        let Some(sponsor) = social.sponsor_at(&owner).await? else {
                            return Ok(None);
                        };
                        sponsor
                    };
                    if social
                        .store
                        .is_blocked(row["post_key"].as_str().context("No author")?)?
                    {
                        return Ok(None);
                    }
                    row["relationship"] = json!(relation);
                    Ok(Some(row))
                });
            }
            while let Some(result) = jobs.join_next().await {
                match result {
                    Ok(Ok(Some(row))) => rows.push(row),
                    Ok(Ok(None)) => (),
                    _ => failed += 1,
                }
            }
        }
        rows.sort_by_key(|row| row["relationship"] != "Mutual follow");
        Ok(
            json!({"rows":rows,"next":(end<candidates.len()).then_some(end),"failed":failed,"checked":end}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ACCOUNT: &str = "did:plc:aaaaaaaaaaaaaaaaaaaaaaaa";
    fn target(ch: char) -> String {
        format!("did:plc:{}", ch.to_string().repeat(24))
    }
    #[test]
    fn private_link_is_self_contained_tamper_evident_and_expires() {
        let id = Identity::generate();
        let mut ask = Ask::create(&id, None, None, "Hello").unwrap();
        let link = ask.link().unwrap();
        assert_eq!(
            private_ask(link.strip_prefix(PREFIX).unwrap())
                .unwrap()
                .author,
            id.membership_key()
        );
        assert!(ask.verify(None, ask.issued + LIFETIME).is_err());
        assert!(ask.verify(Some(ACCOUNT), now()).is_err());
        ask.intro.push('!');
        assert!(ask.verify(None, now()).is_err());
        assert!(Ask::create(&id, None, None, &"x".repeat(201)).is_err());
    }
    #[test]
    fn longest_private_intro_fits_and_classical_requests_fail() {
        let id = Identity::generate();
        let mut ask = Ask::create(&id, None, None, &"🌱".repeat(200)).unwrap();
        let link = ask.link().unwrap();
        let raw = link.strip_prefix(PREFIX).unwrap();
        assert_eq!(private_ask(raw).unwrap().intro, ask.intro);
        ask.signature = id.sign(&ask.message().unwrap());
        assert!(private_ask(ask.link().unwrap().strip_prefix(PREFIX).unwrap()).is_err());
        let public = Ask::create(&id, Some(ACCOUNT.into()), None, "Hi").unwrap();
        assert!(public.link().unwrap().len() < 150);
    }

    #[test]
    fn public_requests_are_owner_bound_and_capped_per_account() {
        let id = Identity::generate();
        let make = |to| Ask::create(&id, Some(ACCOUNT.into()), to, "Hi").unwrap();
        let mut asks = vec![];
        for c in ['b', 'b', 'c', 'd'] {
            add(&mut asks, make(Some(target(c)))).unwrap();
        }
        assert_eq!(asks.len(), 3);
        assert!(add(&mut asks, make(Some(target('e')))).is_err());
        add(&mut asks, make(None)).unwrap();
        let mut record = json!({"asks":asks});
        assert_eq!(active(&record, ACCOUNT).unwrap().len(), 4);
        assert!(active(&record, &target('f')).is_err());
        record["asks"][0]["to"] = json!(target('e'));
        assert!(active(&record, ACCOUNT).is_err());
        assert!(
            private_ask(&URL_SAFE_NO_PAD.encode(serde_json::to_vec(&asks[0]).unwrap())).is_err()
        );
    }
}
