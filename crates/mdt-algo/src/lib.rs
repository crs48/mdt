//! Deterministic ranking over an already eligible, newest-first source window.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

pub const MORNING: &str = include_str!("../../../algorithms/morning.edn");

#[derive(Debug)]
pub struct Plan {
    pub window: usize,
    pub boosts: Vec<(String, i32)>,
    pub cap: usize,
    pub size: usize,
}

impl Plan {
    pub fn parse(source: &str, valid_tag: impl Fn(&str) -> bool) -> Result<Self> {
        ensure!(source.len() <= 8192, "Feed plan exceeds 8 KiB");
        let (version, kind, window, steps): (u32, String, usize, Vec<Vec<Value>>) =
            serde_json::from_str(source).context("Expected [1, \"following\", window, steps]")?;
        ensure!(
            version == 1 && kind == "following",
            "Expected version 1 of following"
        );
        ensure!((1..=1000).contains(&window), "Window must be 1–1000");
        ensure!((1..=18).contains(&steps.len()), "Expected 1–18 steps");
        let mut boosts = Vec::new();
        let mut cap = None;
        let mut size = None;
        for (i, step) in steps.iter().enumerate() {
            let number = i + 1;
            match step.as_slice() {
                [Value::String(op), Value::String(signal), points]
                    if op == "boost" && cap.is_none() =>
                {
                    ensure!(
                        matches!(signal.as_str(), "reply" | "reciprocal") || valid_tag(signal),
                        "Step {number}: use reply, reciprocal or a full tag such as crs.land/o/music"
                    );
                    let points = points
                        .as_i64()
                        .filter(|n| (-100..=100).contains(n))
                        .with_context(|| {
                            format!("Step {number}: expected integer points from -100 to 100")
                        })?;
                    boosts.push((signal.clone(), points as i32));
                }
                [Value::String(op), n] if op == "per-author" && cap.is_none() => {
                    cap = Some(limit(n, number)?)
                }
                [Value::String(op), n] if op == "take" && number == steps.len() => {
                    size = Some(limit(n, number)?)
                }
                _ => {
                    bail!("Step {number}: expected boosts, optional per-author, then a final take")
                }
            }
        }
        let size = size.context("End the plan with a take step")?;
        Ok(Self {
            window,
            boosts,
            cap: cap.unwrap_or(size),
            size,
        })
    }

    pub fn uses_reciprocal(&self) -> bool {
        self.boosts.iter().any(|(signal, _)| signal == "reciprocal")
    }

    pub fn rank(&self, posts: &[Candidate]) -> Vec<Entry> {
        let mut entries: Vec<_> = posts
            .iter()
            .take(self.window)
            .map(|post| {
                let mut reasons = Vec::new();
                let mut score = 0;
                for (signal, points) in &self.boosts {
                    let matches = match signal.as_str() {
                        "reply" => post.reply,
                        "reciprocal" => post.reciprocal,
                        _ => post.tags.contains(signal),
                    };
                    if matches {
                        score += points;
                        reasons.push(format!("{signal} {points:+}"));
                    }
                }
                Entry {
                    id: post.id.clone(),
                    score,
                    reasons,
                    group: 0,
                }
            })
            .collect();
        // Stable sort preserves the source's creation time and ID tie break.
        entries.sort_by_key(|e| std::cmp::Reverse(e.score));
        let authors: HashMap<_, _> = posts
            .iter()
            .map(|p| (p.id.as_str(), p.author.as_str()))
            .collect();
        let mut groups: Vec<Vec<Entry>> = Vec::new();
        let mut first_open = 0;
        let mut assigned = HashMap::new();
        for mut entry in entries {
            // A full group stays full. An author who filled their quota can
            // only move forward, even when other authors fill earlier holes.
            let (group, count) = assigned.entry(authors[entry.id.as_str()]).or_insert((0, 0));
            if *group < first_open {
                *group = first_open;
                *count = 0;
            }
            if *count == self.cap {
                *group += 1;
                *count = 0;
                entry
                    .reasons
                    .push(format!("Deferred by the {} per author limit", self.cap));
            }
            if *group == groups.len() {
                groups.push(Vec::new());
            }
            entry.group = *group;
            groups[*group].push(entry);
            *count += 1;
            while first_open < groups.len() && groups[first_open].len() == self.size {
                first_open += 1;
            }
        }
        groups.into_iter().flatten().collect()
    }
}

fn limit(value: &Value, step: usize) -> Result<usize> {
    value
        .as_u64()
        .filter(|n| (1..=100).contains(n))
        .map(|n| n as usize)
        .with_context(|| format!("Step {step}: expected an integer from 1 to 100"))
}

pub struct Candidate {
    pub id: String,
    pub author: String,
    pub reply: bool,
    pub reciprocal: bool,
    pub tags: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub score: i32,
    pub reasons: Vec<String>,
    pub group: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unbounded_or_malformed_plans() {
        for text in [
            "[]",
            "[1,\"following\",99999,[[\"take\",5]]]",
            "[1,\"following\",50,[[\"take\",1],[\"take\",2]]]",
            "[1,\"following\",50,[[\"per-author\",0],[\"take\",5]]]",
            "[1,\"following\",50,[[\"eval\",2]]]",
        ] {
            assert!(Plan::parse(text, |_| false).is_err());
        }
    }

    #[test]
    fn reciprocal_boost_combines_with_reply_and_ignores_tags() {
        let plan = Plan::parse(
            r#"[1,"following",5,[["boost","reciprocal",3],["boost","reply",-1],["take",3]]]"#,
            |_| false,
        )
        .unwrap();
        assert!(plan.uses_reciprocal());
        let candidate = |name: &str, reciprocal, reply| Candidate {
            id: name.into(),
            author: name.into(),
            reciprocal,
            reply,
            tags: BTreeSet::from(["reciprocal".into()]),
        };
        let ranked = plan.rank(&[
            candidate("other", false, false),
            candidate("partner-reply", true, true),
            candidate("partner", true, false),
        ]);
        assert_eq!(
            ranked
                .iter()
                .map(|entry| (entry.id.as_str(), entry.score))
                .collect::<Vec<_>>(),
            [("partner", 3), ("partner-reply", 2), ("other", 0)]
        );
        assert_eq!(ranked[1].reasons, ["reciprocal +3", "reply -1"]);
    }

    #[test]
    fn matches_greedy_reference_even_with_sparse_authors() {
        for authors in [1, 2, 3, 7, 11, 29] {
            let mut plan = Plan::parse(MORNING, |_| true).unwrap();
            let posts: Vec<_> = (0..141)
                .map(|i| Candidate {
                    id: i.to_string(),
                    author: ((i * i + 3 * i + 7) % authors).to_string(),
                    reply: i % 3 == 0,
                    reciprocal: false,
                    tags: if i % 5 == 0 {
                        BTreeSet::from(["crs.land/o/music".into()])
                    } else {
                        BTreeSet::new()
                    },
                })
                .collect();
            for cap in [1, 2, 5, 21] {
                plan.cap = cap;
                let mut remaining: Vec<_> = posts.iter().collect();
                remaining.sort_by_key(|p| i32::from(p.reply) - 2 * i32::from(!p.tags.is_empty()));
                let mut expected = vec![];
                let mut group = 0;
                while !remaining.is_empty() {
                    let mut counts = HashMap::new();
                    let mut taken = 0;
                    remaining.retain(|p| {
                        let count = counts.entry(&p.author).or_insert(0);
                        if taken == plan.size || *count == cap {
                            return true;
                        }
                        *count += 1;
                        taken += 1;
                        expected.push((p.id.clone(), group));
                        false
                    });
                    group += 1;
                }
                assert_eq!(
                    plan.rank(&posts)
                        .into_iter()
                        .map(|e| (e.id, e.group))
                        .collect::<Vec<_>>(),
                    expected
                );
            }
        }
    }
}
