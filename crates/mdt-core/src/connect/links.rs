//! Contact cards can open a specific provider's profile, never an arbitrary URL.
//! Local syntax checks cannot verify that a handle is current or who controls it.
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub service: String,
    pub link: String,
}

impl Card {
    pub fn normalized(&self) -> Result<Self> {
        let input = self.link.trim_matches(' ');
        ensure!(
            input.len() <= 280 && input.bytes().all(|b| b.is_ascii_graphic()),
            "Enter a contact link or handle without spaces"
        );
        let link = match self.service.as_str() {
            "signal" => signal(input)?,
            "telegram" => {
                let name = handle(input, &["https://t.me/"]);
                ensure!(
                    (5..=32).contains(&name.len())
                        && name.as_bytes()[0].is_ascii_alphabetic()
                        && !name.ends_with('_')
                        && username(&name)
                        && !TELEGRAM_ROUTES.contains(&name.as_str()),
                    "Enter a Telegram username or t.me profile link"
                );
                format!("https://t.me/{name}")
            }
            "x" => {
                let name = handle(input, &["https://x.com/", "https://twitter.com/"]);
                // Older handles may be shorter than the current registration minimum.
                ensure!(
                    name.len() <= 15 && username(&name) && !X_ROUTES.contains(&name.as_str()),
                    "Enter an X handle or profile link"
                );
                format!("https://x.com/{name}")
            }
            "bluesky" => {
                let name = handle(input, &["https://bsky.app/profile/"]);
                ensure!(
                    bluesky_handle(&name),
                    "Enter a full Bluesky handle or profile link"
                );
                format!("https://bsky.app/profile/{name}")
            }
            _ => bail!("Unsupported contact service"),
        };
        Ok(Self {
            service: self.service.clone(),
            link,
        })
    }
}

// Match raw prefixes before any URL parsing could discard credentials, dot
// segments, backslashes or a port. Only the validated handle is interpolated.
fn handle(input: &str, prefixes: &[&str]) -> String {
    let lower = input.to_ascii_lowercase();
    if let Some(path) = prefixes.iter().find_map(|p| lower.strip_prefix(p)) {
        return path.strip_suffix('/').unwrap_or(path).to_owned();
    }
    lower.strip_prefix('@').unwrap_or(&lower).to_owned()
}

fn username(name: &str) -> bool {
    name.bytes().any(|c| c.is_ascii_alphabetic())
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn signal(input: &str) -> Result<String> {
    // Signal's UsernameLink contains 32 bytes of entropy and a 16-byte UUID.
    // Exactly 64 base64url characters encode 48 bytes without padding.
    let token = input
        .strip_prefix("https://signal.me/#eu/")
        .or_else(|| input.strip_prefix("https://signal.me#eu/"))
        .unwrap_or_default();
    ensure!(
        token.len() == 64
            && token
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c)),
        "Paste the unique Signal username link from your QR code screen"
    );
    Ok(format!("https://signal.me/#eu/{token}"))
}

// https://atproto.com/specs/handle including the non-resolvable TLDs.
fn bluesky_handle(name: &str) -> bool {
    let Some((_, tld)) = name.rsplit_once('.') else {
        return false;
    };
    name.len() <= 253
        && tld.starts_with(|c: char| c.is_ascii_alphabetic())
        && !matches!(
            tld,
            "alt"
                | "arpa"
                | "example"
                | "internal"
                | "invalid"
                | "local"
                | "localhost"
                | "onion"
                | "test"
        )
        && name.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

// These providers share their username namespace with app actions and pages.
// https://core.telegram.org/api/links
const TELEGRAM_ROUTES: &[&str] = &[
    "addemoji",
    "addlist",
    "addstickers",
    "addstyle",
    "addtheme",
    "auction",
    "auth",
    "boost",
    "call",
    "confirmphone",
    "contact",
    "giftcode",
    "invoice",
    "joinchat",
    "login",
    "passport",
    "proxy",
    "resolve",
    "setlanguage",
    "share",
    "socks",
];
const X_ROUTES: &[&str] = &[
    "about",
    "account",
    "accounts",
    "ads",
    "api",
    "apps",
    "bookmarks",
    "compose",
    "connect",
    "download",
    "explore",
    "favorites",
    "follow",
    "followers",
    "following",
    "hashtag",
    "help",
    "home",
    "i",
    "intent",
    "jobs",
    "lists",
    "login",
    "logout",
    "messages",
    "notifications",
    "oauth",
    "privacy",
    "redirect",
    "search",
    "sessions",
    "settings",
    "share",
    "signup",
    "status",
    "statuses",
    "tos",
    "users",
    "widgets",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn card(service: &str, link: &str) -> Card {
        Card {
            service: service.into(),
            link: link.into(),
        }
    }

    #[test]
    fn profiles_are_canonical_and_idempotent() {
        for (service, input, expected) in [
            ("telegram", "@Alice_1", "https://t.me/alice_1"),
            ("telegram", "https://t.me/Alice/", "https://t.me/alice"),
            ("x", "https://twitter.com/Alice", "https://x.com/alice"),
            ("x", " @Bob ", "https://x.com/bob"),
            (
                "bluesky",
                "Chris.Land",
                "https://bsky.app/profile/chris.land",
            ),
            (
                "bluesky",
                "@Alice.bsky.social",
                "https://bsky.app/profile/alice.bsky.social",
            ),
        ] {
            let normalized = card(service, input).normalized().unwrap();
            assert_eq!(normalized, card(service, expected));
            assert_eq!(normalized.normalized().unwrap(), normalized);
        }
    }

    #[test]
    fn only_signal_username_links_preserve_the_secret_verbatim() {
        let secret = "aB_-".repeat(16);
        let expected = card("signal", &format!("https://signal.me/#eu/{secret}"));
        assert_eq!(expected.normalized().unwrap(), expected);
        assert_eq!(
            card("signal", &format!("https://signal.me#eu/{secret}"))
                .normalized()
                .unwrap(),
            expected
        );
        for bad in [
            "+15551234567",
            "@alice.07",
            "https://signal.me/#p/+15551234567",
            "https://signal.me/#eu/abc",
            &format!("https://signal.me/#eu/{}+", &secret[1..]),
            &format!("https://signal.me/#eu/{secret}?q"),
            &format!("https://evil.com/#eu/{secret}"),
        ] {
            assert!(card("signal", bad).normalized().is_err());
        }
    }

    #[test]
    fn reject_contact_data_actions_and_misleading_links() {
        for service in ["signal", "telegram", "x", "bluesky"] {
            for input in [
                "",
                "+15551234567",
                "15551234567",
                "alice@example.net",
                "https://example.net/alice",
                "javascript:alert(1)",
                "@@alice",
                "ali\nce",
                "alice\u{202e}",
            ] {
                assert!(card(service, input).normalized().is_err());
            }
        }
        for (service, input) in [
            ("telegram", "https://t.me/+15551234567"),
            ("telegram", "https://t.me/Proxy"),
            ("telegram", "@share"),
            ("telegram", "https://t.me/alice?text=hello"),
            ("telegram", "https://t.me/alice/123"),
            ("telegram", "https://t.me/../alice"),
            ("telegram", "https://t.me/%61lice"),
            ("telegram", "https://t.me@evil.com/alice"),
            ("x", "https://x.com/i"),
            ("x", "@Intent"),
            ("x", "https://x.com/alice#frag"),
            ("x", "https://x.com.evil.com/alice"),
            ("x", "https://x.com:443/alice"),
            ("x", "https://x.com/\\alice"),
            ("x", "https://x.com/alice/status/123"),
            ("x", "http://x.com/alice"),
            ("x", "abcdefghijklmnop"),
            ("x", "https://t.me/alice"),
            (
                "bluesky",
                "https://bsky.app/profile/name.bsky.social/post/1",
            ),
            ("bluesky", "handle.invalid"),
            ("bluesky", "alice..com"),
            ("bluesky", "alice.0test"),
            ("bluesky", "-alice.test.com"),
            ("bluesky", "bob"),
            ("bluesky", "https://bsky.app/profile/did:plc:123"),
            ("whatsapp", "https://wa.me/15551234567"),
            ("custom", "https://x.com/alice"),
        ] {
            assert!(
                card(service, input).normalized().is_err(),
                "{service} {input}"
            );
        }
        assert!(
            serde_json::from_str::<Card>(r#"{"service":"x","link":"alice","note":"hi"}"#).is_err()
        );
    }
}
