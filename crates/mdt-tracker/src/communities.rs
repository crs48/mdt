//! Public directory hints and local, explicitly pinned subscriptions. A
//! subscription is independent of witness quorum policy and publishing grants.
use crate::{
    client::Client,
    protocol::PublicPost,
    witness::{Endpoint, Receipt, Submission, WireCheckpoint, valid_community},
};
use anyhow::{Context, Result, ensure};
use mdt_core::{Document, Store, identity, library, now, settings};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path, sync::Mutex};

const MAX_DIRECTORY: usize = 32;
const MAX_POSTS: usize = 20;
const MAX_BYTES: usize = 512 * 1024;
const MAX_PINS: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Community {
    pub community: String,
    // Omitted only for the serving tracker's own advertised witness.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub origin: String,
    pub key: String,
    #[serde(default)]
    pub description: String,
    pub required_tag: Option<String>,
    #[serde(default)]
    pub members_only: bool,
    #[serde(default)]
    pub content: bool,
}

#[derive(Debug, Serialize)]
pub struct Refresh {
    pub subscription: Community,
    pub posts: Vec<Document>,
}

/// An HTTP acknowledgment from one witness cannot establish a quorum time.
#[derive(Debug, Serialize)]
pub struct Publication {
    pub post_id: String,
    pub subscription: Community,
    pub submitted: bool,
    pub cached: bool,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Item {
    post: Document,
    receipt: Receipt<WireCheckpoint>,
}

pub(crate) fn validate_description(text: &str) -> Result<()> {
    ensure!(
        text.len() <= 240 && !text.chars().any(char::is_control),
        "Invalid community description"
    );
    Ok(())
}

fn validate(entries: &[Community], limit: usize) -> Result<()> {
    ensure!(entries.len() <= limit, "Too many communities");
    let mut unique = BTreeSet::new();
    for entry in entries {
        ensure!(
            valid_community(&entry.community)
                && entry.required_tag.as_deref().is_none_or(valid_community),
            "Invalid community slug or tag"
        );
        validate_description(&entry.description)?;
        ensure!(entry.origin.len() <= 320, "Community origin too long");
        Endpoint {
            origin: entry.origin.clone(),
            key: entry.key.clone(),
        }
        .validate()?;
        ensure!(
            unique.insert((entry.origin.trim_end_matches('/'), &entry.community)),
            "Duplicate community at this origin"
        );
    }
    Ok(())
}

#[cfg(feature = "server")]
pub(crate) fn validate_directory(entries: &[Community]) -> Result<()> {
    validate(entries, MAX_DIRECTORY)
}

#[cfg(feature = "server")]
pub(crate) fn directory(server: &crate::server::Server) -> Vec<Community> {
    let own = server.witness.iter().map(|w| Community {
        community: w.scope.community.clone(),
        origin: String::new(),
        key: w.log.key(),
        description: w.scope.description.clone(),
        required_tag: w.scope.required_tag.clone(),
        members_only: !w.scope.authors.is_empty(),
        content: server.config.content && !w.scope.only,
    });
    own.chain(server.config.communities.iter().cloned())
        .collect()
}

/// Read just the selected directory. Never follow advertised origins or send
/// credentials, account identifiers, existing subscriptions or post IDs.
pub async fn discover(origin: &str) -> Result<Vec<Community>> {
    let base = origin.trim_end_matches('/');
    ensure!(
        base.len() <= 320 && url::Url::parse(origin)?.origin().ascii_serialization() == base,
        "Expected a canonical tracker origin"
    );
    let client = Client::anonymous(origin)?;
    let mut entries: Vec<Community> = client.community_get("v1/communities", 64 * 1024).await?;
    let mut own = false;
    for entry in &mut entries {
        if entry.origin.is_empty() {
            ensure!(!own, "Ambiguous local community");
            own = true;
            entry.origin = base.into();
        } else {
            ensure!(
                !base.starts_with("https:") || !entry.origin.starts_with("http:"),
                "Public directories cannot link to loopback witnesses"
            );
            entry.origin = entry.origin.trim_end_matches('/').to_owned();
        }
    }
    validate(&entries, MAX_DIRECTORY + usize::from(own))?;
    Ok(entries)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pins {
    subscriptions: Vec<Community>,
}

// Store owns the cross-process writer lock. Serialize concurrent desktop
// commands for the short, atomic read-modify-write only, never across HTTP.
fn pins<T>(store: &Store, edit: impl FnOnce(&mut Vec<Community>) -> Result<T>) -> Result<T> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("Subscription lock unavailable"))?;
    let dir = library::checked_path(store.root(), Path::new(".mdt/private"))?;
    identity::private_directory(&dir)?;
    let mut saved = settings::load(&dir, "communities", Pins::default)?;
    validate(&saved.subscriptions, MAX_PINS)?;
    let before = saved.subscriptions.clone();
    let result = edit(&mut saved.subscriptions)?;
    if saved.subscriptions != before {
        validate(&saved.subscriptions, MAX_PINS)?;
        settings::save(&dir, "communities", &saved)?;
    }
    Ok(result)
}

pub fn list(store: &Store) -> Result<Vec<Community>> {
    pins(store, |entries| Ok(entries.clone()))
}

impl Community {
    fn matches(&self, origin: &str, slug: &str) -> bool {
        self.origin.trim_end_matches('/') == origin.trim_end_matches('/') && self.community == slug
    }

    fn require_pin(&self, store: &Store) -> Result<()> {
        let saved = list(store)?
            .into_iter()
            .find(|e| e.matches(&self.origin, &self.community))
            .context("No subscription for this community")?;
        self.require_scope(&saved)
    }

    fn require_scope(&self, saved: &Self) -> Result<()> {
        ensure!(
            saved.key == self.key
                && saved.required_tag == self.required_tag
                && saved.members_only == self.members_only
                && saved.content == self.content,
            "Community scope changed. Review it and subscribe again."
        );
        Ok(())
    }

    fn require_tag(&self, post: &Document) -> Result<()> {
        if let Some(tag) = &self.required_tag {
            ensure!(
                post.body
                    .split_whitespace()
                    .any(|word| word.strip_prefix('#') == Some(tag.as_str())),
                "Community requires the tag #{tag}"
            );
        }
        Ok(())
    }
}

async fn confirm(origin: &str, slug: &str, key: &str) -> Result<Community> {
    ensure!(valid_community(slug), "Invalid community slug");
    Endpoint {
        origin: origin.into(),
        key: key.into(),
    }
    .validate()?;
    let entry = discover(origin)
        .await?
        .into_iter()
        .find(|entry| entry.matches(origin, slug))
        .context("Community no longer advertised at this origin")?;
    ensure!(
        entry.key == key,
        "Community key changed. Check the new key independently before subscribing again."
    );
    Ok(entry)
}

pub async fn subscribe(
    store: &Store,
    origin: &str,
    community: &str,
    key: &str,
) -> Result<Community> {
    let entry = confirm(origin, community, key).await?;
    pins(store, |entries| {
        if let Some(old) = entries.iter_mut().find(|e| e.matches(origin, community)) {
            ensure!(
                old.key == key,
                "A different key is pinned. Unsubscribe before changing keys."
            );
            *old = entry.clone();
        } else {
            entries.push(entry.clone());
        }
        Ok(entry)
    })
}

pub fn unsubscribe(store: &Store, origin: &str, community: &str) -> Result<bool> {
    pins(store, |entries| {
        let before = entries.len();
        entries.retain(|e| !e.matches(origin, community));
        Ok(entries.len() != before)
    })
}

async fn confirmed_subscription(store: &Store, origin: &str, community: &str) -> Result<Community> {
    let pin = list(store)?
        .into_iter()
        .find(|e| e.matches(origin, community))
        .context("No subscription for this community")?;
    let subscription = confirm(&pin.origin, &pin.community, &pin.key).await?;
    subscription.require_scope(&pin)?;
    // Re-read after discovery in case of concurrent unsubscribe or re-pinning.
    subscription.require_pin(store)?;
    Ok(subscription)
}

/// Send one approved public document to the selected witness. Wait for
/// admission before issuing a separate public cache grant. No media uploads.
pub async fn publish(
    store: &Store,
    origin: &str,
    community: &str,
    id: &str,
) -> Result<Publication> {
    let subscription = confirmed_subscription(store, origin, community).await?;
    let post = store.approved_public_post(id)?;
    subscription.require_tag(&post)?;
    let client = Client::anonymous(&subscription.origin)?;
    let submission = Submission::create(
        store.identity(),
        post,
        &subscription.community,
        &subscription.key,
    )?;
    client.submit_witness(&submission).await?;
    let mut result = Publication {
        post_id: id.to_owned(),
        subscription,
        submitted: true,
        cached: false,
        error: None,
    };
    if result.subscription.content {
        // The witness may already have logged the ID. Preserve that outcome
        // even if local approval changed or the public cache is unavailable.
        let cache = async {
            result.subscription.require_pin(store)?;
            let post = store.approved_public_post(id)?;
            client
                .cache_post(&PublicPost::create(store.identity(), post)?)
                .await
        }
        .await;
        match cache {
            Ok(()) => result.cached = true,
            Err(error) => result.error = Some(format!("Public cache unconfirmed: {error}")),
        }
    }
    Ok(result)
}

/// Read-only preview. A witness receipt never grants public cache admission.
pub async fn refresh(store: &Store, origin: &str, community: &str) -> Result<Refresh> {
    let subscription = confirmed_subscription(store, origin, community).await?;
    let mut posts = Vec::new();
    if subscription.content {
        let client = Client::anonymous(&subscription.origin)?;
        let page: Vec<Item> = client
            .community_get(&format!("v1/communities/{community}/posts"), MAX_BYTES)
            .await?;
        ensure!(page.len() <= MAX_POSTS, "Too many community posts");
        let mut checkpoint = None;
        let mut last = u64::MAX;
        for Item { post, receipt } in page {
            let receipt = receipt.expand(checkpoint.as_ref())?;
            receipt.verify(&post, &subscription.key, &subscription.community, now())?;
            ensure!(
                receipt.index < last
                    && checkpoint
                        .as_ref()
                        .is_none_or(|cp| cp == &receipt.checkpoint),
                "Inconsistent community page"
            );
            subscription.require_tag(&post)?;
            last = receipt.index;
            checkpoint = Some(receipt.checkpoint);
            if !store.is_blocked(&post.metadata.author)? && !store.document_withdrawn(&post)? {
                posts.push(post);
            }
        }
    }
    Ok(Refresh {
        subscription,
        posts,
    })
}

#[cfg(feature = "server")]
pub(crate) fn page(
    server: &crate::server::Server,
    db: &crate::backend::Backend,
    slug: &str,
) -> Result<Vec<Item>> {
    let witness = server
        .witness
        .as_ref()
        .filter(|w| server.config.content && !w.scope.only && w.scope.community == slug)
        .context("Community feed not found")?;
    let mut page = Vec::new();
    let mut bytes = 2; // JSON array delimiters
    let mut root = None;
    for id in witness.log.recent_ids(now())? {
        let post = match db.document(&id) {
            Ok(post) => post,
            Err(error) if error.to_string() == "Post not found" => continue,
            Err(error) => return Err(error),
        };
        if post.id != id || !witness.scope.accepts(&post) || post.is_withdrawal() {
            continue;
        }
        let receipt = witness
            .log
            .receipt(&id, now())?
            .context("Missing witness receipt")?;
        receipt.verify(&post, &witness.log.key(), slug, now())?;
        if root.as_ref().is_some_and(|r| r != &receipt.checkpoint.root) {
            break; // A newer checkpoint signed concurrently. Keep one snapshot.
        }
        let current = receipt.checkpoint.root.clone();
        let item = Item {
            post,
            receipt: receipt.for_wire(root.as_deref()),
        };
        bytes += usize::from(!page.is_empty()) + serde_json::to_vec(&item)?.len();
        if bytes > MAX_BYTES {
            break;
        }
        page.push(item);
        root = Some(current);
        if page.len() == MAX_POSTS {
            break;
        }
    }
    Ok(page)
}
