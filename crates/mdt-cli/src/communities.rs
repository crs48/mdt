use anyhow::Result;
use mdt_core::Store;
use mdt_tracker::communities;
use std::path::Path;

#[derive(clap::Subcommand)]
pub enum Command {
    /// List public directory hints without following or trusting any of them.
    Discover { origin: String },
    /// Pin a witness after independently checking its full public key.
    Subscribe {
        origin: String,
        community: String,
        #[arg(long)]
        key: String,
    },
    /// Show subscriptions saved in the local profile.
    List,
    /// Remove the local pin without contacting the tracker.
    Unsubscribe { origin: String, community: String },
    /// Check the pin and preview recent verified public posts without importing.
    Refresh { origin: String, community: String },
}

impl Command {
    pub async fn run(self, root: &Path) -> Result<()> {
        match self {
            Self::Discover { origin } => super::data(communities::discover(&origin).await?),
            Self::List => super::data(communities::list(&Store::open(root)?)?),
            Self::Subscribe {
                origin,
                community,
                key,
            } => super::data(
                communities::subscribe(&Store::open(root)?, &origin, &community, &key).await?,
            ),
            Self::Unsubscribe { origin, community } => super::data(
                serde_json::json!({"removed": communities::unsubscribe(&Store::open(root)?, &origin, &community)?}),
            ),
            Self::Refresh { origin, community } => {
                super::data(communities::refresh(&Store::open(root)?, &origin, &community).await?)
            }
        }
    }
}
