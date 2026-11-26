//! [STUB /AbstractBasicAttack] Description-driven ordinary attacks.
//! Unstated timing: immediate spell, one base interval per idle reload/charge,
//! half-second aftershock; boomerang return uses round-trip distance / 5 tiles/s.
use crate::{
    attributes::Attr,
    battle::Battle,
    buff::{AttackMod, Effect},
    data::DamageType,
    event::Sink,
    fp::Fp,
    trait_combat::{Kind, Plan},
    world::{OpHit, Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Runtime {
    pub(crate) ordinary: BTreeSet<Uid>,
    states: BTreeMap<Uid, State>,
    aftershocks: Vec<(Fp, Uid, Uid, Fp, DamageType)>,
}
struct State {
    mag: crate::hunter_reload::Magazine,
    charge: u32,
    extra_charge:u32,
    last: Fp,
    returning: Fp,
}

impl<S: Sink> Battle<S> {
    pub(crate) fn trait_combat_on_deploy(&mut self, o: Uid) {
        if self
            .trait_combat_plan(o)
            .is_some_and(|p| p.kind == Kind::Ambusher)
        {
            // Text only states lower priority; one taunt tier participates in
            // both ordinary enemy targeting and skill selectors.
            let spec = crate::buff::BuffSpec::simple(
                "literal_ambusher_trait",
                crate::buff::SourceKind::Talent,
                None,
                vec![(
                    Attr::TauntLevel,
                    crate::attributes::FormulaItem::Addition,
                    Fp::from_int(-1),
                )],
            );
            let spec = self.buffs.register(spec);
            self.add_buff(spec, o, Some(o));
        }
    }

    pub(crate) fn trait_combat_plan(&self, o: Uid) -> Option<&Plan> {
        self.world
            .op
            .get(o as usize)?
            .as_ref()
            .and_then(|c| self.ops[c.template as usize].trait_combat.as_ref())
    }
    pub fn trait_combat_resources(&self, o: Uid) -> Option<(u32, u32, Fp)> {
        // [STUB ChargeSpeed] Modules query the ordinary resource interface;
        // compressed talent/skill energy is still stored attack energy.
        if let Some(energy) = self.hosted_stored_attack_energy(o) {
            return Some((0, energy, Fp::ZERO));
        }
        let s = self.trait_combat_runtime.states.get(&o)?;
        Some((s.mag.count, s.charge + s.extra_charge, s.returning))
    }
    /// [STUB ChargeableMagicAttack] The ordinary attack owner determines both
    /// resource reads and spending. A parallel trait counter must not add shots.
    /// P3 mystic: the Charge trait's blackboard "times" -- the chargeable
    /// group's m_maxChargeTimes (AbilityChargeableGroup.DoSetData f70060).
    pub(crate) fn trait_charge_max(&self, o: Uid) -> Option<u32> {
        self.trait_combat_plan(o).filter(|p| p.kind == Kind::Charge).map(|p| p.count)
    }
    /// The Charge trait's "merge_cnt" (None without it).
    pub(crate) fn trait_charge_merge(&self, o: Uid) -> Option<u32> {
        self.trait_combat_plan(o).filter(|p| p.kind == Kind::Charge && p.merge > 0).map(|p| p.merge)
    }
    /// The stored charges (one counter for the hosted group and the literal
    /// Charge trait of the skill modes it does not host).
    pub(crate) fn trait_charge_count(&self, o: Uid) -> u32 {
        self.trait_combat_runtime.states.get(&o).map_or(0, |s| s.charge)
    }
    pub(crate) fn trait_charge_set(&mut self, o: Uid, n: u32) {
        let Some(p) = self.trait_combat_plan(o).cloned() else { return };
        let now = self.play_time;
        self.trait_combat_runtime.states.entry(o).or_insert(State {
            mag: crate::hunter_reload::Magazine::with_empty_bonus(p.count, now, p.reload_extra),
            charge: 0,
            extra_charge: 0,
            last: now,
            returning: Fp::ZERO,
        }).charge = n;
    }
    fn hosted_stored_attack_energy(&self, o: Uid) -> Option<u32> {
        self.small_c_stored_attack_energy(o)
            .or_else(|| self.misc_stored_attack_energy(o))
            .or_else(|| self.active_talent_stored_attack_energy(o))
    }
    pub(crate) fn trait_combat_preference(&self, o: Uid, t: Uid) -> Fp {
        match self.trait_combat_plan(o).map(|p| p.kind) {
            Some(Kind::LowestDef) => self.world.stats[t as usize].def,
            Some(Kind::Heaviest) => Fp::from_int(-self.effective_enemy_mass(t)),
            _ => Fp::ZERO,
        }
    }
    fn trait_combat_in_range(&self, o: Uid, t: Uid) -> bool {
        let Some(op) = self.world.op[o as usize].as_ref() else {
            return false;
        };
        let c = World::cell_of(self.world.pos[t as usize]);
        if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= self.level.width {
            return false;
        }
        let b = (c.row * self.level.width + c.col) as usize;
        op.range_bits[b / 64] & (1u64 << (b % 64)) != 0
    }
    fn trait_combat_candidates(&self, o: Uid) -> Vec<Uid> {
        let (_, mask) = self.op_target_free_masks(o);
        self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && !self.world.disappeared[t as usize]
                    && self.world.abnormal[t as usize] & mask == 0
                    && self.active_field_can_affect(Some(o), t)
                    && self.small_b_target_allowed(o, t)
                    && self.trait_combat_in_range(o, t)
            })
            .collect()
    }
    pub(crate) fn trait_combat_packets(&mut self, o: Uid, input: &[Uid]) -> Vec<(Uid, Fp)> {
        let Some(p) = self.trait_combat_plan(o).cloned() else {
            return input.iter().map(|&t| (t, Fp::ONE)).collect();
        };
        let Some(&first) = input.first() else {
            return vec![];
        };
        let own_blocked = self.live_hostiles().iter()
            .any(|&t| self.world.alive[t as usize] && self.world.blocked_by[t as usize] == Some(o));
        let mut ts = input.to_vec();
        let candidates = self.trait_combat_candidates(o);
        use Kind::*;
        match p.kind {
            Blocked | Push => {
                // Centurion wording means up to block count, including ranged
                // enemies in range when fewer enemies are currently blocked.
                ts = self.select_operator_targets(
                    o,
                    self.world.attrs[o as usize]
                        .get(Attr::BlockCnt)
                        .floor_int()
                        .max(1) as usize,
                );
            }
            Ambusher | Scatter | LineArea => ts = candidates,
            ArtsArea | PhysicalArea | Aftershock | SplashHalf => {
                ts = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && !self.world.disappeared[t as usize]
                            && self.target_side_matches(o, t, 2)
                            && self.active_field_can_affect(Some(o), t)
                            && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET
                                == 0
                            && (p.kind != Aftershock || self.changeable_motion_mode(t) == 0)
                            && input.iter().any(|&center|crate::route::distance(self.world.pos[center as usize],self.world.pos[t as usize])<=p.radius)
                    })
                    .collect();
            }
            Fortress if !own_blocked => {
                ts = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.changeable_motion_mode(t) == 0
                            && self.active_field_can_affect(Some(o), t)
                            && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET
                                == 0
                            && input.iter().any(|&center|crate::route::distance(self.world.pos[center as usize],self.world.pos[t as usize])<=p.radius)
                    })
                    .collect();
            }
            Chain => {
                ts = vec![first];
                // Unspecified hop radius/order: nearest distinct live enemy
                // within 1.7 tiles of the preceding contact, stable UID ties.
                while ts.len() < p.count as usize {
                    let last = *ts.last().unwrap();
                    let next = self.live_hostiles().iter()
                        .copied()
                        .filter(|t| {
                            !ts.contains(t)
                                && self.world.alive[*t as usize]
                                && self.active_field_can_affect(Some(o), *t)
                                && self.world.abnormal[*t as usize]
                                    & crate::buff::ABN_TARGET_FREE_SET
                                    == 0
                                && crate::route::distance(
                                    self.world.pos[last as usize],
                                    self.world.pos[*t as usize],
                                ) <= Fp::from_data(1.7)
                        })
                        .min_by_key(|&t| {
                            (
                                crate::route::distance(
                                    self.world.pos[last as usize],
                                    self.world.pos[t as usize],
                                ),
                                t,
                            )
                        });
                    let Some(t) = next else {
                        break;
                    };
                    ts.push(t);
                }
            }
            _ => {}
        }
        let extra_cap=self.world.op[o as usize].as_ref().and_then(|x|self.ops[x.template as usize].small_a_talents.iter().find(|p|p.kind==crate::talent_small_a::Kind::EnergyDamage)).and_then(|p|p.bb.get("times_2")).map_or(0,|v|v.floor_int().max(0)as u32);
        let elite=input.first().is_some_and(|&t|self.world.enemy[t as usize].is_some_and(|e|self.level.enemies[e.template as usize].level_type>0));
        let stored_scale=self.world.op[o as usize].as_ref().and_then(|x|self.ops[x.template as usize].small_a_talents.iter().find(|p|p.kind==crate::talent_small_a::Kind::EnergyDamage)).map_or(Fp::ONE,|p|p.v("atk_scale"));
        let charges = if p.kind == Charge && self.hosted_stored_attack_energy(o).is_none() {
            self.trait_combat_runtime
                .states
                .get_mut(&o)
                .map(|s| {
                    let c = s.charge+if elite{s.extra_charge.min(extra_cap)}else{0};
                    s.charge = 0;
                    if elite{s.extra_charge=0;}
                    c
                })
                .unwrap_or(0)
        } else {
            0
        };
        let op = self.world.op[o as usize].as_ref().unwrap();
        let origin = op.tile;
        let direction = op.range_dir;
        ts.into_iter()
            .enumerate()
            .map(|(i, t)| {
                let scale = match p.kind {
                    Instructor if self.world.blocked_by[t as usize] != Some(o) => p.scale,
                    Lord if self.world.blocked_by[t as usize] != Some(o) => {
                        let ti = op.template as usize;
                        if self.ops[ti].split_skill_unscaled
                            && op.skill.is_some_and(|s| s.active.is_some())
                        {
                            Fp::ONE
                        } else {
                            p.scale
                        }
                    }
                    Magazine => p.scale,
                    SplashHalf if !input.contains(&t) => p.scale,
                    Scatter => self.scatter_row_scale(origin, direction, t, p.scale),
                    Chain => (0..i).fold(Fp::ONE, |k, _| k.mul(p.scale)),
                    _ => Fp::ONE,
                };
                (t, scale)
            })
            .flat_map(|(t,scale)| (0..=charges).map(move|i|(t,if i==0{scale}else{scale.mul(stored_scale)})))
            .collect()
    }
    fn scatter_row_scale(&self, origin: crate::data::Cell, direction: crate::snapshot::Direction, t: Uid, scale: Fp) -> Fp {
        let c = World::cell_of(self.world.pos[t as usize]);
        let (dr, dc) = super::deploy::rotate(0, 1, direction);
        if (c.row - origin.row) * dr + (c.col - origin.col) * dc == 1 { scale } else { Fp::ONE }
    }
    /// The Scatter trait's front-row scale on a prefab attack hit (see
    /// trait_combat_attack); 1 for any other operator.
    pub(crate) fn trait_scatter_scale(&self, o: Uid, t: Uid) -> Fp {
        let Some(p) = self.trait_combat_plan(o).filter(|p| p.kind == Kind::Scatter) else { return Fp::ONE };
        let Some(op) = self.world.op[o as usize].as_ref() else { return Fp::ONE };
        self.scatter_row_scale(op.tile, op.range_dir, t, p.scale)
    }
    fn prefab_attack_class(&self, o: Uid) -> Option<String> {
        self.character_attack_mode(o).ok()?.slot("_attack").ok()?.map(|s| s.class.clone())
    }
    fn prefab_attack_slot(&self, o: Uid) -> bool {
        self.character_attack_mode(o).and_then(|m| m.slot("_attack").map(|s| s.is_some())).unwrap_or(false)
    }
    /// P3 D6: the Slow trait's sluggish on a target hit by the prefab attack
    /// (Trait PassiveAttachmentAbility `_additiveActiveBuffs` sluggish).
    pub(crate) fn trait_slow_hit(&mut self, o: Uid, t: Uid) {
        if self.trait_combat_runtime.ordinary.contains(&o) { return; }
        let Some(p) = self.trait_combat_plan(o).filter(|p| matches!(p.kind, Kind::Slow | Kind::Chain) && p.slow > Fp::ZERO).cloned() else { return };
        self.literal_cc_status(o, t, "sluggish", p.slow);
    }
    pub(crate) fn trait_combat_hit(&mut self, o: Uid, t: Uid, a: Fp, dtype: DamageType) {
        let Some(p) = self.trait_combat_plan(o).cloned() else {
            return;
        };
        if p.slow > Fp::ZERO {
            self.literal_cc_status(o, t, "sluggish", p.slow);
        }
        if p.kind == Kind::Aftershock {
            // Assumption: prose specifies two half-strength aftershocks but
            // no spacing; retain the existing half-second delay between them.
            for n in 1..p.count {
                self.trait_combat_runtime.aftershocks.push((
                    self.play_time+p.delay.mul(Fp::from_int(n as i64)),o,t,a.mul(p.scale),dtype,
                ));
            }
        }
    }
    pub(crate) fn trait_combat_evade(&mut self, t: Uid, dtype: DamageType) -> bool {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical)
            || !self
                .trait_combat_plan(t)
                .is_some_and(|p| p.kind == Kind::Ambusher)
        {
            return false;
        }
        self.rng_rolls += 1;
        self.rng.next_f64() < self.trait_combat_plan(t).unwrap().scale.to_f64()
    }
    fn trait_uses_native_single_ranged_attack(&self, owner: Uid) -> bool {
        let Some(op) = self.world.op[owner as usize].as_ref() else { return false };
        let template = &self.ops[op.template as usize];
        let Some(index) = template.default_mode_index.map(usize::from) else { return false };
        let id = &template.char_id;
        let Ok(default) = crate::character_attack_flow::mode(id, Some(index)) else {
            return false;
        };
        let Ok(current) = self.character_attack_mode(owner) else { return false };
        if !std::ptr::eq(current, default)
            || !matches!(current.slot("_combat"), Ok(None))
            || !matches!(current.slot("_attackTrigger"), Ok(Some(trigger))
                if trigger.class == "SelectorTrigger")
        {
            return false;
        }
        let Ok(Some(slot)) = current.slot("_attack") else { return false };
        if slot.class != "RangedAttack"
            || !crate::opprefab::modes(id).and_then(|modes| modes.get(&current.name))
                .is_some_and(|attack| attack.class == "RangedAttack"
                    && attack.selector == "AdvancedSelector" && attack.single()
                    && attack.active_buffs.is_empty())
            || !matches!(crate::attack_timing::record_for_slot(id, index, false),
                Ok(Some(record)) if record.class == "RangedAttack" && record.refused.is_none()
                    && record.group.is_none())
            || !matches!(crate::ability_cooldown::strategy(&slot.path, &slot.class), Ok(Some(_)))
        {
            return false;
        }
        let prefabs = crate::prefab::get();
        prefabs.op_projectile.get(id).and_then(|key| prefabs.projectiles.get(key))
            .and_then(|projectile| projectile.speed).is_some_and(|speed| speed > 0.0)
    }

    pub(crate) fn trait_combat_attack(&mut self, o: Uid) -> bool {
        // [STUB Blessing/Heal] The skill's healing half uses the ordinary
        // friendly selector and Heal settlement, never this enemy-only cast.
        if self.support_blessing_heal(o){return false;}
        let Some(p) = self.trait_combat_plan(o).cloned() else {
            return false;
        };
        // P3 D6: a per-hit trait (sluggish on the hit target) never changes
        // the targets; with a prefab `_attack` slot the attack is that slot's
        // cast and projectile (char_278_orchid RangedAttack, OnAttack 0.567 s,
        // projectile_orchid speed 10; PC trace 20261116-185152 first hit 523),
        // the slow lands with the hit (`trait_slow_hit`).
        if p.kind == Kind::Slow && self.prefab_attack_slot(o) { return false; }
        // A plain Default RangedAttack owns the clip and projectile for
        // both close-range shooters and primal casters. Their trait captions
        // do not attach an extra operation to this slot.
        if matches!(p.kind, Kind::Close | Kind::Elemental)
            && self.trait_uses_native_single_ranged_attack(o)
        {
            return false;
        }
        // A bound mode projectile supplies all attack effects through its
        // ActionArray. Let the authored attack slot select and time the shot.
        if p.kind == Kind::Elemental && self.mode_buff_projectile(o).is_some() {
            return false;
        }
        // The Lord trait (可以进行远程攻击，但此时攻击力降低至80%) is the prefab
        // UnitMode split (C10-O, `combat_split`): `_combat` MeleeAttack while
        // blocking, `_attack` RangedAttack at the trait atk scale otherwise.
        // With that split the attack is the prefab cast and its projectile,
        // not an instant literal hit: device 03-08 (P3 trace 20261119-002714)
        // Lappland finds rogue_2 at 1035 and creates projectile_whitew_atk at
        // 1053 (RangedAttack OnAttack 0.6 s), finds gopro_2 at 1524 and
        // creates it at 1542 (hit 1545); the literal host settled at once.
        if p.kind == Kind::Lord && self.world.op[o as usize].as_ref().is_some_and(|op| self.ops[op.template as usize].combat_split.is_some()) { return false; }
        // The Chain trait (攻击…在3个敌人间跳跃) is the RangedAttack's
        // ChainLightningHitBehaviour projectile (`projectile_hits::ChainHit`):
        // P3 c10-pudd projectile 729, hit 732 (the literal host settled at 712).
        if p.kind == Kind::Chain && self.world.op[o as usize].as_ref().is_some_and(|op| self.ops[op.template as usize].attack_hits.as_ref().is_some_and(|h| h.chain.is_some())) {
            return false;
        }
        // [STUB HitBehaviour.OnProjectileStop] An authored projectile owns
        // its reach/aftershock stages; do not also queue literal trait hits.
        if p.kind == Kind::Aftershock && self.world.op[o as usize].as_ref().is_some_and(|op| self.ops[op.template as usize].attack_hits.is_some()) {
            return false;
        }
        // The Charge trait (找不到攻击目标时…储存起来之后一齐发射) is the mode's
        // MultiChargeRangedAttack with its chargeable group (mystic_charge.rs).
        if p.kind == Kind::Charge && self.mystic_slot(o).is_some() {
            return false;
        }
        // The Scatter trait (攻击范围内的所有敌人，对自己前方一横排的敌人攻击力提升)
        // is the prefab MeleeAttack over every enemy in range (area_melee,
        // `_selectTargetSource` 1 + AutoLoadBoxRange) that waits for its
        // attack event; the front row's scale rides on its hits
        // (trait_scatter_scale). Device 03-08 (P3 trace 20261119-002714):
        // Executor (char_279_excu) leaves BORN at 1592, casts at 1593 and
        // hits at 1616 (rogue_2 1080 = 1.5 x 720, gopro_2 / gopro_3 720);
        // the literal host settled at 1593.
        if p.kind == Kind::Scatter && self.world.op[o as usize].as_ref().is_some_and(|op| self.ops[op.template as usize].area_melee.is_some()) {
            return false;
        }
        // The Double trait (普通攻击造成两次伤害) is the prefab `_attack`
        // MultiMeleeAttack (`_additionalTimes` 1): its spells land on the
        // clip's attack events (attack_timing spell_event_waits). Device
        // 06-08 (P3 trace 20261118-232745): Chen (char_010_chen) leaves BORN
        // at 842, casts at 843 and hits snsbr at 862 and 872; the literal host
        // settled both at 843.
        if p.kind == Kind::Double && self.prefab_attack_class(o).as_deref() == Some("MultiMeleeAttack") {
            return false;
        }
        if !self.entity_after_fsm(o) {
            return true;
        }
        self.op_cooldown_tick(o);
        if self.op_is_disarmed(o)
            || self.world.abnormal[o as usize]
                & (crate::buff::ABN_STUNNED
                    | crate::buff::ABN_FROZEN
                    | crate::buff::ABN_LEVITATE
                    | crate::buff::ABN_PALSY)
                != 0
        {
            return true;
        }
        if !self.normal_attack_ready(o, false, true) {
            return true;
        }
        // [STUB AbilityStandard] A typed trait preserves the selected
        // ammo skill's real attack replacement before ordinary target lookup;
        // controlled marks may continue outside the owner's current range.
        if self.ammo_direct_attack(o){return true;}
        let target = if p.kind == Kind::Aftershock {
            self.select_operator_targets(o, usize::MAX)
                .into_iter()
                .find(|&t| self.changeable_motion_mode(t) == 0)
        } else {
            self.select_operator_target(o).map(|s| s.0)
        };
        let Some(target) = target else {
            return true;
        };
        let now = self.play_time;
        if let Some(s) = self.trait_combat_runtime.states.get(&o) {
            if p.kind == Kind::Boomerang && s.returning > now
                || p.kind == Kind::Magazine && s.mag.count == 0
            {
                return true;
            }
        }
        if self.skill_ready(o) {
            let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
            if self.ops[ti].skill.as_ref().is_some_and(|s| {
                s.skill_type == crate::skill::SkillType::Auto
                    && matches!(s.family, crate::skill::Family::NextAttack(_))
            }) {
                self.cast_skill(o, "auto");
            }
        }
        let binding = self
            .buffs
            .find_spec(o, |s| matches!(s.effect, Effect::NextAttack(_)));
        // Registered replacements retain their already implemented ordinary cast,
        // selector and special hit payload instead of being flattened into a trait shot.
        if binding.is_some() {
            return false;
        }
        let modifier = binding.or_else(|| {
            self.buffs
                .find_spec(o, |s| matches!(s.effect, Effect::AttackModifier(_)))
        });
        let am = modifier
            .map(|b| match self.buffs.spec_of(b).effect {
                Effect::NextAttack(m) | Effect::AttackModifier(m) => m,
                _ => AttackMod::NORMAL,
            })
            .unwrap_or(AttackMod::NORMAL);
        self.run_owner_event(o, crate::nodes::Ev::BeforeAttack, None);
        let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
        let dtype = am
            .dtype
            .unwrap_or(self.world.attack[o as usize].unwrap().damage_type);
        let mode_max=self.equipment_mode_extra_targets(o,self.skill_state(o).is_some_and(|s|s.active.is_some()),am.max_target.max(1) as usize);
        let targets = if mode_max > 1 {
            self.select_operator_targets(o, mode_max)
        } else {
            vec![target]
        };
        if let Some(s) = self.trait_combat_runtime.states.get_mut(&o) {
            s.last = now;
            if p.kind == Kind::Magazine {
                s.mag.spend(now);
            }
            if p.kind == Kind::Boomerang {
                s.returning = now
                    + crate::route::distance(
                        self.world.pos[o as usize],
                        self.world.pos[target as usize],
                    )
                    .mul(Fp::from_int(2))
                    .div(p.projectile_speed)
                    .max(self.dt);
            }
        }
        self.face_attack_for_slot(o, target, false);
        let mode_on = self.world.op[o as usize]
            .as_ref()
            .and_then(|c| c.skill)
            .is_some_and(|s| s.active.is_some());
        let mode = if mode_on {
            self.ops[ti].skill_mode
        } else {
            crate::skill::ModeCtx::default()
        };
        self.trait_combat_runtime.ordinary.insert(o);
        self.op_deliver(
            o,
            OpHit {
                recover_sp: true,
                selector: None,
                replacement_targets: None,
                input_target: target,
                targets,
                times: am.times,
                scale: am.scale,
                dtype: am.dtype.or(mode.dtype).unwrap_or(dtype),
                healer: false,
                cc: vec![],
                proj: None,
                reselect: None,
                area: None,
            },
        );
        self.trait_combat_runtime.ordinary.remove(&o);
        if let Some(b) = binding {
            self.remove_buff(b, "replacement_finish");
            self.on_buff_finished(b, "replacement_finish");
        }
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        self.world.op_state[o as usize] = super::combat::OP_IDLE;
        self.run_owner_event(o, crate::nodes::Ev::AfterAttack, None);
        true
    }
    pub(crate) fn tick_trait_combat(&mut self) {
        for o in self.live_ops.clone() {
            let Some(p) = self.trait_combat_plan(o).cloned() else {
                continue;
            };
            if !self.world.alive[o as usize] || self.world.disappeared[o as usize] {
                continue;
            }
            if p.kind == Kind::Charge && (self.hosted_stored_attack_energy(o).is_some() || self.mystic_slot(o).is_some()) {
                continue;
            }
            let interval = self.world.attack[o as usize]
                .map(|a| a.timer.period)
                .unwrap_or(Fp::ONE)
                .max(self.dt);
            let no_target = self.select_operator_target(o).is_none();
            let casting = self.world.op_cast[o as usize].is_some();
            let extra_cap=self.world.op[o as usize].as_ref().and_then(|x|self.ops[x.template as usize].small_a_talents.iter().find(|p|p.kind==crate::talent_small_a::Kind::EnergyDamage)).and_then(|p|p.bb.get("times_2")).map_or(0,|v|v.floor_int().max(0)as u32);
            let s = self.trait_combat_runtime.states.entry(o).or_insert(State {
                mag: crate::hunter_reload::Magazine::with_empty_bonus(p.count, self.play_time,p.reload_extra),
                charge: 0,
                extra_charge:0,
                last: self.play_time,
                returning: Fp::ZERO,
            });
            if p.kind == Kind::Magazine {
                s.mag.tick(self.play_time, interval, !casting);
            }
            if p.kind==Kind::Boomerang&&s.returning>Fp::ZERO&&s.returning<=self.play_time {
                s.returning=Fp::ZERO;
                self.equipment_boomerang_return(o);
                continue;
            }
            if p.kind == Kind::Charge {
                if !no_target {
                    s.last = self.play_time;
                } else if self.play_time - s.last >= interval && !casting {
                    if s.charge>=p.count {s.extra_charge=(s.extra_charge+1).min(extra_cap);}else{s.charge+=1;}
                    s.last = self.play_time;
                }
            }
        }
        let pending = std::mem::take(&mut self.trait_combat_runtime.aftershocks);
        for (at, o, t, a, dtype) in pending {
            if !self.world.alive[o as usize] || !self.world.alive[t as usize] {
                continue;
            }
            if self.play_time < at {
                self.trait_combat_runtime
                    .aftershocks
                    .push((at, o, t, a, dtype));
            } else {
                self.deal_normal_damage_ex(o, t, a, dtype, Fp::ZERO, Fp::ZERO, false);
            }
        }
    }
    pub(crate) fn trait_combat_unit_finish(&mut self, o: Uid) {
        self.trait_combat_runtime.states.remove(&o);
        self.trait_combat_runtime
            .aftershocks
            .retain(|(_, s, t, _, _)| *s != o && *t != o);
    }
}
