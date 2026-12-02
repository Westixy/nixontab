//! Users and their secrets, in age.
//!
//! Each user has an age key pair; each of their secrets is a file encrypted
//! to their public key (`<state>/users/<id>/secrets/<name>.age`). Who holds
//! the private key depends on the user's mode:
//!
//! - `server` (the default): we do, encrypted to the server's own age key
//!   (`<state>/server-key.txt`, made on first start). We decrypt it when a
//!   secret is asked for (`reveal`), or to unwrap the file key of an age
//!   file for the page (`unwrap`: only the header comes here, the payload is
//!   decrypted in the browser). Sessions run on the server can use secrets.
//! - `user`: the user does (`export`, or `rotate` to a key made in the
//!   browser). We keep the public key and the ciphertexts only; the page
//!   decrypts. A user can go back with `import`.
//!
//! A user starts anonymous, bound to a browser: a bearer token
//! `<id>.<secret>`, of which we keep a hash. They may name themselves
//! (`register`: a username and a password, argon2id) and then sign in from
//! other browsers (`login`: a new token). No SSO yet.
//!
//! Each user also keeps their module configuration (`modules.json`, no
//! secrets: those are the module's declared secrets, here, encrypted).
//! Nothing here is ever logged with its value.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use age::secrecy::ExposeSecret;
use age::x25519;
use age_core::format::Stanza;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Server,
    User,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    /// The user's age public key: every secret is encrypted to it.
    pub recipient: String,
    pub mode: Mode,
    pub created: u64,
    /// sha256 of the token's secret part (the first browser's).
    token_hash: String,
    /// The name they signed up with (None: anonymous).
    #[serde(default)]
    pub username: Option<String>,
    /// argon2id (PHC string).
    #[serde(default)]
    password_hash: Option<String>,
    /// Before logins expired: sha256 of the other browsers' tokens. Moved to
    /// `logins` when the state is opened (`migrate`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tokens: Vec<String>,
    /// The browsers signed in (a login, or the first browser's once the user
    /// has a name): until `expires`.
    #[serde(default)]
    logins: Vec<Login>,
    /// Temporary tokens an admin got to act as this user.
    #[serde(default)]
    impersonations: Vec<Impersonation>,
    /// An admin let their machine reach the Internet through the WISP relay
    /// (`--network granted`, the default; admins always may). Without it,
    /// only the internal hosts (llm.internal).
    #[serde(default)]
    pub network: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Login {
    /// sha256 of the token's secret part.
    hash: String,
    expires: u64,
}

/// How long a sign-in lasts (then: sign in again). An anonymous user's token
/// does not expire: it is all they have (no password to come back with).
const LOGIN_SECS: u64 = 60 * 24 * 3600;

impl User {
    /// Old records: logins without an expiry, a named user's first token
    /// that could never be revoked. True when something changed.
    fn migrate(&mut self) -> bool {
        let mut changed = false;
        for hash in std::mem::take(&mut self.tokens) {
            self.logins.push(Login { hash, expires: now() + LOGIN_SECS });
            changed = true;
        }
        if self.username.is_some() && !self.token_hash.is_empty() {
            self.logins.push(Login { hash: std::mem::take(&mut self.token_hash), expires: now() + LOGIN_SECS });
            changed = true;
        }
        changed
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Impersonation {
    hash: String,
    /// The admin's username.
    by: String,
    expires: u64,
}

/// A user as an admin sees them (no secrets).
#[derive(Debug, Serialize)]
pub struct UserSummary {
    pub id: String,
    pub username: Option<String>,
    pub mode: Mode,
    pub created: u64,
    pub secrets: usize,
    pub modules: Vec<String>,
    /// The Internet through the WISP relay (granted by an admin).
    pub network: bool,
}

/// How long an admin may act as a user with one token.
const IMPERSONATION_SECS: u64 = 3600;

#[derive(Debug, Serialize)]
pub struct SecretInfo {
    pub name: String,
    pub updated: u64,
    pub bytes: u64,
}

#[derive(Debug)]
pub enum Error {
    NotFound,
    BadName,
    /// The operation needs the other mode (e.g. reveal with a user-held key).
    WrongMode(Mode),
    Invalid(String),
    Io(io::Error),
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::NotFound { Error::NotFound } else { Error::Io(e) }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotFound => write!(f, "not found"),
            Error::BadName => write!(f, "A secret name is a-z, 0-9, . _ - and /, 128 at most."),
            Error::WrongMode(m) => write!(f, "not possible while the key is held by the {}", match m { Mode::Server => "server", Mode::User => "user" }),
            Error::Invalid(m) => write!(f, "{m}"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub struct Store {
    dir: PathBuf,
    server: x25519::Identity,
    /// Held while a `user.json` is read, changed and written back, so two
    /// requests at once do not lose one's change (a login's token, a key mode).
    users: std::sync::Mutex<()>,
}

/// Secrets a user may keep, and a secret's size, at most.
const MAX_SECRETS: usize = 256;
const MAX_SECRET_BYTES: usize = 1024 * 1024;
/// Browsers signed in at once (logins): past it, the oldest is signed out.
const MAX_TOKENS: usize = 32;

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default()
}

fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// Write a file readable by us only, atomically (a temporary file, then a rename).
fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // Its own temporary name: two writers at once never share (and corrupt) one.
    let tmp = path.with_extension(format!("tmp.{}", random_hex::<8>()));
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    fs::rename(&tmp, path)
}

/// Secret names: path-like, lowercase, no `..`.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        })
}

fn valid_username(name: &str) -> bool {
    (3..=32).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        && !name.starts_with('.')
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn random_hex<const N: usize>() -> String {
    hex::encode(rand::random::<[u8; N]>())
}

impl Store {
    /// Open the state directory, making it and the server's age key on first use.
    pub fn open(dir: impl Into<PathBuf>) -> io::Result<Store> {
        let dir = dir.into();
        fs::create_dir_all(dir.join("users"))?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        let key_path = dir.join("server-key.txt");
        let server = match fs::read_to_string(&key_path) {
            Ok(text) => {
                let line = text.lines().find(|l| l.starts_with("AGE-SECRET-KEY-")).unwrap_or_default();
                x25519::Identity::from_str(line).map_err(|e| io::Error::other(format!("{}: {e}", key_path.display())))?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let id = x25519::Identity::generate();
                let text = format!(
                    "# nixontabd's age key: it decrypts the users' keys (mode \"server\").\n# public key: {}\n{}\n",
                    id.to_public(),
                    id.to_string().expose_secret()
                );
                write_private(&key_path, text.as_bytes())?;
                tracing::info!("made the server's age key: {}", key_path.display());
                id
            }
            Err(e) => return Err(e),
        };
        let store = Store { dir, server, users: std::sync::Mutex::default() };
        store.migrate_users()?;
        Ok(store)
    }

    /// Every user record in the current shape (`User::migrate`), once at start.
    fn migrate_users(&self) -> io::Result<()> {
        let mut n = 0;
        for entry in fs::read_dir(self.dir.join("users"))? {
            let id = entry?.file_name().to_string_lossy().into_owned();
            let Some(mut user) = self.load_user(&id) else { continue };
            if user.migrate() {
                self.save_user(&user).map_err(|e| io::Error::other(e.to_string()))?;
                n += 1;
            }
        }
        if n > 0 {
            tracing::info!("users: {n} records moved to expiring sign-ins");
        }
        Ok(())
    }

    /// Lock the users' records and reload this one: what another request
    /// changed since `user` was read is kept.
    fn lock_user(&self, user: &mut User) -> std::sync::MutexGuard<'_, ()> {
        let guard = self.users.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(fresh) = self.load_user(&user.id) {
            *user = fresh;
        }
        guard
    }

    fn user_dir(&self, id: &str) -> PathBuf {
        self.dir.join("users").join(id)
    }

    fn save_user(&self, user: &User) -> Result<()> {
        let json = serde_json::to_vec_pretty(user).map_err(|e| Error::Invalid(e.to_string()))?;
        Ok(write_private(&self.user_dir(&user.id).join("user.json"), &json)?)
    }

    fn log(&self, user: &User, what: &str) {
        // One line per event: a name or a "for" from the page never forges another.
        let what: String = what.chars().map(|c| if c.is_control() { ' ' } else { c }).take(300).collect();
        tracing::info!(user = %user.id, "{what}");
        let line = format!("{} {what}\n", now());
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(self.user_dir(&user.id).join("access.log"))
            .and_then(|mut f| f.write_all(line.as_bytes()));
    }

    /// A new anonymous user (mode "server"): the user and their bearer token.
    pub fn create_user(&self) -> Result<(User, String)> {
        let id = random_hex::<16>();
        let secret = random_hex::<32>();
        let key = x25519::Identity::generate();
        let user = User {
            id: id.clone(),
            recipient: key.to_public().to_string(),
            mode: Mode::Server,
            created: now(),
            token_hash: sha256_hex(secret.as_bytes()),
            username: None,
            password_hash: None,
            tokens: Vec::new(),
            logins: Vec::new(),
            impersonations: Vec::new(),
            network: false,
        };
        let wrapped = age::encrypt(&self.server.to_public(), key.to_string().expose_secret().as_bytes())
            .map_err(|e| Error::Invalid(e.to_string()))?;
        write_private(&self.user_dir(&id).join("identity.age"), &wrapped)?;
        self.save_user(&user)?;
        self.log(&user, "created (key held by the server)");
        Ok((user, format!("{id}.{secret}")))
    }

    /// The user a bearer token belongs to.
    pub fn auth(&self, token: &str) -> Option<User> {
        self.auth_as(token).map(|(u, _)| u)
    }

    /// The user, and the admin acting as them if the token is an impersonation.
    pub fn auth_as(&self, token: &str) -> Option<(User, Option<String>)> {
        let (id, secret) = token.split_once('.')?;
        if !valid_id(id) {
            return None;
        }
        let user = self.load_user(id)?;
        let hash = sha256_hex(secret.as_bytes());
        let t = now();
        if (!user.token_hash.is_empty() && user.token_hash == hash) || user.logins.iter().any(|l| l.hash == hash && l.expires > t) {
            return Some((user, None));
        }
        let by = user.impersonations.iter().find(|i| i.hash == hash && i.expires > now()).map(|i| i.by.clone())?;
        Some((user, Some(by)))
    }

    // --- admin ----------------------------------------------------------------

    /// Every user, as an admin sees them.
    pub fn users(&self) -> Result<Vec<UserSummary>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(self.dir.join("users"))? {
            let id = entry?.file_name().to_string_lossy().into_owned();
            let Some(user) = self.load_user(&id) else { continue };
            let modules = self.modules(&user).ok()
                .and_then(|v| v.as_object().map(|o| o.iter().filter(|(_, m)| m.get("enabled").and_then(|e| e.as_bool()) == Some(true)).map(|(k, _)| k.clone()).collect()))
                .unwrap_or_default();
            out.push(UserSummary { secrets: self.list(&user).map(|l| l.len()).unwrap_or(0), modules, network: user.network, id: user.id, username: user.username, mode: user.mode, created: user.created });
        }
        out.sort_by(|a, b| b.created.cmp(&a.created));
        Ok(out)
    }

    /// Let a user's machine reach the Internet through the WISP relay, or not
    /// (logged on both sides). Their open WISP connections keep what they had:
    /// it applies from their next one (a reload).
    pub fn set_network(&self, admin: &User, id: &str, allowed: bool) -> Result<User> {
        if !valid_id(id) {
            return Err(Error::NotFound);
        }
        let _lock = self.users.lock().unwrap_or_else(|e| e.into_inner());
        let mut user = self.load_user(id).ok_or(Error::NotFound)?;
        user.network = allowed;
        self.save_user(&user)?;
        let by = admin.username.clone().unwrap_or_else(|| admin.id.clone());
        let what = if allowed { "granted" } else { "revoked" };
        self.log(&user, &format!("network {what} by admin {by}"));
        self.log(admin, &format!("network {what} for {}", user.username.clone().unwrap_or_else(|| user.id.clone())));
        Ok(user)
    }

    /// Whether this user's machine may reach the Internet (read now, not from a grant).
    pub fn network_granted(&self, id: &str) -> bool {
        valid_id(id) && self.load_user(id).is_some_and(|u| u.network)
    }

    /// A temporary token to act as a user (logged on both sides).
    pub fn impersonate(&self, admin: &User, id: &str) -> Result<(User, String)> {
        if !valid_id(id) {
            return Err(Error::NotFound);
        }
        let _lock = self.users.lock().unwrap_or_else(|e| e.into_inner());
        let mut user = self.load_user(id).ok_or(Error::NotFound)?;
        let by = admin.username.clone().unwrap_or_else(|| admin.id.clone());
        let secret = random_hex::<32>();
        user.impersonations.retain(|i| i.expires > now());
        user.impersonations.push(Impersonation { hash: sha256_hex(secret.as_bytes()), by: by.clone(), expires: now() + IMPERSONATION_SECS });
        self.save_user(&user)?;
        self.log(&user, &format!("impersonated by admin {by} (1 h)"));
        self.log(admin, &format!("acting as {}", user.username.clone().unwrap_or_else(|| user.id.clone())));
        let token = format!("{}.{secret}", user.id);
        Ok((user, token))
    }

    fn load_user(&self, id: &str) -> Option<User> {
        serde_json::from_slice(&fs::read(self.user_dir(id).join("user.json")).ok()?).ok()
    }

    // --- accounts -------------------------------------------------------------

    /// Name an anonymous user: they can sign in from other browsers.
    pub fn register(&self, user: &mut User, username: &str, password: &str) -> Result<()> {
        use argon2::password_hash::PasswordHasher;
        if user.username.is_some() {
            return Err(Error::Invalid("This account already has a name.".into()));
        }
        if !valid_username(username) {
            return Err(Error::Invalid("A username is 3 to 32 characters: a-z, 0-9, . _ -".into()));
        }
        if password.chars().count() < 10 {
            return Err(Error::Invalid("The password needs at least 10 characters.".into()));
        }
        let hash = argon2::Argon2::default()
            .hash_password(password.as_bytes())
            .map_err(|e| Error::Invalid(e.to_string()))?
            .to_string();
        let _lock = self.lock_user(user);
        if user.username.is_some() {
            return Err(Error::Invalid("This account already has a name.".into()));
        }
        // The name, taken atomically (create_new).
        let by_name = self.dir.join("by-name");
        fs::create_dir_all(&by_name)?;
        match fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(by_name.join(username)) {
            Ok(mut f) => f.write_all(user.id.as_bytes())?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(Error::Invalid("This username is taken.".into())),
            Err(e) => return Err(e.into()),
        }
        user.username = Some(username.to_owned());
        user.password_hash = Some(hash);
        user.migrate(); // the first browser's token: now a sign-in like the others (it expires, it can be revoked)
        self.save_user(user)?;
        self.log(user, &format!("registered as {username}"));
        Ok(())
    }

    /// Sign in: a new token for this browser.
    pub fn login(&self, username: &str, password: &str) -> Result<(User, String)> {
        use argon2::password_hash::{PasswordVerifier, phc::PasswordHash};
        let denied = || Error::Invalid("Wrong username or password.".into());
        if !valid_username(username) {
            return Err(denied());
        }
        let id = fs::read_to_string(self.dir.join("by-name").join(username)).map_err(|_| denied())?;
        let mut user = self.load_user(id.trim()).ok_or_else(denied)?;
        let stored = user.password_hash.clone().ok_or_else(denied)?;
        let parsed = PasswordHash::new(&stored).map_err(|_| denied())?;
        argon2::Argon2::default().verify_password(password.as_bytes(), &parsed).map_err(|_| denied())?;
        let _lock = self.lock_user(&mut user);
        let secret = random_hex::<32>();
        let t = now();
        user.logins.retain(|l| l.expires > t);
        user.logins.push(Login { hash: sha256_hex(secret.as_bytes()), expires: t + LOGIN_SECS });
        if user.logins.len() > MAX_TOKENS {
            let extra = user.logins.len() - MAX_TOKENS;
            user.logins.drain(..extra);
        }
        self.save_user(&user)?;
        self.log(&user, "signed in (a new browser)");
        let token = format!("{}.{secret}", user.id);
        Ok((user, token))
    }

    /// Forget this browser's token (an anonymous user's own stays: it is all they have).
    pub fn logout(&self, user: &mut User, token: &str) -> Result<()> {
        let Some((_, secret)) = token.split_once('.') else { return Ok(()) };
        let hash = sha256_hex(secret.as_bytes());
        let _lock = self.lock_user(user);
        user.logins.retain(|l| l.hash != hash);
        self.save_user(user)?;
        self.log(user, "signed out (a browser)");
        Ok(())
    }

    /// A new password (the current one checked): every other browser is signed out.
    pub fn change_password(&self, user: &mut User, token: &str, current: &str, new: &str) -> Result<()> {
        use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};
        let denied = || Error::Invalid("Wrong password.".into());
        let stored = user.password_hash.clone().ok_or_else(|| Error::Invalid("This account has no password yet.".into()))?;
        let parsed = PasswordHash::new(&stored).map_err(|_| denied())?;
        argon2::Argon2::default().verify_password(current.as_bytes(), &parsed).map_err(|_| denied())?;
        if new.chars().count() < 10 {
            return Err(Error::Invalid("The password needs at least 10 characters.".into()));
        }
        let hash = argon2::Argon2::default().hash_password(new.as_bytes()).map_err(|e| Error::Invalid(e.to_string()))?.to_string();
        let this = token.split_once('.').map(|(_, s)| sha256_hex(s.as_bytes())).unwrap_or_default();
        let _lock = self.lock_user(user);
        user.password_hash = Some(hash);
        user.logins.retain(|l| l.hash == this);
        self.save_user(user)?;
        self.log(user, "password changed (other browsers signed out)");
        Ok(())
    }

    // --- modules and profile ---------------------------------------------------

    /// The user's module configuration (no secrets), as the page saved it.
    pub fn modules(&self, user: &User) -> Result<serde_json::Value> {
        self.document(user, "modules.json")
    }

    pub fn set_modules(&self, user: &User, config: &serde_json::Value) -> Result<()> {
        self.set_document(user, "modules.json", config)
    }

    /// Keep a configuration as it was before a migration (`modules.v1.json`), once.
    pub fn keep_modules_v1(&self, user: &User, config: &serde_json::Value) -> Result<()> {
        if self.user_dir(&user.id).join("modules.v1.json").exists() {
            return Ok(());
        }
        self.set_document(user, "modules.v1.json", config)
    }

    /// The user's settings (settings.rs): language, interface, machine, window layout.
    pub fn settings(&self, user: &User) -> Result<serde_json::Value> {
        self.document(user, "settings.json")
    }

    pub fn set_settings(&self, user: &User, settings: &serde_json::Value) -> Result<()> {
        self.set_document(user, "settings.json", settings)
    }

    /// The user's profile for the agents: their personality and their
    /// user-scope directives (doc/functionnalities/module-protocol.md).
    pub fn profile(&self, user: &User) -> Result<serde_json::Value> {
        self.document(user, "profile.json")
    }

    pub fn set_profile(&self, user: &User, profile: &serde_json::Value) -> Result<()> {
        self.set_document(user, "profile.json", profile)
    }

    /// A JSON object the page keeps for the user (no secrets).
    fn document(&self, user: &User, file: &str) -> Result<serde_json::Value> {
        match fs::read(self.user_dir(&user.id).join(file)) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| Error::Invalid(e.to_string())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(serde_json::json!({})),
            Err(e) => Err(e.into()),
        }
    }

    fn set_document(&self, user: &User, file: &str, value: &serde_json::Value) -> Result<()> {
        if !value.is_object() {
            return Err(Error::Invalid(format!("{file}: a JSON object")));
        }
        let bytes = serde_json::to_vec_pretty(value).map_err(|e| Error::Invalid(e.to_string()))?;
        if bytes.len() > 256 * 1024 {
            return Err(Error::Invalid(format!("{file}: too large")));
        }
        write_private(&self.user_dir(&user.id).join(file), &bytes)?;
        self.log(user, &format!("{file} saved"));
        Ok(())
    }

    /// The user's private key (mode "server" only).
    fn identity(&self, user: &User) -> Result<x25519::Identity> {
        if user.mode != Mode::Server {
            return Err(Error::WrongMode(user.mode));
        }
        let wrapped = fs::read(self.user_dir(&user.id).join("identity.age"))?;
        let text = age::decrypt(&self.server, &wrapped).map_err(|e| Error::Invalid(format!("the user's key: {e}")))?;
        let text = String::from_utf8(text).map_err(|_| Error::Invalid("the user's key is not text".into()))?;
        x25519::Identity::from_str(text.trim()).map_err(|e| Error::Invalid(e.to_string()))
    }

    fn recipient(user: &User) -> Result<x25519::Recipient> {
        x25519::Recipient::from_str(&user.recipient).map_err(|e| Error::Invalid(e.to_string()))
    }

    fn secret_path(&self, user: &User, name: &str) -> Result<PathBuf> {
        if !valid_name(name) {
            return Err(Error::BadName);
        }
        Ok(self.user_dir(&user.id).join("secrets").join(format!("{name}.age")))
    }

    pub fn list(&self, user: &User) -> Result<Vec<SecretInfo>> {
        let root = self.user_dir(&user.id).join("secrets");
        let mut out = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let entries = match fs::read_dir(&dir) {
                Ok(e) => e,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            for entry in entries {
                let entry = entry?;
                let path = entry.path();
                let meta = entry.metadata()?;
                if meta.is_dir() {
                    stack.push(path);
                } else if let Some(name) = path.strip_prefix(&root).ok().and_then(|p| p.to_str()).and_then(|p| p.strip_suffix(".age")) {
                    let updated = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                    out.push(SecretInfo { name: name.to_owned(), updated, bytes: meta.len() });
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// Room for one more secret at `path` (a new one counts against the quota).
    fn check_quota(&self, user: &User, path: &Path, bytes: usize) -> Result<()> {
        if bytes > MAX_SECRET_BYTES {
            return Err(Error::Invalid(format!("A secret is {} KiB at most.", MAX_SECRET_BYTES / 1024)));
        }
        if !path.exists() && self.list(user)?.len() >= MAX_SECRETS {
            return Err(Error::Invalid(format!("{MAX_SECRETS} secrets at most: delete one first.")));
        }
        Ok(())
    }

    /// Store a value, encrypted here to the user's key (it is never written in clear).
    pub fn put_plain(&self, user: &User, name: &str, value: &[u8]) -> Result<()> {
        let path = self.secret_path(user, name)?;
        self.check_quota(user, &path, value.len())?;
        let ct = age::encrypt(&Self::recipient(user)?, value).map_err(|e| Error::Invalid(e.to_string()))?;
        write_private(&path, &ct)?;
        self.log(user, &format!("put {name}"));
        Ok(())
    }

    /// Store a value the page encrypted itself (a binary age file).
    pub fn put_cipher(&self, user: &User, name: &str, ciphertext: &[u8]) -> Result<()> {
        let path = self.secret_path(user, name)?;
        self.check_quota(user, &path, ciphertext.len())?;
        if !ciphertext.starts_with(b"age-encryption.org/v1\n") {
            return Err(Error::Invalid("not an age file".into()));
        }
        write_private(&path, ciphertext)?;
        self.log(user, &format!("put {name} (encrypted by the page)"));
        Ok(())
    }

    /// The age file of a secret, as stored.
    pub fn get(&self, user: &User, name: &str) -> Result<Vec<u8>> {
        Ok(fs::read(self.secret_path(user, name)?)?)
    }

    /// A secret's value (mode "server"): logged, without the value.
    pub fn reveal(&self, user: &User, name: &str, by: &str) -> Result<Vec<u8>> {
        let ct = self.get(user, name)?;
        let value = age::decrypt(&self.identity(user)?, &ct).map_err(|e| Error::Invalid(e.to_string()))?;
        self.log(user, &format!("reveal {name} for {by}"));
        Ok(value)
    }

    pub fn delete(&self, user: &User, name: &str) -> Result<()> {
        fs::remove_file(self.secret_path(user, name)?)?;
        self.log(user, &format!("delete {name}"));
        Ok(())
    }

    /// The file key of an age file, from its header's stanzas (mode "server"):
    /// the page decrypts the payload itself.
    pub fn unwrap(&self, user: &User, stanzas: &[Stanza], what: &str) -> Result<[u8; 16]> {
        use age::Identity as _;
        let key = self.identity(user)?;
        let file_key = key
            .unwrap_stanzas(stanzas)
            .ok_or_else(|| Error::Invalid("no stanza for this user's key".into()))?
            .map_err(|e| Error::Invalid(e.to_string()))?;
        self.log(user, &format!("unwrap {what}"));
        Ok(*file_key.expose_secret())
    }

    /// Hand the private key to the user (mode "server" → "user"): we forget it.
    pub fn export_key(&self, user: &mut User) -> Result<String> {
        let _lock = self.lock_user(user);
        let key = self.identity(user)?;
        let text = key.to_string().expose_secret().to_owned();
        user.mode = Mode::User;
        self.save_user(user)?;
        fs::remove_file(self.user_dir(&user.id).join("identity.age"))?;
        self.log(user, "key handed to the user (mode user)");
        Ok(text)
    }

    /// Take the user's private key back (mode "user" → "server").
    pub fn import_key(&self, user: &mut User, key: &str) -> Result<()> {
        let _lock = self.lock_user(user);
        if user.mode != Mode::User {
            return Err(Error::WrongMode(user.mode));
        }
        let key = x25519::Identity::from_str(key.trim()).map_err(|e| Error::Invalid(e.to_string()))?;
        if key.to_public().to_string() != user.recipient {
            return Err(Error::Invalid("this is not this user's key".into()));
        }
        let wrapped = age::encrypt(&self.server.to_public(), key.to_string().expose_secret().as_bytes())
            .map_err(|e| Error::Invalid(e.to_string()))?;
        write_private(&self.user_dir(&user.id).join("identity.age"), &wrapped)?;
        user.mode = Mode::Server;
        self.save_user(user)?;
        self.log(user, "key given to the server (mode server)");
        Ok(())
    }

    /// Move to a key the user made (mode "server" → "user"): every secret is
    /// encrypted again to it, and we forget the old key.
    pub fn rotate_to(&self, user: &mut User, recipient: &str) -> Result<()> {
        let new = x25519::Recipient::from_str(recipient.trim()).map_err(|e| Error::Invalid(e.to_string()))?;
        let _lock = self.lock_user(user);
        let old = self.identity(user)?;
        for info in self.list(user)? {
            let path = self.secret_path(user, &info.name)?;
            let value = age::decrypt(&old, &fs::read(&path)?).map_err(|e| Error::Invalid(e.to_string()))?;
            write_private(&path, &age::encrypt(&new, &value).map_err(|e| Error::Invalid(e.to_string()))?)?;
        }
        user.recipient = new.to_string();
        user.mode = Mode::User;
        self.save_user(user)?;
        fs::remove_file(self.user_dir(&user.id).join("identity.age"))?;
        self.log(user, "moved to a key the user holds (mode user)");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use age::Recipient as _;
    use age_core::format::FileKey;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        (dir, store)
    }

    #[test]
    fn server_key_is_made_once_and_private() {
        let (dir, store) = store();
        let again = Store::open(dir.path()).unwrap();
        assert_eq!(store.server.to_public().to_string(), again.server.to_public().to_string());
        let mode = fs::metadata(dir.path().join("server-key.txt")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn users_and_tokens() {
        let (_dir, store) = store();
        let (user, token) = store.create_user().unwrap();
        assert_eq!(store.auth(&token).unwrap().id, user.id);
        assert!(store.auth(&format!("{}.nope", user.id)).is_none());
        assert!(store.auth("../../etc.passwd").is_none());
    }

    #[test]
    fn secrets_are_encrypted_at_rest_and_revealed() {
        let (dir, store) = store();
        let (user, _) = store.create_user().unwrap();
        store.put_plain(&user, "mail/perso", b"hunter2").unwrap();
        let raw = fs::read(dir.path().join("users").join(&user.id).join("secrets/mail/perso.age")).unwrap();
        assert!(raw.starts_with(b"age-encryption.org/v1\n"));
        assert!(!raw.windows(7).any(|w| w == b"hunter2"));
        assert_eq!(store.reveal(&user, "mail/perso", "test").unwrap(), b"hunter2");
        assert_eq!(store.list(&user).unwrap().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["mail/perso"]);
        assert!(matches!(store.put_plain(&user, "../x", b"x"), Err(Error::BadName)));
        assert!(matches!(store.put_plain(&user, "a/.b", b"x"), Err(Error::BadName)));
        store.delete(&user, "mail/perso").unwrap();
        assert!(matches!(store.reveal(&user, "mail/perso", "test"), Err(Error::NotFound)));
    }

    #[test]
    fn unwrap_gives_the_file_key_of_a_header() {
        let (_dir, store) = store();
        let (user, _) = store.create_user().unwrap();
        let file_key = FileKey::new(Box::new([7u8; 16]));
        let (stanzas, _) = x25519::Recipient::from_str(&user.recipient).unwrap().wrap_file_key(&file_key).unwrap();
        assert_eq!(store.unwrap(&user, &stanzas, "test").unwrap(), [7u8; 16]);
    }

    #[test]
    fn accounts_register_login_logout() {
        let (_dir, store) = store();
        let (mut user, first) = store.create_user().unwrap();
        assert!(store.register(&mut user, "Bad Name", "long enough pw").is_err());
        assert!(store.register(&mut user, "westy", "short").is_err());
        store.register(&mut user, "westy", "correct horse battery").unwrap();
        let (mut other, _) = store.create_user().unwrap();
        assert!(matches!(store.register(&mut other, "westy", "correct horse battery"), Err(Error::Invalid(_))));
        assert!(store.login("westy", "wrong password!").is_err());
        assert!(store.login("nobody", "correct horse battery").is_err());
        let (same, token) = store.login("westy", "correct horse battery").unwrap();
        assert_eq!(same.id, user.id);
        assert_eq!(store.auth(&token).unwrap().id, user.id);
        assert_eq!(store.auth(&first).unwrap().id, user.id);
        let mut u = store.auth(&token).unwrap();
        store.logout(&mut u, &token).unwrap();
        assert!(store.auth(&token).is_none());
        assert!(store.auth(&first).is_some());
        // Named, the first browser's token can be signed out too.
        let mut u = store.auth(&first).unwrap();
        store.logout(&mut u, &first).unwrap();
        assert!(store.auth(&first).is_none());
    }

    #[test]
    fn sign_ins_expire_and_a_new_password_signs_out_the_others() {
        let (dir, store) = store();
        let (mut user, anonymous) = store.create_user().unwrap();
        let (other, keep_anon) = store.create_user().unwrap();
        store.register(&mut user, "westy", "correct horse battery").unwrap();
        let (_, a) = store.login("westy", "correct horse battery").unwrap();
        let (_, b) = store.login("westy", "correct horse battery").unwrap();

        // Expired sign-ins are refused; an anonymous user's token never expires.
        let path = dir.path().join("users").join(&user.id).join("user.json");
        let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        for l in json["logins"].as_array_mut().unwrap() {
            l["expires"] = serde_json::json!(1);
        }
        fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        assert!(store.auth(&anonymous).is_none() && store.auth(&a).is_none() && store.auth(&b).is_none());
        assert_eq!(store.auth(&keep_anon).unwrap().id, other.id);

        let (mut me, a) = store.login("westy", "correct horse battery").unwrap();
        let (_, b) = store.login("westy", "correct horse battery").unwrap();
        assert!(store.change_password(&mut me, &a, "wrong password!", "a new long password").is_err());
        assert!(store.change_password(&mut me, &a, "correct horse battery", "short").is_err());
        store.change_password(&mut me, &a, "correct horse battery", "a new long password").unwrap();
        assert!(store.auth(&a).is_some(), "this browser stays signed in");
        assert!(store.auth(&b).is_none(), "the others are signed out");
        assert!(store.login("westy", "correct horse battery").is_err());
        assert!(store.login("westy", "a new long password").is_ok());
    }

    #[test]
    fn old_records_are_migrated() {
        let (dir, store) = store();
        let (mut user, first) = store.create_user().unwrap();
        store.register(&mut user, "westy", "correct horse battery").unwrap();
        // As written before sign-ins expired.
        let path = dir.path().join("users").join(&user.id).join("user.json");
        let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let secret = first.split_once('.').unwrap().1;
        json["token_hash"] = serde_json::json!(sha256_hex(secret.as_bytes()));
        json["tokens"] = serde_json::json!([sha256_hex(b"other")]);
        json.as_object_mut().unwrap().remove("logins");
        fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        let store = Store::open(dir.path()).unwrap();
        let u = store.auth(&first).unwrap();
        assert!(u.token_hash.is_empty() && u.tokens.is_empty() && u.logins.len() == 2);
        assert!(u.logins.iter().all(|l| l.expires > now()));
    }

    #[test]
    fn admins_impersonate_with_a_temporary_logged_token() {
        let (dir, store) = store();
        let (mut admin, _) = store.create_user().unwrap();
        store.register(&mut admin, "boss", "correct horse battery").unwrap();
        let (user, own) = store.create_user().unwrap();
        assert_eq!(store.users().unwrap().len(), 2);
        let (_, token) = store.impersonate(&admin, &user.id).unwrap();
        let (who, by) = store.auth_as(&token).unwrap();
        assert_eq!(who.id, user.id);
        assert_eq!(by.as_deref(), Some("boss"));
        assert_eq!(store.auth_as(&own).unwrap().1, None);
        let log = fs::read_to_string(dir.path().join("users").join(&user.id).join("access.log")).unwrap();
        assert!(log.contains("impersonated by admin boss"));
    }

    #[test]
    fn modules_are_kept_per_user() {
        let (_dir, store) = store();
        let (user, _) = store.create_user().unwrap();
        assert_eq!(store.modules(&user).unwrap(), serde_json::json!({}));
        let cfg = serde_json::json!({ "mail": { "enabled": true, "instances": [{ "id": "perso" }] } });
        store.set_modules(&user, &cfg).unwrap();
        assert_eq!(store.modules(&user).unwrap(), cfg);
        assert!(store.set_modules(&user, &serde_json::json!([1])).is_err());
        let p = serde_json::json!({ "personality": "baloo", "directives": [{ "id": "tu", "text": "Tutoie-moi." }] });
        store.set_profile(&user, &p).unwrap();
        assert_eq!(store.profile(&user).unwrap(), p);
        assert_eq!(store.modules(&user).unwrap(), cfg);
    }

    #[test]
    fn modes_export_import_rotate() {
        let (_dir, store) = store();
        let (mut user, _) = store.create_user().unwrap();
        store.put_plain(&user, "a", b"one").unwrap();

        // server -> user (export), user -> server (import)
        let key = store.export_key(&mut user).unwrap();
        assert!(matches!(store.reveal(&user, "a", "test"), Err(Error::WrongMode(Mode::User))));
        let held = x25519::Identity::from_str(&key).unwrap();
        assert_eq!(age::decrypt(&held, &store.get(&user, "a").unwrap()).unwrap(), b"one");
        assert!(store.import_key(&mut user, &x25519::Identity::generate().to_string().expose_secret().to_string()).is_err());
        store.import_key(&mut user, &key).unwrap();
        assert_eq!(store.reveal(&user, "a", "test").unwrap(), b"one");

        // server -> a new key made by the user
        let mine = x25519::Identity::generate();
        store.rotate_to(&mut user, &mine.to_public().to_string()).unwrap();
        assert_eq!(user.mode, Mode::User);
        assert_eq!(age::decrypt(&mine, &store.get(&user, "a").unwrap()).unwrap(), b"one");
    }
}
