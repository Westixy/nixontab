//! The module catalogue on the server (M2 in doc/functionnalities/module-marketplace.md):
//! the format-2 manifests of `<site>/modules/` (index.json, `<publisher>/<name>/module.json`),
//! the source of truth for what a user's configuration may hold.
//!
//! - `GET /api/catalog`: `{ version, manifests }`.
//! - The configuration is stored as version 2, keyed by namespaced ids:
//!   `{ "version": 2, "modules": { "mowgli/himalaya": { enabled, values?, instances? } } }`.
//!   A version 1 document (keyed by legacy ids: `mail`, `sites`…) is migrated
//!   when first read (the original kept as `modules.v1.json`; ids it does not
//!   know are kept under `unknown`).
//! - `/api/modules` keeps the version 1 shape for the Bureau until it reads
//!   version 2; `/api/modules/v2` is the new one. Both are checked here: known
//!   modules and params only, typed values, no secret in a configuration.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::{Map, Value, json};

pub struct Catalog {
    pub version: u64,
    pub manifests: Vec<Value>,
    by_id: HashMap<String, usize>,
    by_legacy: HashMap<String, usize>,
}

fn is_slug(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_email(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else { return false };
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
        && !s.chars().any(|c| c.is_whitespace() || c.is_control() || c == ',' || c == '<' || c == '>')
}

fn is_host(h: &str) -> bool {
    !h.is_empty() && h.len() <= 253 && h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// A file in the machine a module may write: absolute, no `..`, not in /nix, /proc, /sys or /dev.
pub fn is_file_path(v: &str) -> bool {
    v.starts_with('/') && !v.ends_with('/') && v.len() <= 512
        && !v.split('/').any(|p| p == ".." || p == ".")
        && !["/nix", "/proc", "/sys", "/dev"].iter().any(|p| v == *p || v.starts_with(&format!("{p}/")))
        && !v.chars().any(|c| c.is_control())
}

fn is_hostport(s: &str) -> bool {
    match s.rsplit_once(':') {
        Some((h, p)) => is_host(h) && p.parse::<u16>().is_ok_and(|p| p > 0),
        None => is_host(s),
    }
}

/// A value checked against its param's type (empty: allowed, `required` is the Bureau's "to complete").
fn check_value(param: &Value, v: &str) -> Result<(), String> {
    let name = param["name"].as_str().unwrap_or("?");
    if v.len() > 2000 || v.chars().any(|c| c.is_control() && c != '\n') {
        return Err(format!("{name}: too long or control characters"));
    }
    if v.trim().is_empty() {
        return Ok(());
    }
    let ty = param["type"].as_str().unwrap_or("text");
    let ok = match ty {
        "text" => true,
        "slug" => is_slug(v),
        "email" => is_email(v),
        "email-list" => v.split([',', ' ', '\n']).filter(|s| !s.is_empty()).all(is_email),
        "url" => (v.starts_with("https://") || v.starts_with("http://")) && !v.contains(char::is_whitespace),
        "hostport" => is_hostport(v),
        "path" => !v.contains('\0'),
        "file-path" => is_file_path(v),
        "model" => v.len() <= 128 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"._:-/".contains(&b)),
        "select" => param["options"].as_array().is_some_and(|o| o.iter().any(|o| o["value"] == v)),
        _ => false,
    };
    if !ok {
        return Err(format!("{name}: not a valid {ty}"));
    }
    if let Some(p) = param["pattern"].as_str() {
        let re = regex::Regex::new(p).map_err(|e| format!("{name}: the manifest's pattern: {e}"))?;
        if !re.is_match(v) {
            return Err(format!("{name}: does not match {p}"));
        }
    }
    Ok(())
}

impl Catalog {
    /// The manifests listed by `<dir>/index.json`; each must be format 2 with its directory's id.
    pub fn load(dir: &Path) -> Result<Catalog, String> {
        let read = |p: &Path| -> Result<Value, String> {
            let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
            serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", p.display()))
        };
        let index = read(&dir.join("index.json"))?;
        let version = index["version"].as_u64().ok_or("index.json: no version")?;
        let ids = index["modules"].as_array().ok_or("index.json: no modules")?;
        let mut cat = Catalog { version, manifests: vec![], by_id: HashMap::new(), by_legacy: HashMap::new() };
        for id in ids {
            let id = id.as_str().ok_or("index.json: an id is not a string")?;
            let (publisher, name) = id.split_once('/').ok_or_else(|| format!("index.json: {id} has no publisher"))?;
            if !is_slug(publisher) || !is_slug(name) {
                return Err(format!("index.json: bad id {id}"));
            }
            let mut m = read(&dir.join(publisher).join(name).join("module.json"))?;
            if m["manifest"] != 2 || m["id"] != id || !m["params"].is_array() {
                return Err(format!("{id}/module.json: not a format 2 manifest with this id"));
            }
            let legacy = m["legacyId"].as_str().ok_or_else(|| format!("{id}: no legacyId"))?.to_owned();
            if let Some(o) = m.as_object_mut() {
                o.remove("$schema");
            }
            let i = cat.manifests.len();
            if cat.by_id.insert(id.to_owned(), i).is_some() || cat.by_legacy.insert(legacy, i).is_some() {
                return Err(format!("{id}: twice"));
            }
            cat.manifests.push(m);
        }
        Ok(cat)
    }

    pub fn json(&self) -> Value {
        json!({ "version": self.version, "manifests": self.manifests })
    }

    /// One module's configuration: `{ enabled?, values?, instances? }`, its values typed, no secrets.
    fn check_module(m: &Value, cfg: &Value) -> Result<(), String> {
        let id = m["id"].as_str().unwrap_or("?");
        let o = cfg.as_object().ok_or_else(|| format!("{id}: an object"))?;
        let params: Vec<&Value> = m["params"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
        let value = |k: &str| params.iter().find(|p| p["name"] == k && p["kind"] == "value").copied();
        let secret = |k: &str| params.iter().any(|p| p["name"] == k && p["kind"] == "secret");
        let check_values = |vals: &Value, at: &str| -> Result<(), String> {
            let vals = vals.as_object().ok_or_else(|| format!("{id}{at}: an object"))?;
            for (k, v) in vals {
                if secret(k) {
                    return Err(format!("{id}{at}.{k}: a secret has no place in the configuration (the vault keeps it)"));
                }
                let p = value(k).ok_or_else(|| format!("{id}{at}.{k}: no such param"))?;
                let s = v.as_str().ok_or_else(|| format!("{id}{at}.{k}: a string"))?;
                check_value(p, s).map_err(|e| format!("{id}{at}.{e}"))?;
            }
            Ok(())
        };
        let id_param = m["instances"]["idParam"].as_str();
        for (k, v) in o {
            match k.as_str() {
                "enabled" if v.is_boolean() => {}
                "values" if id_param.is_none() => check_values(v, ".values")?,
                "instances" if id_param.is_some() => {
                    let list = v.as_array().ok_or_else(|| format!("{id}.instances: an array"))?;
                    if list.len() > 50 {
                        return Err(format!("{id}.instances: at most 50"));
                    }
                    let mut seen = HashSet::new();
                    for (i, inst) in list.iter().enumerate() {
                        check_values(inst, &format!(".instances[{i}]"))?;
                        let name = inst[id_param.unwrap_or_default()].as_str().unwrap_or("");
                        if !name.is_empty() && !seen.insert(name.to_owned()) {
                            return Err(format!("{id}.instances: {name} twice"));
                        }
                    }
                }
                _ => return Err(format!("{id}.{k}: not allowed")),
            }
        }
        Ok(())
    }

    /// A version 1 configuration (the Bureau's, keyed by legacy ids), checked.
    pub fn check_v1(&self, cfg: &Value) -> Result<(), String> {
        let o = cfg.as_object().ok_or("the configuration: an object")?;
        for (k, v) in o {
            let i = self.by_legacy.get(k).ok_or_else(|| format!("{k}: no such module"))?;
            Self::check_module(&self.manifests[*i], v)?;
        }
        Ok(())
    }

    /// A version 2 configuration, checked.
    pub fn check_v2(&self, cfg: &Value) -> Result<(), String> {
        let o = cfg.as_object().ok_or("the configuration: an object")?;
        for (k, v) in o {
            match k.as_str() {
                "version" if v == 2 => {}
                "unknown" if v.is_object() => {}
                "modules" => {
                    let mods = v.as_object().ok_or("modules: an object")?;
                    for (id, m) in mods {
                        let i = self.by_id.get(id).ok_or_else(|| format!("{id}: no such module"))?;
                        Self::check_module(&self.manifests[*i], m)?;
                    }
                }
                _ => return Err(format!("{k}: not allowed in a version 2 configuration")),
            }
        }
        Ok(())
    }

    pub fn is_v2(cfg: &Value) -> bool {
        cfg["version"] == 2
    }

    /// Version 1 → 2 (ids it does not know: kept under `unknown`, not lost).
    pub fn to_v2(&self, v1: &Value) -> Value {
        let mut modules = Map::new();
        let mut unknown = Map::new();
        for (k, v) in v1.as_object().into_iter().flatten() {
            match self.by_legacy.get(k) {
                Some(i) => { modules.insert(self.manifests[*i]["id"].as_str().unwrap_or(k).to_owned(), v.clone()); }
                None => { unknown.insert(k.clone(), v.clone()); }
            }
        }
        let mut out = json!({ "version": 2, "modules": modules });
        if !unknown.is_empty() {
            out["unknown"] = Value::Object(unknown);
        }
        out
    }

    /// Version 2 → the Bureau's version 1 (its `unknown` stays on the server).
    pub fn to_v1(&self, v2: &Value) -> Value {
        let mut out = Map::new();
        for (id, v) in v2["modules"].as_object().into_iter().flatten() {
            if let Some(i) = self.by_id.get(id) {
                out.insert(self.manifests[*i]["legacyId"].as_str().unwrap_or(id).to_owned(), v.clone());
            }
        }
        Value::Object(out)
    }

    /// A version 1 save, on top of what is stored: the modules it names replace theirs; `unknown` is kept.
    pub fn merge_v1(&self, stored_v2: &Value, v1: &Value) -> Value {
        let mut out = self.to_v2(v1);
        if let Some(u) = stored_v2.get("unknown") {
            out["unknown"] = u.clone();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat() -> Catalog {
        Catalog::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/public/modules")).expect("the repository's catalogue")
    }

    #[test]
    fn loads_the_built_ins() {
        let c = cat();
        let ids: Vec<&str> = c.manifests.iter().map(|m| m["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["mowgli/assistant", "mowgli/himalaya", "mowgli/dolibarr", "mowgli/website", "mowgli/secrets"]);
        assert!(c.manifests.iter().all(|m| m.get("$schema").is_none()));
    }

    #[test]
    fn migrates_v1_both_ways() {
        let c = cat();
        let v1 = json!({ "mail": { "enabled": true, "instances": [{ "id": "perso", "address": "a@b.ch" }] }, "old": { "enabled": true } });
        let v2 = c.to_v2(&v1);
        assert_eq!(v2, json!({ "version": 2, "modules": { "mowgli/himalaya": v1["mail"] }, "unknown": { "old": { "enabled": true } } }));
        assert!(Catalog::is_v2(&v2) && !Catalog::is_v2(&v1));
        assert_eq!(c.to_v1(&v2), json!({ "mail": v1["mail"] }));
        assert_eq!(c.merge_v1(&v2, &json!({ "sites": { "enabled": false } }))["unknown"], v2["unknown"]);
        c.check_v2(&v2).unwrap();
    }

    #[test]
    fn checks_configurations() {
        let c = cat();
        let ok = json!({
            "assistant": { "enabled": true, "values": { "engine": "ironclaw", "model": "claude-sonnet-5-5" } },
            "mail": { "enabled": true, "instances": [{ "id": "perso", "address": "me@example.ch", "imap": "imap.example.ch:993",
                "smtp": "", "sendTo": "a@b.ch, c@d.ch", "security": "auto", "login": "" }] },
            "compta": { "enabled": false, "values": { "url": "https://compta.example.ch", "user": "baloo" } },
            "sites": { "instances": [{ "id": "site", "publish": "ftp", "source": "ftp.host.ch", "path": "/www" }] },
            "secrets": { "enabled": true, "instances": [{ "id": "gh", "as": "file", "target": "/home/user/.config/gh/token", "mode": "0640" },
                { "id": "api", "as": "env", "variable": "API_TOKEN" }] }
        });
        c.check_v1(&ok).unwrap();
        for (bad, why) in [
            (json!({ "nope": {} }), "no such module"),
            (json!({ "mail": { "enabled": "yes" } }), "not allowed"),
            (json!({ "mail": { "values": {} } }), "not allowed"),
            (json!({ "mail": { "instances": [{ "id": "Perso" }] } }), "not a valid slug"),
            (json!({ "mail": { "instances": [{ "id": "a" }, { "id": "a" }] } }), "twice"),
            (json!({ "mail": { "instances": [{ "address": "nope" }] } }), "not a valid email"),
            (json!({ "mail": { "instances": [{ "imap": "imap.x.ch:99999" }] } }), "not a valid hostport"),
            (json!({ "mail": { "instances": [{ "sendTo": "a@b.ch, nope" }] } }), "not a valid email-list"),
            (json!({ "mail": { "instances": [{ "password": "hunter2" }] } }), "a secret has no place"),
            (json!({ "mail": { "instances": [{ "colour": "red" }] } }), "no such param"),
            (json!({ "mail": { "instances": [{ "id": 3 }] } }), "a string"),
            (json!({ "assistant": { "values": { "engine": "gpt" } } }), "not a valid select"),
            (json!({ "compta": { "values": { "url": "javascript:alert(1)" } } }), "not a valid url"),
            (json!({ "compta": { "values": { "apiKey": "x" } } }), "a secret has no place"),
            (json!({ "secrets": { "instances": [{ "id": "a", "as": "file", "target": "/nix/store/x" }] } }), "not a valid file-path"),
            (json!({ "secrets": { "instances": [{ "id": "a", "as": "file", "target": "/home/user/../../etc/x" }] } }), "not a valid file-path"),
            (json!({ "secrets": { "instances": [{ "id": "a", "as": "file", "target": "relative/x" }] } }), "not a valid file-path"),
            (json!({ "secrets": { "instances": [{ "id": "a", "as": "file", "mode": "999" }] } }), "does not match"),
            (json!({ "secrets": { "instances": [{ "id": "a", "as": "env", "variable": "1BAD" }] } }), "does not match"),
            (json!({ "secrets": { "instances": [{ "id": "a", "value": "hunter2" }] } }), "a secret has no place"),
        ] {
            let e = c.check_v1(&bad).expect_err(&bad.to_string());
            assert!(e.contains(why), "{bad}: {e}");
        }
        assert!(c.check_v2(&json!({ "version": 2, "modules": { "mail": {} } })).is_err(), "v2 is keyed by namespaced ids");
        assert!(c.check_v2(&json!({ "version": 3 })).is_err());
    }
}
