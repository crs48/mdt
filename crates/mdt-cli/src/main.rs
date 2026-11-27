use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use mdt_core::{Document, Store};
use mdt_net::Node;
use mdt_social::Social;
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

fn read_text(path: &Path, limit: usize) -> Result<String> {
    let mut text = String::new();
    std::fs::File::open(path)?
        .take((limit + 1) as u64)
        .read_to_string(&mut text)?;
    anyhow::ensure!(text.len() <= limit, "Input exceeds the document size limit");
    Ok(text)
}

#[derive(Parser)]
#[command(version, about = "MDT — signed Markdown, shared peer to peer")]
struct Cli {
    #[arg(long, global = true)]
    profile: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Sign in through your browser, then import available history automatically.
    Login {
        #[arg(value_enum)]
        provider: Provider,
        /// Required for Bluesky: a full handle, such as alice.bsky.social.
        #[arg(long)]
        handle: Option<String>,
        /// Public X OAuth Client ID (never a client secret).
        #[arg(long)]
        client_id: Option<String>,
        #[arg(long)]
        no_import: bool,
    },
    /// Resume provider history import, or scan from the newest post with --restart.
    ImportHistory {
        #[arg(value_enum)]
        provider: Provider,
        #[arg(long)]
        restart: bool,
    },
    /// Import the complete ZIP downloaded from X, including attached media.
    ImportXArchive {
        file: PathBuf,
    },
    Accounts,
    /// Compute the portable lookup key for an imported X username.
    XAlias {
        username: String,
    },
    /// Resolve an X alias against locally verified account links.
    ResolveAlias {
        url: String,
    },
    Logout {
        #[arg(value_enum)]
        provider: Provider,
    },
    /// Verify a full Bluesky handle and return its stable DID and PDS.
    Resolve {
        handle: String,
    },
    Init {
        #[arg(long)]
        name: String,
    },
    Post {
        file: PathBuf,
        #[arg(long)]
        reply_to: Option<String>,
        #[arg(long = "attach")]
        attachments: Vec<PathBuf>,
    },
    Feed,
    Verify {
        file: PathBuf,
    },
    Export {
        id: String,
        file: PathBuf,
    },
    Import {
        file: PathBuf,
    },
    Serve {
        #[arg(long)]
        local_only: bool,
    },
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

fn json(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}
#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    if let Command::XAlias { username } = &cli.command {
        return json(&serde_json::json!({
            "hash": mdt_social::aliases::x_hash(username)?,
            "url": mdt_social::aliases::reference(username, None)?,
        }));
    }
    if let Command::Verify { file } = &cli.command {
        let post = Document::from_markdown(&read_text(file, mdt_core::document::MAX_FILE)?)?;
        println!(
            "Verified {}\nAuthor public key: {}",
            post.id, post.metadata.author
        );
        return Ok(());
    }
    let root = cli
        .profile
        .or_else(|| dirs::data_local_dir().map(|p| p.join("com.mdt.app")))
        .context("No data directory; pass --profile")?;
    let store = Arc::new(Store::open(&root)?);
    let social = Arc::new(Social::open(
        store.clone(),
        Arc::new(|progress| {
            if let Ok(raw) = serde_json::to_string(progress) {
                eprintln!("{raw}");
            }
        }),
    )?);
    let cancel = social.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            cancel.cancel();
        }
    });
    match cli.command {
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
                json(&account)?;
            } else {
                json(&social.import_history(provider.key(), false).await?)?;
            }
        }
        Command::ImportHistory { provider, restart } => {
            json(&social.import_history(provider.key(), restart).await?)?
        }
        Command::ImportXArchive { file } => json(&social.import_archive(file).await?)?,
        Command::Accounts => json(&social.snapshot()?)?,
        Command::XAlias { username } => json(&serde_json::json!({
            "hash": mdt_social::aliases::x_hash(&username)?,
            "url": mdt_social::aliases::reference(&username, None)?,
        }))?,
        Command::ResolveAlias { url } => json(&social.resolve_x_alias(&url)?)?,
        Command::Logout { provider } => social.disconnect(provider.key()).await?,
        Command::Resolve { handle } => json(&social.http.bluesky_identity(&handle).await?)?,
        Command::Init { name } => {
            store.set_setting("name", &name)?;
            println!("{}\n{}", store.identity().public_key(), root.display());
        }
        Command::Post {
            file,
            reply_to,
            attachments,
        } => {
            let resolved = social
                .http
                .mentions(&read_text(&file, mdt_core::document::MAX_BODY)?)
                .await?;
            if !resolved.unresolved.is_empty() {
                eprintln!(
                    "Unresolved Bluesky handles remain plain text: {}",
                    resolved.unresolved.join(", ")
                );
            }
            println!(
                "{}",
                store
                    .publish_with_attachments(
                        resolved.body,
                        reply_to,
                        attachments
                            .iter()
                            .map(|path| store.blobs().import(path))
                            .collect::<Result<Vec<_>>>()?
                    )?
                    .id
            );
        }
        Command::Feed => println!(
            "{}",
            serde_json::to_string_pretty(&store.feed(None, false, None)?)?
        ),
        Command::Export { id, file } => {
            let post = store.get(&id)?.context("Unknown post")?;
            std::fs::write(file, post.to_markdown()?)?;
        }
        Command::Import { file } => println!(
            "{}",
            store
                .import_document(&read_text(&file, mdt_core::document::MAX_FILE)?)?
                .id
        ),
        Command::Serve { local_only } => {
            let node = Node::start(store, local_only).await?;
            println!(
                "{}",
                if local_only {
                    node.ticket()?
                } else {
                    node.ready_ticket().await?
                }
            );
            tokio::signal::ctrl_c().await?;
            node.close().await;
        }
        Command::Sync { ticket, local_only } => {
            let node = Node::start(store, local_only).await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&node.sync(&ticket).await?)?
            );
            node.close().await;
        }
        Command::Verify { .. } => unreachable!(),
    }
    Ok(())
}
