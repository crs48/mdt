//! Each entry is an ordered page of references, even for empty responses. The
//! actual text lives only in self-contained MDT files shared across queries.
use super::{CommandResult, LIMIT, MAX_CURSOR_BYTES, Page, file, valid_id};
use anyhow::{Result, ensure};
use mdt_core::{
    Identity,
    identity::private_directory,
    library::{checked_path, read_bounded, write_private_json},
    now,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    future::Future,
    path::{Path, PathBuf},
};
use tokio::sync::{Mutex, Semaphore};

const ROOT: &str = ".mdt/private/community-archive";
const INDEX: &str = "pages.json";
const MAX_INDEX: usize = 8 * 1024 * 1024;
const LIFETIME: u64 = 24 * 60 * 60;
const MAX_PAGES: usize = 200;

// Each app owns one profile. Serialize read-throughs and clear operations so a
// concurrent duplicate hits the first write, and clear cannot race a late write.
static ACCESS: Mutex<()> = Mutex::const_new(());
static IN_FLIGHT: Semaphore = Semaphore::const_new(2);

#[derive(Serialize)]
pub(crate) struct ResultPage {
    #[serde(flatten)]
    page: Page,
    cache: &'static str,
    fetched_at: u64,
}

#[derive(Clone)]
pub(super) struct Key {
    query: String,
    page: String,
    first: bool,
}

impl Key {
    pub(super) fn new(query: &str, cursor: Option<&str>) -> Self {
        // Avoid retaining the raw search string. The changing "until" value of
        // an initial recent page is deliberately absent from this key.
        let query = query.trim();
        let query = if let Some(rest) = query.strip_prefix('@') {
            let (user, text) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            format!("@{} {}", user.to_ascii_lowercase(), text.trim())
        } else {
            query.to_owned()
        };
        let query = format!("{:x}", Sha256::digest(query));
        let page = Sha256::new()
            .chain_update(query.as_bytes())
            .chain_update(cursor.unwrap_or_default());
        Self {
            query,
            page: format!("{:x}", page.finalize()),
            first: cursor.is_none(),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    pages: BTreeMap<String, Entry>,
    posts: BTreeMap<String, file::Record>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    query: String,
    fetched_at: u64,
    ids: Vec<String>,
    next: Option<String>,
}

fn directory(root: &Path) -> Result<PathBuf> {
    let path = checked_path(root, Path::new(ROOT))?;
    private_directory(&path)?;
    Ok(path)
}

impl Index {
    fn open(dir: &Path) -> Result<Self> {
        let path = checked_path(dir, Path::new(INDEX))?;
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        let index: Self = serde_json::from_slice(&read_bounded(&path, MAX_INDEX)?)?;
        ensure!(index.pages.len() <= MAX_PAGES && index.posts.len() <= MAX_PAGES * LIMIT);
        Ok(index)
    }

    fn persist(&mut self, dir: &Path) -> Result<()> {
        let keep: HashSet<_> = self.pages.values().flat_map(|p| p.ids.iter()).collect();
        self.posts.retain(|id, _| keep.contains(id));
        write_private_json(dir, Path::new(INDEX), self, MAX_INDEX)?;
        // Include orphaned cache files from interrupted writes. Never remove
        // unrelated entries or descend into a linked directory.
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".mdt"))
                && valid_id(id)
                && !self.posts.contains_key(id)
                && entry.file_type()?.is_file()
            {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }

    fn lookup(dir: &Path, key: &Key, time: u64) -> Result<Option<ResultPage>> {
        let mut index = Self::open(dir)?;
        let count = index.pages.len();
        index
            .pages
            .retain(|_, item| item.fetched_at <= time && time - item.fetched_at < LIFETIME);
        if index.pages.len() != count {
            index.persist(dir)?;
        }
        let Some(item) = index.pages.get(&key.page) else {
            return Ok(None);
        };
        ensure!(item.query == key.query && item.ids.len() <= LIMIT);
        ensure!(
            item.next
                .as_ref()
                .is_none_or(|s| s.len() <= MAX_CURSOR_BYTES)
        );
        let mut posts = Vec::with_capacity(item.ids.len());
        for id in &item.ids {
            let Some(record) = index.posts.get(id) else {
                return Ok(None);
            };
            ensure!(id == &record.id);
            posts.push(file::load(dir, record)?);
        }
        Ok(Some(ResultPage {
            page: Page {
                posts,
                next: item.next.clone(),
            },
            cache: "hit",
            fetched_at: item.fetched_at,
        }))
    }

    fn store(dir: &Path, key: Key, page: &Page, time: u64) -> Result<()> {
        // A broken manifest can be rebuilt from a fresh response. Paths are
        // checked again on every write, including in this recovery path.
        let mut index = Self::open(dir).unwrap_or_default();
        index.pages.retain(|_, item| {
            item.fetched_at <= time
                && time - item.fetched_at < LIFETIME
                && !(key.first && item.query == key.query)
        });
        index.pages.remove(&key.page);
        if index.pages.len() >= MAX_PAGES
            && let Some((old, _)) = index.pages.iter().min_by_key(|(_, p)| p.fetched_at)
        {
            index.pages.remove(&old.clone());
        }
        let mut ids = Vec::with_capacity(page.posts.len());
        // A disposable key attests only to this cache copy. It is never the
        // reader's identity, and does not authenticate the original X writer.
        let signer = Identity::generate();
        for post in &page.posts {
            let id = post["metadata"]["source"]["post_id"]
                .as_str()
                .unwrap_or_default();
            ensure!(valid_id(id));
            let unchanged = index.posts.get(id).is_some_and(|record| {
                record.id == id && file::load(dir, record).is_ok_and(|old| old == *post)
            });
            if !unchanged {
                let record = file::save(dir, &signer, post)?;
                index.posts.insert(record.id.clone(), record);
            }
            ids.push(id.to_owned());
        }
        index.pages.insert(
            key.page,
            Entry {
                query: key.query,
                fetched_at: time,
                next: page.next.clone(),
                ids,
            },
        );
        index.persist(dir)
    }
}

pub(super) async fn read(
    root: PathBuf,
    key: Key,
    refresh: bool,
    fetch: impl Future<Output = CommandResult<Page>>,
) -> CommandResult<ResultPage> {
    let _permit = IN_FLIGHT
        .try_acquire()
        .map_err(|_| "Wait for a Community Archive request to finish.")?;
    let _lock = ACCESS.lock().await;
    if !refresh {
        let root = root.clone();
        let key = key.clone();
        let hit =
            tokio::task::spawn_blocking(move || Index::lookup(&directory(&root)?, &key, now()))
                .await;
        if let Ok(Ok(Some(result))) = hit {
            return Ok(result);
        }
    }
    let page = fetch.await?;
    let fetched_at = now();
    tokio::task::spawn_blocking(move || {
        let stored = directory(&root).and_then(|dir| Index::store(&dir, key, &page, fetched_at));
        ResultPage {
            page,
            fetched_at,
            cache: if stored.is_ok() {
                "stored"
            } else {
                "unavailable"
            },
        }
    })
    .await
    .map_err(|_| "Could not finish the Community Archive request.".into())
}

pub(super) async fn clear(root: PathBuf) -> CommandResult<()> {
    let _lock = ACCESS.lock().await;
    super::super::blocking(move || {
        let dir = directory(&root)?;
        Index::default().persist(&dir)?;
        fs::remove_file(dir.join(INDEX))?;
        Ok(())
    })
    .await
    .map_err(|_| "Could not clear the Community Archive cache.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::community_archive::Tweet;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn sample(id: &str) -> Page {
        let post = Tweet {
            tweet_id: id.into(),
            account_id: "928".into(),
            username: Some("person".into()),
            account_display_name: Some("Name".into()),
            created_at: "2026-02-04T20:00:00Z".into(),
            full_text: "A test body!".into(),
            reply_to_tweet_id: None,
        }
        .into_post()
        .unwrap();
        Page {
            posts: vec![post],
            next: Some("next".into()),
        }
    }

    #[tokio::test]
    async fn duplicate_reads_reuse_files_refresh_invalidates_pages_and_clear_is_local() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_owned();
        let counter = AtomicUsize::new(0);
        let fetch = || async {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(sample("10"))
        };
        let key = Key::new("@sample words", None);
        let again = Key::new(" @Sample   words  ", None);
        let (a, b) = tokio::join!(
            read(root.clone(), key.clone(), false, fetch()),
            read(root.clone(), again.clone(), false, fetch())
        );
        let (a, b) = (a.unwrap(), b.unwrap());
        assert_eq!(counter.load(Ordering::SeqCst), 1);
        assert_eq!((a.cache, b.cache), ("stored", "hit"));
        assert_eq!(a.page.posts, b.page.posts);
        assert_eq!(a.fetched_at, b.fetched_at);
        assert_eq!(b.page.next.as_deref(), Some("next"));
        let next = Key::new("@sample words", Some("next"));
        let c = read(root.clone(), next.clone(), false, fetch())
            .await
            .unwrap();
        assert_eq!(c.cache, "stored");
        assert_eq!(
            read(root.clone(), next.clone(), false, fetch())
                .await
                .unwrap()
                .cache,
            "hit"
        );
        let dir = directory(&root).unwrap();
        let index = Index::open(&dir).unwrap();
        assert_eq!((index.posts.len(), index.pages.len()), (1, 2));
        let raw = fs::read_to_string(dir.join(INDEX)).unwrap();
        assert!(!raw.contains("@sample") && !raw.contains("A test body!"));
        let file = dir.join("10.mdt");
        assert!(file.exists());
        assert_eq!(counter.load(Ordering::SeqCst), 2);

        assert!(
            read(root.clone(), key.clone(), true, async {
                Err("offline".into())
            })
            .await
            .is_err()
        );
        assert_eq!(
            read(root.clone(), again, false, fetch())
                .await
                .unwrap()
                .cache,
            "hit"
        );
        assert_eq!(counter.load(Ordering::SeqCst), 2);
        let refreshed = read(root.clone(), key.clone(), true, async { Ok(sample("22")) })
            .await
            .unwrap();
        assert_eq!(refreshed.cache, "stored");
        assert!(!file.exists());
        assert!(Index::lookup(&dir, &next, now()).unwrap().is_none());
        let changed = dir.join("22.mdt");
        fs::write(&changed, "broken").unwrap();
        assert_eq!(
            read(root.clone(), key, false, fetch()).await.unwrap().cache,
            "stored"
        );
        assert_eq!(counter.load(Ordering::SeqCst), 3);
        fs::write(dir.join("keep.txt"), "untouched").unwrap();
        clear(root).await.unwrap();
        assert!(!dir.join(INDEX).exists() && !file.exists() && !changed.exists());
        assert!(dir.join("keep.txt").exists());
    }

    #[test]
    #[ignore = "Requires an existing recent page in MDT_DISCOVER_TEST_PROFILE"]
    fn verify_pilot_cache_offline() -> Result<()> {
        let root = PathBuf::from(
            std::env::var_os("MDT_DISCOVER_TEST_PROFILE").expect("Set MDT_DISCOVER_TEST_PROFILE"),
        );
        let dir = checked_path(&root, Path::new(ROOT))?;
        let index = Index::open(&dir)?;
        let key = Key::new("", None);
        let recent = index.pages.get(&key.page).expect("Missing recent page");
        // Read only. Do not call lookup, which prunes expired pages.
        ensure!(!recent.ids.is_empty());
        for id in &recent.ids {
            let record = &index.posts[id];
            ensure!(&record.id == id);
            let post = file::load(&dir, record)?;
            ensure!(post["id"] == format!("ca:{id}"));
        }
        println!("Verified {} recent MDT files offline.", recent.ids.len());
        Ok(())
    }

    #[test]
    fn expiry_is_from_fetch_and_cache_is_private_per_profile() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let other = tempfile::tempdir()?;
        let a = directory(tmp.path())?;
        let b = directory(other.path())?;
        let key = Key::new("", None);
        Index::store(&a, key.clone(), &sample("1"), 100)?;
        assert!(Index::lookup(&b, &key, 101)?.is_none());
        assert!(Index::lookup(&a, &Key::new("phrase", None), 101)?.is_none());
        assert!(Index::lookup(&a, &key, 100 + LIFETIME - 1)?.is_some());
        assert!(Index::lookup(&a, &key, 100 + LIFETIME)?.is_none());
        assert!(!a.join("1.mdt").exists());
        Ok(())
    }

    #[test]
    fn an_empty_page_with_a_continuation_is_a_hit() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = directory(tmp.path())?;
        let key = Key::new("something", None);
        Index::store(
            &dir,
            key.clone(),
            &Page {
                posts: vec![],
                next: Some("continue".into()),
            },
            5,
        )?;
        let loaded = Index::lookup(&dir, &key, 6)?.unwrap();
        assert!(loaded.page.posts.is_empty());
        assert_eq!(loaded.page.next.as_deref(), Some("continue"));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn cache_refuses_symlinks_in_profile() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let other = tempfile::tempdir()?;
        std::os::unix::fs::symlink(other.path(), tmp.path().join(".mdt"))?;
        assert!(directory(tmp.path()).is_err());
        assert_eq!(fs::read_dir(other.path())?.count(), 0);
        Ok(())
    }
}
