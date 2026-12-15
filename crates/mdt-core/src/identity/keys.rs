//! Signing keys are managed under the profile lock. The credential provider
//! belongs to the host so tests and the lab never have to open a real keychain.
use super::Identity;
use crate::library::{atomic_write, read_bounded, sync_directory};
use anyhow::{Context, Result, ensure};
use ed25519_dalek::SigningKey;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, sync::Arc};
use zeroize::Zeroizing;

const RECORD: &str = "author.keychain";
const PRIMARY: &str = "author.key";
const LINKED: &str = "linked-author.key";

pub trait SigningKeyStore: Send + Sync {
    fn write(&self, id: &str, seed: &[u8; 32]) -> Result<()>;
    fn read(&self, id: &str) -> Result<Vec<u8>>;
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyRef {
    id: String,
    author: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u8,
    active: KeyRef,
    paired: bool,
    // Retain the original device credential when linking an account.
    bootstrap: Option<KeyRef>,
}

impl Record {
    fn save(&self, root: &Path, replace: bool) -> Result<()> {
        atomic_write(&root.join(RECORD), &serde_json::to_vec(self)?, replace)
    }

    fn remove_legacy(&self, root: &Path, store: &dyn SigningKeyStore) -> Result<()> {
        // Resume cleanup after an interrupted migration. Remove a legacy seed only
        // if the OS credential can still produce its original public key.
        for (name, key) in [
            (
                PRIMARY,
                if self.paired {
                    self.bootstrap.as_ref()
                } else {
                    Some(&self.active)
                },
            ),
            (LINKED, self.paired.then_some(&self.active)),
        ] {
            let path = root.join(name);
            if let Some(old) = legacy(&path)? {
                let saved = key.context("Unexpected legacy signing key")?.load(store)?;
                ensure!(
                    old.public_key() == saved.public_key(),
                    "Conflicting signing keys. Verify profile backups"
                );
                fs::remove_file(&path)?;
                sync_directory(root)?;
            }
        }
        Ok(())
    }
}

fn from_secret(bytes: Vec<u8>) -> Result<Identity> {
    let bytes = Zeroizing::new(bytes);
    let seed = bytes.as_slice().try_into().context("Invalid signing key")?;
    Ok(Identity(SigningKey::from_bytes(seed)))
}

impl KeyRef {
    fn create(store: &dyn SigningKeyStore, identity: &Identity) -> Result<Self> {
        let key = Self {
            id: hex::encode(rand::random::<[u8; 16]>()),
            author: identity.public_key(),
        };
        store.write(&key.id, identity.0.as_bytes())?;
        key.load(store)
            .context("Could not confirm saved signing key")?;
        Ok(key)
    }

    fn load(&self, store: &dyn SigningKeyStore) -> Result<Identity> {
        ensure!(
            crate::document::valid_id(&self.author)
                && self.id.len() == 32
                && self.id.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid signing key reference"
        );
        let identity = from_secret(store.read(&self.id)?)?;
        ensure!(
            identity.public_key() == self.author,
            "The OS signing key does not match this profile"
        );
        Ok(identity)
    }
}

fn file_exists(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) => {
            ensure!(meta.is_file(), "Expected a regular signing key file");
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn legacy(path: &Path) -> Result<Option<Identity>> {
    file_exists(path)?
        .then(|| from_secret(read_bounded(path, 32)?))
        .transpose()
}

pub(crate) struct ProfileKeys {
    keychain: Option<(Arc<dyn SigningKeyStore>, KeyRef)>,
    paired: bool,
}

impl ProfileKeys {
    pub(crate) fn open(
        root: &Path,
        keychain: Option<Arc<dyn SigningKeyStore>>,
    ) -> Result<(Self, Identity)> {
        let path = root.join(RECORD);
        if file_exists(&path)? {
            let store = keychain.context("This profile requires the OS credential store")?;
            let record: Record = serde_json::from_slice(&read_bounded(&path, 1024)?)?;
            ensure!(
                record.version == 1 && (record.paired || record.bootstrap.is_none()),
                "Unsupported signing key record"
            );
            let identity = record.active.load(store.as_ref())?;
            record.remove_legacy(root, store.as_ref())?;
            return Ok((
                Self {
                    keychain: Some((store, record.active)),
                    paired: record.paired,
                },
                identity,
            ));
        }
        let primary = legacy(&root.join(PRIMARY))?;
        let linked = legacy(&root.join(LINKED))?;
        // Never silently change the author of a profile whose keys were lost.
        ensure!(
            primary.is_some()
                || linked.is_some()
                || (!root.join("mdt.sqlite").try_exists()?
                    && !root.join(".mdt/state/journal/ready.json").try_exists()?),
            "Missing signing key. Restore this profile's key files or pair a fresh profile"
        );

        let paired = linked.is_some();
        let fresh = !paired && primary.is_none();
        let Some(store) = keychain else {
            let identity = linked.or(primary).unwrap_or_else(Identity::generate);
            if fresh {
                atomic_write(&root.join(PRIMARY), identity.0.as_bytes(), false)?;
            }
            return Ok((
                Self {
                    keychain: None,
                    paired,
                },
                identity,
            ));
        };

        let bootstrap = primary
            .as_ref()
            .filter(|_| paired)
            .map(|key| KeyRef::create(store.as_ref(), key))
            .transpose()?;
        let identity = linked.or(primary).unwrap_or_else(Identity::generate);
        let active = KeyRef::create(store.as_ref(), &identity)?;
        let record = Record {
            version: 1,
            active,
            paired,
            bootstrap,
        };
        record.save(root, false)?;
        record.remove_legacy(root, store.as_ref())?;
        Ok((
            Self {
                keychain: Some((store, record.active)),
                paired,
            },
            identity,
        ))
    }

    pub(crate) fn is_paired(&self) -> bool {
        self.paired
    }

    pub(crate) fn pair(&self, root: &Path, identity: &Identity) -> Result<()> {
        if let Some((store, device)) = &self.keychain {
            let record = Record {
                version: 1,
                active: KeyRef::create(store.as_ref(), identity)?,
                paired: true,
                bootstrap: Some(device.clone()),
            };
            record.save(root, true)
        } else {
            atomic_write(&root.join(LINKED), identity.0.as_bytes(), false)
        }
    }
}
