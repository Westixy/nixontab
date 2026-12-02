//! The page's API: its (anonymous, for now) user, and their secrets (see
//! secrets.rs). Authentication: `Authorization: Bearer <token>`, the token
//! `POST /api/session` gave.
//!
//! - `POST   /api/session`            the user (a new one without a valid token)
//! - `GET    /api/secrets`            names, sizes, dates
//! - `PUT    /api/secrets/{name}`     store: a value (encrypted here), or an age
//!                                    file (`Content-Type: application/age`)
//! - `GET    /api/secrets/{name}`     the age file, as stored
//! - `DELETE /api/secrets/{name}`
//! - `GET    /api/reveal/{name}`      the value (key held by the server)
//! - `POST   /api/unwrap`             an age header's file key (key held by the server)
//! - `POST   /api/key/export`         hand the key to the user (→ mode user)
//! - `POST   /api/key/import`         give it back (→ mode server)
//! - `POST   /api/key/rotate`         move to a key made by the user (→ mode user)
//! - `POST   /api/llm/grant`          the guest's LLM endpoint for a session (llm.rs)
//! - `POST   /api/account/register`   name this user: `{ username, password }`
//! - `POST   /api/account/login`      sign in from this browser: a new token
//! - `POST   /api/account/logout`     forget this browser's token
//! - `POST   /api/account/password`   `{ current, new }`: other browsers signed out
//! - `GET    /api/catalog`            the modules' manifests (catalog.rs)
//! - `GET|PUT /api/modules`           the user's module configuration, version 1 (the Bureau's; no secrets)
//! - `GET|PUT /api/modules/v2`        the same, version 2 (namespaced ids; catalog.rs)
//! - `GET|PUT /api/profile`           personality and user-scope directives
//! - `GET|PUT /api/settings`          language, interface, machine, window layout (settings.rs)
//! - `GET    /api/admin/users`        (admins) every user, no secrets
//! - `POST   /api/admin/impersonate`  (admins) `{ id }`: a 1 h token to act as them (logged)
//! - `POST   /api/admin/network`      (admins) `{ id, allowed }`: their machine may reach the Internet (logged)
//! - `POST   /api/github/{device,poll}` "Connect GitHub" (github.rs)
//! - `POST   /api/proxy`              a web server in the VM on its own origin (proxy.rs)

use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, State};
use std::net::SocketAddr;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD as B64;
use serde::Deserialize;
use serde_json::json;

use crate::AppState;
use crate::secrets::{Error, User};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/session", post(session))
        .route("/api/secrets", get(list))
        .route("/api/secrets/{*name}", get(get_secret).put(put_secret).delete(delete_secret))
        .route("/api/reveal/{*name}", get(reveal))
        .route("/api/unwrap", post(unwrap))
        .route("/api/key/export", post(export_key))
        .route("/api/key/import", post(import_key))
        .route("/api/key/rotate", post(rotate_key))
        .route("/api/llm/grant", post(crate::llm::grant))
        .route("/api/account/register", post(register))
        .route("/api/account/login", post(login))
        .route("/api/account/logout", post(logout))
        .route("/api/account/password", post(change_password))
        .route("/api/catalog", get(get_catalog))
        .route("/api/modules", get(get_modules).put(put_modules))
        .route("/api/modules/v2", get(get_modules_v2).put(put_modules_v2))
        .route("/api/profile", get(get_profile).put(put_profile))
        .route("/api/settings", get(get_settings).put(put_settings))
        .route("/api/admin/users", get(admin_users))
        .route("/api/admin/impersonate", post(admin_impersonate))
        .route("/api/admin/network", post(admin_network))
        .route("/api/github/device", post(crate::github::device))
        .route("/api/github/poll", post(crate::github::poll))
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match &self {
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::BadName | Error::Invalid(_) => StatusCode::BAD_REQUEST,
            Error::WrongMode(_) => StatusCode::CONFLICT,
            Error::Io(e) => {
                tracing::error!("secrets: {e}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(json!({ "error": self.to_string() }))).into_response()
    }
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")
}

fn user(state: &AppState, headers: &HeaderMap) -> Result<User, Response> {
    bearer(headers)
        .and_then(|t| state.store.auth(t))
        .ok_or_else(|| (StatusCode::UNAUTHORIZED, Json(json!({ "error": "no or bad token: POST /api/session" }))).into_response())
}

/// Who asks (the page says, e.g. "guest:/nix/store/…-himalaya"): for the access log.
fn by(headers: &HeaderMap) -> String {
    headers
        .get("x-nixontab-for")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.chars().filter(|c| !c.is_control()).take(200).collect())
        .unwrap_or_else(|| "page".into())
}

fn user_json(user: &User, token: Option<&str>) -> Json<serde_json::Value> {
    Json(json!({ "id": user.id, "recipient": user.recipient, "mode": user.mode, "username": user.username, "token": token }))
}

/// The token's user, if they are an admin (not while acting as someone).
fn admin(state: &AppState, headers: &HeaderMap) -> Result<User, Response> {
    let (user, by) = bearer(headers)
        .and_then(|t| state.store.auth_as(t))
        .ok_or_else(|| (StatusCode::UNAUTHORIZED, Json(json!({ "error": "no or bad token" }))).into_response())?;
    let is_admin = by.is_none() && user.username.as_ref().is_some_and(|n| state.admins.contains(n));
    if is_admin { Ok(user) } else { Err((StatusCode::FORBIDDEN, Json(json!({ "error": "admins only" }))).into_response()) }
}

async fn admin_users(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(r) = admin(&state, &headers) { return r }
    match state.store.users() {
        Ok(list) => Json(list).into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct ImpersonateRequest {
    id: String,
}

async fn admin_impersonate(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<ImpersonateRequest>) -> Response {
    let me = match admin(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.impersonate(&me, &req.id) {
        Ok((user, token)) => user_json(&user, Some(&token)).into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct NetworkRequest {
    id: String,
    allowed: bool,
}

async fn admin_network(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<NetworkRequest>) -> Response {
    let me = match admin(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.set_network(&me, &req.id, req.allowed) {
        Ok(user) => Json(json!({ "id": user.id, "network": user.network })).into_response(),
        Err(e) => e.into_response(),
    }
}

/// Whether this user's machine may reach the Internet: every machine with
/// `--network all`, an admin's, or one an admin granted it to.
pub fn network_allowed(state: &AppState, user: &User) -> bool {
    state.network_all
        || user.username.as_ref().is_some_and(|n| state.admins.contains(n))
        || state.store.network_granted(&user.id)
}

#[derive(Deserialize)]
struct Credentials {
    username: String,
    password: String,
}

/// The token's user, unless an admin is acting as them: what changes the
/// user's key or account is theirs alone.
fn owner(state: &AppState, headers: &HeaderMap) -> Result<User, Response> {
    let (user, by) = bearer(headers)
        .and_then(|t| state.store.auth_as(t))
        .ok_or_else(|| (StatusCode::UNAUTHORIZED, Json(json!({ "error": "no or bad token: POST /api/session" }))).into_response())?;
    match by {
        None => Ok(user),
        Some(_) => Err((StatusCode::FORBIDDEN, Json(json!({ "error": "not while acting as this user" }))).into_response()),
    }
}

/// Argon2 (and the file I/O around it) off the async runtime, a few at once.
async fn blocking<T: Send + 'static>(state: &AppState, f: impl FnOnce() -> T + Send + 'static) -> Result<T, Response> {
    let _permit = state.limits.argon2.acquire().await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE.into_response())?;
    tokio::task::spawn_blocking(f).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn register(State(state): State<AppState>, headers: HeaderMap, Json(c): Json<Credentials>) -> Response {
    let mut user = match owner(&state, &headers) { Ok(u) => u, Err(r) => return r };
    // Admin names are made on the server (--create-user), never claimed from the web.
    if state.admins.iter().any(|a| a.eq_ignore_ascii_case(c.username.trim())) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "This username is reserved." }))).into_response();
    }
    let store = state.store.clone();
    let r = blocking(&state, move || {
        let r = store.register(&mut user, c.username.trim(), &c.password);
        (user, r)
    })
    .await;
    match r {
        Ok((user, Ok(()))) => user_json(&user, None).into_response(),
        Ok((_, Err(e))) => e.into_response(),
        Err(r) => r,
    }
}

async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(c): Json<Credentials>,
) -> Response {
    // A little friction against guessing (and no oracle: one message for both),
    // and a cap on tries, by address and by name.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let ip = format!("ip:{}", state.limits.client_ip(peer, &headers));
    let name = format!("name:{}", c.username.trim().to_ascii_lowercase());
    if !state.limits.login.hit(&ip) | !state.limits.login.hit(&name) {
        tracing::warn!(%ip, "login: too many tries");
        return crate::limits::too_many("sign-in attempts");
    }
    let store = state.store.clone();
    let r = blocking(&state, move || store.login(c.username.trim(), &c.password)).await;
    match r {
        Ok(Ok((user, token))) => {
            state.limits.login.reset(&name);
            user_json(&user, Some(&token)).into_response()
        }
        Ok(Err(e)) => e.into_response(),
        Err(r) => r,
    }
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let mut user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.logout(&mut user, bearer(&headers).unwrap_or_default()) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct PasswordChange {
    current: String,
    new: String,
}

/// A new password: the current one checked (tries capped like sign-ins); the
/// other browsers are signed out, this one stays.
async fn change_password(State(state): State<AppState>, headers: HeaderMap, Json(c): Json<PasswordChange>) -> Response {
    let mut user = match owner(&state, &headers) { Ok(u) => u, Err(r) => return r };
    let key = format!("user:{}", user.id);
    if !state.limits.login.hit(&key) {
        return crate::limits::too_many("password attempts");
    }
    let token = bearer(&headers).unwrap_or_default().to_owned();
    let store = state.store.clone();
    let r = blocking(&state, move || store.change_password(&mut user, &token, &c.current, &c.new)).await;
    match r {
        Ok(Ok(())) => {
            state.limits.login.reset(&key);
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(Err(e)) => e.into_response(),
        Err(r) => r,
    }
}

async fn get_catalog(State(state): State<AppState>) -> Response {
    match &state.catalog {
        Some(c) => ([(header::CACHE_CONTROL, "no-cache")], Json(c.json())).into_response(),
        None => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "no module catalogue on this server" }))).into_response(),
    }
}

/// The stored configuration as version 2, migrated (once, the original kept) if it is still version 1.
fn modules_v2(state: &AppState, user: &User) -> Result<(std::sync::Arc<crate::catalog::Catalog>, serde_json::Value), Response> {
    let cat = state.catalog.clone()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "no module catalogue on this server" }))).into_response())?;
    let stored = state.store.modules(user).map_err(IntoResponse::into_response)?;
    if crate::catalog::Catalog::is_v2(&stored) {
        return Ok((cat, stored));
    }
    let v2 = cat.to_v2(&stored);
    if stored.as_object().is_some_and(|o| !o.is_empty()) {
        state.store.keep_modules_v1(user, &stored).map_err(IntoResponse::into_response)?;
        state.store.set_modules(user, &v2).map_err(IntoResponse::into_response)?;
        tracing::info!(user = %user.id, "modules: configuration migrated to version 2");
    }
    Ok((cat, v2))
}

fn invalid(e: String) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response()
}

async fn get_modules(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match modules_v2(&state, &user) {
        Ok((cat, v2)) => Json(cat.to_v1(&v2)).into_response(),
        Err(r) => r,
    }
}

async fn get_modules_v2(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match modules_v2(&state, &user) {
        Ok((_, v2)) => Json(v2).into_response(),
        Err(r) => r,
    }
}

async fn get_settings(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.settings(&user) {
        Ok(v) => ([(header::CACHE_CONTROL, "no-store")], Json(crate::settings::migrate(v))).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn put_settings(State(state): State<AppState>, headers: HeaderMap, Json(v): Json<serde_json::Value>) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    let v = crate::settings::migrate(v);
    if let Err(e) = crate::settings::check(&v) {
        return invalid(e);
    }
    match state.store.set_settings(&user, &v) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}

async fn get_profile(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.profile(&user) {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn put_profile(State(state): State<AppState>, headers: HeaderMap, Json(v): Json<serde_json::Value>) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.set_profile(&user, &v) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}

async fn put_modules(State(state): State<AppState>, headers: HeaderMap, Json(v): Json<serde_json::Value>) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    let (cat, stored) = match modules_v2(&state, &user) { Ok(x) => x, Err(r) => return r };
    if let Err(e) = cat.check_v1(&v) {
        return invalid(e);
    }
    match state.store.set_modules(&user, &cat.merge_v1(&stored, &v)) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}

async fn put_modules_v2(State(state): State<AppState>, headers: HeaderMap, Json(v): Json<serde_json::Value>) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    let (cat, _) = match modules_v2(&state, &user) { Ok(x) => x, Err(r) => return r };
    if !crate::catalog::Catalog::is_v2(&v) {
        return invalid("a version 2 configuration: { \"version\": 2, \"modules\": { … } }".into());
    }
    if let Err(e) = cat.check_v2(&v) {
        return invalid(e);
    }
    match state.store.set_modules(&user, &v) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}

async fn session(State(state): State<AppState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap) -> Response {
    if let Some((user, by)) = bearer(&headers).and_then(|t| state.store.auth_as(t)) {
        let mut v = user_json(&user, None).0;
        v["admin"] = json!(by.is_none() && user.username.as_ref().is_some_and(|n| state.admins.contains(n)));
        v["impersonatedBy"] = json!(by);
        v["network"] = json!(network_allowed(&state, &user));
        return Json(v).into_response();
    }
    // A new anonymous user: a key pair and a directory each, so not without bound.
    let ip = state.limits.client_ip(peer, &headers).to_string();
    if !state.limits.new_users.hit(&ip) {
        tracing::warn!(%ip, "session: too many new users");
        return crate::limits::too_many("new sessions from this address");
    }
    match state.store.create_user() {
        Ok((user, token)) => (StatusCode::CREATED, user_json(&user, Some(&token))).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn list(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.list(&user) {
        Ok(list) => Json(list).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn get_secret(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.get(&user, &name) {
        Ok(bytes) => ([(header::CONTENT_TYPE, "application/age")], bytes).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn put_secret(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, body: Bytes) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    let age = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) == Some("application/age");
    let r = if age { state.store.put_cipher(&user, &name, &body) } else { state.store.put_plain(&user, &name, &body) };
    match r {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}

async fn delete_secret(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.delete(&user, &name) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}

async fn reveal(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.reveal(&user, &name, &by(&headers)) {
        Ok(value) => (
            [(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "no-store")],
            value,
        )
            .into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct WireStanza {
    #[serde(rename = "type")]
    tag: String,
    args: Vec<String>,
    /// base64, no padding (as in the age header).
    body: String,
}

#[derive(Deserialize)]
struct UnwrapRequest {
    stanzas: Vec<WireStanza>,
    /// What it is for (the access log), e.g. "session snapshot".
    #[serde(default)]
    what: String,
}

async fn unwrap(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<UnwrapRequest>) -> Response {
    let user = match user(&state, &headers) { Ok(u) => u, Err(r) => return r };
    let mut stanzas = Vec::with_capacity(req.stanzas.len());
    for s in req.stanzas {
        let Ok(body) = B64.decode(s.body.trim_end_matches('=')) else {
            return Error::Invalid("stanza body: bad base64".into()).into_response();
        };
        stanzas.push(age_core::format::Stanza { tag: s.tag, args: s.args, body });
    }
    let what = if req.what.is_empty() { "an age file".to_owned() } else { req.what.chars().take(100).collect() };
    match state.store.unwrap(&user, &stanzas, &what) {
        Ok(key) => ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "fileKey": B64.encode(key) }))).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn export_key(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let mut user = match owner(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.export_key(&mut user) {
        Ok(key) => ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "key": key, "mode": user.mode }))).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn import_key(State(state): State<AppState>, headers: HeaderMap, body: String) -> Response {
    let mut user = match owner(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.import_key(&mut user, &body) {
        Ok(()) => user_json(&user, None).into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct RotateRequest {
    recipient: String,
}

async fn rotate_key(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<RotateRequest>) -> Response {
    let mut user = match owner(&state, &headers) { Ok(u) => u, Err(r) => return r };
    match state.store.rotate_to(&mut user, &req.recipient) {
        Ok(()) => user_json(&user, None).into_response(),
        Err(e) => e.into_response(),
    }
}
