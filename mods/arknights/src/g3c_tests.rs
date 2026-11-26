//! Native tile-asset integration checks (real gamedata, no tile-key effect fits).
use crate::battle::{Battle, BattleOpts};
use crate::data::{Cell, GameData, TileKind};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::snapshot::{Snapshot, DeployOrder, Direction};
use std::sync::OnceLock;

fn data() -> &'static GameData {
    static D: OnceLock<GameData> = OnceLock::new();
    D.get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap())
}
fn snap(level: &str, topic: &str) -> Snapshot {
    crate::c13_tests::level_snap(level, topic)
}

#[test]
fn catalog_dispatches_pure_tiles_and_keeps_unknown_behavior_rejected() {
    let mut s=snap("Obt/Roguelike/RO5/level_rogue5_1-1", "rogue_5");
    s.max_ticks=1;
    let b=Battle::new(data(), &s, NullSink, false).unwrap();
    assert!(b.level.tiles.iter().any(|t|t.key.starts_with("tile_dygmny_")));
    for t in b.level.tiles.iter().filter(|t|t.key.starts_with("tile_dygmny_")) { assert_eq!(t.kind,TileKind::Plain); }
    let old=Battle::new_with(data(), &s, NullSink, false, BattleOpts {..Default::default()}).unwrap();
    assert!(old.level.tiles.iter().any(|t|t.key.starts_with("tile_dygmny_") && t.kind==TileKind::Unsupported));
    let mut l=b.level.clone();
    l.tiles[0].key="tile_unobserved_asset".into(); l.tiles[0].kind=TileKind::Unsupported;
    let plans=crate::tiles::prepare(&mut l);
    assert_eq!(l.tiles[0].kind,TileKind::Unsupported); assert!(plans[0].is_none());
}

#[test]
fn grass_deploy_sync_adds_one_self_sourced_buff_and_leave_restores_visibility() {
    let mut s=snap("Obt/Roguelike/RO2/level_rogue2_2-1", "rogue_2");
    let basic=crate::c13_tests::basic();
    s.squad=basic.squad.into_iter().filter(|x|x.char_id=="char_124_kroos").collect();
    let probe=Battle::new(data(),&s,NullSink,false).unwrap();
    let idx=probe.level.tiles.iter().position(|t|t.key=="tile_grass").unwrap();
    assert!(probe.tile_plans[idx].is_some(),"{:?}",probe.level.load_refusals);
    let cell=Cell {row:idx as i32/probe.level.width,col:idx as i32%probe.level.width};
    s.deploy_script=vec![DeployOrder {tick:0,char_id:"char_124_kroos".into(),row:cell.row,col:cell.col,direction:Direction::Right}];
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    for _ in 0..60 {if !b.live_ops.is_empty(){break;} b.tick();}
    let u=b.live_ops[0];
    let flag=crate::buff::abn_from_native(9).unwrap();
    assert_ne!(b.world.abnormal[u as usize]&flag,0);
    let ids=b.tile_buff_ids[&(idx,u)].clone(); assert_eq!(ids.len(),1);
    assert_eq!(b.buffs.insts[ids[0] as usize].source,Some(u));
    for _ in 0..5 {b.tile_sync_unit(u);}
    assert_eq!(b.tile_buff_ids[&(idx,u)],ids);
    b.world.pos[u as usize]=(Fp::from_int(-2),Fp::from_int(-2));
    b.tile_sync_unit(u);
    assert_eq!(b.world.abnormal[u as usize]&flag,0);
    assert!(b.buffs.insts[ids[0] as usize].finished);
    b.world.pos[u as usize]=crate::route::centre(cell); b.tile_sync_unit(u);
    assert_ne!(b.world.abnormal[u as usize]&flag,0);
    let new=b.tile_buff_ids[&(idx,u)][0]; assert_ne!(ids[0],new);
    b.finish_unit(u,None,"withdraw"); assert!(!b.tile_buff_ids.contains_key(&(idx,u)));
}

#[test]
fn infection_uses_the_shared_periodic_damage_template_and_complex_classes_stay_typed() {
    let s=snap("Obt/Roguelike/RO1/level_rogue1_5-8", "rogue_1");
    let b=Battle::new(data(),&s,NullSink,false).unwrap();
    assert!(!b.level.load_refusals.iter().any(|(m,k)|*m==crate::backend::Mech::SpecialTiles&&k.starts_with("tile_infection")),"{:?}",b.level.load_refusals);
    for k in ["tile_volcano","tile_pollution_roadf","tile_deepsea"] {
        assert_ne!(crate::tiles::asset(k).unwrap().class,"Tile");
    }
}

#[test]
fn infection_keeps_its_native_duration_after_leave_and_ticks_environment_damage() {
    let s=snap("Obt/Roguelike/RO1/level_rogue1_5-8", "rogue_1");
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=b.level.tiles.iter().position(|t|t.key=="tile_infection").unwrap();
    let c=Cell {row:i as i32/b.level.width,col:i as i32%b.level.width};
    assert_eq!(b.level.tiles[i].blackboard.iter().find(|x|x.0=="environment_dmage_flag").unwrap().1,1.0);
    while b.live_enemies.is_empty() && b.frame<2000 {b.tick();}
    let u=b.live_enemies[0];let before=b.world.stats[u as usize].atk;
    b.world.pos[u as usize]=crate::route::centre(c);b.tile_sync_unit(u);
    assert!(b.world.stats[u as usize].atk>before);
    let id=*b.buffs.by_owner[u as usize].iter().find(|&&x|b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key=="tile_infection").unwrap();
    assert_eq!(b.buffs.insts[id as usize].source,Some(u));
    b.world.pos[u as usize]=(Fp::from_int(-2),Fp::from_int(-2));b.tile_sync_unit(u);
    assert!(!b.buffs.insts[id as usize].finished,"clear-on-leave is false in the native asset");
    let hp=b.world.hp[u as usize];
    for _ in 0..31 { b.tick_buffs(u); }
    assert_eq!(hp-b.world.hp[u as usize],Fp::from_int(90));
    assert!(b.buffs.insts[id as usize].remaining.unwrap()>Fp::from_int(298));
}

#[test]
fn healing_tile_deploy_uses_shared_recovery_and_removal_stops_it() {
    let mut s=snap("Obt/Roguelike/RO1/level_rogue1_1-5", "rogue_1");
    s.squad=crate::c13_tests::basic().squad.into_iter().filter(|c|c.char_id=="char_123_fang").collect();
    let probe=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=probe.level.tiles.iter().position(|t|t.key=="tile_healing").unwrap();
    assert!(probe.tile_plans[i].is_some(),"{:?}",probe.level.load_refusals);
    let c=Cell{row:i as i32/probe.level.width,col:i as i32%probe.level.width};
    s.deploy_script=vec![DeployOrder{tick:0,char_id:"char_123_fang".into(),row:c.row,col:c.col,direction:Direction::Right}];
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    while b.live_ops.is_empty() && b.frame<120 {b.tick();}
    let u=b.live_ops[0];b.world.hp[u as usize]-=Fp::from_int(200);
    let hp=b.world.hp[u as usize];b.tick_hp_recovery(u);assert!(b.world.hp[u as usize]>hp);
    b.world.pos[u as usize]=(Fp::from_int(-2),Fp::from_int(-2));b.tile_sync_unit(u);
    let hp=b.world.hp[u as usize];b.tick_hp_recovery(u);assert_eq!(b.world.hp[u as usize],hp);
}

#[test]
fn operator_random_damage_calculation_uses_the_snapshot_seeded_dice_host() {
    let body=crate::prefab::template_info("critical_atkscale").unwrap().body.as_ref().unwrap();
    let b=|k:&str|match k {"prob"=>Some(0.2),"atk_scale"=>Some(1.6),_=>None};
    assert!(crate::nodes::with_owner_side(false,||crate::nodes::compile("critical_atkscale",body,&b,&|_|None)).is_ok());
    assert!(crate::nodes::with_owner_side(true,||crate::nodes::compile("critical_atkscale",body,&b,&|_|None)).is_ok(),"existing enemy-side host stays under its own contract");
}

#[test]
fn dynamic_yin_yang_reads_each_cells_initial_mode_and_switches_real_grants() {
    let mut s=snap("Obt/Roguelike/RO5/level_rogue5_b-4-b", "rogue_5");
    s.squad=crate::c13_tests::basic().squad.into_iter().filter(|c|c.char_id=="char_123_fang").collect();
    let probe=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=probe.level.tiles.iter().enumerate().find(|(i,t)|probe.op_at_cell[*i].is_none()&&t.key=="tile_yinyang_road"&&t.blackboard.iter().any(|e|e.0=="dynamic"&&e.1==1.0)).map(|(i,_)|i).unwrap();
    assert!(probe.tile_plans[i].is_some(),"{:?}",probe.level.load_refusals);
    assert_eq!(probe.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().mode,1);
    let cell=Cell{row:i as i32/probe.level.width,col:i as i32%probe.level.width};
    s.deploy_script=vec![DeployOrder{tick:0,char_id:"char_123_fang".into(),row:cell.row,col:cell.col,direction:Direction::Right}];
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    while b.cards[0].on_field.is_none()&&b.frame<600{b.tick();}
    let u=b.cards[0].on_field.expect("squad operator deployed");assert!(has_buff(&b,u,"buff_yang"));
    let ids=b.tile_dynamic_buff_ids[&(i,u)].clone();
    assert!(!b.switch_tile_mode(cell,1).unwrap());assert_eq!(b.tile_dynamic_buff_ids[&(i,u)],ids);
    assert!(b.switch_tile_mode(cell,0).unwrap());assert!(has_buff(&b,u,"buff_yin"));assert!(!has_buff(&b,u,"buff_yang"));
    assert!(ids.iter().all(|id|b.buffs.insts[*id as usize].finished));
    b.world.pos[u as usize]=(Fp::from_int(-2),Fp::from_int(-2));b.tile_sync_unit(u);
    assert!(!has_buff(&b,u,"buff_yin"),"dynamic trace always clears on leave despite base flag false");
    assert!(b.switch_tile_mode(cell,100).unwrap_err().contains("unsupported dynamic mode"));
}

#[test]
fn token_blacklist_is_an_asset_field_and_missing_assets_remain_unknown() {
    assert_eq!(crate::tiles::token_tile_flag("token_10061_nasti_nstbld"),Some(true));
    assert_eq!(crate::tiles::token_tile_flag("trap_111_wdfarm"),Some(false));
    assert_eq!(crate::tiles::token_tile_flag("token_not_in_inputs"),None);
}

#[test]
fn force_tile_uses_the_shared_native_attribute_and_clears_on_leave() {
    let mut s=snap("Obt/Roguelike/RO4/level_rogue4_b-5", "rogue_4");
    s.squad=crate::c13_tests::basic().squad.into_iter().filter(|c|c.char_id=="char_123_fang").collect();
    let probe=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=probe.level.tiles.iter().position(|t|t.key=="tile_bigforce").unwrap();
    assert!(probe.tile_plans[i].is_some(),"{:?}",probe.level.load_refusals);
    let c=Cell{row:i as i32/probe.level.width,col:i as i32%probe.level.width};
    s.deploy_script=vec![DeployOrder{tick:0,char_id:"char_123_fang".into(),row:c.row,col:c.col,direction:Direction::Right}];
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    while b.live_ops.is_empty()&&b.frame<120{b.tick();}
    let u=b.live_ops[0];assert_eq!(b.world.attrs[u as usize].get(crate::attributes::Attr::BaseForceLevel),Fp::ONE);
    b.world.pos[u as usize]=(Fp::from_int(-2),Fp::from_int(-2));b.tile_sync_unit(u);
    assert_eq!(b.world.attrs[u as usize].get(crate::attributes::Attr::BaseForceLevel),Fp::ZERO);
}

fn has_buff(b:&Battle<NullSink>,u:u32,key:&str)->bool {
    b.buffs.by_owner.get(u as usize).is_some_and(|ids|ids.iter().any(|&id| {
        let x=&b.buffs.insts[id as usize];!x.finished&&b.buffs.specs[x.spec as usize].key==key
    }))
}

#[test]
fn native_mode_graph_runs_through_owner_events_and_buff_start_context() {
    use crate::nodes::{Ev,Op};
    use crate::buff::{BuffSpec,SourceKind};
    use crate::systems::nodes::Ctx;
    let s=snap("Obt/Roguelike/RO5/level_rogue5_b-4-b","rogue_5");
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=b.level.tiles.iter().position(|t|t.key=="tile_yinyang_road").unwrap();
    let cell=Cell{row:i as i32/b.level.width,col:i as i32%b.level.width};
    let u=b.live_ops[0];b.world.pos[u as usize]=crate::route::centre(cell);
    b.world.op[u as usize].as_mut().unwrap().tile=cell; // native cached root before its event
    b.tile_sync_unit(u);
    b.switch_tile_mode(cell,0).unwrap();
    // The complete original template has one owner-root node on this event.
    let original=crate::prefab::template_info("enemy_muftic_passive[ice_tile]").unwrap().body.as_ref().unwrap();
    let g=crate::nodes::compile("enemy_muftic_passive[ice_tile]",original,&|_|None,&|_|None).unwrap();
    b.graph_ev_mask|=g.ev_mask();
    let mut spec=BuffSpec::simple("native_mode_graph",SourceKind::Tile,None,vec![]);
    spec.graph=Some(std::sync::Arc::new(g));
    let id=b.buffs.register(spec);let bid=b.add_buff(id,u,Some(u)).unwrap();
    b.root_tile_changed_event(u);
    assert_eq!(b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().mode,1);
    assert!(has_buff(&b,u,"buff_yang"));
    // Actual BuffStart dispatch inherits the current action Context.tile.
    let base=b.tile_buff_ids.get(&(i,u)).cloned();
    let mut start=BuffSpec::simple("mode_start",SourceKind::Tile,None,vec![]);
    start.graph=Some(std::sync::Arc::new(crate::nodes::Graph{events:vec![(Ev::BuffStart,vec![Op::SwitchTileMode{operation:2,index:0,decrement:1,owner_root:false,use_result:true,reed_only:false}])],..Default::default()}));
    let start=b.buffs.register(start);b.node_tile=Some(cell);b.add_buff(start,u,Some(u));b.node_tile=None;
    assert_eq!(b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().mode,0);
    assert!(has_buff(&b,u,"buff_yin"));assert_eq!(base,b.tile_buff_ids.get(&(i,u)).cloned());
    let cx=Ctx{buff:Some(bid),tile:Some(cell),..Default::default()};
    let toggle=Op::SwitchTileMode{operation:0,index:0,decrement:1,owner_root:false,use_result:true,reed_only:false};
    assert!(b.run_list(&cx,&[toggle.clone()]));assert_eq!(b.node_tile,None);
    assert!(b.run_list(&cx,&[toggle]));assert_eq!(b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().mode,0);
    let same=Op::SwitchTileMode{operation:1,index:0,decrement:1,owner_root:false,use_result:true,reed_only:false};
    assert!(!b.run_list(&cx,&[same]));
    let ignore=Op::SwitchTileMode{operation:1,index:0,decrement:1,owner_root:false,use_result:false,reed_only:false};
    assert!(b.run_list(&cx,&[ignore]));
}

#[test]
fn pollution_tiles_compile_profession_masks_and_mode_switch_grants_real_damage_buff() {
    let mut s=snap("Obt/Roguelike/RO3/level_rogue3_b-6","rogue_3");
    s.squad=crate::c13_tests::basic().squad.into_iter().filter(|c|c.char_id=="char_123_fang").collect();
    let probe=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=probe.level.tiles.iter().enumerate().find(|(i,t)|probe.op_at_cell[*i].is_none()&&t.key=="tile_pollution_road").map(|(i,_)|i).unwrap();
    let cell=Cell{row:i as i32/probe.level.width,col:i as i32%probe.level.width};
    s.deploy_script=vec![DeployOrder{tick:0,char_id:"char_123_fang".into(),row:cell.row,col:cell.col,direction:Direction::Right}];
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    assert!(b.tile_plans[i].is_some(),"{:?}",b.level.load_refusals);
    assert_eq!(b.tile_plans[i].as_ref().unwrap().profession_mask,1023);
    while b.cards[0].on_field.is_none()&&b.frame<600 {b.tick();}
    let u=b.cards[0].on_field.expect("deployed squad operator");
    b.switch_tile_mode(cell,1).unwrap();
    assert!(has_buff(&b,u,"buff_pollution[tile]"));
    let hp=b.world.hp[u as usize];for _ in 0..31 {b.tick_buffs(u);}
    assert!(b.world.hp[u as usize]<hp,"native periodic magic damage graph must execute");
    b.world.pos[u as usize]=(Fp::from_int(-2),Fp::from_int(-2));b.tile_sync_unit(u);
    assert!(!has_buff(&b,u,"buff_pollution[tile]"));
    let s=snap("Obt/Roguelike/RO4/level_rogue4_d-1","rogue_4");
    let b=Battle::new(data(),&s,NullSink,false).unwrap();
    for (i,_) in b.level.tiles.iter().enumerate().filter(|(_,t)|t.key=="tile_pollution_roadf") {
        assert!(b.tile_plans[i].is_some(),"{:?}",b.level.load_refusals);
    }
    let old=Battle::new_with(data(),&s,NullSink,false,BattleOpts{..Default::default()}).unwrap();
    assert!(old.level.load_refusals.iter().any(|(m,k)|*m==crate::backend::Mech::SpecialTiles&&k.contains("blackboard attack_speed missing")));
}

#[test]
fn buff_missing_attribute_key_uses_its_serialized_value_only_for_a_known_blackboard() {
    let mut raw=crate::tiles::asset("tile_pollution_roadf").unwrap().dynamic_buffs[1]["buffs"][0].clone();
    raw["attributes"]["attributeModifiers"][0]["value"]=serde_json::json!(17.0);
    let pb=crate::prefab::buff_of(&raw);
    let cb=crate::component::bind_buff(&pb,&|_|None,true,true).unwrap().unwrap();
    assert!(cb.mods.iter().any(|(a,_,v)|*a==crate::attributes::Attr::AttackSpeed&&*v==Fp::from_int(17)));
    assert!(crate::component::bind_buff(&pb,&|_|None,true,false).unwrap_err().contains("blackboard attack_speed missing"));
}

#[test]
fn root_tile_callback_pushes_the_new_tile_and_restores_outer_context() {
    use crate::nodes::{Ev,Op};use crate::buff::{BuffSpec,SourceKind};
    let s=snap("Obt/Roguelike/RO5/level_rogue5_b-4-b","rogue_5");
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=b.level.tiles.iter().position(|t|t.key=="tile_yinyang_road").unwrap();
    let cell=Cell{row:i as i32/b.level.width,col:i as i32%b.level.width};
    let u=b.live_ops[0];b.world.pos[u as usize]=crate::route::centre(cell);b.tile_sync_unit(u);b.switch_tile_mode(cell,0).unwrap();
    let mut spec=BuffSpec::simple("root_tile_snapshot",SourceKind::Tile,None,vec![]);
    spec.graph=Some(std::sync::Arc::new(crate::nodes::Graph{events:vec![(Ev::OwnerRootTileChanged,vec![Op::SwitchTileMode{operation:1,index:1,decrement:1,owner_root:false,use_result:true,reed_only:false}])],..Default::default()}));
    let id=b.buffs.register(spec);b.add_buff(id,u,Some(u));b.graph_ev_mask|=crate::nodes::ev_bit(Ev::OwnerRootTileChanged);
    let outer=Cell{row:0,col:0};b.node_tile=Some(outer);b.root_tile_changed_event(u);
    assert_eq!(b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().mode,1);assert_eq!(b.node_tile,Some(outer));
}

#[test]
fn volcano_uniform_trigger_runs_native_actions_in_the_normal_battle_tick() {
    let mut s=snap("Obt/Roguelike/RO1/level_rogue1_1-5","rogue_1");
    s.squad=crate::c13_tests::basic().squad.into_iter().filter(|c|c.char_id=="char_123_fang").collect();
    let probe=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=probe.level.tiles.iter().position(|t|t.key=="tile_volcano").unwrap();
    assert!(probe.tile_plans[i].as_ref().is_some_and(|p|p.cast.is_some()),"{:?}",probe.level.load_refusals);
    let cell=Cell{row:i as i32/probe.level.width,col:i as i32%probe.level.width};
    s.deploy_script=vec![DeployOrder{tick:0,char_id:"char_123_fang".into(),row:cell.row,col:cell.col,direction:Direction::Right}];
    let mut b=Battle::new(data(),&s,crate::event::JsonlSink::new(Vec::<u8>::new()),false).unwrap();
    // Controlled buildSlot fixture for the original CastTile action lists.
    b.level.tiles[i].buildable=3;
    // Round 1 (EN-sgbow-1): enemy_2010_csdcr now attacks at its
    // AttributesData ctor default attackSpeed 100 and would kill the
    // operator before the eruption; keep the level enemies harmless so the
    // fixture only measures the volcano trigger.
    for t in b.level.enemies.iter_mut() {t.atk=Fp::ZERO;}
    for _ in 0..245 {b.tick();}
    let events:Vec<serde_json::Value>=String::from_utf8(b.sink.out).unwrap().lines().map(|l|serde_json::from_str(l).unwrap()).collect();
    let u=events.iter().find(|e|e["kind"]=="deploy"&&e["src"]["class"]=="char_123_fang").and_then(|e|e["src"]["uid"].as_u64()).expect("deployed operator in controlled buildSlot");
    let hits:Vec<_>=events.iter().filter(|e|e["kind"]=="damage_settle"&&e["src"].is_null()&&e["dst"]["uid"]==serde_json::json!(u)).collect();
    assert!(!hits.is_empty(),"original uniform trigger must reach the live buildSlot: {:?}",events.iter().filter(|e|(e["dst"]["uid"]==serde_json::json!(u)||e["src"]["uid"]==serde_json::json!(u))&&e["kind"]!="move").map(|e|e.to_string()).collect::<Vec<_>>());
    let frame=hits[0]["frame"].as_i64().unwrap();assert!((195..=241).contains(&frame));
    let old=Battle::new_with(data(),&s,NullSink,false,BattleOpts{..Default::default()}).unwrap();
    assert!(old.level.load_refusals.iter().any(|(m,k)|*m==crate::backend::Mech::SpecialTiles&&k=="tile_volcano"));
}

#[test]
fn volcano_extra_range_uses_original_target_circles_and_native_combat_gate() {
    let s=snap("Obt/Roguelike/RO1/level_rogue1_1-5","rogue_1");
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=b.level.tiles.iter().position(|t|t.key=="tile_volcano").unwrap();
    let plan=b.tile_plans[i].as_ref().unwrap().cast.clone().unwrap();
    let cell=Cell{row:i as i32/b.level.width,col:i as i32%b.level.width};let centre=crate::route::centre(cell);
    while !b.live_enemies.iter().any(|&u|b.world.enemy[u as usize].is_some_and(|e|!e.flying))&&b.frame<2000 {b.tick();}
    let u=*b.live_enemies.iter().find(|&&u|b.world.enemy[u as usize].is_some_and(|e|!e.flying)).unwrap();let ui=u as usize;
    let enemy=b.world.enemy[ui].unwrap();let radius=crate::tiles_cast::enemy_radius(&b.level.enemies[enemy.template as usize].key).unwrap();
    b.world.stats[ui].max_hp=Fp::from_int(1000000);b.world.hp[ui]=Fp::from_int(1000000);
    let reach=plan.extra_radius+radius;
    b.world.pos[ui]=(centre.0+Fp::from_data(reach-0.01),centre.1);b.world.esm[ui].state=crate::enemy_sm::MOVE;
    let hp=b.world.hp[ui];b.cast_tile_trigger(cell);assert_eq!(b.world.hp[ui],hp,"extra enemies must be in COMBAT");
    b.world.esm[ui].state=crate::enemy_sm::COMBAT;b.cast_tile_trigger(cell);assert!(b.world.hp[ui]<hp,"circle overlap extends beyond the query centre radius");
    b.world.pos[ui]=(centre.0+Fp::from_data(reach+0.01),centre.1);
    let hp=b.world.hp[ui];b.cast_tile_trigger(cell);assert_eq!(b.world.hp[ui],hp,"outside both original circles");
    assert!(crate::tiles_cast::enemy_radius("enemy_without_original_geometry").is_err());
}

#[test]
fn current_token_circle_accepts_planar_rotation_but_keeps_missing_geometry_explicit() {
    assert_eq!(crate::tiles_cast::character_radius("trap_097_hstone").unwrap(),0.25);
    assert!(crate::tiles_cast::character_radius("trap_without_source_geometry").is_err());
    assert!(crate::tiles_cast::character_radius("trap_051_vultres").is_err(),"multiple original colliders require their own Host");
}

fn creep_fang(b:&Battle<NullSink>)->Option<crate::world::Uid> {b.live_ops.iter().copied().find(|&u|b.world.unit_meta[u as usize].id=="char_123_fang")}

fn creep_fixture()->(Battle<NullSink>,[Cell;3],[usize;3]) {
    let s=snap("Obt/Roguelike/RO2/level_rogue2_4-5","rogue_2");
    let mut s=s;
    s.squad=crate::c13_tests::basic().squad.into_iter().filter(|c|c.char_id=="char_123_fang").collect();
    let probe=Battle::new(data(),&s,NullSink,false).unwrap();
    let deploy=probe.level.tiles.iter().position(|t|t.buildable&1!=0&&t.kind==TileKind::Plain).unwrap();
    s.deploy_script=vec![DeployOrder{tick:0,char_id:"char_123_fang".into(),row:deploy as i32/probe.level.width,col:deploy as i32%probe.level.width,direction:Direction::Right}];
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    // The predefined trap_061_creep is a live op once created (A6 g4).
    while creep_fang(&b).is_none()&&b.frame<1000 {b.tick();}
    assert!(creep_fang(&b).is_some(),"controlled operator deployed normally");
    let p=b.tile_plans.iter().flatten().find(|p|p.creep.is_some()).expect("original CreepTile plan").clone();
    let cells=[Cell{row:1,col:1},Cell{row:1,col:2},Cell{row:1,col:3}];
    let ids=cells.map(|c|(c.row*b.level.width+c.col)as usize);
    for i in ids {b.tile_plans[i]=Some(p.clone());b.level.tiles[i].key="tile_creep".into();b.level.tiles[i].kind=TileKind::Plain;b.op_at_cell[i]=None;b.tile_plans[i].as_mut().unwrap().dynamic.as_mut().unwrap().mode=0;}
    (b,cells,ids)
}

#[test]
fn creep_real_assets_compile_and_keep_the_legacy_refusal() {
    for level in ["Obt/Roguelike/RO2/level_rogue2_4-5","Obt/Roguelike/RO2/level_rogue2_5-7"] {
        let s=snap(level,"rogue_2");let b=Battle::new(data(),&s,NullSink,false).unwrap();
        for (i,t) in b.level.tiles.iter().enumerate().filter(|(_,t)|t.key.starts_with("tile_creep")) {
            assert!(b.tile_plans[i].as_ref().is_some_and(|p|p.creep.is_some()),"{:?}",b.level.load_refusals);
            assert_eq!(t.kind,TileKind::Plain);
        }
        assert_eq!(b.range_grids.get("x-5").unwrap().len(),5);
        let old=Battle::new_with(data(),&s,NullSink,false,BattleOpts{..Default::default()}).unwrap();
        assert!(old.level.load_refusals.iter().any(|(m,k)|*m==crate::backend::Mech::SpecialTiles&&k.starts_with("tile_creep")));
    }
}

#[test]
fn creep_protection_is_fp_and_propagation_is_only_one_hop() {
    let (mut b,c,i)=creep_fixture();
    b.play_time=Fp::from_int(2);assert!(b.switch_tile_mode(c[0],1).unwrap());
    let started=b.tile_plans[i[0]].as_ref().unwrap().creep.as_ref().unwrap().started;
    assert_eq!(started,b.play_time);
    let boundary=started+Fp::from_raw(Fp::from_int(10).raw()-crate::enemy_sm::IS_ZERO_RAW);
    b.play_time=Fp::from_raw(boundary.raw()-1);assert!(b.trigger_tile(c[0]));
    assert_eq!(b.tile_plans[i[1]].as_ref().unwrap().dynamic.as_ref().unwrap().mode,0);
    b.play_time=boundary;assert!(b.trigger_tile(c[0]));
    assert_eq!(b.tile_plans[i[1]].as_ref().unwrap().dynamic.as_ref().unwrap().mode,1);
    assert_eq!(b.tile_plans[i[2]].as_ref().unwrap().dynamic.as_ref().unwrap().mode,0,"no recursive flood fill");
    assert!(!b.creep_tile_on_trigger(c[1]).unwrap(),"neighbour gets its own cooldown");
    let before=b.tile_plans[i[1]].as_ref().unwrap().creep.as_ref().unwrap().started;
    b.play_time+=Fp::ONE;b.switch_tile_mode(c[1],0).unwrap();
    assert_eq!(b.tile_plans[i[1]].as_ref().unwrap().creep.as_ref().unwrap().started,before);
    b.switch_tile_mode(c[1],1).unwrap();assert_eq!(b.tile_plans[i[1]].as_ref().unwrap().creep.as_ref().unwrap().started,b.play_time);
    b.range_grids.remove("x-5");b.play_time+=Fp::from_int(11);
    assert!(b.creep_tile_on_trigger(c[0]).unwrap_err().contains("not registered"));
}

#[test]
fn creep_stop_character_reads_the_current_rounded_block_attribute() {
    use crate::attributes::Attr;
    let (mut b,c,i)=creep_fixture();
    let u=creep_fang(&b).unwrap();b.world.pos[u as usize]=crate::route::centre(c[0]);b.tile_sync_unit(u);b.op_at_cell[i[0]]=Some(u);
    b.switch_tile_mode(c[0],1).unwrap();b.play_time=Fp::from_int(11);
    assert!(!b.creep_tile_on_trigger(c[0]).unwrap(),"valid stop Character prevents spread");
    b.tile_plans[i[0]].as_mut().unwrap().creep.as_mut().unwrap().rune_min_block=Some(2);
    b.world.attrs[u as usize].fin[Attr::BlockCnt.idx()]=Fp::from_data(1.5);
    assert!(!b.creep_tile_on_trigger(c[0]).unwrap(),"ties-even getter rounds 1.5 to2");
    b.world.attrs[u as usize].fin[Attr::BlockCnt.idx()]=Fp::from_data(1.49);
    assert!(b.creep_tile_on_trigger(c[0]).unwrap());
    assert!(has_buff(&b,u,"buff_creep[tile]"));
    b.world.pos[u as usize]=(Fp::from_int(-2),Fp::from_int(-2));b.tile_sync_unit(u);
    assert!(!has_buff(&b,u,"buff_creep[tile]"));
}

#[test]
fn trigger_tile_node_compiles_native_fields_and_reaches_creep_hook() {
    use crate::systems::nodes::Ctx;
    let (mut b,c,i)=creep_fixture();let u=creep_fang(&b).unwrap();
    // Controlled action source at the real Creep plan. No resident buildSlot.
    b.world.pos[u as usize]=crate::route::centre(c[0]);b.tile_sync_unit(u);b.switch_tile_mode(c[0],1).unwrap();b.play_time=Fp::from_int(11);
    let raw=serde_json::json!({"eventToActions":{"ON_BUFF_START":[{"$type":"Torappu.Battle.Action.Nodes+TriggerTileInRange, Assembly-CSharp","_sourceType":"BUFF_OWNER","_rangeId":"0-1","_isTriggerSpecificTiles":true,"_tileKeys":["tile_creep"]}]}});
    let g=crate::nodes::compile("native_creep_test",&raw,&|_|None,&|_|None).unwrap();
    assert_eq!(g.range_ids(),vec!["0-1"]);b.range_grids.insert("0-1".into(),data().range_grids("0-1").unwrap());
    let mut spec=crate::buff::BuffSpec::simple("creep_trigger_test",crate::buff::SourceKind::Tile,None,vec![]);spec.graph=Some(std::sync::Arc::new(g));let id=b.buffs.register(spec);
    assert!(b.add_buff(id,u,Some(u)).is_some());
    assert_eq!(b.tile_plans[i[1]].as_ref().unwrap().dynamic.as_ref().unwrap().mode,1);
    assert_eq!(b.tile_plans[i[2]].as_ref().unwrap().dynamic.as_ref().unwrap().mode,0);
    let op=crate::nodes::Op::TriggerTiles{at:crate::nodes::Role::Source,range:"0-1".into(),keys:Some(vec!["not_this_tile".into()])};
    assert!(b.run_list(&Ctx{source:Some(u),..Default::default()},&[op]));
}

#[test]
fn native_enemy_movement_dispatches_the_original_creep_graph_to_real_tiles() {
    let s=snap("Obt/Roguelike/RO2/level_rogue2_5-7","rogue_2");
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    let cells:Vec<usize>=b.tile_plans.iter().enumerate().filter_map(|(i,p)|p.as_ref().filter(|p|p.creep.is_some()).map(|_|i)).collect();
    // Controlled origin modes and source mount: the full-level producer has
    // a separate missing mounting dependency (kept in runtime diagnostics).
    for &i in &cells {let c=Cell{row:i as i32/b.level.width,col:i as i32%b.level.width};b.switch_tile_mode(c,0).unwrap();}
    let spec=b.buffs.specs.iter().position(|s|s.key=="dssalr_creep"&&s.graph.is_some()).unwrap() as u32;
    let mut mounted=false;
    for _ in 0..10000 {
        b.tick();
        if !mounted {
            if let Some(u)=b.live_enemies.iter().copied().find(|&u|b.level.enemies[b.world.enemy[u as usize].unwrap().template as usize].key.contains("dssalr")) {
                b.add_buff(spec,u,Some(u));mounted=true;
            }
        }
        if cells.iter().any(|&i|b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().mode==1){assert!(mounted);return;}
    }
    panic!("normal movement callback did not execute the original source graph");
}

#[test]
fn extra_options_classes_bind_modes_and_write_the_native_required_mask() {
    for (level,topic,key,fixed) in [("Obt/Roguelike/RO2/level_rogue2_1-1","rogue_2","tile_deepsea",false),("Obt/Roguelike/RO5/level_rogue5_fs-5b","rogue_5","tile_end_dqq",true)] {
        let s=snap(level,topic);let b=Battle::new(data(),&s,NullSink,false).unwrap();
        let mut seen=false;
        for (i,t) in b.level.tiles.iter().enumerate().filter(|(_,t)|t.key==key) {
            seen=true;let p=b.tile_plans[i].as_ref().unwrap_or_else(||panic!("{key}: {:?}",b.level.load_refusals));
            assert_eq!(t.advanced_buildable_mask,2);assert_eq!(p.dynamic.as_ref().unwrap().fixed,fixed);
            assert_eq!(p.reset.is_some(),!fixed);
        }
        assert!(seen);
        let old=Battle::new_with(data(),&s,NullSink,false,BattleOpts{..Default::default()}).unwrap();
        assert!(old.level.load_refusals.iter().any(|(m,k)|*m==crate::backend::Mech::SpecialTiles&&k==key));
    }
}

#[test]
fn advanced_buildable_requires_every_bit_and_never_defaults_an_unknown_character() {
    let s=snap("Obt/Roguelike/RO2/level_rogue2_1-1","rogue_2");let b=Battle::new(data(),&s,NullSink,false).unwrap();
    let mut t=b.level.tiles.iter().find(|t|t.key=="tile_deepsea").unwrap().clone();
    assert!(!crate::tiles_extra::allows("char_123_fang",&t).unwrap());
    assert!(crate::tiles_extra::allows("trap_040_canoe",&t).unwrap());
    t.advanced_buildable_mask=3;
    assert!(!crate::tiles_extra::allows("char_123_fang",&t).unwrap(),"overlap of one bit is insufficient");
    assert!(!crate::tiles_extra::allows("trap_040_canoe",&t).unwrap());
    assert!(crate::tiles_extra::allows("character_missing_from_original_assets",&t).is_err());
    t.advanced_buildable_mask=0;assert!(crate::tiles_extra::allows("character_missing_from_original_assets",&t).unwrap());
}

fn deepsea_character_fixture()->(Battle<NullSink>,u32,Cell,usize) {
    let mut s=snap("Obt/Roguelike/RO2/level_rogue2_1-1","rogue_2");
    s.squad=crate::c13_tests::basic().squad.into_iter().filter(|c|c.char_id=="char_123_fang").collect();
    let probe=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=probe.level.tiles.iter().position(|t|t.key=="tile_deepsea").unwrap();
    let cell=Cell{row:i as i32/probe.level.width,col:i as i32%probe.level.width};
    let deploy=crate::sweep::auto_deploy(&probe.level,&probe.ops);assert!(!deploy.is_empty());
    assert!(deploy.iter().all(|d|probe.level.tile(Cell{row:d.row,col:d.col}).unwrap().advanced_buildable_mask!=2));
    s.deploy_script=vec![DeployOrder{tick:0,char_id:"char_123_fang".into(),row:cell.row,col:cell.col,direction:Direction::Right}];
    let e=Battle::new(data(),&s,NullSink,false).err().expect("ordinary operator cannot deploy on sea");assert!(e.contains("advanced build mask"),"{e}");
    s.deploy_script=deploy;let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    while b.cards[0].on_field.is_none()&&b.frame<2000{b.tick();}
    let u=b.cards[0].on_field.unwrap();
    // Controlled relocation exercises the native Character-leave listener.
    let old=b.world.op[u as usize].as_ref().unwrap().tile;let oi=(old.row*b.level.width+old.col)as usize;b.op_at_cell[oi]=None;
    b.world.pos[u as usize]=crate::route::centre(cell);b.world.op[u as usize].as_mut().unwrap().tile=cell;b.op_at_cell[i]=Some(u);b.tile_sync_unit(u);
    (b,u,cell,i)
}

#[test]
fn deepsea_leave_restores_original_options_and_initial_mode_through_the_root_hook() {
    let (mut b,u,c,i)=deepsea_character_fixture();
    let saved=b.tile_plans[i].as_ref().unwrap().reset.as_ref().unwrap().original.clone();
    let initial=b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().initial_mode;
    b.switch_tile_mode(c,(initial+1)%3).unwrap();b.level.tiles[i].advanced_buildable_mask=9;b.level.tiles[i].buildable=0;
    b.world.pos[u as usize]=(Fp::from_int(-2),Fp::from_int(-2));b.tile_sync_unit(u);
    assert_eq!(b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().mode,initial);
    assert_eq!(b.level.tiles[i].advanced_buildable_mask,saved.advanced_buildable_mask);assert_eq!(b.level.tiles[i].buildable,saved.buildable);
    assert!(!has_buff(&b,u,"under_sea[tile]"));
}

#[test]
fn deepsea_exclusions_and_finish_lifecycle_keep_the_original_branch_order() {
    let (mut b,u,c,i)=deepsea_character_fixture();let initial=b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().initial_mode;
    b.switch_tile_mode(c,(initial+1)%3).unwrap();
    // Native Init starts with an empty one-shot list; this fixture exercises
    // the read/remove branch without inventing an external producer.
    b.tile_plans[i].as_mut().unwrap().reset.as_mut().unwrap().exclude_once.push(u);
    b.world.pos[u as usize]=(Fp::from_int(-2),Fp::from_int(-2));b.tile_sync_unit(u);
    assert_eq!(b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().mode,(initial+1)%3);
    assert!(b.tile_plans[i].as_ref().unwrap().reset.as_ref().unwrap().exclude_once.is_empty());
    b.world.pos[u as usize]=crate::route::centre(c);b.tile_sync_unit(u);b.finish_unit(u,None,"withdraw");
    assert_eq!(b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap().mode,initial);
    assert_eq!(b.tile_root_cells[u as usize],None);
}

#[test]
fn original_end_tile_periodic_graph_stacks_counts_and_applies_growing_damage() {
    let s=snap("Obt/Roguelike/RO5/level_rogue5_fs-5b","rogue_5");
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    let i=b.level.tiles.iter().position(|t|t.key=="tile_end_dqq").unwrap();let c=Cell{row:i as i32/b.level.width,col:i as i32%b.level.width};
    // Parameterised native blackboard fixture, not a recovered stage value:
    // the raw stage has no hp_ratio; its preset preprocessing is still refused.
    let mut configured=b.level.tiles[i].clone();configured.blackboard.push(("hp_ratio".into(),0.01,None));
    let (p,_)=crate::tiles_extra::compile(&configured,crate::tiles::asset("tile_end_dqq").unwrap()).unwrap();
    let old=b.tile_plans[i].as_ref().unwrap().dynamic.as_ref().unwrap();
    for (old,new) in old.modes.iter().zip(p.dynamic.as_ref().unwrap().modes.iter()) {
        for (ids,buffs) in [(&old.ally_specs,&new.ally_buffs),(&old.enemy_specs,&new.enemy_buffs)] {
            for (&id,cb) in ids.iter().zip(buffs) {b.buffs.specs[id as usize]=crate::systems::components::spec_of(cb,crate::buff::SourceKind::Tile,&mut b.programs);}
        }
    }
    b.level.tiles[i]=configured;
    // Controlled Entity target on the original loaded tile. This stage uses
    // special monster cards, so an ordinary operator cannot legally deploy.
    let mut raw=[Fp::ZERO;crate::attributes::N_ATTR];raw[crate::attributes::Attr::MaxHp.idx()]=Fp::from_int(10000);
    let u=b.world.spawn(crate::event::Side::Enemy,0,crate::route::centre(c),crate::attributes::AttrSet::new(raw));let ui=u as usize;
    b.buffs.ensure_owner(u);b.live_enemies.push(u);b.tile_sync_unit(u);b.switch_tile_mode(c,1).unwrap();
    assert!(has_buff(&b,u,"tile_dqinfect"));
    let core=*b.buffs.by_owner[ui].iter().find(|&&id|{let x=&b.buffs.insts[id as usize];!x.finished&&b.buffs.specs[x.spec as usize].key=="tile_dqinfect"}).unwrap();
    let ratio=Fp::from_f32(b.level.tiles[i].blackboard.iter().find(|e|e.0=="hp_ratio").unwrap().1 as f32);assert!(ratio>Fp::ZERO);
    let max=b.world.stats[ui].max_hp;b.world.hp[ui]=max;let hp=b.world.hp[ui];
    for _ in 0..31{b.tick_buffs(u);}
    assert_eq!(hp-b.world.hp[ui],ratio.mul(max));
    let cnt=*b.buffs.by_owner[ui].iter().find(|&&id|{let x=&b.buffs.insts[id as usize];!x.finished&&b.buffs.specs[x.spec as usize].key=="env_douququ_safezone[cnt]"}).unwrap();
    assert_eq!(b.buffs.insts[cnt as usize].stack,1);let hp=b.world.hp[ui];
    for _ in 0..30{b.tick_buffs(u);}
    assert_eq!(b.buffs.insts[cnt as usize].stack,2);assert_eq!(hp-b.world.hp[ui],ratio.mul(Fp::from_int(2)).mul(max));
    assert!(b.rt_bb[&core].contains(&Some(2.0)));
    b.switch_tile_mode(c,0).unwrap();for _ in 0..16{b.tick_buffs(u);}
    assert!(!has_buff(&b,u,"tile_dqinfect"));assert!(!has_buff(&b,u,"env_douququ_safezone[cnt]"));
    let old=Battle::new_with(data(),&s,NullSink,false,BattleOpts{..Default::default()}).unwrap();
    assert!(old.level.load_refusals.iter().any(|(m,k)|*m==crate::backend::Mech::SpecialTiles&&k.contains("tile_end_dqq")));
}

#[test]
fn stack_count_writer_filters_disabled_instances_adds_peeling_and_refuses_unknown_order() {
    use crate::buff::{BuffSpec,SourceKind,OverrideType};use crate::nodes::{Graph,Op,Ev,RtInit,Role};use crate::systems::nodes::Ctx;
    let (mut b,_,_)=creep_fixture();let u=creep_fang(&b).unwrap();
    let op=Op::AssignBuffStack{at:Role::BuffOwner,key:"count_test".into(),out:0,peeling:2};
    let mut p=BuffSpec::simple("count_writer",SourceKind::Tile,None,vec![]);
    p.graph=Some(std::sync::Arc::new(Graph{events:vec![(Ev::BuffStart,vec![op.clone()])],rt:vec![RtInit{init:None,own:false}],rt_keys:vec!["cnt".into()],..Default::default()}));
    let p=b.buffs.register(p);let parent=b.add_buff(p,u,Some(u)).unwrap();assert_eq!(b.rt_bb[&parent][0],Some(2.0));
    let mut stack=BuffSpec::simple("count_test",SourceKind::Tile,None,vec![]);stack.override_type=OverrideType::Stack;stack.max_stack=5;
    let id=b.buffs.register(stack.clone());let first=b.add_buff(id,u,Some(u)).unwrap();b.add_buff(id,u,Some(u));
    let cx=Ctx{buff:Some(parent),..Default::default()};assert!(b.run_list(&cx,&[op.clone()]));assert_eq!(b.rt_bb[&parent][0],Some(4.0));
    b.buffs.insts[first as usize].enabled=false;assert!(b.run_list(&cx,&[op.clone()]));assert_eq!(b.rt_bb[&parent][0],Some(2.0));
    b.buffs.insts[first as usize].enabled=true;stack.override_key.clear();let other=b.buffs.register(stack);b.add_buff(other,u,Some(u));
    let epoch=b.node_refusal_epoch;assert!(!b.run_list(&cx,&[op]));assert!(b.node_refusal_epoch>epoch);assert_eq!(b.rt_bb[&parent][0],Some(2.0));
}

#[test]
fn template_private_unmovable_runs_original_before_attack_buff_and_expires() {
    use crate::buff::{ABN_UNMOVABLE, ABN_UNMOVABLE_PRIVATE};
    for level in ["Obt/Roguelike/RO2/level_rogue2_2-1", "Obt/Roguelike/RO2/level_rogue2_2-5"] {
        let s=snap(level,"rogue_2");
        let old=Battle::new_with(data(),&s,NullSink,false,BattleOpts{..Default::default()}).unwrap();
        assert!(old.level.enemies.iter().any(|e|e.comp.refused.iter().any(|r|r.contains("UNMOVABLE_PRIVATE"))));
        let b=Battle::new(data(),&s,NullSink,false).unwrap();
        assert!(!b.level.enemies.iter().any(|e|e.comp.refused.iter().any(|r|r.contains("UNMOVABLE_PRIVATE"))));
    }
    let s=snap("Obt/Roguelike/RO2/level_rogue2_2-1","rogue_2");
    let mut b=Battle::new(data(),&s,NullSink,false).unwrap();
    let u=loop {
        if let Some(u)=b.live_enemies.iter().copied().find(|&u|b.world.enemy[u as usize].is_some_and(|e|b.level.enemies[e.template as usize].key=="enemy_2022_syzeni")) {break u;}
        assert!(b.frame<10000 && b.outcome.is_none(),"original enemy must spawn");b.tick();
    };
    let ui=u as usize;
    assert!(has_buff(&b,u,"syzeni_s[def]"));
    // Controlled native event on the normally spawned unit. The loaded
    // PassiveBuffAbility graph, child BuffData and blackboard are unmodified.
    b.run_owner_event(u,crate::nodes::Ev::BeforeAttack,None);
    assert!(has_buff(&b,u,"syzeni_s[unmovable]"));
    assert!(!has_buff(&b,u,"syzeni_s[def]"),"original FinishBuff consumes the listener");
    assert_ne!(b.world.abnormal[ui]&ABN_UNMOVABLE_PRIVATE,0);
    assert_eq!(b.world.abnormal[ui]&ABN_UNMOVABLE,0,"private flag is not public flag13");
    let pos=b.world.pos[ui];let mut held=0;
    while has_buff(&b,u,"syzeni_s[unmovable]") {
        assert!(held<1000,"original finite child duration must expire");
        b.tick();held+=1;
        if b.world.abnormal[ui]&ABN_UNMOVABLE_PRIVATE!=0 {assert_eq!(b.world.pos[ui],pos,"normal movement honors private flag");}
    }
    assert!(held>1);assert_eq!(b.world.abnormal[ui]&ABN_UNMOVABLE_PRIVATE,0);
    for _ in 0..300 {if b.world.pos[ui]!=pos {return;} b.tick();}
    panic!("movement must resume after original child lifetime");
}

#[test]
fn template_flag_decoder_does_not_admit_unimplemented_status_hosts() {
    let t=crate::prefab::template_info("enemy_syzeni_def").unwrap().body.as_ref().unwrap();
    // T07b A-7004: FROZEN [16] is a status host now (state 0xd). T08b A-7202:
    // COLD [23] is carried as a state bit too; unknown names still refuse.
    let mut unknown=t.clone();unknown["eventToActions"]["ON_BEFORE_ATTACK"][0]["_buff"]["attributes"]["abnormalFlags"]=serde_json::json!(["UNRECOGNISED_FLAG"]);
    let error=crate::nodes::with_owner_side(true,||crate::nodes::compile("flag_host_guard",&unknown,&|_|Some(1.0),&|_|None)).unwrap_err();
    assert!(error.contains("UNRECOGNISED_FLAG"),"{error}");
    let mut cold=t.clone();cold["eventToActions"]["ON_BEFORE_ATTACK"][0]["_buff"]["attributes"]["abnormalFlags"]=serde_json::json!(["COLD"]);
    assert!(crate::nodes::with_owner_side(true,||crate::nodes::compile("flag_host_guard",&cold,&|_|Some(1.0),&|_|None)).is_ok(),"COLD binds the state");
    {
        }
    let mut frozen=t.clone();frozen["eventToActions"]["ON_BEFORE_ATTACK"][0]["_buff"]["attributes"]["abnormalFlags"]=serde_json::json!(["FROZEN"]);
    assert!(crate::nodes::with_owner_side(true,||crate::nodes::compile("flag_host_guard",&frozen,&|_|Some(1.0),&|_|None)).is_ok(),"FROZEN binds the state");
    {
        }
}
