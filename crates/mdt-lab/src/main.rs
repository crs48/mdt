mod backend;
mod config;
mod workload;
use anyhow::{Context, Result, ensure};
use config::{Backend, Scenario};
use serde_json::json;
use std::{path::PathBuf, sync::Arc, time::Duration};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    ensure!(
        args.len() == 2,
        "Usage: mdt-lab SCENARIO.toml OUTPUT_DIRECTORY"
    );
    let config: Scenario = toml::from_str(&std::fs::read_to_string(&args[0])?)?;
    config.validate()?;
    let root = PathBuf::from(&args[1]);
    std::fs::create_dir_all(&root)?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join("mdt-lab.marker"))
        .context("Output directory already contains a lab run; choose a new directory")?;
    let events = Arc::new(workload::Events::new(&root)?);
    // Linux namespace setup must happen before any Tokio worker threads exist.
    #[cfg(all(target_os = "linux", feature = "netem"))]
    if config.backend == Backend::Netem {
        patchbay::init_userns().context("Initialize Linux user namespace")?;
    }
    let _ = Backend::Loopback;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .max_blocking_threads(32)
        .enable_all()
        .build()?;
    let result = runtime.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(config.timeout_seconds),
            workload::run(&config, &root, events.clone()),
        )
        .await
    });
    let result = result.context("Scenario deadline exceeded").and_then(|r| r);
    let report = match &result {
        Ok(report) => report.clone(),
        Err(error) => {
            events.write("fatal", json!({"error":format!("{error:#}")}))?;
            json!({"format":"mdt.lab.result.v1","status":"failed","scenario":config,"error":format!("{error:#}")})
        }
    };
    std::fs::write(
        root.join("result.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("{}", serde_json::to_string(&report)?);
    result?;
    ensure!(
        report["status"] == "passed",
        "Lab requests failed; inspect events.jsonl"
    );
    Ok(())
}
