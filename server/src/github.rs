//! "Connect GitHub": OAuth's device flow. The user types a code on github.com;
//! the token lands in their vault as `git/github.com` (encrypted to their
//! key: it works whoever holds it), where the guest's git credential helper
//! finds it (nix/secrets.nix). GitHub's endpoints have no CORS, hence here.
//!
//! - `POST /api/github/device`  start: the code to type, where, how often to poll
//! - `POST /api/github/poll`    `{ flow }`: pending, connected, or an error
//!
//! Needs an OAuth App's client id (`--github-client-id`, device flow enabled).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;

const SCOPE: &str = "repo read:user";

struct Flow {
    user: String,
    device_code: String,
    expires: Instant,
}

#[derive(Default)]
pub struct Flows {
    map: Mutex<HashMap<String, Flow>>,
}

fn unauthorized() -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({ "error": "no or bad token" }))).into_response()
}

async fn github(state: &AppState, path: &str, form: &[(&str, &str)]) -> Result<Value, Response> {
    let r = state
        .http
        .post(format!("https://github.com/{path}"))
        .header("accept", "application/json")
        .form(form)
        .send()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, Json(json!({ "error": format!("github: {e}") }))).into_response())?;
    r.json::<Value>()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, Json(json!({ "error": format!("github: {e}") }))).into_response())
}

pub async fn device(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let token = headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    let Some(user) = token.and_then(|t| state.store.auth(t)) else { return unauthorized() };
    let Some(client_id) = state.github_client_id.as_deref() else {
        return (StatusCode::NOT_IMPLEMENTED, Json(json!({ "error": "GitHub is not set up on this server (--github-client-id)" }))).into_response();
    };
    let v = match github(&state, "login/device/code", &[("client_id", client_id), ("scope", SCOPE)]).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (Some(device_code), Some(user_code)) = (v["device_code"].as_str(), v["user_code"].as_str()) else {
        return (StatusCode::BAD_GATEWAY, Json(json!({ "error": v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("github: no device code") }))).into_response();
    };
    let expires_in = v["expires_in"].as_u64().unwrap_or(900);
    let flow = hex::encode(rand::random::<[u8; 16]>());
    state.github.map.lock().unwrap().insert(
        flow.clone(),
        Flow { user: user.id, device_code: device_code.to_owned(), expires: Instant::now() + Duration::from_secs(expires_in) },
    );
    Json(json!({
        "flow": flow,
        "userCode": user_code,
        "verificationUri": v["verification_uri"],
        "interval": v["interval"].as_u64().unwrap_or(5),
        "expiresIn": expires_in,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct Poll {
    flow: String,
}

pub async fn poll(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<Poll>) -> Response {
    let token = headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    let Some(user) = token.and_then(|t| state.store.auth(t)) else { return unauthorized() };
    let Some(client_id) = state.github_client_id.clone() else {
        return (StatusCode::NOT_IMPLEMENTED, Json(json!({ "error": "GitHub is not set up on this server" }))).into_response();
    };
    let device_code = {
        let mut map = state.github.map.lock().unwrap();
        map.retain(|_, f| f.expires > Instant::now());
        match map.get(&req.flow) {
            Some(f) if f.user == user.id => f.device_code.clone(),
            _ => return Json(json!({ "status": "error", "error": "this sign-in expired: start again" })).into_response(),
        }
    };
    let v = match github(&state, "login/oauth/access_token", &[
        ("client_id", &client_id),
        ("device_code", &device_code),
        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
    ])
    .await
    {
        Ok(v) => v,
        Err(r) => return r,
    };
    if let Some(access) = v["access_token"].as_str() {
        state.github.map.lock().unwrap().remove(&req.flow);
        if let Err(e) = state.store.put_plain(&user, "git/github.com", access.as_bytes()) {
            return e.into_response();
        }
        return Json(json!({ "status": "connected" })).into_response();
    }
    match v["error"].as_str() {
        Some("authorization_pending") | Some("slow_down") => Json(json!({ "status": "pending" })).into_response(),
        Some(e) => {
            state.github.map.lock().unwrap().remove(&req.flow);
            Json(json!({ "status": "error", "error": v["error_description"].as_str().unwrap_or(e) })).into_response()
        }
        None => Json(json!({ "status": "error", "error": "github: unexpected answer" })).into_response(),
    }
}
