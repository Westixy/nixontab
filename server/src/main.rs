//! nixontabd: the nixontab server.
//!
//! - `/`              the static site (workbench, unkernel, guest image), cross-origin isolated
//! - `/wisp/`         WISP relay: the VM's TCP connections, over a WebSocket
//! - `/llm-relay/…`   same-origin relay for LLM endpoints without CORS
//! - `/api/…`         the page's (anonymous, for now) user and their secrets, in age
//! - `p<port>-<token>.<host>`  a web server in the VM, on its own origin (proxy.rs)
//! - `llm.internal`   in the guest, over WISP: an LLM endpoint with the user's key
//!
//! Later: accounts, per-user configs and builds, binary cache.

mod api;
mod catalog;
mod github;
mod limits;
mod llm;
mod proxy;
mod relay;
mod secrets;
mod settings;

use std::net::SocketAddr;

use nixontab_relay::{policy, wisp};
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Query, State, WebSocketUpgrade};
use axum::response::Response;
use axum::routing::{any, get, post};
use clap::Parser;
use axum::http::{HeaderName, HeaderValue};
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(version, about = "nixontab server: static site, WISP relay, LLM relay")]
struct Args {
    /// The built site to serve (`nix build .#site`).
    #[arg(long, env = "NIXONTAB_SITE", required_unless_present = "create_user")]
    site: Option<PathBuf>,

    /// Address to listen on.
    #[arg(long, env = "NIXONTAB_LISTEN", default_value = "127.0.0.1:8080")]
    listen: SocketAddr,

    /// Hosts the LLM relay may talk to (repeat, or comma separated in the env var).
    #[arg(long = "relay-host", env = "NIXONTAB_RELAY_HOSTS", value_delimiter = ',')]
    relay_hosts: Vec<String>,

    /// Let the VM reach private, loopback and link-local addresses (dev only).
    #[arg(long, env = "NIXONTAB_WISP_ALLOW_PRIVATE")]
    wisp_allow_private: bool,

    /// More destinations the VM may not reach (CIDR; repeat, or comma separated):
    /// the host's public address when it is not on an interface (1:1 NAT),
    /// neighbours' addresses. The host's own outgoing addresses are always denied.
    #[arg(long = "wisp-deny", env = "NIXONTAB_WISP_DENY", value_delimiter = ',')]
    wisp_deny: Vec<ipnet::IpNet>,

    /// Behind a reverse proxy on this host (Caddy): the client's address is the
    /// last hop of X-Forwarded-For, for the rate limits.
    #[arg(long, env = "NIXONTAB_BEHIND_PROXY")]
    behind_proxy: bool,

    /// The site's Content-Security-Policy ("" for none). Scripts only from the
    /// site (and the kernel's JIT: wasm-unsafe-eval), never inline or eval'd;
    /// network to the site and to HTTPS endpoints (the page's LLM providers);
    /// frames from guest services (port proxy, their own origins).
    #[arg(long, env = "NIXONTAB_CSP", default_value = DEFAULT_CSP)]
    csp: String,

    /// Accounts (usernames) that are admins: they can list users and act as them.
    /// These names are reserved: nobody can register them from the web;
    /// create them here with --create-user.
    #[arg(long = "admin", env = "NIXONTAB_ADMINS", value_delimiter = ',')]
    admins: Vec<String>,

    /// An OAuth App's client id (device flow enabled): "Connect GitHub".
    #[arg(long, env = "NIXONTAB_GITHUB_CLIENT_ID")]
    github_client_id: Option<String>,

    /// Create an account with this username (its password from NIXONTAB_PASSWORD,
    /// else the first line of stdin), then exit. The way to create an admin.
    #[arg(long, value_name = "USERNAME")]
    create_user: Option<String>,

    /// Who may reach the Internet from their machine (the WISP relay): `granted`,
    /// the admins and the users an admin granted it to (Admin, Network); `all`,
    /// everyone (local development). The others keep the internal hosts (llm.internal).
    #[arg(long, env = "NIXONTAB_NETWORK", value_enum, default_value_t = Network::Granted)]
    network: Network,

    /// Where users and their secrets are kept, and the server's age key.
    #[arg(long, env = "NIXONTAB_STATE", default_value = "nixontab-state")]
    state: PathBuf,
}

const DEFAULT_CSP: &str = "default-src 'self'; \
script-src 'self' 'wasm-unsafe-eval' blob:; worker-src 'self' blob:; \
style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; font-src 'self' data:; media-src 'self' data: blob:; \
connect-src 'self' https: wss: ws://localhost:* ws://127.0.0.1:* http://localhost:* http://127.0.0.1:*; \
frame-src 'self' https: http:; \
object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'self'";

#[derive(Clone, Copy, Debug, PartialEq, clap::ValueEnum)]
enum Network {
    Granted,
    All,
}

#[derive(Clone)]
pub struct AppState {
    pub egress: Arc<policy::Egress>,
    pub relay: Arc<relay::Relay>,
    pub store: Arc<secrets::Store>,
    pub grants: Arc<llm::Grants>,
    pub github: Arc<github::Flows>,
    pub proxies: Arc<proxy::Proxies>,
    /// The modules' manifests (`<site>/modules/`); None: not found (the modules API refuses to save).
    pub catalog: Option<Arc<catalog::Catalog>>,
    pub github_client_id: Option<String>,
    pub admins: Arc<Vec<String>>,
    pub http: reqwest::Client,
    pub limits: Arc<limits::Limits>,
    /// `--network all`: every machine may reach the Internet.
    pub network_all: bool,
    /// What a machine not allowed out may reach: nothing (its internal hosts only).
    pub no_egress: Arc<policy::Egress>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "nixontabd=info".into()))
        .init();
    let args = Args::parse();
    if let Some(name) = &args.create_user {
        create_user(&args.state, name);
        return;
    }
    let site = args.site.clone().expect("--site");

    let mut deny = policy::own_addresses();
    deny.extend(args.wisp_deny.iter().copied());
    tracing::info!("wisp: denied besides private ranges: {}", deny.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", "));
    let state = AppState {
        egress: Arc::new(policy::Egress { allow_private: args.wisp_allow_private, deny }),
        relay: Arc::new(relay::Relay::new(args.relay_hosts.clone())),
        grants: Arc::default(),
        github: Arc::default(),
        proxies: Arc::default(),
        catalog: match catalog::Catalog::load(&site.join("modules")) {
            Ok(c) => {
                tracing::info!("modules: {} manifests", c.manifests.len());
                Some(Arc::new(c))
            }
            Err(e) => {
                tracing::warn!("modules: no catalogue ({e}); module configurations cannot be saved");
                None
            }
        },
        github_client_id: args.github_client_id.clone(),
        admins: Arc::new(args.admins.clone()),
        // No overall timeout: LLM answers stream for minutes. A stalled upstream is cut by read_timeout.
        http: reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .read_timeout(std::time::Duration::from_secs(300))
            .build()
            .expect("http client"),
        store: Arc::new(secrets::Store::open(&args.state).unwrap_or_else(|e| panic!("state {}: {e}", args.state.display()))),
        limits: Arc::new(limits::Limits::new(args.behind_proxy)),
        network_all: args.network == Network::All,
        no_egress: Arc::new(policy::Egress { allow_private: false, deny: vec!["0.0.0.0/0".parse().unwrap(), "::/0".parse().unwrap()] }),
    };

    // An empty --csp: an empty header, i.e. no policy.
    let csp = HeaderValue::from_str(&args.csp).expect("--csp: a header value");
    if args.csp.is_empty() {
        tracing::warn!("csp: none (--csp \"\")");
    }
    let app = api::router()
        .route("/wisp/", get(wisp_upgrade))
        .route("/llm-relay/{host}/{*path}", any(relay::handle))
        .route("/api/proxy", post(proxy::open))
        .route("/api/proxy/{ticket}/control", get(proxy::control))
        .route("/api/proxy/{ticket}/conn/{id}", get(proxy::conn))
        .with_state(state.clone())
        // ServeDir answers Range requests: the guest image is read lazily.
        .fallback_service(ServeDir::new(&site).append_index_html_on_directories(true))
        // Cross-origin isolation: shared memory, so the kernel gets several CPUs.
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("cross-origin-opener-policy"),
            HeaderValue::from_static("same-origin"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("cross-origin-embedder-policy"),
            HeaderValue::from_static("require-corp"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-content-type-options"),
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("referrer-policy"),
            HeaderValue::from_static("same-origin"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("content-security-policy"),
            csp,
        ))
        // Outermost: requests for a guest's web server (p<port>-<token>.<host>) skip the site.
        .layer(axum::middleware::from_fn_with_state(state, proxy::middleware));

    let listener = tokio::net::TcpListener::bind(args.listen).await.expect("bind");
    tracing::info!("nixontab -> http://{}", args.listen);
    tracing::info!("site: {}", site.display());
    if args.relay_hosts.is_empty() {
        tracing::info!("llm relay: disabled (--relay-host / NIXONTAB_RELAY_HOSTS)");
    } else {
        tracing::info!("llm relay: {}", args.relay_hosts.join(", "));
    }
    tracing::info!("network: {}", if args.network == Network::All { "every machine (--network all)" } else { "admins and the users they grant it to" });
    if args.wisp_allow_private {
        tracing::warn!("wisp: private addresses allowed (dev only)");
    }
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; })
        .await
        .expect("serve");
}

/// The page's WISP connection. It needs a grant (its cookie, or `?grant=`, from the
/// authenticated `POST /api/llm/grant`): it names the user (a few connections
/// each) and opens llm.internal. Without one, no relay: it would be an open
/// TCP proxy for anyone who reaches the server.
async fn wisp_upgrade(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<std::collections::HashMap<String, String>>,
    ws: WebSocketUpgrade,
) -> Response {
    use axum::response::IntoResponse;
    if !limits::same_origin(&headers) {
        return limits::cross_site();
    }
    let Some(grant) = llm::grant_id(&headers, query.get("grant").map(String::as_str)).and_then(|g| state.grants.get(g)) else {
        return (axum::http::StatusCode::UNAUTHORIZED, "wisp: a grant is needed (POST /api/llm/grant)\n").into_response();
    };
    let Some(guard) = state.limits.wisp_open(grant.user_id()) else {
        return limits::too_many("network connections (close another tab)");
    };
    // The Internet, or only the internal hosts (decided now: an admin may have changed it).
    let egress = if api::network_allowed(&state, grant.user()) { state.egress.clone() } else { state.no_egress.clone() };
    let internal: Arc<dyn wisp::Internal> = Arc::new(llm::Internal { grant, http: state.http.clone() });
    let session = wisp::Session { egress, internal: Some(internal) };
    ws.on_upgrade(move |socket| async move {
        wisp::serve(socket, session).await;
        drop(guard);
    })
}

/// `--create-user`: an account made on the server (an admin), not from the web.
fn create_user(state: &std::path::Path, name: &str) {
    let password = std::env::var("NIXONTAB_PASSWORD").ok().unwrap_or_else(|| {
        eprint!("password for {name}: ");
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).expect("stdin");
        line.trim_end_matches(['\r', '\n']).to_owned()
    });
    let store = secrets::Store::open(state).unwrap_or_else(|e| panic!("state {}: {e}", state.display()));
    let (mut user, _) = store.create_user().unwrap_or_else(|e| panic!("{e}"));
    match store.register(&mut user, name.trim(), &password) {
        Ok(()) => println!("created {name} ({})", user.id),
        Err(e) => {
            eprintln!("{name}: {e}");
            std::process::exit(1);
        }
    }
}
