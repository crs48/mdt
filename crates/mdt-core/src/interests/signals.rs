//! Interest inference uses the same verified public heads as questions. Nothing
//! in the private read or bookmark lists can make a post eligible for analysis.
use super::Signal;
use crate::{
    Document, Reaction, Store, document::valid_id, public_profile::PREFIX, questions,
    questions::Interaction,
};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, HashSet};

const EVENTS: i64 = 384;
const AUTHORED: usize = 128;
const ACTIONS: usize = 128;
const SAVED: usize = 96;
const BYTES: usize = 4 * 1024 * 1024;

// Resolve the exact version of a post. The question_public_posts view also
// covers ordinary public posts, excluding blocked or withdrawn authors' roots
// and private revisions. Check the entire chain, including the original of
// an edit and the ancestors of a reply. Incomplete or very deep threads fail
// closed. Old *parents* remain addressable as questions bind to exact wording.
const DOCUMENT: &str = "
    WITH RECURSIVE lineage(id,depth) AS (
        SELECT ?1,0
        UNION ALL
        SELECT a.parent_id,l.depth+1 FROM lineage l
        JOIN post_audiences a ON a.post_id=l.id
        WHERE a.parent_id IS NOT NULL AND l.depth<64
    )
    SELECT p.data FROM posts p WHERE p.id=?1
    AND NOT EXISTS (
        SELECT 1 FROM lineage l WHERE l.depth=64 OR NOT EXISTS (
            SELECT 1 FROM question_public_posts v
            JOIN post_audiences a ON a.post_id=v.id
            JOIN posts d ON d.id=v.id
            WHERE v.id=l.id AND (l.depth>0 OR v.current)
            AND a.root_id IS NOT NULL AND a.circle_id IS NULL
            AND json_extract(d.data,'$.metadata.source') IS NULL
            AND json_extract(d.data,'$.metadata.feedback') IS NULL
            AND substr(json_extract(d.data,'$.body'),1,length(?2))<>?2
        )
    )
    AND CASE json_extract(p.data,'$.metadata.interaction.kind')
        WHEN 'question' THEN EXISTS(SELECT 1 FROM available_questions WHERE id=p.id AND current)
        WHEN 'answer' THEN EXISTS(
            SELECT 1 FROM question_docs q
            JOIN question_slots s ON s.question=q.pool AND s.author=q.author
            WHERE q.id=coalesce(json_extract(p.data,'$.metadata.revision.root'),p.id)
              AND s.id=p.id
        )
        WHEN 'poll_report' THEN 0
        ELSE 1
    END";

// The projection has already passed verification on receipt or journal replay.
// Only use it for local inference. Rehydrate proofs when showing source posts.
fn document(db: &Connection, id: &str) -> Result<Option<Document>> {
    if !valid_id(id) {
        return Ok(None);
    }
    let raw: Option<String> = db
        .prepare_cached(DOCUMENT)?
        .query_row(params![id, PREFIX], |r| r.get(0))
        .optional()?;
    Ok(raw.as_deref().map(serde_json::from_str).transpose()?)
}

fn reaction(body: &str) -> Option<(Reaction, &'static str, &str)> {
    [
        ("[Like](mdt://post/", Reaction::Like, "like"),
        ("[Bookmark](mdt://post/", Reaction::Bookmark, "bookmark"),
        ("[Repost](mdt://post/", Reaction::Repost, "repost"),
    ]
    .into_iter()
    .find_map(|(prefix, action, kind)| {
        let id = body.strip_prefix(prefix)?.split(['/', ')']).next()?;
        Some((action, kind, id))
    })
}

fn source(store: &Store, id: &str) -> Result<Option<Document>> {
    let db = store.connection()?;
    questions::refresh(&db)?;
    Ok(document(&db, id)?.filter(|post| reaction(&post.body).is_none()))
}

pub(super) fn eligible(store: &Store, id: &str) -> Result<bool> {
    Ok(source(store, id)?.is_some())
}

pub(super) fn readable_root(store: &Store, id: &str) -> Result<Option<String>> {
    let me = store.identity().public_key();
    Ok(source(store, id)?
        .filter(|post| post.metadata.author != me)
        .map(|post| post.root_id().to_owned()))
}

#[derive(Default)]
struct Window {
    signals: Vec<Signal>,
    bytes: usize,
    seen: HashSet<(String, &'static str)>,
}

impl Window {
    fn authored(&mut self, post: Document) -> bool {
        let m = &post.metadata;
        let at = m.created_at;
        let kind = match m.interaction {
            Some(Interaction::Question(_)) => "question",
            Some(Interaction::Answer(_)) => "answer",
            _ if m.reply_to.is_some() => "reply",
            _ => "post",
        };
        self.add(post, kind, at)
    }

    fn add(&mut self, post: Document, kind: &'static str, at: u64) -> bool {
        if self.bytes + post.body.len() + post.header.len() > BYTES
            || !self.seen.insert((post.id.clone(), kind))
        {
            return false;
        }
        self.bytes += post.body.len() + post.header.len();
        // A Markdown question may contain commentary without the signed prompt.
        let text = match &post.metadata.interaction {
            Some(Interaction::Question(q)) if !post.body.contains(&q.prompt) => {
                format!("{}\n\n{}", q.prompt, post.body)
            }
            _ => post.body.clone(),
        };
        self.signals.push(Signal {
            post,
            kind: kind.to_owned(),
            at,
            text,
        });
        true
    }

    fn engage(
        &mut self,
        db: &Connection,
        id: &str,
        kind: &'static str,
        at: u64,
        me: &str,
        event: Option<(Reaction, &str)>,
    ) -> Result<bool> {
        let Some(target) = document(db, id)? else {
            return Ok(false);
        };
        // In particular, a Like must also name the actual author and root.
        if target.metadata.author == me
            || reaction(&target.body).is_some()
            || event.is_some_and(|(action, body)| action.body(&target) != body)
        {
            return Ok(false);
        }
        Ok(self.add(target, kind, at))
    }
}

// Score only loaded versions. A private feed or an arbitrary caller-supplied
// list of IDs cannot extend access to a stale, private or blocked document.
pub(super) fn candidates(store: &Store, ids: &[String]) -> Result<Vec<Signal>> {
    let me = store.identity().public_key();
    let db = store.connection()?;
    questions::refresh(&db)?;
    let mut window = Window::default();
    for id in ids.iter().take(AUTHORED) {
        if let Some(post) = document(&db, id)?
            && post.metadata.author != me
            && reaction(&post.body).is_none()
        {
            window.authored(post);
        }
    }
    Ok(window.signals)
}

pub(super) fn gather(
    store: &Store,
    author: &str,
    reads: &BTreeMap<String, u64>,
    bookmarks: &[String],
) -> Result<Vec<Signal>> {
    ensure!(valid_id(author), "Invalid interest author");
    let own = author == store.identity().public_key();
    let db = store.connection()?;
    questions::refresh(&db)?;
    let mut window = Window::default();
    let mut authored = 0;
    let mut actions = 0;
    let mut recent = db.prepare_cached(
        "SELECT id FROM posts WHERE author=?1 ORDER BY created DESC,id DESC LIMIT ?2",
    )?;
    for row in recent.query_map(params![author, EVENTS], |r| r.get::<_, String>(0))? {
        if authored == AUTHORED && (!own || actions == ACTIONS) {
            break;
        }
        let Some(post) = document(&db, &row?)? else {
            continue;
        };
        let m = &post.metadata;
        let at = m.created_at;
        if let Some((action, kind, id)) = reaction(&post.body) {
            if own
                && actions < ACTIONS
                && m.attachments.is_empty()
                && m.reply_to.is_none()
                && m.revision.is_none()
                && m.interaction.is_none()
                && window.engage(&db, id, kind, at, author, Some((action, &post.body)))?
            {
                actions += 1;
            }
            continue;
        }
        if own
            && actions < ACTIONS
            && let Some(parent) = &m.reply_to
            && window.engage(&db, parent, "replied_to", at, author, None)?
        {
            actions += 1;
        }
        if authored < AUTHORED && window.authored(post) {
            authored += 1;
        }
    }
    if own {
        // Saved is a newest-first list of exact versions with no timestamps.
        // Prefer the signed timestamp if a bookmark also has a public event.
        for id in bookmarks.iter().take(SAVED) {
            window.engage(&db, id, "bookmark", 0, author, None)?;
        }
        // Read history is intentionally root-scoped. Resolve its latest public
        // version before re-checking visibility, never replay stored text.
        let mut head = db.prepare_cached(
            "SELECT p.id FROM question_public_posts v JOIN posts p ON p.id=v.id
             WHERE v.root=?1 AND v.current ORDER BY p.created DESC,p.id DESC LIMIT 1",
        )?;
        for (root, &at) in reads.iter().take(super::MAX_READS) {
            if let Some(id) = head
                .query_row([root], |r| r.get::<_, String>(0))
                .optional()?
            {
                window.engage(&db, &id, "read", at, author, None)?;
            }
        }
    }
    window
        .signals
        .sort_by_key(|signal| std::cmp::Reverse(signal.at));
    Ok(window.signals)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Source,
        public_profile::ProfileDraft,
        questions::{Prompt, Selection},
    };
    use tempfile::tempdir;

    #[test]
    fn feed_candidates_are_bounded_unique_eligible_versions_by_others() -> Result<()> {
        let a = tempdir()?;
        let b = tempdir()?;
        let viewer = Store::open(a.path())?;
        let writer = Store::open(b.path())?;
        let mine = viewer.publish("Mine".into(), None)?;
        let old = writer.publish("Old".into(), None)?;
        let edit = writer.revise(vec![old.id.clone()], "Current".into(), vec![], None)?;
        let circle = writer.publish(
            "<!-- mdt.audience {\"id\":\"0123456789abcdef\"} -->\n\nOff limits".into(),
            None,
        )?;
        let like = writer
            .set_reaction(&edit.id, Reaction::Like, true)?
            .remove(0);
        for post in [&old, &edit, &circle, &like] {
            viewer.receive_public(post)?;
        }
        let mut ids = vec![mine.id, old.id, circle.id, like.id];
        ids.resize(128, String::new());
        ids.push(edit.id.clone());
        assert!(candidates(&viewer, &ids)?.is_empty());
        ids[4] = edit.id.clone();
        ids[5] = edit.id;
        let selected = candidates(&viewer, &ids)?;
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].text, "Current");
        viewer.block(&writer.identity().public_key())?;
        assert!(candidates(&viewer, &ids)?.is_empty());
        Ok(())
    }

    #[test]
    fn prompts_and_only_unambiguous_current_answers_are_evidence() -> Result<()> {
        let a = tempdir()?;
        let b = tempdir()?;
        let asker = Store::open(a.path())?;
        let reader = Store::open(b.path())?;
        let me = reader.identity().public_key();
        let them = asker.identity().public_key();
        let q = asker.publish_question_post(
            "A little more detail".into(),
            None,
            Interaction::Question(Prompt {
                v: 1,
                prompt: "Favorite local hikes?".into(),
                scope: "shared".into(),
                reuse_of: None,
                mode: "text".into(),
                options: vec![],
            }),
            "ask",
        )?;
        reader.receive_public(&q)?;
        let answer = Interaction::Answer(Selection {
            v: 1,
            profile: false,
            choice_ids: None,
        });
        let first = reader.publish_question_post(
            "Sunny slopes".into(),
            Some(q.id.clone()),
            answer.clone(),
            "reply",
        )?;
        let authored = gather(&reader, &them, &BTreeMap::new(), &[])?;
        assert_eq!(authored.len(), 1);
        assert_eq!(authored[0].kind, "question");
        assert!(authored[0].text.contains("Favorite local hikes?"));
        let mine = || gather(&reader, &me, &BTreeMap::new(), &[]);
        assert!(
            mine()?
                .iter()
                .any(|s| s.kind == "answer" && s.post.id == first.id)
        );
        assert!(
            mine()?
                .iter()
                .any(|s| s.kind == "replied_to" && s.post.id == q.id)
        );

        let conflict = Document::create_interactive(
            reader.identity(),
            "Me",
            "Under the oaks".into(),
            Some(q.id.clone()),
            answer,
        )?;
        reader.receive_public(&conflict)?;
        assert!(mine()?.is_empty());
        reader.withdraw(&conflict.id, String::new())?;
        assert!(eligible(&reader, &first.id)?);
        reader.receive_public(&asker.withdraw(&q.id, String::new())?.0)?;
        assert!(mine()?.is_empty());
        Ok(())
    }

    #[test]
    fn no_private_or_out_of_scope_signals_even_through_public_replies() -> Result<()> {
        let dir = tempdir()?;
        let store = Store::open(dir.path())?;
        let me = store.identity().public_key();
        let private = store
            .import_source(
                "Import".into(),
                Source {
                    platform: "x".into(),
                    account: "a".into(),
                    post_id: "12".into(),
                    url: "https://example.org/12".into(),
                    created_at: String::new(),
                },
            )?
            .unwrap();
        let circle = store.publish(
            "<!-- mdt.audience {\"id\":\"0123456789abcdef\"} -->\n\nIn the group".into(),
            None,
        )?;
        let profile = store
            .publish_profile(ProfileDraft::default(), None)?
            .id
            .unwrap();
        for id in [private.id, circle.id, profile, "f".repeat(64)] {
            let reply = store.publish("This too".into(), Some(id.clone()))?;
            store.publish("Another reply".into(), Some(reply.id))?;
            assert!(!eligible(&store, &id)?);
        }
        assert!(gather(&store, &me, &BTreeMap::new(), &[])?.is_empty());
        Ok(())
    }

    #[test]
    fn check_exact_reaction_addresses_and_isolate_private_reads_by_author() -> Result<()> {
        let a = tempdir()?;
        let b = tempdir()?;
        let viewer = Store::open(a.path())?;
        let writer = Store::open(b.path())?;
        let me = viewer.identity().public_key();
        let them = writer.identity().public_key();
        let post = writer.publish("Field recording".into(), None)?;
        viewer.receive_public(&post)?;
        viewer.publish(
            format!("[Like](mdt://post/{}/{}/{})", post.id, me, post.id),
            None,
        )?;
        assert!(gather(&viewer, &me, &BTreeMap::new(), &[])?.is_empty());
        viewer.set_reaction(&post.id, Reaction::Bookmark, true)?;
        let saved = std::slice::from_ref(&post.id);
        let bookmarked = gather(&viewer, &me, &BTreeMap::new(), saved)?;
        assert_eq!(bookmarked.len(), 1);
        assert_eq!(bookmarked[0].kind, "bookmark");
        assert!(bookmarked[0].at > 0);
        viewer.set_reaction(&post.id, Reaction::Bookmark, false)?;
        assert_eq!(gather(&viewer, &me, &BTreeMap::new(), saved)?[0].at, 0);

        let edit = writer.revise(vec![post.id.clone()], "Field notes".into(), vec![], None)?;
        viewer.receive_public(&edit)?;
        assert!(!eligible(&viewer, &post.id)?);
        assert_eq!(readable_root(&viewer, &edit.id)?, Some(post.id.clone()));
        assert_eq!(readable_root(&writer, &edit.id)?, None);
        let reads = BTreeMap::from([(post.id.clone(), crate::now())]);
        let mine = gather(&viewer, &me, &reads, saved)?;
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].post.id, edit.id);
        assert_eq!(mine[0].kind, "read");
        let theirs = gather(&viewer, &them, &reads, std::slice::from_ref(&edit.id))?;
        assert_eq!(theirs.len(), 1);
        assert_eq!(theirs[0].kind, "post");
        viewer.block(&them)?;
        assert!(gather(&viewer, &me, &reads, saved)?.is_empty());
        assert!(readable_root(&viewer, &edit.id)?.is_none());
        Ok(())
    }
}
