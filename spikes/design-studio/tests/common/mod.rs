// Shared helpers for the headless proof tests: a transcript recorder with soft checks.
#![allow(dead_code)]
use ams_design_studio::headless as h;
use ams_design_studio::AppWindow;
use std::io::Write;

pub struct Rec {
    pub name: &'static str,
    pub lines: Vec<String>,
    pub failed: Vec<String>,
}

impl Rec {
    pub fn new(name: &'static str) -> Self {
        Rec { name, lines: Vec::new(), failed: Vec::new() }
    }
    /// Records `step: action -> focused element`.
    pub fn at(&mut self, step: &str, action: &str, ui: &AppWindow) {
        let f = h::focused(ui).map(|f| f.to_string()).unwrap_or_else(|| "(no focus)".into());
        self.lines.push(format!("{step:<6} {action:<44} -> {f}"));
    }
    pub fn note(&mut self, text: impl Into<String>) {
        self.lines.push(format!("       {}", text.into()));
    }
    /// Records a check; a failed check is kept and fails the test at the end.
    pub fn check(&mut self, step: &str, ok: bool, what: &str) {
        self.lines.push(format!("{step:<6} [{}] {what}", if ok { "pass" } else { "FAIL" }));
        if !ok {
            self.failed.push(format!("{step}: {what}"));
        }
    }
    pub fn eq<T: std::fmt::Debug + PartialEq>(&mut self, step: &str, got: T, want: T, what: &str) {
        let ok = got == want;
        self.check(step, ok, &format!("{what}: got {got:?}{}", if ok { String::new() } else { format!(", want {want:?}") }));
    }
    /// Prints the transcript, writes it under target/evidence/, and fails when a check failed.
    pub fn finish(self) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("evidence");
        std::fs::create_dir_all(&dir).unwrap();
        let mut f = std::fs::File::create(dir.join(format!("{}.txt", self.name))).unwrap();
        for l in &self.lines {
            println!("{l}");
            writeln!(f, "{l}").unwrap();
        }
        assert!(self.failed.is_empty(), "failed checks: {:#?}", self.failed);
    }
}

/// Tab until the focus display string (`Role | label`) equals `want`.
pub fn tab_to_exact(ui: &AppWindow, want: &str, max: usize) -> bool {
    for _ in 0..=max {
        if h::focused(ui).is_some_and(|f| f.to_string() == want) {
            return true;
        }
        h::tab(ui);
    }
    false
}

/// Tab until the focus display string contains `needle`.
pub fn tab_to(ui: &AppWindow, needle: &str, max: usize) -> bool {
    for _ in 0..=max {
        if h::focused(ui).is_some_and(|f| f.to_string().contains(needle)) {
            return true;
        }
        h::tab(ui);
    }
    false
}

pub fn focus_str(ui: &AppWindow) -> String {
    h::focused(ui).map(|f| f.to_string()).unwrap_or_else(|| "(no focus)".into())
}

/// Presses Tab (or Shift+Tab) `n` times and returns the focus strings seen.
pub fn cycle(ui: &AppWindow, n: usize, back: bool) -> Vec<String> {
    (0..n)
        .map(|_| {
            if back { h::shift_tab(ui) } else { h::tab(ui) }
            focus_str(ui)
        })
        .collect()
}

pub fn enabled(ui: &AppWindow, label: &str) -> Option<bool> {
    h::find(ui, label).and_then(|e| e.accessible_enabled())
}
