//! [STUB BasicSkill] Ammo state on the ordinary cast/attack/end paths.
use crate::{
    ammo::{Kind, Plan},
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::{Kind as EventKind, Payload, Sink},
    fp::Fp,
    world::{OpHit, Uid},
};
use std::{collections::{BTreeMap, BTreeSet}, sync::Arc};

#[derive(Clone)]
struct State {
    plan: Arc<Plan>,
    capacity: u32,
    global_bonus:u32,
    remaining: u32,
    pending_end: bool,
    spell: u64,
    effect_spell: u64,
    mucus_hits: BTreeSet<(u64, Uid)>,
    hit_targets: BTreeSet<Uid>,
    stacks: u32,
    trait_spell: u64,
    trait_count: u32,
    next_effect: Fp,
    held: Vec<(Uid, u32)>,
    target: Option<Uid>,
    aim_start: Fp,
    marked: Option<Uid>,
    locks: Vec<(Uid, (Fp, Fp))>,
    counter_at: Fp,
    barrier: BTreeMap<Uid, Fp>,
    wanted_candidates: BTreeMap<Uid, Fp>,
    wanted: BTreeSet<Uid>,
}

struct Chain {
    source: Uid,
    due: Fp,
    delay: Fp,
    origin: (Fp, Fp),
    remaining: u32,
    scale: Fp,
    visited: BTreeSet<Uid>,
}

struct Delayed {
    source: Uid,
    due: Fp,
    origin: (Fp, Fp),
    radius: Fp,
    scale: Fp,
    dtype: DamageType,
}

struct Zone {
    source: Uid,
    origin: (Fp, Fp),
    end: Fp,
    move_speed: Fp,
    def: Fp,
}

#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    delayed: Vec<Delayed>,
    zones: Vec<Zone>,
    mucus_held: BTreeMap<(Uid, Uid), u32>,
    charged: BTreeSet<Uid>,
    chains: Vec<Chain>,
    pending_refill: BTreeMap<Uid, u32>,
}

fn cleansable(bits: u32) -> bool {
    bits & (crate::buff::ABN_STUNNED
        | crate::buff::ABN_FROZEN
        | crate::buff::ABN_PALSY
        | crate::buff::ABN_COLD
        | crate::buff::ABN_LEVITATE
        | crate::buff::ABN_SILENCED
        | crate::buff::ABN_SLEEP
        | crate::buff::ABN_UNMOVABLE_ANY) != 0
}

impl<S: Sink> Battle<S> {
    pub(crate) fn ammo_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.ops[self.skill_state(owner)?.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .ammo
            .clone()
    }

    pub(crate) fn ammo_capacity(&self, owner: Uid) -> Option<u32> { self.ammo_runtime.states.get(&owner).map(|state|state.capacity) }
    pub fn ammo_remaining(&self, owner: Uid) -> Option<u32> {
        self.ammo_runtime.states.get(&owner).map(|state| state.remaining)
    }
    /// [STUB AmmoSkillCountModifier] An outside effect consumes actual stock;
    /// spare-ammo talents apply to attacks, not ammunition stolen by an enemy.
    pub(crate) fn consume_external_ammo(&mut self, owner:Uid, count:u32, events:bool)->bool {
        let Some(state)=self.ammo_runtime.states.get_mut(&owner) else{return false;};
        let consumed=count.min(state.remaining);
        state.remaining-=consumed;
        state.pending_end|=state.remaining==0;
        if events {
            self.small_a_ammo_consumed(owner,consumed);
            self.equipment_attack_ammo_consumed(owner,consumed);
            self.stats_ammo(owner,consumed);
            self.relic_ammo_consumed(owner);
        }
        true
    }
    /// [STUB BuffToCastTargets] Only an already active ammo skill receives
    /// rounds; this path never queues ammunition for a future activation.
    pub(crate) fn refill_active_ammo(&mut self,owner:Uid,count:u32)->bool {
        let Some(state)=self.ammo_runtime.states.get_mut(&owner) else{return false;};
        state.remaining=state.remaining.saturating_add(count);
        state.pending_end=false;
        true
    }

    pub fn ammo_pending_refill(&self, owner: Uid) -> u32 {
        self.ammo_runtime.pending_refill.get(&owner).copied().unwrap_or(0)
    }

    pub fn ammo_barrier(&self, target: Uid) -> Option<Fp> {
        self.healing_shield_amount(target)
    }

    pub(crate) fn ammo_unavoidable(&self, owner: Uid) -> bool {
        self.ammo_runtime.states.get(&owner).is_some_and(|state| state.plan.kind == Kind::AimShot && state.aim_start > Fp::ZERO)
    }

    pub(crate) fn ammo_active(&self, owner: Uid) -> bool {
        self.ammo_runtime.states.contains_key(&owner)
    }

    pub(crate) fn ammo_spell(&self, owner: Uid) -> Option<u64> {
        self.ammo_runtime.states.get(&owner).map(|state| state.spell)
    }

    pub(crate) fn ammo_mark_effect_spell(&mut self, owner: Uid, spell: u64) -> bool {
        let Some(state) = self.ammo_runtime.states.get_mut(&owner) else { return false };
        if state.effect_spell == spell {
            return false;
        }
        state.effect_spell = spell;
        true
    }

    pub(crate) fn ammo_ranged_weapon_first(&self, owner: Uid) -> bool {
        self.ammo_runtime.states.get(&owner).is_some_and(|state| state.plan.ranged_weapon_first)
    }

    pub(crate) fn ammo_flying_first(&self, owner: Uid) -> bool {
        self.ammo_runtime.states.get(&owner).is_some_and(|state| state.plan.flying_first)
    }

    pub(crate) fn ammo_medical_enemy(&self, owner: Uid) -> bool {
        self.ammo_runtime.states.get(&owner).is_some_and(|state| state.plan.kind == Kind::MedicalUnit)
            && self.select_operator_target(owner).is_some()
    }

    pub(crate) fn ammo_abnormal_heal_target(&self, owner: Uid, target: Uid) -> Option<bool> {
        let state = self.ammo_runtime.states.get(&owner)?;
        state.plan.abnormal_heal.then(|| cleansable(self.world.abnormal[target as usize]))
    }

    pub(crate) fn prepare_ammo(&mut self, owner: Uid) -> bool {
        let Some(plan) = self.ammo_plan(owner).filter(|plan| plan.charged_capacity.is_some()) else { return false };
        let Some(state) = self.skill_state(owner) else { return false };
        let cost = self.ops[state.def as usize].skill.as_ref().unwrap().sp_cost;
        let charged = cost > Fp::ZERO && state.sp + cost.mul(Fp::from_int(i64::from(state.charges))) >= cost.mul(Fp::from_int(2));
        if charged {
            self.ammo_runtime.charged.insert(owner);
        } else {
            self.ammo_runtime.charged.remove(&owner);
        }
        charged
    }

    pub(crate) fn bonus_ammo(&mut self, owner: Uid, count: u32) {
        if let Some(state) = self.ammo_runtime.states.get_mut(&owner) {
            state.capacity += count;
            state.remaining += count;
            state.pending_end = false;
        }
    }

    pub(crate) fn start_ammo(&mut self, owner: Uid) {
        let Some(plan) = self.ammo_plan(owner) else { return };
        let mut spec = BuffSpec::simple("ammo_skill_attributes", SourceKind::Skill, None, plan.mods.clone());
        if plan.camouflage {
            spec.abnormal = crate::buff::ABN_CAMOUFLAGE;
            spec.native_abnormal_flags = Ok(1i64 << 17);
            spec.native_abnormal_combos = Ok(0);
        }
        let spec = self.buffs.register(spec);
        if let Some(buff) = self.add_buff(spec, owner, Some(owner)) {
            self.world.op[owner as usize].as_mut().unwrap().skill_buffs.push(buff);
        }
        if let Some(scale) = plan.immediate_heal {
            let amount = self.world.stats[owner as usize].atk.mul(scale);
            self.heal(owner, owner, amount);
        }
        if let Some(life) = plan.first_talent_stun {
            if let Some((target, _, _, _)) = self.select_operator_target(owner) {
                let centre = self.world.pos[target as usize];
                let targets: Vec<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
                    self.world.alive[enemy as usize] && crate::route::distance(centre, self.world.pos[enemy as usize]) <= Fp::from_data(1.1)
                }).collect();
                for target in targets {
                    self.literal_cc_status(owner, target, "stun", life);
                }
            }
        }
        let mut held = Vec::new();
        if plan.kind == Kind::ShieldBomb {
            let tokens: Vec<_> = self.live_ops.iter().copied().filter(|&token| {
                self.world.alive[token as usize] && self.world.unit_meta[token as usize].token_host == Some(owner)
            }).collect();
            for token in &tokens {
                let spec = self.buffs.register(BuffSpec::simple(
                    "ammo_shield_def",
                    SourceKind::Skill,
                    None,
                    vec![(Attr::Def, FormulaItem::Multiplier, plan.values["jesca2_s_3_token[def].def"])],
                ));
                if let Some(buff) = self.add_buff(spec, *token, Some(owner)) {
                    held.push((*token, buff));
                }
            }
            if !tokens.is_empty() {
                if let Some((target, _, _, _)) = self.select_operator_target(owner) {
                    let centre = self.world.pos[target as usize];
                    let radius = plan.values["attack@extrabomb.projectile_range"];
                    let targets: Vec<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
                        self.world.alive[enemy as usize] && crate::route::distance(centre, self.world.pos[enemy as usize]) <= radius
                    }).collect();
                    for target in targets {
                        let amount = self.world.stats[owner as usize].atk.mul(plan.values["attack@extrabomb.atk_scale"]);
                        self.deal_damage(owner, target, amount, DamageType::Physical, Fp::ZERO, Fp::ZERO);
                        self.literal_cc_status(owner, target, "stun", plan.values["attack@extrabomb.stun"]);
                    }
                }
            }
        }
        let mut capacity = if self.ammo_runtime.charged.remove(&owner) {
            plan.charged_capacity.unwrap_or(plan.capacity)
        } else {
            plan.capacity
        };
        let global_bonus=self.global_talent_ammo_bonus(owner)+self.small_a_ammo_bonus(owner)+self.equipment_wave48_c_ammo_bonus(owner)+self.equipment_attack_ammo_bonus(owner);
        capacity+=global_bonus;
        capacity += self.ammo_runtime.pending_refill.remove(&owner).unwrap_or(0);
        let marked = if plan.kind==Kind::ArrowRain {
            match self.equipment_attack_controlled_mark(owner){
                Some(Ok(target))=>target,
                Some(Err(why))=>{self.refuse(crate::backend::Mech::ModeAttack,why);return;},
                None=>self.select_operator_target(owner).map(|selected|selected.0),
            }
        }else{None};
        let mut barrier = BTreeMap::new();
        if plan.kind == Kind::McnistShield {
            let targets: Vec<_> = std::iter::once(owner).chain(self.live_ops.iter().copied().filter(|token| {
                self.world.unit_meta[*token as usize].token_host == Some(owner)
            })).collect();
            for target in targets {
                let amount = self.world.stats[target as usize].max_hp.mul(plan.values["hp_ratio"]);
                self.grant_healing_shield(owner, target, amount, amount, Fp::from_int(3600), None);
                barrier.insert(target, amount);
            }
        }
        let next_effect = if plan.kind == Kind::LockBombard {
            self.play_time + plan.values["attack@aim_interval"]
        } else {
            self.play_time + Fp::ONE
        };
        self.ammo_runtime.states.insert(owner, State {
            capacity,
            global_bonus,
            remaining: capacity,
            plan: plan.clone(),
            pending_end: false,
            spell: 0,
            effect_spell: 0,
            mucus_hits: BTreeSet::new(),
            hit_targets: BTreeSet::new(),
            stacks: 0,
            trait_spell: 0,
            trait_count: 0,
            next_effect,
            held,
            target: None,
            aim_start: Fp::ZERO,
            marked,
            locks: Vec::new(),
            counter_at: self.play_time,
            barrier,
            wanted_candidates: BTreeMap::new(),
            wanted: BTreeSet::new(),
        });
        if plan.kind == Kind::CounterAmmo {
            let refill = plan.values["ammo"].floor_int().max(0) as u32;
            for other in self.live_ops.clone().into_iter().filter(|other| {
                *other != owner && plan.laterano.contains(&self.world.unit_meta[*other as usize].id)
            }) {
                if let Some(state) = self.ammo_runtime.states.get_mut(&other) {
                    state.remaining += refill;
                    state.pending_end = false;
                } else {
                    *self.ammo_runtime.pending_refill.entry(other).or_default() += refill;
                }
            }
        }
        self.start_ammo_special(owner, plan);
    }

    pub(crate) fn ammo_on_spell(&mut self, owner: Uid, target: Uid, healer: bool) {
        let abnormal = self.ammo_abnormal_heal_target(owner, target);
        if healer && abnormal == Some(false) {
            return;
        }
        let spare=self.global_talent_spare_ammo(owner);
        let Some(state) = self.ammo_runtime.states.get_mut(&owner) else { return };
        state.spell += 1;
        let consumed = if spare{0}else{state.plan.per_attack.min(state.remaining)};
        state.remaining -= consumed;
        state.pending_end |= state.remaining == 0;
        let cost = state.plan.cost_per_attack;
        let volley = state.plan.kind == Kind::McnistVolley;
        let plan = state.plan.clone();
        let stack_add = if plan.kind == Kind::StackingAmmo {
            let max = plan.values["attack@max_stack_cnt"].floor_int().max(0) as u32;
            let add = consumed.min(max.saturating_sub(state.stacks));
            state.stacks += add;
            add
        } else {
            0
        };
        if stack_add > 0 {
            for _ in 0..stack_add {
                let spec = self.buffs.register(BuffSpec::simple(
                    "ammo_attack_stack",
                    SourceKind::Skill,
                    None,
                    vec![(Attr::Atk, FormulaItem::Multiplier, plan.values["attack@atk"])],
                ));
                if let Some(buff) = self.add_buff(spec, owner, Some(owner)) {
                    self.world.op[owner as usize].as_mut().unwrap().skill_buffs.push(buff);
                }
            }
        }
        if cost != 0 {
            let before = self.cost;
            self.cost = (self.cost + cost).min(self.level.options.max_cost.max(before));
            self.emit_cost_change(Some(owner), "ammo_attack", before, self.cost);
        }
        if volley {
            let count = plan.values["attack@times"].floor_int().max(0) as u32;
            for hit in 0..count {
                self.ammo_runtime.delayed.push(Delayed {
                    source: owner,
                    due: self.play_time + plan.values["attack@projectile_delay_time"] + plan.values["attack@interval"].mul(Fp::from_int(i64::from(hit))),
                    origin: self.world.pos[target as usize],
                    radius: plan.values["attack@projectile_range"],
                    scale: plan.values["attack@atk_scale"],
                    dtype: DamageType::Physical,
                });
            }
        }
        self.small_a_ammo_consumed(owner,consumed);
        self.equipment_attack_ammo_consumed(owner,consumed);
        self.stats_ammo(owner,consumed);
        self.relic_ammo_consumed(owner);
        self.ammo_special_on_spell(owner);
    }

    pub(crate) fn consume_ammo_direct(&mut self, owner: Uid, cost: u32) {
        let cost=if self.global_talent_spare_ammo(owner){0}else{cost};
        let consumed = if let Some(state) = self.ammo_runtime.states.get_mut(&owner) {
            state.spell += 1;
            let consumed = cost.min(state.remaining);
            state.remaining -= consumed;
            state.pending_end |= state.remaining == 0;
            consumed
        }else{0};
        self.small_a_ammo_consumed(owner,consumed);
        self.equipment_attack_ammo_consumed(owner,consumed);
        self.stats_ammo(owner,consumed);
        self.relic_ammo_consumed(owner);
    }

    fn ordinary_ammo_hit(&mut self, owner: Uid, scale: Fp, dtype: DamageType, targets: Vec<Uid>, recover_sp: bool) {
        let Some(&input_target) = targets.first() else { return };
        if let Some(attack) = self.world.attack[owner as usize].as_mut() {
            attack.timer.next();
        }
        // [STUB OnAbilitySpell] These direct ammo producers consumed their
        // actual ordinary spell already; op_deliver otherwise observes only
        // its recover_sp path. Damage packets never synthesize this event.
        if !recover_sp { self.normal_spell_observers(owner,&targets); }
        let hit = OpHit {
            recover_sp,
            selector: None,
            replacement_targets: None,
            input_target,
            targets,
            times: 1,
            scale,
            dtype,
            healer: false,
            cc: Vec::new(),
            proj: None,
            reselect: None,
            area: None,
        };
        self.op_deliver(owner, hit);
        self.operator_after_attack(owner, None, 1, 0);
    }

    fn aim_attack(&mut self, owner: Uid, plan: Arc<Plan>) {
        let wanted = self.ammo_runtime.states.get(&owner).and_then(|state| state.wanted.first().copied());
        if let Some(target) = wanted {
            let now = self.play_time;
            let mut start = self.ammo_runtime.states[&owner].aim_start;
            if start <= Fp::ZERO {
                start = now;
                self.ammo_runtime.states.get_mut(&owner).unwrap().aim_start = start;
                return;
            }
            let elapsed = now - start;
            let steps = elapsed.div(plan.values["attack@interval"]).floor_int().max(0);
            let scale = (plan.values["attack@main_atk_scale"] + plan.values["attack@ex_atk_scale"].mul(Fp::from_int(steps)))
                .min(plan.values["attack@fin_atk_scale"]);
            let amount = self.world.stats[owner as usize].atk.mul(scale).mul(plan.wanted_damage_scale);
            let kill_line = self.world.hp[target as usize] + self.world.stats[target as usize].def;
            if elapsed < plan.values["attack@aim_duration"] && amount < kill_line {
                return;
            }
            self.consume_ammo_direct(owner, 1);
            self.ordinary_ammo_hit(owner, scale.mul(plan.wanted_damage_scale), DamageType::Physical, vec![target], false);
            self.ammo_runtime.states.get_mut(&owner).unwrap().aim_start = Fp::ZERO;
        } else if let Some((target, _, _, _)) = self.select_operator_target(owner) {
            self.ordinary_ammo_hit(owner, Fp::ONE, DamageType::Physical, vec![target], true);
        }
    }

    fn arrow_attack(&mut self, owner: Uid, plan: Arc<Plan>) {
        let Some(marked) = self.ammo_runtime.states[&owner].marked else { return };
        if !self.world.alive[marked as usize] || self.ammo_runtime.states[&owner].remaining == 0 {
            return;
        }
        self.consume_ammo_direct(owner, 1);
        self.normal_spell_observers(owner,&[marked]);
        if let Some(attack) = self.world.attack[owner as usize].as_mut() {
            attack.timer.next();
        }
        let centre = self.world.pos[marked as usize];
        // 标记周围未给半径，按相邻格 1.1 格随机选择目标。
        let mut candidates: Vec<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
            self.world.alive[enemy as usize] && crate::route::distance(centre, self.world.pos[enemy as usize]) <= Fp::from_data(1.1)
        }).collect();
        if candidates.is_empty() {
            candidates.push(marked);
        }
        for _ in 0..plan.values["attack@s3_max_hit_num"].floor_int().max(0) {
            let target = candidates[self.roll_index(candidates.len())];
            let amount = self.world.stats[owner as usize].atk.mul(plan.values["attack@s3_atk_scale"]);
            self.deal_normal_damage_ex(owner, target, amount, DamageType::Physical, Fp::ZERO, Fp::ZERO, false);
            self.literal_cc_status(owner, target, "stun", plan.values["attack@s3_stun"]);
        }
        self.operator_after_attack(owner, None, 1, 0);
    }

    fn energy_attack(&mut self, owner: Uid, plan: Arc<Plan>) {
        let Some((target, _, _, _)) = self.select_operator_target(owner) else { return };
        let next = self.ammo_runtime.states[&owner].spell + 1;
        let transposed = next % 3 == 0 && self.ammo_runtime.states[&owner].remaining >= 3;
        self.consume_ammo_direct(owner, if transposed { 3 } else { 1 });
        self.ordinary_ammo_hit(owner, plan.values["attack@base_atk_scale"], DamageType::Magical, vec![target], false);
        self.ammo_runtime.chains.push(Chain {
            source: owner,
            due: self.play_time + plan.values["attack@delay"],
            delay: plan.values["attack@delay"],
            origin: self.world.pos[target as usize],
            remaining: if transposed { plan.values["merge_hit_cnt"].floor_int().max(1) as u32 } else { 1 },
            scale: plan.values["attack@bounce_atk_scale"],
            visited: [target].into_iter().collect(),
        });
    }

    pub(crate) fn ammo_direct_attack(&mut self, owner: Uid) -> bool {
        let Some(plan) = self.ammo_runtime.states.get(&owner).map(|state| state.plan.clone()) else { return false };
        if matches!(plan.kind, Kind::Token | Kind::Takeoff) {
            return self.ammo_special_attack(owner, plan).unwrap_or(false);
        }
        match plan.kind {
            Kind::LockBombard | Kind::CounterAmmo => {},
            Kind::CloseVolleyMagic => {
                let targets = self.select_operator_targets(owner, usize::MAX);
                if targets.is_empty() {
                    return true;
                }
                self.ordinary_ammo_hit(owner, plan.values["attack@s2.atk_scale"], DamageType::Physical, targets, true);
            }
            Kind::AimShot => self.aim_attack(owner, plan),
            Kind::ArrowRain => self.arrow_attack(owner, plan),
            Kind::EnergyBounce => self.energy_attack(owner, plan),
            Kind::McnistShield => {
                if let Some((target, _, _, _)) = self.select_operator_target(owner) {
                    let dtype = self.world.attack[owner as usize].unwrap().damage_type;
                    self.ordinary_ammo_hit(owner, Fp::ONE, dtype, vec![target], true);
                }
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn ammo_scale_for_target(&self, owner: Uid, target: Uid, healer: bool) -> Fp {
        let Some(state) = self.ammo_runtime.states.get(&owner) else { return Fp::ONE };
        if healer {
            if state.plan.kind == Kind::MedicalUnit {
                return state.plan.values["attack@heal_scale"];
            }
            return if self.ammo_abnormal_heal_target(owner, target) == Some(true) {
                state.plan.heal_scale.unwrap_or(Fp::ONE)
            } else {
                Fp::ONE
            };
        }
        let abnormal = self.world.abnormal[target as usize];
        if abnormal & crate::buff::ABN_STUNNED != 0 {
            if let Some(scale) = state.plan.stun_scale { return scale; }
        }
        if abnormal & crate::buff::ABN_FROZEN != 0 {
            if let Some(scale) = state.plan.frozen_scale { return scale; }
        }
        Fp::ONE
    }

    pub(crate) fn ammo_on_hit(&mut self, owner: Uid, target: Uid) {
        let Some(state) = self.ammo_runtime.states.get(&owner) else { return };
        let plan = state.plan.clone();
        let spell = state.spell;
        if plan.kind == Kind::StackingAmmo {
            self.ammo_runtime.states.get_mut(&owner).unwrap().hit_targets.insert(target);
        }
        if let Some(amount) = plan.trait_heal {
            let cap = self.world.attrs[owner as usize].get(Attr::BlockCnt).floor_int().max(0) as u32;
            let state = self.ammo_runtime.states.get_mut(&owner).unwrap();
            if state.trait_spell != spell {
                state.trait_spell = spell;
                state.trait_count = 0;
            }
            if state.trait_count < cap {
                state.trait_count += 1;
                self.heal(owner, owner, amount);
            }
        }
        if let Some(life) = plan.cold_on_hit {
            self.literal_cc_status(owner, target, "cold", life);
        }
        if matches!(plan.kind, Kind::Token) {
            self.ammo_special_on_hit(owner, target);
        }
        if plan.kind == Kind::CloseVolleyMagic {
            let state = self.ammo_runtime.states.get_mut(&owner).unwrap();
            if state.effect_spell == spell {
                return;
            }
            state.effect_spell = spell;
        }
        match plan.kind {
            Kind::DelayedSplash => {
                // “周围”未给半径，按相邻格 1.1 格结算。
                self.ammo_runtime.delayed.push(Delayed {
                    source: owner,
                    due: self.play_time + plan.values["attack@splash_projectile_delay_time"],
                    origin: self.world.pos[target as usize],
                    radius: Fp::from_data(1.1),
                    scale: plan.values["attack@splash_atk_scale"],
                    dtype: DamageType::Physical,
                });
            }
            Kind::Mucus => {
                let inserted = self.ammo_runtime.states.get_mut(&owner).unwrap().mucus_hits.insert((spell, target));
                if inserted {
                    self.ammo_runtime.zones.push(Zone {
                        source: owner,
                        origin: self.world.pos[target as usize],
                        end: self.play_time + plan.values["attack@projectile_life_time"],
                        move_speed: plan.values["attack@move_speed"],
                        def: plan.values["attack@def"],
                    });
                }
            }
            Kind::CloseVolleyMagic => {
                // 溅射范围未给半径，按相邻格 1.1 格结算。
                let centre = self.world.pos[target as usize];
                let targets: Vec<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
                    self.world.alive[enemy as usize] && crate::route::distance(centre, self.world.pos[enemy as usize]) <= Fp::from_data(1.1)
                }).collect();
                for enemy in targets {
                    let magical = self.world.stats[owner as usize].atk.mul(plan.values["attack@s2.magic_atk_scale"]);
                    self.deal_damage(owner, enemy, magical, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                }
            }
            Kind::MedicalUnit => {
                let centre = self.world.pos[target as usize];
                let enemies: Vec<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
                    self.world.alive[enemy as usize] && crate::route::distance(centre, self.world.pos[enemy as usize]) <= Fp::from_data(1.1)
                }).collect();
                for enemy in enemies {
                    if enemy != target {
                        let amount = self.world.stats[owner as usize].atk.mul(plan.values["attack@atk_scale"]);
                        self.deal_damage(owner, enemy, amount, DamageType::True, Fp::ZERO, Fp::ZERO);
                    }
                    self.literal_cc_status(owner, enemy, "sluggish", plan.values["attack@sluggish"]);
                }
                let allies: Vec<_> = self.live_ops.iter().copied().filter(|&ally| {
                    self.world.alive[ally as usize] && crate::route::distance(centre, self.world.pos[ally as usize]) <= Fp::from_data(1.1)
                }).collect();
                for ally in allies {
                    let amount = self.world.stats[owner as usize].atk.mul(plan.values["attack@heal_scale"]);
                    self.heal(owner, ally, amount);
                }
            }
            Kind::BurningAmmo => {
                if self.world.element[target as usize].until[3] > self.play_time {
                    let amount = self.world.stats[owner as usize].atk.mul(plan.values["attack@atk_scale"]);
                    self.deal_damage(owner, target, amount, DamageType::Elemental, Fp::ZERO, Fp::ZERO);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn ammo_after_heal(&mut self, owner: Uid, target: Uid) {
        if self.ammo_abnormal_heal_target(owner, target) != Some(true) {
            return;
        }
        for buff in self.buffs.by_owner.get(target as usize).cloned().unwrap_or_default() {
            if !self.buffs.insts[buff as usize].finished && cleansable(self.buffs.spec_of(buff).abnormal) {
                self.remove_buff(buff, "ammo_cleanse");
            }
        }
    }

    pub(crate) fn ammo_after_attack(&mut self, owner: Uid) {
        if !self.ammo_runtime.states.get(&owner).is_some_and(|state| state.pending_end) {
            return;
        }
        if let Some(active) = self.skill_state(owner).and_then(|skill| skill.active) {
            self.remove_buff(active, "ammo_depleted");
        }
    }

    pub(crate) fn ammo_penetration(&self, owner: Uid) -> Fp {
        self.ammo_runtime.states.get(&owner).map_or(Fp::ZERO, |state| state.plan.penetrate_fixed)
    }

    fn tick_aim(&mut self) {
        let now = self.play_time;
        let owners: Vec<_> = self.ammo_runtime.states.iter()
            .filter(|(_, state)| state.plan.kind == Kind::AimShot)
            .map(|(&owner, _)| owner)
            .collect();
        for owner in owners {
            let interval = self.ammo_runtime.states[&owner].plan.wanted_interval;
            let candidates: Vec<_> = self.live_hostiles().iter().copied().filter(|&target| {
                let template = self.world.enemy[target as usize].map(|enemy| enemy.template as usize).unwrap_or(0);
                self.level.enemies[template].level_type > 0 && self.multi_target_in_range(owner, target)
            }).collect();
            for target in candidates {
                let state = self.ammo_runtime.states.get_mut(&owner).unwrap();
                let start = *state.wanted_candidates.entry(target).or_insert(now);
                if now - start >= interval {
                    state.wanted.insert(target);
                }
            }
        }
    }

    fn tick_lock(&mut self) {
        let now = self.play_time;
        let owners: Vec<_> = self.ammo_runtime.states.iter()
            .filter(|(_, state)| state.plan.kind == Kind::LockBombard && state.next_effect <= now && state.remaining > 0)
            .map(|(&owner, _)| owner)
            .collect();
        for owner in owners {
            let locked = &self.ammo_runtime.states[&owner].locks;
            let target = self.select_operator_targets(owner, usize::MAX)
                .into_iter().find(|target| !locked.iter().any(|(old, _)| old == target))
                .or_else(|| self.select_operator_target(owner).map(|selected| selected.0));
            let Some(target) = target else { continue };
            let position = self.world.pos[target as usize];
            let state = self.ammo_runtime.states.get_mut(&owner).unwrap();
            state.remaining -= 1;
            state.locks.push((target, position));
            state.next_effect += state.plan.values["attack@aim_interval"];
            let empty=state.remaining==0;
            self.equipment_attack_ammo_consumed(owner,1);
            self.stats_ammo(owner,1);
            if empty {
                if let Some(active) = self.skill_state(owner).and_then(|skill| skill.active) {
                    self.remove_buff(active, "ammo_depleted");
                }
            }
        }
    }

    fn tick_chains(&mut self) {
        let now = self.play_time;
        let mut index = 0;
        while index < self.ammo_runtime.chains.len() {
            if self.ammo_runtime.chains[index].due > now {
                index += 1;
                continue;
            }
            let mut chain = self.ammo_runtime.chains.remove(index);
            let origin = chain.origin;
            let next = self.live_hostiles().iter().copied()
                .filter(|target| self.world.alive[*target as usize] && !chain.visited.contains(target))
                .map(|target| (crate::route::distance(origin, self.world.pos[target as usize]), target))
                .filter(|(distance, _)| *distance <= Fp::from_data(1.7))
                .min_by_key(|(distance, target)| (*distance, *target));
            if let Some((_, target)) = next {
                let amount = self.world.stats[chain.source as usize].atk.mul(chain.scale);
                self.deal_damage(chain.source, target, amount, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                chain.visited.insert(target);
                chain.remaining = chain.remaining.saturating_sub(1);
                chain.origin = self.world.pos[target as usize];
            } else {
                chain.remaining = 0;
            }
            if chain.remaining > 0 {
                chain.due += chain.delay;
                self.ammo_runtime.chains.insert(index, chain);
            }
        }
    }

    fn tick_shields(&mut self) {
        let owners: Vec<_> = self.ammo_runtime.states.iter()
            .filter(|(_, state)| state.plan.kind == Kind::McnistShield)
            .map(|(&owner, _)| owner)
            .collect();
        for owner in owners {
            let targets: Vec<_> = self.ammo_runtime.states[&owner].barrier.keys().copied().collect();
            for target in targets {
                let previous = self.ammo_runtime.states[&owner].barrier[&target];
                let current = self.healing_shield_amount(target).unwrap_or(Fp::ZERO);
                if previous > Fp::ZERO && current == Fp::ZERO {
                    let centre = self.world.pos[target as usize];
                    let plan = self.ammo_runtime.states[&owner].plan.clone();
                    let enemies: Vec<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
                        self.world.alive[enemy as usize] && crate::route::distance(centre, self.world.pos[enemy as usize]) <= plan.values["range_radius"]
                    }).collect();
                    for enemy in enemies {
                        let amount = self.world.stats[owner as usize].atk.mul(plan.values["atk_scale"]);
                        self.deal_damage(owner, enemy, amount, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                        let mut spec = BuffSpec::simple("ammo_tremble", SourceKind::Skill, Some(plan.values["not_combat"]), vec![]);
                        spec.abnormal = crate::buff::ABN_DISARMED_COMBAT;
                        spec.native_abnormal_flags = Ok(1i64 << 31);
                        spec.native_abnormal_combos = Ok(0);
                        let spec = self.buffs.register(spec);
                        self.add_buff(spec, enemy, Some(owner));
                    }
                    let mut rebuilt = Fp::ZERO;
                    if self.ammo_runtime.states[&owner].remaining > 0 {
                        self.consume_ammo_direct(owner, 1);
                        if self.ammo_runtime.states[&owner].remaining > 0 {
                            rebuilt = self.world.stats[target as usize].max_hp.mul(plan.values["hp_ratio"]);
                            self.grant_healing_shield(owner, target, rebuilt, rebuilt, Fp::from_int(3600), None);
                        } else if let Some(active) = self.skill_state(owner).and_then(|skill| skill.active) {
                            self.remove_buff(active, "ammo_depleted");
                        }
                    }
                    self.ammo_runtime.states.get_mut(&owner).unwrap().barrier.insert(target, rebuilt);
                } else {
                    self.ammo_runtime.states.get_mut(&owner).unwrap().barrier.insert(target, current);
                }
            }
        }
    }

    pub(crate) fn tick_ammo(&mut self) {
        self.tick_ammo_special();
        self.tick_aim();
        self.tick_lock();
        self.tick_chains();
        self.tick_shields();
        let now = self.play_time;
        let burning: Vec<_> = self.ammo_runtime.states.iter()
            .filter(|(_, state)| state.plan.kind == Kind::BurningAmmo && state.next_effect <= now)
            .map(|(&owner, _)| owner)
            .collect();
        for owner in burning {
            if let Some(state) = self.ammo_runtime.states.get_mut(&owner) {
                state.next_effect += Fp::ONE;
            }
            let amount = self.world.stats[owner as usize].max_hp.mul(self.ammo_runtime.states[&owner].plan.values["lose_hp_scale"]);
            self.deal_damage(owner, owner, amount, DamageType::True, Fp::ZERO, Fp::ZERO);
        }
        let mut index = 0;
        while index < self.ammo_runtime.delayed.len() {
            if self.ammo_runtime.delayed[index].due > now {
                index += 1;
                continue;
            }
            let delayed = self.ammo_runtime.delayed.remove(index);
            let targets: Vec<_> = self.live_hostiles().iter().copied().filter(|&target| {
                self.world.alive[target as usize]
                    && crate::route::distance(delayed.origin, self.world.pos[target as usize]) <= delayed.radius
            }).collect();
            for target in targets {
                let amount = self.world.stats[delayed.source as usize].atk.mul(delayed.scale);
                self.deal_damage(delayed.source, target, amount, delayed.dtype, Fp::ZERO, Fp::ZERO);
            }
        }
        self.ammo_runtime.zones.retain(|zone| zone.end > now);
        let mut wanted = BTreeSet::new();
        for zone in &self.ammo_runtime.zones {
            // 粘液“范围内”未给半径，按相邻格 1.1 格结算；空中/浮空不受影响。
            for &target in &self.live_hostiles() {
                let u = target as usize;
                let ground = !self.world.enemy[u].is_some_and(|enemy| enemy.flying)
                    && self.world.abnormal[u] & crate::buff::ABN_LEVITATE == 0;
                if ground && self.world.alive[u] && crate::route::distance(zone.origin, self.world.pos[u]) <= Fp::from_data(1.1) {
                    wanted.insert((zone.source, target));
                }
            }
        }
        let mut held = std::mem::take(&mut self.ammo_runtime.mucus_held);
        held.retain(|key, buff| {
            if wanted.contains(key) {
                true
            } else {
                self.remove_buff(*buff, "ammo_mucus_end");
                false
            }
        });
        for (source, target) in wanted {
            if held.contains_key(&(source, target)) {
                continue;
            }
            let Some(zone) = self.ammo_runtime.zones.iter().find(|zone| zone.source == source) else { continue };
            let spec = self.buffs.register(BuffSpec::simple(
                "ammo_mucus",
                SourceKind::Skill,
                None,
                vec![
                    (Attr::MoveSpeed, FormulaItem::Multiplier, zone.move_speed),
                    (Attr::Def, FormulaItem::Addition, zone.def),
                ],
            ));
            if let Some(buff) = self.add_buff(spec, target, Some(source)) {
                held.insert((source, target), buff);
            }
        }
        self.ammo_runtime.mucus_held = held;
    }

    pub fn ammo_on_element_burst(&mut self, element: u8) {
        if element != 3 {
            return;
        }
        for state in self.ammo_runtime.states.values_mut().filter(|state| state.plan.kind == Kind::BurningAmmo) {
            state.remaining += state.plan.values["ammo_recover"].floor_int().max(0) as u32;
            state.pending_end = false;
        }
    }

    pub(crate) fn ammo_lethal(&mut self, owner: Uid, next_hp: Fp) -> Option<Fp> {
        if next_hp > Fp::ZERO {
            return None;
        }
        let state = self.ammo_runtime.states.get_mut(&owner)?;
        if state.plan.kind != Kind::LethalAmmo {
            return None;
        }
        let cost = state.plan.values["ammo_cost"].floor_int().max(0) as u32;
        if state.remaining < cost {
            return None;
        }
        state.remaining -= cost;
        let empty=state.remaining==0;
        self.equipment_attack_ammo_consumed(owner,cost);
        self.stats_ammo(owner,cost);
        if empty {
            if let Some(active) = self.skill_state(owner).and_then(|skill| skill.active) {
                self.remove_buff(active, "ammo_depleted");
            }
        }
        Some(Fp::ONE)
    }

    pub(crate) fn ammo_after_damage(&mut self, source: Option<Uid>, target: Uid) {
        let Some(source) = source.filter(|source| self.world.enemy[*source as usize].is_some()) else { return };
        let Some(plan) = self.ammo_runtime.states.get(&target).map(|state| state.plan.clone())
            .filter(|plan| plan.kind == Kind::CounterAmmo) else { return };
        let now = self.play_time;
        if now < self.ammo_runtime.states[&target].counter_at || self.ammo_runtime.states[&target].remaining == 0 {
            return;
        }
        let targets = self.select_operator_targets(target, plan.values["attack@max_target"].floor_int().max(1) as usize);
        if targets.is_empty() {
            return;
        }
        self.consume_ammo_direct(target, 1);
        for enemy in targets {
            let amount = self.world.stats[target as usize].atk;
            self.deal_damage(target, enemy, amount, DamageType::Physical, Fp::ZERO, Fp::ZERO);
        }
        let ratio = plan.values["base_attack_time"];
        let period = self.world.attack[target as usize].unwrap().timer.period;
        self.ammo_runtime.states.get_mut(&target).unwrap().counter_at = now + period.mul(ratio);
        self.operator_after_attack(target, None, 1, 0);
    }

    pub(crate) fn ammo_evade(&mut self, source: Option<Uid>, target: Uid) -> bool {
        let Some(source) = source.filter(|source| self.world.enemy[*source as usize].is_some_and(|enemy| enemy.apply_way == 1)) else { return false };
        let Some((prob, recover)) = self.ammo_runtime.states.get(&target)
            .filter(|state| state.plan.kind == Kind::DodgeAmmo)
            .map(|state| (state.plan.values["prob"], state.plan.values["recover_cnt"].floor_int().max(0) as u32)) else { return false };
        if !self.roll(prob) {
            return false;
        }
        if let Some(state) = self.ammo_runtime.states.get_mut(&target) {
            state.remaining = (state.remaining + recover).min(state.capacity);
            state.pending_end = false;
        }
        let (src, dst) = (self.world.uref(source), self.world.uref(target));
        self.emit(EventKind::Dodge, Some(src), Some(dst), || Payload::Dodge { prob, rule: "ammo_melee_evade" });
        true
    }

    pub(crate) fn close_ammo(&mut self, owner: Uid) -> bool {
        match self.native_burst_close(owner){
            Ok(true)=>return true,Ok(false)=>{},
            Err(why)=>{self.refuse(crate::backend::Mech::OperatorSkillState,why);return false;}
        }
        let Some((kind, plan, remaining)) = self.ammo_runtime.states.get(&owner)
            .map(|state| (state.plan.kind, state.plan.clone(), state.remaining)) else { return false };
        if matches!(kind, Kind::CloseVolley | Kind::CloseVolleyMagic) {
            for _ in 0..remaining {
                let targets = self.select_operator_targets(owner, usize::MAX);
                if targets.is_empty() {
                    break;
                }
                let target = if plan.close_random {
                    targets[self.roll_index(targets.len())]
                } else {
                    targets[0]
                };
                match kind {
                    Kind::CloseVolley => {
                        let amount = self.world.stats[owner as usize].atk.mul(plan.values["attack@atk_scale"]);
                        let targets=self.trait_summon_splash(owner,&[target]).unwrap_or_else(||vec![target]);
                        for target in targets{self.deal_damage(owner,target,amount,DamageType::Physical,Fp::ZERO,Fp::ZERO);}
                    }
                    Kind::CloseVolleyMagic => {
                        let centre = self.world.pos[target as usize];
                        let area: Vec<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
                            self.world.alive[enemy as usize] && crate::route::distance(centre, self.world.pos[enemy as usize]) <= Fp::from_data(1.1)
                        }).collect();
                        for enemy in area {
                            let physical = self.world.stats[owner as usize].atk.mul(plan.values["attack@s2.atk_scale"]);
                            self.deal_damage(owner, enemy, physical, DamageType::Physical, Fp::ZERO, Fp::ZERO);
                            let magical = self.world.stats[owner as usize].atk.mul(plan.values["attack@s2.magic_atk_scale"]);
                            self.deal_damage(owner, enemy, magical, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(state) = self.ammo_runtime.states.get_mut(&owner) {
                state.remaining = 0;
            }
            if kind == Kind::CloseVolleyMagic {
                let ratio = plan.values["attack@s2.hp_ratio"];
                if ratio > Fp::ZERO {
                    let amount = self.world.stats[owner as usize].max_hp.mul(ratio);
                    self.deal_damage(owner, owner, amount, DamageType::True, Fp::ZERO, Fp::ZERO);
                }
            }
        }
        let Some(active) = self.skill_state(owner).and_then(|skill| skill.active) else { return false };
        self.remove_buff(active, "manual_stop");
        true
    }

    pub(crate) fn finish_ammo(&mut self, owner: Uid) {
        let Some(plan) = self.ammo_runtime.states.get(&owner).map(|state| state.plan.clone()) else { return };
        self.finish_ammo_special(owner, &plan);
        let Some(state) = self.ammo_runtime.states.remove(&owner) else { return };
        if state.plan.kind == Kind::LockBombard && self.world.alive[owner as usize] {
            for (_, origin) in state.locks {
                for target in self.live_hostiles() {
                    if !self.world.alive[target as usize] {
                        continue;
                    }
                    let distance = crate::route::distance(origin, self.world.pos[target as usize]);
                    let scale = if distance <= state.plan.values["attack@dist_1"] {
                        state.plan.values["attack@proj_atk_scale_1"]
                    } else if distance <= state.plan.values["attack@dist_2"] {
                        state.plan.values["attack@proj_atk_scale_2"]
                    } else {
                        continue;
                    };
                    let amount = self.world.stats[owner as usize].atk.mul(scale);
                    self.deal_damage(owner, target, amount, DamageType::Physical, Fp::ZERO, Fp::ZERO);
                }
            }
        }
        if state.plan.kind == Kind::McnistShield {
            for target in state.barrier.keys() {
                self.clear_healing_shield(*target);
            }
        }
        if state.plan.kind == Kind::StackingAmmo && self.world.alive[owner as usize] {
            for target in state.hit_targets {
                if self.world.alive[target as usize] {
                    let amount = self.world.stats[owner as usize].atk.mul(state.plan.values["attack@final_atk_scale"]);
                    self.deal_damage(owner, target, amount, DamageType::Physical, Fp::ZERO, Fp::ZERO);
                }
            }
        }
        for (_, buff) in state.held {
            if !self.buffs.insts[buff as usize].finished {
                self.remove_buff(buff, "ammo_end");
            }
        }
    }
}

impl<S:Sink> Battle<S>{
    pub(crate) fn global_talent_sync_ammo(&mut self,o:Uid,bonus:u32){let bonus=bonus+self.small_a_ammo_bonus(o)+self.equipment_wave48_c_ammo_bonus(o)+self.equipment_attack_ammo_bonus(o);if let Some(s)=self.ammo_runtime.states.get_mut(&o){
        if bonus>s.global_bonus{s.remaining+=bonus-s.global_bonus;}else{s.remaining=s.remaining.saturating_sub(s.global_bonus-bonus);}
        s.capacity=s.capacity.saturating_sub(s.global_bonus)+bonus;s.global_bonus=bonus;s.pending_end=s.remaining==0;
    }}
}

impl<S:Sink> Battle<S>{
 pub(crate) fn small_c_ammo_energy(&mut self,o:Uid,t:Uid,units:u32)->bool{
 let Some(plan)=self.ammo_runtime.states.get(&o).map(|s|s.plan.clone()).filter(|p|p.kind==Kind::EnergyBounce)else{return false;};
 self.consume_ammo_direct(o,units);self.ordinary_ammo_hit(o,plan.values["attack@base_atk_scale"].mul(Fp::from_int(units as i64)),DamageType::Magical,vec![t],false);
 self.ammo_runtime.chains.push(Chain{source:o,due:self.play_time+plan.values["attack@delay"],delay:plan.values["attack@delay"],origin:self.world.pos[t as usize],remaining:if units>=3{plan.values["merge_hit_cnt"].floor_int()as u32}else{1},scale:plan.values["attack@bounce_atk_scale"],visited:[t].into_iter().collect()});true
 }
}
