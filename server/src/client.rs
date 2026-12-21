//! Who is calling: client IP and user agent.

use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{Extensions, HeaderMap, header::USER_AGENT, request::Parts},
};

/// Reverse proxies allowed to say who the client is (`TRUSTED_PROXIES`): CIDR blocks or single
/// addresses. Empty (the default) trusts none, so `X-Forwarded-For` is ignored and the socket
/// peer is the client. Put in the request extensions by [`crate::build_app_with`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedProxies(Vec<(IpAddr, u8)>);

impl TrustedProxies {
    /// `10.0.0.0/8, 192.168.1.10, fd00::/8` → blocks; an empty string → none.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let mut blocks = Vec::new();
        for item in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (addr, bits) = match item.split_once('/') {
                Some((a, b)) => (a, Some(b)),
                None => (item, None),
            };
            let ip: IpAddr = addr.parse().map_err(|_| format!("TRUSTED_PROXIES: {item:?} is not an address"))?;
            let ip = ip.to_canonical();
            let max = if ip.is_ipv4() { 32 } else { 128 };
            let bits = match bits {
                Some(b) => b.parse::<u8>().ok().filter(|b| *b <= max),
                None => Some(max),
            }
            .ok_or_else(|| format!("TRUSTED_PROXIES: {item:?} has a bad prefix length"))?;
            blocks.push((ip, bits));
        }
        Ok(Self(blocks))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        self.0.iter().any(|&(net, bits)| match (net, ip) {
            (IpAddr::V4(n), IpAddr::V4(a)) => prefix_eq(&n.octets(), &a.octets(), bits),
            (IpAddr::V6(n), IpAddr::V6(a)) => prefix_eq(&n.octets(), &a.octets(), bits),
            _ => false,
        })
    }

    /// The client's address: the socket peer, unless the peer is a trusted proxy; then
    /// `X-Forwarded-For` read from the right (the hop our proxy appended), skipping further trusted
    /// proxies, up to the first address that isn't one. Hops to the left of that were written by
    /// the client and can be forged, so they never count. A malformed hop stops the walk at the
    /// last good address. Without a socket peer (calls made inside the process) only the peer
    /// would be trusted, so there is no address.
    pub fn client_ip(&self, peer: Option<IpAddr>, forwarded: &[&str]) -> Option<IpAddr> {
        let mut client = peer?.to_canonical();
        for hop in forwarded.iter().rev() {
            if !self.contains(client) {
                break;
            }
            match hop.parse::<IpAddr>() {
                Ok(ip) => client = ip.to_canonical(),
                Err(_) => break,
            }
        }
        Some(client)
    }
}

fn prefix_eq(a: &[u8], b: &[u8], bits: u8) -> bool {
    let (whole, rest) = (usize::from(bits / 8), bits % 8);
    if a[..whole] != b[..whole] {
        return false;
    }
    rest == 0 || {
        let mask = 0xffu8 << (8 - rest);
        a[whole] & mask == b[whole] & mask
    }
}

#[derive(Clone, Debug, Default)]
pub struct ClientInfo {
    /// The client's address (see [`TrustedProxies::client_ip`]), for logs and rate limits alike.
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    addr: Option<IpAddr>,
}

impl ClientInfo {
    /// Reads the client's address with the [`TrustedProxies`] found in `extensions` (none: trust
    /// no proxy).
    pub fn from_parts(headers: &HeaderMap, extensions: &Extensions) -> Self {
        let forwarded: Vec<&str> = headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .collect();
        let peer = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
        let addr = match extensions.get::<std::sync::Arc<TrustedProxies>>() {
            Some(trusted) => trusted.client_ip(peer, &forwarded),
            None => TrustedProxies::default().client_ip(peer, &forwarded),
        };
        let user_agent = headers.get(USER_AGENT).and_then(|v| v.to_str().ok()).map(String::from);
        Self { ip: addr.map(|a| a.to_string()), user_agent, addr }
    }

    /// The key to rate-limit by: the client address, IPv6 per /64 (the block one host usually
    /// gets); `None` when unknown.
    pub fn limit_key(&self) -> Option<String> {
        self.addr.map(|ip| match ip {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => {
                let s = v6.segments();
                format!("{}/64", Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        })
    }
}

impl<S: Send + Sync> FromRequestParts<S> for ClientInfo {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::from_parts(&parts.headers, &parts.extensions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(trusted: &str, peer: &str, xff: Option<&str>) -> ClientInfo {
        let mut headers = HeaderMap::new();
        if let Some(v) = xff {
            headers.insert("x-forwarded-for", v.parse().unwrap());
        }
        let mut ext = Extensions::new();
        ext.insert(ConnectInfo(SocketAddr::new(peer.parse().unwrap(), 1234)));
        ext.insert(std::sync::Arc::new(TrustedProxies::parse(trusted).unwrap()));
        ClientInfo::from_parts(&headers, &ext)
    }

    #[test]
    fn parses_blocks_and_rejects_garbage() {
        let t = TrustedProxies::parse(" 10.0.0.0/8, 192.168.1.10 ,fd00::/8,").unwrap();
        assert!(t.contains("10.255.0.1".parse().unwrap()));
        assert!(t.contains("::ffff:10.1.2.3".parse().unwrap()), "mapped IPv4 counts as IPv4");
        assert!(t.contains("192.168.1.10".parse().unwrap()));
        assert!(!t.contains("192.168.1.11".parse().unwrap()));
        assert!(t.contains("fd12::1".parse().unwrap()));
        assert!(!t.contains("fe80::1".parse().unwrap()));
        assert!(TrustedProxies::parse("").unwrap().is_empty());
        assert!(TrustedProxies::parse("172.16.0.0/12").unwrap().contains("172.31.255.255".parse().unwrap()));
        assert!(!TrustedProxies::parse("172.16.0.0/12").unwrap().contains("172.32.0.0".parse().unwrap()));
        for bad in ["10.0.0.0/33", "nope", "10.0.0.0/x", "::/129"] {
            assert!(TrustedProxies::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn by_default_forwarded_headers_are_ignored() {
        let c = info("", "203.0.113.9", Some("1.2.3.4"));
        assert_eq!(c.ip.as_deref(), Some("203.0.113.9"), "logs and limits agree on the peer");
        assert_eq!(c.limit_key().as_deref(), Some("203.0.113.9"));
        // A private peer is no longer taken for a proxy by itself.
        assert_eq!(info("", "10.0.0.2", Some("6.6.6.6")).ip.as_deref(), Some("10.0.0.2"));
        assert_eq!(info("", "::ffff:203.0.113.9", None).limit_key().as_deref(), Some("203.0.113.9"));
    }

    #[test]
    fn behind_trusted_proxies_the_rightmost_untrusted_hop_counts() {
        let t = "10.0.0.0/8";
        let c = info(t, "10.0.0.2", Some("6.6.6.6, 198.51.100.7"));
        assert_eq!((c.ip.as_deref(), c.limit_key().as_deref()), (Some("198.51.100.7"), Some("198.51.100.7")));
        // A chain of trusted proxies is skipped.
        assert_eq!(info(t, "10.0.0.2", Some("6.6.6.6, 198.51.100.7, 10.9.9.9")).ip.as_deref(), Some("198.51.100.7"));
        // Only trusted hops: the leftmost of them is as far as we can see.
        assert_eq!(info(t, "10.0.0.2", Some("10.1.1.1")).ip.as_deref(), Some("10.1.1.1"));
        // No header, or garbage where our proxy's hop should be: the proxy itself.
        assert_eq!(info(t, "10.0.0.2", None).ip.as_deref(), Some("10.0.0.2"));
        assert_eq!(info(t, "10.0.0.2", Some("garbage")).ip.as_deref(), Some("10.0.0.2"));
        // An untrusted peer's header is ignored even when trusted proxies are set.
        assert_eq!(info(t, "203.0.113.5", Some("9.9.9.9")).ip.as_deref(), Some("203.0.113.5"));
    }

    #[test]
    fn without_a_peer_there_is_no_address() {
        let t = TrustedProxies::parse("0.0.0.0/0").unwrap();
        assert_eq!(t.client_ip(None, &["1.2.3.4"]), None);
    }

    #[test]
    fn ipv6_counts_per_64() {
        assert_eq!(
            info("", "2001:db8:1:2:aaaa::1", None).limit_key(),
            info("", "2001:db8:1:2:bbbb::9", None).limit_key()
        );
        assert_eq!(info("", "2001:db8:1:2::1", None).limit_key().as_deref(), Some("2001:db8:1:2::/64"));
    }
}
