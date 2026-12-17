//! Discover previews are reads. They never join a peer, announce, fetch media,
//! or put a search hit into the public replication log.
use super::{AppState, CommandResult, blocking};
use anyhow::{Context, Result, ensure};
use mdt_core::{
    FeedCursor, FeedPage, Store,
    catalog::{Catalog, Query},
    document::{MAX_FILE, valid_id},
};
use mdt_tracker::{client::Client, local::Discovery, protocol::SearchPage};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Duration};
use tauri::State;

fn query(text: String, cursor: Option<FeedCursor>) -> Result<Query> {
    ensure!(text.len() <= 512, "Search is limited to 512 bytes");
    ensure!(
        cursor.as_ref().is_none_or(|c| valid_id(&c.id)),
        "Invalid search cursor"
    );
    Ok(Query {
        text,
        cursor,
        author: None,
        limit: Some(50),
    })
}

#[tauri::command]
pub(super) async fn discover_local(
    state: State<'_, AppState>,
    text: String,
    cursor: Option<FeedCursor>,
    archive: bool,
) -> CommandResult<FeedPage> {
    let store = state.store.clone();
    blocking(move || local_page(&store, query(text, cursor)?, archive)).await
}

fn local_page(store: &Store, mut query: Query, archive: bool) -> Result<FeedPage> {
    let catalog = Catalog::open(store.root())?;
    let author = store.identity().public_key();
    if archive {
        query.author = Some(author.clone());
    }
    let page = catalog.search(query, archive)?;
    let mut result = FeedPage {
        posts: Vec::new(),
        next: page.next,
    };
    let mut bytes = 0;
    for entry in page.posts {
        // include_private also returns public posts and other imports. The
        // archive reader is narrower and must never become an unscoped feed.
        if archive && (entry.public || entry.source.as_ref().is_none_or(|s| s.platform != "x")) {
            continue;
        }
        // The search index contains excerpts. Read the verified, immutable
        // file and check its signed scope before returning a full Post.
        let Some(post) = catalog.document(&entry.id, archive)? else {
            continue;
        };
        if archive
            && (post.metadata.author != author
                || post
                    .metadata
                    .source
                    .as_ref()
                    .is_none_or(|s| s.platform != "x")
                || store.document_withdrawn(&post)?)
        {
            continue;
        }
        bytes += serde_json::to_vec(&post)?.len();
        if bytes > MAX_FILE {
            let last = result.posts.last().context("Oversized discovery post")?;
            result.next = Some(FeedCursor {
                created_at: last.metadata.created_at,
                id: last.id.clone(),
            });
            break;
        }
        result.posts.push(post);
    }
    Ok(result)
}

#[tauri::command]
pub(super) async fn discover_origin(state: State<'_, AppState>) -> CommandResult<String> {
    let discovery = state.agent.discovery.clone();
    blocking(move || Ok(discovery.config()?.url)).await
}

#[tauri::command]
pub(super) async fn discover_network(
    state: State<'_, AppState>,
    origin: String,
    text: String,
    cursor: Option<FeedCursor>,
) -> CommandResult<FeedPage> {
    network_page(
        state.store.clone(),
        &state.agent.discovery,
        &origin,
        text,
        cursor,
    )
    .await
    .map_err(|e| format!("{e:#}"))
}

async fn network_page(
    store: Arc<Store>,
    discovery: &Discovery,
    displayed_origin: &str,
    text: String,
    cursor: Option<FeedCursor>,
) -> Result<FeedPage> {
    let query = query(text, cursor)?;
    // A preference change must not silently redirect a query to a new operator.
    let configured = discovery.config()?.url;
    ensure!(
        displayed_origin == configured,
        "The tracker changed. Refresh Discover before searching."
    );
    // No token, local account, interests, archive data or follow list. This
    // request is independent of the device discovery and publishing switches.
    let client = Client::anonymous(&configured)?;
    let page = tokio::time::timeout(Duration::from_secs(15), client.search(query))
        .await
        .context("Public search timed out")??;
    tokio::task::spawn_blocking(move || filter_page(&store, page)).await?
}

fn filter_page(store: &Store, page: SearchPage) -> Result<FeedPage> {
    // Client::search verified all signatures and the continuation. Keep
    // that cursor even when the entire page is filtered locally.
    let latest = mdt_core::now() + 300;
    let withdrawals: Vec<_> = page
        .posts
        .iter()
        .filter(|p| p.is_withdrawal())
        .map(|p| (p.metadata.author.clone(), p.root_id().to_owned()))
        .collect();
    let mut posts = Vec::new();
    for post in page.posts {
        if post.metadata.created_at <= latest
            && !post.is_withdrawal()
            && !withdrawals
                .iter()
                .any(|(author, root)| author == &post.metadata.author && root == post.root_id())
            && !store.is_blocked(&post.metadata.author)?
            && !store.document_withdrawn(&post)?
        {
            posts.push(post);
        }
    }
    Ok(FeedPage {
        posts,
        next: page.next,
    })
}

// Unsigned test data deliberately has no path into an mdt_core::Document.
const LIKES: &str = ".mdt/private/discover-likes.json";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LikedText {
    id: String,
    text: String,
}

#[tauri::command]
pub(super) async fn discover_likes(
    state: State<'_, AppState>,
    text: String,
    cursor: Option<FeedCursor>,
) -> CommandResult<Value> {
    let root = state.store.root().to_owned();
    blocking(move || likes_page(&root, &text, cursor)).await
}

fn likes_page(root: &Path, text: &str, cursor: Option<FeedCursor>) -> Result<Value> {
    ensure!(text.len() <= 512, "Search is limited to 512 bytes");
    let path = mdt_core::library::checked_path(root, Path::new(LIKES))?;
    if !path.try_exists()? {
        return Ok(json!({"posts": [], "next": null}));
    }
    let bytes = mdt_core::library::read_bounded(&path, 16 * 1024 * 1024)?;
    let rows: Vec<LikedText> = serde_json::from_slice(&bytes)?;
    ensure!(rows.len() <= 2000, "Too many sample likes");
    let before = cursor
        .as_ref()
        .map(|c| {
            c.id.strip_prefix("x-like:")
                .and_then(|id| id.parse::<u64>().ok())
                .context("Invalid X like cursor")
        })
        .transpose()?;
    let text = text.to_lowercase();
    let mut posts = Vec::new();
    let mut previous = None;
    let mut next: Option<FeedCursor> = None;
    let mut last = None;
    let mut size = 0;
    for row in rows {
        let tweet = row.id.parse::<u64>()?;
        ensure!(
            tweet > 0 && tweet.to_string() == row.id && previous.is_none_or(|p| tweet < p),
            "Invalid X like sample order"
        );
        previous = Some(tweet);
        if before.is_some_and(|value| tweet >= value)
            || row.text.trim().is_empty()
            || row.text.len() > 4096
            || !row.text.to_lowercase().contains(&text)
        {
            continue;
        }
        // Snowflake creation time is the post's date, never the date of the like.
        let created_at = ((tweet >> 22) + 1_288_834_974_657) / 1000;
        let id = format!("x-like:{tweet}");
        let view = json!({
            "id": id, "header": "", "signature": "", "body": row.text,
            "metadata": {
                "format": "x-like", "name": "Saved on X", "author": "unknown",
                "created_at": created_at, "nonce": "", "attachments": [], "reply_to": null,
                "source": {
                    "platform": "x-like", "account": "unknown", "post_id": row.id,
                    "url": format!("https://x.com/i/status/{tweet}"), "created_at": ""
                }
            }
        });
        size += serde_json::to_vec(&view)?.len();
        if size > MAX_FILE || posts.len() == 200 {
            next = last;
            break;
        }
        posts.push(view);
        last = Some(FeedCursor { id, created_at });
    }
    Ok(json!({"posts": posts, "next": next}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdt_core::{Document, Identity, Source};
    use mdt_tracker::local::Config;
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };

    fn source(platform: &str, id: &str) -> Source {
        Source {
            platform: platform.into(),
            account: "123".into(),
            post_id: id.into(),
            url: format!("https://example.org/post/{id}"),
            created_at: "2025-01-02T00:00:00Z".into(),
        }
    }

    #[test]
    fn public_and_private_x_pages_are_disjoint_and_searchable() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path())?;
        let mine = store
            .import_source("100% private".into(), source("x", "1"))?
            .unwrap();
        store.import_source("unrelated".into(), source("bluesky", "2"))?;
        let shared = store
            .import_source("100% public".into(), source("x", "3"))?
            .unwrap();
        store.make_public(&shared.id)?;
        let other = Document::create(
            &Identity::generate(),
            "Another",
            "not mine".into(),
            None,
            Some(source("x", "4")),
        )?;
        store.import_document(&other.to_markdown()?)?;
        let private = local_page(&store, query("".into(), None)?, true)?;
        assert_eq!(private.posts, vec![mine.clone()]);
        assert_eq!(
            local_page(&store, query("100%".into(), None)?, false)?.posts,
            vec![shared]
        );
        assert!(
            local_page(&store, query("private".into(), None)?, false)?
                .posts
                .is_empty()
        );
        store.withdraw(&mine.id, String::new())?;
        assert!(
            local_page(&store, query("".into(), None)?, true)?
                .posts
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn full_signed_files_respect_page_budget_and_cursor() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path())?;
        let mut ids = Vec::new();
        for _ in 0..3 {
            ids.push(store.publish("x".repeat(200 * 1024), None)?.id);
        }
        let first = local_page(&store, query(String::new(), None)?, false)?;
        assert_eq!(first.posts.len(), 2);
        assert!(first.next.is_some());
        let next = local_page(&store, query(String::new(), first.next)?, false)?;
        assert!(next.next.is_none());
        let mut seen: Vec<_> = first
            .posts
            .into_iter()
            .chain(next.posts)
            .map(|p| p.id)
            .collect();
        ids.sort();
        seen.sort();
        assert_eq!(seen, ids);
        Ok(())
    }

    #[test]
    fn local_likes_are_unsigned_disjoint_and_paginated() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store::open(root.path())?;
        assert_eq!(likes_page(root.path(), "", None)?["posts"], json!([]));
        let rows: Vec<_> = (1..=201)
            .rev()
            .map(|i| json!({"id": i.to_string(), "text": format!("Like {i}")}))
            .collect();
        mdt_core::library::write_private_json(root.path(), Path::new(LIKES), &rows, MAX_FILE)?;
        let first = likes_page(root.path(), "LIKE", None)?;
        assert_eq!(first["posts"].as_array().unwrap().len(), 200);
        assert_eq!(first["posts"][0]["signature"], "");
        assert_eq!(
            first["posts"][0]["metadata"]["source"]["platform"],
            "x-like"
        );
        let last = likes_page(
            root.path(),
            "LIKE",
            serde_json::from_value(first["next"].clone())?,
        )?;
        assert_eq!(last["posts"][0]["id"], "x-like:1");
        assert!(last["next"].is_null());
        assert!(
            local_page(&store, query(String::new(), None)?, false)?
                .posts
                .is_empty()
        );
        assert!(store.public_page(0)?.posts.is_empty());
        Ok(())
    }

    #[test]
    #[ignore = "requires MDT_DISCOVER_TEST_PROFILE pointing to the private X pilot"]
    fn private_pilot_pagination_and_search() -> Result<()> {
        use std::collections::HashSet;

        let path = std::env::var_os("MDT_DISCOVER_TEST_PROFILE").context("Missing test profile")?;
        let root = Path::new(&path);
        ensure!(
            root.join("mdt.sqlite").is_file() && root.join(LIKES).is_file(),
            "Missing pilot files"
        );
        let store = Store::open(root)?;
        let public = local_page(&store, query(String::new(), None)?, false)?;
        assert!(public.posts.is_empty() && public.next.is_none());

        let mut counts = Vec::new();
        for text in ["", "the"] {
            let mut archive = HashSet::new();
            let mut cursor = None;
            loop {
                let page = local_page(&store, query(text.into(), cursor)?, true)?;
                for post in page.posts {
                    assert!(post.body.to_ascii_lowercase().contains(text));
                    assert!(archive.insert(post.id));
                }
                cursor = page.next;
                if cursor.is_none() {
                    break;
                }
            }
            let mut likes = HashSet::new();
            loop {
                let page = likes_page(root, text, cursor)?;
                for row in page["posts"].as_array().context("Missing likes")? {
                    assert!(row["body"].as_str().unwrap().to_lowercase().contains(text));
                    assert!(likes.insert(row["id"].as_str().unwrap().to_owned()));
                }
                cursor = serde_json::from_value(page["next"].clone())?;
                if cursor.is_none() {
                    break;
                }
            }
            counts.push((archive.len(), likes.len()));
        }
        let [(posts, likes), (post_hits, like_hits)] = counts[..] else {
            unreachable!()
        };
        println!(
            "Public 0, private X posts {posts}, likes {likes}, matching posts {post_hits}, matching likes {like_hits}"
        );
        let expected_posts = Catalog::open(root)?.stats(true)?.posts as usize;
        let sample = mdt_core::library::read_bounded(&root.join(LIKES), 16 * 1024 * 1024)?;
        let expected_likes = serde_json::from_slice::<Vec<LikedText>>(&sample)?.len();
        assert_eq!((posts, likes), (expected_posts, expected_likes));
        assert!((1..posts).contains(&post_hits) && (1..likes).contains(&like_hits));
        assert!(store.public_page(0)?.posts.is_empty());
        Ok(())
    }

    async fn serve_page(listener: &TcpListener, response: SearchPage) -> Result<()> {
        let (stream, _) = listener.accept().await?;
        let mut reader = BufReader::new(stream);
        let mut header = String::new();
        let mut size = None;
        loop {
            let n = reader.read_line(&mut header).await?;
            ensure!(n > 0 && header.len() < 8192, "Invalid test request");
            let line = header[header.len() - n..].trim().to_ascii_lowercase();
            if line.is_empty() {
                break;
            }
            if let Some(value) = line.strip_prefix("content-length:") {
                size = Some(value.trim().parse::<usize>()?);
            }
        }
        assert!(header.starts_with("POST /v1/search HTTP/1.1"));
        assert!(!header.to_lowercase().contains("authorization:"));
        let mut body = vec![0; size.context("Missing body length")?];
        reader.read_exact(&mut body).await?;
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body)?,
            serde_json::json!({"text":"music","cursor":null,"author":null,"limit":50}),
        );
        let data = serde_json::to_vec(&response)?;
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            data.len(),
        );
        reader.get_mut().write_all(header.as_bytes()).await?;
        reader.get_mut().write_all(&data).await?;
        Ok(())
    }

    #[test]
    fn network_previews_filter_and_never_seed() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path())?;
        let author = Identity::generate();
        let allowed = Document::create(&author, "Musician", "Music".into(), None, None)?;
        let hidden = Document::create(&author, "Musician", "Music again".into(), None, None)?;
        let notice = Document::create_withdrawal(&author, "Musician", &hidden.id, String::new())?;
        store.receive_public(&notice)?;
        let blocked = Document::create(&Identity::generate(), "Spam", "Music".into(), None, None)?;
        store.block(&blocked.metadata.author)?;
        let page = SearchPage {
            next: Some(FeedCursor {
                created_at: blocked.metadata.created_at,
                id: blocked.id.clone(),
            }),
            posts: vec![allowed.clone(), hidden, blocked.clone()],
        };
        let found = filter_page(&store, page)?;
        assert_eq!(found.posts, vec![allowed.clone()]);
        assert_eq!(found.next.unwrap().id, blocked.id);
        assert!(store.get(&allowed.id)?.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn read_only_search_verifies_signatures_and_sends_only_query() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Arc::new(Store::open(dir.path())?);
        store.import_source("private interests".into(), source("x", "1"))?;
        let discovery = Discovery::open(store.root())?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let origin = format!("http://{}", listener.local_addr()?);
        discovery.configure(Config {
            url: origin.clone(),
            ..Config::default()
        })?;
        assert!(
            network_page(
                store.clone(),
                &discovery,
                "http://127.0.0.1:0",
                "music".into(),
                None
            )
            .await
            .is_err()
        );
        let author = Identity::generate();
        let allowed = Document::create(&author, "Musician", "Music".into(), None, None)?;
        let page = SearchPage {
            next: None,
            posts: vec![allowed.clone()],
        };
        let search = || network_page(store.clone(), &discovery, &origin, "music".into(), None);
        let (served, result) = tokio::join!(serve_page(&listener, page), search());
        served?;
        let found = result?;
        assert_eq!(found.posts, vec![allowed.clone()]);
        assert!(store.get(&allowed.id)?.is_none());
        assert!(!discovery.config()?.enabled);

        let mut forged = allowed;
        forged.body.push('!');
        let page = SearchPage {
            posts: vec![forged],
            next: None,
        };
        let (served, result) = tokio::join!(serve_page(&listener, page), search());
        served?;
        assert!(result.is_err());
        Ok(())
    }
}
