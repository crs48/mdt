use crate::http::{SafeHttp, public_url};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueskyIdentity {
    pub did: String,
    pub handle: String,
    pub pds: String,
}

pub fn valid_handle(input: &str) -> bool {
    input.len() <= 253
        && input.contains('.')
        && input.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        && input
            .rsplit('.')
            .next()
            .is_some_and(|tld| tld.as_bytes()[0].is_ascii_alphabetic())
}
pub fn valid_did(input: &str) -> bool {
    if let Some(id) = input.strip_prefix("did:plc:") {
        return id.len() == 24
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b));
    }
    input
        .strip_prefix("did:web:")
        .is_some_and(|id| !id.is_empty() && !id.split(':').any(str::is_empty))
        && input.len() < 2048
        && input
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":._%-".contains(&b))
}

impl SafeHttp {
    pub async fn resolve_handle(&self, handle: &str) -> Result<String> {
        ensure!(
            valid_handle(handle),
            "Use a full Bluesky handle, such as alice.bsky.social or alice.example.com"
        );
        let mut url =
            Url::parse("https://public.api.bsky.app/xrpc/com.atproto.identity.resolveHandle")?;
        url.query_pairs_mut().append_pair("handle", handle);
        let data: Value = self.json(url.as_str()).await?;
        let did = data["did"]
            .as_str()
            .context("Bluesky did not return a DID")?;
        ensure!(valid_did(did), "Invalid Bluesky DID");
        Ok(did.to_owned())
    }
    pub async fn bluesky_identity(&self, input: &str) -> Result<BlueskyIdentity> {
        let input = input.trim().trim_start_matches('@');
        let requested = if input.starts_with("did:") {
            input.to_owned()
        } else {
            input.to_ascii_lowercase()
        };
        let did = if requested.starts_with("did:") {
            ensure!(valid_did(&requested), "Invalid Bluesky DID");
            requested.clone()
        } else {
            self.resolve_handle(&requested).await?
        };
        let document_url = if did.starts_with("did:plc:") {
            format!("https://plc.directory/{did}")
        } else {
            let parts: Vec<_> = did.trim_start_matches("did:web:").split(':').collect();
            ensure!(
                !parts[0].contains('%'),
                "Encoded DID web authorities are not supported"
            );
            if parts.len() == 1 {
                format!("https://{}/.well-known/did.json", parts[0])
            } else {
                format!("https://{}/{}/did.json", parts[0], parts[1..].join("/"))
            }
        };
        let document: Value = self.json(&document_url).await?;
        ensure!(
            document["id"].as_str() == Some(&did),
            "DID document does not match requested identity"
        );
        let aliases = document["alsoKnownAs"]
            .as_array()
            .context("DID has no handle")?;
        let handle = aliases
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|a| a.strip_prefix("at://"))
            .find(|a| valid_handle(a) && (requested.starts_with("did:") || *a == requested))
            .context("Bluesky handle and DID do not match")?
            .to_owned();
        ensure!(
            self.resolve_handle(&handle).await? == did,
            "Bluesky handle verification failed"
        );
        let pds = document["service"]
            .as_array()
            .context("DID has no PDS")?
            .iter()
            .find(|v| {
                v["type"] == "AtprotoPersonalDataServer"
                    && v["id"].as_str().is_some_and(|id| {
                        id == "#atproto_pds" || id == format!("{did}#atproto_pds")
                    })
            })
            .and_then(|v| v["serviceEndpoint"].as_str())
            .context("DID has no PDS endpoint")?;
        public_url(pds)?;
        Ok(BlueskyIdentity {
            did,
            handle,
            pds: pds.trim_end_matches('/').into(),
        })
    }
}
