//! Private address-book storage. Never used by tracker serialization or AI tools.
use anyhow::{Context, Result, ensure};
use mdt_core::file_index::{Collection, FileIndex};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    pub uid: Option<String>,
    pub name: String,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
    pub bluesky: Vec<String>,
    pub x: Vec<String>,
}
#[derive(Default, Serialize)]
pub struct Summary {
    pub contacts: usize,
    pub emails: usize,
    pub phones: usize,
    pub public_handles: usize,
}
#[derive(Default, Serialize)]
pub struct Imported {
    pub added: usize,
    pub updated: usize,
    pub duplicates: usize,
    pub total: Summary,
}
pub struct Contacts(FileIndex);
const COLLECTIONS: &[Collection] = &[Collection {
    name: "contacts",
    columns: &["id", "data"],
    keys: 1,
    json: &["data"],
}];
impl Contacts {
    /// Explicit allowlist: the private identifier fields are never selected or returned.
    pub fn public_handles(&self, after: &str, limit: usize) -> Result<Vec<(String, String)>> {
        ensure!(after.len() <= 512, "Invalid public contact cursor");
        let mut stmt=self.0.read()?.prepare("SELECT 'bluesky' AS platform,j.value AS handle FROM contacts,json_each(contacts.data,'$.bluesky') j
            UNION SELECT 'x',j.value FROM contacts,json_each(contacts.data,'$.x') j ORDER BY platform,handle")?;
        let values = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        values
            .filter_map(|row| match row {
                Ok((platform, handle)) if format!("{platform}:{handle}").as_str() > after => {
                    Some(Ok((platform, handle)))
                }
                Ok(_) => None,
                Err(error) => Some(Err(error.into())),
            })
            .take(limit.clamp(1, 100))
            .collect()
    }
    pub fn open(root: &Path) -> Result<Self> {
        let db = FileIndex::open(
            root,
            "contacts",
            "private-contacts.sqlite",
            "CREATE TABLE IF NOT EXISTS contacts(id TEXT PRIMARY KEY,data TEXT NOT NULL);",
            COLLECTIONS,
        )?;
        Ok(Self(db))
    }
    pub fn rebuild(&self) -> Result<()> {
        self.0.rebuild()
    }
    pub fn summary(&self) -> Result<Summary> {
        let values:(i64,i64,i64,i64)=self.0.read()?.query_row("SELECT count(*),coalesce(sum(json_array_length(json_extract(data,'$.emails'))),0),coalesce(sum(json_array_length(json_extract(data,'$.phones'))),0),coalesce(sum(json_array_length(json_extract(data,'$.bluesky'))+json_array_length(json_extract(data,'$.x'))),0) FROM contacts",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
        Ok(Summary {
            contacts: values.0 as usize,
            emails: values.1 as usize,
            phones: values.2 as usize,
            public_handles: values.3 as usize,
        })
    }
    pub fn import(&mut self, raw: &str) -> Result<Imported> {
        let contacts = parse_vcards(raw)?;
        let mut result = self.0.write(|tx| {
            let mut result = Imported::default();
            for contact in contacts {
                let data = serde_json::to_string(&contact)?;
                // This hash is a private local deduplication key, never a discovery token.
                let id = hex::encode(Sha256::digest(
                    contact.uid.as_deref().unwrap_or(&data).as_bytes(),
                ));
                let old: Option<String> = tx
                    .query_row("SELECT data FROM contacts WHERE id=?", [&id], |r| r.get(0))
                    .optional()?;
                match old {
                    None => result.added += 1,
                    Some(old) if serde_json::from_str::<Contact>(&old)? == contact => {
                        result.duplicates += 1;
                        continue;
                    }
                    Some(_) => result.updated += 1,
                };
                tx.execute(
                "INSERT INTO contacts VALUES(?,?) ON CONFLICT(id) DO UPDATE SET data=excluded.data",
                params![id, data],
            )?;
            }
            let count: i64 = tx.query_row("SELECT count(*) FROM contacts", [], |r| r.get(0))?;
            ensure!(
                count <= 50_000,
                "Local address-book limit reached (50,000 contacts)"
            );
            Ok(result)
        })?;
        result.total = self.summary()?;
        Ok(result)
    }
}
fn text(raw: &str) -> Result<String> {
    let mut value = String::new();
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n' | 'N') => value.push('\n'),
                Some(c @ ('\\' | ',' | ';')) => value.push(c),
                _ => anyhow::bail!("Unsupported vCard escape"),
            }
        } else {
            value.push(ch);
        }
    }
    ensure!(value.len() <= 1024, "Contact field exceeds limit");
    Ok(value)
}
fn split_property(line: &str) -> Result<(&str, &str)> {
    let mut quoted = false;
    for (index, ch) in line.char_indices() {
        if ch == '"' {
            quoted = !quoted;
        } else if ch == ':' && !quoted {
            return Ok((&line[..index], &line[index + 1..]));
        }
    }
    anyhow::bail!("Invalid vCard property")
}
fn unique(values: &mut Vec<String>) {
    *values = std::mem::take(values)
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
}
pub fn parse_vcards(raw: &str) -> Result<Vec<Contact>> {
    ensure!(
        raw.len() <= 10 * 1024 * 1024,
        "Contacts export exceeds 10 MiB"
    );
    let mut lines: Vec<String> = vec![];
    for line in raw.trim_start_matches('\u{feff}').lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with([' ', '\t']) {
            let last = lines.last_mut().context("Invalid folded vCard line")?;
            last.push_str(&line[1..]);
            ensure!(last.len() <= 1024 * 1024, "vCard property exceeds limit");
        } else {
            lines.push(line.into());
        }
    }
    let mut cards = vec![];
    let mut current: Option<Contact> = None;
    let mut version = false;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (property, value) = split_property(&line)?;
        let name = property
            .split(';')
            .next()
            .unwrap_or_default()
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_uppercase();
        if name == "BEGIN" {
            ensure!(
                value.eq_ignore_ascii_case("VCARD") && current.is_none(),
                "Invalid vCard boundary"
            );
            current = Some(Contact::default());
            version = false;
            continue;
        }
        if name == "END" {
            ensure!(
                value.eq_ignore_ascii_case("VCARD") && version,
                "Use vCard 3.0 or 4.0"
            );
            let mut card = current.take().context("Invalid vCard boundary")?;
            unique(&mut card.emails);
            unique(&mut card.phones);
            unique(&mut card.bluesky);
            unique(&mut card.x);
            ensure!(
                card.emails.len() <= 20
                    && card.phones.len() <= 20
                    && card.bluesky.len() <= 20
                    && card.x.len() <= 20,
                "Contact has too many identifiers"
            );
            cards.push(card);
            ensure!(
                cards.len() <= 10_000,
                "Import at most 10,000 contacts at a time"
            );
            continue;
        }
        let card = current.as_mut().context("Property outside vCard")?;
        if name == "VERSION" {
            ensure!(matches!(value, "3.0" | "4.0"), "Use vCard 3.0 or 4.0");
            version = true;
            continue;
        }
        if !matches!(
            name.as_str(),
            "FN" | "UID" | "EMAIL" | "TEL" | "X-SOCIALPROFILE" | "URL" | "IMPP"
        ) {
            continue;
        }
        ensure!(
            !property.to_uppercase().contains("ENCODING="),
            "Encoded contact fields are unsupported; export UTF-8 vCard 3.0 or 4.0"
        );
        let value = text(value)?;
        match name.as_str() {
            "FN" => card.name = value,
            "UID" => card.uid = (!value.is_empty()).then_some(value),
            "EMAIL" => {
                let value = value.trim().trim_start_matches("mailto:");
                if !value.is_empty() {
                    card.emails.push(value.into());
                }
            }
            "TEL" => {
                let value = value.trim().trim_start_matches("tel:");
                if !value.is_empty() {
                    card.phones.push(value.into());
                }
            }
            _ => {
                if let Ok(url) = url::Url::parse(&value)
                    && matches!(url.scheme(), "http" | "https")
                {
                    let path = url.path().trim_matches('/');
                    if url.host_str() == Some("bsky.app") {
                        if let Some(handle) = path.strip_prefix("profile/")
                            && crate::identity::valid_handle(handle)
                        {
                            card.bluesky.push(handle.to_lowercase());
                        }
                    } else if matches!(
                        url.host_str(),
                        Some("twitter.com" | "www.twitter.com" | "x.com" | "www.x.com")
                    ) && crate::aliases::x_hash(path).is_ok()
                    {
                        card.x.push(path.to_lowercase());
                    }
                }
            }
        }
    }
    ensure!(current.is_none(), "Incomplete vCard");
    ensure!(!cards.is_empty(), "No contacts found in this vCard export");
    Ok(cards)
}
