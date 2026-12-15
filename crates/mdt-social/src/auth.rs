use crate::{
    http::{SafeHttp, decode, public_url},
    identity::BlueskyIdentity,
};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jacquard_oauth::{
    atproto::AtprotoClientMetadata,
    client::OAuthClient,
    scopes::Scopes,
    session::ClientData,
    types::{AuthorizeOptions, CallbackParams},
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use tokio_util::sync::CancellationToken;
use url::Url;

pub const X_CALLBACK: &str = "http://127.0.0.1:34817/oauth/callback";
const X_SCOPE: &str = "tweet.read tweet.write users.read follows.read media.write offline.access";
pub const BLUESKY_SCOPE: &str = "atproto repo:app.bsky.feed.post?action=create repo:sh.mdt.actor.identity repo:sh.mdt.actor.discovery repo:sh.mdt.community.invite repo:sh.mdt.community.request blob:image/* blob:video/*";

#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub platform: String,
    pub id: String,
    pub handle: String,
    pub name: String,
    pub verified_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_alias: Option<String>,
}
#[derive(Serialize, Deserialize)]
pub struct XSession {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: u64,
    pub client_id: String,
    pub account: Account,
}

pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}
fn same_state(actual: &str, expected: &str) -> bool {
    actual.len() == expected.len()
        && actual
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |v, (a, b)| v | (a ^ b))
            == 0
}

pub fn callback_query(target: &str, expected: &str) -> Result<HashMap<String, String>> {
    ensure!(
        target.starts_with("/oauth/callback?"),
        "Unrecognized callback"
    );
    let url = Url::parse(&format!("http://127.0.0.1{target}"))?;
    ensure!(
        url.path() == "/oauth/callback" && url.fragment().is_none(),
        "Unrecognized callback"
    );
    let mut query = HashMap::new();
    for (key, value) in url.query_pairs() {
        ensure!(
            query.insert(key.into_owned(), value.into_owned()).is_none(),
            "Duplicate callback parameter"
        );
    }
    ensure!(
        query.get("state").is_some_and(|s| same_state(s, expected)),
        "OAuth state mismatch"
    );
    Ok(query)
}

async fn wait_callback(
    listener: TcpListener,
    state: &str,
    cancel: &CancellationToken,
) -> Result<HashMap<String, String>> {
    let receive = async {
        loop {
            let (mut stream, _) = listener.accept().await?;
            let request = tokio::time::timeout(Duration::from_secs(5), async {
                let mut headers = Vec::new();
                while headers.len() < 16384 {
                    let byte = stream.read_u8().await?;
                    headers.push(byte);
                    if headers.ends_with(b"\r\n\r\n") {
                        break;
                    }
                }
                if !headers.ends_with(b"\r\n\r\n") {
                    return Err(std::io::Error::other("Callback headers exceed limit"));
                }
                Ok::<_, std::io::Error>(
                    String::from_utf8_lossy(&headers)
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                )
            })
            .await;
            let query = request.ok().and_then(Result::ok).and_then(|line| {
                let mut words = line.split_whitespace();
                if words.next() != Some("GET") {
                    return None;
                }
                callback_query(words.next()?, state).ok()
            });
            let (status, body) = if query.is_some() {
                (
                    "200 OK",
                    "Return to MDT to finish signing in. You can close this tab.",
                )
            } else {
                (
                    "400 Bad Request",
                    "This request is not a valid MDT sign-in callback.",
                )
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = tokio::time::timeout(
                Duration::from_secs(2),
                stream.write_all(response.as_bytes()),
            )
            .await;
            if let Some(query) = query {
                ensure!(
                    !query.contains_key("error"),
                    "Sign-in was declined or cancelled by the provider."
                );
                ensure!(
                    query.get("code").is_some_and(|code| !code.is_empty()),
                    "Provider returned no authorization code"
                );
                return Ok(query);
            }
        }
    };
    tokio::select! {
        _ = cancel.cancelled() => bail!("Sign-in cancelled."),
        result = tokio::time::timeout(Duration::from_secs(300), receive) => result.context("Sign-in timed out. Try again.")?,
    }
}

pub async fn login_bluesky(
    http: &SafeHttp,
    author: &str,
    handle: &str,
    cancel: &CancellationToken,
) -> Result<(Account, BlueskyIdentity)> {
    // No login hint lets the provider host signup, including its abuse checks.
    let expected = if handle.trim().is_empty() {
        None
    } else {
        Some(http.bluesky_identity(handle).await?)
    };
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let redirect = format!(
        "http://127.0.0.1:{}/oauth/callback",
        listener.local_addr()?.port()
    );
    let scopes = Scopes::new(BLUESKY_SCOPE.into())?;
    let config = AtprotoClientMetadata::new_localhost(Some(vec![redirect.parse()?]), Some(scopes));
    let oauth = OAuthClient::new(
        crate::oauth_store::VaultStore::new(author, config.clone()),
        ClientData::new_public(config),
        http.clone(),
    );
    let state = random_token();
    let url = oauth
        .start_auth(
            expected
                .as_ref()
                .map_or("https://bsky.social", |id| id.did.as_str()),
            AuthorizeOptions::default().with_state(state.clone().into()),
        )
        .await
        .context("Could not start Bluesky OAuth")?;
    public_url(&url)?;
    webbrowser::open(&url).context("Could not open the sign-in browser")?;
    let callback = wait_callback(listener, &state, cancel).await?;
    let session = oauth
        .callback(CallbackParams {
            code: callback["code"].clone().into(),
            state: Some(state.into()),
            iss: callback.get("iss").cloned().map(Into::into),
        })
        .await
        .context("Bluesky did not verify the sign-in callback")?;
    let (did, _) = session.session_info().await;
    let identity = match expected {
        Some(identity) => identity,
        None => http.bluesky_identity(did.as_str()).await?,
    };
    ensure!(
        did.as_str() == identity.did,
        "Bluesky signed in a different account. Try its handle instead."
    );
    let account = Account {
        platform: "bluesky".into(),
        id: identity.did.clone(),
        name: identity.handle.clone(),
        handle: identity.handle.clone(),
        verified_at: mdt_core::now(),
        legacy_alias: None,
    };
    // Jacquard persists the grant in VaultStore, including rotating refresh tokens and DPoP keys.
    Ok((account, identity))
}

impl SafeHttp {
    pub async fn login_x(&self, client_id: &str, cancel: &CancellationToken) -> Result<XSession> {
        ensure!(
            !client_id.is_empty() && client_id.len() <= 256,
            "Configure the public X OAuth Client ID first."
        );
        let listener = TcpListener::bind("127.0.0.1:34817")
            .await
            .context("X callback port 34817 is unavailable")?;
        let state = random_token();
        let verifier = random_token();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = Url::parse("https://x.com/i/oauth2/authorize")?;
        url.query_pairs_mut().extend_pairs([
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", X_CALLBACK),
            ("scope", X_SCOPE),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ]);
        webbrowser::open(url.as_str()).context("Could not open the sign-in browser")?;
        let callback = wait_callback(listener, &state, cancel).await?;
        let token: Value = decode(
            self.0
                .post("https://api.x.com/2/oauth2/token")
                .form(&[
                    ("grant_type", "authorization_code"),
                    ("code", callback["code"].as_str()),
                    ("client_id", client_id),
                    ("redirect_uri", X_CALLBACK),
                    ("code_verifier", &verifier),
                ])
                .send()
                .await?,
        )
        .await?;
        let access = token["access_token"]
            .as_str()
            .context("X did not return an access token")?;
        let user: Value = decode(
            self.0
                .get("https://api.x.com/2/users/me")
                .bearer_auth(access)
                .send()
                .await?,
        )
        .await?;
        let data = &user["data"];
        let id = data["id"]
            .as_str()
            .context("X did not return an account ID")?;
        ensure!(
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()),
            "Invalid X account ID"
        );
        let handle = data["username"]
            .as_str()
            .context("X did not return a username")?;
        let account = Account {
            platform: "x".into(),
            id: id.into(),
            handle: handle.into(),
            name: data["name"].as_str().unwrap_or(handle).into(),
            verified_at: mdt_core::now(),
            legacy_alias: Some(crate::aliases::x_hash(handle)?),
        };
        Ok(XSession {
            access_token: access.into(),
            refresh_token: token["refresh_token"].as_str().map(Into::into),
            expires_at: mdt_core::now() + token["expires_in"].as_u64().unwrap_or(7200).min(86400),
            client_id: client_id.into(),
            account,
        })
    }
    pub async fn refresh_x(&self, session: &mut XSession) -> Result<()> {
        if session.expires_at > mdt_core::now() + 60 {
            return Ok(());
        }
        let refresh = session
            .refresh_token
            .as_deref()
            .context("Sign in to X again to continue importing.")?;
        let token: Value = decode(
            self.0
                .post("https://api.x.com/2/oauth2/token")
                .form(&[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh),
                    ("client_id", session.client_id.as_str()),
                ])
                .send()
                .await?,
        )
        .await?;
        session.access_token = token["access_token"]
            .as_str()
            .context("Missing refreshed X token")?
            .into();
        if let Some(refresh) = token["refresh_token"].as_str() {
            session.refresh_token = Some(refresh.into());
        }
        session.expires_at =
            mdt_core::now() + token["expires_in"].as_u64().unwrap_or(7200).min(86400);
        Ok(())
    }
}

pub fn x_vault(author: &str) -> Result<crate::credentials::Entry> {
    crate::credentials::Entry::new("sh.mdt.oauth.x", author).context(
        "The OS credential store is unavailable. X tokens will not be stored in plaintext.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpStream;

    #[tokio::test]
    async fn loopback_ignores_unrelated_requests_and_returns_only_the_matching_flow() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let waiting = tokio::spawn(async move {
            wait_callback(listener, "expected", &CancellationToken::new()).await
        });
        for state in ["wrong", "expected"] {
            let mut socket = TcpStream::connect(address).await.unwrap();
            socket
                .write_all(
                    format!("GET /oauth/callback?state={state}&code=secret-code HTTP/1.1\r\n\r\n")
                        .as_bytes(),
                )
                .await
                .unwrap();
            let mut response = String::new();
            // The listener closes after the response; it never reflects authorization codes.
            socket.read_to_string(&mut response).await.unwrap();
            assert!(response.starts_with(if state == "expected" {
                "HTTP/1.1 200"
            } else {
                "HTTP/1.1 400"
            }));
            assert!(!response.contains("secret-code"));
        }
        let result = waiting.await.unwrap().unwrap();
        assert_eq!(result["state"], "expected");
        assert_eq!(result["code"], "secret-code");
    }

    #[tokio::test]
    async fn cancelling_sign_in_closes_the_listener() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(wait_callback(listener, "state", &cancel).await.is_err());
        assert!(TcpListener::bind(address).await.is_ok());
    }
}
