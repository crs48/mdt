//! Independent, community-scoped observations of signed public posts.
//! Observations bind the ID, author and time, independent of replaceable proofs.
use anyhow::{Result, ensure};
use mdt_core::{Document, Identity, document::valid_id, proof};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[cfg(feature = "server")]
pub mod gossip;
pub mod local;
#[cfg(feature = "server")]
pub mod log;
pub mod tree;

pub fn valid_community(value: &str) -> bool {
    (1..=63).contains(&value.len())
        && !value.starts_with('-')
        && !value.ends_with('-')
        && value
            .bytes()
            .all(|v| v.is_ascii_lowercase() || v.is_ascii_digit() || v == b'-')
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    pub origin: String,
    pub key: String,
}

impl Endpoint {
    pub fn validate(&self) -> Result<()> {
        ensure!(valid_id(&self.key), "Invalid witness key");
        let url = url::Url::parse(&self.origin)?;
        ensure!(
            url.origin().ascii_serialization() == self.origin.trim_end_matches('/')
                && !self.origin.ends_with("//")
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none()
                && url.username().is_empty()
                && url.password().is_none(),
            "Expected a canonical witness origin without credentials"
        );
        let local = url.scheme() == "http"
            && match url.host() {
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                _ => false,
            };
        if !local {
            mdt_social::http::public_url(&self.origin)?;
        }
        Ok(())
    }
}

/// Pins come from the reader's policy, never the post or a proof bundle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub community: String,
    pub witnesses: Vec<Endpoint>,
}
impl Policy {
    pub fn validate(&self) -> Result<()> {
        ensure!(valid_community(&self.community), "Invalid community");
        ensure!(self.witnesses.len() == 3, "Pin three independent witnesses");
        let mut keys = BTreeSet::new();
        let mut origins = BTreeSet::new();
        for endpoint in &self.witnesses {
            endpoint.validate()?;
            ensure!(
                keys.insert(&endpoint.key) && origins.insert(endpoint.origin.trim_end_matches('/')),
                "Duplicate witness key or origin"
            );
        }
        Ok(())
    }
}

// Hash disjoint, versioned statements before signing with MDT's hybrid suite.
// Their input domains cannot be confused with a canonical Markdown file.
fn digest(domain: &[u8], message: &impl Serialize) -> Result<String> {
    Ok(hex::encode(
        Sha256::new()
            .chain_update(domain)
            .chain_update(serde_jcs::to_vec(message)?)
            .finalize(),
    ))
}

fn sign(identity: &Identity, id: String) -> Result<String> {
    Ok(proof::sign(identity, &[id])?.remove(0))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    pub post: Document,
    pub community: String,
    pub witness: String,
    pub issued_at: u64,
    pub authorization: String,
}
impl Submission {
    fn digest(&self) -> Result<String> {
        digest(
            b"MDT witness submission v1\0",
            &(
                &self.community,
                &self.witness,
                &self.post.metadata.author,
                &self.post.id,
                self.issued_at,
            ),
        )
    }

    pub fn create(
        identity: &Identity,
        post: Document,
        community: &str,
        witness: &str,
    ) -> Result<Self> {
        ensure!(
            post.metadata.author == identity.public_key() && !post.is_withdrawal(),
            "Only the author can submit a public post"
        );
        ensure!(
            valid_community(community) && valid_id(witness) && witness != post.metadata.author,
            "Invalid witness destination"
        );
        post.verify()?;
        let mut request = Self {
            post,
            community: community.into(),
            witness: witness.into(),
            issued_at: mdt_core::now(),
            authorization: String::new(),
        };
        request.authorization = sign(identity, request.digest()?)?;
        Ok(request)
    }

    pub fn verify(&self, key: &str, community: &str, now: u64) -> Result<()> {
        ensure!(
            self.community == community
                && self.witness == key
                && valid_community(community)
                && valid_id(key)
                && key != self.post.metadata.author
                && !self.post.is_withdrawal(),
            "Wrong witness, community or record type"
        );
        ensure!(
            self.issued_at > 0
                && self.issued_at <= now.saturating_add(60)
                && now.saturating_sub(self.issued_at) <= 300,
            "Expired witness authorization"
        );
        ensure!(
            self.post.metadata.created_at <= now.saturating_add(300),
            "Post is dated in the future"
        );
        self.post.verify()?;
        proof::verify(
            &self.post.metadata.author,
            &self.digest()?,
            &self.authorization,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub witness: String,
    pub community: String,
    pub size: u64,
    pub root: String,
    pub signed_at: u64,
    pub signature: String,
}

impl Checkpoint {
    fn digest(&self) -> Result<String> {
        digest(
            b"MDT witness checkpoint v1\0",
            &(
                &self.community,
                &self.witness,
                self.size,
                &self.root,
                self.signed_at,
            ),
        )
    }

    pub fn sign(
        identity: &Identity,
        community: &str,
        size: u64,
        root: String,
        signed_at: u64,
    ) -> Result<Self> {
        let mut head = Self {
            witness: identity.public_key(),
            community: community.into(),
            size,
            root,
            signed_at,
            signature: String::new(),
        };
        head.validate(signed_at)?;
        head.signature = sign(identity, head.digest()?)?;
        Ok(head)
    }

    fn validate(&self, now: u64) -> Result<()> {
        ensure!(
            valid_id(&self.witness)
                && valid_id(&self.root)
                && valid_community(&self.community)
                && (1..=9_007_199_254_740_991).contains(&self.size)
                && (1..=9_007_199_254_740_991).contains(&self.signed_at)
                && self.signed_at <= now.saturating_add(60),
            "Invalid witness checkpoint"
        );
        Ok(())
    }

    pub fn verify(&self, key: &str, community: &str, now: u64) -> Result<()> {
        self.validate(now)?;
        ensure!(
            self.witness == key && self.community == community,
            "Untrusted witness or community"
        );
        proof::verify(key, &self.digest()?, &self.signature)
    }

    /// Both checkpoints must already have authenticated signatures.
    pub fn extends(&self, previous: &Self, proof: &[String]) -> Result<()> {
        ensure!(
            previous.witness == self.witness
                && previous.community == self.community
                && self.signed_at >= previous.signed_at,
            "Witness scope or clock changed"
        );
        tree::verify_consistency(previous.size, &previous.root, self.size, &self.root, proof)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt<C = Checkpoint> {
    pub checkpoint: C,
    pub post_id: String,
    pub author: String,
    pub observed_at: u64,
    pub index: u64,
    pub path: Vec<String>,
}

/// A reader that already has the current signed root can fetch many
/// inclusions without downloading the same hybrid signature each time.
pub(crate) const KNOWN_ROOT: &str = "mdt-witness-root";

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum WireCheckpoint {
    Reference(String),
    Full(Checkpoint),
}

impl<C> Receipt<C> {
    fn map_checkpoint<D>(self, map: impl FnOnce(C) -> D) -> Receipt<D> {
        Receipt {
            checkpoint: map(self.checkpoint),
            post_id: self.post_id,
            author: self.author,
            observed_at: self.observed_at,
            index: self.index,
            path: self.path,
        }
    }
}

impl Receipt<WireCheckpoint> {
    /// Only the exact checkpoint offered in this request can supply a
    /// signature. The caller still verifies the full receipt before use.
    pub(crate) fn expand(self, known: Option<&Checkpoint>) -> Result<Receipt> {
        match &self.checkpoint {
            WireCheckpoint::Reference(root) => ensure!(
                known.is_some_and(|cp| &cp.root == root),
                "Unrecognized witness checkpoint reference"
            ),
            WireCheckpoint::Full(_) => (),
        }
        Ok(self.map_checkpoint(|cp| match cp {
            WireCheckpoint::Full(cp) => cp,
            WireCheckpoint::Reference(_) => known.expect("checked checkpoint").clone(),
        }))
    }
}

impl Receipt {
    #[cfg(feature = "server")]
    pub(crate) fn for_wire(self, known: Option<&str>) -> Receipt<WireCheckpoint> {
        self.map_checkpoint(|cp| {
            if known == Some(&cp.root) {
                WireCheckpoint::Reference(cp.root)
            } else {
                WireCheckpoint::Full(cp)
            }
        })
    }

    pub fn verify(&self, post: &Document, key: &str, community: &str, now: u64) -> Result<()> {
        post.verify()?;
        self.verify_for(post, key, community, now)
    }

    fn verify_for(&self, post: &Document, key: &str, community: &str, now: u64) -> Result<()> {
        ensure!(
            self.post_id == post.id
                && self.author == post.metadata.author
                && self.author != key
                && !post.is_withdrawal(),
            "Observation refers to a different post or author"
        );
        ensure!(
            self.observed_at > 0 && self.observed_at <= self.checkpoint.signed_at,
            "Invalid observation time"
        );
        self.checkpoint.verify(key, community, now)?;
        tree::verify_inclusion(
            tree::leaf(&self.post_id, &self.author, self.observed_at)?,
            self.index,
            self.checkpoint.size,
            &self.path,
            &self.checkpoint.root,
        )
    }
}

/// Earliest time by which two distinct pinned witnesses saw these exact bytes.
/// A single early clock cannot move this time before the first honest observation.
pub fn witnessed_at(
    post: &Document,
    policy: &Policy,
    receipts: &[Receipt],
    now: u64,
) -> Result<Option<u64>> {
    policy.validate()?;
    post.verify()?;
    ensure!(receipts.len() <= 3, "Too many witness receipts");
    let mut keys = BTreeSet::new();
    let mut times = Vec::new();
    for receipt in receipts {
        let key = &receipt.checkpoint.witness;
        ensure!(
            policy.witnesses.iter().any(|w| w.key == *key) && keys.insert(key),
            "Untrusted or duplicate witness"
        );
        receipt.verify_for(post, key, &policy.community, now)?;
        times.push(receipt.observed_at);
    }
    times.sort_unstable();
    Ok(times.get(1).copied())
}
