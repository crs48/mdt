//! Read-only Community Archive v1 pages for Discover. The only outbound inputs
//! are the explicit search, time window and continuation. A private disk cache
//! sits outside the library, catalog, signed publication journal and peer sync.
mod cache;
mod file;
use super::CommandResult;
use chrono::{DateTime, Days, SecondsFormat, Utc};
use mdt_social::http::{SafeHttp, read_limited};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime};
use tauri::Url;

const API: &str = "https://analytics.community-archive.org";
const LIMIT: usize = 50;
const MAX_OFFSET: u16 = 5_000;
const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_CURSOR_BYTES: usize = 4096;
const INVALID_CURSOR: &str = "Invalid Community Archive page. Start a new search.";
const INVALID_DATA: &str = "Community Archive returned an invalid page.";

#[derive(Deserialize)]
struct Tweet {
    tweet_id: String,
    account_id: String,
    username: Option<String>,
    account_display_name: Option<String>,
    created_at: String,
    full_text: String,
    reply_to_tweet_id: Option<String>,
}

#[derive(Deserialize)]
struct Response {
    data: Vec<Tweet>,
    next_cursor: Option<String>,
    next_offset: Option<u16>,
}

#[derive(Serialize)]
pub(super) struct Page {
    posts: Vec<Value>,
    next: Option<String>,
}

fn valid_id(id: &str) -> bool {
    (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

fn valid_username(name: &str) -> bool {
    (1..=15).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

impl Tweet {
    // Deliberately outside the signed MDT document namespace. Keep the tweet as
    // plain text and omit remote media, links, counts and other provider fields.
    fn into_post(self) -> CommandResult<Value> {
        if !valid_id(&self.tweet_id) || !valid_id(&self.account_id) {
            return Err(INVALID_DATA.into());
        }
        let created_at = DateTime::parse_from_rfc3339(&self.created_at)
            .map_err(|_| INVALID_DATA)?
            .timestamp();
        let user = self.username.as_deref().filter(|s| valid_username(s));
        let account = user.map_or_else(|| self.account_id.clone(), |s| format!("@{s}"));
        let name = self
            .account_display_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&account);
        let reply_to = self
            .reply_to_tweet_id
            .filter(|s| valid_id(s))
            .map(|id| format!("ca:{id}"));
        let url = format!(
            "https://x.com/{}/status/{}",
            user.unwrap_or("i"),
            self.tweet_id
        );
        Ok(json!({
            "id": format!("ca:{}", self.tweet_id),
            "body": self.full_text, "signature": "", "header": "",
            "metadata": {
                "format": "community-archive.v1",
                "author": format!("ca:{}", self.account_id),
                "name": name, "created_at": created_at, "reply_to": reply_to,
                "nonce": "", "attachments": [],
                "source": {
                    "platform": "community-archive", "account": account,
                    "post_id": self.tweet_id, "url": url, "created_at": self.created_at
                }
            }
        }))
    }
}

// Keep the upper time bound fixed while paging through a moving 30-day window.
// Search uses numeric offsets, the two listings use opaque upstream tokens.
#[derive(Serialize, Deserialize)]
enum Cursor {
    Search(u16),
    Timeline(String),
    Recent { until: i64, token: String },
}

fn request(query: &str, cursor: Option<&str>, now: i64) -> CommandResult<(Url, Cursor)> {
    let query = query.trim();
    let (user, terms) = if let Some(rest) = query.strip_prefix('@') {
        let (name, text) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        if !valid_username(name) {
            return Err("Enter a valid @username to search Community Archive.".into());
        }
        (Some(name), text.trim_start())
    } else {
        (None, query)
    };
    if terms.chars().count() > 240 {
        return Err("Community Archive searches can contain up to 240 characters.".into());
    }
    let position = match cursor {
        Some(s) if s.len() <= MAX_CURSOR_BYTES => {
            serde_json::from_str(s).map_err(|_| INVALID_CURSOR)?
        }
        Some(_) => return Err(INVALID_CURSOR.into()),
        None if !terms.is_empty() => Cursor::Search(0),
        None if user.is_some() => Cursor::Timeline(String::new()),
        None => Cursor::Recent {
            until: now,
            token: String::new(),
        },
    };
    let mut url = Url::parse(API).expect("fixed Community Archive URL");
    url.query_pairs_mut()
        .append_pair("limit", &LIMIT.to_string());
    match (&position, user, terms) {
        (Cursor::Search(offset), _, text) if !text.is_empty() && *offset <= MAX_OFFSET => {
            url.set_path("/v1/tweets/search");
            url.query_pairs_mut()
                .append_pair("q", text)
                .append_pair("offset", &offset.to_string());
            if let Some(name) = user {
                url.query_pairs_mut().append_pair("from_user", name);
            }
        }
        (Cursor::Timeline(token), Some(name), "") => {
            // Numeric usernames are ambiguous with account IDs without the @.
            let prefix = if valid_id(name) { "@" } else { "" };
            url.set_path(&format!("/v1/accounts/{prefix}{name}/tweets"));
            listing(&mut url, token);
        }
        (Cursor::Recent { until, token }, None, "") if *until > 0 && *until <= now => {
            let end = DateTime::from_timestamp(*until, 0).ok_or(INVALID_CURSOR)?;
            let start = end.checked_sub_days(Days::new(30)).ok_or(INVALID_CURSOR)?;
            url.set_path("/v1/tweets");
            url.query_pairs_mut()
                .append_pair("since", &start.to_rfc3339_opts(SecondsFormat::Secs, true))
                .append_pair("until", &end.to_rfc3339_opts(SecondsFormat::Secs, true));
            listing(&mut url, token);
        }
        _ => return Err(INVALID_CURSOR.into()),
    }
    Ok((url, position))
}

fn listing(url: &mut Url, token: &str) {
    url.query_pairs_mut().append_pair("order", "desc");
    if !token.is_empty() {
        url.query_pairs_mut().append_pair("cursor", token);
    }
}

fn decode(bytes: &[u8], position: Cursor, key: &str) -> CommandResult<Page> {
    let response: Response = serde_json::from_slice(bytes).map_err(|_| INVALID_DATA)?;
    // Reject an accidental credential echo, including JSON-escaped strings.
    if response.data.len() > LIMIT
        || response
            .next_cursor
            .as_deref()
            .is_some_and(|v| v.contains(key))
        || response.data.iter().any(|t| {
            t.full_text.contains(key)
                || t.username.as_deref().is_some_and(|v| v.contains(key))
                || t.account_display_name
                    .as_deref()
                    .is_some_and(|v| v.contains(key))
        })
    {
        return Err(INVALID_DATA.into());
    }
    // Withdrawals can leave an empty page with a valid continuation.
    let next = match position {
        Cursor::Search(offset) => response
            .next_offset
            .filter(|&n| n > offset && n <= MAX_OFFSET)
            .map(Cursor::Search),
        Cursor::Timeline(prev) => response
            .next_cursor
            .filter(|s| !s.is_empty() && s != &prev)
            .map(Cursor::Timeline),
        Cursor::Recent { until, token: prev } => response
            .next_cursor
            .filter(|s| !s.is_empty() && s != &prev)
            .map(|token| Cursor::Recent { until, token }),
    };
    let next = next
        .map(|c| serde_json::to_string(&c))
        .transpose()
        .map_err(|_| INVALID_DATA)?;
    if next.as_ref().is_some_and(|s| s.len() > MAX_CURSOR_BYTES) {
        return Err(INVALID_DATA.into());
    }
    let posts = response
        .data
        .into_iter()
        .map(Tweet::into_post)
        .collect::<CommandResult<_>>()?;
    Ok(Page { posts, next })
}

// Only the explicit shortcut may import a credential or open a remote feed.
// Returning to Discover later must never trigger another automatic request.
fn shortcut(pilot: bool) -> bool {
    pilot && std::env::var("MDT_COMMUNITY_ARCHIVE_START").as_deref() == Ok("1")
}

#[tauri::command]
pub(super) fn community_archive_start(state: tauri::State<'_, super::AppState>) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    static OPENED: AtomicBool = AtomicBool::new(false);
    shortcut(state.discover_pilot) && !OPENED.swap(true, Ordering::Relaxed)
}

#[cfg(target_os = "macos")]
mod mac {
    use mdt_social::credentials::{Entry, Error};
    use std::fs::{self, OpenOptions};
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::path::Path;

    const SERVICE: &str = "com.mdt.app.community-archive";

    // One-time provisioning in the user's private macOS temporary directory.
    // Never import links, shared files, or arbitrarily sized data.
    pub(super) fn import(root: &Path, save: impl FnOnce(&str) -> bool) -> Option<String> {
        let dir = root.join(SERVICE);
        let path = dir.join("pending.key");
        // SAFETY: geteuid has no preconditions.
        let owner = unsafe { libc::geteuid() };
        for folder in [root, dir.as_path()] {
            let meta = fs::symlink_metadata(folder).ok()?;
            if !meta.is_dir() || meta.uid() != owner || meta.mode() & 0o777 != 0o700 {
                return None;
            }
        }
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
            .ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file()
            || meta.uid() != owner
            || meta.mode() & 0o777 != 0o600
            || meta.nlink() != 1
        {
            return None;
        }
        let mut value = String::new();
        file.take(513).read_to_string(&mut value).ok()?;
        if !(32..=512).contains(&value.len())
            || !value.starts_with("cak_")
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return None;
        }
        if save(&value) {
            let _ = fs::remove_file(path);
            let _ = fs::remove_dir(dir);
        }
        Some(value)
    }

    fn vault() -> Option<Entry> {
        Entry::new(SERVICE, "personal").ok()
    }

    pub(super) fn saved() -> Option<String> {
        vault()?.get_password().ok().filter(|s| !s.is_empty())
    }

    pub(super) fn provision() -> Option<String> {
        import(&std::env::temp_dir(), |value| {
            let Some(entry) = vault() else { return false };
            match entry.get_password() {
                Ok(previous) => previous == value,
                Err(Error::NoEntry) => {
                    entry.set_password(value).is_ok()
                        && entry.get_password().is_ok_and(|stored| stored == value)
                }
                Err(_) => false,
            }
        })
    }
}

// Keychain access may require user interaction. Keep it off the UI thread
// and outside both the renderer and any child process environment.
async fn api_key(pilot: bool) -> Option<&'static str> {
    static KEY: tokio::sync::OnceCell<Option<String>> = tokio::sync::OnceCell::const_new();
    KEY.get_or_init(|| async move {
        tokio::task::spawn_blocking(move || {
            #[cfg(target_os = "macos")]
            if shortcut(pilot) {
                if let Some(key) = mac::provision() {
                    return Some(key);
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = pilot;
            let env = std::env::var("CA_API_KEY")
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            #[cfg(target_os = "macos")]
            let env = env.or_else(mac::saved);
            env
        })
        .await
        .ok()
        .flatten()
    })
    .await
    .as_deref()
}

fn status_error(status: u16, retry_after: Option<u64>) -> String {
    match status {
        400 => "Community Archive rejected the query. Try different search terms.".into(),
        401 | 403 => {
            "Community Archive denied access. Check CA_API_KEY and its permissions.".into()
        }
        404 => "This account is unavailable in Community Archive.".into(),
        422 => "Community Archive search was too broad. Narrow it with an @username or more words."
            .into(),
        429 | 503 => format!(
            "Community Archive is busy or rate limited. Retry in {} seconds.",
            retry_after.unwrap_or(5)
        ),
        504 => "Community Archive timed out. Try again.".into(),
        _ => format!("Community Archive request failed (HTTP {status})."),
    }
}

#[tauri::command]
pub(super) async fn community_archive_page(
    state: tauri::State<'_, super::AppState>,
    query: String,
    cursor: Option<String>,
    refresh: Option<bool>,
) -> CommandResult<cache::ResultPage> {
    let root = state.store.root().to_path_buf();
    let now = DateTime::<Utc>::from(SystemTime::now()).timestamp();
    let (url, position) = request(&query, cursor.as_deref(), now)?;
    let page_key = cache::Key::new(&query, cursor.as_deref());
    cache::read(root, page_key, refresh.unwrap_or(false), async {
        let key = api_key(state.discover_pilot)
            .await
            .ok_or("No saved Community Archive key. Set CA_API_KEY in your launch environment and restart MDT. Keep the key out of the search box.")?;
        fetch_page(key, url, position).await
    })
    .await
}

#[tauri::command]
pub(super) async fn community_archive_clear(
    state: tauri::State<'_, super::AppState>,
) -> CommandResult<()> {
    cache::clear(state.store.root().to_path_buf()).await
}

async fn fetch_page(key: &str, url: Url, position: Cursor) -> CommandResult<Page> {
    // SafeHttp enforces HTTPS, pins public DNS answers and disables redirects
    // and proxies. Never pass transport errors, URLs or error bodies to the UI.
    let http = SafeHttp::new().map_err(|_| "Could not initialize Community Archive.")?;
    let response = http
        .0
        .get(url)
        .bearer_auth(key)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "Community Archive timed out. Try again."
            } else {
                "Could not connect to Community Archive."
            }
        })?;
    let status = response.status().as_u16();
    if status != 200 {
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|s| s.to_str().ok()?.parse().ok());
        return Err(status_error(status, retry_after));
    }
    let bytes = read_limited(response, MAX_PAGE_BYTES)
        .await
        .map_err(|_| INVALID_DATA)?;
    decode(&bytes, position, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const NOW: i64 = 1_704_067_200;
    const DUMMY: &str = "fixture-credential";

    fn params(url: &Url) -> HashMap<String, String> {
        url.query_pairs().into_owned().collect()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn import_only_private_files_and_remove_only_after_verification() {
        use std::fs::{self, Permissions};
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("com.mdt.app.community-archive");
        fs::create_dir(&dir).unwrap();
        for d in [root.path(), dir.as_path()] {
            fs::set_permissions(d, Permissions::from_mode(0o700)).unwrap();
        }
        let pending = dir.join("pending.key");
        let secret = format!("cak_{}", "x".repeat(40));
        fs::write(&pending, &secret).unwrap();
        fs::set_permissions(&pending, Permissions::from_mode(0o644)).unwrap();
        assert!(mac::import(root.path(), |_| panic!()).is_none());
        fs::set_permissions(&pending, Permissions::from_mode(0o600)).unwrap();
        let other = dir.join("other");
        fs::rename(&pending, &other).unwrap();
        symlink(&other, &pending).unwrap();
        assert!(mac::import(root.path(), |_| panic!()).is_none());
        fs::rename(&other, &pending).unwrap();
        assert!(mac::import(root.path(), |_| false).is_some());
        assert!(pending.is_file());
        assert!(mac::import(root.path(), |v| v == secret).is_some());
        assert!(!pending.exists());
        assert!(mac::import(root.path(), |_| panic!()).is_none());
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    #[ignore = "Opt-in authenticated read of recent posts with the staged or saved key"]
    async fn live_community_archive() -> CommandResult<()> {
        let key = mac::import(&std::env::temp_dir(), |_| false)
            .or_else(mac::saved)
            .ok_or("No Community Archive credential available.")?;
        let (url, position) = request("", None, mdt_core::now() as i64)?;
        let page = fetch_page(&key, url, position).await?;
        println!("Received {} Community Archive posts.", page.posts.len());
        Ok(())
    }

    #[test]
    fn search_encodes_terms_and_caps_offsets() {
        let (url, pos) = request(" @example_1 star & moon#1 ", None, NOW).unwrap();
        assert_eq!(url.origin().ascii_serialization(), API);
        assert_eq!(url.path(), "/v1/tweets/search");
        let p = params(&url);
        assert_eq!(p["q"], "star & moon#1");
        assert_eq!(p["from_user"], "example_1");
        assert_eq!(p["limit"], "50");
        let page = decode(br#"{"data":[],"next_offset":5000}"#, pos, DUMMY).unwrap();
        let (url, pos) = request("@example_1 star & moon#1", page.next.as_deref(), NOW).unwrap();
        assert_eq!(params(&url)["offset"], "5000");
        assert!(
            decode(br#"{"data":[],"next_offset":5050}"#, pos, DUMMY)
                .unwrap()
                .next
                .is_none()
        );
        assert!(request("query", Some(r#"{"Search":5001}"#), NOW).is_err());
        assert!(request(&"é".repeat(241), None, NOW).is_err());
    }

    #[test]
    fn timelines_validate_handles_and_preserve_opaque_cursors() {
        for invalid in ["@", "@../me", "@a?redirect=1", "@a/b", "@a.example"] {
            assert!(request(invalid, None, NOW).is_err());
        }
        let (url, pos) = request("@123", None, NOW).unwrap();
        assert_eq!(url.path(), "/v1/accounts/@123/tweets");
        let page = decode(br#"{"data":[],"next_cursor":"a+b&c="}"#, pos, DUMMY).unwrap();
        let (url, pos) = request("@123", page.next.as_deref(), NOW).unwrap();
        assert_eq!(params(&url)["cursor"], "a+b&c=");
        assert!(
            decode(br#"{"data":[],"next_cursor":"a+b&c="}"#, pos, DUMMY)
                .unwrap()
                .next
                .is_none()
        );
        assert!(request("words", page.next.as_deref(), NOW).is_err());
    }

    #[test]
    fn recent_window_stays_fixed_across_empty_pages() {
        let (url, pos) = request(" ", None, NOW).unwrap();
        assert_eq!(url.path(), "/v1/tweets");
        assert_eq!(params(&url)["order"], "desc");
        assert_eq!(params(&url)["since"], "2023-12-02T00:00:00Z");
        let page = decode(br#"{"data":[],"next_cursor":"next"}"#, pos, DUMMY).unwrap();
        let (url, pos) = request("", page.next.as_deref(), NOW + 60).unwrap();
        assert_eq!(params(&url)["until"], "2024-01-01T00:00:00Z");
        assert_eq!(params(&url)["cursor"], "next");
        assert!(
            decode(br#"{"data":[],"next_cursor":null}"#, pos, DUMMY)
                .unwrap()
                .next
                .is_none()
        );
    }

    #[test]
    fn normalized_posts_are_plain_text_and_preserve_string_ids() {
        let bytes = br#"{
          "data":[{"tweet_id":"9007199254740993","account_id":"9007199254740995",
              "username":"sample","account_display_name":null,"full_text":"Hello <world>",
              "reply_to_tweet_id":"22","created_at":"2024-01-01T00:00:00.000Z",
              "media":[{"media_url":"https://example.org/ignored"}]}],
          "next_offset":null
        }"#;
        let page = decode(bytes, Cursor::Search(0), DUMMY).unwrap();
        let post = &page.posts[0];
        assert_eq!(post["id"], "ca:9007199254740993");
        assert_eq!(post["body"], "Hello <world>");
        assert_eq!(post["signature"], "");
        let m = &post["metadata"];
        assert_eq!(m["author"], "ca:9007199254740995");
        assert_eq!(m["name"], "@sample");
        assert_eq!(m["reply_to"], "ca:22");
        assert_eq!(m["created_at"], NOW);
        assert_eq!(m["attachments"], json!([]));
        assert_eq!(
            m["source"]["url"],
            "https://x.com/sample/status/9007199254740993"
        );
        assert_eq!(m["source"]["platform"], "community-archive");
    }

    #[test]
    fn errors_do_not_expose_untrusted_data_or_echoed_credentials() {
        let bad = br#"{"error":{"message":"fixture-credential"}}"#;
        let echoed = br#"{"data":[],"next_cursor":"fixture\u002dcredential"}"#;
        for data in [bad.as_slice(), echoed.as_slice()] {
            let err = decode(data, Cursor::Timeline(String::new()), DUMMY)
                .err()
                .unwrap();
            assert_eq!(err, INVALID_DATA);
        }
        assert!(status_error(429, Some(47)).contains("47 seconds"));
        assert!(status_error(401, None).contains("CA_API_KEY"));
    }
}
