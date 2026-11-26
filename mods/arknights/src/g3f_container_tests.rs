//! Actual Battle owner event dispatch with native container enabled explicitly.
use crate::{buff::{BuffSpec,SourceKind}, fp::Fp, nodes::{Ev,Graph,Op,Role}};
use std::sync::Arc;
fn spec(key:&str, priority:i32, ops:Vec<Op>) -> BuffSpec {
    let mut s=BuffSpec::simple(key,SourceKind::EnemyTalent,None,vec![]);
    s.override_key.clear(); s.on_event_priority=priority;
    s.graph=Some(Arc::new(Graph{events:vec![(Ev::OwnerBlockeeChanged,ops)],..Default::default()})); s
}
#[test]
fn g3f_container_priority_and_stable_equal_order_have_hp_effect() {
    let (mut b,e)=crate::c21_tests::battle_with_enemy().expect("references required");
    b.buffs.native_event_iteration=true;
    let low=b.buffs.register(spec("low",-1,vec![Op::NoSourceDamage{value:Fp::ONE,ignore_for_sp:true}]));
    let high=b.buffs.register(spec("high",5,vec![Op::HealViaMaxHpRatio{at:Role::BuffOwner,ratio:Fp::ONE,force:true,skip_events:true}]));
    let equal=b.buffs.register(spec("equal",5,vec![Op::NoSourceDamage{value:Fp::ONE,ignore_for_sp:true}]));
    b.add_buff(low,e,Some(e)); b.add_buff(high,e,Some(e)); b.add_buff(equal,e,Some(e));
    b.world.hp[e as usize]=Fp::from_int(2);
    b.run_owner_event(e,Ev::OwnerBlockeeChanged,None);
    assert_eq!(b.world.hp[e as usize],b.world.stats[e as usize].max_hp-Fp::from_int(2));
}
#[test]
fn g3f_container_same_owner_nested_dispatch_and_contains_use_outer_cache() {
    let (mut b,e)=crate::c21_tests::battle_with_enemy().expect("references required");
    b.buffs.native_event_iteration=true;
    let guard=b.buffs.owner_event_iter(e);
    let s=b.buffs.register(spec("nested_new",3,vec![Op::NoSourceDamage{value:Fp::ONE,ignore_for_sp:true}]));
    let id=b.add_buff(s,e,Some(e)).unwrap();
    let pre=b.world.hp[e as usize];
    assert!(!b.buffs.contains_enabled(e,"nested_new",None));
    assert!(!b.buffs.contains_enabled(e,"nested_new",Some(e)));
    b.run_owner_event(e,Ev::OwnerBlockeeChanged,None);
    assert_eq!(b.world.hp[e as usize],pre);
    drop(guard);
    assert!(b.buffs.contains_enabled(e,"nested_new",Some(e)));
    b.run_owner_event(e,Ev::OwnerBlockeeChanged,None);
    assert_eq!(b.world.hp[e as usize],pre-Fp::ONE);
    b.buffs.insts[id as usize].enabled=false;
    b.run_owner_event(e,Ev::OwnerBlockeeChanged,None);
    assert_eq!(b.world.hp[e as usize],pre-Fp::ONE);
}

#[test]
fn g3f_container_callback_create_nested_damage_and_contains_share_outer_cache() {
    use crate::nodes::{BbRef,ChildBuff,RtInit};
    let (mut b,e)=crate::c21_tests::battle_with_enemy().expect("references required");
    b.buffs.native_event_iteration=true;
    b.graph_ev_mask |= crate::nodes::ev_bit(Ev::TakeDamage);
    let input=crate::prefab::PrefabBuff{key:"callback_child".into(),template:"empty".into(),
        life_type:2,disable_override:true,override_on_event_priority:Some(true),
        on_event_priority:Some(serde_json::json!("DEFAULT")),..Default::default()};
    let mut child=crate::component::bind_buff(&input,&|_|None,true,true).unwrap().unwrap();
    child.graph=Some(Arc::new(Graph{events:vec![(Ev::TakeDamage,vec![Op::BbAssign{key:0,copy:None,value:9.0}])],
        rt:vec![RtInit{init:Some(0.0),own:true}],..Default::default()}));
    let mut parent=spec("callback_parent",1000,vec![
        Op::CreateBuff{buff:ChildBuff(Arc::new(child)),owner:Role::BuffOwner,source:None,
            derived:false,finish_if_parent_done:false,count:1},
        Op::CheckContainsBuff{at:Role::BuffOwner,keys:vec!["callback_child".into()],all:true,source:None},
        Op::IfNot,Op::BbAssign{key:0,copy:None,value:7.0},
        Op::NoSourceDamage{value:Fp::ONE,ignore_for_sp:true}]);
    Arc::make_mut(parent.graph.as_mut().unwrap()).rt=vec![RtInit{init:Some(0.0),own:true}];
    let s=b.buffs.register(parent);let parent=b.add_buff(s,e,Some(e)).unwrap();
    b.run_owner_event(e,Ev::OwnerBlockeeChanged,None);
    let child=b.buffs.by_owner[e as usize].iter().copied().find(|&id|b.buffs.spec_of(id).key=="callback_child").unwrap();
    assert_eq!(b.bb_get(parent,BbRef::Rt(0)),Some(7.0),"Contains during callback must not see new child");
    assert_eq!(b.bb_get(child,BbRef::Rt(0)),Some(0.0),"nested TakeDamage must reuse outer cache");
    assert!(b.buffs.contains_enabled(e,"callback_child",Some(e)));
    b.run_owner_event(e,Ev::TakeDamage,None);
    assert_eq!(b.bb_get(child,BbRef::Rt(0)),Some(9.0),"next outer event refreshes cache");
}
#[test]
fn g3f_container_death_during_tick_releases_scope_before_next_outer_event() {
    let (mut b,e)=crate::c21_tests::battle_with_enemy().expect("references required");
    b.buffs.native_event_iteration=true;
    let mut killer=spec("tick_death",1000,vec![]);
    killer.graph=Some(Arc::new(Graph{events:vec![(Ev::BuffTrigger,vec![Op::NoSourceDamage{
        value:b.world.stats[e as usize].max_hp.mul(Fp::from_int(2)),ignore_for_sp:true}])],
        trigger:Some((Fp::ZERO,Fp::ONE)),..Default::default()}));
    let s=b.buffs.register(killer); b.add_buff(s,e,Some(e)); b.tick_buffs(e);
    assert!(!b.world.alive[e as usize]);
    // Revive only this test carrier, then use ordinary AddBuff and event APIs.
    b.world.alive[e as usize]=true;b.world.hp[e as usize]=b.world.stats[e as usize].max_hp;
    let s=b.buffs.register(spec("after_death",-1000,vec![Op::NoSourceDamage{value:Fp::ONE,ignore_for_sp:true}]));
    b.add_buff(s,e,Some(e)).unwrap();
    assert!(b.buffs.contains_enabled(e,"after_death",Some(e)));
    let pre=b.world.hp[e as usize];b.run_owner_event(e,Ev::OwnerBlockeeChanged,None);
    assert_eq!(b.world.hp[e as usize],pre-Fp::ONE);
}

#[test]
fn g3f_container_callback_finish_promotes_later_member_before_fresh_dispatch() {
    let (mut b,e)=crate::c21_tests::battle_with_enemy().expect("references required");
    b.buffs.native_event_iteration=true;
    let mut later=spec("waiting_member",0,vec![Op::NoSourceDamage{value:Fp::ONE,ignore_for_sp:true}]);
    later.override_key="fresh_group".into();later.priority=1;
    let mut first=spec("finishing_incumbent",1000,vec![Op::FinishBuff]);
    first.override_key="fresh_group".into();first.priority=2;
    let later=b.buffs.register(later);let first=b.buffs.register(first);
    let later=b.add_buff(later,e,Some(e)).unwrap();let first=b.add_buff(first,e,Some(e)).unwrap();
    assert!(!b.buffs.insts[later as usize].enabled);
    let pre=b.world.hp[e as usize];b.run_owner_event(e,Ev::OwnerBlockeeChanged,None);
    assert!(b.buffs.insts[first as usize].finished);
    assert!(b.buffs.insts[later as usize].enabled);
    assert_eq!(b.world.hp[e as usize],pre-Fp::ONE,"fresh check includes a newly enabled member from cached membership");
}
#[test]
fn g3f_container_finished_later_member_is_skipped_and_finish_sweep_is_inverse() {
    let (mut b,e)=crate::c21_tests::battle_with_enemy().expect("references required");
    b.buffs.native_event_iteration=true;
    let mut parent=spec("finish_derived_parent",1000,vec![Op::FinishDerivedBuff]);
    Arc::make_mut(parent.graph.as_mut().unwrap()).events.push((Ev::BuffFinish,vec![Op::NoSourceDamage{value:Fp::ONE,ignore_for_sp:true}]));
    let mut later=spec("finish_derived_later",0,vec![Op::NoSourceDamage{value:Fp::ONE,ignore_for_sp:true}]);
    Arc::make_mut(later.graph.as_mut().unwrap()).events.push((Ev::BuffFinish,vec![Op::HealViaMaxHpRatio{at:Role::BuffOwner,ratio:Fp::ONE,force:true,skip_events:true}]));
    let parent=b.buffs.register(parent);let later=b.buffs.register(later);
    let parent=b.add_buff(parent,e,Some(e)).unwrap();let later=b.add_buff(later,e,Some(e)).unwrap();
    b.derived_buffs.insert(parent,vec![later]);
    let pre=b.world.hp[e as usize];b.run_owner_event(e,Ev::OwnerBlockeeChanged,None);
    assert!(b.buffs.insts[later as usize].finished);assert_eq!(b.world.hp[e as usize],pre);
    b.remove_buff(parent,"test_finish_sweep");
    b.flush_finished_buffs_native(e);
    assert_eq!(b.world.hp[e as usize],b.world.stats[e as usize].max_hp-Fp::ONE,"inverse sweep calls low heal before high damage");
}

#[test]
fn g3f_container_callback_add_override_disables_later_cached_member() {
    use crate::nodes::ChildBuff;
    let (mut b,e)=crate::c21_tests::battle_with_enemy().expect("references required");
    b.buffs.native_event_iteration=true;
    let input=crate::prefab::PrefabBuff{key:"callback_suppressor".into(),template:"empty".into(),
        life_type:2,override_key:"disable_group".into(),override_on_event_priority:Some(true),
        on_event_priority:Some(serde_json::json!("DEFAULT")),..Default::default()};
    let mut child=crate::component::bind_buff(&input,&|_|None,true,true).unwrap().unwrap();
    child.mods=vec![(crate::attributes::Attr::Atk,crate::attributes::FormulaItem::Addition,Fp::ONE)];
    let parent=spec("disable_parent",1000,vec![Op::CreateBuff{buff:ChildBuff(Arc::new(child)),
        owner:Role::BuffOwner,source:None,derived:false,finish_if_parent_done:false,count:1}]);
    let mut victim=spec("disable_victim",0,vec![Op::NoSourceDamage{value:Fp::ONE,ignore_for_sp:true}]);
    victim.override_key="disable_group".into();victim.priority=1;
    let parent=b.buffs.register(parent);let victim=b.buffs.register(victim);
    b.add_buff(parent,e,Some(e));let victim=b.add_buff(victim,e,Some(e)).unwrap();
    let pre=b.world.hp[e as usize];b.run_owner_event(e,Ev::OwnerBlockeeChanged,None);
    assert!(!b.buffs.insts[victim as usize].enabled);
    assert_eq!(b.world.hp[e as usize],pre,"disabled cached member is checked at dispatch time");
}
