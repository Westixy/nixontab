//! Same-origin relay for LLM endpoints that do not allow CORS: the browser
//! calls `/llm-relay/<host>/<path>`, we forward to `https://<host>/<path>`.
//! The credential comes from the browser and passes through: it is neither
//! stored nor logged. Only allowlisted hosts are reachable.

use std::collections::HashSet;

use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderName, StatusCode};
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
                .build()
                .expect("http client"),
        }
    }
}

/// Request headers not forwarded upstream (hop-by-hop, browser context).
fn forward_request_header(name: &HeaderName) -> bool {
    let n = name.as_str();
    !matches!(
        n,
        "host" | "connection" | "keep-alive" | "transfer-encoding" | "upgrade" | "te" | "trailer"
            | "origin" | "referer" | "cookie" | "proxy-authorization" | "content-length"
    ) && !n.starts_with("sec-")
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
    tracing::info!(method = %req.method(), %url, "llm relay"); // no headers, no body

    let mut headers = HeaderMap::new();
    for (k, v) in req.headers() {
        if forward_request_header(k) {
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
        if forward_response_header(k) {
            resp = resp.header(k, v);
        }
    }
    let stream = upstream.bytes_stream().map_err(std::io::Error::other);
    resp.body(Body::from_stream(stream)).unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}
