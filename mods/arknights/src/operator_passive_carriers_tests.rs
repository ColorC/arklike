//! Source-family and lifecycle checks for native passive Buff carriers.
use crate::{battle::{Battle,BattleOpts},event::{NullSink,Side},fp::Fp,data::Cell,snapshot::{Snapshot,Direction}};
use serde_json::json;
fn field(id:&str,phase:usize,level:i64)->Battle<NullSink>{
    field_with(id,phase,level,NullSink)
}
fn field_with<S:crate::event::Sink>(id:&str,phase:usize,level:i64,sink:S)->Battle<S>{
    let s:Snapshot=serde_json::from_value(json!({"schema":crate::snapshot::SCHEMA,"stageId":"sub_02-03","levelId":"Obt/Main/level_sub_02-03","difficulty":"NORMAL","roguelikeInput":{"hp":3,"maxHp":3,"meta":{"seed":1}},"squad":[{"charId":id,"evolvePhase":phase,"level":level,"mainSkillLvl":7,"skillIndex":0}],"maxTicks":36000})).unwrap();
    Battle::new_with(crate::c10e_tests::data().expect("source game data"),&s,sink,false,BattleOpts::default()).unwrap()
}
fn deploy(b:&mut Battle<NullSink>,mask:i64)->u32{
    let i=b.level.tiles.iter().enumerate().find(|(i,t)|t.buildable&mask!=0&&b.op_at_cell[*i].is_none()).unwrap().0;
    b.cost=99;let u=b.deploy_squad_unit(0,Cell{row:i as i32/b.level.width,col:i as i32%b.level.width},Direction::Right,0);
    // Isolated fixture: perform the first accepted Buff update after Born.
    b.frame+=1;b.play_time+=b.dt;b.tick_buffs(u);u
}
fn buff(b:&Battle<NullSink>,u:u32,key:&str)->u32{
    *b.buffs.by_owner[u as usize].iter().find(|&&id|!b.buffs.insts[id as usize].finished&&b.buffs.spec_of(id).key==key).unwrap_or_else(||panic!("{key} not materialized"))
}
fn slot(b:&Battle<NullSink>,id:u32,key:&str)->u8{
    b.buffs.spec_of(id).graph.as_ref().unwrap().rt_keys.iter().position(|k|k.eq_ignore_ascii_case(key)).unwrap() as u8
}
fn enemy_side_unit(b:&mut Battle<NullSink>,cell:Cell)->u32{
    let mut raw=[Fp::ZERO;crate::attributes::N_ATTR];raw[crate::attributes::Attr::MaxHp.idx()]=Fp::from_int(1000);
    b.world.spawn(Side::Enemy,0,crate::route::centre(cell),crate::attributes::AttrSet::new(raw))
}
#[test]
fn native_common_reference_census_compiles_every_pure_empty_passive(){
    let a=crate::operator_passive_carriers::assets();let common=a["common"].as_object().unwrap();
    assert_eq!(common.len(),18);let mut roots=0;
    for (key,raw) in common{
        let abilities=crate::operator_passive_carriers::common(key).unwrap();
        assert_eq!(abilities.len(),raw["components"].as_array().unwrap().len(),"{key}");
        for ability in abilities{assert!(!ability.talent,"Common must retain its native attachment phase");match ability.kind{crate::component::CKind::Passive{buffs}=>{assert!(!buffs.is_empty());assert!(buffs.iter().all(|b|b.template=="empty"&&b.mods.is_empty()));},_=>panic!("{key}: non-passive common carrier")};roots+=1;}
    }
    assert_eq!(roots,20);
}
#[test]
fn native_critical_talent_census_compiles_all_candidates_in_all_five_callers(){
    let d=crate::c10e_tests::data().unwrap();let a=crate::operator_passive_carriers::assets();let callers=a["critical_callers"].as_array().unwrap();assert_eq!(callers.len(),5);
    let mut candidates=0;
    for caller in callers{
        let key=caller["char_id"].as_str().unwrap();let talent=caller["talent"].as_str().unwrap();
        for (index,t) in d.character_table[key]["talents"].as_array().unwrap().iter().enumerate(){
            for c in t["candidates"].as_array().unwrap(){
                if c["prefabKey"].as_str().unwrap_or("")!=talent{continue;}
                let p=crate::operator_passive_carriers::priority_talent(c,key,index,None).unwrap().unwrap_or_else(|e|panic!("{key}: {e}"));
                assert!(p.abilities.iter().all(|a|a.talent));
                assert!(p.abilities.iter().any(|a|a.kind.buffs().iter().any(|b|b.template=="critical_atkscale")));candidates+=1;
            }
        }
    }
    assert!(candidates>=5);println!("native critical candidates compiled: {candidates}");
}
#[test]
fn kroos_real_carriers_own_live_damage_calculation_and_detach(){
    let mut b=field("char_124_kroos",1,44);let u=deploy(&mut b,2);
    let common=buff(&b,u,"kroos_common[effect]");let crit=buff(&b,u,"kroos_t_1");
    assert_eq!(b.buffs.insts[common as usize].source,Some(u));assert_eq!(b.buffs.insts[crit as usize].source,Some(u));
    assert!(b.ops[0].small_b_talents.is_empty(),"literal critical multiplier must be removed");
    let target=enemy_side_unit(&mut b,Cell{row:0,col:0});let p=slot(&b,crit,"prob");let scale=slot(&b,crit,"atk_scale");
    b.bb_set(crit,p,0.);assert_eq!(b.calc_damage_atk(u,target,Fp::from_int(100)),Fp::from_int(100));
    b.bb_set(crit,p,1.);b.bb_set(crit,scale,2.25);assert_eq!(b.calc_damage_atk(u,target,Fp::from_int(100)),Fp::from_int(225));
    b.finish_unit(u,None,"withdraw");assert!(b.buffs.insts[common as usize].finished);assert!(b.buffs.insts[crit as usize].finished);
}
#[test]
fn native_count_threshold_updates_the_other_buff_and_derived_lifetime(){
    let d=crate::c10e_tests::data().unwrap();let c=crate::optalent::active_candidate(&d.character_table["char_4064_mlynar"]["talents"][0],2,90,0).unwrap();
    let bb=crate::skill::blackboard(&c["blackboard"]);let base=Fp::from_data(bb["atk_scale_base"]);let up=Fp::from_data(bb["atk_scale_up"]);
    let mut b=field("char_4064_mlynar",2,90);let u=deploy(&mut b,1);let crit=buff(&b,u,"mlynar_t_1[atkscale]");let parent=buff(&b,u,"mlynar_t_1[multi]");
    assert!(b.range_grids.contains_key("x-4"));let cell=crate::world::World::cell_of(b.world.pos[u as usize]);
    let a=enemy_side_unit(&mut b,cell);let z=enemy_side_unit(&mut b,cell);let third=enemy_side_unit(&mut b,cell);
    assert_eq!(b.calc_damage_atk(u,a,Fp::from_int(100)),Fp::from_int(100).mul(base));
    b.run_buff_graph(parent,crate::nodes::Ev::BuffTrigger);let child=buff(&b,u,"mlynar_t_1[self]");
    assert_eq!(b.calc_damage_atk(u,a,Fp::from_int(100)),Fp::from_int(100).mul(up));
    b.world.switch_side(third,Side::Neutral).unwrap();b.run_buff_graph(parent,crate::nodes::Ev::BuffTrigger);
    assert!(b.buffs.insts[child as usize].finished);assert_eq!(b.calc_damage_atk(u,z,Fp::from_int(100)),Fp::from_int(100).mul(base));
    b.world.switch_side(third,Side::Enemy).unwrap();b.run_buff_graph(parent,crate::nodes::Ev::BuffTrigger);let second=buff(&b,u,"mlynar_t_1[self]");assert_ne!(child,second);
    b.remove_buff(parent,"fixture_finish");assert!(b.buffs.insts[second as usize].finished);
    assert!(!b.buffs.insts[crit as usize].finished,"the independent critical carrier is held by its ability");
}
#[test]
fn fixed_box_query_reads_actual_body_direction_and_enemy_side_bucket(){
    let d=crate::c10e_tests::data().unwrap();assert_eq!(d.range_grids("1-1").unwrap(),vec![(0,0),(0,1)]);
    let mut b=field("char_4064_mlynar",2,90);let u=deploy(&mut b,1);let parent=buff(&b,u,"mlynar_t_1[multi]");
    b.range_grids.insert("1-1".into(),d.range_grids("1-1").unwrap());let cell=crate::world::World::cell_of(b.world.pos[u as usize]);
    let target=enemy_side_unit(&mut b,Cell{row:cell.row+1,col:cell.col});
    let plan=crate::enemy_casting_cleanup::Plan::HasEnemy{source:crate::nodes::Role::BuffOwner,area:crate::enemy_casting_cleanup::EnemyRange::Box("1-1".into()),count:None,assign:None,exclude:false,included:vec![],excluded:vec![],enemy_key:None};
    let cx=crate::systems::nodes::Ctx{buff:Some(parent),source:Some(u),target:Some(u),..Default::default()};
    b.world.native_facing[u as usize].body_direction=crate::facing::Direction::Up;assert!(b.run_casting_cleanup_op(&cx,&plan));
    b.world.native_facing[u as usize].body_direction=crate::facing::Direction::Right;assert!(!b.run_casting_cleanup_op(&cx,&plan));
    b.world.native_facing[u as usize].body_direction=crate::facing::Direction::Up;b.world.switch_side(target,Side::Neutral).unwrap();assert!(!b.run_casting_cleanup_op(&cx,&plan));
}
fn giant_fixture(b:&mut Battle<NullSink>,cell:Cell)->u32{
    b.level.enemies[0].prefab="enemy_2054_smdeer".into();
    let u=enemy_side_unit(b,cell);let t=&b.level.enemies[0];
    b.world.enemy[u as usize]=Some(crate::world::EnemyComp{template:0,block_cost:t.block_cost,apply_way:t.apply_way,range_radius:t.range_radius,life_point_reduce:t.life_point_reduce,flying:false,unblockable:t.unblockable,unharmful:false,always_count_as_killed:false});
    b.world.unit_meta[u as usize].native_kind="Enemy";b.buffs.ensure_owner(u);b.init_motion(u,0);u
}
#[test]
fn giant_subtile_cache_uses_born_exit_root_changes_and_real_point_geometry(){
    let d=crate::c10e_tests::data().unwrap();let mut b=field("char_4064_mlynar",2,90);let owner=deploy(&mut b,1);let parent=buff(&b,owner,"mlynar_t_1[multi]");
    b.world.pos[owner as usize]=crate::route::centre(Cell{row:4,col:1});
    b.range_grids.insert("1-1".into(),d.range_grids("1-1").unwrap());
    let u=giant_fixture(&mut b,Cell{row:3,col:3});assert!(b.native_root_sub_tiles(u).unwrap().is_empty(),"native delayed Init creates no footprint yet");
    let plan=crate::enemy_casting_cleanup::Plan::HasEnemy{source:crate::nodes::Role::BuffOwner,area:crate::enemy_casting_cleanup::EnemyRange::Box("1-1".into()),count:None,assign:None,exclude:false,included:vec![],excluded:vec![],enemy_key:None};
    let cx=crate::systems::nodes::Ctx{buff:Some(parent),source:Some(owner),target:Some(owner),..Default::default()};
    assert!(!b.run_casting_cleanup_op(&cx,&plan));
    b.enemy_born.push((u,Fp::from_data(0.01)));assert!(b.enemy_born_tick(u));
    let before=b.native_root_sub_tiles(u).unwrap().to_vec();assert_eq!(before.len(),8);
    assert!(before.iter().all(|c|(3..=5).contains(&c.row)&&(2..=4).contains(&c.col)));assert!(!before.contains(&Cell{row:3,col:3}));
    assert!(b.run_casting_cleanup_op(&cx,&plan),"the center misses but an actual root subtile intersects");
    b.world.pos[u as usize].0+=Fp::from_data(0.49);assert!(b.update_enemy_current_tile(u,false));assert_eq!(b.native_root_sub_tiles(u).unwrap(),before);
    assert!(b.update_enemy_current_tile(u,true));assert_eq!(b.native_root_sub_tiles(u).unwrap().len(),5,"point containment must not expand by half a tile");
    assert!(!b.run_casting_cleanup_op(&cx,&plan));assert!(b.refused.is_empty(),"{:?}",b.refused);
}
#[test]
fn explicit_non_delayed_config_initializes_the_same_locate_cache_immediately(){
    let mut b=field("char_4064_mlynar",2,90);b.delay_update_tile_for_enemy=false;
    let u=giant_fixture(&mut b,Cell{row:3,col:3});assert!(b.world.motion[u as usize].current_tile.is_none());
    b.world.inited[u as usize]=false; // the real spawn_unborn initialization state
    b.complete_enemy_tile_init(u);assert_eq!(b.native_root_sub_tiles(u).unwrap().len(),8);
    let spec=b.buffs.register(crate::buff::BuffSpec::simple("fixture_root_tile",crate::buff::SourceKind::Talent,None,vec![]));
    let added=b.add_buff(spec,u,Some(u)).unwrap();
    assert!(!b.buffs.pending_starts.contains(&added),"Enemy.Init's immediate RootTileChanged Buff must already see owner.inited");
    b.world.pos[u as usize].0+=Fp::from_data(0.49);b.enemy_born.push((u,Fp::from_data(0.01)));assert!(b.enemy_born_tick(u));
    assert_eq!(b.native_root_sub_tiles(u).unwrap().len(),8,"non-delayed BornState.OnExit must not add a forced refresh");
}
#[test]
fn count_assignment_is_after_exhaustion_and_non_count_success_returns_before_it(){
    let mut b=field("char_4064_mlynar",2,90);let u=deploy(&mut b,1);let parent=buff(&b,u,"mlynar_t_1[multi]");
    let cell=crate::world::World::cell_of(b.world.pos[u as usize]);let a=enemy_side_unit(&mut b,cell);let z=enemy_side_unit(&mut b,cell);
    b.rt_bb.insert(parent,vec![Some(-99.)].into_boxed_slice());
    let mut p=crate::enemy_casting_cleanup::Plan::HasEnemy{source:crate::nodes::Role::BuffOwner,area:crate::enemy_casting_cleanup::EnemyRange::Box("x-4".into()),count:Some((crate::nodes::BbRef::Lit(Some(2.)),crate::nodes::Cmp::Ge)),assign:Some(0),exclude:false,included:vec![],excluded:vec![],enemy_key:None};
    let cx=crate::systems::nodes::Ctx{buff:Some(parent),source:Some(u),target:Some(u),..Default::default()};assert!(b.run_casting_cleanup_op(&cx,&p));assert_eq!(b.bb_get(parent,crate::nodes::BbRef::Rt(0)),Some(2.));
    if let crate::enemy_casting_cleanup::Plan::HasEnemy{count,..}=&mut p{*count=None;}
    b.bb_set(parent,0,-99.);assert!(b.run_casting_cleanup_op(&cx,&p));assert_eq!(b.bb_get(parent,crate::nodes::BbRef::Rt(0)),Some(-99.));
    b.world.switch_side(a,Side::Neutral).unwrap();b.world.switch_side(z,Side::Neutral).unwrap();assert!(!b.run_casting_cleanup_op(&cx,&p));assert_eq!(b.bb_get(parent,crate::nodes::BbRef::Rt(0)),Some(0.));
}
#[derive(Default)]
struct StartFrames(Vec<(String,u32)>,Vec<(crate::attributes::AttrSet,Fp)>);
impl crate::event::Sink for StartFrames {
    const ENABLED:bool=true;
    fn emit(&mut self,event:&crate::event::Event,_:&[String]){
        if matches!(event.kind,crate::event::Kind::BuffAdd){if let crate::event::Payload::Buff(b)=&event.payload{self.0.push((b.key.clone(),event.frame));}}
        if let crate::event::Payload::Deploy{attrs,hp,..}=&event.payload{self.1.push((*attrs,*hp));}
    }
}
#[test]
fn deployment_observes_initialized_attributes_before_deferred_buff_start(){
    let mut b=field_with("char_122_beagle",1,44,StartFrames::default());
    let i=b.level.tiles.iter().enumerate().find(|(i,t)|t.buildable&1!=0&&b.op_at_cell[*i].is_none()).unwrap().0;
    b.cost=99;let u=b.deploy_squad_unit(0,Cell{row:i as i32/b.level.width,col:i as i32%b.level.width},Direction::Right,0);
    let id=buff_for_pending(&b,u,"beagle_t_1");assert!(b.buffs.pending_starts.contains(&id));
    assert_eq!(b.sink.1.len(),1);assert_eq!(b.sink.1[0].0.get(crate::attributes::Attr::Def),b.world.attrs[u as usize].get(crate::attributes::Attr::Def));
    assert_eq!(b.sink.1[0].1,b.world.hp[u as usize]);
    assert!(b.sink.1[0].0.get(crate::attributes::Attr::Def)>b.ops[0].def);
    assert!(!b.sink.0.iter().any(|(key,_)|key=="beagle_t_1"));
}
fn buff_for_pending<S:crate::event::Sink>(b:&Battle<S>,u:u32,key:&str)->u32{
    *b.buffs.by_owner[u as usize].iter().find(|&&id|b.buffs.spec_of(id).key==key).unwrap()
}
#[test]
fn common_starts_at_716_talent_at_717_and_existing_time_tracks_accepted_ticks(){
    let s:Snapshot=serde_json::from_value(json!({"schema":crate::snapshot::SCHEMA,"stageId":"sub_02-03","levelId":"Obt/Main/level_sub_02-03","difficulty":"NORMAL","roguelikeInput":{"hp":3,"maxHp":3,"meta":{"seed":1}},"squad":[{"charId":"char_124_kroos","evolvePhase":1,"level":44,"mainSkillLvl":7,"skillIndex":0}]})).unwrap();
    let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&s,StartFrames::default(),false,BattleOpts::default()).unwrap();
    b.frame=716;b.play_time=Fp::from_int(716).div(Fp::from_int(30));b.cost=99;
    let i=b.level.tiles.iter().enumerate().find(|(i,t)|t.buildable&2!=0&&b.op_at_cell[*i].is_none()).unwrap().0;
    let u=b.deploy_squad_unit(0,Cell{row:i as i32/b.level.width,col:i as i32%b.level.width},Direction::Right,0);
    let crit=*b.buffs.by_owner[u as usize].iter().find(|&&id|b.buffs.spec_of(id).key=="kroos_t_1").unwrap();
    assert!(b.buffs.pending_starts.contains(&crit));assert_eq!(b.buffs.insts[crit as usize].existing_time,Fp::ZERO);
    assert!(b.sink.0.contains(&("kroos_common[effect]".into(),716)));assert!(!b.sink.0.iter().any(|(k,_)|k=="kroos_t_1"));
    // Changing world time without a Buff update must not age the native object.
    b.play_time+=Fp::from_int(10);assert_eq!(b.buffs.insts[crit as usize].existing_time,Fp::ZERO);
    b.frame=717;b.tick_buffs(u);assert!(b.sink.0.contains(&("kroos_t_1".into(),717)));assert_eq!(b.buffs.insts[crit as usize].existing_time,b.dt);
    b.buffs.insts[crit as usize].enabled=false;b.tick_buffs(u);assert!(!b.buffs.insts[crit as usize].enabled);assert_eq!(b.buffs.insts[crit as usize].existing_time,b.dt+b.dt,"disabled instances still accumulate accepted processed dt");
    let cx=crate::systems::nodes::Ctx{buff:Some(crit),source:Some(u),target:Some(u),..Default::default()};assert!(b.run_op(&cx,&crate::nodes::Op::BuffExistingTime{slot:0}));assert_eq!(b.bb_get(crit,crate::nodes::BbRef::Rt(0)),Some((b.dt+b.dt).as_f32()));
}
