//! The user interface ("Bureau"): home, the user's spaces, and one Réglages
//! page in four sections (Me: account, language, key, SSH; Machine: size,
//! what is kept, the interface at startup, for the next start; Assistant:
//! personality, directives, model; Connections: the modules and GitHub),
//! with the assistant (Baloo) at hand. The page gives a bridge
//! (`DeskBridge`, ui/src/desk.ts) for everything outside this component:
//! the VM, the vault, nixontabd.
//!
//! Modules ("connections" for the user) come from a catalogue
//! (ui/public/modules/<id>/module.json, loaded by ui/src/catalog.ts): fields (saved, no secrets, in the user's
//! module configuration on nixontabd) and secrets (each saved in the vault,
//! encrypted to the user's key).

use std::collections::BTreeMap;
use std::rc::Rc;

use leptos::mount::mount_to;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::i18n::{Text, tr, trf};
use crate::machine::{Knob, PRESETS, fmt_cpus, fmt_disk, fmt_memory, preset, preset_name, preset_of};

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
    #[wasm_bindgen(method, catch, js_name = changePassword)]
    async fn change_password(this: &DeskBridge, current: &str, new: &str) -> Result<JsValue, JsValue>;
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
    #[wasm_bindgen(method, catch, js_name = setNetwork)]
    async fn set_network(this: &DeskBridge, id: &str, allowed: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = stopImpersonating)]
    async fn stop_impersonating(this: &DeskBridge) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, js_name = mountAssistant)]
    fn mount_assistant(this: &DeskBridge, el: web_sys::HtmlElement);
    /// Remember the machine's choice for the next start.
    #[wasm_bindgen(method, js_name = saveMachine)]
    fn save_machine(this: &DeskBridge, choice: JsValue);
    /// Remember it and restart now (the page reloads into it).
    #[wasm_bindgen(method, catch, js_name = restartMachine)]
    async fn restart_machine(this: &DeskBridge, choice: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, js_name = setStartInterface)]
    fn set_start_interface(this: &DeskBridge, ui: &str);
    /// The key's actions (newKey, toServer, keep, unlock, unlockPasskey): the key's new state.
    #[wasm_bindgen(method, catch, js_name = keyAction)]
    async fn key_action(this: &DeskBridge, name: &str, arg: JsValue) -> Result<JsValue, JsValue>;
    /// The Courrier space: a page of envelopes (himalaya's JSON) and a message's text.
    #[wasm_bindgen(method, catch, js_name = mailList)]
    async fn mail_list(this: &DeskBridge, account: &str, page: u32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = mailRead)]
    async fn mail_read(this: &DeskBridge, account: &str, id: &str) -> Result<JsValue, JsValue>;
    /// The onboarding is done (remembered in the user's settings).
    #[wasm_bindgen(method, js_name = finishOnboarding)]
    fn finish_onboarding(this: &DeskBridge);
    /// Run a module's test command in the VM: `{ ok, output }` (ui/src/desk.ts).
    #[wasm_bindgen(method, catch, js_name = testConnection)]
    async fn test_connection(this: &DeskBridge, command: JsValue, values: JsValue) -> Result<JsValue, JsValue>;
}

// --- what the page gives ------------------------------------------------------------

#[derive(Clone, Deserialize, PartialEq)]
struct Opt {
    value: String,
    label: Text,
}

/// A module's value, as the Bureau draws it (from a manifest's value param).
#[derive(Clone, PartialEq)]
struct FieldDef {
    key: String,
    label: Text,
    /// The manifest's type: text, slug, email, email-list, url, hostport, path, model, select.
    kind: String,
    default: Option<String>,
    placeholder: Text,
    required: bool,
    options: Vec<Opt>,
    /// A regular expression the value must match.
    pattern: Option<String>,
    /// Shown and needed only when these selects have these values.
    when: BTreeMap<String, String>,
}

/// An identifier as the vault and the files want it: "Perso É" → "perso-e".
fn slug(v: &str) -> String {
    let mut out = String::new();
    for c in v.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            c if c.is_ascii_lowercase() || c.is_ascii_digit() => c,
            _ => '-',
        };
        if !(c == '-' && (out.is_empty() || out.ends_with('-'))) {
            out.push(c);
        }
    }
    out.chars().take(32).collect()
}

fn is_email(v: &str) -> bool {
    v.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !b.starts_with('.') && !b.ends_with('.') && !v.contains(char::is_whitespace))
}

fn is_hostport(v: &str) -> bool {
    let host_ok = |h: &str| !h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    match v.rsplit_once(':') {
        Some((h, p)) => host_ok(h) && p.parse::<u16>().is_ok_and(|p| p > 0),
        None => host_ok(v),
    }
}

/// Why a field's value is not valid, if it is not (empty is the "required" check's job).
/// The same rules as the server's (server/src/catalog.rs), so a save is not refused there.
fn field_problem(f: &FieldDef, v: &str) -> Option<String> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    let msg = match f.kind.as_str() {
        "email" if !is_email(v) => tr("not an email address"),
        "email-list" if !v.split([',', ' ', '\n']).filter(|s| !s.is_empty()).all(is_email) => tr("email addresses, separated by commas"),
        "url" if !(v.starts_with("https://") || v.starts_with("http://")) => tr("an address starting with https://"),
        "hostport" if !is_hostport(v) => tr("a server name, and its port after a colon if needed"),
        "slug" if !v.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') || v.len() > 32 => tr("lowercase letters, digits and -"),
        "file-path" if !(v.starts_with('/') && !v.ends_with('/') && !v.split('/').any(|p| p == ".." || p == ".")
            && !["/nix", "/proc", "/sys", "/dev"].iter().any(|p| v == *p || v.starts_with(&format!("{p}/")))) => tr("a full path, like /home/user/.config/app/token (not in /nix, /proc, /sys, /dev)"),
        _ if f.pattern.as_ref().is_some_and(|p| !js_sys::RegExp::new(p, "").test(v)) => tr("lowercase letters, digits and -"),
        _ => return None,
    };
    Some(msg.to_string())
}

/// Do these values meet a `when` (each named select has that value, or that default)?
fn shows(fields: &[FieldDef], when: &BTreeMap<String, String>, values: &Value) -> bool {
    when.iter().all(|(k, want)| {
        let v = values.get(k).and_then(Value::as_str).map(str::to_owned)
            .or_else(|| fields.iter().find(|f| &f.key == k).and_then(|f| f.default.clone()))
            .unwrap_or_default();
        &v == want
    })
}

#[derive(Clone, PartialEq)]
struct SecretDef {
    /// Its vault name; `{instance}` is the instance's id.
    name: String,
    label: Text,
    help: Text,
    when: BTreeMap<String, String>,
}

#[derive(Clone, PartialEq)]
struct InstancesDef {
    label: Text,
    add: Text,
    id_field: String,
    /// The value that names an instance for the user (a mailbox's address), if any.
    label_field: Option<String>,
}

/// A module as the Bureau uses it, from its format 2 manifest (ui/public/modules/,
/// doc/functionnalities/module-marketplace.md). `id` is its key in the
/// configuration (the manifest's legacyId until the Bureau reads version 2).
#[derive(Clone, Deserialize, PartialEq)]
#[serde(from = "ManifestDef")]
struct ModuleDef {
    id: String,
    /// provider, agent or project.
    kind: String,
    name: Text,
    icon: String,
    summary: Text,
    space: Option<String>,
    instances: Option<InstancesDef>,
    fields: Vec<FieldDef>,
    secrets: Vec<SecretDef>,
    /// "Test the connection": a command run in the VM, `{param}` from the instance's values.
    test: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct ParamDef {
    name: String,
    kind: String,
    #[serde(rename = "type", default)]
    vtype: String,
    #[serde(default)]
    label: Text,
    #[serde(default)]
    placeholder: Text,
    #[serde(default)]
    default: Option<String>,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    pattern: Option<String>,
    #[serde(default)]
    options: Vec<Opt>,
    #[serde(default)]
    when: BTreeMap<String, String>,
    #[serde(default)]
    secret: String,
    #[serde(default)]
    help: Text,
}

#[derive(Deserialize)]
struct ManifestInstances {
    label: Text,
    add: Text,
    #[serde(rename = "idParam")]
    id_param: String,
    #[serde(rename = "labelParam", default)]
    label_param: Option<String>,
}

#[derive(Deserialize)]
struct TestDef {
    command: Vec<String>,
}

#[derive(Deserialize)]
struct ManifestDef {
    #[serde(rename = "legacyId")]
    legacy_id: String,
    kind: String,
    name: Text,
    icon: String,
    summary: Text,
    #[serde(default)]
    space: Option<String>,
    #[serde(default)]
    instances: Option<ManifestInstances>,
    #[serde(default)]
    params: Vec<ParamDef>,
    #[serde(default)]
    test: Option<TestDef>,
}

impl From<ManifestDef> for ModuleDef {
    fn from(m: ManifestDef) -> Self {
        let id_param = m.instances.as_ref().map(|i| format!("{{{}}}", i.id_param));
        let (values, secrets): (Vec<ParamDef>, Vec<ParamDef>) = m.params.into_iter().partition(|p| p.kind == "value");
        ModuleDef {
            id: m.legacy_id,
            kind: m.kind,
            name: m.name,
            icon: m.icon,
            summary: m.summary,
            space: m.space,
            fields: values.into_iter().map(|p| FieldDef {
                key: p.name, label: p.label, kind: p.vtype, default: p.default, placeholder: p.placeholder,
                required: p.required, options: p.options, pattern: p.pattern, when: p.when,
            }).collect(),
            secrets: secrets.into_iter().map(|p| SecretDef {
                name: match &id_param { Some(ip) => p.secret.replace(ip.as_str(), "{instance}"), None => p.secret },
                label: p.label, help: p.help, when: p.when,
            }).collect(),
            instances: m.instances.map(|i| InstancesDef { label: i.label, add: i.add, id_field: i.id_param, label_field: i.label_param }),
            test: m.test.map(|t| t.command),
        }
    }
}

const ASSIST_WIDE_KEY: &str = "nixontab.assist.wide";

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
    /// Their machine may reach the Internet (an admin granted it).
    #[serde(default)]
    network: bool,
}

/// The running machine.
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
    /// Why the changes are not kept although they were meant to be.
    #[serde(rename = "keepBlocked", default)]
    keep_blocked: Option<String>,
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
    /// Who holds the key, and whether it is here.
    #[serde(default)]
    key: KeyInfo,
    /// The machine's bounds on this device and the choice for the next start.
    #[serde(default)]
    next: Option<NextStart>,
    /// The user went through the onboarding (or had set things up before it existed).
    #[serde(default = "yes")]
    onboarded: bool,
}

fn yes() -> bool {
    true
}

/// The user's age key, as the page tells it (each key action gives it again).
#[derive(Clone, Deserialize, PartialEq, Default)]
struct KeyInfo {
    /// "server" or "user": who holds the key.
    #[serde(default)]
    mode: String,
    #[serde(default)]
    locked: bool,
    /// Kept on this device behind a passkey.
    #[serde(default)]
    kept: bool,
    #[serde(default)]
    passkeys: bool,
    /// A key just made: shown once.
    #[serde(default)]
    key: Option<String>,
}

/// What the next start uses (Réglages › Machine): boot-time settings.
#[derive(Clone, Deserialize, PartialEq, Default)]
struct NextStart {
    cpus: Knob,
    #[serde(rename = "memoryMiB")]
    memory_mib: Knob,
    #[serde(rename = "diskGiB", default)]
    disk_gib: Option<Knob>,
    #[serde(default)]
    keep: bool,
    /// Why the changes cannot be kept in this browser, if they cannot.
    #[serde(rename = "keepBlocked", default)]
    keep_blocked: Option<String>,
    /// The interface at startup: "user" (the Bureau) or "code".
    #[serde(default)]
    ui: String,
}

#[derive(Clone, PartialEq)]
enum Page {
    /// A new user's first steps: language, what they want to do, connect it, Baloo.
    Onboarding,
    Home,
    Admin,
    /// Réglages, at `Desk::section`.
    Settings,
    Space(String),
}

/// The Réglages page's sections.
#[derive(Clone, Copy, PartialEq)]
enum Section {
    Me,
    Machine,
    Assistant,
    Connections,
}

#[derive(Clone, Copy)]
struct Desk {
    bridge: StoredValue<Rc<DeskBridge>, LocalStorage>,
    info: RwSignal<Option<Info>>,
    page: RwSignal<Page>,
    /// The Réglages section shown.
    section: RwSignal<Section>,
    /// The module open in Réglages › Connections.
    open: RwSignal<Option<String>>,
    /// The configuration being edited (saved with tr("Save")).
    config: RwSignal<Value>,
    dirty: RwSignal<bool>,
    toast: RwSignal<Option<(bool, String)>>,
    assist_open: RwSignal<bool>,
    /// The assistant takes the main area (long conversations); remembered.
    assist_wide: RwSignal<bool>,
}

fn err_text(v: JsValue) -> String {
    let msg = js_sys::Reflect::get(&v, &"message".into()).ok().and_then(|m| m.as_string()).or_else(|| v.as_string());
    msg.map(|m| crate::i18n::tr_msg(&m)).unwrap_or_else(|| crate::i18n::tr("failed").into())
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
                        let first = d.info.with_untracked(Option::is_none);
                        // A new user: the first steps, whatever page the Bureau was asked to open on
                        // (a lean machine opens Réglages › Connexions).
                        if first && !info.onboarded {
                            d.page.set(Page::Onboarding);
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

    /// Open Réglages at a section.
    fn settings(&self, s: Section) {
        self.section.set(s);
        self.open.set(None);
        self.page.set(Page::Settings);
        self.set_assist_wide(false);
    }

    /// Open Réglages › Connections at a module.
    fn connection(&self, id: &str) {
        self.settings(Section::Connections);
        self.open.set(Some(id.to_owned()));
    }

    fn set_assist_wide(&self, on: bool) {
        self.assist_wide.set(on);
        if let Some(s) = crate::local_storage() {
            let _ = s.set_item(ASSIST_WIDE_KEY, if on { "1" } else { "0" });
        }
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
        let filled = |values: &Value| m.fields.iter().filter(|f| f.required && shows(&m.fields, &f.when, values))
            .all(|f| values.get(&f.key).and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty()));
        let has = |name: &str| secrets.iter().any(|s| s == name);
        let ok = if let Some(inst) = &m.instances {
            let list = cfg.get("instances").and_then(Value::as_array).cloned().unwrap_or_default();
            !list.is_empty()
                && list.iter().all(|i| {
                    let id = i.get(&inst.id_field).and_then(Value::as_str).unwrap_or("");
                    filled(i) && m.secrets.iter().filter(|s| shows(&m.fields, &s.when, i)).all(|s| has(&s.name.replace("{instance}", id)))
                })
        } else {
            let values = cfg.get("values").cloned().unwrap_or_default();
            filled(&values) && m.secrets.iter().filter(|s| shows(&m.fields, &s.when, &values)).all(|s| has(&s.name))
        };
        if ok { "ready" } else { "todo" }
    }
}

// --- icons ---------------------------------------------------------------------------

fn icon(name: &str) -> &'static str {
    match name {
        "language" => r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17"/><path d="M12 3.5c2.4 2.4 3.5 5.2 3.5 8.5s-1.1 6.1-3.5 8.5c-2.4-2.4-3.5-5.2-3.5-8.5s1.1-6.1 3.5-8.5z"/></svg>"#,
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
        "settings" => r#"<svg viewBox="0 0 24 24"><path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/></svg>"#,
        "search" => r#"<svg viewBox="0 0 24 24"><circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5"/></svg>"#,
        "link" => r#"<svg viewBox="0 0 24 24"><path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/></svg>"#,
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
    desk: Desk,
}

impl Section {
    /// "me", "machine", "assistant", "connections" (anything else: me).
    fn parse(s: &str) -> Section {
        match s {
            "machine" => Section::Machine,
            "assistant" => Section::Assistant,
            "connections" => Section::Connections,
            _ => Section::Me,
        }
    }
}

#[wasm_bindgen]
impl DeskView {
    #[wasm_bindgen(constructor)]
    pub fn new(parent: web_sys::HtmlElement, bridge: DeskBridge) -> DeskView {
        let d = Desk {
            bridge: StoredValue::new_local(Rc::new(bridge)),
            info: RwSignal::new(None),
            page: RwSignal::new(Page::Home),
            section: RwSignal::new(Section::Me),
            open: RwSignal::new(None),
            config: RwSignal::new(json!({})),
            dirty: RwSignal::new(false),
            toast: RwSignal::new(None),
            assist_open: RwSignal::new(true),
            assist_wide: RwSignal::new(crate::local_storage().and_then(|s| s.get_item(ASSIST_WIDE_KEY).ok().flatten()).as_deref() == Some("1")),
        };
        d.reload();
        let handle = mount_to(parent, move || view_desk(d).into_any());
        DeskView { _handle: handle, desk: d }
    }

    /// Open Réglages at a section ("me", "machine", "assistant",
    /// "connections"); with `module`, Connexions at that module (e.g. "mail").
    #[wasm_bindgen(js_name = showSettings)]
    pub fn show_settings(&self, section: &str, module: Option<String>) {
        match module {
            Some(id) => self.desk.connection(&id),
            None => self.desk.settings(Section::parse(section)),
        }
    }

    /// Back to Accueil.
    #[wasm_bindgen(js_name = showHome)]
    pub fn show_home(&self) {
        self.desk.page.set(Page::Home);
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
                on:click=move |_| { d.page.set(page.clone()); d.open.set(None); d.set_assist_wide(false) }>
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
        <div class="desk" class:assist-closed=move || !d.assist_open.get() class:assist-wide=move || d.assist_open.get() && d.assist_wide.get()>
            <aside class="side">
                <div class="brand">
                    <span class="flake" inner_html=crate::splash::SNOWFLAKE></span>
                    <b>"Mowgli"</b>
                </div>
                <nav>
                    {nav(Page::Home, tr("Home"), "home")}
                    <div class="nav-title">{tr("Spaces")}</div>
                    {move || {
                        let list = spaces();
                        view! { {list} }
                    }}
                    <Show when=move || d.info.with(|i| i.as_ref().is_some_and(|i| !i.catalog.iter().any(|m| m.space.is_some() && d.enabled(&m.id))))>
                        <p class="nav-empty">{tr("Add a connection to see its spaces.")}</p>
                    </Show>
                    <div class="nav-gap"></div>
                    {nav(Page::Settings, tr("Settings"), "settings")}
                    <Show when=move || d.info.with(|i| i.as_ref().is_some_and(|i| i.user.admin))>
                        {nav(Page::Admin, tr("Admin"), "key")}
                    </Show>
                </nav>
                <div class="side-foot">
                    <button type="button" class="who" on:click=move |_| d.settings(Section::Me)>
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
                {move || d.info.with(|i| i.as_ref().and_then(|i| i.machine.keep_blocked.clone())).map(|why| view! {
                    <div class="notice-bar">{crate::i18n::tr_msg(&why)}</div>
                })}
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
                {move || {
                    // The pages are drawn again when the info changes (a save, a reload), but
                    // not the onboarding: its steps are its own state.
                    let page = d.page.get();
                    if page != Page::Onboarding { d.info.track(); }
                    match d.info.with_untracked(Option::is_some).then_some(()) {
                    None => view! { <div class="loading"><span class="spinner"></span>{tr("Loading…")}</div> }.into_any(),
                    Some(_) => match page {
                        Page::Onboarding => view_onboarding(d).into_any(),
                        Page::Home => view_home(d).into_any(),
                        Page::Admin => view_admin(d).into_any(),
                        Page::Settings => view_settings(d).into_any(),
                        Page::Space(s) => view_space(d, s).into_any(),
                    },
                    }
                }}
            </main>
            <aside class="assist">
                <header>
                    {ico("assistant")}<b>"Baloo"</b>
                    <button type="button" class="ghost small assist-expand" on:click=move |_| d.set_assist_wide(!d.assist_wide.get_untracked())
                        title=move || if d.assist_wide.get() { tr("Back to the side panel") } else { tr("Expand the assistant") }>
                        {move || if d.assist_wide.get() { "⤡" } else { "⤢" }}</button>
                    <button type="button" class="ghost small" on:click=move |_| { d.assist_open.update(|o| *o = !*o); d.set_assist_wide(false) }
                        title=tr("Show / hide the assistant")>{move || if d.assist_open.get() { "›" } else { "‹" }}</button>
                </header>
                <div class="assist-body" node_ref=assist_ref></div>
            </aside>
            {move || d.toast.get().map(|(ok, msg)| view! { <div class="toast" class:bad=!ok>{msg}</div> })}
        </div>
    }
}

// --- onboarding ----------------------------------------------------------------------

/// Save the configuration now (the onboarding's steps save as they go).
fn save_now(d: Desk, then: impl FnOnce() + 'static) {
    let cfg = d.config.get_untracked();
    let bridge = d.bridge.get_value();
    spawn_local(async move {
        let params = js_sys::JSON::parse(&cfg.to_string()).unwrap_or(JsValue::NULL);
        match bridge.save_modules(params).await {
            Ok(_) => {
                d.dirty.set(false);
                d.reload();
                then();
            }
            Err(e) => d.notify(false, err_text(e)),
        }
    });
}

/// A new user's first steps (ux-overhaul.md, proposal 3): the language, what
/// they want to do (in plain words, from the modules' manifests), connecting
/// those one by one, then Baloo. Skippable at every step; done once, for the
/// user (their settings, on the server).
fn view_onboarding(d: Desk) -> impl IntoView {
    let step = RwSignal::new(0usize);
    let chosen = RwSignal::new(Vec::<String>::new());
    let at = RwSignal::new(0usize); // which chosen module is being connected
    let catalog: Vec<ModuleDef> = d.info.with_untracked(|i| i.as_ref().map(|i| i.catalog.clone()).unwrap_or_default());
    let choices: Vec<ModuleDef> = catalog.iter().filter(|m| m.kind != "agent").cloned().collect();
    let assistant = catalog.iter().find(|m| m.kind == "agent").cloned();
    let finish = move || {
        d.bridge.get_value().finish_onboarding();
        d.page.set(Page::Home);
    };
    let fr = crate::i18n::lang() == crate::i18n::Lang::Fr;
    let lang_btn = move |code: &'static str, label: &'static str, on: bool| view! {
        <button type="button" class="card choice" class:selected=on on:click=move |_| d.bridge.get_value().set_language(code)>
            <b>{label}</b>
        </button>
    };
    let dots = move || view! {
        <div class="onb-dots">{(0..4).map(|i| view! { <span class:on=move || { step.get() == i } class:done=move || { step.get() > i }></span> }).collect_view()}</div>
    };
    view! {
        <div class="onboarding">
            {dots}
            {move || match step.get() {
                0 => view! {
                    <section class="onb-step">
                        <h1>{tr("Welcome")}</h1>
                        <p class="lead">{tr("Mowgli is your machine in this tab, with Baloo, an assistant who takes care of your mail, your accounting and your websites. A few questions and you are set.")}</p>
                        <h2>{tr("Your language")}</h2>
                        <div class="cards choices two">{lang_btn("fr", "Français", fr)}{lang_btn("en", "English", !fr)}</div>
                        <footer>
                            <button type="button" class="ghost" on:click=move |_| finish()>{tr("Skip, I will look around")}</button>
                            <button type="button" class="primary" on:click=move |_| step.set(1)>{tr("Continue")}</button>
                        </footer>
                    </section>
                }.into_any(),
                1 => {
                    let choices = choices.clone();
                    let catalog_ids = catalog.clone();
                    view! {
                        <section class="onb-step">
                            <h1>{tr("What do you want to do?")}</h1>
                            <p class="lead">{tr("Pick what you need; you can add the rest later in Settings › Connections.")}</p>
                            <div class="cards choices">
                                {choices.into_iter().map(|m| {
                                    let id = m.id.clone();
                                    let id2 = m.id.clone();
                                    view! {
                                        <button type="button" class="card choice module" class:selected=move || chosen.with(|c| c.contains(&id))
                                            on:click=move |_| chosen.update(|c| if let Some(p) = c.iter().position(|x| *x == id2) { c.remove(p); } else { c.push(id2.clone()); })>
                                            <span class=format!("badge-ico {}", m.icon) inner_html=icon(&m.icon)></span>
                                            <span class="module-txt"><b>{m.name.get()}</b><small>{m.summary.get()}</small></span>
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                            <footer>
                                <button type="button" class="ghost" on:click=move |_| step.set(0)>{tr("Back")}</button>
                                <button type="button" class="primary" on:click=move |_| {
                                    let ids = chosen.get_untracked();
                                    if ids.is_empty() { step.set(3); return; }
                                    for id in &ids {
                                        // A module with instances (a mailbox, a site) starts with one, its form open.
                                        let fresh = catalog_ids.iter().find(|m| &m.id == id).filter(|m| m.instances.is_some()).map(|m| {
                                            Value::Object(m.fields.iter().filter_map(|f| f.default.clone().map(|v| (f.key.clone(), json!(v)))).collect())
                                        });
                                        d.update_module(id, |o| {
                                            o.insert("enabled".into(), json!(true));
                                            if let Some(fresh) = fresh {
                                                let list = o.entry("instances").or_insert_with(|| json!([]));
                                                if list.as_array().is_some_and(Vec::is_empty) { list.as_array_mut().unwrap().push(fresh); }
                                            }
                                        });
                                    }
                                    at.set(0);
                                    save_now(d, move || step.set(2));
                                }>{move || if chosen.with(Vec::is_empty) { tr("Nothing for now") } else { tr("Continue") }}</button>
                            </footer>
                        </section>
                    }.into_any()
                }
                2 => {
                    let catalog = catalog.clone();
                    view! {
                        <section class="onb-step">
                            {move || {
                                let ids = chosen.get();
                                let i = at.get().min(ids.len().saturating_sub(1));
                                let m = ids.get(i).and_then(|id| catalog.iter().find(|m| &m.id == id)).cloned();
                                let last = i + 1 >= ids.len();
                                m.map(|m| view! {
                                    <h1>{trf("Connect {0}", &[&m.name.get()])}<small class="onb-count">{format!(" {}/{}", i + 1, ids.len())}</small></h1>
                                    <p class="lead">{tr("Fill in what you know; passwords go to your encrypted vault. \"Later\" is fine too.")}</p>
                                    {view_module(d, m, false)}
                                    <footer>
                                        <button type="button" class="ghost" on:click=move |_| if last { step.set(3) } else { at.set(i + 1) }>{tr("Later")}</button>
                                        <button type="button" class="primary" on:click=move |_| {
                                            let next = move || if last { step.set(3) } else { at.set(i + 1) };
                                            if d.dirty.get_untracked() { save_now(d, next) } else { next() }
                                        }>{tr("Save and continue")}</button>
                                    </footer>
                                })
                            }}
                        </section>
                    }.into_any()
                }
                _ => {
                    let assistant = assistant.clone();
                    view! {
                        <section class="onb-step">
                            <h1>{tr("Meet Baloo")}</h1>
                            <p class="lead">{tr("Baloo reads, sorts and prepares; he always asks before anything leaves your machine (sending a mail, publishing, paying). He needs a model to think with.")}</p>
                            {assistant.map(|m| {
                                let id = m.id.clone();
                                if !d.enabled(&id) { d.update_module(&id, |o| { o.insert("enabled".into(), json!(true)); }); }
                                view_module(d, m, false)
                            })}
                            <footer>
                                <button type="button" class="ghost" on:click=move |_| finish()>{tr("Later")}</button>
                                <button type="button" class="primary" on:click=move |_| {
                                    if d.dirty.get_untracked() { save_now(d, finish) } else { finish() }
                                }>{tr("Finish")}</button>
                            </footer>
                        </section>
                    }.into_any()
                }
            }}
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
    // Each step opens the Réglages section (or the connection) that does it.
    let steps: Vec<(bool, &'static str, &'static str, Section, Option<&'static str>)> = vec![
        (info.user.username.is_some(), tr("Create your account"), tr("to find your session on another device"), Section::Me, None),
        (d.enabled("assistant") && has("llm/anthropic"), tr("Wake Baloo up"), tr("enable the assistant and give its key"), Section::Assistant, None),
        (d.enabled("mail"), tr("Add a mailbox"), tr("Baloo reads and sorts your mail"), Section::Connections, Some("mail")),
        (has("git/github.com"), tr("Connect GitHub"), tr("to publish your sites"), Section::Connections, None),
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
                <div class="card stat" on:click=move |_| d.settings(Section::Machine)>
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
                <div class="card stat" on:click=move |_| d.settings(Section::Connections)>
                    {ico("link")}
                    <div>
                        <small>{tr("Connections")}</small>
                        <b>{match enabled.len() { 0 => tr("None active").to_string(), 1 => tr("1 active").to_string(), n => trf("{0} active", &[&n]) }}</b>
                        <span class:warn={todo > 0}>{match (enabled.len(), todo) {
                            (0, _) => tr("choose what your machine does").to_string(),
                            (_, 0) => tr("all set").to_string(),
                            (_, t) => trf("{0} to complete", &[&t]),
                        }}</span>
                    </div>
                </div>
                <div class="card stat" on:click=move |_| d.settings(Section::Me)>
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
                        {steps.clone().into_iter().map(|(ok, title, sub, section, module)| view! {
                            <li class:done=ok>
                                <button type="button" on:click=move |_| match module { Some(id) => d.connection(id), None => d.settings(section) }>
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
                                if on { d.page.set(Page::Space(space.clone())) } else { d.connection(&id) }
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

// --- Réglages ------------------------------------------------------------------------

/// One entry of Réglages' list: its group, name, what it holds (shown under the
/// section's title, and searched), more words the search finds it by.
struct SettingsEntry {
    section: Section,
    group: &'static str,
    name: &'static str,
    hint: &'static str,
    icon: &'static str,
    words: &'static str,
}

fn settings_entries() -> [SettingsEntry; 4] {
    [
        SettingsEntry { section: Section::Me, group: tr("Personal"), name: tr("Me"), hint: tr("account, language, security"), icon: "account",
            words: "account password sign out language french english security key vault passkey ssh compte mot de passe langue sécurité clé" },
        SettingsEntry { section: Section::Machine, group: tr("System"), name: tr("Machine"), hint: tr("size, what is kept"), icon: "machine",
            words: "cpu memory disk size erase throwaway startup code mode mémoire disque taille effacer démarrage" },
        SettingsEntry { section: Section::Assistant, group: tr("System"), name: tr("Assistant"), hint: tr("personality, rules, model"), icon: "assistant",
            words: "baloo personality directives rules model llm anthropic personnalité règles modèle" },
        SettingsEntry { section: Section::Connections, group: tr("Integrations"), name: tr("Connections"), hint: tr("mail, git, accounting…"), icon: "link",
            words: "mail imap smtp github git accounting dolibarr website ftp secrets courrier comptabilité site secrets" },
    ]
}

/// Réglages, as a desktop settings app: a list on the left (searchable,
/// grouped), the section on the right under its title.
fn view_settings(d: Desk) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let matches = move |e: &SettingsEntry| {
        let q = query.get().trim().to_lowercase();
        q.is_empty() || q.split_whitespace().all(|w| {
            e.name.to_lowercase().contains(w) || e.hint.to_lowercase().contains(w) || e.words.contains(w)
        })
    };
    let pick = move |s: Section| {
        d.section.set(s);
        d.open.set(None);
    };
    let info = d.info.get_untracked().unwrap_or_default();
    let name = info.user.username.clone();
    let initial = name.as_deref().and_then(|n| n.chars().next()).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    let kind = match (&name, info.key.mode.as_str()) {
        (None, _) => tr("Guest: bound to this browser"),
        (Some(_), "user") => tr("Personal account · you hold your key"),
        (Some(_), _) => tr("Personal account · key kept by the server"),
    };
    let current = move || settings_entries().into_iter().find(|e| e.section == d.section.get());
    view! {
        <div class="settings-app">
            <aside class="settings-nav">
                <div class="settings-search">
                    {ico("search")}
                    <input type="search" placeholder=tr("Find a setting") aria-label=tr("Find a setting")
                        prop:value=move || query.get() on:input=move |e| query.set(event_target_value(&e))
                        on:keydown=move |e| if e.key() == "Enter" {
                            if let Some(first) = settings_entries().into_iter().find(|x| matches(x)) { pick(first.section) }
                        }/>
                </div>
                <nav role="tablist" aria-label=tr("Settings")>
                    {move || {
                        let mut last = "";
                        let mut out = Vec::new();
                        for e in settings_entries().into_iter().filter(|e| matches(e)) {
                            if e.group != last {
                                last = e.group;
                                out.push(view! { <div class="settings-group">{e.group}</div> }.into_any());
                            }
                            let s = e.section;
                            out.push(view! {
                                <button type="button" role="tab" class="settings-tab" class:on=move || d.section.get() == s
                                    aria-selected=move || (d.section.get() == s).to_string() title=e.hint
                                    on:click=move |_| pick(s)>
                                    {ico(e.icon)}<span>{e.name}</span>
                                </button>
                            }.into_any());
                        }
                        if out.is_empty() {
                            out.push(view! { <p class="settings-none">{tr("No setting matches.")}</p> }.into_any());
                        }
                        out
                    }}
                </nav>
            </aside>
            <div class="settings-main">
                <header class="settings-account">
                    <span class="avatar">{initial}</span>
                    <div>
                        <b>{name.unwrap_or_else(|| tr("Guest").into())}</b>
                        <small>{kind}</small>
                    </div>
                </header>
                <div class="settings-body" role="tabpanel">
                    {move || current().map(|e| view! {
                        <div class="subhead">
                            <h2>{e.name}</h2>
                            <p>{e.hint}</p>
                        </div>
                    })}
                    {move || match d.section.get() {
                        Section::Me => view_me(d).into_any(),
                        Section::Machine => view_machine(d).into_any(),
                        Section::Assistant => view_assistant(d).into_any(),
                        Section::Connections => view_connections(d).into_any(),
                    }}
                </div>
            </div>
        </div>
    }
}

/// "Save" for the module configuration (Connections, and the Assistant's model).
fn save_button(d: Desk) -> impl IntoView {
    let save = move |_| {
        let cfg = d.config.get_untracked();
        let bridge = d.bridge.get_value();
        spawn_local(async move {
            let params = serde_wasm_bindgen::to_value(&cfg).unwrap_or(JsValue::NULL);
            let params = js_sys::JSON::parse(&cfg.to_string()).unwrap_or(params);
            match bridge.save_modules(params).await {
                Ok(_) => {
                    d.dirty.set(false);
                    d.notify(true, tr("Saved"));
                    d.reload();
                }
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    };
    view! {
        <button type="button" class="primary" disabled=move || !d.dirty.get() on:click=save>
            {move || if d.dirty.get() { tr("Save") } else { tr("Saved") }}
        </button>
    }
}

// --- Réglages › Me -------------------------------------------------------------------

fn view_me(d: Desk) -> impl IntoView {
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
    let ssh = info.ssh_public_key.clone();
    let ssh2 = ssh.clone();
    view! {
        <div class="cards two">
            <section class="card" class:rows=info.user.username.is_some()>
                <h2>{ico("account")}{tr("Account")}</h2>
                {match info.user.username.clone() {
                    Some(name) => view! {
                        <div class="row">
                            <div class="row-txt">
                                <b>{tr("Signed in as ")}{name}</b>
                                <small>{tr("Your modules and your vault follow you on your other devices.")}</small>
                            </div>
                            <button type="button" class="ghost" on:click=logout>{tr("Sign out of this browser")}</button>
                        </div>
                        {view_password(d)}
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
            <section class="card rows">
                <h2>{ico("language")}{tr("Language")}</h2>
                <div class="row">
                    <div class="row-txt">
                        <b>{tr("Language of the interface")}</b>
                        <small>{tr("Changing it reloads the page (your session resumes).")}</small>
                    </div>
                    <div class="tabs">
                        <button type="button" class:on={crate::i18n::lang() == crate::i18n::Lang::Fr}
                            on:click=move |_| d.bridge.get_value().set_language("fr")>{tr("Français")}</button>
                        <button type="button" class:on={crate::i18n::lang() == crate::i18n::Lang::En}
                            on:click=move |_| d.bridge.get_value().set_language("en")>{tr("English")}</button>
                    </div>
                </div>
            </section>
            {view_security(d, info.key.clone(), info.secrets.len())}
            <section class="card rows">
                <h2>{ico("key")}{tr("SSH key")}</h2>
                <div class="row">
                    <div class="row-txt">
                        <b>{tr("Public key")}</b>
                        <small>{tr("Your machine uses it for git and SSH; the private key stays in this page, never in the machine. Add the public key at your host or on GitHub.")}</small>
                    </div>
                    {ssh.is_some().then(|| view! {
                        <button type="button" class="ghost" on:click=move |_| { if let Some(k) = &ssh2 { d.bridge.get_value().copy(k); d.notify(true, tr("Copied")); } }>{tr("Copy")}</button>
                    })}
                </div>
                <div class="row">
                    {match ssh {
                        Some(k) => view! { <pre class="mono">{k}</pre> }.into_any(),
                        None => view! { <p class="help">{tr("Available once your vault is unlocked.")}</p> }.into_any(),
                    }}
                </div>
            </section>
        </div>
    }
}

/// Change the password (a named user): the current one, the new one twice.
fn view_password(d: Desk) -> impl IntoView {
    let open = RwSignal::new(false);
    let current = RwSignal::new(String::new());
    let new = RwSignal::new(String::new());
    let again = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let submit = move |_| {
        let (c, n) = (current.get_untracked(), new.get_untracked());
        if n != again.get_untracked() {
            d.notify(false, tr("The two new passwords differ."));
            return;
        }
        let bridge = d.bridge.get_value();
        busy.set(true);
        spawn_local(async move {
            let r = bridge.change_password(&c, &n).await;
            busy.set(false);
            match r {
                Ok(_) => {
                    for s in [current, new, again] {
                        s.set(String::new());
                    }
                    open.set(false);
                    d.notify(true, tr("Password changed: your other browsers are signed out."));
                }
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    };
    let field = move |label: &'static str, auto: &'static str, sig: RwSignal<String>| view! {
        <div class="field"><label>{label}</label>
            <input type="password" autocomplete=auto prop:value=move || sig.get() on:input=move |e| sig.set(event_target_value(&e))/></div>
    };
    view! {
        <div class="row">
            <div class="row-txt">
                <b>{tr("Password")}</b>
                <small>{tr("At least 10 characters. Your other browsers will be signed out.")}</small>
            </div>
            <Show when=move || !open.get()>
                <button type="button" class="ghost" on:click=move |_| open.set(true)>{tr("Change my password")}</button>
            </Show>
        </div>
        <Show when=move || open.get()>
            <div class="row form-row">
                <div class="form narrow">
                    {field(tr("Current password"), "current-password", current)}
                    {field(tr("New password"), "new-password", new)}
                    {field(tr("New password, again"), "new-password", again)}
                    <div class="row-actions">
                        <button type="button" class="primary" disabled=move || busy.get() on:click=submit>{tr("Change my password")}</button>
                        <button type="button" class="ghost" on:click=move |_| open.set(false)>{tr("Cancel")}</button>
                    </div>
                </div>
            </div>
        </Show>
    }
}

/// Who holds the key (the server, or the user), and the actions the boot menu's Key section has.
fn view_security(d: Desk, k: KeyInfo, secrets: usize) -> impl IntoView {
    let key = RwSignal::new(k);
    let shown = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let confirm = RwSignal::new(false);
    let text = RwSignal::new(String::new());
    let act = move |name: &'static str, arg: JsValue| {
        let bridge = d.bridge.get_value();
        busy.set(true);
        confirm.set(false);
        spawn_local(async move {
            let r = bridge.key_action(name, arg).await;
            busy.set(false);
            match r.map(serde_wasm_bindgen::from_value::<KeyInfo>) {
                Ok(Ok(k)) => {
                    match k.key.clone() {
                        // A new key: shown once; the page refreshes when it is saved.
                        Some(new) => shown.set(Some(new)),
                        None => {
                            text.set(String::new());
                            d.notify(true, tr("Done"));
                            d.reload();
                        }
                    }
                    key.set(k);
                }
                Ok(Err(e)) => d.notify(false, e.to_string()),
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    };
    view! {
        <section class="card rows security">
            <h2>{ico("key")}{tr("Security")}</h2>
            <div class="row">
                {move || if key.with(|k| k.mode == "user") {
                    view! {
                        <div class="row-txt">
                            <b>{tr("Your key is held by you")}</b>
                            <small>{tr("Nobody else can read your secrets. On a new device you will give it again (or use your passkey).")}</small>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <div class="row-txt">
                            <b>{tr("Your key is kept by the server")}</b>
                            <small>{tr("Your secrets are encrypted with your key, kept by the server. You can hold it yourself: then nobody else can read them, but you will give it on each new device.")}</small>
                        </div>
                    }.into_any()
                }}
                <Show when=move || key.with(|k| k.mode != "user") && !confirm.get() && shown.get().is_none()>
                    <button type="button" class="ghost" on:click=move |_| confirm.set(true)>{tr("Hold my key myself")}</button>
                </Show>
                <Show when=move || key.with(|k| k.mode == "user") && shown.get().is_none()>
                    <button type="button" class="ghost" disabled=move || busy.get() || key.with(|k| k.locked)
                        on:click=move |_| act("toServer", JsValue::UNDEFINED)>{tr("Give my key back to the server")}</button>
                </Show>
            </div>
            <Show when=move || key.with(|k| k.locked)>
                <div class="row form-row stack">
                <p class="help">{tr("Your key is not here: give it to read your secrets.")}</p>
                <div class="secret-row">
                    <input type="password" autocomplete="off" spellcheck="false" placeholder="AGE-SECRET-KEY-1…"
                        prop:value=move || text.get() on:input=move |e| text.set(event_target_value(&e))/>
                    <button type="button" class="ghost" disabled=move || busy.get()
                        on:click=move |_| act("unlock", JsValue::from_str(&text.get_untracked()))>{tr("Unlock")}</button>
                    <button type="button" class="ghost" hidden=move || key.with(|k| !k.kept) disabled=move || busy.get()
                        on:click=move |_| act("unlockPasskey", JsValue::UNDEFINED)>{tr("Passkey")}</button>
                </div>
                </div>
            </Show>
            <Show when=move || shown.get().is_some()>
                <div class="row form-row"><div class="keybox">
                    <p><b>{tr("Your new key. Save it now: it is not shown again, and nobody can recover it.")}</b></p>
                    <pre class="mono">{move || shown.get().unwrap_or_default()}</pre>
                    <div class="row-actions">
                        <a class="ghost" download="mowgli-age-key.txt"
                            href=move || format!("data:text/plain;charset=utf-8,{}%0A", shown.get().unwrap_or_default())>{tr("Download")}</a>
                        <button type="button" class="primary" on:click=move |_| { shown.set(None); d.reload() }>{tr("I saved it")}</button>
                    </div>
                </div></div>
            </Show>
            <Show when=move || confirm.get()>
                <div class="row form-row"><div class="confirm">
                    <p>{tr("Move to a new key that only you will hold? Your secrets are encrypted again to it, and the server forgets the old one. Without this key, nobody can read them, you included.")}</p>
                    <div class="row-actions">
                        <button type="button" class="primary" disabled=move || busy.get() on:click=move |_| act("newKey", JsValue::UNDEFINED)>{tr("Make my key")}</button>
                        <button type="button" class="ghost" on:click=move |_| confirm.set(false)>{tr("Cancel")}</button>
                    </div>
                </div></div>
            </Show>
            <Show when=move || key.with(|k| k.mode == "user")>
                <div class="row">
                    <label class="check" class:fixed=move || key.with(|k| !k.passkeys || k.locked)>
                        <input type="checkbox" prop:checked=move || key.with(|k| k.kept)
                            disabled=move || busy.get() || key.with(|k| !k.passkeys || k.locked)
                            on:change=move |e| act("keep", JsValue::from_bool(event_target_checked(&e)))/>
                        {tr("Remember it on this device (passkey)")}
                    </label>
                </div>
            </Show>
            <div class="row">
                <div class="row-txt"><b>{tr("Secrets")}</b></div>
                <span class="counter">{secrets}</span>
            </div>
        </section>
    }
}

// --- Réglages › Machine --------------------------------------------------------------

/// Boot-time settings: they apply at the next start; "Restart to apply" does it now.
fn view_machine(d: Desk) -> AnyView {
    let info = d.info.get_untracked().unwrap_or_default();
    let Some(next) = info.next.clone() else {
        return view! { <p class="help">{tr("The machine's settings are not available here.")}</p> }.into_any();
    };
    let run = info.machine.clone();
    let (kc, km) = (next.cpus.clone(), next.memory_mib.clone());
    let cpus = RwSignal::new(next.cpus.value);
    let mem = RwSignal::new(next.memory_mib.value);
    let has_disk = next.disk_gib.is_some();
    let disk = RwSignal::new(next.disk_gib.as_ref().map(|k| k.value).unwrap_or(0.0));
    let can_keep = next.keep_blocked.is_none();
    let keep = RwSignal::new(next.keep && can_keep);
    let reset = RwSignal::new(false);
    let confirm_erase = RwSignal::new(false);
    let advanced = RwSignal::new(preset_of(next.cpus.value, next.memory_mib.value, &kc, &km).is_none());
    let ui = RwSignal::new(if next.ui == "code" { "code" } else { "user" });
    let busy = RwSignal::new(false);

    // What is saved for the next start, and what runs now.
    let saved = (next.cpus.value, next.memory_mib.value, has_disk.then_some(next.disk_gib.as_ref().map(|k| k.value).unwrap_or(0.0)), next.keep && can_keep);
    let current = move || (cpus.get(), mem.get(), has_disk.then(|| disk.get()), keep.get());
    let unsaved = move || current() != saved;
    let (rc, rm, rd) = (run.cpus, run.memory_mib, run.disk_gib);
    let running_keep = run.persistence == "opfs" || run.keep_blocked.is_some();
    let differs = move || {
        let (c, m, dg, k) = current();
        c != rc || m != rm || k != running_keep || (k && dg.is_some() && rd.is_some() && dg != rd) || reset.get()
    };
    let choice = move || {
        let k = keep.get_untracked();
        to_js(&json!({
            "cpus": cpus.get_untracked(),
            "memoryMiB": mem.get_untracked(),
            "diskGiB": if has_disk { json!(disk.get_untracked()) } else { Value::Null },
            "keep": k,
            "reset": k && reset.get_untracked(),
        }))
    };
    let save = move |_| {
        d.bridge.get_value().save_machine(choice());
        d.notify(true, tr("Saved for the next start"));
        d.reload();
    };
    let restart = move |_| {
        let bridge = d.bridge.get_value();
        let c = choice();
        busy.set(true);
        spawn_local(async move {
            if let Err(e) = bridge.restart_machine(c).await {
                busy.set(false);
                d.notify(false, err_text(e));
            }
        });
    };
    let set_ui = move |v: &'static str| {
        ui.set(v);
        d.bridge.get_value().set_start_interface(v);
        d.notify(true, tr("Saved for the next start"));
    };
    let slider = move |name: &'static str, k: Knob, v: RwSignal<f64>, fmt: fn(f64) -> String| {
        let fixed = k.min >= k.max;
        view! {
            <label class="knob" class:fixed=fixed>
                <span class="name">{name}</span>
                <input type="range" min=k.min max=k.max step=k.step disabled=fixed
                    prop:value=move || v.get().to_string()
                    on:input=move |e| { if let Ok(x) = event_target_value(&e).parse() { v.set(x) } }/>
                <output>{move || fmt(v.get())}</output>
                <small>{k.note.clone()}</small>
            </label>
        }
    };
    let disk_knob = next.disk_gib.clone();
    view! {
        <div class="section-body machine-page">
            <p class="section-intro">{tr("How big your machine is and what it keeps. These settings are read when the machine starts: they apply at the next start, or now if you restart it.")}</p>
            <section class="card">
                <h2>{tr("Size")}</h2>
                <div class="choices three">
                    {PRESETS.into_iter().map(|id| {
                        let (c, m) = preset(id, &kc, &km);
                        let (kc2, km2) = (kc.clone(), km.clone());
                        view! {
                            <button type="button" class="choice" class:on=move || preset_of(cpus.get(), mem.get(), &kc2, &km2) == Some(id)
                                on:click=move |_| { cpus.set(c); mem.set(m) }>
                                <b>{preset_name(id)}</b>
                                <small>{format!("{} · {}", fmt_cpus(c), fmt_memory(m))}</small>
                            </button>
                        }
                    }).collect_view()}
                </div>
                <button type="button" class="link" aria-expanded=move || advanced.get().to_string()
                    on:click=move |_| advanced.update(|a| *a = !*a)>
                    {move || if advanced.get() { tr("Hide the details") } else { tr("Advanced: CPUs, memory and disk in detail") }}
                </button>
                <Show when=move || advanced.get()>
                    <div class="knobs">
                        {slider(tr("CPUs"), kc.clone(), cpus, fmt_cpus)}
                        {slider(tr("Memory"), km.clone(), mem, fmt_memory)}
                        {disk_knob.clone().map(|k| view! {
                            <Show when=move || keep.get()>{slider(tr("Disk"), k.clone(), disk, fmt_disk)}</Show>
                        })}
                    </div>
                </Show>
            </section>
            <section class="card">
                <h2>{tr("What is kept")}</h2>
                <div class="choices two">
                    <button type="button" class="choice" class:on=move || keep.get() disabled=!can_keep on:click=move |_| keep.set(true)>
                        <b>{tr("Keep my changes")}</b>
                        <small>{tr("Files, settings and programs you add stay from one session to the next.")}</small>
                    </button>
                    <button type="button" class="choice" class:on=move || !keep.get() on:click=move |_| { keep.set(false); reset.set(false); confirm_erase.set(false) }>
                        <b>{tr("Throwaway session")}</b>
                        <small>{tr("Starts from scratch every time; nothing is kept.")}</small>
                    </button>
                </div>
                {next.keep_blocked.clone().map(|why| view! { <p class="help warn">{crate::i18n::tr_msg(&why)}</p> })}
                <Show when=move || keep.get() && !reset.get() && !confirm_erase.get()>
                    <button type="button" class="link danger" on:click=move |_| confirm_erase.set(true)>{tr("Erase my changes…")}</button>
                </Show>
                <Show when=move || confirm_erase.get()>
                    <div class="confirm">
                        <p>{tr("Everything you changed in the machine (files, programs, settings) is erased at the next start: it starts again as new. Your account, your secrets and your connections stay.")}</p>
                        <div class="row-actions">
                            <button type="button" class="primary danger" on:click=move |_| { reset.set(true); confirm_erase.set(false) }>{tr("Erase at the next start")}</button>
                            <button type="button" class="ghost" on:click=move |_| confirm_erase.set(false)>{tr("Cancel")}</button>
                        </div>
                    </div>
                </Show>
                <Show when=move || reset.get()>
                    <p class="erase-on">{tr("Your changes will be erased at the next start.")}" "
                        <button type="button" class="link" on:click=move |_| reset.set(false)>{tr("Cancel")}</button></p>
                </Show>
            </section>
            <section class="card">
                <h2>{tr("At startup")}</h2>
                <div class="choices two">
                    <button type="button" class="choice" class:on=move || ui.get() == "user" on:click=move |_| set_ui("user")>
                        <b>{tr("Open the Wizard")}</b><small>{tr("your spaces, your settings and Baloo")}</small>
                    </button>
                    <button type="button" class="choice" class:on=move || ui.get() == "code" on:click=move |_| set_ui("code")>
                        <b>{tr("Open the code mode")}</b><small>{tr("terminals, files, editor (VS Code)")}</small>
                    </button>
                </div>
            </section>
            <Show when=move || differs() || unsaved()>
                <div class="apply-bar" role="status">
                    <p>
                        <b>{move || if unsaved() { tr("Not applied yet.") } else { tr("Saved for the next start.") }}</b>" "
                        {tr("Size and what is kept apply when the machine starts. Restarting keeps your files; the programs running in the machine start again.")}
                    </p>
                    <div class="row-actions">
                        <button type="button" class="ghost" disabled=move || !unsaved() || busy.get() on:click=save>{tr("Keep for the next start")}</button>
                        <button type="button" class="primary" disabled=move || busy.get() on:click=restart>
                            {move || if busy.get() { tr("Restarting…") } else { tr("Restart to apply") }}
                        </button>
                    </div>
                </div>
            </Show>
        </div>
    }
    .into_any()
}

// --- Réglages › Connections (the modules) ---------------------------------------------

fn status_chip(st: &'static str) -> impl IntoView {
    let (cls, txt) = match st {
        "ready" => ("chip ok", tr("Ready")),
        "todo" => ("chip warn", tr("To complete")),
        _ => ("chip", tr("Off")),
    };
    view! { <span class=cls>{txt}</span> }
}

fn module_card(d: Desk, m: ModuleDef) -> impl IntoView {
    let id = m.id.clone();
    let id2 = m.id.clone();
    let m2 = m.clone();
    view! {
        <button type="button" class="card module" class:selected=move || d.open.get().as_deref() == Some(id.as_str())
            on:click=move |_| d.open.set(Some(id2.clone()))>
            <span class=format!("badge-ico {}", m.icon) inner_html=icon(&m.icon)></span>
            <span class="module-txt"><b>{m.name.get()}</b><small>{m.summary.get()}</small></span>
            {move || status_chip(d.status(&m2))}
        </button>
    }
}

fn view_connections(d: Desk) -> impl IntoView {
    // The agents (the assistant: its model and key) are in the Assistant section.
    let catalog: Vec<ModuleDef> = d.info.with_untracked(|i| i.as_ref().map(|i| i.catalog.clone()).unwrap_or_default())
        .into_iter().filter(|m| m.kind != "agent").collect();
    // Services (providers: your mail, your accounting) first, then projects (a website).
    let group = |kind: &str| catalog.iter().filter(|m| m.kind == kind).cloned().collect::<Vec<_>>();
    let (services, projects) = (group("provider"), group("project"));
    view! {
        <div class="section-body modules">
            <header class="section-head">
                <p class="section-intro">{tr("What your machine uses to talk to the world: your mail, your accounting, your sites, GitHub. Settings are kept with your account; passwords and keys go to your encrypted vault, never into the settings.")}</p>
                {save_button(d)}
            </header>
            <div class="modules-layout" class:detail=move || d.open.get().is_some()>
                <div class="modules-groups">
                    {(!services.is_empty()).then(|| view! {
                        <h3 class="group-title">{tr("Services")}<small>{tr("your accounts elsewhere: mail, accounting…")}</small></h3>
                        <div class="cards modules-grid">{services.into_iter().map(|m| module_card(d, m)).collect_view()}</div>
                    })}
                    {(!projects.is_empty()).then(|| view! {
                        <h3 class="group-title">{tr("Projects")}<small>{tr("what you build with them: a website…")}</small></h3>
                        <div class="cards modules-grid">{projects.into_iter().map(|m| module_card(d, m)).collect_view()}</div>
                    })}
                </div>
                {move || d.open.get().and_then(|id| catalog.iter().find(|m| m.id == id).cloned()).map(|m| view_module(d, m, true))}
            </div>
            {view_github(d)}
        </div>
    }
}

fn view_github(d: Desk) -> impl IntoView {
    let github = d.secrets().iter().any(|s| s == "git/github.com");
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
    view! {
        <section class="card github">
            <h2>{ico("github")}"GitHub"{github.then(|| view! { <span class="chip ok">{tr("Connected")}</span> })}</h2>
            {if github {
                view! { <p class="help">{tr("git on github.com uses your token, through the vault.")}</p> }.into_any()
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
            // An identifier (the instance's short name) is normalised as it is typed.
            let is_id = f.kind == "slug";
            let shown = RwSignal::new(value);
            let problem = { let f = f.clone(); move || field_problem(&f, &shown.get()) };
            let problem2 = problem.clone();
            view! {
                <input type=t prop:value=move || shown.get() placeholder=f.placeholder.get()
                    class:invalid=move || problem().is_some()
                    spellcheck="false" on:input=move |e| {
                        let v = event_target_value(&e);
                        let v = if is_id { slug(&v) } else { v };
                        shown.set(v.clone());
                        on_input(v)
                    }/>
                {move || problem2().map(|p| view! { <small class="field-problem">{p}</small> })}
            }
            .into_any()
        }
    }
}

/// A secret: set or not (never shown), and a field to give or replace it. `whose`:
/// what it belongs to, in the user's words (a mailbox's address), never the vault name.
fn view_secret(d: Desk, s: SecretDef, name: String, whose: Option<String>) -> impl IntoView {
    let label = match &whose { Some(w) if !w.is_empty() => format!("{} · {}", s.label.get(), w), _ => s.label.get() };
    let label2 = label.clone();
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
        let label = label2.clone();
        busy.set(true);
        spawn_local(async move {
            let r = bridge.put_secret(&name, &v).await;
            busy.set(false);
            match r {
                Ok(_) => {
                    value.set(String::new());
                    d.notify(true, trf("{0}: saved in your vault", &[&label]));
                    d.reload();
                }
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    };
    let save2 = save.clone();
    view! {
        <div class="field secret">
            <label>{label}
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

/// A module's detail: its switch, its fields (or instances) and its secrets.
fn view_module(d: Desk, m: ModuleDef, closable: bool) -> impl IntoView {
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
        let all_fields = m.fields.clone();
        let mid = id.clone();
        let values = { let mid = mid.clone(); move || d.module_cfg(&mid).get("values").cloned().unwrap_or_default() };
        view! {
            <div class="form">
                {fields.into_iter().map(|f| {
                    let visible = { let (all, w, values) = (all_fields.clone(), f.when.clone(), values.clone()); Memo::new(move |_| shows(&all, &w, &values())) };
                    let mid = mid.clone();
                    let key = f.key.clone();
                    let current = d.module_cfg(&mid).get("values").and_then(|v| v.get(&key)).and_then(Value::as_str).map(str::to_owned)
                        .or(f.default.clone()).unwrap_or_default();
                    let on_input = move |v: String| { let key = key.clone(); d.update_module(&mid, |o| {
                        let vals = o.entry("values").or_insert_with(|| json!({}));
                        if let Some(obj) = vals.as_object_mut() { obj.insert(key, json!(v)); }
                    }) };
                    let field = view! {
                        <div class="field">
                            <label>{f.label.get()}{f.required.then_some(view! { <span class="req">"*"</span> })}</label>
                            {input_for(&f, current, on_input)}
                        </div>
                    };
                    view! { <div class="field-slot" class:hidden=move || !visible.get()>{field}</div> }
                }).collect_view()}
                {m.secrets.clone().into_iter().map(|s| {
                    let visible = { let (all, w, values) = (all_fields.clone(), s.when.clone(), values.clone()); Memo::new(move |_| shows(&all, &w, &values())) };
                    let n = s.name.clone();
                    view! { <div class="field-slot" class:hidden=move || !visible.get()>{view_secret(d, s, n, None)}</div> }
                }).collect_view()}
                {m.test.clone().map(|cmd| view_test(d, cmd, values.clone()))}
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
                {closable.then(|| view! { <button type="button" class="ghost small close" on:click=move |_| d.open.set(None)>"✕"</button> })}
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
                let fields: Vec<FieldDef> = m.fields.iter().filter(|f| shows(&m.fields, &f.when, &values)).cloned().collect();
                let secrets: Vec<SecretDef> = m.secrets.iter().filter(|s| shows(&m.fields, &s.when, &values)).cloned().collect();
                // What the user calls it: its address (labelParam), else its short name.
                let whose = inst.label_field.as_ref().and_then(|k| values.get(k)).and_then(Value::as_str).filter(|s| !s.trim().is_empty())
                    .map(str::to_owned).unwrap_or_else(|| instance_id.clone());
                let title = if whose.is_empty() { format!("{} #{}", label, i + 1) } else { format!("{} {}", label, whose) };
                let test = (!instance_id.is_empty()).then(|| m.test.clone()).flatten();
                let values_now = values.clone();
                view! {
                    <div class="instance">
                        <header>
                            <b>{title}</b>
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
                                secrets.into_iter().map(|s| { let n = s.name.replace("{instance}", &instance_id); view_secret(d, s, n, Some(whose.clone())) }).collect_view().into_any()
                            }}
                            {test.map(|cmd| view_test(d, cmd, move || values_now.clone()))}
                        </div>
                    </div>
                }
            }).collect_view()}
            <button type="button" class="add" on:click=add>"+ "{inst.add.get()}</button>
        </div>
    }
}

/// "Test the connection": the module's test command, run in the VM with these values
/// (saved first: the programs read their configuration from the session).
fn view_test(d: Desk, command: Vec<String>, values: impl Fn() -> Value + 'static) -> impl IntoView {
    let state = RwSignal::new(None::<(bool, String)>);
    let busy = RwSignal::new(false);
    let run = move |_| {
        let bridge = d.bridge.get_value();
        let (cmd, vals) = (to_js(&command), to_js(&values()));
        busy.set(true);
        state.set(None);
        spawn_local(async move {
            let r = bridge.test_connection(cmd, vals).await;
            busy.set(false);
            state.set(Some(match r {
                Ok(v) => {
                    let ok = js_sys::Reflect::get(&v, &"ok".into()).ok().and_then(|x| x.as_bool()).unwrap_or(false);
                    let out = js_sys::Reflect::get(&v, &"output".into()).ok().and_then(|x| x.as_string()).unwrap_or_default();
                    (ok, out)
                }
                Err(e) => (false, err_text(e)),
            }));
        });
    };
    view! {
        <div class="test-connection">
            <button type="button" class="ghost" disabled=move || busy.get() || d.dirty.get() on:click=run
                title=move || if d.dirty.get() { tr("Save first: the test uses the saved settings") } else { "" }>
                {move || if busy.get() { tr("Testing…") } else { tr("Test the connection") }}
            </button>
            {move || state.get().map(|(ok, out)| view! {
                <span class="chip" class:ok=ok class:bad=!ok>{if ok { tr("Connected") } else { tr("Failed") }}</span>
                {(!ok && !out.is_empty()).then(|| view! {
                    <details class="test-details"><summary>{tr("Details")}</summary><pre class="test-output">{out}</pre></details>
                })}
            })}
        </div>
    }
}

// --- admin ---------------------------------------------------------------------------

fn view_admin(d: Desk) -> impl IntoView {
    let rows = RwSignal::new(None::<Vec<UserRow>>);
    // Guests with nothing (no module, no secret): every visitor makes one; hidden unless asked.
    let show_empty = RwSignal::new(false);
    let empty = |u: &UserRow| u.username.is_none() && u.secrets == 0 && u.modules.is_empty();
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
    // The Internet for their machine: granted or revoked here (from their next start).
    let set_network = move |id: String, allowed: bool| {
        let bridge = d.bridge.get_value();
        spawn_local(async move {
            match bridge.set_network(&id, allowed).await {
                Ok(_) => {
                    rows.update(|r| if let Some(list) = r { for u in list.iter_mut().filter(|u| u.id == id) { u.network = allowed } });
                    d.notify(true, tr(if allowed { "Network granted: from their next start." } else { "Network revoked: from their next start." }));
                }
                Err(e) => d.notify(false, err_text(e)),
            }
        });
    };
    view! {
        <div class="page admin-page">
            <header class="page-head"><div>
                <h1>{tr("Admin")}</h1>
                <p>{tr("Every user of this server. Configure opens their machine in this tab, as them, for one hour; it is written in their access log. Secrets held by the user stay unreadable.")}</p>
                <p>{tr("Network: whether their machine may reach the Internet (admins' always may). Without it, Baloo still answers (its model is reached through the server), but nothing else goes out.")}</p>
            </div></header>
            <section class="card">
                {move || match rows.get() {
                    None => view! { <p class="help">{tr("Loading…")}</p> }.into_any(),
                    Some(list) => {
                        let hidden = list.iter().filter(|u| empty(u)).count();
                        let list: Vec<UserRow> = list.into_iter().filter(|u| show_empty.get() || !empty(u)).collect();
                        view! {
                        <label class="admin-filter" class:hidden=hidden == 0>
                            <input type="checkbox" prop:checked=move || show_empty.get() on:change=move |_| show_empty.update(|v| *v = !*v)/>
                            {trf("Show the empty guests ({0})", &[&hidden])}
                        </label>
                        <table class="users">
                            <thead><tr>
                                <th>{tr("User")}</th><th>{tr("Key")}</th><th>{tr("Modules")}</th><th>{tr("Secrets")}</th><th>{tr("Network")}</th><th></th>
                            </tr></thead>
                            <tbody>
                                {list.into_iter().map(|u| {
                                    let id = u.id.clone();
                                    let nid = u.id.clone();
                                    let net = u.network;
                                    let short = u.id.chars().take(8).collect::<String>();
                                    view! {
                                        <tr>
                                            <td><b>{u.username.clone().unwrap_or_else(|| tr("Guest").into())}</b><small class="mono">{short}</small></td>
                                            <td>{if u.mode == "user" { tr("held by the user") } else { tr("kept by the server") }}</td>
                                            <td>{if u.modules.is_empty() { "—".to_string() } else { u.modules.join(", ") }}</td>
                                            <td>{u.secrets}</td>
                                            <td class="network">
                                                {if net { tr("Internet") } else { tr("none") }}
                                                <button type="button" class="ghost small" on:click=move |_| set_network(nid.clone(), !net)>
                                                    {if net { tr("Revoke") } else { tr("Allow") }}
                                                </button>
                                            </td>
                                            <td><button type="button" class="ghost small" on:click=move |_| act(id.clone())>{tr("Configure")}</button></td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    }.into_any() }
                }}
            </section>
            <section class="card">
                <h2>{tr("To do")}</h2>
                <p class="help">{tr("Planned: warn the user when an admin acts as them, or ask for their consent first (an access request).")}</p>
            </section>
        </div>
    }
}

// --- Réglages › Assistant: personality, directives, model -----------------------------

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
            "orga" => (tr("Organisation"), tr("Set by your organisation; they come first and cannot be changed here. (No organisation yet.)")),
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
    let model = d.info.with_untracked(|i| i.as_ref().and_then(|i| i.catalog.iter().find(|m| m.id == "assistant").cloned()));
    view! {
        <div class="section-body assistant-page">
            <p class="section-intro">{tr("Who your assistant is, and the rules it follows. Everything here is also in ~/.session-config/, readable in the code interface.")}</p>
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
            <section>
                <h2 class="section">{tr("Directives")}</h2>
                <div class="cards three-cols">{list("session")}{list("user")}{list("orga")}</div>
            </section>
            {model.map(|m| view! {
                <section class="model">
                    <h2 class="section">{tr("Engine and model")}</h2>
                    <p class="help">{tr("Which tool Baloo is, how it reaches the model, and its key (kept in your vault). Restart Baloo (↻ in its window) to apply.")}</p>
                    {view_module(d, m, false)}
                    <div class="row-actions">{save_button(d)}</div>
                </section>
            })}
            {view_engine_help(d)}
        </div>
    }
}

// --- spaces --------------------------------------------------------------------------

// --- the Courrier space ---------------------------------------------------------------

#[derive(Clone, Deserialize, PartialEq, Default)]
struct Addr {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    addr: String,
}

/// One envelope, as `himalaya envelope list -o json` gives it.
#[derive(Clone, Deserialize, PartialEq)]
struct Envelope {
    id: String,
    #[serde(default)]
    flags: Vec<String>,
    #[serde(default)]
    subject: String,
    #[serde(default)]
    from: Addr,
    #[serde(default)]
    date: String,
}

/// Courrier (ux-overhaul.md step E): the mailboxes of the Mail module, their
/// latest messages and reading one, through himalaya in the VM. Reading marks
/// the message as read, as in any mail client. Sending stays with Baloo,
/// after the user's yes.
fn view_courrier(d: Desk, m: ModuleDef) -> impl IntoView {
    let accounts: Vec<(String, String)> = d.module_cfg(&m.id).get("instances").and_then(Value::as_array).cloned().unwrap_or_default()
        .into_iter()
        .filter_map(|i| {
            let id = i.get("id").and_then(Value::as_str)?.to_owned();
            let addr = i.get("address").and_then(Value::as_str).unwrap_or(&id).to_owned();
            (!id.is_empty()).then_some((id, addr))
        })
        .collect();
    let account = RwSignal::new(accounts.first().map(|a| a.0.clone()));
    let page = RwSignal::new(1u32);
    let list = RwSignal::new(Vec::<Envelope>::new());
    let more = RwSignal::new(false);
    let loading = RwSignal::new(false);
    let problem = RwSignal::new(None::<String>);
    let open = RwSignal::new(None::<String>);
    let body = RwSignal::new(None::<Result<String, String>>);
    let load = move |p: u32| {
        let Some(acc) = account.get_untracked() else { return };
        let bridge = d.bridge.get_value();
        loading.set(true);
        problem.set(None);
        spawn_local(async move {
            let r = bridge.mail_list(&acc, p).await;
            loading.set(false);
            match r.map(serde_wasm_bindgen::from_value::<Vec<Envelope>>) {
                Ok(Ok(items)) => {
                    more.set(items.len() >= 25);
                    page.set(p);
                    if p == 1 { list.set(items) } else { list.update(|l| l.extend(items)) }
                }
                Ok(Err(e)) => problem.set(Some(e.to_string())),
                Err(e) => problem.set(Some(err_text(e))),
            }
        });
    };
    let read = move |id: String| {
        let Some(acc) = account.get_untracked() else { return };
        let bridge = d.bridge.get_value();
        open.set(Some(id.clone()));
        body.set(None);
        spawn_local(async move {
            let r = bridge.mail_read(&acc, &id).await;
            body.set(Some(r.map(|v| v.as_string().unwrap_or_default()).map_err(err_text)));
            // Read now: no more "unread" dot.
            list.update(|l| if let Some(e) = l.iter_mut().find(|e| e.id == id) { if !e.flags.iter().any(|f| f == "Seen") { e.flags.push("Seen".into()); } });
        });
    };
    Effect::new(move |_| { account.track(); load(1); });
    let mid = m.id.clone();
    let mid_p = m.id.clone();
    let has_accounts = !accounts.is_empty();
    view! {
        <div class="page space-page courrier">
            <header class="page-head">
                <div class="with-ico"><span class=format!("badge-ico big {}", m.icon) inner_html=icon(&m.icon)></span>
                    <div><h1>{m.name.get()}</h1><p>{tr("Your latest messages. Baloo can sort them, summarise them and draft the replies.")}</p></div></div>
                <div class="head-actions">
                    <button type="button" class="ghost" disabled=move || loading.get() || !has_accounts on:click=move |_| load(1)>
                        {move || if loading.get() { tr("Loading…") } else { tr("Refresh") }}</button>
                </div>
            </header>
            {(accounts.len() > 1).then(|| view! {
                <nav class="mail-accounts">{accounts.iter().cloned().map(|(id, addr)| {
                    let id2 = id.clone();
                    view! { <button type="button" class="tab" class:on=move || account.get().as_deref() == Some(id.as_str())
                        on:click=move |_| { open.set(None); account.set(Some(id2.clone())) }>{addr}</button> }
                }).collect_view()}</nav>
            })}
            {if !has_accounts {
                view! {
                    <section class="card empty">
                        <h2>{tr("No mailbox yet")}</h2>
                        <p>{tr("Add one in Settings › Connections › Mail: its address, its server, its password.")}</p>
                        <button type="button" class="primary" on:click=move |_| d.connection(&mid)>{tr("Add a mailbox")}</button>
                    </section>
                }.into_any()
            } else {
                view! {
                    <div class="mail" class:reading=move || open.get().is_some()>
                        <section class="card mail-list">
                            {move || problem.get().map(|p| {
                                let mid = mid_p.clone();
                                view! {
                                    <div class="mail-problem"><b>{tr("The mailbox did not answer.")}</b><small>{p}</small>
                                        <button type="button" class="ghost small" on:click=move |_| d.connection(&mid)>{tr("Check its settings")}</button></div>
                                }
                            })}
                            {move || (!loading.get() && problem.get().is_none() && list.with(Vec::is_empty)).then(|| view! { <p class="help mail-empty">{tr("No message.")}</p> })}
                            <ul>
                                {move || list.get().into_iter().map(|e| {
                                    let id = e.id.clone();
                                    let id2 = e.id.clone();
                                    let unread = !e.flags.iter().any(|f| f == "Seen");
                                    let who = e.from.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| e.from.addr.clone());
                                    view! {
                                        <li><button type="button" class="mail-row" class:unread=unread class:on=move || open.get().as_deref() == Some(id.as_str())
                                            on:click=move |_| read(id2.clone())>
                                            <span class="who">{who}</span>
                                            <span class="subject">{if e.subject.is_empty() { tr("(no subject)").to_string() } else { e.subject.clone() }}</span>
                                            <span class="date">{e.date.split(' ').next().unwrap_or("").to_owned()}</span>
                                        </button></li>
                                    }
                                }).collect_view()}
                            </ul>
                            {move || more.get().then(|| view! { <button type="button" class="ghost more" disabled=move || loading.get() on:click=move |_| load(page.get_untracked() + 1)>{tr("More")}</button> })}
                        </section>
                        {move || open.get().map(|_| view! {
                            <section class="card mail-read">
                                <header><button type="button" class="ghost small" on:click=move |_| open.set(None)>{tr("Back")}</button></header>
                                {move || match body.get() {
                                    None => view! { <div class="loading"><span class="spinner"></span>{tr("Loading…")}</div> }.into_any(),
                                    Some(Ok(text)) => view! { <pre class="mail-text">{text}</pre> }.into_any(),
                                    Some(Err(e)) => view! { <p class="field-problem">{e}</p> }.into_any(),
                                }}
                            </section>
                        })}
                    </div>
                }.into_any()
            }}
        </div>
    }
}

fn view_space(d: Desk, space: String) -> impl IntoView {
    let m = d.info.with_untracked(|i| i.as_ref().and_then(|i| i.catalog.iter().find(|m| m.space.as_deref() == Some(&space)).cloned()));
    let Some(m) = m else { return view! { <div class="page"><p>{tr("Unknown space.")}</p></div> }.into_any() };
    if space == "courrier" {
        return view_courrier(d, m).into_any();
    }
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
                <button type="button" class="ghost" on:click=move |_| d.connection(&id)>{tr("Connection settings")}</button>
            </section>
        </div>
    }
    .into_any()
}

// --- Réglages › Assistant: how the engine connects -------------------------------------

/// How Baloo's engine is wired, in full: what Mowgli set up, and where the
/// rest is configured (the tool's own app). Follows the engine being edited.
fn view_engine_help(d: Desk) -> impl IntoView {
    let engine = move || d.config.with(|c| c["assistant"]["values"]["engine"].as_str().unwrap_or("ironclaw").to_owned());
    let kv = |k: &'static str, v: &'static str| view! {
        <div class="row"><div class="row-txt"><b>{k}</b></div><code class="value">{v}</code></div>
    };
    move || if engine() == "claude-code" {
        view! {
            <section class="card rows engine-help">
                <h2>{ico("code")}{tr("How Claude Code connects")}</h2>
                <div class="row"><div class="row-txt">
                    <b>{tr("Through Mowgli")}</b>
                    <small>{tr("Claude Code calls the API at llm.internal with a placeholder key; the server puts your key in (it never enters the machine). Remote Control does not work this way: it needs your Claude account.")}</small>
                </div></div>
                {kv(tr("Base URL"), "ANTHROPIC_BASE_URL=http://llm.internal/anthropic")}
                {kv(tr("Key"), "ANTHROPIC_API_KEY=added-by-nixontab")}
                <div class="row"><div class="row-txt">
                    <b>{tr("With your Claude account")}</b>
                    <small>{tr("Baloo starts Claude Code without those two variables (and without the traffic limit): it asks you to sign in once (/login), the session is kept in ~/.claude/. Needed for Remote Control.")}</small>
                </div></div>
                <div class="row"><div class="row-txt">
                    <b>{tr("Permissions")}</b>
                    <small>{tr("\"Bypass available\" starts it with --allow-dangerously-skip-permissions (Shift+Tab turns bypass on); \"Bypass\" with --dangerously-skip-permissions: it acts without asking, the house rules still in its CLAUDE.md. Only for a machine you can lose.")}</small>
                </div></div>
                <div class="row"><div class="row-txt">
                    <b>{tr("Everything else")}</b>
                    <small>{tr("In Claude Code itself: /model, /config, /permissions, /mcp; its files: ~/.claude/settings.json, ~/.claude.json. Baloo's character is in ~/.claude/CLAUDE.md (from ~/.session-config/).")}</small>
                </div></div>
            </section>
        }.into_any()
    } else {
        view! {
            <section class="card rows engine-help">
                <h2>{ico("assistant")}{tr("How IronClaw connects")}</h2>
                <div class="row"><div class="row-txt">
                    <b>{tr("What Mowgli set up")}</b>
                    <small>{tr("At the first start of the machine, IronClaw's model slot is pointed at llm.internal: the server puts your key in, it never enters the machine. Your own changes are never overwritten.")}</small>
                </div></div>
                {kv(tr("Provider"), "anthropic")}
                {kv(tr("Base URL"), "http://llm.internal/anthropic")}
                {kv(tr("Key"), "api_key_env = ANTHROPIC_API_KEY (added-by-nixontab)")}
                {kv(tr("Model"), "claude-sonnet-5-5")}
                {kv(tr("File"), "~/.ironclaw/reborn/config.toml  [llm.default]")}
                <div class="row"><div class="row-txt">
                    <b>{tr("Configure it in IronClaw")}</b>
                    <small>{tr("Everything else (models, tools, MCP servers, routines, channels, memory) is set in IronClaw's own app: open Baloo's window, then IronClaw's Settings. To keep your key out of the machine, keep the base URL and the key variable above; another model: change the model only.")}</small>
                </div></div>
                <div class="row"><div class="row-txt">
                    <b>{tr("Another provider")}</b>
                    <small>{tr("An OpenAI-compatible model through Mowgli: base URL http://llm.internal/openai/v1 and api_key_env = OPENAI_API_KEY (its key in your vault as llm/openai).")}</small>
                </div></div>
                <div class="row"><div class="row-txt">
                    <b>{tr("Start again from Mowgli's setup")}</b>
                    <small>{tr("In a terminal: rm ~/.ironclaw/reborn/config.toml, then restart the machine.")}</small>
                </div></div>
            </section>
        }.into_any()
    }
}
