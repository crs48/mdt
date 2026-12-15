use mdt_core::{
    Document, Identity, Store,
    catalog::{Catalog, agent_tools},
};
use serde_json::{Value, json};
use tempfile::tempdir;

fn post(
    store: &Store,
    author: &Identity,
    name: &str,
    body: &str,
    parent: Option<&Document>,
    public: bool,
) -> Document {
    let doc = Document::create(
        author,
        name,
        body.to_owned(),
        parent.map(|p| p.id.clone()),
        None,
    )
    .unwrap();
    if public {
        store.receive_public(&doc).unwrap();
    } else {
        store.import_document(&doc.to_markdown().unwrap()).unwrap();
    }
    doc
}

#[test]
fn partner_counts_and_evidence_are_scoped_to_visible_direct_replies() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let bob = Identity::generate();
    let cara = Identity::generate();
    let root = store.publish("Dance?".into(), None).unwrap();
    let answer = post(&store, &bob, "B", "Dance 100% yes!", Some(&root), true);
    let me = store
        .publish("Great".into(), Some(answer.id.clone()))
        .unwrap();
    let private = post(&store, &bob, "B", "Dance private", Some(&me), false);
    let unrelated = post(&store, &cara, "C", "Dance unrelated", Some(&answer), true);
    post(&store, &bob, "B", "Dance other", Some(&unrelated), true);
    post(&store, &cara, "C", "Dance", Some(&root), true);
    store
        .publish("Dance self".into(), Some(root.id.clone()))
        .unwrap();
    store.rebuild_index().unwrap();
    let cat = Catalog::open(dir.path()).unwrap();
    assert_eq!(cat.profile_author().unwrap(), root.metadata.author);
    let find = |args: Value, private: bool| {
        cat.agent_call("find_conversation_partners", args, private)
            .unwrap()
    };
    let public = find(json!({"topic":"DANCE"}), false);
    assert_eq!(public["partners"].as_array().unwrap().len(), 2);
    assert_eq!(public["partners"][0]["author"], bob.public_key());
    assert_eq!(public["partners"][0]["replies_from_me"], 1);
    assert_eq!(public["partners"][0]["replies_from_them"], 1);
    assert_eq!(public["partners"][1]["replies_from_me"], 0);
    assert_eq!(public["partners"][1]["replies_from_them"], 1);
    assert!(!public.to_string().contains(&private.id));
    let example = &public["partners"][0]["example_reply_id"];
    assert!(example == &me.id || example == &answer.id);
    assert_eq!(
        find(json!({"topic":"%"}), false)["partners"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        find(json!({"topic":"dance","limit":1}), true)["truncated"],
        true
    );
    assert_eq!(
        find(json!({"topic":"dance"}), true)["partners"][0]["replies_from_them"],
        2
    );
    assert_eq!(
        find(json!({"before":answer.metadata.created_at}), true)["partners"],
        json!([])
    );
    store.block(&bob.public_key()).unwrap();
    assert_eq!(
        find(json!({}), true)["partners"].as_array().unwrap().len(),
        1
    );
    store.withdraw(&root.id, String::new()).unwrap();
    assert_eq!(find(json!({}), true)["partners"], json!([]));
}

#[test]
fn thread_walk_never_crosses_an_invisible_edge() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let bob = Identity::generate();
    let root = store.publish("Origin".into(), None).unwrap();
    let middle = post(&store, &bob, "B", "Private parent", Some(&root), false);
    let tail = store
        .publish("Visible child".into(), Some(middle.id.clone()))
        .unwrap();
    let end = store
        .publish("€".repeat(1400), Some(tail.id.clone()))
        .unwrap();
    let cat = Catalog::open(dir.path()).unwrap();
    let thread = |d: &Document, limit: usize, private: bool| {
        cat.agent_call("read_thread", json!({"id":d.id,"limit":limit}), private)
            .unwrap()
    };
    assert_eq!(thread(&middle, 10, false)["posts"], json!([]));
    assert_eq!(
        thread(&root, 10, false)["posts"].as_array().unwrap().len(),
        1
    );
    let public = thread(&tail, 10, false);
    assert_eq!(public["posts"].as_array().unwrap().len(), 2);
    assert_eq!(public["posts"][0]["reply_to"], Value::Null);
    assert!(!public.to_string().contains(&middle.id));
    assert_eq!(public["posts"][1]["body_truncated"], true);
    assert_eq!(public["posts"][1]["body"].as_str().unwrap().len(), 3999);
    let all = thread(&middle, 10, true);
    for (i, d) in [&root, &middle, &tail, &end].iter().enumerate() {
        assert_eq!(all["posts"][i]["id"], d.id);
        if i > 0 {
            assert_eq!(all["posts"][i]["reply_to"], all["posts"][i - 1]["id"]);
        }
    }
    assert_eq!(all["truncated"], false);
    let limited = thread(&middle, 1, true);
    assert_eq!(limited["truncated"], true);
    assert_eq!(limited["posts"][0]["id"], middle.id);
    store.block(&bob.public_key()).unwrap();
    assert_eq!(
        thread(&root, 10, true)["posts"].as_array().unwrap().len(),
        1
    );
    assert_eq!(thread(&middle, 10, true)["posts"], json!([]));
    store.withdraw(&tail.id, String::new()).unwrap();
    assert_eq!(thread(&tail, 10, true)["posts"], json!([]));
    assert_eq!(thread(&end, 10, true)["posts"][0]["reply_to"], Value::Null);
}

#[test]
fn dated_search_handles_literal_matches_current_heads_and_pagination() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let first = store.publish("100% good".into(), None).unwrap();
    let second = store.publish("100% great".into(), None).unwrap();
    let revised = store
        .revise_locally(vec![first.id.clone()], "New private text".into(), vec![])
        .unwrap();
    post(
        &store,
        &Identity::generate(),
        "B",
        "100% unrelated",
        None,
        true,
    );
    let cat = Catalog::open(dir.path()).unwrap();
    let search = |args: Value, private: bool| {
        cat.agent_call("search_posts_by_date", args, private)
            .unwrap()
    };
    let mut args = json!({"since":first.metadata.created_at,"before":second.metadata.created_at+1,"text":"%","author":first.metadata.author,"limit":1});
    let page = search(args.clone(), false);
    assert!(page["next"].is_object());
    args["cursor"] = page["next"].clone();
    let next = search(args, false);
    assert_eq!(next["next"], Value::Null);
    assert_ne!(page["posts"][0]["id"], next["posts"][0]["id"]);
    assert_eq!(
        search(json!({"before":first.metadata.created_at}), false)["posts"],
        json!([])
    );
    assert_eq!(
        search(json!({"text":"good"}), false)["posts"][0]["id"],
        first.id
    );
    assert_eq!(search(json!({"text":"good"}), true)["posts"], json!([]));
    assert_eq!(
        search(json!({"text":"private"}), true)["posts"][0]["id"],
        revised.id
    );
    assert_eq!(cat.agent_stats(true).unwrap().posts, 3);
    assert_eq!(cat.stats(true).unwrap().posts, 4);
    store.withdraw(&first.id, String::new()).unwrap();
    for private in [false, true] {
        assert!(cat.read(&first.id, private).unwrap().is_none());
        assert!(cat.read(&revised.id, private).unwrap().is_none());
        assert_eq!(cat.agent_stats(private).unwrap().posts, 2);
    }
    assert!(cat.document(&first.id, true).unwrap().is_some());
    assert_eq!(search(json!({"text":"private"}), true)["posts"], json!([]));
}

#[test]
fn following_requires_opt_in_and_only_discloses_public_author_data() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let bob = Identity::generate();
    let cara = Identity::generate();
    let dan = Identity::generate();
    for author in [&bob, &cara, &dan] {
        store
            .follow(&author.public_key(), "Confidential alias", true)
            .unwrap();
    }
    post(&store, &bob, "Public B", "First", None, true);
    post(&store, &bob, "Private B", "Second", None, false);
    post(&store, &cara, "Public C", "Other", None, true);
    post(&store, &dan, "Private D", "Secret", None, false);
    let cat = Catalog::open(dir.path()).unwrap();
    assert!(cat.agent_call("list_following", json!({}), false).is_err());
    let list = |args| cat.agent_call("list_following", args, true).unwrap();
    let one = list(json!({"limit":1}));
    assert!(one["next"].is_string());
    let two = list(json!({"limit":1,"after":one["next"]}));
    assert_eq!(two["next"], Value::Null);
    assert_ne!(one["authors"][0]["author"], two["authors"][0]["author"]);
    store.block(&cara.public_key()).unwrap();
    assert_eq!(
        list(json!({})),
        json!({"authors":[{"author":bob.public_key(),"name":"Public B"}],"next":null})
    );
}

#[test]
fn invalid_arguments_cannot_widen_scope_or_abuse_query_limits() {
    let dir = tempdir().unwrap();
    let _store = Store::open(dir.path()).unwrap();
    let cat = Catalog::open(dir.path()).unwrap();
    for tool in agent_tools() {
        let name = tool["name"].as_str().unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        for args in [
            json!({"limit":0}),
            json!({"limit":51}),
            json!({"include_private":true}),
            json!([]),
        ] {
            assert!(cat.agent_call(name, args, true).is_err());
        }
    }
    for name in ["search_posts_by_date", "find_conversation_partners"] {
        assert!(
            cat.agent_call(name, json!({"since":5,"before":5}), false)
                .is_err()
        );
        assert!(cat.agent_call(name, json!({"since":-1}), false).is_err());
    }
    assert!(
        cat.agent_call(
            "find_conversation_partners",
            json!({"topic":"x".repeat(513)}),
            false
        )
        .is_err()
    );
    assert!(
        cat.agent_call("read_thread", json!({"id":"not an id"}), false)
            .is_err()
    );
    assert!(cat.agent_call("publish", json!({}), true).is_err());
}
