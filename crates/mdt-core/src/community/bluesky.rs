//! A public ticket names a DID, never a bearer secret. Only the issuing device
//! converts it to an ordinary offline offer after checking the recipient's PDS.
use super::{Identity, Offer, Store, bytes, valid_id};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Ticket {
    pub root: String,
    pub from: String,
    pub slot: u8,
    pub issuer: String,
    pub recipient: String,
    pub signature: String,
}
impl Ticket {
    fn message(&self) -> Vec<u8> {
        bytes(
            &self.root,
            "bluesky-invite",
            (&self.from, self.slot, &self.issuer, &self.recipient),
        )
    }
    pub fn id(&self) -> String {
        hex::encode(Sha256::digest(self.message()))
    }
    pub fn verify(&self) -> Result<()> {
        ensure!(
            valid_id(&self.root)
                && valid_id(&self.from)
                && self.slot < 5
                && self.issuer != self.recipient
                && [&self.issuer, &self.recipient]
                    .iter()
                    .all(|s| s.starts_with("did:") && s.len() <= 256),
            "Invalid Bluesky ticket"
        );
        Identity::verify_membership(&self.from, &self.message(), &self.signature)
    }
    pub fn claim(&self, identity: &Identity) -> Result<Claim> {
        self.verify()?;
        let author = identity.membership_key();
        let signature =
            identity.sign_membership(&bytes(&self.root, "bluesky-claim", (self.id(), &author)))?;
        Ok(Claim { author, signature })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub author: String,
    pub signature: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reservation {
    pub id: String,
    pub ticket: Ticket,
    pub handle: String,
    pub bound: Option<String>,
    pub published: bool,
    pub delivered: bool,
}
impl Store {
    pub fn reserve_bluesky(
        &self,
        issuer: &str,
        recipient: &str,
        handle: &str,
    ) -> Result<Reservation> {
        self.community_update(|p, id| {
            let me = id.membership_key();
            let members = p.graph.members();
            ensure!(members.contains(&me), "Community membership required");
            if let Some(r) = p
                .reservations
                .iter()
                .find(|r| r.ticket.recipient == recipient)
            {
                ensure!(
                    r.ticket.issuer == issuer,
                    "Reconnect the original Bluesky account"
                );
                return Ok(r.clone());
            }
            let slot = *p
                .free(&me, &members)
                .first()
                .context("No invitations remaining")?;
            let mut ticket = Ticket {
                root: p.graph.root.clone(),
                from: me,
                slot,
                issuer: issuer.into(),
                recipient: recipient.into(),
                signature: String::new(),
            };
            ticket.signature = id.sign_membership(&ticket.message())?;
            ticket.verify()?;
            let r = Reservation {
                id: ticket.id(),
                ticket,
                handle: handle.into(),
                bound: None,
                published: false,
                delivered: false,
            };
            p.reservations.push(r.clone());
            Ok(r)
        })
    }

    /// Call only for a signed claim read from the exact DID's authoritative repo.
    /// Persist the binding before releasing a grant so retries cannot change keys.
    pub fn bind_bluesky(&self, ticket: &Ticket, repo: &str, claim: &Claim) -> Result<String> {
        ensure!(
            repo == ticket.recipient && valid_id(&claim.author) && claim.author != ticket.from,
            "Wrong Bluesky claimant"
        );
        Identity::verify_membership(
            &claim.author,
            &bytes(&ticket.root, "bluesky-claim", (ticket.id(), &claim.author)),
            &claim.signature,
        )?;
        self.community_update(|p, id| {
            let r = p
                .reservations
                .iter_mut()
                .find(|r| r.ticket == *ticket)
                .context("Unknown reservation")?;
            ensure!(
                r.published && r.bound.as_ref().is_none_or(|key| key == &claim.author),
                "Invitation unavailable or already bound to another device"
            );
            if r.bound.is_none() {
                ensure!(
                    !p.pending.iter().any(|o| o.to == claim.author)
                        && !p
                            .graph
                            .edges
                            .iter()
                            .any(|e| e.offer.from == ticket.from && e.offer.to == claim.author),
                    "Already invited this key"
                );
                let mut offer = Offer {
                    from: ticket.from.clone(),
                    slot: ticket.slot,
                    to: claim.author.clone(),
                    signature: String::new(),
                };
                offer.signature = id.sign_membership(&offer.message(&ticket.root))?;
                p.pending.insert(offer);
                r.bound = Some(claim.author.clone());
            }
            Ok(())
        })?;
        self.community_invite(&claim.author)
    }

    pub fn mark_bluesky_published(&self, ticket: &Ticket, delivered: bool) -> Result<()> {
        self.community_update(|p, _| {
            let r = p
                .reservations
                .iter_mut()
                .find(|r| r.ticket == *ticket)
                .context("Invitation missing")?;
            ensure!(!delivered || r.bound.is_some(), "Missing key binding");
            r.published = true;
            r.delivered |= delivered;
            Ok(())
        })
    }

    pub fn accept_bluesky(&self, ticket: &Ticket, did: &str, grant: &str) -> Result<()> {
        ticket.verify()?;
        ensure!(
            did == ticket.recipient,
            "Sign in with the invited Bluesky account"
        );
        self.accept_offer(grant, &ticket.root, Some((&ticket.from, ticket.slot)))
    }
}

impl super::Graph {
    /// Public grants carry one valid path plus just the votes required by
    /// earned slots. Record witnesses in admission order to avoid cycles.
    pub(super) fn public_proof(&self, from: &str, slot: u8) -> Result<Self> {
        use std::collections::{BTreeMap, BTreeSet};
        let slots = self.slots();
        let mut admitted = BTreeSet::from([self.root.as_str()]);
        let mut parents = BTreeMap::new();
        let mut queue = loop {
            let before = admitted.len();
            let mut votes: BTreeMap<&str, BTreeMap<&str, &super::Thanks>> = BTreeMap::new();
            for t in &self.thanks {
                if admitted.contains(t.from.as_str()) {
                    votes.entry(&t.to).or_default().insert(&t.from, t);
                }
            }
            let witness = |author: &str, slot: u8| {
                let required = slot.saturating_sub(1) as usize * 3;
                let receipts: Vec<_> = votes
                    .get(author)
                    .into_iter()
                    .flat_map(|v| v.values().copied())
                    .take(required)
                    .collect();
                (receipts.len() == required).then_some(receipts)
            };
            if admitted.contains(from)
                && let Some(receipts) = witness(from, slot)
            {
                break vec![(from, receipts)];
            }
            for edge in &self.edges {
                let o = &edge.offer;
                if admitted.contains(o.from.as_str())
                    && slots[&(o.from.as_str(), o.slot)].len() == 1
                    && let Some(receipts) = witness(&o.from, o.slot)
                    && admitted.insert(&o.to)
                {
                    parents.insert(o.to.as_str(), (edge, receipts));
                }
            }
            ensure!(admitted.len() > before, "Invitation slot no longer trusted");
        };
        let mut proof = Self {
            root: self.root.clone(),
            ..Self::default()
        };
        while let Some((author, receipts)) = queue.pop() {
            for t in receipts {
                if proof.thanks.insert(t.clone()) {
                    queue.push((&t.from, vec![]))
                }
            }
            if let Some((edge, votes)) = parents.remove(author) {
                proof.edges.insert(edge.clone());
                queue.push((&edge.offer.from, votes));
            }
        }
        Ok(proof)
    }
}
