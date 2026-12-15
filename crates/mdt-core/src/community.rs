//! Offline endorsements. Only explicit local actions may select a trust root.
//! The public graph never includes unaccepted invitations or content identifiers.
use crate::{
    Identity, Store,
    document::valid_id,
    library::{atomic_write, checked_path, read_bounded},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub mod bluesky;
pub mod sponsorship;

pub const MAX_GRAPH: usize = 2 * 1024 * 1024;
// Leave headroom for record wrappers and the local API's 1 MiB frame.
const MAX_PORTABLE: usize = 640 * 1024;
// Up to five pending offers plus five corresponding Bluesky reservations.
const MAX_FILE: usize = MAX_GRAPH + 64 * 1024;
const PIN: Option<&str> = option_env!("MDT_COMMUNITY_ROOT");

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct Offer {
    from: String,
    slot: u8,
    to: String,
    signature: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct Edge {
    offer: Offer,
    acceptance: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Reply,
    Seeding,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct Thanks {
    from: String,
    to: String,
    reason: Reason,
    signature: String,
}

#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    root: String,
    edges: BTreeSet<Edge>,
    thanks: BTreeSet<Thanks>,
}

#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Profile {
    graph: Graph,
    pending: BTreeSet<Offer>,
    likes_cursor: i64,
    reservations: Vec<bluesky::Reservation>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Invitation {
    proof: Graph,
    offer: Offer,
}

#[derive(Serialize)]
pub struct Status {
    pub author: String,
    pub root: String,
    pub members: BTreeSet<String>,
    pub available: usize,
    pub pending: Vec<String>,
    pub bluesky: Vec<bluesky::Reservation>,
    pub endorsements: Vec<String>,
    pub contributors: usize,
    pub conflicts: usize,
    pub pinned: Option<&'static str>,
}

fn bytes(root: &str, action: &str, data: impl Serialize) -> Vec<u8> {
    serde_json::to_vec(&("mdt.community/2", root, action, data)).expect("fixed community schema")
}

impl Offer {
    fn message(&self, root: &str) -> Vec<u8> {
        format!(
            "# MDT invitation v2\n\nCommunity: `{root}`\n\nFrom: `{}`\n\nTo: `{}`\n\nSlot: {}\n",
            self.from, self.to, self.slot
        )
        .into_bytes()
    }
    fn verify(&self, root: &str) -> Result<()> {
        ensure!(
            valid_id(&self.from) && valid_id(&self.to) && self.from != self.to && self.slot < 5,
            "Invalid invitation"
        );
        Identity::verify_membership(&self.from, &self.message(root), &self.signature)
    }
}
impl Thanks {
    fn message(&self, root: &str) -> Vec<u8> {
        bytes(root, "thanks", (&self.from, &self.to, self.reason))
    }
}
type Slots<'a> = BTreeMap<(&'a str, u8), BTreeSet<&'a str>>;
impl Graph {
    pub fn root(&self) -> &str {
        &self.root
    }
    pub fn digest(&self) -> Result<String> {
        use sha2::{Digest, Sha256};
        Ok(hex::encode(Sha256::digest(serde_json::to_vec(self)?)))
    }

    fn slots(&self) -> Slots<'_> {
        let mut slots = Slots::new();
        for Edge { offer: o, .. } in &self.edges {
            slots.entry((&o.from, o.slot)).or_default().insert(&o.to);
        }
        slots
    }
    // Least fixed point: disconnected cycles can never vote themselves in.
    fn members(&self) -> BTreeSet<String> {
        let mut members = BTreeSet::new();
        if self.root.is_empty() {
            return members;
        }
        members.insert(self.root.clone());
        let slots = self.slots();
        loop {
            let before = members.len();
            let mut voters: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
            for t in &self.thanks {
                if members.contains(&t.from) {
                    voters.entry(&t.to).or_default().insert(&t.from);
                }
            }
            for (&(from, slot), targets) in &slots {
                if targets.len() == 1
                    && members.contains(from)
                    && (slot as usize) < 2 + voters.get(from).map_or(0, BTreeSet::len) / 3
                {
                    members.insert(targets.first().unwrap().to_string());
                }
            }
            if members.len() == before {
                return members;
            }
        }
    }
    fn contributors(&self, author: &str, members: &BTreeSet<String>) -> usize {
        self.thanks
            .iter()
            .filter(|t| t.to == author && members.contains(&t.from))
            .map(|t| &t.from)
            .collect::<BTreeSet<_>>()
            .len()
    }
    fn merge(&mut self, other: Graph) -> Result<()> {
        ensure!(
            valid_id(&self.root) && self.root == other.root,
            "Different community root"
        );
        ensure!(
            serde_json::to_vec(&other)?.len() <= MAX_GRAPH,
            "Community proof too large"
        );
        let mut sources = BTreeSet::new();
        for edge in other.edges.difference(&self.edges) {
            edge.offer.verify(&self.root)?;
            Identity::verify_membership(
                &edge.offer.to,
                &bytes(&self.root, "accept", &edge.offer),
                &edge.acceptance,
            )?;
            sources.insert(edge.offer.from.clone());
        }
        for t in other.thanks.difference(&self.thanks) {
            ensure!(
                valid_id(&t.from) && valid_id(&t.to) && t.from != t.to,
                "Invalid contribution"
            );
            Identity::verify_membership(&t.from, &t.message(&self.root), &t.signature)?;
            sources.insert(t.from.clone());
            sources.insert(t.to.clone());
        }
        // Only retain records reachable from this root. Include disputed paths
        // for propagation of conflict evidence, never for awarding membership.
        self.edges.extend(other.edges);
        self.thanks.extend(other.thanks);
        let mut reachable = BTreeSet::from([self.root.clone()]);
        loop {
            let before = reachable.len();
            for edge in &self.edges {
                if reachable.contains(&edge.offer.from) {
                    reachable.insert(edge.offer.to.clone());
                }
            }
            if before == reachable.len() {
                break;
            }
        }
        ensure!(sources.is_subset(&reachable), "Unconnected community proof");
        Ok(())
    }
}
impl Profile {
    fn used(&self, author: &str) -> BTreeSet<u8> {
        self.pending
            .iter()
            .chain(self.graph.edges.iter().map(|e| &e.offer))
            .filter(|o| o.from == author)
            .map(|o| o.slot)
            .chain(self.reservations.iter().map(|r| r.ticket.slot))
            .collect()
    }
    fn free(&self, me: &str, members: &BTreeSet<String>) -> Vec<u8> {
        if !members.contains(me) {
            return vec![];
        }
        let used = self.used(me);
        (0..(2 + self.graph.contributors(me, members) / 3).min(5) as u8)
            .filter(|s| !used.contains(s))
            .collect()
    }
    fn merge(&mut self, graph: Graph) -> Result<()> {
        self.graph.merge(graph)?;
        self.pending
            .retain(|o| !self.graph.edges.iter().any(|e| e.offer == *o));
        Ok(())
    }
}
impl Store {
    fn community_update<T>(
        &self,
        f: impl FnOnce(&mut Profile, &Identity) -> Result<T>,
    ) -> Result<T> {
        let mut cache = self
            .community
            .lock()
            .map_err(|_| anyhow::anyhow!("Community lock failed"))?;
        let path = checked_path(self.root(), Path::new("community.json"))?;
        if cache.is_none() {
            let mut loaded = Profile::default();
            if path.try_exists()? {
                let saved: Profile = serde_json::from_slice(&read_bounded(&path, MAX_FILE)?)?;
                ensure!(
                    PIN.is_none_or(|key| key == saved.graph.root),
                    "Profile belongs to another community"
                );
                loaded.graph.root = saved.graph.root.clone();
                loaded.likes_cursor = saved.likes_cursor;
                for r in saved.reservations {
                    r.ticket.verify()?;
                    ensure!(r.id == r.ticket.id(), "Invalid Bluesky reservation");
                    ensure!(
                        r.ticket.root == loaded.graph.root
                            && r.ticket.from == self.identity().membership_key(),
                        "Foreign Bluesky invitation"
                    );
                    loaded.reservations.push(r);
                }
                loaded.merge(saved.graph)?;
                for offer in saved.pending {
                    offer.verify(&loaded.graph.root)?;
                    ensure!(
                        offer.from == self.identity().membership_key(),
                        "Foreign pending invitation"
                    );
                    loaded.pending.insert(offer);
                }
            }
            *cache = Some(loaded);
        }
        let before = cache.as_mut().unwrap();
        let mut profile = before.clone();
        let result = f(&mut profile, self.identity())?;
        if profile != *before {
            ensure!(
                serde_json::to_vec(&profile.graph)?.len() <= MAX_GRAPH,
                "Community graph full"
            );
            let data = serde_json::to_vec(&profile)?;
            ensure!(data.len() <= MAX_FILE, "Community file full");
            atomic_write(&path, &data, true)?;
            *before = profile;
        }
        Ok(result)
    }
    pub fn community_status(&self) -> Result<Status> {
        self.community_update(|p, id| {
            let author = id.membership_key();
            let members = p.graph.members();
            Ok(Status {
                root: p.graph.root.clone(),
                available: p.free(&author, &members).len(),
                bluesky: p.reservations.clone(),
                pending: p
                    .pending
                    .iter()
                    .filter(|o| !p.reservations.iter().any(|r| r.ticket.slot == o.slot))
                    .map(|o| o.to.clone())
                    .collect(),
                endorsements: p
                    .graph
                    .edges
                    .iter()
                    .filter(|e| e.offer.to == author)
                    .map(|e| e.offer.from.clone())
                    .collect(),
                contributors: p.graph.contributors(&author, &members),
                conflicts: p.graph.slots().values().filter(|v| v.len() > 1).count(),
                pinned: PIN,
                author,
                members,
            })
        })
    }
    pub fn community_found(&self) -> Result<()> {
        self.community_update(|p, id| {
            ensure!(p.graph.root.is_empty(), "Already in a community");
            let me = id.membership_key();
            ensure!(
                PIN.is_none_or(|key| key == me),
                "This build has a different founding key"
            );
            p.graph.root = me;
            Ok(())
        })
    }
    pub fn community_invite(&self, to: &str) -> Result<String> {
        self.issue_offer(to, false)
    }
    pub fn sponsor(&self, to: &str) -> Result<String> {
        self.issue_offer(to, true)
    }
    fn issue_offer(&self, to: &str, minimal: bool) -> Result<String> {
        self.community_update(|p, id| {
            let me = id.membership_key();
            let g = &p.graph;
            let members = g.members();
            ensure!(members.contains(&me), "An accepted invitation is required");
            ensure!(
                valid_id(to) && to != me && !to.bytes().all(|b| b == b'0'),
                "Paste your friend's 64-character MDT membership key"
            );
            ensure!(
                !g.edges
                    .iter()
                    .any(|e| e.offer.from == me && e.offer.to == to),
                "Already endorsed"
            );
            let offer = if let Some(o) = p.pending.iter().find(|o| o.to == to) {
                o.clone()
            } else {
                let slot = *p
                    .free(&me, &members)
                    .first()
                    .context("No invitations remaining")?;
                let mut offer = Offer {
                    from: me,
                    slot,
                    to: to.into(),
                    signature: String::new(),
                };
                offer.signature = id.sign_membership(&offer.message(&g.root))?;
                p.pending.insert(offer.clone());
                offer
            };
            let compact = minimal
                || p.reservations.iter().any(|r| r.ticket.slot == offer.slot)
                || serde_json::to_vec(g)?.len() > MAX_PORTABLE - 8192;
            let proof = if compact {
                g.public_proof(&offer.from, offer.slot)?
            } else {
                g.clone()
            };
            let code = format!(
                "{}\n```mdt-proof\nMDT2:{}\n```",
                String::from_utf8(offer.message(&g.root))?,
                serde_json::to_string(&Invitation { proof, offer })?
            );
            ensure!(code.len() <= MAX_PORTABLE, "Invitation proof too large");
            Ok(code)
        })
    }
    pub fn community_accept(&self, code: &str, expected_root: &str) -> Result<()> {
        self.accept_offer(code, expected_root, None)
    }
    fn accept_offer(
        &self,
        code: &str,
        expected_root: &str,
        expected_sender: Option<(&str, u8)>,
    ) -> Result<()> {
        ensure!(code.len() <= MAX_PORTABLE, "Invitation too large");
        let normalized = code.trim().replace("\r\n", "\n");
        let (header, payload) = normalized
            .split_once("\n```mdt-proof\nMDT2:")
            .context("Paste the entire MDT invitation")?;
        let Invitation { proof, offer } = serde_json::from_str(
            payload
                .strip_suffix("\n```")
                .context("Incomplete invitation")?,
        )
        .context("Invalid invitation proof")?;
        ensure!(
            offer.message(&proof.root) == header.as_bytes(),
            "Invitation text does not match its proof"
        );
        self.community_update(|p, id| {
            ensure!(
                proof.root == expected_root && PIN.is_none_or(|pin| pin == expected_root),
                "Check the founding key"
            );
            if p.graph.root.is_empty() {
                p.graph.root = proof.root.clone()
            }
            ensure!(
                offer.to == id.membership_key(),
                "This invitation belongs to a different MDT key"
            );
            ensure!(
                expected_sender
                    .is_none_or(|(sender, slot)| offer.from == sender && offer.slot == slot),
                "Unexpected Bluesky grant"
            );
            offer.verify(&proof.root)?;
            p.merge(proof)?;
            let members = p.graph.members();
            ensure!(
                members.contains(&offer.from)
                    && (offer.slot as usize) < 2 + p.graph.contributors(&offer.from, &members) / 3,
                "Inviter or slot is not trusted"
            );
            let acceptance = id.sign_membership(&bytes(&p.graph.root, "accept", &offer))?;
            let slot = (offer.from.clone(), offer.slot);
            p.graph.edges.insert(Edge { offer, acceptance });
            ensure!(
                p.graph.slots()[&(slot.0.as_str(), slot.1)].len() == 1,
                "Conflicting invitations"
            );
            Ok(())
        })
    }
    // Only read post keys from admitted, verified edges. The local founder
    // may have no edges yet, so include its own key explicitly.
    fn community_authors(&self) -> Result<BTreeMap<String, String>> {
        self.community_update(|p, id| {
            let members = p.graph.members();
            let mut authors = BTreeMap::from([(id.public_key(), id.membership_key())]);
            for edge in &p.graph.edges {
                for (member, proof) in [
                    (&edge.offer.from, &edge.offer.signature),
                    (&edge.offer.to, &edge.acceptance),
                ] {
                    if members.contains(member) {
                        authors.insert(Identity::membership_post_key(proof)?, member.clone());
                    }
                }
            }
            Ok(authors)
        })
    }

    pub fn thank_post_author(&self, author: &str, reason: Reason) -> Result<()> {
        if let Some(member) = self.community_authors()?.get(author) {
            self.community_thank(member, reason)?;
        }
        Ok(())
    }

    /// Keep community pagination independent of the wider feed. Reuse the
    /// underlying query so blocks, withdrawals and revisions always win.
    pub fn community_page(
        &self,
        mut cursor: Option<crate::FeedCursor>,
        mut page: impl FnMut(Option<crate::FeedCursor>) -> Result<crate::FeedPage>,
    ) -> Result<crate::FeedPage> {
        let authors = self.community_authors()?;
        let mut posts = Vec::new();
        loop {
            let batch = page(cursor)?;
            for post in batch.posts {
                if authors.contains_key(&post.metadata.author) {
                    if posts.len() == 50 {
                        let last: &crate::Document = posts.last().unwrap();
                        return Ok(crate::FeedPage {
                            next: Some(crate::FeedCursor {
                                created_at: last.metadata.created_at,
                                id: last.id.clone(),
                            }),
                            posts,
                        });
                    }
                    posts.push(post);
                }
            }
            if batch.next.is_none() {
                return Ok(crate::FeedPage { posts, next: None });
            }
            cursor = batch.next;
        }
    }

    /// Scan only new public events signed by this device. The signed thanks
    /// persists after an unlike and never includes the target document ID.
    fn collect_reply_likes(&self) -> Result<()> {
        let Some(cursor) =
            self.community_update(|p, _| Ok((!p.graph.root.is_empty()).then_some(p.likes_cursor)))?
        else {
            return Ok(());
        };
        let author = self.identity().public_key();
        let (end, targets) = {
            let db = self.connection()?;
            let end: i64 = db.query_row(
                "SELECT coalesce(max(seq),0) FROM public_author_log WHERE author=?",
                [&author],
                |r| r.get(0),
            )?;
            if end <= cursor {
                return Ok(());
            }
            let mut stmt=db.prepare("SELECT DISTINCT reply.author FROM public_author_log log
              JOIN posts event ON event.id=log.post_id
              JOIN posts reply ON reply.id=substr(json_extract(event.data,'$.body'),19,64)
              JOIN public_log visible ON visible.post_id=reply.id
              WHERE log.author=?1 AND log.seq>?2 AND log.seq<=?3
              AND json_extract(event.data,'$.metadata.source') IS NULL
              AND json_extract(event.data,'$.metadata.reply_to') IS NULL
              AND json_extract(event.data,'$.metadata.revision') IS NULL
              AND json_array_length(event.data,'$.metadata.attachments')=0
              AND json_extract(reply.data,'$.metadata.reply_to') IS NOT NULL
              AND json_extract(reply.data,'$.metadata.source') IS NULL
              AND json_extract(event.data,'$.body')='[Like](mdt://post/'||reply.id||'/'||reply.author||'/'||coalesce(json_extract(reply.data,'$.metadata.revision.root'),reply.id)||')'
              AND NOT EXISTS(SELECT 1 FROM blocked WHERE author=reply.author)
              AND NOT EXISTS(SELECT 1 FROM withdrawn_posts WHERE post_id IN (event.id,reply.id))")?;
            let targets = stmt
                .query_map(rusqlite::params![author, cursor, end], |r| {
                    r.get::<_, String>(0)
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            (end, targets)
        };
        for target in targets {
            self.thank_post_author(&target, Reason::Reply)?;
        }
        self.community_update(|p, _| {
            p.likes_cursor = p.likes_cursor.max(end);
            Ok(())
        })
    }
    pub fn community_graph(&self) -> Result<Option<Graph>> {
        self.collect_reply_likes()?;
        self.community_update(|p, _| Ok((!p.graph.root.is_empty()).then(|| p.graph.clone())))
    }
    pub fn community_merge(&self, graph: Graph) -> Result<()> {
        self.community_update(|p, _| p.merge(graph))
    }
    pub fn community_thank(&self, to: &str, reason: Reason) -> Result<()> {
        self.community_update(|p, id| {
            let from = id.membership_key();
            let members = p.graph.members();
            if from != to
                && members.contains(&from)
                && members.contains(to)
                && !p
                    .graph
                    .thanks
                    .iter()
                    .any(|t| t.from == from && t.to == to && t.reason == reason)
            {
                let mut t = Thanks {
                    from,
                    to: to.into(),
                    reason,
                    signature: String::new(),
                };
                t.signature = id.sign_membership(&t.message(&p.graph.root))?;
                p.graph.thanks.insert(t);
            }
            Ok(())
        })
    }
}
