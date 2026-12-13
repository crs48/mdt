//! MDT's UI-independent, local-first domain core.
pub mod catalog;
pub mod circle_mail;
pub mod circles;
pub mod collection;
mod conversations;
pub use conversations::{Reaction, ReactionCounts};
pub mod directory;
pub mod document;
pub mod draft;
pub mod file_index;
mod frontmatter;
pub mod identity;
mod journal;
pub mod library;
pub mod media;
pub mod outbox;
pub mod portable;
pub mod queue;
pub mod revisions;
pub mod settings;
pub mod store;
pub mod withdrawals;
pub use media::{Attachment, BlobStore};

pub use document::{Document, Metadata, Source, now};
pub use identity::Identity;
pub use store::{FeedCursor, FeedPage, Store};
