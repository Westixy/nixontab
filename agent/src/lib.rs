//! nixontab agent: a Rig agent compiled to WebAssembly, run headless in a Web
//! Worker. It talks to Claude straight from the browser (the API key is a
//! per-user secret held in the worker's memory only) and acts on the VM
//! through the host page's RPC (`vm.exec`, `fs.read`, `fs.write`).
//!
//! The worker must define `self.nixontab = { call(method, params) -> Promise,
//! emit(kind, data) }` before calling `init`.

use std::cell::RefCell;
use std::future::Future;

use rig::AgentBuilder;
use rig::agent::Agent;
use rig::http_client::{
    self as hc, Bytes, HeaderValue, HttpClientExt, LazyBody, MultipartForm, ReqwestClient,
    Request, Response, StreamingResponse,
};
use rig::message::Message;
use rig::providers::anthropic::{self, AnthropicConfig};
use rig::providers::openai::OpenAIConfig;
use rig::tool::{Tool, ToolContext};
use rig::wasm_compat::WasmCompatSend;
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen::prelude::*;

// --- JS bridge (defined by worker.js) ----------------------------------------

#[wasm_bindgen]
extern "C" {
    /// Calls the host page's RPC (`vm.exec`, `fs.read`, `fs.write`, ...).
    #[wasm_bindgen(js_namespace = nixontab, js_name = call, catch)]
    async fn host_call(method: &str, params: JsValue) -> Result<JsValue, JsValue>;

    /// Streams a UI event (tool calls, results) to the agent window.
    #[wasm_bindgen(js_namespace = nixontab, js_name = emit)]
    fn emit(kind: &str, data: JsValue);
}

/// JSON values as plain JS objects (serde_wasm_bindgen's default is `Map`).
fn to_js(value: &serde_json::Value) -> Result<JsValue, serde_wasm_bindgen::Error> {
    use serde::Serialize;
    value.serialize(&serde_wasm_bindgen::Serializer::json_compatible())
}

fn emit_json(kind: &str, data: serde_json::Value) {
    emit(kind, to_js(&data).unwrap_or(JsValue::NULL));
}

async fn call(method: &str, params: serde_json::Value) -> Result<serde_json::Value, BridgeError> {
    let params = to_js(&params).map_err(|e| BridgeError(e.to_string()))?;
    let reply = host_call(method, params)
        .await
        .map_err(|e| BridgeError(e.as_string().unwrap_or_else(|| format!("{e:?}"))))?;
    serde_wasm_bindgen::from_value(reply).map_err(|e| BridgeError(e.to_string()))
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct BridgeError(String);

// --- HTTP: the bundled reqwest client (fetch on wasm) + per-provider headers --

/// How requests are adjusted for the provider and credential in use.
#[derive(Clone, Debug, Default)]
enum Auth {
    /// Anthropic API key (`x-api-key`, set by Rig).
    #[default]
    AnthropicKey,
    /// Anthropic OAuth access token: `Authorization: Bearer`, no `x-api-key`.
    AnthropicOAuth(String),
    /// OpenAI-compatible endpoint: Rig sets the bearer; add nothing (any extra
    /// header would have to be allowed by the server's CORS policy).
    OpenAiCompatible,
}

const ANTHROPIC_OAUTH_BETA: &str = "oauth-2025-04-20";

#[derive(Clone, Debug, Default)]
struct BrowserClient {
    inner: ReqwestClient,
    auth: Auth,
}

impl BrowserClient {
    fn adjust<B>(&self, mut req: Request<B>) -> Request<B> {
        let headers = req.headers_mut();
        match &self.auth {
            Auth::AnthropicKey => {
                // Anthropic refuses browser-originated requests unless they
                // opt in: the key is visible to the page's user, which is fine
                // for a per-user key.
                headers.insert(DIRECT_BROWSER_ACCESS, HeaderValue::from_static("true"));
            }
            Auth::AnthropicOAuth(token) => {
                headers.insert(DIRECT_BROWSER_ACCESS, HeaderValue::from_static("true"));
                headers.remove("x-api-key");
                if let Ok(v) = HeaderValue::from_str(&format!("Bearer {token}")) {
                    headers.insert("authorization", v);
                }
                let beta = match headers.get("anthropic-beta").and_then(|v| v.to_str().ok()) {
                    Some(existing) if !existing.is_empty() => format!("{existing},{ANTHROPIC_OAUTH_BETA}"),
                    _ => ANTHROPIC_OAUTH_BETA.to_owned(),
                };
                if let Ok(v) = HeaderValue::from_str(&beta) {
                    headers.insert("anthropic-beta", v);
                }
            }
            Auth::OpenAiCompatible => {}
        }
        req
    }
}

const DIRECT_BROWSER_ACCESS: &str = "anthropic-dangerous-direct-browser-access";

impl HttpClientExt for BrowserClient {
    fn send(
        &self,
        req: Request<Bytes>,
    ) -> impl Future<Output = hc::Result<Response<LazyBody>>> + WasmCompatSend + 'static {
        self.inner.send(self.adjust(req))
    }

    fn send_multipart(
        &self,
        req: Request<MultipartForm>,
    ) -> impl Future<Output = hc::Result<Response<LazyBody>>> + WasmCompatSend + 'static {
        self.inner.send_multipart(self.adjust(req))
    }

    fn send_streaming(
        &self,
        req: Request<Bytes>,
    ) -> impl Future<Output = hc::Result<StreamingResponse>> + WasmCompatSend {
        self.inner.send_streaming(self.adjust(req))
    }
}

// --- Tools: act on the VM through the host RPC -------------------------------

#[derive(Deserialize)]
struct ExecArgs {
    command: String,
}

struct VmExec;

impl Tool for VmExec {
    const NAME: &'static str = "vm_exec";
    type Args = ExecArgs;
    type Output = String;
    type Error = BridgeError;

    fn description(&self) -> String {
        "Run a bash script as root in the user's NixOS VM and return its combined \
         stdout/stderr and exit code. Non-interactive only (stdin is /dev/null). \
         The VM is emulated and slow: prefer short, targeted commands."
            .into()
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "Bash script to run" }
            },
            "required": ["command"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: ExecArgs) -> Result<String, BridgeError> {
        emit_json("tool", json!({ "name": Self::NAME, "input": args.command }));
        let reply = call("vm.exec", json!({ "command": args.command })).await?;
        let out = format!(
            "exit code: {}\n{}",
            reply["exitCode"],
            reply["output"].as_str().unwrap_or_default()
        );
        emit_json("tool_result", json!({ "name": Self::NAME, "output": out }));
        Ok(out)
    }
}

#[derive(Deserialize)]
struct ReadArgs {
    path: String,
}

struct ReadFile;

impl Tool for ReadFile {
    const NAME: &'static str = "read_file";
    type Args = ReadArgs;
    type Output = String;
    type Error = BridgeError;

    fn description(&self) -> String {
        "Read a text file from the VM (absolute path).".into()
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: ReadArgs) -> Result<String, BridgeError> {
        emit_json("tool", json!({ "name": Self::NAME, "input": args.path }));
        let text = call("fs.read", json!({ "path": args.path })).await?;
        Ok(text.as_str().unwrap_or_default().to_owned())
    }
}

#[derive(Deserialize)]
struct WriteArgs {
    path: String,
    content: String,
}

struct WriteFile;

impl Tool for WriteFile {
    const NAME: &'static str = "write_file";
    type Args = WriteArgs;
    type Output = String;
    type Error = BridgeError;

    fn description(&self) -> String {
        "Create or overwrite a text file in the VM (absolute path).".into()
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "content": { "type": "string" }
            },
            "required": ["path", "content"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: WriteArgs) -> Result<String, BridgeError> {
        emit_json("tool", json!({ "name": Self::NAME, "input": args.path }));
        call("fs.write", json!({ "path": args.path, "text": args.content })).await?;
        Ok(format!("wrote {} bytes to {}", args.content.len(), args.path))
    }
}

// --- Agent state and the JS API ----------------------------------------------

const PREAMBLE: &str = "You are the assistant of nixontab: a NixOS (aarch64) system running \
in the user's browser tab, on unkernel (Linux compiled to WebAssembly, user programs on a \
JIT-compiled CPU). You act on it with your tools, as the user `user` (home /home/user), \
with passwordless sudo for system changes. The machine is slower than \
native, so prefer few, targeted commands and keep outputs short (head, tail, grep). \
It has network access (TCP through the nixontab server) and Nix with cache.nixos.org: \
`nix shell nixpkgs#<pkg>` works for a quick tool; the system itself is declared in \
/etc/nixos. Explain briefly what you do. Answer in the user's language.";

struct State {
    agent: Agent,
    history: Vec<Message>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn js_err(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}

/// Provider configuration, as delivered by the per-user secrets (or typed in
/// the agent view). JSON, tagged by `type`.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum ProviderConfig {
    /// `{ "type": "anthropic-key", "apiKey": "sk-ant-...", "model"?: "..." }`
    AnthropicKey {
        #[serde(rename = "apiKey")]
        api_key: String,
        model: Option<String>,
    },
    /// `{ "type": "anthropic-oauth", "accessToken": "...", "model"?: "..." }`
    AnthropicOauth {
        #[serde(rename = "accessToken")]
        access_token: String,
        model: Option<String>,
    },
    /// `{ "type": "openai-compatible", "baseUrl": "https://.../v1", "apiKey"?: "...", "model": "..." }`
    OpenaiCompatible {
        #[serde(rename = "baseUrl")]
        base_url: String,
        #[serde(rename = "apiKey", default)]
        api_key: String,
        model: String,
    },
}

/// What `init` takes: a provider, and optionally a persona (who the
/// assistant is and its house rules, e.g. Baloo's), added to the preamble.
#[derive(Deserialize)]
struct InitConfig {
    #[serde(flatten)]
    provider: ProviderConfig,
    #[serde(default)]
    persona: Option<String>,
}

fn non_empty(field: &str, value: &str) -> Result<(), JsValue> {
    if value.trim().is_empty() { Err(js_err(format!("{field} is empty"))) } else { Ok(()) }
}

/// Configure the agent (credentials stay in this worker's memory only).
#[wasm_bindgen]
pub fn init(config: JsValue) -> Result<(), JsValue> {
    let InitConfig { provider: config, persona } = serde_wasm_bindgen::from_value(config).map_err(js_err)?;
    let preamble = match persona.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => format!("{PREAMBLE}\n\n{p}"),
        _ => PREAMBLE.to_owned(),
    };
    let default_model = || anthropic::completion::CLAUDE_OPUS_5_5.to_owned();
    let agent = match config {
        ProviderConfig::AnthropicKey { api_key, model } => {
            non_empty("apiKey", &api_key)?;
            let http = BrowserClient { auth: Auth::AnthropicKey, ..Default::default() };
            let client = AnthropicConfig::new(api_key).connect(http);
            build(AgentBuilder::new(client.completion(model.unwrap_or_else(default_model))), &preamble)
        }
        ProviderConfig::AnthropicOauth { access_token, model } => {
            non_empty("accessToken", &access_token)?;
            // Rig always sends x-api-key; the client swaps it for the bearer.
            let http = BrowserClient { auth: Auth::AnthropicOAuth(access_token), ..Default::default() };
            let client = AnthropicConfig::new("oauth").connect(http);
            build(AgentBuilder::new(client.completion(model.unwrap_or_else(default_model))), &preamble)
        }
        ProviderConfig::OpenaiCompatible { base_url, api_key, model } => {
            non_empty("baseUrl", &base_url)?;
            non_empty("model", &model)?;
            let http = BrowserClient { auth: Auth::OpenAiCompatible, ..Default::default() };
            let client = OpenAIConfig::new(api_key).with_base_url(base_url).connect(http);
            build(AgentBuilder::new(client.chat(model)), &preamble)
        }
    };
    STATE.with(|s| s.replace(Some(State { agent, history: Vec::new() })));
    Ok(())
}

/// The same agent whatever the provider: preamble, limits, VM tools.
fn build(builder: AgentBuilder, preamble: &str) -> Agent {
    builder
        .preamble(preamble)
        .max_tokens(16_000)
        .default_max_turns(30)
        .tool(VmExec)
        .tool(ReadFile)
        .tool(WriteFile)
        .build()
}

/// Whether `init` has run.
#[wasm_bindgen]
pub fn ready() -> bool {
    STATE.with(|s| s.borrow().is_some())
}

/// One user turn: runs the tool loop until Claude answers, returns the answer.
#[wasm_bindgen]
pub async fn chat(message: String) -> Result<String, JsValue> {
    let mut state = STATE
        .with(RefCell::take)
        .ok_or_else(|| js_err("agent not initialised: set an API key first"))?;
    let result = state.agent.chat(message, &mut state.history).await;
    STATE.with(|s| s.replace(Some(state)));
    result.map(|r| r.output().trim().to_owned()).map_err(js_err)
}

/// Forget the conversation (keeps the key).
#[wasm_bindgen]
pub fn reset() {
    STATE.with(|s| {
        if let Some(state) = s.borrow_mut().as_mut() {
            state.history.clear();
        }
    });
}
