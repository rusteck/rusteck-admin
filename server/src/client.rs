//! Who is calling: client IP and user agent.

use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{Extensions, HeaderMap, header::USER_AGENT, request::Parts},
};

#[derive(Clone, Debug, Default)]
pub struct ClientInfo {
    /// For logs: the first `X-Forwarded-For` hop, else the socket address. The caller can forge it.
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    /// For rate limits: see [`ClientInfo::limit_key`].
    limit_ip: Option<IpAddr>,
}

impl ClientInfo {
    /// Prefers the first `X-Forwarded-For` hop (set by a reverse proxy) over the socket address.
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
        let ip = forwarded.first().map(|v| (*v).to_owned()).or_else(|| peer.map(|p| p.to_string()));
        let user_agent = headers.get(USER_AGENT).and_then(|v| v.to_str().ok()).map(String::from);
        Self { ip, user_agent, limit_ip: limit_ip(peer, &forwarded) }
    }

    /// The address to rate-limit by, harder to forge than [`ClientInfo::ip`]; `None` when unknown.
    ///
    /// No trusted-proxy list is configured, so: a peer on a public address talks to us directly and
    /// its `X-Forwarded-For` is ignored. A peer on a private or loopback address is taken for our
    /// reverse proxy, and the hop it appended (the last one) is used: a client can only prepend
    /// hops. IPv6 addresses count per /64, the block one host usually gets.
    pub fn limit_key(&self) -> Option<String> {
        self.limit_ip.map(|ip| match ip {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => {
                let s = v6.segments();
                format!("{}/64", Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        })
    }
}

fn limit_ip(peer: Option<IpAddr>, forwarded: &[&str]) -> Option<IpAddr> {
    let last_hop = || forwarded.last().and_then(|v| v.parse::<IpAddr>().ok());
    match peer.map(|p| p.to_canonical()) {
        Some(p) if !is_internal(p) => Some(p),
        Some(p) => last_hop().or(Some(p)),
        // No socket address (in-process calls): all there is.
        None => last_hop(),
    }
    .map(|ip| ip.to_canonical())
}

fn is_internal(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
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

    fn info(peer: &str, xff: Option<&str>) -> ClientInfo {
        let mut headers = HeaderMap::new();
        if let Some(v) = xff {
            headers.insert("x-forwarded-for", v.parse().unwrap());
        }
        let mut ext = Extensions::new();
        ext.insert(ConnectInfo(SocketAddr::new(peer.parse().unwrap(), 1234)));
        ClientInfo::from_parts(&headers, &ext)
    }

    #[test]
    fn direct_clients_cannot_forge_their_limit_key() {
        let c = info("203.0.113.9", Some("1.2.3.4"));
        assert_eq!(c.ip.as_deref(), Some("1.2.3.4"), "logs keep the forwarded address");
        assert_eq!(c.limit_key().as_deref(), Some("203.0.113.9"));
        assert_eq!(info("::ffff:203.0.113.9", None).limit_key().as_deref(), Some("203.0.113.9"));
    }

    #[test]
    fn behind_a_proxy_the_appended_hop_counts() {
        assert_eq!(info("10.0.0.2", Some("6.6.6.6, 198.51.100.7")).limit_key().as_deref(), Some("198.51.100.7"));
        assert_eq!(info("127.0.0.1", None).limit_key().as_deref(), Some("127.0.0.1"));
        assert_eq!(info("172.17.0.1", Some("garbage")).limit_key().as_deref(), Some("172.17.0.1"));
    }

    #[test]
    fn ipv6_counts_per_64() {
        assert_eq!(info("2001:db8:1:2:aaaa::1", None).limit_key(), info("2001:db8:1:2:bbbb::9", None).limit_key());
        assert_eq!(info("2001:db8:1:2::1", None).limit_key().as_deref(), Some("2001:db8:1:2::/64"));
    }
}
