//! nixontab-relay: a bare NixOS in a browser tab, served locally.
//!
//! - `/`        a built site (`nix build .#site`: the demo page, unkernel, the
//!              guest image), cross-origin isolated (shared memory: several CPUs)
//! - `/wisp/`   the VM's network (WISP), under the egress policy
//!
//! No accounts: whoever reaches `/wisp/` uses this host's address. It listens
//! on loopback; another address needs `--open-relay`. A distribution
//! (Mowgli) serves the relay behind its own sign-in instead.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{State, WebSocketUpgrade};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use clap::Parser;
use nixontab_relay::{policy, same_origin, wisp};
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(version, about = "nixontab: a bare NixOS in a browser tab (static site + WISP relay)")]
struct Args {
    /// The built site to serve (`nix build .#site`).
    #[arg(long, env = "NIXONTAB_SITE")]
    site: PathBuf,

    /// Address to listen on.
    #[arg(long, env = "NIXONTAB_LISTEN", default_value = "127.0.0.1:8080")]
    listen: SocketAddr,

    /// Listen on a non-loopback address anyway: an open TCP proxy for anyone who reaches it.
    #[arg(long)]
    open_relay: bool,

    /// Ask for these credentials (HTTP Basic, `user:password`) on everything,
    /// the site and /wisp/: then it may listen on any address.
    #[arg(long, env = "NIXONTAB_BASIC_AUTH", hide_env_values = true)]
    basic_auth: Option<String>,

    /// Let the VM reach private, loopback and link-local addresses (dev only).
    #[arg(long, env = "NIXONTAB_WISP_ALLOW_PRIVATE")]
    wisp_allow_private: bool,

    /// More destinations the VM may not reach (CIDR; repeat, or comma separated).
    #[arg(long = "wisp-deny", env = "NIXONTAB_WISP_DENY", value_delimiter = ',')]
    wisp_deny: Vec<ipnet::IpNet>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "nixontab_relay=info".into()))
        .init();
    let args = Args::parse();
    if !args.listen.ip().is_loopback() && !args.open_relay && args.basic_auth.is_none() {
        eprintln!("{}: not loopback; the relay would be open to anyone who reaches it (--basic-auth user:password, or --open-relay to do it anyway)", args.listen);
        std::process::exit(2);
    }
    let mut deny = policy::own_addresses();
    deny.extend(args.wisp_deny.iter().copied());
    let egress = Arc::new(policy::Egress { allow_private: args.wisp_allow_private, deny });

    let app = axum::Router::new()
        .route("/wisp/", get(wisp_upgrade))
        .with_state(egress)
        // ServeDir answers Range requests: the guest image is read lazily.
        .fallback_service(ServeDir::new(&args.site).append_index_html_on_directories(true))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("cross-origin-opener-policy"),
            HeaderValue::from_static("same-origin"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("cross-origin-embedder-policy"),
            HeaderValue::from_static("require-corp"),
        ))
        // Outermost: the credentials, if asked for (a browser sends them again on /wisp/).
        .layer(axum::middleware::from_fn_with_state(
            Arc::new(args.basic_auth.as_deref().map(|c| format!("Basic {}", base64(c.as_bytes())))),
            check_auth,
        ));

    let listener = tokio::net::TcpListener::bind(args.listen).await.expect("bind");
    tracing::info!("nixontab -> http://{} (site: {})", args.listen, args.site.display());
    if args.wisp_allow_private {
        tracing::warn!("wisp: private addresses allowed (dev only)");
    }
    axum::serve(listener, app)
        .with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; })
        .await
        .expect("serve");
}

async fn wisp_upgrade(State(egress): State<Arc<policy::Egress>>, headers: axum::http::HeaderMap, ws: WebSocketUpgrade) -> Response {
    if !same_origin(&headers) {
        return (StatusCode::FORBIDDEN, "cross-site WebSocket refused\n").into_response();
    }
    let session = wisp::Session { egress, internal: None };
    ws.on_upgrade(move |socket| wisp::serve(socket, session))
}

/// HTTP Basic: the expected `Authorization` header, or none asked for.
async fn check_auth(
    State(expected): State<Arc<Option<String>>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    if let Some(want) = expected.as_deref() {
        let got = req.headers().get(axum::http::header::AUTHORIZATION).and_then(|v| v.to_str().ok());
        if !got.is_some_and(|g| constant_eq(g.as_bytes(), want.as_bytes())) {
            return (
                StatusCode::UNAUTHORIZED,
                [(axum::http::header::WWW_AUTHENTICATE, "Basic realm=\"nixontab\", charset=\"UTF-8\"")],
                "credentials needed\n",
            )
                .into_response();
        }
    }
    next.run(req).await
}

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

fn base64(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in input.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() { out.push(T[(n >> (18 - 6 * i)) as usize & 63] as char) } else { out.push('=') }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(super::base64(b"user:pass"), "dXNlcjpwYXNz");
        assert_eq!(super::base64(b"a"), "YQ==");
        assert_eq!(super::base64(b"ab"), "YWI=");
    }
}
