//! Public discovery contains signed presence, post IDs and verified public profiles.
//! Private address-book identifiers have no representation in this protocol.
pub mod client;
pub mod local;
pub mod protocol;
pub mod registry;
#[cfg(feature = "server")]
pub mod server;
