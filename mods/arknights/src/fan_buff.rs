//! Fan buff row extensions: fields of a buff_table row that the original
//! rows cannot express. Native counterparts are blackboard-driven buff
//! templates (`damage_scale`, `heal_scale`) or prefab components
//! (`SelfSelectorInCertainCondition` gating Withdraw) bound to specific
//! prefabs; fan rows carry the effect directly:
//!   `damageTakenScale` -- damage the holder takes (1.3 = 30% vulnerable)
//!   `damageDealtScale` -- damage the holder deals
//!   `healReceivedScale` -- heals the holder receives (0.7 = -30%)
//!   `forbidRetreat` -- the holder cannot be withdrawn by the player
//!   `stackCap` -- at most this many enabled instances of the key
//!                          contribute modifiers (BuffSpec.max_valid_stack);
//!                          with `disableOverride` every add is its own
//!                          instance with its own timer
//! A row whose `templateKey` names a native buff template (not empty /
//! `empty`) is bound by the native prefab path (`prefab::buff_of` ->
//! `component::bind_buff` -> `spec_of`, as prefab child buffs are), so the
//! template's node graph runs with the row's `blackboard` -- e.g. the
//! summon template `enemy_dhdcr_summon` with `cnt` / `enemy_key`; the fan
//! fields above are copied onto that spec (`fan_row_spec`).
//! A row may instead carry the template body itself: `eventToActions` in the
//! native BuffTemplate form (lists of `Battle.Action.Nodes+*`), with
//! no `templateKey`; it binds the same way (`fan_templates::inline`), so its
//! nodes and events pass the same interpreter and the same fan-only door.
//! Each enabled, unfinished instance applies once (factors multiply). The
//! damage factors sit in the target-side scale chain after the packet's own
//! scales (a SKIP packet keeps only the taken factor); the heal factor beside
//! `healing_received_scale`. Vanilla rows carry none, so the store flags stay
//! false and nothing is scanned.
use crate::battle::Battle;
use crate::event::Sink;
use crate::fp::Fp;
use crate::world::Uid;

pub(crate) const TAKEN: usize = 0;
pub(crate) const DEALT: usize = 1;
pub(crate) const HEAL: usize = 2;

/// The three factors of a buff_table row (ONE when absent).
pub(crate) fn row_scales(v: &serde_json::Value) -> Result<[Fp; 3], String> {
    let mut out = [Fp::ONE; 3];
    for (i, k) in ["damageTakenScale", "damageDealtScale", "healReceivedScale"].into_iter().enumerate() {
        match v.get(k) {
            None | Some(serde_json::Value::Null) => {}
            Some(x) => {
                let f = x.as_f64().filter(|f| *f >= 0.0).ok_or_else(|| format!("{k}: non-negative number expected"))?;
                out[i] = Fp::from_data(f);
            }
        }
    }
    Ok(out)
}

/// `damageTakenFrom` of a buff_table row (0 = any source).
pub(crate) fn taken_from(v: &serde_json::Value) -> Result<u8, String> {
    match v.get("damageTakenFrom").and_then(|x| if x.is_null() { None } else { Some(x) }) {
        None => Ok(0),
        Some(x) => match x.as_str() {
            Some("any") => Ok(0),
            Some("ranged") => Ok(1),
            Some("melee") => Ok(2),
            Some("device") => Ok(3),
            // Every packet but the holder's own (rule selfMaxHpRatio).
            Some("others") => Ok(4),
            _ => Err(format!("damageTakenFrom {x}: any / ranged / melee / device / others expected")),
        },
    }
}

impl<S: Sink> Battle<S> {
    /// Spec of a fan buff row (unit rules, extra slots): template rows bind
    /// natively; `enemy_owner`: the side the row's holders are on.
    pub(crate) fn fan_row_spec(&mut self, row: &serde_json::Value, life: Option<Fp>, kind: crate::buff::SourceKind, enemy_owner: bool) -> Result<crate::buff::BuffSpec, String> {
        let base = crate::buff::spec_from_buff_table_flags(row, life, kind, true)?;
        let inline;
        let mut t = row["templateKey"].as_str().unwrap_or("");
        if let Some(body) = row.get("eventToActions").filter(|v| !v.is_null()) {
            if !body.is_object() {
                return Err("eventToActions: object expected".into());
            }
            if !(t.is_empty() || t == "empty") {
                return Err(format!("eventToActions with templateKey {t}"));
            }
            inline = crate::fan_templates::inline(body);
            t = &inline;
        }
        if t.is_empty() || t == "empty" {
            return Ok(base);
        }
        // Prefab buffs encode lifeTimeType as 0 IMMEDIATELY / 1 LIMITED /
        // 2 INFINITY; a buff_table row's own encoding binds as INFINITY and
        // the caller's duration (`life`) then bounds it.
        let mut r = row.clone();
        r["templateKey"] = t.into();
        if let Some(o) = r.as_object_mut() {
            o.remove("eventToActions");
        }
        if !matches!(r["lifeTimeType"].as_i64(), Some(0..=2)) {
            r["lifeTimeType"] = 2.into();
        }
        // A buff_table row writes waitFirstTriggerInterval as a bool, a
        // prefab buff as 0 / 1 (`prefab::buff_of`).
        if let Some(w) = r["waitFirstTriggerInterval"].as_bool() {
            r["waitFirstTriggerInterval"] = i64::from(w).into();
        }
        let pb = crate::prefab::buff_of(&r);
        let bb = |k: &str| -> Option<f64> {
            row["blackboard"].as_array()?.iter().find(|e| e["key"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(k)))?["value"].as_f64()
        };
        let cb = crate::nodes::with_fan_row(|| crate::component::bind_buff(&pb, &bb, enemy_owner, true))?.ok_or_else(|| format!("{}: template {t} binds no lasting effect", pb.key))?;
        let mut s = crate::systems::components::spec_of(&cb, kind, &mut self.programs);
        if life.is_some() {
            s.life = life;
            s.finish_immediately = false;
        }
        s.side_any = base.side_any;
        s.fan_scale = base.fan_scale;
        s.fan_taken_from = base.fan_taken_from;
        s.forbid_retreat = base.forbid_retreat;
        s.fan_row = true;
        self.fan_rows_present = true;
        if row.get("stackCap").is_some() {
            s.max_valid_stack = base.max_valid_stack;
        }
        Ok(s)
    }

    fn fan_held(&self, owner: Uid, mut f: impl FnMut(&crate::buff::BuffSpec)) {
        if let Some(list) = self.buffs.by_owner.get(owner as usize) {
            for &b in list {
                let i = &self.buffs.insts[b as usize];
                if !i.finished && i.enabled {
                    f(&self.buffs.specs[i.spec as usize]);
                }
            }
        }
    }

    fn fan_scale_of(&self, owner: Uid, which: usize) -> Fp {
        let mut out = Fp::ONE;
        self.fan_held(owner, |s| {
            if s.fan_scale[which] != Fp::ONE {
                out = out.mul(s.fan_scale[which]);
            }
        });
        out
    }

    /// Damage packet factor: the source's dealt scale times the target's taken scale.
    pub(crate) fn fan_damage_scale(&self, src: Option<Uid>, dst: Uid) -> Fp {
        let charge = if self.unit_rules.charge_taken { self.unit_rule_taken_scale(dst) } else { Fp::ONE };
        if !self.buffs.fan_scales {
            return charge;
        }
        let dealt = src.map_or(Fp::ONE, |s| self.fan_scale_of(s, DEALT));
        dealt.mul(self.fan_taken_of(dst, src)).mul(charge)
    }

    /// The taken factors on `dst` whose `damageTakenFrom` admits `src`.
    fn fan_taken_of(&self, dst: Uid, src: Option<Uid>) -> Fp {
        // 1 ranged / 2 melee operator (its template), 3 a predefined device.
        let kind = src.map_or(0, |s| {
            let u = s as usize;
            if self.world.unit_meta[u].predefined {
                3
            } else {
                self.world.op[u].as_ref().map_or(0, |o| if self.ops[o.template as usize].melee { 2 } else { 1 })
            }
        });
        let mut out = Fp::ONE;
        self.fan_held(dst, |s| {
            let from = match s.fan_taken_from {
                0 => true,
                4 => src != Some(dst),
                f => f == kind,
            };
            if s.fan_scale[TAKEN] != Fp::ONE && from {
                out = out.mul(s.fan_scale[TAKEN]);
            }
        });
        out
    }

    /// Heal factor of the receiver.
    pub(crate) fn fan_heal_scale(&self, dst: Uid) -> Fp {
        if !self.buffs.fan_scales {
            return Fp::ONE;
        }
        self.fan_scale_of(dst, HEAL)
    }

    /// The unit holds a `forbidRetreat` buff.
    pub(crate) fn fan_forbid_retreat(&self, uid: Uid) -> bool {
        if !self.buffs.forbid_retreat {
            return false;
        }
        let mut on = false;
        self.fan_held(uid, |s| on |= s.forbid_retreat);
        on
    }
}
