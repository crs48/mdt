use crate::{records, service::Progress};
use anyhow::{Context, Result, ensure};
use mdt_core::{Attachment, Store};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{Read, Write},
    path::Path,
    sync::Arc,
};
use tokio_util::sync::CancellationToken;
use zip::ZipArchive;

fn script(zip: &mut ZipArchive<File>, index: usize, limit: u64) -> Result<Value> {
    let file = zip.by_index(index)?;
    ensure!(file.size() <= limit, "Archive data file exceeds size limit");
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= limit,
        "Archive data file exceeds size limit"
    );
    let text = std::str::from_utf8(&bytes)?
        .trim_start_matches('\u{feff}')
        .trim();
    let json = if text.starts_with('[') {
        text
    } else {
        let (prefix, body) = text
            .split_once('=')
            .context("Unrecognized X archive data")?;
        ensure!(
            prefix.trim().starts_with("window.YTD.")
                && prefix
                    .trim()
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._".contains(&c)),
            "Unrecognized X archive assignment"
        );
        body.trim()
    };
    Ok(serde_json::from_str(json.trim_end_matches(';').trim_end())?)
}

pub fn import(
    store: Arc<Store>,
    path: &Path,
    expected: Option<&str>,
    cancel: &CancellationToken,
    report: impl Fn(&Progress) -> Result<()>,
) -> Result<Progress> {
    ensure!(
        path.metadata()?.len() <= 2 * 1024 * 1024 * 1024,
        "Select an X archive ZIP up to 2 GiB"
    );
    let mut zip = ZipArchive::new(File::open(path)?)?;
    ensure!(zip.len() <= 100_000, "Archive has too many entries");
    let names: Vec<String> = zip
        .file_names()
        .map(|name| name.map(|n| n.into_owned()))
        .collect::<Result<_, _>>()?;
    let account_index = names
        .iter()
        .position(|n| n.ends_with("/data/account.js") || n == "data/account.js")
        .context("This ZIP has no data/account.js; select the complete X archive")?;
    let account = script(&mut zip, account_index, 1024 * 1024)?;
    let id = account
        .pointer("/0/account/accountId")
        .and_then(Value::as_str)
        .context("Archive has no X account ID")?;
    ensure!(
        !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()),
        "Invalid archive account ID"
    );
    ensure!(
        expected.is_none_or(|expected| id == expected),
        "This archive belongs to a different account than the connected X account"
    );
    let mut progress = Progress {
        platform: "x-archive".into(),
        account: id.into(),
        status: "importing".into(),
        ..Default::default()
    };
    let scripts: Vec<usize> = names
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let base = n.rsplit('/').next()?;
            let data = n == &format!("data/{base}") || n.ends_with(&format!("/data/{base}"));
            (data
                && (base == "tweets.js"
                    || base == "tweet.js"
                    || (base.starts_with("tweets-part")
                        && base.ends_with(".js")
                        && base[11..base.len() - 3].bytes().all(|b| b.is_ascii_digit()))))
            .then_some(i)
        })
        .collect();
    ensure!(!scripts.is_empty(), "This archive has no tweet data files");
    let mut files = HashMap::new();
    for (i, name) in names.iter().enumerate() {
        // X has used both singular and plural media directories. Only match
        // files directly in those directories, never a directory entry.
        let mut parts = name.rsplit('/');
        if let Some(base) = parts.next().filter(|s| !s.is_empty())
            && matches!(parts.next(), Some("tweet_media" | "tweets_media"))
            && parts.next() == Some("data")
        {
            ensure!(
                files.insert(base.to_owned(), i).is_none(),
                "Archive has ambiguous media filenames"
            );
        }
    }
    let mut total_script = 0u64;
    for index in scripts {
        total_script += zip.by_index(index)?.size();
        ensure!(
            total_script <= 128 * 1024 * 1024,
            "Archive tweet JSON exceeds 128 MiB"
        );
        let data = script(&mut zip, index, 64 * 1024 * 1024)?;
        for wrapper in data.as_array().context("Invalid archive tweet array")? {
            if cancel.is_cancelled() {
                progress.status = "paused".into();
                progress.detail =
                    "Archive import paused; select the same ZIP to resume without duplicates."
                        .into();
                report(&progress)?;
                return Ok(progress);
            }
            let tweet = &wrapper["tweet"];
            // Retweets are another author's words, not authored history.
            if tweet.get("retweeted_status").is_some()
                || tweet["full_text"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("RT @"))
            {
                continue;
            }
            let result = (|| -> Result<Option<usize>> {
                let record = records::x(tweet, id, &Value::Null, true)?;
                if store.has_source("x", id, &record.source.post_id)? {
                    return Ok(None);
                }
                ensure!(
                    record.media.len() <= 8,
                    "Source post has more than eight attachments"
                );
                let mut attachments = BTreeMap::new();
                for media in record.media {
                    let index = *files
                        .get(&media.name)
                        .with_context(|| format!("Archive is missing {}", media.name))?;
                    let mut file = zip.by_index(index)?;
                    ensure!(
                        file.size() <= mdt_core::media::MAX_BLOB,
                        "Archive media exceeds 50 MiB"
                    );
                    let mut temp = store.blobs().temporary()?;
                    let mut digest = Sha256::new();
                    let mut size = 0;
                    let mut buffer = [0u8; 64 * 1024];
                    loop {
                        ensure!(!cancel.is_cancelled(), "Archive import paused");
                        let read = file.read(&mut buffer)?;
                        if read == 0 {
                            break;
                        }
                        size += read as u64;
                        ensure!(
                            size <= mdt_core::media::MAX_BLOB,
                            "Archive media exceeds 50 MiB"
                        );
                        temp.write_all(&buffer[..read])?;
                        digest.update(&buffer[..read]);
                    }
                    let attachment = Attachment {
                        hash: hex::encode(digest.finalize()),
                        name: media.name,
                        mime: media.mime,
                        size,
                    };
                    store.blobs().commit(temp, &attachment)?;
                    attachments.insert(attachment.hash.clone(), attachment);
                }
                let count = attachments.len();
                Ok(store
                    .import_source_with_media(
                        record.body,
                        record.source,
                        attachments.into_values().collect(),
                        record.timestamp,
                    )?
                    .map(|_| count))
            })();
            match result {
                Ok(Some(n)) => {
                    progress.imported += 1;
                    progress.media += n;
                }
                Ok(None) => progress.duplicates += 1,
                Err(error) => {
                    progress.failed += 1;
                    progress.detail =
                        format!("{} posts need retry. Latest: {error}", progress.failed);
                }
            }
            if (progress.imported + progress.failed + progress.duplicates).is_multiple_of(25) {
                report(&progress)?;
            }
        }
    }
    progress.status = if progress.failed == 0 {
        "complete"
    } else {
        "partial"
    }
    .into();
    let failures = if progress.failed > 0 {
        format!(" {}", progress.detail)
    } else {
        String::new()
    };
    progress.detail = format!(
        "Archive imported locally; account attribution comes from the archive.{failures} Repeat with the same ZIP to retry missing posts without duplicates."
    );
    report(&progress)?;
    Ok(progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zip::{ZipWriter, write::SimpleFileOptions};

    #[test]
    fn archive_imports_plural_media_directory_and_uses_mp4_not_poster() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("archive.zip");
        let mut zip = ZipWriter::new(File::create(&path)?);
        let options = SimpleFileOptions::default();
        zip.start_file("data/account.js", options)?;
        zip.write_all(br#"[{"account":{"accountId":"123"}}]"#)?;
        zip.start_file("data/tweets.js", options)?;
        let posts = json!([{"tweet":{
            "id_str":"456","full_text":"My clip","created_at":"2018-10-11T20:19:24Z",
            "extended_entities":{"media":[{
                "type":"video","media_url_https":"https://pbs.twimg.com/media/poster.jpg",
                "video_info":{"variants":[
                    {"content_type":"video/mp4","bitrate":"100","url":"https://video.twimg.com/clip.mp4?tag=12"},
                    {"content_type":"video/mp4","bitrate":"90","url":"https://video.twimg.com/low.mp4"},
                    {"content_type":"application/x-mpegURL","url":"https://video.twimg.com/clip.m3u8"}
                ]}
            }]}
        }}]);
        write!(zip, "window.YTD.tweets.part0 = {posts};")?;
        zip.add_directory("data/tweets_media/", options)?;
        zip.start_file("data/tweets_media/456-poster.jpg", options)?;
        zip.write_all(b"poster")?;
        zip.start_file("data/tweets_media/456-clip.mp4", options)?;
        zip.write_all(b"clip")?;
        zip.finish()?;
        let store = Arc::new(Store::open(&dir.path().join("profile"))?);
        let result = import(
            store.clone(),
            &path,
            None,
            &CancellationToken::new(),
            |_| Ok(()),
        )?;
        assert_eq!((result.imported, result.media, result.failed), (1, 1, 0));
        let feed = store.feed(None, false, None)?;
        let media = &feed.posts[0].metadata.attachments[0];
        assert_eq!(media.name, "456-clip.mp4");
        assert_eq!(media.mime, "video/mp4");
        assert_eq!(std::fs::read(store.blobs().path(&media.hash)?)?, b"clip");
        assert!(store.public_page(0)?.posts.is_empty());
        Ok(())
    }
}
