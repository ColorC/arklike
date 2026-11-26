//! Original ordinary control and real M1 runtime integration, not native
//! object/metadata fixtures. Expectations derive from the cited methods.
use crate::{buff::{BuffSpec,SourceKind,ABN_FROZEN},fp::Fp,nodes::{Ev,Graph,Op,Role}};
use crate::c10o_tests::{data,field,top};
use crate::c17_tests::{start,hits};

#[test]
fn default_control_runs_the_real_mode_attack_without_native_instance_simulation(){
    //  L47-120 -> L45-99: an ordinary ready attack casts.
    let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_123_fang",0),1);let t=b.live_enemies[0];

    let events=start(&mut b,u,t);
    assert!(events.iter().any(|e|e["kind"]=="attack_start"));
    assert!(b.world.op_cast[u as usize].is_some() || hits(&events,u)>0);
    if b.world.op_cast[u as usize].is_some(){
        b.world.attack[u as usize].as_mut().unwrap().timer.remaining=Fp::ZERO;
        assert!(!b.character_attack_ready(u).unwrap(),"an affecting attack is not ready even at zero cooldown");
    }
    assert!(!b.refused.iter().any(|(_,s)|s.contains("runtime instance/Unity Host unresolved")));
}

#[test]
fn frozen_and_unknown_current_mode_cannot_borrow_the_default_attack(){
    //  L51-65: FROZEN veto precedes trigger search; L45-56.
    let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_123_fang",0),1);let t=b.live_enemies[0];
    b.world.abnormal[u as usize]|=ABN_FROZEN;
    assert!(!start(&mut b,u,t).iter().any(|e|e["kind"]=="attack_start"));
    b.world.abnormal[u as usize]=0;
    if let Some(s)=b.world.comp[u as usize].as_mut(){s.mode_known=false;}else{panic!("published component mode required");}
    b.refused.clear();
    assert!(!start(&mut b,u,t).iter().any(|e|e["kind"]=="attack_start"));
    assert!(b.refused.iter().any(|(_,s)|s.contains("mode unproduced")));
}

#[test]
fn combat_getter_uses_an_actual_unselected_mode_and_errors_reach_all_consumers(){
    // Character L47-66 / UnitMode L33-42: SilverAsh's
    // authored Default has Combat, S3 does not. This getter must not read
    // the default/selected-skill tuple when another real mode is current.
    let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_172_svrash",0),1);
    assert!(b.op_has_combat(u).unwrap());
    b.world.abnormal[u as usize]|=crate::buff::ABN_DISABLE_COMBAT;
    assert!(!b.op_has_combat(u).unwrap());b.world.abnormal[u as usize]=0;
    let state=b.world.comp[u as usize].as_mut().unwrap();state.mode=2;
    assert!(!b.op_has_combat(u).unwrap());
    assert!(b.require_character_cast_mode(u).unwrap_err().contains("no default/selected-skill substitution"));
    b.world.comp[u as usize].as_mut().unwrap().mode_known=false;
    assert!(b.op_has_combat(u).is_err());assert!(b.op_fetch_combat_target(u).is_err());
    assert!(b.character_attack_ready(u).is_err());
    assert!(b.op_split_combat(u).is_err());
    assert!(b.attack_projectile(u).is_err(),"an unknown mode must not become instant melee delivery");
}

#[test]
fn affecting_attack_is_interrupted_before_readiness_when_frozen_or_in_dialog(){
    //  L51-96 runs canUse/dialog checks before isReady, even when
    // an existing cast is still affecting. Its pending spell must not run.
    for dialog in [false,true] {
        let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_123_fang",0),1);let t=b.live_enemies[0];
        start(&mut b,u,t);assert!(b.world.op_cast[u as usize].is_some());
        let hp=b.world.hp[t as usize];
        if dialog {b.world.dialog_target[u as usize]=true;}else{b.world.abnormal[u as usize]|=ABN_FROZEN;}
        b.operator_update(u);
        assert!(b.world.op_cast[u as usize].is_none());assert_eq!(b.world.hp[t as usize],hp);
    }
}

#[test]
fn before_attack_mode_change_is_executed_and_stops_the_old_mode_cast(){
    //  L72-75 -> L45-49: callback mode change returns true
    // without calling CastToTarget on the captured old attack.
    let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_4064_mlynar",0),1);let t=b.live_enemies[0];
    b.comp_switch_mode(u,1,"test_control");
    let mut spec=BuffSpec::simple("t18b_before",SourceKind::Skill,None,vec![]);
    spec.graph=Some(std::sync::Arc::new(Graph{events:vec![(Ev::BeforeAttack,vec![Op::SwitchMode{at:Role::BuffOwner,mode:0,restart:false}])],..Default::default()}));
    let id=b.buffs.register(spec);assert!(b.add_buff(id,u,Some(u)).is_some());
    let events=start(&mut b,u,t);
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode,0);
    assert!(!events.iter().any(|e|e["kind"]=="attack_start"));
}

#[test]
fn controller_event_executes_registered_callbacks_and_propagates_failures(){
    // Controller ASM L34-45 emits event26(character); Character
    //  calls it before the fresh mode/ability and buff callbacks.
    let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_4064_mlynar",0),1);let t=b.live_enemies[0];
    b.comp_switch_mode(u,1,"test_control");
    let id=b.observe_character_attacks(u,|b,owner,character|{
        assert_eq!(owner,character);b.comp_switch_mode(character,0,"observer");Ok(())
    });
    let events=start(&mut b,u,t);
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode,0);
    assert!(!events.iter().any(|e|e["kind"]=="attack_start"));
    b.unobserve_character_attacks(id);b.comp_switch_mode(u,1,"test_control");
    b.observe_character_attacks(u,|_,_,_|Err("observer dependency missing".into()));
    assert!(!start(&mut b,u,t).iter().any(|e|e["kind"]=="attack_start"));
    assert!(b.refused.iter().any(|(_,s)|s.contains("observer dependency missing")));
}

#[test]
fn after_attack_runs_for_nonreplacement_casts_and_sees_the_escape_deadline(){
    //  L55-83: deadline is stored before OnAfterAttack even when the
    // ability is a normal mode attack. Buff dispatches event23.
    let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_172_svrash",0),1);let t=b.live_enemies[0];
    start(&mut b,u,t);
    let mut cast=b.world.op_cast[u as usize].take().unwrap_or_else(||panic!("ordinary cast: {:?}",b.refused));
    cast.escape=Fp::from_int(2);
    let mut spec=BuffSpec::simple("t18b_after",SourceKind::Skill,None,vec![]);
    spec.graph=Some(std::sync::Arc::new(Graph{events:vec![(Ev::AfterAttack,vec![Op::SwitchMode{at:Role::BuffOwner,mode:2,restart:false}])],..Default::default()}));
    let id=b.buffs.register(spec);assert!(b.add_buff(id,u,Some(u)).is_some());
    b.finish_replacement_cast(u,&mut cast,0);
    assert_eq!(b.world.op_exit_at[u as usize],b.play_time+Fp::from_int(2));
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode,2);
}

#[test]
fn false_cast_dispatches_after_without_a_fake_cast_or_finish_deadline(){
    //  L95-99 invokes Character.OnAfterAttack(reason1), unlike the
    //  finish delegate: no cast-end/escape publication on this path.
    let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_4064_mlynar",0),1);
    b.comp_switch_mode(u,1,"test_control");b.world.op_exit_at[u as usize]=Fp::from_int(9);
    let mut spec=BuffSpec::simple("t18b_failed_after",SourceKind::Skill,None,vec![]);
    spec.graph=Some(std::sync::Arc::new(Graph{events:vec![(Ev::AfterAttack,vec![Op::SwitchMode{at:Role::BuffOwner,mode:0,restart:false}])],..Default::default()}));
    let id=b.buffs.register(spec);assert!(b.add_buff(id,u,Some(u)).is_some());
    b.operator_after_attack(u,None,0,1);
    assert_eq!(b.world.op_exit_at[u as usize],Fp::from_int(9));
    assert!(b.world.op_cast[u as usize].is_none());
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode,0);
}

#[test]
fn armed_buff_alone_is_not_a_registered_replacement(){
    // Character reads +3b8, not a BuffContainer effect search.
    let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_123_fang",0),1);let t=b.live_enemies[0];
    let mut spec=BuffSpec::simple("t18b_unregistered",SourceKind::Skill,None,vec![]);
    spec.effect=crate::buff::Effect::NextAttack(crate::buff::AttackMod::NORMAL);
    let id=b.buffs.register(spec);let binding=b.add_buff(id,u,Some(u)).unwrap();
    assert_eq!(b.registered_character_replacement(u).unwrap(),None);
    let events=start(&mut b,u,t);
    assert!(events.iter().any(|e|e["kind"]=="attack_start"));
    assert!(b.world.op_cast[u as usize].as_ref().unwrap().replacement.is_none());
    assert!(!b.buffs.insts[binding as usize].finished);
    b.world.character_replacement[u as usize].publish(Some(crate::ability_context::Reference::Entity{owner:u}));
    assert!(b.registered_character_replacement(u).is_err());
}

#[test]
fn successful_replacement_use_registers_and_finish_unregisters_the_same_binding(){
    //  L80-94 registers on successful skill use; L58-80
    // cancels the matching provider. No native pointer is constructed.
    let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_210_stward",0),1);let t=b.live_enemies[0];
    b.world.pos[t as usize]=b.world.pos[u as usize];
    let mut s=b.skill_state(u).unwrap();
    assert!(matches!(b.ops[s.def as usize].skill.as_ref().unwrap().family,crate::skill::Family::NextAttack(_)));
    s.sp=b.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;s.active=None;s.charges=0;
    b.world.op[u as usize].as_mut().unwrap().skill=Some(s);
    start(&mut b,u,t);
    let mut cast=b.world.op_cast[u as usize].take().unwrap_or_else(||panic!("replacement cast: {:?}",b.refused));
    let binding=cast.replacement.unwrap().0;
    assert_eq!(b.registered_character_replacement(u).unwrap(),Some(binding));
    b.finish_replacement_cast(u,&mut cast,1);
    assert_eq!(b.registered_character_replacement(u).unwrap(),None);
}
