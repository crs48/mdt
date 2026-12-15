use anyhow::Result;
use mdt_social::credentials::open_profile;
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
    /// Submit one approved public post to one witness and authorize caching on content trackers.
    ///
    /// No attachment files are uploaded. Submission alone establishes no quorum or witness time.
    Publish {
        origin: String,
        community: String,
        id: String,
    },
}

impl Command {
    pub async fn run(self, root: &Path) -> Result<()> {
        match self {
            Self::Discover { origin } => super::data(communities::discover(&origin).await?),
            Self::List => super::data(communities::list(&open_profile(root)?)?),
            Self::Subscribe {
                origin,
                community,
                key,
            } => super::data(
                communities::subscribe(&open_profile(root)?, &origin, &community, &key).await?,
            ),
            Self::Unsubscribe { origin, community } => super::data(
                serde_json::json!({"removed": communities::unsubscribe(&open_profile(root)?, &origin, &community)?}),
            ),
            Self::Publish {
                origin,
                community,
                id,
            } => {
                let result =
                    communities::publish(&open_profile(root)?, &origin, &community, &id).await?;
                eprintln!(
                    "Submitted to one witness. No quorum or witness time established. No attachment files uploaded."
                );
                if let Some(error) = result.error {
                    anyhow::bail!("Witness accepted post {}. {}", result.post_id, error);
                }
                super::data(result)
            }
            Self::Refresh { origin, community } => {
                super::data(communities::refresh(&open_profile(root)?, &origin, &community).await?)
            }
        }
    }
}
