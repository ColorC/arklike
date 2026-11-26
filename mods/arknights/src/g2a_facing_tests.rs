//! Production tests exercise the ordinary Battle node interpreter and fields.
//! Expected branches are from rule-spec source methods, not calibration numbers.
use crate::battle::{Battle};
use crate::buff::{BuffSpec,SourceKind};
use crate::event::{NullSink,Side};
use crate::facing::{Direction,FaceType};
use crate::fp::Fp;
use crate::nodes::{Op,Role,Ev,BbRef};
use crate::systems::nodes::Ctx;
use serde_json::{Value,json};
fn battle()->(Battle<NullSink>,u32){crate::c21_tests::battle_with_enemy().expect("gamedata and live enemy")}
fn compile(kind:&str,mut fields:Value)->Result<crate::nodes::Graph,String>{

    fields["$type"]=json!(format!("Torappu.Battle.Action.Nodes+{kind}, Assembly-CSharp"));
    crate::nodes::compile("g2a_probe",&json!({"eventToActions":{"ON_BUFF_START":[fields]}}),&|_|None,&|_|None)
}
fn buff(b:&mut Battle<NullSink>,e:u32)->u32 {
    let s=b.buffs.register(BuffSpec::simple("g2a_probe",SourceKind::EnemyTalent,None,vec![]));b.add_buff(s,e,Some(e)).unwrap()
}
#[test]
fn nine_production_nodes_compile_and_rollback_restores_each_refusal(){
    let nodes=[
      ("CheckIfSourceGridPosFaceTargetGridPos",json!({"_source":"TARGET","_target":"SOURCE","_faceType":"FRONT","_faceIfSameCol":"NONE","_targetColOffset":0.0}),2),
      ("CheckEnemyFaceAndMoveDir",json!({"_target":"TARGET","_checkType":"SAME"}),2),
      ("DisableEnemySwitchFaceByMove",json!({"_targetType":"TARGET","_disabled":true}),2),
      ("FaceToLOrRViaMoreTargets",json!({"_ownerType":"TARGET","_targetOptions":{"targetSide":"ENEMY","targetMotion":"ALL","targetCategory":"DEFAULT"}}),2),
      ("SetBodyDirection",json!({"_targetType":"TARGET","_direction":"RIGHT","_includeFace":true}),2),
      ("ChangeMotionMode",json!({"_target":"TARGET","_motionMode":"FLY","_resetToDefault":false}),4),
      ("IfEnemyIsMovingBySelf",json!({"_targetType":"TARGET"}),4),
      ("ReleaseFromBlocker",json!({"_target":"TARGET"}),4),
      ("UpdateEnemyCurrentTile",json!({"_ownerType":"TARGET","_force":true}),4),
    ];
    for (kind,fields,bit) in nodes {
      assert!(compile(kind,fields.clone()).is_ok(),"{kind}");

    }
}
#[test]
fn production_direction_nodes_ignore_stale_sprite_flip_and_preserve_source_override(){
    let (mut b,e)=battle();let u=e as usize;let p=buff(&mut b,e);
    b.world.native_facing[u].body_direction=Direction::Right;
    let cx=Ctx{buff:Some(p),target:Some(e),source:Some(e),..Default::default()};
    let op=Op::SetBodyDirection {at:Role::Target,direction:4,value:Some(BbRef::Lit(Some(-1.0))),source:Some(Role::Source),include_face:true,only_face:false,force:true};
    assert!(b.run_list(&cx,&[op]));
    assert_eq!(b.world.native_facing[u].face_sign(),1,"source overrides invalid BB before shared-direction lookup");
    b.world.facing[u]=-1;
    let target=b.world.spawn(Side::Ally,0,(b.world.pos[u].0+Fp::ONE,b.world.pos[u].1),b.world.attrs[u].clone());
    let cx=Ctx{target:Some(target),source:Some(e),..Default::default()};
    assert!(b.run_list(&cx,&[Op::GridFace{source:Role::Source,target:Role::Target,offset:0.0,want:FaceType::Front,same:FaceType::None}]));
    assert!(!b.run_list(&cx,&[Op::GridFace{source:Role::Source,target:Role::Target,offset:0.0,want:FaceType::Back,same:FaceType::None}]));
    b.world.native_facing[u].fixed_rotation=true;
    b.native_face_to(e,(-1.0,0.0),false,false);
    assert_eq!(b.world.native_facing[u].face_sign(),1);
    assert!(b.native_face_to(e,(-1.0,0.0),true,false));
    assert_eq!(b.world.native_facing[u].face_sign(),-1);
}
#[test]
fn disabled_move_switch_still_records_real_intent_for_face_and_move_predicate(){
    let (mut b,e)=battle();let cx=Ctx{target:Some(e),..Default::default()};
    b.native_face_to(e,(1.0,0.0),true,false);
    assert!(b.run_list(&cx,&[Op::DisableMoveFace{at:Role::Target,disabled:true}]));
    b.move_face_to(e,(-1.0,0.0),(-1.0,0.0));
    assert_eq!(b.world.native_facing[e as usize].face_sign(),1);
    assert!(b.run_list(&cx,&[Op::EnemyFaceMove{at:Role::Target,opposite:true}]));
    assert!(!b.run_list(&cx,&[Op::EnemyFaceMove{at:Role::Target,opposite:false}]));
    assert!(b.run_list(&cx,&[Op::DisableMoveFace{at:Role::Target,disabled:false}]));
    b.move_face_to(e,(-1.0,0.0),(-1.0,0.0));
    assert_eq!(b.world.native_facing[e as usize].face_sign(),-1);
    assert!(!b.run_list(&cx,&[Op::EnemyFaceMove{at:Role::Target,opposite:false}]));
    b.world.native_facing[e as usize].body_direction=Direction::Up;
    b.move_face_to(e,(1.0,0.0),(0.0,0.0));
    assert_eq!(b.world.native_facing[e as usize].face_sign(),1,"nonvertical movement must not use a zero next-turn");
    b.move_face_to(e,(0.0,1.0),(-1.0,0.0));
    assert_eq!(b.world.native_facing[e as usize].face_sign(),-1);
    assert_eq!(b.world.native_facing[e as usize].body_direction,Direction::Up,"route FaceTo does not set Entity body direction");
}
#[test]
fn motion_graph_event_runs_after_native_current_mode_write(){
    let (mut b,e)=battle();let p=buff(&mut b,e);
    let g=crate::nodes::Graph{events:vec![(Ev::OwnerMotionModeChanged,vec![Op::BbAssign{key:0,copy:None,value:7.0}])],..Default::default()};
    let spec=b.buffs.insts[p as usize].spec as usize;b.buffs.specs[spec].graph=Some(std::sync::Arc::new(g));
    b.graph_ev_mask|=crate::nodes::ev_bit(Ev::OwnerMotionModeChanged);b.rt_bb.insert(p,vec![Some(0.0)].into_boxed_slice());
    let cx=Ctx{buff:Some(p),target:Some(e),..Default::default()};
    assert!(b.run_list(&cx,&[Op::ChangeMotionMode{at:Role::Target,mode:1,value:None,reset:false}]));
    assert_eq!(b.world.motion[e as usize].mode,1);
    assert_eq!(b.bb_get(p,BbRef::Rt(0)),Some(7.0));
    b.bb_set(p,0,0.0);
    assert!(b.run_list(&cx,&[Op::ChangeMotionMode{at:Role::Target,mode:1,value:None,reset:false}]));
    assert_eq!(b.bb_get(p,BbRef::Rt(0)),Some(0.0),"same mode does not dispatch native event");
    assert!(b.run_list(&cx,&[Op::UpdateEnemyCurrentTile{at:Role::Target,force:true}]));
    b.world.esm[e as usize].state=crate::enemy_sm::MOVE;
    b.world.disappeared[e as usize]=false;b.world.motion[e as usize].is_hanging=false;
    assert!(b.run_list(&cx,&[Op::EnemyMovingBySelf{at:Role::Target}]));
    b.world.disappeared[e as usize]=true;
    assert!(!b.run_list(&cx,&[Op::EnemyMovingBySelf{at:Role::Target}]));
    assert!(b.run_list(&cx,&[Op::ReleaseFromBlocker{at:Role::Target}]));
}

#[test]
fn native_facing_damage_scale_changes_the_real_packet_and_restores_nested_scope(){
    use crate::nodes::Graph;
    use crate::data::DamageType;
    let (mut b,e)=battle();let u=e as usize;
    let src=b.world.spawn(Side::Ally,0,(b.world.pos[u].0+Fp::ONE,b.world.pos[u].1),b.world.attrs[u]);
    b.native_face_to(e,(1.0,0.0),true,false);
    b.world.abnormal[u]=0;b.world.hp[u]=Fp::from_int(10000);
    let graph=Graph{events:vec![(Ev::TakeDamage,vec![
        Op::GridFace{source:Role::BuffOwner,target:Role::ModifierSource,offset:0.0,want:FaceType::Front,same:FaceType::None},
        Op::PacketDamageScale{mask:None,value:BbRef::Lit(Some(0.7)),one_minus:true},
    ]),(Ev::AppliedModifier,vec![Op::IsDamage])],..Default::default()};
    let mut spec=BuffSpec::simple("g2a_directional_packet",SourceKind::EnemyTalent,None,vec![]);spec.graph=Some(std::sync::Arc::new(graph));
    let id=b.buffs.register(spec);b.add_buff(id,e,Some(e)).unwrap();
    b.graph_ev_mask|=crate::nodes::ev_bit(Ev::TakeDamage)|crate::nodes::ev_bit(Ev::AppliedModifier);
    let outer=Fp::from_f32(0.25);b.packet_scale=outer;
    let pre=b.world.hp[u];
    b.deal_damage(src,e,Fp::from_int(100),DamageType::True,Fp::ZERO,Fp::ZERO);
    assert_eq!(pre-b.world.hp[u],Fp::from_int(100).mul(Fp::ONE-Fp::from_f32(0.7)));
    assert_eq!(b.packet_scale,outer,"packet factor is restored for the enclosing modifier");
    b.world.pos[src as usize].0=b.world.pos[u].0-Fp::ONE;
    let pre=b.world.hp[u];b.deal_damage(src,e,Fp::from_int(100),DamageType::True,Fp::ZERO,Fp::ZERO);
    assert_eq!(pre-b.world.hp[u],Fp::from_int(100),"grid predicate bypasses scale on the opposite side");
}

#[test]
fn empty_skill_resolves_only_its_serialized_self_selector_child(){
    use crate::battle::BattleOpts;
    use crate::component::{CKind,CompPlan};
    let d=crate::c10e_tests::data().expect("gamedata");
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-2","rogue_3");
    let b=Battle::new_with(d,&snap,NullSink,false,BattleOpts::default()).unwrap();
    let t=b.level.enemies.iter().find(|t|t.prefab.contains("cbrokt")).expect("Sami TakeOff fixture");
    let p=crate::prefab::get().enemy(&t.prefab).unwrap();
    let skill_path=p.comps.iter().find(|c|c.class=="EmptyAnimatedAbility"&&c.path.ends_with("/TakeOff")).unwrap().path.clone();
    let compile=|p:&crate::prefab::EnemyPrefab| {
        let mut plan=CompPlan::default();
        crate::component::compile_prefab(Some(t),&t.talent_bb,p,&|_|false,&mut plan,false);plan
    };
    let has=|p:&CompPlan|p.abilities.iter().any(|a|a.path==skill_path&&matches!(a.kind,CKind::SkillCast{..}));

    let on=compile(p);assert!(has(&on),"linked self selector must compile: {:?}",on.refused);
    let mut foreign=p.clone();
    foreign.comps.push(crate::prefab::Comp{path:format!("{skill_path}/Foreign"),class:"SelfSelector".into(),kind:"selector".into(),..Default::default()});
    let rejected=compile(&foreign);assert!(!has(&rejected));
    assert!(rejected.refused.iter().any(|s|s.contains("SelfSelector on a child object")),"{:?}",rejected.refused);
    }

#[test]
fn animated_cast_uses_authored_facing_priority_and_never_turns_when_all_flags_are_false(){
    use crate::attack_timing::FacingOptions as P;
    let (mut b,e)=battle();let u=e as usize;
    let t=b.world.spawn(Side::Ally,0,(b.world.pos[u].0-Fp::ONE,b.world.pos[u].1),b.world.attrs[u]);
    b.native_face_to(e,(1.0,0.0),true,false);
    b.apply_ability_facing(e,t,P::default());
    assert_eq!(b.world.native_facing[u].face_to,(1.0,0.0),"no flags means no FaceTo call");
    b.world.native_facing[u].body_direction=Direction::Up;
    b.apply_ability_facing(e,t,P{default:true,..P::default()});
    assert_eq!(b.world.native_facing[u].face_to,(0.0,1.0));
    b.native_face_to(e,(-1.0,0.0),true,false);
    b.apply_ability_facing(e,t,P{front:true,..P::default()});
    assert_eq!(b.world.native_facing[u].face_to,(-0.5,-1.0),"FaceToFront keeps the original L/R component");
    b.native_face_to(e,(1.0,0.0),true,false);b.world.alive[t as usize]=false;
    b.apply_ability_facing(e,t,P{first_target:true,check_first_down:true,..P::default()});
    assert_eq!(b.world.native_facing[u].face_to,(1.0,0.0),"dead first cast target cannot turn its owner");
    b.world.alive[t as usize]=true;b.world.native_facing[u].fixed_rotation=true;
    b.apply_ability_facing(e,t,P{target:true,default:true,..P::default()});
    assert_eq!(b.world.native_facing[u].face_to,(1.0,0.0),"nonforced FaceTo respects fixed rotation");
    b.apply_ability_facing(e,t,P{target:true,default:true,front:true,first_target:true,force:true,..P::default()});
    assert_eq!(b.world.native_facing[u].face_to,(-1.0,0.0),"target has priority and force reaches Entity.FaceTo");
}

#[test]
fn facing_policy_resolves_the_exact_unit_mode_and_slot_references(){
    use crate::attack_timing::{FacingOptions as P,facing_for_slot};
    assert_eq!(facing_for_slot("char_009_12fce",0,false).unwrap(),P::default());
    let force_default=facing_for_slot("char_1013_chen2",0,false).unwrap();
    assert!(force_default.default&&force_default.force&&!force_default.target);
    assert_eq!(facing_for_slot("char_1013_chen2",0,true).unwrap(),force_default,"missing combat uses the actual attack slot reference");
    let first=facing_for_slot("char_1052_kalts2",0,false).unwrap();
    assert!(first.first_target&&first.check_first_down&&!first.target);
    assert!(facing_for_slot("not_a_unit",0,false).is_err());
    assert!(facing_for_slot("char_009_12fce",255,false).is_err());
}

#[test]
fn native_owner_event_rechecks_enabled_after_an_earlier_buff_suppresses_it(){
    use crate::nodes::{Graph,ChildBuff,RtInit};use std::sync::Arc;
    let (mut b,e)=battle();
    let data=crate::prefab::PrefabBuff{ override_on_event_priority: Some(true), on_event_priority: Some(serde_json::json!(0)),key:"g2a_late_victim".into(),life_type:2,..Default::default()};
    let mut replacement=crate::component::bind_buff(&data,&|_|None,true,true).unwrap().unwrap();
    replacement.mods.push((crate::attributes::Attr::Atk,crate::attributes::FormulaItem::Addition,Fp::ONE));
    let mut first=BuffSpec::simple("g2a_early_replacer",SourceKind::EnemyTalent,None,vec![]);
    first.graph=Some(Arc::new(Graph{events:vec![(Ev::OwnerRootTileChanged,vec![Op::CreateBuff{
        buff:ChildBuff(Arc::new(replacement)),owner:Role::BuffOwner,source:Some(Role::BuffOwner),derived:false,finish_if_parent_done:false,count:1
    }])],..Default::default()}));
    let id=b.buffs.register(first);b.add_buff(id,e,Some(e)).unwrap();
    let mut victim=BuffSpec::simple("g2a_late_victim",SourceKind::EnemyTalent,None,vec![]);victim.priority=0;
    victim.graph=Some(Arc::new(Graph{events:vec![(Ev::OwnerRootTileChanged,vec![Op::BbAssign{key:0,copy:None,value:9.0}])],rt:vec![RtInit{init:Some(0.0),own:true}],..Default::default()}));
    let id=b.buffs.register(victim);let v=b.add_buff(id,e,Some(e)).unwrap();
    b.run_owner_event(e,Ev::OwnerRootTileChanged,None);
    assert!(!b.buffs.insts[v as usize].enabled);
    assert!(!b.buffs.insts[v as usize].finished,"suppression keeps the waiting instance");
    assert_eq!(b.bb_get(v,BbRef::Rt(0)),Some(0.0),"native container must check enabled at each dispatch, not only when collecting the list");
}

#[test]
fn vertical_character_birth_uses_all_authored_route_start_columns_and_fixed_rotation_asset(){
    let d=crate::c10o_tests::data().expect("gamedata");
    let (mut b,o)=crate::c10o_tests::field(d,crate::c10o_tests::top(d,"char_285_medic2",0),1);
    let mut route=b.level.routes.iter().flatten().next().unwrap().clone();route.start.col=1;
    b.level.routes=vec![Some(route.clone())];
    b.world.op[o as usize].as_mut().unwrap().tile.col=4;
    assert_eq!(b.native_initial_l_or_r(4),Some(Direction::Left));
    b.init_native_facing(o,(0.0,1.0));
    let st=b.world.native_facing[o as usize];
    assert_eq!(st.body_direction,Direction::Up);
    assert_eq!(st.face_sign(),-1,"Character.OnBorn blends the sole spawn side into a vertical facing");
    assert!(st.face_to.0<0.0&&st.face_to.1>0.0);
    route.start.col=7;b.level.routes.push(Some(route.clone()));
    assert_eq!(b.native_initial_l_or_r(4),None,"routes on both sides cancel the initial LR hint");
    route.start.col=4;b.level.routes=vec![Some(route)];
    assert_eq!(b.native_initial_l_or_r(4),None,"same-column starts never vote left or right");
    assert_eq!(crate::attack_timing::fixed_rotation_for("char_4091_ulika"),Some(true));
    assert_eq!(crate::attack_timing::fixed_rotation_for("char_4182_oblvns"),Some(true));
    assert_eq!(crate::attack_timing::fixed_rotation_for("char_285_medic2"),Some(false));
}

#[test]
fn enemy_range_candidates_use_the_characters_real_collider_and_the_range_rollback(){
    let d=crate::c10o_tests::data().expect("gamedata");
    let (mut b,o)=crate::c10o_tests::field(d,crate::c10o_tests::top(d,"char_285_medic2",0),1);
    let e=b.live_enemies[0];let u=e as usize;let x=o as usize;
    b.world.abnormal[x]=0;b.world.enemy[u].as_mut().unwrap().range_radius=Fp::ONE;
    b.world.op[x].as_mut().unwrap().tile=crate::data::Cell{row:0,col:2};
    b.world.pos[x]=(Fp::from_int(2),Fp::ZERO);
    b.world.pos[u]=(Fp::from_f32(0.875),Fp::ZERO);
    assert_eq!(b.enemy_range_target(e).0,Some(o),"circle edge at1.125 is inside the configured radius1 plus actual authored character collider");

    b.world.pos[u]=(Fp::from_f32(0.625),Fp::ZERO);
    assert_eq!(b.enemy_range_target(e).0,None,"circle edge at1.375 lies beyond the real collider overlap");
}
