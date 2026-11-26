//! Opt-in startup span profiler shared by native and WebAssembly builds.

use std::cell::Cell;

type Observer = (fn() -> f64, fn(&str, f64));
thread_local! {
    static OBSERVER: Cell<Option<Observer>> = const { Cell::new(None) };
}

pub fn observe(clock: fn() -> f64, report: fn(&str, f64)) {
    OBSERVER.with(|o| o.set(Some((clock, report))));
}

pub struct Span<'a> {
    label: &'a str,
    timer: Option<(f64, Observer)>,
}

pub fn span(label: &str) -> Span<'_> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *ENABLED.get_or_init(|| {
            std::env::var_os("TD_STARTUP_PROFILE").is_some()
                || std::env::var_os("AK_STARTUP_PROFILE").is_some()
        }) {
            fn now() -> f64 {
                static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
                EPOCH.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
            }
            fn report(label: &str, ms: f64) {
                eprintln!("STARTUP_SPAN {}", serde_json::json!({"stage": label, "ms": ms}));
            }
            observe(now, report);
        }
    }
    Span {
        label,
        timer: OBSERVER.with(|o| o.get().map(|observer| ((observer.0)(), observer))),
    }
}

impl Drop for Span<'_> {
    fn drop(&mut self) {
        if let Some((start, (clock, report))) = self.timer {
            report(self.label, clock() - start);
        }
    }
}
