//! Public discovery contains signed presence, post IDs and verified public profiles.
//! Private address-book identifiers have no representation in this protocol.
#[cfg(feature = "server")]
pub mod archive;
#[cfg(feature = "server")]
pub mod backend;
pub mod bluesky;
#[cfg(feature = "server")]
mod circle_mail;
pub mod client;
pub mod communities;
#[cfg(feature = "server")]
pub mod config;
#[cfg(feature = "server")]
mod drafts;
pub mod limits;
pub mod local;
#[cfg(feature = "server")]
pub mod postgres;
pub mod protocol;
pub mod registry;
#[cfg(feature = "server")]
pub mod server;
pub mod witness;
