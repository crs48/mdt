//! Signing keys are managed under the profile lock. The credential provider
//! belongs to the host so tests and the lab never have to open a real keychain.
use super::Identity;
use crate::library::{atomic_write, read_bounded, sync_directory};
use anyhow::{Context, Result, ensure};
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
                    Identity::from_master(&old).public_key() == saved.public_key(),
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
    Ok(Identity::from_master(seed))
}

impl KeyRef {
    fn create(store: &dyn SigningKeyStore, master: &[u8; 32]) -> Result<Self> {
        let key = Self {
            id: hex::encode(rand::random::<[u8; 16]>()),
            author: Identity::from_master(master).public_key(),
        };
        store.write(&key.id, master)?;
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

pub(super) fn legacy(path: &Path) -> Result<Option<Zeroizing<[u8; 32]>>> {
    if !file_exists(path)? {
        return Ok(None);
    }
    let bytes = Zeroizing::new(read_bounded(path, 36)?);
    ensure!(
        bytes.len() != 32,
        "Legacy Ed25519 profile. Use a fresh profile for hybrid identities."
    );
    ensure!(
        bytes.len() == 36 && bytes.starts_with(super::MAGIC),
        "Invalid signing key; refusing to replace it"
    );
    Ok(Some(Zeroizing::new(bytes[4..].try_into()?)))
}

pub(super) fn save_master(path: &Path, master: &[u8; 32]) -> Result<()> {
    let mut bytes = Zeroizing::new([0; 36]);
    bytes[..4].copy_from_slice(super::MAGIC);
    bytes[4..].copy_from_slice(master);
    atomic_write(path, &*bytes, false)
}

pub(crate) struct ProfileKeys {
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
                record.version != 1,
                "Legacy Ed25519 profile. Use a fresh profile for hybrid identities."
            );
            ensure!(
                record.version == 2 && (record.paired || record.bootstrap.is_none()),
                "Unsupported signing key record"
            );
            let identity = record.active.load(store.as_ref())?;
            record.remove_legacy(root, store.as_ref())?;
            return Ok((
                Self {
                    paired: record.paired,
                },
                identity,
            ));
        }
        let primary = legacy(&root.join(PRIMARY))?;
        let linked = legacy(&root.join(LINKED))?;
        // An existing index without its identity suggests a damaged profile.
        // Importing just library/ and .mdt/ into a fresh directory is supported.
        ensure!(
            primary.is_some() || linked.is_some() || !root.join("mdt.sqlite").try_exists()?,
            "Missing signing key. Restore this profile's key files and credentials"
        );

        let paired = linked.is_some();
        let fresh = !paired && primary.is_none();
        let Some(store) = keychain else {
            let master = linked.or(primary).unwrap_or_else(Identity::fresh);
            let identity = Identity::from_master(&master);
            if fresh {
                save_master(&root.join(PRIMARY), &master)?;
            }
            return Ok((Self { paired }, identity));
        };

        let bootstrap = primary
            .as_ref()
            .filter(|_| paired)
            .map(|key| KeyRef::create(store.as_ref(), key))
            .transpose()?;
        let master = linked.or(primary).unwrap_or_else(Identity::fresh);
        let identity = Identity::from_master(&master);
        let active = KeyRef::create(store.as_ref(), &master)?;
        let record = Record {
            version: 2,
            active,
            paired,
            bootstrap,
        };
        record.save(root, false)?;
        record.remove_legacy(root, store.as_ref())?;
        Ok((Self { paired }, identity))
    }

    pub(crate) fn uses_legacy_link(&self) -> bool {
        self.paired
    }
}
