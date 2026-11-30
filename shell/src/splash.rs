//! Boot splash: a card (logo, progress, steps) over the live boot log, which
//! fills the screen behind it, blurred; a button brings the log into focus.
//! Steps advance from download events (driven by JS) and from markers in the
//! serial log (NixOS 26.05: systemd in the initrd, then switch-root).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use leptos::mount::mount_to;
use leptos::prelude::*;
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
    Step { id: "emulator", label: "Loading emulator", marker: None },
    Step { id: "kernel", label: "Downloading kernel & initrd", marker: None },
    Step { id: "linux", label: "Booting Linux", marker: Some(|l| l.contains("Linux version")) },
    Step { id: "initrd", label: "Initrd · systemd", marker: Some(|l| l.contains("Booting initrd of NixOS")) },
    Step { id: "rootfs", label: "Mounting /nix/store over 9p", marker: Some(|l| l.contains("Mounting /sysroot...")) },
    Step { id: "switch", label: "Switching to the real system", marker: Some(|l| l.contains("Reached target Switch Root")) },
    Step { id: "systemd", label: "systemd · NixOS", marker: Some(|l| l.contains("Welcome to NixOS") && !l.contains("Initrd")) },
    Step { id: "services", label: "Starting services", marker: Some(|l| l.contains("Mounting /run/wrappers")) },
    Step { id: "login", label: "Logging in", marker: Some(|l| l.contains("login: root (automatic login)")) },
];

/// Resuming from a saved machine state: no boot, the log stays quiet.
const SNAPSHOT_STEPS: &[Step] = &[
    Step { id: "emulator", label: "Loading emulator", marker: None },
    Step { id: "snapshot", label: "Downloading the snapshot", marker: None },
    Step { id: "restore", label: "Restoring the machine state", marker: None },
    Step { id: "reconnect", label: "Reconnecting to the VM", marker: None },
];

const LOG_MAX: usize = 200_000;
const STALL_MS: f64 = 90_000.0;
const PREF_KEY: &str = "nixontab.splash.clear";

const SNOWFLAKE: &str = r##"<svg viewBox="-50 -50 100 100" aria-hidden="true"><g stroke="#7ebae4" stroke-width="9" stroke-linecap="round" fill="none"><path id="arm" d="M0 -8 L0 -40 M0 -26 L-10 -36 M0 -26 L10 -36"/><use href="#arm" transform="rotate(60)" stroke="#5277c3"/><use href="#arm" transform="rotate(120)"/><use href="#arm" transform="rotate(180)" stroke="#5277c3"/><use href="#arm" transform="rotate(240)"/><use href="#arm" transform="rotate(300)" stroke="#5277c3"/></g></svg>"##;

#[derive(Clone, Copy)]
struct Model {
    t0: f64,
    steps: RwSignal<&'static [Step]>,
    choosing: RwSignal<Option<ChooserInfo>>,
    current: RwSignal<i32>,
    sub: RwSignal<f64>,
    times: RwSignal<Vec<Option<f64>>>,
    now_text: RwSignal<String>,
    elapsed: RwSignal<f64>,
    clear: RwSignal<bool>,
    stalled: RwSignal<bool>,
    leaving: RwSignal<bool>,
    finished: RwSignal<bool>,
    log: RwSignal<String>,
    last_change: RwSignal<f64>,
}

impl Model {
    fn secs(&self) -> f64 {
        (now_ms() - self.t0) / 1000.0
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
        self.sub.set(0.0);
        self.last_change.set(now_ms());
        self.now_text.set(format!("{}…", steps[i as usize].label));
    }

    fn progress(&self, frac: f64, detail: Option<String>) {
        self.sub.update(|s| *s = s.max(frac.clamp(0.0, 0.95)));
        if let Some(detail) = detail {
            let label = self.steps.get_untracked().get(self.current.get_untracked().max(0) as usize).map_or("", |s| s.label);
            self.now_text.set(format!("{label} · {detail}"));
        }
    }

    fn set_clear(&self, on: bool) {
        self.clear.set(on);
    }
}

/// What the chooser shows about the snapshot (None: no usable snapshot).
#[derive(Clone, PartialEq)]
struct ChooserInfo {
    snapshot_mb: Option<f64>,
    reason: Option<String>,
}

/// The splash, mounted on `<body>`. Driven from JS.
#[wasm_bindgen]
pub struct Splash {
    model: Model,
    cleaner: Rc<RefCell<Cleaner>>,
    line: Rc<RefCell<String>>,
    handle: Rc<RefCell<Option<leptos::mount::UnmountHandle<leptos::tachys::view::any_view::AnyViewState>>>>,
    ticker: Rc<RefCell<Option<IntervalHandle>>>,
    resolver: Rc<RefCell<Option<js_sys::Function>>>,
}

#[wasm_bindgen]
impl Splash {
    #[wasm_bindgen(constructor)]
    pub fn new(parent: web_sys::HtmlElement) -> Splash {
        let model = Model {
            t0: now_ms(),
            steps: RwSignal::new(STEPS),
            choosing: RwSignal::new(None),
            current: RwSignal::new(-1),
            sub: RwSignal::new(0.0),
            times: RwSignal::new(vec![None; STEPS.len()]),
            now_text: RwSignal::new("Starting…".into()),
            elapsed: RwSignal::new(0.0),
            clear: RwSignal::new(local_storage().and_then(|s| s.get_item(PREF_KEY).ok().flatten()).as_deref() == Some("1")),
            stalled: RwSignal::new(false),
            leaving: RwSignal::new(false),
            finished: RwSignal::new(false),
            log: RwSignal::new(String::new()),
            last_change: RwSignal::new(now_ms()),
        };
        let resolver: Rc<RefCell<Option<js_sys::Function>>> = Rc::default();
        let on_choice = {
            let resolver = resolver.clone();
            Rc::new(move |mode: &'static str, remember: bool| {
                model.choosing.set(None);
                model.last_change.set(now_ms());
                if let Some(resolve) = resolver.borrow_mut().take() {
                    let result = js_sys::Object::new();
                    let _ = js_sys::Reflect::set(&result, &"mode".into(), &mode.into());
                    let _ = js_sys::Reflect::set(&result, &"remember".into(), &remember.into());
                    let _ = resolve.call1(&JsValue::NULL, &result);
                }
            }) as Rc<dyn Fn(&'static str, bool)>
        };
        let handle = mount_to(parent, move || view_splash(model, on_choice.clone()).into_any());
        let ticker = set_interval_with_handle(
            move || {
                model.elapsed.set(model.secs());
                if !model.finished.get_untracked() && model.choosing.get_untracked().is_none() && now_ms() - model.last_change.get_untracked() > STALL_MS {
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
            resolver,
        }
    }

    /// Ask how to start. `snapshot_mb`: size of a usable snapshot, or none;
    /// `reason`: why there is none. Resolves to `{ mode: "snapshot" | "scratch", remember }`.
    pub fn choose(&self, snapshot_mb: Option<f64>, reason: Option<String>) -> js_sys::Promise {
        let resolver = self.resolver.clone();
        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            *resolver.borrow_mut() = Some(resolve);
        });
        self.model.choosing.set(Some(ChooserInfo { snapshot_mb, reason }));
        promise
    }

    /// "scratch" (full boot, the default) or "snapshot" (resume).
    pub fn set_mode(&self, mode: &str) {
        let steps = if mode == "snapshot" { SNAPSHOT_STEPS } else { STEPS };
        self.model.steps.set(steps);
        self.model.times.set(vec![None; steps.len()]);
        self.model.current.set(-1);
        self.model.sub.set(0.0);
    }

    pub fn step(&self, id: &str) {
        self.model.step(id);
    }

    pub fn progress(&self, frac: f64, detail: Option<String>) {
        self.model.progress(frac, detail);
    }

    /// Raw serial console bytes: shown in the background log, scanned for steps.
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
        model.sub.set(0.0);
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

fn view_splash(m: Model, on_choice: Rc<dyn Fn(&'static str, bool)>) -> impl IntoView {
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
        let p = ((m.current.get() as f64 + m.sub.get()) / m.steps.get().len() as f64).clamp(0.0, 1.0);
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
    let remember = NodeRef::<leptos::html::Input>::new();
    let on_choice = StoredValue::new_local(on_choice);
    let pick = move |mode: &'static str| {
        move |_| {
            let remembered = remember.get().is_some_and(|el| el.checked());
            on_choice.with_value(|f| f(mode, remembered));
        }
    };
    let chooser = move |info: ChooserInfo| {
        let available = info.snapshot_mb.is_some();
        let snapshot_detail = match (info.snapshot_mb, info.reason.clone()) {
            (Some(mb), _) => format!("Ready in seconds · {mb:.0} MB to download"),
            (None, Some(r)) => r,
            (None, None) => "No snapshot for this system".into(),
        };
        view! {
            <div class="chooser">
                <p class="ask">"How do you want to start?"</p>
                <button class="choice" class:primary=available type="button" disabled=!available on:click=pick("snapshot")>
                    <b>"Resume from snapshot"</b>
                    <span>{snapshot_detail}</span>
                </button>
                <button class="choice" class:primary=!available type="button" on:click=pick("scratch")>
                    <b>"Boot from scratch"</b>
                    <span>"Full boot, about 2 minutes · watch it happen"</span>
                </button>
                <label class="remember"><input type="checkbox" node_ref=remember/>" Remember my choice"</label>
            </div>
        }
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
                {move || match m.choosing.get() {
                    Some(info) => chooser(info).into_any(),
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
