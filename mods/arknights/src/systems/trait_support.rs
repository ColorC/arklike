//! [STUB /Heal/AuraAbility] Shared literal support behavior.
use crate::{
    battle::Battle,
    event::Sink,
    fp::Fp,
    trait_support::{Kind, Plan},
    world::Uid,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Runtime {
    hits: BTreeMap<Uid, BTreeSet<Uid>>,
    states: BTreeMap<Uid, State>,
    far_bypass: BTreeSet<Uid>,
}
struct State {
    next: Fp,
    held: Option<u32>,
    ramp: Option<u32>,
    elapsed: Fp,
    last: Fp,
    active: bool,
    killed: bool,
    keep_def: bool,
}

impl<S: Sink> Battle<S> {
    pub(crate) fn support_heal_ignoring_far(&mut self,o:Uid,t:Uid,amount:Fp){
        // One packet only: a skill saying “不会因特性效果而降低” keeps
        // normal healing callbacks while overriding the distance penalty.
        self.support_runtime.far_bypass.insert(o);
        self.heal(o,t,amount);
        self.support_runtime.far_bypass.remove(&o);
    }
    pub(crate) fn support_take_far_bypass(&mut self,o:Uid)->bool{self.support_runtime.far_bypass.remove(&o)}
    pub(crate) fn support_trait(&self, o: Uid) -> Option<&Plan> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        self.ops[op.template as usize].support_trait.as_ref()
    }
    pub(crate) fn support_kind(&self, o: Uid, kind: Kind) -> bool {
        self.support_trait(o).is_some_and(|p| p.kind == kind)
    }
    pub(crate) fn support_deploy(&mut self, o: Uid) {
        if let Some(p) = self.support_trait(o) {
            self.support_runtime.states.insert(
                o,
                State {
                    next: self.play_time + p.interval,
                    held: None,
                    ramp: None,
                    elapsed: Fp::ZERO,
                    last: self.play_time,
                    active: false,
                    killed: false,
                    keep_def: false,
                },
            );
        }
        self.support_skill_changed(o);
        if !self.support_heal_allowed(None, o) {
            let mut b = crate::buff::BuffSpec::simple(
                "literal_support_heal_free",
                crate::buff::SourceKind::Talent,
                None,
                vec![],
            );
            b.abnormal = crate::buff::ABN_HEAL_FREE;
            b.native_abnormal_flags=Ok(1i64<<7);
            b.native_ability_events_empty=true;b.trigger_actions_known_empty=true;
            let id = self.buffs.register(b);
            self.add_buff(id, o, Some(o));
        }
    }
    pub(crate) fn support_sp_allowed(&self, o: Uid) -> bool {
        if self.sandbox54_food_allows_sp(o){return true;}
        self.support_trait(o).is_some_and(|p|p.kind==Kind::Duelist&&p.value>Fp::ZERO)
            || !self.support_kind(o, Kind::Duelist)
            || self.live_hostiles().iter().any(|&t| {
                self.world.alive[t as usize] && self.world.blocked_by[t as usize] == Some(o)
            })
    }
    fn support_hold(
        &mut self,
        o: Uid,
        slot: &mut Option<u32>,
        key: &'static str,
        mods: Vec<(crate::attributes::Attr, crate::attributes::FormulaItem, Fp)>,
        flags: u32,
    ) {
        if slot.is_some_and(|b| {
            !self.buffs.insts[b as usize].finished
                && self.buffs.spec_of(b).mods == mods
                && self.buffs.spec_of(b).abnormal == flags
        }) {
            return;
        }
        if let Some(b) = slot.take() {
            self.remove_buff(b, "support_trait_state_change");
            self.flush_finished_buff_native(b);
        }
        if mods.is_empty() && flags == 0 {
            return;
        }
        let mut spec =
            crate::buff::BuffSpec::simple(key, crate::buff::SourceKind::Talent, None, mods);
        spec.abnormal = flags;
        spec.native_abnormal_flags=Ok((if flags&crate::buff::ABN_DISARMED!=0{1i64<<11}else{0}) | (if flags&crate::buff::ABN_CAMOUFLAGE!=0{1i64<<17}else{0}));
        spec.native_ability_events_empty=true;spec.trigger_actions_known_empty=true;
        let spec = self.buffs.register(spec);
        *slot = self.add_buff(spec, o, Some(o));
    }
    pub(crate) fn support_skill_changed(&mut self, o: Uid) {
        use crate::attributes::{Attr, FormulaItem as F};
        let Some(p) = self
            .support_trait(o)
            .filter(|p| matches!(p.kind, Kind::Bearer | Kind::BearerCamouflage | Kind::Liberator | Kind::Phalanx))
            .cloned()
        else {
            return;
        };
        let active = self.skill_state(o).is_some_and(|s| s.active.is_some());
        let Some(mut st) = self.support_runtime.states.remove(&o) else {
            return;
        };
        if p.kind == Kind::Liberator {
            // [STUB PassiveBuffAbility] Linear table ramp during idle time only;
            // retain the accumulated attack throughout the skill lifetime.
            if !st.active {
                st.elapsed = (st.elapsed + self.play_time - st.last).min(p.ramp_seconds);
            }
            st.last = self.play_time;
            if st.active && !active {
                let sk = self.world.op[o as usize]
                    .as_ref()
                    .and_then(|c| self.ops[c.template as usize].skill.as_ref());
                let retain_kill = sk.is_some_and(|s| {
                    s.text.contains("技能期间若击倒敌人") && s.text.contains("不重置")
                }) && st.killed;
                let retain_charges = sk.is_some_and(|s| s.text.contains("充能耗尽前特性不重置"))
                    && self
                        .skill_state(o)
                        .is_some_and(|s| s.charges > 0 || sk.is_some_and(|d| s.sp >= d.sp_cost));
                if !retain_kill && !retain_charges {
                    st.elapsed = Fp::ZERO;
                }
            }
            let value = p.value.mul(st.elapsed.div(p.ramp_seconds));
            self.support_hold(
                o,
                &mut st.ramp,
                "literal_liberator_ramp",
                vec![(Attr::Atk, F::Multiplier, value)],
                0,
            );
        }
        if active && !st.active {
            st.killed = false;
            st.keep_def = false;
        }
        st.active = active;
        let mut flags = 0;
        let mods = match p.kind {
            Kind::Bearer if active => vec![(Attr::BlockCnt, F::FinalScaler, Fp::ZERO)],
            Kind::BearerCamouflage if active => {
                flags=crate::buff::ABN_CAMOUFLAGE;
                vec![(Attr::BlockCnt, F::FinalScaler, Fp::ZERO)]
            },
            Kind::Liberator if !active => {
                flags = crate::buff::ABN_DISARMED;
                vec![(Attr::BlockCnt, F::FinalScaler, Fp::ZERO)]
            }
            Kind::Phalanx => {
                if !active {
                    flags = crate::buff::ABN_DISARMED;
                }
                if !active || st.keep_def {
                    vec![
                        (Attr::Def, F::Multiplier, p.value),
                        (Attr::MagicResistance, F::Addition, p.idle_resistance),
                    ]
                } else {
                    vec![]
                }
            }
            _ => vec![],
        };
        self.support_hold(o, &mut st.held, "literal_support_state", mods, flags);
        if self.world.attrs[o as usize].get(Attr::BlockCnt) <= Fp::ZERO {
            for t in self.live_hostiles() {
                if self.world.blocked_by[t as usize] == Some(o) {
                    self.release_block(t);
                }
            }
        }
        self.support_runtime.states.insert(o, st);
    }
    /// [STUB ModifyBlackboardFromTrait/CreateBuffStacked] Initial literal
    /// percentage advances the existing idle ramp, then the same clock owns it.
    pub(crate) fn support_liberator_init(&mut self,o:Uid,initial:Fp){
        let Some(p)=self.support_trait(o).filter(|p|p.kind==Kind::Liberator).cloned()else{return;};
        if p.value<=Fp::ZERO{return;}
        if let Some(s)=self.support_runtime.states.get_mut(&o){s.elapsed=p.ramp_seconds.mul(initial.div(p.value).clamp(Fp::ZERO,Fp::ONE));s.last=self.play_time;}
        self.support_skill_changed(o);
    }
    pub(crate) fn support_liberator_value(&self, o: Uid) -> Fp {
        self.support_trait(o)
            .filter(|p| p.kind == Kind::Liberator)
            .and_then(|p| {
                self.support_runtime
                    .states
                    .get(&o)
                    .map(|s| p.value.mul(s.elapsed.div(p.ramp_seconds)))
            })
            .unwrap_or(Fp::ZERO)
    }
    pub(crate) fn support_liberator_full(&self, o: Uid) -> bool {
        self.support_trait(o)
            .filter(|p| p.kind == Kind::Liberator)
            .is_some_and(|p| {
                self.support_runtime
                    .states
                    .get(&o)
                    .is_some_and(|s| s.elapsed >= p.ramp_seconds)
            })
    }
    pub(crate) fn support_phalanx_keep(&mut self, o: Uid, keep: bool) {
        if let Some(st) = self.support_runtime.states.get_mut(&o) {
            st.keep_def = keep;
        }
        self.support_skill_changed(o);
    }
    pub(crate) fn support_killed(&mut self, o: Option<Uid>) {
        if let Some(st) = o.and_then(|o| self.support_runtime.states.get_mut(&o)) {
            st.killed = true;
        }
    }
    pub(crate) fn support_idle_no_attack(&self, o: Uid) -> bool {
        self.support_trait(o)
            .is_some_and(|p| matches!(p.kind, Kind::Liberator | Kind::Phalanx))
            && self.skill_state(o).is_none_or(|s| s.active.is_none())
    }
    fn tick_support_state(&mut self, o: Uid, p: &Plan) {
        let Some(mut st) = self.support_runtime.states.remove(&o) else {
            return;
        };
        while self.play_time >= st.next && matches!(p.kind, Kind::Merchant | Kind::Geek) {
            st.next += p.interval;
            if p.kind == Kind::Merchant {
                let cost = self.equipment_mode_merchant_payment(o, -p.value.floor_int());
                if !self.small_b_pay_merchant(o, cost) {
                    if self.cost < cost {
                        self.withdraw_node(o, false, true, true);
                        break;
                    }
                    let pre = self.cost;
                    self.cost -= cost;
                    self.emit_cost_change(Some(o), "support_merchant", pre, self.cost);
                    self.equipment_talent_merchant_paid(o,cost);
                }
            } else {
                // periodic_damage_by_hp_ratio[undeadable]: 1% max HP per
                // second, with the authored nonlethal floor of one HP.
                let u = o as usize;
                self.world.hp[u] =
                    (self.world.hp[u] - self.world.stats[u].max_hp.mul(p.value)).max(Fp::ONE);
            }
            if !self.world.alive[o as usize] {
                break;
            }
        }
        if self.world.alive[o as usize] {
            self.support_runtime.states.insert(o, st);
        }
    }
    pub(crate) fn support_heal_allowed(&self, src: Option<Uid>, dst: Uid) -> bool {
        src == Some(dst)
            || !self
                .support_trait(dst)
                .is_some_and(|p| matches!(p.kind, Kind::Musha | Kind::Reaper | Kind::Unhealable))
    }
    pub(crate) fn support_full_hp_target(&self, o: Uid, t: Uid) -> bool {
        self.support_kind(o, Kind::ElementHeal)
            && self.world.element[t as usize].bar[1..]
                .iter()
                .any(|&v| v > Fp::ZERO)
    }
    pub(crate) fn support_blessing_heal(&self, o: Uid) -> bool {
        self.support_kind(o, Kind::Blessing)
            && self.skill_state(o).is_some_and(|s| s.active.is_some())
    }
    pub(crate) fn support_heal_scale(&self, o: Uid, t: Uid) -> Fp {
        let Some(p) = self.support_trait(o) else {
            return Fp::ONE;
        };
        if p.kind == Kind::Blessing && self.support_blessing_heal(o) {
            return p.value;
        }
        // The near zone is the trait buff's range_id grids (data.rs bind),
        // in the operator's direction (CheckTargetInRange.Execute: source
        // Entity.get_direction).
        if p.kind == Kind::FarHeal {
            let a = self.world.op[o as usize].as_ref().unwrap();
            let c = crate::world::World::cell_of(self.world.pos[t as usize]);
            let (r, c) = (c.row - a.tile.row, c.col - a.tile.col);
            if !p.jump_grids.iter().any(|&(dr, dc)| crate::systems::deploy::rotate(dr, dc, a.range_dir) == (r, c)) {
                return p.value;
            }
        }
        Fp::ONE
    }
    pub(crate) fn support_heal_targets(&self, o: Uid, first: Uid) -> Vec<Uid> {
        let Some(p) = self
            .support_trait(o)
            .filter(|p| matches!(p.kind, Kind::Ring | Kind::Chain) || p.kind==Kind::Blessing && self.support_blessing_heal(o))
        else {
            return vec![first];
        };
        let mut out = vec![first];
        while out.len() < p.targets {
            let last = *out.last().unwrap();
            let next = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    !out.contains(&t)
                        && self.world.alive[t as usize]
                        && self.world.side[t as usize] == self.world.side[o as usize]
                        && self.support_heal_allowed(Some(o), t)
                        && self.world.abnormal[t as usize]&crate::buff::ABN_ALLY_TARGET_FREE==0
                        && (self.world.abnormal[t as usize]&crate::buff::ABN_HEAL_FREE==0||self.small_b_token_healer(o,t))
                        && self.world.hp[t as usize] < self.world.stats[t as usize].max_hp
                        && if p.kind == Kind::Chain {
                            // The existing healing-chain projectile's ConstBoxRange
                            // is x-4. Only the initial recipient uses operator range.
                            let a = crate::world::World::cell_of(self.world.pos[last as usize]);
                            let b = crate::world::World::cell_of(self.world.pos[t as usize]);
                            p.jump_grids.contains(&(b.row - a.row, b.col - a.col))
                        } else {
                            self.multi_target_in_range(o, t)
                        }
                })
                .min_by_key(|&t| {
                    (
                        self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                        t,
                    )
                });
            match next {
                Some(t) => out.push(t),
                None => break,
            }
        }
        out
    }
    pub(crate) fn support_attack_begin(&mut self, o: Uid) {
        self.support_runtime.hits.remove(&o);
    }
    pub(crate) fn support_attack_targets(&self, o: Uid, targets: Vec<Uid>) -> Vec<Uid> {
        if self.support_trait(o).is_some_and(|p|p.kind==Kind::Blessing && p.targets>targets.len()) {
            return self.select_operator_targets(o,self.support_trait(o).unwrap().targets);
        }
        if self.support_kind(o, Kind::Reaper) || self.support_kind(o, Kind::Phalanx) {
            self.select_operator_targets(o, usize::MAX)
        } else {
            targets
        }
    }
    pub(crate) fn support_normal_heal(&mut self, o: Uid, t: Uid) {
        if let Some(p) = self
            .support_trait(o)
            .filter(|p| p.kind == Kind::ElementHeal)
            .cloned()
        {
            self.healing_element(o, t, self.world.stats[o as usize].atk.mul(p.value));
        }
    }
    pub(crate) fn support_attack_hit(
        &mut self,
        src: Option<Uid>,
        dst: Uid,
        damage: Fp,
        normal: bool,
    ) {
        let Some(o) = src.filter(|&o| {
            normal
                && self.world.alive[o as usize]
                && self.world.side[o as usize] != self.world.side[dst as usize]
        }) else {
            return;
        };
        let Some(p) = self.support_trait(o).cloned() else {
            return;
        };
        match p.kind {
            Kind::Musha => self.heal(o, o, p.value),
            Kind::Reaper => {
                let limit = self.world.attrs[o as usize]
                    .get(crate::attributes::Attr::BlockCnt)
                    .floor_int()
                    .max(0) as usize;
                let hits = self.support_runtime.hits.entry(o).or_default();
                if hits.len() < limit && hits.insert(dst) {
                    self.heal(o, o, p.value);
                }
            }
            Kind::Incantation => {
                if let Some((t, _, _, _)) = self.select_heal_target(o) {
                    self.heal(o, t, damage.mul(p.value));
                }
            }
            _ => {}
        }
    }
    pub(crate) fn tick_support_traits(&mut self) {
        for o in self.live_ops.clone() {
            if let Some(p) = self.support_trait(o).cloned() {
                if self.world.alive[o as usize] {
                    self.tick_support_state(o, &p);
                    self.support_skill_changed(o);
                }
            }
            if !self.world.alive[o as usize] || !self.support_kind(o, Kind::Bard) {
                continue;
            }
            let mut rate = self.support_trait(o).unwrap().value;
            if self.skill_state(o).is_some_and(|s| s.active.is_some()) {
                let op = self.world.op[o as usize].as_ref().unwrap();
                if let Some(sk) = self.ops[op.template as usize].skill.as_ref() {
                    if sk.text.contains("特性不再恢复生命")
                        || sk.text.contains("特性变为自身每秒流失")
                    {
                        continue;
                    }
                    if sk.text.contains("特性效果") {
                        if let Some(v) = sk.blackboard_value("attack@atk_to_hp_recovery_ratio") {
                            rate = Fp::from_data(v);
                        }
                    }
                }
            }
            let amount = self.world.stats[o as usize].atk.mul(rate).mul(self.dt);
            for t in self.live_ops.clone() {
                if self.world.alive[t as usize]
                    && self.target_side_matches(o, t, 1)
                    && (self.multi_target_in_range(o, t) || self.passive_token_range(o, t))
                {
                    // Continuous recovery is regeneration, so it also affects
                    // recipients which cannot be selected for ordinary healing.
                    self.heal_ex(Some(o), t, amount.mul(self.small_a_dust_boost(o, t)), true);
                }
            }
        }
    }
    pub(crate) fn support_depart(&mut self, o: Uid) {
        self.support_runtime.far_bypass.remove(&o);
        self.support_runtime.hits.remove(&o);
        if let Some(st) = self.support_runtime.states.remove(&o) {
            for b in [st.held, st.ramp].into_iter().flatten() {
                self.remove_buff(b, "support_owner_leave");
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        data::{Cell, GameData},
        event::NullSink,
        snapshot::{Direction, Snapshot},
    };
    #[test]
    fn ordinary_heal_rejects_external_but_allows_self_and_regeneration() {
        let data = GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let mut s: Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        s.squad=vec![serde_json::from_value(serde_json::json!({"charId":"char_163_hpsts","evolvePhase":2,"level":1,"mainSkillLvl":1,"skillIndex":0,"potentialRank":0,"favorPoint":0})).unwrap(),serde_json::from_value(serde_json::json!({"charId":"char_101_sora","evolvePhase":2,"level":1,"mainSkillLvl":1,"skillIndex":1,"potentialRank":0,"favorPoint":0})).unwrap()];
        s.deploy_script.clear();
        s.skill_script.clear();
        let mut b = Battle::new(&data, &s, NullSink, false).unwrap();
        let a = b.deploy_squad_unit(0, Cell { row: 1, col: 1 }, Direction::Right, 0);
        let bard = b.deploy_squad_unit(1, Cell { row: 1, col: 2 }, Direction::Right, 0);
        b.world.hp[a as usize] = Fp::ONE;
        b.heal(bard, a, Fp::from_int(50));
        assert_eq!(b.world.hp[a as usize], Fp::ONE);
        b.heal_ex(Some(bard), a, Fp::from_int(10), false);
        assert_eq!(b.world.hp[a as usize], Fp::ONE);
        b.heal(a, a, Fp::from_int(20));
        assert_eq!(b.world.hp[a as usize], Fp::from_int(21));
        b.heal_ex(Some(bard), a, Fp::from_int(10), true);
        assert_eq!(b.world.hp[a as usize], Fp::from_int(31));
        b.withdraw_node(a, false, true, true);
        assert!(b.support_runtime.hits.get(&a).is_none());
        assert!(b.support_runtime.states.get(&a).is_none());
    }

    #[test]
    fn retainer_preserves_only_a_skill_with_a_kill_and_cleans_up_on_withdraw(){
        let data=GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let mut s:Snapshot=serde_json::from_str(include_str!("../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        s.squad=vec![serde_json::from_value(serde_json::json!({"charId":"char_4064_mlynar","evolvePhase":2,"level":1,"mainSkillLvl":1,"skillIndex":1,"potentialRank":0,"favorPoint":0})).unwrap()];
        s.deploy_script.clear();s.skill_script.clear();
        let mut b=Battle::new(&data,&s,NullSink,false).unwrap();let o=b.deploy_squad_unit(0,Cell{row:1,col:1},Direction::Right,0);
        b.play_time=Fp::from_int(40);b.tick_support_traits();assert_eq!(b.support_liberator_value(o),Fp::from_int(2));
        let mut state=b.skill_state(o).unwrap();state.active=Some(0);b.set_skill_state(o,state);
        b.support_killed(Some(o));state.active=None;b.set_skill_state(o,state);assert_eq!(b.support_liberator_value(o),Fp::from_int(2));
        state.active=Some(0);b.set_skill_state(o,state);state.active=None;b.set_skill_state(o,state);assert_eq!(b.support_liberator_value(o),Fp::ZERO);
        b.withdraw_node(o,false,true,true);assert!(!b.support_runtime.states.contains_key(&o));assert!(!b.support_liberator_full(o));
    }
}
