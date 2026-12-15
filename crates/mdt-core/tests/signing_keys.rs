//! No platform keychain is opened. Every test uses synthetic seeds.
use anyhow::{Context, Result, ensure};
use mdt_core::{Identity, Store, identity::SigningKeyStore};
use std::{
    collections::HashMap,
    fs,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Default)]
struct TestVault {
    entries: Mutex<HashMap<String, Vec<u8>>>,
    refuse_writes: AtomicBool,
    refuse_reads: AtomicBool,
}

impl SigningKeyStore for TestVault {
    fn write(&self, id: &str, seed: &[u8; 32]) -> Result<()> {
        ensure!(!self.refuse_writes.load(Ordering::Relaxed), "locked");
        let mut entries = self.entries.lock().unwrap();
        ensure!(!entries.contains_key(id), "credential reused");
        entries.insert(id.into(), seed.to_vec());
        Ok(())
    }

    fn read(&self, id: &str) -> Result<Vec<u8>> {
        ensure!(!self.refuse_reads.load(Ordering::Relaxed), "locked");
        self.entries
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .context("missing")
    }
}

fn check_protected(root: &Path) {
    assert!(root.join("author.keychain").is_file());
    assert!(!root.join("author.key").exists());
    assert!(!root.join("linked-author.key").exists());
}

#[test]
fn fresh_profile_never_falls_back_or_replaces_a_missing_credential() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let vault = Arc::new(TestVault::default());
    vault.refuse_writes.store(true, Ordering::Relaxed);
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    assert!(!root.join("author.keychain").exists());
    assert!(!root.join("author.key").exists());

    vault.refuse_writes.store(false, Ordering::Relaxed);
    let author = Store::open_with_keychain(root, vault.clone())?
        .identity()
        .public_key();
    check_protected(root);
    let marker = fs::read(root.join("author.keychain"))?;
    let entries = std::mem::take(&mut *vault.entries.lock().unwrap());
    assert_eq!(entries.len(), 1);
    let (id, seed) = entries.iter().next().unwrap();
    assert!(!marker.windows(32).any(|chunk| chunk == seed));
    assert!(!String::from_utf8_lossy(&marker).contains(&hex::encode(seed)));
    assert!(Store::open(root).is_err());
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());

    vault
        .entries
        .lock()
        .unwrap()
        .insert(id.clone(), vec![42; 32]);
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    assert_eq!(fs::read(root.join("author.keychain"))?, marker);
    check_protected(root);

    *vault.entries.lock().unwrap() = entries;
    assert_eq!(
        Store::open_with_keychain(root, vault.clone())?
            .identity()
            .public_key(),
        author
    );
    fs::remove_file(root.join("author.keychain"))?;
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    assert_eq!(vault.entries.lock().unwrap().len(), 1);
    Ok(())
}

#[test]
fn legacy_seed_survives_failed_confirmation_and_migrates_on_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let legacy = root.join("author.key");
    let vault = Arc::new(TestVault::default());
    fs::write(&legacy, [17; 32])?;
    let author = Identity::from_seed([17; 32]).public_key();
    vault.refuse_reads.store(true, Ordering::Relaxed);
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    assert_eq!(fs::read(&legacy)?, [17; 32]);
    assert!(!root.join("author.keychain").exists());

    vault.refuse_reads.store(false, Ordering::Relaxed);
    assert_eq!(
        Store::open_with_keychain(root, vault.clone())?
            .identity()
            .public_key(),
        author
    );
    check_protected(root);
    // Simulate interruption after installing the marker but before unlinking.
    fs::write(&legacy, [17; 32])?;
    assert_eq!(
        Store::open_with_keychain(root, vault.clone())?
            .identity()
            .public_key(),
        author
    );
    check_protected(root);
    fs::write(&legacy, [18; 32])?;
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    assert_eq!(fs::read(&legacy)?, [18; 32]);
    Ok(())
}

#[test]
fn migrates_bootstrap_and_linked_seeds_without_switching_accounts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(root.join("author.key"), [21; 32])?;
    fs::write(root.join("linked-author.key"), [22; 32])?;
    let vault = Arc::new(TestVault::default());
    let account = Identity::from_seed([22; 32]).public_key();
    for _ in 0..2 {
        let store = Store::open_with_keychain(root, vault.clone())?;
        assert_eq!(store.identity().public_key(), account);
        assert!(store.save_circle(None, "friends").is_err());
        check_protected(root);
    }
    let mut entries = vault.entries.lock().unwrap();
    assert_eq!(entries.len(), 2);
    entries.retain(|_, seed| seed == &[21; 32]);
    drop(entries);
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    Ok(())
}

#[test]
fn pairing_requires_confirmed_storage_and_reopen() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let vault = Arc::new(TestVault::default());
    let device = Store::open_with_keychain(root, vault.clone())?;
    let primary = Identity::from_seed([12; 32]);
    let account = primary.public_key();
    let capsule = primary.pair_capsule(&device.identity().public_key())?;
    let marker = fs::read(root.join("author.keychain"))?;

    vault.refuse_writes.store(true, Ordering::Relaxed);
    assert!(device.finish_pairing(&capsule, &account).is_err());
    assert_eq!(fs::read(root.join("author.keychain"))?, marker);
    vault.refuse_writes.store(false, Ordering::Relaxed);
    device.finish_pairing(&capsule, &account)?;
    assert!(device.finish_pairing(&capsule, &account).is_err());
    drop(device);

    let paired = Store::open_with_keychain(root, vault.clone())?;
    assert_eq!(paired.identity().public_key(), account);
    assert!(paired.save_circle(None, "friends").is_err());
    assert_eq!(vault.entries.lock().unwrap().len(), 2);
    check_protected(root);
    Ok(())
}

#[cfg(unix)]
#[test]
fn symlinked_seed_is_never_migrated() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let vault = Arc::new(TestVault::default());
    fs::write(root.join("unrelated"), [9; 32])?;
    std::os::unix::fs::symlink(root.join("unrelated"), root.join("author.key"))?;
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    assert!(vault.entries.lock().unwrap().is_empty());
    Ok(())
}
