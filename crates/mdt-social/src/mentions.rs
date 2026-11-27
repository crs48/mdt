//! Official mentions are full Bluesky handles bound to a verified DID before signing.
use crate::{http::SafeHttp, identity::valid_handle};
use anyhow::{Result, ensure};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::Serialize;
use std::{collections::BTreeMap, ops::Range, time::Duration};

#[derive(Debug, Serialize)]
pub struct Resolved {
    pub body: String,
    pub unresolved: Vec<String>,
}

pub fn candidates(markdown: &str) -> Vec<(Range<usize>, String)> {
    let mut excluded = 0usize;
    let mut found = Vec::new();
    for (event, range) in Parser::new_ext(markdown, Options::all()).into_offset_iter() {
        match event {
            Event::Start(
                Tag::Link { .. } | Tag::Image { .. } | Tag::CodeBlock(_) | Tag::HtmlBlock,
            ) => excluded += 1,
            Event::End(TagEnd::Link | TagEnd::Image | TagEnd::CodeBlock | TagEnd::HtmlBlock) => {
                excluded = excluded.saturating_sub(1)
            }
            Event::Text(text)
                if excluded == 0 && markdown.get(range.clone()) == Some(text.as_ref()) =>
            {
                for (at, _) in text.match_indices('@') {
                    // Do not interpret emails, URLs, escapes, or partial identifiers as mentions.
                    let absolute = range.start + at;
                    if markdown[..absolute]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || "_/@.\\-".contains(c))
                    {
                        continue;
                    }
                    let rest = &text[at + 1..];
                    let count = rest
                        .bytes()
                        .take_while(|c| c.is_ascii_alphanumeric() || b".-".contains(c))
                        .count();
                    if rest[count..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
                    {
                        continue;
                    }
                    let handle = rest[..count].trim_end_matches('.');
                    if valid_handle(handle) {
                        found.push((
                            absolute..absolute + 1 + handle.len(),
                            handle.to_ascii_lowercase(),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    found
}

pub fn render(markdown: &str, handles: &BTreeMap<String, Option<String>>) -> Resolved {
    let mut body = markdown.to_owned();
    for (range, handle) in candidates(markdown).into_iter().rev() {
        if let Some(Some(did)) = handles.get(&handle) {
            body.replace_range(
                range.clone(),
                &format!("[{}](https://bsky.app/profile/{did})", &markdown[range]),
            );
        }
    }
    Resolved {
        body,
        unresolved: handles
            .iter()
            .filter(|(_, did)| did.is_none())
            .map(|(handle, _)| handle.clone())
            .collect(),
    }
}

impl SafeHttp {
    pub async fn mentions(&self, markdown: &str) -> Result<Resolved> {
        let mut handles: BTreeMap<String, Option<String>> = candidates(markdown)
            .into_iter()
            .map(|(_, handle)| (handle, None))
            .collect();
        ensure!(
            handles.len() <= 16,
            "Use at most 16 distinct Bluesky mentions per post"
        );
        let mut jobs = tokio::task::JoinSet::new();
        for handle in handles.keys() {
            let http = self.clone();
            let handle = handle.clone();
            jobs.spawn(async move {
                let did =
                    tokio::time::timeout(Duration::from_secs(6), http.bluesky_identity(&handle))
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .map(|identity| identity.did);
                (handle, did)
            });
        }
        while let Some(result) = jobs.join_next().await {
            let (handle, did) = result?;
            handles.insert(handle, did);
        }
        Ok(render(markdown, &handles))
    }
}
