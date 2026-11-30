//! Where the VM may connect. The WISP relay is a TCP proxy: without a policy
//! it would open the server's own network (loopback services, the cloud
//! metadata endpoint, the LAN) to anyone with a browser tab.

use std::net::IpAddr;

use ipnet::IpNet;

pub struct Egress {
    /// Dev only: allow private/loopback/link-local destinations.
    pub allow_private: bool,
}

/// Ports never relayed (SMTP: spam).
const BLOCKED_PORTS: &[u16] = &[25];

const DENIED_NETS: &[&str] = &[
    "0.0.0.0/8",        // "this network"
    "10.0.0.0/8",       // private
    "100.64.0.0/10",    // carrier-grade NAT
    "127.0.0.0/8",      // loopback
    "169.254.0.0/16",   // link-local, cloud metadata (169.254.169.254)
    "172.16.0.0/12",    // private
    "192.0.0.0/24",     // IETF protocol assignments
    "192.168.0.0/16",   // private
    "198.18.0.0/15",    // benchmarking
    "224.0.0.0/4",      // multicast
    "240.0.0.0/4",      // reserved, broadcast
    "::/128",           // unspecified
    "::1/128",          // loopback
    "::ffff:0:0/96",    // IPv4-mapped: checked as IPv4 instead
    "fc00::/7",         // unique local
    "fe80::/10",        // link-local
    "ff00::/8",         // multicast
];

impl Egress {
    pub fn port_allowed(&self, port: u16) -> bool {
        port != 0 && !BLOCKED_PORTS.contains(&port)
    }

    pub fn addr_allowed(&self, ip: IpAddr) -> bool {
        if self.allow_private {
            return true;
        }
        let ip = match ip {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v6)),
            v4 => v4,
        };
        !DENIED_NETS
            .iter()
            .filter_map(|n| n.parse::<IpNet>().ok())
            .any(|net| net.contains(&ip))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denies_internal_destinations() {
        let e = Egress { allow_private: false };
        for ip in ["127.0.0.1", "10.1.2.3", "192.168.1.1", "169.254.169.254", "172.20.0.1", "::1", "fe80::1", "::ffff:127.0.0.1"] {
            assert!(!e.addr_allowed(ip.parse().unwrap()), "{ip} should be denied");
        }
        for ip in ["140.82.121.4", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(e.addr_allowed(ip.parse().unwrap()), "{ip} should be allowed");
        }
        assert!(!e.port_allowed(25));
        assert!(e.port_allowed(443));
    }
}
