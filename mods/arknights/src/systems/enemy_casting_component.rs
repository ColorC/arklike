//! [STUB AbilityStandard/RebornTalent] Named ordinary casts reuse the skill
//! cast lifecycle. Reborn owns its timer, retained buffs and resulting mode.
use crate::{battle::Battle, component::CKind, event::Sink, world::Uid};

pub(crate) fn cast_key(index: usize) -> usize {
    usize::MAX - index
}

impl<S: Sink> Battle<S> {
    pub(crate) fn enemy_reborn_retains(&self,owner:Uid,id:u32)->bool {
        let Some(st)=self.world.comp[owner as usize].as_ref().filter(|s|s.reborn_left.is_some()) else{return false;};
        let Some(t)=self.comp_tpl(owner) else{return false;};
        let CKind::Reborn{handle:Some(config),..}=&self.comp_ability(t,st.reborn_ab as usize).kind else{return false;};
        config.retained.contains(&self.buffs.spec_of(id).key)
    }
    pub(crate) fn enemy_reborn_recharge(&mut self,owner:Uid) {
        // [STUB RebornTalent] “缓慢回复生命值”: duration and the authored
        // hpRechargeRatio define a linear recharge through the existing heal
        // path. Finishing still performs the ordinary reborn mode transition.
        let Some(st)=self.world.comp[owner as usize].as_ref() else{return};
        let Some(left)=st.reborn_left else{return};let i=st.reborn_ab as usize;
        let Some(t)=self.comp_tpl(owner) else{return};
        let CKind::Reborn{duration,hp_ratio,ref handle,..}=self.comp_ability(t,i).kind else{return};
        let recharge=handle.as_ref().map_or(crate::fp::Fp::ONE,|c|c.recharge);
        if duration<=crate::fp::Fp::ZERO{return;}
        let elapsed=(duration-left+self.dt).clamp(crate::fp::Fp::ZERO,duration);
        let target=self.world.stats[owner as usize].max_hp.mul(hp_ratio).mul(recharge);
        let goal=crate::fp::Fp::from_raw((i128::from(target.raw())*i128::from(elapsed.raw())/i128::from(duration.raw())) as i64);
        let amount=goal-self.world.hp[owner as usize];
        if amount>crate::fp::Fp::ZERO{self.heal(owner,owner,amount);}
    }
    pub(crate) fn enemy_casting_wrapper_start(
        &mut self,
        owner: Uid,
        plan: &crate::enemy_casting_component::Wrapper,
    ) -> Result<(), String> {
        let t = self
            .comp_tpl(owner)
            .ok_or("wrapper owner component table missing")?;
        // Resolve the complete set before attaching anything. A missing Host
        // cannot leave the wrapper's earlier children active after failure.
        let indices=plan.children.iter().map(|child| (0..self.comp_n(t))
                .find(|&i| {
                    self.comp_ability(t, i).path == child.path
                        && self.comp_ability(t, i).class == child.class
                })
                .ok_or_else(|| {
                    format!("wrapper child {}#{} not installed", child.path, child.class)
                })).collect::<Result<Vec<_>,_>>()?;
        let mut attached=Vec::new();
        for i in indices {
            let epoch = self.node_refusal_epoch;
            self.comp_attach(owner, t, i);
            attached.push(i);
            if self.node_refusal_epoch != epoch {
                for i in attached.into_iter().rev() {self.comp_detach(owner,i);}
                return Err(format!("wrapper {} child attach refused", plan.path));
            }
        }
        Ok(())
    }
    pub(crate) fn enemy_casting_wrapper_end(
        &mut self,
        owner: Uid,
        plan: &crate::enemy_casting_component::Wrapper,
    ) -> Result<(), String> {
        let t = self
            .comp_tpl(owner)
            .ok_or("wrapper owner component table missing")?;
        let mut failure=None;
        for child in plan.children.iter().rev() {
            let Some(i) = (0..self.comp_n(t))
                .find(|&i| {
                    self.comp_ability(t, i).path == child.path
                        && self.comp_ability(t, i).class == child.class
                }) else {
                    failure=Some(format!("wrapper child {}#{} not installed", child.path, child.class));
                    continue;
                };
            let epoch = self.node_refusal_epoch;
            self.comp_detach(owner, i);
            if self.node_refusal_epoch != epoch {
                failure=Some(format!("wrapper {} child detach refused", plan.path));
            }
        }
        failure.map_or(Ok(()),Err)
    }

    pub(crate) fn enemy_component_attack(&mut self, owner: Uid) -> bool {
        let Some(t) = self.comp_tpl(owner) else {
            return false;
        };
        let Some(i)=(0..self.comp_n(t)).find(|&i|self.comp_active(owner,t,i)&&matches!(&self.comp_ability(t,i).kind,CKind::CastingComponent{plan}if plan.attack_triggered&&self.multitarget_attack_slot_active(owner,plan)))else{return false;};
        if self.world.abnormal[owner as usize]
            & (crate::buff::ABN_STUNNED | crate::buff::ABN_FROZEN | crate::buff::ABN_DISARMED_ANY)
            != 0
        {
            return false;
        }
        let CKind::CastingComponent { plan } = self.comp_ability(t, i).kind.clone() else {
            return false;
        };
        let key = (owner, cast_key(i));
        if plan.native_sequence.is_some() && self.native_sequence_is_affecting(owner,&plan) {return false;}

        if plan.native_sequence.is_none() && self
            .enemy_casting_held
            .component_ready
            .get(&key)
            .is_some_and(|&at| self.play_time < at)
        {
            return false;
        }
        let plan=match self.attack_mode_payload_plan(owner,&plan){Ok(plan)=>plan,Err(why)=>{self.refuse(crate::backend::Mech::Component,why);return false;}};
        // The UnitMode's GroupTrigger selects actual eligible children; the
        // legacy FSM has no target/range representation for this group.
        let target = if let Some(tile) = &plan.tile {
            match self.enemy_casting_tile_targets(owner,tile,&[]) {
                Ok(v)=>v.first().and_then(|t|t.unit),
                Err(why)=>{self.refuse(crate::backend::Mech::Component,why);return false;}
            }
        } else if let Some(predicate) = &plan.predicate {
            match self.enemy_casting_trigger_search(owner, predicate) {
                Ok(Some(target)) => target,
                Ok(None) => return false,
                Err(why) => { self.refuse(crate::backend::Mech::Component, why); return false; }
            }
        } else if let Some(s) = &plan.selector {
            match self.find_selector_targets_rng(owner, owner, s, &[]) {
                Ok(v) => v.first().copied(),
                Err(why) => {
                    self.refuse(crate::backend::Mech::Component, why);
                    return false;
                }
            }
        } else {
            self.world.blocked_by[owner as usize].or_else(|| self.enemy_range_target(owner).0)
        };
        // [STUB GroupTrigger] A Buff condition is boolean readiness; the
        // selected child's real selector supplies its own target list.
        if target.is_none() && !plan.allow_no_target && plan.class!="AbilitySelectableGroup" {
            return false;
        }
        let cooldown = self.enemy_casting_bridge.periods.get(&(owner,plan.path.rsplit('/').next().unwrap_or("").into())).copied().unwrap_or(plan.cooldown);
        let native_sequence=plan.native_sequence.is_some();
        if self.casting_start_plan(owner, key.1, target, plan) {
            if !native_sequence {self.enemy_casting_held
                .component_ready
                .insert(key, self.play_time + cooldown);}
            true
        } else {
            false
        }
    }

    pub(crate) fn enemy_component_cast_named(&mut self, owner: Uid, name: &str) -> Option<bool> {
        self.enemy_component_cast_named_target(owner, name, None)
    }
    pub(crate) fn enemy_component_cast_named_target(
        &mut self,
        owner: Uid,
        name: &str,
        target: Option<Uid>,
    ) -> Option<bool> {
        if let Some(result)=self.casting_steal_named_target(owner,name,target){return Some(result);}
        let t = self.comp_tpl(owner)?;
        let i = (0..self.comp_n(t)).find(|&i| {
            self.comp_active(owner, t, i)
                && self.comp_ability(t, i).alias == name
                && matches!(self.comp_ability(t, i).kind, CKind::CastingComponent { .. })
        })?;
        let CKind::CastingComponent { plan } = self.comp_ability(t, i).kind.clone() else {
            return None;
        };
        // [STUB CrossRangedAttack] The written periodic four-way attack
        // emits one burst per explicit trigger. Preserve the authored delay
        // for each pending burst; its long ability cooldown must not replace
        // or cancel an earlier pending burst when the listener fires again.
        if plan.class=="CrossRangedAttack" && plan.special.as_ref().is_some_and(|d|d.cross) {
            let mut burst=(*plan).clone();burst.duration=burst.pre_delay;burst.family_mask=0;
            let key=usize::MAX/2-self.enemy_casting_held.next as usize;
            return Some(self.casting_start_attached(owner,key,target,std::sync::Arc::new(burst)));
        }
        Some(self.casting_start_attached(owner, cast_key(i), target, plan))
    }
    pub(crate) fn enemy_component_interrupt_named(
        &mut self,
        owner: Uid,
        name: &str,
    ) -> Option<bool> {
        if let Some(result)=self.attack_payload_interrupt_child(owner,name){return Some(result);}
        let t = self.comp_tpl(owner)?;
        let i = (0..self.comp_n(t)).find(|&i| {
            self.comp_active(owner, t, i)
                && self.comp_ability(t, i).alias == name
                && matches!(self.comp_ability(t, i).kind, CKind::CastingComponent { .. })
        })?;
        let path = self.comp_ability(t, i).path.clone();
        let active=self.enemy_casting_held.casts.iter().any(|((u,_),c)|*u==owner&&c.plan.path==path);
        self.enemy_casting_interrupt(owner, Some(&path));
        Some(active)
    }
    pub(crate) fn enemy_reborn_valid(
        &self,
        owner: Uid,
        config: &crate::enemy_casting_component::Reborn,
    ) -> bool {
        config.valid_buff.is_empty()
            || self
                .buffs
                .by_owner
                .get(owner as usize)
                .into_iter()
                .flatten()
                .any(|&id| {
                    let b = &self.buffs.insts[id as usize];
                    !b.finished && self.buffs.specs[b.spec as usize].key == config.valid_buff
                })
    }
    pub(crate) fn enemy_reborn_clear(
        &mut self,
        owner: Uid,
        config: Option<&crate::enemy_casting_component::Reborn>,
    ) {
        let retained = config.map(|c| c.retained.as_slice()).unwrap_or(&[]);
        let ids = self
            .buffs
            .by_owner
            .get(owner as usize)
            .cloned()
            .unwrap_or_default();
        // Unit.DoFakeDeath L48-49 calls
        // BuffContainer.ClearWithWhiteList(buffsRetainedWhenReborn, false);
        // with alsoRemoveDurableBuff false ( L135, L185) the key of
        // every durable instance joins the whitelist.
        let durable: Vec<String> = ids
            .iter()
            .filter_map(|&id| {
                let b = &self.buffs.insts[id as usize];
                let spec = &self.buffs.specs[b.spec as usize];
                (!b.finished && spec.graph.as_ref().is_some_and(|g| g.literal_durable)).then(|| spec.key.clone())
            })
            .collect();
        for id in ids {
            let b = &self.buffs.insts[id as usize];
            let key = &self.buffs.specs[b.spec as usize].key;
            if !b.finished && !retained.contains(key) && !durable.contains(key) {
                self.remove_buff(id, "fake_death");
            }
        }
    }
    pub(crate) fn enemy_reborn_cast(
        &mut self,
        owner: Uid,
        config: &crate::enemy_casting_component::Reborn,
    ) -> bool {
        // [STUB RebornTalent] The handle runs in the authored reborn mode;
        // its own landing/finish actions may advance to a later combat mode.
        if config.ability_path.is_some() {
            let epoch=self.node_refusal_epoch;
            if let Some(mode)=config.mode {self.comp_switch_mode(owner,mode,"reborn_handle");}
            if self.node_refusal_epoch!=epoch {return false;}
        }
        let Some(path) = config.ability_path.as_deref() else {
            return true;
        };
        let Some(t) = self.comp_tpl(owner) else {
            return false;
        };
        if let Some((index,plan))=self.level.enemies[t].skills.iter().enumerate().find_map(|(i,s)|{
            if let crate::enemy_skill::EnemySkillImpl::CastingBuff{plan}=s {if plan.path==path{return Some((i,plan.clone()));}}None
        }){
            let mut plan=(*plan).clone();plan.mode=None;
            return self.casting_start_plan(owner,index,None,std::sync::Arc::new(plan));
        }
        let Some(i) = (0..self.comp_n(t)).find(|&i| {
            self.comp_ability(t, i).path == path
                && matches!(self.comp_ability(t, i).kind, CKind::CastingComponent { .. })
        }) else {
            return false;
        };
        let CKind::CastingComponent { plan } = self.comp_ability(t, i).kind.clone() else {
            return false;
        };
        let mut plan=(*plan).clone();
        // The explicit reborn owner keeps its handle alive across the mode
        // change, even when the asset storing that handle belongs to an old mode.
        plan.mode=None;
        self.casting_start_plan(owner, cast_key(i), None, std::sync::Arc::new(plan))
    }
    pub(crate) fn enemy_reborn_cast_done(
        &self,
        owner: Uid,
        config: &crate::enemy_casting_component::Reborn,
    ) -> bool {
        config.ability_path.as_ref().is_none_or(|path| {
            !self
                .enemy_casting_held
                .casts
                .iter()
                .any(|((u, _), cast)| *u == owner && &cast.plan.path == path)
        })
    }
    pub(crate) fn enemy_reborn_finish(
        &mut self,
        owner: Uid,
        config: &crate::enemy_casting_component::Reborn,
    ) {
        if config.finish_ability || config.detach_ability {
            if let Some(path) = config.ability_path.as_deref() {
                self.enemy_casting_interrupt(owner, Some(path));
            }
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        event::{NullSink, Side},
        fp::Fp,
        world::EnemyComp,
    };
    fn field() -> (Battle<NullSink>, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut t = crate::enemy_casting_component::tests::template();
        t.comp = crate::component::compile(&t, &|_| false);
        b.level.enemies[0] = t;
        b.register_comp_specs();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        let owner = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(owner);
        b.world.enemy[owner as usize] = Some(EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.live_enemies.push(owner);
        b.comp_on_spawn(owner);
        (b, owner)
    }
    #[test]
    // TEXT RebornTalent Reborning.hp_ratio "重生后恢复生命值，重生期间无法被阻挡"
    fn fake_death_runs_the_ordinary_cast_and_clears_its_owned_buffs() {
        let (mut b, owner) = field();
        assert!(
            b.comp_try_fake_death(owner, None),
            "{}",
            b.level.enemies[0].comp.refused.join("; ")
        );
        assert!(b.reborning(owner));
        assert!(!b.live_enemies.contains(&owner));
        assert!(b.enemy_casting_held.casts.keys().any(|(u, _)| *u == owner));
        assert!(
            !b.enemy_casting_held.instances.is_empty(),
            "during buffs begin on the actual reborn ability"
        );
        let ids = b
            .enemy_casting_held
            .instances
            .values()
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        let mut spec =
            BuffSpec::simple("outside_reborn_cast", SourceKind::EnemyTalent, None, vec![]);
        spec.trigger_actions_known_empty = true;
        spec.native_ability_events_empty = true;
        let spec = b.buffs.register(spec);
        let outside = b.add_buff(spec, owner, Some(owner)).unwrap();
        b.play_time = Fp::from_int(5);
        b.world.comp[owner as usize].as_mut().unwrap().reborn_left = Some(Fp::ZERO);
        b.comp_reborn_tick(owner);
        assert!(!b.reborning(owner));
        assert!(b.live_enemies.contains(&owner));
        assert_eq!(b.world.hp[owner as usize], Fp::from_int(1000));
        assert!(ids.iter().all(|&id| b.buffs.insts[id as usize].finished));
        assert!(!b.buffs.insts[outside as usize].finished);
        assert!(b.enemy_casting_held.casts.is_empty());
    }
    #[test]
    // TEXT enemy_1394_dhzts Reborning.def_add "重生时持续吸收脚下田地的病害污染，根据吸收量提升自己防御力"
    fn reborn_drink_purifies_real_area_and_snapshots_the_computed_defense() {
        let (mut b, owner) = field();
        let cell = crate::data::Cell { row: 1, col: 1 };
        b.world.motion[owner as usize].current_tile = Some(cell);
        assert!(
            b.comp_try_fake_death(owner, None),
            "{}",
            b.level.enemies[0].comp.refused.join("; ")
        );
        let drink = *b
            .enemy_casting_held
            .instances
            .values()
            .flatten()
            .find(|&&id| {
                b.buffs.specs[b.buffs.insts[id as usize].spec as usize].key
                    == "enemy_dhzts_reborn_drink"
            })
            .expect("reborn drink actual held buff");
        for _ in 0..5 {
            b.enemy_casting_tile_add_pollution(cell, Fp::ZERO, 100, false)
                .unwrap();
            b.run_buff_graph(drink, crate::nodes::Ev::BuffTrigger);
            assert_eq!(b.enemy_casting_tile_pollution(cell), 0);
        }
        let graph = b.buffs.specs[b.buffs.insts[drink as usize].spec as usize]
            .graph
            .as_ref()
            .unwrap();
        let slot = graph
            .rt_keys
            .iter()
            .position(|k| k == "purify_cnt")
            .unwrap();
        assert_eq!(b.rt_bb[&drink][slot], Some(5.));
        b.play_time = Fp::from_int(5);
        b.world.comp[owner as usize].as_mut().unwrap().reborn_left = Some(Fp::ZERO);
        b.comp_reborn_tick(owner);
        b.flush_finished_buff_native(drink);
        let enhance = b.buffs.by_owner[owner as usize]
            .iter()
            .copied()
            .find(|&id| {
                !b.buffs.insts[id as usize].finished
                    && b.buffs.specs[b.buffs.insts[id as usize].spec as usize].key
                        == "enemy_dhzts_reborn_enhance"
            })
            .unwrap_or_else(|| {
                panic!(
                    "computed child enhancement: refusals={:?}; finished={}; runtime_board={:?}",
                    b.refused,
                    b.buffs.insts[drink as usize].finished,
                    b.rt_bb.get(&drink)
                )
            });
        let mods = &b.buffs.specs[b.buffs.insts[enhance as usize].spec as usize].mods;
        assert!(mods.iter().any(|(attr, formula, value)| *attr == Attr::Def
            && *formula == crate::attributes::FormulaItem::Multiplier
            && (*value - Fp::from_data(1.5)).abs() < Fp::from_data(0.0001)));
        // TEXT enemy_1394_dhzts Reborning.damage_magic "并使自身攻击附带法术伤害"
        // The normal delivery callback must consume the child's late-bound
        // damage_magic = authored 0.1 times five absorbed fields.
        let prior = b.world.attrs[owner as usize];
        b.world.attrs[owner as usize].raw[Attr::Atk.idx()] = Fp::from_int(100);
        b.recompute_attrs(owner, &prior);
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let target = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(2), Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(target);
        let untouched = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(3), Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(untouched);
        let pre = b.world.hp[target as usize];
        let owner_hp = b.world.hp[owner as usize];
        let epoch = b.node_refusal_epoch;
        b.ability_cast_target_event(owner, target, Some(target));
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
        assert!(
            ((pre - b.world.hp[target as usize]) - Fp::from_int(50)).abs() < Fp::from_data(0.0001)
        );
        assert_eq!(b.world.hp[untouched as usize], Fp::from_int(1000));
        assert_eq!(b.world.hp[owner as usize], owner_hp);
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod wrapper_tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        event::{NullSink, Side},
        fp::Fp,
        systems::components::CompState,
        world::EnemyComp,
    };
    #[test]
    // TEXT enemy_7072_xbfrog Stun.duration "释放技能后进入眩晕状态"
    fn wrapper_attaches_and_stops_the_actual_passive_with_owned_uids() {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut t = crate::enemy_casting_component::wrapper_tests::template();
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy(&t.prefab).unwrap(),
            &t.prefab,
        )
        .unwrap();
        let plan = crate::enemy_casting_component::compile_wrapper(
            &t,
            &p,
            "enemy_7072_xbfrog/Skills/Stun",
        )
        .unwrap();
        t.comp.abilities = plan.children.clone();
        b.level.enemies[0] = t;
        b.register_comp_specs();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let owner = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(owner);
        b.world.enemy[owner as usize] = Some(EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.world.comp[owner as usize] = Some(CompState {
            on: vec![false],
            latched: vec![false],
            restore_at: vec![None],
            cast_run: vec![false],
            toggle_attached: vec![false],
            mode_present: true,
            mode_known: true,
            ..Default::default()
        });
        assert!(!b.comp_active(owner, 0, 0));
        b.enemy_casting_wrapper_start(owner, &plan).unwrap();
        assert!(b.comp_active(owner, 0, 0));
        assert!(b.world.abnormal[owner as usize] & crate::buff::ABN_STUNNED != 0);
        let own = b.world.comp[owner as usize].as_ref().unwrap().held[0].1;
        let mut s = BuffSpec::simple("outside_wrapper", SourceKind::EnemyTalent, None, vec![]);
        s.trigger_actions_known_empty = true;
        s.native_ability_events_empty = true;
        let s = b.buffs.register(s);
        let outside = b.add_buff(s, owner, None).unwrap();
        b.enemy_casting_wrapper_end(owner, &plan).unwrap();
        assert!(b.buffs.insts[own as usize].finished);
        assert!(!b.buffs.insts[outside as usize].finished);
        assert!(!b.comp_active(owner, 0, 0));
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod first_succeed_tests {
    use super::*;
    use crate::{attributes::{Attr, AttrSet, N_ATTR}, component::CompPlan,
        event::{NullSink, Side}, fp::Fp, world::EnemyComp};
    #[test]
    // TEXT enemy_10007_trspsb Eat "很喜欢<闪亮果实>": native UnitMode normal attack, ordered Eat/Attack, original BB and actual during UIDs.
    fn original_mode_attack_chooses_first_success_and_owns_eating_until_cast_end() {
        let data = crate::c10e_tests::data().unwrap();
        let database: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
            data.root.join("levels/enemydata/enemy_database.json")).unwrap()).unwrap();
        let row = &database["enemies"].as_array().unwrap().iter()
            .find(|e| e["key"] == "enemy_10007_trspsb").unwrap()["value"][0]["enemyData"];
        for fruit_available in [false, true] {
            let mut b = Battle::new(data, &crate::c13_tests::basic(), NullSink, false).unwrap();
            let mut t = b.level.enemies[0].clone();
            t.prefab = "enemy_10007_trspsb".into(); t.skills_raw.clear(); t.skills.clear();
            t.base_attack_time = Fp::from_data(row["attributes"]["baseAttackTime"]["m_value"].as_f64().unwrap());
            t.talent_bb = row["talentBlackboard"].as_array().unwrap().iter().map(|v|
                (v["key"].as_str().unwrap().to_string(),v["value"].as_f64().unwrap(),v["valueStr"].as_str().map(str::to_string))).collect();
            let path = "enemy_10007_trspsb/Modes/Default/Body/Attack";
            let p = crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(&t.prefab).unwrap(), &t.prefab).unwrap();
            let mut comp = CompPlan::default();
            let owned = crate::enemy_casting_component::prepare(&t, &p,
                &|v| v == path || v.starts_with(&format!("{path}/")), &mut comp);
            assert!(comp.refused.is_empty(), "{:?}", comp.refused);
            assert!(owned.contains(path)); assert!(owned.contains(&format!("{path}/Eat")));
            let attack_index = comp.abilities.iter().position(|a| a.path == path
                && matches!(a.kind, CKind::CastingComponent { .. })).expect("ordinary group producer");
            let CKind::CastingComponent { plan } = &comp.abilities[attack_index].kind else { unreachable!(); };
            assert_eq!(plan.class, "AbilityFirstSucceedGroup"); assert!(plan.attack_triggered);
            assert!(plan.predicate.is_some());
            assert_eq!(plan.children[0].path, format!("{path}/Eat"));
            assert_eq!(plan.children[0].duration, Fp::from_int(10));
            assert!((plan.children[0].pre_delay - Fp::from_data(0.5333333611488342)).abs() < Fp::from_data(0.0001));
            t.comp = comp; b.level.enemies[0] = t; b.register_comp_specs();
            let mut raw = [Fp::ZERO; N_ATTR]; raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
            raw[Attr::Atk.idx()] = Fp::from_int(600); raw[Attr::AttackSpeed.idx()] = Fp::from_int(100); raw[Attr::BaseAttackTime.idx()] = Fp::from_data(2.3);
            let owner = b.world.spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(raw)); b.buffs.ensure_owner(owner);
            b.world.attack[owner as usize] = Some(crate::world::Attack {
                timer: crate::world::PeriodicTimer::new_ready(b.level.enemies[0].base_attack_time),
                damage_type: crate::data::DamageType::Physical,
                penetrate_ratio: Fp::ZERO, penetrate_fixed: Fp::ZERO,
            });
            b.world.enemy[owner as usize] = Some(EnemyComp { template:0, block_cost:1, apply_way:2, range_radius:Fp::from_data(0.9), life_point_reduce:1, flying:false, unblockable:false, unharmful:false, always_count_as_killed:false });
            b.live_enemies.push(owner); b.sched.wave_live = 1; b.comp_on_spawn(owner);
            let ordinary = b.world.spawn(Side::Ally, 1, (Fp::from_data(1.4), Fp::ONE), AttrSet::new(raw));
            b.buffs.ensure_owner(ordinary); b.world.unit_meta[ordinary as usize].actual_character = true;
            b.world.unit_meta[ordinary as usize].category = 1;
            let fruit = b.world.spawn(Side::Ally, 1, (Fp::from_data(1.6), Fp::ONE), AttrSet::new(raw)); b.buffs.ensure_owner(fruit);
            b.world.unit_meta[fruit as usize].category = 2;
            b.world.unit_meta[fruit as usize].filter_tags = if fruit_available { vec!["TRFOOD_SLFRUT".into()] } else { vec![] };
            let epoch = b.node_refusal_epoch;
            let mut probe = crate::buff::BuffSpec::simple("text_owned_cast_tick", crate::buff::SourceKind::EnemyTalent, None, vec![]);
            probe.trigger_count = Ok(1000); probe.native_ability_events_empty = true;
            probe.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
                events: vec![(crate::nodes::Ev::BuffTrigger, vec![crate::nodes::Op::BbAdd {
                        key:crate::nodes::BbRef::Rt(0),add:None,addition:1,max:None,out:0,float:false,
                }])], trigger:Some((b.dt,b.dt)),trigger_count:Some(1000),
                rt:vec![crate::nodes::RtInit {init:Some(0.),own:true}],rt_keys:vec!["text_tick_count".into()],..Default::default()
            }));
            let probe = b.buffs.register(probe); let probe = b.add_buff(probe, owner, Some(owner)).unwrap();
            b.entity_tick_hooks_ready = true;
            // TEXT enemy_trspsb_eating Entity.OnTick "进食": the ordinary enemy_update action slot survives its side change until the authored 10-second cast end, with its real periodic Buff still ticking.
            b.enemy_update(owner);
            let key = (owner, cast_key(attack_index));
            assert!(b.enemy_casting_held.casts.contains_key(&key), "{:?}", b.refused);
            assert_eq!(b.rt_bb[&probe][0], Some(1.));
            let chosen = b.enemy_casting_held.casts[&key].plan.clone();
            assert!(chosen.path.ends_with(if fruit_available { "/Eat" } else { "/Attack" }));
            assert_eq!(b.enemy_casting_held.casts[&key].target, Some(if fruit_available { fruit } else { ordinary }));
            let fixed = b.enemy_casting_held.instances.values().flatten().copied().collect::<Vec<_>>();
            assert_eq!(fixed.is_empty(), !fruit_available);
            let ordinary_hp = b.world.hp[ordinary as usize];
            b.play_time = chosen.pre_delay; b.frame += 1; b.enemy_update(owner);
            assert_eq!(b.rt_bb[&probe][0], Some(2.));
            b.enemy_update(owner); assert_eq!(b.rt_bb[&probe][0], Some(2.), "same frame Buff update is unique");
            assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
            if fruit_available {
                assert!(!b.world.alive[fruit as usize], "actual active instant-kill buff consumes fruit");
                assert_eq!(b.world.hp[ordinary as usize], ordinary_hp, "Eat did not also cast the second child");
                assert_eq!(b.world.side[owner as usize], Side::Ally);
                assert!(b.buffs.contains_enabled(owner, "enemy_trspsb_eating", None));
                assert!(fixed.iter().all(|&id| !b.buffs.insts[id as usize].finished));
                b.play_time = Fp::from_data(9.99); b.frame += 1; b.enemy_update(owner);
                assert!(b.enemy_casting_held.casts.contains_key(&key));
                assert!(b.buffs.contains_enabled(owner, "enemy_trspsb_eating", None));
                assert_eq!(b.rt_bb[&probe][0], Some(3.));
            } else { assert_eq!(ordinary_hp - b.world.hp[ordinary as usize], Fp::from_int(600)); }
            b.play_time = chosen.duration; b.frame += 1; b.enemy_update(owner);
            assert_eq!(b.rt_bb[&probe][0], Some(if fruit_available { 4. } else { 3. }));
            b.flush_finished_buffs_native(owner);
            assert!(b.enemy_casting_held.casts.is_empty());
            assert!(fixed.iter().all(|&id| b.buffs.insts[id as usize].finished));
            assert!(!b.buffs.contains_enabled(owner, "enemy_trspsb_eating", None));
            if fruit_available { assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 1); }
        }
    }
}
