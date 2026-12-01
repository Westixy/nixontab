//! Port proxy: a web server in the VM (127.0.0.1:<port> in the guest) on its
//! own origin, `p<port>-<token>.<the site's host>`, so a guest app never runs
//! on nixontab's origin (doc/functionnalities/port-proxy.md).
//!
//!   browser ──HTTP── nixontabd ──WebSocket── the page ──kernel.connect(port)── guest
//!
//! - `POST /api/proxy {port}` (Bearer): `{ url, ticket }`. The token in the
//!   host name is the capability to reach that port; the ticket (not in any
//!   URL a guest app sees) is the page's.
//! - `GET /api/proxy/{ticket}/control` (WebSocket): the page's control line.
//!   For each connection the server sends `{"open":"<id>"}`; the proxy lives
//!   as long as this line (the tab).
//! - `GET /api/proxy/{ticket}/conn/{id}` (WebSocket): the page pipes it to
//!   `kernel.connect(port)`: raw bytes both ways (binary messages).
//!
//! Requests on a proxy host are sent over that stream with hyper's client
//! (HTTP/1.1, upgrades included: WebSocket and SSE work).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Request, State, WebSocketUpgrade};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

use crate::AppState;

/// How long the page has to open a connection's stream.
const OPEN_TIMEOUT: Duration = Duration::from_secs(15);
/// Most proxies a user may have open at once.
const MAX_PER_USER: usize = 16;
/// How long the page has to connect a new proxy's control line.
const CONTROL_TIMEOUT: Duration = Duration::from_secs(60);

struct Proxy {
    user: String,
    port: u16,
    token: String,
    /// The page's control line, once it is connected.
    control: Mutex<Option<mpsc::UnboundedSender<String>>>,
    /// Connections waiting for the page's stream, by id.
    pending: Mutex<HashMap<String, oneshot::Sender<WebSocket>>>,
}

#[derive(Default)]
pub struct Proxies {
    by_token: Mutex<HashMap<String, Arc<Proxy>>>,
    by_ticket: Mutex<HashMap<String, Arc<Proxy>>>,
}

impl Proxies {
    fn remove(&self, p: &Proxy) {
        self.by_token.lock().unwrap().remove(&p.token);
        self.by_ticket.lock().unwrap().retain(|_, q| q.token != p.token);
    }
}

/// `p<port>-<token>` from a Host header (`p3000-ab12….localhost:8080`).
fn parse_host(host: &str) -> Option<(u16, &str)> {
    let label = host.split('.').next()?;
    let rest = label.strip_prefix('p')?;
    let (port, token) = rest.split_once('-')?;
    let port: u16 = port.parse().ok().filter(|p| *p > 0)?;
    (token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())).then_some((port, token))
}

/// `127.0.0.1:8080`, `[::1]:8080`: no subdomain possible.
fn is_ip(host: &str) -> bool {
    let name = host.rsplit_once(':').filter(|(h, p)| !h.ends_with(':') && p.bytes().all(|b| b.is_ascii_digit())).map_or(host, |(h, _)| h);
    name.trim_start_matches('[').trim_end_matches(']').parse::<std::net::IpAddr>().is_ok()
}

/// The site's host with a proxy label in front: `localhost:8080` → `p3000-tok.localhost:8080`.
fn proxy_host(site_host: &str, port: u16, token: &str) -> String {
    format!("p{port}-{token}.{site_host}")
}

#[derive(Deserialize)]
pub struct OpenRequest {
    port: u16,
}

/// `POST /api/proxy {port}`: a new proxy for this user's VM.
pub async fn open(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<OpenRequest>) -> Response {
    let token = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    let Some(user) = token.and_then(|t| state.store.auth(t)) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "no or bad token" }))).into_response();
    };
    if req.port == 0 {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "port: 1 to 65535" }))).into_response();
    }
    let Some(site_host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()).filter(|h| parse_host(h).is_none()) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "no Host" }))).into_response();
    };
    if is_ip(site_host) {
        let msg = "guest services need a host name (open the site at localhost or its domain, not an IP address)";
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response();
    }
    let proxies = &state.proxies;
    let open = proxies.by_token.lock().unwrap().values().filter(|p| p.user == user.id).count();
    if open >= MAX_PER_USER {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": "too many open guest ports" }))).into_response();
    }
    let token = hex::encode(rand::random::<[u8; 16]>());
    let ticket = hex::encode(rand::random::<[u8; 24]>());
    let proxy = Arc::new(Proxy {
        user: user.id.clone(),
        port: req.port,
        token: token.clone(),
        control: Mutex::new(None),
        pending: Mutex::default(),
    });
    proxies.by_token.lock().unwrap().insert(token.clone(), proxy.clone());
    proxies.by_ticket.lock().unwrap().insert(ticket.clone(), proxy.clone());
    // A page that never connects its control line: the proxy goes.
    let orphan = state.proxies.clone();
    tokio::spawn(async move {
        tokio::time::sleep(CONTROL_TIMEOUT).await;
        if proxy.control.lock().unwrap().is_none() {
            orphan.remove(&proxy);
        }
    });
    tracing::info!(user = %user.id, port = req.port, "proxy: open");
    let scheme = if headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https") { "https" } else { "http" };
    let url = format!("{scheme}://{}/", proxy_host(site_host, req.port, &token));
    ([("cache-control", "no-store")], Json(json!({ "url": url, "ticket": ticket }))).into_response()
}

/// `GET /api/proxy/{ticket}/control`: the page's control line.
pub async fn control(State(state): State<AppState>, headers: HeaderMap, Path(ticket): Path<String>, ws: WebSocketUpgrade) -> Response {
    if !crate::limits::same_origin(&headers) {
        return crate::limits::cross_site();
    }
    let Some(proxy) = state.proxies.by_ticket.lock().unwrap().get(&ticket).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    ws.on_upgrade(move |socket| async move {
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        *proxy.control.lock().unwrap() = Some(tx);
        let (mut sink, mut stream) = socket.split();
        loop {
            tokio::select! {
                out = rx.recv() => match out {
                    Some(text) => if sink.send(Message::Text(text.into())).await.is_err() { break },
                    None => break,
                },
                msg = stream.next() => match msg {
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    _ => {}
                },
            }
        }
        tracing::info!(user = %proxy.user, port = proxy.port, "proxy: closed");
        state.proxies.remove(&proxy);
    })
}

/// `GET /api/proxy/{ticket}/conn/{id}`: a connection's stream from the page.
pub async fn conn(State(state): State<AppState>, headers: HeaderMap, Path((ticket, id)): Path<(String, String)>, ws: WebSocketUpgrade) -> Response {
    if !crate::limits::same_origin(&headers) {
        return crate::limits::cross_site();
    }
    let Some(proxy) = state.proxies.by_ticket.lock().unwrap().get(&ticket).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(waiting) = proxy.pending.lock().unwrap().remove(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    ws.on_upgrade(move |socket| async move {
        let _ = waiting.send(socket);
    })
}

/// Ask the page for a stream to the guest's port; bridged to a tokio duplex.
async fn stream(proxy: &Proxy) -> Result<tokio::io::DuplexStream, String> {
    let id = hex::encode(rand::random::<[u8; 12]>());
    let (tx, rx) = oneshot::channel();
    proxy.pending.lock().unwrap().insert(id.clone(), tx);
    let sent = proxy.control.lock().unwrap().as_ref().is_some_and(|c| c.send(json!({ "open": id }).to_string()).is_ok());
    if !sent {
        proxy.pending.lock().unwrap().remove(&id);
        return Err("the page that runs this VM is not connected".into());
    }
    let ws = match tokio::time::timeout(OPEN_TIMEOUT, rx).await {
        Ok(Ok(ws)) => ws,
        _ => {
            proxy.pending.lock().unwrap().remove(&id);
            return Err("the page did not open the connection".into());
        }
    };
    let (ours, theirs) = tokio::io::duplex(256 * 1024);
    tokio::spawn(pump(ws, ours));
    Ok(theirs)
}

/// WebSocket (binary messages) ⇄ byte stream. A close or a text message from
/// the page ends it (the page sends its error as the close reason).
async fn pump(ws: WebSocket, io: tokio::io::DuplexStream) {
    let (mut sink, mut stream) = ws.split();
    let (mut rd, mut wr) = tokio::io::split(io);
    let up = async {
        while let Some(Ok(msg)) = stream.next().await {
            match msg {
                Message::Binary(b) => if wr.write_all(&b).await.is_err() { break },
                Message::Close(_) => break,
                _ => {}
            }
        }
        let _ = wr.shutdown().await;
    };
    let down = async {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match rd.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => if sink.send(Message::Binary(bytes::Bytes::copy_from_slice(&buf[..n]))).await.is_err() { break },
            }
        }
        let _ = sink.send(Message::Close(None)).await;
    };
    tokio::join!(up, down);
}

fn bad_gateway(msg: &str) -> Response {
    (StatusCode::BAD_GATEWAY, [(header::CONTENT_TYPE, "text/plain; charset=utf-8")], format!("nixontab: {msg}\n")).into_response()
}

/// Outermost layer: a request on a proxy host goes to the guest, the rest to the site.
pub async fn middleware(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let Some((port, token)) = host.as_deref().and_then(parse_host) else {
        return next.run(req).await;
    };
    let proxy = state.proxies.by_token.lock().unwrap().get(token).cloned();
    let Some(proxy) = proxy.filter(|p| p.port == port) else {
        return (StatusCode::NOT_FOUND, "nixontab: no such guest service (closed, or the tab is gone)\n").into_response();
    };
    let secure = req.headers().get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https");
    let mut req = req;
    strip_credentials(req.headers_mut());
    let mut resp = match forward(&proxy, req).await {
        Ok(r) => r,
        Err(e) => bad_gateway(&e),
    };
    // Shown in a frame of the cross-origin isolated page (COEP require-corp).
    let h = resp.headers_mut();
    h.insert("cross-origin-embedder-policy", HeaderValue::from_static("require-corp"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static("cross-origin"));
    // The host name is the capability: never sent on to other sites.
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    host_only_cookies(h);
    // An app that refuses frames (X-Frame-Options, CSP frame-ancestors: IronClaw's
    // WebUI) may be framed by the user's own page, and only by it.
    let site = host.as_deref().and_then(|h| h.split_once('.')).map(|(_, rest)| format!("{}://{rest}", if secure { "https" } else { "http" }));
    if let Some(site) = site {
        h.remove("x-frame-options");
        let csp: Vec<HeaderValue> = h.get_all("content-security-policy").iter().cloned().collect();
        h.remove("content-security-policy");
        for v in csp {
            let rewritten = v.to_str().map(|s| frame_ancestors(s, &site)).unwrap_or_default();
            if let Ok(v) = HeaderValue::from_str(&rewritten) {
                h.append("content-security-policy", v);
            }
        }
    }
    resp
}

/// What the browser adds for the site, not for a guest app: the reverse
/// proxy's basic-auth credentials (Caddy) and proxy credentials. A guest app
/// gets the requests' own cookies (its origin's), never these.
fn strip_credentials(h: &mut HeaderMap) {
    let basic = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).is_some_and(|v| v.len() >= 6 && v[..6].eq_ignore_ascii_case("basic "));
    if basic {
        h.remove(header::AUTHORIZATION);
    }
    h.remove(header::PROXY_AUTHORIZATION);
}

/// A guest app's cookies stay on its own host: a `Domain=` attribute would
/// set them for the parent domain (the site, its neighbours: cookie tossing).
fn host_only_cookies(h: &mut HeaderMap) {
    let cookies: Vec<HeaderValue> = h.get_all(header::SET_COOKIE).iter().cloned().collect();
    if cookies.is_empty() {
        return;
    }
    h.remove(header::SET_COOKIE);
    for v in cookies {
        let Ok(s) = v.to_str() else { continue };
        let kept: Vec<&str> = s.split(';').filter(|attr| !attr.trim_start().to_ascii_lowercase().starts_with("domain=")).collect();
        if let Ok(v) = HeaderValue::from_str(&kept.join(";")) {
            h.append(header::SET_COOKIE, v);
        }
    }
}

/// A CSP with its frame-ancestors (if any) set to the site's origin only.
fn frame_ancestors(csp: &str, site: &str) -> String {
    csp.split(';')
        .map(|d| if d.trim_start().to_ascii_lowercase().starts_with("frame-ancestors") { format!(" frame-ancestors {site}") } else { d.to_owned() })
        .collect::<Vec<_>>()
        .join(";")
}

async fn forward(proxy: &Proxy, mut req: Request) -> Result<Response, String> {
    let io = stream(proxy).await?;
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(io))
        .await
        .map_err(|e| format!("guest port {}: {e}", proxy.port))?;
    tokio::spawn(async move {
        let _ = conn.with_upgrades().await;
    });
    let upgrade = req.headers().contains_key(header::UPGRADE).then(|| hyper::upgrade::on(&mut req));
    let mut resp = sender
        .send_request(req)
        .await
        .map_err(|e| format!("nothing answers on port {} in the VM ({e})", proxy.port))?;
    if resp.status() == StatusCode::SWITCHING_PROTOCOLS {
        if let Some(client_side) = upgrade {
            let guest_side = hyper::upgrade::on(&mut resp);
            tokio::spawn(async move {
                if let (Ok(a), Ok(b)) = (client_side.await, guest_side.await) {
                    let _ = tokio::io::copy_bidirectional(&mut TokioIo::new(a), &mut TokioIo::new(b)).await;
                }
            });
        }
    }
    Ok(resp.map(Body::new))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        let t = "0123456789abcdef0123456789abcdef";
        assert_eq!(parse_host(&format!("p3000-{t}.localhost:8080")), Some((3000, t)));
        assert_eq!(parse_host(&format!("p3000-{t}.nixontab.example")), Some((3000, t)));
        assert_eq!(parse_host("localhost:8080"), None);
        assert_eq!(parse_host(&format!("p0-{t}.localhost")), None);
        assert_eq!(parse_host(&format!("p70000-{t}.localhost")), None);
        assert_eq!(parse_host("p3000-short.localhost"), None);
        assert_eq!(parse_host(&format!("p3000-{}.localhost", t.to_uppercase())), None);
        assert!(is_ip("127.0.0.1:8080") && is_ip("[::1]:8080") && is_ip("10.0.0.1"));
        assert!(!is_ip("localhost:8080") && !is_ip("nixontab.example"));
        assert_eq!(proxy_host("localhost:8080", 3000, t), format!("p3000-{t}.localhost:8080"));
        assert_eq!(frame_ancestors("default-src 'self'; frame-ancestors 'none'; base-uri 'self'", "https://mowgli.example"),
            "default-src 'self'; frame-ancestors https://mowgli.example; base-uri 'self'");
        assert_eq!(frame_ancestors("default-src 'self'", "https://x"), "default-src 'self'");
    }

    #[test]
    fn credentials_and_cookies() {
        let mut h = HeaderMap::new();
        h.insert(header::AUTHORIZATION, HeaderValue::from_static("Basic YmFsb286cHc="));
        h.insert(header::PROXY_AUTHORIZATION, HeaderValue::from_static("Basic x"));
        strip_credentials(&mut h);
        assert!(h.is_empty());
        h.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer app-token"));
        strip_credentials(&mut h);
        assert_eq!(h.get(header::AUTHORIZATION).unwrap(), "Bearer app-token");

        let mut h = HeaderMap::new();
        h.append(header::SET_COOKIE, HeaderValue::from_static("sid=1; Path=/; Domain=wagu.lu; HttpOnly"));
        h.append(header::SET_COOKIE, HeaderValue::from_static("a=2; SameSite=Lax"));
        host_only_cookies(&mut h);
        let v: Vec<_> = h.get_all(header::SET_COOKIE).iter().map(|v| v.to_str().unwrap().to_owned()).collect();
        assert_eq!(v, ["sid=1; Path=/; HttpOnly", "a=2; SameSite=Lax"]);
    }
}
