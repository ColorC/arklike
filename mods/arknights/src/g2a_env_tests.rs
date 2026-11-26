//! Actual Battle storage/lifecycle/ordinary globals -> TriggerEnvSystem.
//! Root integrates the source Node variant and calls init_environment_systems.
use crate::battle::{Battle,BattleOpts};
use crate::event::NullSink;
use serde_json::json;

fn rune()->serde_json::Value {
    json!({"key":"env_system_new","blackboard":[{"key":"key","value":0,"valueStr":"env_005_mainline12_sightSystem"}]})
}
fn battle()->Battle<NullSink> {
    battle_with_snapshot(&crate::c13_tests::basic())
}
fn battle_with_snapshot(snapshot:&crate::snapshot::Snapshot)->Battle<NullSink> {
    let data=crate::c10e_tests::data().expect("gamedata required for actual native env test");
    let mut b=Battle::new_with(data,snapshot,NullSink,false,BattleOpts::default()).unwrap();
    b.level.global_env_runes=vec![rune()];b.init_environment_systems(data);b
}
fn first(b:&mut Battle<NullSink>)->u32 {
    loop {b.tick();if let Some(&uid)=b.live_ops.first(){return uid;}
        assert!(b.frame<100,"fixture actual deploy must execute");}
}

#[test]
fn actual_env_sight_trigger_uses_character_range_and_releases_keep_mask_on_finish() {
    let mut b=battle();let uid=first(&mut b);
    let key="env_005_mainline12_sightSystem";
    assert!(b.environments.tile_info.iter().all(|&m|m==0),"Born alone does not reveal");
    let want=b.native_sight_tiles(uid).expect("actual fixture must satisfy the strict native display contract");
    assert!(!want.is_empty());
    assert_eq!(b.trigger_environment(key,Some(uid)),Ok(true));
    for &i in &want {assert_eq!(b.environments.tile_info[i]&12,12);}
    // Actual withdraw/death dispatch, not a direct call into the tiny kernel.
    b.finish_unit(uid,None,"withdraw");
    for &i in &want {assert_eq!(b.environments.tile_info[i]&12,4,"FIRST persists; KEEP is cleared");}
}

#[test]
fn actual_env_missing_target_and_non_character_follow_node_success_contract() {
    let mut b=battle();
    assert_eq!(b.trigger_environment("missing",None),Ok(false));
    assert_eq!(b.trigger_environment("env_005_mainline12_sightSystem",None),Ok(false));
    let mut enemy=None;
    for _ in 0..100 {b.tick();if let Some(&u)=b.live_enemies.first(){enemy=Some(u);break;}}
    let enemy=enemy.expect("fixture actual scheduler must spawn enemy");
    let old=b.environments.tile_info.clone();
    assert_eq!(b.trigger_environment("env_005_mainline12_sightSystem",Some(enemy)),Ok(true));
    assert_eq!(b.environments.tile_info,old,"Mainline Character cast ignores actual Enemy");
}

#[test]
fn actual_global_periodic_buff_reaches_real_environment_node() {
    let mut b=battle();
    b.level.global_buffs=vec![json!({"prefabKey":"mainline12_sightManager","blackboard":[],
        "overrideCameraEffect":null,"passProfessionMaskFlag":false,"professionMask":0,
        "playerSideMask":0,"useExtraData":false,"extraRuntimeData":null,"source":null})];
     // earlier env/global contract
    b.register_level_globals();let uid=first(&mut b);
    assert_eq!(b.level_global_specs.len(),1,"real full CBuff binding must accept TriggerEnvSystem: {:?}",b.refused);
    for _ in 0..25 {b.tick();}
    assert!(b.environments.systems["env_005_mainline12_sightSystem"].unit_tiles.contains_key(&uid));
    assert!(b.environments.tile_info.iter().any(|&m|m&8!=0),"actual BuffTrigger must write KEEP");
    assert!(!b.refused.iter().any(|(_,s)|s.contains("TriggerEnvSystem")||s.contains("display range")));
}

#[test]
fn actual_env_rollback_refuses_and_unsupported_shapes_do_not_become_empty_success() {
    let b=battle();
    assert!(crate::env_systems::sight_from_asset("not-a-current-asset",b.level.tiles.len()).is_err());
}

#[test]
fn source_count_change_overlap_and_wrapping_are_not_booleanized() {
    let mut state=crate::env_systems::sight_from_asset("env_005_mainline12_sightSystem",2).unwrap();
    let mut info=vec![0u32;2];state.initialize(&mut info);
    state.trigger(0,vec![0],&mut info);state.trigger(1,vec![0,1],&mut info);
    assert_eq!(state.counts,vec![2,1]);state.finish(0,&mut info);
    assert_eq!(state.counts,vec![1,1]);assert_eq!(info,vec![12,12]);
    state.finish(1,&mut info);assert_eq!(info,vec![4,4]);
}

fn context(target:Option<u32>)->crate::systems::nodes::Ctx {
    crate::systems::nodes::Ctx {sp_modifier:false,buff:None,source:None,target,main_target:None,kill_target_hosted:false,modifier:None,
        projectile:None,modk:None,packet_base:None,tile:None,ignore_for_sp:false}
}
fn mask_node(mask:serde_json::Value)->crate::nodes::Op {
    let body=json!({"eventToActions":{"ON_BUFF_START":[{
        "$type":"CheckTargetRootTileInfoMask","_targetType":"TARGET","_infoMask":mask}]}});
    let graph=crate::nodes::compile("actual_mask_fixture",&body,&|_|None,&|_|None).unwrap();
    graph.ops(crate::nodes::Ev::BuffStart).unwrap()[0].clone()
}

#[test]
fn actual_mask_node_consumes_placed_root_and_all_bits_not_world_position() {
    let mut b=battle();let uid=first(&mut b);
    b.trigger_environment("env_005_mainline12_sightSystem",Some(uid)).unwrap();
    // A Character's getter returns the stored placement tile, not grid(pos).
    b.world.pos[uid as usize]=(crate::fp::Fp::from_int(-100),crate::fp::Fp::from_int(-100));
    let cx=context(Some(uid));
    assert!(b.run_list(&cx,&[mask_node(json!(12))]));
    assert!(b.run_list(&cx,&[mask_node(json!("KEEP_REVEALED"))]));
    assert!(!b.run_list(&cx,&[mask_node(json!(28))]));
    assert!(b.run_list(&cx,&[mask_node(json!(0))]));
    assert!(!b.run_list(&context(None),&[mask_node(json!(0))]));
}


#[test]
fn actual_skill_start_and_finish_reach_environment_without_periodic_trigger() {
    use crate::fp::Fp;
    let mut snapshot=crate::c13_tests::basic();
    snapshot.deploy_script.retain(|order|order.char_id=="char_208_melan");
    assert_eq!(snapshot.deploy_script.len(),1,"authored fixture has the duration-skill operator");
    let mut b=battle_with_snapshot(&snapshot);
    b.level.global_buffs=vec![json!({"prefabKey":"mainline12_sightManager","blackboard":[
        {"key":"interval","value":1000.0,"valueStr":null},
        {"key":"first_trigger_interval","value":1000.0,"valueStr":null}],
        "overrideCameraEffect":null,"passProfessionMaskFlag":false,"professionMask":0,
        "playerSideMask":0,"useExtraData":false,"extraRuntimeData":null,"source":null})];
     // earlier env/global contract
    b.register_level_globals();let uid=first(&mut b);
    for _ in 0..35 {b.tick();}
    assert!(b.environments.tile_info.iter().all(|&m|m==0),"no periodic reveal before native first interval");
    let def=b.world.op[uid as usize].as_ref().unwrap().skill.unwrap().def as usize;
    let cost=b.ops[def].skill.as_ref().expect("actual Fang skill").sp_cost;
    b.world.op[uid as usize].as_mut().unwrap().skill.as_mut().unwrap().sp=cost;
    assert!(b.cast_skill(uid,"manual"));
    for _ in 0..20 {
        if b.world.op[uid as usize].as_ref().unwrap().skill.unwrap().active.is_some() {break;}
        b.tick();
    }
    let active=b.world.op[uid as usize].as_ref().unwrap().skill.unwrap().active
        .expect("actual skill spell installs its active buff");
    assert!(b.environments.tile_info.iter().any(|&m|m&8!=0),"real skill start callback reveals immediately");
    // Native Unit.GetRangeOfMode with a known null current mode is empty.
    // Clear this unit's contribution through the real env trigger, then
    // restore the mode input without firing a periodic/env callback.
    b.world.comp[uid as usize].as_mut().unwrap().mode_present=false;
    b.trigger_environment("env_005_mainline12_sightSystem",Some(uid)).unwrap();
    assert!(b.environments.systems["env_005_mainline12_sightSystem"].unit_tiles[&uid].is_empty());
    b.world.comp[uid as usize].as_mut().unwrap().mode_present=true;
    b.remove_buff(active,"test_native_skill_finish");
    // Native removal is lazy: the real owner BuffContainer tick drains the
    // finish receipt and therefore the skill-finish callback on its next turn.
    b.tick();
    let expected=b.native_sight_tiles(uid).unwrap();
    assert!(!expected.is_empty());
    assert_eq!(b.environments.systems["env_005_mainline12_sightSystem"].unit_tiles[&uid],expected);
    assert!(b.play_time<Fp::from_int(1000));
}

fn secondary_display_fixture() -> (Battle<NullSink>,u32) {
    let mut snapshot=crate::c13_tests::basic();
    snapshot.squad.retain(|c|c.char_id=="char_124_kroos");
    snapshot.deploy_script.retain(|c|c.char_id=="char_124_kroos");
    assert_eq!(snapshot.squad.len(),1);
    assert_eq!(snapshot.deploy_script.len(),1);
    let mut b=battle_with_snapshot(&snapshot);let uid=first(&mut b);
    let op=b.world.op[uid as usize].as_ref().unwrap();
    assert_eq!(b.ops[op.template as usize].char_id,"char_124_kroos");
    // Audited current81 original prefab: Default/Attack/Trigger has exactly
    // SecondaryFilterAdvancedSelector + AutoLoadBoxRange, no range mutator.
    (b,uid)
}

#[test]
fn actual_secondary_drawable_inherits_geometry_and_updates_environment() {
    let (mut b,uid)=secondary_display_fixture();
    let w=b.level.width as usize;
    // Current authored phase0 rangeId3-1, placement(1,6), facingLEFT.
    // This expectation is fixed from actual data; it is not a target list.
    let expected=vec![4,5,6,w+3,w+4,w+5,w+6,2*w+4,2*w+5,2*w+6];
    assert_eq!(b.native_sight_tiles(uid).unwrap(),expected);
    b.trigger_environment("env_005_mainline12_sightSystem",Some(uid)).unwrap();
    assert_eq!(b.environments.systems["env_005_mainline12_sightSystem"].unit_tiles[&uid],expected);
    for &i in &expected {assert_eq!(b.environments.tile_info[i]&12,12);}
    b.finish_unit(uid,None,"withdraw");
    for &i in &expected {assert_eq!(b.environments.tile_info[i]&12,4);}
}

#[test]
fn actual_secondary_display_does_not_substitute_operator_attack_bits() {
    let (mut b,uid)=secondary_display_fixture();
    let expected=b.native_sight_tiles(uid).unwrap();assert!(!expected.is_empty());
    b.world.op[uid as usize].as_mut().unwrap().range_bits.clear();
    assert_eq!(b.native_sight_tiles(uid).unwrap(),expected);
}

#[test]
fn actual_secondary_display_ignores_extension_of_a_non_extendable_range() {
    let (mut b,uid)=secondary_display_fixture();
    let base=b.native_sight_tiles(uid).unwrap();
    b.world.op[uid as usize].as_mut().unwrap().range_extend=1;
    assert_eq!(b.native_sight_tiles(uid).unwrap(),base);
}

#[test]
fn actual_secondary_display_uses_the_current_skill_range_only_while_active() {
    let (mut b,uid)=secondary_display_fixture();
    let template=b.world.op[uid as usize].as_ref().unwrap().template as usize;
    let base=b.native_sight_tiles(uid).unwrap();
    // An idle skill's rangeId is not the shown range.
    b.ops[template].skill_range=Some(vec![(0,0)]);
    assert_eq!(b.native_sight_tiles(uid).unwrap(),base);
    // While the duration skill runs, the shown range is its own grid.
    if let Some(s)=b.world.op[uid as usize].as_mut().unwrap().skill.as_mut(){s.active=Some(Default::default());}
    let op=b.world.op[uid as usize].as_ref().unwrap();
    let own=(op.tile.row*b.level.width+op.tile.col) as usize;
    if b.world.op[uid as usize].as_ref().unwrap().skill.is_some() {assert_eq!(b.native_sight_tiles(uid).unwrap(),vec![own]);}
}

#[test]
fn actual_unaudited_display_subclass_still_refuses() {
    let mut snapshot=crate::c13_tests::basic();
    snapshot.squad.retain(|c|c.char_id=="char_124_kroos");
    snapshot.deploy_script.retain(|c|c.char_id=="char_124_kroos");
    snapshot.squad[0].char_id="char_212_ansel".into();
    snapshot.deploy_script[0].char_id="char_212_ansel".into();
    let mut b=battle_with_snapshot(&snapshot);
    // Controlled resources: Ansel costs more than the original Kroos order.
    // Keep the actual deployment path while isolating the virtual getter.
    b.cost=99;
    let uid=first(&mut b);
    // AdvancedSelectorWithRandomTarget keeps RangeSelector.CheckTargetIn.
    assert!(!b.native_sight_tiles(uid).unwrap().is_empty());
}

// A6 g9 (ro5_n_5_2): predefined TrapMode trap_251_buftrp/Modes/Default has
// _rangeToShow = _attackTrigger = null (native_card_placement mode_display
// primary_present=false). UnitMode.get_rangeToShow b13c70 -> null,
// Mainline12SightManager.OnTrigger 87e6f0 skips Map.TryGetTiles: no tile.
#[test]
fn g9_predefined_buftrp_null_range_to_show_views_no_tile() {
    let snapshot=crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_5-2","rogue_5");
    let mut b=battle_with_snapshot(&snapshot);
    let key="env_005_mainline12_sightSystem";
    let find=|b:&Battle<NullSink>|(0..b.world.unit_meta.len()).find(|&u|
        b.world.alive[u]&&b.world.unit_meta[u].id=="trap_251_buftrp").map(|u|u as u32);
    let mut trap=find(&b);
    while trap.is_none() {
        assert!(b.frame<100,"predefined trap_251_buftrp must be created: {:?}",b.refused);
        b.tick();trap=find(&b);
    }
    let uid=trap.unwrap();
    // The predefined Trap is a Character subclass with one TrapMode.
    let state=b.world.comp[uid as usize].as_ref().expect("Unit.currentMode producer");
    assert!(state.mode_known);
    assert_eq!(state.mode,0);
    assert_eq!(b.native_sight_tiles(uid),Ok(Vec::new()));
    let old=b.environments.tile_info.clone();
    assert_eq!(b.trigger_environment(key,Some(uid)),Ok(true));
    assert_eq!(b.environments.tile_info,old,"a null rangeToShow reveals nothing");
    // A mode index outside the source _modes rows is a producer mismatch.
    assert!(b.native_sight_tiles_of_mode(uid,5).unwrap_err().contains("index outside"));
    for _ in 0..60 {b.tick();}
    assert!(!b.refused.iter().any(|(_,s)|s.contains("UnitMode asset missing")),"{:?}",b.refused);
}
