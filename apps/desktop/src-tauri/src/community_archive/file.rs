//! Portable proof of what the cache stored. The disposable signer makes no
//! claim to be the profile owner or the author of the original tweet.
use super::{Tweet, valid_id};
use anyhow::{Context, Result, ensure};
use mdt_core::{Document, Identity, Source, document::MAX_FILE, library};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

const NAME: &str = "Community Archive cache";
const INVALID: &str = "Invalid Community Archive cache entry";

// The index retains only the locator and display hints that don't fit the
// signed X source. The body, handle, permalink and date come from the file.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub(super) id: String,
    document_id: String,
    account_id: String,
    name: String,
    reply_to: Option<String>,
}

fn external_id(value: &Value) -> Result<String> {
    value
        .as_str()
        .and_then(|s| s.strip_prefix("ca:"))
        .filter(|id| valid_id(id))
        .map(str::to_owned)
        .context(INVALID)
}

fn path(dir: &Path, id: &str) -> Result<PathBuf> {
    ensure!(valid_id(id), INVALID);
    ensure!(dir.symlink_metadata()?.is_dir(), INVALID);
    library::checked_path(dir, Path::new(&format!("{id}.mdt")))
}

pub(super) fn save(dir: &Path, signer: &Identity, post: &Value) -> Result<Record> {
    let id = external_id(&post["id"])?;
    let metadata = &post["metadata"];
    let account_id = external_id(&metadata["author"])?;
    let reply_to = match &metadata["reply_to"] {
        Value::Null => None,
        value => Some(external_id(value)?),
    };
    let name = metadata["name"].as_str().context(INVALID)?.to_owned();
    let mut source = Source::deserialize(&metadata["source"])?;
    ensure!(
        source.platform == "community-archive" && source.post_id == id,
        INVALID
    );
    let target = path(dir, &id)?;
    source.platform = "x".into();
    let document = Document::create_import(
        signer,
        NAME,
        post["body"].as_str().context(INVALID)?.to_owned(),
        source,
        Vec::new(),
        metadata["created_at"].as_u64().context(INVALID)?,
    )?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(document.to_markdown()?.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(target)?;
    Ok(Record {
        id,
        document_id: document.id,
        account_id,
        name,
        reply_to,
    })
}

pub(super) fn load(dir: &Path, record: &Record) -> Result<Value> {
    ensure!(
        valid_id(&record.account_id)
            && record.reply_to.as_deref().is_none_or(valid_id)
            && mdt_core::document::valid_id(&record.document_id),
        INVALID
    );
    let bytes = library::read_bounded(&path(dir, &record.id)?, MAX_FILE)?;
    let document = Document::from_markdown(std::str::from_utf8(&bytes)?)?;
    let metadata = document.metadata;
    let source = metadata.source.context(INVALID)?;
    ensure!(
        document.id == record.document_id
            && metadata.name == NAME
            && metadata.attachments.is_empty()
            && metadata.revision.is_none()
            && metadata.reply_to.is_none()
            && source.platform == "x"
            && source.post_id == record.id,
        INVALID
    );
    // Reuse the live projector so a local edit can never inject a custom URL,
    // remote attachment, or a signed MDT author into a Discover result.
    let post = Tweet {
        tweet_id: record.id.clone(),
        account_id: record.account_id.clone(),
        username: source.account.strip_prefix('@').map(str::to_owned),
        account_display_name: Some(record.name.clone()),
        created_at: source.created_at,
        full_text: document.body,
        reply_to_tweet_id: record.reply_to.clone(),
    }
    .into_post()
    .map_err(anyhow::Error::msg)?;
    let projected = &post["metadata"];
    ensure!(
        projected["created_at"] == metadata.created_at
            && projected["source"]["account"] == source.account
            && projected["source"]["url"] == source.url,
        INVALID
    );
    Ok(post)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sample(handle: Option<&str>) -> Value {
        Tweet {
            tweet_id: "9007199254740993".into(),
            account_id: "9007199254740995".into(),
            username: handle.map(str::to_owned),
            account_display_name: Some("Zoë".into()),
            created_at: "2024-01-01T01:00:00.123+01:00".into(),
            full_text: "Hello <world>\n+++\n![image](https://example.org)".into(),
            reply_to_tweet_id: Some("123".into()),
        }
        .into_post()
        .unwrap()
    }

    #[test]
    fn portable_import_round_trips_as_external_text() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let signer = Identity::generate();
        for handle in [Some("sample"), None] {
            let post = sample(handle);
            let record = save(dir.path(), &signer, &post)?;
            let file = dir.path().join("9007199254740993.mdt");
            let doc = library::read_post(&file)?;
            assert_eq!(doc.id, record.document_id);
            assert_eq!(doc.metadata.author, signer.public_key());
            assert_eq!(doc.metadata.name, "Community Archive cache");
            assert_eq!(doc.body, post["body"]);
            assert_eq!(doc.metadata.created_at, 1_704_067_200);
            let source = doc.metadata.source.unwrap();
            assert_eq!(source.platform, "x");
            assert_eq!(source.post_id, record.id);
            assert_eq!(source.url, post["metadata"]["source"]["url"]);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(fs::metadata(file)?.permissions().mode() & 0o077, 0);
            }
            let index = serde_json::to_vec(&record)?;
            assert_eq!(load(dir.path(), &serde_json::from_slice(&index)?)?, post);
        }
        Ok(())
    }

    #[test]
    fn rejects_replacement_tampering_and_unsafe_locators() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let signer = Identity::generate();
        let mut post = sample(None);
        let mut record = save(dir.path(), &signer, &post)?;
        let replacement = save(dir.path(), &signer, &post)?;
        assert!(load(dir.path(), &record).is_err());
        let file = path(dir.path(), &record.id)?;
        #[cfg(unix)]
        {
            let other = dir.path().join("other");
            fs::rename(&file, &other)?;
            std::os::unix::fs::symlink(&other, &file)?;
            assert!(load(dir.path(), &replacement).is_err());
            assert!(save(dir.path(), &signer, &post).is_err());
            fs::remove_file(&file)?;
            fs::rename(other, &file)?;
        }
        fs::write(&file, fs::read_to_string(&file)?.replace("Hello", "Edited"))?;
        assert!(load(dir.path(), &replacement).is_err());
        fs::write(&file, vec![0; MAX_FILE + 1])?;
        assert!(load(dir.path(), &replacement).is_err());
        for id in ["", "../1", "１", "123456789012345678901"] {
            record.id = id.into();
            post["id"] = format!("ca:{id}").into();
            post["metadata"]["source"]["post_id"] = id.into();
            assert!(save(dir.path(), &signer, &post).is_err());
            assert!(load(dir.path(), &record).is_err());
        }
        Ok(())
    }
}
