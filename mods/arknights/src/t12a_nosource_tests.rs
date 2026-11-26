//! Native NoSourceDamage flags3/4; same shared HP settlement for every asset.
use crate::battle::{ Battle, BattleOpts};
use crate::buff::{BuffSpec, BuffUid, SourceKind};
use crate::c10o_tests::{data, field, top, B};
use crate::data::DamageType;
use crate::fp::Fp;
use crate::nodes::{BbRef, Ev, Graph, Op, RtInit};
use crate::systems::damage::{DAMAGE_UNDEADABLE, DAMAGE_WITHOUT_MODIFY};
use crate::systems::nodes::Ctx;
use crate::world::Uid;
use serde_json::{json, Value};
fn actors() -> (B,Uid,Uid) {
    let d=data().expect("gamedata");
    let (mut b,op)=field(d,top(d,"char_102_texas",0),1);
    let e=b.live_enemies[0];
    b.world.abnormal[op as usize]=0;
    (b,e,op)
}
fn attach(b:&mut B,owner:Uid,key:&str,ev:Ev,ops:Vec<Op>)->BuffUid {
    let mut spec=BuffSpec::simple(key,SourceKind::Talent,None,vec![]);
    let g=Graph{events:vec![(ev,ops)],rt_keys:vec!["n".into()],rt:vec![RtInit{init:Some(0.0),own:true}],..Default::default()};
    b.graph_ev_mask|=g.ev_mask();spec.graph=Some(std::sync::Arc::new(g));
    let spec=b.buffs.register(spec);b.add_buff(spec,owner,Some(owner)).unwrap()
}
fn count()->Op{Op::BbAdd{key:BbRef::Rt(0),add:None,addition:1,max:None,out:0,float:false}}
fn scale(v:f32)->Op{Op::PacketDamageScale{mask:None,value:BbRef::Lit(Some(v)),one_minus:false}}
fn packet(undeadable:bool,without_modify:bool)->Op {
    Op::NoSourceDamageConfigured {attack_type: Some(crate::damage_context::SourceAttackType::BUFF),value:Fp::from_int(10),dtype:DamageType::True,ignore_for_sp:true,
        skip:false,environment:false,undeadable,without_modify}
}
fn raw_node()->Value {
    json!({"$type":"Torappu.Battle.Action.Nodes+NoSourceDamage, Assembly-CSharp","_attackType":"BUFF",
        "_damageKey":"damage","_damageType":"PURE","_damageWithoutModify":false,"_ignoreForSp":true,
        "_isUndeadable":false,"_isEnvDamage":false,"_instantKillLikeDamage":false,"_isNotChangeableValue":false,
        "_modifierKey":"","_ignoreCancelReasonMask":"NONE","_multiplierByKey":false})
}
fn compile(node:Value)->Result<Graph,String> {
    crate::nodes::compile("ns",&json!({"eventToActions":{"ON_BUFF_TRIGGER":[node]}}),&|k|(k=="damage").then_some(10.0),&|_|None)
}
#[test]
fn flags_compile_independently_and_other_unhosted_fields_stay_rejected() {
    for (undead,without) in [(false,false),(true,false),(false,true),(true,true)] {
        let mut n=raw_node();n["_isUndeadable"]=json!(undead);n["_damageWithoutModify"]=json!(without);
        let g=compile(n.clone()).unwrap();
        assert!(matches!(g.ops(Ev::BuffTrigger).unwrap(),[Op::NoSourceDamageConfigured{skip:false,undeadable,without_modify,..}] if *undeadable==undead && *without_modify==without));
        }
    for field in ["_instantKillLikeDamage","_isNotChangeableValue"] {
        let mut n=raw_node();n[field]=json!(true);assert!(compile(n).unwrap_err().contains(field));
    }
    }
#[test]
fn nonlethal_packet_floors_before_hpzero_and_does_not_protect_the_next_packet() {
    let(mut b,_,dst)=actors();b.world.hp[dst as usize]=Fp::from_int(5);
    let zero=attach(&mut b,dst,"hpzero",Ev::BeforeTrySetHpZero,vec![count()]);
    let before=attach(&mut b,dst,"before_flag",Ev::BeforeApplyingModifier,vec![Op::FilterSharedFlag{mask:DAMAGE_UNDEADABLE},count()]);
    let after=attach(&mut b,dst,"after_flag",Ev::AppliedModifier,vec![Op::FilterSharedFlag{mask:DAMAGE_UNDEADABLE},count()]);
    b.sink.out.clear();let cx=Ctx{target:Some(dst),..Default::default()};
    assert!(b.run_list(&cx,&[packet(true,false)]));
    assert_eq!(b.world.hp[dst as usize],Fp::ONE);assert!(b.world.alive[dst as usize]);
    assert_eq!(b.world.abnormal[dst as usize]&crate::buff::ABN_UNDEADABLE,0);
    assert_eq!(b.bb_get(zero,BbRef::Rt(0)),Some(0.0));
    assert_eq!(b.bb_get(before,BbRef::Rt(0)),Some(1.0));assert_eq!(b.bb_get(after,BbRef::Rt(0)),Some(1.0));
    let events=crate::c10o_tests::events(&b);let hit=events.iter().find(|v|v["kind"]=="damage_settle").unwrap();
    assert_eq!(hit["logic"]["stages"]["hp_damage"],json!(4.0));assert_eq!(hit["logic"]["stages"]["after_fragile_protect"],json!(10.0));
    assert!(b.run_list(&cx,&[packet(false,false)]));assert!(!b.world.alive[dst as usize]);
    assert_eq!(b.bb_get(zero,BbRef::Rt(0)),Some(1.0));
}
#[test]
fn cancelled_nonlethal_damage_never_raises_low_hp_or_loses_take_callbacks() {
    let(mut b,_,dst)=actors();
    let take=attach(&mut b,dst,"cancel_take",Ev::TakeDamage,vec![count()]);
    b.world.hp[dst as usize]=Fp::from_ratio(1,2);b.world.abnormal[dst as usize]|=crate::buff::ABN_INVINCIBLE;
    assert!(!b.run_list(&Ctx{target:Some(dst),..Default::default()},&[packet(true,false)]));
    assert_eq!(b.world.hp[dst as usize],Fp::from_ratio(1,2));assert_eq!(b.bb_get(take,BbRef::Rt(0)),Some(1.0));
}
#[test]
fn without_modify_is_a_shared_flag_and_does_not_skip_the_native_event_chain() {
    for legacy in [0] {
        let(mut b,_,dst)=actors();b.world.hp[dst as usize]=Fp::from_int(100);
        let before=attach(&mut b,dst,"without_before",Ev::BeforeApplyingModifier,vec![Op::FilterSharedFlag{mask:DAMAGE_WITHOUT_MODIFY},count()]);
        let take=attach(&mut b,dst,"without_take",Ev::TakeDamage,vec![scale(0.5),count()]);
        assert!(b.run_list(&Ctx{target:Some(dst),..Default::default()},&[packet(false,true)]));

    }
    assert_eq!(crate::trap_runtime::shared_flag("DAMAGE_IS_UNDEADABLE_THIS_TIME"),Some(8));
    assert_eq!(crate::trap_runtime::shared_flag("DAMAGE_WITHOUT_MODIFY"),Some(16));
}
#[test]
fn all_bleeding_assets_bind_full_graph_and_keep_duration_and_trigger() {
    for key in ["enemy_1270_nhstlk","enemy_1270_nhstlk_2","enemy_15011_dqnhst"] {
        let p=&crate::prefab::get().enemies[key];let pb=&p.comps.iter().find(|c|c.class=="MeleeAttack").unwrap().buffs["_activeBuffs"][0];
        let cb=crate::component::bind_buff(pb,&|k| match k {"duration"=>Some(30.0),"bleeding_damage"=>Some(10.0),_=>None},false,true).unwrap().unwrap();
        assert_eq!(cb.life,Some(Fp::from_int(30)));
        let g=cb.graph.as_ref().unwrap();assert!(g.ops(Ev::ApplyingModifier).is_some());
        assert!(matches!(g.ops(Ev::BuffTrigger).unwrap(),[Op::NoSourceDamageConfigured{undeadable:true,dtype:DamageType::Magical,..}]));
        let(mut b,src,dst)=actors();b.world.hp[dst as usize]=Fp::from_int(5);
        let spec=crate::systems::components::spec_of(&cb,SourceKind::EnemyTalent,&mut b.programs);
        b.graph_ev_mask |= g.ev_mask();
        let spec=b.buffs.register(spec);let id=b.add_buff(spec,dst,Some(src)).unwrap();
        for _ in 0..65 {b.tick_buffs(dst);b.play_time+=b.dt;}
        assert_eq!(b.world.hp[dst as usize],Fp::ONE,"actual magical periodic packet stops at1");
        b.heal_ex(Some(dst),dst,Fp::from_int(20),false);assert!(b.buffs.insts[id as usize].finished);
        let hp=b.world.hp[dst as usize];for _ in 0..65 {b.tick_buffs(dst);b.play_time+=b.dt;}
        assert_eq!(b.world.hp[dst as usize],hp,"full native template is removed by heal event");
    }
}
#[test]
fn real_level_melee_slot_applies_full_bleeding_before_its_packet() {
    let d=crate::c10e_tests::data().unwrap();let mut s=crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_2-6","rogue_2");
    s.squad=vec![top(d,"char_102_texas",0)];
    let init=Battle::new(d,&s,crate::event::NullSink,false).unwrap();s.deploy_script=crate::sweep::auto_deploy(&init.level,&init.ops);
    let mut b=Battle::new_with(d,&s,crate::event::JsonlSink::new(Vec::new()),false,BattleOpts::default()).unwrap();
    b.cost=999;b.frame=b.deploy_queue.front().unwrap().tick;b.phase_player_input();let op=b.live_ops[0];
    for _ in 0..90 {b.tick();}
    let ti=b.level.enemies.iter().position(|t|t.prefab=="enemy_1270_nhstlk").unwrap();
    let (wave,frag,action)=b.level.waves.iter().enumerate().find_map(|(wi,w)|w.fragments.iter().enumerate().find_map(|(fi,f)|f.actions.iter().position(|a|a.ty==0&&a.enemy==Some(ti)).map(|ai|(wi,fi,ai)))).unwrap();
    b.execute_action(crate::systems::scheduler::Entry{wave_start:Some(b.play_time),time:Fp::ZERO,frag_start:Fp::ZERO,wave,frag,action,k:0});
    let e=*b.live_enemies.iter().find(|&&e|b.world.enemy[e as usize].unwrap().template as usize==ti).unwrap();
    let path=b.sm_modes[ti][0].combat_own.as_ref().unwrap().path.clone();let specs=b.comp_normal_attack_buffs(e,&path);
    assert!(!specs.is_empty(),"{:?}",b.level.enemies[ti].comp.refused);
    b.world.hp[op as usize]=Fp::from_int(10000);b.world.abnormal[op as usize]=0;b.sink.out.clear();
    b.enemy_strike_hit_with_buffs(e,op,0,false,DamageType::Physical,crate::systems::combat::EnemyProj::Key(None),false,Some(specs.clone()));
    let id=*b.buffs.by_owner[op as usize].iter().find(|&&i|specs.contains(&b.buffs.insts[i as usize].spec)).unwrap();
    let events=crate::c10o_tests::events(&b);let added=events.iter().position(|v|v["kind"]=="buff_add"&&v["logic"]["buff_key"]=="enemy_nhstlk_talent").unwrap();
    let hit=events.iter().position(|v|v["kind"]=="damage_settle"&&v["src"]["uid"].as_u64()==Some(e as u64)).unwrap();assert!(added<hit);
    b.heal_ex(Some(op),op,Fp::ONE,false);assert!(b.buffs.insts[id as usize].finished);
}
