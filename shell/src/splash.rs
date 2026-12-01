//! Boot splash: a card (logo, progress, steps) over the live boot log, which
//! fills the screen behind it, blurred; a button brings the log into focus.
//! Steps advance from JS (`step()`) and from markers in the
//! console log (unkernel boots the NixOS image straight into systemd).
//!
//! First, who is there (`who()`): continue as the user this browser knows,
//! sign in, create an account, or a guest; the page prepares (and boots) the
//! machine behind it meanwhile.
//!
//! Before the boot, a boot menu (`configure()`), like a boot loader's: a
//! short countdown, then the machine starts as configured; any key (or
//! {tr("Configure")}) stops it and shows the machine's knobs (CPUs, memory), its
//! disk (size, keep the changes or not, start over from the image) and who
//! holds the user's age key (the server, or the user: then it is unlocked
//! here, from text, a file or a passkey of this device).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use leptos::ev;
use leptos::mount::mount_to;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::ansi::Cleaner;
use crate::i18n::{tr, trf};
use crate::machine::{Knob, fmt_cpus, fmt_disk, fmt_memory, size_word};
use crate::{local_storage, now_ms};

struct Step {
    id: &'static str,
    label: &'static str,
    /// Substring of a (cleaned) console line that starts this step.
    marker: Option<fn(&str) -> bool>,
}

const STEPS: &[Step] = &[
    Step { id: "emulator", label: "Loading unkernel (Linux on WebAssembly)", marker: None },
    Step { id: "linux", label: "Booting Linux", marker: Some(|l| l.contains("Linux version")) },
    Step { id: "rootfs", label: "Mounting the NixOS image", marker: Some(|l| l.contains("erofs (device wda): mounted")) },
    Step { id: "systemd", label: "systemd · NixOS", marker: Some(|l| l.contains("Welcome to NixOS")) },
    Step { id: "services", label: "Starting services", marker: Some(|l| l.contains("Reached target System Initialization")) },
    Step { id: "network", label: "Network", marker: Some(|l| l.contains("Started Network Management")) },
    Step { id: "login", label: "Opening a session", marker: Some(|l| l.contains("Reached target Multi-User System")) },
];

/// Resuming a saved session: no boot, the log stays quiet.
const RESUME_STEPS: &[Step] = &[
    Step { id: "emulator", label: "Loading unkernel (Linux on WebAssembly)", marker: None },
    Step { id: "session", label: "Reading the saved session", marker: None },
    Step { id: "restore", label: "Resuming the machine", marker: None },
    Step { id: "reconnect", label: "Reconnecting", marker: None },
];

const LOG_MAX: usize = 200_000;
const STALL_MS: f64 = 90_000.0;
const PREF_KEY: &str = "nixontab.splash.clear";

pub(crate) const SNOWFLAKE: &str = r##"<svg viewBox="-50 -50 100 100" aria-hidden="true"><g stroke="#7ebae4" stroke-width="9" stroke-linecap="round" fill="none"><path id="arm" d="M0 -8 L0 -40 M0 -26 L-10 -36 M0 -26 L10 -36"/><use href="#arm" transform="rotate(60)" stroke="#5277c3"/><use href="#arm" transform="rotate(120)"/><use href="#arm" transform="rotate(180)" stroke="#5277c3"/><use href="#arm" transform="rotate(240)"/><use href="#arm" transform="rotate(300)" stroke="#5277c3"/></g></svg>"##;

#[derive(Clone, Copy)]
struct Model {
    /// The steps shown: a boot's, or a resume's.
    steps: RwSignal<&'static [Step]>,
    /// When the boot started (after the boot menu).
    t0: StoredValue<f64>,
    current: RwSignal<i32>,
    times: RwSignal<Vec<Option<f64>>>,
    now_text: RwSignal<String>,
    elapsed: RwSignal<f64>,
    clear: RwSignal<bool>,
    stalled: RwSignal<bool>,
    leaving: RwSignal<bool>,
    finished: RwSignal<bool>,
    log: RwSignal<String>,
    last_change: RwSignal<f64>,
    /// The boot menu while it is shown.
    menu: RwSignal<Option<Menu>>,
    /// The "who is there" screen while it is shown.
    who: RwSignal<Option<Who>>,
    /// Ends the boot menu (boot with its settings); set by `configure()`.
    on_boot: StoredValue<Option<Rc<dyn Fn()>>, LocalStorage>,
    /// What the Key section asks the page to do (an object of async functions).
    actions: StoredValue<Option<JsValue>, LocalStorage>,
}

/// The user's age key, as the page tells it (each action gives it again).
#[derive(Clone, Default, Deserialize)]
struct KeyState {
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
    /// The saved session can be decrypted with the current key.
    #[serde(default)]
    resumable: bool,
    /// A key just made: shown once.
    #[serde(default)]
    key: Option<String>,
}

#[derive(Clone, Deserialize)]
struct BootOptions {
    cpus: Knob,
    #[serde(rename = "memoryMiB")]
    memory_mib: Knob,
    /// Countdown before booting; 0 opens the settings at once.
    seconds: f64,
    /// The choice was remembered last time.
    #[serde(default)]
    remember: bool,
    /// What boots, e.g. "NixOS 26.05 · aarch64".
    #[serde(default)]
    label: String,
    /// A saved session to resume (what the entry says about it), if any:
    /// then the first entry, and the default.
    #[serde(default)]
    resume: Option<String>,
    /// The data disk's size, when it can be kept (None: it cannot).
    #[serde(rename = "diskGiB", default)]
    disk_gib: Option<Knob>,
    /// Keep the root's changes on the data disk (else: a throwaway copy).
    #[serde(default)]
    keep: bool,
    /// Why the changes cannot be kept here, if they cannot.
    #[serde(rename = "keepBlocked", default)]
    keep_blocked: Option<String>,
    /// The user's key.
    #[serde(default)]
    vault: KeyState,
    /// The interface after the boot: "user" (the Bureau) or "code" (the workbench).
    #[serde(default)]
    ui: String,
}

#[derive(Serialize)]
struct BootChoice {
    cpus: f64,
    #[serde(rename = "memoryMiB")]
    memory_mib: f64,
    #[serde(rename = "diskGiB")]
    disk_gib: Option<f64>,
    keep: bool,
    /// Erase the kept changes before this boot (never remembered).
    reset: bool,
    /// Resume the saved session instead of booting.
    resume: bool,
    ui: String,
    remember: bool,
}

#[derive(Clone)]
struct Menu {
    opts: BootOptions,
    cpus: RwSignal<f64>,
    memory_mib: RwSignal<f64>,
    disk_gib: Option<RwSignal<f64>>,
    keep: RwSignal<bool>,
    reset: RwSignal<bool>,
    remember: RwSignal<bool>,
    editing: RwSignal<bool>,
    /// The entry chosen: 0 resumes the saved session when there is one.
    entry: RwSignal<usize>,
    /// The countdown stopped (an entry was chosen with the arrows).
    paused: RwSignal<bool>,
    /// Seconds left on the countdown.
    left: RwSignal<f64>,
    key: RwSignal<KeyState>,
    /// A key just made, until the user dismisses it.
    key_shown: RwSignal<Option<String>>,
    key_msg: RwSignal<String>,
    key_busy: RwSignal<bool>,
    unlock_text: RwSignal<String>,
    ui: RwSignal<String>,
}

impl Menu {
    /// The saved session's entry is chosen.
    fn resuming(&self) -> bool {
        self.opts.resume.is_some() && self.entry.get_untracked() == 0
    }

    /// The saved session can resume now (its key is here).
    fn can_resume(&self) -> bool {
        self.key.with_untracked(|k| k.resumable && !k.locked)
    }

    /// Open the settings: they are the boot's (a session resumes as it was).
    fn configure(&self) {
        if self.opts.resume.is_some() {
            self.entry.set(1);
        }
        self.editing.set(true);
    }
}

impl Model {
    fn secs(&self) -> f64 {
        (now_ms() - self.t0.get_value()) / 1000.0
    }

    fn step(&self, id: &str) {
        let steps = self.steps.get_untracked();
        let Some(i) = steps.iter().position(|s| s.id == id) else { return };
        let i = i as i32;
        let current = self.current.get_untracked();
        if i <= current {
            return;
        }
        let t = self.secs();
        self.times.update(|times| {
            for k in current.max(0)..i {
                times[k as usize].get_or_insert(t);
            }
        });
        self.current.set(i);
        self.last_change.set(now_ms());
        self.now_text.set(format!("{}…", tr(steps[i as usize].label)));
    }

    fn set_clear(&self, on: bool) {
        self.clear.set(on);
    }
}

/// The splash, mounted on `<body>`. Driven from JS.
#[wasm_bindgen]
pub struct Splash {
    model: Model,
    cleaner: Rc<RefCell<Cleaner>>,
    line: Rc<RefCell<String>>,
    handle: Rc<RefCell<Option<leptos::mount::UnmountHandle<leptos::tachys::view::any_view::AnyViewState>>>>,
    ticker: Rc<RefCell<Option<IntervalHandle>>>,
}

#[wasm_bindgen]
impl Splash {
    #[wasm_bindgen(constructor)]
    pub fn new(parent: web_sys::HtmlElement) -> Splash {
        let model = Model {
            t0: StoredValue::new(now_ms()),
            current: RwSignal::new(-1),
            steps: RwSignal::new(STEPS),
            times: RwSignal::new(vec![None; STEPS.len()]),
            now_text: RwSignal::new(tr("Starting…").into()),
            elapsed: RwSignal::new(0.0),
            clear: RwSignal::new(local_storage().and_then(|s| s.get_item(PREF_KEY).ok().flatten()).as_deref() == Some("1")),
            stalled: RwSignal::new(false),
            leaving: RwSignal::new(false),
            finished: RwSignal::new(false),
            log: RwSignal::new(String::new()),
            last_change: RwSignal::new(now_ms()),
            menu: RwSignal::new(None),
            who: RwSignal::new(None),
            on_boot: StoredValue::new_local(None),
            actions: StoredValue::new_local(None),
        };
        let handle = mount_to(parent, move || view_splash(model).into_any());
        let ticker = set_interval_with_handle(
            move || {
                model.elapsed.set(model.secs());
                if !model.finished.get_untracked() && model.menu.with_untracked(Option::is_none) && model.who.with_untracked(Option::is_none) && now_ms() - model.last_change.get_untracked() > STALL_MS {
                    model.stalled.set(true);
                    model.set_clear(true);
                }
            },
            Duration::from_millis(500),
        )
        .ok();
        Splash {
            model,
            cleaner: Rc::default(),
            line: Rc::default(),
            handle: Rc::new(RefCell::new(Some(handle))),
            ticker: Rc::new(RefCell::new(ticker)),
        }
    }

    /// Show the boot menu (see `BootOptions`). Resolves to
    /// `{ cpus, memoryMiB, remember }` when the countdown ends, or when the
    /// user boots (Enter, or the button).
    pub fn configure(&self, opts: JsValue, actions: JsValue) -> Result<js_sys::Promise, JsValue> {
        let opts: BootOptions = serde_wasm_bindgen::from_value(opts)?;
        let model = self.model;
        model.actions.set_value(Some(actions));
        // A saved session whose key is locked: no countdown, it waits for the key.
        let waits_for_key = opts.resume.is_some() && opts.vault.locked;
        let menu = Menu {
            cpus: RwSignal::new(opts.cpus.value),
            memory_mib: RwSignal::new(opts.memory_mib.value),
            disk_gib: opts.disk_gib.as_ref().map(|k| RwSignal::new(k.value)),
            keep: RwSignal::new(opts.keep && opts.keep_blocked.is_none()),
            reset: RwSignal::new(false),
            remember: RwSignal::new(opts.remember),
            editing: RwSignal::new(opts.seconds <= 0.0),
            entry: RwSignal::new(0),
            paused: RwSignal::new(waits_for_key),
            left: RwSignal::new(opts.seconds),
            key: RwSignal::new(opts.vault.clone()),
            key_shown: RwSignal::new(None),
            key_msg: RwSignal::new(String::new()),
            key_busy: RwSignal::new(false),
            unlock_text: RwSignal::new(String::new()),
            ui: RwSignal::new(if opts.ui == "code" { "code".into() } else { "user".into() }),
            opts,
        };
        let resolver: Rc<RefCell<Option<js_sys::Function>>> = Rc::default();
        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            *resolver.borrow_mut() = Some(resolve);
        });

        // The countdown, and the keys: Enter boots, any other key stops the
        // countdown and opens the settings (a boot loader's "press any key").
        let deadline = now_ms() + menu.opts.seconds * 1000.0;
        let cleanup: Rc<RefCell<Vec<Box<dyn FnOnce()>>>> = Rc::default();
        let finish: Rc<dyn Fn()> = {
            let (menu, cleanup) = (menu.clone(), cleanup.clone());
            Rc::new(move || {
                if menu.resuming() && !menu.can_resume() {
                    menu.key_msg.set(tr("Unlock your key to resume, or choose a fresh boot.").into());
                    return;
                }
                let Some(resolve) = resolver.borrow_mut().take() else { return };
                for f in cleanup.borrow_mut().drain(..) {
                    f();
                }
                let choice = BootChoice {
                    cpus: menu.cpus.get_untracked(),
                    memory_mib: menu.memory_mib.get_untracked(),
                    disk_gib: menu.disk_gib.map(|d| d.get_untracked()),
                    keep: menu.keep.get_untracked(),
                    reset: menu.keep.get_untracked() && menu.reset.get_untracked(),
                    resume: menu.resuming(),
                    ui: menu.ui.get_untracked(),
                    remember: menu.remember.get_untracked(),
                };
                model.menu.set(None);
                model.on_boot.set_value(None);
                model.t0.set_value(now_ms());
                model.elapsed.set(0.0);
                model.last_change.set(now_ms());
                let _ = resolve.call1(&JsValue::NULL, &serde_wasm_bindgen::to_value(&choice).unwrap_or_default());
            })
        };
        let tick = {
            let (menu, finish) = (menu.clone(), finish.clone());
            set_interval_with_handle(
                move || {
                    if menu.editing.get_untracked() || menu.paused.get_untracked() {
                        return;
                    }
                    let left = ((deadline - now_ms()) / 1000.0).max(0.0);
                    menu.left.set(left);
                    if left <= 0.0 {
                        finish();
                    }
                },
                Duration::from_millis(50),
            )
            .ok()
        };
        let keys = {
            let (menu, finish) = (menu.clone(), finish.clone());
            window_event_listener(ev::keydown, move |e| {
                let key = e.key();
                // Typing in a field (the key to unlock) is not "any key".
                let in_field = e.target().is_some_and(|t| t.dyn_ref::<web_sys::HtmlInputElement>().is_some() || t.dyn_ref::<web_sys::HtmlTextAreaElement>().is_some());
                if in_field && key != "Enter" {
                    return;
                }
                if key == "Enter" {
                    e.prevent_default();
                    finish();
                } else if matches!(key.as_str(), "ArrowUp" | "ArrowDown") && menu.opts.resume.is_some() && !menu.editing.get_untracked() {
                    // Choose an entry, as in a boot loader; the countdown stops.
                    e.prevent_default();
                    menu.paused.set(true);
                    menu.entry.set(if key == "ArrowUp" { 0 } else { 1 });
                } else if !menu.editing.get_untracked() && !matches!(key.as_str(), "Shift" | "Control" | "Alt" | "Meta") {
                    e.prevent_default();
                    menu.configure();
                }
            })
        };
        cleanup.borrow_mut().push(Box::new(move || {
            if let Some(t) = tick {
                t.clear();
            }
            keys.remove();
        }));
        model.on_boot.set_value(Some(finish));
        model.menu.set(Some(menu));
        Ok(promise)
    }

    pub fn step(&self, id: &str) {
        self.model.step(id);
    }

    /// Who is there (see `WhoOptions`). Resolves to `"continue"` or
    /// `"settings"` (open the boot menu) or `"fresh"` (boot instead of resuming); `actions` has `login(u, p)`,
    /// `register(u, p)` and `guest()` (the page reloads after a sign-in or
    /// a new guest; register keeps this user, so it resolves "continue").
    pub fn who(&self, opts: JsValue, actions: JsValue) -> Result<js_sys::Promise, JsValue> {
        let opts: WhoOptions = serde_wasm_bindgen::from_value(opts)?;
        let model = self.model;
        let resolver: Rc<RefCell<Option<js_sys::Function>>> = Rc::default();
        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            *resolver.borrow_mut() = Some(resolve);
        });
        let keys: Rc<RefCell<Option<WindowListenerHandle>>> = Rc::default();
        let done: Rc<dyn Fn(&str)> = {
            let keys = keys.clone();
            Rc::new(move |next: &str| {
                let Some(resolve) = resolver.borrow_mut().take() else { return };
                if let Some(k) = keys.borrow_mut().take() {
                    k.remove();
                }
                model.who.set(None);
                let _ = resolve.call1(&JsValue::NULL, &JsValue::from_str(next));
            })
        };
        let who = Who {
            // A guest too gets a card to continue (Enter); signing in opens the form.
            form: RwSignal::new(false),
            username: RwSignal::new(String::new()),
            password: RwSignal::new(String::new()),
            msg: RwSignal::new(String::new()),
            busy: RwSignal::new(false),
            actions: StoredValue::new_local(actions),
            done: StoredValue::new_local(done.clone()),
            opts,
        };
        // Enter continues as the known user (when the form is not open).
        *keys.borrow_mut() = Some({
            let who = who.clone();
            window_event_listener(ev::keydown, move |e| {
                if e.key() == "Enter" && !who.form.get_untracked() && !who.busy.get_untracked() {
                    e.prevent_default();
                    done("continue");
                }
            })
        });
        model.who.set(Some(who));
        Ok(promise)
    }

    /// The machine (prepared behind the "who" screen) is up.
    pub fn ready_behind(&self) {
        self.model.now_text.set(tr("Your machine is ready").into());
    }

    /// Show a resume's steps instead of a boot's (before the first step).
    pub fn resuming(&self) {
        let steps = RESUME_STEPS;
        self.model.steps.set(steps);
        self.model.times.set(vec![None; steps.len()]);
        self.model.current.set(-1);
    }

    /// Raw console bytes: shown in the background log, scanned for steps.
    pub fn log(&self, bytes: &[u8]) {
        let text = self.cleaner.borrow_mut().push(bytes);
        if text.is_empty() {
            return;
        }
        // Step markers: match on whole lines, only the steps ahead, in order.
        let mut line = self.line.borrow_mut();
        for c in text.chars() {
            if c == '\n' {
                self.scan(&line);
                line.clear();
            } else if line.len() < 400 {
                line.push(c);
            }
        }
        self.scan(&line);
        drop(line);
        self.model.log.update(|log| {
            log.push_str(&text);
            if log.len() > LOG_MAX {
                let cut = log.len() - LOG_MAX;
                let cut = (cut..log.len()).find(|&i| log.is_char_boundary(i)).unwrap_or(cut);
                log.drain(..cut);
            }
        });
    }

    fn scan(&self, line: &str) {
        let current = self.model.current.get_untracked();
        for step in self.model.steps.get_untracked().iter().skip((current + 1).max(0) as usize) {
            if step.marker.is_some_and(|m| m(line)) {
                self.model.step(step.id);
                break;
            }
        }
    }

    pub fn done(&self) {
        let model = self.model;
        if model.finished.get_untracked() {
            return;
        }
        model.finished.set(true);
        if let Some(t) = self.ticker.borrow_mut().take() {
            t.clear();
        }
        let t = model.secs();
        model.times.update(|times| times.iter_mut().for_each(|x| { x.get_or_insert(t); }));
        model.current.set(model.steps.get_untracked().len() as i32);
        model.now_text.set(trf("Ready in {0}s", &[&format!("{t:.1}")]));
        let handle = self.handle.clone();
        set_timeout(move || model.leaving.set(true), Duration::from_millis(600));
        set_timeout(move || { handle.borrow_mut().take(); }, Duration::from_millis(1400));
    }

    pub fn fail(&self, message: &str) {
        self.model.stalled.set(true);
        self.model.now_text.set(message.to_owned());
        self.model.set_clear(true);
    }
}

/// What the page knows of the user when the splash asks who is there.
#[derive(Clone, Deserialize)]
struct WhoOptions {
    /// The named user this browser is signed in as (None: a guest).
    #[serde(default)]
    username: Option<String>,
    /// The machine that starts: shown in one line ("Machine: normal · kept").
    #[serde(default)]
    machine: Option<WhoMachine>,
}

/// The machine's choice as the startup screen tells it.
#[derive(Clone, Deserialize)]
struct WhoMachine {
    /// Bounds and the chosen values (`value`).
    cpus: Knob,
    #[serde(rename = "memoryMiB")]
    memory_mib: Knob,
    /// The changes are kept (else a throwaway session).
    keep: bool,
    /// A saved session resumes (then "Fresh start" boots instead).
    #[serde(default)]
    resume: bool,
}

#[derive(Clone)]
struct Who {
    opts: WhoOptions,
    /// The sign-in form is open.
    form: RwSignal<bool>,
    username: RwSignal<String>,
    password: RwSignal<String>,
    msg: RwSignal<String>,
    busy: RwSignal<bool>,
    actions: StoredValue<JsValue, LocalStorage>,
    done: StoredValue<Rc<dyn Fn(&str)>, LocalStorage>,
}

impl Who {
    fn finish(&self, next: &str) {
        self.done.with_value(|f| f(next));
    }

    /// Run one of the page's actions; "continue" once it resolves (if `then`).
    fn act(&self, name: &'static str, args: Vec<String>, then: bool) {
        let who = self.clone();
        who.busy.set(true);
        who.msg.set(String::new());
        leptos::task::spawn_local(async move {
            let result = async {
                let actions = who.actions.with_value(|a| a.clone());
                let f: js_sys::Function = js_sys::Reflect::get(&actions, &name.into()).map_err(err_text)?.dyn_into().map_err(|_| format!("no action {name}"))?;
                let a: Vec<JsValue> = args.iter().map(|s| JsValue::from_str(s)).collect();
                let r = match a.as_slice() {
                    [] => f.call0(&actions),
                    [x] => f.call1(&actions, x),
                    [x, y, ..] => f.call2(&actions, x, y),
                }
                .map_err(err_text)?;
                if let Ok(p) = r.dyn_into::<js_sys::Promise>() {
                    wasm_bindgen_futures::JsFuture::from(p).await.map_err(err_text)?;
                }
                Ok::<(), String>(())
            }
            .await;
            who.busy.set(false);
            match result {
                Ok(()) if then => who.finish("continue"),
                Ok(()) => {}
                Err(e) => who.msg.set(e),
            }
        });
    }
}

fn view_who(m: Model, who: Who) -> impl IntoView {
    let known = who.opts.username.clone();
    let named = known.is_some();
    let form = who.form;
    let (user, pass, msg, busy) = (who.username, who.password, who.msg, who.busy);
    let cont = { let who = who.clone(); move |_| who.finish("continue") };
    let settings = { let who = who.clone(); move |_| who.finish("settings") };
    let fresh = { let who = who.clone(); move |_| who.finish("fresh") };
    let resume = who.opts.machine.as_ref().is_some_and(|x| x.resume);
    let machine_line = who.opts.machine.as_ref().map(|x| {
        let kept = if x.keep { tr("kept") } else { tr("throwaway") };
        format!("{} · {kept}", size_word(x.cpus.value, x.memory_mib.value, &x.cpus, &x.memory_mib))
    }).unwrap_or_default();
    let sign_in = { let who = who.clone(); move || who.act("login", vec![user.get_untracked(), pass.get_untracked()], false) };
    let register = { let who = who.clone(); move |_| who.act("register", vec![user.get_untracked(), pass.get_untracked()], true) };
    let guest = {
        let who = who.clone();
        let named = known.is_some();
        // A guest already: go on; a named user: a new guest (sign out, reload).
        move |_| if named { who.act("guest", vec![], false) } else { who.finish("continue") }
    };
    let known_card = {
        let cont = cont.clone();
        let label = match &known { Some(name) => trf("Continue as {0}", &[name]), None => tr("Continue as a guest").to_string() };
        view! {
            <button type="button" class="entry selected who-me" on:click=cont>
                <span class="os">{label}</span>
                <kbd>"Enter"</kbd>
            </button>
        }
    };
    view! {
        <div class="menu who">
            <h2>{match &known { Some(_) => tr("Welcome back"), None => tr("Who are you?") }}</h2>
            <div class="entries">{known_card}</div>
            <Show when=move || form.get() fallback=move || view! {
                <div class="actions">
                    <button type="button" on:click=move |_| form.set(true)>{if known.is_some() { tr("Another account") } else { tr("Sign in or create an account") }}</button>
                    <span class="left"></span>
                </div>
            }>
                <form class="who-form" on:submit={
                    let sign_in = sign_in.clone();
                    move |e: ev::SubmitEvent| { e.prevent_default(); sign_in() }
                }>
                    <input type="text" autocomplete="username" placeholder=tr("Username") prop:value=move || user.get()
                        on:input=move |e| user.set(event_target_value(&e)) />
                    <input type="password" autocomplete="current-password" placeholder=tr("Password") prop:value=move || pass.get()
                        on:input=move |e| pass.set(event_target_value(&e)) />
                    <div class="actions">
                        <button type="submit" class="primary" disabled=move || busy.get()>{tr("Sign in")}</button>
                        <button type="button" disabled=move || busy.get() on:click=register.clone()>{tr("Create the account")}</button>
                    </div>
                </form>
            </Show>
            <Show when=move || !msg.get().is_empty()><p class="key-msg">{move || msg.get()}</p></Show>
            {named.then(|| view! {
                <div class="actions">
                    <button type="button" on:click=guest>{tr("Continue as a guest")}</button>
                </div>
            })}
            <p class="machine-line">
                <span>{tr("Machine:")}" "<b>{machine_line}</b></span>
                <button type="button" class="link" on:click=settings title=tr("CPUs, memory, disk, what is kept, your key")>{tr("Change")}</button>
            </p>
            <p class="behind"><span class="spinner-dot"></span>{move || m.now_text.get()}</p>
            {resume.then(|| view! {
                <p class="recover">{tr("Something wrong?")}" "
                    <button type="button" class="link" on:click=fresh
                        title=tr("Boot the machine instead of resuming the saved session; your files stay")>{tr("Fresh start")}</button>
                </p>
            })}
        </div>
    }
}

fn view_menu(m: Model, menu: Menu) -> impl IntoView {
    let boot = move |_| m.on_boot.with_value(|f| if let Some(f) = f { f() });
    let configure = {
        let menu = menu.clone();
        move |_| menu.configure()
    };
    let choose = {
        let menu = menu.clone();
        move |i: usize| {
            let menu = menu.clone();
            move |_| {
                menu.paused.set(true);
                menu.entry.set(i);
            }
        }
    };
    let entry = menu.entry;
    let has_resume = menu.opts.resume.is_some();
    let boot_index = usize::from(has_resume);
    let resume_entry = menu.opts.resume.clone().map(|detail| {
        let choose = choose.clone();
        let key = menu.key;
        view! {
            <button type="button" class="entry" class:selected=move || entry.get() == 0 on:click=choose(0)
                class:locked=move || key.with(|k| k.locked || !k.resumable)>
                <span class="os">{tr("Resume my session")}</span>
                <b class="machine">{move || key.with(|k| {
                    if !k.resumable { tr("saved with another key: cannot resume").to_string() }
                    else if k.locked { trf("{0} · locked: your key", &[&detail]) }
                    else { detail.clone() }
                })}</b>
            </button>
        }
    });
    let defaults = {
        let menu = menu.clone();
        move |_| {
            menu.cpus.set(menu.opts.cpus.default);
            menu.memory_mib.set(menu.opts.memory_mib.default);
            if let (Some(d), Some(k)) = (menu.disk_gib, &menu.opts.disk_gib) {
                d.set(k.default);
            }
            menu.keep.set(menu.opts.keep_blocked.is_none());
            menu.reset.set(false);
        }
    };
    let summary = {
        let menu = menu.clone();
        move || {
            let disk = match (menu.keep.get(), menu.disk_gib) {
                (true, Some(d)) if menu.reset.get() => trf("{0} disk, erased", &[&fmt_disk(d.get())]),
                (true, Some(d)) => trf("{0} disk", &[&fmt_disk(d.get())]),
                _ => tr("throwaway disk").into(),
            };
            format!("{} · {} · {disk}", fmt_cpus(menu.cpus.get()), fmt_memory(menu.memory_mib.get()))
        }
    };
    let seconds = menu.opts.seconds.max(0.001);
    let countdown = {
        let menu = menu.clone();
        move || format!("width: {:.2}%", menu.left.get() / seconds * 100.0)
    };
    let left = {
        let menu = menu.clone();
        move || trf(if menu.opts.resume.is_some() && menu.entry.get() == 0 { "Resuming in {0}s" } else { "Booting in {0}s" }, &[&format!("{:.0}", menu.left.get().ceil())])
    };
    let knob = move |name: &'static str, k: Knob, value: RwSignal<f64>, fmt: fn(f64) -> String, off: Signal<bool>| {
        let fixed = move || k.min >= k.max || off.get();
        view! {
            <label class="knob" class:fixed=fixed>
                <span class="name">{name}</span>
                <input type="range" min=k.min max=k.max step=k.step disabled=fixed
                    prop:value=move || value.get().to_string()
                    on:input=move |e| { if let Ok(v) = event_target_value(&e).parse() { value.set(v) } }/>
                <output>{move || fmt(value.get())}</output>
                <small>{k.note.clone()}</small>
            </label>
        }
        .into_any()
    };
    let settings = {
        let menu = menu.clone();
        move || {
            view! {
                <div class="settings">
                    <h2>{tr("Interface")}</h2>
                    {view_interface(menu.ui)}
                    <h2>{tr("Machine")}</h2>
                    {knob("CPUs", menu.opts.cpus.clone(), menu.cpus, fmt_cpus, Signal::from(false))}
                    {knob("Memory", menu.opts.memory_mib.clone(), menu.memory_mib, fmt_memory, Signal::from(false))}
                    <h2>{tr("Disk")}</h2>
                    {view_disk(menu.clone(), knob)}
                    <h2>{tr("Key")}</h2>
                    {view_key(m, menu.clone())}
                    <label class="remember">
                        <input type="checkbox" prop:checked=move || menu.remember.get()
                            on:change=move |e| menu.remember.set(event_target_checked(&e))/>
                        {tr(" Remember for the next boots")}
                    </label>
                </div>
            }
        }
    };
    let editing = menu.editing;
    view! {
        <div class="menu" class:editing=move || editing.get()>
            <div class="entries" role="listbox" aria-label=tr("Boot entries")>
                {resume_entry}
                <button type="button" class="entry" class:selected=move || entry.get() == boot_index on:click=choose(boot_index)>
                    <span class="os">{if has_resume { trf("Fresh boot · {0}", &[&menu.opts.label]) } else { menu.opts.label.clone() }}</span>
                    <b class="machine">{summary}</b>
                </button>
            </div>
            {view_unlock(m, menu.clone())}
            <Show when=move || editing.get() fallback=move || view! {
                <div class="countdown"><i style=countdown.clone()></i></div>
            }>
                {settings.clone()}
            </Show>
            <div class="actions">
                <Show when=move || !editing.get() fallback=move || view! {
                    <span class="hint-keys">{tr("Enter to boot")}</span>
                }>
                    <span class="left">{
                        let left = left.clone();
                        let paused = menu.paused;
                        move || if paused.get() { if has_resume { tr("↑↓ to choose").to_string() } else { String::new() } } else { left() }
                    }</span>
                </Show>
                <Show when=move || !editing.get()>
                    <button type="button" class="ghost" on:click=configure.clone()>{tr("Configure")}<kbd>{tr("any key")}</kbd></button>
                </Show>
                <Show when=move || editing.get()>
                    <button type="button" class="ghost" on:click=defaults.clone()>{tr("Defaults")}</button>
                </Show>
                <button type="button" class="primary" on:click=boot>
                    {move || if has_resume && entry.get() == 0 { tr("Resume") } else { tr("Boot") }}<kbd>"⏎"</kbd>
                </button>
            </div>
        </div>
    }
}

/// The interface after the boot: the Bureau (user) or the workbench (code).
fn view_interface(ui: RwSignal<String>) -> impl IntoView {
    view! {
        <div class="mode" role="radiogroup" aria-label=tr("Interface")>
            <button type="button" role="radio" class:on=move || ui.get() == "user"
                aria-checked=move || (ui.get() == "user").to_string() on:click=move |_| ui.set("user".into())>
                <b>{tr("User")}</b><span>{tr("your spaces, modules and assistant")}</span>
            </button>
            <button type="button" role="radio" class:on=move || ui.get() == "code"
                aria-checked=move || (ui.get() == "code").to_string() on:click=move |_| ui.set("code".into())>
                <b>{tr("Code")}</b><span>{tr("terminals, files, editor (VS Code)")}</span>
            </button>
        </div>
    }
}

fn err_text(v: JsValue) -> String {
    let msg = js_sys::Reflect::get(&v, &"message".into()).ok().and_then(|m| m.as_string()).or_else(|| v.as_string());
    msg.map(|m| crate::i18n::tr_msg(&m)).unwrap_or_else(|| tr("failed").into())
}

/// Run one of the page's key actions; its answer is the key's new state.
fn key_action(m: Model, menu: Menu, name: &'static str, arg: JsValue) {
    menu.key_busy.set(true);
    menu.key_msg.set(String::new());
    leptos::task::spawn_local(async move {
        let result = async {
            let actions = m.actions.with_value(|a| a.clone()).ok_or("no key actions")?;
            let f: js_sys::Function = js_sys::Reflect::get(&actions, &name.into())
                .map_err(err_text)?
                .dyn_into()
                .map_err(|_| format!("no key action {name}"))?;
            let p: js_sys::Promise = f.call1(&actions, &arg).map_err(err_text)?.dyn_into().map_err(|_| "not a promise".to_string())?;
            let v = wasm_bindgen_futures::JsFuture::from(p).await.map_err(err_text)?;
            serde_wasm_bindgen::from_value::<KeyState>(v).map_err(|e| e.to_string())
        }
        .await;
        menu.key_busy.set(false);
        match result {
            Ok(state) => {
                if let Some(k) = state.key.clone() {
                    menu.key_shown.set(Some(k));
                }
                if !state.locked {
                    menu.unlock_text.set(String::new());
                }
                menu.key.set(state);
            }
            Err(e) => menu.key_msg.set(e),
        }
    });
}

/// The bar shown while the user's key is needed and not here.
fn view_unlock(m: Model, menu: Menu) -> impl IntoView {
    let key = menu.key;
    let text = menu.unlock_text;
    let busy = menu.key_busy;
    let msg = menu.key_msg;
    let unlock = {
        let menu = menu.clone();
        move || key_action(m, menu.clone(), "unlock", JsValue::from_str(&text.get_untracked()))
    };
    let on_key = {
        let unlock = unlock.clone();
        move |e: web_sys::KeyboardEvent| {
            if e.key() == "Enter" {
                e.prevent_default();
                e.stop_propagation();
                unlock();
            }
        }
    };
    let passkey = {
        let menu = menu.clone();
        move |_| key_action(m, menu.clone(), "unlockPasskey", JsValue::UNDEFINED)
    };
    let file = {
        let menu = menu.clone();
        move |_| key_action(m, menu.clone(), "unlockFile", JsValue::UNDEFINED)
    };
    view! {
        <Show when=move || key.with(|k| k.locked)>
            <div class="unlock">
                <span class="what">{tr("Your key")}</span>
                <input type="password" autocomplete="off" spellcheck="false" placeholder="AGE-SECRET-KEY-1…"
                    prop:value=move || text.get() on:input=move |e| text.set(event_target_value(&e)) on:keydown=on_key.clone()/>
                <button type="button" class="primary" disabled=move || busy.get() on:click={ let unlock = unlock.clone(); move |_| unlock() }>{tr("Unlock")}</button>
                <button type="button" class="ghost" disabled=move || busy.get() on:click=file.clone()>{tr("File…")}</button>
                <button type="button" class="ghost" hidden=move || key.with(|k| !k.kept)
                    disabled=move || busy.get() on:click=passkey.clone()>{tr("Passkey")}</button>
            </div>
        </Show>
        <Show when=move || !msg.get().is_empty()>
            <p class="note">{move || msg.get()}</p>
        </Show>
    }
}

/// Who holds the user's age key: the server (default) or the user.
fn view_key(m: Model, menu: Menu) -> impl IntoView {
    let key = menu.key;
    let busy = menu.key_busy;
    let shown = menu.key_shown;
    let to_server = {
        let menu = menu.clone();
        move |_| if key.with_untracked(|k| k.mode == "user") { key_action(m, menu.clone(), "toServer", JsValue::UNDEFINED) }
    };
    let to_user = {
        let menu = menu.clone();
        move |_| if key.with_untracked(|k| k.mode == "server") { key_action(m, menu.clone(), "newKey", JsValue::UNDEFINED) }
    };
    let keep = {
        let menu = menu.clone();
        move |e| key_action(m, menu.clone(), "keep", JsValue::from_bool(event_target_checked(&e)))
    };
    view! {
        <div class="mode" role="radiogroup" aria-label=tr("Who holds my key")>
            <button type="button" role="radio" class:on=move || key.with(|k| k.mode == "server")
                aria-checked=move || key.with(|k| k.mode == "server").to_string()
                disabled=move || busy.get() || key.with(|k| k.mode == "user" && k.locked) on:click=to_server>
                <b>{tr("Held by the server")}</b><span>{tr("encrypted with its key; sessions on the server can use my secrets")}</span>
            </button>
            <button type="button" role="radio" class:on=move || key.with(|k| k.mode == "user")
                aria-checked=move || key.with(|k| k.mode == "user").to_string()
                disabled=move || busy.get() on:click=to_user>
                <b>{tr("Held by me")}</b><span>{tr("only I can read my secrets; I give it on a new device")}</span>
            </button>
        </div>
        <Show when=move || shown.get().is_some()>
            <div class="keybox">
                <p>{tr("Your new key. Save it now: it is not shown again, and nobody can recover it.")}</p>
                <textarea readonly rows="2" spellcheck="false">{move || shown.get().unwrap_or_default()}</textarea>
                <div class="row">
                    <a class="button" download="nixontab-age-key.txt"
                        href=move || format!("data:text/plain;charset=utf-8,{}%0A", shown.get().unwrap_or_default())>{tr("Download")}</a>
                    <button type="button" class="ghost" on:click=move |_| shown.set(None)>{tr("I saved it")}</button>
                </div>
            </div>
        </Show>
        <Show when=move || key.with(|k| k.mode == "user")>
            <label class="remember" class:fixed=move || key.with(|k| !k.passkeys || k.locked)>
                <input type="checkbox" prop:checked=move || key.with(|k| k.kept)
                    disabled=move || busy.get() || key.with(|k| !k.passkeys || k.locked) on:change=keep.clone()/>
                {tr(" Keep my key on this device (passkey)")}
            </label>
        </Show>
    }
}

/// The disk part of the settings: keep the changes or not, its size, start over.
fn view_disk(menu: Menu, knob: impl Fn(&'static str, Knob, RwSignal<f64>, fn(f64) -> String, Signal<bool>) -> AnyView) -> impl IntoView {
    let keep = menu.keep;
    let reset = menu.reset;
    let blocked = menu.opts.keep_blocked.clone();
    let can_keep = blocked.is_none();
    let size = match (menu.opts.disk_gib.clone(), menu.disk_gib) {
        (Some(k), Some(v)) => Some(knob("Size", k, v, fmt_disk, Signal::derive(move || !keep.get()))),
        _ => None,
    };
    view! {
        <div class="mode" role="radiogroup" aria-label=tr("Changes to the system")>
            <button type="button" role="radio" aria-checked=move || keep.get().to_string() class:on=move || keep.get()
                disabled=!can_keep on:click=move |_| keep.set(true)>
                <b>{tr("Keep my changes")}</b><span>{tr("saved in this browser (OPFS)")}</span>
            </button>
            <button type="button" role="radio" aria-checked=move || (!keep.get()).to_string() class:on=move || !keep.get()
                on:click=move |_| { keep.set(false); reset.set(false) }>
                <b>{tr("Throwaway")}</b><span>{tr("in memory, gone at reload")}</span>
            </button>
        </div>
        {blocked.map(|why| view! { <p class="note">{why}</p> })}
        {size}
        <label class="remember danger" class:fixed=move || !keep.get()>
            <input type="checkbox" disabled=move || !keep.get() prop:checked=move || reset.get()
                on:change=move |e| reset.set(event_target_checked(&e))/>
            {tr(" Erase my changes at this boot (start over from the image)")}
        </label>
    }
}

fn view_splash(m: Model) -> impl IntoView {
    let log_ref = NodeRef::<leptos::html::Pre>::new();
    // Keep the background log scrolled to the end.
    Effect::new(move |_| {
        m.log.track();
        if let Some(el) = log_ref.get() {
            el.set_scroll_top(el.scroll_height());
        }
    });
    let toggle = move |_| {
        let on = !m.clear.get_untracked();
        m.set_clear(on);
        if let Some(s) = local_storage() {
            let _ = s.set_item(PREF_KEY, if on { "1" } else { "0" });
        }
    };
    let pct = move || {
        let p = (m.current.get() as f64 / m.steps.get().len() as f64).clamp(0.0, 1.0);
        format!("width: {:.1}%", p * 100.0)
    };
    let steps = move || {
        m.steps
            .get()
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let class = move || {
                    let c = m.current.get();
                    if (i as i32) < c { "done" } else if i as i32 == c { "active" } else { "" }
                };
                let time = move || m.times.with(|t| t.get(i).copied().flatten().map(|t| format!("{t:.1}s")).unwrap_or_default());
                view! {
                    <li class=class>
                        <span class="dot"></span>
                        <span class="label">{tr(s.label)}</span>
                        <span class="t">{time}</span>
                    </li>
                }
            })
            .collect_view()
    };
    view! {
        <div id="splash" role="status" aria-live="polite"
            class:clear=move || m.clear.get()
            class:stalled=move || m.stalled.get()
            class:leaving=move || m.leaving.get()>
            <pre class="log" aria-label=tr("Boot log") node_ref=log_ref>{move || m.log.get()}</pre>
            <div class="veil"></div>
            <div class="card">
                <div class="brand">
                    <span class="logo" inner_html=SNOWFLAKE></span>
                    <h1>"Mowgli"<small>{tr("Your assistant, at home")}</small></h1>
                </div>
                {move || match (m.who.get(), m.menu.get()) {
                    (Some(who), _) => view_who(m, who).into_any(),
                    (None, Some(menu)) => view_menu(m, menu).into_any(),
                    (None, None) => view! {
                        <div class="bar"><i style=pct></i></div>
                        <div class="row">
                            <span class="now">{move || m.now_text.get()}</span>
                            <span class="time">{move || format!("{:.0}s", m.elapsed.get())}</span>
                        </div>
                        <ol class="steps">{steps}</ol>
                        <p class="hint">{tr("This is taking longer than expected. The boot log may tell why.")}</p>
                        <button class="toggle" type="button" aria-pressed=move || m.clear.get().to_string() on:click=toggle>
                            {move || if m.clear.get() { tr("Blur the log") } else { tr("Show the log") }}
                        </button>
                    }.into_any(),
                }}
            </div>
        </div>
    }
}
