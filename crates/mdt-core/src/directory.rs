//! Public Markdown tags. A private invitation grants local Activity alerts only.
use crate::{Document, Identity, Store, document::valid_id, store::VISIBLE};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub fn valid_tag(tag: &str) -> bool {
    let Some((handle, slug)) = tag.split_once("/o/") else {
        return false;
    };
    let label = |s: &str| {
        !s.is_empty()
            && s.len() <= 63
            && !s.starts_with('-')
            && !s.ends_with('-')
            && s.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    };
    handle.len() <= 253 && handle.contains('.') && handle.split('.').all(label) && label(slug)
}
pub fn tags(body: &str) -> BTreeSet<String> {
    if !body.contains("/o/") {
        return BTreeSet::new();
    }
    body.split_whitespace()
        .filter_map(|word| {
            let tag = word
                .trim_matches(|c| "()[]{}<>*_,.:;!?\"'".contains(c))
                .strip_prefix('#')?;
            valid_tag(tag).then(|| tag.to_owned())
        })
        .collect()
}

#[derive(Serialize)]
pub struct Directory {
    pub people: Vec<(String, String)>,
    pub tags: Vec<(String, usize)>,
}

impl Store {
    pub fn directory(&self) -> Result<Directory> {
        let me = self.identity().public_key();
        let mut people = BTreeMap::new();
        let mut counts = BTreeMap::new();
        let db = self.connection()?;
        let mut stmt = db.prepare(&format!(
            "SELECT p.author,json_extract(p.data,'$.metadata.name'),p.created,
            json_extract(p.data,'$.body'),r.author FROM posts p
            LEFT JOIN posts r ON r.id=json_extract(p.data,'$.metadata.reply_to')
            WHERE {VISIBLE} ORDER BY p.created DESC,p.id DESC"
        ))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let author: String = row.get(0)?;
            let created: i64 = row.get(2)?;
            let text: String = row.get(3)?;
            let parent: Option<String> = row.get(4)?;
            for tag in tags(&text) {
                *counts.entry(tag).or_insert(0usize) += 1;
            }
            if author != me {
                let entry = people.entry(author).or_insert((String::new(), 0i64, 0i64));
                if entry.0.is_empty() {
                    entry.0 = row.get(1)?;
                    entry.2 = created;
                }
                if parent.as_ref() == Some(&me) {
                    entry.1 = entry.1.max(created);
                }
            } else if let Some(id) = parent.filter(|id| id != &me) {
                let entry = people.entry(id).or_insert((String::new(), 0, 0));
                entry.1 = entry.1.max(created);
            }
        }
        // An outgoing reply can precede its parent's row in newest-first order.
        people.retain(|_, v| !v.0.is_empty());
        let mut names = people.into_iter().collect::<Vec<_>>();
        names.sort_by_key(|(_, (_, talk, seen))| std::cmp::Reverse((*talk, *seen)));
        let mut tags = counts.into_iter().collect::<Vec<_>>();
        tags.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        Ok(Directory {
            people: names
                .into_iter()
                .map(|(id, (name, _, _))| (id, name))
                .collect(),
            tags,
        })
    }
    pub fn tag_invite(&self, handle: &str, slug: &str, recipient: &str) -> Result<String> {
        let tag = format!("{handle}/o/{slug}");
        ensure!(
            valid_tag(&tag) && valid_id(recipient),
            "Invalid tag or recipient"
        );
        let message = format!(
            "mdt-tag-v1:{tag}:{}:{recipient}",
            self.identity().public_key()
        );
        Ok(format!(
            "{message}:{}",
            self.identity().sign(message.as_bytes())
        ))
    }
    pub fn verify_tag_invite(&self, token: &str) -> Result<String> {
        ensure!(token.len() <= 620, "Invalid invitation");
        let (message, sig) = token
            .rsplit_once(':')
            .ok_or_else(|| anyhow::anyhow!("Invalid invitation"))?;
        let fields = message.split(':').collect::<Vec<_>>();
        ensure!(
            fields.len() == 4
                && fields[0] == "mdt-tag-v1"
                && valid_tag(fields[1])
                && valid_id(fields[2]),
            "Invalid invitation"
        );
        ensure!(
            fields[3] == self.identity().public_key(),
            "Invitation belongs to another identity"
        );
        Identity::verify(fields[2], message.as_bytes(), sig)?;
        Ok(fields[1].to_string())
    }
    pub fn tag_activity(&self, invites: &[String]) -> Result<Vec<Document>> {
        let allowed = invites
            .iter()
            .filter_map(|s| self.verify_tag_invite(s).ok())
            .collect::<BTreeSet<_>>();
        if allowed.is_empty() {
            return Ok(vec![]);
        }
        let db = self.connection()?;
        let mut stmt=db.prepare(&format!("SELECT p.data FROM posts p WHERE p.author<>?1 AND {VISIBLE} AND instr(json_extract(p.data,'$.body'),'/o/')>0 ORDER BY p.created DESC,p.id DESC"))?;
        let mut rows = stmt.query([self.identity().public_key()])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let doc: Document = serde_json::from_str(&row.get::<_, String>(0)?)?;
            if !tags(&doc.body).is_disjoint(&allowed) {
                out.push(crate::archive::hydrate(self.root(), &db, doc)?);
            }
            if out.len() == 100 {
                break;
            }
        }
        Ok(out)
    }
}
