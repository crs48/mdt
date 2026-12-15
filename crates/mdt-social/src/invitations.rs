//! Public, DID-addressed invitations. The Bluesky post is a transport for a
//! link. Only records read from the named account's own PDS authorize a claim.
use crate::{
    Social,
    http::{check_status, read_limited},
    identity::{BlueskyIdentity, valid_did, valid_handle},
    oauth_store, xrpc,
};
use anyhow::{Context, Result, ensure};
use jacquard_common::{bos::DefaultStr, xrpc::XrpcClient};
use mdt_core::{
    community::bluesky::{Claim, Ticket},
    document::valid_id,
};
use serde_json::{Value, json};
use url::Url;

pub mod requests;

const COLLECTION: &str = "sh.mdt.community.invite";
const PREFIX: &str = "https://mdt.sh/invite/#";
const POST: &str = "app.bsky.feed.post";

fn link(ticket: &Ticket) -> String {
    format!("{PREFIX}{}/{}", ticket.issuer, ticket.id())
}
fn address(raw: &str) -> Result<(&str, &str)> {
    let (did, key) = raw
        .trim()
        .strip_prefix(PREFIX)
        .and_then(|v| v.split_once('/'))
        .context("Paste an MDT invitation link or a Bluesky post URL")?;
    ensure!(
        valid_did(did) && did.len() <= 256 && valid_id(key),
        "Invalid invitation address"
    );
    Ok((did, key))
}
fn post_address(raw: &str) -> Result<(&str, &str)> {
    let (account, key) = raw
        .strip_prefix("https://bsky.app/profile/")
        .and_then(|v| v.split(['?', '#']).next())
        .and_then(|v| v.trim_end_matches('/').split_once("/post/"))
        .context("Expected a Bluesky post link")?;
    ensure!(
        (valid_did(account) || valid_handle(account))
            && key.len() == 13
            && key
                .bytes()
                .all(|b| b.is_ascii_lowercase() || matches!(b, b'2'..=b'7')),
        "Invalid Bluesky post URL"
    );
    Ok((account, key))
}
fn post_link(record: &Value) -> Result<String> {
    let links = record["facets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|facet| facet["features"].as_array().into_iter().flatten())
        .filter(|f| f["$type"] == "app.bsky.richtext.facet#link")
        .filter_map(|f| f["uri"].as_str());
    let text = record["text"]
        .as_str()
        .unwrap_or_default()
        .split_whitespace();
    links
        .chain(text)
        .find(|v| address(v).is_ok())
        .map(String::from)
        .context("This post has no MDT invitation")
}
fn ticket_for(record: &Value, did: &str, key: &str) -> Result<Ticket> {
    let ticket: Ticket = serde_json::from_value(record["ticket"].clone())?;
    ticket.verify()?;
    ensure!(
        ticket.issuer == did && ticket.id() == key && valid_did(&ticket.recipient),
        "Invitation does not match this account or link"
    );
    Ok(ticket)
}

impl Social {
    // Keep hybrid signing, graph verification and durable writes off async worker stacks.
    async fn membership<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mdt_core::Store) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || work(&store)).await?
    }

    fn invite_account(&self) -> Result<String> {
        self.snapshot()?
            .settings
            .accounts
            .get("bluesky")
            .map(|v| v.id.clone())
            .context("Connect Bluesky to continue")
    }
    async fn read_invite_record(
        &self,
        owner: &BlueskyIdentity,
        collection: &str,
        key: &str,
    ) -> Result<Option<Value>> {
        Ok(self
            .record(owner, collection, key)
            .await?
            .map(|(value, _)| value))
    }
    async fn record(
        &self,
        owner: &BlueskyIdentity,
        collection: &str,
        key: &str,
    ) -> Result<Option<(Value, Value)>> {
        let mut url = Url::parse(&format!("{}/xrpc/com.atproto.repo.getRecord", owner.pds))?;
        url.query_pairs_mut().extend_pairs([
            ("repo", owner.did.as_str()),
            ("collection", collection),
            ("rkey", key),
        ]);
        let response = self.http.get(url.as_str()).await?;
        if matches!(response.status().as_u16(), 400 | 404) {
            let value: Value = serde_json::from_slice(&read_limited(response, 8192).await?)?;
            ensure!(
                value["error"] == "RecordNotFound",
                "Could not read invitation record"
            );
            return Ok(None);
        }
        check_status(&response)?;
        let mut response: Value =
            serde_json::from_slice(&read_limited(response, 768 * 1024).await?)?;
        ensure!(
            response["uri"] == format!("at://{}/{collection}/{key}", owner.did)
                && response["value"]["$type"] == collection,
            "Unexpected repository record"
        );
        Ok(Some((response["value"].take(), response["cid"].take())))
    }
    async fn put_invite(&self, did: &str, key: &str, value: Value) -> Result<()> {
        self.write_record(did, COLLECTION, key, value, None).await
    }
    async fn write_record(
        &self,
        did: &str,
        collection: &str,
        key: &str,
        mut value: Value,
        previous: Option<Value>,
    ) -> Result<()> {
        let _guard = self.start()?;
        ensure!(self.invite_account()? == did, "Bluesky account changed");
        let session =
            oauth_store::restore(&self.http, &self.store.identity().public_key(), did).await?;
        value["$type"] = json!(collection);
        let mut input =
            json!({"repo":did,"collection":collection,"rkey":key,"record":value,"validate":false});
        if let Some(cid) = previous {
            input["swapRecord"] = cid;
        }
        let response = session.send(xrpc::PutRecord(input)).await?;
        let result = response.parse::<DefaultStr>().context(
            "Could not publish invitation metadata. Reconnect Bluesky to grant invitation access.",
        )?;
        ensure!(
            result["uri"] == format!("at://{did}/{collection}/{key}"),
            "Unexpected invitation write response"
        );
        Ok(())
    }

    pub async fn bluesky_invite(&self, handle: &str, expected_did: Option<&str>) -> Result<Value> {
        let recipient = self.http.bluesky_identity(handle).await?;
        let Some(expected) = expected_did else {
            return Ok(json!({"handle":recipient.handle,"did":recipient.did}));
        };
        ensure!(
            recipient.did == expected,
            "This handle changed owners. Check the account again."
        );
        let issuer = self.invite_account()?;
        ensure!(issuer != recipient.did, "Choose a different account");
        let account = issuer.clone();
        let handle = recipient.handle.clone();
        let r = self
            .membership(move |store| store.reserve_bluesky(&account, &recipient.did, &handle))
            .await?;
        if !r.published {
            self.put_invite(&issuer, &r.ticket.id(), json!({"ticket":r.ticket}))
                .await?;
            self.store.mark_bluesky_published(&r.ticket, false)?;
        }
        Ok(json!({"link":link(&r.ticket),"handle":recipient.handle}))
    }

    pub fn compose_bluesky_invite(&self, id: &str) -> Result<()> {
        let r = self
            .store
            .community_status()?
            .bluesky
            .into_iter()
            .find(|r| r.ticket.id() == id && r.published)
            .context("Invitation unavailable")?;
        ensure!(
            self.invite_account()? == r.ticket.issuer,
            "Reconnect the inviting account"
        );
        let mut url = Url::parse("https://bsky.app/intent/compose")?;
        url.query_pairs_mut().append_pair(
            "text",
            &format!(
                "@{} I invited you to join me on MDT! {}",
                r.handle,
                link(&r.ticket)
            ),
        );
        webbrowser::open(url.as_str())?;
        Ok(())
    }

    async fn load_invite(&self, input: &str) -> Result<(BlueskyIdentity, Ticket, Value)> {
        let raw = input.trim();
        let resolved = if raw.starts_with("https://bsky.app/") {
            let (account, key) = post_address(raw)?;
            let owner = self.http.bluesky_identity(account).await?;
            post_link(
                &self
                    .read_invite_record(&owner, POST, key)
                    .await?
                    .context("Post not found")?,
            )?
        } else {
            raw.into()
        };
        let (did, key) = address(&resolved)?;
        let owner = self.http.bluesky_identity(did).await?;
        let record = self
            .read_invite_record(&owner, COLLECTION, key)
            .await?
            .context("Invitation not found")?;
        let key = key.to_owned();
        let issuer = owner.did.clone();
        let (ticket, status, record) = self
            .membership(move |store| {
                Ok((
                    ticket_for(&record, &issuer, &key)?,
                    store.community_status()?,
                    record,
                ))
            })
            .await?;
        ensure!(
            (status.root.is_empty() || status.root == ticket.root)
                && status.pinned.is_none_or(|v| v == ticket.root),
            "Invitation belongs to a different community"
        );
        Ok((owner, ticket, record))
    }

    pub async fn claim_bluesky_invite(
        &self,
        input: &str,
        confirmed: Option<&str>,
        poll: bool,
    ) -> Result<Value> {
        let (owner, ticket, record) = self.load_invite(input).await?;
        let Some(id) = confirmed else {
            let target = self.http.bluesky_identity(&ticket.recipient).await?;
            return Ok(
                json!({"id":ticket.id(),"link":link(&ticket),"inviter":owner.handle,"recipient":target.handle,"did":target.did,"root":ticket.root}),
            );
        };
        ensure!(ticket.id() == id, "Invitation changed. Preview it again.");
        let did = self.invite_account()?;
        ensure!(
            did == ticket.recipient,
            "Only the invited Bluesky account can accept this link"
        );
        if let Some(grant) = record["grant"].as_str() {
            let grant = grant.to_owned();
            self.membership(move |store| store.accept_bluesky(&ticket, &did, &grant))
                .await?;
            return Ok(json!({"joined":true}));
        }
        if !poll {
            let claim = self
                .membership(move |store| ticket.claim(store.identity()))
                .await?;
            self.put_invite(&did, &format!("claim-{id}"), json!({"claim":claim}))
                .await?;
        }
        Ok(json!({"joined":false}))
    }

    pub async fn check_bluesky_invite(&self, id: &str) -> Result<bool> {
        let r = self
            .store
            .community_status()?
            .bluesky
            .into_iter()
            .find(|r| r.ticket.id() == id)
            .context("Invitation missing")?;
        let ticket = r.ticket;
        ensure!(
            self.invite_account()? == ticket.issuer,
            "Reconnect the original inviting account"
        );
        if r.delivered {
            return Ok(true);
        }
        if !r.published {
            self.put_invite(&ticket.issuer, id, json!({"ticket":ticket}))
                .await?;
            self.store.mark_bluesky_published(&ticket, false)?;
            return Ok(false);
        }
        let grant = if let Some(key) = r.bound {
            self.membership(move |store| store.community_invite(&key))
                .await?
        } else {
            let owner = self.http.bluesky_identity(&ticket.recipient).await?;
            let Some(record) = self
                .read_invite_record(&owner, COLLECTION, &format!("claim-{id}"))
                .await?
            else {
                return Ok(false);
            };
            let claim: Claim = serde_json::from_value(record["claim"].clone())?;
            let pending = ticket.clone();
            self.membership(move |store| store.bind_bluesky(&pending, &owner.did, &claim))
                .await?
        };
        self.put_invite(&ticket.issuer, id, json!({"ticket":ticket,"grant":grant}))
            .await?;
        self.store.mark_bluesky_published(&ticket, true)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: &str = "did:plc:aaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "did:plc:bbbbbbbbbbbbbbbbbbbbbbbb";
    #[test]
    fn truncated_post_text_uses_the_complete_facet_and_rejects_other_origins() {
        let link = format!("{PREFIX}{A}/{}", "c".repeat(64));
        let post = json!({"text":"@guest.test mdt.sh/invite/…","facets":[{"features":[{"$type":"app.bsky.richtext.facet#link","uri":link}]}]});
        assert_eq!(post_link(&post).unwrap(), link);
        assert_eq!(address(&link).unwrap().0, A);
        assert!(address(&link.replace("mdt.sh", "mdt.sh.example.com")).is_err());
        assert!(
            post_address("https://bsky.app/profile/friend.test/post/3kbkzpxxjxa2l?foo=1").is_ok()
        );
        assert!(
            post_address("https://bsky.app/profile/friend.test/post/3kbkzpxxjxa2l/extra").is_err()
        );
        assert!(post_link(&json!({"text":"@guest.test join me!"})).is_err());
    }
    #[test]
    fn pasted_invites_must_match_repository_and_ticket_digest() {
        let dir = tempfile::tempdir().unwrap();
        let store = mdt_core::Store::open(dir.path()).unwrap();
        store.community_found().unwrap();
        let ticket = store.reserve_bluesky(A, B, "guest.test").unwrap().ticket;
        let mut record = json!({"ticket":ticket});
        assert_eq!(ticket_for(&record, A, &ticket.id()).unwrap(), ticket);
        assert!(ticket_for(&record, B, &ticket.id()).is_err());
        assert!(ticket_for(&record, A, &"f".repeat(64)).is_err());
        record["ticket"]["recipient"] = json!("did:plc:cccccccccccccccccccccccc");
        assert!(ticket_for(&record, A, &ticket.id()).is_err());
    }
}
