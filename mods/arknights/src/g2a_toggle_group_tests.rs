//! Native group references and actual Battle/BuffStore lifecycle.
use crate::{battle::{Battle,BattleOpts},component::{CKind,Checker},event::NullSink,fp::Fp,world::Uid};
use crate::toggle_group::{self,Binding};
const STAGE:&str="Obt/Roguelike/RO3/level_rogue3_2-4";
const PREFAB:&str="enemy_1319_wdfmpm";
const FX:&str="enemy_wdfmpm[fx]";

fn fixture() -> (Battle<NullSink>,Uid,usize,usize,usize) {
    let d=crate::c10e_tests::data().expect("source gamedata");
    let snap=crate::c13_tests::level_snap(STAGE,"rogue_3");
    let mut b=Battle::new_with(d,&snap,NullSink,false,BattleOpts::default()).unwrap();
    let t=b.level.enemies.iter().position(|t|t.prefab==PREFAB).expect("authored prefab");
    let p=b.level.enemies[t].comp.abilities.iter().position(|a|matches!(a.toggle_group,Some(Binding::Group(_))))
        .unwrap_or_else(||panic!("group failed: {:?}",b.level.enemies[t].comp.refused));
    let c=b.level.enemies[t].comp.abilities.iter().position(|a|matches!(a.toggle_group,Some(Binding::Child{..})))
        .unwrap_or_else(||panic!("authored child failed: {:?}",b.level.enemies[t].comp.refused));
    // Run the authored action directly; an empty squad may lose before its wave.
    let (wave,frag,action)=b.level.waves.iter().enumerate().find_map(|(wi,w)|w.fragments.iter().enumerate().find_map(|(fi,f)|
        f.actions.iter().position(|a|a.ty==0&&a.enemy==Some(t)).map(|ai|(wi,fi,ai)))).expect("authored spawn action");
    b.execute_action(crate::systems::scheduler::Entry{wave_start:Some(b.play_time),time:Fp::ZERO,frag_start:Fp::ZERO,wave,frag,action,k:0});
    let e=b.live_enemies.iter().copied().find(|&e|b.world.enemy[e as usize].is_some_and(|e|e.template as usize==t)).expect("actual scheduler spawn");
    (b,e,t,p,c)
}
fn held(b:&Battle<NullSink>,e:Uid,key:&str)->Vec<u32> {
    b.buffs.by_owner[e as usize].iter().copied().filter(|&id|{let i=&b.buffs.insts[id as usize];!i.finished&&b.buffs.specs[i.spec as usize].key==key}).collect()
}

#[test]
fn actual_group_controls_child_and_repeated_attach_is_idempotent() {
    let (mut b,e,t,p,c)=fixture();
    assert!(b.comp_active(e,t,c));
    assert_eq!(b.comp_ability(t,c).mode,None,"child is attached by owner, not independently by its transform's mode");
    let before=held(&b,e,FX);assert_eq!(before.len(),1,"real GlobalAura passive on owner");
    b.comp_attach(e,t,p);b.comp_attach(e,t,c);
    assert_eq!(held(&b,e,FX),before,"same instance UID, no duplicate callback");
    assert!(b.world.comp[e as usize].as_ref().unwrap().toggle_attached[c]);
}

#[test]
fn original_false_detach_leaves_child_and_reattach_does_not_duplicate() {
    let (mut b,e,t,p,c)=fixture();let before=held(&b,e,FX);
    b.comp_detach(e,p);
    assert!(b.comp_active(e,t,c));assert_eq!(held(&b,e,FX),before);
    assert!(b.world.comp[e as usize].as_ref().unwrap().on[p],"06016a7e flag=false does not force toggle off");
    b.comp_attach(e,t,p);assert_eq!(held(&b,e,FX),before);
    assert!(b.world.comp[e as usize].as_ref().unwrap().on[p]);
}

#[test]
fn true_detach_forces_off_and_removes_exact_held_uids() {
    let (mut b,e,t,p,c)=fixture();
    let Binding::Group(g)=b.level.enemies[t].comp.abilities[p].toggle_group.as_mut().unwrap() else {unreachable!()};g.detach_false=true;
    b.comp_detach(e,p);
    assert!(!b.comp_active(e,t,c));assert!(held(&b,e,FX).is_empty());
    assert!(!b.world.comp[e as usize].as_ref().unwrap().on[p]);
    b.comp_detach(e,p);assert!(held(&b,e,FX).is_empty(),"Detach is idempotent");
}

#[test]
fn blocked_checker_detaches_and_source_delay_restores_child() {
    let (mut b,e,t,p,c)=fixture();
    let CKind::Toggle{checker:Checker::Compound{delay,..},..}=b.comp_ability(t,p).kind else {panic!("native checker")};
    assert_eq!(delay,Fp::from_int(3));
    // Controlled checker input; the production callback still does all effects.
    b.world.blocked_by[e as usize]=Some(0);b.comp_update(e);
    assert!(!b.comp_active(e,t,c));assert!(held(&b,e,FX).is_empty());
    let ready=b.world.comp[e as usize].as_ref().unwrap().restore_at[p].unwrap();
    b.world.blocked_by[e as usize]=None;b.play_time=ready-Fp::from_raw(1);b.comp_update(e);
    assert!(!b.comp_active(e,t,c));
    b.play_time=ready;b.comp_update(e);
    assert!(b.comp_active(e,t,c));assert_eq!(held(&b,e,FX).len(),1);
}

#[test]
fn strict_current_binding_rejects_unhosted_checker_inverse_and_missing_child() {
    let original=crate::prefab::get().enemy(PREFAB).unwrap();let mut p=toggle_group::prepare(original);
    let i=p.comps.iter().position(|a|a.class=="ToggleablePassiveAbilityGroup").unwrap();
    assert!(toggle_group::binding(&p,&p.comps[i]).unwrap().is_some());
    p.comps[i].opts.insert("_isInverseToggle".into(),serde_json::json!(1));
    assert!(toggle_group::binding(&p,&p.comps[i]).unwrap_err().contains("Inverse"));
    p.comps[i].opts.insert("_isInverseToggle".into(),serde_json::json!(0));
    p.comps[i].opts.insert("_abilities".into(),serde_json::json!([{"$ref":"missing#GlobalAuraAbility"}]));
    assert!(toggle_group::binding(&p,&p.comps[i]).unwrap_err().contains("missing"));
}
