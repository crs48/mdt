use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    Client, Response,
    dns::{Addrs, Name, Resolve, Resolving},
};
use serde::de::DeserializeOwned;
use std::{net::IpAddr, sync::Arc, time::Duration};
use url::Url;

pub const MAX_JSON: usize = 12 * 1024 * 1024;

pub fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_broadcast()
                || ip.is_documentation()
                || ip.is_unspecified()
                || ip.is_multicast()
                || a == 0
                || a >= 240
                || (a == 100 && (64..=127).contains(&b))
                || (a == 198 && (b == 18 || b == 19))
                || (a == 192 && b == 0 && c == 0))
        }
        IpAddr::V6(ip) => {
            // Accept globally routed unicast only, excluding mapped/local/transition ranges.
            let s = ip.segments();
            s[0] & 0xe000 == 0x2000
                && s[0] != 0x2002
                && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8))
        }
    }
}

pub fn public_url(raw: &str) -> Result<Url> {
    let url = Url::parse(raw).context("Invalid provider URL")?;
    ensure!(
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none(),
        "Provider URLs must use public HTTPS without credentials or fragments"
    );
    match url.host().context("Missing provider hostname")? {
        url::Host::Ipv4(ip) => ensure!(public_ip(ip.into()), "Private provider address rejected"),
        url::Host::Ipv6(ip) => ensure!(public_ip(ip.into()), "Private provider address rejected"),
        url::Host::Domain(host) => ensure!(
            host.contains('.') && !host.ends_with(".localhost") && !host.ends_with(".local"),
            "Private provider hostname rejected"
        ),
    }
    Ok(url)
}

struct PublicDns;
impl Resolve for PublicDns {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let addresses: Vec<_> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if addresses.is_empty() || addresses.iter().any(|a| !public_ip(a.ip())) {
                return Err(std::io::Error::other("Provider resolved to a private address").into());
            }
            // reqwest connects to precisely these validated addresses, preventing DNS rebinding.
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

#[derive(Clone)]
pub struct SafeHttp(pub Client);
impl SafeHttp {
    pub fn new() -> Result<Self> {
        Ok(Self(
            Client::builder()
                .https_only(true)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .dns_resolver(Arc::new(PublicDns))
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(90))
                .user_agent("MDT/0.1 (+https://mdt.sh)")
                .build()?,
        ))
    }
    pub async fn get(&self, url: &str) -> Result<Response> {
        Ok(self.0.get(public_url(url)?).send().await?)
    }
    /// Public assets may redirect; every hop gets the same pinned public-DNS validation.
    /// This path never sends cookies or provider authorization headers.
    pub async fn resource(&self, raw: &str) -> Result<Response> {
        let mut url = public_url(raw)?;
        for _ in 0..=5 {
            let response = self.get(url.as_str()).await?;
            if !response.status().is_redirection() {
                return Ok(response);
            }
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .context("Provider redirect has no location")?
                .to_str()?;
            url = public_url(url.join(location)?.as_str())?;
        }
        bail!("Too many provider redirects")
    }
    pub async fn json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        decode(self.get(url).await?).await
    }
}

pub async fn read_limited(mut response: Response, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        response.content_length().is_none_or(|n| n <= limit as u64),
        "Provider response exceeds size limit"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= limit,
            "Provider response exceeds size limit"
        );
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub fn check_status(response: &Response) -> Result<()> {
    match response.status().as_u16() {
        200..=299 => Ok(()),
        401 => bail!("Sign in again: the provider session expired or was revoked."),
        402 | 403 => bail!(
            "The provider denied access. Check this app's permissions and API access/credits."
        ),
        429 => bail!(
            "Provider rate limit reached. Your progress is saved; retry after the provider limit resets."
        ),
        status => bail!("Provider request failed (HTTP {status}). Progress is saved; retry later."),
    }
}
pub async fn decode<T: DeserializeOwned>(response: Response) -> Result<T> {
    check_status(&response)?;
    Ok(serde_json::from_slice(
        &read_limited(response, MAX_JSON).await?,
    )?)
}

// All SDK discovery and OAuth requests use the same bounded, address-pinned transport.
impl jacquard_common::http_client::HttpClient for SafeHttp {
    type Error = std::io::Error;
    async fn send_http(
        &self,
        request: http::Request<Vec<u8>>,
    ) -> std::io::Result<http::Response<Vec<u8>>> {
        async {
            let (parts, body) = request.into_parts();
            let response = self
                .0
                .request(parts.method, public_url(&parts.uri.to_string())?)
                .headers(parts.headers)
                .body(body)
                .send()
                .await?;
            let mut builder = http::Response::builder().status(response.status());
            *builder.headers_mut().unwrap() = response.headers().clone();
            Ok::<_, anyhow::Error>(builder.body(read_limited(response, MAX_JSON).await?)?)
        }
        .await
        .map_err(|e| std::io::Error::other(e.to_string()))
    }
}
