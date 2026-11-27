//! Deterministic legacy X aliases. Hash equality is a lookup key, not ownership proof.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const X_DOMAIN: &[u8] = b"mdt.alias.x.v1\0";
pub const LOCAL_CLAIM_LIFETIME: u64 = 30 * 24 * 60 * 60;

pub fn normalize_x(handle: &str) -> Result<String> {
    let handle = handle.trim().strip_prefix('@').unwrap_or(handle.trim());
    ensure!(
        !handle.is_empty()
            && handle.len() <= 15
            && handle
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_'),
        "Use a valid X username (1–15 ASCII letters, digits, or underscores)"
    );
    Ok(handle.to_ascii_lowercase())
}

pub fn x_hash(handle: &str) -> Result<String> {
    let normalized = normalize_x(handle)?;
    let mut hash = Sha256::new();
    hash.update(X_DOMAIN);
    hash.update(normalized.as_bytes());
    Ok(hex::encode(hash.finalize()))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Reference {
    pub hash: String,
    pub account: Option<String>,
}

pub fn reference(handle: &str, account: Option<&str>) -> Result<String> {
    let hash = x_hash(handle)?;
    let mut url = format!("mdt://alias/x/{hash}");
    if let Some(account) = account {
        ensure!(
            !account.is_empty() && account.bytes().all(|c| c.is_ascii_digit()),
            "Invalid X account ID"
        );
        url.push_str(&format!("?account={account}"));
    }
    Ok(url)
}

pub fn parse(raw: &str) -> Result<Reference> {
    let url = url::Url::parse(raw)?;
    ensure!(
        url.scheme() == "mdt"
            && url.host_str() == Some("alias")
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && url.fragment().is_none(),
        "Invalid alias reference"
    );
    let hash = url
        .path()
        .strip_prefix("/x/")
        .filter(|s| mdt_core::document::valid_id(s))
        .ok_or_else(|| anyhow::anyhow!("Invalid X alias hash"))?;
    let pairs: Vec<_> = url.query_pairs().collect();
    ensure!(
        pairs.is_empty()
            || (pairs.len() == 1
                && pairs[0].0 == "account"
                && !pairs[0].1.is_empty()
                && pairs[0].1.bytes().all(|c| c.is_ascii_digit())),
        "Invalid X alias account binding"
    );
    Ok(Reference {
        hash: hash.into(),
        account: pairs.first().map(|(_, value)| value.to_string()),
    })
}

/// Imported X text has legacy aliases; newly authored @mentions use Bluesky only.
/// Preserve immutable numeric account IDs supplied by X entities when available.
pub fn imported_text(text: &str, entities: &Value) -> String {
    let mut result = String::new();
    let mut copied = 0;
    for (at, _) in text.match_indices('@') {
        if text[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || "_/@.\\-".contains(c))
        {
            continue;
        }
        let rest = &text[at + 1..];
        let count = rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if count == 0
            || count > 15
            || rest[count..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric)
            || rest[count..]
                .strip_prefix('.')
                .and_then(|s| s.chars().next())
                .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        let handle = &rest[..count];
        let account = entities["user_mentions"]
            .as_array()
            .into_iter()
            .flatten()
            .chain(entities["mentions"].as_array().into_iter().flatten())
            .find(|entity| {
                entity["screen_name"]
                    .as_str()
                    .or_else(|| entity["username"].as_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case(handle))
            })
            .and_then(|entity| entity["id_str"].as_str().or_else(|| entity["id"].as_str()))
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
        if let Ok(url) = reference(handle, account) {
            result.push_str(&crate::records::escape(&text[copied..at]));
            result.push_str(&format!(
                "[{}]({url})",
                crate::records::escape(&text[at..at + 1 + count])
            ));
            copied = at + 1 + count;
        }
    }
    result.push_str(&crate::records::escape(&text[copied..]));
    result
}

#[derive(Serialize)]
pub struct Resolution {
    pub hash: String,
    pub status: &'static str,
    pub author: Option<String>,
    pub bluesky_did: Option<String>,
    pub x_account: Option<String>,
    pub x_handle: Option<String>,
    pub detail: &'static str,
}

pub fn resolve(
    reference: Reference,
    account: Option<&crate::auth::Account>,
    author: &str,
    bluesky: Option<&crate::auth::Account>,
    now: u64,
) -> Resolution {
    let status = match account {
        Some(account) if x_hash(&account.handle).ok().as_deref() == Some(&reference.hash) => {
            if reference
                .account
                .as_ref()
                .is_some_and(|id| *id != account.id)
            {
                "account_mismatch"
            } else if account.verified_at > now
                || now.saturating_sub(account.verified_at) > LOCAL_CLAIM_LIFETIME
            {
                "stale"
            } else if reference.account.is_none() {
                "local_oauth_handle_only"
            } else {
                "local_oauth"
            }
        }
        _ => "unresolved",
    };
    let linked = account.filter(|_| matches!(status, "local_oauth" | "local_oauth_handle_only"));
    Resolution {
        hash: reference.hash,
        status,
        author: linked.map(|_| author.into()),
        bluesky_did: linked.and(bluesky).map(|a| a.id.clone()),
        x_account: linked.map(|a| a.id.clone()),
        x_handle: linked.map(|a| a.handle.clone()),
        detail: match status {
            "local_oauth_handle_only" => {
                "This username is linked by local X sign-in, but the imported mention has no numeric account ID. Historical ownership is unverified."
            }
            "local_oauth" => {
                "Linked by X sign-in on this device. Bluesky remains the canonical identity."
            }
            "stale" => "Sign in to X again to refresh this alias's ownership check.",
            "account_mismatch" => {
                "This imported mention names a different numeric X account. The username may have been reassigned."
            }
            _ => {
                "No verified account for this legacy X alias is known on this device. Peer alias discovery is not available yet."
            }
        },
    }
}
