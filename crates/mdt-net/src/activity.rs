//! Local, session-only payload observations. Unlike the persisted sharing ratio,
//! these include streamed bytes even if the transfer is later interrupted.
use crate::selection::Traffic;
use mdt_core::{Document, Store, catalog::Catalog};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    hash::{BuildHasher, RandomState},
    sync::{Arc, Mutex, OnceLock},
    time::Instant,
};

const HISTORY_SECONDS: usize = 300;
const RECENT: usize = 50;

#[derive(Debug, Serialize)]
pub struct Activity {
    pub uptime_ms: u64,
    pub uploaded_bytes: u64,
    pub downloaded_bytes: u64,
    pub active_peers: usize,
    /// Last 300 complete one-second intervals, oldest first, including idle time.
    pub history: Vec<Traffic>,
    /// Active transfers first, followed by up to 50 most recently ended.
    pub transfers: Vec<Transfer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Upload,
    Download,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Posts,
    Proofs,
    Media,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Active,
    Complete,
    Interrupted,
}

#[derive(Debug, Clone, Serialize)]
pub struct Transfer {
    pub id: u64,
    pub peer: String,
    pub direction: Direction,
    pub kind: Kind,
    pub bytes: u64,
    pub total_bytes: Option<u64>,
    pub elapsed_ms: u64,
    pub age_ms: u64,
    pub state: State,
    pub content: Option<Content>,
    #[serde(skip)]
    context: Option<Arc<Context>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Content {
    pub author: Option<String>,
    pub filename: Option<String>,
    pub mime: Option<String>,
    pub excerpt: Option<String>,
    pub count: usize,
}

/// Internal references only. Never serialize source IDs or retain whole posts.
#[derive(Debug)]
pub(crate) enum Subject {
    Posts {
        first: String,
        count: usize,
        mixed: bool,
    },
    Media(String),
}

impl Subject {
    pub fn posts(posts: &[Document]) -> Option<Self> {
        let mut visible = posts.iter().filter(|post| !post.is_withdrawal());
        let first = visible.next()?;
        let mut count = 1;
        let mut mixed = false;
        for post in visible {
            count += 1;
            mixed |= post.metadata.author != first.metadata.author
                || post.metadata.name != first.metadata.name;
        }
        Some(Self::Posts {
            first: first.id.clone(),
            count,
            mixed,
        })
    }
}

#[derive(Debug)]
struct Context {
    subject: Subject,
    // A content-addressed post is immutable. Recheck visibility on each
    // snapshot, but only verify and parse its signed source once per row.
    cached: OnceLock<(String, Content)>,
}

fn label(value: &str, limit: usize) -> Option<String> {
    let text = value
        .split_whitespace()
        .filter(|word| {
            !word.contains("mdt://")
                && !word.contains("mdt-display:")
                && !word.starts_with("media/")
                && !word
                    .as_bytes()
                    .split(|c| !c.is_ascii_hexdigit())
                    .any(|part| part.len() >= 64)
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut chars = text.chars().filter(|c| {
        !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    });
    let mut result: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        result.push('…');
    }
    (!result.is_empty()).then_some(result)
}

impl Context {
    fn resolve(&self, catalog: &Catalog) -> Option<Content> {
        let (id, count, ambiguous) = match &self.subject {
            Subject::Posts {
                first,
                count,
                mixed,
            } => {
                if !catalog.is_public(first).ok()? {
                    return None;
                }
                (first.clone(), *count, *mixed)
            }
            Subject::Media(hash) => {
                let (id, shared) = catalog.public_media_source(hash).ok()??;
                (id, 1, shared)
            }
        };
        if self.cached.get().is_none() {
            let post = catalog.document(&id, false).ok()??;
            if post.is_withdrawal() {
                return None;
            }
            let attachment = match &self.subject {
                Subject::Media(hash) => {
                    Some(post.metadata.attachments.iter().find(|a| a.hash == *hash)?)
                }
                Subject::Posts { .. } => None,
            };
            let content = Content {
                author: label(&post.metadata.name, 80),
                filename: attachment.and_then(|a| label(&a.name, 255)),
                mime: attachment.and_then(|a| label(&a.mime, 128)),
                excerpt: label(&post.plain_text(), 240),
                count,
            };
            let _ = self.cached.set((id.clone(), content));
        }
        let (source, cached) = self.cached.get()?;
        // Do not silently reassign a past transfer if its source was withdrawn.
        if *source != id {
            return None;
        }
        let mut content = cached.clone();
        if ambiguous {
            content.author = None;
            content.excerpt = None;
        }
        Some(content)
    }
}

struct Entry {
    transfer: Transfer,
    started: Instant,
    ended: Option<Instant>,
}

impl Entry {
    fn snapshot(&self, now: Instant) -> Transfer {
        let end = self.ended.unwrap_or(now);
        Transfer {
            elapsed_ms: end.duration_since(self.started).as_millis() as u64,
            age_ms: now.duration_since(end).as_millis() as u64,
            ..self.transfer.clone()
        }
    }
}

struct Log {
    next_id: u64,
    // Active entries are bounded by serving permits and outbound sync concurrency.
    active: BTreeMap<u64, Entry>,
    recent: VecDeque<Entry>,
    totals: Traffic,
    // One extra slot for the partial second. Tagging each slot with its second
    // avoids a timer or advancing a rolling window after a long idle period.
    bins: Vec<(u64, Traffic)>,
}

impl Log {
    fn record(&mut self, second: u64, direction: Direction, bytes: u64) {
        let index = (second % self.bins.len() as u64) as usize;
        let bin = &mut self.bins[index];
        if bin.0 != second {
            *bin = (second, Traffic::default());
        }
        for traffic in [&mut self.totals, &mut bin.1] {
            let count = match direction {
                Direction::Upload => &mut traffic.uploaded_bytes,
                Direction::Download => &mut traffic.downloaded_bytes,
            };
            *count = count.saturating_add(bytes);
        }
    }

    fn history(&self, current: u64) -> Vec<Traffic> {
        (1..=HISTORY_SECONDS as u64)
            .rev()
            .map(|offset| {
                let Some(second) = current.checked_sub(offset) else {
                    return Traffic::default();
                };
                let (tag, traffic) = self.bins[(second % self.bins.len() as u64) as usize];
                if tag == second {
                    traffic
                } else {
                    Traffic::default()
                }
            })
            .collect()
    }
}

pub(crate) struct Monitor {
    started: Instant,
    aliases: RandomState,
    log: Mutex<Log>,
}

impl Monitor {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            aliases: RandomState::new(),
            log: Mutex::new(Log {
                next_id: 0,
                active: BTreeMap::new(),
                recent: VecDeque::with_capacity(RECENT),
                totals: Traffic::default(),
                bins: vec![(0, Traffic::default()); HISTORY_SECONDS + 1],
            }),
        }
    }

    pub fn begin(
        &self,
        endpoint: iroh::EndpointId,
        direction: Direction,
        kind: Kind,
        total_bytes: Option<u64>,
    ) -> Guard<'_> {
        // Use a per-node random hash seed to avoid retaining peer identities.
        let alias = self.aliases.hash_one(endpoint) as u32;
        let mut log = self.log.lock().unwrap();
        log.next_id += 1;
        let id = log.next_id;
        log.active.insert(
            id,
            Entry {
                started: Instant::now(),
                ended: None,
                transfer: Transfer {
                    id,
                    peer: format!("Peer {alias:08X}"),
                    direction,
                    kind,
                    bytes: 0,
                    total_bytes,
                    elapsed_ms: 0,
                    age_ms: 0,
                    state: State::Active,
                    content: None,
                    context: None,
                },
            },
        );
        Guard {
            monitor: self,
            id,
            outcome: Some(State::Interrupted),
        }
    }

    pub fn snapshot(&self) -> Activity {
        let log = self.log.lock().unwrap();
        let now = Instant::now();
        let uptime = now.duration_since(self.started);
        let peers: HashSet<_> = log.active.values().map(|e| &e.transfer.peer).collect();
        Activity {
            uptime_ms: uptime.as_millis() as u64,
            uploaded_bytes: log.totals.uploaded_bytes,
            downloaded_bytes: log.totals.downloaded_bytes,
            active_peers: peers.len(),
            history: log.history(uptime.as_secs()),
            transfers: log
                .active
                .values()
                .rev()
                .chain(&log.recent)
                .map(|e| e.snapshot(now))
                .collect(),
        }
    }

    pub fn public_snapshot(&self, store: &Store) -> Activity {
        let mut result = self.snapshot();
        // Never hold the transfer mutex over disk access. One read-only
        // connection and reusable visibility statements serve the entire poll.
        let catalog = OnceLock::new();
        for row in &mut result.transfers {
            if let Some(context) = row.context.take() {
                row.content = catalog
                    .get_or_init(|| Catalog::open(store.root()).ok())
                    .as_ref()
                    .and_then(|db| context.resolve(db));
            }
        }
        result
    }

    pub fn media_hash(&self, id: u64) -> Option<String> {
        let log = self.log.lock().unwrap();
        let entry = log
            .active
            .get(&id)
            .or_else(|| log.recent.iter().find(|e| e.transfer.id == id))?;
        match &entry.transfer.context.as_ref()?.subject {
            Subject::Media(hash) => Some(hash.clone()),
            Subject::Posts { .. } => None,
        }
    }
}

/// Cancellation, timeouts and transport errors all retire the live row.
pub(crate) struct Guard<'a> {
    monitor: &'a Monitor,
    id: u64,
    outcome: Option<State>,
}

impl Guard<'_> {
    pub fn describe(&self, subject: Option<Subject>) {
        if let Some(subject) = subject {
            let mut log = self.monitor.log.lock().unwrap();
            log.active.get_mut(&self.id).unwrap().transfer.context = Some(Arc::new(Context {
                subject,
                cached: OnceLock::new(),
            }));
        }
    }

    pub fn progress(&self, bytes: u64) {
        let mut log = self.monitor.log.lock().unwrap();
        let entry = log.active.get_mut(&self.id).unwrap();
        entry.transfer.bytes = entry.transfer.bytes.saturating_add(bytes);
        let direction = entry.transfer.direction;
        log.record(self.monitor.started.elapsed().as_secs(), direction, bytes);
    }

    pub fn complete(mut self) {
        self.outcome = Some(State::Complete);
    }

    /// Empty page or proof poll. No payload was exchanged.
    pub fn empty(mut self) {
        self.outcome = None;
    }
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        let mut log = self.monitor.log.lock().unwrap();
        let mut entry = log.active.remove(&self.id).unwrap();
        if let Some(state) = self.outcome {
            entry.ended = Some(Instant::now());
            entry.transfer.state = state;
            if log.recent.len() == RECENT {
                log.recent.pop_back();
            }
            log.recent.push_front(entry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::{Download, Upload};

    #[test]
    fn signed_content_is_plain_bounded_and_rechecked_for_withdrawals() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store::open(root.path())?;
        store.set_setting("name", "@mira")?;
        let file = root.path().join("clouds.txt");
        std::fs::write(&file, "sample")?;
        let attachment = store.blobs().import(&file)?;
        let body = format!(
            "[Quote](mdt://post/{})\n\n<!--mdt-display:{{\"hidden\":true}}-->\n\n**Clouds** over [water](https://example.org) {}",
            "a".repeat(64),
            store.identity().public_key()
        );
        let post = store.publish_with_attachments(body, None, vec![attachment.clone()])?;
        let peer = iroh::SecretKey::from_bytes(&[1; 32]).public();
        let monitor = Monitor::new();
        let upload = monitor.begin(peer, Upload, Kind::Media, Some(attachment.size));
        upload.describe(Some(Subject::Media(attachment.hash.clone())));
        let download = monitor.begin(peer, Download, Kind::Posts, None);
        download.describe(Subject::posts(std::slice::from_ref(&post)));
        download.complete();
        let snapshot = monitor.public_snapshot(&store);
        assert_eq!(snapshot.transfers[0].state, State::Active);
        let media = snapshot.transfers[0].content.as_ref().unwrap();
        assert_eq!(media.filename.as_deref(), Some("clouds.txt"));
        assert_eq!(media.mime.as_deref(), Some("text/plain"));
        assert_eq!(
            monitor.media_hash(snapshot.transfers[0].id).as_deref(),
            Some(attachment.hash.as_str())
        );
        assert!(monitor.media_hash(snapshot.transfers[1].id).is_none());
        for row in &snapshot.transfers {
            let content = row.content.as_ref().unwrap();
            assert_eq!(content.author.as_deref(), Some("@mira"));
            assert_eq!(content.excerpt.as_deref(), Some("Clouds over water"));
            assert_eq!(content.count, 1);
        }
        let json = serde_json::to_string(&snapshot)?;
        for key in [&post.id, &attachment.hash, &post.metadata.author] {
            assert!(!json.contains(key));
        }
        assert_eq!(label(&"🌤".repeat(500), 240).unwrap().chars().count(), 241);
        upload.complete();
        store.withdraw(&post.id, String::new())?;
        assert!(
            monitor
                .public_snapshot(&store)
                .transfers
                .iter()
                .all(|row| row.content.is_none())
        );
        Ok(())
    }

    #[test]
    fn private_blocked_and_ambiguous_sources_never_supply_attribution() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let other_root = tempfile::tempdir()?;
        let store = Store::open(root.path())?;
        let other = Store::open(other_root.path())?;
        let file = root.path().join("shared.txt");
        std::fs::write(&file, "sample")?;
        let attachment = store.blobs().import(&file)?;
        let first =
            store.publish_with_attachments("First".into(), None, vec![attachment.clone()])?;
        let second = Document::create_with_attachments(
            other.identity(),
            "Second author",
            "Second".into(),
            None,
            None,
            vec![attachment.clone()],
        )?;
        let private = Document::create(other.identity(), "Private", "Import".into(), None, None)?;
        store.import_document(&private.to_markdown()?)?;
        let monitor = Monitor::new();
        let peer = iroh::SecretKey::from_bytes(&[1; 32]).public();
        let record = |doc: &Document| {
            let transfer = monitor.begin(peer, Download, Kind::Posts, None);
            transfer.describe(Subject::posts(std::slice::from_ref(doc)));
            transfer.complete();
        };
        record(&private);
        // Receiving the same signed document must not promote a local import.
        assert!(!store.receive_public(&private)?);
        assert!(
            monitor.public_snapshot(&store).transfers[0]
                .content
                .is_none()
        );
        assert!(store.receive_public(&second)?);
        record(&second);
        assert_eq!(
            monitor.public_snapshot(&store).transfers[0]
                .content
                .as_ref()
                .unwrap()
                .author
                .as_deref(),
            Some("Second author")
        );
        let page = monitor.begin(peer, Upload, Kind::Posts, None);
        page.describe(Subject::posts(&[first, second.clone()]));
        page.complete();
        let media = monitor.begin(peer, Download, Kind::Media, Some(attachment.size));
        media.describe(Some(Subject::Media(attachment.hash)));
        media.complete();
        let snapshot = monitor.public_snapshot(&store);
        assert_eq!(snapshot.transfers[1].content.as_ref().unwrap().count, 2);
        for transfer in &snapshot.transfers[..2] {
            let content = transfer.content.as_ref().unwrap();
            assert!(content.author.is_none() && content.excerpt.is_none());
        }
        store.block(&second.metadata.author)?;
        assert!(
            monitor.public_snapshot(&store).transfers[2]
                .content
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn history_contains_complete_seconds_and_expires_after_idle() {
        let monitor = Monitor::new();
        let mut log = monitor.log.lock().unwrap();
        log.record(0, Upload, 10);
        log.record(0, Upload, 5);
        log.record(0, Download, 7);
        log.record(2, Download, 20);
        let history = log.history(2);
        assert_eq!(history.len(), 300);
        assert_eq!(history[298].uploaded_bytes, 15);
        assert_eq!(history[298].downloaded_bytes, 7);
        assert_eq!(history[299].downloaded_bytes, 0);
        assert_eq!(log.history(3)[299].downloaded_bytes, 20);
        log.record(300, Upload, 30);
        assert_eq!(log.history(300)[0].uploaded_bytes, 15);
        log.record(301, Upload, 50);
        assert_eq!(log.history(302)[299].uploaded_bytes, 50);
        assert_eq!(log.history(302)[0].downloaded_bytes, 20);
        assert!(
            log.history(903)
                .iter()
                .all(|t| t.uploaded_bytes == 0 && t.downloaded_bytes == 0)
        );
        assert_eq!(log.totals.uploaded_bytes, 95);
        assert_eq!(log.totals.downloaded_bytes, 27);
    }

    #[test]
    fn simultaneous_streams_share_an_alias_and_drop_retires_partial_transfers() {
        let monitor = Monitor::new();
        let peer = iroh::SecretKey::from_bytes(&[5; 32]).public();
        let send = monitor.begin(peer, Upload, Kind::Posts, Some(100));
        let receive = monitor.begin(peer, Download, Kind::Media, Some(80));
        send.progress(100);
        receive.progress(12);
        receive.progress(8);
        let live = monitor.snapshot();
        assert_eq!(live.active_peers, 1);
        assert_eq!(live.uploaded_bytes, 100);
        assert_eq!(live.downloaded_bytes, 20);
        assert_eq!(live.transfers[0].state, State::Active);
        assert_eq!(live.transfers[0].age_ms, 0);
        assert_eq!(live.transfers[0].bytes, 20);
        assert_eq!(live.transfers[0].total_bytes, Some(80));
        assert_eq!(live.transfers[0].peer, live.transfers[1].peer);
        assert!(
            !serde_json::to_string(&live)
                .unwrap()
                .contains(&peer.to_string())
        );
        send.complete();
        drop(receive);
        monitor.begin(peer, Download, Kind::Proofs, None).empty();
        let recent = monitor.snapshot();
        assert_eq!(recent.active_peers, 0);
        assert_eq!(recent.transfers.len(), 2);
        assert_eq!(recent.transfers[0].state, State::Interrupted);
        assert_eq!(recent.transfers[0].bytes, 20);
        assert_eq!(recent.transfers[1].state, State::Complete);
    }

    #[test]
    fn history_churn_never_evicts_an_active_transfer() {
        let monitor = Monitor::new();
        let peer = iroh::SecretKey::from_bytes(&[7; 32]).public();
        let active = monitor.begin(peer, Upload, Kind::Media, Some(10));
        for _ in 0..100 {
            let page = monitor.begin(peer, Download, Kind::Posts, None);
            page.progress(2);
            page.complete();
        }
        active.progress(5);
        let snapshot = monitor.snapshot();
        assert_eq!(snapshot.transfers.len(), 51);
        assert_eq!(snapshot.transfers[0].bytes, 5);
        assert_eq!(snapshot.transfers[1].id, 101);
        assert_eq!(snapshot.transfers[50].id, 52);
        assert_eq!(snapshot.downloaded_bytes, 200);
    }
}
