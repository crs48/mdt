//! Recipient-specific invitations, not posts. Each action replaces only its own
//! slot. A recipient keeps a revision even after dismissing or forgetting it.
pub mod links;
mod storage;

use crate::{Store, document::valid_id, now};
use anyhow::{Context, Result, ensure};
use links::Card;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
pub(crate) use storage::{forget, initialize, unfollow};

const DAY: u64 = 86400;
const MAX_SELECTED: usize = 128;
const MAX_REVISION: i64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Requests {
    Anyone,
    #[default]
    Mutuals,
    Nobody,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Calls {
    #[default]
    Mutuals,
    Selected,
    Nobody,
}
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub card: Option<Card>,
    pub requests: Requests,
    pub automatic: bool,
    pub calls: Calls,
    pub selected: Vec<String>,
}
impl Settings {
    fn allows(&self, kind: Kind, sender: &str, mutual: bool) -> bool {
        if kind == Kind::Call {
            match self.calls {
                Calls::Nobody => false,
                Calls::Mutuals => mutual,
                Calls::Selected => self.selected.iter().any(|id| id == sender),
            }
        } else {
            match self.requests {
                Requests::Anyone => true,
                Requests::Mutuals => mutual,
                Requests::Nobody => false,
            }
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Request,
    Card,
    Talk,
    Call,
    Write,
}
impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Request => "request",
            Self::Card => "card",
            Self::Talk => "talk",
            Self::Call => "call",
            Self::Write => "write",
        }
    }
    fn ttl(self) -> u64 {
        match self {
            Self::Call => 180,
            Self::Write => 4 * 3600,
            _ => 3 * DAY,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConnectAction {
    Settings {
        settings: Settings,
    },
    Send {
        author: String,
        kind: Kind,
        post: Option<String>,
        link: Option<String>,
        #[serde(default)]
        share: bool,
        expires: Option<u64>,
    },
    Dismiss {
        id: String,
    },
    Forget {
        author: String,
    },
}

#[derive(Debug, Serialize)]
pub struct ConnectState {
    pub settings: Settings,
    pub contacts: Vec<Contact>,
    pub invitations: Vec<Invitation>,
    pub pending: usize,
}
#[derive(Debug, Serialize)]
pub struct Contact {
    pub author: String,
    pub name: String,
    pub card: Card,
}
#[derive(Debug, Serialize)]
pub struct Invitation {
    pub id: String,
    pub author: String,
    pub name: String,
    pub kind: Kind,
    pub post: Option<String>,
    pub link: Option<String>,
    pub expires: u64,
    pub card: Option<Card>,
}

/// Signed under a dedicated domain inside a recipient-encrypted envelope.
/// The sender key is bound by the signature. The follow claim is made only by
/// that key. It never replaces a local check against the recipient's own list.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Snapshot {
    pub(crate) recipient: String,
    pub(crate) revision: i64,
    #[serde(rename = "action")]
    kind: Kind,
    issued: u64,
    expires: u64,
    follows: bool,
    post: Option<String>,
    link: Option<String>,
    card: Option<Card>,
}
impl Snapshot {
    pub(crate) fn channel(&self) -> String {
        format!("connect/v1/{}", self.kind.key())
    }
    pub(crate) fn validate(&self, sender: &str, recipient: &str, revision: i64) -> Result<()> {
        ensure!(
            valid_id(sender)
                && valid_id(recipient)
                && sender != recipient
                && self.recipient == recipient
                && (1..=MAX_REVISION).contains(&revision)
                && self.revision == revision
                && self.issued > 0
                && self.issued <= now() + 60
                && self.expires > self.issued
                && self.expires - self.issued <= self.kind.ttl(),
            "Invalid Connect recipient, revision or expiry"
        );
        ensure!(
            match self.kind {
                Kind::Talk => self.post.as_deref().is_some_and(valid_id),
                _ => self.post.is_none(),
            } && match self.kind {
                Kind::Card => self.card.is_some(),
                Kind::Talk => true,
                _ => self.card.is_none(),
            } && match self.kind {
                Kind::Call | Kind::Write => self
                    .link
                    .as_deref()
                    .is_some_and(|url| valid_link(self.kind, url)),
                _ => self.link.is_none(),
            },
            "Unexpected Connect fields or invalid invitation link"
        );
        if let Some(card) = &self.card {
            ensure!(&card.normalized()? == card, "Invalid Connect card");
        }
        Ok(())
    }
}

// The desktop must additionally match its configured tracker origin before
// sending or joining. Never treat a room token as a general external URL.
fn valid_link(kind: Kind, raw: &str) -> bool {
    if raw.len() > 512 || !raw.starts_with("https://") {
        return false;
    }
    let Ok(url) = url::Url::parse(raw) else {
        return false;
    };
    let Some((action, token)) = url.fragment().and_then(|s| s.split_once('=')) else {
        return false;
    };
    let expected = if kind == Kind::Call {
        "call"
    } else {
        "compose"
    };
    valid_id(token)
        && action == expected
        && raw == format!("{}/#{expected}={token}", url.origin().ascii_serialization())
}

fn blocked(db: &Connection, author: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM blocked WHERE author=?)",
        [author],
        |r| r.get(0),
    )?)
}
fn follows(db: &Connection, author: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM follows WHERE author=?)",
        [author],
        |r| r.get(0),
    )?)
}
fn public_post(db: &Connection, id: &str, author: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM public_author_log l JOIN revision_nodes n ON n.id=l.post_id
        WHERE l.author=? AND l.post_id=? AND n.status='verified'
        AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=l.post_id))",
        params![author, id],
        |r| r.get(0),
    )?)
}

impl Store {
    pub fn connect_state(&self) -> Result<ConnectState> {
        storage::state(self, &*self.connection()?)
    }
    pub fn connect_action(&self, action: ConnectAction) -> Result<ConnectState> {
        self.write(|db| {
            self.apply_connect(db, action)?;
            storage::state(self, db)
        })
    }

    fn apply_connect(&self, db: &Connection, action: ConnectAction) -> Result<()> {
        let me = self.identity().public_key();
        match action {
            ConnectAction::Settings { mut settings } => {
                settings.card = settings.card.map(|c| c.normalized()).transpose()?;
                ensure!(
                    !settings.automatic
                        || (settings.card.is_some() && settings.requests != Requests::Nobody),
                    "Choose a contact method and allow requests before enabling automatic sharing"
                );
                ensure!(
                    settings.selected.len() <= MAX_SELECTED,
                    "Choose at most 128 people"
                );
                settings.selected.sort_unstable();
                settings.selected.dedup();
                for id in &settings.selected {
                    ensure!(
                        valid_id(id) && *id != me && !blocked(db, id)?,
                        "Invalid call recipient"
                    );
                }
                storage::save_settings(self, db, &settings)?;
            }
            ConnectAction::Send {
                author,
                kind,
                post,
                link,
                share,
                expires,
            } => {
                ensure!(
                    valid_id(&author) && author != me && !blocked(db, &author)?,
                    "Choose another unblocked MDT author"
                );
                ensure!(
                    !share || kind == Kind::Talk,
                    "Sharing a card here requires a post"
                );
                ensure!(
                    expires.is_none() || matches!(kind, Kind::Call | Kind::Write),
                    "Unexpected invitation expiry"
                );
                if let Some(id) = &post {
                    ensure!(
                        public_post(db, id, &author)?,
                        "Choose a public post written by this author"
                    );
                }
                let card = if kind == Kind::Card || share {
                    Some(
                        storage::settings(self, db)?
                            .card
                            .context("Save your contact method first")?,
                    )
                } else {
                    None
                };
                let issued = now();
                let snapshot = Snapshot {
                    follows: follows(db, &author)?,
                    recipient: author,
                    kind,
                    post,
                    link,
                    card,
                    issued,
                    expires: expires.unwrap_or(issued + kind.ttl()),
                    revision: 0,
                };
                queue(self, db, snapshot, false)?;
            }
            ConnectAction::Dismiss { id } => {
                ensure!(valid_id(&id), "Invalid invitation");
                db.execute(
                    "UPDATE connect_inbox SET sealed=NULL WHERE id=? AND sealed IS NOT NULL",
                    [id],
                )?;
            }
            ConnectAction::Forget { author } => {
                ensure!(valid_id(&author) && author != me, "Invalid contact");
                forget(db, &author)?;
            }
        }
        Ok(())
    }
}

fn queue(store: &Store, db: &Connection, mut snapshot: Snapshot, automatic: bool) -> Result<()> {
    let author = snapshot.recipient.clone();
    let kind = snapshot.kind.key();
    // Order card updates across both the card and talk slots even if
    // the system clock moves backwards.
    let last: i64 = db.query_row(
        "SELECT COALESCE(MAX(revision),0) FROM connect_sent WHERE author=?",
        [&author],
        |r| r.get(0),
    )?;
    let clock = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_micros() as i64;
    snapshot.revision = clock.max(last + 1);
    snapshot.validate(&store.identity().public_key(), &author, snapshot.revision)?;
    let (expires, shares, claim) = (snapshot.expires, snapshot.card.is_some(), snapshot.follows);
    let mail = store.queue_connect(db, snapshot)?;
    db.execute("INSERT INTO connect_sent VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(author,kind) DO UPDATE SET
        revision=excluded.revision, slot=excluded.slot, expires=excluded.expires, automatic=excluded.automatic,
        shares=excluded.shares, follows=excluded.follows",
        params![author, kind, mail.revision, mail.slot, expires as i64, automatic, shares, claim])?;
    Ok(())
}

/// Called only after both envelope and sender signatures have been checked.
/// Remember even declined versions so a later policy change cannot revive them.
pub(crate) fn receive(store: &Store, db: &Connection, sender: &str, s: &Snapshot) -> Result<bool> {
    if blocked(db, sender)? {
        return Ok(false);
    }
    let id = storage::invitation_id(sender, s);
    let changed = db.execute(
        "INSERT INTO connect_inbox VALUES (?,?,?,?,?,NULL)
         ON CONFLICT(author,kind) DO UPDATE SET revision=excluded.revision,
            expires=excluded.expires,id=excluded.id,sealed=NULL
         WHERE excluded.revision>connect_inbox.revision",
        params![sender, s.kind.key(), s.revision, s.expires as i64, id],
    )?;
    if changed == 0 || s.expires <= now() {
        return Ok(false);
    }
    let mutual = s.follows && follows(db, sender)?;
    let settings = storage::settings(store, db)?;
    let reply = s.kind == Kind::Card
        && db.query_row(
            "SELECT EXISTS(SELECT 1 FROM connect_sent WHERE author=?
            AND kind IN ('request','talk','card') AND expires>?)",
            params![sender, now() as i64],
            |r| r.get::<_, bool>(0),
        )?;
    if !reply && !settings.allows(s.kind, sender, mutual) {
        return Ok(false);
    }
    if let Some(post) = &s.post
        && !public_post(db, post, &s.recipient)?
    {
        return Ok(false);
    }
    storage::save_invitation(store, db, sender, &id, s)?;
    Ok(true)
}

/// Invocations are gated by receive(), so a duplicate, expired, or rejected
/// request cannot trigger another reply. Card responses never trigger replies.
pub(crate) fn respond(store: &Store, db: &Connection, sender: &str, s: &Snapshot) -> Result<()> {
    if s.kind != Kind::Request || !s.follows || !follows(db, sender)? {
        return Ok(());
    }
    let settings = storage::settings(store, db)?;
    if settings.automatic
        && let Some(card) = settings.card
    {
        let issued = now();
        queue(
            store,
            db,
            Snapshot {
                recipient: sender.into(),
                revision: 0,
                kind: Kind::Card,
                follows: true,
                post: None,
                link: None,
                card: Some(card),
                issued,
                expires: issued + Kind::Card.ttl(),
            },
            true,
        )?;
    }
    Ok(())
}
