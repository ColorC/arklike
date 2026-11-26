//! Real Entity -> registration -> common/dynamic attachment -> Controller -> PostBorn.
use crate::{
    battle::{Battle, BattleOpts},
    buff::{BuffSpec, SourceKind},
    event::{NullSink, Side},
    fp::Fp,
    nodes::{Ev, Graph, Op, Role},
    world::{finish, BornPhase},
};
use serde_json::json;
use std::sync::Arc;
fn battle() -> Battle<NullSink> {
    Battle::new_with(
        crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-1", "rogue_3"),
        NullSink,
        false,
        BattleOpts::default(),
    )
    .unwrap()
}
fn owner(b: &mut Battle<NullSink>) -> u32 {
    let mut raw = [Fp::ZERO; crate::attributes::N_ATTR];
    raw[crate::attributes::Attr::MaxHp.idx()] = Fp::from_int(1000);
    let u = b.world.spawn_unborn(
        Side::Ally,
        0,
        (Fp::ZERO, Fp::ZERO),
        crate::attributes::AttrSet::new(raw),
    );
    b.buffs.ensure_owner(u);
    u
}
fn listener(b: &mut Battle<NullSink>, u: u32, events: Vec<(Ev, Vec<Op>)>) -> u32 {
    let g = Graph {
        events,
        ..Default::default()
    };
    b.graph_ev_mask |= g.ev_mask();
    let mut s = BuffSpec::simple(
        format!("birth_{}", b.buffs.specs.len()),
        SourceKind::Outer,
        None,
        vec![],
    );
    s.graph = Some(Arc::new(g));
    let id = b.buffs.register(s);
    b.add_buff(id, u, Some(u)).unwrap()
}
#[test]
fn post_born_binds_without_a_rollback_switch_and_unknown_nodes_still_refuse() {
    let body = json!({"eventToActions":{"ON_OWNER_POST_BORN":[{"$type":"Torappu.Battle.Action.Nodes+FinishBuff, Assembly-CSharp","_decCntIfStack":false}]}});
    assert_eq!(
        crate::nodes::compile("birth", &body, &|_| None, &|_| None)
            .unwrap()
            .events[0]
            .0,
        Ev::OwnerPostBorn
    );
    let unknown = json!({"eventToActions":{"ON_OWNER_POST_BORN":[{"$type":"Torappu.Battle.Action.Nodes+UnhostedBirthProbe, Assembly-CSharp"}]}});
    assert!(
        crate::nodes::compile("birth", &unknown, &|_| None, &|_| None)
            .unwrap_err()
            .contains("UnhostedBirthProbe")
    );
}
// TEXT Unit.OnBorn lifecycle "出生时触发；部署后生效"
#[test]
fn common_buffs_see_post_born_but_not_the_earlier_entity_event_and_duplicate_is_inert() {
    let mut b = battle();
    let u = owner(&mut b);
    let life = b.life;
    let early = listener(
        &mut b,
        u,
        vec![(
            Ev::OwnerBorn,
            vec![Op::ModifyLifePoint {
                src: Role::BuffOwner,
                delta: 1,
            }],
        )],
    );
    assert!(!b.world.registered_units.contains(&u));
    b.owner_born_event(u);
    assert_eq!(b.life, life + 1);
    assert!(b.world.registered_units.contains(&u));
    let common = listener(
        &mut b,
        u,
        vec![
            (
                Ev::OwnerBorn,
                vec![Op::ModifyLifePoint {
                    src: Role::BuffOwner,
                    delta: 100,
                }],
            ),
            (
                Ev::OwnerPostBorn,
                vec![
                    Op::ModifyLifePoint {
                        src: Role::BuffSource,
                        delta: 2,
                    },
                    Op::FinishBuff,
                ],
            ),
        ],
    );
    assert!(!b.buffs.insts[common as usize].finished);
    assert!(b.owner_post_born_event(u));
    assert_eq!(b.life, life + 3);
    assert!(b.buffs.insts[common as usize].finished);
    assert!(!b.buffs.insts[early as usize].finished);
    b.owner_born_event(u);
    b.owner_post_born_event(u);
    assert_eq!(b.life, life + 3);
    assert_eq!(b.world.born_phase[u as usize], BornPhase::PostBorn);
}
#[test]
fn post_born_without_the_producing_phase_refuses_and_strict_run_propagates() {
    let mut b = battle();
    let u = owner(&mut b);
    let id = listener(&mut b, u, vec![(Ev::OwnerPostBorn, vec![Op::FinishBuff])]);
    b.strict = true;
    assert!(!b.owner_post_born_event(u));
    assert!(!b.buffs.insts[id as usize].finished);
    assert!(b.run().unwrap_err().contains("ON_OWNER_POST_BORN"));
}
// TEXT Buff.OnOwnerPostBorn enabled "效果生效期间；结束后失效"
#[test]
fn ended_and_suppressed_buffs_do_not_receive_post_born_or_replay_when_enabled() {
    let mut b = battle();
    let u = owner(&mut b);
    b.owner_born_event(u);
    let life = b.life;
    let id = listener(
        &mut b,
        u,
        vec![(
            Ev::OwnerPostBorn,
            vec![Op::ModifyLifePoint {
                src: Role::BuffOwner,
                delta: 9,
            }],
        )],
    );
    b.buffs.insts[id as usize].enabled = false;
    let dead = listener(
        &mut b,
        u,
        vec![(
            Ev::OwnerPostBorn,
            vec![Op::ModifyLifePoint {
                src: Role::BuffOwner,
                delta: 20,
            }],
        )],
    );
    b.remove_buff(dead, "text_finish");
    b.owner_post_born_event(u);
    assert_eq!(b.life, life);
    b.buffs.insts[id as usize].enabled = true;
    b.owner_post_born_event(u);
    assert_eq!(b.life, life);
}
// TEXT deploy_damage[once] lastDeathReason "部署后流失生命值；移动式再部署不重复触发"
#[test]
fn once_filter_uses_the_previous_character_finish_reason_and_not_current_finish() {
    let mut b = battle();
    let u = owner(&mut b);
    b.world.unit_meta[u as usize].native_kind = "Character";
    // A real Character component is required; a bare Entity is not enough.
    let template = crate::snapshot::Snapshot::from_json(include_str!(
        "../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
    ))
    .unwrap();
    let mut deployed = Battle::new_with(
        crate::c10e_tests::data().unwrap(),
        &template,
        NullSink,
        false,
        BattleOpts::default(),
    )
    .unwrap();
    deployed.cost = 999;
    deployed.tick();
    b.world.op[u as usize] =
        deployed.world.op[deployed.cards[0].on_field.unwrap() as usize].clone();
    let cx = crate::systems::nodes::Ctx {
        target: Some(u),
        ..Default::default()
    };
    let op = Op::FilterCharacterLastDeathReason {
        at: Role::Target,
        reason: 11,
    };
    assert!(!b.run_list(&cx, &[op.clone()]));
    b.world.last_death_reason[u as usize] = 11;
    assert!(b.run_list(&cx, &[op.clone()]));
    b.world.finish_reason[u as usize] = finish::WITHDRAW;
    assert!(b.run_list(&cx, &[op]));
}

// TEXT Unit.OnBorn derived "出生时施加效果；来源效果结束时移除"
#[test]
fn post_born_creates_child_through_normal_binding_and_parent_cleanup() {
    let mut b = battle();
    let u = owner(&mut b);
    let source = owner(&mut b);
    let mut body = crate::template::prefabs().templates["rogue_4_lock_all_chars_trigger"].clone();
    let action = &mut body["eventToActions"]["ON_OWNER_POST_BORN"][0];
    action["_isDerivedBuff"] = json!(true);
    action["_finishDerivedBuffIfParentFinish"] = json!(true);
    action["_buff"]["templateKey"] = json!("empty");
    action["_buff"]["buffKey"] = json!("born_child");
    action["_buff"]["lifeTimeType"] = json!("LIMITED");
    action["_buff"]["lifeTime"] = json!(5.0);
    action["_buff"]["durationKey"] = json!("duration");
    let graph = crate::nodes::compile(
        "birth_derived",
        &body,
        &|k| (k == "duration").then_some(5.0),
        &|_| None,
    )
    .unwrap();
    b.owner_born_event(u);
    let parent = listener(&mut b, u, graph.events);
    b.buffs.insts[parent as usize].source = Some(source);
    b.owner_post_born_event(u);
    let child = *b
        .derived_buffs
        .get(&parent)
        .expect("derived relation")
        .first()
        .unwrap();
    assert_eq!(b.buffs.insts[child as usize].owner, u);
    assert_eq!(b.buffs.insts[child as usize].source, Some(source));
    assert_eq!(
        b.buffs.insts[child as usize].remaining,
        Some(Fp::from_int(5))
    );
    assert_ne!(b.world.abnormal[u as usize] & crate::buff::ABN_STUNNED, 0);
    b.remove_buff(parent, "text_parent_end");
    assert!(b.buffs.insts[child as usize].finished);
}

#[test]
fn real_predefined_character_reaches_post_born_before_its_device_tail() {
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4", "rogue_3");
    let b = Battle::new_with(
        crate::c10e_tests::data().unwrap(),
        &s,
        NullSink,
        false,
        BattleOpts::default(),
    )
    .unwrap();
    let u = b
        .world
        .unit_meta
        .iter()
        .position(|m| m.id == "trap_111_wdfarm")
        .unwrap();
    assert_eq!(b.world.born_phase[u], BornPhase::PostBorn);
    assert!(b.world.registered_units.contains(&(u as u32)));
}

// TEXT Unit.OnBorn attachment_order "initial mode before birth; common abilities before post-birth"
#[test]
fn ordinary_birth_installs_birth_listeners_early_and_other_common_passives_after_registration() {
    let mut snap = crate::snapshot::Snapshot::from_json(include_str!(
        "../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
    ))
    .unwrap();
    snap.squad.truncate(1);
    snap.deploy_script.truncate(1);
    let mut b = Battle::new_with(
        crate::c10e_tests::data().unwrap(),
        &snap,
        NullSink,
        false,
        BattleOpts::default(),
    )
    .unwrap();
    let t = b.level.enemies.len();
    b.ops[0].default_mode_index = Some(0);
    b.comp_abs[0] = Arc::new(
        [Some(0), None, None]
            .into_iter()
            .enumerate()
            .map(|(index,mode)| crate::component::CAbility {
                skill_inactive: false,
                toggle_group: None,
                alias: format!("birth_{index}_{mode:?}"),
                selector: None,
                path: format!("birth/{index}/{mode:?}"),
                class: "PassiveBuffAbility".into(),
                kind: crate::component::CKind::Passive { buffs: vec![] },
                talent: false,
                mode,
            })
            .collect(),
    );
    let marker=crate::component::bind_buff(&crate::prefab::PrefabBuff {
        override_on_event_priority:Some(true),on_event_priority:Some(json!(0)),
        key:"after_registration_marker".into(),life_type:2,max_stack:1,max_valid_stack:-1,..Default::default()
    },&|_|None,false,true).unwrap().unwrap();
    let marker=crate::nodes::ChildBuff(Arc::new(marker));
    let mut ids = Vec::new();
    for (key, born, post) in [("mode_birth", Some(1), 2), ("common_birth", Some(100), 4),("registered_common",None,8)] {
        let mut g = Graph {
            events: vec![
                (
                    Ev::OwnerPostBorn,
                    vec![Op::ModifyLifePoint {
                        src: Role::BuffOwner,
                        delta: post,
                    }],
                ),
            ],
            ..Default::default()
        };
        if let Some(delta)=born {
            g.events.push((Ev::OwnerBorn,vec![Op::ModifyLifePoint{src:Role::BuffOwner,delta}]));
        } else {
            g.events.push((Ev::BuffStart,vec![Op::CreateBuffSide {
                buffs:[Ok(marker.clone()),Ok(marker.clone())],enemy:false,no_source:false,derived:false,finish_if_parent_done:false
            }]));
        }
        b.graph_ev_mask |= g.ev_mask();
        let mut s = BuffSpec::simple(key, SourceKind::Talent, None, vec![]);
        s.graph = Some(Arc::new(g));
        ids.push(b.buffs.register(s));
    }
    b.comp_specs[t] = ids
        .into_iter()
        .map(|id| crate::systems::components::CSpecs {
            main: vec![id],
            ..Default::default()
        })
        .collect();
    let life = b.life;
    b.cost = 999;
    b.tick();
    let u = b.cards[0].on_field.unwrap();
    assert_eq!(b.world.born_phase[u as usize], BornPhase::PostBorn);
    assert_eq!(
        b.life,
        life + 115,
        "both initial birth listeners see Born and PostBorn exactly once; ordinary common sees PostBorn"
    );
    assert!(b.buffs.contains_enabled(u,"after_registration_marker",Some(u)),
        "ordinary common attachment must enumerate its owner in the registered ally list");
}

// TEXT rogue_4_relic_explore_8 unique_id "每场作战结束时，最后部署的干员会进入先行一步"
#[test]
fn literal_last_deployment_record_is_written_once_after_attachment() {
    let mut v: serde_json::Value = serde_json::from_str(include_str!(
        "../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
    ))
    .unwrap();
    v["squad"].as_array_mut().unwrap().truncate(1);
    v["deployScript"].as_array_mut().unwrap().truncate(1);
    v["roguelikeInput"]["outerBuffs"] = json!([{"key":"global_buff_normal","blackboard":{"items":[{"key":"key","valueStr":"rogue_4_log_final_locate"}]}}]);
    let s: crate::snapshot::Snapshot = serde_json::from_value(v).unwrap();
    let mut b = Battle::new_with(
        crate::c10e_tests::data().unwrap(),
        &s,
        NullSink,
        false,
        BattleOpts::default(),
    )
    .unwrap();
    b.cost = 999;
    b.tick();
    let u = b.cards[0].on_field.unwrap();
    use crate::enemy_casting_bridge::GlobalValue;
    let count = ("ROGUELIKE".into(), "rogue_4_log_final_locate".into());
    assert_eq!(
        b.enemy_casting_bridge.global.get(&count),
        Some(&GlobalValue::Number(Fp::ONE))
    );
    assert_eq!(
        b.enemy_casting_bridge
            .global
            .get(&("ROGUELIKE".into(), "unique_id".into())),
        Some(&GlobalValue::Text("0".into()))
    );
    b.owner_post_born_event(u);
    assert_eq!(
        b.enemy_casting_bridge.global.get(&count),
        Some(&GlobalValue::Number(Fp::ONE))
    );
}
