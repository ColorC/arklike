//! Manual buff triggering used by actual group-finish action lists.
//! Original image for every token below: rule-spec rule engine.
//! 假设： M1 graph/container and source-empty audio Host scope.
//! Owner audio/voice replacement remains unavailable for nonempty signals.

use crate::{battle::Battle, buff::BuffUid, event::Sink, world::Uid};
use std::{collections::BTreeMap, sync::OnceLock};

///  raw C L40-54 (rule engine) invokes event2 actions.
/// A missing graph is not an empty native list. Only the admitted empty
/// template or the complete original event map can prove that branch empty.
pub(crate) fn trigger_actions_empty(template: &str) -> bool {
    if template.is_empty() || template == "empty" { return true; }
    let Some(info) = crate::prefab::template_info(template) else { return false; };
    let Some(events) = info.body.as_ref().and_then(|body|body["eventToActions"].as_object()) else { return false; };
    match events.get("ON_BUFF_TRIGGER") {
        None | Some(serde_json::Value::Null) => true,
        Some(serde_json::Value::Array(actions)) => actions.is_empty(),
        _ => false,
    }
}

/// Buff.Reset C L340-381 / Blackboard.TryGetInt:
/// IMMEDIATELY sets count zero without reading trig_cnt. Other modes read
/// the signed int via the existing binary32/truncation blackboard contract.
pub(crate) fn bound_count(
    trigger: Option<(i64, i64, f64, bool, f64)>,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<i32, String> {
    let Some((life, count, ..)) = trigger else { return Ok(0); };
    let default = match life { 1 => count, 2 => -1, _ => return Err(format!("Buff.Reset unknown triggerLifeType {life}")) };
    if let Some(value) = bb("trig_cnt") {
        let value = value as f32;
        if !value.is_finite() || !(-2_147_483_648.0..2_147_483_648.0).contains(&value) {
            return Err("Buff.Reset trig_cnt float-to-int boundary unhosted".into());
        }
        return Ok(value.trunc() as i32);
    }
    default.try_into().map_err(|_| "Buff.Reset triggerCnt outside int32".into())
}

pub(crate) fn table_count(value: &serde_json::Value) -> Result<i32, String> {
    let life = value["triggerLifeType"].as_i64().ok_or("Buff.Reset table triggerLifeType missing")?;
    if life == 0 { return Ok(0); }
    let count = if life == 2 { -1 } else {
        value["triggerCnt"].as_i64().ok_or("Buff.Reset table triggerCnt missing")?
    };
    // This entry point constructs a standalone table spec (no creator
    // blackboard argument). Its own serialized blackboard still wins.
    let bb = value["blackboard"].as_array().ok_or("Buff.Reset table blackboard input missing")?;
    let mut override_count = None;
    for entry in bb {
        if entry["key"].as_str().is_some_and(|key| key.eq_ignore_ascii_case("trig_cnt")) {
            override_count = Some(entry["value"].as_f64().ok_or("Buff.Reset trig_cnt numeric input missing")?);
            break;
        }
    }
    bound_count(Some((life, count, 0.0, false, 0.0)), &|_| override_count)
}

/// Asset input only: missing/conflicting audio is not silently a null signal.
fn require_audio(key: &str) -> Result<(), String> {
    static INPUT: OnceLock<BTreeMap<String, Option<String>>> = OnceLock::new();
    let input = INPUT.get_or_init(|| {
        let data: serde_json::Value = serde_json::from_str(crate::rule_data_str!("buff_trigger_audio.json"))
            .expect("generated BuffData audio JSON");
        serde_json::from_value(data["audio"].clone()).expect("generated BuffData audio map")
    });
    match input.get(key).and_then(Option::as_deref) {
        Some("") => Ok(()),
        Some(_) => Err(format!("Buff {key}: OnBuffTrigger06010488 nonempty audio/voice Host pending (A-9308)")),
        None => Err(format!("Buff {key}: OnBuffTrigger06010488 audio source missing/conflicting (A-9308)")),
    }
}

impl<S: Sink> Battle<S> {
    /// Entity.TriggerBuffByKeys raw C L38-45 / TriggerAll raw C L38-45:
    /// forward to the real owner's container. BuffContainer ARM
    /// L53-149 returns on the first *successful* Trigger, not first key.
    /// BuffContainer ARM L135-150 ORs results without short circuit.
    pub(crate) fn trigger_buffs_by_keys(
        &mut self, owner: Uid, keys: &[String], excluded: Option<BuffUid>, force: bool, all: bool,
    ) -> Result<bool, String> {
        if owner as usize >= self.world.len() { return Err("TriggerBuffByKeys owner unregistered".into()); }
        // The existing source-bound container supplies its stable cached
        // iteration and native priority order, including nested mutations.
        let guard = self.buffs.owner_event_iter(owner);
        let mut result = false;
        for id in guard.iter() {
            let inst = self.buffs.insts[id as usize];
            let key = &self.buffs.specs[inst.spec as usize].key;
            if keys.contains(key) && Some(id) != excluded {
                let triggered = self.trigger_buff(id, force)?;
                result |= triggered;
                if triggered && !all { return Ok(true); }
            }
        }
        Ok(result)
    }

    /// Buff.Trigger raw C L41-51 / OnTrigger raw C L40-54.
    /// A manual trigger does not test/reset the timer. Force bypasses only
    /// count zero; it never bypasses a finished/disabled instance.
    pub(crate) fn trigger_buff(&mut self, id: BuffUid, force: bool) -> Result<bool, String> {
        let inst = *self.buffs.insts.get(id as usize).ok_or("Trigger Buff instance unregistered")?;
        if inst.finished || !inst.enabled { return Ok(false); }
        let count = inst.trigger_count.ok_or_else(|| self.buffs.specs[inst.spec as usize]
            .trigger_count.as_ref().err().cloned().unwrap_or_else(|| "Buff trigger count producer missing".into()))?;
        if count == 0 && !force { return Ok(false); }
        let spec = &self.buffs.specs[inst.spec as usize];
        let key = spec.key.clone();
        if spec.graph.is_none() && !spec.trigger_actions_known_empty {
            return Err(format!("Buff {key}: ON_BUFF_TRIGGER graph/empty-action source proof missing (A-9308)"));
        }
        // Validate unavailable Host input before running an action graph;
        // a missing dependency is not native Trigger(false) or a fallback.
        require_audio(&key)?;
        self.buffs.insts[id as usize].triggerable = count > 1;
        let epoch = self.node_refusal_epoch;
        self.run_buff_graph(id, crate::nodes::Ev::BuffTrigger);
        if self.node_refusal_epoch != epoch { return Err(format!("Buff {key}: ON_BUFF_TRIGGER dependency refused")); }

        // Entity.OnBuffTrigger raw C L46-64 emits owner event18 before
        // the count decrement. This presentation bridge records its real
        // buff identity. Nonempty audio is refused above, never dropped.
        if self.events == crate::battle::EventLevel::Render {
            let owner = self.world.uref(inst.owner);
            self.emit(crate::event::Kind::BuffTrigger, Some(owner), None, || crate::event::Payload::Raw {
                logic: serde_json::json!({"event":18,"buff":id,"key":key}).as_object().unwrap().clone(),
                pre: Default::default(), post: Default::default(),
            });
        }
        // Re-read after the actions/callback: a nested trigger can already
        // have consumed this count. Infinite/zero counts never decrement.
        if let Some(n) = self.buffs.insts[id as usize].trigger_count.as_mut() {
            if *n > 0 { *n -= 1; }
            if let Some(old) = self.buff_trigger_counts.get_mut(&id) {
                if *n >= 0 { *old = *n as u32; }
            }
        }
        Ok(true)
    }
}
