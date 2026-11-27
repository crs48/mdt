use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use mdt_core::{Document, Store};
use mdt_net::Node;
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
#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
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
    match cli.command {
        Command::Init { name } => {
            store.set_setting("name", &name)?;
            println!("{}\n{}", store.identity().public_key(), root.display());
        }
        Command::Post {
            file,
            reply_to,
            attachments,
        } => println!(
            "{}",
            store
                .publish_with_attachments(
                    read_text(&file, mdt_core::document::MAX_BODY)?,
                    reply_to,
                    attachments
                        .iter()
                        .map(|path| store.blobs().import(path))
                        .collect::<Result<Vec<_>>>()?
                )?
                .id
        ),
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
