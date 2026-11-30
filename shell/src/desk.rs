//! The user interface ("Bureau"): the user's spaces and modules, their
//! account, and the assistant (Baloo) at hand. The page gives a bridge
//! (`DeskBridge`, ui/src/desk.ts) for everything outside this component:
//! the VM, the vault, nixontabd.
//!
//! Modules come from a catalogue (ui/public/modules/catalog.json): fields
//! (saved, no secrets, in the user's module configuration on nixontabd) and
//! secrets (each saved in the vault, encrypted to the user's key).

use std::rc::Rc;

use leptos::mount::mount_to;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::i18n::{Text, tr, trf};

#[wasm_bindgen]
extern "C" {
    /// See ui/src/desk.ts.
    pub type DeskBridge;

    #[wasm_bindgen(method, catch)]
    async fn info(this: &DeskBridge) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = saveModules)]
    async fn save_modules(this: &DeskBridge, config: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = putSecret)]
    async fn put_secret(this: &DeskBridge, name: &str, value: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn register(this: &DeskBridge, username: &str, password: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn login(this: &DeskBridge, username: &str, password: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn logout(this: &DeskBridge) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = githubStart)]
    async fn github_start(this: &DeskBridge) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = githubWait)]
    async fn github_wait(this: &DeskBridge) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method)]
    fn copy(this: &DeskBridge, text: &str);
    #[wasm_bindgen(method, js_name = codeMode)]
    fn code_mode(this: &DeskBridge);
    #[wasm_bindgen(method, catch)]
    async fn profile(this: &DeskBridge) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = saveProfile)]
    async fn save_profile(this: &DeskBridge, personality: &str, user: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = saveSession)]
    async fn save_session(this: &DeskBridge, session: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, js_name = setLanguage)]
    fn set_language(this: &DeskBridge, lang: &str);
    #[wasm_bindgen(method, catch, js_name = adminUsers)]
    async fn admin_users(this: &DeskBridge) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn impersonate(this: &DeskBridge, id: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = stopImpersonating)]
    async fn stop_impersonating(this: &DeskBridge) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, js_name = mountAssistant)]
    fn mount_assistant(this: &DeskBridge, el: web_sys::HtmlElement);
}

// --- what the page gives ------------------------------------------------------------

#[derive(Clone, Deserialize, PartialEq)]
struct Opt {
    value: String,
    label: Text,
}

#[derive(Clone, Deserialize, PartialEq)]
struct FieldDef {
    key: String,
    label: Text,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    default: Option<String>,
    #[serde(default)]
    placeholder: Text,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    options: Vec<Opt>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct SecretDef {
    name: String,
    label: Text,
    #[serde(default)]
    help: Text,
}

#[derive(Clone, Deserialize, PartialEq)]
struct InstancesDef {
    label: Text,
    add: Text,
    #[serde(rename = "idField")]
    id_field: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct ModuleDef {
    id: String,
    name: Text,
    icon: String,
    summary: Text,
    #[serde(default)]
    space: Option<String>,
    #[serde(default)]
    instances: Option<InstancesDef>,
    #[serde(default)]
    fields: Vec<FieldDef>,
    #[serde(default)]
    secrets: Vec<SecretDef>,
}

#[derive(Clone, Deserialize, PartialEq, Default)]
struct UserInfo {
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    admin: bool,
    #[serde(rename = "impersonatedBy", default)]
    impersonated_by: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct UserRow {
    id: String,
    #[serde(default)]
    username: Option<String>,
    mode: String,
    #[serde(default)]
    secrets: usize,
    #[serde(default)]
    modules: Vec<String>,
}

#[derive(Clone, Deserialize, PartialEq, Default)]
struct Machine {
    #[serde(default)]
    cpus: f64,
    #[serde(rename = "memoryMiB", default)]
    memory_mib: f64,
    #[serde(rename = "diskGiB", default)]
    disk_gib: Option<f64>,
    #[serde(default)]
    persistence: String,
    #[serde(default)]
    resumed: bool,
}

#[derive(Clone, Deserialize, PartialEq, Default)]
struct Info {
    user: UserInfo,
    machine: Machine,
    catalog: Vec<ModuleDef>,
    #[serde(default)]
    modules: Value,
    #[serde(default)]
    secrets: Vec<String>,
    #[serde(rename = "sshPublicKey", default)]
    ssh_public_key: Option<String>,
    #[serde(rename = "githubReady", default)]
    github_ready: bool,
}

#[derive(Clone, PartialEq)]
enum Page {
    Home,
    Admin,
    Assistant,
    Modules,
    Account,
    Space(String),
}

#[derive(Clone, Copy)]
struct Desk {
    bridge: StoredValue<Rc<DeskBridge>, LocalStorage>,
    info: RwSignal<Option<Info>>,
    page: RwSignal<Page>,
    /// The module open in the Modules page.
    open: RwSignal<Option<String>>,
    /// The configuration being edited (saved with tr("Save")).
    config: RwSignal<Value>,
    dirty: RwSignal<bool>,
    toast: RwSignal<Option<(bool, String)>>,
    assist_open: RwSignal<bool>,
}

fn err_text(v: JsValue) -> String {
    js_sys::Reflect::get(&v, &"message".into()).ok().and_then(|m| m.as_string()).or_else(|| v.as_string()).unwrap_or_else(|| tr("failed").into())
}

impl Desk {
    fn notify(&self, ok: bool, msg: impl Into<String>) {
        self.toast.set(Some((ok, msg.into())));
        let toast = self.toast;
        set_timeout(move || toast.set(None), std::time::Duration::from_millis(3500));
    }

    fn reload(&self) {
        let d = *self;
        let bridge = self.bridge.get_value();
        spawn_local(async move {
            match bridge.info().await {
                Ok(v) => match serde_wasm_bindgen::from_value::<Info>(v) {
                    Ok(info) => {
                        if !d.dirty.get_untracked() {
                            d.config.set(if info.modules.is_object() { info.modules.clone() } else { json!({}) });
                        }
                        d.info.set(Some(info));
                    }
                    Err(e) => d.notify(false, format!("info: {e}")),
                },
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    }

    fn secrets(&self) -> Vec<String> {
        self.info.with(|i| i.as_ref().map(|i| i.secrets.clone()).unwrap_or_default())
    }

    fn module_cfg(&self, id: &str) -> Value {
        self.config.with(|c| c.get(id).cloned().unwrap_or_else(|| json!({})))
    }

    fn update_module(&self, id: &str, f: impl FnOnce(&mut serde_json::Map<String, Value>)) {
        self.config.update(|c| {
            if !c.is_object() {
                *c = json!({});
            }
            let m = c.as_object_mut().unwrap().entry(id.to_owned()).or_insert_with(|| json!({}));
            if !m.is_object() {
                *m = json!({});
            }
            f(m.as_object_mut().unwrap());
        });
        self.dirty.set(true);
    }

    fn enabled(&self, id: &str) -> bool {
        self.module_cfg(id).get("enabled").and_then(Value::as_bool).unwrap_or(false)
    }

    /// Ready (everything filled in), to complete, or off.
    fn status(&self, m: &ModuleDef) -> &'static str {
        if !self.enabled(&m.id) {
            return "off";
        }
        let cfg = self.module_cfg(&m.id);
        let secrets = self.secrets();
        let filled = |values: &Value| m.fields.iter().filter(|f| f.required).all(|f| values.get(&f.key).and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty()));
        let has = |name: &str| secrets.iter().any(|s| s == name);
        let ok = if m.instances.is_some() {
            let list = cfg.get("instances").and_then(Value::as_array).cloned().unwrap_or_default();
            !list.is_empty()
                && list.iter().all(|i| {
                    let id = i.get("id").and_then(Value::as_str).unwrap_or("");
                    filled(i) && m.secrets.iter().filter(|_s| m.id != "sites" || i.get("publish").and_then(Value::as_str) == Some("ftp")).all(|s| has(&s.name.replace("{instance}", id)))
                })
        } else {
            filled(&cfg.get("values").cloned().unwrap_or_default()) && m.secrets.iter().all(|s| has(&s.name))
        };
        if ok { "ready" } else { "todo" }
    }
}

// --- icons ---------------------------------------------------------------------------

fn icon(name: &str) -> &'static str {
    match name {
        "home" => r#"<svg viewBox="0 0 24 24"><path d="M3 11.5 12 4l9 7.5"/><path d="M5.5 10v9.5h13V10"/><path d="M10 19.5v-5h4v5"/></svg>"#,
        "modules" => r#"<svg viewBox="0 0 24 24"><rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><path d="M16.5 13.5v6M13.5 16.5h6"/></svg>"#,
        "account" => r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="8.5" r="3.5"/><path d="M5 20c1.2-3.6 3.8-5.5 7-5.5s5.8 1.9 7 5.5"/></svg>"#,
        "assistant" => r#"<svg viewBox="0 0 24 24"><path d="M12 3.5l1.8 4.7 4.7 1.8-4.7 1.8L12 16.5l-1.8-4.7L5.5 10l4.7-1.8z"/><path d="M18.5 15.5l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z"/></svg>"#,
        "mail" => r#"<svg viewBox="0 0 24 24"><rect x="3.5" y="5.5" width="17" height="13" rx="2"/><path d="m4 7 8 6 8-6"/></svg>"#,
        "compta" => r#"<svg viewBox="0 0 24 24"><rect x="5" y="3.5" width="14" height="17" rx="2"/><path d="M8.5 8h7M8.5 12h7M8.5 16h4"/></svg>"#,
        "sites" => r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.5 2.6 3.7 5.4 3.7 8.5s-1.2 5.9-3.7 8.5c-2.5-2.6-3.7-5.4-3.7-8.5s1.2-5.9 3.7-8.5z"/></svg>"#,
        "code" => r#"<svg viewBox="0 0 24 24"><path d="m8.5 8-4 4 4 4M15.5 8l4 4-4 4M13.5 5.5l-3 13"/></svg>"#,
        "key" => r#"<svg viewBox="0 0 24 24"><circle cx="8" cy="14" r="4"/><path d="m11 11 8.5-8.5M16 6l2.5 2.5M14 8l2 2"/></svg>"#,
        "github" => r#"<svg viewBox="0 0 24 24"><path d="M9 19c-4 1.3-4-2-6-2.5m12 4.5v-3.4a3 3 0 0 0-.8-2.3c2.7-.3 5.5-1.3 5.5-6a4.6 4.6 0 0 0-1.3-3.2 4.3 4.3 0 0 0-.1-3.2s-1-.3-3.3 1.3a11.4 11.4 0 0 0-6 0C6.6 2.6 5.6 2.9 5.6 2.9a4.3 4.3 0 0 0-.1 3.2A4.6 4.6 0 0 0 4.2 9.3c0 4.6 2.8 5.7 5.5 6a3 3 0 0 0-.8 2.3V21"/></svg>"#,
        "machine" => r#"<svg viewBox="0 0 24 24"><rect x="4" y="5" width="16" height="11" rx="1.5"/><path d="M9 19.5h6M12 16v3.5"/></svg>"#,
        _ => r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8"/></svg>"#,
    }
}

fn ico(name: &str) -> impl IntoView + use<> {
    let html = icon(name);
    view! { <span class="ico" inner_html=html></span> }
}

fn fmt_mem(mib: f64) -> String {
    if mib >= 1024.0 {
        let s = format!("{:.1}", mib / 1024.0);
        trf("{0} GiB", &[&s.trim_end_matches(".0")])
    } else {
        trf("{0} MiB", &[&format!("{mib:.0}")])
    }
}

// --- the component -------------------------------------------------------------------

/// The Bureau, mounted on an element; driven by the page's bridge.
#[wasm_bindgen]
pub struct DeskView {
    _handle: leptos::mount::UnmountHandle<leptos::tachys::view::any_view::AnyViewState>,
}

#[wasm_bindgen]
impl DeskView {
    #[wasm_bindgen(constructor)]
    pub fn new(parent: web_sys::HtmlElement, bridge: DeskBridge) -> DeskView {
        let d = Desk {
            bridge: StoredValue::new_local(Rc::new(bridge)),
            info: RwSignal::new(None),
            page: RwSignal::new(Page::Home),
            open: RwSignal::new(None),
            config: RwSignal::new(json!({})),
            dirty: RwSignal::new(false),
            toast: RwSignal::new(None),
            assist_open: RwSignal::new(true),
        };
        d.reload();
        let handle = mount_to(parent, move || view_desk(d).into_any());
        DeskView { _handle: handle }
    }
}

fn view_desk(d: Desk) -> impl IntoView {
    let assist_ref = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |done: Option<bool>| {
        if done == Some(true) {
            return true;
        }
        match assist_ref.get() {
            Some(el) => {
                d.bridge.get_value().mount_assistant(el.into());
                true
            }
            None => false,
        }
    });
    let nav = move |page: Page, label: &'static str, ic: &'static str| {
        let target = page.clone();
        view! {
            <button type="button" class="nav-item" class:on=move || d.page.get() == target
                on:click=move |_| { d.page.set(page.clone()); d.open.set(None) }>
                {ico(ic)}<span>{label}</span>
            </button>
        }
    };
    let spaces = move || {
        d.info.with(|i| i.as_ref().map(|i| i.catalog.clone()).unwrap_or_default())
            .into_iter()
            .filter(|m| m.space.is_some() && d.enabled(&m.id))
            .map(|m| {
                let space = m.space.clone().unwrap();
                let target = Page::Space(space.clone());
                let t2 = target.clone();
                view! {
                    <button type="button" class="nav-item" class:on=move || d.page.get() == t2
                        on:click=move |_| d.page.set(target.clone())>
                        {ico(&m.icon)}<span>{m.name.get()}</span>
                    </button>
                }
            })
            .collect_view()
    };
    let who = move || d.info.with(|i| i.as_ref().and_then(|i| i.user.username.clone()));
    view! {
        <div class="desk" class:assist-closed=move || !d.assist_open.get()>
            <aside class="side">
                <div class="brand">
                    <span class="flake" inner_html=crate::splash::SNOWFLAKE></span>
                    <b>"nixontab"</b>
                </div>
                <nav>
                    {nav(Page::Home, tr("Home"), "home")}
                    {nav(Page::Assistant, crate::i18n::tr(tr("Assistant")), "assistant")}
                    {nav(Page::Modules, tr("Modules"), "modules")}
                    {nav(Page::Account, tr("Account"), "account")}
                    <Show when=move || d.info.with(|i| i.as_ref().is_some_and(|i| i.user.admin))>
                        {nav(Page::Admin, tr("Admin"), "key")}
                    </Show>
                    <div class="nav-title">{tr("Spaces")}</div>
                    {move || {
                        let list = spaces();
                        view! { {list} }
                    }}
                    <Show when=move || d.info.with(|i| i.as_ref().is_some_and(|i| !i.catalog.iter().any(|m| m.space.is_some() && d.enabled(&m.id))))>
                        <p class="nav-empty">{tr("Enable a module to see its spaces.")}</p>
                    </Show>
                </nav>
                <div class="side-foot">
                    <button type="button" class="who" on:click=move |_| d.page.set(Page::Account)>
                        <span class="avatar">{move || who().and_then(|n| n.chars().next()).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into())}</span>
                        <span class="who-text">
                            <b>{move || who().unwrap_or_else(|| tr("Guest").into())}</b>
                            <small>{move || if who().is_some() { tr("account") } else { tr("bound to this browser") }}</small>
                        </span>
                    </button>
                    <button type="button" class="code-mode" title=tr("The \"code\" interface: terminals, files")
                        on:click=move |_| d.bridge.get_value().code_mode()>{ico("code")}<span>{tr("Code mode")}</span></button>
                </div>
            </aside>
            <main class="main">
                {move || d.info.with(|i| i.as_ref().and_then(|i| i.user.impersonated_by.clone())).map(|by| {
                    let who = d.info.with(|i| i.as_ref().and_then(|i| i.user.username.clone())).unwrap_or_else(|| tr("a guest").into());
                    view! {
                        <div class="impersonation">
                            <span>{trf("Admin {0} acting as {1}", &[&by, &who])}</span>
                            <button type="button" class="ghost small" on:click=move |_| {
                                let bridge = d.bridge.get_value();
                                spawn_local(async move { let _ = bridge.stop_impersonating().await; });
                            }>{tr("Return to my account")}</button>
                        </div>
                    }
                })}
                {move || match d.info.get() {
                    None => view! { <div class="loading"><span class="spinner"></span>{tr("Loading…")}</div> }.into_any(),
                    Some(_) => match d.page.get() {
                        Page::Home => view_home(d).into_any(),
                        Page::Assistant => view_assistant(d).into_any(),
                        Page::Admin => view_admin(d).into_any(),
                        Page::Modules => view_modules(d).into_any(),
                        Page::Account => view_account(d).into_any(),
                        Page::Space(s) => view_space(d, s).into_any(),
                    },
                }}
            </main>
            <aside class="assist">
                <header>
                    {ico("assistant")}<b>"Baloo"</b>
                    <button type="button" class="ghost small" on:click=move |_| d.assist_open.update(|o| *o = !*o)
                        title=tr("Show / hide the assistant")>{move || if d.assist_open.get() { "›" } else { "‹" }}</button>
                </header>
                <div class="assist-body" node_ref=assist_ref></div>
            </aside>
            {move || d.toast.get().map(|(ok, msg)| view! { <div class="toast" class:bad=!ok>{msg}</div> })}
        </div>
    }
}

// --- home ----------------------------------------------------------------------------

fn view_home(d: Desk) -> impl IntoView {
    let info = d.info.get_untracked().unwrap_or_default();
    let name = info.user.username.clone();
    let catalog = info.catalog.clone();
    let enabled: Vec<ModuleDef> = catalog.iter().filter(|m| d.enabled(&m.id)).cloned().collect();
    let todo = enabled.iter().filter(|m| d.status(m) == "todo").count();
    let m = info.machine.clone();
    let has = |n: &str| info.secrets.iter().any(|s| s == n);
    let steps = vec![
        (info.user.username.is_some(), tr("Create your account"), tr("to find your session on another device"), Page::Account),
        (d.enabled("assistant") && has("llm/anthropic"), tr("Wake Baloo up"), tr("enable the assistant and give its key"), Page::Modules),
        (d.enabled("mail"), tr("Add a mailbox"), tr("Baloo reads and sorts your mail"), Page::Modules),
        (has("git/github.com") || info.github_ready && false, tr("Connect GitHub"), tr("to publish your sites"), Page::Account),
    ];
    let done = steps.iter().filter(|s| s.0).count();
    let total = steps.len();
    view! {
        <div class="page home">
            <header class="hero">
                <h1>{match &name { Some(n) => trf("Hello, {0}", &[n]), None => tr("Hello").to_string() }}</h1>
                <p>{tr("Your NixOS system runs here, in the tab. Baloo is on the right if you need him.")}</p>
            </header>
            <section class="cards three">
                <div class="card stat">
                    {ico("machine")}
                    <div>
                        <small>{tr("Machine")}</small>
                        <b>{trf("{0} CPU · {1}", &[&m.cpus, &fmt_mem(m.memory_mib)])}</b>
                        <span>{match (m.persistence.as_str(), m.disk_gib) {
                            ("opfs", Some(g)) => format!("{}{}", trf("{0} GiB disk, kept", &[&format!("{g:.0}")]), if m.resumed { tr(" · session resumed") } else { "" }),
                            ("opfs", None) => tr("disk kept").to_string(),
                            _ => tr("throwaway session").to_string(),
                        }}</span>
                    </div>
                </div>
                <div class="card stat" on:click=move |_| d.page.set(Page::Modules)>
                    {ico("modules")}
                    <div>
                        <small>{tr("Modules")}</small>
                        <b>{match enabled.len() { 0 => tr("None active").to_string(), 1 => tr("1 active").to_string(), n => trf("{0} active", &[&n]) }}</b>
                        <span class:warn={todo > 0}>{match (enabled.len(), todo) {
                            (0, _) => tr("choose what your machine does").to_string(),
                            (_, 0) => tr("all set").to_string(),
                            (_, t) => trf("{0} to complete", &[&t]),
                        }}</span>
                    </div>
                </div>
                <div class="card stat" on:click=move |_| d.page.set(Page::Account)>
                    {ico("key")}
                    <div>
                        <small>{tr("Secrets")}</small>
                        <b>{trf("{0} saved", &[&info.secrets.len()])}</b>
                        <span>{if info.user.mode == "user" { tr("key held by you") } else { tr("key kept by the server") }}</span>
                    </div>
                </div>
            </section>
            <Show when=move || done < total>
                <section class="card checklist">
                    <header>
                        <h2>{tr("Getting started")}</h2>
                        <span class="progress"><i style=format!("width: {}%", done * 100 / total)></i></span>
                        <small>{format!("{done}/{total}")}</small>
                    </header>
                    <ol>
                        {steps.clone().into_iter().map(|(ok, title, sub, page)| view! {
                            <li class:done=ok>
                                <button type="button" on:click=move |_| d.page.set(page.clone())>
                                    <span class="check"></span>
                                    <span class="txt"><b>{title}</b><small>{sub}</small></span>
                                    <span class="go">"›"</span>
                                </button>
                            </li>
                        }).collect_view()}
                    </ol>
                </section>
            </Show>
            <section>
                <h2 class="section">{tr("Your spaces")}</h2>
                <div class="cards spaces">
                    {catalog.into_iter().filter(|m| m.space.is_some()).map(|m| {
                        let on = d.enabled(&m.id);
                        let space = m.space.clone().unwrap();
                        let id = m.id.clone();
                        view! {
                            <button type="button" class="card space" class:off=!on on:click=move |_| {
                                if on { d.page.set(Page::Space(space.clone())) } else { d.page.set(Page::Modules); d.open.set(Some(id.clone())) }
                            }>
                                <span class=format!("badge-ico {}", m.icon) inner_html=icon(&m.icon)></span>
                                <b>{m.name.get()}</b>
                                <p>{m.summary.get()}</p>
                                <span class="cta">{if on { tr("Open") } else { tr("Enable") }}" ›"</span>
                            </button>
                        }
                    }).collect_view()}
                </div>
            </section>
        </div>
    }
}

// --- modules -------------------------------------------------------------------------

fn status_chip(st: &'static str) -> impl IntoView {
    let (cls, txt) = match st {
        "ready" => ("chip ok", tr("Ready")),
        "todo" => ("chip warn", tr("To complete")),
        _ => ("chip", tr("Off")),
    };
    view! { <span class=cls>{txt}</span> }
}

fn view_modules(d: Desk) -> impl IntoView {
    let catalog = d.info.with_untracked(|i| i.as_ref().map(|i| i.catalog.clone()).unwrap_or_default());
    let cards = catalog.clone();
    let save = move |_| {
        let cfg = d.config.get_untracked();
        let bridge = d.bridge.get_value();
        spawn_local(async move {
            let params = serde_wasm_bindgen::to_value(&cfg).unwrap_or(JsValue::NULL);
            let params = js_sys::JSON::parse(&cfg.to_string()).unwrap_or(params);
            match bridge.save_modules(params).await {
                Ok(_) => {
                    d.dirty.set(false);
                    d.notify(true, tr("Modules saved"));
                    d.reload();
                }
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    };
    view! {
        <div class="page modules">
            <header class="page-head">
                <div>
                    <h1>{tr("Modules")}</h1>
                    <p>{tr("Choose what your machine can do. Settings are kept with your account; passwords and keys go to your encrypted vault, never into the configuration.")}</p>
                </div>
                <button type="button" class="primary" disabled=move || !d.dirty.get() on:click=save>
                    {move || if d.dirty.get() { tr("Save") } else { tr("Saved") }}
                </button>
            </header>
            <div class="modules-layout" class:detail=move || d.open.get().is_some()>
                <div class="cards modules-grid">
                    {cards.into_iter().map(|m| {
                        let id = m.id.clone();
                        let id2 = m.id.clone();
                        let id3 = m.id.clone();
                        let m2 = m.clone();
                        view! {
                            <button type="button" class="card module" class:selected=move || d.open.get().as_deref() == Some(id.as_str())
                                on:click=move |_| d.open.set(Some(id2.clone()))>
                                <span class=format!("badge-ico {}", m.icon) inner_html=icon(&m.icon)></span>
                                <span class="module-txt"><b>{m.name.get()}</b><small>{m.summary.get()}</small></span>
                                {move || status_chip(d.status(&m2))}
                                <span class="hidden">{id3.clone()}</span>
                            </button>
                        }
                    }).collect_view()}
                </div>
                {move || d.open.get().and_then(|id| catalog.iter().find(|m| m.id == id).cloned()).map(|m| view_module(d, m))}
            </div>
        </div>
    }
}

fn input_for(f: &FieldDef, value: String, on_input: impl Fn(String) + 'static + Clone) -> AnyView {
    match f.kind.as_str() {
        "select" => {
            let opts = f.options.clone();
            view! {
                <select on:change=move |e| on_input(event_target_value(&e))>
                    {opts.into_iter().map(|o| {
                        let sel = o.value == value;
                        view! { <option value=o.value.clone() selected=sel>{o.label.get()}</option> }
                    }).collect_view()}
                </select>
            }
            .into_any()
        }
        kind => {
            let t = match kind { "email" => "email", "url" => "url", _ => "text" };
            view! {
                <input type=t prop:value=value placeholder=f.placeholder.get()
                    spellcheck="false" on:input=move |e| on_input(event_target_value(&e))/>
            }
            .into_any()
        }
    }
}

/// A secret: set or not (never shown), and a field to give or replace it.
fn view_secret(d: Desk, s: SecretDef, name: String) -> impl IntoView {
    let value = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let n = name.clone();
    let is_set = move || d.secrets().iter().any(|x| *x == n);
    let save = move || {
        let v = value.get_untracked();
        if v.is_empty() {
            return;
        }
        let bridge = d.bridge.get_value();
        let name = name.clone();
        busy.set(true);
        spawn_local(async move {
            let r = bridge.put_secret(&name, &v).await;
            busy.set(false);
            match r {
                Ok(_) => {
                    value.set(String::new());
                    d.notify(true, trf("{0}: saved in your vault", &[&name]));
                    d.reload();
                }
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    };
    let save2 = save.clone();
    view! {
        <div class="field secret">
            <label>{s.label.get()}
                <span class="secret-state" class:ok=is_set.clone()>{let is_set = is_set.clone(); move || if is_set() { tr("saved") } else { tr("to provide") }}</span>
            </label>
            <div class="secret-row">
                <input type="password" autocomplete="new-password" placeholder=move || if is_set() { tr("•••••••• (replace)") } else { "" }
                    prop:value=move || value.get() on:input=move |e| value.set(event_target_value(&e))
                    on:keydown=move |e| if e.key() == "Enter" { save2() }/>
                <button type="button" class="ghost" disabled=move || busy.get() || value.get().is_empty() on:click=move |_| save()>{tr("Keep")}</button>
            </div>
            {(s.help != Text::None).then(|| view! { <small class="help">{s.help.get()}</small> })}
        </div>
    }
}

fn view_module(d: Desk, m: ModuleDef) -> impl IntoView {
    let id = m.id.clone();
    let enabled = {
        let id = id.clone();
        move || d.config.with(|c| c.get(&id).and_then(|x| x.get("enabled")).and_then(Value::as_bool).unwrap_or(false))
    };
    let toggle = {
        let id = id.clone();
        move |e| {
            let on = event_target_checked(&e);
            d.update_module(&id, |o| { o.insert("enabled".into(), json!(on)); });
        }
    };
    let body = if let Some(inst) = m.instances.clone() {
        view_instances(d, m.clone(), inst).into_any()
    } else {
        let fields = m.fields.clone();
        let mid = id.clone();
        view! {
            <div class="form">
                {fields.into_iter().map(|f| {
                    let mid = mid.clone();
                    let key = f.key.clone();
                    let current = d.module_cfg(&mid).get("values").and_then(|v| v.get(&key)).and_then(Value::as_str).map(str::to_owned)
                        .or(f.default.clone()).unwrap_or_default();
                    let on_input = move |v: String| { let key = key.clone(); d.update_module(&mid, |o| {
                        let vals = o.entry("values").or_insert_with(|| json!({}));
                        if let Some(obj) = vals.as_object_mut() { obj.insert(key, json!(v)); }
                    }) };
                    view! {
                        <div class="field">
                            <label>{f.label.get()}{f.required.then_some(view! { <span class="req">"*"</span> })}</label>
                            {input_for(&f, current, on_input)}
                        </div>
                    }
                }).collect_view()}
                {m.secrets.clone().into_iter().map(|s| { let n = s.name.clone(); view_secret(d, s, n) }).collect_view()}
            </div>
        }
        .into_any()
    };
    view! {
        <section class="card detail">
            <header>
                <span class=format!("badge-ico {}", m.icon) inner_html=icon(&m.icon)></span>
                <div class="detail-title"><h2>{m.name.get()}</h2><p>{m.summary.get()}</p></div>
                <label class="switch" title=tr("Enable the module")>
                    <input type="checkbox" prop:checked=enabled.clone() on:change=toggle/>
                    <span></span>
                </label>
                <button type="button" class="ghost small close" on:click=move |_| d.open.set(None)>"✕"</button>
            </header>
            <div class="detail-body" class:muted=move || !enabled()>{body}</div>
        </section>
    }
}

fn view_instances(d: Desk, m: ModuleDef, inst: InstancesDef) -> impl IntoView {
    let mid = m.id.clone();
    let list = {
        let mid = mid.clone();
        move || d.config.with(|c| c.get(&mid).and_then(|x| x.get("instances")).and_then(Value::as_array).cloned().unwrap_or_default())
    };
    let add = {
        let mid = mid.clone();
        let m = m.clone();
        move |_| d.update_module(&mid, |o| {
            let mut fresh = serde_json::Map::new();
            for f in &m.fields {
                if let Some(def) = &f.default { fresh.insert(f.key.clone(), json!(def)); }
            }
            let arr = o.entry("instances").or_insert_with(|| json!([]));
            if let Some(a) = arr.as_array_mut() { a.push(Value::Object(fresh)); }
        })
    };
    let label = inst.label.get();
    view! {
        <div class="instances">
            {move || list().into_iter().enumerate().map(|(i, values)| {
                let mid = mid.clone();
                let instance_id = values.get(&inst.id_field).and_then(Value::as_str).unwrap_or("").to_owned();
                let mid_del = mid.clone();
                let remove = move |_| d.update_module(&mid_del, |o| {
                    if let Some(a) = o.get_mut("instances").and_then(Value::as_array_mut) { if i < a.len() { a.remove(i); } }
                });
                let fields = m.fields.clone();
                let ftp = values.get("publish").and_then(Value::as_str) == Some("ftp");
                let secrets: Vec<SecretDef> = m.secrets.iter().filter(|_| m.id != "sites" || ftp).cloned().collect();
                view! {
                    <div class="instance">
                        <header>
                            <b>{format!("{} {}", label, if instance_id.is_empty() { format!("#{}", i + 1) } else { instance_id.clone() })}</b>
                            <button type="button" class="ghost small" on:click=remove>{tr("Remove")}</button>
                        </header>
                        <div class="form">
                            {fields.into_iter().map(|f| {
                                let mid = mid.clone();
                                let key = f.key.clone();
                                let current = values.get(&key).and_then(Value::as_str).map(str::to_owned).or(f.default.clone()).unwrap_or_default();
                                let on_input = move |v: String| { let key = key.clone(); d.update_module(&mid, |o| {
                                    if let Some(item) = o.get_mut("instances").and_then(Value::as_array_mut).and_then(|a| a.get_mut(i)).and_then(Value::as_object_mut) {
                                        item.insert(key, json!(v));
                                    }
                                }) };
                                view! {
                                    <div class="field">
                                        <label>{f.label.get()}{f.required.then_some(view! { <span class="req">"*"</span> })}</label>
                                        {input_for(&f, current, on_input)}
                                    </div>
                                }
                            }).collect_view()}
                            {if instance_id.is_empty() {
                                view! { <p class="help">{tr("Give a short name first: the secrets depend on it.")}</p> }.into_any()
                            } else {
                                secrets.into_iter().map(|s| { let n = s.name.replace("{instance}", &instance_id); view_secret(d, s, n) }).collect_view().into_any()
                            }}
                        </div>
                    </div>
                }
            }).collect_view()}
            <button type="button" class="add" on:click=add>"+ "{inst.add.get()}</button>
        </div>
    }
}

// --- account -------------------------------------------------------------------------

fn view_account(d: Desk) -> impl IntoView {
    let info = d.info.get_untracked().unwrap_or_default();
    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let tab = RwSignal::new("register");
    let busy = RwSignal::new(false);
    let submit = move || {
        let (u, p) = (username.get_untracked(), password.get_untracked());
        let bridge = d.bridge.get_value();
        let which = tab.get_untracked();
        busy.set(true);
        spawn_local(async move {
            let r = if which == "register" { bridge.register(&u, &p).await } else { bridge.login(&u, &p).await };
            busy.set(false);
            match r {
                Ok(_) => {
                    password.set(String::new());
                    d.notify(true, if which == "register" { tr("Account created") } else { tr("Connected") });
                    d.reload();
                }
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    };
    let submit2 = submit.clone();
    let logout = move |_| {
        let bridge = d.bridge.get_value();
        spawn_local(async move {
            if let Err(e) = bridge.logout().await {
                d.notify(false, err_text(e));
            }
        });
    };
    let gh_code = RwSignal::new(None::<(String, String)>);
    let gh_busy = RwSignal::new(false);
    let connect_github = move |_| {
        let bridge = d.bridge.get_value();
        gh_busy.set(true);
        spawn_local(async move {
            match bridge.github_start().await {
                Ok(v) => {
                    let code = js_sys::Reflect::get(&v, &"code".into()).ok().and_then(|x| x.as_string()).unwrap_or_default();
                    let url = js_sys::Reflect::get(&v, &"url".into()).ok().and_then(|x| x.as_string()).unwrap_or_default();
                    gh_code.set(Some((code, url)));
                    let r = bridge.github_wait().await;
                    gh_busy.set(false);
                    gh_code.set(None);
                    match r {
                        Ok(_) => { d.notify(true, tr("GitHub is connected")); d.reload(); }
                        Err(e) => d.notify(false, err_text(e)),
                    }
                }
                Err(e) => { gh_busy.set(false); d.notify(false, err_text(e)) }
            }
        });
    };
    let ssh = info.ssh_public_key.clone();
    let ssh2 = ssh.clone();
    let github = info.secrets.iter().any(|s| s == "git/github.com");
    view! {
        <div class="page account">
            <header class="page-head"><div><h1>{tr("Account")}</h1><p>{tr("Your identity, your keys and your connections.")}</p></div></header>
            <div class="cards two">
                <section class="card">
                    <h2>{ico("account")}{tr("Identity")}</h2>
                    {match info.user.username.clone() {
                        Some(name) => view! {
                            <p class="big">{tr("Signed in as ")}<b>{name}</b></p>
                            <p class="help">{tr("Your modules and your vault follow you on your other devices.")}</p>
                            <button type="button" class="ghost" on:click=logout>{tr("Sign out of this browser")}</button>
                        }.into_any(),
                        None => view! {
                            <p class="help">{tr("You are a guest: everything is bound to this browser. Create an account to find it elsewhere, or sign in to yours.")}</p>
                            <div class="tabs">
                                <button type="button" class:on=move || tab.get() == "register" on:click=move |_| tab.set("register")>{tr("Create an account")}</button>
                                <button type="button" class:on=move || tab.get() == "login" on:click=move |_| tab.set("login")>{tr("Sign in")}</button>
                            </div>
                            <div class="form">
                                <div class="field"><label>{tr("Username")}</label>
                                    <input type="text" autocomplete="username" spellcheck="false" placeholder="a-z, 0-9, . _ -"
                                        prop:value=move || username.get() on:input=move |e| username.set(event_target_value(&e).to_lowercase())/></div>
                                <div class="field"><label>{tr("Password")}</label>
                                    <input type="password" autocomplete=move || if tab.get() == "register" { "new-password" } else { "current-password" }
                                        placeholder=move || if tab.get() == "register" { tr("at least 10 characters") } else { "" }
                                        prop:value=move || password.get() on:input=move |e| password.set(event_target_value(&e))
                                        on:keydown=move |e| if e.key() == "Enter" { submit2() }/></div>
                                <button type="button" class="primary" disabled=move || busy.get() on:click=move |_| submit()>
                                    {move || if tab.get() == "register" { tr("Create my account") } else { tr("Sign me in") }}
                                </button>
                                <Show when=move || tab.get() == "login">
                                    <p class="help">{tr("Signing in reloads the page onto your machine (your disk and your session).")}</p>
                                </Show>
                            </div>
                        }.into_any(),
                    }}
                </section>
                <section class="card">
                    <h2>{ico("key")}{tr("Vault")}</h2>
                    <p class="big">{if info.user.mode == "user" { tr("Your key is held by you") } else { tr("Your key is kept by the server") }}</p>
                    <p class="help">{if info.user.mode == "user" {
                        tr("Nobody else can read your secrets. On a new device you will give it again (or use your passkey).")
                    } else {
                        tr("Encrypted with the server's key: nothing to remember, and your sessions on the server can use it.")
                    }}</p>
                    <p class="help">tr("To change it, open the boot menu's settings (Key section).")</p>
                    <p class="kv"><span>{tr("Secrets")}</span><b>{info.secrets.len()}</b></p>
                </section>
                <section class="card">
                    <h2>{ico("key")}{tr("SSH key")}</h2>
                    <p class="help">{tr("Your machine uses it for git and SSH; the private key stays in this page, never in the machine. Add the public key at your host or on GitHub.")}</p>
                    {match ssh {
                        Some(k) => view! {
                            <pre class="mono">{k}</pre>
                            <button type="button" class="ghost" on:click=move |_| { if let Some(k) = &ssh2 { d.bridge.get_value().copy(k); d.notify(true, tr("Copied")); } }>{tr("Copy")}</button>
                        }.into_any(),
                        None => view! { <p class="help">{tr("Available once your vault is unlocked.")}</p> }.into_any(),
                    }}
                </section>
                <section class="card">
                    <h2>{ico("home")}{crate::i18n::tr("Language")}</h2>
                    <div class="tabs">
                        <button type="button" class:on={crate::i18n::lang() == crate::i18n::Lang::En}
                            on:click=move |_| d.bridge.get_value().set_language("en")>{tr("English")}</button>
                        <button type="button" class:on={crate::i18n::lang() == crate::i18n::Lang::Fr}
                            on:click=move |_| d.bridge.get_value().set_language("fr")>{tr("Français")}</button>
                    </div>
                    <p class="help">{crate::i18n::tr("Changing it reloads the page (your session resumes).")}</p>
                </section>
                <section class="card">
                    <h2>{ico("github")}"GitHub"</h2>
                    {if github {
                        view! { <p class="big ok">{tr("Connected")}</p><p class="help">{tr("git on github.com uses your token, through the vault.")}</p> }.into_any()
                    } else {
                        view! {
                            <p class="help">{tr("To clone and publish your sites. You confirm on github.com with a code; the token goes to your vault.")}</p>
                            {move || gh_code.get().map(|(code, url)| view! {
                                <div class="device-code">
                                    <small>{tr("Type this code at")}</small>
                                    <a href=url.clone() target="_blank" rel="noopener">{url.clone()}</a>
                                    <b class="code">{code}</b>
                                    <span class="wait"><span class="spinner"></span>{tr("Waiting for GitHub…")}</span>
                                </div>
                            })}
                            <button type="button" class="primary" disabled=move || gh_busy.get() on:click=connect_github>{tr("Connect GitHub")}</button>
                        }.into_any()
                    }}
                </section>
            </div>
        </div>
    }
}

// --- admin ---------------------------------------------------------------------------

fn view_admin(d: Desk) -> impl IntoView {
    let rows = RwSignal::new(None::<Vec<UserRow>>);
    let bridge = d.bridge.get_value();
    spawn_local(async move {
        match bridge.admin_users().await {
            Ok(v) => match serde_wasm_bindgen::from_value::<Vec<UserRow>>(v) {
                Ok(list) => rows.set(Some(list)),
                Err(e) => d.notify(false, e.to_string()),
            },
            Err(e) => d.notify(false, err_text(e)),
        }
    });
    let act = move |id: String| {
        let bridge = d.bridge.get_value();
        spawn_local(async move {
            if let Err(e) = bridge.impersonate(&id).await { d.notify(false, err_text(e)) }
        });
    };
    view! {
        <div class="page admin-page">
            <header class="page-head"><div>
                <h1>{tr("Admin")}</h1>
                <p>{tr("Every user of this server. Configure opens their machine in this tab, as them, for one hour; it is written in their access log. Secrets held by the user stay unreadable.")}</p>
            </div></header>
            <section class="card">
                {move || match rows.get() {
                    None => view! { <p class="help">{tr("Loading…")}</p> }.into_any(),
                    Some(list) => view! {
                        <table class="users">
                            <thead><tr>
                                <th>{tr("User")}</th><th>{tr("Key")}</th><th>{tr("Modules")}</th><th>{tr("Secrets")}</th><th></th>
                            </tr></thead>
                            <tbody>
                                {list.into_iter().map(|u| {
                                    let id = u.id.clone();
                                    let short = u.id.chars().take(8).collect::<String>();
                                    view! {
                                        <tr>
                                            <td><b>{u.username.clone().unwrap_or_else(|| tr("Guest").into())}</b><small class="mono">{short}</small></td>
                                            <td>{if u.mode == "user" { tr("held by the user") } else { tr("kept by the server") }}</td>
                                            <td>{if u.modules.is_empty() { "—".to_string() } else { u.modules.join(", ") }}</td>
                                            <td>{u.secrets}</td>
                                            <td><button type="button" class="ghost small" on:click=move |_| act(id.clone())>{tr("Configure")}</button></td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    }.into_any(),
                }}
            </section>
            <section class="card">
                <h2>{tr("To do")}</h2>
                <p class="help">{tr("Planned: warn the user when an admin acts as them, or ask for their consent first (an access request).")}</p>
            </section>
        </div>
    }
}

// --- the assistant: personality and directives ----------------------------------------

#[derive(Clone, Deserialize, serde::Serialize, PartialEq)]
struct Directive {
    id: String,
    text: String,
}

#[derive(Clone, Deserialize, PartialEq)]
struct PersonalityInfo {
    id: String,
    name: String,
    summary: String,
}

#[derive(Clone, Deserialize, PartialEq, Default)]
struct ProfileInfo {
    personality: String,
    #[serde(default)]
    user: Vec<Directive>,
    #[serde(default)]
    session: Vec<Directive>,
    #[serde(default)]
    orga: Vec<Directive>,
    #[serde(default)]
    personalities: Vec<PersonalityInfo>,
}

fn to_js<T: serde::Serialize>(v: &T) -> JsValue {
    js_sys::JSON::parse(&serde_json::to_string(v).unwrap_or_else(|_| "null".into())).unwrap_or(JsValue::NULL)
}

fn view_assistant(d: Desk) -> impl IntoView {

    let profile = RwSignal::new(None::<ProfileInfo>);
    let bridge = d.bridge.get_value();
    spawn_local(async move {
        match bridge.profile().await {
            Ok(v) => match serde_wasm_bindgen::from_value::<ProfileInfo>(v) {
                Ok(p) => profile.set(Some(p)),
                Err(e) => d.notify(false, e.to_string()),
            },
            Err(e) => d.notify(false, err_text(e)),
        }
    });
    let save_user = move |p: ProfileInfo| {
        let bridge = d.bridge.get_value();
        spawn_local(async move {
            match bridge.save_profile(&p.personality, to_js(&p.user)).await {
                Ok(_) => d.notify(true, tr("Saved")),
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    };
    let save_session = move |list: Vec<Directive>| {
        let bridge = d.bridge.get_value();
        spawn_local(async move {
            match bridge.save_session(to_js(&list)).await {
                Ok(_) => d.notify(true, tr("Saved")),
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    };
    let pick = move |id: String| {
        profile.update(|p| if let Some(p) = p { p.personality = id });
        if let Some(p) = profile.get_untracked() { save_user(p) }
    };
    // A directives list for a scope: add, remove; orga is read-only.
    let list = move |scope: &'static str| {
        let draft = RwSignal::new(String::new());
        let items = move || profile.with(|p| p.as_ref().map(|p| match scope { "user" => p.user.clone(), "session" => p.session.clone(), _ => p.orga.clone() }).unwrap_or_default());
        let commit = move |next: Vec<Directive>| {
            profile.update(|p| if let Some(p) = p { match scope { "user" => p.user = next.clone(), "session" => p.session = next.clone(), _ => {} } });
            match scope {
                "user" => if let Some(p) = profile.get_untracked() { save_user(p) },
                "session" => save_session(next),
                _ => {}
            }
        };
        let add = move || {
            let text = draft.get_untracked().trim().to_owned();
            if text.is_empty() { return }
            let mut next = items();
            next.push(Directive { id: format!("{}-{}", scope, js_sys::Date::now() as u64), text });
            draft.set(String::new());
            commit(next);
        };
        let add2 = add.clone();
        let (title, help) = match scope {
            "orga" => (tr(tr("Organisation")), tr("Set by your organisation; they come first and cannot be changed here. (No organisation yet.)")),
            "user" => (tr("Yours"), tr("Kept with your account, on every device and session.")),
            _ => (tr("This session"), tr("For this session only; they win over the others.")),
        };
        view! {
            <section class="card directives">
                <h2>{title}</h2>
                <p class="help">{help}</p>
                <ul class="dlist">
                    {move || items().into_iter().map(|it| {
                        let id = it.id.clone();
                        view! {
                            <li>
                                <span>{it.text.clone()}</span>
                                {(scope != "orga").then(|| view! {
                                    <button type="button" class="ghost small" on:click=move |_| {
                                        let next: Vec<Directive> = items().into_iter().filter(|x| x.id != id).collect();
                                        commit(next)
                                    }>{tr("Remove")}</button>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
                {(scope != "orga").then(|| view! {
                    <div class="secret-row">
                        <input type="text" placeholder=tr("e.g. Always answer in French") prop:value=move || draft.get()
                            on:input=move |e| draft.set(event_target_value(&e))
                            on:keydown=move |e| if e.key() == "Enter" { add2() }/>
                        <button type="button" class="ghost" on:click=move |_| add()>{tr("Add")}</button>
                    </div>
                })}
            </section>
        }
    };
    view! {
        <div class="page assistant-page">
            <header class="page-head"><div>
                <h1>{tr(tr("Assistant"))}</h1>
                <p>{tr("Who your assistant is, and the rules it follows. Everything here is also in ~/.session-config/, readable in the code interface.")}</p>
            </div></header>
            {move || profile.get().map(|p| view! {
                <section>
                    <h2 class="section">{tr("Personality")}</h2>
                    <div class="cards personalities">
                        {p.personalities.clone().into_iter().map(|x| {
                            let id = x.id.clone();
                            let on = p.personality == x.id;
                            view! {
                                <button type="button" class="card personality" class:selected=on on:click=move |_| pick(id.clone())>
                                    <b>{x.name.clone()}</b><small>{x.summary.clone()}</small>
                                </button>
                            }
                        }).collect_view()}
                    </div>
                    <p class="help">{tr("Whatever the personality, the house rules stay: it asks before sending, publishing, paying or deleting.")}</p>
                </section>
            })}
            <h2 class="section">{tr(tr("Directives"))}</h2>
            <div class="cards three-cols">{list("session")}{list("user")}{list("orga")}</div>
        </div>
    }
}

// --- spaces --------------------------------------------------------------------------

fn view_space(d: Desk, space: String) -> impl IntoView {
    let m = d.info.with_untracked(|i| i.as_ref().and_then(|i| i.catalog.iter().find(|m| m.space.as_deref() == Some(&space)).cloned()));
    let Some(m) = m else { return view! { <div class="page"><p>{tr("Unknown space.")}</p></div> }.into_any() };
    let (lines, ask): (&[&str], &str) = match space.as_str() {
        "courrier" => (&[tr("Your mailboxes at a glance, sorted by Baloo (urgent, invoices, to answer)"), tr("Read, reply: Baloo drafts, you send"), tr("An invoice received goes to the accounting in one click")],
            tr("\"Baloo, what important came in since yesterday?\"")),
        "compta" => (&[tr("Clients, time spent, what is left to invoice"), tr("Invoices with the Swiss QR-bill: draft, validation, sending"), tr("Payments and unpaid invoices")],
            tr("\"Baloo, what is left to invoice this month?\"")),
        "sites" => (&[tr("Your sites and their unpublished changes"), tr("Edit and preview live"), tr("Publish to GitHub, over FTP or SSH, with a history to go back")],
            tr("\"Baloo, change the opening hours on my site\"")),
        _ => (&[], ""),
    };
    let status = d.status(&m);
    let id = m.id.clone();
    view! {
        <div class="page space-page">
            <header class="page-head">
                <div class="with-ico"><span class=format!("badge-ico big {}", m.icon) inner_html=icon(&m.icon)></span>
                    <div><h1>{m.name.get()}</h1><p>{m.summary.get()}</p></div></div>
                {status_chip(status)}
            </header>
            <section class="card empty">
                <h2>{tr("This space is coming soon")}</h2>
                <p>{tr("What it will do:")}</p>
                <ul>{lines.iter().map(|l| view! { <li>{*l}</li> }).collect_view()}</ul>
                <p class="help">{tr("Meanwhile, Baloo can already take care of it when you ask, for example:")}</p>
                <blockquote>{ask}</blockquote>
                <button type="button" class="ghost" on:click=move |_| { d.page.set(Page::Modules); d.open.set(Some(id.clone())) }>{tr("Module settings")}</button>
            </section>
        </div>
    }
    .into_any()
}
