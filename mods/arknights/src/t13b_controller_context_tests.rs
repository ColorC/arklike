use crate::{controller_context::{self as native,Host},ability_context::{Context,Store,Slot,Value,StrictPointers}};
use crate::battle::{Battle,BattleOpts};
use crate::{component::CKind,event::NullSink};

struct H{log:Vec<&'static str>,fail:Option<&'static str>,allocation:Option<u32>,field:Option<u32>,constructed:Vec<u32>}
impl Default for H{fn default()->Self{Self{log:vec![],fail:None,allocation:Some(2),field:Some(1),constructed:vec![]}}}
impl H{fn step(&mut self,s:&'static str)->Result<(),String>{self.log.push(s);if self.fail==Some(s){Err(s.into())}else{Ok(())}}}
impl Host for H{
    type Context=u32;
    fn allocate(&mut self)->Result<Option<u32>,String>{self.step("allocate")?;Ok(self.allocation)}
    fn construct(&mut self,c:u32)->Result<(),String>{self.step("construct")?;self.constructed.push(c);Ok(())}
    fn assign_field(&mut self,c:u32)->Result<(),String>{self.step("assign")?;self.field=Some(c);Ok(())}
}
#[test]
fn constructor_field_is_assigned_only_after_successful_allocation_and_context_ctor(){
    let mut h=H::default();native::initialize(&mut h).unwrap();assert_eq!(h.log,["allocate","construct","assign"]);
    assert_eq!(h.field,Some(2));assert_eq!(h.constructed,[2]);
}
#[test]
fn failed_or_null_allocation_never_constructs_or_replaces_the_old_field(){
    let mut h=H{allocation:None,..Default::default()};assert!(native::initialize(&mut h).unwrap_err().contains("null Context allocation"));
    assert_eq!(h.log,["allocate"]);assert_eq!(h.field,Some(1));
    let mut h=H{fail:Some("allocate"),..Default::default()};assert_eq!(native::initialize(&mut h).unwrap_err(),"allocate");assert_eq!(h.field,Some(1));
}
#[test]
fn constructor_or_assignment_failure_preserves_exact_executed_prefix(){
    let mut h=H{fail:Some("construct"),..Default::default()};assert_eq!(native::initialize(&mut h).unwrap_err(),"construct");
    assert_eq!(h.log,["allocate","construct"]);assert_eq!(h.field,Some(1));
    let mut h=H{fail:Some("assign"),..Default::default()};assert_eq!(native::initialize(&mut h).unwrap_err(),"assign");
    assert_eq!(h.constructed,[2]);assert_eq!(h.field,Some(1));
}
#[test]
fn source_initializer_does_not_reuse_an_existing_context_or_add_an_idempotence_guard(){
    let mut h=H::default();native::initialize(&mut h).unwrap();h.allocation=Some(3);native::initialize(&mut h).unwrap();
    assert_eq!(h.field,Some(3));assert_eq!(h.constructed,[2,3]);assert_eq!(h.log.len(),6);
}
#[test]
fn managed_context_allocation_is_not_an_empty_constructed_stack_or_a_field_write(){
    let mut s=Store::default();let id=s.allocate();assert!(s.current().is_err());
    assert!(s.get(id).unwrap().snapshot(&mut StrictPointers).unwrap_err().contains("null Source stack"));
    s.get_mut(id).unwrap().construct_in_place();assert_eq!(s.get(id).unwrap().depth(Slot::Source).unwrap(),0);
    assert!(s.current().is_err());
}
#[test]
fn allocation_and_construction_keep_the_old_shared_field_until_publication(){
    //  ASM L296-307: constructing the new object cannot clear or
    // replace the old field before the final STR. Check the concrete arena,
    // not only the generic constructor Host's call log.
    let mut s=Store::default();let old=s.construct();s.bind_current(Some(old)).unwrap();
    let retained=Value::Reference(Some(crate::ability_context::Reference::Ability{owner:7,index:3,enemy_skill:true}));
    s.get_mut(old).unwrap().push(Slot::Ability,retained.clone(),&mut StrictPointers).unwrap();
    let new=s.allocate();assert_ne!(old,new);assert_eq!(s.current().unwrap(),Some(old));
    assert!(s.get(new).unwrap().snapshot(&mut StrictPointers).is_err());
    s.get_mut(new).unwrap().construct_in_place();assert_eq!(s.current().unwrap(),Some(old));
    assert_eq!(s.get(old).unwrap().peek(Slot::Ability,&mut StrictPointers).unwrap(),retained);
    s.assign_controller_field(new).unwrap();assert_eq!(s.current().unwrap(),Some(new));
    assert!(!s.get(new).unwrap().scope_known());
    assert_eq!(s.get(old).unwrap().peek(Slot::Ability,&mut StrictPointers).unwrap(),retained);
}
#[test]
fn a_known_controller_field_is_distinct_from_known_ambient_stack_contents(){
    let mut s=Store::default();let id=s.construct();s.assign_controller_field(id).unwrap();assert_eq!(s.current().unwrap(),Some(id));
    assert!(!s.get(id).unwrap().scope_known());
    assert!(s.get(id).unwrap().snapshot(&mut StrictPointers).unwrap_err().contains("shared writer-scope"));
    assert!(s.get_mut(id).unwrap().duplicate_all(&mut StrictPointers).unwrap_err().contains("shared writer-scope"));
    assert!(s.get(id).unwrap().peek(Slot::Ability,&mut StrictPointers).is_err());
    assert!(s.get_mut(id).unwrap().pop(Slot::Ability,&mut StrictPointers).is_err());
    assert!(s.get_mut(id).unwrap().push(Slot::Ability,Value::Reference(None),&mut StrictPointers).is_err());
    s.bind_current(Some(id)).unwrap();assert!(!s.get(id).unwrap().scope_known(),"rebinding is not scope production");
}
#[test]
fn unbound_standalone_constructor_state_remains_known_without_forging_the_controller_binding(){
    let c=Context::constructed();assert!(c.scope_known());assert!(c.snapshot(&mut StrictPointers).is_ok());
    let mut s=Store::default();let standalone=s.construct();let controller=s.construct();s.assign_controller_field(controller).unwrap();
    assert!(s.get(standalone).unwrap().scope_known());assert!(!s.get(controller).unwrap().scope_known());
}

type B=Battle<NullSink>;
fn battle(mask:u32)->B{Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4","rogue_3"),NullSink,false,
    BattleOpts{..Default::default()}).unwrap()}
fn owner(b:&mut B)->(u32,usize){
    let u=(0..36000).find_map(|_|{b.tick();b.live_enemies.iter().copied().find(|&u|b.world.enemy[u as usize]
        .is_some_and(|e|b.level.enemies[e.template as usize].prefab=="enemy_1315_wdyjd"))}).unwrap();let t=b.world.enemy[u as usize].unwrap().template as usize;
    let a=b.level.enemies[t].comp.abilities.iter().position(|a|a.alias=="SwitchMode"&&matches!(a.kind,CKind::CommonAnimated{..})).unwrap();(u,a)
}
#[test]
fn actual_battle_constructs_the_controller_context_field_before_actor_event_consumers(){
    let mut b=battle(49152);let id=b.ability_context.current().unwrap().unwrap();assert!(!b.ability_context.get(id).unwrap().scope_known());
    let(u,a)=owner(&mut b);let why=b.common_action_event(u,a,None,0).unwrap_err();assert!(why.contains("shared writer-scope"));
    assert_eq!(b.ability_context.current().unwrap(),Some(id));assert!(!b.ability_context.get(id).unwrap().scope_known());
    let l=b.common_lifecycle(u,a).unwrap();assert!(l.attached&&l.registered);assert_eq!(l.purpose.purpose_mask,Some(0));
    assert!(b.refused.iter().any(|(_,s)|s.contains("shared writer-scope")));assert!(b.common_casts.is_empty());
}
#[test]
fn actual_explicit_rollbacks_do_not_create_or_claim_the_controller_field(){
    for mask in [4096,2048]{
        let mut b=battle(49152|mask);assert!(b.ability_context.current().is_err());
        assert!(b.ability_context.current().is_err());
        let(u,a)=owner(&mut b);assert!(b.common_action_event(u,a,None,0).unwrap_err().contains("Context ten-stack producer"));
    }
}
#[test]
fn actual_repeated_constructor_field_execution_allocates_a_new_shared_object(){
    let mut b=battle(49152);let first=b.ability_context.current().unwrap().unwrap();b.initialize_controller_context_field().unwrap();
    let second=b.ability_context.current().unwrap().unwrap();assert_ne!(first,second);
    assert!(!b.ability_context.get(first).unwrap().scope_known());assert!(!b.ability_context.get(second).unwrap().scope_known());
}
#[test]
fn actual_active_parent_gets_the_produced_field_and_rejects_unhosted_scope_before_any_spell(){
    let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1"),NullSink,false,
        BattleOpts{..Default::default()}).unwrap();
    let id=b.ability_context.current().unwrap().unwrap();for _ in 0..36000{b.tick();if !b.active_buff_waits.is_empty(){break;}}
    let(&(u,i),p)=b.active_buff_waits.first_key_value().unwrap();assert!(p.failure.as_ref().unwrap().contains("shared writer-scope"));
    assert!(p.cast.as_ref().unwrap().waiting_pre.is_none());assert!(!b.active_buff_spell_states.contains_key(&(u,i)));
    assert_eq!(b.ability_context.current().unwrap(),Some(id));assert!(!b.ability_context.get(id).unwrap().scope_known());
}
