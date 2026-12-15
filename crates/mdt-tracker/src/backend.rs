use crate::{config::Config, postgres::Postgres, registry::Registry};
use anyhow::Result;
use mdt_core::circle_mail::{Envelope, MailItem, ReadInbox};
pub enum Backend {
    Sqlite(Registry),
    Postgres(Postgres),
}
macro_rules! delegate {
    ($self:ident, $method:ident $(,$arg:expr)*) => { match $self {
        Self::Sqlite(db) => db.$method($($arg),*), Self::Postgres(db) => db.$method($($arg),*)
    } };
}
impl Backend {
    pub fn open(config: &Config, url: Option<&str>) -> Result<Self> {
        match url {
            Some(url) => Ok(Self::Postgres(Postgres::open(
                url,
                config.database_pool,
                config.limits.clone(),
            )?)),
            None => Ok(Self::Sqlite(Registry::open_with_limits(
                &config.data.join("tracker.sqlite"),
                config.limits.clone(),
            )?)),
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Sqlite(_) => "sqlite",
            Self::Postgres(_) => "postgres",
        }
    }
    pub fn put_mail(&self, m: &Envelope) -> Result<()> {
        delegate!(self, put_mail, m)
    }
    pub fn read_mail(&self, r: &ReadInbox) -> Result<Vec<MailItem>> {
        delegate!(self, read_mail, r)
    }
    pub fn ready(&self) -> Result<()> {
        delegate!(self, ready)
    }
    pub fn document_count(&self) -> Result<i64> {
        delegate!(self, document_count)
    }
    pub(crate) fn pending_publications(&self) -> Result<bool> {
        delegate!(self, pending_publications)
    }
    pub fn announce(&self, p: &crate::protocol::Announcement, now: u64) -> Result<()> {
        delegate!(self, announce, p, now)
    }
    pub fn presence(&self, id: &str, now: u64) -> Result<Option<crate::protocol::Announcement>> {
        delegate!(self, presence, id, now)
    }
    pub fn providers(&self, id: &str, now: u64) -> Result<Vec<crate::protocol::Announcement>> {
        delegate!(self, providers, id, now)
    }
    pub fn lookup(
        &self,
        accounts: &[crate::protocol::AccountQuery],
        now: u64,
    ) -> Result<Vec<crate::protocol::Match>> {
        delegate!(self, lookup, accounts, now)
    }
    pub fn bind_verified(&self, binding: &crate::protocol::Binding) -> Result<()> {
        delegate!(self, bind_verified, binding)
    }
    pub fn cache_document(&self, post: &mdt_core::Document) -> Result<()> {
        delegate!(self, cache_document, post)
    }
    pub(crate) fn project_document(
        &self,
        post: &mdt_core::Document,
        restoring: bool,
        archive: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        delegate!(self, project_document, post, restoring, archive)
    }
    pub(crate) fn initialize_media(&self, archived: i64) -> Result<()> {
        delegate!(self, initialize_media, archived)
    }
    pub(crate) fn media_usage(&self) -> Result<i64> {
        delegate!(self, media_usage)
    }
    pub(crate) fn reserve_media(&self, hash: &str, bytes: i64) -> Result<()> {
        delegate!(self, reserve_media, hash, bytes)
    }
    pub(crate) fn finish_replay(&self, archived: Option<i64>) -> Result<()> {
        delegate!(self, finish_replay, archived)
    }
    pub fn document(&self, id: &str) -> Result<mdt_core::Document> {
        delegate!(self, document, id)
    }
    pub fn media(&self, hash: &str) -> Result<mdt_core::Attachment> {
        delegate!(self, media, hash)
    }
    pub(crate) fn media_exact(
        &self,
        hash: &str,
        size: u64,
        mime: &str,
    ) -> Result<mdt_core::Attachment> {
        delegate!(self, media_exact, hash, size, mime)
    }
    pub fn search(&self, query: mdt_core::catalog::Query) -> Result<crate::protocol::SearchPage> {
        delegate!(self, search, query)
    }
}
