//! Composer-only snapshots. Readers never need to resolve a post's URLs.
use crate::http::{SafeHttp, read_limited};
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use html5ever::{parse_document, tendril::TendrilSink};
use markup5ever_rcdom::{NodeData, RcDom};
use url::Url;

#[derive(Default, serde::Serialize)]
pub struct Preview {
    title: String,
    description: String,
    site: String,
    image: Option<String>,
    icon: Option<String>,
}

fn head(html: &str, base: &Url) -> Preview {
    let dom = parse_document(RcDom::default(), Default::default()).one(html);
    let mut todo = vec![dom.document.clone()];
    let mut fields = std::collections::HashMap::new();
    let mut icon = None;
    while let Some(node) = todo.pop() {
        if let NodeData::Element { name, attrs, .. } = &node.data {
            let attrs = attrs.borrow();
            let attr = |k: &str| {
                attrs
                    .iter()
                    .find(|a| a.name.local.as_ref() == k)
                    .map(|a| a.value.trim())
                    .unwrap_or("")
            };
            match name.local.as_ref() {
                "body" => break,
                "meta" => {
                    let key = if attr("property").is_empty() {
                        attr("name")
                    } else {
                        attr("property")
                    };
                    if !attr("content").is_empty() {
                        fields
                            .entry(key.to_ascii_lowercase())
                            .or_insert_with(|| attr("content").to_owned());
                    }
                }
                "title" => {
                    if let Some(n) = node.children.borrow().first() {
                        if let NodeData::Text { contents } = &n.data {
                            fields.insert("title".into(), contents.borrow().to_string());
                        }
                    }
                }
                "link"
                    if icon.is_none()
                        && attr("rel")
                            .split_whitespace()
                            .any(|x| x.eq_ignore_ascii_case("icon"))
                        && !attr("href").is_empty() =>
                {
                    icon = base.join(attr("href")).ok()
                }
                _ => {}
            }
        }
        todo.extend(node.children.borrow().iter().rev().cloned());
    }
    let get = |keys: &[&str], n| {
        keys.iter()
            .find_map(|k| fields.get(*k))
            .map(|v| {
                v.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(n)
                    .collect::<String>()
            })
            .unwrap_or_default()
    };
    let src = get(
        &[
            "og:image:secure_url",
            "og:image",
            "og:image:url",
            "twitter:image",
        ],
        4096,
    );
    Preview {
        title: get(&["og:title", "twitter:title", "title"], 180),
        description: get(
            &["og:description", "twitter:description", "description"],
            320,
        ),
        site: get(&["og:site_name"], 80),
        image: (!src.is_empty())
            .then(|| base.join(&src).ok())
            .flatten()
            .map(Into::into),
        icon: icon
            .or_else(|| base.join("/favicon.ico").ok())
            .map(Into::into),
    }
}

async fn thumbnail(http: &SafeHttp, src: Option<String>, size: u32) -> Option<String> {
    let job = async {
        let response = http.resource(&src?).await.ok()?.error_for_status().ok()?;
        let bytes = read_limited(response, 2 * 1024 * 1024).await.ok()?;
        tokio::task::spawn_blocking(move || {
            let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()
                .ok()?;
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(6000);
            limits.max_image_height = Some(6000);
            limits.max_alloc = Some(64 * 1024 * 1024);
            reader.limits(limits);
            let small = reader.decode().ok()?.thumbnail(size, size).to_rgb8();
            let mut buf = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 72)
                .encode_image(&small)
                .ok()?;
            (buf.len() < 40000).then(|| format!("data:image/jpeg;base64,{}", STANDARD.encode(buf)))
        })
        .await
        .ok()?
    };
    tokio::time::timeout(std::time::Duration::from_secs(2), job)
        .await
        .ok()
        .flatten()
}

pub async fn preview(http: &SafeHttp, url: &str) -> Result<Preview> {
    let mut response = http.resource(url).await?.error_for_status()?;
    ensure!(
        response
            .headers()
            .get("content-type")
            .and_then(|s| s.to_str().ok())
            .is_some_and(|s| s.starts_with("text/html") || s.starts_with("application/xhtml+xml")),
        "Expected HTML"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        let from = bytes.len().saturating_sub(7);
        bytes.extend_from_slice(&chunk[..chunk.len().min(384 * 1024 - bytes.len())]);
        if bytes.len() == 384 * 1024
            || bytes[from..]
                .windows(7)
                .any(|s| s.eq_ignore_ascii_case(b"</head>"))
        {
            break;
        }
    }
    let base = response.url().clone();
    let mut info =
        tokio::task::spawn_blocking(move || head(&String::from_utf8_lossy(&bytes), &base)).await?;
    (info.icon, info.image) = tokio::join!(
        thumbnail(http, info.icon, 32),
        thumbnail(http, info.image, 400)
    );
    Ok(info)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extract() {
        let p = head(
            r#"<title>Fallback</title><meta content="A &amp; B" property="og:title"><meta name=description content="Hello"><link rel="shortcut icon" href="/icon.png"><meta property="og:image" content="pic.jpg"><body><meta property="og:site_name" content="ignored">"#,
            &Url::parse("https://example.org/posts/1").unwrap(),
        );
        assert_eq!(p.title, "A & B");
        assert_eq!(p.description, "Hello");
        assert!(p.site.is_empty());
        assert_eq!(p.image.unwrap(), "https://example.org/posts/pic.jpg");
        assert_eq!(p.icon.unwrap(), "https://example.org/icon.png");
    }
    #[tokio::test]
    async fn rejects_local() {
        assert!(
            preview(&SafeHttp::new().unwrap(), "https://127.0.0.1/")
                .await
                .is_err()
        );
    }
}
