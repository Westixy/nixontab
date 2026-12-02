//! The VM's LLM endpoint: the guest calls `http://llm.internal/<provider>/…`
//! and never holds the API key. `llm.internal` is LLM_ADDR in the guest's
//! /etc/hosts (core/nix/guest.nix); its TCP connections go out over the page's
//! WISP connection, which carries a grant (`/wisp/?grant=…`), and land here
//! instead of on the network: we add the user's key and forward.
//!
//! - `POST /api/llm/grant` (the page, authenticated): a grant for this
//!   session's WISP connection. Key held by the server: we read the secret
//!   `llm/<provider>` when needed. Key held by the user: the page sends the
//!   values (it decrypted them), kept in memory with the grant only.
//!
//! Providers: `anthropic` (x-api-key), `openai` (Authorization: Bearer).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use bytes::Bytes;
use futures_util::TryStreamExt;
use http_body_util::{BodyExt, Full, StreamBody, combinators::BoxBody};
use hyper::body::{Frame, Incoming};
use serde::Deserialize;
use serde_json::json;

use crate::AppState;
use crate::secrets::{Mode, Store, User};

/// `llm.internal` in the guest: TEST-NET-1, never routed on the Internet.
pub const LLM_ADDR: &str = "192.0.2.80";
const GRANT_TTL: Duration = Duration::from_secs(24 * 3600);
/// The cookie that carries the grant to `/wisp/` (main.rs).
pub const GRANT_COOKIE: &str = "nixontab-grant";

/// The grant a `/wisp/` request carries: its cookie, else `?grant=` (clients
/// that are not a browser: tests under Node or Bun).
pub fn grant_id<'a>(headers: &'a HeaderMap, query: Option<&'a str>) -> Option<&'a str> {
    let cookie = headers
        .get_all("cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == GRANT_COOKIE)
        .map(|(_, v)| v);
    cookie.or(query)
}

struct Provider {
    name: &'static str,
    upstream: &'static str,
    header: &'static str,
    prefix: &'static str,
}

const PROVIDERS: &[Provider] = &[
    Provider { name: "anthropic", upstream: "https://api.anthropic.com", header: "x-api-key", prefix: "" },
    Provider { name: "openai", upstream: "https://api.openai.com", header: "authorization", prefix: "Bearer " },
];

/// Request headers passed upstream (the rest, auth included, is dropped).
const FORWARD: &[&str] = &["content-type", "accept", "anthropic-version", "anthropic-beta", "openai-beta", "user-agent"];

pub struct Grant {
    user: User,
    store: Arc<Store>,
    /// The keys, once read (or given by the page, key held by the user).
    keys: Mutex<HashMap<String, String>>,
    created: Instant,
}

impl Grant {
    fn key(&self, provider: &str) -> Option<String> {
        if let Some(k) = self.keys.lock().unwrap().get(provider) {
            return Some(k.clone());
        }
        if self.user.mode != Mode::Server {
            return None;
        }
        let value = self.store.reveal(&self.user, &format!("llm/{provider}"), "the guest's LLM endpoint").ok()?;
        let key = String::from_utf8(value).ok()?.trim().to_owned();
        self.keys.lock().unwrap().insert(provider.to_owned(), key.clone());
        Some(key)
    }
}

#[derive(Default)]
pub struct Grants {
    map: Mutex<HashMap<String, Arc<Grant>>>,
}

/// Live grants a user may hold (one per tab and boot): past it, the oldest goes.
const GRANTS_PER_USER: usize = 8;
/// An API key's length, at most (the page sends them, key held by the user).
const MAX_KEY: usize = 1024;

impl Grant {
    /// The user this grant (and the WISP connection that carries it) belongs to.
    pub fn user_id(&self) -> &str {
        &self.user.id
    }

    /// The user this grant was made for (as they were then).
    pub fn user(&self) -> &User {
        &self.user
    }
}

impl Grants {
    pub fn get(&self, id: &str) -> Option<Arc<Grant>> {
        let mut map = self.map.lock().unwrap();
        map.retain(|_, g| g.created.elapsed() < GRANT_TTL);
        map.get(id).cloned()
    }

    fn insert(&self, id: String, grant: Grant) {
        let mut map = self.map.lock().unwrap();
        map.retain(|_, g| g.created.elapsed() < GRANT_TTL);
        let mut mine: Vec<(String, Instant)> =
            map.iter().filter(|(_, g)| g.user.id == grant.user.id).map(|(k, g)| (k.clone(), g.created)).collect();
        if mine.len() >= GRANTS_PER_USER {
            mine.sort_by_key(|(_, created)| *created);
            for (k, _) in mine.iter().take(mine.len() + 1 - GRANTS_PER_USER) {
                map.remove(k);
            }
        }
        map.insert(id, Arc::new(grant));
    }
}

#[derive(Deserialize, Default)]
pub struct GrantRequest {
    /// Key held by the user: the values, by provider (anthropic, openai).
    #[serde(default)]
    keys: HashMap<String, String>,
}

pub async fn grant(State(state): State<AppState>, headers: HeaderMap, body: Option<Json<GrantRequest>>) -> Response {
    let token = headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    let Some(user) = token.and_then(|t| state.store.auth(t)) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "no or bad token" }))).into_response();
    };
    let keys = body.map(|b| b.0.keys).unwrap_or_default();
    let keys = keys
        .into_iter()
        .filter(|(p, k)| PROVIDERS.iter().any(|x| x.name == p) && k.len() <= MAX_KEY)
        .collect();
    let id = hex::encode(rand::random::<[u8; 24]>());
    tracing::info!(user = %user.id, "llm: grant for a session");
    let grant = Grant { user, store: state.store.clone(), keys: Mutex::new(keys), created: Instant::now() };
    state.grants.insert(id.clone(), grant);
    // The page's WISP connection carries it as a cookie: never in a URL (logs,
    // the reverse proxy's included). HttpOnly: no script reads it; Strict and
    // the WebSocket's Origin check: no other site's page sends it.
    let secure = if headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https") { "; Secure" } else { "" };
    let cookie = format!("{GRANT_COOKIE}={id}; Path=/wisp/; HttpOnly; SameSite=Strict; Max-Age={}{secure}", GRANT_TTL.as_secs());
    ([("cache-control", "no-store".to_owned()), ("set-cookie", cookie)], Json(json!({ "grant": id }))).into_response()
}

type Body = BoxBody<Bytes, std::io::Error>;

fn text(status: StatusCode, msg: &str) -> hyper::Response<Body> {
    let body = Full::new(Bytes::from(json!({ "error": { "type": "nixontab", "message": msg } }).to_string()))
        .map_err(|never| match never {})
        .boxed();
    hyper::Response::builder().status(status).header("content-type", "application/json").body(body).unwrap()
}

async fn handle(req: hyper::Request<Incoming>, grant: Arc<Grant>, client: reqwest::Client) -> Result<hyper::Response<Body>, std::convert::Infallible> {
    let path = req.uri().path_and_query().map(|p| p.as_str()).unwrap_or("/").to_owned();
    let Some((provider, rest)) = path.trim_start_matches('/').split_once('/').and_then(|(name, rest)| {
        PROVIDERS.iter().find(|p| p.name == name).map(|p| (p, rest))
    }) else {
        return Ok(text(StatusCode::NOT_FOUND, "llm.internal: /anthropic/… or /openai/…"));
    };
    let Some(key) = grant.key(provider.name) else {
        return Ok(text(StatusCode::UNAUTHORIZED, &format!("no secret llm/{} for this user", provider.name)));
    };
    let method = req.method().clone();
    let mut up = client.request(method, format!("{}/{rest}", provider.upstream));
    for (k, v) in req.headers() {
        if FORWARD.contains(&k.as_str()) {
            up = up.header(k, v);
        }
    }
    up = up.header(provider.header, format!("{}{key}", provider.prefix));
    let body = match req.into_body().collect().await {
        Ok(b) => b.to_bytes(),
        Err(_) => return Ok(text(StatusCode::BAD_REQUEST, "request body")),
    };
    let resp = match up.body(body).send().await {
        Ok(r) => r,
        Err(e) => return Ok(text(StatusCode::BAD_GATEWAY, &format!("{}: {e}", provider.name))),
    };
    let mut out = hyper::Response::builder().status(resp.status().as_u16());
    for (k, v) in resp.headers() {
        if matches!(k.as_str(), "content-type" | "request-id" | "x-request-id" | "retry-after") || k.as_str().starts_with("anthropic-") {
            out = out.header(k, v);
        }
    }
    // Streamed back as it comes (server-sent events).
    let stream = resp.bytes_stream().map_ok(Frame::data).map_err(std::io::Error::other);
    Ok(out.body(BodyExt::boxed(StreamBody::new(stream))).unwrap())
}


/// `llm.internal` for nixontab's WISP relay: port 80 served here with the
/// session's grant, any other port refused; every other host is not ours.
pub struct Internal {
    pub grant: Arc<Grant>,
    pub http: reqwest::Client,
}

impl nixontab_relay::wisp::Internal for Internal {
    fn route(
        &self,
        host: &str,
        port: u16,
    ) -> Option<Option<Box<dyn FnOnce(tokio::io::DuplexStream) -> nixontab_relay::wisp::Serving + Send>>> {
        if host != LLM_ADDR {
            return None;
        }
        if port != 80 {
            return Some(None);
        }
        let (grant, http) = (self.grant.clone(), self.http.clone());
        Some(Some(Box::new(move |io| Box::pin(serve(io, grant, http)))))
    }
}

/// Serve one guest TCP connection to llm.internal:80 (HTTP/1.1).
pub async fn serve<S>(io: S, grant: Arc<Grant>, client: reqwest::Client)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Unpin + 'static,
{
    let service = hyper::service::service_fn(move |req| handle(req, grant.clone(), client.clone()));
    if let Err(e) = hyper::server::conn::http1::Builder::new()
        .serve_connection(hyper_util::rt::TokioIo::new(io), service)
        .await
    {
        tracing::debug!("llm.internal: {e}");
    }
}
