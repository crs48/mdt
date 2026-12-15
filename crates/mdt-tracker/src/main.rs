use mdt_tracker::{
    archive::Archive,
    config::Config,
    server::{Server, router},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let command = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    if matches!(command.as_str(), "--help" | "-h") {
        println!(
            "mdt-tracker [serve|check-config|replay]\nConfiguration: MDT_TRACKER_CONFIG (TOML); MDT_DATABASE_URL selects PostgreSQL; MDT_S3_BUCKET selects S3.\nreplay: OFFLINE, verifies archive receipts and reconstructs missing projections. Stop all replicas first."
        );
        return Ok(());
    }
    anyhow::ensure!(
        matches!(command.as_str(), "serve" | "check-config" | "replay"),
        "Unknown command; use --help"
    );
    let config = Config::load()?;
    if command == "check-config" {
        println!(
            "{}",
            serde_json::json!({"valid":true,"database":if std::env::var_os("MDT_DATABASE_URL").is_some(){"postgres"}else{"sqlite"},"archive":if std::env::var_os("MDT_S3_BUCKET").is_some(){"s3"}else{"local"},"limits":config.limits,"witness_community":config.witness.as_ref().map(|w|&w.community)})
        );
        return Ok(());
    }
    let archive = Archive::from_env(&config.data.join("archive"))?;
    let settings = config.clone();
    let state = tokio::task::spawn_blocking(move || {
        Server::configured(
            settings,
            std::env::var("MDT_DATABASE_URL").ok().as_deref(),
            archive,
        )
    })
    .await??;
    if command == "replay" {
        let records = state.replay().await?;
        println!(
            "{}",
            serde_json::json!({"replayed":records,"status":"complete"})
        );
        return Ok(());
    }
    state.startup().await?;
    let listener = tokio::net::TcpListener::bind((config.host, config.port)).await?;
    eprintln!(
        "MDT tracker listening on {} ({})",
        listener.local_addr()?,
        state.registry.kind()
    );
    let mut maintenance = tokio::task::JoinSet::new();
    if let Some(scope) = &state.config.witness {
        let period = std::time::Duration::from_secs(scope.interval_secs);
        let writer = state.clone();
        maintenance.spawn(async move {
            loop {
                let server = writer.clone();
                let result = tokio::task::spawn_blocking(move || {
                    let Some(witness) = &server.witness else {
                        return Ok(());
                    };
                    witness.log.head(mdt_core::now()).map(|_| ())
                })
                .await;
                match result {
                    Ok(Ok(())) => (),
                    Ok(Err(e)) => eprintln!("Witness checkpoint failed: {e}"),
                    Err(e) => eprintln!("Witness checkpoint task failed: {e}"),
                }
                tokio::time::sleep(period).await;
            }
        });
        if !scope.peers.is_empty() {
            let monitor = state.clone();
            maintenance.spawn(async move {
                while let Some(witness) = &monitor.witness {
                    if let Err(e) = witness.exchange().await {
                        eprintln!("{e}");
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(600)).await;
                }
            });
        }
    }
    let drain = state.clone();
    axum::serve(listener, router(state.clone(), config.web))
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            drain
                .draining
                .store(true, std::sync::atomic::Ordering::Relaxed);
            eprintln!("MDT tracker draining");
        })
        .await?;
    maintenance.shutdown().await;
    state.tasks.close();
    state.tasks.wait().await;
    Ok(())
}
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("Install SIGTERM handler");
        tokio::select! { _=tokio::signal::ctrl_c()=>{}, _=term.recv()=>{} }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
