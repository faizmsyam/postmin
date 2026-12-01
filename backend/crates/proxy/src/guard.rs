//! SSRF guard: IP classification, a resolving guard, and URL checks for every redirect hop.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};

/// Hostnames allowed to resolve to a private address even in server mode.
///
/// `host.docker.internal` is how a container reaches services on the user's own machine:
/// its address is a private gateway IP, so the range check would reject it. Matching on the
/// *name* keeps the door narrow — an attacker cannot ask for it by IP, and the metadata
/// endpoint stays blocked.
pub fn is_allowlisted_host(host: &str, allow: &BTreeSet<String>) -> bool {
    allow.contains(&host.to_ascii_lowercase())
}

/// Ranges the server mode must never reach: loopback, private, link-local, CGNAT,
/// unique-local, metadata, multicast, unspecified.
pub fn is_blocked(ip: IpAddr) -> bool {
    is_blocked_with(ip, false)
}

/// Same classification, but loopback can be allowed on purpose: an API client whose
/// backend runs on the user's own machine needs `localhost` to work. Private ranges stay
/// blocked in that mode, so this is a narrow door, not a general hole.
pub fn is_blocked_with(ip: IpAddr, allow_loopback: bool) -> bool {
    if allow_loopback && ip.is_loopback() {
        return false;
    }
    if let IpAddr::V6(v6) = ip {
        if let Some(v4) = v6.to_ipv4_mapped() {
            return is_blocked_v4_loop(v4, allow_loopback);
        }
    }
    match ip {
        IpAddr::V4(v4) => is_blocked_v4_loop(v4, allow_loopback),
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // fc00::/7 unique-local
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // fe80::/10 link-local
        }
    }
}

fn is_blocked_v4_loop(ip: Ipv4Addr, allow_loopback: bool) -> bool {
    if allow_loopback && ip.is_loopback() {
        return false;
    }
    is_blocked_v4(ip)
}

fn is_blocked_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local() // 169.254/16, includes 169.254.169.254 metadata
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || o[0] == 0 // 0.0.0.0/8
        || (o[0] == 100 && (64..128).contains(&o[1])) // 100.64/10 CGNAT
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0/24
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // 198.18/15 benchmark
        || o[0] >= 240 // 240/4 reserved + 255.255.255.255
}

#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    #[error("scheme not allowed: {0}")]
    Scheme(String),
    #[error("host not allowed: {0}")]
    Host(String),
    #[error("cannot resolve host: {0}")]
    Resolve(String),
    #[error("host resolves only to blocked addresses: {0}")]
    Blocked(String),
}

/// DNS failure that must not kill a request.
///
/// `EAI_AGAIN` means the resolver was temporarily busy (common right after a container
/// starts, and under concurrency). The pre-flight lookup only exists to classify the address
/// for a good error message; reqwest resolves again when it connects, through the guarded
/// resolver that does the real check. Treating a transient failure as fatal made ordinary
/// public hosts fail with "failed to lookup address information: Try again" while the very
/// same lookup succeeded a second later.
///
/// Detection is message-based because Rust's std discards the `getaddrinfo` code: on macOS
/// `raw_os_error()` is `None`, on musl it varies. The strings come from `gai_strerror`.
fn is_transient(e: &std::io::Error) -> bool {
    if matches!(
        e.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    ) {
        return true;
    }
    if matches!(e.raw_os_error(), Some(-2) | Some(-3)) {
        return true; // EAI_AGAIN / EAI_FAIL on platforms that keep the code
    }
    let msg = e.to_string();
    // glibc: "Temporary failure in name resolution"; musl/BSD: "Try again".
    msg.contains("Try again") || msg.contains("Temporary failure")
}

/// Ports are not restricted: an API client has to reach arbitrary ports (dev servers on
/// 3000/5173/8113, internal tools on 9200). Restricting the IP ranges is what actually
/// stops SSRF pivoting; a port allowlist only annoyed people.
pub fn check_url(
    url: &reqwest::Url,
    allow_private: bool,
    allow_loopback: bool,
    allow_hosts: &BTreeSet<String>,
) -> Result<Vec<SocketAddr>, GuardError> {
    let scheme = url.scheme();
    if scheme != "http" && scheme != "https" {
        return Err(GuardError::Scheme(scheme.to_string()));
    }
    let host = url
        .host_str()
        .ok_or_else(|| GuardError::Host("missing".into()))?;
    let port = url.port_or_known_default().unwrap_or(80);

    // Check the name allowlist before resolving: `host.docker.internal` only resolves inside
    // Docker, so a pre-flight lookup on a dev machine (or in CI) would fail before the
    // allowlist could apply. reqwest resolves it later, where it does exist.
    if is_allowlisted_host(host, allow_hosts) {
        return Ok(Vec::new());
    }

    let addrs: Vec<SocketAddr> = match host.parse::<IpAddr>() {
        Ok(ip) => vec![SocketAddr::new(ip, port)],
        Err(_) => match (host, port).to_socket_addrs() {
            Ok(it) => it.collect(),
            // Transient resolver trouble: let reqwest try. The guarded resolver installed in
            // the client still classifies every address it connects to, so this is not a hole.
            Err(e) if is_transient(&e) => return Ok(Vec::new()),
            Err(e) => return Err(GuardError::Resolve(format!("{host}: {e}"))),
        },
    };
    if allow_private {
        return Ok(addrs);
    }
    let allowed: Vec<SocketAddr> = addrs
        .into_iter()
        .filter(|a| !is_blocked_with(a.ip(), allow_loopback))
        .collect();
    if allowed.is_empty() {
        return Err(GuardError::Blocked(host.to_string()));
    }
    Ok(allowed)
}

/// Resolver installed into reqwest so *every* connection (including ones hyper
/// opens lazily) is filtered. This closes the DNS-rebinding gap that a
/// pre-flight resolution alone leaves open.
pub struct GuardedResolver {
    pub allow_private: bool,
    /// Only loopback opens; private/LAN ranges stay blocked. See `is_blocked_with`.
    pub allow_loopback: bool,
    /// Hostnames whose private resolution is allowed (e.g. `host.docker.internal`).
    pub allow_hosts: std::sync::Arc<std::collections::BTreeSet<String>>,
}

impl reqwest::dns::Resolve for GuardedResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        let allow_private = self.allow_private;
        let allow_loopback = self.allow_loopback;
        let allowlisted = is_allowlisted_host(&host, &self.allow_hosts);
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })?
                .collect();
            let filtered: Vec<SocketAddr> = if allow_private || allowlisted {
                addrs
            } else {
                addrs
                    .into_iter()
                    .filter(|a| !is_blocked_with(a.ip(), allow_loopback))
                    .collect()
            };
            if filtered.is_empty() {
                return Err(format!("{host} resolves only to blocked addresses").into());
            }
            Ok(Box::new(filtered.into_iter()) as Box<dyn Iterator<Item = SocketAddr> + Send>)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Most tests do not care about the host allowlist; this keeps them readable.
    fn check(
        u: &str,
        allow_private: bool,
        allow_loopback: bool,
    ) -> Result<Vec<SocketAddr>, GuardError> {
        let empty = BTreeSet::new();
        check_url(&u.parse().unwrap(), allow_private, allow_loopback, &empty)
    }

    fn check_with_hosts(
        u: &str,
        allow_private: bool,
        allow_loopback: bool,
        hosts: &[&str],
    ) -> Result<Vec<SocketAddr>, GuardError> {
        let set: BTreeSet<String> = hosts.iter().map(|h| h.to_string()).collect();
        check_url(&u.parse().unwrap(), allow_private, allow_loopback, &set)
    }

    #[test]
    fn blocks_internal_ranges() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "255.255.255.255",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(is_blocked(ip.parse().unwrap()), "{ip} must be blocked");
        }
        for ip in ["1.1.1.1", "8.8.8.8", "104.18.43.178", "2606:4700::1111"] {
            assert!(!is_blocked(ip.parse().unwrap()), "{ip} must be allowed");
        }
    }

    #[test]
    fn rejects_scheme_and_private_literal() {
        assert!(matches!(
            check("file:///etc/passwd", false, false),
            Err(GuardError::Scheme(_))
        ));
        assert!(matches!(
            check("http://127.0.0.1:80/x", false, false),
            Err(GuardError::Blocked(_))
        ));
        assert!(check("http://127.0.0.1:80/x", true, true).is_ok());
    }

    #[test]
    fn loopback_is_allowed_only_when_asked() {
        assert!(
            check("http://localhost:5173/api", false, true).is_ok(),
            "localhost harus diizinkan"
        );
        assert!(
            check("http://localhost:5173/api", false, false).is_err(),
            "tanpa allow_loopback tetap ditolak"
        );
        // Narrow door: private LAN stays blocked even with loopback open.
        assert!(check("http://192.168.1.5:8080/", false, true).is_err());
        assert!(check("http://10.0.0.1:3000/", false, true).is_err());
    }

    #[test]
    fn any_port_is_allowed_but_ranges_still_rule() {
        // 8113 and 9200 used to be rejected purely for being off the allowlist.
        for port in [8113u16, 9200, 3000, 6379] {
            let u = format!("http://1.1.1.1:{port}/");
            assert!(
                check(&u, false, true).is_ok(),
                "port {port} harus boleh selama IP publik"
            );
        }
        assert!(
            check("http://127.0.0.1:6379/", false, false).is_err(),
            "loopback tetap butuh izin"
        );
    }

    #[test]
    fn transient_dns_failure_is_not_fatal() {
        // Message-based detection: this is the exact text Rust produces for EAI_AGAIN, and
        // on macOS the raw code is None, so errno alone would miss it.
        let again = std::io::Error::other("failed to lookup address information: Try again");
        assert!(
            is_transient(&again),
            "pesan 'Try again' harus dianggap sementara"
        );

        let glibc = std::io::Error::other(
            "failed to lookup address information: Temporary failure in name resolution",
        );
        assert!(is_transient(&glibc), "pesan glibc juga sementara");

        let nope = std::io::Error::other(
            "failed to lookup address information: nodename nor servname provided, or not known",
        );
        assert!(
            !is_transient(&nope),
            "host yang memang tidak ada bukan transient"
        );

        let refused = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
        assert!(!is_transient(&refused), "error non-DNS bukan transient");
    }

    #[test]
    fn public_host_is_allowed_without_private_mode() {
        // 103.50.218.155 is a real public address that was blocked in the field.
        let u: reqwest::Url = "http://103.50.218.155/".parse().unwrap();
        assert!(check_url(&u, false, true, &BTreeSet::new()).is_ok());
    }

    #[test]
    fn allowlisted_hostname_may_resolve_privately() {
        // host.docker.internal is how a container reaches the host machine; its IP is a
        // private gateway address, so the range check alone would reject it.
        let hosts = ["host.docker.internal"];
        assert!(
            check_with_hosts("http://host.docker.internal:5173/api", false, true, &hosts).is_ok(),
            "host.docker.internal harus lolos"
        );
        // The door is by name only: the same server asked for by IP stays blocked.
        assert!(
            check_with_hosts("http://192.168.65.254:5173/", false, true, &hosts).is_err(),
            "alamat IP privat langsung tetap diblokir"
        );
        // Metadata endpoint is never reachable, allowlist or not.
        assert!(
            check_with_hosts("http://169.254.169.254/latest/", false, true, &hosts).is_err(),
            "metadata cloud tetap diblokir"
        );
        // Case-insensitive: DNS names are.
        assert!(is_allowlisted_host(
            "HOST.Docker.Internal",
            &hosts.iter().map(|h| h.to_string()).collect()
        ));
    }
}
