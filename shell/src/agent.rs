//! The agent view, rendered in the VS Code sidebar. It talks to the agent
//! worker through the host bridge (`call(method, params)`, `onEvent(cb)`), so
//! credentials never transit through this component's state beyond the form.

use std::rc::Rc;

use leptos::mount::mount_to;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Deserialize;
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// `{ call(method, params): Promise<any>, onEvent(cb: (kind, data) => void): () => void }`
    pub type Bridge;

    #[wasm_bindgen(method, catch)]
    async fn call(this: &Bridge, method: &str, params: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(method, js_name = onEvent)]
    fn on_event(this: &Bridge, cb: &Closure<dyn FnMut(String, JsValue)>) -> js_sys::Function;
}

#[derive(Clone)]
enum Entry {
    User(String),
    Assistant(String),
    Error(String),
    Tool { name: String, input: String, output: RwSignal<Option<String>> },
}

#[derive(Deserialize, Default)]
struct Status {
    ready: bool,
    busy: bool,
}

#[derive(Clone, Copy)]
struct Model {
    bridge: StoredValue<Rc<Bridge>, LocalStorage>,
    ready: RwSignal<bool>,
    busy: RwSignal<bool>,
    entries: RwSignal<Vec<(usize, Entry)>>,
    next: StoredValue<usize>,
}

impl Model {
    fn push(&self, e: Entry) {
        let id = self.next.get_value();
        self.next.set_value(id + 1);
        self.entries.update(|v| v.push((id, e)));
    }

    fn call(&self, method: &'static str, params: Value, then: impl FnOnce(Result<JsValue, String>) + 'static) {
        let bridge = self.bridge.get_value();
        spawn_local(async move {
            // Plain JS objects, not `Map`s (serde_wasm_bindgen's default).
            let params = {
                use serde::Serialize;
                params.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).unwrap_or(JsValue::NULL)
            };
            let r = bridge.call(method, params).await.map_err(|e| {
                js_sys::Reflect::get(&e, &"message".into())
                    .ok()
                    .and_then(|m| m.as_string())
                    .or_else(|| e.as_string())
                    .unwrap_or_else(|| crate::i18n::tr("unknown error").into())
            });
            then(r);
        });
    }

    fn on_event(&self, kind: &str, data: JsValue) {
        let s = |k: &str| js_sys::Reflect::get(&data, &k.into()).ok().and_then(|v| v.as_string()).unwrap_or_default();
        match kind {
            "tool" => self.push(Entry::Tool { name: s("name"), input: s("input"), output: RwSignal::new(None) }),
            "tool_result" => self.entries.with_untracked(|v| {
                if let Some((_, Entry::Tool { output, .. })) = v.iter().rev().find(|(_, e)| matches!(e, Entry::Tool { .. })) {
                    output.set(Some(s("output")));
                }
            }),
            "assistant" => self.push(Entry::Assistant(s("text"))),
            "error" => self.push(Entry::Error(s("message"))),
            "busy" => self.busy.set(data.as_bool().unwrap_or(false)),
            // The page configured the agent (e.g. the Bureau, from the vault).
            "ready" => self.ready.set(data.as_bool().unwrap_or(true)),
            _ => {}
        }
    }
}

/// The agent view, mounted into a sidebar container. Keep it alive from JS.
#[wasm_bindgen]
pub struct AgentView {
    _handle: leptos::mount::UnmountHandle<leptos::tachys::view::any_view::AnyViewState>,
    _listener: Closure<dyn FnMut(String, JsValue)>,
    unsubscribe: js_sys::Function,
}

#[wasm_bindgen]
impl AgentView {
    #[wasm_bindgen(constructor)]
    pub fn new(parent: web_sys::HtmlElement, bridge: Bridge) -> AgentView {
        let bridge = Rc::new(bridge);
        let model = Model {
            bridge: StoredValue::new_local(bridge.clone()),
            ready: RwSignal::new(false),
            busy: RwSignal::new(false),
            entries: RwSignal::new(Vec::new()),
            next: StoredValue::new(0),
        };
        let listener = Closure::<dyn FnMut(String, JsValue)>::new(move |kind: String, data: JsValue| model.on_event(&kind, data));
        let unsubscribe = bridge.on_event(&listener);
        model.call("agent.status", json!({}), move |r| {
            if let Ok(v) = r {
                let st: Status = serde_wasm_bindgen::from_value(v).unwrap_or_default();
                model.ready.set(st.ready);
                model.busy.set(st.busy);
            }
        });
        let handle = mount_to(parent, move || view_agent(model).into_any());
        AgentView { _handle: handle, _listener: listener, unsubscribe }
    }

    /// Unmount and stop listening.
    pub fn dispose(self) {
        let _ = self.unsubscribe.call0(&JsValue::NULL);
    }
}

fn view_agent(m: Model) -> impl IntoView {
    view! {
        <div class="nx-agent">
            <Show when=move || m.ready.get() fallback=move || view! { <ProviderForm m=m/> }>
                <Chat m=m/>
            </Show>
        </div>
    }
}

#[component]
fn ProviderForm(m: Model) -> impl IntoView {
    let provider = RwSignal::new("anthropic-key".to_string());
    let secret = NodeRef::<leptos::html::Input>::new();
    let base_url = RwSignal::new(String::new());
    let model_name = RwSignal::new(String::new());
    let relay = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let secret_value = secret.get().map(|el| { let v = el.value(); el.set_value(""); v.trim().to_owned() }).unwrap_or_default();
        let model = model_name.get_untracked().trim().to_owned();
        let model = (!model.is_empty()).then_some(model);
        let config = match provider.get_untracked().as_str() {
            "anthropic-key" => json!({ "type": "anthropic-key", "apiKey": secret_value, "model": model }),
            "anthropic-oauth" => json!({ "type": "anthropic-oauth", "accessToken": secret_value, "model": model }),
            _ => json!({ "type": "openai-compatible", "baseUrl": base_url.get_untracked().trim(), "apiKey": secret_value,
                         "model": model.unwrap_or_default(), "relay": relay.get_untracked() }),
        };
        m.call("agent.init", json!({ "config": config }), move |r| match r {
            Ok(_) => m.ready.set(true),
            Err(e) => error.set(Some(e)),
        });
    };
    let is = move |p: &'static str| move || provider.get() == p;

    view! {
        <form class="nx-form" on:submit=submit>
            <p class="nx-dim">{crate::i18n::tr("Connect a model. Credentials stay in the agent worker's memory for this tab only: not stored, not sent to the VM.")}</p>
            <label>{crate::i18n::tr("Provider")}
                <select on:change=move |ev| provider.set(event_target_value(&ev))>
                    <option value="anthropic-key">{crate::i18n::tr("Anthropic · API key")}</option>
                    <option value="anthropic-oauth">{crate::i18n::tr("Anthropic · OAuth access token")}</option>
                    <option value="openai-compatible">{crate::i18n::tr("OpenAI-compatible endpoint")}</option>
                </select>
            </label>
            <Show when=is("openai-compatible")>
                <label>{crate::i18n::tr("Base URL")}
                    <input type="url" placeholder="https://api.openai.com/v1" prop:value=base_url on:input=move |ev| base_url.set(event_target_value(&ev))/>
                </label>
            </Show>
            <label>
                {move || match provider.get().as_str() {
                    "anthropic-key" => {crate::i18n::tr("API key")},
                    "anthropic-oauth" => {crate::i18n::tr("Access token")},
                    _ => {crate::i18n::tr("API key (optional for local servers)")},
                }}
                <input type="password" autocomplete="off" node_ref=secret
                    placeholder=move || match provider.get().as_str() {
                        "anthropic-key" => "sk-ant-api…",
                        "anthropic-oauth" => "ant auth print-credentials --access-token",
                        _ => "",
                    }/>
            </label>
            <label>
                {move || if provider.get() == "openai-compatible" { crate::i18n::tr("Model (required)") } else { crate::i18n::tr("Model (default: claude-opus-5-5)") }}
                <input type="text" spellcheck="false" prop:value=model_name on:input=move |ev| model_name.set(event_target_value(&ev))/>
            </label>
            <Show when=is("openai-compatible")>
                <label class="nx-check">
                    <input type="checkbox" prop:checked=relay on:change=move |ev| relay.set(event_target_checked(&ev))/>
                    crate::i18n::tr("Go through the nixontab relay")
                </label>
                <p class="nx-dim">{crate::i18n::tr("Calls go straight from your browser, which needs the endpoint to allow CORS (OpenAI and OpenRouter do). For one that does not, use the relay: requests pass through this site's server, which does not store the key.")}</p>
            </Show>
            <button type="submit" class="nx-button">{crate::i18n::tr("Start")}</button>
            {move || error.get().map(|e| view! { <p class="nx-error">{e}</p> })}
        </form>
    }
}

#[component]
fn Chat(m: Model) -> impl IntoView {
    let text = RwSignal::new(String::new());
    let log_ref = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        m.entries.track();
        if let Some(el) = log_ref.get() {
            el.set_scroll_top(el.scroll_height());
        }
    });
    let send = move || {
        let t = text.get_untracked().trim().to_owned();
        if t.is_empty() || m.busy.get_untracked() {
            return;
        }
        text.set(String::new());
        m.push(Entry::User(t.clone()));
        m.call("agent.prompt", json!({ "text": t }), |_| {}); // results arrive as events
    };
    let reset = move |_| {
        m.call("agent.reset", json!({}), move |_| m.entries.set(Vec::new()));
    };

    view! {
        <div class="nx-chat">
            <div class="nx-log" node_ref=log_ref aria-live="polite">
                <For each=move || m.entries.get() key=|(id, _)| *id children=move |(_, e)| view_entry(e)/>
                <Show when=move || m.entries.with(|v| v.is_empty())>
                    <p class="nx-dim nx-empty">{crate::i18n::tr("Ask the agent to do something in the VM. It runs commands and edits files as your user; watch it work in the terminal.")}</p>
                </Show>
            </div>
            <div class="nx-working">{move || if m.busy.get() { crate::i18n::tr("working…") } else { "" }}</div>
            <form class="nx-prompt" on:submit=move |ev| { ev.prevent_default(); send(); }>
                <textarea
                    placeholder=crate::i18n::tr("Ask… (Enter to send, Shift+Enter for a newline)")
                    prop:value=text
                    on:input=move |ev| text.set(event_target_value(&ev))
                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                        if ev.key() == "Enter" && !ev.shift_key() { ev.prevent_default(); send(); }
                    }></textarea>
                <div class="nx-actions">
                    <button type="submit" class="nx-button" disabled=move || m.busy.get()>{crate::i18n::tr("Send")}</button>
                    <button type="button" class="nx-button nx-secondary" title=crate::i18n::tr("Forget the conversation") on:click=reset>{crate::i18n::tr("Reset")}</button>
                </div>
            </form>
        </div>
    }
}

fn view_entry(e: Entry) -> AnyView {
    match e {
        Entry::User(t) => view! { <div class="nx-msg nx-user">{t}</div> }.into_any(),
        Entry::Assistant(t) => view! { <div class="nx-msg nx-assistant">{t}</div> }.into_any(),
        Entry::Error(t) => view! { <div class="nx-msg nx-err">{t}</div> }.into_any(),
        Entry::Tool { name, input, output } => {
            let first = input.lines().next().unwrap_or_default().to_owned();
            view! {
                <details class="nx-tool">
                    <summary><b>{name}</b>" "{first}</summary>
                    <pre>{input}</pre>
                    {move || output.get().map(|o| view! { <pre class="nx-out">{o}</pre> })}
                </details>
            }
            .into_any()
        }
    }
}
