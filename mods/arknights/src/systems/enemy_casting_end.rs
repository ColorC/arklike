//! [STUB cast end actions] The normal casting callback carries its own
//! finish reason and source identity through nested named ability starts.
//! FinishManagedProjectiles is not a cast-end action: it is legal on any
//! Buff event (e.g. enemy_shsdgo_skill_end ON_BUFF_START) and reads only its
//! target unit's managedProjectiles list.
use crate::{
    battle::Battle, enemy_casting_end::Plan, event::Sink, systems::nodes::Ctx, world::Uid,
};
impl<S: Sink> Battle<S> {
    /// Projectile.Init (token, RVA, L288-310): when the
    /// prefab sets `_managedBySource` and m_source is valid, the projectile
    /// is appended to source.managedProjectiles (Enemy RVA /
    /// Character RVA ). No ability or cast identity is recorded.
    pub(crate) fn casting_manage_projectile(&mut self, owner: Option<Uid>, key: &str, id: u32) {
        let Some(owner) = owner else {
            return;
        };
        if !crate::enemy_casting_end::managed_by_source(key) {
            return;
        }
        // 【猜想】FUN_1853ae780(m_source) at L289 is the ObjectPtr validity
        // test (the entity object still exists), not a hp>0 test; every Uid
        // with a source here is such an object, so no extra filter applies.
        self.enemy_casting_held
            .managed_projectiles
            .entry(owner)
            .or_default()
            .push(id);
    }
    /// FinishManagedProjectiles.Execute (token, RVA ):
    /// L68 target = GetActionTarget(_targetType); L72-73 a null target
    /// returns false; L78-98 every live entry of target.managedProjectiles is
    /// Interrupted in list order; L104-111 the list is cleared; L112 true.
    fn finish_managed_projectiles(&mut self, target: Uid) {
        let listed = self
            .enemy_casting_held
            .managed_projectiles
            .remove(&target)
            .unwrap_or_default();
        let mut ids: std::collections::BTreeSet<u32> = listed.into_iter().collect();
        // EnemyPayload flights read the same prefab `_managedBySource`
        // (enemy_projectile_payload_hosts.rs `managed`); keep them even if
        // their spawn key differs from the bindings key.
        ids.extend(self.projectiles.iter().filter(|p| p.source == Some(target)
            && matches!(&p.payload, super::projectile::Payload::EnemyPayload(f) if f.plan.managed))
            .map(|p| p.id));
        // [STUB Projectile.Interrupt] the existing stop host: payload finish
        // callbacks, then removal from every live projectile container.
        self.payload_stop_ids(&ids);
        self.projectiles.retain(|p| !ids.contains(&p.id));
        self.line_projectiles.retain(|p| !ids.contains(&p.id));
        self.projectile_stops.retain(|p| !ids.contains(&p.p.id));
    }
    pub(crate) fn run_casting_end_op(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        let result = (|| -> Result<bool, String> {
            if let Plan::ReadAbility {
                owner,
                name,
                input,
                output,
            } = plan
            {
                let Some(owner) = self.node_role(cx, *owner) else {
                    return Ok(false);
                };
                let buff = cx.buff.ok_or("ability board target buff missing")?;
                let value = self
                    .casting_ability_value(owner, name, input)
                    .or_else(|| {
                        self.world.enemy[owner as usize].and_then(|e| {
                            self.level.enemies[e.template as usize]
                                .skills_raw
                                .iter()
                                .find(|r| {
                                    r["prefabKey"]
                                        .as_str()
                                        .is_some_and(|s| s.eq_ignore_ascii_case(name))
                                })
                                .and_then(|row| row["blackboard"].as_array())
                                .and_then(|bb| {
                                    bb.iter().find(|entry| {
                                        entry["key"]
                                            .as_str()
                                            .is_some_and(|k| k.eq_ignore_ascii_case(input))
                                    })
                                })
                                .and_then(|entry| entry["value"].as_f64())
                                .map(crate::fp::Fp::from_data)
                        })
                    })
                    ;
                // [STUB AssignBuffBlackboardFromAbility] Copy missing keys as
                // unset. A real, loaded ability is required; no numeric default.
                if let Some(value)=value {self.bb_set(buff,*output,value.as_f32());}
                else {
                    let known=self.world.enemy[owner as usize].is_some_and(|e|self.level.enemies[e.template as usize].skills_raw.iter().any(|row|row["prefabKey"].as_str().is_some_and(|key|key.eq_ignore_ascii_case(name))));
                    if !known{return Err(format!("{name}: ability board owner missing"));}
                    let slot=self.rt_bb.get_mut(&buff).and_then(|v|v.get_mut(*output as usize)).ok_or("ability board output missing")?;
                    *slot=None;
                }
                return Ok(true);
            }
            if let Plan::Period { owner, name, value, wait_first } = plan {
                let Some(owner) = self.node_role(cx, *owner) else {
                    return Ok(false);
                };
                let value = match value {
                    crate::nodes::BbRef::Lit(v) => *v,
                    crate::nodes::BbRef::Rt(_) => {
                        cx.buff.and_then(|buff| self.bb_get(buff, *value))
                    }
                }
                .map(crate::fp::Fp::from_f32)
                .ok_or("new ability period missing")?;
                let enemy = self.world.enemy[owner as usize]
                    .ok_or("new ability period requires actual Enemy")?;
                let t = &self.level.enemies[enemy.template as usize];
                let p = crate::prefab::get()
                    .enemy(&t.prefab)
                    .ok_or("period owner original prefab missing")?;
                if !p.comps.iter().any(|c| {
                    matches!(c.kind.as_str(), "ability" | "attack")
                        && (c.path.rsplit('/').next() == Some(name.as_str())
                            || c.alias.as_deref() == Some(name))
                }) {
                    return Err(format!("period ability {name} missing"));
                }
                let value=value.max(crate::fp::Fp::ZERO);
                self.enemy_casting_bridge.periods.insert((owner,name.clone()),value);
                if *wait_first {
                    for (i,skill) in t.skills.iter().enumerate(){if matches!(skill,crate::enemy_skill::EnemySkillImpl::CastingBuff{plan} if plan.prefab_key.eq_ignore_ascii_case(name)){if let Some(cd)=self.world.enemy_skill_cd[owner as usize].get_mut(i){cd.0=value;}}}
                    if let Some(ti)=self.comp_tpl(owner){for index in 0..self.comp_n(ti){if self.comp_ability(ti,index).alias.eq_ignore_ascii_case(name){self.enemy_casting_held.component_ready.insert((owner,crate::systems::enemy_casting_component::cast_key(index)),self.play_time+value);}}}
                }
                return Ok(true);
            }
            if let Plan::FinishProjectiles { owner: role } = plan {
                // RVA L68-73: only the action target is read; no
                // ability/cast context. L112: true even for an empty list.
                let Some(target) = self.node_role(cx, *role) else {
                    return Ok(false);
                };
                self.finish_managed_projectiles(target);
                return Ok(true);
            }
            let Some((_, _, normal)) = self.enemy_casting_held.end_context.clone() else {
                return Err("casting end actual ability context missing".into());
            };
            match plan {
                Plan::NaturalEnd => Ok(normal),
                Plan::FinishProjectiles { .. } | Plan::ReadAbility { .. } | Plan::Period { .. } => {
                    unreachable!()
                }
            }
        })();
        match result {
            Ok(v) => v,
            Err(e) => {
                self.refuse(
                    crate::backend::Mech::Component,
                    format!("[STUB cast end] {e}"),
                );
                false
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod appear_tests {
    use crate::{attributes::{Attr,AttrSet,N_ATTR},battle::Battle,buff::SourceKind,event::{NullSink,Side},fp::Fp,
        route::{RoutePlan,Step},systems::components::CompState,world::{EnemyComp,Mover}};
    fn active(b:&Battle<NullSink>,owner:u32,key:&str)->Vec<u32>{
        b.buffs.by_owner[owner as usize].iter().copied().filter(|&id|{
            let i=b.buffs.insts[id as usize];!i.finished&&b.buffs.specs[i.spec as usize].key==key
        }).collect()
    }
    fn field(key:&str)->(Battle<NullSink>,u32,u32){
        let mut b=Battle::new(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false).unwrap();
        b.deploy_queue.clear();b.dt=Fp::from_data(0.5);
        b.level.enemies[0].prefab=key.into();b.level.enemies[0].comp=Default::default();b.register_comp_specs();
        let mut raw=[Fp::ZERO;N_ATTR];raw[Attr::MaxHp.idx()]=Fp::from_int(1000);raw[Attr::MoveSpeed.idx()]=Fp::ONE;
        let owner=b.world.spawn(Side::Enemy,1,(Fp::ZERO,Fp::ZERO),AttrSet::new(raw));b.buffs.ensure_owner(owner);
        b.world.enemy[owner as usize]=Some(EnemyComp{template:0,block_cost:1,apply_way:1,range_radius:Fp::ONE,life_point_reduce:1,
            flying:false,unblockable:false,unharmful:false,always_count_as_killed:false});
        b.world.comp[owner as usize]=Some(CompState{mode:0,mode_present:true,mode_known:true,default_mode:Some(0),..Default::default()});
        let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
        let raw=p.comps.iter().flat_map(|c|c.buffs.values()).flatten().find(|b|b.template=="enemy_mmjump_switch_mode").unwrap();
        let bound=crate::component::bind_buff(raw,&|k|match k{"fly_duration"=>Some(3.5),_=>None},true,true).unwrap().unwrap();
        let spec=super::super::components::spec_of(&bound,SourceKind::EnemyTalent,&mut b.programs);let spec=b.buffs.register(spec);
        let flight=b.add_buff(spec,owner,Some(owner)).unwrap();
        (b,owner,flight)
    }
    #[test]
    // TEXT enemy_1412_mmjump fly_duration "首次遇到阻挡或稳固锁链时，可以起飞一段时间": the source _isFloat=false BlackboardAdd reads3.5 as integer3; disappearing at2s therefore resumes1s of flight after its hidden route wait, then lands through the original after-appear Buff.
    fn before_appear_preserves_original_flight_time_and_lands_after_the_real_remainder(){
        for key in ["enemy_1412_mmjump","enemy_1412_mmjump_2"] {
            let (mut b,owner,flight)=field(key);let epoch=b.node_refusal_epoch;
            assert_eq!(b.world.motion[owner as usize].mode,1);assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,1);
            for _ in 0..4{b.play_time+=b.dt;b.tick_buffs(owner);}
            assert_eq!(b.play_time,Fp::from_int(2));
            b.plans[0]=Some(RoutePlan{steps:vec![Step::Disappear,Step::WaitSeconds(Fp::from_int(5)),Step::AppearAt{x:Fp::from_int(3),y:Fp::ONE}],..Default::default()});
            b.world.mover[owner as usize]=Some(Mover{plan:0,step:0,wait_until:None,speed_per_tick:Fp::ONE,fragment_start:Fp::ZERO,wave_start:Fp::ZERO});
            b.enemy_disappear(owner);
            let graph=b.buffs.spec_of(flight).graph.as_ref().unwrap();
            let slot=graph.rt_keys.iter().position(|k|k=="appear_duration").unwrap();
            assert_eq!(b.rt_bb[&flight][slot],Some(1.0));
            b.enemy_hidden_tick(owner);
            for _ in 0..3{b.play_time+=b.dt;b.tick_buffs(owner);}
            assert!(b.buffs.insts[flight as usize].finished);assert!(b.world.disappeared[owner as usize]);
            let checker=active(&b,owner,"enemy_mmjump_check_appear");assert_eq!(checker.len(),1);
            assert!(!b.buffs.spec_of(checker[0]).graph.as_ref().unwrap().before_appear.is_empty());
            b.play_time=Fp::from_int(7);b.enemy_hidden_tick(owner);
            assert!(!b.world.disappeared[owner as usize]);assert_eq!(b.world.pos[owner as usize],(Fp::from_int(3),Fp::ONE));
            assert!(b.buffs.insts[checker[0]as usize].finished);
            let after=active(&b,owner,"enemy_mmjump_switch_mode[after_appear]");assert_eq!(after.len(),1);
            assert_eq!(b.buffs.insts[after[0]as usize].remaining,Some(Fp::ONE));
            assert!(b.casting_before_appear(owner));assert_eq!(active(&b,owner,"enemy_mmjump_switch_mode[after_appear]"),after);
            b.play_time+=b.dt;b.tick_buffs(owner);assert_eq!(b.world.motion[owner as usize].mode,1);
            b.play_time+=b.dt;b.tick_buffs(owner);
            assert!(b.buffs.insts[after[0]as usize].finished);assert_eq!(b.world.motion[owner as usize].mode,0);
            assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,2);
            assert_eq!(b.node_refusal_epoch,epoch,"{:?}",b.refused);
        }
    }
    #[test]
    // TEXT enemy_mmjump_check_appear ON_BEFORE_APPEAR "起飞一段时间": a finished or disabled checker cannot create another flight continuation on an ordinary appearance.
    fn before_appear_skips_finished_and_disabled_buff_instances(){
        let (mut b,owner,flight)=field("enemy_1412_mmjump");
        b.world.disappeared[owner as usize]=true;b.remove_buff(flight,"text_hidden_flight_finish");b.flush_finished_buffs_native(owner);
        let checker=active(&b,owner,"enemy_mmjump_check_appear");assert_eq!(checker.len(),1);
        b.buffs.insts[checker[0]as usize].enabled=false;
        assert!(b.casting_before_appear(owner));assert!(active(&b,owner,"enemy_mmjump_switch_mode[after_appear]").is_empty());
        b.buffs.insts[checker[0]as usize].enabled=true;b.remove_buff(checker[0],"text_cancel_appearance_checker");b.flush_finished_buffs_native(owner);
        assert!(b.casting_before_appear(owner));assert!(active(&b,owner,"enemy_mmjump_switch_mode[after_appear]").is_empty());
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        event::{NullSink, Side},
        fp::Fp,
        nodes::{Op, ProjSpec, Role},
    };
    fn field() -> (Battle<NullSink>, Uid, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut a = [Fp::ZERO; N_ATTR];
        a[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let owner = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(a));
        let target = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(2), Fp::ONE), AttrSet::new(a));
        b.buffs.ensure_owner(target);
        (b, owner, target)
    }
    #[test]
    // TEXT enemy_2150_shchmr ChannelingGlobalAttack.end "结束后进入下一阶段": NORMAL_EXIT permits the authored end continuation; interruption fails its condition without pretending a normal end.
    fn real_finish_reason_filters_natural_and_interrupted_continuations() {
        let (mut b, owner, _) = field();
        let cx = Ctx {
            target: Some(owner),
            ..Default::default()
        };
        let plan = crate::enemy_casting_end::compile(
            "FilterByAbilityFinishReason",
            &serde_json::json!({"_finishReason":"NORMAL_EXIT","_useBuffAbility":false}),
            &|_| None,
        )
        .unwrap();
        b.enemy_casting_held.end_context =
            Some((owner, "actual/ChannelingGlobalAttack".into(), true));
        assert!(b.run_list(&cx, &[Op::CastingEnd(Box::new(plan.clone()))]));
        b.enemy_casting_held.end_context =
            Some((owner, "actual/ChannelingGlobalAttack".into(), false));
        assert!(!b.run_list(&cx, &[Op::CastingEnd(Box::new(plan))]));
    }
    fn proj(key: &str) -> std::sync::Arc<ProjSpec> {
        std::sync::Arc::new(ProjSpec {
            key: key.into(),
            speed: Fp::ONE,
            area: None,
            actions: vec![],
            reached_actions: vec![],
            hits: None,
        })
    }
    #[test]
    // TEXT FinishManagedProjectiles "结束持续攻击": RVA interrupts the target's own _managedBySource projectiles (Projectile.Init RVA ) with no cast context; unmanaged and other-source projectiles stay.
    fn managed_cleanup_needs_no_cast_context_and_keeps_unmanaged_and_foreign() {
        let (mut b, owner, target) = field();
        assert!(crate::enemy_casting_end::managed_by_source("projectile_enemy_shsdgo"));
        assert!(!crate::enemy_casting_end::managed_by_source("end-test"));
        let at = b.world.pos[owner as usize];
        let payload = || crate::systems::projectile::Payload::Actions;
        b.spawn_projectile(proj("projectile_enemy_shsdgo"), Some(owner), owner, at, payload());
        let managed = b.projectiles[0].id;
        b.spawn_projectile(proj("end-test"), Some(owner), target, at, payload());
        let unmanaged = b.projectiles[1].id;
        b.spawn_projectile(proj("projectile_enemy_shsdgo"), Some(target), target, at, payload());
        let foreign = b.projectiles[2].id;
        assert_eq!(b.enemy_casting_held.managed_projectiles[&owner], vec![managed]);
        assert!(b.enemy_casting_held.end_context.is_none());
        let epoch = b.node_refusal_epoch;
        assert!(b.run_list(
            &Ctx { target: Some(owner), ..Default::default() },
            &[Op::CastingEnd(Box::new(Plan::FinishProjectiles { owner: Role::Target }))]
        ));
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
        assert_eq!(
            b.projectiles.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![unmanaged, foreign]
        );
        assert!(!b.enemy_casting_held.managed_projectiles.contains_key(&owner));
        assert_eq!(b.enemy_casting_held.managed_projectiles[&target], vec![foreign]);
    }
    #[test]
    // TEXT FinishManagedProjectiles: RVA L72-73 a missing target returns false; L112 an empty list still returns true.
    fn managed_cleanup_result_follows_target_presence_only() {
        let (mut b, owner, _) = field();
        let op = || [Op::CastingEnd(Box::new(Plan::FinishProjectiles { owner: Role::Target }))];
        assert!(b.run_list(&Ctx { target: Some(owner), ..Default::default() }, &op()));
        assert!(!b.run_list(&Ctx::default(), &op()));
        assert!(b.refused.iter().all(|(_, r)| !r.contains("[STUB cast end]")), "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_2137_shsdgo Jump "结束时返回原位置": enemy_shsdgo_skill_end ON_BUFF_START runs FinishManagedProjectiles as an ordinary Buff event, outside any cast-end callback, and clears the Jump mark projectile.
    fn shsdgo_skill_end_buff_start_clears_mark_without_cast_end_context() {
        let (mut b, owner, _) = field();
        b.buffs.ensure_owner(owner);
        let at = b.world.pos[owner as usize];
        b.spawn_projectile(proj("projectile_enemy_shsdgo"), Some(owner), owner, at,
            crate::systems::projectile::Payload::Actions);
        let raw = serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+FinishManagedProjectiles, Assembly-CSharp","_targetType":"BUFF_OWNER"});
        let graph = crate::nodes::compile("g8_skill_end",
            &serde_json::json!({"eventToActions":{"ON_BUFF_START":[raw]}}), &|_| None, &|_| None).unwrap();
        let mut spec = crate::buff::BuffSpec::simple("g8_skill_end", crate::buff::SourceKind::EnemyTalent, None, vec![]);
        spec.graph = Some(std::sync::Arc::new(graph));
        let spec = b.buffs.register(spec);
        assert!(b.enemy_casting_held.end_context.is_none());
        b.add_buff(spec, owner, Some(owner));
        assert!(b.projectiles.is_empty());
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
    #[test]
    // TEXT FilterByAbilityFinishReason "NORMAL_EXIT": unlike FinishManagedProjectiles, this node still needs the real ability finish reason and refuses without it.
    fn finish_reason_filter_still_requires_actual_ability_context() {
        let (mut b, owner, _) = field();
        let plan = crate::enemy_casting_end::compile(
            "FilterByAbilityFinishReason",
            &serde_json::json!({"_finishReason":"NORMAL_EXIT","_useBuffAbility":false}),
            &|_| None,
        )
        .unwrap();
        assert!(!b.run_list(&Ctx { target: Some(owner), ..Default::default() }, &[Op::CastingEnd(Box::new(plan))]));
        assert!(b.refused.iter().any(|(_, r)| r.contains("casting end actual ability context missing")), "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_2150_shchmr Fire "持续对其周围造成高额真实伤害，并对全场其余目标造成较少法术伤害；被选中目标离场会延长【灾厄之口】的持续时间": original Fire BB and real shared Extra pulses consume the existing charge.
    fn global_channel_delivers_local_true_global_magic_and_consumes_one_extension() {
        let (mut b, owner, target) = field();
        b.world.attrs[owner as usize].raw[Attr::Atk.idx()] = Fp::from_int(100);
        b.world.attrs[owner as usize].recompute(b.buffs.owner_mods(owner));
        b.world.stats[owner as usize] =
            crate::world::Stats::from_attrs(&b.world.attrs[owner as usize]);
        let mut a = [Fp::ZERO; N_ATTR];
        a[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let distant = b.world.spawn(
            Side::Ally,
            1,
            (Fp::from_int(5), Fp::from_int(4)),
            AttrSet::new(a),
        );
        b.buffs.ensure_owner(distant);
        b.world.hp[distant as usize] = Fp::from_int(500);
        let path = "enemy_2150_shchmr/Modes/Fire/Body/Skills/Fire/ChannelingGlobalAttack";
        let p = crate::enemy_casting_extra::compile("enemy_2150_shchmr", path, &|k| match k {
            "duration" => Some(20.),
            "duration_extend" => Some(10.),
            "atk_scale_pure" => Some(0.4),
            "interval" => Some(0.5),
            "atk_scale_magic" => Some(0.15),
            "first_trigger_interval" => Some(2.),
            _ => None,
        })
        .unwrap();
        let duration = b
            .enemy_casting_extra_start(owner, std::sync::Arc::new(p), &[target])
            .unwrap();
        assert_eq!(duration, Fp::from_int(20));
        b.play_time = Fp::from_int(2);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!((b.world.hp[target as usize] - Fp::from_int(960)).abs() < Fp::from_data(0.0001));
        assert!((b.world.hp[distant as usize] - Fp::from_int(485)).abs() < Fp::from_data(0.0001));
        let spec = b.buffs.register(crate::buff::BuffSpec::simple(
            "enemy_shchmr_reborn_time",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let charge = b.add_buff(spec, owner, Some(owner)).unwrap();
        b.finish_unit(target, None, "withdraw");
        b.play_time = Fp::from_data(2.5);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!(b.buffs.insts[charge as usize].finished);
        assert_eq!(
            b.enemy_casting_extras.casts[&(owner, path.into())].end,
            Fp::from_int(31)
        );
        b.play_time = Fp::from_int(3);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(
            b.enemy_casting_extras.casts[&(owner, path.into())].end,
            Fp::from_int(31)
        );
    }
    #[test]
    // TEXT enemy_2150_shchmr End_Anim "阶段结束后转换形态": the native end leaf owns its original SwitchMode buff and authored animation time on the normal named-cast path.
    fn referenced_end_animation_installs_its_real_leaf_and_mode_switch() {
        let (mut b, owner, _) = field();
        b.world.enemy[owner as usize] = Some(crate::world::EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 2,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        let mut t = b.level.enemies[0].clone();
        t.prefab = "enemy_2150_shchmr".into();
        t.skills_raw = vec![
            serde_json::json!({"prefabKey":"Fire","cooldown":1.,"initCooldown":0.,"spCost":0,"blackboard":[{"key":"duration","value":20.},{"key":"duration_extend","value":10.},{"key":"atk_scale_pure","value":0.4},{"key":"interval","value":0.5},{"key":"atk_scale_magic","value":0.15},{"key":"first_trigger_interval","value":2.}]}),
        ];
        t.skills.clear();
        t.talent_bb.clear();
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy(&t.prefab).unwrap(),
            &t.prefab,
        )
        .unwrap();
        let mut compiled = crate::component::CompPlan::default();
        crate::enemy_casting_component::prepare(&t, &p, &|_| false, &mut compiled);
        let end = compiled
            .abilities
            .iter()
            .find(|a| a.alias == "End_Anim" && a.mode == Some(1))
            .unwrap_or_else(|| panic!("End_Anim not compiled: {:?}", compiled.refused));
        let crate::component::CKind::CastingComponent { plan } = end.kind.clone() else {
            panic!("real end host")
        };
        assert_eq!(plan.duration, Fp::from_data(1.6333333253860474));
        assert!(plan.events.iter().any(|(event, _, buffs)| *event == 3
            && buffs.iter().any(|b| b.key == "enemy_shchmr_reborn_end")));
        t.comp = crate::component::compile(&t, &|_| false);
        b.level.enemies[0] = t;
        b.register_comp_specs();
        b.comp_on_spawn(owner);
        b.comp_switch_mode(owner, 1, "text_end_setup");
        assert_eq!(
            b.enemy_component_cast_named_target(owner, "End_Anim", Some(owner)),
            Some(true)
        );
        let at = b
            .enemy_casting_held
            .casts
            .values()
            .find(|c| c.plan.path == plan.path)
            .unwrap()
            .end_at;
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 1);
        b.play_time = at;
        b.enemy_casting_tick(owner);
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 2);
    }
}
