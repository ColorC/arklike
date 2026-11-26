//! [STUB GBuffWithLayer/GBuffWithCondition] Literal layer/condition controllers.
//! The root maintains ordinary buffs, so leaving a region and unloading restores attributes.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, OverrideType, SourceKind},
    event::{Side, Sink},
    fp::Fp,
    relic_remaining::Plan,
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
pub(crate) struct Host {
    p: Plan,
    count: i64,
    held: BTreeMap<Uid, u32>,
    deployed: BTreeSet<Uid>,
}
impl<S: Sink> Battle<S> {
    pub(crate) fn remaining_install_layer(&mut self, p: &Plan) {
        if !matches!(
            p.key.as_str(),
            "global_buff_layer" | "global_buff_with_condition"
        ) {
            return;
        }
        self.relic_rest.layers.push(Host {
            p: p.clone(),
            count: p.layer.max(0),
            held: Default::default(),
            deployed: Default::default(),
        });
        self.tick_remaining_layers();
    }
    pub(crate) fn remaining_remove_layers(&mut self, key: &str) {
        let hosts = std::mem::take(&mut self.relic_rest.layers);
        for h in hosts {
            if h.p.key == key {
                for (_, b) in h.held {
                    self.remove_buff(b, "remaining_layer_unloaded");
                }
            } else {
                self.relic_rest.layers.push(h);
            }
        }
    }
    pub fn remaining_layer_count(&self, key: &str) -> Option<i64> {
        self.relic_rest
            .layers
            .iter()
            .find(|h| {
                h.p.bb
                    .text("key")
                    .is_some_and(|k| k.eq_ignore_ascii_case(key))
            })
            .map(|h| h.count)
    }
    pub(crate) fn remaining_layer_kill(&mut self, u: Uid, by: Option<Uid>, code: u8) {
        if !crate::world::finish::is_death(code) || self.world.side[u as usize] != Side::Enemy {
            return;
        }
        for h in &mut self.relic_rest.layers {
            let k = h.p.bb.text("key").unwrap_or("").to_ascii_lowercase();
            let earned = if k == "rogue6_relic_fight_63" {
                true
            } else if k == "rogue_2_relic_fight_131" {
                by.and_then(|s| self.world.op[s as usize].as_ref())
                    .is_some_and(|o| h.p.matches(&self.ops[o.template as usize]))
            } else {
                false
            };
            if earned {
                h.count = (h.count + 1).min(h.p.bb.num("max_stack_cnt").unwrap_or(999.) as i64);
                let counter = h.p.bb.text("run_counter").unwrap_or(&k).to_string();
                *self
                    .relic_buff_event_runtime
                    .counters
                    .entry(counter)
                    .or_default() += 1;
            }
        }
    }
    pub fn tick_remaining_layers(&mut self) {
        let mut hosts = std::mem::take(&mut self.relic_rest.layers);
        for h in &mut hosts {
            let p = &h.p;
            let bb = &p.bb;
            let k = bb.text("key").unwrap_or("").to_ascii_lowercase();
            let mut active = true;
            if p.key == "global_buff_with_condition" {
                let n = self.ops[..self.n_squad]
                    .iter()
                    .filter(|t| !matches!(t.profession.as_str(), "TOKEN" | "TRAP" | "NONE"))
                    .map(|t| &t.profession)
                    .collect::<BTreeSet<_>>()
                    .len() as f64;
                let limit = bb.num("profession").unwrap();
                active = match bb.text("compare") {
                    Some("LT") => n < limit,
                    Some("GE") => n >= limit,
                    _ => false,
                };
            }
            if k == "rogue_6_start_3" {
                active = h.count < bb.num("max_cnt").unwrap() as i64;
            }
            let enemy = p.key == "global_buff_with_condition"
                || matches!(
                    k.as_str(),
                    "rogue_1_encore_relic_c01" | "rogue_6_enemy_layer_multi" | "rogue_6_start_3"
                );
            let candidates = if enemy {
                self.live_hostiles()
            } else {
                self.live_ops.clone()
            };
            let mut wanted = BTreeMap::new();
            for u in candidates {
                if !active || !self.world.alive[u as usize] {
                    continue;
                }
                if !enemy && self.world.side[u as usize] != Side::Ally {
                    continue;
                }
                if enemy {
                    let Some(e) = self.world.enemy[u as usize] else {
                        continue;
                    };
                    let t = &self.level.enemies[e.template as usize];
                    if !p.sel.enemy_ok_tagged(&t.key, t.level_type, &t.filter_tags) {
                        continue;
                    }
                } else {
                    let Some(o) = &self.world.op[u as usize] else {
                        continue;
                    };
                    if !p.matches(&self.ops[o.template as usize]) {
                        continue;
                    }
                }
                if k == "rogue_5_relic_fight_14"
                    && !self
                        .level
                        .tile(World::cell_of(self.world.pos[u as usize]))
                        .is_some_and(|t| t.key.starts_with("tile_dygmny_"))
                {
                    continue;
                }
                if k.starts_with("rogue_5_character_") {
                    let id = self.world.op[u as usize]
                        .as_ref()
                        .map(|o| self.ops[o.template as usize].char_id.as_str())
                        .unwrap_or("");
                    let member = self
                        .relic_buff_event_runtime
                        .meta
                        .get("candleHolderCharList")
                        .and_then(serde_json::Value::as_array)
                        .is_some_and(|a| {
                            a.iter()
                                .any(|v| v.as_str().or_else(|| v["charId"].as_str()) == Some(id))
                        });
                    if !member {
                        continue;
                    }
                }
                let count = h
                    .count
                    .min(bb.num("max_stack_cnt").unwrap_or(4.) as i64)
                    .max(0) as f64;
                let mut mods = Vec::new();
                for a in [Attr::Atk, Attr::Def, Attr::MaxHp, Attr::AttackSpeed] {
                    if let Some(v) = bb.num(a.bb_key()) {
                        let (item, value) = if p.key == "global_buff_with_condition" {
                            (FormulaItem::FinalScaler, v)
                        } else {
                            match k.as_str() {
                                "rogue_1_encore_relic_c01" => (
                                    FormulaItem::FinalScaler,
                                    v + bb.num(&format!("{}_extra", a.bb_key())).unwrap_or(0.)
                                        * count,
                                ),
                                "rogue_6_start_3" => (FormulaItem::FinalScaler, v),
                                // Base +2% is a separate CAttributeMul row. Add only earned growth
                                // into the same base multiplier, capped at a combined +200%.
                                "rogue6_relic_fight_63" => {
                                    (FormulaItem::BaseMultiplier, (v * h.count as f64).min(1.98))
                                }
                                "rogue_5_character_atk_up[extend_by_candle]" => {
                                    (FormulaItem::Multiplier, v)
                                }
                                _ => (
                                    if a == Attr::AttackSpeed {
                                        FormulaItem::Addition
                                    } else {
                                        FormulaItem::Multiplier
                                    },
                                    v * if k == "rogue_5_relic_fight_14" {
                                        count.max(1.)
                                    } else {
                                        count
                                    },
                                ),
                            }
                        };
                        mods.push((a, item, Fp::from_data(value)));
                    }
                }
                let once = k == "rogue_5_copper_f_14[damage_block]"
                    || k == "rogue_5_character_atk_up[extend_by_candle]"
                    || k == "rogue_5_character_in_candle_holder_buff[battle_cost]";
                if once && h.deployed.contains(&u) {
                    if let Some(&b) = h.held.get(&u) {
                        wanted.insert(u, b);
                    }
                    continue;
                }
                if k == "rogue_5_character_in_candle_holder_buff[battle_cost]" {
                    self.relic_remaining_modify_cost(
                        u,
                        (bb.num("cost_value").unwrap() * count) as i64,
                    );
                    h.deployed.insert(u);
                    continue;
                }
                if k == "rogue_5_character_in_candle_holder_buff[respawn_time]" {
                    continue;
                }
                if let Some(&b) = h.held.get(&u) {
                    if !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).mods == mods
                    {
                        wanted.insert(u, b);
                        continue;
                    }
                    self.remove_buff(b, "remaining_layer_changed");
                }
                let life = if k == "rogue_5_character_atk_up[extend_by_candle]" {
                    Some(Fp::from_data(
                        bb.num("duration").unwrap() + bb.num("extend_duration").unwrap() * count,
                    ))
                } else {
                    None
                };
                let mut spec = BuffSpec::simple(
                    format!("remaining-layer:{k}:{u}"),
                    SourceKind::Relic,
                    life,
                    mods,
                );
                spec.override_key.clear();
                let shields = if k == "rogue_5_copper_f_14[damage_block]" {
                    (6 - h.count).max(0)
                } else {
                    1
                };
                if shields == 0 {
                    h.deployed.insert(u);
                    continue;
                }
                if k == "rogue_5_copper_f_14[damage_block]" {
                    spec.graph = crate::relic_buff_damage::compile(
                        "rogue_2_damage_block[stack]",
                        &crate::relic::Bb::default(),
                    )
                    .unwrap();
                    spec.override_key = spec.key.clone();
                    spec.override_type = OverrideType::Stack;
                    spec.max_stack = 6;
                }
                let id = self.buffs.register(spec);
                for _ in 0..shields {
                    if let Some(b) = self.add_buff(id, u, None) {
                        wanted.insert(u, b);
                    }
                }
                if once {
                    h.deployed.insert(u);
                }
            }
            for (&u, &b) in &h.held {
                if !wanted.contains_key(&u) {
                    self.remove_buff(b, "remaining_layer_inactive");
                }
            }
            h.held = wanted;
        }
        self.relic_rest.layers = hosts;
    }
    pub fn remaining_layer_respawn(&self, u: Uid, seconds: Fp) -> Fp {
        let Some(o) = &self.world.op[u as usize] else {
            return seconds;
        };
        let id = &self.ops[o.template as usize].char_id;
        self.relic_rest
            .layers
            .iter()
            .filter(|h| {
                h.p.bb.text("key") == Some("rogue_5_character_in_candle_holder_buff[respawn_time]")
            })
            .filter(|_| {
                self.relic_buff_event_runtime
                    .meta
                    .get("candleHolderCharList")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|a| {
                        a.iter()
                            .any(|v| v.as_str().or_else(|| v["charId"].as_str()) == Some(id))
                    })
            })
            .fold(seconds, |v, h| {
                v.mul(Fp::from_data(
                    1. + h.p.bb.num("respawn_time_addition").unwrap() * h.count.min(4) as f64,
                ))
            })
    }
}
