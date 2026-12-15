//! Only a public identity proof is read from Bluesky. Circle addresses, IDs and
//! rosters never enter a provider request.
use crate::Host;
use anyhow::{Context, Result, ensure};
use mdt_core::{circles::Audience, now};
use mdt_social::{
    auth::Account,
    identity::{valid_did, valid_handle},
    proof::{Proof, verify_pds},
};
use serde::Serialize;
use std::{collections::HashMap, time::Duration};

#[derive(Serialize)]
pub struct CircleIdentity {
    pub handle: String,
    pub verified: bool,
}

pub(crate) struct Binding {
    did: String,
    handle: String,
    login: Option<u64>,
    until: u64,
}

impl Binding {
    // Called only with the proof and handle returned by the authoritative PDS check.
    fn checked(
        author: &str,
        handle: &str,
        account: Option<&Account>,
        (proof, resolved): (Proof, String),
    ) -> Result<Self> {
        let at = now();
        proof.verify(at)?;
        ensure!(
            proof.claim.author == author
                && resolved.eq_ignore_ascii_case(handle)
                && account.is_none_or(|a| a.id == proof.claim.did),
            "Bluesky does not match this MDT key and handle. Refresh Bluesky sign-in in Profile."
        );
        Ok(Self {
            did: proof.claim.did,
            handle: handle.into(),
            login: account.map(|a| a.verified_at),
            until: proof.claim.expires_at.min(at + 15 * 60),
        })
    }

    fn matches(&self, handle: &str, account: Option<&Account>) -> bool {
        self.until > now()
            && self.handle.eq_ignore_ascii_case(handle)
            && account.is_none_or(|a| self.login == Some(a.verified_at) && a.id == self.did)
    }
}

pub(crate) type Bindings = std::sync::Mutex<HashMap<String, Binding>>;

impl Host {
    fn circle_account(&self) -> Result<Option<Account>> {
        let mut account = self.social.bluesky_account()?;
        if let Some(a) = &mut account {
            a.handle.make_ascii_lowercase();
        }
        Ok(account.filter(|a| {
            a.platform == "bluesky"
                && valid_did(&a.id)
                && valid_handle(&a.handle)
                && !a.handle.ends_with(".invalid")
                && a.verified_at > 0
                && a.verified_at <= now() + 60
        }))
    }

    fn cached_binding(&self, author: &str, handle: &str, login: Option<&Account>) -> bool {
        self.circle_bindings.lock().is_ok_and(|bindings| {
            bindings
                .get(author)
                .is_some_and(|b| b.matches(handle, login))
        })
    }

    pub fn circle_identity(&self) -> Result<Option<CircleIdentity>> {
        let author = self.store.identity().public_key();
        Ok(self.circle_account()?.map(|a| CircleIdentity {
            verified: self.cached_binding(&author, &a.handle, Some(&a)),
            handle: a.handle,
        }))
    }

    fn remember_binding(&self, author: &str, binding: Binding) -> Result<()> {
        let mut bindings = self
            .circle_bindings
            .lock()
            .map_err(|_| anyhow::anyhow!("Circle identity lock unavailable"))?;
        bindings.retain(|_, old| old.until > now());
        bindings.insert(author.into(), binding);
        Ok(())
    }

    /// A normal action only reads an existing proof. Creating or renewing a
    /// public record requires the explicit verification action in Network.
    pub(crate) async fn verify_circle_account(&self, publish: bool) -> Result<String> {
        let account = self
            .circle_account()?
            .context("Connect Bluesky in Profile to participate in circles.")?;
        let author = self.store.identity().public_key();
        if !publish && self.cached_binding(&author, &account.handle, Some(&account)) {
            return Ok(account.handle);
        }
        ensure!(
            !self.local_only,
            "Bluesky verification requires an online MDT profile."
        );
        mdt_social::oauth_store::check_account(&author, &account.id).await?;
        if publish {
            self.social
                .publish_identity_proof_for(Some(&account.id))
                .await?;
        }
        let response = tokio::time::timeout(
            Duration::from_secs(20),
            verify_pds(&self.social.http, &account.id, &author),
        )
        .await
        .context("Bluesky verification timed out. Try again.")?
        .context("Could not verify your MDT key. Open Network → Circles and verify Bluesky.")?;
        let binding = Binding::checked(&author, &account.handle, Some(&account), response)?;
        ensure!(
            self.circle_account()?
                .is_some_and(|a| binding.matches(&a.handle, Some(&a))),
            "Bluesky changed during verification. Try again."
        );
        self.remember_binding(&author, binding)?;
        Ok(account.handle)
    }

    async fn verify_circle_owner(&self, owner: &str, handle: &str, signed_in: &str) -> Result<()> {
        ensure!(
            valid_handle(handle) && !handle.to_ascii_lowercase().ends_with(".invalid"),
            "Ask the host to verify Bluesky and save this circle again."
        );
        if self.cached_binding(owner, handle, None) {
            return Ok(());
        }
        ensure!(
            !self.local_only,
            "Checking a circle host requires an online MDT profile."
        );
        let response = tokio::time::timeout(Duration::from_secs(20), async {
            let did = self.social.http.resolve_handle(handle).await?;
            verify_pds(&self.social.http, &did, owner).await
        })
        .await
        .context("Circle host verification timed out. Try again.")?
        .context("Could not verify this host’s MDT key. Ask the host to verify Bluesky.")?;
        // A remote host lookup may outlive our own login.
        ensure!(
            self.circle_identity()?
                .is_some_and(|a| a.verified && a.handle == signed_in),
            "Your Bluesky verification changed. Try again."
        );
        self.remember_binding(owner, Binding::checked(owner, handle, None, response)?)
    }

    pub(crate) async fn check_invitation(&self, owner: &str, handle: &str) -> Result<()> {
        let signed_in = self.verify_circle_account(false).await?;
        self.verify_circle_owner(owner, handle, &signed_in).await
    }

    pub(crate) async fn check_circle_admin(&self, id: &str) -> Result<()> {
        let handle = self.verify_circle_account(false).await?;
        let owner = self.store.identity().public_key();
        ensure!(
            self.store
                .circle_handle(&owner, id)?
                .eq_ignore_ascii_case(&handle),
            "Save the circle with your verified Bluesky handle before changing its roster."
        );
        Ok(())
    }

    /// An audience may come from raw Markdown, a parent post, or a revision.
    /// This is also used by the desktop thread composer.
    pub async fn check_circle_post(&self, body: &str, parent: Option<&str>) -> Result<()> {
        let inherited = parent
            .map(|id| self.store.post_audience(id))
            .transpose()?
            .flatten();
        let Some(audience) = inherited.or_else(|| Audience::read(body)) else {
            return Ok(());
        };
        let signed_in = self.verify_circle_account(false).await?;
        let (owner, handle) = self.store.joined_circle_host(&audience.id)?;
        if owner == self.store.identity().public_key() {
            ensure!(
                handle.is_empty() || handle.eq_ignore_ascii_case(&signed_in),
                "Save the circle with your current Bluesky handle before posting."
            );
            return Ok(());
        }
        // A pre-verification circle without a claimed handle still has an
        // unambiguous signing key, but cannot admit new members until upgraded.
        if !handle.is_empty() {
            self.verify_circle_owner(&owner, &handle, &signed_in)
                .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Request;
    use mdt_core::{Identity, Store};
    use mdt_social::{Social, service::Settings};
    use std::sync::Arc;

    const DID: &str = "did:plc:abcdefghijklmnopqrstuvwx";
    const OTHER: &str = "did:plc:bcdefghijklmnopqrstuvwxy";

    fn account() -> Account {
        Account {
            platform: "bluesky".into(),
            id: DID.into(),
            handle: "chris.example".into(),
            name: "Chris".into(),
            verified_at: now(),
            legacy_alias: None,
        }
    }

    fn host(path: &std::path::Path) -> Host {
        let store = Arc::new(Store::open(path).unwrap());
        let mut settings = Settings::default();
        settings.accounts.insert("bluesky".into(), account());
        mdt_core::settings::save(path, "social", &settings).unwrap();
        let social = Arc::new(Social::open(store.clone(), Arc::new(|_| {})).unwrap());
        Host::new(store, social, true).unwrap()
    }

    // Supply the same checked result as a successful PDS lookup. Offline tests
    // never access the developer's credential store or a live Bluesky account.
    fn remember(app: &Host, signer: &Identity, did: &str, handle: &str, login: Option<&Account>) {
        let proof = Proof::create(signer, did).unwrap();
        let author = signer.public_key();
        let binding = Binding::checked(&author, handle, login, (proof, handle.into())).unwrap();
        app.remember_binding(&author, binding).unwrap();
    }

    fn verified_host(path: &std::path::Path) -> Host {
        let app = host(path);
        let login = app.circle_account().unwrap().unwrap();
        remember(&app, app.store.identity(), DID, &login.handle, Some(&login));
        app
    }

    #[test]
    fn verification_rejects_wrong_author_did_handle_and_signature() {
        let signer = Identity::generate();
        let proof = Proof::create(&signer, DID).unwrap();
        let login = account();
        let author = signer.public_key();
        let check = |author: &str, p: Proof, handle: &str| {
            Binding::checked(author, &login.handle, Some(&login), (p, handle.into()))
        };
        assert!(check(&author, proof.clone(), &login.handle).is_ok());
        assert!(
            check(
                &Identity::generate().public_key(),
                proof.clone(),
                &login.handle
            )
            .is_err()
        );
        assert!(
            check(
                &author,
                Proof::create(&signer, OTHER).unwrap(),
                &login.handle
            )
            .is_err()
        );
        assert!(check(&author, proof.clone(), "someone.example").is_err());
        let mut forged = proof;
        forged.signature = "00".repeat(64);
        assert!(check(&author, forged, &login.handle).is_err());
    }

    #[tokio::test]
    async fn a_stored_handle_alone_cannot_verify_or_reuse_an_expired_login() {
        let root = tempfile::tempdir().unwrap();
        let app = host(root.path());
        assert!(!app.circle_identity().unwrap().unwrap().verified);
        assert!(app.verify_circle_account(false).await.is_err());
        let mut login = app.circle_account().unwrap().unwrap();
        let author = app.store.identity().public_key();
        remember(&app, app.store.identity(), DID, &login.handle, Some(&login));
        assert_eq!(
            app.verify_circle_account(false).await.unwrap(),
            login.handle
        );
        login.verified_at -= 1;
        assert!(!app.cached_binding(&author, &login.handle, Some(&login)));
        app.circle_bindings
            .lock()
            .unwrap()
            .get_mut(&author)
            .unwrap()
            .until = now();
        assert!(!app.circle_identity().unwrap().unwrap().verified);
        assert!(app.verify_circle_account(false).await.is_err());
    }

    #[tokio::test]
    async fn a_changed_account_cannot_publish_a_proof_for_the_old_login() {
        let root = tempfile::tempdir().unwrap();
        let app = host(root.path());
        let err = app
            .social
            .publish_identity_proof_for(Some(OTHER))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("account changed"));
    }

    #[tokio::test]
    async fn legacy_addresses_can_be_rebound_only_by_a_verified_creator() {
        let root = tempfile::tempdir().unwrap();
        let app = verified_host(root.path());
        let legacy = app.store.save_circle(None, "friends").unwrap();
        assert!(app.check_circle_admin(&legacy.id).await.is_err());
        let circle = app
            .call(Request::SaveCircle {
                id: Some(legacy.id.clone()),
                label: legacy.label,
            })
            .await
            .unwrap();
        assert_eq!(circle["id"], legacy.id);
        assert_eq!(circle["handle"], "chris.example");
        app.check_circle_admin(&legacy.id).await.unwrap();
        let body = app
            .store
            .owned_audience(&legacy.id)
            .unwrap()
            .attach("Hello")
            .unwrap();
        app.store
            .save_named_circle(Some(&legacy.id), "friends", "someone.example")
            .unwrap();
        assert!(app.check_circle_admin(&legacy.id).await.is_err());
        assert!(app.check_circle_post(&body, None).await.is_err());
    }

    #[tokio::test]
    async fn an_invitation_needs_proof_for_the_claimed_handle_and_the_signing_key() {
        let root = tempfile::tempdir().unwrap();
        let sender_root = tempfile::tempdir().unwrap();
        let app = verified_host(root.path());
        let sender = Store::open(sender_root.path()).unwrap();
        let circle = sender
            .save_named_circle(None, "engineers", "host.example")
            .unwrap();
        let ticket = sender
            .circle_invitation(&circle.id, &app.store.identity().mail_address(), true)
            .unwrap();
        let accept = || Request::AcceptCircle {
            ticket: ticket.clone(),
        };
        remember(&app, sender.identity(), OTHER, "unrelated.example", None);
        assert!(app.call(accept()).await.is_err());
        assert!(app.store.circles().unwrap().is_empty());
        remember(&app, sender.identity(), OTHER, "host.example", None);
        app.call(accept()).await.unwrap();
        assert!(!app.store.circles().unwrap()[0].pending);
        let body = app
            .store
            .owned_audience(&circle.id)
            .unwrap()
            .attach("A member post")
            .unwrap();
        app.check_circle_post(&body, None).await.unwrap();
    }

    #[tokio::test]
    async fn circle_posts_keep_request_identity_through_renames() {
        let root = tempfile::tempdir().unwrap();
        let app = verified_host(root.path());
        let circle = app
            .call(Request::SaveCircle {
                id: None,
                label: "oakland-friends".into(),
            })
            .await
            .unwrap();
        assert_eq!(circle["handle"], "chris.example");
        let id = circle["id"].as_str().unwrap().to_string();
        let req = |circle_id| Request::Post {
            witness_policy: None,
            body: "Walk?".into(),
            circle_id,
            reply_to: None,
            attachments: vec![],
            idempotency_key: Some("circle-job".into()),
            resolve_mentions: false,
            destinations: vec![],
        };
        let first = app.call(req(Some(id.clone()))).await.unwrap();
        assert!(first["post"]["body"].as_str().unwrap().contains(&id));
        app.call(Request::SaveCircle {
            id: Some(id.clone()),
            label: "east-bay".into(),
        })
        .await
        .unwrap();
        // Replaying an already committed request needs no fresh provider access.
        app.circle_bindings.lock().unwrap().clear();
        let retry = app.call(req(Some(id))).await.unwrap();
        assert_eq!(retry["post"], first["post"]);
        assert_eq!(retry["replayed"], true);
        assert!(app.call(req(None)).await.is_err());
    }
}
