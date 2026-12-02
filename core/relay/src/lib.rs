//! nixontab's relay: unkernel's network device (a `wisp` backend) runs a
//! TCP/IP stack in the browser and hands each guest TCP connection to this
//! WISP v1 server, which opens it on the Internet under an egress policy.
//!
//! - [`wisp::serve`]: one WebSocket, the VM's connections multiplexed
//! - [`policy::Egress`]: where the VM may connect (never the server's own
//!   network: loopback, private ranges, the cloud metadata endpoint…)
//! - [`wisp::Internal`]: hosts a distribution serves itself (Mowgli's
//!   `llm.internal`), over an in-memory pipe
//!
//! A relay is a TCP proxy: whoever reaches it uses the server's address.
//! Put it behind an authentication (Mowgli: a grant per signed-in user) or
//! on loopback (the `nixontab-relay` binary's default).

pub mod policy;
pub mod wisp;

use axum::http::{HeaderMap, header};

/// The `Origin` (if any) names this very host: a WebSocket from another site is refused.
pub fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else { return true };
    let Some(host) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else { return false };
    let Ok(origin) = origin.to_str() else { return false };
    let Some((_, rest)) = origin.split_once("://") else { return false };
    rest.trim_end_matches('/').eq_ignore_ascii_case(host)
}
