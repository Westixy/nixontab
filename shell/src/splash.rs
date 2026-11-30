//! Boot splash: a card (logo, progress, steps) over the live boot log, which
//! fills the screen behind it, blurred; a button brings the log into focus.
//! Steps advance from JS (`step()`) and from markers in the
//! console log (unkernel boots the NixOS image straight into systemd).
//!
//! Before the boot, a boot menu (`configure()`), like a boot loader's: a
//! short countdown, then the machine starts as configured; any key (or
//! "Configure") stops it and shows the machine's knobs (CPUs, memory), its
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

/// One of the machine's settings, as JS computed it for this device.
#[derive(Clone, Deserialize)]
struct Knob {
    min: f64,
    max: f64,
    step: f64,
    /// Where it starts (the remembered choice, or the default).
    value: f64,
    default: f64,
    /// Why these bounds (shown under the slider).
    #[serde(default)]
    note: String,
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

fn fmt_memory(mib: f64) -> String {
    if mib < 1024.0 {
        return format!("{mib:.0} MiB");
    }
    let s = format!("{:.2}", mib / 1024.0);
    format!("{} GiB", s.trim_end_matches('0').trim_end_matches('.'))
}

fn fmt_disk(gib: f64) -> String {
    format!("{gib:.0} GiB")
}

fn fmt_cpus(n: f64) -> String {
    if n == 1.0 { "1 CPU".into() } else { format!("{n:.0} CPUs") }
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
        self.now_text.set(format!("{}…", steps[i as usize].label));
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
            now_text: RwSignal::new("Starting…".into()),
            elapsed: RwSignal::new(0.0),
            clear: RwSignal::new(local_storage().and_then(|s| s.get_item(PREF_KEY).ok().flatten()).as_deref() == Some("1")),
            stalled: RwSignal::new(false),
            leaving: RwSignal::new(false),
            finished: RwSignal::new(false),
            log: RwSignal::new(String::new()),
            last_change: RwSignal::new(now_ms()),
            menu: RwSignal::new(None),
            on_boot: StoredValue::new_local(None),
            actions: StoredValue::new_local(None),
        };
        let handle = mount_to(parent, move || view_splash(model).into_any());
        let ticker = set_interval_with_handle(
            move || {
                model.elapsed.set(model.secs());
                if !model.finished.get_untracked() && model.menu.with_untracked(Option::is_none) && now_ms() - model.last_change.get_untracked() > STALL_MS {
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
                    menu.key_msg.set("Unlock your key to resume, or choose a fresh boot.".into());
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
        model.now_text.set(format!("Ready in {t:.1}s"));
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
                <span class="os">"Resume my session"</span>
                <b class="machine">{move || key.with(|k| {
                    if !k.resumable { "saved with another key: cannot resume".to_string() }
                    else if k.locked { format!("{detail} · locked: your key") }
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
                (true, Some(d)) if menu.reset.get() => format!("{} disk, erased", fmt_disk(d.get())),
                (true, Some(d)) => format!("{} disk", fmt_disk(d.get())),
                _ => "throwaway disk".into(),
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
        move || format!("{} in {:.0}s", if menu.opts.resume.is_some() && menu.entry.get() == 0 { "Resuming" } else { "Booting" }, menu.left.get().ceil())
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
                    <h2>"Interface"</h2>
                    {view_interface(menu.ui)}
                    <h2>"Machine"</h2>
                    {knob("CPUs", menu.opts.cpus.clone(), menu.cpus, fmt_cpus, Signal::from(false))}
                    {knob("Memory", menu.opts.memory_mib.clone(), menu.memory_mib, fmt_memory, Signal::from(false))}
                    <h2>"Disk"</h2>
                    {view_disk(menu.clone(), knob)}
                    <h2>"Key"</h2>
                    {view_key(m, menu.clone())}
                    <label class="remember">
                        <input type="checkbox" prop:checked=move || menu.remember.get()
                            on:change=move |e| menu.remember.set(event_target_checked(&e))/>
                        " Remember for the next boots"
                    </label>
                </div>
            }
        }
    };
    let editing = menu.editing;
    view! {
        <div class="menu" class:editing=move || editing.get()>
            <div class="entries" role="listbox" aria-label="Boot entries">
                {resume_entry}
                <button type="button" class="entry" class:selected=move || entry.get() == boot_index on:click=choose(boot_index)>
                    <span class="os">{if has_resume { format!("Fresh boot · {}", menu.opts.label) } else { menu.opts.label.clone() }}</span>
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
                    <span class="hint-keys">"Enter to boot"</span>
                }>
                    <span class="left">{
                        let left = left.clone();
                        let paused = menu.paused;
                        move || if paused.get() { if has_resume { "↑↓ to choose".to_string() } else { String::new() } } else { left() }
                    }</span>
                </Show>
                <Show when=move || !editing.get()>
                    <button type="button" class="ghost" on:click=configure.clone()>"Configure"<kbd>"any key"</kbd></button>
                </Show>
                <Show when=move || editing.get()>
                    <button type="button" class="ghost" on:click=defaults.clone()>"Defaults"</button>
                </Show>
                <button type="button" class="primary" on:click=boot>
                    {move || if has_resume && entry.get() == 0 { "Resume" } else { "Boot" }}<kbd>"⏎"</kbd>
                </button>
            </div>
        </div>
    }
}

/// The interface after the boot: the Bureau (user) or the workbench (code).
fn view_interface(ui: RwSignal<String>) -> impl IntoView {
    view! {
        <div class="mode" role="radiogroup" aria-label="Interface">
            <button type="button" role="radio" class:on=move || ui.get() == "user"
                aria-checked=move || (ui.get() == "user").to_string() on:click=move |_| ui.set("user".into())>
                <b>"User"</b><span>"your spaces, modules and assistant"</span>
            </button>
            <button type="button" role="radio" class:on=move || ui.get() == "code"
                aria-checked=move || (ui.get() == "code").to_string() on:click=move |_| ui.set("code".into())>
                <b>"Code"</b><span>"terminals, files, editor (VS Code)"</span>
            </button>
        </div>
    }
}

fn err_text(v: JsValue) -> String {
    js_sys::Reflect::get(&v, &"message".into())
        .ok()
        .and_then(|m| m.as_string())
        .or_else(|| v.as_string())
        .unwrap_or_else(|| "failed".into())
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
                <span class="what">"Your key"</span>
                <input type="password" autocomplete="off" spellcheck="false" placeholder="AGE-SECRET-KEY-1…"
                    prop:value=move || text.get() on:input=move |e| text.set(event_target_value(&e)) on:keydown=on_key.clone()/>
                <button type="button" class="primary" disabled=move || busy.get() on:click={ let unlock = unlock.clone(); move |_| unlock() }>"Unlock"</button>
                <button type="button" class="ghost" disabled=move || busy.get() on:click=file.clone()>"File…"</button>
                <button type="button" class="ghost" hidden=move || key.with(|k| !k.kept)
                    disabled=move || busy.get() on:click=passkey.clone()>"Passkey"</button>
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
        <div class="mode" role="radiogroup" aria-label="Who holds my key">
            <button type="button" role="radio" class:on=move || key.with(|k| k.mode == "server")
                aria-checked=move || key.with(|k| k.mode == "server").to_string()
                disabled=move || busy.get() || key.with(|k| k.mode == "user" && k.locked) on:click=to_server>
                <b>"Held by the server"</b><span>"encrypted with its key; sessions on the server can use my secrets"</span>
            </button>
            <button type="button" role="radio" class:on=move || key.with(|k| k.mode == "user")
                aria-checked=move || key.with(|k| k.mode == "user").to_string()
                disabled=move || busy.get() on:click=to_user>
                <b>"Held by me"</b><span>"only I can read my secrets; I give it on a new device"</span>
            </button>
        </div>
        <Show when=move || shown.get().is_some()>
            <div class="keybox">
                <p>"Your new key. Save it now: it is not shown again, and nobody can recover it."</p>
                <textarea readonly rows="2" spellcheck="false">{move || shown.get().unwrap_or_default()}</textarea>
                <div class="row">
                    <a class="button" download="nixontab-age-key.txt"
                        href=move || format!("data:text/plain;charset=utf-8,{}%0A", shown.get().unwrap_or_default())>"Download"</a>
                    <button type="button" class="ghost" on:click=move |_| shown.set(None)>"I saved it"</button>
                </div>
            </div>
        </Show>
        <Show when=move || key.with(|k| k.mode == "user")>
            <label class="remember" class:fixed=move || key.with(|k| !k.passkeys || k.locked)>
                <input type="checkbox" prop:checked=move || key.with(|k| k.kept)
                    disabled=move || busy.get() || key.with(|k| !k.passkeys || k.locked) on:change=keep.clone()/>
                " Keep my key on this device (passkey)"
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
        <div class="mode" role="radiogroup" aria-label="Changes to the system">
            <button type="button" role="radio" aria-checked=move || keep.get().to_string() class:on=move || keep.get()
                disabled=!can_keep on:click=move |_| keep.set(true)>
                <b>"Keep my changes"</b><span>"saved in this browser (OPFS)"</span>
            </button>
            <button type="button" role="radio" aria-checked=move || (!keep.get()).to_string() class:on=move || !keep.get()
                on:click=move |_| { keep.set(false); reset.set(false) }>
                <b>"Throwaway"</b><span>"in memory, gone at reload"</span>
            </button>
        </div>
        {blocked.map(|why| view! { <p class="note">{why}</p> })}
        {size}
        <label class="remember danger" class:fixed=move || !keep.get()>
            <input type="checkbox" disabled=move || !keep.get() prop:checked=move || reset.get()
                on:change=move |e| reset.set(event_target_checked(&e))/>
            " Erase my changes at this boot (start over from the image)"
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
                        <span class="label">{s.label}</span>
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
            <pre class="log" aria-label="Boot log" node_ref=log_ref>{move || m.log.get()}</pre>
            <div class="veil"></div>
            <div class="card">
                <div class="brand">
                    <span class="logo" inner_html=SNOWFLAKE></span>
                    <h1>"nixontab"<small>"NixOS, in a tab"</small></h1>
                </div>
                {move || match m.menu.get() {
                    Some(menu) => view_menu(m, menu).into_any(),
                    None => view! {
                        <div class="bar"><i style=pct></i></div>
                        <div class="row">
                            <span class="now">{move || m.now_text.get()}</span>
                            <span class="time">{move || format!("{:.0}s", m.elapsed.get())}</span>
                        </div>
                        <ol class="steps">{steps}</ol>
                        <p class="hint">"This is taking longer than expected. The boot log may tell why."</p>
                        <button class="toggle" type="button" aria-pressed=move || m.clear.get().to_string() on:click=toggle>
                            {move || if m.clear.get() { "Blur the log" } else { "Show the log" }}
                        </button>
                    }.into_any(),
                }}
            </div>
        </div>
    }
}
