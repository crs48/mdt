//! A model can submit a proposal. Only the trusted desktop and authenticated
//! local API can inspect the queue and claim a specific reviewed action.
use crate::{Host, PublishInput};
use anyhow::{Context, Result, ensure};
use mdt_core::{Identity, catalog::Catalog, circles, document::valid_id, library, now};
use mdt_net::seeding::{Mode, Network};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs::File, path::Path};

const TTL: u64 = 30 * 60;
const MAX_PENDING: usize = 24;
const MAX_INPUT: usize = 24 * 1024;
const QUEUE: &str = ".mdt/private/agent-actions.json";
const LOCK: &str = ".mdt/private/agent-actions.lock";

/// This is an allowlist. Never deserialize tool input into an arbitrary Request.
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Post {
        body: String,
        reply_to: Option<String>,
        circle_id: Option<String>,
    },
    Follow {
        author: String,
        #[serde(default)]
        name: String,
        #[serde(default = "crate::yes")]
        enabled: bool,
    },
    Sync {
        ticket: String,
        author: Option<String>,
    },
    Seeding {
        mode: Option<Mode>,
        network: Option<Network>,
    },
    Invite {
        circle_id: String,
        recipient: String,
        #[serde(default)]
        name: String,
    },
    Morning {
        base: String,
        plan: String,
    },
}

pub fn tools() -> Vec<Value> {
    let key = json!({"type":"string","pattern":"^[0-9a-f]{64}$"});
    let circle = json!({"type":"string","pattern":"^[A-Za-z0-9_-]{16}$"});
    let name = json!({"type":"string","maxLength":80});
    let proposal = |kind: &str, description: &str, properties: Value, required: &[&str]| {
        json!({
            "name":format!("propose_{kind}"),
            "description":format!("{description} Queues a private proposal for human review. Nothing executes until approved."),
            "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
            "annotations":{"readOnlyHint":false,"destructiveHint":false,"openWorldHint":false}
        })
    };
    vec![
        proposal(
            "post",
            "Draft an AI-credited public MDT post or invitation. Optional reply_to inherits the audience. A circle_id labels a public post, never private. Do not specify both.",
            json!({"body":{"type":"string","minLength":1,"maxLength":16384},"reply_to":key,"circle_id":circle}),
            &["body"],
        ),
        proposal(
            "follow",
            "Follow an MDT author by key, or unfollow with enabled=false.",
            json!({"author":key,"name":name,"enabled":{"type":"boolean","default":true}}),
            &["author"],
        ),
        proposal(
            "invite",
            "Invite one author to a circle you administer. Use an MDT mail address or a known author's ID. Approval shares the member roster with the invitee and updates the group.",
            json!({"circle_id":circle,"recipient":{"type":"string","pattern":"^([0-9a-f]{64}|mdt-mail-v1:[A-Za-z0-9_-]{86})$"},"name":name}),
            &["circle_id", "recipient"],
        ),
        proposal(
            "sync",
            "Pull public posts and media from a signed peer ticket. Optional author selects a replica feed.",
            json!({"ticket":{"type":"string","maxLength":16384},"author":key}),
            &["ticket"],
        ),
        proposal(
            "seeding",
            "Configure peer upload budgets. Supply a mode, network classification or both.",
            json!({"mode":{"type":"string","enum":["auto","off","light","plugged","full"]},"network":{"type":"string","enum":["unknown","metered","unmetered"]}}),
            &[],
        ),
        proposal(
            "morning",
            "Change the Morning feed. Use the revision from read_morning as base. Plan is JSON text [1,\"following\",window,steps], window 1–1000. Steps are optional [\"boost\",signal,points] where signal is reply, reciprocal or a full MDT tag and points -100..100, optional [\"per-author\",n], then [\"take\",n]. Counts 1–100.",
            json!({"base":{"type":"string"},"plan":{"type":"string","maxLength":8192}}),
            &["base", "plan"],
        ),
    ]
}

fn visible(text: &str) -> bool {
    text.chars().all(|c| {
        !matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            && (!c.is_control() || matches!(c, '\r' | '\n' | '\t'))
    })
}

fn invite_author(recipient: &str) -> Result<String> {
    if valid_id(recipient) {
        Ok(recipient.to_owned())
    } else {
        Identity::mail_author(recipient)
    }
}

impl Action {
    /// Validate both at creation and before execution. Human summaries never
    /// use freeform text or display names supplied by a model.
    fn summary(&self, me: &str) -> Result<String> {
        let person = |key: &str, name: &str| {
            ensure!(valid_id(key) && key != me, "Expected another MDT author");
            ensure!(
                name.len() <= 80 && visible(name) && !name.chars().any(char::is_control),
                "Invalid display name"
            );
            Ok::<_, anyhow::Error>(())
        };
        let circle = |id: &str| circles::Audience { id: id.into() }.attach("").map(|_| ());
        Ok(match self {
            Self::Post {
                body,
                reply_to,
                circle_id,
            } => {
                ensure!(
                    !body.trim().is_empty() && body.len() <= 16_384 && visible(body),
                    "Expected nonempty Markdown up to 16 KiB without hidden control characters"
                );
                ensure!(
                    !body.contains(circles::PREFIX) && !body.contains("<!--mdt-display:"),
                    "Do not embed audience or attribution directives"
                );
                ensure!(
                    !["[Like]", "[Repost]", "[Bookmark]"]
                        .iter()
                        .any(|prefix| body
                            .strip_prefix(prefix)
                            .is_some_and(|s| s.starts_with("(mdt://post/"))),
                    "Use the post's reaction buttons for likes, reposts or bookmarks"
                );
                match (reply_to, circle_id) {
                    (Some(_), Some(_)) => {
                        anyhow::bail!("Replies inherit the parent post's audience")
                    }
                    (Some(id), _) => {
                        ensure!(valid_id(id), "Invalid reply ID");
                        format!("Publish a public MDT reply to {id} with AI credit")
                    }
                    (_, Some(id)) => {
                        circle(id)?;
                        format!("Publish a public MDT post for circle {id} with AI credit")
                    }
                    _ => "Publish a public MDT post with AI credit".into(),
                }
            }
            Self::Follow {
                author,
                name,
                enabled,
            } => {
                person(author, name)?;
                format!("{} {author}", if *enabled { "Follow" } else { "Unfollow" })
            }
            Self::Invite {
                circle_id,
                recipient,
                name,
            } => {
                let author = invite_author(recipient)?;
                person(&author, name)?;
                circle(circle_id)?;
                format!("Invite {author} to circle {circle_id} and share its roster")
            }
            Self::Sync { ticket, author } => {
                let peer = mdt_net::decode_ticket(ticket)?;
                ensure!(peer.author != me, "Choose a different peer");
                let target = author.as_ref().unwrap_or(&peer.author);
                ensure!(valid_id(target), "Invalid sync author");
                format!(
                    "Download public posts and media by {target} from peer {}",
                    peer.author
                )
            }
            Self::Seeding { mode, network } => {
                ensure!(
                    mode.is_some() || network.is_some(),
                    "Supply a seeding mode or network classification"
                );
                "Change peer upload settings on this device".into()
            }
            Self::Morning { base, plan } => {
                ensure!(
                    base == "default"
                        || (base.len() == 32 && base.bytes().all(|b| b.is_ascii_hexdigit())),
                    "Invalid Morning revision"
                );
                mdt_core::morning::validate_plan(plan)?;
                "Change your Morning feed ranking".into()
            }
        })
    }

    async fn execute(self, host: &Host, id: &str) -> Result<Value> {
        match self {
            Self::Post {
                body,
                reply_to,
                circle_id,
            } => {
                if let Some(parent) = &reply_to {
                    ensure!(
                        Catalog::open(host.store.root())?
                            .read(parent, false)?
                            .is_some(),
                        "Reply target is no longer publicly available"
                    );
                }
                host.publish(PublishInput {
                    feedback: None,
                    ai: vec![mdt_core::AiCredit {
                        provider: "unknown".into(),
                        model: None,
                        reported: false,
                        chat_history: None,
                    }],
                    circle_id,
                    body,
                    reply_to,
                    attachments: vec![],
                    idempotency_key: Some(format!("proposal-{id}")),
                    resolve_mentions: false,
                    destinations: vec![],
                })
                .await
            }
            Self::Follow {
                author,
                name,
                enabled,
            } => {
                ensure!(
                    !enabled || !host.store.is_blocked(&author)?,
                    "Author blocked"
                );
                // "Follow" is not permission to overwrite an existing private alias.
                if enabled
                    && host
                        .store
                        .follows()?
                        .iter()
                        .any(|contact| contact.author == author)
                {
                    return Ok(json!({"author":author,"following":true,"unchanged":true}));
                }
                host.follow(&author, &name, enabled)
            }
            Self::Invite {
                circle_id,
                recipient,
                name,
            } => {
                let author = invite_author(&recipient)?;
                ensure!(!host.store.is_blocked(&author)?, "Author blocked");
                ensure!(
                    !host.store.circle_members(&circle_id)?.contains(&author),
                    "Author already belongs to this circle"
                );
                host.circle_invitation(&circle_id, &recipient, &name, true)
                    .await?;
                Ok(json!({"queued":true,"circle_id":circle_id,"recipient":author}))
            }
            Self::Sync { ticket, author } => {
                let peer = mdt_net::decode_ticket(&ticket)?;
                ensure!(!host.store.is_blocked(&peer.author)?, "Peer blocked");
                if let Some(key) = &author {
                    ensure!(!host.store.is_blocked(key)?, "Author blocked");
                }
                host.sync(&ticket, author.as_deref()).await
            }
            Self::Seeding { mode, network } => host.seeding(mode, network).await,
            Self::Morning { base, plan } => Ok(serde_json::to_value(
                host.store.apply_morning(&base, &plan)?,
            )?),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    nonce: String,
    profile_author: String,
    created_at: u64,
    action: Action,
}

impl Proposal {
    // Bind the review ID to the exact action, identity, time and random nonce.
    // Changing any field invalidates previously displayed approval buttons.
    fn id(&self) -> Result<String> {
        Ok(hex::encode(Sha256::digest(serde_json::to_vec(self)?)))
    }

    fn review(&self) -> Result<Value> {
        Ok(
            json!({"status":"pending","id":self.id()?,"profile_author":self.profile_author,
            "summary":self.action.summary(&self.profile_author)?,
            "created_at":self.created_at,"expires_at":self.created_at+TTL,"action":self.action}),
        )
    }
}

// An independent lock also covers stdio MCP processes while the app owns
// profile.lock. Release it before any signing, networking or model work.
fn queue<T>(
    root: &Path,
    me: &str,
    edit: impl FnOnce(&mut Vec<Proposal>) -> Result<T>,
) -> Result<T> {
    let path = library::checked_path(root, Path::new(QUEUE))?;
    let lock = library::checked_path(root, Path::new(LOCK))?;
    mdt_core::identity::private_directory(lock.parent().unwrap())?;
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock)?;
    lock.lock()?;
    let mut items: Vec<Proposal> = if path.try_exists()? {
        serde_json::from_slice(&library::read_bounded(&path, crate::MAX_FRAME)?)?
    } else {
        vec![]
    };
    ensure!(
        items.len() <= MAX_PENDING,
        "Too many entries in proposal queue"
    );
    let before = items.len();
    let time = now();
    let mut seen = HashSet::new();
    items.retain(|item| {
        item.profile_author == me
            && item.created_at <= time
            && time - item.created_at < TTL
            && valid_id(&item.nonce)
            && seen.insert(item.nonce.clone())
    });
    let count = items.len();
    let result = edit(&mut items);
    if items.len() != count || before != count {
        library::write_private_json(root, Path::new(QUEUE), &items, crate::MAX_FRAME)?;
    }
    result
}

pub fn propose(root: &Path, name: &str, mut args: Value) -> Result<Value> {
    ensure!(
        serde_json::to_vec(&args)?.len() <= MAX_INPUT,
        "Proposal exceeds 24 KiB"
    );
    let kind = name
        .strip_prefix("propose_")
        .context("Unknown proposal tool")?;
    let fields = args
        .as_object_mut()
        .context("Expected proposal arguments")?;
    ensure!(
        fields.insert("kind".into(), json!(kind)).is_none(),
        "Unexpected action kind"
    );
    let action: Action = serde_json::from_value(args)?;
    let me = Catalog::open(root)?.profile_author()?;
    action.summary(&me)?;
    queue(root, &me, |items| {
        let input = serde_json::to_value(&action)?;
        for item in items.iter() {
            if serde_json::to_value(&item.action)? == input {
                return item.review();
            }
        }
        ensure!(
            items.len() < MAX_PENDING,
            "Review pending proposals before adding more"
        );
        let proposal = Proposal {
            nonce: hex::encode(rand::random::<[u8; 32]>()),
            profile_author: me.clone(),
            created_at: now(),
            action,
        };
        let review = proposal.review()?;
        items.push(proposal);
        Ok(review)
    })
}

pub(super) async fn pending(host: &Host) -> Result<Value> {
    let store = host.store.clone();
    tokio::task::spawn_blocking(move || {
        queue(store.root(), &store.identity().public_key(), |items| {
            Ok(Value::Array(
                items.iter().map(Proposal::review).collect::<Result<_>>()?,
            ))
        })
    })
    .await?
}

pub(super) async fn decide(host: &Host, id: String, approve: bool) -> Result<Value> {
    ensure!(valid_id(&id), "Invalid proposal ID");
    let store = host.store.clone();
    let target = id.clone();
    // Persist the claim before the first side effect. A timeout or error must
    // never leave a second attempt armed for an operation that may have run.
    let action = tokio::task::spawn_blocking(move || {
        queue(store.root(), &store.identity().public_key(), |items| {
            for (index, item) in items.iter().enumerate() {
                if item.id()? == target {
                    item.action.summary(&item.profile_author)?;
                    return Ok(items.remove(index).action);
                }
            }
            anyhow::bail!("Proposal not found, expired, changed or already reviewed")
        })
    })
    .await??;
    let result = if approve {
        action.execute(host, &id).await?
    } else {
        Value::Null
    };
    Ok(json!({"id":id,"approved":approve,"result":result}))
}
