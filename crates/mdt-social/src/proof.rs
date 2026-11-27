//! Ownership requires this signed claim to exist in the account's authoritative PDS.
use crate::{Social, http::SafeHttp, identity::valid_did, oauth_store, xrpc};
use anyhow::{Context, Result, ensure};
use jacquard_common::{bos::DefaultStr, xrpc::XrpcClient};
use mdt_core::{Identity, now};
use serde::{Deserialize, Serialize};
use serde_json::json;
use url::Url;

pub const COLLECTION: &str = "sh.mdt.actor.identity";
const DOMAIN: &[u8] = b"MDT Bluesky identity proof v1\0";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub format: String,
    pub author: String,
    pub did: String,
    pub issued_at: u64,
    pub expires_at: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub claim: Claim,
    pub signature: String,
}
fn bytes(claim: &Claim) -> Result<Vec<u8>> {
    let mut bytes = DOMAIN.to_vec();
    bytes.extend(serde_jcs::to_vec(claim)?);
    Ok(bytes)
}
impl Proof {
    pub fn create(identity: &Identity, did: &str) -> Result<Self> {
        let claim = Claim {
            format: "mdt.identity/1".into(),
            author: identity.public_key(),
            did: did.into(),
            issued_at: now(),
            expires_at: now() + 30 * 86400,
        };
        let signature = identity.sign(&bytes(&claim)?);
        let proof = Self { claim, signature };
        proof.verify(now())?;
        Ok(proof)
    }
    pub fn verify(&self, at: u64) -> Result<()> {
        let claim = &self.claim;
        ensure!(
            claim.format == "mdt.identity/1" && valid_did(&claim.did),
            "Invalid identity claim"
        );
        ensure!(
            claim.issued_at <= at + 60
                && claim.expires_at > at
                && claim.expires_at > claim.issued_at
                && claim.expires_at - claim.issued_at <= 30 * 86400,
            "Identity claim expired or outside its validity interval"
        );
        Identity::verify(&claim.author, &bytes(claim)?, &self.signature)
    }
}

pub async fn verify_pds(http: &SafeHttp, did: &str, author: &str) -> Result<(Proof, String)> {
    ensure!(mdt_core::document::valid_id(author), "Invalid MDT author");
    let identity = http.bluesky_identity(did).await?;
    let mut url = Url::parse(&format!("{}/xrpc/com.atproto.repo.getRecord", identity.pds))?;
    url.query_pairs_mut().extend_pairs([
        ("repo", did),
        ("collection", COLLECTION),
        ("rkey", author),
    ]);
    let response: serde_json::Value = http.json(url.as_str()).await?;
    let value = &response["value"];
    ensure!(
        value["$type"] == COLLECTION,
        "No public MDT ownership record"
    );
    let proof: Proof = serde_json::from_value(value["proof"].clone())?;
    proof.verify(now())?;
    ensure!(
        proof.claim.did == did && proof.claim.author == author,
        "The public ownership record does not bind this account and key"
    );
    Ok((proof, identity.handle))
}

impl Social {
    /// This is an account metadata record, never a feed post or notification.
    pub async fn publish_identity_proof(&self) -> Result<Proof> {
        let _guard = self.start()?;
        let account = self
            .snapshot()?
            .settings
            .accounts
            .get("bluesky")
            .cloned()
            .context("Connect Bluesky to enable verified discovery")?;
        let author = self.store.identity().public_key();
        if let Ok((proof, _)) = verify_pds(&self.http, &account.id, &author).await
            && proof.claim.expires_at > now() + 7 * 86400
        {
            return Ok(proof);
        }
        let session = oauth_store::restore(&self.http, &author, &account.id).await?;
        let proof = Proof::create(self.store.identity(), &account.id)?;
        session
            .send(xrpc::PutRecord(
                json!({"repo":account.id,"collection":COLLECTION,"rkey":author,
            "record":{"$type":COLLECTION,"proof":proof},"validate":false}),
            ))
            .await?
            .parse::<DefaultStr>()?;
        Ok(proof)
    }
}
