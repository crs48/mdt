use anyhow::Result;
use mdt_core::{
    Store,
    circle_mail::{Envelope, MailItem},
    connect::{ConnectAction, ConnectState, Kind},
    now,
};
use serde_json::{Value, json};

struct Person {
    store: Store,
    id: String,
    _dir: tempfile::TempDir,
}
impl Person {
    fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path())?;
        Ok(Self {
            id: store.identity().public_key(),
            store,
            _dir: dir,
        })
    }
    fn act(&self, value: Value) -> Result<ConnectState> {
        self.store.connect_action(serde_json::from_value(value)?)
    }
    fn state(&self) -> Result<ConnectState> {
        self.store.connect_state()
    }
    fn send(&self, to: &Person, kind: &str) -> Result<ConnectState> {
        self.act(json!({"type":"send", "author":to.id, "kind":kind}))
    }
    fn settings(&self, requests: &str, automatic: bool) -> Result<ConnectState> {
        self.act(
            json!({"type":"settings","settings":{"requests":requests,"automatic":automatic,
            "calls":"mutuals","selected":[],"card":{"service":"telegram","link":"@private_test"}}}),
        )
    }
    fn learn(&self, other: &Person) -> Result<String> {
        let post = other.store.publish("Hello".into(), None)?;
        self.store.receive_public(&post)?;
        Ok(post.id)
    }
    fn envelope(&self) -> Result<Envelope> {
        let mut pending = self.store.pending_circle_mail()?;
        assert_eq!(pending.len(), 1);
        Ok(pending.pop().unwrap())
    }
    fn receive(&self, env: &Envelope) -> Result<()> {
        self.store.receive_circle_mail(
            &MailItem {
                cursor: 42,
                envelope: env.clone(),
            },
            "connect-test",
        )
    }
    fn deliver(&self, to: &Person) -> Result<Envelope> {
        let env = self.envelope()?;
        to.receive(&env)?;
        self.store.sent_circle_mail(&env)?;
        Ok(env)
    }
}
#[test]
fn signed_request_and_private_reply_survive_rebuild_without_becoming_posts() -> Result<()> {
    let alice = Person::new()?;
    let bob = Person::new()?;
    let eve = Person::new()?;
    assert!(alice.send(&bob, "request").is_err()); // No public key material yet.
    alice.learn(&bob)?;
    bob.settings("mutuals", true)?;
    bob.store.follow(&alice.id, "Alice", true)?;
    alice.store.follow(&bob.id, "Bob", true)?;
    let state = alice.send(&bob, "request")?;
    assert_eq!(state.pending, 1);
    let request = alice.deliver(&bob)?;
    assert_eq!(bob.state()?.invitations[0].kind, Kind::Request);
    assert_eq!(bob.state()?.pending, 1);
    let reply = bob.deliver(&alice)?;
    assert!(!serde_json::to_string(&reply)?.contains("private_test"));
    assert!(reply.open(eve.store.identity()).is_err());
    let state = alice.state()?;
    assert_eq!(state.contacts[0].card.link, "https://t.me/private_test");
    assert_eq!(state.contacts[0].name, "Bob");
    assert_eq!(state.invitations[0].kind, Kind::Card);
    assert_eq!(state.pending, 0); // Cards never trigger another automatic reply.
    bob.receive(&request)?;
    assert_eq!(bob.state()?.pending, 0);
    alice.store.rebuild_index()?;
    bob.store.rebuild_index()?;
    assert_eq!(alice.state()?.contacts.len(), 1);
    assert!(bob.state()?.settings.automatic);
    assert_eq!(bob.store.public_page(0)?.posts.len(), 1);
    assert_eq!(alice.store.public_page(0)?.posts.len(), 1);
    for person in [&alice, &bob] {
        assert!(person.store.circles()?.is_empty());
        for path in files(person.store.root())? {
            let bytes = std::fs::read(path)?;
            assert!(
                !bytes
                    .windows(b"private_test".len())
                    .any(|value| value == b"private_test")
            );
        }
    }
    let id = &state.invitations[0].id;
    let state = alice.act(json!({"type":"dismiss","id":id}))?;
    assert!(state.invitations.is_empty());
    assert_eq!(state.contacts.len(), 1);
    alice.act(json!({"type":"forget","author":bob.id}))?;
    alice.store.rebuild_index()?;
    // An intermediary can copy an authenticated snapshot into a different
    // encrypted slot. It cannot reset the author's high-water mark.
    let clear = reply.open(alice.store.identity())?;
    let rewrapped = Envelope::seal(
        eve.store.identity(),
        &alice.store.identity().mail_address(),
        "alternate",
        reply.revision,
        &clear,
    )?;
    alice.receive(&rewrapped)?;
    assert!(alice.state()?.contacts.is_empty());
    assert!(alice.state()?.invitations.is_empty());
    Ok(())
}
fn files(path: &std::path::Path) -> Result<Vec<std::path::PathBuf>> {
    let mut result = vec![];
    for entry in std::fs::read_dir(path)? {
        let path = entry?.path();
        if path.is_dir() {
            result.extend(files(&path)?);
        } else if path.is_file() {
            result.push(path);
        }
    }
    Ok(result)
}

#[test]
fn mutuals_require_both_local_follow_lists_and_never_autoshare_for_strangers() -> Result<()> {
    let alice = Person::new()?;
    let bob = Person::new()?;
    alice.learn(&bob)?;
    bob.settings("mutuals", true)?;
    bob.store.follow(&alice.id, "Alice", true)?;
    alice.send(&bob, "request")?;
    let refused = alice.deliver(&bob)?;
    assert!(bob.state()?.invitations.is_empty());
    assert!(bob.store.pending_circle_mail()?.is_empty());
    bob.settings("anyone", true)?;
    bob.receive(&refused)?;
    assert!(bob.state()?.invitations.is_empty());
    alice.send(&bob, "request")?;
    alice.deliver(&bob)?;
    assert_eq!(bob.state()?.invitations.len(), 1);
    assert_eq!(bob.state()?.pending, 0);
    bob.store.follow(&alice.id, "Alice", false)?;
    alice.store.follow(&bob.id, "Bob", true)?;
    alice.send(&bob, "request")?;
    alice.deliver(&bob)?;
    assert_eq!(bob.state()?.pending, 0);
    bob.settings("mutuals", true)?;
    assert!(bob.state()?.invitations.is_empty());
    bob.store.follow(&alice.id, "Alice", true)?;
    alice.send(&bob, "request")?;
    alice.deliver(&bob)?;
    assert_eq!(bob.state()?.pending, 1);
    bob.settings("mutuals", false)?;
    assert_eq!(bob.state()?.pending, 0);
    assert!(bob.store.pending_circle_mail()?.is_empty());
    alice.send(&bob, "request")?;
    alice.deliver(&bob)?;
    assert_eq!(bob.state()?.pending, 0);
    bob.send(&alice, "card")?;
    bob.store.follow(&alice.id, "Alice", false)?;
    assert_eq!(bob.state()?.pending, 0);
    bob.send(&alice, "card")?;
    bob.store.block(&alice.id)?;
    assert_eq!(bob.state()?.pending, 0);
    assert!(bob.state()?.invitations.is_empty());
    assert!(bob.send(&alice, "request").is_err());
    alice.send(&bob, "request")?;
    alice.deliver(&bob)?;
    assert!(bob.state()?.invitations.is_empty());
    Ok(())
}

#[test]
fn private_post_context_belongs_to_recipient_card_is_explicit_and_reply_works_without_follow()
-> Result<()> {
    let alice = Person::new()?;
    let bob = Person::new()?;
    let eve = Person::new()?;
    alice.settings("nobody", false)?;
    bob.settings("anyone", true)?;
    let post = alice.learn(&bob)?;
    let third_party = alice.learn(&eve)?;
    let talk = |id: &str, share: bool| {
        alice.act(json!({"type":"send","author":bob.id,"kind":"talk","post":id,"share":share}))
    };
    assert!(talk(&third_party, true).is_err());
    assert!(talk(&"a".repeat(64), false).is_err());
    assert!(alice.send(&bob, "talk").is_err());
    talk(&post, false)?;
    alice.deliver(&bob)?;
    let incoming = bob.state()?;
    assert_eq!(incoming.invitations[0].post.as_deref(), Some(post.as_str()));
    assert_eq!(incoming.invitations[0].card, None);
    assert!(incoming.contacts.is_empty());
    assert_eq!(incoming.pending, 0);
    bob.send(&alice, "card")?;
    bob.deliver(&alice)?;
    assert_eq!(alice.state()?.contacts.len(), 1);
    talk(&post, true)?;
    alice.deliver(&bob)?;
    assert_eq!(bob.state()?.contacts.len(), 1);
    assert!(bob.state()?.invitations[0].card.is_some());
    talk(&post, false)?;
    alice.deliver(&bob)?;
    assert_eq!(bob.state()?.contacts.len(), 1);
    assert!(bob.state()?.invitations[0].card.is_none());
    let (withdrawal, _) = bob.store.withdraw(&post, "Removed".into())?;
    assert!(bob.state()?.invitations.is_empty());
    alice.store.receive_public(&withdrawal)?;
    assert!(talk(&post, false).is_err());
    assert!(talk(&withdrawal.id, false).is_err());
    alice.store.block(&bob.id)?;
    assert!(alice.state()?.contacts.is_empty());
    Ok(())
}

#[test]
fn call_restrictions_are_independent_of_writing_and_do_not_allow_arbitrary_messages() -> Result<()>
{
    let alice = Person::new()?;
    let bob = Person::new()?;
    let eve = Person::new()?;
    alice.learn(&bob)?;
    eve.learn(&bob)?;
    let setup = |calls: &str, requests: &str| {
        bob.act(json!({
            "type":"settings","settings":{"requests":requests,"automatic":false,
                "calls":calls,"selected":[alice.id],"card":null}
        }))
    };
    setup("selected", "nobody")?;
    let call = format!("https://example.net/#call={}", "a".repeat(64));
    let compose = format!("https://example.net/#compose={}", "b".repeat(64));
    let send = |sender: &Person, kind: &str, link: &str, expires: u64| {
        sender.act(json!({
            "type":"send","kind":kind,"author":bob.id,"link":link,"expires":expires
        }))
    };
    assert!(bob.send(&bob, "request").is_err());
    assert!(alice.send(&bob, "card").is_err());
    assert!(alice.settings("nobody", true).is_err());
    assert!(
        serde_json::from_value::<ConnectAction>(
            json!({"type":"send","kind":"request","author":bob.id,"text":"reject"})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<ConnectAction>(
            json!({"type":"send","kind":"request","author":bob.id,"follows":true})
        )
        .is_err()
    );
    assert!(send(&alice, "call", &call, now()).is_err());
    assert!(send(&alice, "call", &call, now() + 300).is_err());
    assert!(send(&alice, "write", &compose, now() + 15_000).is_err());
    assert!(send(&alice, "write", &call, now() + 40).is_err());
    assert!(send(&alice, "request", &call, now() + 40).is_err());
    for bad in [
        "https://example.net/#call=x",
        "javascript:alert(1)",
        &call.replace("https:", "http:"),
        &call.replace("example.net", "tracker.test@example.net"),
        &call.replace("/#", "/subpath/#"),
        &call.replace("/#", "/?q=123#"),
        &format!("{call}&x=1"),
    ] {
        assert!(send(&alice, "call", bad, now() + 60).is_err());
    }
    send(&eve, "call", &call, now() + 60)?;
    eve.deliver(&bob)?;
    assert!(bob.state()?.invitations.is_empty());
    send(&alice, "write", &compose, now() + 600)?;
    alice.deliver(&bob)?;
    assert!(bob.state()?.invitations.is_empty());
    let expiry = now() + 90;
    send(&alice, "call", &call, expiry)?;
    alice.deliver(&bob)?;
    assert_eq!(bob.state()?.invitations[0].expires, expiry);
    assert_eq!(
        bob.state()?.invitations[0].link.as_deref(),
        Some(call.as_str())
    );
    assert!(setup("nobody", "anyone")?.invitations.is_empty());
    send(&alice, "write", &compose, now() + 600)?;
    alice.deliver(&bob)?;
    assert_eq!(bob.state()?.invitations[0].kind, Kind::Write);
    assert_eq!(bob.state()?.invitations.len(), 1);
    Ok(())
}

#[test]
fn tampered_retargeted_expired_and_wrong_domain_snapshots_are_inert() -> Result<()> {
    use mdt_core::circle_mail::domain_bytes;
    let alice = Person::new()?;
    let bob = Person::new()?;
    let eve = Person::new()?;
    alice.learn(&bob)?;
    eve.settings("anyone", false)?;
    bob.settings("mutuals", true)?;
    bob.store.follow(&alice.id, "Alice", true)?;
    alice.send(&bob, "request")?;
    let original = alice.envelope()?;
    let inner: Value = serde_json::from_slice(&original.open(bob.store.identity())?)?;
    let wrap = |to: &Person, inner: Value| -> Result<()> {
        let new = Envelope::seal(
            eve.store.identity(),
            &to.store.identity().mail_address(),
            "malicious",
            original.revision,
            &serde_json::to_vec(&inner)?,
        )?;
        to.receive(&new)
    };
    wrap(&eve, inner.clone())?;
    assert!(eve.state()?.invitations.is_empty());
    let mut modified = inner;
    modified["message"]["follows"] = json!(true);
    wrap(&bob, modified.clone())?;
    let resign = |mut body: Value, domain: &[u8]| -> Result<Value> {
        body["signature"] = json!(
            alice
                .store
                .identity()
                .sign(&domain_bytes(domain, &body["message"])?)
        );
        Ok(body)
    };
    wrap(
        &bob,
        resign(modified.clone(), b"MDT private circle update\0")?,
    )?;
    modified["message"]["issued"] = json!(now() - 360);
    modified["message"]["expires"] = json!(now() - 5);
    wrap(&bob, resign(modified, b"MDT private connect v1\0")?)?;
    assert_eq!(bob.store.setting("connect-test")?.as_deref(), Some("42"));
    assert_eq!(bob.state()?.pending, 0);
    assert!(bob.state()?.invitations.is_empty());
    Ok(())
}

#[test]
fn stale_acknowledgments_and_delayed_delivery_cannot_replace_a_new_card() -> Result<()> {
    let alice = Person::new()?;
    let bob = Person::new()?;
    alice.learn(&bob)?;
    bob.settings("anyone", false)?;
    alice.settings("mutuals", false)?;
    alice.send(&bob, "card")?;
    let first = alice.envelope()?;
    let state = alice.act(
        json!({"type":"settings","settings":{"requests":"anyone","automatic":false,
        "calls":"nobody","selected":[],"card":{"service":"telegram","link":"@updated_name"}}}),
    )?;
    assert_eq!(state.pending, 0);
    alice.send(&bob, "card")?;
    let next = alice.envelope()?;
    assert_eq!(first.slot, next.slot);
    assert!(first.revision < next.revision);
    alice.store.sent_circle_mail(&first)?;
    alice.deliver(&bob)?;
    bob.receive(&first)?;
    assert_eq!(
        bob.state()?.contacts[0].card.link,
        "https://t.me/updated_name"
    );
    Ok(())
}
