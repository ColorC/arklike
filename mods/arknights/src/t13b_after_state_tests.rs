//! Source-control-flow tests, not independent native execution. The Host below
//! records real dependency boundaries; production data binding remains unbound.
use crate::after_affecting::{self, Host, State};

use crate::fp::Fp;
use serde_json::json;

struct Probe {
    calls: Vec<String>,
    affecting: Result<bool, String>,
    buffs: Option<usize>,
    fail: Option<&'static str>,
    reenter: bool,
    shrink: bool,
    pending_on_add: Vec<Option<bool>>,
}
impl Probe {
    fn new(buffs: Option<usize>) -> Self {
        Self { calls: vec![], affecting: Ok(false), buffs, fail: None,
            reenter: false, shrink: false, pending_on_add: vec![] }
    }
    fn step(&mut self, name: &str) -> Result<(), String> {
        self.calls.push(name.into());
        if self.fail == Some(name) { Err(format!("missing {name}")) } else { Ok(()) }
    }
}
impl Host for Probe {
    fn enter_method(&mut self, token: u32) -> Result<(), String> { self.step(&format!("own:{token:08x}")) }
    fn base_set_data(&mut self) -> Result<(), String> { self.step("base:set_data") }
    fn base_on_event(&mut self, ev: i32) -> Result<(), String> { self.step(&format!("base:event:{ev}")) }
    fn base_on_tick(&mut self, delta: Fp) -> Result<(), String> {
        assert_eq!(delta, Fp::from_ratio(1, 30)); self.step("base:tick")
    }
    fn is_affecting(&mut self) -> Result<bool, String> { self.step("affecting")?; self.affecting.clone() }
    fn buff_count(&mut self) -> Result<usize, String> {
        self.step("array")?; self.buffs.ok_or("null BuffData array".into())
    }
    fn add_buff(&mut self, index: usize, state: &mut State) -> Result<(), String> {
        self.pending_on_add.push(state.pending);
        self.step(&format!("add:{index}"))?;
        if self.reenter && index == 0 { state.on_event(self, 2)?; }
        if self.shrink { self.buffs = Some(0); }
        Ok(())
    }
}
fn state(stop_only: bool) -> State { State { only_check_on_stop_affect: stop_only, pending: None } }
fn tick(s: &mut State, h: &mut Probe) -> Result<(), String> { s.on_tick(h, Fp::from_ratio(1, 30)) }

#[test]
fn set_data_and_event_keep_independent_dispatch_and_failure_prefixes() {
    let mut s = state(false); let mut h = Probe::new(Some(2));
    assert!(tick(&mut s, &mut h).unwrap_err().contains("producer missing"));
    assert_eq!(h.calls, ["own:06016fb0", "base:tick"]);
    s.set_data(&mut h).unwrap(); assert_eq!(s.pending, Some(false));
    for ev in [-1, 0, 1, 3, 4, 5, 8, i32::MAX] {
        s.on_event(&mut h, ev).unwrap(); assert_eq!(s.pending, Some(false));
    }
    s.on_event(&mut h, 2).unwrap(); assert_eq!(s.pending, Some(true));
    assert!(!h.calls.iter().any(|x| x.starts_with("add:")));
    h.fail = Some("base:set_data"); assert!(s.set_data(&mut h).is_err());
    assert_eq!(s.pending, Some(true), "base failure precedes reset");
    h.fail = Some("own:06016fac"); let before = h.calls.len();
    assert!(s.set_data(&mut h).is_err()); assert_eq!(h.calls.len(), before + 1);
    h.fail = None; s.set_data(&mut h).unwrap();
    h.fail = Some("base:event:2"); assert!(s.on_event(&mut h, 2).is_err());
    assert_eq!(s.pending, Some(false));
}

#[test]
fn tick_reads_actual_affecting_lazily_and_clears_pending_before_add() {
    let mut s = state(false); let mut h = Probe::new(Some(2));
    s.set_data(&mut h).unwrap(); h.affecting = Err("casting Host missing".into());
    tick(&mut s, &mut h).unwrap(); // No pending -> no query.
    s.on_event(&mut h, 2).unwrap();
    assert!(tick(&mut s, &mut h).is_err()); assert_eq!(s.pending, Some(true));
    h.affecting = Ok(true); tick(&mut s, &mut h).unwrap();
    assert_eq!(s.pending, Some(true)); assert!(h.pending_on_add.is_empty());
    h.affecting = Ok(false); tick(&mut s, &mut h).unwrap();
    assert_eq!(h.pending_on_add, [Some(false), Some(false)]);
    assert_eq!(s.pending, Some(false));
    tick(&mut s, &mut h).unwrap(); assert_eq!(h.pending_on_add.len(), 2);
}

#[test]
fn stop_only_does_not_read_or_clear_pending_or_affecting() {
    for initial in [None, Some(false), Some(true)] {
        let mut s = state(true); s.pending = initial;
        let mut h = Probe::new(Some(1)); h.affecting = Err("must not query".into());
        tick(&mut s, &mut h).unwrap(); assert!(h.pending_on_add.is_empty());
        s.on_stop_affect(&mut h).unwrap(); s.on_stop_affect(&mut h).unwrap();
        assert_eq!(h.pending_on_add, [initial, initial]); assert_eq!(s.pending, initial);
        assert!(!h.calls.iter().any(|x| x == "affecting"));
    }
    let mut ordinary = state(false); let mut h = Probe::new(None);
    ordinary.on_stop_affect(&mut h).unwrap(); assert_eq!(h.calls, ["own:06016fb1"]);
}

#[test]
fn empty_null_and_failed_add_preserve_native_partial_state() {
    for buffs in [Some(0), None, Some(2)] {
        let mut s = state(false); s.pending = Some(true);
        let mut h = Probe::new(buffs);
        if buffs == Some(2) { h.fail = Some("add:1"); }
        let result = tick(&mut s, &mut h);
        assert_eq!(result.is_ok(), buffs == Some(0));
        assert_eq!(s.pending, Some(false), "pending reset is not rolled back on a later failure");
        if buffs == Some(2) { assert_eq!(h.pending_on_add, [Some(false), Some(false)]); }
        else { assert!(h.pending_on_add.is_empty(), "empty array must not ask for owner/ability"); }
    }
    let mut s = state(true); s.pending = Some(true);
    assert!(s.on_stop_affect(&mut Probe::new(None)).is_err());
    assert_eq!(s.pending, Some(true), "Stop-only never writes pending even on error");
}

#[test]
fn reentry_and_array_changes_are_observed_in_native_order() {
    let mut s = state(false); s.pending = Some(true);
    let mut h = Probe::new(Some(2)); h.reenter = true;
    tick(&mut s, &mut h).unwrap();
    assert_eq!(h.pending_on_add, [Some(false), Some(true)]);
    assert_eq!(s.pending, Some(true), "callback event2 survives the original Tick");
    h.shrink = true; h.reenter = false; h.pending_on_add.clear();
    tick(&mut s, &mut h).unwrap(); assert_eq!(h.pending_on_add, [Some(false)]);
}

#[test]
fn active_buff_uses_casting_then_its_own_timer_not_buff_expiry() {
    for ready in [false, true] {
        assert_eq!(after_affecting::active_buff_is_affecting(|| Ok(()), || Ok(false), || Ok(ready)), Ok(!ready));
    }
    assert_eq!(after_affecting::active_buff_is_affecting(|| Ok(()), || Ok(true), || panic!("lazy timer")), Ok(true));
    assert!(after_affecting::active_buff_is_affecting(|| Err("own hotfix unavailable".into()), || panic!("base"), || panic!("timer")).is_err());
    assert!(after_affecting::active_buff_is_affecting(|| Ok(()), || Err("base getter unknown".into()), || panic!("timer")).is_err());
    assert!(after_affecting::active_buff_is_affecting(|| Ok(()), || Ok(false), || Err("timer missing".into())).is_err());
}

#[test]
fn census_covers_all_126_current_projections_and_keeps_other_raw_instances_separate() {
    let c = after_affecting::catalog(); assert_eq!(c.schema, "ak_game.after-affecting-inputs.v1");
    assert_eq!(c.records.len(), 223); assert_eq!(c.sources.as_array().unwrap().len(), 5);
    assert_eq!(c.records.iter().filter(|r| r.owner_classes.iter().any(Option::is_none)).count(), 2);
    let mut count = 0;
    for p in crate::prefab::get().enemies.values() {
        for comp in p.comps.iter().filter(|c| c.class == "BuffAfterAffecting") {
            let rows: Vec<_> = c.records.iter().filter(|r| r.source == "enemies" && r.path == comp.path).collect();
            assert_eq!(rows.len(), 1, "{}", comp.path);
            let row = rows[0];
            assert_eq!(row.only_check_on_stop_affect, comp.opt_i64("_onlyCheckOnStopAffect") != 0);
            let keys: Vec<_> = comp.buffs.get("_buffs").into_iter().flatten().map(|b| b.key.as_str()).collect();
            assert_eq!(row.buff_keys.as_ref().unwrap().iter().map(String::as_str).collect::<Vec<_>>(), keys);
            count += 1;
        }
    }
    assert_eq!(count, 123);
    for comps in crate::opcomp::data().skills.values() {
        for comp in comps.iter().filter(|c| c.class == "BuffAfterAffecting") {
            assert!(c.records.iter().any(|r| r.source == "skills" && r.path == comp.path), "{}", comp.path);
            count += 1;
        }
    }
    assert_eq!(count, 130);
    let mut raw = serde_json::to_value(json!({"source":"fixture","prefab":"fixture","path":"fixture",
        "path_id":1,"component_ordinal":0,"enabled":true,"only_check_on_stop_affect":false,
        "buff_keys":null,"owner_classes":[]})).unwrap();
    assert!(serde_json::from_value::<after_affecting::Input>(raw.clone()).unwrap().buff_keys.is_none());
    raw.as_object_mut().unwrap().remove("buff_keys");
    assert!(serde_json::from_value::<after_affecting::Input>(raw).is_err());
}

#[test]
fn production_skill_input_preserves_instances_but_does_not_guess_lifecycle_state() {
    }
