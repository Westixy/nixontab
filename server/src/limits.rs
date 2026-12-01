//! Abuse limits: who may connect, how often, how much (doc/audit/security-server.md).
//!
//! - `same_origin`: a WebSocket opened by a page of another site is refused
//!   (cross-site WebSocket hijacking: the browser would add the visitor's
//!   basic-auth credentials). Clients without an `Origin` (not a browser) pass.
//! - `Limiter`: fixed windows by key (an IP, a username), in memory.
//! - `client_ip`: the peer, or the first hop of `X-Forwarded-For` behind a
//!   trusted reverse proxy (`--behind-proxy`).

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

/// The `Origin` (if any) names this very host.
pub fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else { return true };
    let Some(host) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else { return false };
    let Ok(origin) = origin.to_str() else { return false };
    let Some((_, rest)) = origin.split_once("://") else { return false };
    rest.trim_end_matches('/').eq_ignore_ascii_case(host)
}

pub fn cross_site() -> Response {
    (StatusCode::FORBIDDEN, Json(json!({ "error": "cross-site WebSocket refused" }))).into_response()
}

pub fn too_many(what: &str) -> Response {
    (StatusCode::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, "60")], Json(json!({ "error": format!("too many {what}: try again later") })))
        .into_response()
}

/// At most `max` events per `window`, per key.
pub struct Limiter {
    max: u32,
    window: Duration,
    map: Mutex<HashMap<String, (Instant, u32)>>,
}

impl Limiter {
    pub fn new(max: u32, window: Duration) -> Self {
        Limiter { max, window, map: Mutex::default() }
    }

    /// Count one event for `key`; false when over the limit.
    pub fn hit(&self, key: &str) -> bool {
        let mut map = self.map.lock().unwrap();
        let now = Instant::now();
        if map.len() > 100_000 {
            map.retain(|_, (start, _)| now.duration_since(*start) < self.window);
        }
        let entry = map.entry(key.to_owned()).or_insert((now, 0));
        if now.duration_since(entry.0) >= self.window {
            *entry = (now, 0);
        }
        entry.1 += 1;
        entry.1 <= self.max
    }

    /// Forget `key` (e.g. after a successful login).
    pub fn reset(&self, key: &str) {
        self.map.lock().unwrap().remove(key);
    }
}

pub struct Limits {
    /// Trust `X-Forwarded-For` (the server is behind a reverse proxy on loopback).
    pub behind_proxy: bool,
    /// Logins tried, by IP and by username.
    pub login: Limiter,
    /// Anonymous users made, by IP.
    pub new_users: Limiter,
    /// Argon2 hashes at once (each takes ~19 MiB and tens of ms of CPU).
    pub argon2: tokio::sync::Semaphore,
    /// WISP connections open, by user.
    wisp: Mutex<HashMap<String, usize>>,
}

/// Most WISP connections (tabs) a user may have open at once.
pub const WISP_PER_USER: usize = 4;

impl Limits {
    pub fn new(behind_proxy: bool) -> Self {
        Limits {
            behind_proxy,
            login: Limiter::new(10, Duration::from_secs(600)),
            new_users: Limiter::new(30, Duration::from_secs(3600)),
            argon2: tokio::sync::Semaphore::new(2),
            wisp: Mutex::default(),
        }
    }

    pub fn client_ip(&self, peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
        if self.behind_proxy {
            // Caddy appends the peer it saw: the last entry is the one it vouches for.
            let forwarded = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
                .and_then(|v| v.rsplit(',').next()).and_then(|ip| ip.trim().parse().ok());
            if let Some(ip) = forwarded {
                return ip;
            }
        }
        peer.ip()
    }

    /// A WISP connection for `user`, released when the guard drops; None: too many.
    pub fn wisp_open(self: &std::sync::Arc<Self>, user: &str) -> Option<WispGuard> {
        let mut map = self.wisp.lock().unwrap();
        let n = map.entry(user.to_owned()).or_insert(0);
        if *n >= WISP_PER_USER {
            return None;
        }
        *n += 1;
        Some(WispGuard { limits: self.clone(), user: user.to_owned() })
    }
}

pub struct WispGuard {
    limits: std::sync::Arc<Limits>,
    user: String,
}

impl Drop for WispGuard {
    fn drop(&mut self) {
        let mut map = self.limits.wisp.lock().unwrap();
        if let Some(n) = map.get_mut(&self.user) {
            *n -= 1;
            if *n == 0 {
                map.remove(&self.user);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn origins() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_static("baloo.example"));
        assert!(same_origin(&h), "no Origin: not a browser");
        h.insert(header::ORIGIN, HeaderValue::from_static("https://baloo.example"));
        assert!(same_origin(&h));
        h.insert(header::ORIGIN, HeaderValue::from_static("https://evil.example"));
        assert!(!same_origin(&h));
        h.insert(header::ORIGIN, HeaderValue::from_static("https://baloo.example.evil.example"));
        assert!(!same_origin(&h));
        h.insert(header::ORIGIN, HeaderValue::from_static("null"));
        assert!(!same_origin(&h));
    }

    #[test]
    fn limiter_windows() {
        let l = Limiter::new(2, Duration::from_secs(60));
        assert!(l.hit("a") && l.hit("a") && !l.hit("a"));
        assert!(l.hit("b"));
        l.reset("a");
        assert!(l.hit("a"));
    }

    #[test]
    fn wisp_per_user() {
        let limits = std::sync::Arc::new(Limits::new(false));
        let guards: Vec<_> = (0..WISP_PER_USER).map(|_| limits.wisp_open("u").unwrap()).collect();
        assert!(limits.wisp_open("u").is_none());
        assert!(limits.wisp_open("v").is_some());
        drop(guards);
        assert!(limits.wisp_open("u").is_some());
    }
}
