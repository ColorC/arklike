//! [STUB DCardBuff] Installed card rules, read by ordinary deployment/cost/slot paths.
use crate::{battle::Battle, event::Sink, relic_remaining::Plan};
#[derive(Default)]
pub(crate) struct Runtime {
    pub plans: Vec<Plan>,
    changes: Vec<Change>,
    pub layers: Vec<super::relic_remaining_layers::Host>,
    pub misc: Vec<super::relic_remaining_misc::Host>,
    pub departed: Option<String>,
    pub cards: std::collections::BTreeMap<String, u32>,
    pub device_respawn: std::collections::BTreeMap<u32, Fp>,
}
impl<S: Sink> Battle<S> {
    pub fn install_remaining_relic(&mut self, p: &Plan) {
        self.remaining_install_misc(p);
        self.remaining_install_layer(p);
        self.remaining_prepare(p);
        self.relic_rest.plans.push(p.clone());
        self.dynamic_reconcile_occupancy();
    }
    pub fn remove_remaining_relic(&mut self, key: &str) {
        self.remaining_restore_data(key);
        self.remaining_remove_assets(key);
        self.remaining_remove_misc(key);
        self.remaining_remove_layers(key);
        self.remaining_restore(key);
        self.relic_rest.plans.retain(|p| p.key != key);
        self.dynamic_reconcile_occupancy();
    }
    pub fn remaining_card_cost_options(&self,ti:usize)->crate::native_card_cost::RuntimeCostModifier{
        let mut options=crate::native_card_cost::RuntimeCostModifier::default();
        let used=self.cards.get(ti).is_some_and(|c|c.mult_cnt>0||c.on_field.is_some());
        for p in &self.relic_rest.plans{options.accumulate(p.cost_options(&self.ops[ti],used));}
        options
    }
    pub fn remaining_card_cost(&self,ti:usize,raw:i64)->i64{self.native_spawn_token_cost(None,ti,raw)}
    pub(crate) fn remaining_slotless(&self, ti: usize) -> bool {
        let t = &self.ops[ti];
        self.relic_rest
            .plans
            .iter()
            .any(|p| p.key=="deck_card_buff"&&p.bb.num("dont_occupy_deploy_cnt")==Some(1.)&&p.matches(t))
    }
    pub(crate) fn remaining_token_slotless(&self, id: &str) -> bool {
        self.relic_rest
            .plans
            .iter()
            .any(|p| p.slotless(id, "TOKEN", "", true))
    }
}

use crate::{
    attributes::{Attr, FormulaItem},
    buff::{BuffSpec, SourceKind},
    fp::Fp,
};
struct Change {
    key: String,
    ti: usize,
    cost: i64,
    respawn: i64,
    respawn_data: Option<i64>,
    sp: Option<Fp>,
    atk: Fp,
    spec: Option<u32>,
}
impl<S: Sink> Battle<S> {
    fn remaining_prepare(&mut self, p: &Plan) {
        let k = p.key.as_str();
        if !matches!(
            k,
            "char_random_target_attribute"
                | "layer_char_random_target_attribute"
                | "char_random_target_attribute_random_multi"
                | "char_specific_target_attribute_cost"
                | "char_squad_attribute_mul_ex"
                | "misc_shuffle_deck_cost"
                | "misc_shuffle_deck_atk"
                | "char_attribute_add"
                | "layer_char_attribute_mul"
                | "layer_char_attribute_final_scaler"
        ) {
            return;
        }
        let mut hit: Vec<_> = (0..self.n_squad)
            .filter(|&i| p.matches(&self.ops[i]))
            .collect();
        let distinct = hit
            .iter()
            .map(|&i| self.ops[i].profession.clone())
            .collect::<std::collections::BTreeSet<_>>()
            .len() as f64;
        if k == "char_specific_target_attribute_cost" {
            if let Some(max) = hit.iter().map(|&i| self.ops[i].cost).max() {
                hit.retain(|&i| self.ops[i].cost == max);
            }
        }
        if !matches!(
            k,
            "char_squad_attribute_mul_ex"
                | "char_attribute_add"
                | "layer_char_attribute_mul"
                | "layer_char_attribute_final_scaler"
        ) {
            // [STUB CRandomTargetAttribute] Unspecified draw/tie order: sample without
            // replacement using the ordinary snapshot-seeded battle random stream.
            for i in (1..hit.len()).rev() {
                let j = self.roll_index(i + 1);
                hit.swap(i, j);
            }
            if k.contains("target_attribute") {
                hit.truncate((p.bb.num("cnt").unwrap_or(1.) as usize).min(hit.len()));
            }
        }
        let costs: Vec<_> = hit.iter().map(|&i| self.ops[i].cost).collect();
        let atks: Vec<_> = hit.iter().map(|&i| self.ops[i].atk).collect();
        let originals: Vec<_> = self.ops.iter().map(|t| (t.cost, t.atk)).collect();
        let destinations: Vec<_> = (0..self.n_squad)
            .filter(|&i| p.matches(&self.ops[i]))
            .collect();
        for (position, &selected) in hit.iter().enumerate() {
            let ti = if k.starts_with("misc_shuffle") {
                destinations[position]
            } else {
                selected
            };
            let t = &self.ops[ti];
            let mut ch = Change {
                key: p.key.clone(),
                ti,
                cost: originals[ti].0,
                respawn: t.respawn_time,
                respawn_data: t.respawn_time_data,
                sp: t.skill.as_ref().map(|s| s.init_sp),
                atk: originals[ti].1,
                spec: None,
            };
            if k == "misc_shuffle_deck_cost" {
                self.ops[ti].cost = costs[position];
            } else if k == "misc_shuffle_deck_atk" {
                self.ops[ti].atk = atks[position];
            } else {
                let factor = if k == "layer_char_random_target_attribute" {
                    if p.bb.text("effect") == Some("rogue_4_relic_fight_4") {
                        p.layer.clamp(1, 10)
                    } else {
                        p.layer.max(1)
                    }
                } else {
                    1
                } as f64;
                let mut mods = Vec::new();
                if matches!(
                    k,
                    "char_attribute_add"
                        | "layer_char_attribute_mul"
                        | "layer_char_attribute_final_scaler"
                ) {
                    let scale = if k == "layer_char_attribute_mul" {
                        p.layer.clamp(0, 15) as f64
                    } else if k == "layer_char_attribute_final_scaler" {
                        (p.layer
                            + p.bb.num("roguelike_final_scale_layer_first").unwrap_or(0.) as i64)
                            .clamp(0, 6) as f64
                    } else {
                        1.
                    };
                    let item = if k == "char_attribute_add" {
                        FormulaItem::BaseAddition
                    } else {
                        FormulaItem::BaseMultiplier
                    };
                    for (name, v, _) in &p.bb.items {
                        if name == "respawn_time" {
                            let old = self.ops[ti]
                                .respawn_time_data
                                .unwrap_or(self.ops[ti].respawn_time)
                                as f64;
                            let value = if k == "char_attribute_add" {
                                old + v
                            } else {
                                old * (1. + v * scale)
                            };
                            self.ops[ti].respawn_time = value.round().max(0.) as i64;
                            self.ops[ti].respawn_time_data = Some(self.ops[ti].respawn_time);
                        } else if name == "cost" {
                            self.ops[ti].cost = (self.ops[ti].cost + *v as i64).max(0);
                        } else if let Some(a) = Attr::from_bb_key(name) {
                            mods.push((a, item, Fp::from_data(v * scale)));
                        }
                    }
                }
                for (name, v, _) in &p.bb.items {
                    let (item, attr) = if let Some(a) = name.strip_prefix("multiplier@") {
                        (FormulaItem::BaseMultiplier, a)
                    } else if let Some(a) = name.strip_prefix("addition@") {
                        (FormulaItem::BaseAddition, a)
                    } else if k == "char_squad_attribute_mul_ex"
                        && Attr::from_bb_key(name).is_some()
                    {
                        (FormulaItem::BaseMultiplier, name.as_str())
                    } else {
                        continue;
                    };
                    let value = *v
                        * factor
                        * if k == "char_squad_attribute_mul_ex" {
                            distinct
                        } else {
                            1.
                        };
                    if attr == "cost" {
                        self.ops[ti].cost = if item == FormulaItem::BaseAddition {
                            (self.ops[ti].cost + value as i64).max(0)
                        } else {
                            (self.ops[ti].cost as f64 * (1. + value)).round() as i64
                        };
                    } else if let Some(a) = Attr::from_bb_key(attr) {
                        mods.push((a, item, Fp::from_data(value)));
                    }
                }
                if k == "char_random_target_attribute_random_multi" {
                    for a in ["cost", "respawn_time"] {
                        if let (Some(lo), Some(hi)) = (
                            p.bb.num(&format!("lower_bound@{a}")),
                            p.bb.num(&format!("upper_bound@{a}")),
                        ) {
                            self.rng_rolls += 1;
                            let scale = 1. + lo + (hi - lo) * self.rng.next_f64();
                            let t = &mut self.ops[ti];
                            if a == "cost" {
                                t.cost = (t.cost as f64 * scale).round().max(0.) as i64;
                            } else {
                                let v = (t.respawn_time_data.unwrap_or(t.respawn_time) as f64
                                    * scale)
                                    .round() as i64;
                                t.respawn_time = v;
                                t.respawn_time_data = Some(v);
                            }
                        }
                    }
                }
                if let Some(sp) = p.bb.num("sp") {
                    if let Some(sk) = self.ops[ti].skill.as_mut() {
                        sk.init_sp = sk.init_sp.mul(Fp::from_data(1. + sp));
                    }
                }
                if !mods.is_empty() {
                    let mut spec = BuffSpec::simple(
                        format!("remaining:{}:{ti}", p.key),
                        SourceKind::Relic,
                        None,
                        mods,
                    );
                    spec.override_key.clear();
                    let id = self.buffs.register(spec);
                    self.relic_op_specs.resize_with(self.ops.len(), Vec::new);
                    self.relic_op_specs[ti].push(id);
                    ch.spec = Some(id);
                    for u in self.live_ops.clone() {
                        if self.world.alive[u as usize]
                            && self.world.op[u as usize]
                                .as_ref()
                                .is_some_and(|o| o.template as usize == ti)
                        {
                            self.add_buff(id, u, None);
                        }
                    }
                }
            }
            self.relic_rest.changes.push(ch);
        }
    }
    fn remaining_restore(&mut self, key: &str) {
        let changes = std::mem::take(&mut self.relic_rest.changes);
        for ch in changes.into_iter().rev() {
            if ch.key != key {
                self.relic_rest.changes.push(ch);
                continue;
            }
            let t = &mut self.ops[ch.ti];
            t.cost = ch.cost;
            t.atk = ch.atk;
            t.respawn_time = ch.respawn;
            t.respawn_time_data = ch.respawn_data;
            if let (Some(sk), Some(sp)) = (&mut t.skill, ch.sp) {
                sk.init_sp = sp;
            }
            if let Some(spec) = ch.spec {
                self.relic_op_specs[ch.ti].retain(|&s| s != spec);
                let buffs: Vec<_> = self
                    .buffs
                    .insts
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| !b.finished && b.spec == spec)
                    .map(|(i, _)| i as u32)
                    .collect();
                for b in buffs {
                    self.remove_buff(b, "remaining_unloaded");
                }
            }
        }
    }
}
