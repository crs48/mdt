//! A signed public profile is independent of a user's local address book.
use crate::{Document, Store, document::valid_id, settings};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Link {
    pub label: String,
    pub url: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Recommendation {
    pub name: String,
    pub author: String,
    pub url: String,
    pub note: String,
    pub start: String,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hosting {
    #[default]
    Pages,
    Scheduled,
    Live,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Mdt,
    Paper,
    Night,
    Studio,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub url: String,
    pub bio: String,
    pub about: String,
    pub avatar: String,
    pub theme: Theme,
    pub hosting: Hosting,
    pub pin: String,
    pub links: Vec<Link>,
    pub recommendations: Vec<Recommendation>,
}

fn web_url(value: &str) -> bool {
    value.len() <= 2048
        && value.starts_with("https://")
        && url::Url::parse(value)
            .is_ok_and(|u| u.has_host() && u.username().is_empty() && u.password().is_none())
}

impl Settings {
    pub fn validate(&self, owner: &str) -> Result<()> {
        ensure!(
            self.url.is_empty() || (web_url(&self.url) && !self.url.contains(['?', '#'])),
            "Enter an HTTPS site address without a query or fragment"
        );
        ensure!(
            self.bio.len() <= 600 && self.about.len() <= 32_768,
            "Shorten the bio or About page"
        );
        ensure!(
            self.pin.is_empty() || valid_id(&self.pin),
            "Invalid pinned post"
        );
        if !self.avatar.is_empty() {
            use base64::{Engine, engine::general_purpose::STANDARD};
            ensure!(
                self.avatar.len() <= 280_000
                    && self
                        .avatar
                        .strip_prefix("data:image/jpeg;base64,")
                        .and_then(|data| STANDARD.decode(data).ok())
                        .is_some_and(|b| b.starts_with(&[255, 216, 255])),
                "Choose a JPEG avatar under 200 KB"
            );
        }
        ensure!(
            self.links.len() <= 32
                && self
                    .links
                    .iter()
                    .all(|l| !l.label.trim().is_empty() && l.label.len() <= 100 && web_url(&l.url)),
            "Provide a name and HTTPS address for each link (up to 32)"
        );
        ensure!(
            self.recommendations.len() <= 32,
            "Choose up to 32 recommendations"
        );
        let mut seen = HashSet::new();
        for rec in &self.recommendations {
            ensure!(
                !rec.name.trim().is_empty()
                    && rec.name.len() <= 80
                    && !rec.note.trim().is_empty()
                    && rec.note.len() <= 1600,
                "Include a name and a short personal note for each recommendation"
            );
            ensure!(
                (rec.url.is_empty() || web_url(&rec.url))
                    && (rec.start.is_empty() || web_url(&rec.start)),
                "Use HTTPS addresses for recommendations"
            );
            ensure!(
                !rec.url.is_empty() || !rec.author.is_empty(),
                "Provide a website or an MDT author key"
            );
            ensure!(
                rec.author.is_empty() || (valid_id(&rec.author) && rec.author != owner),
                "Choose another MDT author"
            );
            ensure!(
                seen.insert(if rec.author.is_empty() {
                    &rec.url
                } else {
                    &rec.author
                }),
                "This person is already recommended"
            );
        }
        Ok(())
    }
}

impl Store {
    pub fn site_settings(&self) -> Result<Settings> {
        let _writer = self.connection()?;
        settings::load(self.root(), "website", Settings::default)
    }

    pub fn save_site_settings(&self, site: &Settings) -> Result<()> {
        site.validate(&self.identity().public_key())?;
        let _writer = self.connection()?;
        settings::save(self.root(), "website", site)
    }

    /// Only native public originals and their verified public heads. A circle
    /// revision may omit its directive, so also require the original audience.
    pub fn site_posts(&self) -> Result<Vec<Document>> {
        let author = self.identity().public_key();
        let db = self.connection()?;
        let mut stmt = db.prepare(
            "SELECT p.id, p.data FROM posts p
             JOIN public_log l ON l.post_id=p.id
             JOIN revision_nodes n ON n.id=p.id AND n.status='verified'
             JOIN post_audiences a ON a.post_id=p.id AND a.circle_id IS NULL
             JOIN post_audiences origin ON origin.post_id=n.root AND origin.circle_id IS NULL
             JOIN public_log root_log ON root_log.post_id=n.root
             JOIN posts original ON original.id=n.root
             WHERE p.author=? AND a.root_id=n.root AND origin.parent_id IS NULL
             AND json_extract(original.data,'$.metadata.source') IS NULL
             AND json_extract(p.data,'$.metadata.source') IS NULL
             AND json_extract(p.data,'$.metadata.reply_to') IS NULL
             AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
             AND NOT EXISTS(SELECT 1 FROM revision_edges e JOIN revision_nodes child ON child.id=e.child
                           JOIN public_log visible ON visible.post_id=child.id
                           WHERE e.parent=p.id AND child.status='verified')
             ORDER BY p.created DESC,p.id DESC"
        )?;
        let mut posts = Vec::new();
        let mut total = 0;
        for row in stmt.query_map([&author], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })? {
            let (id, raw) = row?;
            let cached: Document = serde_json::from_str(&raw)?;
            if [
                "[Like](mdt://post/",
                "[Bookmark](mdt://post/",
                "[Repost](mdt://post/",
                crate::public_profile::PREFIX,
            ]
            .iter()
            .any(|s| cached.body.starts_with(s))
            {
                continue;
            }
            let doc = crate::library::indexed_document(self.root(), &db, &cached, &id)?;
            ensure!(doc.metadata.author == author, "Unexpected site author");
            total += raw.len();
            if total > 16 * 1024 * 1024 {
                break;
            }
            posts.push(doc);
            if posts.len() == 200 {
                break;
            }
        }
        Ok(posts)
    }

    pub fn signed_site(
        &self,
        settings: &Settings,
        posts: &[Document],
    ) -> Result<serde_json::Value> {
        let author = self.identity().public_key();
        settings.validate(&author)?;
        let profile = serde_json::json!({
            "format": "mdt.site/1", "author": author, "name": self.name()?,
            "settings": settings, "posts": posts.iter().map(|p| &p.id).collect::<Vec<_>>()
        });
        let mut bytes = b"MDT public site v1\0".to_vec();
        bytes.extend(serde_jcs::to_vec(&profile)?);
        Ok(serde_json::json!({"profile":profile, "signature":self.identity().sign(&bytes)}))
    }
}
