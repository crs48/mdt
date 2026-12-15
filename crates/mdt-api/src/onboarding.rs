//! Durable first-run setup. Imports never make source content public.
use crate::Host;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Bluesky,
    X,
    Substack,
}
impl Provider {
    fn key(self) -> &'static str {
        match self {
            Self::Bluesky => "bluesky",
            Self::X => "x",
            Self::Substack => "substack",
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Setup {
    completed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    provider: Option<Provider>,
    imports: ImportState,
    connections_done: bool,
    detail: String,
}
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ImportState {
    #[default]
    NotRequested,
    Queued,
    Running,
    Complete,
    NeedsAttention,
}

impl Host {
    fn setup(&self) -> Result<Setup> {
        mdt_core::settings::load(self.store.root(), "onboarding", Setup::default)
    }
    fn save_setup(&self, state: &Setup) -> Result<()> {
        mdt_core::settings::save(self.store.root(), "onboarding", state)
    }
    pub(crate) async fn onboarding_status(&self) -> Result<Value> {
        let _guard = self.onboarding.lock().await;
        Ok(json!({
            "setup": self.setup()?,
            "community": self.store.community_status()?,
            "social": self.social.snapshot()?,
            "network": self.discovery.snapshot()?,
            "name": self.store.name()?,
        }))
    }
    pub(crate) async fn onboarding_complete(
        &self,
        provider: Option<Provider>,
        join_network: bool,
        import_history: bool,
    ) -> Result<Value> {
        {
            let _guard = self.onboarding.lock().await;
            let previous = self.setup()?;
            // A repeated completion must not restart imports or reset user settings.
            if !previous.completed || (previous.provider.is_none() && provider.is_some()) {
                let settings = self.social.snapshot()?.settings;
                let name = match provider {
                    Some(Provider::Substack) => {
                        settings
                            .substack
                            .context("Connect a Substack publication first")?
                            .title
                    }
                    Some(provider) => settings
                        .accounts
                        .get(provider.key())
                        .context("Sign in before completing setup")?
                        .handle
                        .clone(),
                    None => {
                        ensure!(
                            !join_network && !import_history,
                            "Choose an account before joining"
                        );
                        self.store.name()?
                    }
                };
                if self.store.name()? == "Anonymous" {
                    // Display names are labels; only verified Bluesky DIDs are identity claims.
                    let mut name = name
                        .replace('\0', "")
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    while name.len() > 80 {
                        name.pop();
                    }
                    self.store
                        .set_setting("name", if name.is_empty() { "MDT user" } else { &name })?;
                }
                let mut config = self.discovery.config()?;
                config.enabled = join_network;
                self.discovery.configure(config)?;
                if join_network {
                    self.discovery.retry_identity()?;
                }
                self.save_setup(&Setup {
                    completed: true,
                    provider,
                    imports: if import_history {
                        ImportState::Queued
                    } else {
                        ImportState::NotRequested
                    },
                    connections_done: false,
                    detail: if import_history {
                        "Your history will import in the background."
                    } else {
                        ""
                    }
                    .into(),
                })?;
                self.network_wake.notify_one();
                self.import_wake.notify_one();
            }
        }
        self.onboarding_status().await
    }
    pub(crate) async fn onboarding_retry(&self) -> Result<Value> {
        {
            let _guard = self.onboarding.lock().await;
            let mut setup = self.setup()?;
            if setup.imports == ImportState::NeedsAttention {
                setup.imports = ImportState::Queued;
                setup.detail = "Retrying your import…".into();
                self.save_setup(&setup)?;
            }
            self.discovery.retry_identity()?;
            self.import_wake.notify_one();
            self.network_wake.notify_one();
        }
        self.onboarding_status().await
    }
    /// One worker owns this method; persisted running jobs resume after a restart.
    pub(crate) async fn onboarding_import(&self) -> Result<()> {
        if self.device.mobile && !self.device.current().is_some_and(|state| state.foreground) {
            return Ok(());
        }
        let (provider, connections_done) = {
            let _guard = self.onboarding.lock().await;
            let mut setup = self.setup()?;
            if !matches!(setup.imports, ImportState::Queued | ImportState::Running)
                || self.social.snapshot()?.busy
            {
                return Ok(());
            }
            let provider = setup.provider.context("Import provider is missing")?;
            setup.imports = ImportState::Running;
            self.save_setup(&setup)?;
            (provider, setup.connections_done)
        };
        // Find friends first; a large media history must not delay discovery.
        let result: Result<()> = async {
            let mut warnings = Vec::new();
            if !connections_done && !matches!(provider, Provider::Substack) {
                let graph: Result<()> = async {
                    let jobs = self
                        .social
                        .import_connections(provider.key(), false)
                        .await?;
                    ensure!(
                        jobs.iter().all(|job| job.status == "complete"),
                        "Connection import paused; retry to continue"
                    );
                    let _guard = self.onboarding.lock().await;
                    let mut setup = self.setup()?;
                    setup.connections_done = true;
                    self.save_setup(&setup)
                }
                .await;
                if let Err(error) = graph {
                    // Cancellation must also stop the following history job.
                    ensure!(!error.to_string().contains("paused"), "{error:#}");
                    warnings.push(format!("Connections: {error:#}"));
                }
            }
            let history = match provider {
                Provider::Substack => self.social.import_substack(None, None).await,
                provider => self.social.import_history(provider.key(), false).await,
            };
            match history {
                Ok(progress) if progress.status == "complete" && progress.failed == 0 => {}
                Ok(progress) => warnings.push(progress.detail),
                Err(error) => warnings.push(format!("History: {error:#}")),
            }
            ensure!(warnings.is_empty(), "{}", warnings.join(" · "));
            Ok(())
        }
        .await;
        let _guard = self.onboarding.lock().await;
        let mut setup = self.setup()?;
        setup.imports = if result.is_ok() {
            ImportState::Complete
        } else {
            ImportState::NeedsAttention
        };
        setup.detail = match result {
            Ok(()) => {
                "Your history is in Library. Only posts you choose to share are public.".into()
            }
            Err(error) => format!("Import needs attention: {error:#}"),
        };
        self.save_setup(&setup)?;
        self.network_wake.notify_one();
        Ok(())
    }
}
