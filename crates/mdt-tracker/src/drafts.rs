//! Short-lived relay. The host-only control secret never appears in the invite.
//! Opaque AES-GCM envelopes contain Yjs changes, names and session IDs.
use crate::server::Server;
use axum::{Json, extract::State, http::StatusCode as Code};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

#[derive(Default)]
pub(crate) struct Rooms(Mutex<HashMap<String, Room>>);
struct Room {
    owner: String,
    expires: u64,
    events: Vec<String>,
    bytes: usize,
    frozen: bool,
    post: Option<String>,
}
#[derive(Deserialize)]
pub(crate) struct Exchange {
    room: String,
    action: String,
    after: usize,
    #[serde(default)]
    owner: String,
    #[serde(default)]
    event: String,
    #[serde(default)]
    post: String,
}
fn valid(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
impl Rooms {
    fn apply(&self, r: Exchange, now: u64) -> Result<Value, Code> {
        if !valid(&r.room)
            || r.event.len() > 400000
            || !r
                .event
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
        {
            return Err(Code::BAD_REQUEST);
        }
        let mut rooms = self.0.lock().map_err(|_| Code::SERVICE_UNAVAILABLE)?;
        rooms.retain(|_, v| v.expires > now);
        if r.action == "create" {
            if !valid(&r.owner) || r.event.is_empty() || r.after != 0 {
                return Err(Code::BAD_REQUEST);
            }
            if rooms.contains_key(&r.room) {
                return Err(Code::CONFLICT);
            }
            if rooms.len() >= 64 {
                return Err(Code::TOO_MANY_REQUESTS);
            }
            rooms.insert(
                r.room.clone(),
                Room {
                    owner: r.owner.clone(),
                    expires: now + 14400,
                    events: vec![],
                    bytes: 0,
                    frozen: false,
                    post: None,
                },
            );
        }
        let room = rooms.get_mut(&r.room).ok_or(Code::NOT_FOUND)?;
        if r.after > room.events.len() {
            return Err(Code::CONFLICT);
        }
        match r.action.as_str() {
            "create" | "sync" => {
                if !r.event.is_empty() && !room.frozen && !room.events.contains(&r.event) {
                    if room.bytes + r.event.len() > 2 * 1024 * 1024 || room.events.len() >= 10000 {
                        return Err(Code::PAYLOAD_TOO_LARGE);
                    }
                    room.bytes += r.event.len();
                    room.events.push(r.event);
                }
            }
            _ if room.owner != r.owner => return Err(Code::FORBIDDEN),
            "freeze" => {
                if r.after == room.events.len() {
                    room.frozen = true
                }
            }
            "publish"
                if room.frozen
                    && valid(&r.post)
                    && room.post.as_ref().is_none_or(|v| v == &r.post) =>
            {
                room.post = Some(r.post)
            }
            "close" if room.post.is_none() => {
                rooms.remove(&r.room);
                return Ok(json!({}));
            }
            _ => return Err(Code::BAD_REQUEST),
        }
        Ok(
            json!({"events":&room.events[r.after..],"frozen":room.frozen,"post":room.post,"after":r.after}),
        )
    }
}
pub(crate) async fn exchange(
    State(state): State<Arc<Server>>,
    Json(r): Json<Exchange>,
) -> Result<Json<Value>, Code> {
    if r.action == "create" {
        state
            .write_budget()
            .await
            .map_err(|_| Code::TOO_MANY_REQUESTS)?;
    }
    state.rooms.apply(r, mdt_core::now()).map(Json)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn freeze_requires_latest_version_and_host() {
        let rooms = Rooms::default();
        let call = |action: &str, after: usize, event: &str, host: bool, now: u64| {
            rooms.apply(
                Exchange {
                    room: "a".repeat(64),
                    owner: if host { "b".repeat(64) } else { String::new() },
                    action: action.into(),
                    after,
                    event: event.into(),
                    post: "c".repeat(64),
                },
                now,
            )
        };
        call("create", 0, "init", true, 1).unwrap();
        call("sync", 1, "guest", false, 2).unwrap();
        call("sync", 1, "guest", false, 3).unwrap();
        assert_eq!(call("freeze", 2, "", false, 4), Err(Code::FORBIDDEN));
        assert_eq!(call("freeze", 1, "", true, 5).unwrap()["frozen"], false);
        assert_eq!(call("freeze", 2, "", true, 6).unwrap()["frozen"], true);
        assert_eq!(
            call("sync", 2, "late", false, 7).unwrap()["events"],
            json!([])
        );
        assert_eq!(
            call("publish", 2, "", true, 8).unwrap()["post"],
            "c".repeat(64)
        );
        assert_eq!(call("sync", 0, "", false, 14401), Err(Code::NOT_FOUND));
    }
}
