use crate::config::{Backend, Scenario};
use anyhow::Result;
use mdt_core::Store;
use mdt_net::{
    Node,
    seeding::{Config, Mode, Network},
    selection::Fetch,
};
use std::{future::Future, path::Path, sync::Arc};

pub struct NetworkLab {
    #[cfg(all(target_os = "linux", feature = "netem"))]
    lab: Option<patchbay::Lab>,
    #[cfg(all(target_os = "linux", feature = "netem"))]
    router: Option<patchbay::Router>,
    config: Scenario,
}

#[derive(Clone)]
pub struct Peer {
    pub store: Arc<Store>,
    pub node: Arc<Node>,
    #[cfg(all(target_os = "linux", feature = "netem"))]
    device: Option<patchbay::Device>,
}

impl NetworkLab {
    pub async fn new(config: &Scenario) -> Result<Self> {
        #[cfg(all(target_os = "linux", feature = "netem"))]
        {
            let lab = if config.backend == Backend::Netem {
                Some(patchbay::Lab::new().await?)
            } else {
                None
            };
            let router = match &lab {
                Some(lab) => Some(
                    lab.add_router("mdt-lab")
                        .preset(patchbay::RouterPreset::PublicV4)
                        .build()
                        .await?,
                ),
                None => None,
            };
            Ok(Self {
                lab,
                router,
                config: config.clone(),
            })
        }
        #[cfg(not(all(target_os = "linux", feature = "netem")))]
        {
            if config.backend == Backend::Netem {
                anyhow::bail!("netem requires the Linux lab image (scripts/lab.py netem)");
            }
            Ok(Self {
                config: config.clone(),
            })
        }
    }

    pub async fn peer(&self, name: &str, path: &Path, provider: bool) -> Result<Peer> {
        let root = path.to_owned();
        let store = tokio::task::spawn_blocking(move || {
            let store = Arc::new(Store::open(&root)?);
            if provider {
                store.set_setting(
                    "seeding_config",
                    &serde_json::to_string(&Config {
                        mode: Mode::Full,
                        network: Network::Unmetered,
                    })?,
                )?;
            }
            Ok::<_, anyhow::Error>(store)
        })
        .await??;
        #[cfg(all(target_os = "linux", feature = "netem"))]
        if let Some(lab) = &self.lab {
            let condition = patchbay::LinkCondition::new()
                .latency_ms(self.config.delay_ms)
                .loss_pct(self.config.loss_percent as f32)
                .rate_kbit(self.config.rate_kbit);
            let device = lab
                .add_device(name)
                .iface(
                    "eth0",
                    patchbay::IfaceConfig::routed(self.router.as_ref().unwrap().id())
                        .condition(condition, patchbay::LinkDirection::Both),
                )
                .build()
                .await?;
            let root = store.clone();
            let ip = device
                .ip()
                .ok_or_else(|| anyhow::anyhow!("Lab device has no IPv4"))?;
            let node = device
                .spawn(move |_| async move {
                    Node::start_isolated(root, (ip, 0).into())
                        .await
                        .map(Arc::new)
                })?
                .await??;
            return Ok(Peer {
                store,
                node,
                device: Some(device),
            });
        }
        let _ = (&self.config, name);
        let node = Arc::new(Node::start(store.clone(), true).await?);
        Ok(Peer {
            store,
            node,
            #[cfg(all(target_os = "linux", feature = "netem"))]
            device: None,
        })
    }
}

impl Peer {
    // All network futures run in their device namespace, including late socket creation.
    async fn execute<T, F, Fut>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(Arc<Node>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T>> + Send + 'static,
    {
        let node = self.node.clone();
        #[cfg(all(target_os = "linux", feature = "netem"))]
        if let Some(device) = &self.device {
            return device.spawn(move |_| f(node))?.await?;
        }
        f(node).await
    }
    pub async fn fetch(&self, tickets: Vec<String>, id: String, seconds: u64) -> Result<Fetch> {
        self.execute(move |node| async move {
            tokio::time::timeout(
                std::time::Duration::from_secs(seconds),
                node.fetch_from(&tickets, &id),
            )
            .await
            .map_err(|_| anyhow::anyhow!("Request deadline exceeded"))?
        })
        .await
    }
    pub async fn sync(&self, ticket: String) -> Result<()> {
        self.execute(move |node| async move {
            let result = node.sync(&ticket).await?;
            anyhow::ensure!(
                result.caught_up && result.media_pending == 0,
                "Incomplete recovery sync"
            );
            Ok(())
        })
        .await
    }
    pub async fn offline(&self, offline: bool) -> Result<()> {
        #[cfg(all(target_os = "linux", feature = "netem"))]
        if let Some(device) = &self.device {
            let interface = device
                .iface("eth0")
                .ok_or_else(|| anyhow::anyhow!("Missing test interface"))?;
            if offline {
                interface.link_down().await?;
            } else {
                interface.link_up().await?;
            }
            return Ok(());
        }
        self.node
            .configure_seeding(Config {
                mode: if offline { Mode::Off } else { Mode::Full },
                network: Network::Unmetered,
            })
            .await
            .map(|_| ())
    }
    pub async fn close(&self) -> Result<()> {
        self.execute(|node| async move {
            node.close().await;
            Ok(())
        })
        .await
    }
}
