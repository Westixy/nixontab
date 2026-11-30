//! Boot splash: a card (logo, progress, steps) over the live boot log, which
//! fills the screen behind it, blurred; a button brings the log into focus.
//! Steps advance from JS (`step()`) and from markers in the
//! console log (unkernel boots the NixOS image straight into systemd).
//!
//! Before the boot, a boot menu (`configure()`), like a boot loader's: a
//! short countdown, then the machine starts as configured; any key (or
//! "Configure") stops it and shows the machine's knobs (CPUs, memory).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use leptos::ev;
use leptos::mount::mount_to;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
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

const LOG_MAX: usize = 200_000;
const STALL_MS: f64 = 90_000.0;
const PREF_KEY: &str = "nixontab.splash.clear";

const SNOWFLAKE: &str = r##"<svg viewBox="-50 -50 100 100" aria-hidden="true"><g stroke="#7ebae4" stroke-width="9" stroke-linecap="round" fill="none"><path id="arm" d="M0 -8 L0 -40 M0 -26 L-10 -36 M0 -26 L10 -36"/><use href="#arm" transform="rotate(60)" stroke="#5277c3"/><use href="#arm" transform="rotate(120)"/><use href="#arm" transform="rotate(180)" stroke="#5277c3"/><use href="#arm" transform="rotate(240)"/><use href="#arm" transform="rotate(300)" stroke="#5277c3"/></g></svg>"##;

#[derive(Clone, Copy)]
struct Model {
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
}

#[derive(Serialize)]
struct BootChoice {
    cpus: f64,
    #[serde(rename = "memoryMiB")]
    memory_mib: f64,
    remember: bool,
}

#[derive(Clone)]
struct Menu {
    opts: BootOptions,
    cpus: RwSignal<f64>,
    memory_mib: RwSignal<f64>,
    remember: RwSignal<bool>,
    editing: RwSignal<bool>,
    /// Seconds left on the countdown.
    left: RwSignal<f64>,
}

fn fmt_memory(mib: f64) -> String {
    if mib < 1024.0 {
        return format!("{mib:.0} MiB");
    }
    let s = format!("{:.2}", mib / 1024.0);
    format!("{} GiB", s.trim_end_matches('0').trim_end_matches('.'))
}

fn fmt_cpus(n: f64) -> String {
    if n == 1.0 { "1 CPU".into() } else { format!("{n:.0} CPUs") }
}

impl Model {
    fn secs(&self) -> f64 {
        (now_ms() - self.t0.get_value()) / 1000.0
    }

    fn step(&self, id: &str) {
        let Some(i) = STEPS.iter().position(|s| s.id == id) else { return };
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
        self.now_text.set(format!("{}…", STEPS[i as usize].label));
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
    pub fn configure(&self, opts: JsValue) -> Result<js_sys::Promise, JsValue> {
        let opts: BootOptions = serde_wasm_bindgen::from_value(opts)?;
        let model = self.model;
        let menu = Menu {
            cpus: RwSignal::new(opts.cpus.value),
            memory_mib: RwSignal::new(opts.memory_mib.value),
            remember: RwSignal::new(opts.remember),
            editing: RwSignal::new(opts.seconds <= 0.0),
            left: RwSignal::new(opts.seconds),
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
                let Some(resolve) = resolver.borrow_mut().take() else { return };
                for f in cleanup.borrow_mut().drain(..) {
                    f();
                }
                let choice = BootChoice {
                    cpus: menu.cpus.get_untracked(),
                    memory_mib: menu.memory_mib.get_untracked(),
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
                    if menu.editing.get_untracked() {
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
                if e.key() == "Enter" {
                    e.prevent_default();
                    finish();
                } else if !menu.editing.get_untracked() && !matches!(e.key().as_str(), "Shift" | "Control" | "Alt" | "Meta") {
                    e.prevent_default();
                    menu.editing.set(true);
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
        for step in STEPS.iter().skip((current + 1).max(0) as usize) {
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
        model.current.set(STEPS.len() as i32);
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
        move |_| menu.editing.set(true)
    };
    let defaults = {
        let menu = menu.clone();
        move |_| {
            menu.cpus.set(menu.opts.cpus.default);
            menu.memory_mib.set(menu.opts.memory_mib.default);
        }
    };
    let summary = {
        let menu = menu.clone();
        move || format!("{} · {}", fmt_cpus(menu.cpus.get()), fmt_memory(menu.memory_mib.get()))
    };
    let seconds = menu.opts.seconds.max(0.001);
    let countdown = {
        let menu = menu.clone();
        move || format!("width: {:.2}%", menu.left.get() / seconds * 100.0)
    };
    let left = {
        let menu = menu.clone();
        move || format!("Booting in {:.0}s", menu.left.get().ceil())
    };
    let knob = move |name: &'static str, k: Knob, value: RwSignal<f64>, fmt: fn(f64) -> String| {
        let fixed = k.min >= k.max;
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
    };
    let settings = {
        let menu = menu.clone();
        move || {
            view! {
                <div class="settings">
                    {knob("CPUs", menu.opts.cpus.clone(), menu.cpus, fmt_cpus)}
                    {knob("Memory", menu.opts.memory_mib.clone(), menu.memory_mib, fmt_memory)}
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
            <div class="entry">
                <span class="os">{menu.opts.label.clone()}</span>
                <b class="machine">{summary}</b>
            </div>
            <Show when=move || editing.get() fallback=move || view! {
                <div class="countdown"><i style=countdown.clone()></i></div>
            }>
                {settings.clone()}
            </Show>
            <div class="actions">
                <Show when=move || !editing.get() fallback=move || view! {
                    <span class="hint-keys">"Enter to boot"</span>
                }>
                    <span class="left">{left.clone()}</span>
                </Show>
                <Show when=move || !editing.get()>
                    <button type="button" class="ghost" on:click=configure.clone()>"Configure"<kbd>"any key"</kbd></button>
                </Show>
                <Show when=move || editing.get()>
                    <button type="button" class="ghost" on:click=defaults.clone()>"Defaults"</button>
                </Show>
                <button type="button" class="primary" on:click=boot>"Boot"<kbd>"⏎"</kbd></button>
            </div>
        </div>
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
        let p = (m.current.get() as f64 / STEPS.len() as f64).clamp(0.0, 1.0);
        format!("width: {:.1}%", p * 100.0)
    };
    let steps = move || {
        STEPS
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
