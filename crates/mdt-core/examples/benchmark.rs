use mdt_core::{Document, Identity, Store};
use std::time::Instant;

fn report(label: &str, mut samples: Vec<f64>) {
    samples.sort_by(f64::total_cmp);
    println!(
        "{label}: p50={:.3} ms p95={:.3} ms p99={:.3} ms n={}",
        samples[samples.len() / 2],
        samples[samples.len() * 95 / 100],
        samples[samples.len() * 99 / 100],
        samples.len()
    );
}
fn main() -> anyhow::Result<()> {
    let key = Identity::from_seed([42; 32]);
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let body =
        "# MDT benchmark\n\nA reproducible 1 KiB Markdown post.\n".to_owned() + &"x".repeat(970);
    let mut sign = Vec::new();
    let mut verify = Vec::new();
    let mut publish = Vec::new();
    for _ in 0..1000 {
        let start = Instant::now();
        let post = Document::create(&key, "Bench", body.clone(), None, None)?;
        sign.push(start.elapsed().as_secs_f64() * 1000.);
        let start = Instant::now();
        post.verify()?;
        verify.push(start.elapsed().as_secs_f64() * 1000.);
        let start = Instant::now();
        store.publish(body.clone(), None)?;
        publish.push(start.elapsed().as_secs_f64() * 1000.);
    }
    let mut feed = Vec::new();
    for _ in 0..1000 {
        let start = Instant::now();
        std::hint::black_box(store.feed(None, false, None)?);
        feed.push(start.elapsed().as_secs_f64() * 1000.);
    }
    report("sign", sign);
    report("verify", verify);
    report(
        "durable publish (Markdown + journal + SQLite FULL)",
        publish,
    );
    report("feed first 50 / 1000", feed);
    Ok(())
}
