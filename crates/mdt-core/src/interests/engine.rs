//! An offline, corpus-trained model. Topics are extractive so the user can
//! always trace a suggestion back to the words in a local post. The learned
//! context vectors are used only to find related interests and posts.
use super::{Evidence, Related, Signal, Topic};
use pulldown_cmark::{Event, LinkType, Parser, Tag};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

const DIM: usize = 128;
const MAX_TERMS: usize = 1024;
const WINDOW: u64 = 30 * 86_400;

// A small vocabulary gives useful results on a new library. Anything else can
// emerge from repeated appearances, a hashtag or an author's declared terms.
static STOP: LazyLock<BTreeSet<&str>> = LazyLock::new(|| {
    "about above actually after again ago all also always and another any are around ask asked asking away
     back bad been before being best better both but can cannot come could day days did doing done down
     each else even ever every everyone everything feel feeling find first for found from get getting give
     going good got great had has have having hello help here her him his how into its just kind know last like
     little long look lot love made make making many may might more most much need never new next nice night not
     now off often old once one only other our out over own people post posts pretty question quite read
     really reply right said same say see seen share should since some someone something still such take
     talk than thanks that the their them then there these they thing things think thinking this those through
     time today too trying two use used using very want was way well were what when where which while who
     why will with work working would year years yes yet you your"
        .split_whitespace().collect()
});

fn family(term: &str) -> &str {
    match term {
        "somatic" | "somatics" | "body awareness" | "embodiment" | "somatic experiencing" => {
            "somatics"
        }
        "decentralisation" | "decentralized" | "decentralised" | "decentralization" => {
            "decentralization"
        }
        "p2p" | "peer to peer" => "p2p",
        "ai" | "artificial intelligence" => "ai",
        "ml" | "machine learning" => "ml",
        "llm" | "llms" | "large language models" => "llms",
        "open source" | "oss" => "open source",
        "rustlang" | "rust" => "rust",
        "photos" | "photography" => "photography",
        "gardens" | "gardening" | "garden" => "gardening",
        "cycling" | "bicycling" | "biking" => "cycling",
        "maps" | "cartography" => "cartography",
        "coding" | "programming" => "programming",
        "cooking" | "culinary arts" => "cooking",
        "dancing" | "dance" => "dance",
        "drawing" | "sketching" => "drawing",
        "yoga" | "meditation" | "mindfulness" | "spirituality" | "breathwork" | "hiking"
        | "ecology" | "permaculture" | "nature" | "architecture" | "typography" | "design"
        | "music" | "audio" | "poetry" | "literature" | "film" | "jazz" | "baking" | "privacy"
        | "mathematics" | "cryptography" | "markdown" | "javascript" | "typescript" | "linux"
        | "community building" | "social media" | "field recording" | "local first"
        | "mental health" | "climate change" => term,
        _ => "",
    }
}

fn key(label: &str) -> String {
    let tag = label.trim_start_matches('#');
    let topic = if crate::directory::valid_tag(tag) {
        tag.rsplit('/').next().unwrap_or_default()
    } else {
        tag
    };
    topic
        .replace(['-', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn display(term: &str) -> String {
    match term {
        "ai" | "ml" | "llm" | "oss" | "p2p" => term.to_uppercase(),
        "llms" => "LLMs".into(),
        "javascript" => "JavaScript".into(),
        "typescript" => "TypeScript".into(),
        _ => {
            let mut chars = term.chars();
            let title: String = chars
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .chain(chars)
                .collect();
            // Some characters expand to more than one uppercase character.
            if title.chars().count() > 32 {
                term.to_owned()
            } else {
                title
            }
        }
    }
}

fn prose(text: &str) -> String {
    let mut visible = String::new();
    let mut skip = 0;
    for event in Parser::new(&text[..text.floor_char_boundary(16 * 1024)]) {
        if skip > 0 {
            match event {
                Event::Start(_) => skip += 1,
                Event::End(_) => skip -= 1,
                _ => {}
            }
            continue;
        }
        match event {
            Event::Text(part) => visible.push_str(&part),
            Event::Start(tag)
                if matches!(
                    tag,
                    Tag::CodeBlock(_)
                        | Tag::HtmlBlock
                        | Tag::BlockQuote(_)
                        | Tag::Image { .. }
                        | Tag::Link {
                            link_type: LinkType::Autolink | LinkType::Email,
                            ..
                        }
                ) || matches!(tag, Tag::Link { ref dest_url, .. }
                if dest_url.starts_with("mdt://") || dest_url.starts_with("media/")) =>
            {
                visible.push_str(" . ");
                skip = 1;
            }
            Event::SoftBreak => visible.push(' '),
            Event::Start(_) | Event::End(_) => visible.push(' '),
            _ => visible.push_str(" . "),
        }
    }
    visible
}

#[derive(Clone, Copy, Ord, PartialOrd, Eq, PartialEq)]
enum Cue {
    Word,
    Phrase,
    Known,
    Tag,
}
type Terms = BTreeMap<String, Cue>;

fn terms(text: &str, declared: &BTreeSet<String>) -> Terms {
    let prose = prose(text).to_lowercase();
    let mut result = Terms::new();
    let mut tail = Vec::new();
    let mut insert = |word: String, cue| {
        if word.chars().count() <= 32 {
            result
                .entry(word)
                .and_modify(|c| *c = (*c).max(cue))
                .or_insert(cue);
        }
    };
    for raw in prose.split_whitespace().take(512) {
        let chunk = raw.trim_matches(|c: char| "()[]{}<>*_,.:;!?\"'".contains(c));
        if let Some(tag) = chunk.strip_prefix('#') {
            if crate::directory::valid_tag(tag)
                || tag.chars().any(char::is_alphabetic)
                    && tag
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
            {
                insert(key(tag), Cue::Tag);
            }
            tail.clear();
            continue;
        }
        if chunk.contains(['/', '@', '.', '_']) || chunk.len() > 128 {
            tail.clear();
            continue;
        }
        for word in chunk.split(|c: char| !c.is_alphanumeric()) {
            if word.is_empty()
                || word.chars().any(char::is_numeric) && word != "p2p" && !declared.contains(word)
            {
                tail.clear();
                continue;
            }
            tail.push(word);
            if tail.len() > 4 {
                tail.remove(0);
            }
            let candidate = |w: &str| w.chars().count() >= 3 && !STOP.contains(w);
            let mut found = false;
            for n in (1..=tail.len()).rev() {
                let phrase = tail[tail.len() - n..].join(" ");
                if !family(&phrase).is_empty() || declared.contains(&phrase) {
                    insert(phrase, Cue::Known);
                    found = true;
                    break;
                }
            }
            if !found && candidate(word) {
                insert(word.to_owned(), Cue::Word);
                if tail.len() >= 2 {
                    let prev = tail[tail.len() - 2];
                    if candidate(prev) && family(prev).is_empty() {
                        insert(format!("{prev} {word}"), Cue::Phrase);
                    }
                }
            }
        }
        if raw.ends_with([',', '.', '?', '!', ';', ':']) {
            tail.clear();
        }
    }
    // Keep the most explicit signals from unusually long or tag-heavy posts.
    if result.len() > 64 {
        let mut items = result.into_iter().collect::<Vec<_>>();
        items.sort_by_key(|(_, cue)| std::cmp::Reverse(*cue));
        result = items.into_iter().take(64).collect();
    }
    result
}

#[derive(Serialize, Deserialize)]
pub(super) struct Model {
    declared: BTreeSet<String>,
    // Unit vectors quantized to signed bytes. No full posts or profile IDs.
    vectors: BTreeMap<String, Vec<i8>>,
}

impl Model {
    pub(super) fn train(signals: &[Signal], declared: &[String]) -> Self {
        let declared: BTreeSet<_> = declared.iter().take(64).map(|s| key(s)).collect();
        let mut seen = BTreeSet::new();
        let docs: Vec<_> = signals
            .iter()
            .take(4096)
            .filter(|s| seen.insert(&s.post.id))
            .map(|s| terms(&s.text, &declared))
            .collect();
        let mut df = BTreeMap::<&str, u32>::new();
        for doc in &docs {
            for (term, cue) in doc {
                if *cue != Cue::Phrase {
                    *df.entry(term).or_default() += 1;
                }
            }
        }
        let mut vocab: Vec<_> = df.into_iter().filter(|(_, count)| *count >= 2).collect();
        vocab.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        vocab.truncate(MAX_TERMS);
        let ids: BTreeMap<_, _> = vocab
            .iter()
            .enumerate()
            .map(|(i, (term, _))| (*term, i))
            .collect();
        let mut counts = vec![BTreeMap::<usize, u32>::new(); vocab.len()];
        for doc in &docs {
            let mut terms: Vec<_> = doc
                .iter()
                .filter_map(|(s, cue)| ids.get(s.as_str()).map(|i| (*i, *cue)))
                .collect();
            terms.sort_by_key(|&(i, cue)| (std::cmp::Reverse(cue), vocab[i].1));
            terms.truncate(16);
            for &(i, _) in &terms {
                for &(j, _) in &terms {
                    if i != j {
                        *counts[i].entry(j).or_default() += 1;
                    }
                }
            }
        }
        // Random indexing. Each context word gets a stable random sign vector.
        // Learn each topic from co-occurring words, downweighting ubiquitous
        // contexts. A single document cannot establish a semantic link.
        let basis: Vec<_> = vocab
            .iter()
            .map(|(w, _)| Sha256::digest(w.as_bytes()))
            .collect();
        let mut vectors = BTreeMap::new();
        for (i, row) in counts.into_iter().enumerate() {
            let mut v = [0f32; DIM];
            let mut support = 0;
            for (j, count) in row {
                if count < 2 {
                    continue;
                }
                support += 1;
                let weight = count as f32 / (vocab[j].1 as f32).sqrt();
                for (d, value) in v.iter_mut().enumerate() {
                    *value += if basis[j][d / 8] & (1 << (d % 8)) != 0 {
                        weight
                    } else {
                        -weight
                    };
                }
            }
            let norm = v.iter().map(|n| n * n).sum::<f32>().sqrt();
            if support >= 2 && norm > 0. {
                vectors.insert(
                    vocab[i].0.to_owned(),
                    v.iter().map(|n| (n * 127. / norm).round() as i8).collect(),
                );
            }
        }
        Self { declared, vectors }
    }

    pub(super) fn topics(&self, signals: &[Signal], now: u64) -> Vec<Topic> {
        let mut matches = BTreeMap::<String, (Cue, Vec<&Signal>)>::new();
        for signal in signals.iter().take(4096) {
            for (term, cue) in terms(&signal.text, &self.declared) {
                let (best, sources) = matches.entry(term).or_insert((cue, vec![]));
                *best = (*best).max(cue);
                sources.push(signal);
            }
        }
        let mut scored = vec![];
        for (term, (cue, mut sources)) in matches {
            // A like and a bookmark on the same post aren't two independent
            // uses of an unfamiliar word. Repetition within a post never votes.
            if cue < Cue::Known && !sources.iter().any(|s| s.post.id != sources[0].post.id) {
                continue;
            }
            sources.sort_by_key(|s| (std::cmp::Reverse(s.at), &s.post.id, &s.kind));
            let mut recent = 0;
            let mut previous = 0;
            let mut score = 0.;
            for source in &sources {
                let age = now.saturating_sub(source.at);
                let recency = if source.at == 0 {
                    0.6
                } else {
                    if age < WINDOW {
                        recent += 1;
                    } else if age < 2 * WINDOW {
                        previous += 1;
                    }
                    0.25 + 0.75 / (1. + age as f32 / WINDOW as f32)
                };
                score += recency
                    * match source.kind.as_str() {
                        "read" => 0.25,
                        "like" => 0.65,
                        "bookmark" | "repost" => 1.5,
                        _ => 1.,
                    };
            }
            score *= match cue {
                Cue::Tag => 2.,
                Cue::Known => 1.6,
                Cue::Phrase => 1.25,
                Cue::Word => 1.,
            };
            let evidence = sources
                .iter()
                .take(8)
                .map(|s| Evidence {
                    id: s.post.id.clone(),
                    kind: s.kind.clone(),
                    at: s.at,
                })
                .collect();
            scored.push((
                cue,
                Topic {
                    label: display(&term),
                    key: term,
                    score,
                    recent,
                    previous,
                    evidence,
                },
            ));
        }
        scored.sort_by(|(_, a), (_, b)| b.score.total_cmp(&a.score).then(a.key.cmp(&b.key)));
        let mut topics: Vec<Topic> = vec![];
        for (cue, topic) in scored {
            if cue == Cue::Word
                && topics
                    .iter()
                    .any(|t| t.key.split_whitespace().any(|w| w == topic.key))
            {
                continue;
            }
            topics.push(topic);
            if topics.len() == 24 {
                break;
            }
        }
        topics
    }

    fn similarity(&self, a: &str, b: &str) -> f32 {
        if a.is_empty() || b.is_empty() {
            return 0.;
        }
        if a == b {
            return 1.;
        }
        if !family(a).is_empty() && family(a) == family(b) {
            return 0.95;
        }
        let (Some(x), Some(y)) = (self.vectors.get(a), self.vectors.get(b)) else {
            return 0.;
        };
        if x.len() != DIM || y.len() != DIM {
            return 0.;
        }
        let dot = |u: &[i8], v: &[i8]| {
            u.iter()
                .zip(v)
                .map(|(&i, &j)| i as i32 * j as i32)
                .sum::<i32>() as f32
        };
        let norm = (dot(x, x) * dot(y, y)).sqrt();
        if norm == 0. {
            return 0.;
        }
        let cosine = dot(x, y) / norm;
        if cosine >= 0.8 { cosine.min(0.9) } else { 0. }
    }

    pub(super) fn related(&self, mine: &[String], theirs: &[String]) -> Vec<Related> {
        let mut pairs = Vec::new();
        for other in theirs.iter().take(64) {
            let b = key(other);
            for own in mine.iter().take(64) {
                if own.trim().to_lowercase() == other.trim().to_lowercase() {
                    continue;
                }
                let similarity = self.similarity(&key(own), &b);
                if similarity > 0. {
                    pairs.push((similarity, own, other));
                }
            }
        }
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
        pairs
            .into_iter()
            .take(8)
            .map(|(_, mine, theirs)| Related {
                mine: mine.clone(),
                theirs: theirs.clone(),
            })
            .collect()
    }

    pub(super) fn recommend(
        &self,
        interests: &[String],
        posts: &[Signal],
    ) -> Vec<(String, Vec<String>)> {
        let names: Vec<_> = interests.iter().take(64).map(|s| (s, key(s))).collect();
        let hints = names.iter().map(|(_, k)| k.clone()).collect();
        let mut ranked = vec![];
        for post in posts.iter().take(1024) {
            let mut hits = BTreeMap::new();
            for term in terms(&post.text, &hints).keys() {
                // A post mentioning one topic should not earn multiple votes
                // merely because someone lists several synonyms for it.
                let mut best = 0.;
                let mut winner = 0;
                for (i, (_, k)) in names.iter().enumerate() {
                    let similarity = self.similarity(k, term);
                    if similarity > best {
                        best = similarity;
                        winner = i;
                    }
                }
                if best > 0. {
                    let score = hits.entry(winner).or_insert(0f32);
                    *score = score.max(best / (1. + winner as f32 * 0.01));
                }
            }
            if !hits.is_empty() {
                let score: f32 = hits.values().sum();
                let labels: Vec<_> = hits.keys().take(3).map(|i| names[*i].0.clone()).collect();
                ranked.push((score, post.at, &post.post.id, labels));
            }
        }
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(b.2)));
        let mut seen = BTreeSet::new();
        ranked
            .into_iter()
            .filter(|(_, _, id, _)| seen.insert(*id))
            .take(3)
            .map(|(_, _, id, labels)| (id.clone(), labels))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Identity};

    fn samples(texts: &[&str]) -> Vec<Signal> {
        let identity = Identity::generate();
        texts
            .iter()
            .map(|text| Signal {
                post: Document::create(&identity, "User", text.to_string(), None, None).unwrap(),
                kind: "post".into(),
                at: 3 * WINDOW,
                text: text.to_string(),
            })
            .collect()
    }

    #[test]
    fn only_visible_prose_and_tags_supply_topics() {
        let text = r##"<!--mdt-display:{"values":"#secret"}-->

[Quote](mdt://post/000) ![#photo](media/aaa) [music](media/data)
https://example.org/#rust <https://example.org/meditation> #crs.land/o/field-recording
[Ecology](https://example.org) #jardinería `#hidden`

> #quoted
> privacy

```
#internal
```"##;
        let extracted = terms(text, &BTreeSet::new());
        assert_eq!(
            extracted.keys().map(String::as_str).collect::<Vec<_>>(),
            ["ecology", "field recording", "jardinería"]
        );
    }

    #[test]
    fn repetition_requires_separate_sources_and_counts_two_time_windows() {
        let mut docs = samples(&["coral reefs", "coral reefs", "coral reefs"]);
        docs[1].at -= WINDOW;
        docs[2].at = 0;
        let model = Model::train(&docs, &[]);
        assert!(
            model
                .topics(&[docs[0].clone(), docs[0].clone()], 3 * WINDOW)
                .is_empty()
        );
        let topics = model.topics(&docs, 3 * WINDOW);
        assert_eq!(topics.len(), 1);
        assert_eq!(topics[0].label, "Coral reefs");
        assert_eq!((topics[0].recent, topics[0].previous), (1, 1));
        assert_eq!(topics[0].evidence.len(), 3);
        assert_eq!(topics[0].evidence[0].id, docs[0].post.id);
    }

    #[test]
    fn learned_similarity_survives_serialization_without_full_posts() {
        let mut docs = samples(&[
            "#ukulele #strings #chords",
            "#strings #chords #ukulele",
            "#mandolin #strings #chords",
            "#chords #mandolin #strings",
        ]);
        let a = ["Ukulele".into()];
        let b = ["Mandolin".into()];
        let cold = Model::train(&docs[..2], &a);
        assert!(cold.related(&a, &b).is_empty());
        let encoded = serde_json::to_string(&Model::train(&docs, &a)).unwrap();
        docs.reverse();
        assert_eq!(
            encoded,
            serde_json::to_string(&Model::train(&docs, &a)).unwrap()
        );
        assert!(!encoded.contains(&docs[0].post.id));
        let mut model = serde_json::from_str::<Model>(&encoded).unwrap();
        assert_eq!(model.related(&a, &b).len(), 1);
        assert_eq!(model.recommend(&a, &docs[..2]).len(), 2);
        model.vectors.insert("ukulele".into(), vec![1; 10]);
        assert!(model.related(&a, &b).is_empty());
    }

    #[test]
    fn stronger_actions_outrank_reads_and_evidence_is_bounded() {
        let mut docs = samples(&["#reading", "#music"]);
        docs[0].kind = "read".into();
        docs[1].kind = "bookmark".into();
        let model = Model::train(&docs, &[]);
        let topics = model.topics(&docs, 3 * WINDOW);
        assert_eq!(topics[0].key, "music");
        assert!(topics[0].score > topics[1].score);
        let many = samples(&["#mdt.sh/o/field-recording"; 12]);
        let topic = &model.topics(&many, 3 * WINDOW)[0];
        assert_eq!(topic.recent, 12);
        assert_eq!(topic.evidence.len(), 8);
        assert_eq!(topic.label, "Field recording");
    }

    #[test]
    fn related_and_recommend_are_conservative_on_a_new_library() {
        let labels = ["Somatics".into(), "Machine learning".into()];
        let posts = samples(&[
            "Gardening",
            "Embodiment",
            "Body awareness",
            "Somatics + ML",
            "Somatics",
        ]);
        let model = Model::train(&[], &labels);
        assert!(model.related(&labels, &labels).is_empty());
        let ranked = model.recommend(&labels, &posts);
        assert_eq!(ranked.len(), 3);
        assert_eq!(ranked[0], (posts[3].post.id.clone(), labels.to_vec()));
        assert!(ranked.iter().all(|(id, _)| *id != posts[0].post.id));
    }
}
