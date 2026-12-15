//! Publication feeds and author exports. A connection is not an ownership proof.
use crate::{
    http::{check_status, public_url, read_limited},
    records,
    service::{Progress, Social},
};
use anyhow::{Context, Result, bail, ensure};
use htmd::{Element, HtmlToMarkdown, element_handler::Handlers};
use markup5ever_rcdom::NodeData;
use mdt_core::{Attachment, Source, Store};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use url::Url;
use zip::ZipArchive;

const MAX_HTML: usize = 2 * 1024 * 1024;
const MAX_FEED: usize = 12 * 1024 * 1024;
const MAX_CSV: usize = 16 * 1024 * 1024;
pub const FEED_NOTICE: &str = "> Imported from a public Substack feed. This copy may be an excerpt; the author's export is needed for complete history.\n\n";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publication {
    pub url: String,
    pub feed_url: String,
    pub title: String,
    pub connected_at: u64,
}

/// Accept a publication, never a reader-profile URL or a private/tokenized feed.
pub fn publication_url(input: &str) -> Result<Url> {
    let input = input.trim();
    let mut url = public_url(&if input.contains("://") {
        input.into()
    } else {
        format!("https://{input}")
    })?;
    ensure!(
        url.query().is_none()
            && url.port().is_none()
            && matches!(url.path(), "" | "/" | "/feed" | "/feed/"),
        "Enter your publication's homepage (including custom domains), not a profile, post or private feed URL"
    );
    ensure!(
        !matches!(url.host_str(), Some("substack.com" | "www.substack.com")),
        "Use your publication URL, such as yourname.substack.com, rather than substack.com/@handle"
    );
    url.set_path("/");
    ensure!(url.as_str().len() <= 512, "Publication URL is too long");
    Ok(url)
}

fn post_url(base: &Url, input: &str) -> Result<Url> {
    let mut url = public_url(base.join(input)?.as_str())?;
    ensure!(
        url.origin() == base.origin() && url.path().starts_with("/p/") && url.path().len() > 3,
        "Post URL does not belong to this publication"
    );
    url.set_query(None);
    let path = url.path().trim_end_matches('/').to_owned();
    url.set_path(&path);
    Ok(url)
}

#[derive(Debug)]
pub struct Article {
    pub body: String,
    pub source: Source,
    pub timestamp: u64,
    pub resources: Vec<Resource>,
    pub feed_copy: bool,
}
#[derive(Debug, Clone)]
pub struct Resource {
    pub reference: String,
    pub location: String,
    pub local: bool,
    pub name: String,
}

fn timestamp(raw: &str) -> Result<u64> {
    let date = chrono::DateTime::parse_from_rfc3339(raw)
        .or_else(|_| chrono::DateTime::parse_from_rfc2822(raw))?;
    ensure!(
        date.timestamp() > 0 && date.timestamp() as u64 <= mdt_core::now() + 300,
        "Invalid publication date"
    );
    Ok(date.timestamp() as u64)
}

fn zip_relative(html_path: &str, raw: &str) -> Result<String> {
    ensure!(
        !raw.contains(['\\', '\0', '?', '#', ':']) && !raw.starts_with('/'),
        "Unsupported archive media path"
    );
    let parent = Path::new(html_path)
        .parent()
        .context("Missing archive directory")?;
    let mut parts: Vec<_> = parent
        .components()
        .filter_map(|c| {
            if let Component::Normal(v) = c {
                Some(v.to_owned())
            } else {
                None
            }
        })
        .collect();
    for part in Path::new(raw).components() {
        match part {
            Component::Normal(value) => parts.push(value.to_owned()),
            Component::CurDir => (),
            Component::ParentDir => {
                ensure!(parts.pop().is_some(), "Archive media escapes its root");
            }
            _ => bail!("Unsupported archive media path"),
        }
    }
    let path: PathBuf = parts.into_iter().collect();
    // Exports can include private subscriber CSVs. Never interpret these as post attachments.
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    ensure!(
        matches!(
            ext.as_str(),
            "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
                | "avif"
                | "svg"
                | "mp4"
                | "webm"
                | "mov"
                | "mp3"
                | "m4a"
                | "ogg"
                | "wav"
                | "pdf"
                | "zip"
                | "txt"
        ),
        "Unsupported local media type; subscriber and account exports are never imported"
    );
    Ok(path.to_string_lossy().into_owned())
}

fn resource(raw: &str, base: &Url, html_path: Option<&str>) -> Result<Resource> {
    let (location, local) = if let Some(html_path) =
        html_path.filter(|_| !raw.contains(':') && !raw.starts_with("//"))
    {
        (zip_relative(html_path, raw)?, true)
    } else {
        (public_url(base.join(raw)?.as_str())?.to_string(), false)
    };
    let path = if local {
        location.clone()
    } else {
        Url::parse(&location)?.path().to_owned()
    };
    let name = path
        .rsplit('/')
        .next()
        .filter(|v| !v.is_empty() && v.len() <= 200 && !v.contains(['\\', '\0', '\n', '\r']))
        .unwrap_or("attachment")
        .to_owned();
    Ok(Resource {
        reference: format!("media/{}", hex::encode(Sha256::digest(location.as_bytes()))),
        location,
        local,
        name,
    })
}

/// Parse HTML as data, rewrite media references, and discard executable/interactive elements.
/// Embedded remote players are links, never fetched or executed as if they were media files.
pub fn convert_html(
    html: &str,
    base: &Url,
    html_path: Option<&str>,
) -> Result<(String, Vec<Resource>)> {
    ensure!(html.len() <= MAX_HTML, "Article HTML exceeds 2 MiB");
    let converter = HtmlToMarkdown::builder()
        .skip_tags(vec![
            "script", "style", "form", "input", "button", "noscript", "object", "embed", "head",
        ])
        .add_handler(vec!["iframe"], |_: &dyn Handlers, element: Element| {
            let src = element
                .attrs
                .iter()
                .find(|a| a.name.local.as_ref() == "src")?;
            records::link("External embed (opens on its original site)", &src.value)
                .ok()
                .map(|link| format!("\n\n{link}\n\n").into())
        })
        .add_handler(
            vec!["video", "audio", "source"],
            |handlers: &dyn Handlers, element: Element| {
                let content = element
                    .attrs
                    .iter()
                    .find(|a| a.name.local.as_ref() == "src")
                    .map(|a| format!("[Media]({})", a.value));
                content
                    .map(Into::into)
                    .or_else(|| Some(handlers.walk_children(element.node)))
            },
        )
        .build();
    let tree = converter.html_to_tree(html)?;
    let mut queue = vec![(tree.clone(), 0usize)];
    let mut resources = BTreeMap::new();
    let mut count = 0;
    while let Some((node, depth)) = queue.pop() {
        count += 1;
        ensure!(
            count <= 50_000 && depth <= 128,
            "Article HTML is too complex"
        );
        if let NodeData::Element { name, attrs, .. } = &node.data {
            let tag = name.local.as_ref();
            if matches!(
                tag,
                "script"
                    | "style"
                    | "form"
                    | "input"
                    | "button"
                    | "noscript"
                    | "object"
                    | "embed"
                    | "head"
            ) {
                continue;
            }
            let mut attrs = attrs.borrow_mut();
            if tag == "img"
                && !attrs
                    .iter()
                    .any(|a| a.name.local.as_ref() == "src" && !a.value.is_empty())
            {
                if let Some(mut src) = attrs
                    .iter()
                    .find(|a| a.name.local.as_ref() == "data-src" && !a.value.is_empty())
                    .cloned()
                {
                    src.name.local = "src".into();
                    attrs.retain(|a| a.name.local.as_ref() != "src");
                    attrs.push(src);
                } else {
                    bail!("Image has no downloadable source; import needs the original media");
                }
            }
            let download = attrs.iter().any(|a| a.name.local.as_ref() == "download");
            let alt = attrs
                .iter()
                .find(|a| a.name.local.as_ref() == "data-attrs")
                .and_then(|a| serde_json::from_str::<serde_json::Value>(&a.value).ok())
                .and_then(|v| v.get("alt").and_then(|s| s.as_str()).map(str::to_owned));
            for attr in attrs.iter_mut() {
                let key = attr.name.local.as_ref();
                if tag == "img"
                    && key == "alt"
                    && attr.value.is_empty()
                    && let Some(alt) = &alt
                {
                    attr.value = alt.as_str().into();
                }
                if (matches!(tag, "img" | "video" | "audio" | "source") && key == "src")
                    || (tag == "a" && key == "href" && download)
                {
                    let item = resource(&attr.value, base, html_path)?;
                    attr.value = item.reference.as_str().into();
                    resources.insert(item.location.clone(), item);
                } else if (tag == "a" && key == "href") || (tag == "iframe" && key == "src") {
                    attr.value = base
                        .join(&attr.value)
                        .ok()
                        .filter(|url| {
                            matches!(url.scheme(), "http" | "https")
                                && url.username().is_empty()
                                && url.password().is_none()
                        })
                        .map(|url| url.to_string())
                        .unwrap_or_default()
                        .as_str()
                        .into();
                }
            }
        }
        queue.extend(
            node.children
                .borrow()
                .iter()
                .rev()
                .map(|child| (child.clone(), depth + 1)),
        );
    }
    ensure!(
        resources.len() <= mdt_core::document::MAX_ATTACHMENTS,
        "Article has more than 32 media files"
    );
    let body = converter.tree_to_markdown(&tree);
    ensure!(
        body.len() <= mdt_core::document::MAX_BODY,
        "Converted article exceeds 256 KiB"
    );
    Ok((body, resources.into_values().collect()))
}

#[derive(Debug)]
pub struct ArticleInput<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub html: &'a str,
    pub date: &'a str,
    pub url: &'a str,
    pub html_path: Option<&'a str>,
    pub feed_copy: bool,
    pub enclosures: Vec<String>,
}

pub fn prepare(base: &Url, input: ArticleInput<'_>) -> Result<Article> {
    let url = post_url(base, input.url)?;
    ensure!(
        !input.title.trim().is_empty() && input.title.len() <= 4096 && input.subtitle.len() <= 8192,
        "Invalid article title or subtitle"
    );
    let (markdown, mut resources) = convert_html(input.html, &url, input.html_path)?;
    let title = records::escape(&input.title.replace(['\r', '\n'], " "));
    let subtitle = if input.subtitle.is_empty() {
        String::new()
    } else {
        format!("{}\n\n", records::escape(input.subtitle))
    };
    let notice = if input.feed_copy { FEED_NOTICE } else { "" };
    let mut body = format!("# {title}\n\n{subtitle}{notice}{markdown}\n");
    for enclosure in input.enclosures {
        let item = resource(&enclosure, &url, input.html_path)?;
        if !resources
            .iter()
            .any(|existing| existing.location == item.location)
        {
            body.push_str(&format!("\n[Attached media]({})\n", item.reference));
            resources.push(item);
        }
    }
    ensure!(
        resources.len() <= mdt_core::document::MAX_ATTACHMENTS,
        "Article has more than 32 media files"
    );
    ensure!(
        body.len() <= mdt_core::document::MAX_BODY,
        "Article exceeds 256 KiB"
    );
    Ok(Article {
        body,
        source: Source {
            platform: "substack".into(),
            account: base.as_str().trim_end_matches('/').into(),
            post_id: url.path().trim_start_matches("/p/").into(),
            url: url.into(),
            created_at: input.date.into(),
        },
        timestamp: timestamp(input.date)?,
        resources,
        feed_copy: input.feed_copy,
    })
}

pub fn parse_feed(raw: &[u8], url: &Url) -> Result<(String, Vec<Result<Article>>)> {
    ensure!(raw.len() <= MAX_FEED, "Publication feed exceeds 12 MiB");
    let channel = rss::Channel::read_from(raw)?;
    ensure!(
        channel.items().len() <= 200,
        "Publication feed has too many entries"
    );
    let articles = channel
        .items()
        .iter()
        .map(|item| {
            prepare(
                url,
                ArticleInput {
                    title: item.title().unwrap_or("Untitled"),
                    subtitle: "",
                    html: item
                        .content()
                        .or(item.description())
                        .context("Feed entry has no article body")?,
                    date: item
                        .pub_date()
                        .context("Feed entry has no publication date")?,
                    url: item.link().context("Feed entry has no post URL")?,
                    html_path: None,
                    feed_copy: true,
                    enclosures: item
                        .enclosure()
                        .map(|e| vec![e.url().to_owned()])
                        .unwrap_or_default(),
                },
            )
        })
        .collect();
    Ok((channel.title().chars().take(256).collect(), articles))
}

#[derive(Debug, Deserialize)]
pub struct ExportRow {
    pub post_id: String,
    #[serde(default)]
    pub post_date: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub is_published: String,
    #[serde(default, alias = "post_url")]
    pub url: String,
    #[serde(default)]
    pub podcast_url: String,
}

pub struct Export {
    zip: ZipArchive<File>,
    names: BTreeMap<String, usize>,
    prefix: String,
    pub rows: Vec<ExportRow>,
    read_bytes: u64,
}
impl Export {
    pub fn open(path: &Path) -> Result<Self> {
        ensure!(
            path.metadata()?.len() <= 2 * 1024 * 1024 * 1024,
            "Select a Substack export ZIP up to 2 GiB"
        );
        let mut zip = ZipArchive::new(File::open(path)?)?;
        ensure!(zip.len() <= 100_000, "Archive has too many entries");
        let mut names = BTreeMap::new();
        for i in 0..zip.len() {
            let file = zip.by_index(i)?;
            ensure!(
                file.enclosed_name().is_some() && !file.name()?.contains('\\'),
                "Unsafe archive path"
            );
            ensure!(
                file.unix_mode().is_none_or(|m| m & 0o170000 != 0o120000),
                "Archive symlinks are unsupported"
            );
            ensure!(
                names.insert(file.name()?.into_owned(), i).is_none(),
                "Duplicate archive path"
            );
        }
        let candidates: Vec<_> = names
            .keys()
            .filter(|n| *n == "posts.csv" || n.ends_with("/posts.csv"))
            .cloned()
            .collect();
        ensure!(
            candidates.len() == 1,
            "Select a publication export with one posts.csv and its posts/ directory"
        );
        let prefix = candidates[0].strip_suffix("posts.csv").unwrap().to_owned();
        let mut export = Self {
            zip,
            names,
            prefix,
            rows: vec![],
            read_bytes: 0,
        };
        let csv = export.read(&candidates[0], MAX_CSV)?;
        let mut reader = csv::ReaderBuilder::new().from_reader(csv.as_slice());
        for row in reader.deserialize() {
            ensure!(export.rows.len() < 100_000, "Archive has too many posts");
            export.rows.push(row?);
        }
        ensure!(
            !export.rows.is_empty(),
            "Publication export contains no posts"
        );
        Ok(export)
    }
    fn read(&mut self, name: &str, limit: usize) -> Result<Vec<u8>> {
        ensure!(
            name.starts_with(&self.prefix),
            "Archive media leaves the publication directory"
        );
        let index = *self
            .names
            .get(name)
            .with_context(|| format!("Archive is missing {name}"))?;
        let file = self.zip.by_index(index)?;
        ensure!(
            file.size() <= limit as u64,
            "Archive entry exceeds size limit"
        );
        ensure!(
            self.read_bytes + file.size() <= 4 * 1024 * 1024 * 1024,
            "Expanded archive exceeds 4 GiB; split the export"
        );
        let mut bytes = Vec::new();
        file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() <= limit,
            "Expanded archive entry exceeds size limit"
        );
        self.read_bytes += bytes.len() as u64;
        ensure!(
            self.read_bytes <= 4 * 1024 * 1024 * 1024,
            "Expanded archive exceeds 4 GiB"
        );
        Ok(bytes)
    }
    pub fn article(&mut self, index: usize, base: &Url) -> Result<Option<Article>> {
        let row = &self.rows[index];
        if row.post_date.is_empty()
            || matches!(
                row.is_published.to_ascii_lowercase().as_str(),
                "false" | "0" | "no"
            )
        {
            return Ok(None);
        }
        ensure!(
            !row.post_id.is_empty()
                && row.post_id.len() <= 1024
                && !row.post_id.contains(['/', '\\', '\0']),
            "Invalid archive post ID"
        );
        let html_path = format!("{}posts/{}.html", self.prefix, row.post_id);
        let slug = row
            .post_id
            .split_once('.')
            .filter(|(id, _)| id.bytes().all(|b| b.is_ascii_digit()))
            .map_or(row.post_id.as_str(), |(_, slug)| slug);
        let url = if row.url.is_empty() {
            format!("/p/{slug}")
        } else {
            row.url.clone()
        };
        let (title, subtitle, date, podcast) = (
            row.title.clone(),
            row.subtitle.clone(),
            row.post_date.clone(),
            row.podcast_url.clone(),
        );
        let html = String::from_utf8(self.read(&html_path, MAX_HTML)?)?;
        prepare(
            base,
            ArticleInput {
                title: &title,
                subtitle: &subtitle,
                html: &html,
                date: &date,
                url: &url,
                html_path: Some(&html_path),
                feed_copy: false,
                enclosures: if podcast.is_empty() {
                    vec![]
                } else {
                    vec![podcast]
                },
            },
        )
        .map(Some)
    }
}

/// Only a complete record with all media is committed. Reimports are idempotent;
/// an author export may advance an existing feed copy through a private revision.
pub fn retain(
    store: &Store,
    article: Article,
    attachments: Vec<Attachment>,
) -> Result<Option<usize>> {
    let count = attachments.len();
    if let Some(root) =
        store.imported_source("substack", &article.source.account, &article.source.post_id)?
    {
        if article.feed_copy {
            return Ok(None);
        }
        let history = store.revision_history(&root.id, None)?;
        ensure!(
            !history.withdrawn,
            "This imported article was withdrawn; restore it explicitly as a new post if desired"
        );
        ensure!(
            history.heads.len() == 1 && !history.heads_truncated,
            "Imported article has conflicting revisions; resolve them before reimporting"
        );
        let current = store
            .get(&history.heads[0])?
            .context("Imported version is missing")?;
        let body = mdt_core::draft::embed_attachments(article.body, &attachments);
        if current.body == body && current.metadata.attachments == attachments {
            return Ok(None);
        }
        store.revise_locally(history.heads, body, attachments)?;
        Ok(Some(count))
    } else {
        Ok(store
            .import_source_with_media(article.body, article.source, attachments, article.timestamp)?
            .map(|_| count))
    }
}

impl Social {
    async fn substack_feed(&self, input: &str) -> Result<(Publication, Vec<Result<Article>>)> {
        let base = publication_url(input)?;
        let response = self.http.resource(base.join("feed")?.as_str()).await?;
        check_status(&response)?;
        let base = publication_url(response.url().as_str())?;
        let feed_url = response.url().to_string();
        let raw = read_limited(response, MAX_FEED).await?;
        let parsed_base = base.clone();
        let (title, articles) =
            tokio::task::spawn_blocking(move || parse_feed(&raw, &parsed_base)).await??;
        Ok((
            Publication {
                url: base.as_str().trim_end_matches('/').into(),
                feed_url,
                title,
                connected_at: mdt_core::now(),
            },
            articles,
        ))
    }
    pub async fn connect_substack(&self, input: &str) -> Result<Publication> {
        let guard = self.start()?;
        let (publication, _) = tokio::select! {
            _ = guard.1.cancelled() => bail!("Publication connection cancelled"),
            result = self.substack_feed(input) => result?,
        };
        self.update(|s| s.substack = Some(publication.clone()))?;
        Ok(publication)
    }
    pub fn disconnect_substack(&self) -> Result<()> {
        let _guard = self.start()?;
        self.update(|s| s.substack = None)
    }
    async fn substack_media(
        &self,
        item: &Resource,
        export: Option<Arc<Mutex<Export>>>,
    ) -> Result<Attachment> {
        if item.local {
            let export = export.context("Feed referenced unavailable local media")?;
            let item = item.clone();
            let store = self.store.clone();
            return tokio::task::spawn_blocking(move || {
                let bytes = export
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Archive lock poisoned"))?
                    .read(&item.location, mdt_core::media::MAX_BLOB as usize)?;
                let mut temp = store.blobs().temporary()?;
                temp.write_all(&bytes)?;
                let attachment = Attachment {
                    hash: hex::encode(Sha256::digest(&bytes)),
                    size: bytes.len() as u64,
                    mime: mime_guess::from_path(&item.name)
                        .first_or_octet_stream()
                        .to_string(),
                    name: item.name,
                };
                store.blobs().commit(temp, &attachment)?;
                Ok(attachment)
            })
            .await?;
        }
        let mut response = self.http.resource(&item.location).await?;
        check_status(&response)?;
        ensure!(
            response
                .content_length()
                .is_none_or(|n| n <= mdt_core::media::MAX_BLOB),
            "Substack media exceeds 50 MiB"
        );
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.split(';').next().unwrap().trim().to_ascii_lowercase())
            .unwrap_or_else(|| {
                mime_guess::from_path(&item.name)
                    .first_or_octet_stream()
                    .to_string()
            });
        ensure!(
            !matches!(mime.as_str(), "text/html" | "application/xhtml+xml"),
            "Media returned a web page instead of a file"
        );
        let temp = self.store.blobs().temporary()?;
        let mut file = tokio::fs::File::from_std(temp.as_file().try_clone()?);
        let mut hash = Sha256::new();
        let mut size = 0;
        while let Some(chunk) = response.chunk().await? {
            size += chunk.len() as u64;
            ensure!(
                size <= mdt_core::media::MAX_BLOB,
                "Substack media exceeds 50 MiB"
            );
            hash.update(&chunk);
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        drop(file);
        let attachment = Attachment {
            hash: hex::encode(hash.finalize()),
            name: item.name.clone(),
            mime,
            size,
        };
        attachment.validate()?;
        let store = self.store.clone();
        let saved = attachment.clone();
        tokio::task::spawn_blocking(move || store.blobs().commit(temp, &saved)).await??;
        Ok(attachment)
    }
    async fn substack_article(
        &self,
        mut article: Article,
        export: Option<Arc<Mutex<Export>>>,
        cancel: &CancellationToken,
    ) -> Result<Option<usize>> {
        if article.feed_copy
            && self.store.has_source(
                "substack",
                &article.source.account,
                &article.source.post_id,
            )?
        {
            return Ok(None);
        }
        let mut attachments = BTreeMap::new();
        let mut bytes = 0;
        for item in &article.resources {
            let attachment = tokio::select! {
                _ = cancel.cancelled() => bail!("Import paused"),
                result = self.substack_media(item, export.clone()) => result?,
            };
            if !attachments.contains_key(&attachment.hash) {
                bytes += attachment.size;
            }
            ensure!(
                bytes <= mdt_core::media::MAX_MEDIA_PER_POST,
                "Article media exceeds 100 MiB"
            );
            article.body = article
                .body
                .replace(&item.reference, &format!("media/{}", attachment.hash));
            attachments.insert(attachment.hash.clone(), attachment);
        }
        ensure!(!cancel.is_cancelled(), "Import paused");
        let store = self.store.clone();
        // A durable file/journal commit is a safe point: keep the job guard until it finishes.
        tokio::task::spawn_blocking(move || {
            retain(&store, article, attachments.into_values().collect())
        })
        .await?
    }
    async fn substack_step(
        &self,
        article: Result<Option<Article>>,
        export: Option<Arc<Mutex<Export>>>,
        cancel: &CancellationToken,
        progress: &mut Progress,
    ) -> Result<bool> {
        let result = match article {
            Ok(None) => {
                progress.skipped += 1;
                self.report(progress)?;
                return Ok(true);
            }
            Err(e) => Err(e),
            Ok(Some(article)) => self.substack_article(article, export, cancel).await,
        };
        match result {
            Ok(Some(media)) => {
                progress.imported += 1;
                progress.media += media;
            }
            Ok(None) => progress.duplicates += 1,
            Err(_) if cancel.is_cancelled() => return Ok(false),
            Err(error) => {
                progress.failed += 1;
                progress.detail = format!("Latest retry needed: {error}");
            }
        }
        self.report(progress)?;
        Ok(!cancel.is_cancelled())
    }
    pub async fn import_substack(
        &self,
        archive: Option<PathBuf>,
        publication: Option<String>,
    ) -> Result<Progress> {
        let guard = self.start()?;
        let url = publication
            .or_else(|| self.snapshot().ok()?.settings.substack.map(|p| p.url))
            .context("Connect a Substack publication or supply its publication URL")?;
        let base = publication_url(&url)?;
        let is_archive = archive.is_some();
        let mut progress = Progress {
            platform: if is_archive {
                "substack-archive"
            } else {
                "substack"
            }
            .into(),
            account: base.as_str().trim_end_matches('/').into(),
            status: "importing".into(),
            ..Default::default()
        };
        self.report(&progress)?;
        let result: Result<()> = async {
            if let Some(path) = archive {
                let export = tokio::task::spawn_blocking(move || Export::open(&path)).await??;
                let count = export.rows.len();
                let export = Arc::new(Mutex::new(export));
                for index in 0..count {
                    if guard.1.is_cancelled() {
                        break;
                    }
                    let source = export.clone();
                    let url = base.clone();
                    let article = tokio::task::spawn_blocking(move || {
                        source
                            .lock()
                            .map_err(|_| anyhow::anyhow!("Archive lock poisoned"))?
                            .article(index, &url)
                    })
                    .await?;
                    if !self
                        .substack_step(article, Some(export.clone()), &guard.1, &mut progress)
                        .await?
                    {
                        break;
                    }
                }
            } else {
                let (_, articles) = tokio::select! {
                    _ = guard.1.cancelled() => bail!("Feed import paused"),
                    result = self.substack_feed(&url) => result?,
                };
                for article in articles {
                    if !self
                        .substack_step(article.map(Some), None, &guard.1, &mut progress)
                        .await?
                    {
                        break;
                    }
                }
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            progress.status = "paused".into();
            progress.detail = error.to_string();
            self.report(&progress)?;
            return Err(error);
        }
        progress.status = if guard.1.is_cancelled() {
            "paused"
        } else if progress.failed > 0 {
            "partial"
        } else {
            "complete"
        }
        .into();
        let latest = progress.detail.clone();
        progress.detail = format!(
            "{} Saved locally; nothing was published. {} {}",
            if is_archive {
                "Exported articles imported; drafts and subscriber data excluded."
            } else {
                "Imported the public feed only; older and paid content may be absent or excerpted. Use the author export for complete history."
            },
            if progress.status == "paused" || progress.failed > 0 {
                "Repeat this import to resume or retry without duplicates."
            } else {
                "Export updates become private revisions; feed refreshes never replace full articles."
            },
            latest
        );
        self.report(&progress)?;
        Ok(progress)
    }
}
