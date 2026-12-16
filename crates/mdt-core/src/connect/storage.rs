//! Private rows survive the same journal replay as the roster cursor. Keep
//! capabilities and contact details encrypted in both SQLite and the journal.
use super::*;
use crate::Identity;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};

pub(crate) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS connect_private(
        author TEXT PRIMARY KEY,revision INTEGER NOT NULL,sealed TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS connect_inbox(
        author TEXT NOT NULL,kind TEXT NOT NULL,revision INTEGER NOT NULL,expires INTEGER NOT NULL,
        id TEXT UNIQUE NOT NULL,sealed TEXT,PRIMARY KEY(author,kind));
        CREATE TABLE IF NOT EXISTS connect_sent(
        author TEXT NOT NULL,kind TEXT NOT NULL,revision INTEGER NOT NULL,slot TEXT UNIQUE NOT NULL,
        expires INTEGER NOT NULL,automatic INTEGER NOT NULL,shares INTEGER NOT NULL,follows INTEGER NOT NULL,
        PRIMARY KEY(author,kind));")?;
    Ok(())
}

fn seal<T: Serialize>(store: &Store, value: &T) -> Result<String> {
    Ok(B64.encode(Identity::seal_for(
        &store.identity().mail_address(),
        &serde_json::to_vec(value)?,
    )?))
}
fn open<T: serde::de::DeserializeOwned>(store: &Store, sealed: &str) -> Result<T> {
    Ok(serde_json::from_slice(
        &store.identity().unseal(&B64.decode(sealed)?)?,
    )?)
}

pub(super) fn settings(store: &Store, db: &Connection) -> Result<Settings> {
    let raw = db
        .query_row(
            "SELECT sealed FROM connect_private WHERE author='settings'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    let mut result: Settings = raw
        .map(|v| open(store, &v))
        .transpose()?
        .unwrap_or_default();
    let mut selected = Vec::new();
    for author in result.selected {
        if !blocked(db, &author)? {
            selected.push(author);
        }
    }
    result.selected = selected;
    Ok(result)
}
pub(super) fn save_settings(store: &Store, db: &Connection, updated: &Settings) -> Result<()> {
    let old = settings(store, db)?;
    db.execute("INSERT INTO connect_private VALUES('settings',0,?) ON CONFLICT(author) DO UPDATE SET sealed=excluded.sealed",
        [seal(store,updated)?])?;
    // Do not upload an old contact method or a pending automatic reply once
    // the user has changed their mind. Already transmitted cards are copies.
    db.execute(
        "UPDATE connect_sent SET expires=0 WHERE ((shares AND ?) OR (automatic AND ?))
        AND slot IN (SELECT slot FROM circle_outgoing)",
        params![old.card != updated.card, !updated.automatic],
    )?;
    discard_cancelled(db)
}
fn discard_cancelled(db: &Connection) -> Result<()> {
    db.execute(
        "DELETE FROM circle_outgoing WHERE slot IN (SELECT slot FROM connect_sent WHERE expires=0)",
        [],
    )?;
    Ok(())
}
pub(crate) fn unfollow(db: &Connection, author: &str) -> Result<()> {
    db.execute(
        "UPDATE connect_sent SET expires=0 WHERE author=? AND follows AND expires>0",
        [author],
    )?;
    discard_cancelled(db)
}
pub(crate) fn forget(db: &Connection, author: &str) -> Result<()> {
    db.execute("DELETE FROM connect_private WHERE author=?", [author])?;
    db.execute(
        "UPDATE connect_inbox SET sealed=NULL WHERE author=? AND sealed IS NOT NULL",
        [author],
    )?;
    db.execute(
        "UPDATE connect_sent SET expires=0 WHERE author=? AND expires>0",
        [author],
    )?;
    discard_cancelled(db)
}
pub(super) fn invitation_id(sender: &str, s: &Snapshot) -> String {
    hex::encode(
        Sha256::new()
            .chain_update(b"MDT connect invitation v1\0")
            .chain_update(sender)
            .chain_update(&s.recipient)
            .chain_update(s.kind.key())
            .chain_update(s.revision.to_be_bytes())
            .finalize(),
    )
}

pub(super) fn save_invitation(
    store: &Store,
    db: &Connection,
    sender: &str,
    id: &str,
    s: &Snapshot,
) -> Result<()> {
    db.execute(
        "UPDATE connect_inbox SET sealed=? WHERE id=?",
        params![seal(store, s)?, id],
    )?;
    if let Some(card) = &s.card {
        // Card and talk slots can arrive in either order. A late snapshot
        // must never roll an already saved contact back to its old method.
        db.execute("INSERT INTO connect_private VALUES(?,?,?) ON CONFLICT(author) DO UPDATE SET
            revision=excluded.revision,sealed=excluded.sealed WHERE excluded.revision>connect_private.revision",
            params![sender,s.revision,seal(store,card)?])?;
    }
    Ok(())
}

fn name(db: &Connection, author: &str) -> Result<String> {
    // No arbitrary text channel in an invitation. Prefer a local contact name
    // and then a public post from this exact signing identity.
    let value: Option<String> = db.query_row(
        "SELECT COALESCE((SELECT NULLIF(trim(name),'') FROM follows WHERE author=?1),
            (SELECT json_extract(p.data,'$.metadata.name') FROM public_author_log l
                JOIN posts p ON p.id=l.post_id WHERE l.author=?1 ORDER BY l.seq DESC LIMIT 1))",
        [author],
        |r| r.get(0),
    )?;
    Ok(value.unwrap_or_else(|| format!("{}…{}", &author[..10], &author[58..])))
}

pub(super) fn state(store: &Store, db: &Connection) -> Result<ConnectState> {
    let current = now() as i64;
    let settings = settings(store, db)?;
    let mut contacts = Vec::new();
    let mut invitations = Vec::new();
    let mut query = db.prepare(
        "SELECT author,sealed FROM connect_private WHERE author!='settings'
        AND author NOT IN (SELECT author FROM blocked) ORDER BY revision DESC",
    )?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let author: String = row.get(0)?;
        let card: Card = open(store, row.get_ref(1)?.as_str()?)?;
        contacts.push(Contact {
            name: name(db, &author)?,
            author,
            card: card.normalized()?,
        });
    }
    let mut query = db.prepare(
        "SELECT author,id,sealed FROM connect_inbox WHERE sealed IS NOT NULL AND expires>?
        AND author NOT IN (SELECT author FROM blocked) ORDER BY revision DESC",
    )?;
    let mut rows = query.query([current])?;
    while let Some(row) = rows.next()? {
        let author: String = row.get(0)?;
        let s: Snapshot = open(store, row.get_ref(2)?.as_str()?)?;
        if s.kind != Kind::Card
            && !settings.allows(s.kind, &author, s.follows && follows(db, &author)?)
        {
            continue;
        }
        if let Some(post) = &s.post
            && !public_post(db, post, &s.recipient)?
        {
            continue;
        }
        invitations.push(Invitation {
            id: row.get(1)?,
            name: name(db, &author)?,
            author,
            kind: s.kind,
            post: s.post,
            link: s.link,
            expires: s.expires,
            card: s.card,
        });
    }
    let pending: i64 = db.query_row(
        "SELECT COUNT(*) FROM connect_sent s JOIN circle_outgoing o ON o.slot=s.slot
        WHERE s.expires>?",
        [current],
        |r| r.get(0),
    )?;
    Ok(ConnectState {
        settings,
        contacts,
        invitations,
        pending: pending as usize,
    })
}
