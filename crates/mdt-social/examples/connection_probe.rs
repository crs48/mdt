//! Read-only transport diagnostic; does not use any account credentials.
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let raw = std::env::args().nth(1).unwrap_or_else(|| {
        "https://public.api.bsky.app/xrpc/com.atproto.server.describeServer".into()
    });
    let url = mdt_social::http::public_url(&raw)?;
    let hostname = url.host_str().unwrap();
    let addresses: Vec<_> =
        tokio::net::lookup_host((hostname, url.port_or_known_default().unwrap()))
            .await?
            .collect();
    anyhow::ensure!(
        !addresses.is_empty()
            && addresses
                .iter()
                .all(|address| mdt_social::http::public_ip(address.ip())),
        "Diagnostic target must resolve to public addresses"
    );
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
    let client = || {
        reqwest::Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
    };
    // These variants are diagnostic only; production always uses SafeHttp.
    for (name, client) in [
        ("default", client().build()?),
        ("guarded", mdt_social::http::SafeHttp::new()?.0),
        ("http1", client().http1_only().build()?),
        (
            "tls12",
            client()
                .max_tls_version(reqwest::tls::Version::TLS_1_2)
                .build()?,
        ),
    ] {
        let result = client
            .get(url.clone())
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await;
        eprintln!("{name}: {:?}", result.map(|r| r.status()));
    }
    Ok(())
}
