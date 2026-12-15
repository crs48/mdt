//! Refresh tokens and DPoP signing keys stay in the OS credential store.
//! Pending browser requests are short-lived and never written to disk.
use crate::http::SafeHttp;
use anyhow::{Context, Result};
use jacquard_common::{
    bos::BosStr,
    session::{SessionKey, SessionStoreError},
    types::did::Did,
};
use jacquard_identity::JacquardResolver;
use jacquard_oauth::{
    atproto::AtprotoClientMetadata,
    authstore::{ClientAuthStore, MemoryAuthStore},
    client::{OAuthClient, OAuthSession},
    session::{AuthRequestData, ClientData, ClientSessionData},
};
use serde::{Deserialize, Serialize};

pub type Session = OAuthSession<JacquardResolver<SafeHttp>, VaultStore>;
type Configuration = AtprotoClientMetadata<jacquard_common::bos::DefaultStr>;

#[derive(Serialize, Deserialize)]
struct Grant {
    config: Configuration,
    session: ClientSessionData,
}

pub struct VaultStore {
    author: String,
    config: Configuration,
    pending: MemoryAuthStore,
}

fn vault(author: &str) -> Result<crate::credentials::Entry> {
    crate::credentials::Entry::new("sh.mdt.oauth.bluesky", author)
        .context("The OS credential store is unavailable. Bluesky credentials will not be saved in plaintext.")
}

async fn read(author: String) -> Result<Option<Grant>> {
    tokio::task::spawn_blocking(move || match vault(&author)?.get_password() {
        Ok(raw) => Ok(Some(serde_json::from_str(&raw)?)),
        Err(crate::credentials::Error::NoEntry) => Ok(None),
        Err(error) => Err(error.into()),
    })
    .await?
}

pub async fn forget(author: &str) -> Result<()> {
    let author = author.to_owned();
    tokio::task::spawn_blocking(move || match vault(&author)?.delete_credential() {
        Ok(()) | Err(crate::credentials::Error::NoEntry) => Ok(()),
        Err(error) => Err(error.into()),
    })
    .await?
}

async fn account_grant(author: &str, did: &str) -> Result<Grant> {
    let grant = read(author.to_owned())
        .await?
        .context("Sign in to Bluesky to enable posting")?;
    anyhow::ensure!(
        grant.session.account_did.as_str() == did,
        "Bluesky account changed. Sign in again."
    );
    Ok(grant)
}

/// Check the local OAuth grant without refreshing it or disclosing its credentials.
pub async fn check_account(author: &str, did: &str) -> Result<()> {
    account_grant(author, did).await.map(drop)
}

pub async fn restore(http: &SafeHttp, author: &str, did: &str) -> Result<Session> {
    let grant = account_grant(author, did).await?;
    let client = OAuthClient::new(
        VaultStore::new(author, grant.config.clone()),
        ClientData::new_public(grant.config),
        http.clone(),
    );
    Ok(client
        .restore(
            &grant.session.account_did,
            grant.session.session_id.as_str(),
        )
        .await?)
}

impl VaultStore {
    pub fn new(author: &str, config: Configuration) -> Self {
        Self {
            author: author.into(),
            config,
            pending: MemoryAuthStore::new(),
        }
    }
}

fn storage_error(error: anyhow::Error) -> SessionStoreError {
    SessionStoreError::Other(error.into())
}

impl ClientAuthStore for VaultStore {
    async fn get_session<D: BosStr + Send + Sync>(
        &self,
        did: &Did<D>,
        session_id: &str,
    ) -> Result<Option<ClientSessionData>, SessionStoreError> {
        Ok(read(self.author.clone())
            .await
            .map_err(storage_error)?
            .map(|grant| grant.session)
            .filter(|session| {
                session.account_did.as_str() == did.as_str()
                    && session.session_id.as_str() == session_id
            }))
    }
    async fn upsert_session(&self, session: ClientSessionData) -> Result<(), SessionStoreError> {
        let author = self.author.clone();
        let grant = Grant {
            config: self.config.clone(),
            session,
        };
        tokio::task::spawn_blocking(move || -> Result<()> {
            vault(&author)?.set_password(&serde_json::to_string(&grant)?)?;
            Ok(())
        })
        .await
        .map_err(|error| storage_error(error.into()))?
        .map_err(storage_error)
    }
    async fn delete_session<D: BosStr + Send + Sync>(
        &self,
        did: &Did<D>,
        session_id: &str,
    ) -> Result<(), SessionStoreError> {
        if self.get_session(did, session_id).await?.is_some() {
            forget(&self.author).await.map_err(storage_error)?;
        }
        Ok(())
    }
    async fn get_auth_req_info(
        &self,
        state: &str,
    ) -> Result<Option<AuthRequestData>, SessionStoreError> {
        self.pending.get_auth_req_info(state).await
    }
    async fn save_auth_req_info(&self, request: &AuthRequestData) -> Result<(), SessionStoreError> {
        self.pending.save_auth_req_info(request).await
    }
    async fn delete_auth_req_info(&self, state: &str) -> Result<(), SessionStoreError> {
        self.pending.delete_auth_req_info(state).await
    }
    async fn list_session_keys(&self) -> Result<Vec<SessionKey>, SessionStoreError> {
        Ok(read(self.author.clone())
            .await
            .map_err(storage_error)?
            .into_iter()
            .map(|grant| SessionKey::new(grant.session.account_did, grant.session.session_id))
            .collect())
    }
}
