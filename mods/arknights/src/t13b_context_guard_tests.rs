use crate::ability_context::{Context,Guard,Pointer,PointerHost,Reference,Slot,Store,StrictPointers,Value,READ_ORDER};
use crate::battle::{Battle,BattleOpts};
use crate::{component::CKind,event::NullSink};

#[derive(Default)]
struct P{made:i32,resolved:Vec<Pointer>,fail_make:Option<Reference>,fail_resolve:Option<Reference>}
impl PointerHost for P{
    fn resolve(&mut self,p:Pointer)->Result<Option<Reference>,String>{self.resolved.push(p);
        if p.object.is_some()&&p.object==self.fail_resolve{return Err("controlled resolve failure".into());}Ok(p.object)}
    fn make(&mut self,r:Reference)->Result<Pointer,String>{if Some(r)==self.fail_make{return Err("controlled make failure".into());}
        self.made+=1;Ok(Pointer{object:Some(r),instance:self.made})}
    fn make_null(&mut self)->Result<Pointer,String>{Ok(Pointer{object:None,instance:0})}
}
fn object(n:u64)->Reference{Reference::Object(std::num::NonZeroU64::new(n).unwrap())}
fn value(n:u64)->Value{Value::Reference(Some(object(n)))}
fn assert_depth(c:&Context,n:usize){for s in READ_ORDER{assert_eq!(c.depth(s).unwrap(),n,"{s:?}");}}

#[test]
fn ctor_produces_ten_known_empty_stacks_but_not_a_bound_controller_field(){
    let mut s=Store::default();assert!(s.current().is_err());let id=s.construct();assert!(s.current().is_err());
    assert_depth(s.get(id).unwrap(),0);let snapshot=s.get(id).unwrap().snapshot(&mut StrictPointers).unwrap();
    for slot in READ_ORDER{assert_eq!(snapshot.values[slot as usize],match slot{Slot::Modifier=>Value::Modifier([0;136]),Slot::AttackInfo=>Value::AttackInfo([0;40]),_=>Value::Reference(None)});}
    s.bind_current(None).unwrap();assert_eq!(s.current().unwrap(),None);s.bind_current(Some(id)).unwrap();assert_eq!(s.current().unwrap(),Some(id));
}
#[test]
fn unconstructed_or_null_stack_never_uses_the_known_empty_default(){
    let c=Context::unconstructed();assert!(c.snapshot(&mut StrictPointers).unwrap_err().contains("null Source stack"));
    for slot in READ_ORDER{let mut c=Context::constructed();c.null_stack(slot);assert!(c.snapshot(&mut StrictPointers).is_err());}
}
#[test]
fn concrete_value_stacks_copy_full_structs_and_pop_empty_returns_native_default(){
    let mut c=Context::constructed();let mut p=StrictPointers;let mut modifier=[0;136];modifier[135]=43;let mut attack=[0;40];attack[39]=71;
    for (slot,v,empty) in [(Slot::Modifier,Value::Modifier(modifier),Value::Modifier([0;136])),(Slot::AttackInfo,Value::AttackInfo(attack),Value::AttackInfo([0;40]))]{
        c.push(slot,v.clone(),&mut p).unwrap();assert_eq!(c.peek(slot,&mut p).unwrap(),v);assert_eq!(c.pop(slot,&mut p).unwrap(),v);assert_eq!(c.pop(slot,&mut p).unwrap(),empty);}
    c.push(Slot::Ability,value(8),&mut p).unwrap();assert_eq!(c.pop(Slot::Ability,&mut p).unwrap(),value(8));
    assert!(c.push(Slot::Modifier,value(1),&mut p).unwrap_err().contains("typed value mismatch"));
}
#[test]
fn pointer_push_converts_before_null_receiver_and_nonnull_unknown_is_an_error(){
    let mut c=Context::constructed();c.null_stack(Slot::Source);
    assert!(c.push(Slot::Source,value(1),&mut StrictPointers).unwrap_err().contains("constructor/instanceID"));
    assert!(c.push(Slot::Source,Value::Reference(None),&mut StrictPointers).unwrap_err().contains("null Source stack"));
    let mut c=Context::constructed();c.push(Slot::Source,Value::Reference(None),&mut StrictPointers).unwrap();
    assert_eq!(c.peek(Slot::Source,&mut StrictPointers).unwrap(),Value::Reference(None));
}
#[test]
fn pointer_pop_removes_before_resolving_and_peek_failure_does_not_remove(){
    let mut c=Context::constructed();let mut p=P::default();c.push(Slot::Source,value(1),&mut p).unwrap();
    assert!(c.peek(Slot::Source,&mut StrictPointers).is_err());assert_eq!(c.depth(Slot::Source).unwrap(),1);
    assert!(c.pop(Slot::Source,&mut StrictPointers).is_err());assert_eq!(c.depth(Slot::Source).unwrap(),0);
}
#[test]
fn main_target_is_a_direct_value_reference_while_target_requires_pointer_host(){
    let mut c=Context::constructed();c.push(Slot::MainTarget,value(1),&mut StrictPointers).unwrap();
    assert_eq!(c.peek(Slot::MainTarget,&mut StrictPointers).unwrap(),value(1));
    assert!(c.push(Slot::Target,value(1),&mut StrictPointers).is_err());
    c.push(Slot::Target,value(1),&mut P::default()).unwrap();assert!(c.peek(Slot::Target,&mut StrictPointers).is_err());
}
#[test]
fn duplicate_takes_complete_snapshot_before_any_push_and_reconstructs_pointers(){
    let mut c=Context::constructed();let mut p=P::default();c.push(Slot::Source,value(1),&mut p).unwrap();
    p.fail_resolve=Some(object(1));assert!(c.duplicate_all(&mut p).is_err());assert_eq!(c.depth(Slot::Source).unwrap(),1);assert_eq!(p.made,1);
    p.fail_resolve=None;let snapshot=c.duplicate_all(&mut p).unwrap();assert_eq!(snapshot.values[0],value(1));assert_eq!(p.made,2);
    assert_eq!(c.pop(Slot::Source,&mut p).unwrap(),value(1));assert_eq!(p.resolved.last().unwrap().instance,2,"new ObjectPtr, not raw top clone");
}
#[test]
fn partial_duplicate_failure_keeps_earlier_pushes_and_does_not_fabricate_guard(){
    let mut s=Store::default();let id=s.construct();let mut p=P::default();s.get_mut(id).unwrap().push(Slot::Target,value(2),&mut p).unwrap();
    p.fail_make=Some(object(2));assert!(s.begin(id,&mut p).is_err());
    let c=s.get(id).unwrap();assert_eq!(c.depth(Slot::Source).unwrap(),1);assert_eq!(c.depth(Slot::Target).unwrap(),1);assert_eq!(c.depth(Slot::Buff).unwrap(),0);
}
#[test]
fn popall_discards_pointer_values_only_after_required_resolution_and_keeps_failure_prefix(){
    let mut c=Context::constructed();let mut p=P::default();c.push(Slot::Source,value(1),&mut p).unwrap();c.push(Slot::Target,value(2),&mut p).unwrap();
    c.duplicate_all(&mut p).unwrap();p.fail_resolve=Some(object(2));assert!(c.pop_all(&mut p).is_err());
    assert_eq!(c.depth(Slot::Source).unwrap(),1);assert_eq!(c.depth(Slot::Target).unwrap(),1);assert_eq!(c.depth(Slot::Buff).unwrap(),1);
}
#[test]
fn main_target_is_popped_before_attack_info_and_later_main_buff_is_untouched_on_failure(){
    let mut c=Context::constructed();c.duplicate_all(&mut StrictPointers).unwrap();c.null_stack(Slot::AttackInfo);
    assert!(c.pop_all(&mut StrictPointers).unwrap_err().contains("AttackInfo"));
    assert_eq!(c.depth(Slot::MainTarget).unwrap(),0);assert_eq!(c.depth(Slot::MainBuff).unwrap(),1);
}
#[test]
fn guards_share_the_original_object_restore_all_fields_and_do_not_clear_their_handle(){
    let mut s=Store::default();let id=s.construct();let outer=s.begin(id,&mut StrictPointers).unwrap();
    s.set_ability(&outer,Some(object(1)),&mut StrictPointers).unwrap();let before=s.get(id).unwrap().snapshot(&mut StrictPointers).unwrap();
    let inner=s.begin(id,&mut StrictPointers).unwrap();s.set_ability(&inner,Some(object(2)),&mut StrictPointers).unwrap();
    s.dispose(&inner,&mut StrictPointers).unwrap();assert_eq!(s.get(id).unwrap().snapshot(&mut StrictPointers).unwrap(),before);
    assert_eq!(inner.context,Some(id));s.dispose(&inner,&mut StrictPointers).unwrap();assert_depth(s.get(id).unwrap(),0);
    assert_eq!(outer.context,Some(id));s.dispose(&outer,&mut StrictPointers).unwrap();assert_depth(s.get(id).unwrap(),0);
    s.dispose(&Guard{context:None},&mut StrictPointers).unwrap();assert!(s.set_ability(&Guard{context:None},None,&mut StrictPointers).is_err());
}
#[test]
fn source_setter_keeps_the_popped_prefix_if_pointer_conversion_fails(){
    let mut s=Store::default();let id=s.construct();let g=s.begin(id,&mut StrictPointers).unwrap();
    assert!(s.set_source(&g,Some(object(4)),&mut StrictPointers).unwrap_err().contains("constructor/instanceID"));
    assert_eq!(s.get(id).unwrap().depth(Slot::Source).unwrap(),0);assert_eq!(s.get(id).unwrap().depth(Slot::Target).unwrap(),1);
}

type B=Battle<NullSink>;
fn fixture(mask:u32)->(B,u32,usize){
    let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4","rogue_3"),NullSink,false,
        BattleOpts{..Default::default()}).unwrap();
    let u=(0..36000).find_map(|_|{b.tick();b.live_enemies.iter().copied().find(|&u|b.world.enemy[u as usize]
        .is_some_and(|e|b.level.enemies[e.template as usize].prefab=="enemy_1315_wdyjd"))}).unwrap();let t=b.world.enemy[u as usize].unwrap().template as usize;
    let a=b.level.enemies[t].comp.abilities.iter().position(|a|a.alias=="SwitchMode"&&matches!(a.kind,CKind::CommonAnimated{..})).unwrap();(b,u,a)
}

#[test]
fn actual_consumer_with_controlled_constructor_binding_executes_guard_then_refuses_owner_pointer_and_disposes(){
    let(mut b,u,a)=fixture(49152);let id=b.ability_context.construct();b.ability_context.bind_current(Some(id)).unwrap();
    let before=b.ability_context.get(id).unwrap().snapshot(&mut StrictPointers).unwrap();
    let why=b.common_action_event(u,a,None,0).unwrap_err();assert!(why.contains("owner ObjectPtr/instanceID"));
    assert_eq!(b.ability_context.current().unwrap(),Some(id));assert_eq!(b.ability_context.get(id).unwrap().snapshot(&mut StrictPointers).unwrap(),before);
    assert_depth(b.ability_context.get(id).unwrap(),0);
}
#[test]
fn actual_unknown_pointer_in_shared_context_is_not_replaced_with_a_null_snapshot(){
    let(mut b,u,a)=fixture(49152);let id=b.ability_context.construct();b.ability_context.bind_current(Some(id)).unwrap();
    b.ability_context.get_mut(id).unwrap().push(Slot::Source,value(1),&mut P::default()).unwrap();
    assert!(b.common_action_event(u,a,None,0).unwrap_err().contains("ObjectPtr instanceID/Unity validity"));
    assert_eq!(b.ability_context.get(id).unwrap().depth(Slot::Source).unwrap(),1);assert_eq!(b.ability_context.get(id).unwrap().depth(Slot::Target).unwrap(),0);
}
#[test]
fn actual_known_null_controller_field_uses_null_branch_and_rollback_does_not_touch_bound_context(){
    let(mut b,u,a)=fixture(49152);b.ability_context.bind_current(None).unwrap();assert!(b.common_action_event(u,a,None,0).unwrap_err().contains("null Context"));
    let(mut b,u,a)=fixture(49152|2048);let id=b.ability_context.construct();b.ability_context.bind_current(Some(id)).unwrap();
    assert!(b.common_action_event(u,a,None,0).unwrap_err().contains("Context ten-stack producer"));assert_depth(b.ability_context.get(id).unwrap(),0);
}
#[test]
fn actual_active_parent_uses_the_same_concrete_context_host_and_keeps_the_owner_error_prefix(){
    let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1"),NullSink,false,
        BattleOpts{..Default::default()}).unwrap();
    let id=b.ability_context.construct();b.ability_context.bind_current(Some(id)).unwrap();
    for _ in 0..36000{b.tick();if !b.active_buff_waits.is_empty(){break;}}
    let(&(u,i),p)=b.active_buff_waits.first_key_value().unwrap();assert!(p.failure.as_ref().unwrap().contains("ActiveBuff Ability owner ObjectPtr/instanceID"));
    assert!(p.cast.as_ref().unwrap().waiting_pre.is_none());assert!(!b.active_buff_spell_states.contains_key(&(u,i)));
    assert_depth(b.ability_context.get(id).unwrap(),0);assert_eq!(b.ability_context.current().unwrap(),Some(id));
}
