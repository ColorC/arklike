//! [STUB BuffDuringSkill/ActiveOneOfBuffAbility/RetriggerableCastSkillWithCost]
//! Shared charged/overdrive/repeated-use lifetimes and ordinary skill orders.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    fp::Fp,
    prefab_other_ak_modes::{Kind, Plan},
    world::{Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    prepared: BTreeSet<Uid>,
    reveals: BTreeMap<Uid, Reveal>,
}
struct State {
    plan: Arc<Plan>,
    start: Fp,
    next_loss: Fp,
    charged: bool,
    held: Vec<u32>,
    dynamic: Option<u32>,
    old_mode: Option<u8>,
    stacks: BTreeMap<Uid, u32>,
    equipment: Option<u32>,
}
struct Reveal {
    original: u32,
    end: Fp,
    buff: u32,
}

impl<S: Sink> Battle<S> {
    fn other_modes_plan(&self, o: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .other_ak
            .as_ref()?
            .modes
            .clone()
    }
    pub(crate) fn other_modes_prepare_sp(&mut self, o: Uid) -> bool {
        let Some(p) = self.other_modes_plan(o) else {
            return false;
        };
        if !matches!(p.kind, Kind::ChargedDefense | Kind::ChargedRamp) {
            return false;
        }
        let Some(s) = self.skill_state(o) else {
            return false;
        };
        let cost = self.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
        let charged = s.sp + cost.mul(Fp::from_int(s.charges as i64)) >= cost.mul(Fp::from_int(2));
        if charged {
            self.other_ak_modes_runtime.prepared.insert(o);
        } else {
            self.other_ak_modes_runtime.prepared.remove(&o);
        }
        charged
    }
    fn other_modes_set_dynamic(&mut self, o: Uid, mods: Vec<(Attr, FormulaItem, Fp)>) {
        let Some(s) = self.other_ak_modes_runtime.states.get(&o) else {
            return;
        };
        if s.dynamic.is_some_and(|b| {
            !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).mods == mods
        }) {
            return;
        }
        if let Some(b) = s.dynamic {
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "literal_modes_refresh");
            }
        }
        let b = self.literal_cc_modifier(o, o, "literal_modes_dynamic", None, mods);
        if let Some(s) = self.other_ak_modes_runtime.states.get_mut(&o) {
            s.dynamic = b;
        }
    }
    fn other_modes_phalanx_trait(&mut self,o:Uid,p:&Plan,enabled:bool){
        if matches!(p.kind,Kind::ChargedDefense|Kind::ChargedRamp){self.support_phalanx_keep(o,enabled);}
    }
    pub(super) fn other_modes_cast(&mut self, o: Uid, p: &Plan, use_count: u32) {
        let charged = self.other_ak_modes_runtime.prepared.remove(&o);
        if charged {self.mode_aura_charged(o);}
        self.other_modes_phalanx_trait(o, p, p.kind == Kind::ChargedDefense && charged);
        let old_mode = self.world.comp[o as usize].as_ref().map(|c| c.mode);
        let mut mods = vec![];
        match p.kind {
            Kind::ChargedDefense => {
                mods.push((Attr::Atk, FormulaItem::Multiplier, p.v("atk")));
                mods.push((Attr::Def, FormulaItem::Multiplier, p.v("def")));
            }
            Kind::Overdrive => mods.push((
                Attr::BaseAttackTime,
                p.interval_formula.expect("compiled interval formula"),
                p.v("base_attack_time"),
            )),
            Kind::SecondPermanent => {
                let prefix = if use_count >= 2 {
                    "headb2_s_2[second]."
                } else {
                    ""
                };
                mods.push((
                    Attr::Atk,
                    FormulaItem::Multiplier,
                    p.v(&format!("{prefix}atk")),
                ));
                mods.push((
                    Attr::Def,
                    FormulaItem::Multiplier,
                    p.v(&format!("{prefix}def")),
                ));
                if use_count >= 2 {
                    if let Some(b) = self.skill_state(o).and_then(|s| s.active) {
                        self.buffs.insts[b as usize].remaining = None;
                    }
                }
            }
            Kind::Stealth => mods.push((
                Attr::AttackSpeed,
                FormulaItem::Addition,
                p.v("attack_speed"),
            )),
            Kind::Equipment => mods.push((Attr::Def, FormulaItem::Multiplier, p.v("def"))),
            Kind::ChargedRamp => {}
        }
        let mut held = vec![];
        if !mods.is_empty() {
            if let Some(b) = self.literal_cc_modifier(o, o, "literal_modes_self", None, mods) {
                held.push(b);
            }
        }
        self.other_ak_modes_runtime.states.insert(
            o,
            State {
                plan: Arc::new(p.clone()),
                start: self.play_time,
                next_loss: self.play_time
                    + p.duration.div(Fp::from_int(2))
                    + if p.kind == Kind::Overdrive {
                        p.v("horn_s_3[overload_start].interval")
                    } else {
                        Fp::ZERO
                    },
                charged,
                held,
                dynamic: None,
                old_mode,
                stacks: BTreeMap::new(),
                equipment: None,
            },
        );
        if let Some(mode) = p.mode {
            if old_mode.is_none() {
                self.refuse(
                    crate::backend::Mech::ModeAttack,
                    "literal mode switch requires current mode".into(),
                );
            } else {
                self.comp_switch_mode(o, mode, "literal_skill_mode");
            }
        }
        if p.kind == Kind::Stealth {
            let mut spec =
                BuffSpec::simple("literal_mode_invisible", SourceKind::Skill, None, vec![]);
            spec.abnormal = buff::ABN_INVISIBLE;
            spec.native_abnormal_flags = Ok(1 << 9);
            let spec = self.buffs.register(spec);
            if let Some(b) = self.add_buff(spec, o, Some(o)) {
                self.other_ak_modes_runtime
                    .states
                    .get_mut(&o)
                    .unwrap()
                    .held
                    .push(b);
            }
            // A single cast selects the surrounding enemies, including hidden
            // ones; it does not continuously reveal later arrivals.
            let targets: Vec<_> = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.target_side_matches(o, t, 2)
                        && self.multi_target_in_range(o, t)
                })
                .collect();
            for t in targets {
                self.other_modes_reveal(o, t, p.v("anti_invisible_duration"));
            }
        }
        self.other_modes_refresh(o, p);
        self.rebuild_range(o);
    }
    fn other_modes_reveal(&mut self, o: Uid, t: Uid, life: Fp) {
        let end = self.play_time + life;
        if let Some(r) = self.other_ak_modes_runtime.reveals.get_mut(&t) {
            r.end = r.end.max(end);
            if let Some(remaining) = self.buffs.insts[r.buff as usize].remaining.as_mut() {
                *remaining = (*remaining).max(end - self.play_time);
            }
            return;
        }
        let original = self.world.state_abn[t as usize] & buff::ABN_INVISIBLE;
        self.world.state_abn[t as usize] &= !buff::ABN_INVISIBLE;
        let pre = self.world.attrs[t as usize];
        self.recompute_attrs(t, &pre);
        let mut spec =
            BuffSpec::simple("literal_mode_reveal", SourceKind::Skill, Some(life), vec![]);
        spec.abnormal_immune = buff::ABN_INVISIBLE;
        spec.native_abnormal_immune = Ok(1 << 9);
        let spec = self.buffs.register(spec);
        if let Some(b) = self.add_buff(spec, t, Some(o)) {
            self.other_ak_modes_runtime.reveals.insert(
                t,
                Reveal {
                    original,
                    end,
                    buff: b,
                },
            );
        }
    }
    fn other_modes_refresh(&mut self, o: Uid, p: &Plan) {
        let Some(s) = self.other_ak_modes_runtime.states.get(&o) else {
            return;
        };
        let elapsed = (self.play_time - s.start).max(Fp::ZERO);
        match p.kind {
            // The text gives the endpoint, but not a curve: use a linear ramp
            // over the selected duration, independent of attack count.
            Kind::ChargedRamp => self.other_modes_set_dynamic(
                o,
                vec![(
                    Attr::Atk,
                    FormulaItem::Multiplier,
                    p.v("atk")
                        .mul(elapsed.div(p.duration).clamp(Fp::ZERO, Fp::ONE)),
                )],
            ),
            Kind::Overdrive => self.other_modes_set_dynamic(
                o,
                vec![(
                    Attr::Atk,
                    FormulaItem::Multiplier,
                    if elapsed < p.duration.div(Fp::from_int(2)) {
                        p.v("atk")
                    } else {
                        p.v("horn_s_3[overload_start].atk")
                    },
                )],
            ),
            _ => {}
        }
    }
    /// Runs once from the normal scheduler even outside an active skill:
    /// passive traits and previously-created reveal durations keep their life.
    pub(crate) fn tick_other_modes(&mut self) {
        let owners = self.live_ops.clone();
        for o in owners {
            let Some(p) = self.other_modes_plan(o) else {
                continue;
            };
            if !self.world.alive[o as usize] {
                continue;
            }
            let keep = match self.other_ak_modes_runtime.states.get(&o) {
                Some(s) => p.kind == Kind::ChargedDefense && s.charged,
                None => true,
            };
            self.other_modes_phalanx_trait(o, &p, keep);
            if self.other_ak_modes_runtime.states.contains_key(&o) {
                self.other_modes_refresh(o, &p);
                if p.kind == Kind::Overdrive {
                    loop {
                        let Some(s) = self.other_ak_modes_runtime.states.get(&o) else {
                            break;
                        };
                        if self.play_time < s.next_loss || s.next_loss > s.start + p.duration {
                            break;
                        }
                        let elapsed = s.next_loss - s.start;
                        let interval = p.v("horn_s_3[overload_start].interval");
                        self.other_ak_modes_runtime
                            .states
                            .get_mut(&o)
                            .unwrap()
                            .next_loss += interval;
                        let amount = self.world.stats[o as usize]
                            .max_hp
                            .mul(p.v("horn_s_3[overload_start].hp_ratio"))
                            .mul(p.overdrive_ratio(elapsed))
                            .mul(interval);
                        self.active_attack_hp_loss(o, amount);
                        if !self.world.alive[o as usize] {
                            break;
                        }
                    }
                }
            }
        }
        let expired: Vec<_> = self
            .other_ak_modes_runtime
            .reveals
            .iter()
            .filter(|(_, r)| self.play_time >= r.end)
            .map(|(&t, _)| t)
            .collect();
        for t in expired {
            let r = self.other_ak_modes_runtime.reveals.remove(&t).unwrap();
            if !self.buffs.insts[r.buff as usize].finished {
                self.remove_buff(r.buff, "literal_reveal_end");
            }
            if self.world.alive[t as usize] {
                self.world.state_abn[t as usize] |= r.original;
                let pre = self.world.attrs[t as usize];
                self.recompute_attrs(t, &pre);
            }
        }
    }
    pub(crate) fn other_modes_idle_attack(&mut self, o: Uid) -> bool {
        let Some(p) = self.other_modes_plan(o) else {
            return false;
        };
        if self.other_ak_modes_runtime.states.contains_key(&o) {
            return false;
        }
        if matches!(p.kind, Kind::ChargedDefense | Kind::ChargedRamp) {
            return true;
        }
        if p.kind == Kind::SecondPermanent {
            return self.other_modes_hammer_attack(o, &p);
        }
        false
    }
    pub(super) fn other_modes_attack(&mut self, o: Uid, p: &Plan) -> bool {
        if p.kind == Kind::SecondPermanent {
            return self.other_modes_hammer_attack(o, p);
        }
        if !self.normal_attack_ready(o, false, false) {
            return true;
        }
        let ts = if matches!(p.kind, Kind::ChargedDefense | Kind::ChargedRamp) {
            self.literal_cc_enemies(o, false)
                .into_iter()
                .filter(|&t| self.target_side_matches(o, t, 2))
                .collect()
        } else {
            self.select_operator_targets(o, 1)
        };
        if ts.is_empty() {
            return true;
        }
        let dtype = if matches!(p.kind, Kind::ChargedDefense | Kind::ChargedRamp) {
            DamageType::Magical
        } else {
            self.world.attack[o as usize].unwrap().damage_type
        };
        for t in ts {
            self.active_attack_deliver(o, t, 1, Fp::ONE, dtype, true);
            if p.kind == Kind::ChargedRamp && self.other_ak_modes_runtime.states[&o].charged {
                // A successful attack installs the stack for later damage;
                // prose does not state a before-damage ordering.
                let n = self
                    .other_ak_modes_runtime
                    .states
                    .get_mut(&o)
                    .unwrap()
                    .stacks
                    .entry(t)
                    .or_default();
                *n = (*n + 1).min(5);
            }
        }
        self.other_modes_end_attack(o);
        true
    }
    fn other_modes_end_attack(&mut self, o: Uid) {
        self.world.op_cast[o as usize] = None;
        self.world.op_state[o as usize] = crate::systems::combat::OP_IDLE;
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
    }
    fn other_modes_hammer_attack(&mut self, o: Uid, p: &Plan) -> bool {
        if !self.entity_after_fsm(o) || !self.normal_attack_ready(o, false, false) {
            return true;
        }
        let Some(t) = self.select_operator_targets(o, 1).first().copied() else {
            return true;
        };
        let centre = self.world.pos[t as usize];
        self.active_attack_deliver(o, t, 1, Fp::ONE, DamageType::Physical, true);
        let splash = p.tr("attack@atk_scale_2").mul(p.t("damage_scale"));
        for e in self.live_hostiles() {
            if e != t
                && self.world.alive[e as usize]
                && self.target_side_matches(o, e, 2)
                && self.world.abnormal[e as usize] & buff::ABN_TARGET_FREE_SET == 0
                && crate::route::distance(centre, self.world.pos[e as usize])
                    <= p.tr("attack@ability_range_radius")
            {
                self.deal_damage(
                    o,
                    e,
                    self.world.stats[o as usize].atk.mul(splash),
                    DamageType::Physical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        // The prose does not define edge overlap with a tile: use tile
        // centers in the authored splash radius, then the four cardinal cells.
        let tiles: Vec<_> = self
            .level
            .tiles
            .iter()
            .enumerate()
            .filter(|(_, tile)| tile.height_type == 1)
            .map(|(i, _)| {
                (
                    (i as i32 % self.level.width, i as i32 / self.level.width),
                    (
                        Fp::from_int((i as i32 % self.level.width) as i64),
                        Fp::from_int((i as i32 / self.level.width) as i64),
                    ),
                )
            })
            .filter(|(_, pos)| {
                crate::route::distance(centre, *pos) <= p.tr("attack@ability_range_radius")
            })
            .map(|(cell, _)| cell)
            .collect();
        for (col, row) in tiles {
            self.modify_entity_sp(
                o,
                p.v("sp_per_highland"),
                false,
                "literal_highland_skill_sp",
            );
            for e in self.live_hostiles() {
                if !self.world.alive[e as usize]
                    || !self.target_side_matches(o, e, 2)
                    || self.world.enemy[e as usize].is_some_and(|e| e.flying)
                    || self.world.abnormal[e as usize] & buff::ABN_TARGET_FREE_SET != 0
                {
                    continue;
                }
                let c = World::cell_of(self.world.pos[e as usize]);
                if (c.row - row).abs() + (c.col - col).abs() == 1 {
                    self.deal_damage(
                        o,
                        e,
                        self.world.stats[o as usize]
                            .atk
                            .mul(p.t("attack@splash_atk_scale")),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    if p.t("attack@sluggish") > Fp::ZERO {
                        self.literal_cc_status(o, e, "sluggish", p.t("attack@sluggish"));
                    }
                }
            }
        }
        self.other_modes_end_attack(o);
        true
    }
    pub(crate) fn other_modes_damage_scale(&self, source: Option<Uid>, target: Uid) -> Fp {
        let Some(o) = source else {
            return Fp::ONE;
        };
        let Some(s) = self
            .other_ak_modes_runtime
            .states
            .get(&o)
            .filter(|s| s.plan.kind == Kind::ChargedRamp && s.charged)
        else {
            return Fp::ONE;
        };
        Fp::ONE
            + s.plan.v("attack@damage_scale").mul(Fp::from_int(
                s.stacks.get(&target).copied().unwrap_or(0) as i64,
            ))
    }
    /// Ordinary player skill actions can call equipment with full SP to start
    /// it, or while affecting to add the extra ATK without extending duration.
    pub fn use_equipment_skill(&mut self, o: Uid) -> bool {
        let Some(p) = self
            .other_modes_plan(o)
            .filter(|p| p.kind == Kind::Equipment)
        else {
            return false;
        };
        if !self.world.alive[o as usize]
            || self.skill_locked(o)
            || self.world.abnormal[o as usize]
                & (buff::ABN_STUNNED | buff::ABN_FROZEN | buff::ABN_LEVITATE | buff::ABN_PALSY)
                != 0
        {
            return false;
        }
        if self.other_ak_modes_runtime.states.contains_key(&o)
            && self
                .skill_state(o)
                .and_then(|s| s.active)
                .is_none_or(|b| self.buffs.insts[b as usize].finished)
        {
            return false;
        }
        let cost = p.v("retrigger_cost").floor_int();
        if self.cost < cost {
            return false;
        }
        if !self.other_ak_modes_runtime.states.contains_key(&o) {
            if !self.skill_ready(o) || self.skill_locked(o) {
                return false;
            }
            if !self.cast_skill(o, "equipment") {
                return false;
            }
        }
        if !self.other_ak_modes_runtime.states.contains_key(&o) {
            return false;
        }
        let pre = self.cost;
        self.cost -= cost;
        self.emit_cost_change(Some(o), "literal_equipment_skill_cost", pre, self.cost);
        if let Some(b) = self.other_ak_modes_runtime.states[&o].equipment {
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "literal_equipment_refresh");
            }
        }
        let b = self.literal_cc_modifier(
            o,
            o,
            "literal_equipment_attack",
            None,
            vec![(Attr::Atk, FormulaItem::Multiplier, p.v("extra.atk"))],
        );
        self.other_ak_modes_runtime
            .states
            .get_mut(&o)
            .unwrap()
            .equipment = b;
        true
    }
    pub(crate) fn other_modes_retrigger(&mut self, o: Uid) -> Option<bool> {
        let p = self.other_modes_plan(o)?;
        if p.kind != Kind::Equipment || !self.other_ak_modes_runtime.states.contains_key(&o) {
            return None;
        }
        Some(self.use_equipment_skill(o))
    }
    pub(super) fn other_modes_finish(&mut self, o: Uid, why: &str) {
        let Some(s) = self.other_ak_modes_runtime.states.remove(&o) else {
            return;
        };
        for b in s.held.into_iter().chain(s.dynamic).chain(s.equipment) {
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "literal_mode_end");
            }
        }
        if self.world.alive[o as usize]
            && !matches!(why, "owner_dead" | "retreat" | "withdraw" | "fake_death")
        {
            if s.plan.mode.is_some() {
                if let Some(mode) = s.old_mode {
                    self.comp_switch_mode(o, mode, "literal_skill_mode_end");
                }
            }
            self.other_modes_phalanx_trait(o, &s.plan, true);
        } else {
            self.other_modes_phalanx_trait(o, &s.plan, false);
        }
    }
}
