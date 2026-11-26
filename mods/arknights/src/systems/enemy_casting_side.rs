//! [STUB SwitchSide/SkipCursorCheckPoint/GainToken]
//! Ordinary ECS-side buckets, wave accounting, route cursor and token cards.
use crate::{
    battle::Battle,
    enemy_casting_side::Plan,
    event::{Kind, Payload, Sink},
    systems::nodes::Ctx,
    world::Uid,
};
impl<S: Sink> Battle<S> {
    pub(crate) fn enemy_blocks_finish(&self, uid: Uid) -> bool {
        // Scheduler._CheckFinalNotFinish984690 reads final membership,
        // independently of side and membership in the current-wave list.
        !self.world.enemy_marked_killed[uid as usize] && self.branch_runtime.is_finish_blocker(uid)
    }
    fn casting_side_execute(&mut self, cx: &Ctx, plan: &Plan) -> Result<bool, String> {
        match plan {
            Plan::Switch {
                target,
                side,
                show_hp,
                mark_killed,
            } => {
                let Some(uid) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let u = uid as usize;
                if !self.world.alive.get(u).copied().unwrap_or(false) {
                    return Ok(false);
                }
                self.switch_unit_side(uid, *side)?;
                self.world.always_show_enemy_hp[u] = *show_hp;
                // Literal _markEnemyKilled is accounting, not Entity.Finish.
                // Do not clear HP, buffs, casting, registry or the Enemy host.
                if *mark_killed
                    && self.world.enemy[u].is_some()
                    && !self.world.enemy_marked_killed[u]
                {
                    if self.live_enemies.contains(&uid) {
                        self.wave_enemy_gone(uid);
                    }
                    self.killed += 1;
                    self.world.enemy_marked_killed[u] = true;
                }
                Ok(true)
            }
            Plan::SkipCheckpoint { owner } => {
                let Some(uid) = self.node_role(cx, *owner) else {
                    return Ok(false);
                };
                let u = uid as usize;
                let Some(mut mv) = self.world.mover.get(u).copied().flatten() else {
                    return Ok(false);
                };
                let plan = self
                    .plans
                    .get(mv.plan as usize)
                    .and_then(Option::as_ref)
                    .ok_or("SkipCursorCheckPoint route missing")?;
                if mv.step as usize >= plan.steps.len() {
                    return Ok(false);
                }
                // Literal singular checkpoint: skip the current checkpoint,
                // not the route. Assumption: no extra offset or teleport.
                // Both ordinary and native movement consume this same step.
                // The native visited history remains this actual cursor's.
                if let Some(native) = plan.native.as_ref() {
                    let cursor = self.world.native_cursor[u]
                        .as_mut()
                        .ok_or("SkipCursorCheckPoint native cursor missing")?;
                    let pos = self.world.steer[u].as_ref().map(|s| s.pos).unwrap_or(
                        crate::steering::V2 {
                            x: self.world.pos[u].0.to_f64() as f32,
                            y: self.world.pos[u].1.to_f64() as f32,
                        },
                    );
                    native.rebase_checkpoint_cursor(pos, cursor);
                }
                mv.step = mv
                    .step
                    .checked_add(1)
                    .ok_or("SkipCursorCheckPoint step overflow")?;
                mv.wait_until = None;
                self.world.mover[u] = Some(mv);
                Ok(true)
            }
            Plan::GainToken { target, card, runtime_key, count } => {
                let Some(uid) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let mut card=card.clone();
                if let Some(name)=runtime_key {
                    card.key=cx.buff.and_then(|id|self.rt_strings.get(&id))
                        .and_then(|values|values.iter().find(|(k,_)|k.eq_ignore_ascii_case(name)).map(|(_,v)|v.clone()));
                }
                let key = card.key.as_deref().filter(|s|!s.is_empty()).ok_or("GainToken missing live token_key")?;
                let amount=match count {
                    crate::nodes::BbRef::Lit(v)=>*v,
                    crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|id|self.bb_get(id,*count)),
                }.unwrap_or(card.cnt as f32) as f64;
                if !amount.is_finite()||amount.fract()!=0.||amount<0.||amount>=i64::MAX as f64 {
                    return Err("GainToken malformed live cnt".into());
                }
                card.cnt=amount as i64;
                // Same battlePlayerData.tokens inventory used by relic token
                // cards. The authored key is retained; no entity is invented.
                let pre = self
                    .token_cards
                    .iter()
                    .find(|c| c.key.as_deref() == Some(key))
                    .map(|c| c.cnt)
                    .unwrap_or(0);
                let post = pre
                    .checked_add(card.cnt)
                    .ok_or("GainToken count overflow")?;
                if let Some(existing) = self
                    .token_cards
                    .iter_mut()
                    .find(|c| c.key.as_deref() == Some(key))
                {
                    existing.cnt = post;
                } else {
                    self.token_cards.push(card.clone());
                }
                let me = self.world.uref(uid);
                self.emit(Kind::ExtraBattleInfo, Some(me), None, || Payload::Raw {
                    logic:
                        serde_json::json!({"reason":"gain_token","token_key":key,"count":card.cnt})
                            .as_object()
                            .unwrap()
                            .clone(),
                    pre: serde_json::json!({"token_count":pre})
                        .as_object()
                        .unwrap()
                        .clone(),
                    post: serde_json::json!({"token_count":post})
                        .as_object()
                        .unwrap()
                        .clone(),
                });
                Ok(true)
            }
        }
    }
    pub(crate) fn run_casting_side_op(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        match self.casting_side_execute(cx, plan) {
            Ok(v) => v,
            Err(reason) => {
                self.refuse(
                    crate::backend::Mech::Component,
                    format!("[STUB casting side] {reason}"),
                );
                false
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
        component::{CAbility, CKind},
        event::{NullSink, Side},
        fp::Fp,
        world::{Blocker, EnemyComp, Mover},
    };
    #[test]
    // TEXT enemy_trspsb_eating _sideType/_markEnemyKilled "特别喜欢<蜜莓果实>"：进食后同UID转为友方，结束进入Ally；到出口获得原token_key，不扣生命。
    fn original_eating_template_keeps_the_live_uid_and_finishes_into_ally_drop() {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy("enemy_10007_trspsb").unwrap(),
            "enemy_10007_trspsb",
        )
        .unwrap();
        let eating = p
            .comps
            .iter()
            .find(|c| c.class == "BuffToOwnerDuringAbility" && c.path.ends_with("/Eat"))
            .unwrap();
        assert_eq!(eating.opt_i64("_startEvent"), 5);
        assert_eq!(eating.opt_i64("_endEvent"), 3);
        let bind = |raw: &crate::prefab::PrefabBuff| {
            crate::component::bind_buff(
                raw,
                &|k| matches!(k, "atk" | "max_hp").then_some(1.),
                true,
                true,
            )
            .unwrap()
            .unwrap()
        };
        let eating = bind(&eating.buffs["_buffs"][0]);
        let ally = p
            .comps
            .iter()
            .find(|c| c.class == "PassiveBuffAbility" && c.path.contains("/Modes/Ally/"))
            .unwrap();
        let drop = bind(&ally.buffs["_buffs"][0]);
        assert_eq!(drop.key, "enemy_trspsb_ally");
        b.level.enemies[0].prefab = "enemy_10007_trspsb".into();
        b.level.enemies[0].comp = Default::default();
        b.level.enemies[0].comp.abilities.push(CAbility { skill_inactive: false,
            toggle_group: None,
            alias: String::new(),
            selector: None,
            path: ally.path.clone(),
            class: ally.class.clone(),
            kind: CKind::Passive { buffs: vec![drop] },
            talent: true,
            mode: Some(1),
        });
        b.register_comp_specs();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let attrs = AttrSet::new(raw);
        let unit = b.world.spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), attrs);
        let ally_body = b.world.spawn(Side::Ally, 1, (Fp::ONE, Fp::ONE), attrs);
        let opponent = b.world.spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), attrs);
        let enemy = EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 2,
            range_radius: Fp::from_int(4),
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        };
        for u in [unit, ally_body, opponent] {
            b.world.enemy[u as usize] = Some(enemy);
            b.buffs.ensure_owner(u);
        }
        b.live_enemies.push(unit);
        b.sched.wave_live = 1;
        b.world.blocker[ally_body as usize] = Some(Blocker {
            capacity: 1,
            used: 1,
        });
        b.world.blocked_by[unit as usize] = Some(ally_body);
        b.comp_on_spawn(unit);
        // A single manual route fixture: wait checkpoint then a move endpoint.
        let route = b.plans.len();
        b.plans.push(Some(crate::route::RoutePlan {
            steps: vec![
                crate::route::Step::WaitSeconds(Fp::from_int(100)),
                crate::route::Step::MoveTo {
                    x: Fp::from_int(2),
                    y: Fp::ONE,
                    remain_after: Fp::ZERO,
                    fallback: false,
                },
            ],
            ..Default::default()
        }));
        b.world.mover[unit as usize] = Some(Mover {
            plan: route as u16,
            step: 0,
            wait_until: Some(Fp::from_int(100)),
            speed_per_tick: Fp::ONE,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        });
        let search = b.buffs.register(BuffSpec::simple(
            "enemy_trspsb_search",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let search = b.add_buff(search, unit, Some(unit)).unwrap();
        let keep = b.buffs.register(BuffSpec::simple(
            "text_keep",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let keep = b.add_buff(keep, unit, Some(unit)).unwrap();
        let count = b.world.len();
        let hp = b.world.hp[unit as usize];
        let pos = b.world.pos[unit as usize];
        assert_eq!(b.enemy_range_target(unit).0, Some(ally_body));
        let spec =
            super::super::components::spec_of(&eating, SourceKind::EnemyTalent, &mut b.programs);
        let spec = b.buffs.register(spec);
        b.has_programs = !b.programs.is_empty();
        let eating_uid = b.add_buff(spec, unit, Some(unit)).unwrap();
        assert_eq!(b.world.len(), count);
        assert_eq!(b.world.hp[unit as usize], hp);
        assert_eq!(b.world.pos[unit as usize], pos);
        assert!(b.world.alive[unit as usize]);
        assert_eq!(b.world.side[unit as usize], Side::Ally);
        assert!(b.world.ally_units.contains(&unit));
        assert!(!b.world.enemy_units.contains(&unit));
        assert!(b.world.registered_units.contains(&unit));
        assert!(b.buffs.insts[search as usize].finished);
        assert!(!b.buffs.insts[keep as usize].finished);
        assert!(!b.buffs.insts[eating_uid as usize].finished);
        assert_eq!(b.world.blocked_by[unit as usize], None);
        assert_eq!(b.world.blocker[ally_body as usize].unwrap().used, 0);
        assert_eq!(b.killed, 1);
        assert_eq!(b.sched.wave_live, 0);
        assert!(!b.enemy_blocks_finish(unit));
        assert!(b.world.always_show_enemy_hp[unit as usize]);
        assert_eq!(b.world.mover[unit as usize].unwrap().step, 0);
        assert_eq!(b.enemy_range_target(unit).0, Some(opponent));
        assert!(!b.target_side_matches(ally_body, unit, 2));
        b.remove_buff(eating_uid, "text_end_original_eat");
        b.flush_finished_buffs_native(unit);
        assert_eq!(b.world.comp[unit as usize].as_ref().unwrap().mode, 1);
        assert!(b.buffs.contains_enabled(unit, "enemy_trspsb_ally", None));
        assert_eq!(b.world.mover[unit as usize].unwrap().step, 1);
        assert_eq!(b.world.mover[unit as usize].unwrap().wait_until, None);
        assert_eq!(b.world.pos[unit as usize], pos);
        let life = b.life;
        let escaped = b.escaped;
        b.enemy_escape(unit);
        assert_eq!(b.life, life);
        assert_eq!(b.escaped, escaped);
        assert_eq!(b.killed, 1);
        assert_eq!(b.sched.wave_live, 0);
        let card = b
            .token_cards
            .iter()
            .find(|c| c.key.as_deref() == Some("trap_176_frutwn"))
            .unwrap();
        assert_eq!(card.cnt, 1);
        assert!(
            b.refused
                .iter()
                .all(|(_, reason)| !reason.contains("casting side")),
            "{:?}",
            b.refused
        );
    }
    #[test]
    // TEXT enemy_trwlpl_s token_key/cnt "被击倒时吐出正在消化的食物": the actual string and count writes reach an empty food Buff, then the original copy nodes and GainToken update the real card inventory.
    fn food_string_and_count_are_copied_at_the_actual_gain_event() {
        let mut b=Battle::new(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false).unwrap();
        let owner=b.deploy_squad_unit(0,crate::data::Cell{row:0,col:0},crate::snapshot::Direction::Right,0);
        let donor=b.buffs.register(BuffSpec::simple("enemy_trwlpl_food",SourceKind::EnemyTalent,None,vec![]));
        let donor=b.add_buff(donor,owner,Some(owner)).unwrap();
        fn first_string(v:&serde_json::Value)->Option<serde_json::Value>{
            if v["_assignString"]==true&&v["_valueKey"]=="trap_173_slfrut"{return Some(v.clone());}
            match v {
                serde_json::Value::Array(xs)=>xs.iter().find_map(first_string),
                serde_json::Value::Object(m)=>m.values().find_map(first_string),
                _=>None,
            }
        }
        let source=crate::prefab::template_info("enemy_trwlpl_on_eat").unwrap().body.as_ref().unwrap();
        let string=first_string(source).unwrap();
        let mut numeric=string.clone();
        numeric["_assignString"]=false.into();numeric["_blackboardKey"]="cnt".into();numeric["_valueKey"]="cnt".into();
        let writer=serde_json::json!({"eventToActions":{"ON_BUFF_TRIGGER":[string,numeric]}});
        let original=crate::prefab::template_info("enemy_trwlpl_s").unwrap().body.as_ref().unwrap();
        let acts=original["eventToActions"]["ON_BEFORE_TRY_SET_HP_ZERO"].as_array().unwrap().iter().filter(|a|{
            let k=a["$type"].as_str().unwrap();k.contains("+AssignBuffBlackboardFromOthers")||k.contains("+GainToken")
        }).cloned().collect::<Vec<_>>();
        let receiver=serde_json::json!({"eventToActions":{"ON_BUFF_TRIGGER":acts}});
        fn install(b:&mut Battle<NullSink>,owner:Uid,key:&str,body:&serde_json::Value,count:f64)->u32 {
            let graph=crate::nodes::with_rt_keys(&["cnt","token_key"],||{
                let bb=|k:&str|(k=="cnt").then_some(count);
                let mut g=crate::nodes::compile(key,body,&bb,&|_|None).unwrap();
                g.rt=crate::nodes::rt_inits(&bb,&|_|true);g.rt_keys=crate::nodes::rt_keys();g
            });
            let mut spec=BuffSpec::simple(key,SourceKind::EnemyTalent,None,vec![]);spec.graph=Some(std::sync::Arc::new(graph));
            let spec=b.buffs.register(spec);b.add_buff(spec,owner,Some(owner)).unwrap()
        }
        let writer_body=writer.clone();
        let writer=install(&mut b,owner,"food_writer",&writer,2.);
        let receiver=install(&mut b,owner,"food_receiver",&receiver,2.);
        b.run_buff_graph(writer,crate::nodes::Ev::BuffTrigger);
        assert_eq!(b.rt_strings[&donor]["token_key"],"trap_173_slfrut");
        b.run_buff_graph(receiver,crate::nodes::Ev::BuffTrigger);
        assert_eq!(b.token_cards.iter().find(|c|c.key.as_deref()==Some("trap_173_slfrut")).unwrap().cnt,2);
        // Read again after a real donor write, so a cached compile-time key
        // or numeric count cannot pass this event-level contract.
        let mut writer_body=writer_body;
        writer_body["eventToActions"]["ON_BUFF_TRIGGER"][0]["_valueKey"]="trap_174_smfrut".into();
        let writer=install(&mut b,owner,"food_writer_next",&writer_body,3.);
        b.run_buff_graph(writer,crate::nodes::Ev::BuffTrigger);
        b.run_buff_graph(receiver,crate::nodes::Ev::BuffTrigger);
        assert_eq!(b.token_cards.iter().find(|c|c.key.as_deref()==Some("trap_174_smfrut")).unwrap().cnt,3);
    }

}
