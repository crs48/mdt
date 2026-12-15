//! An opt-in listing proves community membership without publishing a peer's
//! whole graph. The reader still checks where the record was published.
use super::{Graph, Identity, PIN, Store, bytes};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    pub author: String,
    pub proof: Graph,
    signature: String,
}
impl Listing {
    pub fn post_key(&self) -> Result<String> {
        Identity::membership_post_key(&self.signature)
    }
    fn message(&self, account: &str) -> Result<Vec<u8>> {
        Ok(bytes(
            self.proof.root(),
            "sponsor",
            (&self.author, account, self.proof.digest()?),
        ))
    }
    pub fn verify(self, account: &str) -> Result<String> {
        let root = self.proof.root().to_owned();
        ensure!(PIN.is_none_or(|pin| pin == root), "Another community");
        Identity::verify_membership(&self.author, &self.message(account)?, &self.signature)?;
        let mut graph = Graph {
            root: root.clone(),
            ..Default::default()
        };
        graph.merge(self.proof)?;
        ensure!(
            graph.members().contains(&self.author),
            "Sponsor is outside this community"
        );
        Ok(root)
    }
}
impl Store {
    pub fn sponsor_listing(&self, account: &str) -> Result<Listing> {
        self.community_update(|p, id| {
            let author = id.membership_key();
            let proof = p.graph.public_proof(&author, 0)?;
            let mut listing = Listing {
                author,
                proof,
                signature: String::new(),
            };
            listing.signature = id.sign_membership(&listing.message(account)?)?;
            ensure!(
                serde_json::to_vec(&listing)?.len() <= super::MAX_PORTABLE,
                "Membership proof too large for a public listing"
            );
            Ok(listing)
        })
    }
}
