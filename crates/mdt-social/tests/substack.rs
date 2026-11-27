use mdt_core::{Document, Store};
use mdt_social::{
    Social,
    substack::{self, ArticleInput, Export},
};
use std::{fs, io::Write, path::Path, sync::Arc};
use zip::{ZipWriter, write::SimpleFileOptions};

const URL: &str = "https://writer.substack.com";
fn fixture(path: &Path, missing_media: bool, content: &str) {
    let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
    let mut add = |name: &str, bytes: &[u8]| {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    };
    add("export/posts.csv", b"post_id,post_date,is_published,title,subtitle,audience\n101.article,2025-01-01T12:00:00Z,true,An article,A subtitle,everyone\n102.paid,2025-01-02T12:00:00Z,true,For members,,only_paid\n103.draft,,false,Draft,,everyone\n");
    let media = (0..9)
        .map(|i| {
            format!(
                "<p>Before {i}</p><img src=\"../media/{i}.png\" alt=\"Image {i}\"><p>After {i}</p>"
            )
        })
        .collect::<String>();
    add("export/posts/101.article.html", format!("<h2>Introduction</h2><p>{content}</p>{media}<pre><code>let x = 1;</code></pre><table><tr><th>A</th></tr><tr><td>B</td></tr></table>").as_bytes());
    add(
        "export/posts/102.paid.html",
        b"<p>Complete paid content</p>",
    );
    add(
        "export/subscribers.csv",
        b"email,name\nprivate@example.com,Private Person\n",
    );
    for i in 0..9 {
        if !(missing_media && i == 8) {
            add(&format!("export/media/{i}.png"), &[i; 32]);
        }
    }
    zip.finish().unwrap();
}
fn social(path: &Path) -> (Arc<Store>, Social) {
    let store = Arc::new(Store::open(path).unwrap());
    let social = Social::open(store.clone(), Arc::new(|_| {})).unwrap();
    (store, social)
}

#[tokio::test]
async fn export_import_preserves_long_articles_inline_media_dates_and_private_history() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("export.zip");
    fixture(&zip, false, &"A long paragraph. ".repeat(2000));
    let (store, social) = social(&dir.path().join("profile"));
    let result = social
        .import_substack(Some(zip.clone()), Some(URL.into()))
        .await
        .unwrap();
    assert_eq!(
        (result.imported, result.media, result.failed, result.skipped),
        (2, 9, 0, 1)
    );
    let posts = store.feed(None, false, None).unwrap().posts;
    let article = posts
        .iter()
        .find(|p| p.metadata.source.as_ref().unwrap().post_id == "article")
        .unwrap();
    assert!(article.body.starts_with("# An article\n\nA subtitle\n\n"));
    assert!(article.body.len() > 16 * 1024);
    assert_eq!(article.metadata.created_at, 1735732800);
    assert_eq!(article.metadata.attachments.len(), 9);
    assert!(article.body.contains("```"));
    assert!(article.body.contains("| A |"));
    for a in &article.metadata.attachments {
        assert!(article.body.contains(&format!("media/{}", a.hash)));
        assert!(store.blobs().available(a));
        assert!(
            store
                .post_path(&article.id)
                .unwrap()
                .parent()
                .unwrap()
                .join("media")
                .join(&a.hash)
                .is_file()
        );
    }
    assert!(!posts.iter().any(|p| p.body.contains("private@example.com")));
    assert!(store.public_page(0).unwrap().posts.is_empty());
    assert_eq!(
        Document::from_markdown(&article.to_markdown().unwrap()).unwrap(),
        *article
    );
    let second = social
        .import_substack(Some(zip), Some(URL.into()))
        .await
        .unwrap();
    assert_eq!(
        (second.imported, second.duplicates, second.skipped),
        (0, 2, 1)
    );
    store.rebuild_index().unwrap();
    assert_eq!(store.feed(None, false, None).unwrap().posts.len(), 2);
    assert!(store.public_page(0).unwrap().posts.is_empty());
}

#[tokio::test]
async fn missing_media_is_retryable_and_full_exports_supersede_feed_copies_privately() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("export.zip");
    fixture(&zip, true, "Complete article");
    let (store, social) = social(&dir.path().join("profile"));
    let base = substack::publication_url(URL).unwrap();
    let preview = || {
        substack::prepare(
            &base,
            ArticleInput {
                title: "An article",
                subtitle: "",
                html: "<p>Preview only</p>",
                date: "Wed, 01 Jan 2025 12:00:00 GMT",
                url: "/p/article",
                html_path: None,
                feed_copy: true,
                enclosures: vec![],
            },
        )
        .unwrap()
    };
    substack::retain(&store, preview(), vec![]).unwrap();
    let root = store
        .imported_source("substack", URL, "article")
        .unwrap()
        .unwrap();
    store.make_public(&root.id).unwrap();
    let first = social
        .import_substack(Some(zip.clone()), Some(URL.into()))
        .await
        .unwrap();
    assert_eq!((first.imported, first.failed), (1, 1));
    assert_eq!(
        store.revision_history(&root.id, None).unwrap().heads,
        std::slice::from_ref(&root.id)
    );
    fixture(&zip, false, "Complete article");
    let second = social
        .import_substack(Some(zip.clone()), Some(URL.into()))
        .await
        .unwrap();
    assert_eq!(
        (second.imported, second.duplicates, second.failed),
        (1, 1, 0)
    );
    let history = store.revision_history(&root.id, None).unwrap();
    assert_eq!(history.versions.len(), 2);
    let full = store.get(&history.heads[0]).unwrap().unwrap();
    assert!(full.body.contains("Complete article"));
    assert!(!full.body.contains(substack::FEED_NOTICE));
    assert_ne!(full.id, root.id);
    assert_eq!(store.public_page(0).unwrap().posts, [root]);
    assert!(
        substack::retain(&store, preview(), vec![])
            .unwrap()
            .is_none()
    );
    store.rebuild_index().unwrap();
    let third = social
        .import_substack(Some(zip), Some(URL.into()))
        .await
        .unwrap();
    assert_eq!((third.imported, third.duplicates), (0, 2));
    store.withdraw(&full.id, String::new()).unwrap();
    assert!(
        substack::retain(&store, preview(), vec![])
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .feed(None, false, None)
            .unwrap()
            .posts
            .iter()
            .all(|p| p.root_id() != full.root_id())
    );
}

#[test]
fn feed_is_labeled_as_a_copy_and_preserves_rich_markdown_without_executable_embeds() {
    let base = substack::publication_url(URL).unwrap();
    let feed = br#"<rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel><title>Writer</title><link>https://writer.substack.com</link><description>Writing</description><item><title>First &amp; second</title><link>https://writer.substack.com/p/article?utm_source=feed</link><pubDate>Wed, 01 Jan 2025 12:00:00 GMT</pubDate><content:encoded><![CDATA[<h2>Section</h2><p><strong>Bold</strong> and <em>emphasis</em></p><script>secretScript()</script><a href="javascript:alert(1)">Bad URL</a><iframe src="https://www.youtube.com/embed/123"></iframe><img src="https://cdn.example.com/image.png" alt="Picture">]]></content:encoded></item></channel></rss>"#;
    let (title, records) = substack::parse_feed(feed, &base).unwrap();
    assert_eq!(title, "Writer");
    let article = records.into_iter().next().unwrap().unwrap();
    assert_eq!(article.source.post_id, "article");
    assert_eq!(article.source.url, format!("{URL}/p/article"));
    assert!(article.body.contains(substack::FEED_NOTICE));
    assert!(article.body.contains("**Bold**"));
    assert!(article.body.contains("External embed"));
    assert!(!article.body.contains("secretScript"));
    assert!(!article.body.contains("javascript:"));
    assert_eq!(article.resources.len(), 1);
}

#[test]
fn archive_and_media_inputs_are_bounded_and_do_not_read_subscriber_exports() {
    for url in [
        "http://writer.substack.com",
        "https://127.0.0.1",
        "https://substack.com/@writer",
        "https://writer.substack.com/feed?token=secret",
        "https://writer.substack.com/p/article",
    ] {
        assert!(substack::publication_url(url).is_err(), "{url}");
    }
    let base = substack::publication_url("writer.example.org").unwrap();
    assert_eq!(base.as_str(), "https://writer.example.org/");
    for html in [
        "<img src='file:///etc/passwd'>",
        "<img src='https://127.0.0.1/private'>",
        "<img src='../subscribers.csv'>",
        "<img src='../../../private.png'>",
    ] {
        assert!(
            substack::convert_html(html, &base, Some("export/posts/1.test.html")).is_err(),
            "{html}"
        );
    }
    assert!(substack::convert_html(&"<div>".repeat(150), &base, None).is_err());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.zip");
    let mut zip = ZipWriter::new(fs::File::create(&path).unwrap());
    zip.start_file("../outside.txt", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"bad").unwrap();
    zip.finish().unwrap();
    assert!(Export::open(&path).is_err());
    assert!(!dir.path().join("outside.txt").exists());
}

#[tokio::test]
async fn cancelled_archive_keeps_progress_and_connection_settings_do_not_claim_identity() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("export.zip");
    fixture(&zip, false, "Content");
    let store = Arc::new(Store::open(&dir.path().join("profile")).unwrap());
    let service = Arc::new(Social::open(store.clone(), Arc::new(|_| {})).unwrap());
    // A cancellation during parsing/transfer must leave committed imports private and resumable.
    let work = service.clone();
    let path = zip.clone();
    let task =
        tokio::spawn(async move { work.import_substack(Some(path), Some(URL.into())).await });
    tokio::task::yield_now().await;
    service.cancel();
    let _ = task.await.unwrap();
    assert!(store.public_page(0).unwrap().posts.is_empty());
    let resumed = service
        .import_substack(Some(zip), Some(URL.into()))
        .await
        .unwrap();
    assert_eq!(resumed.failed, 0);
    assert_eq!(store.feed(None, false, None).unwrap().posts.len(), 2);
    assert!(service.snapshot().unwrap().settings.accounts.is_empty());
    service.disconnect_substack().unwrap();
    assert_eq!(store.feed(None, false, None).unwrap().posts.len(), 2);
}
