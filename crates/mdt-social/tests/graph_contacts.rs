use mdt_social::{
    contacts::{Contacts, parse_vcards},
    graph::{Graph, parse_page},
};
use serde_json::json;
#[test]
fn relationship_pages_resume_merge_and_prune_only_after_complete_refresh() {
    let root = tempfile::tempdir().unwrap();
    let mut graph = Graph::open(root.path()).unwrap();
    let (people,next)=parse_page("x","following",&json!({"data":[{"id":"123","username":"alice","name":"Alice","confirmed_email":"never-store@example.com"}],"meta":{"next_token":"second"}})).unwrap();
    let mut following = graph.start("x", "999", "following", false).unwrap();
    graph.apply(&mut following, &people, next).unwrap();
    let resumed = graph.start("x", "999", "following", false).unwrap();
    assert_eq!(resumed.cursor.as_deref(), Some("second"));
    assert_eq!(resumed.count, 1);
    graph.apply(&mut following, &[], None).unwrap();
    let mut followers = graph.start("x", "999", "followers", false).unwrap();
    graph.apply(&mut followers, &people, None).unwrap();
    let page = graph.page("x", "999", None, 50).unwrap();
    assert_eq!(page.connections.len(), 1);
    assert!(page.connections[0].following && page.connections[0].follower);
    assert!(
        !serde_json::to_string(&page)
            .unwrap()
            .contains("never-store")
    );
    let mut refresh = graph.start("x", "999", "following", true).unwrap();
    assert_eq!(
        graph.page("x", "999", None, 50).unwrap().connections.len(),
        1
    );
    graph.apply(&mut refresh, &[], None).unwrap();
    let page = graph.page("x", "999", None, 50).unwrap();
    assert!(!page.connections[0].following && page.connections[0].follower);
    assert!(
        parse_page(
            "x",
            "following",
            &json!({"data":[],"errors":[{"detail":"incomplete"}]})
        )
        .is_err()
    );
    assert!(parse_page("bluesky", "following", &json!({})).is_err());
}
#[test]
fn private_vcard_import_is_local_bounded_and_idempotent() {
    let root = tempfile::tempdir().unwrap();
    let mut contacts = Contacts::open(root.path()).unwrap();
    let raw = "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:fixture-1\r\nFN:Example\\, Person\r\nEMAIL;TYPE=HOME:Person@example.com\r\nTEL;TYPE=CELL:+15551234567\r\nX-SOCIALPROFILE;TYPE=Twitter:https://twitter.com/alice\r\nURL:https://bsky.app/profile/alice.bsky.social\r\nEND:VCARD\r\n";
    let parsed = parse_vcards(raw).unwrap();
    assert_eq!(parsed[0].name, "Example, Person");
    assert_eq!(parsed[0].emails[0], "Person@example.com");
    assert_eq!(parsed[0].x, vec!["alice"]);
    let first = contacts.import(raw).unwrap();
    assert_eq!(first.added, 1);
    assert_eq!(first.total.public_handles, 2);
    assert_eq!(contacts.import(raw).unwrap().duplicates, 1);
    assert_eq!(
        contacts
            .import(&raw.replace("Person@example.com", "New@example.com"))
            .unwrap()
            .updated,
        1
    );
    assert_eq!(contacts.summary().unwrap().contacts, 1);
    assert!(
        !serde_json::to_string(&contacts.summary().unwrap())
            .unwrap()
            .contains("example.com")
    );
    assert!(parse_vcards(&raw.replace("VERSION:3.0", "VERSION:2.1")).is_err());
    assert!(parse_vcards(&raw.replace("END:VCARD", "")).is_err());
    assert!(contacts.import("not a contact").is_err());
    assert_eq!(contacts.summary().unwrap().contacts, 1);
}

#[test]
fn legacy_contacts_and_social_graph_migrate_then_survive_cache_corruption() {
    let root = tempfile::tempdir().unwrap();
    let contacts = rusqlite::Connection::open(root.path().join("private-contacts.sqlite")).unwrap();
    contacts
        .execute_batch("CREATE TABLE contacts(id TEXT PRIMARY KEY,data TEXT NOT NULL);")
        .unwrap();
    let value = mdt_social::contacts::Contact {
        uid: Some("legacy".into()),
        name: "Legacy friend".into(),
        emails: vec!["legacy@example.test".into()],
        ..Default::default()
    };
    contacts
        .execute(
            "INSERT INTO contacts VALUES('legacy',?)",
            [serde_json::to_string(&value).unwrap()],
        )
        .unwrap();
    drop(contacts);
    assert_eq!(
        Contacts::open(root.path())
            .unwrap()
            .summary()
            .unwrap()
            .contacts,
        1
    );
    let graph = rusqlite::Connection::open(root.path().join("social-graph.sqlite")).unwrap();
    graph.execute_batch("CREATE TABLE jobs(platform TEXT,account TEXT,direction TEXT,data TEXT,PRIMARY KEY(platform,account,direction));CREATE TABLE edges(platform TEXT,account TEXT,direction TEXT,id TEXT,handle TEXT,name TEXT,alias TEXT,generation INTEGER,PRIMARY KEY(platform,account,direction,id)); INSERT INTO edges VALUES('x','123','followers','456','legacy','Legacy',NULL,1);").unwrap();
    drop(graph);
    assert_eq!(
        Graph::open(root.path())
            .unwrap()
            .page("x", "123", None, 10)
            .unwrap()
            .connections
            .len(),
        1
    );
    for name in ["social-graph.sqlite", "private-contacts.sqlite"] {
        for suffix in ["", "-wal", "-shm"] {
            let path = root.path().join(format!("{name}{suffix}"));
            if path.exists() {
                std::fs::remove_file(path).unwrap();
            }
        }
        std::fs::write(root.path().join(name), b"damaged cache").unwrap();
    }
    assert_eq!(
        Contacts::open(root.path())
            .unwrap()
            .summary()
            .unwrap()
            .contacts,
        1
    );
    assert_eq!(
        Graph::open(root.path())
            .unwrap()
            .page("x", "123", None, 10)
            .unwrap()
            .connections
            .len(),
        1
    );
}
