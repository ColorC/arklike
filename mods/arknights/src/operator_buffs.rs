//! Fan operator buffs (data): buff rows an operator holds on the field, the
//! way a native relic dynamic ability lives on the character it was given to
//! (`CDynamicAbilityNew.DoPreProcess` adds `{key, blackboard}` to the
//! character's `runtimeData.dynamicAbilities`; the unit carries it from its
//! birth). Native dynamic abilities are prefabs the engine does not have;
//! here the row names the buff itself:
//!   `operatorBuffs: [{"char": "<charId>", "buffs": [<buff row> | "<buff_table key>"]}]`
//! A row is a fan buff row (`fan_buff.rs`): attributes / abnormal flags, the
//! C5 fields, or `templateKey` = a native buff template with its blackboard
//! (bound as on a prefab, operator side). Every deployment of that
//! character gets the rows right after its common abilities attach
//! (`Unit.OnBorn`), source = the operator itself; they go with the unit.
//! A row that does not compile is refused (`operator buff <char>#<n>: why`)
//! and the others still apply. No input: nothing runs.
//!
//! `abilities: [{"fromChar": "<charId>", "talentIndex": <0-based>, "candidate": <talent candidate>}]`
//! gives the character another operator's talent: the candidate (character_table talent candidate, its
//! blackboard possibly overridden) compiles with `fromChar`'s prefab talent objects exactly as that
//! operator's own talent does (`opcomp::compile_talent`), and the resulting components join the
//! character's template components before battle components are registered, so they attach, aura and
//! toggle the way the original talent does. One that does not compile is refused
//! (`operator ability <char>#<n>: why`).
//!
//! An `abilities` entry `{"class": "PassiveAttachmentAbility", "opts": {...}, "blackboard": [...], "buffs": [...]}`
//! is that native ability object written in data: `opts` holds its own fields (`_targetFamilyMask`, `_probKey`,
//! and `_targetValidator` as the validator object itself, `{"class":.., "_targetOptions": {..}}`), the
//! blackboard is the one `_probKey` reads, and `buffs` are its `_additiveActiveBuffs` as buff rows (the same
//! rows as `buffs` above). Every hit of the character's attack family gate (`component::attach_gate`) adds
//! them to the hit target, source = the operator.
use crate::battle::Battle;
use crate::buff::{SourceKind, SpecId};
use crate::event::Sink;
use crate::world::Uid;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct OperatorBuffs {
    pub char: String,
    #[serde(default)]
    pub buffs: Vec<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abilities: Vec<Value>,
}

#[derive(Clone, Debug, Default)]
pub struct OperatorBuffRt {
    by_char: BTreeMap<String, Vec<SpecId>>,
    attach: BTreeMap<String, Vec<(std::sync::Arc<crate::component::AttachGate>, Vec<SpecId>)>>,
    /// Authored BuffWhenCastOnSameTarget abilities by character: (_buffsWhenCastOnSameTarget,
    /// _buffsWhenSwitchTarget) row specs.
    same_target: BTreeMap<String, Vec<(Vec<SpecId>, Vec<SpecId>)>>,
    /// m_validCastTarget per (caster, ability index of its character).
    last_cast: BTreeMap<(Uid, usize), Uid>,
}

impl<S: Sink> Battle<S> {
    /// Battle construction: compile every row once.
    pub(crate) fn init_operator_buffs(&mut self, data: &crate::data::GameData, snap: &crate::snapshot::Snapshot) {
        for set in &snap.operator_buffs {
            for (n, b) in set.buffs.iter().enumerate() {
                let row = match b {
                    Value::String(k) => data.buff_table.get(k).cloned(),
                    v @ Value::Object(_) => Some(v.clone()),
                    _ => None,
                };
                let made = match row {
                    Some(row) => self.fan_row_spec(&row, None, SourceKind::Relic, false),
                    None => Err(format!("buff {b}: key or buff_table row expected")),
                };
                match made {
                    Ok(s) => {
                        let id = self.buffs.register(s);
                        self.operator_buffs.by_char.entry(set.char.clone()).or_default().push(id);
                    }
                    Err(e) => self.refuse(crate::backend::Mech::Component, format!("operator buff {}#{n}: {e}", set.char)),
                }
            }
        }
    }

    /// Battle construction, before `register_comp_specs`: the talents given by `abilities` join the
    /// character's template components.
    pub(crate) fn attach_operator_abilities(&mut self, snap: &crate::snapshot::Snapshot) {
        for set in &snap.operator_buffs {
            for (n, a) in set.abilities.iter().enumerate() {
                if a["class"] == "BuffWhenCastOnSameTarget" {
                    match self.authored_same_target(a) {
                        Ok(x) => self.operator_buffs.same_target.entry(set.char.clone()).or_default().push(x),
                        Err(e) => self.refuse(crate::backend::Mech::Component, format!("operator ability {}#{n}: {e}", set.char)),
                    }
                    continue;
                }
                if a.get("class").is_some() {
                    match self.authored_attachment(a) {
                        Ok(x) => self.operator_buffs.attach.entry(set.char.clone()).or_default().push(x),
                        Err(e) => self.refuse(crate::backend::Mech::Component, format!("operator ability {}#{n}: {e}", set.char)),
                    }
                    continue;
                }
                let made = (|| -> Result<Vec<crate::component::CAbility>, String> {
                    let from = a["fromChar"].as_str().ok_or("fromChar missing")?;
                    let index = a["talentIndex"].as_u64().ok_or("talentIndex missing")? as usize;
                    if !a["candidate"].is_object() {
                        return Err("candidate missing".into());
                    }
                    let plan = crate::opcomp::compile_talent(&a["candidate"], from, index, None).ok_or_else(|| format!("{from} talent {index}: no prefab talent objects"))??;
                    if plan.range_override.is_some() {
                        return Err(format!("{from} talent {index}: talent default range override host pending"));
                    }
                    Ok(plan.abilities)
                })();
                match made {
                    Ok(abilities) => {
                        let mut hit = false;
                        for t in self.ops.iter_mut().filter(|t| t.char_id == set.char) {
                            t.comp_talents.extend(abilities.iter().cloned());
                            hit = true;
                        }
                        if !hit {
                            self.refuse(crate::backend::Mech::Component, format!("operator ability {}#{n}: character not in the squad", set.char));
                        }
                    }
                    Err(e) => self.refuse(crate::backend::Mech::Component, format!("operator ability {}#{n}: {e}", set.char)),
                }
            }
        }
    }

    pub(crate) fn authored_attachment(&mut self, a: &Value) -> Result<(std::sync::Arc<crate::component::AttachGate>, Vec<SpecId>), String> {
        if a["class"] != "PassiveAttachmentAbility" {
            return Err(format!("authored ability class {}", a["class"]));
        }
        let mut opts = a["opts"].as_object().cloned().ok_or("opts missing")?;
        let mut prefab = crate::prefab::EnemyPrefab::default();
        // An authored validator is a prefab validator object written inline: `class` (default TargetValidator)
        // plus its fields; MultiTargetValidator `_validators` / `_invertedValidators` hold inline children the
        // same way. Each becomes a validator component of the ability's prefab, referenced by `$ref` as a
        // native prefab references it.
        fn place(prefab: &mut crate::prefab::EnemyPrefab, path: String, v: &Value) -> Result<Value, String> {
            let mut v = v.as_object().cloned().ok_or("validator object expected")?;
            let class = v.remove("class").and_then(|c| c.as_str().map(str::to_string)).unwrap_or_else(|| "TargetValidator".into());
            for key in ["_validators", "_invertedValidators"] {
                if let Some(list) = v.get(key).cloned() {
                    let list = list.as_array().ok_or_else(|| format!("{key} list expected"))?;
                    let refs = list.iter().enumerate().map(|(i, c)| place(prefab, format!("{path}/{key}{i}"), c)).collect::<Result<Vec<_>, _>>()?;
                    v.insert(key.into(), Value::Array(refs));
                }
            }
            prefab.comps.push(crate::prefab::Comp { path: path.clone(), kind: "validator".into(), class: class.clone(), opts: v.into_iter().collect(), ..Default::default() });
            Ok(serde_json::json!({"$ref": format!("{path}#{class}")}))
        }
        if let Some(v) = opts.remove("_targetValidator").filter(|v| !v.is_null()) {
            let r = place(&mut prefab, "$attach".into(), &v)?;
            opts.insert("_targetValidator".into(), r);
        }
        let comp = crate::prefab::Comp { path: "$attach".into(), kind: "ability".into(), class: "PassiveAttachmentAbility".into(), opts: opts.into_iter().collect(), ..Default::default() };
        let board: Vec<(String, f64)> = a["blackboard"].as_array().into_iter().flatten()
            .filter_map(|e| Some((e["key"].as_str()?.to_string(), e["value"].as_f64()?))).collect();
        let gate = crate::component::attach_gate(&prefab, &comp, &|k| board.iter().find(|x| x.0 == k).map(|x| x.1), true)?;
        let rows = a["buffs"].as_array().filter(|r| !r.is_empty()).ok_or("buffs missing")?;
        Ok((std::sync::Arc::new(gate), self.authored_rows(rows)?))
    }

    /// An authored ability's BuffData list as fan buff rows (registered specs).
    fn authored_rows(&mut self, rows: &[Value]) -> Result<Vec<SpecId>, String> {
        let mut specs = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            // BuffData.lifeTimeType LIMITED (1): the row lasts `lifeTime`, or its `durationKey` read off its own
            // blackboard; INFINITY (2) and IMMEDIATELY (0) keep the row's own handling.
            let life = match row["lifeTimeType"].as_i64().map(|v| v & 0xFF) {
                Some(1) => {
                    let key = row["durationKey"].as_str().filter(|k| !k.is_empty());
                    let v = match key {
                        Some(k) => row["blackboard"].as_array().into_iter().flatten().find(|e| e["key"] == k).and_then(|e| e["value"].as_f64())
                            .ok_or_else(|| format!("buff #{i}: durationKey {k} not on its blackboard"))?,
                        None => row["lifeTime"].as_f64().filter(|v| *v > 0.0).ok_or_else(|| format!("buff #{i}: LIMITED without lifeTime"))?,
                    };
                    Some(crate::fp::Fp::from_data(v))
                }
                _ => None,
            };
            let s = self.fan_row_spec(row, life, SourceKind::Relic, false).map_err(|e| format!("buff #{i}: {e}"))?;
            specs.push(self.buffs.register(s));
        }
        Ok(specs)
    }

    /// `{"class": "BuffWhenCastOnSameTarget", "buffsWhenCastOnSameTarget": [rows], "buffsWhenSwitchTarget": [rows]}`:
    /// that native attack behaviour written in data (enemy_1528_manfri carries it on its Attack ability).
    pub(crate) fn authored_same_target(&mut self, a: &Value) -> Result<(Vec<SpecId>, Vec<SpecId>), String> {
        let list = |k: &str| a[k].as_array().cloned().unwrap_or_default();
        let (same, switch) = (list("buffsWhenCastOnSameTarget"), list("buffsWhenSwitchTarget"));
        if same.is_empty() && switch.is_empty() {
            return Err("BuffWhenCastOnSameTarget without buffs".into());
        }
        Ok((self.authored_rows(&same).map_err(|e| format!("same target {e}"))?, self.authored_rows(&switch).map_err(|e| format!("switch target {e}"))?))
    }

    /// BuffWhenCastOnSameTarget.OnEvent, event 4 of the caster's attack ability, once per
    /// cast: more than one cast target -> nothing (the native logs an error and returns); otherwise
    /// m_lastCastTarget = m_validCastTarget, m_validCastTarget = castTargets[0] (none when empty), and the
    /// owner gets `_buffsWhenCastOnSameTarget` when the two are equal, else `_buffsWhenSwitchTarget`
    /// (Entity.AddBuffs, source = the owner). The first cast compares against nothing: a switch.
    pub(crate) fn operator_cast_on_same_target(&mut self, src: Uid, target: Option<Uid>, cast_targets: usize) {
        if self.operator_buffs.same_target.is_empty() || cast_targets > 1 {
            return;
        }
        let Some(op) = self.world.op[src as usize].as_ref() else { return };
        let Some(list) = self.operator_buffs.same_target.get(&self.ops[op.template as usize].char_id).cloned() else { return };
        for (i, (same, switch)) in list.into_iter().enumerate() {
            let last = match target {
                Some(t) => self.operator_buffs.last_cast.insert((src, i), t),
                None => self.operator_buffs.last_cast.remove(&(src, i)),
            };
            let specs = if last.is_some() && last == target { same } else { switch };
            for s in specs {
                if !self.world.alive[src as usize] {
                    return;
                }
                self.add_buff(s, src, Some(src));
            }
        }
    }

    /// A hit of `src`'s family `family` on `target`: the authored attachments of `src`'s character.
    pub(crate) fn operator_attachments_hit(&mut self, src: Uid, target: Uid, family: u8) {
        if self.operator_buffs.attach.is_empty() {
            return;
        }
        let Some(op) = self.world.op[src as usize].as_ref() else { return };
        let Some(list) = self.operator_buffs.attach.get(&self.ops[op.template as usize].char_id).cloned() else { return };
        for (gate, specs) in list {
            if !self.world.alive[target as usize] {
                return;
            }
            if !self.attach_gate_passes(src, target, &gate, family) {
                continue;
            }
            for s in specs {
                self.add_buff(s, target, Some(src));
            }
        }
    }

    /// One deployment of `uid`: its character's rows.
    pub(crate) fn operator_buffs_born(&mut self, uid: Uid) {
        if self.operator_buffs.by_char.is_empty() {
            return;
        }
        let Some(op) = self.world.op[uid as usize].as_ref() else { return };
        let Some(specs) = self.operator_buffs.by_char.get(&self.ops[op.template as usize].char_id).cloned() else { return };
        for s in specs {
            self.add_buff(s, uid, Some(uid));
        }
    }
}
