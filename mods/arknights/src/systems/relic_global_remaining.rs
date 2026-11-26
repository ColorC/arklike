//! [STUB GlobalBuff] Shared literal consumers for remaining global relics.
use crate::{
    battle::Battle, buff::BuffUid, event::Sink, fp::Fp, nodes::Ev, relic::Bb, systems::nodes::Ctx,
};
impl<S: Sink> Battle<S> {
    pub(crate) fn run_relic_remaining(
        &mut self,
        b: BuffUid,
        key: &str,
        bb: &Bb,
        ev: Ev,
        _cx: &Ctx,
    ) -> Option<bool> {
        if let Some(result) = self.run_relic_spatial_event(b, key, bb, ev, _cx) {
            return Some(result);
        }
        if let Some(result) = self.run_relic_remaining_events(b, key, bb, ev, _cx) {
            return Some(result);
        }
        if !crate::relic_global_remaining::custom_mods(key) {
            return None;
        }
        if ev != Ev::BuffStart {
            return Some(true);
        }
        if key == "enemy_lighter" {
            self.relic_buff_event_runtime
                .states
                .get_mut(&b)
                .unwrap()
                .mark = Fp::from_data(bb.num("mass_level").unwrap());
            return Some(true);
        }
        if key.contains("host_in") {
            let zone = self.relic_buff_event_runtime.meta.get("zoneType");
            let active = zone
                .and_then(serde_json::Value::as_str)
                .map(|s| s == "SP")
                .or_else(|| zone.and_then(serde_json::Value::as_i64).map(|v| v == 1));
            if active != Some(true) {
                if active.is_none() {
                    self.refuse(
                        crate::backend::Mech::RelicRowRefused,
                        "meta.zoneType required".into(),
                    );
                }
                self.remove_buff(b, "candle_host_outside_sp");
                return Some(false);
            }
        }
        let owner = self.buffs.insts[b as usize].owner;
        let Some(op) = self.world.op[owner as usize].as_ref() else {
            self.remove_buff(b, "candle_non_character");
            return Some(false);
        };
        let id = &self.ops[op.template as usize].char_id;
        let field = if key.contains("host_in") {
            "candleHolderHostList"
        } else {
            "candleHolderCharList"
        };
        let members = self
            .relic_buff_event_runtime
            .meta
            .get(field)
            .and_then(serde_json::Value::as_array);
        let Some(members) = members else {
            self.refuse(
                crate::backend::Mech::RelicRowRefused,
                format!("[STUB GlobalBuff] meta.{field} required"),
            );
            self.remove_buff(b, "candle_input_missing");
            return Some(false);
        };
        if !members
            .iter()
            .any(|v| v.as_str().or_else(|| v["charId"].as_str()) == Some(id))
        {
            self.remove_buff(b, "not_candle_holder");
            return Some(false);
        }
        Some(true)
    }
}
