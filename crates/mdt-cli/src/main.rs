use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand, ValueEnum};
use mdt_api::{Host, Request};
use mdt_core::catalog::{Catalog, Query};
use mdt_social::{Social, credentials::open_profile};
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};
mod communities;
mod witness;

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
    /// Inspect portable storage, or initialize a library at a chosen path.
    Library {
        #[command(subcommand)]
        command: Option<LibraryCommand>,
    },
    /// Verify files and reconstruct the core query index and private state.
    Index {
        #[command(subcommand)]
        command: IndexCommand,
    },
    /// Create or validate unsigned editable Markdown.
    Draft {
        #[command(subcommand)]
        command: DraftCommand,
    },
    /// Publish a plain Markdown file or an mdt.draft.v3 file with adjacent media.
    Publish {
        file: PathBuf,
        /// Submit the resulting public post to the witnesses pinned in this JSON policy.
        #[arg(long, value_name = "FILE")]
        witness_policy: Option<PathBuf>,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        literal: bool,
        #[arg(long = "to", value_enum)]
        destinations: Vec<Provider>,
    },
    /// Export a standalone personal website project, using saved settings or a JSON file.
    Site {
        directory: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Locate a retained signed post by content ID.
    Path { id: String },
    /// Publish an immutable MDT revision. Other platforms are not edited.
    Revise {
        id: String,
        /// Submit a public revision to the witnesses pinned in this JSON policy.
        #[arg(long, value_name = "FILE")]
        witness_policy: Option<PathBuf>,
        /// Markdown file, or - for stdin.
        file: PathBuf,
        /// Additional parent versions to merge.
        #[arg(long = "parent")]
        parents: Vec<String>,
        #[arg(long = "attach")]
        attachments: Vec<PathBuf>,
        /// Replace inherited media with only the supplied attachments.
        #[arg(long)]
        replace_media: bool,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Withdraw a whole post from public discovery and serving; retain local files.
    Withdraw {
        id: String,
        /// Optional public explanation (up to 4 KiB).
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Read signed revision history, including conflicts and missing ancestors.
    History {
        id: String,
        #[arg(long)]
        include_private: bool,
        #[arg(long)]
        after: Option<String>,
    },
    /// Explicitly consume ready outbox directories for the named account.
    Watch {
        #[arg(long, required = true)]
        publish_outbox: bool,
        #[arg(long)]
        account: String,
        #[arg(long)]
        once: bool,
        #[arg(long = "to", value_enum)]
        destinations: Vec<Provider>,
    },
    /// Execute a typed API request from a JSON file, or - for stdin.
    Rpc { file: PathBuf },
    /// List the available agent tools and their input schemas without opening a profile.
    Tools {
        #[command(flatten)]
        scope: ToolScope,
    },
    /// Call one agent tool. By default only local read-only tools are available.
    Tool {
        name: String,
        /// JSON arguments from a file or - for stdin. Omit for an empty object.
        file: Option<PathBuf>,
        #[command(flatten)]
        scope: ToolScope,
    },
    /// Serve scoped agent tools over MCP JSON-RPC on stdin/stdout.
    Mcp {
        #[command(flatten)]
        scope: ToolScope,
    },
    /// Review pending agent proposals from a trusted terminal.
    Approvals {
        #[command(subcommand)]
        command: ApprovalCommand,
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
    /// Discover public communities and manage local subscriptions.
    Communities {
        #[command(subcommand)]
        command: communities::Command,
    },
    /// Submit posts to community witnesses or verify when they were observed.
    Witness {
        #[command(subcommand)]
        command: witness::Command,
    },
    /// Configure the public tracker and opt into discovery.
    Tracker {
        url: String,
        #[arg(long)]
        disable: bool,
        #[arg(long)]
        no_cache: bool,
        #[arg(long)]
        no_sync: bool,
        /// Disable publishing and reading Bluesky fallback discovery records.
        #[arg(long)]
        no_bluesky_fallback: bool,
    },
    /// Read a bounded page of verified bootstrap peers from AT Protocol, without login.
    BlueskyPeers {
        #[arg(long)]
        relay: Option<String>,
        #[arg(long)]
        cursor: Option<String>,
        #[arg(long, default_value_t=4, value_parser=clap::value_parser!(u8).range(1..=10))]
        limit: u8,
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
    /// Connect and import a Substack publication; imports remain private locally.
    Substack {
        #[command(subcommand)]
        command: SubstackCommand,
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
        /// Address this public post to a joined circle by ID or handle/o/slug.
        #[arg(long)]
        circle: Option<String>,
        /// Submit the public post to the witnesses pinned in this JSON policy.
        #[arg(long, value_name = "FILE")]
        witness_policy: Option<PathBuf>,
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
    #[command(alias = "ingest")]
    Import { file: PathBuf },
    /// Keep a peer and local agent API running. Emits one ready JSON record.
    Serve {
        #[arg(long)]
        local_only: bool,
    },
    /// Inspect or configure bounded peer uploads; full is for provisioned seeders.
    Seeding {
        #[arg(long, value_parser = ["auto", "off", "light", "full"])]
        mode: Option<String>,
        /// Declare this connection's data policy; unknown defaults to light serving.
        #[arg(long, value_parser = ["unknown", "metered", "unmetered"])]
        network: Option<String>,
    },
    /// Return the ticket of an already running app or daemon.
    Ticket,
    /// Pull one author’s public posts and media; defaults to the ticket owner.
    Sync {
        ticket: String,
        /// Original author to retrieve from this replica.
        #[arg(long)]
        author: Option<String>,
        #[arg(long)]
        local_only: bool,
    },
}
#[derive(Args)]
struct ToolScope {
    /// Include private imports and allow reading your local follow list.
    #[arg(long)]
    include_private: bool,
    /// Enable tools that queue proposed changes for separate human approval.
    #[arg(long)]
    allow_proposals: bool,
    /// Allow search queries to be sent to the configured public tracker via a running app or daemon.
    #[arg(long)]
    allow_network: bool,
}
#[derive(Subcommand)]
enum ApprovalCommand {
    /// Show each pending action and its ID. Review the full action before approving.
    List,
    /// Execute a specific reviewed action once.
    Approve { id: String },
    /// Discard a specific action without executing it.
    Reject { id: String },
}
#[derive(Subcommand)]
enum LibraryCommand {
    /// Import unordered files; filenames and nesting are ignored. Never publishes.
    Import { path: PathBuf },
    /// Export retained versions and media to a new flat or organized directory.
    Export {
        path: PathBuf,
        #[arg(long)]
        flat: bool,
        #[arg(long)]
        include_private: bool,
    },
    /// Reconstruct canonical paths without removing original source files.
    Organize,
    /// Sign batches of your verified public posts and replace their individual proofs.
    Compact,
    Init {
        path: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
}
#[derive(Subcommand)]
enum IndexCommand {
    #[command(alias = "refresh")]
    Rebuild,
}
#[derive(Subcommand)]
enum DraftCommand {
    New { file: Option<PathBuf> },
    Edit { id: String, file: Option<PathBuf> },
    Validate { file: PathBuf },
}
fn absolute(path: PathBuf) -> Result<PathBuf> {
    Ok(if path.is_absolute() {
        path
    } else {
        std::env::current_dir()?.join(path)
    })
}
#[derive(Subcommand)]
enum SubstackCommand {
    /// Connect a publication URL and import its recent public feed (no account ownership proof).
    Connect {
        url: String,
        #[arg(long)]
        no_import: bool,
    },
    /// Refresh the feed, or import the complete author export with --archive.
    Import {
        #[arg(long)]
        archive: Option<PathBuf>,
        /// Required when no publication is connected. Supports offline ZIP imports.
        #[arg(long)]
        publication: Option<String>,
    },
    /// Forget the connection while retaining imported posts.
    Disconnect,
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
    let store = Arc::new(open_profile(root)?);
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
        Command::Tools { scope } => {
            return data(mdt_vibe::mcp::tools_scoped(
                scope.include_private,
                scope.allow_proposals,
                scope.allow_network,
            ));
        }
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
            let loaded = mdt_core::portable::load(&absolute(file.clone())?)?;
            return data(
                json!({"id":loaded.post.id,"author":loaded.post.metadata.author,"signature_verified":true,"missing_media":loaded.verify_media()?}),
            );
        }
        Command::Library {
            command: Some(LibraryCommand::Init { path, name }),
        } => {
            let root = absolute(path.clone())?;
            let store = open_profile(&root)?;
            if let Some(name) = name {
                store.set_setting("name", name)?;
            }
            let report = store.rebuild_index()?;
            return data(
                json!({"profile":root,"author":store.identity().public_key(),"format":"mdt.library.v3","rebuild":report}),
            );
        }
        _ => {}
    }
    let root = cli
        .profile
        .or_else(|| dirs::data_local_dir().map(|p| p.join("com.mdt.app")))
        .context("No data directory; pass --profile")?;
    let root = absolute(root)?;
    match cli.command {
        Command::Library {
            command: Some(LibraryCommand::Import { path }),
        } => {
            return request(
                &root,
                Request::ImportCollection {
                    path: absolute(path)?,
                },
                false,
                false,
            )
            .await;
        }
        Command::Library {
            command:
                Some(LibraryCommand::Export {
                    path,
                    flat,
                    include_private,
                }),
        } => {
            return request(
                &root,
                Request::ExportCollection {
                    path: absolute(path)?,
                    flat,
                    include_private,
                },
                false,
                false,
            )
            .await;
        }
        Command::Library {
            command: Some(LibraryCommand::Organize),
        } => return request(&root, Request::OrganizeLibrary, false, false).await,
        Command::Library {
            command: Some(LibraryCommand::Compact),
        } => return request(&root, Request::CompactProofs, false, false).await,
        Command::Library { .. } => return request(&root, Request::LibraryInfo, false, false).await,
        Command::Withdraw { id, reason } => {
            return request(&root, Request::Withdraw { id, reason }, false, false).await;
        }
        Command::History {
            id,
            include_private,
            after,
        } => {
            return data(Catalog::open(&root)?.history(&id, include_private, after.as_deref())?);
        }
        Command::Revise {
            id,
            file,
            witness_policy,
            mut parents,
            attachments,
            replace_media,
            idempotency_key,
        } => {
            parents.push(id);
            let body = read_input(&file, mdt_core::document::MAX_BODY)?;
            let attachments = attachments
                .into_iter()
                .map(absolute)
                .collect::<Result<Vec<_>>>()?;
            return request(
                &root,
                Request::Revise {
                    interaction: None,
                    parents,
                    witness_policy: witness_policy.map(absolute).transpose()?,
                    body,
                    attachments,
                    keep_media: !replace_media,
                    idempotency_key,
                },
                false,
                false,
            )
            .await;
        }
        Command::Index {
            command: IndexCommand::Rebuild,
        } => return request(&root, Request::IndexRebuild, false, false).await,
        Command::Path { id } => {
            return request(&root, Request::FilePath { id }, false, false).await;
        }
        Command::Draft {
            command: DraftCommand::New { file },
        } => {
            return request(
                &root,
                Request::DraftNew {
                    path: file.map(absolute).transpose()?,
                },
                false,
                false,
            )
            .await;
        }
        Command::Draft {
            command: DraftCommand::Validate { file },
        } => {
            return request(
                &root,
                Request::ValidateDraft {
                    path: absolute(file)?,
                },
                false,
                false,
            )
            .await;
        }
        Command::Draft {
            command: DraftCommand::Edit { id, file },
        } => {
            return request(
                &root,
                Request::DraftEdit {
                    id,
                    path: file.map(absolute).transpose()?,
                },
                false,
                false,
            )
            .await;
        }
        Command::Publish {
            file,
            witness_policy,
            idempotency_key,
            literal,
            destinations,
        } => {
            return request(
                &root,
                Request::PublishFile {
                    path: absolute(file)?,
                    witness_policy: witness_policy.map(absolute).transpose()?,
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
        Command::Import { file } => {
            return request(
                &root,
                Request::IngestFile {
                    path: absolute(file)?,
                },
                false,
                false,
            )
            .await;
        }
        Command::Export { id, file } => {
            return request(
                &root,
                Request::ExportFile {
                    id,
                    path: absolute(file)?,
                },
                false,
                false,
            )
            .await;
        }
        Command::Watch {
            account,
            once,
            destinations,
            publish_outbox,
        } => {
            ensure!(
                publish_outbox,
                "Pass --publish-outbox to authorize ready-directory publication"
            );
            return watch(&root, account, once, destinations).await;
        }
        Command::Mcp { scope } => {
            return mdt_vibe::mcp::serve_scoped(
                &root,
                scope.include_private,
                scope.allow_proposals,
                scope.allow_network,
            )
            .await;
        }
        Command::Tool { name, file, scope } => {
            let args: Value = match file {
                Some(path) => serde_json::from_str(&read_input(&path, 64 * 1024)?)?,
                None => json!({}),
            };
            ensure!(args.is_object(), "Tool arguments must be a JSON object");
            return data(
                mdt_vibe::mcp::call_scoped(
                    &root,
                    &name,
                    args,
                    scope.include_private,
                    scope.allow_proposals,
                    scope.allow_network,
                )
                .await?,
            );
        }
        Command::Approvals { command } => {
            let action = match command {
                ApprovalCommand::List => Request::AgentPending,
                ApprovalCommand::Approve { id } => Request::AgentDecide { id, approve: true },
                ApprovalCommand::Reject { id } => Request::AgentDecide { id, approve: false },
            };
            return request(&root, action, false, false).await;
        }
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
            circle,
            file,
            witness_policy,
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
                    circle_id: circle,
                    body,
                    witness_policy: witness_policy.map(absolute).transpose()?,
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
        Command::Communities { command } => return command.run(&root).await,
        Command::Witness { command } => {
            return request(&root, command.request()?, false, false).await;
        }
        Command::NetworkStatus => {
            return request(&root, Request::NetworkStatus, false, false).await;
        }
        Command::Tracker {
            url,
            disable,
            no_cache,
            no_sync,
            no_bluesky_fallback,
        } => {
            return request(
                &root,
                Request::TrackerConfigure {
                    url,
                    enabled: !disable,
                    cache_posts: !no_cache,
                    sync_connections: !no_sync,
                    bluesky_fallback: !no_bluesky_fallback,
                },
                false,
                false,
            )
            .await;
        }
        Command::BlueskyPeers {
            relay,
            cursor,
            limit,
        } => {
            return request(
                &root,
                Request::BlueskyPeers {
                    relay,
                    cursor,
                    limit: Some(limit.into()),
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
        Command::Seeding { mode, network } => {
            return request(&root, Request::Seeding { mode, network }, false, false).await;
        }
        Command::Substack { command } => {
            let input = match command {
                SubstackCommand::Connect { url, no_import } => Request::SubstackConnect {
                    url,
                    import_history: !no_import,
                },
                SubstackCommand::Import {
                    archive,
                    publication,
                } => Request::SubstackImport {
                    archive: archive.map(absolute).transpose()?,
                    publication,
                },
                SubstackCommand::Disconnect => Request::SubstackDisconnect,
            };
            return request(&root, input, true, false).await;
        }
        Command::Site { directory, config } => {
            let store = open_profile(&root)?;
            let settings = match config {
                Some(path) => serde_json::from_str(&read_input(&path, 1024 * 1024)?)?,
                None => store.site_settings()?,
            };
            return data(mdt_api::website::export(&store, &settings, &directory)?);
        }
        Command::Ticket => return request(&root, Request::Ticket, false, true).await,
        Command::Sync {
            ticket,
            author,
            local_only,
        } => {
            return request(&root, Request::Sync { ticket, author }, local_only, false).await;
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
                _ => unreachable!(),
            }
        }
    }
    Ok(())
}

async fn watch(
    root: &Path,
    account: String,
    once: bool,
    destinations: Vec<Provider>,
) -> Result<()> {
    let destinations: Vec<String> = destinations
        .into_iter()
        .map(|p| p.key().to_owned())
        .collect();
    let mut local: Option<Arc<Host>> = None;
    if !once {
        data(
            json!({"watching":true,"account":account,"destinations":destinations,"outbox":root.join("outbox")}),
        )?;
    }
    loop {
        let request = Request::WatchOutbox {
            account: account.clone(),
            destinations: destinations.clone(),
        };
        let response = if let Some(local) = &local {
            mdt_api::success(local.call(request).await?)
        } else if let Some(response) = mdt_api::remote(root, &request).await? {
            response
        } else {
            let opened = host(root, false)?;
            let response = mdt_api::success(opened.call(request).await?);
            local = Some(opened);
            response
        };
        ensure!(
            response["ok"] == true,
            "{}",
            response["error"]["message"]
                .as_str()
                .unwrap_or("Watch request failed")
        );
        if once
            || response["data"]["processed"]
                .as_array()
                .is_some_and(|p| !p.is_empty())
        {
            emit(&response);
        }
        if once {
            break;
        }
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {},
        }
    }
    Ok(())
}
