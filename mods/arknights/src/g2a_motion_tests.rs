use crate::buff::{BuffSpec, SourceKind};
use crate::event::NullSink;
use crate::nodes::{Graph, Op, Role, RtInit};
use crate::systems::nodes::Ctx;
use std::sync::Arc;

fn named_buff(b: &mut crate::battle::Battle<NullSink>, owner: u32, name: &str, keys: &[&str]) -> u32 {
    let mut spec = BuffSpec::simple(name, SourceKind::EnemyTalent, None, vec![]);
    spec.graph = Some(Arc::new(Graph {
        rt: keys.iter().map(|_| RtInit { init: None, own: true }).collect(),
        rt_keys: keys.iter().map(|k| k.to_string()).collect(),
        ..Default::default()
    }));
    let s = b.buffs.register(spec);
    b.add_buff(s, owner, Some(owner)).unwrap()
}

#[test]
fn other_blackboard_reads_actual_instance_by_name_not_current_family_slot() {
    let (mut b, e) = crate::c21_tests::battle_with_enemy().unwrap();
    let source = named_buff(&mut b, e, "g2a_other", &["decoy", "origin_speed"]);
    let parent = named_buff(&mut b, e, "g2a_parent", &["origin_speed"]);
    b.bb_set(source, 0, 123.0);
    b.bb_set(source, 1, 4.25);
    let cx = Ctx { buff: Some(parent), target: Some(e), source: Some(e), ..Default::default() };
    let op = Op::AssignBbOthers { at: Role::Target, slot: 0, key: "g2a_other".into(), value_key: "ORIGIN_SPEED".into(), dynamic: true, filter_source: None };
    assert!(b.run_list(&cx, &[op.clone()]));
    assert_eq!(b.rt_bb[&parent][0], Some(4.25));
    b.bb_set(source, 1, 7.5);
    assert!(b.run_list(&cx, &[op]));
    assert_eq!(b.rt_bb[&parent][0], Some(7.5));
}

#[test]
fn other_blackboard_absent_buff_fails_but_absent_pair_assigns_zero() {
    let (mut b, e) = crate::c21_tests::battle_with_enemy().unwrap();
    let parent = named_buff(&mut b, e, "g2a_parent", &["value"]);
    let cx = Ctx { buff: Some(parent), target: Some(e), source: Some(e), ..Default::default() };
    let op = Op::AssignBbOthers { at: Role::Target, slot: 0, key: "g2a_missing".into(), value_key: "absent".into(), dynamic: true, filter_source: None };
    assert!(!b.run_list(&cx, &[op.clone()]));
    assert_eq!(b.rt_bb[&parent][0], None);
    let source = named_buff(&mut b, e, "g2a_missing", &["other"]);
    assert!(b.run_list(&cx, &[op]));
    assert_eq!(b.rt_bb[&parent][0], Some(0.0));
    let mismatch = Op::AssignBbOthers { at: Role::Target, slot: 0, key: "g2a_missing".into(), value_key: "absent".into(), dynamic: true, filter_source: Some(Role::Source) };
    b.buffs.insts[source as usize].source = None;
    assert!(!b.run_list(&cx, &[mismatch]));
}

#[test]
fn raw_attribute_writer_binds_a_real_family_and_ignores_final_modifiers() {
    use crate::attributes::{Attr, FormulaItem};
    use crate::fp::Fp;
    let (mut b, e) = crate::c21_tests::battle_with_enemy().unwrap();
    let raw = b.world.attrs[e as usize].raw[Attr::MoveSpeed.idx()];
    let modifier = b.buffs.register(BuffSpec::simple("g2a_raw_final_probe", SourceKind::EnemyTalent, None,
        vec![(Attr::MoveSpeed, FormulaItem::Addition, Fp::ONE)]));
    b.add_buff(modifier, e, Some(e)).unwrap();
    assert_eq!(b.world.attrs[e as usize].raw[Attr::MoveSpeed.idx()], raw);
    assert_ne!(b.world.attrs[e as usize].get(Attr::MoveSpeed), raw);
    let data = crate::prefab::PrefabBuff { override_on_event_priority: Some(true), on_event_priority: Some(serde_json::json!(0)), key: "g2a_raw_writer_probe".into(), template: "enemy_cbrokt_t".into(), life_type: 2, ..Default::default() };
    let compiled = crate::component::bind_buff(&data, &|_| None, true, true).unwrap().unwrap();
    let graph = compiled.graph.as_ref().expect("raw writer has a production graph");
    assert_eq!(graph.rt_keys, ["origin_speed"]);
    assert!(graph.rt[0].init.is_none(), "EnsureKey creates a previously absent pair");
    assert!(matches!(graph.events[0].1[0], Op::BbAssignRawAttribute { attr: Attr::MoveSpeed, .. }));
    let spec = b.buffs.register(crate::systems::components::spec_of(&compiled, SourceKind::EnemyTalent, &mut b.programs));
    let p = b.add_buff(spec, e, Some(e)).unwrap();
    assert_eq!(b.rt_bb[&p][0], Some(raw.as_f32()));
    let missing = Ctx { buff: Some(p), ..Default::default() };
    assert!(!b.run_list(&missing, &[Op::BbAssignRawAttribute { at: Role::Target, attr: Attr::MoveSpeed, out: 0 }]));
    assert_eq!(b.rt_bb[&p][0], Some(raw.as_f32()), "invalid target leaves the pair unchanged");
}

#[test]
fn raw_attribute_writer_uses_native_key_spelling_and_refuses_unknown_attributes() {
    use serde_json::json;
    let compile = |fields: serde_json::Value| {
        crate::nodes::with_rt_keys(&["value"], || crate::nodes::compile("g2a_raw_writer",
            &json!({"eventToActions":{"ON_BUFF_START":[fields]}}), &|_| None, &|_| None))
    };
    let node = json!({"$type":"Torappu.Battle.Action.Nodes+AssignAttributeRawDataIntoBlackboard, Assembly-CSharp",
        "_blackBoardKey":"value","_targetType":"TARGET","_attributeType":"ATK"});
    assert!(compile(node.clone()).is_ok());
    let mut extra = node.clone(); extra["_unknownOption"] = json!(true);
    assert!(compile(extra).unwrap_err().contains("unsupported option _unknownOption"));
    let mut mass = node.clone(); mass["_attributeType"] = json!("MASS_LEVEL");
    assert!(matches!(compile(mass).unwrap().events[0].1[0],Op::BbAssignRawAttribute{attr:crate::attributes::Attr::MassLevel,..}));
    let unknown=json!({"$type":"Torappu.Battle.Action.Nodes+AssignAttributeRawDataIntoBlackboard, Assembly-CSharp","_blackBoardKey":"value","_targetType":"TARGET","_attributeType":"UNKNOWN_ATTRIBUTE"});
    assert!(compile(unknown).unwrap_err().contains("unsupported attribute unknown_attribute"));
    let mut wrong_case = node; wrong_case.as_object_mut().unwrap().remove("_blackBoardKey");
    wrong_case["_blackboardKey"] = json!("value");
    assert!(compile(wrong_case).unwrap_err().contains("unsupported option _blackboardKey"));
    let data = crate::prefab::PrefabBuff { key: "g2a_mass_writer".into(), template: "enemy_cnvfire[reduce]".into(), life_type: 2, ..Default::default() };
    // MASS_LEVEL is now hosted; this larger template still rejects its
    // separate compile-time read of a value written by its own live graph.
    assert!(crate::component::bind_buff(&data, &|_| None, true, true).unwrap_err().contains("blackboard sp written at run time, read at compile"));
}

#[test]
fn raw_attribute_writer_motion_rollback_preserves_the_previous_empty_program() {

    let data = crate::prefab::PrefabBuff { key: "g2a_raw_已删除的旧路径".into(), template: "enemy_cbrokt_t".into(), life_type: 2, ..Default::default() };
    }

#[test]
fn real_cbrokt_birth_writes_origin_speed_and_only_speed_increase_triggers_takeoff() {
    use crate::attributes::{Attr, FormulaItem};
    use crate::battle::{Battle, BattleOpts};
    use crate::fp::Fp;
    let d = crate::c10e_tests::data().expect("gamedata");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-2", "rogue_3");
    let mut b = Battle::new_with(d, &snap, NullSink, false, BattleOpts::default()).unwrap();
    let e = (0..36000).find_map(|_| {
        b.tick();
        b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].is_some_and(|t| b.level.enemies[t.template as usize].prefab.contains("cbrokt")))
    }).expect("Sami TakeOff enemy spawns");
    let p = b.buffs.by_owner[e as usize].iter().copied().find(|&p| b.buffs.spec_of(p).key == "enemy_cbrokt_t").expect("native passive writer buff");
    let graph = b.buffs.spec_of(p).graph.as_ref().expect("native writer graph");
    let slot = graph.rt_keys.iter().position(|k| k == "origin_speed").unwrap();
    assert_eq!(b.rt_bb[&p][slot], Some(0.8));
    assert_eq!(b.world.attrs[e as usize].raw[Attr::MoveSpeed.idx()], Fp::from_f32(0.8));
    for _ in 0..90 {
        b.tick();
        assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0, "equal raw/current speed does not take off");
    }
    let speed = b.buffs.register(BuffSpec::simple("g2a_real_speed_increase", SourceKind::EnemyTalent, None,
        vec![(Attr::MoveSpeed, FormulaItem::Multiplier, Fp::from_f32(0.5))]));
    b.add_buff(speed, e, Some(e)).unwrap();
    assert!(b.world.attrs[e as usize].get(Attr::MoveSpeed) > Fp::from_f32(0.8));
    let ticks_for = |duration: Fp, dt: Fp| ((duration.raw().max(0) + dt.raw() - 1) / dt.raw()) as usize;
    let skill = b.comp_enemy_skill(e, "TakeOff").expect("native mode's SelfSelector skill is enabled");
    // Route 19 first walks one cell, then waits five seconds. The native
    // getter forbids fly_count growth while that wait is hanging.
    let mover = b.world.mover[e as usize].unwrap();
    assert!(b.world.motion[e as usize].is_hanging);
    let wait_left = mover.wait_until.expect("authored route wait") - b.play_time;
    for _ in 0..ticks_for(wait_left, b.dt) + 2 {
        if b.enemy_is_moving_by_self(e) { break; }
        assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
        b.tick();
    }
    assert!(b.enemy_is_moving_by_self(e), "authored wait ends before the movement-only trigger window: {:?}", b.world.mover[e as usize]);
    let counter = b.buffs.by_owner[e as usize].iter().copied().find(|&p| b.buffs.spec_of(p).key == "enemy_cbrokt_s").unwrap();
    let interval = b.buffs.spec_of(counter).graph.as_ref().unwrap().trigger.unwrap().1;
    let template = b.world.enemy[e as usize].unwrap().template as usize;
    let prefab = crate::prefab::get().enemy(&b.level.enemies[template].prefab).unwrap();
    let counter_data = prefab.talents.values().flatten().flat_map(|a| &a.buffs).find(|d| d.key == "enemy_cbrokt_s").unwrap();
    let param = |key: &str| counter_data.bb.iter().find(|v| v.0 == key).unwrap().1;
    let count = (param("max_fly_count") / param("fly_add")).ceil() as i64;
    // One extra authored interval allows the next periodic pulse; two
    // frames cover the buff/ability phase boundary without changing timing.
    for _ in 0..ticks_for(interval.mul(Fp::from_int(count + 1)), b.dt) + 2 {
        if b.world.esm[e as usize].skill == Some(skill as u16) { break; }
        b.tick();
    }
    let casting = b.world.esm[e as usize];
    assert_eq!(casting.skill, Some(skill as u16), "native movement counter starts TakeOff: {casting:?}");
    assert_eq!(casting.state, crate::enemy_sm::ATTACK);
    assert_eq!(casting.casting, crate::enemy_sm::ATTACK);
    assert_eq!(casting.first_slot, crate::enemy_sm::SKILL_SLOT);
    assert!(casting.skill_hit && casting.cast_left > Fp::ZERO);
    assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0, "ON_CAST_START adds only the effect; mode changes on ON_SPELL_END");
    let t = b.comp_tpl(e).unwrap();
    let crate::component::CKind::SkillCast { timing, cooldown, .. } = &b.comp_ability(t, skill).kind else { panic!("native TakeOff cast") };
    let period = cooldown.unwrap_or(b.world.attack[e as usize].unwrap().timer.period);
    assert!(casting.cast_left <= timing.times(period).0, "remaining cast follows the original Takeoff clip timing");
    let took_off = (0..ticks_for(casting.cast_left, b.dt) + 2).any(|_| { b.tick(); b.world.comp[e as usize].as_ref().unwrap().mode == 1 });
    assert!(took_off, "ON_SPELL_END switches mode after the actual remaining cast; before={casting:?}; after={:?}", b.world.esm[e as usize]);
    assert_eq!(b.rt_bb[&p][slot], Some(0.8), "birth snapshot remains raw while current speed changes");
}
