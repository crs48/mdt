//! MDT's UI-independent, local-first domain core.
pub mod catalog;
pub mod document;
pub mod identity;
pub mod media;
pub mod outbox;
pub mod store;
pub use media::{Attachment, BlobStore};

pub use document::{Document, Metadata, Source, now};
pub use identity::Identity;
pub use store::{FeedCursor, FeedPage, Store};
