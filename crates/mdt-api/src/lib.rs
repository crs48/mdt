//! Authenticated, loopback-only agent bridge. No HTTP or browser-accessible endpoint.
use anyhow::{Context, Result, ensure};
use mdt_core::{
    Store,
    catalog::{Catalog, Query},
};
use mdt_net::Node;
use mdt_social::Social;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Mutex, Semaphore},
    task::{JoinHandle, JoinSet},
};

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Status,
    Outbox,
    Deliver {
        id: String,
        platform: String,
        #[serde(default)]
        retry_uncertain: bool,
    },
    ContactsStatus,
    ImportContacts {
        vcard: String,
    },
    ImportConnections {
        platform: String,
        #[serde(default)]
        restart: bool,
    },
    /// Signed public post. Publishing makes it available to peers; it is not a delivery receipt.
    Post {
        body: String,
        #[serde(default)]
        reply_to: Option<String>,
        #[serde(default)]
        attachments: Vec<PathBuf>,
        #[serde(default)]
        idempotency_key: Option<String>,
        #[serde(default = "yes")]
        resolve_mentions: bool,
        #[serde(default)]
        destinations: Vec<String>,
    },
    Share {
        id: String,
    },
    Follow {
        author: String,
        name: String,
        enabled: bool,
    },
    Ticket,
    Sync {
        ticket: String,
    },
}
fn yes() -> bool {
    true
}

pub fn schema() -> Value {
    json!({"schema_version":1,"request":schemars::schema_for!(Request),"limits":{"body_bytes":16384,"attachments":8,"attachment_bytes":52428800,"idempotency_key_bytes":128},"response":{"schema_version":1,"ok":true,"data":{}},"error":{"schema_version":1,"ok":false,"error":{"code":"operation_failed","message":"Description","retryable":false}},"network":"Posts become available locally. Run serve, or leave the desktop app open, for peers to download them. sync pulls a peer's public posts and media; it does not push or search a global index."})
}
pub fn success(data: Value) -> Value {
    json!({"schema_version":1,"ok":true,"data":data})
}
pub fn failure(code: &str, message: &str, retryable: bool) -> Value {
    json!({"schema_version":1,"ok":false,"error":{"code":code,"message":message,"retryable":retryable}})
}
pub fn error(error: &anyhow::Error) -> Value {
    let message = format!("{error:#}");
    let (code, retryable) = if message.contains("Idempotency key already") {
        ("idempotency_conflict", false)
    } else if message.contains("already open") {
        ("profile_busy", true)
    } else if message.contains("not found") || message.contains("Unknown post") {
        ("not_found", false)
    } else if message.contains("timed out") {
        ("timeout", true)
    } else {
        ("operation_failed", false)
    };
    failure(code, &message, retryable)
}

pub struct Host {
    pub store: Arc<Store>,
    pub social: Arc<Social>,
    pub node: Mutex<Option<Arc<Node>>>,
    local_only: bool,
}
pub struct PublishInput {
    pub body: String,
    pub reply_to: Option<String>,
    pub attachments: Vec<mdt_core::Attachment>,
    pub idempotency_key: Option<String>,
    pub resolve_mentions: bool,
    pub destinations: Vec<String>,
}
impl Host {
    pub fn new(store: Arc<Store>, social: Arc<Social>, local_only: bool) -> Self {
        Self {
            store,
            social,
            node: Mutex::new(None),
            local_only,
        }
    }
    pub async fn node(&self) -> Result<Arc<Node>> {
        let mut node = self.node.lock().await;
        if let Some(node) = node.as_ref() {
            return Ok(node.clone());
        }
        let started = Arc::new(Node::start(self.store.clone(), self.local_only).await?);
        *node = Some(started.clone());
        Ok(started)
    }
    pub async fn call(&self, request: Request) -> Result<Value> {
        match request {
            Request::Outbox => Ok(serde_json::to_value(self.store.social_outbox()?)?),
            Request::Deliver {
                id,
                platform,
                retry_uncertain,
            } => Ok(serde_json::to_value(
                self.social.deliver(&id, &platform, retry_uncertain).await?,
            )?),
            Request::ContactsStatus => Ok(serde_json::to_value(
                mdt_social::contacts::Contacts::open(self.store.root())?.summary()?,
            )?),
            Request::ImportContacts { vcard } => {
                let root = self.store.root().to_path_buf();
                tokio::task::spawn_blocking(move || {
                    Ok(serde_json::to_value(
                        mdt_social::contacts::Contacts::open(&root)?.import(&vcard)?,
                    )?)
                })
                .await?
            }
            Request::ImportConnections { platform, restart } => Ok(serde_json::to_value(
                self.social.import_connections(&platform, restart).await?,
            )?),
            Request::Status => Ok(
                json!({"author":self.store.identity().public_key(),"name":self.store.name()?,"profile":self.store.root(),"library":Catalog::open(self.store.root())?.stats(false)?,"scope":"public posts stored on this device","local_only":self.local_only}),
            ),
            Request::Post {
                body,
                reply_to,
                attachments,
                idempotency_key,
                resolve_mentions,
                destinations,
            } => {
                ensure!(
                    body.len() <= mdt_core::document::MAX_BODY,
                    "Post exceeds 16 KiB"
                );
                ensure!(attachments.len() <= 8, "At most eight attachments per post");
                ensure!(
                    attachments.iter().all(|p| p.is_absolute()),
                    "Attachment paths must be absolute"
                );
                let store = self.store.clone();
                let media = tokio::task::spawn_blocking(move || {
                    attachments
                        .iter()
                        .map(|p| store.blobs().import(p))
                        .collect::<Result<Vec<_>>>()
                })
                .await??;
                let mut result = self
                    .publish(PublishInput {
                        body,
                        reply_to,
                        attachments: media,
                        idempotency_key,
                        resolve_mentions,
                        destinations,
                    })
                    .await?;
                let id = result["post"]["id"].as_str().unwrap().to_owned();
                result["deliveries"] = self.deliver_queued(&id).await?;
                Ok(result)
            }
            Request::Share { id } => {
                self.store.make_public(&id)?;
                Ok(json!({"id":id,"availability":"public_local","delivered":false}))
            }
            Request::Follow {
                author,
                name,
                enabled,
            } => {
                self.store.follow(&author, &name, enabled)?;
                Ok(json!({"author":author,"following":enabled}))
            }
            Request::Ticket => {
                let node = self.node().await?;
                let ticket = if self.local_only {
                    node.ticket()?
                } else {
                    node.ready_ticket().await?
                };
                Ok(json!({"ticket":ticket,"local_only":self.local_only}))
            }
            Request::Sync { ticket } => Ok(serde_json::to_value(
                self.node().await?.sync(&ticket).await?,
            )?),
        }
    }

    pub async fn publish(&self, input: PublishInput) -> Result<Value> {
        let PublishInput {
            body,
            reply_to,
            attachments,
            idempotency_key,
            resolve_mentions,
            destinations,
        } = input;
        let fingerprint = hex::encode(Sha256::digest(serde_json::to_vec(
            &json!({"body":body,"reply_to":reply_to,"attachments":attachments,"resolve_mentions":resolve_mentions,"destinations":destinations}),
        )?));
        if let Some(key) = &idempotency_key
            && let Some(post) = self.store.published_request(key, &fingerprint)?
        {
            return Ok(
                json!({"post":post,"replayed":true,"unresolved_mentions":[],"availability":"public_local","delivered":false}),
            );
        }
        let (body, unresolved) = if resolve_mentions {
            let resolved = self.social.http.mentions(&body).await?;
            (resolved.body, resolved.unresolved)
        } else {
            (body, vec![])
        };
        let plans = self
            .social
            .destinations(&body, &attachments, &destinations)?;
        let store = self.store.clone();
        let post = tokio::task::spawn_blocking(move || {
            store.publish_once_to(
                body,
                reply_to,
                attachments,
                idempotency_key
                    .as_deref()
                    .map(|key| (key, fingerprint.as_str())),
                &plans,
            )
        })
        .await??;
        Ok(
            json!({"post":post,"replayed":false,"unresolved_mentions":unresolved,"availability":"public_local","delivered":false}),
        )
    }

    pub async fn deliver_queued(&self, id: &str) -> Result<Value> {
        for delivery in self
            .store
            .social_post_outbox(id)?
            .into_iter()
            .filter(|d| d.post_id == id && d.status == "queued")
        {
            // Publication has already committed. A provider failure cannot undo it.
            if let Err(error) = self.social.deliver(id, &delivery.platform, false).await {
                self.store.delivery_state(
                    id,
                    &delivery.platform,
                    "failed",
                    Some(&error.to_string()),
                    None,
                )?;
            }
        }
        Ok(serde_json::to_value(
            self.store
                .social_post_outbox(id)?
                .into_iter()
                .filter(|d| d.post_id == id)
                .collect::<Vec<_>>(),
        )?)
    }
}

const MAX_FRAME: usize = 1024 * 1024;
#[derive(Serialize, Deserialize)]
struct Endpoint {
    address: SocketAddr,
    token: String,
}
#[derive(Serialize, Deserialize)]
struct Frame {
    token: String,
    request: Request,
}
pub struct Server {
    task: JoinHandle<()>,
    path: PathBuf,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.path);
    }
}

async fn read_frame(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let size = stream.read_u32().await? as usize;
    ensure!(size <= MAX_FRAME, "Agent request exceeds 1 MiB");
    let mut bytes = vec![0; size];
    stream.read_exact(&mut bytes).await?;
    Ok(bytes)
}
async fn write_frame(stream: &mut TcpStream, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(bytes.len() <= MAX_FRAME, "Agent response exceeds 1 MiB");
    stream.write_u32(bytes.len() as u32).await?;
    stream.write_all(&bytes).await?;
    stream.flush().await?;
    Ok(())
}
pub async fn listen(host: Arc<Host>) -> Result<Server> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let token = hex::encode(rand::random::<[u8; 32]>());
    let endpoint = Endpoint {
        address: listener.local_addr()?,
        token: token.clone(),
    };
    let path = host.store.root().join("agent-endpoint.json");
    let mut file = tempfile::NamedTempFile::new_in(host.store.root())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(&serde_json::to_vec(&endpoint)?)?;
    file.as_file().sync_all()?;
    file.persist(&path)?;
    let task = tokio::spawn(async move {
        let permits = Arc::new(Semaphore::new(8));
        let mut jobs = JoinSet::new();
        loop {
            tokio::select! {
                incoming=listener.accept()=>{
                    let Ok((mut stream,_))=incoming else{break};let Ok(permit)=permits.clone().try_acquire_owned() else{continue};
                    let host=host.clone();let token=token.clone();
                    jobs.spawn(async move {
                        let _permit=permit;
                        let work=async {
                            let raw=tokio::time::timeout(Duration::from_secs(5),read_frame(&mut stream)).await??;
                            let frame:Frame=serde_json::from_slice(&raw)?;
                            // Constant-work digest comparison; capability never appears in diagnostics.
                            let a=Sha256::digest(frame.token.as_bytes());let b=Sha256::digest(token.as_bytes());
                            ensure!(a.iter().zip(b).fold(0u8,|difference,(a,b)|difference|(a^b))==0,"Unauthorized local agent");
                            let response=match host.call(frame.request).await {Ok(value)=>success(value),Err(e)=>error(&e)};
                            write_frame(&mut stream,&response).await
                        };
                        let _=tokio::time::timeout(Duration::from_secs(300),work).await;
                    });
                },
                _=jobs.join_next(),if !jobs.is_empty()=>{},
            }
        }
    });
    Ok(Server { task, path })
}

/// None means there is no reachable app/daemon. Once connected, never silently retry writes.
pub async fn remote(root: &Path, request: &Request) -> Result<Option<Value>> {
    let path = root.join("agent-endpoint.json");
    if !path.exists() {
        return Ok(None);
    }
    ensure!(
        std::fs::metadata(&path)?.len() <= 4096,
        "Invalid local agent endpoint"
    );
    let endpoint: Endpoint = serde_json::from_slice(&std::fs::read(&path)?)?;
    ensure!(
        endpoint.address.ip().is_loopback(),
        "Agent endpoint must be loopback"
    );
    let mut stream =
        match tokio::time::timeout(Duration::from_secs(2), TcpStream::connect(endpoint.address))
            .await
        {
            Ok(Ok(stream)) => stream,
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => return Ok(None),
            Ok(Err(e)) => return Err(e.into()),
            Err(e) => return Err(e).context("Local agent connection timed out"),
        };
    let result = async {
        write_frame(
            &mut stream,
            &json!({"token":endpoint.token,"request":request}),
        )
        .await?;
        Ok(serde_json::from_slice(&read_frame(&mut stream).await?)?)
    };
    tokio::time::timeout(Duration::from_secs(305), result)
        .await
        .context("Local agent request timed out; retry posts with the same idempotency key")?
        .map(Some)
}

pub fn query(root: &Path, query: Query, include_private: bool) -> Result<Value> {
    Ok(serde_json::to_value(
        Catalog::open(root)?.search(query, include_private)?,
    )?)
}
