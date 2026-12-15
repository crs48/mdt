use super::Host;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Link {
        intro: String,
    },
    Search {
        handle: String,
    },
    Connections {
        inbox: bool,
        offset: usize,
    },
    Publish {
        target: Option<String>,
        intro: String,
    },
    Compose,
    Withdraw {
        id: Option<String>,
    },
    Mine {
        answer: Option<String>,
    },
    Inbox {
        enabled: Option<bool>,
    },
    Review {
        link: String,
        approve: bool,
    },
}
impl Host {
    pub(crate) async fn invite_request(&self, action: Action) -> Result<Value> {
        let social = &self.social;
        match action {
            Action::Link { intro } => {
                let social = social.clone();
                tokio::task::spawn_blocking(move || social.private_request(&intro)).await?
            }
            Action::Search { handle } => social.find_sponsor(&handle).await,
            Action::Connections { inbox, offset } => {
                social.request_connections(inbox, offset).await
            }
            Action::Publish { target, intro } => social.post_request(target, &intro).await,
            Action::Compose => social.compose_request().await,
            Action::Withdraw { id } => social.withdraw_request(id.as_deref()).await,
            Action::Mine { answer } => social.my_requests(answer.as_deref()).await,
            Action::Inbox { enabled } => social.request_inbox(enabled).await,
            Action::Review { link, approve } => social.review_request(&link, approve).await,
        }
    }
}
