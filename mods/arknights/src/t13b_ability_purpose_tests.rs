use crate::ability_purpose::{self as native, Host, State};
use crate::battle::{ Battle, BattleOpts};
use crate::{component::CKind, event::NullSink};

struct H {
    log:Vec<String>, fail:Option<String>, lists:Vec<Vec<Option<u32>>>,
    actions:Option<usize>, projectiles:Option<usize>, force:bool,
    override_mask:Option<u32>, override_count:Option<i32>, grow:bool,
}
impl Default for H {
    fn default()->Self{Self{log:vec![],fail:None,lists:vec![vec![Some(1),None,Some(4)],vec![Some(2)]],
        actions:Some(0),projectiles:Some(1),force:false,override_mask:None,override_count:None,grow:false}}
}
impl H {
    fn call(&mut self,s:String)->Result<(),String>{self.log.push(s.clone());
        if self.fail.as_ref()==Some(&s){Err(s)}else{Ok(())}}
}
impl Host for H {
    type List=usize;type Node=(usize,usize);
    fn enter(&mut self,t:u32)->Result<(),String>{self.call(format!("{t:08x}"))}
    fn event_actions(&mut self,e:u8)->Result<Option<usize>,String>{self.call(format!("actions{e}"))?;Ok(self.actions)}
    fn projectile_actions(&mut self,e:u8,p:Option<usize>)->Result<Option<usize>,String>{
        self.call(format!("projectiles{e}:{p:?}"))?;Ok(self.projectiles)}
    fn list_count(&mut self,l:usize)->Result<i32,String>{self.call(format!("count{l}"))?;Ok(self.override_count.unwrap_or(self.lists[l].len() as i32))}
    fn item_source_node(&mut self,l:usize,i:i32)->Result<Option<Self::Node>,String>{
        self.call(format!("item{l}:{i}"))?;let item=self.lists[l].get(i as usize).ok_or("native index failure")?;
        let result=item.map(|_|(l,i as usize));if self.grow && i==0{self.lists[l].push(Some(8));}Ok(result)}
    fn node_purpose(&mut self,n:Self::Node)->Result<u32,String>{self.call(format!("node{}:{}",n.0,n.1))?;Ok(self.lists[n.0][n.1].unwrap())}
    fn virtual_purpose_mask(&mut self)->Result<u32,String>{self.call("virtual".into())?;
        if let Some(m)=self.override_mask{Ok(m)}else{native::generate_standard(self)}}
    fn force_damage_or_heal(&mut self)->Result<bool,String>{self.call("force".into())?;Ok(self.force)}
}

#[test]
fn null_list_returns_zero_without_count_or_item_and_empty_negative_count_also_skip(){
    let mut h=H::default();assert_eq!(native::list_mask(None,&mut h).unwrap(),0);assert_eq!(h.log,["0601890c"]);
    for n in [0,-3]{let mut h=H{override_count:Some(n),..Default::default()};
        assert_eq!(native::list_mask(Some(0),&mut h).unwrap(),0);assert_eq!(h.log,["0601890c","count0"]);}
}

#[test]
fn list_ors_only_source_nodes_and_keeps_the_original_count_snapshot(){
    let mut h=H{grow:true,..Default::default()};assert_eq!(native::list_mask(Some(0),&mut h).unwrap(),5);
    assert_eq!(h.log,["0601890c","count0","item0:0","node0:0","item0:1","item0:2","node0:2"]);
    assert_eq!(h.lists[0].len(),4); // appended node is outside the frozen count
    let mut h=H{lists:vec![vec![Some(0x8000_0000),Some(3)]],..Default::default()};
    assert_eq!(native::list_mask(Some(0),&mut h).unwrap(),0x8000_0003);
}

#[test]
fn unknown_count_item_or_node_never_becomes_null_zero_or_a_skipped_node(){
    for fail in ["0601890c","count0","item0:0","node0:0","item0:2","node0:2"]{
        let mut h=H{fail:Some(fail.into()),..Default::default()};
        assert_eq!(native::list_mask(Some(0),&mut h).unwrap_err(),fail);assert_eq!(h.log.last().unwrap(),fail);
    }
    let mut h=H{override_count:Some(2),lists:vec![vec![Some(1)]],..Default::default()};
    assert_eq!(native::list_mask(Some(0),&mut h).unwrap_err(),"native index failure");
}

#[test]
fn standard_generator_queries_event_four_then_projectile_zero_null_and_ors_both(){
    let mut h=H::default();assert_eq!(native::generate_standard(&mut h).unwrap(),7);
    assert_eq!(h.log,["0600f6d3","actions4","0601890c","count0","item0:0","node0:0","item0:1","item0:2","node0:2",
        "projectiles0:None","0601890c","count1","item1:0","node1:0"]);
    let mut h=H{actions:None,projectiles:None,..Default::default()};assert_eq!(native::generate_standard(&mut h).unwrap(),0);
    assert_eq!(h.log,["0600f6d3","actions4","0601890c","projectiles0:None","0601890c"]);
}

#[test]
fn failure_in_first_actions_prevents_projectile_query_and_second_failure_propagates(){
    let mut h=H{fail:Some("node0:2".into()),..Default::default()};assert!(native::generate_standard(&mut h).is_err());
    assert!(!h.log.iter().any(|x|x.starts_with("projectiles")));
    let mut h=H{fail:Some("node1:0".into()),..Default::default()};assert!(native::generate_standard(&mut h).is_err());
    assert_eq!(h.log.last().unwrap(),"node1:0");
}

#[test]
fn native_check_uses_virtual_generation_before_force_and_only_bits_zero_and_one_classify(){
    for (mask,force,expected) in [(0,false,false),(1,false,true),(2,false,true),(4,false,false),(0x8000_0000,false,false),(0,true,true)]{
        let mut s=State::default();let mut h=H{override_mask:Some(mask),force,..Default::default()};
        assert_eq!(s.check_source(&mut h).unwrap(),expected);assert_eq!(s.purpose_mask,Some(mask));
        assert_eq!(s.is_damage_or_heal,None);assert_eq!(h.log,["0600f6d2","virtual","force"]);
    }
    let mut s=State::default();let mut h=H{force:true,fail:Some("virtual".into()),..Default::default()};
    assert!(s.check_source(&mut h).is_err());assert!(s.purpose_mask.is_none());assert!(!h.log.contains(&"force".into()));
}

#[test]
fn failed_checks_preserve_force_read_before_mask_store_and_bool_cache_after_return(){
    for fail in ["0600f6d2","virtual","force"]{
        let mut s=State{purpose_mask:Some(99),is_damage_or_heal:Some(false)};
        let mut h=H{override_mask:Some(3),fail:Some(fail.into()),..Default::default()};
        assert!(s.cache_for_attach(&mut h).is_err());assert_eq!(s.purpose_mask,Some(99));
        assert_eq!(s.is_damage_or_heal,Some(false));
    }
    let mut s=State::default();s.cache_for_attach(&mut H::default()).unwrap();
    assert_eq!(s.known_mask().unwrap(),7);assert!(s.known_damage_or_heal().unwrap());
}

#[test]
fn unproduced_fields_are_errors_and_separate_instances_keep_their_own_cache(){
    assert!(State::default().known_mask().is_err());assert!(State::default().known_damage_or_heal().is_err());
    let mut a=State::default();let mut b=State::default();a.cache_for_attach(&mut H{override_mask:Some(2),..Default::default()}).unwrap();
    b.cache_for_attach(&mut H{override_mask:Some(4),..Default::default()}).unwrap();
    assert_eq!(a.purpose_mask,Some(2));assert_eq!(b.purpose_mask,Some(4));assert!(a.known_damage_or_heal().unwrap());assert!(!b.known_damage_or_heal().unwrap());
}

type B=Battle<NullSink>;

fn fixture(mask:u32)->(B,u32,usize,usize){
    let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4","rogue_3"),NullSink,false,
        BattleOpts{..Default::default()}).unwrap();
    let u=(0..36000).find_map(|_|{b.tick();b.live_enemies.iter().copied().find(|&u|b.world.enemy[u as usize]
        .is_some_and(|e|b.level.enemies[e.template as usize].prefab=="enemy_1315_wdyjd"))}).unwrap();
    let t=b.world.enemy[u as usize].unwrap().template as usize;
    let a=b.level.enemies[t].comp.abilities.iter().position(|a|a.alias=="SwitchMode" && matches!(a.kind,CKind::CommonAnimated{..})).unwrap();
    (b,u,t,a)
}

#[test]
fn actual_common_attach_produces_source_zero_mask_and_false_cache_after_playback(){
    let (b,u,_,a)=fixture(49152);let l=b.common_lifecycle(u,a).unwrap();
    assert!(l.registered && l.attached);assert!(l.clock.as_ref().unwrap().cast_timing.is_some());
    assert_eq!(l.purpose.purpose_mask,Some(0));assert_eq!(l.purpose.is_damage_or_heal,Some(false));
    assert_eq!(b.common_purpose_mask(u,a).unwrap(),0);assert!(!b.common_is_damage_or_heal(u,a).unwrap());
}

#[test]
fn actual_detach_preserves_cache_and_reattach_recomputes_the_original_force_branch(){
    let (mut b,u,t,a)=fixture(49152);b.comp_detach(u,a);
    assert_eq!(b.common_lifecycle(u,a).unwrap().purpose.is_damage_or_heal,Some(false));
    let CKind::CommonAnimated{plan}=&mut b.level.enemies[t].comp.abilities[a].kind else{unreachable!()};
    plan.force_as_damage_or_heal=true; // controlled field input, no compiler admission change
    b.comp_attach(u,t,a);assert_eq!(b.common_purpose_mask(u,a).unwrap(),0);assert!(b.common_is_damage_or_heal(u,a).unwrap());
}

#[test]
fn explicit_purpose_rollback_retains_prior_common_clock_cast_and_unknown_fields(){
    let (mut b,u,_,a)=fixture(49152|128);
    assert!(b.common_lifecycle(u,a).unwrap().purpose.purpose_mask.is_none());assert!(b.common_purpose_mask(u,a).is_err());
    assert!(b.common_clock(u,a).unwrap().cast_timing.is_some());assert!(b.comp_trigger_ability(u,"SwitchMode"));
    assert!(b.common_casts.iter().any(|c|c.owner==u && c.ability as usize==a));
}

#[test]
fn disabling_the_required_clock_leaves_purpose_unproduced_instead_of_false(){
    let (b,u,_,a)=fixture(49152|1);
    let l=b.common_lifecycle(u,a).unwrap();assert!(l.clock.is_none());assert!(l.purpose.is_damage_or_heal.is_none());
    assert!(b.common_purpose_mask(u,a).is_err());assert!(b.common_is_damage_or_heal(u,a).is_err());
}
