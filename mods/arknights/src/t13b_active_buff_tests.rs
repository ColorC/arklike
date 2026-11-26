use crate::{active_buff::{Host, State}, fp::Fp};

#[derive(Default)]
struct H {
    log: Vec<String>, update: bool, life: Option<Fp>, null: bool,
    buffs: Vec<Option<u32>>, fail: Option<u32>, fail_add: Option<usize>,
    extend: bool,
}
impl Host for H {
    fn enter(&mut self, token: u32) -> Result<(), String> {
        self.log.push(format!("{token:08x}"));
        if self.fail == Some(token) { Err("source dependency".into()) } else { Ok(()) }
    }
    fn update_lifetime_on_spell(&mut self)->Result<bool,String>{Ok(self.update)}
    fn set_lifetime(&mut self,s:&mut State)->Result<(),String>{self.log.push("life".into());s.lifetime=self.life.ok_or("missing lifetime")?;Ok(())}
    fn owner_is_null(&mut self)->Result<bool,String>{self.log.push("owner".into());Ok(self.null)}
    fn finish_if_not(&mut self,r:u8,c:bool)->Result<(),String>{self.log.push(format!("finish:{r}:{c}"));Ok(())}
    fn buff_count(&mut self)->Result<usize,String>{Ok(self.buffs.len())}
    fn add_buff(&mut self,i:usize,s:&mut State)->Result<Option<u32>,String>{
        self.log.push(format!("add:{i}"));
        if self.fail_add==Some(i){return Err("add failed".into());}
        assert_eq!(s.held.len(),self.buffs[..i].iter().filter(|x|x.is_some()).count());
        if i==0 && self.extend {self.buffs.push(Some(42));}
        Ok(self.buffs[i])
    }
    fn on_event(&mut self,e:u8,r:bool,s:&mut State)->Result<(),String>{
        self.log.push(format!("event:{e}:{r}"));
        assert_eq!(s.timer.unwrap().remaining,s.lifetime.max(Fp::ZERO));Ok(())
    }
}

#[test]
fn spell_start_recalculates_lifetime_before_owner_null_and_preserves_old_held_on_null() {
    let mut s=State::from_lifetime(Fp::ONE);s.held=vec![8];
    let mut h=H{update:true,life:Some(Fp::from_int(9)),null:true,..Default::default()};
    assert!(!s.on_spell_start(&mut h).unwrap());
    assert_eq!(s.lifetime,Fp::from_int(9));assert_eq!(s.held,vec![8]);assert!(s.timer.is_none());
    assert_eq!(h.log,vec!["0601635e","0601635f","life","06016360","owner","finish:2:false"]);
}

#[test]
fn spell_leaf_clears_references_only_keeps_null_slots_and_rereads_array_after_callbacks() {
    let mut s=State::from_lifetime(Fp::from_int(3));s.held=vec![90,91];
    let mut h=H{buffs:vec![None,Some(7)],extend:true,..Default::default()};
    assert!(s.on_spell_start(&mut h).unwrap());
    assert_eq!(s.held,vec![7,42]);assert_eq!(s.timer.unwrap().period,Fp::from_int(3));
    assert!(!h.log.iter().any(|x|x=="life"||x=="06016356"));
    assert_eq!(&h.log[h.log.len()-5..],["0600f664","0601634b","0600657b","0600f6b2","event:4:false"]);
}

#[test]
fn missing_lifetime_and_add_failure_preserve_exact_executed_prefix() {
    let mut s=State::from_lifetime(Fp::ONE);s.held=vec![99];
    let mut h=H{update:true,..Default::default()};
    assert!(s.on_spell_start(&mut h).is_err());assert_eq!(s.held,vec![99]);assert_eq!(s.lifetime,Fp::ONE);
    let mut h=H{buffs:vec![Some(1),Some(2)],fail_add:Some(1),..Default::default()};
    assert!(s.on_spell_start(&mut h).is_err());assert_eq!(s.held,vec![1]);assert!(s.timer.is_none());
    assert!(!h.log.iter().any(|x|x=="0600f664"));
}

#[test]
fn independent_dispatch_failures_do_not_invent_a_timer_or_skip_event_errors() {
    for token in [0x0601635e,0x06016360,0x0600f664,0x0601634b,0x0600657b,0x0600f6b2] {
        let mut s=State::from_lifetime(Fp::ONE);
        let mut h=H{buffs:vec![Some(12)],fail:Some(token),..Default::default()};
        assert!(s.on_spell_start(&mut h).is_err());
        assert_eq!(s.timer.is_some(),token==0x0600f6b2);
        assert!(!h.log.iter().any(|x|x.starts_with("event:")));
    }
}

#[test]
fn negative_lifetime_remains_raw_but_bool_update_clamps_the_timer() {
    let mut s=State::from_lifetime(Fp::from_int(-4));
    s.on_spell_start(&mut H::default()).unwrap();
    assert_eq!(s.lifetime,Fp::from_int(-4));
    assert_eq!(s.timer.unwrap().period,Fp::ZERO);
}

#[test]
fn three_argument_override_preserves_base_first_and_flag_semantics() {
    let mut s=State::from_lifetime(Fp::ONE);
    assert!(s.update_cooldown(Fp::from_int(8),true,true,true).is_err());
    assert_eq!(s.lifetime,Fp::ONE);
    s.update_cooldown(Fp::from_int(10),true,false,false).unwrap();
    assert_eq!(s.lifetime,Fp::ONE);s.timer.as_mut().unwrap().update(Fp::from_int(4));
    s.update_cooldown(Fp::from_int(8),false,true,true).unwrap();
    assert_eq!(s.lifetime,Fp::from_int(8));assert_eq!(s.timer.unwrap().remaining,Fp::from_int(4));
    s.update_cooldown(Fp::from_int(-2),true,false,true).unwrap();
    assert_eq!(s.lifetime,Fp::from_int(-2));assert_eq!(s.timer.unwrap().period,Fp::ZERO);
}

#[test]
fn lifetime_failure_preserves_native_field_writes_before_null_or_later_fetch() {
    use crate::active_buff_lifetime::{find,set_lifetime_in_place};
    use serde_json::json;
    let mut input=find("enemies","enemy_2004_balloon","enemy_2004_balloon/Skill/TakeOff").unwrap().clone();
    let mut life=Fp::from_int(99);
    input.buffs=json!(null);
    assert!(set_lifetime_in_place(&input,None,&mut life).is_err());assert_eq!(life,Fp::ZERO);
    input.flags.enable_update=true;life=Fp::from_int(99);
    assert!(set_lifetime_in_place(&input,None,&mut life).is_err());assert_eq!(life,Fp::from_int(99));
    input.flags.enable_update=false;
    let mut first=find("enemies","enemy_2004_balloon","enemy_2004_balloon/Skill/TakeOff").unwrap().buffs[0].clone();
    first["lifeTimeType"]=json!(1);first["lifeTime"]=json!(4.0);
    input.buffs=json!([first,null]);
    assert!(set_lifetime_in_place(&input,Some(&json!([])),&mut life).is_err());
    assert_eq!(life,Fp::from_int(4));
}

#[test]
fn empty_or_unresolved_original_class_list_is_not_proof_of_no_behaviours() {
    let mut input=crate::active_buff_lifetime::find("enemies","enemy_2004_balloon","enemy_2004_balloon/Skill/TakeOff").unwrap().clone();
    assert!(crate::active_buff::has_plain_event_list(&input));
    input.same_object_classes.clear();assert!(!crate::active_buff::has_plain_event_list(&input));
    input.same_object_classes.push(Some("ActiveBuffAbility".into()));
    input.same_object_classes.push(None);assert!(!crate::active_buff::has_plain_event_list(&input));
    *input.same_object_classes.last_mut().unwrap()=Some("BuffAfterAffecting".into());
    assert!(!crate::active_buff::has_plain_event_list(&input));
}

fn battle(mask:u32)->crate::battle::Battle<crate::event::NullSink>{
    let data=crate::c10e_tests::data().expect("original data");
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1");
    crate::battle::Battle::new_with(data,&snap,crate::event::NullSink,false,
        crate::battle::BattleOpts{..Default::default()}).unwrap()
}

#[test]
fn actual_enemy_spell_keeps_ability_timer_separate_and_refuses_unclosed_outer_lifecycle() {
    let mut b=battle(4);
    for _ in 0..36000 { b.tick();if !b.active_buff_spell_states.is_empty(){break;} }
    let (&(uid,i),state)=b.active_buff_spell_states.first_key_value().expect("actual native spell leaf");
    assert_eq!(state.lifetime,Fp::ZERO);assert_eq!(state.timer.unwrap().period,Fp::ZERO);
    assert!(state.held.is_empty(),"IMMEDIATELY AddBuff returns native null; no held ID");
    assert_eq!(b.world.enemy_skill_cd[uid as usize][i].0,Fp::from_int(25));
    assert!(b.active_buff_casts.is_empty(),"no fake native Stop deadline");
    assert!(b.refused.iter().any(|(_,s)|s.contains("native cast continuation")));
    let t=b.world.enemy[uid as usize].unwrap().template as usize;
    assert!(b.active_buff_spell_leaf(uid,t,i).unwrap_err().contains("next cast"));
}
