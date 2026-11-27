#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let root = std::env::var_os("MDT_TRACKER_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| ".local/tracker".into());
    let web = std::env::var_os("MDT_WEB_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "dist-web".into());
    let port = std::env::var("PORT")
        .unwrap_or_else(|_| "8787".into())
        .parse::<u16>()?;
    let host = std::env::var("HOST")
        .unwrap_or_else(|_| "127.0.0.1".into())
        .parse::<std::net::IpAddr>()?;
    let server = mdt_tracker::server::Server::open(&root)?;
    let listener = tokio::net::TcpListener::bind((host, port)).await?;
    eprintln!("MDT tracker listening on {}", listener.local_addr()?);
    axum::serve(listener, mdt_tracker::server::router(server, web))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
