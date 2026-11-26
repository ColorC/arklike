//! [STUB Modifier events] Use the ordinary Buff and packet context.
use super::nodes::Ctx;
use crate::{battle::Battle, enemy_modifier_damage_event_hosts::Plan, event::Sink, fp::Fp};

impl<S: Sink> Battle<S> {
    pub(crate) fn run_modifier_damage_host(&mut self, cx: &Ctx, p: &Plan) -> bool {
        match p {
            Plan::Hp { at,value,fallback,cmp } => {
                // A zero-HP allocated Entity remains a valid object. Do not
                // replace the original Unity null test with isAlive/HP > 0.
                let Some(u)=self.node_role(cx,*at) else {return false};
                match self.unit_is_valid(u) {
                    Ok(true)=>{}, Ok(false)=>return false,
                    Err(why)=>{self.refuse(crate::backend::Mech::Component,
                        format!("FilterByTargetHp: {why}"));return false;},
                }
                let Some(hp)=self.world.hp.get(u as usize).copied() else {
                    self.refuse(crate::backend::Mech::Component,"FilterByTargetHp target allocation missing".into());
                    return false;
                };
                let threshold=match value {
                    crate::nodes::BbRef::Lit(v)=>v.map(Fp::from_f32),
                    crate::nodes::BbRef::Rt(_)=>{
                        let Some(buff)=cx.buff else {
                            self.refuse(crate::backend::Mech::Component,"FilterByTargetHp runtime Blackboard owner missing".into());
                            return false;
                        };
                        self.bb_get(buff,*value).map(Fp::from_f32)
                    },
                }.unwrap_or(*fallback);
                cmp.test_source(hp,threshold,true)
            },
            Plan::EquipmentDrop { choices, no_source } => {
                if choices.is_empty() {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "equipment drop choices missing".into(),
                    );
                    return false;
                }
                self.rng_rolls += 1;
                let at = (self.rng.next_f64() * choices.len() as f64) as usize;
                let before = self.world.len();
                let result = self.run_op(cx, &crate::nodes::Op::RuntimeSummon(choices[at].clone()));
                if result && *no_source {
                    for u in before..self.world.len() {
                        self.world.host[u] = None;
                    }
                }
                result
            }
            Plan::KnightCounter { normal, enhanced } => {
                let (Some(b), Some(m), Some((Some(source), target))) =
                    (cx.buff, cx.modk, cx.modifier)
                else {
                    return false;
                };
                let owner = self.buffs.insts[b as usize].owner;
                if owner != target
                    || !m.damage
                    || m.cancelled
                    || m.value <= Fp::ZERO
                    || !self.target_side_matches(owner, source, 2)
                {
                    return false;
                }
                let duration = if self.world.hp[owner as usize].mul(Fp::from_int(2))
                    < self.world.stats[owner as usize].max_hp
                {
                    *enhanced
                } else {
                    *normal
                };
                self.literal_cc_status(owner, source, "cold", duration)
                    .is_some()
            }
            Plan::HpRatio {
                at,
                value,
                fallback,
                cmp,
            } => {
                let (Some(b), Some(u)) = (cx.buff, self.node_role(cx, *at)) else {
                    return false;
                };
                let max = self.world.stats[u as usize].max_hp;
                if max <= Fp::ZERO {
                    return false;
                }
                let threshold = self
                    .bb_get(b, *value)
                    .map(Fp::from_f32)
                    .unwrap_or(*fallback);
                cmp.test_source(self.world.hp[u as usize].div(max), threshold, true)
            }
            Plan::Interrupt { at, skill } => {
                let Some(o) = self.node_role(cx, *at) else {
                    return false;
                };
                if self.world.enemy[o as usize].is_some() {
                    self.interrupt_cast(o);
                } else if self.world.op[o as usize].is_some() {
                    if let Some(mut cast) = self.world.op_cast[o as usize].take() {
                        self.finish_replacement_cast(o, &mut cast, 1);
                    }
                    self.world.op_skill_cast[o as usize] = None;
                    if *skill {
                        if let Some(active) = self.skill_state(o).and_then(|s| s.active) {
                            self.remove_buff(active, "interrupted");
                        }
                    }
                } else {
                    return false;
                }
                true
            }
            Plan::RecordHp { at, out, offset } => {
                let (Some(b), Some(u)) = (cx.buff, self.node_role(cx, *at)) else {
                    return false;
                };
                let max = self.world.stats[u as usize].max_hp;
                if max <= Fp::ZERO {
                    return false;
                }
                let offset = if let Some(r) = offset {
                    let Some(v) = self.bb_get(b, *r) else {
                        self.refuse(
                            crate::backend::Mech::Component,
                            "HP ratio offset missing".into(),
                        );
                        return false;
                    };
                    Fp::from_f32(v)
                } else {
                    Fp::ZERO
                };
                self.bb_set(
                    b,
                    *out,
                    (self.world.hp[u as usize].div(max) - offset).as_f32(),
                );
                true
            }
            Plan::BleedReset => {
                let Some(b) = cx.buff else { return false };
                self.buff_started_at.insert(b, self.play_time);
                true
            }
            Plan::Bleed {
                dtype,
                rate,
                base,
                duration,
                max_hp,
                skip,
                ignore_sp,
            } => {
                let Some(b) = cx.buff else { return false };
                let inst = self.buffs.insts[b as usize];
                let read = |r| self.bb_get(b, r).map(Fp::from_f32);
                let Some(rate) = read(*rate) else {
                    self.refuse(crate::backend::Mech::Component, "bleed rate missing".into());
                    return false;
                };
                let base = if let Some(r) = base {
                    let Some(v) = read(*r) else { return false };
                    v
                } else {
                    Fp::ZERO
                };
                let ramp = if let Some(r) = duration {
                    let Some(d) = read(*r).filter(|d| *d > Fp::ZERO) else {
                        self.refuse(
                            crate::backend::Mech::Component,
                            "bleed duration missing or nonpositive".into(),
                        );
                        return false;
                    };
                    // Assumption for gradual loss: linear ramp to the authored
                    // per-second cap over duration_bleed. No observed fitting.
                    (self.play_time - self.buff_started_at[&b])
                        .div(d)
                        .clamp(Fp::ZERO, Fp::ONE)
                } else {
                    Fp::ONE
                };
                let interval = self
                    .buffs
                    .spec_of(b)
                    .graph
                    .as_ref()
                    .and_then(|g| g.trigger)
                    .map(|t| t.1)
                    .unwrap_or(self.dt);
                let value = base
                    + rate
                        .mul(if *max_hp {
                            self.world.stats[inst.owner as usize].max_hp
                        } else {
                            Fp::ONE
                        })
                        .mul(ramp);
                self.node_damage(super::damage::NodePacket {
                    src: inst.source,
                    at: inst.owner,
                    dst: inst.owner,
                    atk: value.mul(interval),
                    dtype: *dtype,
                    attack_type: Some(crate::damage_context::SourceAttackType::NORMAL),
                    calc: false,
                    skip: *skip,
                    unhurtable: true,
                    ignore_for_sp: *ignore_sp,
                })
            }
            Plan::Inverse {
                side,
                source,
                dtype,
                fixed,
                has_source,
                skip,
                filter_cancelled,
            } => {
                let Some(m) = cx.modk else { return false };
                let Some((Some(attacker), owner)) = cx.modifier else {
                    return false;
                };
                if !m.damage
                    || *filter_cancelled && m.cancelled
                    || !self.target_side_matches(owner, attacker, *side)
                {
                    return false;
                }
                let value = if let Some(r) = fixed {
                    let Some(b) = cx.buff else { return false };
                    let Some(v) = self.bb_get(b, *r) else {
                        self.refuse(
                            crate::backend::Mech::Component,
                            "inverse damage value missing".into(),
                        );
                        return false;
                    };
                    Fp::from_f32(v)
                } else {
                    m.value
                };
                let src = if *has_source {
                    let Some(source) = self.node_role(cx, *source) else {
                        return false;
                    };
                    Some(source)
                } else {
                    None
                };
                self.node_damage(super::damage::NodePacket {
                    src,
                    at: attacker,
                    dst: attacker,
                    atk: value,
                    dtype: *dtype,
                    attack_type: Some(crate::damage_context::SourceAttackType::NORMAL),
                    calc: false,
                    skip: *skip,
                    unhurtable: true,
                    ignore_for_sp: false,
                })
            }
            Plan::CompareHp { at, ratio, cmp } => {
                let (Some(u), Some(m)) = (self.node_role(cx, *at), cx.modk) else {
                    return false;
                };
                // The authored LT/HP gate counts a surviving hit, before HP
                // settlement. Healing and a packet for another owner fail.
                m.damage
                    && m.value > Fp::ZERO
                    && !m.cancelled
                    && cx.modifier.is_some_and(|(_, dst)| dst == u)
                    && cmp.test_source(
                        self.packet_value.unwrap_or(m.value),
                        self.world.hp[u as usize].mul(*ratio),
                        true,
                    )
            }
            Plan::Verify {
                source,
                target,
                filter,
            } => {
                let (Some(s), Some(t)) = (self.node_role(cx, *source), self.node_role(cx, *target))
                else {
                    return false;
                };
                self.passes(s, t, *filter)
            }
            Plan::OtherBuff {
                at,
                key,
                left,
                right,
                value,
                cmp,
            } => {
                let Some(u) = self.node_role(cx, *at) else {
                    return false;
                };
                let Some(b) = self.buffs.by_owner.get(u as usize).and_then(|v| {
                    v.iter().copied().find(|&b| {
                        !self.buffs.insts[b as usize].finished
                            && self.buffs.insts[b as usize].enabled
                            && self.buffs.spec_of(b).key == *key
                    })
                }) else {
                    return false;
                };
                let Some(l) = self.bb_named(b, left) else {
                    return false;
                };
                let r = right
                    .as_ref()
                    .and_then(|k| self.bb_named(b, k))
                    .map(Fp::from_f32)
                    .unwrap_or(*value);
                cmp.test_source(Fp::from_f32(l), r, true)
            }
        }
    }
    fn bb_named(&self, b: u32, key: &str) -> Option<f32> {
        let spec = self.buffs.spec_of(b);
        spec.graph
            .as_ref()
            .and_then(|g| g.rt_keys.iter().position(|k| k.eq_ignore_ascii_case(key)))
            .and_then(|n| self.bb_get(b, crate::nodes::BbRef::Rt(n as u8)))
            .or_else(|| {
                self.rt_numbers
                    .get(&b)
                    .and_then(|v| v.get(&key.to_ascii_lowercase()))
                    .copied()
            })
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    // TEXT native FilterByTargetHp: HP itself, not an HP ratio or alive
    // predicate. Source20 callers include post-damage tests at zero HP.
    fn filter_target_hp_native_threshold_and_null_contract() {
        let (mut b,owner,_)=field();
        b.world.unit_meta[owner as usize].native_kind="Enemy";
        let raw=serde_json::json!({"_targetType":"TARGET","_condType":"LE",
            "_hpValue":{"_serializedValue":4i64<<32}});
        let plan=crate::enemy_modifier_damage_event_hosts::compile("FilterByTargetHp",&raw,&|_|None).unwrap();
        let cx=Ctx{target:Some(owner),..Default::default()};
        b.world.hp[owner as usize]=Fp::from_int(5);
        assert!(!b.run_modifier_damage_host(&cx,&plan));
        b.world.hp[owner as usize]=Fp::from_int(4);
        assert!(b.run_modifier_damage_host(&cx,&plan));
        b.world.hp[owner as usize]=Fp::ZERO;
        assert!(b.run_modifier_damage_host(&cx,&plan));
        assert!(!b.run_modifier_damage_host(&Ctx::default(),&plan));
        let plan=crate::enemy_modifier_damage_event_hosts::compile("FilterByTargetHp",&raw,&|k|(k=="hp").then_some(7.25)).unwrap();
        b.world.hp[owner as usize]=Fp::from_data(7.25);
        assert!(b.run_modifier_damage_host(&cx,&plan));
        b.world.hp[owner as usize]=Fp::from_data(7.5);
        assert!(!b.run_modifier_damage_host(&cx,&plan));
        let mut bad=raw;bad["_hpValue"]=serde_json::Value::Null;
        assert!(crate::enemy_modifier_damage_event_hosts::compile("FilterByTargetHp",&bad,&|_|None).is_err());
        b.world.unit_meta[owner as usize].native_kind="Entity";
        let before=b.refused.len();
        assert!(!b.run_modifier_damage_host(&cx,&plan));
        assert_eq!(b.refused.len(),before+1,"unknown allocation must propagate, never a numeric default");
    }

    #[test]
    // All20 original nodes compile in their actual event context, with exact
    // roles/comparisons/Q32 fallbacks. Spatial siblings remain independent.
    fn filter_target_hp_all_twenty_authored_callers_compile() {
        let census:serde_json::Value=serde_json::from_str(crate::rule_data_str!("source_condition_nodes.json")).unwrap();
        let mut count=0;
        for row in census["nodes"].as_array().unwrap().iter().filter(|r|r["kind"]=="FilterByTargetHp") {
            let event=row["path"].as_str().unwrap().split('/').nth(3).unwrap();
            let body=serde_json::json!({"eventToActions":{event:[row["node"].clone()]}});
            crate::nodes::compile("FilterByTargetHp original node census",&body,&|_|None,&|_|None)
                .unwrap_or_else(|why|panic!("{}: {why}",row["path"]));
            count+=1;
        }
        assert_eq!(count,20);
    }

    #[test]
    // TEXT enemy_syboy SummonMark.damage_counter "每受到一定次数伤害后召唤1个塑路者分形": the authored threshold creates one actual child and starts a new counter; removing the mark stops it.
    fn summon_mark_counts_real_hits_and_creates_one_child_at_the_board_threshold() {
        let mut s = crate::snapshot::Snapshot::from_json(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        s.level_id = "Obt/Roguelike/RO2/level_rogue2_b-3".into();
        s.deploy_script.clear();
        let mut b = Battle::new(crate::c10e_tests::data().unwrap(), &s, NullSink, false).unwrap();
        let ti = b
            .level
            .enemies
            .iter()
            .position(|t| t.key == "enemy_2031_syboy")
            .unwrap();
        let board = crate::enemy_casting_buff::board(
            &b.level.enemies[ti],
            "enemy_2031_syboy/Talent/SummonMark",
        );
        let threshold = board
            .iter()
            .find(|(key, _)| key == "damage_counter")
            .unwrap()
            .1 as usize;
        let route = b.plans.iter().position(Option::is_some).unwrap();
        b.spawn_enemy(ti, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
        let owner = *b.live_enemies.last().unwrap();
        let mark = *b.buffs.by_owner[owner as usize]
            .iter()
            .find(|&&i| b.buffs.spec_of(i).key == "syboy_t[mark]")
            .unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let attacker = b
            .world
            .spawn(Side::Ally, 1, (Fp::ZERO, Fp::ZERO), AttrSet::new(raw));
        b.buffs.ensure_owner(attacker);
        let initial = b.pending_summons.len();
        for _ in 0..threshold - 1 {
            b.deal_buff_damage(attacker, owner, Fp::ONE, DamageType::True);
        }
        assert_eq!(b.pending_summons.len(), initial);
        b.deal_buff_damage(attacker, owner, Fp::ONE, DamageType::True);
        assert_eq!(b.pending_summons.len(), initial + 1, "{:?}", b.refused);
        b.phase_scheduler();
        assert_eq!(
            b.world
                .registered_units
                .iter()
                .filter(|&&u| b.world.host[u as usize] == Some(owner)
                    && b.world.unit_meta[u as usize].id == "enemy_2033_syboys")
                .count(),
            1
        );
        let n = b.pending_summons.len();
        b.deal_buff_damage(attacker, owner, Fp::ONE, DamageType::True);
        assert_eq!(b.pending_summons.len(), n);
        b.remove_buff(mark, "test");
        b.tick_buffs(owner);
        for _ in 0..threshold {
            b.deal_buff_damage(attacker, owner, Fp::ONE, DamageType::True);
        }
        assert_eq!(b.pending_summons.len(), n);
    }
    use super::*;
    use crate::data::DamageType;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        event::{NullSink, Side},
        nodes::{Cmp, Role},
    };
    fn field() -> (Battle<NullSink>, u32, u32) {
        let data = crate::c10e_tests::data().unwrap();
        let s = crate::snapshot::Snapshot::from_json(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        let mut b = Battle::new(data, &s, NullSink, false).unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let o = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ZERO, Fp::ZERO), AttrSet::new(raw));
        let a = b
            .world
            .spawn(Side::Ally, 1, (Fp::ONE, Fp::ZERO), AttrSet::new(raw));
        b.buffs.ensure_owner(o);
        b.buffs.ensure_owner(a);
        (b, o, a)
    }

    #[test]
    // TEXT enemy_vtzepl equip "被击倒时…掉落随机装备": the real death creates one authored equipment entity at the corpse; exit and a repeated kill create none.
    fn transport_death_drops_one_real_equipment_without_a_host() {
        let scope: serde_json::Value = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/text_enemy_modifier_damage_event_hosts_members.json"
        ))
        .unwrap();
        let row = scope["component_objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["enemy"] == "enemy_10026_vtzepl")
            .unwrap();
        let mut s = crate::snapshot::Snapshot::from_json(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        s.level_id = row["level"].as_str().unwrap().into();
        s.deploy_script.clear();
        let mut b = Battle::new(crate::c10e_tests::data().unwrap(), &s, NullSink, false).unwrap();
        let ti = b
            .level
            .enemies
            .iter()
            .position(|e| e.key == "enemy_10026_vtzepl")
            .unwrap();
        let route = b.plans.iter().position(Option::is_some).unwrap();
        b.spawn_enemy(ti, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
        let owner = *b.live_enemies.last().unwrap();
        let n = b.world.len();
        b.owner_finish_events(owner, crate::world::finish::REACH_EXIT);
        assert_eq!(b.world.len(), n);
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let a = b
            .world
            .spawn(Side::Ally, 1, (Fp::ZERO, Fp::ZERO), AttrSet::new(raw));
        b.buffs.ensure_owner(a);
        let before = b.world.len();
        let pos = b.world.pos[owner as usize];
        b.deal_buff_damage(
            a,
            owner,
            Fp::from_int(10000000),
            crate::data::DamageType::True,
        );
        let equipment: Vec<_> = (before..b.world.len())
            .filter(|&u| {
                matches!(
                    b.world.unit_meta[u].id.as_str(),
                    "enemy_10028_vtswd" | "enemy_10029_vtshld" | "enemy_10030_vtwand"
                )
            })
            .collect();
        assert_eq!(
            equipment.len(),
            1,
            "actual equipment must spawn: {:?}",
            b.refused
        );
        let u = equipment[0];
        assert_eq!(b.world.host[u], None);
        assert!(b.world.enemy[u].unwrap().unharmful);
        assert_eq!(
            crate::world::World::cell_of(b.world.pos[u]),
            crate::world::World::cell_of(pos)
        );
        let n = b.world.len();
        b.deal_buff_damage(
            a,
            owner,
            Fp::from_int(10000000),
            crate::data::DamageType::True,
        );
        assert_eq!(b.world.len(), n);
    }
    #[test]
    // TEXT CompareModifierValueWithTargetType syboy.damage_counter "每受到一定次数伤害后召唤": only a positive surviving packet for this owner counts.
    fn damage_counter_checks_packet_owner_value_and_kind() {
        let (mut b, o, a) = field();
        let sid = b.buffs.register(BuffSpec::simple(
            "counter",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let id = b.add_buff(sid, o, Some(o)).unwrap();
        let mut cx = b.buff_ctx(id);
        let mut info = super::super::nodes::ModInfo {
            damage: true,
            heal: false,
            dtype: crate::data::DamageType::True,
            attack_type: None,
            value: Fp::ONE,
            cancelled: false,
            shared: 0,
            ignore_for_sp: false,
        };
        let plan = Plan::CompareHp {
            at: Role::BuffOwner,
            ratio: Fp::ONE,
            cmp: Cmp::Lt,
        };
        cx.modifier = Some((Some(a), o));
        cx.modk = Some(info);
        assert!(b.run_modifier_damage_host(&cx, &plan));
        info.value = Fp::from_int(1000);
        cx.modk = Some(info);
        assert!(!b.run_modifier_damage_host(&cx, &plan));
        info.value = Fp::ONE;
        info.cancelled = true;
        cx.modk = Some(info);
        assert!(!b.run_modifier_damage_host(&cx, &plan));
        info.cancelled = false;
        info.damage = false;
        info.heal = true;
        cx.modk = Some(info);
        assert!(!b.run_modifier_damage_host(&cx, &plan));
        info.damage = true;
        info.heal = false;
        cx.modk = Some(info);
        cx.modifier = Some((Some(a), a));
        assert!(!b.run_modifier_damage_host(&cx, &plan));
    }
    #[test]
    // TEXT FilterByBlackboardValue vtmstr.vtswd "掉落的装备": A/B/C each checks its actual named donor; absent, consumed and wrong-owner boards fail.
    // TEXT FilterByBlackboardValue vtmstr.vtwand "掉落的装备": the live donor value controls the branch.
    // TEXT FilterByBlackboardValue vtmstr.vtshld "掉落的装备": finishing the donor revokes availability.
    fn other_buff_comparison_uses_live_named_donor_for_all_three_marks() {
        let (mut b, o, a) = field();
        let cx = Ctx {
            target: Some(o),
            ..Default::default()
        };
        for letter in ["A", "B", "C"] {
            let key = format!("equipment_{letter}");
            let left = format!("mark[{letter}]");
            let plan = Plan::OtherBuff {
                at: Role::Target,
                key: key.clone(),
                left: left.clone(),
                right: None,
                value: Fp::ZERO,
                cmp: Cmp::Eq,
            };
            assert!(!b.run_modifier_damage_host(&cx, &plan));
            let sid = b.buffs.register(BuffSpec::simple(
                &key,
                SourceKind::EnemyTalent,
                None,
                vec![],
            ));
            let other = b.add_buff(sid, a, Some(a)).unwrap();
            b.rt_numbers
                .entry(other)
                .or_default()
                .insert(left.to_lowercase(), 0.);
            assert!(!b.run_modifier_damage_host(&cx, &plan));
            let donor = b.add_buff(sid, o, Some(o)).unwrap();
            b.rt_numbers
                .entry(donor)
                .or_default()
                .insert(left.to_lowercase(), 1.);
            assert!(!b.run_modifier_damage_host(&cx, &plan));
            b.rt_numbers
                .get_mut(&donor)
                .unwrap()
                .insert(left.to_lowercase(), 0.);
            assert!(b.run_modifier_damage_host(&cx, &plan));
            b.remove_buff(donor, "test");
            assert!(!b.run_modifier_damage_host(&cx, &plan));
        }
    }

    #[test]
    // TEXT enemy_rllamb Dye "攻击将地块染为敌方": only its marked combat packet paints around the real main target and consumes the mark once.
    fn dye_uses_real_packet_target_family_and_one_shot_mark() {
        let (mut b, o, a) = field();
        b.act27_test_init();
        let cell = crate::data::Cell { row: 1, col: 1 };
        b.world.pos[a as usize] = crate::route::centre(cell);
        let pb = crate::prefab::PrefabBuff {
            key: "dye".into(),
            template: "enemy_rllamb_dye".into(),
            life_type: 2,
            override_on_event_priority: Some(false),
            on_event_priority: Some(serde_json::json!(0)),
            bb: vec![("range_id".into(), 0., Some("x-5".into()))],
            ..Default::default()
        };
        let cb = crate::enemy_passive_blackboard::bind_buff(&pb, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec =
            crate::systems::components::spec_of(&cb, SourceKind::EnemyTalent, &mut b.programs);
        let spec = b.buffs.register(spec);
        b.add_buff(spec, o, Some(o)).unwrap();
        let mark = b.buffs.register(BuffSpec::simple(
            "enemy_rllamb_mark",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let mark = b.add_buff(mark, o, Some(o)).unwrap();
        b.deal_buff_damage(o, a, Fp::ONE, crate::data::DamageType::True);
        assert!(!b.buffs.insts[mark as usize].finished);
        assert!(b.act27_test_cells().is_empty());
        b.deal_normal_damage_ex(
            o,
            a,
            Fp::ONE,
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(
            b.act27_test_cells().get(&(cell.row, cell.col)),
            Some(&2)
        );
        assert!(b.buffs.insts[mark as usize].finished);
        let before = b.act27_test_cells().clone();
        b.world.pos[a as usize] = crate::route::centre(crate::data::Cell { row: 2, col: 2 });
        b.deal_normal_damage_ex(
            o,
            a,
            Fp::ONE,
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.act27_test_cells(), before);
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_cadesd Killed.atk "任一痛楚化身离场后，剩余的痛楚化身攻击力提升，恢复一定生命值，并发动一次行于荒原": the dead source grants the real faction Buff and starts the survivor's Blink.
    fn cadesd_departure_buffs_survivor_with_real_dead_source() {
        let mut s = crate::snapshot::Snapshot::from_json(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        s.level_id = "Obt/Roguelike/RO6/level_rogue6_b-4".into();
        s.deploy_script.clear();
        let mut b = Battle::new(crate::c10e_tests::data().unwrap(), &s, NullSink, false).unwrap();
        let ti = b
            .level
            .enemies
            .iter()
            .position(|t| t.key == "enemy_2146_cadesd")
            .unwrap();
        let route = b.plans.iter().position(Option::is_some).unwrap();
        b.spawn_enemy(ti, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
        let dying = *b.live_enemies.last().unwrap();
        b.spawn_enemy(ti, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
        let survivor = *b.live_enemies.last().unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let attacker = b
            .world
            .spawn(Side::Ally, 1, (Fp::ZERO, Fp::ZERO), AttrSet::new(raw));
        b.buffs.ensure_owner(attacker);
        let before = b.world.stats[survivor as usize].atk;
        let recovery_before =
            b.world.attrs[survivor as usize].get(Attr::HpRecoveryPerSecByMaxHpRatio);
        b.world.hp[survivor as usize] =
            b.world.stats[survivor as usize].max_hp.div(Fp::from_int(2));
        let refusals = b.refused.clone();
        b.world.hp[dying as usize] = Fp::ZERO;
        b.kill(dying, Some(attacker));
        assert!(!b.world.alive[dying as usize]);
        assert!(
            (b.world.stats[survivor as usize].atk.to_f64() - before.to_f64() * 1.3).abs() < 0.01,
            "{:?}",
            b.refused
        );
        assert_eq!(
            b.enemy_casting_held
                .last_ability
                .get(&survivor)
                .map(String::as_str),
            Some("Blink"),
            "actual survivor skill must start: {:?}",
            b.refused
        );
        assert!(
            (b.world.attrs[survivor as usize]
                .get(Attr::HpRecoveryPerSecByMaxHpRatio)
                .to_f64()
                - recovery_before.to_f64()
                - 0.05)
                .abs()
                < 0.00001
        );
        let hp = b.world.hp[survivor as usize];
        b.tick_hp_recovery(survivor);
        assert!(b.world.hp[survivor as usize] > hp, "real Blink recovery");
        b.enemy_casting_interrupt(survivor, None);
        assert_eq!(
            b.world.attrs[survivor as usize].get(Attr::HpRecoveryPerSecByMaxHpRatio),
            recovery_before
        );
        let buff = b.buffs.by_owner[survivor as usize]
            .iter()
            .copied()
            .find(|&i| {
                !b.buffs.insts[i as usize].finished
                    && b.buffs.spec_of(i).key == "enemy_cadesd_other"
            })
            .unwrap();
        assert_eq!(b.buffs.insts[buff as usize].source, Some(dying));
        b.world.hp[dying as usize] = Fp::ZERO;
        b.kill(dying, Some(attacker));
        assert_eq!(b.buffs.insts[buff as usize].stack, 1);
        assert_eq!(
            b.refused, refusals,
            "death callback must introduce no new refusal"
        );
    }
}
