//! nixontabd: the nixontab server.
//!
//! - `/`              the static site (workbench, unkernel, guest image), cross-origin isolated
//! - `/wisp/`         WISP relay: the VM's TCP connections, over a WebSocket
//! - `/llm-relay/…`   same-origin relay for LLM endpoints without CORS
//! - `/api/…`         the page's (anonymous, for now) user and their secrets, in age
//! - `llm.internal`   in the guest, over WISP: an LLM endpoint with the user's key
//!
//! Later: accounts, per-user configs and builds, binary cache.

mod api;
mod github;
mod llm;
mod policy;
mod relay;
mod secrets;
mod wisp;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Query, State, WebSocketUpgrade};
use axum::response::Response;
use axum::routing::{any, get};
use clap::Parser;
use axum::http::{HeaderName, HeaderValue};
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(version, about = "nixontab server: static site, WISP relay, LLM relay")]
struct Args {
    /// The built site to serve (`nix build .#site`).
    #[arg(long, env = "NIXONTAB_SITE")]
    site: PathBuf,

    /// Address to listen on.
    #[arg(long, env = "NIXONTAB_LISTEN", default_value = "127.0.0.1:8080")]
    listen: SocketAddr,

    /// Hosts the LLM relay may talk to (repeat, or comma separated in the env var).
    #[arg(long = "relay-host", env = "NIXONTAB_RELAY_HOSTS", value_delimiter = ',')]
    relay_hosts: Vec<String>,

    /// Let the VM reach private, loopback and link-local addresses (dev only).
    #[arg(long, env = "NIXONTAB_WISP_ALLOW_PRIVATE")]
    wisp_allow_private: bool,

    /// Accounts (usernames) that are admins: they can list users and act as them.
    #[arg(long = "admin", env = "NIXONTAB_ADMINS", value_delimiter = ',')]
    admins: Vec<String>,

    /// An OAuth App's client id (device flow enabled): "Connect GitHub".
    #[arg(long, env = "NIXONTAB_GITHUB_CLIENT_ID")]
    github_client_id: Option<String>,

    /// Where users and their secrets are kept, and the server's age key.
    #[arg(long, env = "NIXONTAB_STATE", default_value = "nixontab-state")]
    state: PathBuf,
}

#[derive(Clone)]
pub struct AppState {
    pub egress: Arc<policy::Egress>,
    pub relay: Arc<relay::Relay>,
    pub store: Arc<secrets::Store>,
    pub grants: Arc<llm::Grants>,
    pub github: Arc<github::Flows>,
    pub github_client_id: Option<String>,
    pub admins: Arc<Vec<String>>,
    pub http: reqwest::Client,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "nixontabd=info".into()))
        .init();
    let args = Args::parse();

    let state = AppState {
        egress: Arc::new(policy::Egress { allow_private: args.wisp_allow_private }),
        relay: Arc::new(relay::Relay::new(args.relay_hosts.clone())),
        grants: Arc::default(),
        github: Arc::default(),
        github_client_id: args.github_client_id.clone(),
        admins: Arc::new(args.admins.clone()),
        http: reqwest::Client::builder().build().expect("http client"),
        store: Arc::new(secrets::Store::open(&args.state).unwrap_or_else(|e| panic!("state {}: {e}", args.state.display()))),
    };

    let app = api::router()
        .route("/wisp/", get(wisp_upgrade))
        .route("/llm-relay/{host}/{*path}", any(relay::handle))
        .with_state(state)
        // ServeDir answers Range requests: the guest image is read lazily.
        .fallback_service(ServeDir::new(&args.site).append_index_html_on_directories(true))
        // Cross-origin isolation: shared memory, so the kernel gets several CPUs.
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("cross-origin-opener-policy"),
            HeaderValue::from_static("same-origin"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("cross-origin-embedder-policy"),
            HeaderValue::from_static("require-corp"),
        ));

    let listener = tokio::net::TcpListener::bind(args.listen).await.expect("bind");
    tracing::info!("nixontab -> http://{}", args.listen);
    tracing::info!("site: {}", args.site.display());
    if args.relay_hosts.is_empty() {
        tracing::info!("llm relay: disabled (--relay-host / NIXONTAB_RELAY_HOSTS)");
    } else {
        tracing::info!("llm relay: {}", args.relay_hosts.join(", "));
    }
    if args.wisp_allow_private {
        tracing::warn!("wisp: private addresses allowed (dev only)");
    }
    axum::serve(listener, app)
        .with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; })
        .await
        .expect("serve");
}

/// The page's WISP connection; `?grant=` (POST /api/llm/grant) opens llm.internal to it.
async fn wisp_upgrade(
    State(state): State<AppState>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    ws: WebSocketUpgrade,
) -> Response {
    let llm = query.get("grant").and_then(|g| state.grants.get(g)).map(|g| (g, state.http.clone()));
    let session = wisp::Session { egress: state.egress.clone(), llm };
    ws.on_upgrade(move |socket| wisp::serve(socket, session))
}
