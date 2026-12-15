//! Local view of signed follow snapshots. Only a profile author can assert an
//! outgoing edge. In particular, neither a tag, a reply nor a peer implies one.
use crate::{
    Store,
    document::valid_id,
    public_profile::{PUBLIC, visit_follows},
    store::Contact,
};
use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use serde::Serialize;

#[derive(Serialize)]
pub struct ProfileConnections {
    /// Live for the viewer, otherwise the optional signed snapshot.
    pub following: Option<Vec<Contact>>,
    /// Only publicly declared follows in the local library.
    pub followers: Vec<Contact>,
    /// Reciprocal on self, common subscriptions on someone else's profile.
    pub mutuals: Option<Vec<Contact>>,
    pub follows_you: Option<bool>,
}

/// Also used to check exactly which identities the user consented to share.
/// Keep in author order for comparison, independent of local display names.
pub(crate) fn own_follows(db: &Connection, me: &str) -> Result<Vec<String>> {
    Ok(db
        .prepare(
            "SELECT author FROM follows WHERE author<>?1
                  AND author NOT IN (SELECT author FROM blocked) ORDER BY author",
        )?
        .query_map([me], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

// Resolve only the displayed keys, through the author_feed index. Do not show a
// local contact alias or a private import as someone's public name.
fn people(db: &Connection, ids: &[String], own_list: bool) -> Result<Vec<Contact>> {
    let mut query = db.prepare_cached(&format!(
        "SELECT k.value, coalesce((
          SELECT json_extract(p.data,'$.metadata.name') {PUBLIC}
          AND p.author=k.value ORDER BY p.created DESC,p.id DESC LIMIT 1
        ), CASE WHEN ?2 THEN (SELECT nullif(name,'') FROM follows WHERE author=k.value) END) AS label
        FROM json_each(?1) k
        WHERE k.value NOT IN (SELECT author FROM blocked)
        ORDER BY label COLLATE NOCASE NULLS LAST, k.value"
    ))?;
    Ok(query
        .query_map(params![serde_json::to_string(ids)?, own_list], |row| {
            Ok(Contact {
                author: row.get(0)?,
                name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

impl Store {
    pub fn profile_connections(&self, author: &str) -> Result<ProfileConnections> {
        ensure!(valid_id(author), "Invalid profile author");
        let me = self.identity().public_key();
        let own = author == me;
        let db = self.connection()?;
        let blocked: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM blocked WHERE author=?)",
            [author],
            |row| row.get(0),
        )?;
        ensure!(!blocked, "Author is blocked");

        let mine = own_follows(&db, &me)?;
        let mut shared = None;
        let mut incoming = Vec::new();
        visit_follows(&db, self.root(), author, |source, follows| {
            if source == author {
                shared = Some(follows.to_vec());
            } else if follows.iter().any(|key| key == author) {
                incoming.push(source.to_owned());
            }
        })?;
        let followers = people(&db, &incoming, false)?;
        let outgoing = if own { Some(&mine) } else { shared.as_ref() };
        let following = outgoing.map(|ids| people(&db, ids, own)).transpose()?;
        let mutuals = following.as_ref().map(|list| {
            let candidates = if own { &followers } else { list };
            candidates
                .iter()
                .filter(|c| mine.binary_search(&c.author).is_ok())
                .cloned()
                .collect()
        });
        let follows_you = if own {
            None
        } else {
            shared.map(|ids| ids.contains(&me))
        };
        Ok(ProfileConnections {
            following,
            followers,
            mutuals,
            follows_you,
        })
    }
}
