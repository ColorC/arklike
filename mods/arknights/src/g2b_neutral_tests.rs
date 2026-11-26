//! The real current81 Enemy prefab side leaf through ordinary Scheduler.
//! Apopsis/tile-binding refusals remain; this is a registry sub-contract.
use crate::battle::{ Battle, BattleOpts};
use crate::component::{CRange, TargetFilter};
use crate::event::{NullSink, Side};
use crate::fp::Fp;
use crate::selector_runtime::SelectorSpec;
use crate::selector_source::TagBuffFilter;
use crate::world::Uid;

fn battle(_unused_config: u32) -> (Battle<NullSink>, Uid) {
    let data = crate::c10e_tests::data().expect("Neutral source fixture needs gamedata");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO4/level_rogue4_1-1", "rogue_4");
    let mut b = Battle::new_with(data, &snap, NullSink, false, BattleOpts {
          ..Default::default()
    }).unwrap();
    let template = b.level.enemies.iter().position(|e| e.key == "enemy_2088_skzdwz")
        .expect("unchanged real RO4 enemyDbRef");
    assert_eq!(b.level.enemies[template].prefab, "enemy_2088_skzdwz");
    let route = b.plans.iter().position(Option::is_some).expect("real compiled level route");
    let uid = b.world.len() as Uid;
    b.spawn_enemy(template, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
    assert_eq!(b.world.len(), uid as usize + 1, "{:?}", b.refused);
    (b, uid)
}

fn probe(b: &mut Battle<NullSink>, side: Side, attrs_from: Uid) -> Uid {
    let u = b.world.spawn(side, 0, b.world.pos[attrs_from as usize], b.world.attrs[attrs_from as usize]);
    b.buffs.ensure_owner(u);
    u
}

fn selector(relative: i64) -> SelectorSpec {
    SelectorSpec {
        fixed_grid:None, class: "AdvancedSelector".into(), range: CRange::Global, range_path: "registry_test".into(),
        self_only: false, host_only: false, tile_only: false,
        side: relative, motion: 3, category: 1, ignore_target_free: true,force_ignore_camouflage:false,target_free_exempt:0,
        ignore_ally_target_free: true, ignore_heal_free: true, ignore_motion: false,
        exclude_owner: false, filter: TagBuffFilter::default(), post: 0, max: 128, secondary: None, height: None, block_cnt_limit: None, post_class: None,
    }
}

#[test]
fn ordinary_scheduler_registers_actual_enemy2088_as_neutral_and_recycles_it() {
    let (mut b, uid) = battle(0);
    let u = uid as usize;
    assert_eq!(b.world.side[u], Side::Neutral);
    assert_eq!(b.world.side[u].mask(), 4);
    assert_eq!(b.world.uref(uid).side.name(), "neutral");
    assert_eq!(b.world.unit_meta[u].native_kind, "Enemy");
    assert_eq!(b.world.unit_meta[u].player_side, 0);
    assert!(b.world.enemy[u].is_some() && b.world.op[u].is_none());
    assert!(b.world.neutral_units.contains(&uid));
    assert!(b.world.registered_units.contains(&uid));
    assert!(b.live_enemies.contains(&uid), "class Enemy stays in Scheduler's live class set");
    let wave = b.sched.wave_live;
    let killed = b.killed;
    b.finish_unit_code(uid, None, "instant_kill", crate::world::finish::HP_ZERO_WITH_NO_SOURCE);
    assert!(!b.world.alive[u]);
    assert_eq!(b.world.finish_reason[u], crate::world::finish::HP_ZERO_WITH_NO_SOURCE);
    // Entity.Finish removes scheduler obligations immediately. The original
    // pool coroutine retains UnitManager registration for delayToRecycle=1s.
    assert!(b.world.neutral_units.contains(&uid));
    assert!(b.world.registered_units.contains(&uid));
    assert!(!b.live_enemies.contains(&uid));
    assert_eq!(b.sched.wave_live, wave - 1);
    assert_eq!(b.killed, killed + 1);
    assert_eq!(b.unit_is_valid(uid), Ok(true));
    let wait=b.world.bobjects[u].recycle_wait.expect("native delayed recycle");
    assert_eq!(wait.remaining_frames,30);
    for _ in 0..wait.remaining_frames {b.native_bobject_recycle_tick(uid,wait.coroutine).unwrap();}
    assert!(!b.world.neutral_units.contains(&uid));
    assert!(!b.world.registered_units.contains(&uid));
    assert_eq!(b.unit_is_valid(uid), Ok(false));
}

// TEXT Scheduler._CheckFinalNotFinish "终局名单": side changes and wave
// release never replace the independent managedByScheduler final flag.
#[test]
fn final_membership_is_independent_of_neutral_side_and_wave_release() {
    let (mut b,uid)=battle(0);
    assert!(b.enemy_blocks_finish(uid),"managed neutral wave entry still has wave obligations");
    b.set_summoned_enemy_managed(uid,true,true);
    assert!(b.sched.unmanaged.contains(&uid));
    assert!(b.enemy_blocks_finish(uid),"dontBlockWave leaves the final obligation intact");
    for side in [Side::Enemy,Side::Ally,Side::Neutral] {
        b.world.switch_side(uid,side).unwrap();
        assert!(b.enemy_blocks_finish(uid));
        b.set_summoned_enemy_managed(uid,false,true);
        assert!(!b.enemy_blocks_finish(uid),"a real unmanaged summon stays excluded on every side");
        b.set_summoned_enemy_managed(uid,true,true);
    }
    b.world.enemy_marked_killed[uid as usize]=true;assert!(!b.enemy_blocks_finish(uid));
}

#[test]
fn actual_neutral_enemy_uses_asymmetric_native_relative_side_masks() {
    let (mut b, neutral) = battle(0);
    let ally = probe(&mut b, Side::Ally, neutral);
    let enemy = probe(&mut b, Side::Enemy, neutral);
    let opposite = selector(2);
    assert!(!b.find_selector_targets(ally, ally, &opposite, &[]).unwrap().contains(&neutral));
    assert!(b.find_selector_targets(enemy, enemy, &opposite, &[]).unwrap().contains(&neutral));
    let from_neutral = b.find_selector_targets(neutral, neutral, &opposite, &[]).unwrap();
    assert!(from_neutral.contains(&enemy));
    assert!(!from_neutral.contains(&ally) && !from_neutral.contains(&neutral));
    let same = selector(1);
    assert!(b.find_selector_targets(neutral, neutral, &same, &[]).unwrap().contains(&neutral));
    let filter = TargetFilter { same_side: false, side_any: false, motion: 3, category: 1, tf: false, atf: false , selective: None };
    assert!(!b.passes(ally, neutral, filter));
    assert!(b.passes(enemy, neutral, filter));
    assert!(b.passes(neutral, enemy, filter));
    assert!(!b.passes(neutral, ally, filter));
    // ConvertSideType's default case reads SideTypes.ALL=7; it is not an
    // empty selector. Relative ALL(3) differs for an ally source (mask3).
    assert!(b.find_selector_targets(ally, ally, &selector(0), &[]).unwrap().contains(&neutral));
    assert!(!b.find_selector_targets(ally, ally, &selector(3), &[]).unwrap().contains(&neutral));
}

#[test]
fn neutral_and_all_unit_buckets_swap_remove_independently() {
    let (mut b, first) = battle(0);
    let middle = probe(&mut b, Side::Neutral, first);
    let other_side = probe(&mut b, Side::Ally, first);
    let last = probe(&mut b, Side::Neutral, first);
    assert_eq!(&b.world.neutral_units[b.world.neutral_units.len()-3..], &[first, middle, last]);
    let neutral_index = b.world.neutral_units.iter().position(|&u| u == first).unwrap();
    let all_index = b.world.registered_units.iter().position(|&u| u == first).unwrap();
    b.world.unregister_unit(first);
    assert_eq!(b.world.neutral_units[neutral_index], last);
    assert!(!b.world.neutral_units.contains(&first));
    assert_eq!(b.world.registered_units[all_index], last,
        "allUnits fills its own hole with its last member");
    b.world.unregister_unit(middle);
    assert!(!b.world.neutral_units.contains(&middle));
    assert!(b.world.neutral_units.contains(&last));
    assert!(b.world.registered_units.contains(&other_side));
}

#[test]
fn side_input_claims_only_the_exact_certified_asset_leaf() {
    assert_eq!(crate::enemy_side::native_enemy_side("enemy_2088_skzdwz").unwrap(), Some(Side::Neutral));
    // Review round 1: the bindings leaf (data/enemy_unit_fields.json) covers
    // every bindings Enemy prefab; a getter override or an unknown prefab
    // stays None (side-2 adapter, refused at spawn).
    assert_eq!(crate::enemy_side::native_enemy_side("enemy_1007_slime").unwrap(), Some(Side::Enemy));
    assert_eq!(crate::enemy_side::native_enemy_side("enemy_3003_alymot").unwrap(), Some(Side::Neutral));
    assert_eq!(crate::enemy_side::native_enemy_side("enemy_1236_bouncy").unwrap(), Some(Side::Ally));
    assert_eq!(crate::enemy_side::native_enemy_side("enemy_no_such_prefab").unwrap(), None);
    assert_eq!(crate::enemy_side::native_block_volume("enemy_1330_cbrush"), Some(3));
    assert_eq!(crate::enemy_side::native_block_volume("enemy_1309_mhboar_2"), Some(2));
    assert_eq!(crate::enemy_side::native_block_volume("enemy_1007_slime"), Some(1));
    assert_eq!(Side::Ally.target_mask(2), 2);
    assert_eq!(Side::Enemy.target_mask(2), 5);
    assert_eq!(Side::Neutral.target_mask(2), 2);
    assert_eq!(Side::Ally.target_mask(3), 3);
    assert_eq!(Side::Enemy.target_mask(3), 7);
    assert_eq!(Side::Neutral.target_mask(3), 6);
}

#[test]
fn certain_side_buff_uses_its_own_swap_order_and_includes_non_enemy_types() {
    let (mut b, neutral) = battle(0);
    let mut expected_side=b.world.side_units(Side::Enemy).to_vec();
    let mut expected_registered:Vec<_>=b.world.registered_units.iter().copied()
        .filter(|&u|b.world.side[u as usize]==Side::Enemy).collect();
    let first = probe(&mut b, Side::Enemy, neutral);
    probe(&mut b, Side::Ally, neutral);
    let second = probe(&mut b, Side::Enemy, neutral);
    probe(&mut b, Side::Ally, neutral);
    let last = probe(&mut b, Side::Enemy, neutral);
    probe(&mut b, Side::Ally, neutral);
    b.world.unregister_unit(first);
    expected_side.extend([last,second]);
    expected_registered.extend([second,last]);
    assert_eq!(b.world.side_units(Side::Enemy), expected_side);
    let filtered: Vec<_> = b.world.registered_units.iter().copied()
        .filter(|&u| b.world.side[u as usize] == Side::Enemy).collect();
    assert_eq!(filtered, expected_registered, "allUnits has a different removal order");
    let parent_spec = b.buffs.register(crate::buff::BuffSpec::simple("registry_parent",crate::buff::SourceKind::EnemyTalent,None,vec![]));
    let parent = b.add_buff(parent_spec, neutral, Some(neutral)).unwrap();
    let child = crate::component::bind_buff(&crate::prefab::PrefabBuff {
        override_on_event_priority:Some(true),on_event_priority:Some(serde_json::json!(0)),
        key:"registry_side_marker".into(),life_type:2,max_stack:1,max_valid_stack:-1,..Default::default()
    }, &|_|None, true, true).unwrap().unwrap();
    let begin = b.buffs.insts.len();
    let child=crate::nodes::ChildBuff(std::sync::Arc::new(child));
    assert!(b.run_list(&crate::systems::nodes::Ctx {buff:Some(parent),..Default::default()},
        &[crate::nodes::Op::CreateBuffSide {buffs:[Ok(child.clone()),Ok(child)],enemy:true,no_source:false,derived:false,finish_if_parent_done:false}]));
    let owners:Vec<_> = b.buffs.insts[begin..].iter().map(|i|i.owner).collect();
    assert_eq!(owners, expected_side, "real action traverses sideEnemy, not CLR Enemy/live_enemies");
    assert!(!owners.contains(&neutral));
}

fn install_typed_global_probe(b: &mut Battle<NullSink>) -> (crate::buff::SpecId,crate::buff::SpecId) {
    let character = b.buffs.register(crate::buff::BuffSpec::simple("registry_character",crate::buff::SourceKind::LevelGlobal,None,vec![]));
    let enemy = b.buffs.register(crate::buff::BuffSpec::simple("registry_enemy",crate::buff::SourceKind::LevelGlobal,None,vec![]));
    // Dispatcher fixture: source method parameters mask7/motion7/category7;
    // it does not assert that any current global prefab authors this mask.
    b.level_global_specs.push(crate::level_globals::LevelGlobalSpec { native:None,members:Default::default(),rune_source:None,removed:Default::default(),
        key:"typed_registry_probe".into(),
        target:crate::level_globals::GlobalTarget {side_mask:7,motion_mask:7,category_mask:7,player_side_mask:0,advanced:None},
        specs_by_side:std::array::from_fn(|_|[Ok(vec![character]),Ok(vec![enemy])]),
        set_owner_as_source:false,
    });
    (character,enemy)
}

#[test]
fn global_dispatch_uses_actual_enemy_class_and_refuses_unknown_neutral_host() {
    let (mut b, neutral) = battle(0);
    let (character,enemy) = install_typed_global_probe(&mut b);
    let begin = b.buffs.insts.len();
    b.level_globals_on_unit_created(neutral);
    assert!(b.buffs.insts[begin..].iter().any(|i|i.owner==neutral&&i.spec==enemy));
    assert!(!b.buffs.insts[begin..].iter().any(|i|i.spec==character));
    b.level_global_specs.last_mut().unwrap().specs_by_side[2][1]=Err("unsupported native owner binding fixture".into());
    b.level_globals_on_unit_created(neutral);
    assert!(b.refused.iter().any(|(_,reason)|reason.contains("typed_registry_probe")&&reason.contains("unsupported native owner binding fixture")));
    let unknown = probe(&mut b, Side::Neutral, neutral);
    b.world.unit_meta[unknown as usize].id="unknown_neutral_host".into();
    let begin = b.buffs.insts.len();
    b.level_globals_on_unit_created(unknown);
    assert_eq!(b.buffs.insts.len(),begin);
    assert!(b.refused.iter().any(|(_,reason)|reason.contains("unknown_neutral_host")&&reason.contains("CLR owner Host")));
}

#[test]
fn global_dispatch_keeps_real_enemy_side_character_in_character_binding() {
    let data=crate::c10e_tests::data().expect("real predefined Character fixture");
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_ev-5","rogue_3");
    for legacy_g2b in [0] {
    let mut b=Battle::new_with(data,&snap,NullSink,false,BattleOpts {..Default::default()}).unwrap();
    let uid=(0..b.world.len() as Uid).find(|&u|b.world.unit_meta[u as usize].id=="trap_092_vgctrl").expect("actual vgctrl");
    assert_eq!(b.world.side[uid as usize],Side::Enemy);
    assert!(b.world.op[uid as usize].is_some()&&b.world.enemy[uid as usize].is_none());
    let (character,enemy)=install_typed_global_probe(&mut b);
    let begin=b.buffs.insts.len();
    b.level_globals_on_unit_created(uid);
    let expected={character};
    assert!(b.buffs.insts[begin..].iter().any(|i|i.owner==uid&&i.spec==expected));

    }
}

#[test]
fn side_child_results_choose_actual_enemy_side_character_and_propagate_error() {
    let data=crate::c10e_tests::data().expect("real predefined Character fixture");
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_ev-5","rogue_3");
    let mut b=Battle::new_with(data,&snap,NullSink,false,BattleOpts::default()).unwrap();
    let uid=(0..b.world.len() as Uid).find(|&u|b.world.unit_meta[u as usize].id=="trap_092_vgctrl").unwrap();
    let parent_spec=b.buffs.register(crate::buff::BuffSpec::simple("typed_side_parent",crate::buff::SourceKind::LevelGlobal,None,vec![]));
    let parent=b.add_buff(parent_spec,uid,Some(uid)).unwrap();
    let child=crate::component::bind_buff(&crate::prefab::PrefabBuff {
        key:"typed_side_character".into(),life_type:2,max_stack:1,max_valid_stack:-1,
        override_on_event_priority:Some(true),on_event_priority:Some(serde_json::json!(0)),..Default::default()
    },&|_|None,false,true).unwrap().unwrap();
    let child=crate::nodes::ChildBuff(std::sync::Arc::new(child));
    let cx=crate::systems::nodes::Ctx{buff:Some(parent),..Default::default()};
    assert!(b.run_list(&cx,&[crate::nodes::Op::CreateBuffSide {buffs:[Ok(child.clone()),Err("Enemy binding fixture must not be used for a Character".into())],enemy:true,no_source:false,derived:false,finish_if_parent_done:false}]));
    assert!(b.buffs.by_owner[uid as usize].iter().any(|&i|b.buffs.specs[b.buffs.insts[i as usize].spec as usize].key=="typed_side_character"));
    assert!(!b.run_list(&cx,&[crate::nodes::Op::CreateBuffSide {buffs:[Err("actual Character binding refused".into()),Ok(child)],enemy:true,no_source:false,derived:false,finish_if_parent_done:false}]));
    assert!(b.refused.iter().any(|(_,reason)|reason.contains("trap_092_vgctrl")&&reason.contains("actual Character binding refused")));
}

#[test]
fn normal_enemy_range_query_selects_a_possible_neutral_body() {
    let (mut b,neutral)=battle(0);
    let t=b.level.enemies.iter().position(|e|e.key!="enemy_2088_skzdwz"
        && !crate::prefab::get().enemy_ignore_target_free.contains_key(&e.prefab)).expect("ordinary real stage enemy with default target-free checks");
    let route=b.plans.iter().position(Option::is_some).unwrap();
    let enemy=b.world.len() as Uid;
    b.spawn_enemy(t,route,Fp::ZERO,Fp::ZERO,(0,0,0));
    assert!(b.world.enemy[enemy as usize].is_some());
    b.world.pos[enemy as usize]=b.world.pos[neutral as usize];
    assert_eq!(b.world.unit_meta[neutral as usize].category,1);
    // Original2088 passive carries native flags2/5; predicate state is
    // controlled here because its still-refused parent graph is outside
    // this registry block. Native free filtering can prove it ineligible.
    b.world.abnormal[neutral as usize]=crate::buff::ABN_TARGET_FREE_SET;
    let epoch=b.node_refusal_epoch;
    b.enemy_range_target(enemy);
    assert_eq!(b.node_refusal_epoch,epoch);
    b.world.abnormal[neutral as usize]=0;
    assert_eq!(b.enemy_range_target(enemy).0,Some(neutral));
    assert_eq!(b.node_refusal_epoch,epoch);
}

#[test]
fn normal_enemy_range_query_skips_a_real_nonoverlapping_neutral_circle() {
    let (mut b,neutral)=battle(0);
    let t=b.level.enemies.iter().position(|e|e.key!="enemy_2088_skzdwz"
        && !crate::prefab::get().enemy_ignore_target_free.contains_key(&e.prefab)).unwrap();
    let route=b.plans.iter().position(Option::is_some).unwrap();
    let enemy=b.world.len() as Uid;
    b.spawn_enemy(t,route,Fp::ZERO,Fp::ZERO,(0,0,0));
    b.world.abnormal[neutral as usize]=0;
    let target=b.world.enemy[neutral as usize].unwrap();
    let radius=crate::tiles_cast::enemy_radius(&b.level.enemies[target.template as usize].prefab).unwrap();
    let range=b.world.enemy[enemy as usize].unwrap().range_radius;
    let p=b.world.pos[neutral as usize];
    b.world.pos[enemy as usize]=(p.0+range+Fp::from_data(radius)+Fp::ONE,p.1);
    assert!(!crate::physical_range::circles_overlap(
        (b.world.pos[enemy as usize].0.to_f64(),p.1.to_f64()),range.to_f64(),(p.0.to_f64(),p.1.to_f64()),radius).unwrap());
    let epoch=b.node_refusal_epoch;
    b.enemy_range_target(enemy);
    assert_eq!(b.node_refusal_epoch,epoch,"out-of-range neutral never reaches unsupported native priority");
}
