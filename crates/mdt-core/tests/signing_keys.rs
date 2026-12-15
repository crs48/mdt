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
fn legacy_ed25519_seed_is_never_migrated_or_replaced() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let vault = Arc::new(TestVault::default());
    let key = root.join("author.key");
    fs::write(&key, [17; 32])?;
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    assert!(Store::open(root).is_err());
    assert_eq!(fs::read(key)?, [17; 32]);
    assert!(vault.entries.lock().unwrap().is_empty());
    assert!(!root.join("author.keychain").exists());
    Ok(())
}

#[test]
fn classical_keychain_reference_is_preserved_without_reusing_the_seed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let vault = Arc::new(TestVault::default());
    let key = "12".repeat(16);
    let marker = root.join("author.keychain");
    let record = serde_json::json!({
        "version": 1, "paired": false, "bootstrap": null,
        "active": {"author": "ab".repeat(32), "id": key}
    });
    let bytes = serde_json::to_vec(&record)?;
    fs::write(&marker, &bytes)?;
    vault
        .entries
        .lock()
        .unwrap()
        .insert(key.clone(), vec![8; 32]);
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    assert_eq!(fs::read(marker)?, bytes);
    let entries = vault.entries.lock().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[&key], [8; 32]);
    Ok(())
}

#[test]
fn file_master_survives_failed_confirmation_and_migrates_on_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let legacy = root.join("author.key");
    let vault = Arc::new(TestVault::default());
    fs::write(&legacy, [b"MDK1".as_slice(), &[17; 32]].concat())?;
    let author = Identity::from_seed([17; 32]).public_key();
    vault.refuse_reads.store(true, Ordering::Relaxed);
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    assert_eq!(fs::read(&legacy)?, [b"MDK1".as_slice(), &[17; 32]].concat());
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
    fs::write(&legacy, [b"MDK1".as_slice(), &[17; 32]].concat())?;
    assert_eq!(
        Store::open_with_keychain(root, vault.clone())?
            .identity()
            .public_key(),
        author
    );
    check_protected(root);
    fs::write(&legacy, [b"MDK1".as_slice(), &[18; 32]].concat())?;
    assert!(Store::open_with_keychain(root, vault.clone()).is_err());
    assert_eq!(fs::read(&legacy)?, [b"MDK1".as_slice(), &[18; 32]].concat());
    Ok(())
}

#[test]
fn migrates_bootstrap_and_linked_seeds_without_switching_accounts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(
        root.join("author.key"),
        [b"MDK1".as_slice(), &[21; 32]].concat(),
    )?;
    fs::write(
        root.join("linked-author.key"),
        [b"MDK1".as_slice(), &[22; 32]].concat(),
    )?;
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
fn pairing_never_exports_or_replaces_a_seed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("device");
    let vault = Arc::new(TestVault::default());
    let device = Store::open_with_keychain(&root, vault.clone())?;
    let primary = Store::open_with_keychain(&dir.path().join("primary"), vault.clone())?;
    let key = device.identity().public_key();
    let account = primary.identity().public_key();
    let marker = fs::read(root.join("author.keychain"))?;
    let credentials = vault.entries.lock().unwrap().clone();
    vault.refuse_writes.store(true, Ordering::Relaxed);
    let capsule = primary.authorize_device(&key)?;
    assert!(primary.authorize_device(&key).is_err());
    assert!(primary.finish_pairing(&capsule, &account).is_err());
    assert!(device.finish_pairing(&capsule, &key).is_err());
    device.finish_pairing(&capsule, &account)?;
    assert!(device.finish_pairing(&capsule, &account).is_err());
    drop(device);
    let paired = Store::open_with_keychain(&root, vault.clone())?;
    assert_eq!(paired.identity().public_key(), key);
    assert_eq!(paired.paired_devices()?[0].account, account);
    assert_eq!(*vault.entries.lock().unwrap(), credentials);
    assert_eq!(fs::read(root.join("author.keychain"))?, marker);
    check_protected(&root);
    Ok(())
}

#[test]
fn device_approval_is_bound_to_one_review_and_one_generation() -> Result<()> {
    use mdt_core::circle_mail::MailItem;
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("primary");
    let primary = Store::open(&root)?;
    let account = primary.identity().public_key();
    let device = Store::open(&dir.path().join("device"))?;
    let key = device.identity().public_key();
    device.finish_pairing(&primary.authorize_device(&key)?, &account)?;
    let send = |cursor, body| -> Result<MailItem> {
        device.request_device_post(&account, body)?;
        let envelope = device.pending_circle_mail()?.remove(0);
        device.sent_circle_mail(&envelope)?;
        Ok(MailItem { cursor, envelope })
    };
    let first = send(1, "first")?;
    let second = send(2, "second")?;
    primary.receive_circle_mail(&first, "cursor")?;
    let old = primary.paired_devices()?.remove(0).pending.unwrap();
    primary.receive_circle_mail(&second, "cursor")?;
    assert!(primary.approve_device_post(&key, &old.signature).is_err());
    assert!(primary.dismiss_device_post(&key, &old.signature).is_err());
    assert!(primary.feed(None, false, None)?.posts.is_empty());
    let current = primary.paired_devices()?.remove(0).pending.unwrap();
    let post = primary.approve_device_post(&key, &current.signature)?;
    assert_eq!(post.body, "second");
    assert_eq!(post.metadata.author, account);
    assert!(
        primary
            .approve_device_post(&key, &current.signature)
            .is_err()
    );
    primary.receive_circle_mail(&second, "cursor")?;
    assert!(primary.paired_devices()?[0].pending.is_none());
    let late = send(3, "waiting for review")?;
    primary.receive_circle_mail(&late, "cursor")?;
    let pending = primary.paired_devices()?.remove(0).pending.unwrap();
    primary.revoke_device(&key)?;
    drop(primary);
    fs::remove_file(root.join("mdt.sqlite"))?;
    let primary = Store::open(&root)?;
    assert!(primary.paired_devices()?.is_empty());
    assert!(
        primary
            .approve_device_post(&key, &pending.signature)
            .is_err()
    );
    assert_eq!(primary.feed(None, false, None)?.posts, vec![post]);
    let new_code = primary.authorize_device(&key)?;
    primary.receive_circle_mail(&late, "cursor")?;
    assert!(primary.paired_devices()?[0].pending.is_none());
    device.request_device_post(&account, "unsent")?;
    device.forget_primary(&account)?;
    assert!(device.pending_circle_mail()?.is_empty());
    device.finish_pairing(&new_code, &account)?;
    primary.receive_circle_mail(&send(4, "new link")?, "cursor")?;
    let pending = primary.paired_devices()?.remove(0).pending.unwrap();
    primary.dismiss_device_post(&key, &pending.signature)?;
    assert!(
        primary
            .approve_device_post(&key, &pending.signature)
            .is_err()
    );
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

#[test]
fn membership_reopens_with_the_same_keychain_credential() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let vault = Arc::new(TestVault::default());
    let founder = Store::open_with_keychain(dir.path(), vault.clone())?;
    founder.community_found()?;
    let root = founder.identity().public_key();
    assert_eq!(root, founder.community_status()?.root);
    let recipient = Identity::generate().public_key();
    let invitation = founder.community_invite(&recipient)?;
    drop(founder);
    let reopened = Store::open_with_keychain(dir.path(), vault.clone())?;
    assert_eq!(root, reopened.community_status()?.root);
    assert_eq!(reopened.community_invite(&recipient)?, invitation);
    assert_eq!(vault.entries.lock().unwrap().len(), 1);
    check_protected(dir.path());
    Ok(())
}
