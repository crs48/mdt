//! Public discovery contains signed presence, post IDs and verified public profiles.
//! Private address-book identifiers have no representation in this protocol.
#[cfg(feature = "server")]
pub mod archive;
#[cfg(feature = "server")]
pub mod backend;
pub mod bluesky;
pub mod client;
#[cfg(feature = "server")]
pub mod config;
pub mod limits;
pub mod local;
#[cfg(feature = "server")]
pub mod postgres;
pub mod protocol;
pub mod registry;
#[cfg(feature = "server")]
pub mod server;

#[cfg(feature = "server")]
mod drafts;
