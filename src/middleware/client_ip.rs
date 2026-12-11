use std::net::IpAddr;

use axum::http::{HeaderMap, HeaderName};
use ipnet::{IpNet, Ipv4Net};

const FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");
const MAX_FORWARDING_BYTES: usize = 1024;
const MAX_FORWARDING_HOPS: usize = 32;

pub(crate) fn canonical_proxy(proxy: IpNet) -> IpNet {
    if let IpNet::V6(net) = proxy
        && net.prefix_len() >= 96
        && let Some(network) = net.network().to_ipv4_mapped()
    {
        return Ipv4Net::new(network, net.prefix_len() - 96)
            .expect("IPv4-mapped prefix fits IPv4")
            .into();
    }
    proxy
}

pub(crate) fn client_ip(
    peer: Option<IpAddr>,
    headers: &HeaderMap,
    trusted_proxies: &[IpNet],
) -> Option<IpAddr> {
    let peer = peer?.to_canonical();
    let trusted = |ip| trusted_proxies.iter().any(|net| net.contains(&ip));
    if !trusted(peer) {
        return Some(peer);
    }

    Some(forwarded_client(headers, trusted).unwrap_or(peer))
}

fn forwarded_client(headers: &HeaderMap, trusted: impl Fn(IpAddr) -> bool) -> Option<IpAddr> {
    let mut bytes = 0;
    let mut hops = 0;
    let mut selected = None;
    for value in headers.get_all(FORWARDED_FOR).iter().rev() {
        // Include the implicit separator between field lines in the same wire budget.
        bytes += usize::from(hops != 0) + value.len();
        if bytes > MAX_FORWARDING_BYTES {
            return None;
        }
        for hop in value.to_str().ok()?.rsplit(',') {
            hops += 1;
            if hops > MAX_FORWARDING_HOPS {
                return None;
            }
            let ip = hop
                .trim_matches([' ', '\t'])
                .parse::<IpAddr>()
                .ok()?
                .to_canonical();
            if selected.is_none() && !trusted(ip) {
                selected = Some(ip);
            }
            // Continue parsing even after selection: a malformed hop invalidates the chain.
        }
    }
    selected
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn ip(address: &str) -> IpAddr {
        address.parse().unwrap()
    }

    #[test]
    fn trusts_only_the_suffix_connected_to_a_trusted_peer() {
        let trusted = [canonical_proxy("::ffff:192.0.2.0/120".parse().unwrap())];
        let mut headers = HeaderMap::new();
        headers.append(
            FORWARDED_FOR,
            HeaderValue::from_static("203.0.113.99, \t::ffff:198.51.100.10"),
        );
        headers.append(FORWARDED_FOR, HeaderValue::from_static("192.0.2.3"));

        assert_eq!(
            client_ip(Some(ip("::ffff:192.0.2.2")), &headers, &trusted),
            Some(ip("198.51.100.10")),
        );
        assert_eq!(
            client_ip(Some(ip("::ffff:198.51.100.20")), &headers, &trusted),
            Some(ip("198.51.100.20")),
        );
        assert_eq!(client_ip(None, &headers, &trusted), None);

        headers.insert(
            FORWARDED_FOR,
            HeaderValue::from_static("192.0.2.4, 192.0.2.3"),
        );
        assert_eq!(
            client_ip(Some(ip("192.0.2.2")), &headers, &trusted),
            Some(ip("192.0.2.2")),
        );
    }

    #[test]
    fn malformed_or_oversized_values_invalidate_the_whole_chain() {
        let peer = Some(ip("192.0.2.2"));
        let trusted = ["192.0.2.0/24".parse().unwrap()];
        for bad in [
            b"".as_slice(),
            b"unknown",
            b"198.51.100.42:80",
            b"198.51.100.42,",
            b"\xff",
        ] {
            let mut headers = HeaderMap::new();
            headers.append(FORWARDED_FOR, HeaderValue::from_bytes(bad).unwrap());
            headers.append(FORWARDED_FOR, HeaderValue::from_static("198.51.100.10"));
            assert_eq!(client_ip(peer, &headers, &trusted), peer);
        }

        let mut headers = HeaderMap::new();
        for _ in 0..MAX_FORWARDING_HOPS {
            headers.append(FORWARDED_FOR, HeaderValue::from_static("192.0.2.3"));
        }
        headers.append(FORWARDED_FOR, HeaderValue::from_static("198.51.100.10"));
        assert_eq!(client_ip(peer, &headers, &trusted), peer);

        let padded = format!("{}198.51.100.10", " ".repeat(MAX_FORWARDING_BYTES / 2));
        headers.clear();
        headers.append(FORWARDED_FOR, HeaderValue::from_str(&padded).unwrap());
        headers.append(FORWARDED_FOR, HeaderValue::from_str(&padded).unwrap());
        assert_eq!(client_ip(peer, &headers, &trusted), peer);
    }
}
