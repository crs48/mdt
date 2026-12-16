use crate::{
    http::public_url,
    identity::{valid_did, valid_handle},
};
use anyhow::{Context, Result, ensure};
use mdt_core::Source;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct Media {
    pub url: String,
    pub name: String,
    pub mime: String,
    pub size: Option<u64>,
    pub cid: Option<String>,
}
#[derive(Debug, Clone)]
pub struct Record {
    pub body: String,
    pub source: Source,
    pub timestamp: u64,
    pub media: Vec<Media>,
}

pub fn escape(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            if "\\`*_{}[]<>#~!-+.|()$".contains(c) {
                vec!['\\', c]
            } else {
                vec![c]
            }
        })
        .collect()
}
pub fn link(label: &str, url: &str) -> Result<String> {
    // A document link is not fetched by the importer. Preserve HTTP and fragments;
    // network requests separately require public HTTPS and validated DNS addresses.
    let parsed = url::Url::parse(url)?;
    ensure!(
        matches!(parsed.scheme(), "http" | "https")
            && parsed.host().is_some()
            && parsed.username().is_empty()
            && parsed.password().is_none(),
        "Unsupported source link"
    );
    let url = parsed.as_str().replace('>', "%3E").replace('<', "%3C");
    Ok(format!("[{}](<{url}>)", escape(label)))
}
pub fn timestamp(raw: &str) -> Result<u64> {
    let date = chrono::DateTime::parse_from_rfc3339(raw)
        .or_else(|_| chrono::DateTime::parse_from_str(raw, "%a %b %d %H:%M:%S %z %Y"))?;
    ensure!(
        date.timestamp() > 0 && date.timestamp() as u64 <= mdt_core::now() + 300,
        "Invalid source timestamp"
    );
    Ok(date.timestamp() as u64)
}
pub fn at_post_url(uri: &str) -> Option<String> {
    let path = uri.strip_prefix("at://")?;
    let mut segments = path.split('/');
    let did = segments.next()?;
    if !valid_did(did) || segments.next()? != "app.bsky.feed.post" {
        return None;
    }
    let key = segments.next()?;
    if key.is_empty()
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-~:".contains(&b))
        || segments.next().is_some()
    {
        return None;
    }
    Some(format!("https://bsky.app/profile/{did}/post/{key}"))
}
fn field<'a>(data: &'a Value, name: &str) -> Result<&'a str> {
    data[name]
        .as_str()
        .with_context(|| format!("Source post is missing {name}"))
}
fn extension(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "video/mp4" => "mp4",
        "text/vtt" => "vtt",
        _ => "bin",
    }
}
fn blob_media(blob: &Value, pds: &str, did: &str, index: usize) -> Result<Media> {
    let cid = blob
        .pointer("/ref/$link")
        .and_then(Value::as_str)
        .context("Missing media CID")?;
    ensure!(
        cid.len() <= 256 && cid.bytes().all(|c| c.is_ascii_alphanumeric()),
        "Invalid media CID"
    );
    let mime = field(blob, "mimeType")?;
    let mut url = public_url(&format!("{pds}/xrpc/com.atproto.sync.getBlob"))?;
    url.query_pairs_mut()
        .extend_pairs([("did", did), ("cid", cid)]);
    Ok(Media {
        url: url.into(),
        name: format!("bluesky-{index}.{}", extension(mime)),
        mime: mime.into(),
        size: blob["size"].as_u64(),
        cid: Some(cid.into()),
    })
}

pub fn bluesky(record: &Value, did: &str, pds: &str) -> Result<Record> {
    let uri = field(record, "uri")?;
    ensure!(
        uri.starts_with(&format!("at://{did}/app.bsky.feed.post/")),
        "Post belongs to a different Bluesky account"
    );
    let value = &record["value"];
    let raw = field(value, "text")?;
    let mut spans = Vec::new();
    for facet in value["facets"].as_array().into_iter().flatten() {
        let Some(start) = facet
            .pointer("/index/byteStart")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
        else {
            continue;
        };
        let Some(end) = facet
            .pointer("/index/byteEnd")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
        else {
            continue;
        };
        let Some(label) = raw.get(start..end).filter(|_| end > start) else {
            continue;
        };
        for feature in facet["features"].as_array().into_iter().flatten() {
            let url = match feature["$type"].as_str() {
                Some("app.bsky.richtext.facet#link") => feature["uri"].as_str().map(str::to_owned),
                Some("app.bsky.richtext.facet#mention")
                    if label.strip_prefix('@').is_some_and(valid_handle) =>
                {
                    feature["did"]
                        .as_str()
                        .filter(|d| valid_did(d))
                        .map(|d| format!("https://bsky.app/profile/{d}"))
                }
                _ => None,
            };
            if let Some(rendered) = url.and_then(|u| link(label, &u).ok()) {
                spans.push((start, end, rendered));
                break;
            }
        }
    }
    spans.sort_by_key(|s| s.0);
    let mut body = String::new();
    let mut offset = 0;
    for (start, end, rendered) in spans {
        if start < offset {
            continue;
        }
        body.push_str(&escape(&raw[offset..start]));
        body.push_str(&rendered);
        offset = end;
    }
    body.push_str(&escape(&raw[offset..]));
    if let Some(parent) = value
        .pointer("/reply/parent/uri")
        .and_then(Value::as_str)
        .and_then(at_post_url)
    {
        body.push_str(&format!("\n\nReply to {}", link("original post", &parent)?));
    }
    let embed = &value["embed"];
    let media_embed = if embed["$type"] == "app.bsky.embed.recordWithMedia" {
        &embed["media"]
    } else {
        embed
    };
    let mut media = Vec::new();
    for image in media_embed["images"].as_array().into_iter().flatten() {
        media.push(blob_media(&image["image"], pds, did, media.len() + 1)?);
        if let Some(alt) = image["alt"].as_str().filter(|s| !s.is_empty()) {
            body.push_str(&format!("\n\nImage: {}", escape(alt)));
        }
    }
    if media_embed.get("video").is_some() {
        media.push(blob_media(
            &media_embed["video"],
            pds,
            did,
            media.len() + 1,
        )?);
    }
    for caption in media_embed["captions"].as_array().into_iter().flatten() {
        media.push(blob_media(&caption["file"], pds, did, media.len() + 1)?);
    }
    if let Some(external) = media_embed.get("external") {
        if let Some(url) = external["uri"].as_str() {
            body.push_str(&format!(
                "\n\n{}",
                link(external["title"].as_str().unwrap_or(url), url)?
            ));
        }
        if external.get("thumb").is_some() {
            media.push(blob_media(&external["thumb"], pds, did, media.len() + 1)?);
        }
    }
    let quote = if embed["$type"] == "app.bsky.embed.recordWithMedia" {
        embed.pointer("/record/record/uri")
    } else {
        embed.pointer("/record/uri")
    };
    if let Some(url) = quote.and_then(Value::as_str).and_then(at_post_url) {
        body.push_str(&format!("\n\nQuote: {}", link("original post", &url)?));
    }
    let date = field(value, "createdAt")?;
    if body.trim().is_empty() && media.is_empty() {
        body = "[Empty source post]".into();
    }
    Ok(Record {
        body,
        timestamp: timestamp(date)?,
        media,
        source: Source {
            platform: "bluesky".into(),
            account: did.into(),
            post_id: uri.into(),
            url: at_post_url(uri).context("Invalid source post URI")?,
            created_at: date.into(),
        },
    })
}

pub fn x(tweet: &Value, account: &str, includes: &Value, archive: bool) -> Result<Record> {
    let id = field(tweet, if archive { "id_str" } else { "id" })?;
    ensure!(
        !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()),
        "Invalid source post ID"
    );
    if let Some(author) = tweet["author_id"].as_str() {
        ensure!(author == account, "Post belongs to a different X account");
    }
    let text = tweet
        .pointer("/note_tweet/text")
        .and_then(Value::as_str)
        .or_else(|| tweet["full_text"].as_str())
        .or_else(|| tweet["text"].as_str())
        .context("X post has no text")?;
    let entities = tweet
        .pointer("/note_tweet/entities")
        .unwrap_or(&tweet["entities"]);
    let mut body = crate::aliases::imported_text(text, entities);
    for entity in entities["urls"].as_array().into_iter().flatten() {
        if let (Some(short), Some(expanded)) =
            (entity["url"].as_str(), entity["expanded_url"].as_str())
            && let Ok(rendered) = link(expanded, expanded)
        {
            body = body.replace(&escape(short), &rendered);
        }
    }
    // Legacy X aliases never become canonical Bluesky mentions by guessing handles.
    let mut media = Vec::new();
    let media_records: Vec<&Value> = if archive {
        tweet
            .pointer("/extended_entities/media")
            .or_else(|| tweet.pointer("/entities/media"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .collect()
    } else {
        let keys = tweet
            .pointer("/attachments/media_keys")
            .and_then(Value::as_array);
        let mut found = Vec::new();
        for key in keys.into_iter().flatten() {
            found.push(
                includes["media"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|m| m["media_key"] == *key)
                    .context("X omitted an attached media record; retry the import")?,
            );
        }
        found
    };
    for item in media_records {
        let (url, mime) = if item["type"] == "photo" {
            (
                item["media_url_https"]
                    .as_str()
                    .or_else(|| item["url"].as_str())
                    .context("Missing X image URL")?,
                "image/jpeg",
            )
        } else {
            let variants = item
                .pointer("/video_info/variants")
                .unwrap_or(&item["variants"]);
            let variant = variants
                .as_array()
                .context("Missing video variants")?
                .iter()
                .filter(|v| v["content_type"] == "video/mp4")
                .max_by_key(|v| {
                    // ZIP exports often encode bitrates as decimal strings.
                    [&v["bit_rate"], &v["bitrate"]]
                        .into_iter()
                        .find_map(|b| b.as_u64().or_else(|| b.as_str()?.parse().ok()))
                        .unwrap_or(0)
                })
                .context("X did not provide a downloadable MP4")?;
            (field(variant, "url")?, "video/mp4")
        };
        let parsed = public_url(url)?;
        let filename = parsed
            .path_segments()
            .and_then(|mut s| s.next_back())
            .filter(|s| !s.is_empty())
            .unwrap_or("media.bin");
        let mime = if filename.ends_with(".png") {
            "image/png"
        } else if filename.ends_with(".webp") {
            "image/webp"
        } else {
            mime
        };
        media.push(Media {
            url: url.into(),
            name: format!("{id}-{filename}"),
            mime: mime.into(),
            size: None,
            cid: None,
        });
    }
    let parent = tweet["in_reply_to_status_id_str"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| {
            tweet["referenced_tweets"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["type"] == "replied_to")
                .and_then(|r| r["id"].as_str())
                .map(str::to_owned)
        });
    if let Some(parent) = parent {
        body.push_str(&format!(
            "\n\nReply to {}",
            link("original post", &format!("https://x.com/i/status/{parent}"))?
        ));
    }
    let quote = tweet["quoted_status_id_str"].as_str().or_else(|| {
        tweet["referenced_tweets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["type"] == "quoted")
            .and_then(|r| r["id"].as_str())
    });
    if let Some(quote) = quote {
        body.push_str(&format!(
            "\n\nQuote: {}",
            link("original post", &format!("https://x.com/i/status/{quote}"))?
        ));
    }
    let date = field(tweet, "created_at")?;
    Ok(Record {
        body,
        timestamp: timestamp(date)?,
        media,
        source: Source {
            platform: "x".into(),
            account: account.into(),
            post_id: id.into(),
            url: format!("https://x.com/i/status/{id}"),
            created_at: date.into(),
        },
    })
}
