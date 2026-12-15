//! A device can propose a post. Only an explicit approval on the primary
//! produces a public signature. The relay never decides who may publish.
use super::{Message, Signed, queue};
use crate::{Document, Identity, Store, circle_mail::domain_bytes, document::valid_id, now};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

const GRANT_DOMAIN: &[u8] = b"MDT device text proposal grant v1\0";
const LIFETIME: u64 = 90 * 24 * 60 * 60;
const MAX_BODY: usize = 8 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    account: String,
    device: String,
    nonce: String,
    expires_at: u64,
    signature: String,
}

impl Grant {
    fn bytes(&self) -> Result<Vec<u8>> {
        domain_bytes(
            GRANT_DOMAIN,
            &(&self.account, &self.device, &self.nonce, self.expires_at),
        )
    }
    fn verify(&self, account: &str, device: &str) -> Result<()> {
        ensure!(
            account == self.account
                && device == self.device
                && account != device
                && valid_id(account)
                && valid_id(device)
                && valid_id(&self.nonce)
                && self.signature.len() == 128,
            "Check the primary and device keys"
        );
        Identity::verify(account, &self.bytes()?, &self.signature)
    }
    fn current(&self) -> Result<()> {
        ensure!(
            now() < self.expires_at,
            "Device authorization expired. Remove this link and pair again"
        );
        Ok(())
    }
    fn save(&self, db: &Connection) -> Result<()> {
        ensure!(
            db.execute("INSERT OR IGNORE INTO device_links(account,device,grant_code,revision) VALUES(?,?,?,0)",
                params![self.account, self.device, serde_json::to_string(self)?])? == 1,
            "Already paired. Remove the existing link before pairing again"
        );
        Ok(())
    }
}

// This message is signed by the device within the versioned Message enum.
// The grant signature binds each request to one specific authorization, even
// if a revoked key is later authorized again.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Proposal {
    pub account: String,
    grant: String,
    pub revision: i64,
    body: String,
}

fn validate_body(body: &str) -> Result<()> {
    ensure!(
        !body.trim().is_empty()
            && body.len() <= MAX_BODY
            && !body.trim_start().starts_with("<!--")
            && !body.chars().any(|c| {
                (c.is_control() && !matches!(c, '\n' | '\t'))
                    || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            }),
        "Enter up to 8 KiB of text without control characters or a leading directive"
    );
    Ok(())
}

#[derive(Serialize)]
pub struct PendingPost {
    pub signature: String,
    pub body: String,
}

#[derive(Serialize)]
pub struct DeviceLink {
    pub account: String,
    pub device: String,
    pub expires_at: u64,
    pub pending: Option<PendingPost>,
}

fn grant_from(raw: &str, account: &str, device: &str) -> Result<Grant> {
    let grant: Grant = serde_json::from_str(raw)?;
    grant.verify(account, device)?;
    Ok(grant)
}

fn pending_post(raw: &str, grant: &Grant, revision: i64) -> Result<PendingPost> {
    let signed: Signed = serde_json::from_str(raw)?;
    signed.verify()?;
    let Message::DevicePostV1(p) = signed.message else {
        anyhow::bail!("Expected a device post")
    };
    ensure!(
        p.account == grant.account
            && signed.sender == grant.device
            && p.grant == grant.signature
            && p.revision == revision,
        "Device request does not match this authorization"
    );
    validate_body(&p.body)?;
    Ok(PendingPost {
        signature: signed.signature,
        body: p.body,
    })
}

/// The sender and signed revision were checked before entering the transaction.
/// Never create links on incoming mail, even when it contains a valid old grant.
pub(super) fn receive(db: &Connection, signed: &Signed, p: &Proposal) -> Result<()> {
    let raw: Option<String> = db
        .query_row(
            "SELECT grant_code FROM device_links WHERE account=? AND device=? AND revision<?",
            params![p.account, signed.sender, p.revision],
            |r| r.get(0),
        )
        .optional()?;
    let Some(raw) = raw else { return Ok(()) };
    let grant = grant_from(&raw, &p.account, &signed.sender)?;
    if grant.signature != p.grant || grant.current().is_err() || validate_body(&p.body).is_err() {
        return Ok(());
    }
    db.execute(
        "UPDATE device_links SET revision=?,pending=? WHERE account=? AND device=?",
        params![
            p.revision,
            serde_json::to_string(signed)?,
            p.account,
            signed.sender
        ],
    )?;
    Ok(())
}

impl Store {
    pub fn authorize_device(&self, device: &str) -> Result<String> {
        ensure!(
            !self.uses_legacy_link(),
            "Use the primary device to authorize requests"
        );
        ensure!(
            valid_id(device) && device != self.identity().public_key(),
            "Check the new device key"
        );
        let mut raw = [0; 32];
        hex::decode_to_slice(device, &mut raw)?;
        let key = ed25519_dalek::VerifyingKey::from_bytes(&raw)?;
        ensure!(!key.is_weak(), "Invalid device key");
        let mut grant = Grant {
            account: self.identity().public_key(),
            device: device.into(),
            nonce: hex::encode(rand::random::<[u8; 32]>()),
            expires_at: now() + LIFETIME,
            signature: String::new(),
        };
        grant.signature = self.identity().sign(&grant.bytes()?);
        let capsule = B64.encode(serde_json::to_vec(&grant)?);
        self.write(|db| grant.save(db))?;
        Ok(capsule)
    }

    pub fn finish_pairing(&self, capsule: &str, account: &str) -> Result<()> {
        ensure!(capsule.len() <= 1024, "Device authorization too long");
        let grant: Grant = serde_json::from_slice(&B64.decode(capsule)?)?;
        grant.verify(account, &self.identity().public_key())?;
        grant.current()?;
        self.write(|db| {
            let forgotten: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM forgotten_device_grants WHERE nonce=?)",
                [&grant.nonce],
                |r| r.get(0),
            )?;
            ensure!(
                !forgotten,
                "This code was retired. Revoke the old link on the primary and request a new code"
            );
            grant.save(db)
        })
    }

    pub fn paired_devices(&self) -> Result<Vec<DeviceLink>> {
        let me = self.identity().public_key();
        let db = self.connection()?;
        let mut stmt = db.prepare("SELECT account,device,grant_code,revision,pending FROM device_links WHERE account=?1 OR device=?1 ORDER BY account,device")?;
        let mut rows = stmt.query([&me])?;
        let mut links = vec![];
        while let Some(row) = rows.next()? {
            let grant = grant_from(
                &row.get::<_, String>(2)?,
                &row.get::<_, String>(0)?,
                &row.get::<_, String>(1)?,
            )?;
            let pending = row
                .get::<_, Option<String>>(4)?
                .map(|raw| pending_post(&raw, &grant, row.get(3)?))
                .transpose()?;
            links.push(DeviceLink {
                account: grant.account,
                device: grant.device,
                expires_at: grant.expires_at,
                pending,
            });
        }
        Ok(links)
    }

    /// The relay retains only the latest request per grant. A higher signed
    /// revision replaces a pending proposal, never an approved public post.
    pub fn request_device_post(&self, account: &str, body: &str) -> Result<()> {
        validate_body(body)?;
        let device = self.identity().public_key();
        self.write(|db| {
            let (raw, revision): (String, i64) = db
                .query_row(
                    "SELECT grant_code,revision+1 FROM device_links WHERE account=? AND device=?",
                    params![account, device],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .context("Pair with that account first")?;
            let grant = grant_from(&raw, account, &device)?;
            grant.current()?;
            let channel = format!("device-post/{}", grant.signature);
            let message = Message::DevicePostV1(Proposal {
                account: account.into(),
                grant: grant.signature,
                revision,
                body: body.into(),
            });
            let envelope = queue(db, self.identity(), account, &channel, revision, message)?;
            db.execute(
                "UPDATE device_links SET revision=?,slot=? WHERE account=? AND device=?",
                params![revision, envelope.slot, account, device],
            )?;
            Ok(())
        })
    }

    pub fn revoke_device(&self, device: &str) -> Result<()> {
        self.remove_link(&self.identity().public_key(), device)
    }

    pub fn forget_primary(&self, account: &str) -> Result<()> {
        self.remove_link(account, &self.identity().public_key())
    }

    fn remove_link(&self, account: &str, device: &str) -> Result<()> {
        self.write(|db| {
            // Re-importing a forgotten grant would reset its local counter
            // while the relay still remembers the higher revision.
            if device == self.identity().public_key() {
                db.execute(
                    "INSERT OR IGNORE INTO forgotten_device_grants
                        SELECT json_extract(grant_code,'$.nonce') FROM device_links
                        WHERE account=? AND device=?",
                    params![account, device],
                )?;
            }
            db.execute(
                "DELETE FROM circle_outgoing WHERE slot IN
                    (SELECT slot FROM device_links WHERE account=? AND device=?)",
                params![account, device],
            )?;
            db.execute(
                "DELETE FROM device_links WHERE account=? AND device=?",
                params![account, device],
            )?;
            Ok(())
        })
    }

    pub fn dismiss_device_post(&self, device: &str, signature: &str) -> Result<()> {
        self.write(|db| {
            let dismissed = db.execute(
                "UPDATE device_links SET pending=NULL WHERE account=? AND device=?
                    AND json_extract(pending,'$.signature')=?",
                params![self.identity().public_key(), device, signature],
            )?;
            ensure!(dismissed == 1, "Request changed. Review again");
            Ok(())
        })
    }

    pub fn approve_device_post(&self, device: &str, signature: &str) -> Result<Document> {
        let account = self.identity().public_key();
        let name = self.name()?;
        self.write(|db| {
            // Compare the exact signature reviewed by the user under the same
            // lock as revocation, publication and consumption. Never sign UI text.
            let (raw, revision, pending): (String, i64, String) = db
                .query_row(
                    "SELECT grant_code,revision,pending FROM device_links
                    WHERE account=? AND device=? AND pending IS NOT NULL",
                    params![account, device],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .context("No pending post from this device")?;
            let grant = grant_from(&raw, &account, device)?;
            grant.current()?;
            let request = pending_post(&pending, &grant, revision)?;
            ensure!(
                request.signature == signature,
                "Request changed. Review again"
            );
            let post = Document::create(self.identity(), &name, request.body, None, None)?;
            Self::insert(db, &post)?;
            self.publish_local(db, &post)?;
            db.execute(
                "UPDATE device_links SET pending=NULL WHERE account=? AND device=?",
                params![account, device],
            )?;
            Ok(post)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_rechecks_the_reviewed_body_against_the_device_signature() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let primary = Store::open(&dir.path().join("primary"))?;
        let device = Store::open(&dir.path().join("device"))?;
        let account = primary.identity().public_key();
        let key = device.identity().public_key();
        device.finish_pairing(&primary.authorize_device(&key)?, &account)?;
        device.request_device_post(&account, "Reviewed text")?;
        let item = crate::circle_mail::MailItem {
            cursor: 1,
            envelope: device.pending_circle_mail()?.remove(0),
        };
        primary.receive_circle_mail(&item, "cursor")?;
        let pending = primary.paired_devices()?.remove(0).pending.unwrap();
        primary.connection()?.execute(
            "UPDATE device_links SET pending=json_set(pending,'$.message.body','Changed text')",
            [],
        )?;
        assert!(
            primary
                .approve_device_post(&key, &pending.signature)
                .is_err()
        );
        assert!(primary.feed(None, false, None)?.posts.is_empty());
        Ok(())
    }

    #[test]
    fn grants_require_current_root_authorization_and_an_exact_device() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let primary = Store::open(&dir.path().join("primary"))?;
        let device = Store::open(&dir.path().join("device"))?;
        let other = Store::open(&dir.path().join("other"))?;
        let account = primary.identity().public_key();
        assert!(primary.authorize_device(&account).is_err());
        assert!(primary.authorize_device(&"0".repeat(64)).is_err());
        let code = primary.authorize_device(&device.identity().public_key())?;
        assert!(other.finish_pairing(&code, &account).is_err());
        let mut grant: Grant = serde_json::from_slice(&B64.decode(&code)?)?;
        grant.expires_at += 1;
        let changed = B64.encode(serde_json::to_vec(&grant)?);
        assert!(device.finish_pairing(&changed, &account).is_err());
        grant.expires_at = now();
        grant.signature = primary.identity().sign(&grant.bytes()?);
        let expired = B64.encode(serde_json::to_vec(&grant)?);
        assert!(device.finish_pairing(&expired, &account).is_err());
        assert!(device.paired_devices()?.is_empty());
        device.finish_pairing(&code, &account)?;
        for body in [
            "",
            "<!-- mdt.audience -->",
            "x\u{202e}y",
            &"a".repeat(MAX_BODY + 1),
        ] {
            assert!(device.request_device_post(&account, body).is_err());
        }
        assert!(device.pending_circle_mail()?.is_empty());
        device.request_device_post(&account, "Sent before unlink")?;
        device.forget_primary(&account)?;
        drop(device);
        let path = dir.path().join("device");
        std::fs::remove_file(path.join("mdt.sqlite"))?;
        let device = Store::open(&path)?;
        assert!(device.finish_pairing(&code, &account).is_err());
        assert!(device.paired_devices()?.is_empty());
        primary.revoke_device(&device.identity().public_key())?;
        device.finish_pairing(
            &primary.authorize_device(&device.identity().public_key())?,
            &account,
        )?;
        Ok(())
    }
}
