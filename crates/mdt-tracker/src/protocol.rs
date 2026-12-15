use anyhow::{Result, ensure};
use mdt_core::{Identity, document::valid_id};
use serde::{Deserialize, Serialize};

pub const PRESENCE_LIFETIME: u64 = 900;
pub const MAX_ADVERTISED_POSTS: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Presence {
    pub format: String,
    pub author: String,
    pub ticket: String,
    pub issued_at: u64,
    pub expires_at: u64,
    pub posts: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Announcement {
    pub presence: Presence,
    pub signature: String,
}
fn signing_bytes(presence: &Presence) -> Result<Vec<u8>> {
    let mut bytes = b"MDT public tracker presence v1\0".to_vec();
    bytes.extend(serde_jcs::to_vec(presence)?);
    Ok(bytes)
}
impl Announcement {
    pub fn create(
        identity: &Identity,
        ticket: String,
        posts: Vec<String>,
        now: u64,
    ) -> Result<Self> {
        let presence = Presence {
            format: "mdt.presence/1".into(),
            author: identity.public_key(),
            ticket,
            issued_at: now,
            expires_at: now + PRESENCE_LIFETIME,
            posts,
        };
        let signature = identity.sign(&signing_bytes(&presence)?);
        let result = Self {
            presence,
            signature,
        };
        result.verify(now)?;
        Ok(result)
    }
    pub fn verify(&self, now: u64) -> Result<()> {
        let presence = &self.presence;
        ensure!(
            presence.format == "mdt.presence/1" && valid_id(&presence.author),
            "Invalid presence format or author"
        );
        ensure!(
            presence.issued_at <= now + 60
                && presence.expires_at > now
                && presence.expires_at > presence.issued_at
                && presence.expires_at - presence.issued_at <= PRESENCE_LIFETIME,
            "Presence expired or outside its validity interval"
        );
        ensure!(
            presence.posts.len() <= MAX_ADVERTISED_POSTS
                && presence.posts.iter().all(|id| valid_id(id)),
            "Invalid post inventory"
        );
        let peer = mdt_net::decode_ticket(&presence.ticket)?;
        ensure!(
            peer.author == presence.author,
            "Ticket belongs to another author"
        );
        Identity::verify(&presence.author, &signing_bytes(presence)?, &self.signature)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountQuery {
    pub platform: String,
    pub account: String,
}
impl AccountQuery {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            match self.platform.as_str() {
                "bluesky" => mdt_social::identity::valid_did(&self.account),
                "x" =>
                    !self.account.is_empty()
                        && self.account.len() <= 32
                        && self.account.bytes().all(|c| c.is_ascii_digit()),
                "x_alias" => valid_id(&self.account),
                _ => false,
            },
            "Lookup requires a public Bluesky DID, X account ID, or namespaced X alias hash"
        );
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Binding {
    pub platform: String,
    pub account: String,
    pub handle: String,
    pub author: String,
    pub verified_at: u64,
    pub expires_at: u64,
    pub alias: Option<String>,
    pub proof: Option<mdt_social::proof::Proof>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Match {
    pub binding: Binding,
    pub presence: Option<Announcement>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlueskyLink {
    pub did: String,
    pub author: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lookup {
    pub accounts: Vec<AccountQuery>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicPost {
    pub post: mdt_core::Document,
    pub published_at: u64,
    pub signature: String,
}
impl PublicPost {
    fn bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = b"MDT public cache publication v1\0".to_vec();
        bytes.extend(serde_jcs::to_vec(&serde_json::json!({"author":self.post.metadata.author,"post_id":self.post.id,"published_at":self.published_at}))?);
        Ok(bytes)
    }
    pub fn create(identity: &Identity, post: mdt_core::Document) -> Result<Self> {
        ensure!(
            post.metadata.author == identity.public_key(),
            "Only the author can authorize public caching"
        );
        let mut result = Self {
            post,
            published_at: mdt_core::now(),
            signature: String::new(),
        };
        result.signature = identity.sign(&result.bytes()?);
        Ok(result)
    }
    pub fn verify(&self, now: u64) -> Result<()> {
        self.post.verify()?;
        ensure!(
            self.published_at <= now + 60 && now.saturating_sub(self.published_at) <= 86400,
            "Public caching authorization has expired"
        );
        Identity::verify(&self.post.metadata.author, &self.bytes()?, &self.signature)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SearchPage {
    pub posts: Vec<mdt_core::Document>,
    pub next: Option<mdt_core::FeedCursor>,
}

impl SearchPage {
    /// Both indexes store the complete JSON document, including its proof.
    /// Consume at most one lookahead row instead of buffering the whole query.
    pub(crate) fn from_rows(
        limit: usize,
        rows: impl Iterator<Item = Result<String>>,
    ) -> Result<Self> {
        use mdt_core::document::MAX_FILE;
        let mut posts = Vec::<mdt_core::Document>::new();
        let mut bytes = 0;
        let mut next = None;
        for row in rows {
            let raw = row?;
            ensure!(raw.len() <= MAX_FILE, "Oversized tracker document");
            if posts.len() == limit || bytes + raw.len() > MAX_FILE {
                next = posts.last().map(|p| mdt_core::FeedCursor {
                    created_at: p.metadata.created_at,
                    id: p.id.clone(),
                });
                break;
            }
            bytes += raw.len();
            posts.push(serde_json::from_str(&raw)?);
        }
        Ok(Self { posts, next })
    }
}
