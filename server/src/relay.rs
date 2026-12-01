//! Same-origin relay for LLM endpoints that do not allow CORS: the browser
//! calls `/llm-relay/<host>/<path>`, we forward to `https://<host>/<path>`.
//! The credential comes from the browser and passes through: it is neither
//! stored nor logged. Only allowlisted hosts are reachable.

use std::collections::HashSet;

use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::TryStreamExt;

use crate::AppState;

pub struct Relay {
    hosts: HashSet<String>,
    client: reqwest::Client,
}

impl Relay {
    pub fn new(hosts: Vec<String>) -> Self {
        Relay {
            hosts: hosts.into_iter().map(|h| h.trim().to_owned()).filter(|h| !h.is_empty()).collect(),
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(std::time::Duration::from_secs(10))
                .read_timeout(std::time::Duration::from_secs(300))
                .build()
                .expect("http client"),
        }
    }
}

/// Request headers not forwarded upstream (hop-by-hop, browser context, the
/// reverse proxy's: client address, basic-auth credentials).
fn forward_request_header(name: &HeaderName, value: &HeaderValue) -> bool {
    let n = name.as_str();
    if n == "authorization" {
        // The page's API key (Bearer…) passes; the site's basic auth (Caddy) does not.
        return !value.to_str().is_ok_and(|v| v.len() >= 6 && v[..6].eq_ignore_ascii_case("basic "));
    }
    !matches!(
        n,
        "host" | "connection" | "keep-alive" | "transfer-encoding" | "upgrade" | "te" | "trailer"
            | "origin" | "referer" | "cookie" | "proxy-authorization" | "content-length"
            | "forwarded" | "via" | "x-real-ip"
    ) && !n.starts_with("sec-")
        && !n.starts_with("x-forwarded-")
}

/// Response headers not passed back (hop-by-hop, CORS: we are same-origin).
fn forward_response_header(name: &HeaderName) -> bool {
    let n = name.as_str();
    !matches!(n, "connection" | "keep-alive" | "transfer-encoding" | "set-cookie" | "content-length")
        && !n.starts_with("access-control-")
}

pub async fn handle(
    State(state): State<AppState>,
    Path((host, path)): Path<(String, String)>,
    req: Request,
) -> Response {
    let relay = &state.relay;
    if !relay.hosts.contains(&host) {
        return (StatusCode::FORBIDDEN, format!("relay: {host} is not allowed (NIXONTAB_RELAY_HOSTS)")).into_response();
    }
    let query = req.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
    let url = format!("https://{host}/{path}{query}");
    // No query (some APIs take their key there), no headers, no body.
    tracing::info!(method = %req.method(), %host, %path, "llm relay");

    let mut headers = HeaderMap::new();
    for (k, v) in req.headers() {
        if forward_request_header(k, v) {
            headers.append(k.clone(), v.clone());
        }
    }
    let method = req.method().clone();
    let body = reqwest::Body::wrap_stream(req.into_body().into_data_stream());
    let upstream = match relay.client.request(method, &url).headers(headers).body(body).send().await {
        Ok(r) => r,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("relay error: {e}")).into_response(),
    };

    let mut resp = Response::builder().status(upstream.status());
    for (k, v) in upstream.headers() {
        if forward_response_header(k) && !matches!(k.as_str(), "content-security-policy" | "x-content-type-options") {
            resp = resp.header(k, v);
        }
    }
    // Served on the site's origin: whatever comes back must never run as a
    // page of the site (an HTML error page, an attacker-influenced answer).
    resp = resp
        .header("content-security-policy", "sandbox; default-src 'none'")
        .header("x-content-type-options", "nosniff");
    let stream = upstream.bytes_stream().map_err(std::io::Error::other);
    resp.body(Body::from_stream(stream)).unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_headers() {
        let h = |n: &'static str, v: &'static str| forward_request_header(&HeaderName::from_static(n), &HeaderValue::from_static(v));
        assert!(h("authorization", "Bearer sk-test"));
        assert!(!h("authorization", "Basic YmFsb286cHc="));
        assert!(!h("x-forwarded-for", "1.2.3.4"));
        assert!(!h("forwarded", "for=1.2.3.4"));
        assert!(!h("cookie", "a=b"));
        assert!(h("content-type", "application/json"));
    }
}
