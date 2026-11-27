//! Inspect a downloaded public RSS fixture without signing, publishing or fetching media.
use anyhow::{Context, Result, ensure};
use std::io::Read;
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .context("Usage: inspect_substack_feed FILE PUBLICATION_URL")?;
    let base =
        mdt_social::substack::publication_url(&args.next().context("Missing publication URL")?)?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(12 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    let (title, articles) = mdt_social::substack::parse_feed(&bytes, &base)?;
    let errors: Vec<_> = articles
        .iter()
        .filter_map(|r| r.as_ref().err().map(ToString::to_string))
        .collect();
    println!(
        "{}",
        serde_json::json!({"publication":title,"entries":articles.len(),"converted":articles.iter().filter(|a|a.is_ok()).count(),"media":articles.iter().filter_map(|a|a.as_ref().ok()).map(|a|a.resources.len()).sum::<usize>(),"errors":errors})
    );
    ensure!(
        errors.is_empty(),
        "Some live feed entries could not be converted"
    );
    Ok(())
}
