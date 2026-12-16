use super::{Audience, valid_circle_id};
use crate::{
    Identity, Store,
    circle_mail::{Envelope, MailItem, domain_bytes},
    document::valid_id,
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::Digest;

mod devices;
pub use devices::{DeviceLink, PendingPost};

pub const MAX_MEMBERS: usize = 64;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Member {
    pub author: String,
    pub name: String,
}
#[derive(Debug, Serialize)]
pub struct Circle {
    pub owner: String,
    pub id: String,
    pub label: String,
    pub handle: String,
    pub members: Vec<Member>,
    pub pending: bool,
    pub admin: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct Roster {
    owner: String,
    id: String,
    slug: String,
    handle: String,
    revision: i64,
    recipient: String,
    active: bool,
    members: Vec<Member>,
    addresses: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct Preference {
    owner: String,
    id: String,
    revision: i64,
    active: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Message {
    Roster(Roster),
    Preference(Preference),
    DevicePostV1(devices::Proposal),
    ConnectV1(crate::connect::Snapshot),
}
#[derive(Serialize, Deserialize)]
struct Signed {
    sender: String,
    message: Message,
    signature: String,
}

impl Message {
    fn bytes(&self) -> Result<Vec<u8>> {
        let domain: &[u8] = match self {
            Self::ConnectV1(_) => b"MDT private connect v1\0",
            _ => b"MDT private circle update\0",
        };
        domain_bytes(domain, self)
    }
}
impl Signed {
    fn verify(&self) -> Result<()> {
        Identity::verify(&self.sender, &self.message.bytes()?, &self.signature)
    }
}
pub(super) fn schema(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS circle_people(owner TEXT NOT NULL,id TEXT NOT NULL,author TEXT NOT NULL,name TEXT NOT NULL,PRIMARY KEY(owner,id,author));
      CREATE INDEX IF NOT EXISTS circle_posters ON circle_people(id,author,owner);
      CREATE TABLE IF NOT EXISTS circle_addresses(author TEXT PRIMARY KEY,address TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS circle_info(owner TEXT NOT NULL,id TEXT NOT NULL,handle TEXT NOT NULL,PRIMARY KEY(owner,id));
      CREATE TABLE IF NOT EXISTS circle_admins(id TEXT PRIMARY KEY);
      CREATE TABLE IF NOT EXISTS forgotten_device_grants(nonce TEXT PRIMARY KEY);
      CREATE TABLE IF NOT EXISTS device_links(account TEXT NOT NULL,device TEXT NOT NULL,grant_code TEXT NOT NULL,revision INTEGER NOT NULL,pending TEXT,slot TEXT,PRIMARY KEY(account,device));
      CREATE TABLE IF NOT EXISTS circle_outgoing(slot TEXT PRIMARY KEY,revision INTEGER NOT NULL,data TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS circle_preferences(owner TEXT NOT NULL,id TEXT NOT NULL,revision INTEGER NOT NULL,active INTEGER NOT NULL,PRIMARY KEY(owner,id));")?;
    Ok(())
}
fn slug_ok(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && s.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}
fn validate_name(name: &str) -> bool {
    name.len() <= 80 && !name.chars().any(char::is_control)
}
fn people(db: &Connection, owner: &str, id: &str) -> Result<Vec<Member>> {
    Ok(db
        .prepare("SELECT author,name FROM circle_people WHERE owner=? AND id=? ORDER BY author")?
        .query_map(params![owner, id], |r| {
            Ok(Member {
                author: r.get(0)?,
                name: r.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}
fn remember_address(db: &Connection, author: &str, address: &str) -> Result<()> {
    ensure!(
        Identity::mail_author(address)? == author,
        "Mail address does not match the author"
    );
    db.execute(
        "INSERT OR IGNORE INTO circle_addresses VALUES(?,?)",
        params![author, address],
    )?;
    Ok(())
}

fn address(db: &Connection, identity: &Identity, author: &str) -> Result<String> {
    if author == identity.public_key() {
        return Ok(identity.mail_address());
    }
    let address: String = db
        .query_row(
            "SELECT address FROM circle_addresses WHERE author=?",
            [author],
            |row| row.get(0),
        )
        .optional()?
        .context("Ask this author for their MDT mail address before inviting them")?;
    ensure!(
        Identity::mail_author(&address)? == author,
        "Wrong recipient address"
    );
    Ok(address)
}

fn queue(
    db: &Connection,
    identity: &Identity,
    to: &str,
    channel: &str,
    rev: i64,
    message: Message,
) -> Result<Envelope> {
    let signature = identity.sign(&message.bytes()?);
    let mail = Envelope::seal(
        identity,
        &address(db, identity, to)?,
        channel,
        rev,
        &serde_json::to_vec(&Signed {
            sender: identity.public_key(),
            message,
            signature,
        })?,
    )?;
    db.execute("INSERT INTO circle_outgoing VALUES(?,?,?) ON CONFLICT(slot) DO UPDATE SET revision=excluded.revision,data=excluded.data",
        params![mail.slot,rev,serde_json::to_string(&mail)?])?;
    Ok(mail)
}
fn require_admin(db: &Connection, id: &str) -> Result<()> {
    ensure!(
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM circle_admins WHERE id=?)",
            [id],
            |r| r.get::<_, bool>(0)
        )?,
        "Manage this circle on its creator device"
    );
    Ok(())
}
fn assert_unique(db: &Connection, owner: &str, id: &str, slug: &str) -> Result<()> {
    ensure!(
        slug_ok(slug),
        "Use 1–63 lowercase letters or digits, separated by single hyphens"
    );
    ensure!(!db.query_row("SELECT EXISTS(SELECT 1 FROM circles WHERE owner=? AND label=? AND id<>? AND active<>0)",params![owner,slug,id],|r|r.get::<_,bool>(0))?,"You already have a circle with that slug");
    Ok(())
}
// One durable write updates membership and replaces all pending deliveries. Each
// recipient gets a separately sealed copy. Removal carries no new roster.
fn fanout(
    db: &Connection,
    identity: &Identity,
    id: &str,
    removed: Option<&str>,
    requested: Option<&str>,
) -> Result<Option<Envelope>> {
    let owner = identity.public_key();
    let (slug, revision): (String, i64) = db.query_row(
        "UPDATE circles SET sequence=sequence+1 WHERE owner=? AND id=? RETURNING label,sequence",
        params![owner, id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let handle: String = db.query_row(
        "SELECT handle FROM circle_info WHERE owner=? AND id=?",
        params![owner, id],
        |r| r.get(0),
    )?;
    let members = people(db, &owner, id)?;
    ensure!(
        members.len() <= MAX_MEMBERS,
        "Circle is full (64 people including the creator)"
    );
    let channel = format!("roster/{id}");
    let addresses = members
        .iter()
        .map(|m| address(db, identity, &m.author))
        .collect::<Result<Vec<_>>>()?;
    let mut result = None;
    for recipient in members.iter().map(|m| m.author.as_str()).chain(removed) {
        let active = Some(recipient) != removed;
        let msg = Roster {
            owner: owner.clone(),
            id: id.into(),
            slug: slug.clone(),
            handle: handle.clone(),
            revision,
            recipient: recipient.into(),
            active,
            members: if active { members.clone() } else { vec![] },
            addresses: if active { addresses.clone() } else { vec![] },
        };
        let env = queue(
            db,
            identity,
            recipient,
            &channel,
            revision,
            Message::Roster(msg),
        )?;
        if Some(recipient) == requested {
            result = Some(env);
        }
    }
    Ok(result)
}
fn info(db: &Connection, owner: &str, id: &str) -> Result<Circle> {
    let (label,active,handle,admin):(String,i64,String,bool)=db.query_row("SELECT c.label,c.active,COALESCE(i.handle,''),EXISTS(SELECT 1 FROM circle_admins a WHERE a.id=c.id)
        FROM circles c LEFT JOIN circle_info i ON i.owner=c.owner AND i.id=c.id WHERE c.owner=? AND c.id=?",params![owner,id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
    Ok(Circle {
        owner: owner.into(),
        id: id.into(),
        label,
        handle,
        admin,
        pending: active == 2,
        members: people(db, owner, id)?,
    })
}
impl Store {
    /// Upgrade the earlier label-only preview in place, without publishing a roster.
    pub(crate) fn upgrade_circle_rosters(&self) -> Result<()> {
        let keys = {
            let db = self.connection()?;
            db.prepare("SELECT owner,id,label,active FROM circles c WHERE NOT EXISTS
                (SELECT 1 FROM circle_info i WHERE i.owner=c.owner AND i.id=c.id) ORDER BY owner,id")?
                .query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,bool>(3)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let me = self.identity().public_key();
        for (owner, id, label, active) in keys {
            self.write(|db| {
                db.execute("INSERT INTO circle_info VALUES(?,?,'')",params![owner,id])?;
                if active {
                    for author in [&owner,&me] {
                        db.execute("INSERT OR IGNORE INTO circle_people VALUES(?,?,?,'')",params![owner,id,author])?;
                    }
                }
                if owner!=me {
                    // Keep the previous subscription choice when the first full snapshot arrives.
                    db.execute("INSERT OR IGNORE INTO circle_preferences VALUES(?,?,1,?)",params![owner,id,active])?;
                    return Ok(());
                }
                let normalized=label.to_ascii_lowercase();
                let words=normalized.split(|c:char| !c.is_ascii_alphanumeric())
                    .filter(|part|!part.is_empty()).collect::<Vec<_>>();
                let mut base=words.join("-");
                if base.is_empty() { base.push_str("circle"); }
                base.truncate(63);
                let mut slug=base.trim_end_matches('-').to_owned();
                let mut suffix=1u32;
                while db.query_row("SELECT EXISTS(SELECT 1 FROM circles WHERE owner=? AND id<>? AND label=?)",
                    params![owner,id,slug],|r|r.get::<_,bool>(0))? {
                    suffix+=1;
                    let prefix=base[..base.len().min(50)].trim_end_matches('-');
                    slug=format!("{prefix}-{suffix}");
                }
                db.execute("INSERT INTO circle_admins VALUES(?)",[&id])?;
                db.execute("INSERT OR IGNORE INTO circle_people SELECT ?1,id,recipient,'' FROM circle_members WHERE id=?2 AND active=1",params![owner,id])?;
                db.execute("UPDATE circles SET label=?,sequence=max(sequence,COALESCE((SELECT max(sequence) FROM circle_members WHERE id=?),0)) WHERE owner=? AND id=?",params![slug,id,owner,id])?;
                Ok(())
            })?;
        }
        Ok(())
    }
    pub fn circles(&self) -> Result<Vec<Circle>> {
        let db = self.connection()?;
        let keys = db
            .prepare("SELECT owner,id FROM circles WHERE active IN (1,2) ORDER BY label,owner,id")?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        keys.into_iter()
            .map(|(owner, id)| {
                let mut c = info(&db, &owner, &id)?;
                c.admin &= owner == self.identity().public_key();
                Ok(c)
            })
            .collect()
    }
    pub fn save_circle(&self, id: Option<&str>, slug: &str) -> Result<Circle> {
        self.save_named_circle(id, slug, "")
    }
    pub fn save_named_circle(&self, id: Option<&str>, slug: &str, handle: &str) -> Result<Circle> {
        let owner = self.identity().public_key();
        let name = self.name()?;
        let key = id.map(str::to_owned).unwrap_or_else(|| {
            use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
            URL_SAFE_NO_PAD.encode(rand::random::<[u8; 12]>())
        });
        ensure!(
            handle.len() <= 253
                && handle
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b)),
            "Invalid owner handle"
        );
        self.write(|db| {
            assert_unique(db, &owner, &key, slug)?;
            if id.is_some() {
                require_admin(db, &key)?;
                db.execute(
                    "UPDATE circles SET label=? WHERE owner=? AND id=?",
                    params![slug, owner, key],
                )?;
            } else {
                ensure!(
                    !self.uses_legacy_link(),
                    "Create circles on the primary account device"
                );
                db.execute("INSERT INTO circle_admins VALUES(?)", [&key])?;
                db.execute(
                    "INSERT INTO circles VALUES(?,?,?,0,1)",
                    params![owner, key, slug],
                )?;
                db.execute(
                    "INSERT INTO circle_people VALUES(?,?,?,?)",
                    params![owner, key, owner, name],
                )?;
            }
            db.execute(
                "INSERT INTO circle_info VALUES(?,?,?) ON CONFLICT(owner,id) DO UPDATE
                SET handle=CASE WHEN excluded.handle='' THEN handle ELSE excluded.handle END",
                params![owner, key, handle],
            )?;
            fanout(db, self.identity(), &key, None, None)?;
            info(db, &owner, &key)
        })
    }
    /// Resolve a joined circle locally. No handle lookup or roster leaves this device.
    pub fn owned_audience(&self, target: &str) -> Result<Audience> {
        let me = self.identity().public_key();
        let url = target.strip_prefix("https://");
        let address = url.map_or(target, |url| url.split(['?', '#']).next().unwrap_or(url));
        let (namespace, path) = address.split_once('/').unwrap_or(("", ""));
        let slug = if let Some(slug) = path.strip_prefix("o/") {
            let slug = slug.strip_suffix('/').unwrap_or(slug);
            ensure!(slug_ok(slug), "Expected one circle slug after /o/");
            slug
        } else {
            // The original bare handle/slug remains a local alias. A website's
            // root-level URLs belong to the site, even if a circle has that name.
            ensure!(url.is_none(), "Circle URLs use https://handle/o/slug");
            path
        };
        let db = self.connection()?;
        let ids: Vec<String> = db.prepare("SELECT c.id FROM circles c JOIN circle_people p ON p.owner=c.owner AND p.id=c.id
            LEFT JOIN circle_info i ON i.owner=c.owner AND i.id=c.id
            WHERE c.active=1 AND p.author=?1 AND ((?2='' AND c.id=?3) OR (?2<>'' AND (c.owner=?2 OR i.handle=?2 COLLATE NOCASE) AND c.label=?4)) LIMIT 2")?
            .query_map(params![me,namespace,target,slug],|row|row.get(0))?.collect::<rusqlite::Result<_>>()?;
        ensure!(ids.len() == 1, "Choose one joined, unambiguous circle");
        Ok(Audience {
            id: ids.into_iter().next().unwrap(),
        })
    }
    pub fn circle_handle(&self, owner: &str, id: &str) -> Result<String> {
        Ok(self.connection()?.query_row(
            "SELECT handle FROM circle_info WHERE owner=? AND id=?",
            params![owner, id],
            |r| r.get(0),
        )?)
    }

    pub fn joined_circle_host(&self, id: &str) -> Result<(String, String)> {
        let db = self.connection()?;
        let mut query = db.prepare(
            "SELECT c.owner,i.handle FROM circles c
            JOIN circle_info i ON i.owner=c.owner AND i.id=c.id
            JOIN circle_people p ON p.owner=c.owner AND p.id=c.id
            WHERE c.active=1 AND c.id=? AND p.author=? LIMIT 2",
        )?;
        let mut rows = query.query(params![id, self.identity().public_key()])?;
        let row = rows.next()?.context("Join this circle before posting.")?;
        let host = (row.get(0)?, row.get(1)?);
        ensure!(rows.next()?.is_none(), "Ambiguous circle ID");
        Ok(host)
    }

    pub fn copy_circle_members(&self, id: &str, source_owner: &str, source_id: &str) -> Result<()> {
        let owner = self.identity().public_key();
        self.write(|db| {
            require_admin(db,id)?;
            let joined: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM circles WHERE owner=? AND id=? AND active=1)",params![source_owner, source_id],|r|r.get(0))?;
            ensure!(joined && (source_owner!=owner || source_id!=id),"Choose another joined circle");
            db.execute("INSERT OR IGNORE INTO circle_people(owner,id,author,name) SELECT ?1,?2,author,name FROM circle_people WHERE owner=?3 AND id=?4",params![owner,id,source_owner,source_id])?;
            fanout(db,self.identity(),id,None,None)?;
            Ok(())
        })
    }
    pub fn circle_members(&self, id: &str) -> Result<Vec<String>> {
        Ok(
            people(&*self.connection()?, &self.identity().public_key(), id)?
                .into_iter()
                .filter(|m| m.author != self.identity().public_key())
                .map(|m| m.author)
                .collect(),
        )
    }
    pub fn circle_invitation(&self, id: &str, recipient: &str, active: bool) -> Result<String> {
        self.change_member(id, recipient, "", active)
    }
    pub fn change_member(
        &self,
        id: &str,
        recipient: &str,
        name: &str,
        active: bool,
    ) -> Result<String> {
        let owner = self.identity().public_key();
        let supplied = (!valid_id(recipient)).then_some(recipient);
        let author = supplied.map(Identity::mail_author).transpose()?;
        let recipient = author.as_deref().unwrap_or(recipient);
        ensure!(
            valid_id(recipient) && recipient != owner && validate_name(name),
            "Choose another MDT author and a valid display name"
        );
        self.write(|db| {
            require_admin(db, id)?;
            if active {
                if let Some(value) = supplied {
                    remember_address(db, recipient, value)?;
                } else {
                    self.resolve_mail_address(db, recipient)?;
                }
                db.execute("INSERT INTO circle_people VALUES(?,?,?,?) ON CONFLICT(owner,id,author) DO UPDATE SET name=excluded.name",
                    params![owner,id,recipient,name])?;
            } else {
                let changed=db.execute("DELETE FROM circle_people WHERE owner=? AND id=? AND author=?",params![owner,id,recipient])?;
                ensure!(changed==1,"Member is not in the circle");
            }
            let envelope=fanout(db,self.identity(),id,(!active).then_some(recipient),Some(recipient))?.context("Missing delivery")?;
            Ok(serde_json::to_string(&envelope)?)
        })
    }
    fn resolve_mail_address(&self, db: &Connection, recipient: &str) -> Result<()> {
        if !db.query_row(
            "SELECT EXISTS(SELECT 1 FROM circle_addresses WHERE author=?)",
            [recipient],
            |r| r.get::<_, bool>(0),
        )? {
            let raw: String = db
                .query_row(
                    "SELECT data FROM posts WHERE author=? LIMIT 1",
                    [recipient],
                    |r| r.get(0),
                )
                .optional()?
                .context(
                    "A signed MDT post or invitation address from this person is needed first",
                )?;
            let post = crate::archive::hydrate(self.root(), db, serde_json::from_str(&raw)?)?;
            remember_address(db, recipient, &Identity::address_from_document(&post)?)?;
        }
        Ok(())
    }
    pub(crate) fn queue_connect(
        &self,
        db: &Connection,
        snapshot: crate::connect::Snapshot,
    ) -> Result<Envelope> {
        let recipient = snapshot.recipient.clone();
        self.resolve_mail_address(db, &recipient)?;
        queue(
            db,
            self.identity(),
            &recipient,
            &snapshot.channel(),
            snapshot.revision,
            Message::ConnectV1(snapshot),
        )
    }
    pub fn pending_circle_mail(&self) -> Result<Vec<Envelope>> {
        self.queued_circle_mail(crate::circle_mail::PAGE)
    }
    pub fn next_circle_mail(&self) -> Result<Option<Envelope>> {
        Ok(self.queued_circle_mail(1)?.pop())
    }
    fn queued_circle_mail(&self, limit: usize) -> Result<Vec<Envelope>> {
        let db = self.connection()?;
        let rows = db
            .prepare(
                "SELECT o.data FROM circle_outgoing o LEFT JOIN connect_sent c ON c.slot=o.slot
                WHERE c.slot IS NULL OR c.expires>? ORDER BY o.rowid LIMIT ?",
            )?
            .query_map([crate::now() as i64, limit as i64], |r| {
                r.get::<_, String>(0)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.iter().map(|s| Ok(serde_json::from_str(s)?)).collect()
    }
    pub fn sent_circle_mail(&self, mail: &Envelope) -> Result<()> {
        self.write(|db| {
            db.execute(
                "DELETE FROM circle_outgoing WHERE slot=? AND revision=?",
                params![mail.slot, mail.revision],
            )?;
            Ok(())
        })
    }
    fn decode_circle_mail(&self, envelope: &Envelope) -> Result<Signed> {
        let update: Signed = serde_json::from_slice(&envelope.open(self.identity())?)?;
        update.verify()?;
        let me = self.identity().public_key();
        match &update.message {
            Message::Roster(r) => {
                ensure!(
                    r.owner == update.sender
                        && r.recipient == me
                        && valid_circle_id(&r.id)
                        && slug_ok(&r.slug)
                        && r.revision == envelope.revision
                        && r.handle.len() <= 253
                        && r.handle
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b)),
                    "Invalid roster"
                );
                ensure!(
                    r.members.len() <= MAX_MEMBERS
                        && r.members.len() == r.addresses.len()
                        && r.members
                            .iter()
                            .zip(&r.addresses)
                            .all(|(member, address)| Identity::mail_author(address)
                                .is_ok_and(|author| author == member.author))
                        && r.members.windows(2).all(|w| w[0].author < w[1].author)
                        && r.members
                            .iter()
                            .all(|m| valid_id(&m.author) && validate_name(&m.name)),
                    "Invalid roster entries"
                );
                ensure!(
                    if r.active {
                        r.members.iter().any(|m| m.author == me)
                            && r.members.iter().any(|m| m.author == r.owner)
                    } else {
                        r.members.is_empty()
                    },
                    "Invalid roster membership"
                );
            }
            Message::ConnectV1(snapshot) => {
                snapshot.validate(&update.sender, &me, envelope.revision)?;
            }
            Message::DevicePostV1(p) => ensure!(
                p.account == me
                    && valid_id(&update.sender)
                    && update.sender != me
                    && p.revision == envelope.revision
                    && p.revision <= 9_007_199_254_740_991,
                "Invalid device proposal"
            ),
            Message::Preference(p) => ensure!(
                update.sender == me
                    && valid_id(&p.owner)
                    && valid_circle_id(&p.id)
                    && p.revision == envelope.revision,
                "Invalid subscription preference"
            ),
        }
        Ok(update)
    }
    fn invitation_roster(&self, ticket: &str) -> Result<Roster> {
        ensure!(ticket.len() < 48 * 1024, "Invitation too large");
        let envelope = serde_json::from_str(ticket)?;
        let update = self.decode_circle_mail(&envelope)?;
        let Message::Roster(r) = update.message else {
            anyhow::bail!("Expected a roster invitation")
        };
        Ok(r)
    }
    /// Inspect the signed, decrypted invitation before committing membership.
    /// A removal must stay applicable even after the recipient disconnects.
    pub fn invitation_host(&self, ticket: &str) -> Result<Option<(String, String)>> {
        let roster = self.invitation_roster(ticket)?;
        Ok(roster.active.then_some((roster.owner, roster.handle)))
    }
    pub fn accept_circle(&self, ticket: &str) -> Result<()> {
        let r = self.invitation_roster(ticket)?;
        self.write(|db| {
            apply_roster(db, &r)?;
            let current: i64 = db.query_row(
                "SELECT sequence FROM circles WHERE owner=? AND id=?",
                params![r.owner, r.id],
                |v| v.get(0),
            )?;
            if current == r.revision && r.active {
                self.preference(db, &r.owner, &r.id, true)?;
            }
            Ok(())
        })
    }
    fn preference(&self, db: &Connection, owner: &str, id: &str, active: bool) -> Result<()> {
        ensure!(
            owner != self.identity().public_key(),
            "The creator always belongs to the circle"
        );
        let previous: i64 = db.query_row(
            "SELECT COALESCE(MAX(revision),0) FROM circle_preferences WHERE owner=? AND id=?",
            params![owner, id],
            |r| r.get(0),
        )?;
        let clock = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_micros() as i64;
        let p = Preference {
            owner: owner.into(),
            id: id.into(),
            revision: preference_revision(self.identity(), owner, id, clock, previous, active)?,
            active,
        };
        apply_preference(db, &p)?;
        queue(
            db,
            self.identity(),
            &self.identity().public_key(),
            &format!("choice/{owner}/{id}"),
            p.revision,
            Message::Preference(p),
        )?;
        Ok(())
    }
    pub fn choose_circle(&self, owner: &str, id: &str, active: bool) -> Result<()> {
        self.write(|db|{
            if active{ensure!(db.query_row("SELECT EXISTS(SELECT 1 FROM circle_people WHERE owner=? AND id=? AND author=?)",params![owner,id,self.identity().public_key()],|r|r.get::<_,bool>(0))?,"No current invitation");}
            self.preference(db,owner,id,active)
        })
    }
    pub fn unsubscribe_circle(&self, owner: &str, id: &str) -> Result<()> {
        self.choose_circle(owner, id, false)
    }
    pub fn receive_circle_mail(&self, item: &MailItem, cursor_key: &str) -> Result<()> {
        // Malformed third-party messages cannot block later invitations. Local write
        // failures leave the cursor in place so valid mail is retried.
        let decoded = self.decode_circle_mail(&item.envelope).ok();
        self.write(|db| {
            if let Some(signed) = decoded {
                match &signed.message {
                    Message::Roster(r) => apply_roster(db,r)?,
                    Message::Preference(p) => apply_preference(db,p)?,
                    Message::DevicePostV1(p) => devices::receive(db,&signed,p)?,
                    Message::ConnectV1(snapshot) => {
                        let sender = &signed.sender;
                        if crate::connect::receive(self, db, sender, snapshot)? {
                            remember_address(db, sender, &Identity::address_from_control(&signed.signature)?)?;
                            crate::connect::respond(self, db, sender, snapshot)?;
                        }
                    }
                }
            }
            db.execute("INSERT INTO settings VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![cursor_key,item.cursor.to_string()])?;
            Ok(())
        })
    }
}
fn apply_roster(db: &Connection, r: &Roster) -> Result<()> {
    let before: i64 = db.query_row(
        "SELECT COALESCE(MAX(sequence),0) FROM circles WHERE owner=? AND id=?",
        params![r.owner, r.id],
        |row| row.get(0),
    )?;
    if before >= r.revision {
        return Ok(());
    }
    let choice: Option<bool> = db
        .query_row(
            "SELECT active FROM circle_preferences WHERE owner=? AND id=?",
            params![r.owner, r.id],
            |row| row.get(0),
        )
        .optional()?;
    let active = if !r.active {
        0
    } else if r.owner == r.recipient {
        1
    } else {
        choice.map_or(2, i64::from)
    };
    db.execute("INSERT INTO circles VALUES(?,?,?,?,?) ON CONFLICT(owner,id) DO UPDATE SET label=excluded.label,sequence=excluded.sequence,active=excluded.active",params![r.owner,r.id,r.slug,r.revision,active])?;
    db.execute("INSERT INTO circle_info VALUES(?,?,?) ON CONFLICT(owner,id) DO UPDATE SET handle=excluded.handle",params![r.owner,r.id,r.handle])?;
    db.execute(
        "DELETE FROM circle_people WHERE owner=? AND id=?",
        params![r.owner, r.id],
    )?;
    for (m, address) in r.members.iter().zip(&r.addresses) {
        remember_address(db, &m.author, address)?;
        db.execute(
            "INSERT INTO circle_people VALUES(?,?,?,?)",
            params![r.owner, r.id, m.author, m.name],
        )?;
    }
    Ok(())
}
// Legacy shared-key profiles can make opposite choices at the same clock tick,
// especially after a clock adjustment. Equal revisions must always represent the same choice.
// Blind the tie-break bit so the relay cannot read join/leave from its parity.
fn preference_revision(
    identity: &Identity,
    owner: &str,
    id: &str,
    clock: i64,
    previous: i64,
    active: bool,
) -> Result<i64> {
    let tick = clock.max(previous / 2 + 1);
    let tie_key = identity.sign(&domain_bytes(
        b"MDT private preference ordering\0",
        &(owner, id, tick),
    )?);
    let mask = sha2::Sha256::digest(tie_key.as_bytes())[0] & 1;
    tick.checked_mul(2)
        .and_then(|value| value.checked_add(i64::from(mask ^ u8::from(active))))
        .context("Circle preference sequence exhausted")
}

fn apply_preference(db: &Connection, p: &Preference) -> Result<()> {
    if db.execute("INSERT INTO circle_preferences VALUES(?,?,?,?) ON CONFLICT(owner,id) DO UPDATE SET revision=excluded.revision,active=excluded.active WHERE excluded.revision>circle_preferences.revision",params![p.owner,p.id,p.revision,p.active])?>0 {
        db.execute("UPDATE circles SET active=? WHERE owner=? AND id=? AND EXISTS(SELECT 1 FROM circle_people WHERE owner=? AND id=?)",params![p.active,p.owner,p.id,p.owner,p.id])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paired_choices_converge_even_when_the_clock_moves_backwards() {
        let account = Identity::generate();
        let next = |clock, previous, active| {
            preference_revision(&account, "owner", "circle", clock, previous, active).unwrap()
        };
        for clock in [50, 200] {
            let join = next(clock, 210, true);
            let leave = next(clock, 210, false);
            assert!(join > 210 && leave > 210 && join != leave);
            assert_eq!(join, next(clock, 210, true));
            assert!(next(clock, join.max(leave), false) > join.max(leave));
        }
    }
}
