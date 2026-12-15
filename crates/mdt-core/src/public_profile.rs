//! Public profiles are ordinary signed Markdown, with a versioned display hint.
//! They replicate, revise, withdraw and rebuild through the existing post log.
//! A website draft, device settings and private contact names are never inputs.
use crate::{Document, FeedCursor, Store, document::valid_id, library};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path};

pub(crate) const PREFIX: &str = r#"<!--mdt-display:{"profile_v1":"#;
const PAGE_SIZE: usize = 20;

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfileTheme {
    #[default]
    Dusk,
    Meadow,
    Ember,
    Iris,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    /// The original, so a public edit can update a selection in place.
    pub id: String,
    pub caption: String,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileDraft {
    pub bio: String,
    pub now: String,
    pub interests: Vec<String>,
    pub url: String,
    pub theme: ProfileTheme,
    pub featured: Vec<Feature>,
    /// A point-in-time disclosure. None makes no public assertion.
    pub following: Option<Vec<String>>,
}

#[derive(Serialize)]
pub struct FeaturedPost {
    #[serde(flatten)]
    pub feature: Feature,
    pub post: Option<Document>,
}

#[derive(Serialize)]
pub struct PublicProfile {
    pub id: Option<String>,
    pub name: Option<String>,
    pub bio: String,
    pub now: String,
    pub interests: Vec<String>,
    pub url: String,
    pub theme: ProfileTheme,
    pub featured: Vec<FeaturedPost>,
    pub following: Option<Vec<String>>,
    pub posts: Vec<Document>,
    pub next: Option<FeedCursor>,
}

fn short(text: &str, max: usize) -> bool {
    !text.chars().any(char::is_control) && text.chars().count() <= max
}

impl ProfileDraft {
    fn validate(&self, author: &str) -> Result<()> {
        ensure!(
            self.bio.chars().count() <= 320
                && self.bio.chars().all(|c| c == '\n' || !c.is_control()),
            "Keep your bio to 320 characters"
        );
        ensure!(
            short(&self.now, 100),
            "Use one line of up to 100 characters for Now"
        );
        let mut topics = HashSet::new();
        ensure!(
            self.interests.len() <= 8
                && self.interests.iter().all(|s| !s.trim().is_empty()
                    && short(s, 32)
                    && topics.insert(s.trim().to_lowercase())),
            "Choose up to eight distinct interests of 32 characters each"
        );
        ensure!(
            self.url.is_empty()
                || (self.url.len() <= 2048
                    && self.url.starts_with("https://")
                    && !self.url.contains(['<', '>', '\\'])
                    && !self
                        .url
                        .chars()
                        .any(|c| c.is_whitespace() || c.is_control())
                    && url::Url::parse(&self.url).is_ok_and(|u| u.has_host()
                        && u.username().is_empty()
                        && u.password().is_none())),
            "Use an HTTPS link without credentials"
        );
        let mut roots = HashSet::new();
        ensure!(
            self.featured.len() <= 3
                && self
                    .featured
                    .iter()
                    .all(|f| valid_id(&f.id) && roots.insert(&f.id) && short(&f.caption, 100)),
            "Choose up to three different posts with captions of 100 characters or fewer"
        );
        if let Some(ids) = &self.following {
            ensure!(
                ids.len() <= 1000
                    && ids.iter().all(|id| valid_id(id) && id != author)
                    && ids.windows(2).all(|pair| pair[0] < pair[1]),
                "Share up to 1,000 distinct MDT accounts you follow"
            );
        }
        Ok(())
    }

    // Older clients already hide this display hint and show the Markdown below.
    // Keep untrusted plain text out of Markdown syntax and the comment delimiter.
    fn body(&self) -> Result<String> {
        fn plain(text: &str) -> String {
            let mut result = String::new();
            for c in text.chars() {
                if c.is_ascii_punctuation() {
                    result.push('\\');
                }
                result.push(c);
            }
            result
        }
        let json = serde_json::to_string(self)?
            .replace('-', "\\u002d")
            .replace('<', "\\u003c")
            .replace('>', "\\u003e")
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029");
        let mut body = format!("{PREFIX}{json}}}-->\n\n**Profile**");
        if !self.bio.is_empty() {
            body.push_str(&format!("\n\n{}", plain(&self.bio)));
        }
        if !self.now.is_empty() {
            body.push_str(&format!("\n\n**Now** · {}", plain(&self.now)));
        }
        if !self.interests.is_empty() {
            body.push_str(&format!("\n\n{}", plain(&self.interests.join(" · "))));
        }
        if !self.url.is_empty() {
            body.push_str(&format!("\n\n<{}>", self.url));
        }
        if let Some(ids) = &self.following {
            body.push_str(&format!("\n\nFollowing · {} shared", ids.len()));
        }
        Ok(body)
    }

    fn read(post: &Document) -> Option<Self> {
        if post.metadata.interaction.is_some() || !post.metadata.attachments.is_empty() {
            return None;
        }
        let (json, _) = post.body.strip_prefix(PREFIX)?.split_once("}-->\n\n")?;
        let draft: Self = serde_json::from_str(json).ok()?;
        draft.validate(&post.metadata.author).ok()?;
        // Editing the fallback in a generic post editor must not leave hidden,
        // stale profile fields or follow disclosures in force.
        (draft.body().ok()? == post.body).then_some(draft)
    }
}

// The same scope applies to posts, featured selections, and profile records.
// Check both the original and the head: a revision can omit a circle directive.
// A private edit never suppresses the last public version.
pub(crate) const PUBLIC: &str = "
    FROM posts p
    JOIN revision_nodes n ON n.id=p.id AND n.status='verified'
    JOIN public_log visible ON visible.post_id=p.id
    JOIN public_log original ON original.post_id=n.root
    JOIN post_audiences a ON a.post_id=p.id AND a.circle_id IS NULL AND a.root_id=n.root
    JOIN post_audiences origin ON origin.post_id=n.root AND origin.circle_id IS NULL
    WHERE origin.parent_id IS NULL AND json_extract(p.data,'$.metadata.source') IS NULL
    AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author)
    AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
    AND NOT EXISTS(SELECT 1 FROM revision_edges e JOIN revision_nodes child ON child.id=e.child
                   JOIN public_log l ON l.post_id=child.id
                   WHERE e.parent=p.id AND child.status='verified')";

fn marker() -> String {
    format!(
        "substr(json_extract(data,'$.body'),1,{})='{PREFIX}'",
        PREFIX.len()
    )
}

pub(crate) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch(&format!(
        "CREATE INDEX IF NOT EXISTS public_profiles_v1
         ON posts(author,created DESC,id DESC) WHERE {}",
        marker()
    ))?;
    Ok(())
}

// A normal edit cannot turn some unrelated original into a profile.
fn profile_marker() -> String {
    let marker = marker();
    format!(
        "{marker} AND (p.id=n.root OR EXISTS(SELECT 1 FROM posts WHERE id=n.root AND {marker}))"
    )
}

fn profile_row(
    db: &Connection,
    root: &Path,
    row: &rusqlite::Row<'_>,
) -> Result<Option<(Document, ProfileDraft)>> {
    let id = row.get_ref(0)?.as_str()?;
    let cached = serde_json::from_str(row.get_ref(1)?.as_str()?)?;
    let post = library::indexed_document(root, db, &cached, id)?;
    ensure!(
        post.metadata.author == row.get_ref(2)?.as_str()?,
        "Unexpected profile author"
    );
    Ok(ProfileDraft::read(&post).map(|draft| (post, draft)))
}

fn current(db: &Connection, root: &Path, author: &str) -> Result<Option<(Document, ProfileDraft)>> {
    let mut query = db.prepare_cached(&format!(
        "SELECT p.id,p.data,p.author {PUBLIC} AND {} AND p.author=?1
         ORDER BY p.created DESC,p.id DESC LIMIT 1",
        profile_marker()
    ))?;
    let mut rows = query.query([author])?;
    match rows.next()? {
        None => Ok(None),
        Some(row) => profile_row(db, root, row),
    }
}

/// First select one current profile per author, then narrow to possible edges.
/// Reversing those steps would resurrect an older disclosure after an unfollow.
/// Only load and verify the signed documents of the potential matches.
pub(crate) fn visit_follows(
    db: &Connection,
    root: &Path,
    author: &str,
    mut visit: impl FnMut(&str, &[String]),
) -> Result<()> {
    let mut query = db.prepare_cached(&format!(
        "WITH heads AS (
            SELECT p.id, row_number() OVER (
                PARTITION BY p.author ORDER BY p.created DESC,p.id DESC
            ) AS position {PUBLIC} AND {}
         )
         SELECT p.id,p.data,p.author FROM heads h JOIN posts p ON p.id=h.id
         WHERE h.position=1 AND (p.author=?1 OR instr(json_extract(p.data,'$.body'),?1)>0)",
        profile_marker()
    ))?;
    let mut rows = query.query([author])?;
    while let Some(row) = rows.next()? {
        if let Some((doc, draft)) = profile_row(db, root, row)?
            && let Some(ids) = draft.following
        {
            visit(&doc.metadata.author, &ids);
        }
    }
    Ok(())
}

fn selectable(doc: &Document) -> bool {
    ![
        PREFIX,
        "[Like](mdt://post/",
        "[Bookmark](mdt://post/",
        "[Repost](mdt://post/",
    ]
    .iter()
    .any(|marker| doc.body.starts_with(marker))
}

// Resolve concurrent public edits by (created, id) *before* paging. That way
// a second branch cannot reappear on another page or disagree with a feature.
// Even an edit that dropped its display hint is still a profile root.
fn post_head(db: &Connection, author: &str, id: &str) -> Result<Option<String>> {
    Ok(db
        .prepare_cached(&format!(
            "SELECT p.id {PUBLIC} AND n.root=?1 AND p.author=?2
         AND NOT EXISTS(SELECT 1 FROM posts WHERE id=n.root AND {})
         ORDER BY p.created DESC,p.id DESC LIMIT 1",
            marker()
        ))?
        .query_row(params![id, author], |row| row.get(0))
        .optional()?)
}

fn featured_post(db: &Connection, root: &Path, author: &str, id: &str) -> Result<Option<Document>> {
    let Some(version) = post_head(db, author, id)? else {
        return Ok(None);
    };
    let raw: String = db.query_row("SELECT data FROM posts WHERE id=?", [&version], |r| {
        r.get(0)
    })?;
    let post = library::indexed_document(root, db, &serde_json::from_str(&raw)?, &version)?;
    Ok(
        (selectable(&post) && post.metadata.author == author && post.root_id() == id)
            .then_some(post),
    )
}

fn page(
    db: &Connection,
    root: &Path,
    author: &str,
    cursor: Option<FeedCursor>,
) -> Result<(Vec<Document>, Option<FeedCursor>)> {
    let cursor = cursor.unwrap_or_else(|| FeedCursor {
        created_at: 9_007_199_254_740_991,
        id: "~".into(),
    });
    let mut query = db.prepare_cached(&format!(
        "SELECT p.data {PUBLIC} AND p.author=?1 AND (p.created,p.id)<(?2,?3)
         ORDER BY p.created DESC,p.id DESC"
    ))?;
    let mut rows = query.query(params![
        author,
        cursor.created_at.min(i64::MAX as u64) as i64,
        cursor.id
    ])?;
    let mut posts: Vec<Document> = Vec::new();
    let mut bytes = 0;
    while let Some(row) = rows.next()? {
        let raw = row.get_ref(0)?.as_str()?;
        let doc: Document = serde_json::from_str(raw)?;
        if !selectable(&doc)
            || (doc.metadata.revision.is_some()
                && post_head(db, author, doc.root_id())?.as_deref() != Some(doc.id.as_str()))
        {
            continue;
        }
        bytes += raw.len() + crate::proof::MAX_PROOF_TEXT;
        if posts.len() >= PAGE_SIZE || (!posts.is_empty() && bytes > 2 * 1024 * 1024) {
            let next = posts.last().map(|post| FeedCursor {
                created_at: post.metadata.created_at,
                id: post.id.clone(),
            });
            return Ok((posts, next));
        }
        posts.push(crate::archive::hydrate(root, db, doc)?);
    }
    Ok((posts, None))
}

impl Store {
    pub fn public_profile(
        &self,
        author: &str,
        cursor: Option<FeedCursor>,
    ) -> Result<PublicProfile> {
        self.read_profile(author, cursor, false)
    }

    pub fn profile_summary(&self, author: &str) -> Result<PublicProfile> {
        self.read_profile(author, None, true)
    }

    fn read_profile(
        &self,
        author: &str,
        cursor: Option<FeedCursor>,
        summary: bool,
    ) -> Result<PublicProfile> {
        ensure!(valid_id(author), "Invalid profile author");
        let db = self.connection()?;
        let (record, draft) = current(&db, self.root(), author)?
            .map_or_else(|| (None, ProfileDraft::default()), |(p, d)| (Some(p), d));
        let load_features = !summary && cursor.is_none();
        let (posts, next) = if summary {
            (Vec::new(), None)
        } else {
            page(&db, self.root(), author, cursor)?
        };
        let featured = draft
            .featured
            .into_iter()
            .map(|feature| {
                let post = if load_features {
                    featured_post(&db, self.root(), author, &feature.id)?
                } else {
                    None
                };
                Ok(FeaturedPost { feature, post })
            })
            .collect::<Result<_>>()?;
        let name = record
            .as_ref()
            .or(posts.first())
            .map(|doc| doc.metadata.name.clone());
        Ok(PublicProfile {
            id: record.map(|doc| doc.id),
            name,
            bio: draft.bio,
            now: draft.now,
            interests: draft.interests,
            url: draft.url,
            theme: draft.theme,
            featured,
            following: draft.following,
            posts,
            next,
        })
    }

    /// Sign exactly the selected data after rechecking the public scope under
    /// the writer lock. Leave any unrelated post-in-progress untouched.
    pub fn publish_profile(
        &self,
        mut profile: ProfileDraft,
        previous: Option<&str>,
    ) -> Result<PublicProfile> {
        let author = self.identity().public_key();
        if let Some(ids) = &mut profile.following {
            ids.sort();
        }
        profile.validate(&author)?;
        let body = profile.body()?;
        let name = self.name()?;
        self.write(|db| {
            let existing = current(db, self.root(), &author)?.map(|(doc, _)| doc);
            ensure!(
                existing.as_ref().map(|doc| doc.id.as_str()) == previous,
                "Your profile changed. Reopen it to review the latest version."
            );
            if let Some(ids) = &profile.following {
                ensure!(
                    ids == &crate::profile_connections::own_follows(db, &author)?,
                    "Your following list changed. Reopen your profile before sharing."
                );
            }
            for feature in &profile.featured {
                ensure!(
                    featured_post(db, self.root(), &author, &feature.id)?.is_some(),
                    "Choose one of your available public posts"
                );
            }
            let post = if let Some(head) = existing {
                if head.body == body && head.metadata.name == name {
                    return Ok(());
                }
                let original = if head.metadata.revision.is_some() {
                    let raw: String =
                        db.query_row("SELECT data FROM posts WHERE id=?", [head.root_id()], |r| {
                            r.get(0)
                        })?;
                    library::indexed_document(
                        self.root(),
                        db,
                        &serde_json::from_str(&raw)?,
                        head.root_id(),
                    )?
                } else {
                    head.clone()
                };
                ensure!(
                    original.body.starts_with(PREFIX),
                    "This post did not start as a profile"
                );
                Document::create_revision(
                    self.identity(),
                    &name,
                    body,
                    &original,
                    vec![head.id],
                    vec![],
                )?
            } else {
                Document::create(self.identity(), &name, body, None, None)?
            };
            Self::insert(db, &post)?;
            self.publish_local(db, &post)?;
            Ok(())
        })?;
        self.public_profile(&author, None)
    }
}
