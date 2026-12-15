//! Send only public post excerpts to the requesting agent. Keep signed headers,
//! attachments, and shared chat metadata out of model context.
use anyhow::Result;
use mdt_core::Store;
use mdt_tracker::protocol::SearchPage;
use serde_json::{Value, json};

pub(super) fn excerpts(store: &Store, page: SearchPage) -> Result<Value> {
    let mut posts = Vec::new();
    for post in page.posts {
        let m = &post.metadata;
        if post.is_withdrawal()
            || store.is_blocked(&m.author)?
            || store.document_withdrawn(&post)?
        {
            continue;
        }
        let body = &post.body[..post.body.floor_char_boundary(4000)];
        posts.push(json!({
            "id":post.id,"author":m.author,"name":m.name,"created_at":m.created_at,
            "reply_to":m.reply_to,"body":body,"body_truncated":body.len()<post.body.len()
        }));
    }
    Ok(json!({"posts":posts,"next":page.next}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_before_framing_and_exclude_blocked_posts() {
        let tmp = tempfile::tempdir().unwrap();
        let reader = Store::open(&tmp.path().join("reader")).unwrap();
        let author = Store::open(&tmp.path().join("author")).unwrap();
        let post = author.publish("rain🌧".repeat(30000), None).unwrap();
        let page = || SearchPage {
            posts: vec![post.clone(); 6],
            next: None,
        };
        assert!(serde_json::to_vec(&page()).unwrap().len() > crate::MAX_FRAME);
        let projected = excerpts(&reader, page()).unwrap();
        assert!(serde_json::to_vec(&projected).unwrap().len() < crate::MAX_FRAME);
        let first = &projected["posts"][0];
        assert_eq!(first["body_truncated"], true);
        assert!(first["body"].as_str().unwrap().len() <= 4000);
        assert!(first.get("header").is_none());
        reader.block(&author.identity().public_key()).unwrap();
        assert_eq!(excerpts(&reader, page()).unwrap()["posts"], json!([]));
    }
}
