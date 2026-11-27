//! iOS uses public libresolv support supplied by netdev 0.47.
//! SystemConfiguration's dynamic store APIs are unavailable on iOS.
use std::{collections::BTreeSet, net::SocketAddr};
use super::{Config, DnsProtocol, Hosts, Nameserver};

pub(super) fn read_system_dns() -> Result<Config, std::io::Error> {
    let addresses: BTreeSet<_> = netdev::get_interfaces().into_iter()
        .flat_map(|interface| interface.dns_servers).collect();
    if addresses.is_empty() {
        return Err(std::io::Error::other("No system DNS servers available"));
    }
    Ok(Config {
        nameservers: addresses.into_iter().map(|ip| Nameserver::new(SocketAddr::new(ip, 53), DnsProtocol::Udp)).collect(),
        hosts: Hosts::from_system(),
        ..Default::default()
    })
}
