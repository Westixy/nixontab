//! The machine's size in plain words: three presets (small, normal, large)
//! mapped onto what this device allows (the knobs `prepareVm` computes in
//! ui/src/vm.ts), shared by the startup screen and the Bureau's Réglages.

use serde::Deserialize;

use crate::i18n::{tr, trf};

/// One of the machine's settings, as the page computed it for this device.
#[derive(Clone, Deserialize, PartialEq, Default)]
pub(crate) struct Knob {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// Where it starts (the remembered choice, or the default).
    pub value: f64,
    pub default: f64,
    /// Why these bounds (shown under the slider).
    #[serde(default)]
    pub note: String,
}

impl Knob {
    /// `v` within the bounds, on a step.
    pub fn clamp(&self, v: f64) -> f64 {
        let step = if self.step > 0.0 { self.step } else { 1.0 };
        ((v / step).round() * step).clamp(self.min, self.max.max(self.min))
    }
}

pub(crate) const PRESETS: [&str; 3] = ["small", "normal", "large"];

/// A preset's CPUs and memory (MiB) on this device: normal is the device's
/// default, small at most 2 CPUs and 1 GiB, large everything allowed.
pub(crate) fn preset(id: &str, cpus: &Knob, mem: &Knob) -> (f64, f64) {
    match id {
        "small" => (cpus.clamp(cpus.default.min(2.0)), mem.clamp(mem.default.min(1024.0))),
        "large" => (cpus.clamp(cpus.max), mem.clamp(mem.max)),
        _ => (cpus.clamp(cpus.default), mem.clamp(mem.default)),
    }
}

/// Which preset these values are (normal first when two coincide), if any.
pub(crate) fn preset_of(c: f64, m: f64, cpus: &Knob, mem: &Knob) -> Option<&'static str> {
    ["normal", "small", "large"].into_iter().find(|id| preset(id, cpus, mem) == (c, m))
}

/// The preset's name, as a title ("Normal").
pub(crate) fn preset_name(id: &str) -> &'static str {
    match id {
        "small" => tr("Small"),
        "large" => tr("Large"),
        _ => tr("Normal"),
    }
}

/// The size in a sentence ("normal", "custom").
pub(crate) fn size_word(c: f64, m: f64, cpus: &Knob, mem: &Knob) -> &'static str {
    match preset_of(c, m, cpus, mem) {
        Some("small") => tr("small"),
        Some("large") => tr("large"),
        Some(_) => tr("normal"),
        None => tr("custom size"),
    }
}

pub(crate) fn fmt_cpus(n: f64) -> String {
    if n == 1.0 { tr("1 CPU").into() } else { trf("{0} CPUs", &[&format!("{n:.0}")]) }
}

pub(crate) fn fmt_memory(mib: f64) -> String {
    if mib < 1024.0 {
        return trf("{0} MiB", &[&format!("{mib:.0}")]);
    }
    let s = format!("{:.2}", mib / 1024.0);
    trf("{0} GiB", &[&s.trim_end_matches('0').trim_end_matches('.')])
}

pub(crate) fn fmt_disk(gib: f64) -> String {
    trf("{0} GiB", &[&format!("{gib:.0}")])
}
