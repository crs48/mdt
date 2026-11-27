use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand, ValueEnum};
use mdt_api::{Host, Request};
use mdt_core::{
    Document, Store,
    catalog::{Catalog, Query},
};
use mdt_social::Social;
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

fn read_input(path: &Path, limit: usize) -> Result<String> {
    let mut text = String::new();
    if path == Path::new("-") {
        std::io::stdin()
            .take((limit + 1) as u64)
            .read_to_string(&mut text)?;
    } else {
        std::fs::File::open(path)?
            .take((limit + 1) as u64)
            .read_to_string(&mut text)?;
    }
    ensure!(text.len() <= limit, "Input exceeds size limit");
    Ok(text)
}
fn emit(value: &Value) {
    println!("{value}");
}
fn data(value: impl serde::Serialize) -> Result<()> {
    emit(&mdt_api::success(serde_json::to_value(value)?));
    Ok(())
}

#[derive(Parser)]
#[command(
    version,
    about = "MDT — signed Markdown, shared peer to peer",
    long_about = "MDT — signed Markdown, shared peer to peer.\n\nCommands return one versioned JSON result on stdout; progress goes to stderr.\nExit codes: 0 success, 1 operation failed, 2 invalid arguments.\nUse schema for the machine-readable local API, rpc - for JSON stdin, and mcp for AI tools.\nQueries include public local and replicated posts. Use --include-private for local imports."
)]
struct Cli {
    #[arg(long, global = true)]
    profile: Option<PathBuf>,
    /// Explicit JSON mode (all commands already default to JSON).
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Describe the machine-readable API without opening a profile.
    Schema,
    /// Execute a typed API request from a JSON file, or - for stdin.
    Rpc { file: PathBuf },
    /// Scoped read-only tools for external AI clients. Stdout is MCP JSON-RPC.
    Mcp {
        #[arg(long)]
        include_private: bool,
    },
    /// Inspect the current identity and public library.
    Status,
    /// Inspect tracker state, discovered accounts, and new-connection notices.
    NetworkStatus,
    /// Search signed public posts indexed by the configured tracker.
    NetworkQuery {
        #[arg(default_value = "")]
        text: String,
        #[arg(long)]
        author: Option<String>,
        #[arg(long)]
        cursor: Option<String>,
        #[arg(long,default_value_t=20,value_parser=clap::value_parser!(u16).range(1..=50))]
        limit: u16,
    },
    /// Download and verify one public post and its media, trying peers before the cache.
    Fetch { id: String },
    /// Configure the public tracker and opt into discovery.
    Tracker {
        url: String,
        #[arg(long)]
        disable: bool,
        #[arg(long)]
        no_cache: bool,
        #[arg(long)]
        no_sync: bool,
    },
    /// Announce public posts, discover imported connections, and sync a bounded batch.
    Discover,
    /// Look up a canonical Bluesky identity, X numeric ID, or X alias.
    Lookup {
        #[arg(value_parser=["bluesky","x","x_alias"])]
        platform: String,
        account: String,
    },
    /// Inspect durable provider delivery results and retry requirements.
    Outbox,
    /// Retry a queued or failed crosspost. Completed deliveries are idempotent.
    Deliver {
        id: String,
        #[arg(value_enum)]
        provider: Provider,
        /// Only use after checking that an uncertain X send did not publish.
        #[arg(long)]
        retry_uncertain: bool,
    },
    /// Search local/replicated posts using literal text, with cursor pagination.
    #[command(alias = "search", alias = "feed")]
    Query {
        #[arg(default_value = "")]
        text: String,
        #[arg(long)]
        author: Option<String>,
        #[arg(long,default_value_t=20,value_parser=clap::value_parser!(u16).range(1..=50))]
        limit: u16,
        /// The JSON next cursor from the previous result.
        #[arg(long)]
        cursor: Option<String>,
        #[arg(long)]
        include_private: bool,
    },
    /// Read a complete post by ID, including signature and media manifest.
    Read {
        id: String,
        #[arg(long)]
        include_private: bool,
    },
    /// Browser sign-in followed by automatic history import.
    Login {
        #[arg(value_enum)]
        provider: Provider,
        #[arg(long)]
        handle: Option<String>,
        #[arg(long)]
        client_id: Option<String>,
        #[arg(long)]
        no_import: bool,
    },
    /// Resume importing provider history.
    ImportHistory {
        #[arg(value_enum)]
        provider: Provider,
        #[arg(long)]
        restart: bool,
    },
    /// Import an X archive ZIP and its media.
    ImportXArchive { file: PathBuf },
    /// Inspect connected provider accounts and import progress.
    Accounts,
    /// Import a UTF-8 vCard export into the private local address book (up to 512 KiB through CLI).
    ImportContacts { file: PathBuf },
    /// Count local contacts without printing private identifiers.
    ContactsStatus,
    /// Import followers and following, resuming incomplete pages.
    ImportConnections {
        #[arg(value_enum)]
        provider: Provider,
        #[arg(long)]
        restart: bool,
    },
    /// Query locally imported relationships by stable provider account ID.
    Connections {
        #[arg(value_enum)]
        provider: Provider,
        #[arg(long)]
        account: String,
        #[arg(long)]
        cursor: Option<String>,
        #[arg(long,default_value_t=50,value_parser=clap::value_parser!(u16).range(1..=100))]
        limit: u16,
    },
    /// Compute a deterministic legacy X handle lookup key.
    XAlias { username: String },
    /// Resolve an imported X reference against verified local account links.
    ResolveAlias { url: String },
    /// Disconnect a provider and remove saved credentials.
    Logout {
        #[arg(value_enum)]
        provider: Provider,
    },
    /// Verify a full Bluesky handle and return its DID.
    Resolve { handle: String },
    /// Create a local signing identity and set its display name.
    Init {
        #[arg(long)]
        name: String,
    },
    /// Publish Markdown from a file or - for stdin. Retry with the same idempotency key.
    Post {
        #[arg(default_value = "-", conflicts_with = "stdin")]
        file: PathBuf,
        #[arg(long)]
        stdin: bool,
        #[arg(long)]
        reply_to: Option<String>,
        #[arg(long = "attach")]
        attachments: Vec<PathBuf>,
        #[arg(long)]
        idempotency_key: Option<String>,
        /// Keep all handles literal, avoiding identity-network lookups.
        #[arg(long)]
        literal: bool,
        /// Also publish to connected accounts. Repeat for both platforms.
        #[arg(long = "to", value_enum)]
        destinations: Vec<Provider>,
    },
    /// Make one of your local imported posts available to peers.
    Share { id: String },
    /// Follow or unfollow an MDT signing key.
    Follow {
        author: String,
        #[arg(long, default_value = "")]
        name: String,
        #[arg(long)]
        unfollow: bool,
    },
    /// Verify a signed document without opening a profile.
    Verify { file: PathBuf },
    /// Export signed Markdown and an adjacent media directory.
    Export { id: String, file: PathBuf },
    /// Verify and import signed Markdown and adjacent media locally.
    Import { file: PathBuf },
    /// Keep a peer and local agent API running. Emits one ready JSON record.
    Serve {
        #[arg(long)]
        local_only: bool,
    },
    /// Return the ticket of an already running app or daemon.
    Ticket,
    /// Pull public posts and media from a peer; inspect caught_up and media_pending.
    Sync {
        ticket: String,
        #[arg(long)]
        local_only: bool,
    },
}
#[derive(Clone, Copy, ValueEnum)]
enum Provider {
    Bluesky,
    X,
}
impl Provider {
    fn key(self) -> &'static str {
        match self {
            Self::Bluesky => "bluesky",
            Self::X => "x",
        }
    }
}
fn host(root: &Path, local_only: bool) -> Result<Arc<Host>> {
    let store = Arc::new(Store::open(root)?);
    let social = Arc::new(Social::open(
        store.clone(),
        Arc::new(|progress| {
            if let Ok(raw) = serde_json::to_string(progress) {
                eprintln!("{raw}");
            }
        }),
    )?);
    Ok(Arc::new(Host::new(store, social, local_only)?))
}
async fn request(
    root: &Path,
    request: Request,
    local_only: bool,
    requires_running: bool,
) -> Result<()> {
    if let Some(response) = mdt_api::remote(root, &request).await? {
        let ok = response["ok"] == true;
        emit(&response);
        if !ok {
            std::process::exit(1);
        }
        return Ok(());
    }
    ensure!(
        !requires_running,
        "Start mdt serve or open the desktop app first"
    );
    let host = host(root, local_only)?;
    let response = host.call(request).await?;
    if let Some(node) = host.node.lock().await.as_ref() {
        node.close().await;
    }
    data(response)
}
#[tokio::main]
async fn main() {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            if matches!(
                error.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) {
                print!("{error}");
                return;
            }
            emit(&mdt_api::failure(
                "invalid_arguments",
                &error.to_string(),
                false,
            ));
            std::process::exit(2);
        }
    };
    let mcp = matches!(cli.command, Command::Mcp { .. });
    if let Err(error) = run(cli).await {
        if mcp {
            eprintln!("{error:#}");
            std::process::exit(1);
        }
        emit(&mdt_api::error(&error));
        std::process::exit(1);
    }
}
async fn run(cli: Cli) -> Result<()> {
    match &cli.command {
        Command::Schema => return data(mdt_api::schema()),
        Command::Resolve { handle } => {
            return data(
                mdt_social::http::SafeHttp::new()?
                    .bluesky_identity(handle)
                    .await?,
            );
        }
        Command::XAlias { username } => {
            return data(
                json!({"hash":mdt_social::aliases::x_hash(username)?,"url":mdt_social::aliases::reference(username,None)?}),
            );
        }
        Command::Verify { file } => {
            let post = Document::from_markdown(&read_input(file, mdt_core::document::MAX_FILE)?)?;
            return data(
                json!({"id":post.id,"author":post.metadata.author,"signature_verified":true}),
            );
        }
        _ => {}
    }
    let root = cli
        .profile
        .or_else(|| dirs::data_local_dir().map(|p| p.join("com.mdt.app")))
        .context("No data directory; pass --profile")?;
    match cli.command {
        Command::Mcp { include_private } => return mdt_vibe::mcp::serve(&root, include_private),
        Command::Query {
            text,
            author,
            limit,
            cursor,
            include_private,
        } => {
            return data(Catalog::open(&root)?.search(
                Query {
                    text,
                    author,
                    limit: Some(limit as usize),
                    cursor: cursor.map(|s| serde_json::from_str(&s)).transpose()?,
                },
                include_private,
            )?);
        }
        Command::Read {
            id,
            include_private,
        } => {
            return data(
                Catalog::open(&root)?
                    .document(&id, include_private)?
                    .context("Post not found in selected scope")?,
            );
        }
        Command::Rpc { file } => {
            let req = serde_json::from_str(&read_input(&file, 1024 * 1024)?)?;
            let running = matches!(req, Request::Ticket);
            return request(&root, req, false, running).await;
        }
        Command::Status => return request(&root, Request::Status, false, false).await,
        Command::ContactsStatus => {
            return request(&root, Request::ContactsStatus, false, false).await;
        }
        Command::ImportContacts { file } => {
            return request(
                &root,
                Request::ImportContacts {
                    vcard: read_input(&file, 512 * 1024)?,
                },
                false,
                false,
            )
            .await;
        }
        Command::ImportConnections { provider, restart } => {
            return request(
                &root,
                Request::ImportConnections {
                    platform: provider.key().into(),
                    restart,
                },
                false,
                false,
            )
            .await;
        }
        Command::Connections {
            provider,
            account,
            cursor,
            limit,
        } => {
            return data(mdt_social::graph::Graph::open(&root)?.page(
                provider.key(),
                &account,
                cursor.as_deref(),
                limit as usize,
            )?);
        }
        Command::Post {
            file,
            stdin,
            reply_to,
            attachments,
            idempotency_key,
            literal,
            destinations,
        } => {
            let body = read_input(
                if stdin { Path::new("-") } else { &file },
                mdt_core::document::MAX_BODY,
            )?;
            let attachments = attachments
                .into_iter()
                .map(std::fs::canonicalize)
                .collect::<std::io::Result<Vec<_>>>()?;
            return request(
                &root,
                Request::Post {
                    body,
                    reply_to,
                    attachments,
                    idempotency_key,
                    resolve_mentions: !literal,
                    destinations: destinations
                        .into_iter()
                        .map(|p| p.key().to_owned())
                        .collect(),
                },
                false,
                false,
            )
            .await;
        }
        Command::Share { id } => return request(&root, Request::Share { id }, false, false).await,
        Command::NetworkQuery {
            text,
            author,
            cursor,
            limit,
        } => {
            return request(
                &root,
                Request::NetworkQuery {
                    text,
                    author,
                    cursor,
                    limit: Some(limit as usize),
                },
                false,
                false,
            )
            .await;
        }
        Command::Fetch { id } => return request(&root, Request::Fetch { id }, false, false).await,
        Command::NetworkStatus => {
            return request(&root, Request::NetworkStatus, false, false).await;
        }
        Command::Tracker {
            url,
            disable,
            no_cache,
            no_sync,
        } => {
            return request(
                &root,
                Request::TrackerConfigure {
                    url,
                    enabled: !disable,
                    cache_posts: !no_cache,
                    sync_connections: !no_sync,
                },
                false,
                false,
            )
            .await;
        }
        Command::Discover => return request(&root, Request::Discover, false, true).await,
        Command::Lookup { platform, account } => {
            return request(&root, Request::Lookup { platform, account }, false, false).await;
        }
        Command::Outbox => return request(&root, Request::Outbox, false, false).await,
        Command::Deliver {
            id,
            provider,
            retry_uncertain,
        } => {
            return request(
                &root,
                Request::Deliver {
                    id,
                    platform: provider.key().to_owned(),
                    retry_uncertain,
                },
                false,
                false,
            )
            .await;
        }
        Command::Follow {
            author,
            name,
            unfollow,
        } => {
            return request(
                &root,
                Request::Follow {
                    author,
                    name,
                    enabled: !unfollow,
                },
                false,
                false,
            )
            .await;
        }
        Command::Ticket => return request(&root, Request::Ticket, false, true).await,
        Command::Sync { ticket, local_only } => {
            return request(&root, Request::Sync { ticket }, local_only, false).await;
        }
        other => {
            let host = host(&root, matches!(other, Command::Serve { local_only: true }))?;
            let store = &host.store;
            let social = &host.social;
            let cancel = social.clone();
            tokio::spawn(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    cancel.cancel();
                }
            });
            match other {
                Command::Init { name } => {
                    store.set_setting("name", &name)?;
                    data(json!({"author":store.identity().public_key(),"profile":root}))?;
                }
                Command::Serve { .. } => {
                    let _server = mdt_api::listen(host.clone()).await?;
                    data(host.call(Request::Ticket).await?)?;
                    tokio::signal::ctrl_c().await?;
                    if let Some(node) = host.node.lock().await.as_ref() {
                        node.close().await;
                    }
                }
                Command::Login {
                    provider,
                    handle,
                    client_id,
                    no_import,
                } => {
                    let account = match provider {
                        Provider::Bluesky => {
                            social
                                .connect_bluesky(
                                    handle
                                        .as_deref()
                                        .context("Pass --handle with your full Bluesky handle")?,
                                )
                                .await?
                        }
                        Provider::X => {
                            if let Some(id) = client_id {
                                social.configure_x(id)?;
                            }
                            social.connect_x().await?
                        }
                    };
                    if no_import {
                        data(account)?;
                    } else {
                        let history = social.import_history(provider.key(), false).await;
                        if history
                            .as_ref()
                            .is_err_and(|e| e.to_string().contains("paused"))
                        {
                            return Err(history.unwrap_err());
                        }
                        let connections = social.import_connections(provider.key(), false).await;
                        data(
                            json!({"account":account,"history":history?,"connections":connections?}),
                        )?;
                    }
                }
                Command::ImportHistory { provider, restart } => {
                    data(social.import_history(provider.key(), restart).await?)?
                }
                Command::ImportXArchive { file } => data(social.import_archive(file).await?)?,
                Command::Accounts => data(social.snapshot()?)?,
                Command::ResolveAlias { url } => data(social.resolve_x_alias(&url)?)?,

                Command::Logout { provider } => {
                    social.disconnect(provider.key()).await?;
                    data(json!({"disconnected":provider.key()}))?;
                }
                Command::Export { id, file } => {
                    let post = store.get(&id)?.context("Unknown post")?;
                    std::fs::write(&file, post.to_markdown()?)?;
                    let media = file.with_extension("media");
                    let mut missing = vec![];
                    for attachment in &post.metadata.attachments {
                        if store.blobs().available(attachment) {
                            std::fs::create_dir_all(&media)?;
                            std::fs::copy(
                                store.blobs().path(&attachment.hash)?,
                                media.join(&attachment.hash),
                            )?;
                        } else {
                            missing.push(attachment.hash.clone());
                        }
                    }
                    data(json!({"id":id,"file":file,"missing_media":missing}))?;
                }
                Command::Import { file } => {
                    let raw = read_input(&file, mdt_core::document::MAX_FILE)?;
                    let parsed = Document::from_markdown(&raw)?;
                    for attachment in &parsed.metadata.attachments {
                        let path = file.with_extension("media").join(&attachment.hash);
                        if path.is_file() {
                            let mut temp = store.blobs().temporary()?;
                            std::io::copy(
                                &mut std::fs::File::open(path)?.take(attachment.size + 1),
                                &mut temp,
                            )?;
                            store.blobs().commit(temp, attachment)?;
                        }
                    }
                    let post = store.import_document(&raw)?;
                    data(json!({"post":post,"availability":"private_local"}))?;
                }
                _ => unreachable!(),
            }
        }
    }
    Ok(())
}
