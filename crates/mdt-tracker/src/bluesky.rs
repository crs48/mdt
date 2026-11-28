//! Public AT Protocol records are discovery hints, verified at the authoritative PDS.
//! No feed posts, private identifiers, post inventories, or private network addresses.
use crate::protocol::{Announcement, Binding, Match};
use anyhow::{Context, Result, ensure};
use mdt_core::{Identity, now};
use mdt_social::{
    Social,
    http::{SafeHttp, check_status, public_url, read_limited},
    identity::{BlueskyIdentity, valid_did},
    proof::Proof,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::BTreeMap;
use url::Url;

pub const COLLECTION: &str = mdt_social::proof::DISCOVERY_COLLECTION;
pub const DEFAULT_RELAYS: [&str; 2] = [
    "https://bsky.network",
    "https://relay1.us-west.bsky.network",
];
const MAX_RESPONSE: usize = 1024 * 1024;
const MAX_RECORD: usize = 24 * 1024;
const MAX_KEYS: usize = 16;
const MAX_DEVICES: usize = 32;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    #[serde(rename = "$type")]
    pub kind: String,
    pub proof: Proof,
    pub announcement: Announcement,
}
impl Record {
    pub fn create(identity: &Identity, did: &str, ticket: String, at: u64) -> Result<Self> {
        let record = Self {
            kind: COLLECTION.into(),
            proof: Proof::create(identity, did)?,
            announcement: Announcement::create(identity, ticket, vec![], at)?,
        };
        record.verify(did, at)?;
        Ok(record)
    }
    pub fn rkey(&self) -> Result<String> {
        let peer = mdt_net::decode_ticket(&self.announcement.presence.ticket)?;
        Ok(format!("{}.{}", self.proof.claim.author, peer.address.id))
    }
    pub fn verify(&self, did: &str, at: u64) -> Result<()> {
        ensure!(self.kind == COLLECTION, "Unexpected discovery record type");
        self.proof.verify(at)?;
        self.announcement.verify(at)?;
        ensure!(
            self.proof.claim.did == did
                && self.proof.claim.author == self.announcement.presence.author,
            "Discovery account/key mismatch"
        );
        ensure!(
            self.announcement.presence.posts.is_empty(),
            "AT discovery must not contain a post inventory"
        );
        let peer = mdt_net::decode_ticket(&self.announcement.presence.ticket)?;
        ensure!(
            !peer.address.is_empty(),
            "Discovery requires a public relay route"
        );
        for address in &peer.address.addrs {
            ensure!(
                address.is_relay(),
                "Private/direct addresses must not enter AT discovery"
            );
            // RelayUrl implements Display; reject credentials, local literals and non-HTTPS routes.
            if let iroh::TransportAddr::Relay(relay) = address {
                public_url(relay.as_str())?;
            }
        }
        ensure!(
            serde_json::to_vec(self)?.len() <= MAX_RECORD,
            "Discovery record is too large"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Publication {
    pub did: String,
    pub rkey: String,
    pub expires_at: u64,
    pub ticket: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RepoPage {
    pub repos: Vec<Repo>,
    pub cursor: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Repo {
    pub did: String,
}
#[derive(Deserialize)]
struct RecordPage {
    records: Vec<Entry>,
    cursor: Option<String>,
}
#[derive(Deserialize)]
struct Entry {
    uri: String,
    value: Value,
}

pub(crate) trait Directory {
    async fn lookup(&self, did: &str) -> Result<Vec<Match>>;
    async fn publish(&self, record: &Record) -> Result<()>;
    async fn remove(&self, published: &Publication) -> Result<()>;
    async fn repos(&self, relay: &str, cursor: Option<&str>, limit: usize) -> Result<RepoPage>;
}
pub struct Atproto<'a> {
    pub social: &'a Social,
}
async fn json<T: DeserializeOwned>(http: &SafeHttp, url: Url) -> Result<T> {
    let response = http.get(url.as_str()).await?;
    check_status(&response)?;
    Ok(serde_json::from_slice(
        &read_limited(response, MAX_RESPONSE).await?,
    )?)
}
fn record_url(pds: &str, did: &str, collection: &str, limit: usize) -> Result<Url> {
    let mut url = Url::parse(&format!("{pds}/xrpc/com.atproto.repo.listRecords"))?;
    url.query_pairs_mut().extend_pairs([
        ("repo", did),
        ("collection", collection),
        ("limit", &limit.to_string()),
    ]);
    Ok(url)
}
fn binding(proof: Proof, identity: &BlueskyIdentity, at: u64) -> Binding {
    Binding {
        platform: "bluesky".into(),
        account: identity.did.clone(),
        handle: identity.handle.clone(),
        author: proof.claim.author.clone(),
        verified_at: at,
        expires_at: proof.claim.expires_at.min(at + 86400),
        alias: None,
        proof: Some(proof),
    }
}
fn verify_pages(
    identity: &BlueskyIdentity,
    keys: RecordPage,
    devices: RecordPage,
    at: u64,
) -> Result<Vec<Match>> {
    ensure!(
        keys.records.len() <= MAX_KEYS && devices.records.len() <= MAX_DEVICES,
        "Too many discovery records in one account"
    );
    ensure!(
        keys.cursor.is_none() && devices.cursor.is_none(),
        "Account exceeds the supported discovery key/device limit"
    );
    let mut identities = BTreeMap::new();
    let key_prefix = format!("at://{}/{}/", identity.did, mdt_social::proof::COLLECTION);
    for entry in keys.records {
        let Some(author) = entry.uri.strip_prefix(&key_prefix) else {
            continue;
        };
        if entry.value["$type"] != mdt_social::proof::COLLECTION {
            continue;
        }
        let Ok(proof) = serde_json::from_value::<Proof>(entry.value["proof"].clone()) else {
            continue;
        };
        if proof.verify(at).is_ok()
            && proof.claim.did == identity.did
            && proof.claim.author == author
        {
            identities.insert(author.to_owned(), binding(proof, identity, at));
        }
    }
    let mut result = Vec::new();
    for entry in devices.records {
        let Ok(record) = serde_json::from_value::<Record>(entry.value) else {
            continue;
        };
        if record.verify(&identity.did, at).is_err() {
            continue;
        }
        let expected = format!("at://{}/{}/{}", identity.did, COLLECTION, record.rkey()?);
        if entry.uri != expected {
            continue;
        }
        // Presence in this account's authoritative repository plus both signatures
        // establishes the binding even if its separate identity record needs renewal.
        identities.remove(&record.proof.claim.author);
        result.push(Match {
            binding: binding(record.proof, identity, at),
            presence: Some(record.announcement),
        });
    }
    result.extend(identities.into_values().map(|binding| Match {
        binding,
        presence: None,
    }));
    Ok(result)
}
impl Directory for Atproto<'_> {
    async fn lookup(&self, did: &str) -> Result<Vec<Match>> {
        ensure!(valid_did(did), "Discovery lookup requires a Bluesky DID");
        let identity = self.social.http.bluesky_identity(did).await?;
        let (keys, devices) = tokio::try_join!(
            json(
                &self.social.http,
                record_url(&identity.pds, did, mdt_social::proof::COLLECTION, MAX_KEYS)?
            ),
            json(
                &self.social.http,
                record_url(&identity.pds, did, COLLECTION, MAX_DEVICES)?
            )
        )?;
        verify_pages(&identity, keys, devices, now())
    }
    async fn publish(&self, record: &Record) -> Result<()> {
        record.verify(&record.proof.claim.did, now())?;
        self.social
            .publish_discovery_record(&record.rkey()?, serde_json::to_value(record)?)
            .await
    }
    async fn remove(&self, published: &Publication) -> Result<()> {
        self.social
            .remove_discovery_record(&published.did, &published.rkey)
            .await
    }
    async fn repos(&self, relay: &str, cursor: Option<&str>, limit: usize) -> Result<RepoPage> {
        ensure!(
            (1..=10).contains(&limit),
            "Bootstrap pages contain 1–10 accounts"
        );
        ensure!(
            cursor.is_none_or(|c| c.len() <= 2048),
            "Bootstrap cursor is too long"
        );
        let mut url = public_url(relay)?;
        ensure!(
            url.path() == "/" && url.query().is_none(),
            "Relay must be a public HTTPS origin"
        );
        url.set_path("/xrpc/com.atproto.sync.listReposByCollection");
        url.query_pairs_mut()
            .extend_pairs([("collection", COLLECTION), ("limit", &limit.to_string())]);
        if let Some(cursor) = cursor {
            url.query_pairs_mut().append_pair("cursor", cursor);
        }
        let page: RepoPage = json(&self.social.http, url).await?;
        ensure!(
            page.repos.len() <= limit && page.repos.iter().all(|repo| valid_did(&repo.did)),
            "Invalid relay discovery page"
        );
        ensure!(
            page.cursor.as_ref().is_none_or(|c| c.len() <= 2048),
            "Relay cursor is too long"
        );
        Ok(page)
    }
}

#[derive(Serialize)]
pub struct BootstrapPage {
    pub source: &'static str,
    pub relay: String,
    pub accounts: Vec<String>,
    pub peers: Vec<Match>,
    pub next: Option<String>,
    pub warnings: Vec<String>,
}
pub async fn bootstrap(
    social: &Social,
    relay: Option<String>,
    cursor: Option<String>,
    limit: Option<usize>,
) -> Result<BootstrapPage> {
    let directory = Atproto { social };
    bootstrap_with(
        &directory,
        relay.as_deref().unwrap_or(DEFAULT_RELAYS[0]),
        cursor.as_deref(),
        limit.unwrap_or(4),
    )
    .await
}
pub(crate) async fn bootstrap_with(
    directory: &impl Directory,
    relay: &str,
    cursor: Option<&str>,
    limit: usize,
) -> Result<BootstrapPage> {
    let page = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        directory.repos(relay, cursor, limit),
    )
    .await
    .context("Bluesky relay timed out")??;
    let mut result = BootstrapPage {
        source: "bluesky",
        relay: relay.into(),
        accounts: vec![],
        peers: vec![],
        next: page.cursor,
        warnings: vec![],
    };
    for repo in page.repos {
        result.accounts.push(repo.did.clone());
        match tokio::time::timeout(
            std::time::Duration::from_secs(8),
            directory.lookup(&repo.did),
        )
        .await
        {
            Ok(Ok(found)) => result
                .peers
                .extend(found.into_iter().filter(|found| found.presence.is_some())),
            Ok(Err(error)) => result.warnings.push(format!("{}: {error:#}", repo.did)),
            Err(_) => result.warnings.push(format!("{}: PDS timed out", repo.did)),
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    const DID: &str = "did:plc:abcdefghijklmnopqrstuvwx";
    fn ticket(identity: &Identity, seed: u8, address: Option<&str>) -> String {
        let endpoint = iroh::SecretKey::from_bytes(&[seed; 32]).public();
        let mut addr = iroh::EndpointAddr::new(endpoint)
            .with_relay_url("https://relay.example.com".parse().unwrap());
        if let Some(address) = address {
            addr = addr.with_ip_addr(address.parse().unwrap());
        }
        mdt_net::encode_ticket(
            identity,
            mdt_net::PeerInfo {
                address: addr,
                author: identity.public_key(),
                name: "Test".into(),
                epoch: "1".repeat(32),
            },
        )
        .unwrap()
    }
    fn record(identity: &Identity, seed: u8) -> Record {
        Record::create(identity, DID, ticket(identity, seed, None), now()).unwrap()
    }
    fn identity() -> BlueskyIdentity {
        BlueskyIdentity {
            did: DID.into(),
            handle: "friend.example.com".into(),
            pds: "https://pds.example.com".into(),
        }
    }
    fn entry(record: &Record) -> Entry {
        Entry {
            uri: format!("at://{DID}/{COLLECTION}/{}", record.rkey().unwrap()),
            value: serde_json::to_value(record).unwrap(),
        }
    }
    fn empty() -> RecordPage {
        RecordPage {
            records: vec![],
            cursor: None,
        }
    }
    #[test]
    fn discovery_rejects_forgery_expiry_wrong_accounts_and_private_addresses() {
        let signer = Identity::generate();
        let original = record(&signer, 1);
        original.verify(DID, now()).unwrap();
        assert!(original.verify(DID, now() + 901).is_err());
        assert!(
            original
                .verify("did:plc:zyxwvutsrqponmlkjihgfedcb", now())
                .is_err()
        );
        let mut forged = original.clone();
        forged.announcement.presence.ticket = ticket(&signer, 2, None);
        assert!(forged.verify(DID, now()).is_err());
        let mut forged = original.clone();
        forged.proof = Proof::create(&Identity::generate(), DID).unwrap();
        assert!(forged.verify(DID, now()).is_err());
        assert!(
            Record::create(
                &signer,
                DID,
                ticket(&signer, 1, Some("192.168.1.20:1234")),
                now()
            )
            .is_err()
        );
        let mut peer = mdt_net::decode_ticket(&ticket(&signer, 1, None)).unwrap();
        peer.address.addrs = [iroh::TransportAddr::Relay(
            "https://127.0.0.1".parse().unwrap(),
        )]
        .into();
        assert!(
            Record::create(
                &signer,
                DID,
                mdt_net::encode_ticket(&signer, peer).unwrap(),
                now()
            )
            .is_err()
        );
        let mut inventory = original.clone();
        inventory.announcement = Announcement::create(
            &signer,
            ticket(&signer, 1, None),
            vec!["a".repeat(64)],
            now(),
        )
        .unwrap();
        assert!(inventory.verify(DID, now()).is_err());
    }
    #[test]
    fn devices_have_independent_stable_keys_and_records_contain_no_inventory() {
        let signer = Identity::generate();
        let a = record(&signer, 1);
        let b = record(&signer, 2);
        assert_ne!(a.rkey().unwrap(), b.rkey().unwrap());
        assert_eq!(a.rkey().unwrap(), record(&signer, 1).rkey().unwrap());
        assert_eq!(a.rkey().unwrap().len(), 129);
        let raw = serde_json::to_string(&a).unwrap();
        assert!(raw.len() < 4096);
        let mut private = serde_json::to_value(a).unwrap();
        private["email"] = serde_json::json!("private@example.com");
        assert!(serde_json::from_value::<Record>(private).is_err());
    }
    #[test]
    fn repository_uri_account_and_record_limits_are_checked() {
        let signer = Identity::generate();
        let a = record(&signer, 1);
        let b = record(&signer, 2);
        let mut bad_uri = entry(&a);
        bad_uri.uri = format!("at://someone.else/{COLLECTION}/forged");
        let peers = verify_pages(
            &identity(),
            empty(),
            RecordPage {
                records: vec![bad_uri, entry(&a), entry(&b)],
                cursor: None,
            },
            now(),
        )
        .unwrap();
        assert_eq!(peers.len(), 2);
        assert!(
            peers
                .iter()
                .all(|peer| peer.binding.author == signer.public_key() && peer.presence.is_some())
        );
        assert!(
            verify_pages(
                &identity(),
                empty(),
                RecordPage {
                    records: vec![],
                    cursor: Some("more".into())
                },
                now()
            )
            .is_err()
        );
        assert!(
            verify_pages(
                &identity(),
                empty(),
                RecordPage {
                    records: (0..33).map(|_| entry(&a)).collect(),
                    cursor: None
                },
                now()
            )
            .is_err()
        );
        assert!(
            verify_pages(
                &identity(),
                empty(),
                RecordPage {
                    records: vec![entry(&a)],
                    cursor: None
                },
                now() + 901
            )
            .unwrap()
            .is_empty()
        );
    }
    #[test]
    fn offline_accounts_can_be_found_without_a_serving_device() {
        let signer = Identity::generate();
        let proof = Proof::create(&signer, DID).unwrap();
        let key = Entry {
            uri: format!(
                "at://{DID}/{}/{}",
                mdt_social::proof::COLLECTION,
                signer.public_key()
            ),
            value: serde_json::json!({"$type":mdt_social::proof::COLLECTION,"proof":proof}),
        };
        let found = verify_pages(
            &identity(),
            RecordPage {
                records: vec![key],
                cursor: None,
            },
            empty(),
            now(),
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].presence.is_none());
        assert_eq!(found[0].binding.account, DID);
    }
}
