//! Read-only transport diagnostic; does not use any account credentials.
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let hostname = "public.api.bsky.app";
    let addresses: Vec<_> = tokio::net::lookup_host((hostname, 443)).await?.collect();
    eprintln!("DNS: {addresses:?}");
    for address in addresses {
        eprintln!(
            "TCP {address}: {:?}",
            tokio::time::timeout(
                std::time::Duration::from_secs(5),
                tokio::net::TcpStream::connect(address)
            )
            .await
            .map(|r| r.map(|_| ()))
        );
    }
    for (name, client) in [
        ("system", reqwest::Client::new()),
        ("guarded", mdt_social::http::SafeHttp::new()?.0),
    ] {
        let result = client
            .get("https://public.api.bsky.app/xrpc/com.atproto.server.describeServer")
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await;
        eprintln!("{name}: {:?}", result.map(|r| r.status()));
    }
    Ok(())
}
