//! The user's settings, kept on the server so they follow the user to another
//! device (doc/functionnalities/ux-overhaul.md, "Settings on the server"):
//! one versioned schema, checked here; the page keeps them in localStorage
//! as a cache (ui/src/settings.ts).
//!
//! ```json
//! { "version": 1, "language": "fr", "interface": "user",
//!   "machine": { "cpus": 4, "memoryMiB": 2048, "diskGiB": 8, "keep": true },
//!   "layout": { … the window manager's state … }, "onboarded": true }
//! ```
//!
//! `GET /api/settings` (`{}` when none yet), `PUT /api/settings` (the whole
//! document, checked; an older version is migrated first).

use serde_json::{Value, json};

pub const VERSION: u64 = 1;

/// Bring a stored or sent document to the current version (none yet: it is version 1).
pub fn migrate(mut doc: Value) -> Value {
    if doc.as_object().is_some_and(|o| !o.is_empty() && !o.contains_key("version")) {
        doc["version"] = json!(1);
    }
    doc
}

fn int_in(v: &Value, lo: u64, hi: u64) -> bool {
    v.as_u64().is_some_and(|n| (lo..=hi).contains(&n))
}

/// Check a settings document (after `migrate`): known keys, sane values.
pub fn check(doc: &Value) -> Result<(), String> {
    let o = doc.as_object().ok_or("settings: an object")?;
    for (k, v) in o {
        let ok = match k.as_str() {
            "version" => v == VERSION,
            "language" => v == "en" || v == "fr",
            "interface" => v == "user" || v == "code",
            "onboarded" => v.is_boolean(),
            "machine" => {
                let m = v.as_object().ok_or("machine: an object")?;
                for (mk, mv) in m {
                    let fine = match mk.as_str() {
                        "cpus" => int_in(mv, 1, 64),
                        "memoryMiB" => int_in(mv, 64, 4096),
                        "diskGiB" => int_in(mv, 1, 1024),
                        "keep" => mv.is_boolean(),
                        _ => return Err(format!("machine.{mk}: not allowed")),
                    };
                    if !fine {
                        return Err(format!("machine.{mk}: out of range"));
                    }
                }
                true
            }
            // The window manager's own state (wm.ts): an object, bounded.
            "layout" => v.is_object() && v.to_string().len() <= 32 * 1024,
            _ => return Err(format!("{k}: not allowed")),
        };
        if !ok {
            return Err(format!("{k}: not a valid value"));
        }
    }
    if !o.is_empty() && !o.contains_key("version") {
        return Err("version: required".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_and_migrates() {
        let good = json!({ "version": 1, "language": "fr", "interface": "code",
            "machine": { "cpus": 4, "memoryMiB": 2048, "diskGiB": 8, "keep": true }, "layout": { "layout": "tile", "open": ["bureau"] } });
        check(&good).unwrap();
        check(&json!({})).unwrap();
        assert_eq!(migrate(json!({ "language": "en" })), json!({ "version": 1, "language": "en" }));
        assert_eq!(migrate(json!({})), json!({}));
        for bad in [
            json!({ "version": 2 }),
            json!({ "language": "de" }),
            json!({ "version": 1, "language": "de" }),
            json!({ "version": 1, "interface": "admin" }),
            json!({ "version": 1, "machine": { "cpus": 0 } }),
            json!({ "version": 1, "machine": { "memoryMiB": 999999 } }),
            json!({ "version": 1, "machine": { "gpu": true } }),
            json!({ "version": 1, "layout": "tile" }),
            json!({ "version": 1, "layout": { "x": "y".repeat(40_000) } }),
            json!({ "version": 1, "token": "x" }),
            json!([1]),
        ] {
            assert!(check(&bad).is_err(), "{bad}");
        }
    }
}
