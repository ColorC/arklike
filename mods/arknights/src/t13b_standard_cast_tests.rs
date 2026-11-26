use crate::standard_cast::{Cast, Host, Yield};

struct H {
    log: Vec<String>, fail: Option<&'static str>, timing: i32, search: bool,
    target_alive: bool, spell: bool, casting: bool, another: bool,
    exists: bool, alive: bool, ignore: bool,
}
impl Default for H {
    fn default()->Self { Self { log:vec![],fail:None,timing:0,search:true,target_alive:true,
        spell:true,casting:true,another:false,exists:true,alive:true,ignore:false } }
}
impl H {
    fn call(&mut self,n:&str)->Result<(),String>{self.log.push(n.into());
        if self.fail==Some(n){Err(n.into())}else{Ok(())}}
}
impl Host for H {
    fn enter(&mut self)->Result<(),String>{self.call("enter")}
    fn behaviours_start(&mut self,_:&mut Cast)->Result<(),String>{self.call("behaviours")}
    fn event(&mut self,e:u8,run:bool,_:&mut Cast)->Result<(),String>{assert!(run);self.call(&format!("event{e}"))}
    fn before_spell(&mut self,c:&mut Cast)->Result<(),String>{assert_eq!(c.waiting_pre,Some(false));assert_eq!(c.spell_count,Some(0));self.call("before")}
    fn selection_timing(&mut self)->Result<i32,String>{self.call("timing")?;Ok(self.timing)}
    fn search_targets(&mut self,update:bool)->Result<bool,String>{assert!(update);self.call("search")?;Ok(self.search)}
    fn cast_target_alive(&mut self)->Result<bool,String>{self.call("target_alive")?;Ok(self.target_alive)}
    fn refresh_cast_target_from_first(&mut self)->Result<(),String>{self.call("refresh_target")}
    fn spell(&mut self,_:&mut Cast)->Result<bool,String>{self.call("spell")?;Ok(self.spell)}
    fn is_casting(&mut self)->Result<bool,String>{self.call("casting")?;Ok(self.casting)}
    fn another_spell(&mut self,n:i32)->Result<bool,String>{self.call(&format!("another{n}"))?;Ok(self.another)}
    fn owner_exists(&mut self)->Result<bool,String>{self.call("exists")?;Ok(self.exists)}
    fn owner_alive(&mut self)->Result<bool,String>{self.call("alive")?;Ok(self.alive)}
    fn ignore_owner_dead(&mut self)->Result<bool,String>{self.call("ignore")?;Ok(self.ignore)}
    fn wait(&mut self,k:Yield,c:&mut Cast)->Result<(),String>{assert_eq!(c.state,-1);self.call(&format!("wait{k:?}"))}
    fn finish(&mut self,r:u8,reset:bool,c:&mut Cast)->Result<(),String>{assert!(!reset);assert_eq!(c.state,-1);self.call(&format!("finish{r}"))}

    fn battle_cast_end_event(&mut self,e:u8)->Result<(),String>{assert_eq!(e,15);self.call("global15")}
}
fn pre()->(Cast,H) {let mut c=Cast::new();let mut h=H::default();assert_eq!(c.move_next(&mut h).unwrap(),Some(Yield::Pre));h.log.clear();(c,h)}

#[test]
fn standard_parent_preserves_complete_start_spell_post_finish_order() {
    let mut c=Cast::new();let mut h=H::default();
    assert_eq!(c.waiting_pre,None);assert_eq!(c.spell_count,None);
    assert_eq!(c.move_next(&mut h).unwrap(),Some(Yield::Pre));assert_eq!(c.state,1);
    assert_eq!(c.waiting_pre,Some(true));assert_eq!(c.spell_count,None);
    assert_eq!(h.log,["enter","behaviours","event2","waitPre"]);
    h.log.clear();assert_eq!(c.move_next(&mut h).unwrap(),Some(Yield::Post));
    assert_eq!(c.state,3);assert_eq!(c.waiting_pre,Some(false));assert_eq!(c.spell_count,Some(1));
    assert_eq!(h.log,["enter","before","timing","timing","timing","spell","casting","another1","event5","exists","alive","waitPost"]);
    h.log.clear();assert_eq!(c.move_next(&mut h).unwrap(),None);assert_eq!(c.state,-1);
    assert_eq!(h.log,["enter","finish0","global15"]);
    h.log.clear();assert_eq!(c.move_next(&mut h).unwrap(),None);assert_eq!(h.log,["enter"]);
}

#[test]
fn failed_factory_event_and_dependency_keep_exact_field_write_prefixes() {
    for (failure,waiting) in [("behaviours",None),("event2",None),("waitPre",Some(true))] {
        let mut c=Cast::new();let mut h=H{fail:Some(failure),..Default::default()};
        assert!(c.move_next(&mut h).is_err());assert_eq!(c.state,-1);
        assert_eq!(c.waiting_pre,waiting);assert_eq!(c.spell_count,None);
        h.fail=None;assert_eq!(c.move_next(&mut h).unwrap(),None);
    }
    let (mut c,mut h)=pre();h.fail=Some("before");
    assert!(c.move_next(&mut h).is_err());assert_eq!(c.state,-1);
    assert_eq!(c.waiting_pre,Some(false));assert_eq!(c.spell_count,Some(0));assert!(!h.log.iter().any(|s|s=="spell"));
    let (mut c,mut h)=pre();h.fail=Some("casting");
    assert!(c.move_next(&mut h).is_err());assert_eq!(c.spell_count,Some(0));assert!(!h.log.iter().any(|s|s=="event5"));
    let mut c=Cast{state:3,waiting_pre:Some(false),spell_count:Some(1)};
    let mut h=H{fail:Some("finish0"),..Default::default()};
    assert!(c.move_next(&mut h).is_err());assert_eq!(h.log,["enter","finish0"]);
}

#[test]
fn false_spell_and_synchronously_interrupted_spell_have_no_success_tail() {
    for failed_spell in [true,false] {
        let (mut c,mut h)=pre();h.spell=!failed_spell;h.casting=false;
        assert_eq!(c.move_next(&mut h).unwrap(),None);assert_eq!(c.spell_count,Some(0));
        assert_eq!(h.log.iter().any(|s|s=="casting"),!failed_spell);
        assert!(!h.log.iter().any(|s|s.starts_with("finish")||s=="event5"||s=="global15"));
    }
}

#[test]
fn target_selection_branches_retain_failed_target_reason_and_first_spell_rule() {
    for timing in [1,3] {
        let (mut c,mut h)=pre();h.timing=timing;h.search=false;
        assert_eq!(c.move_next(&mut h).unwrap(),None);assert_eq!(h.log.last().unwrap(),"finish3");
        assert!(!h.log.iter().any(|s|s=="spell"||s=="global15"));
    }
    let (mut c,mut h)=pre();h.timing=2;h.target_alive=false;
    assert_eq!(c.move_next(&mut h).unwrap(),Some(Yield::Post));
    let search=h.log.iter().position(|s|s=="search").unwrap();
    assert_eq!(&h.log[search..search+3],["search","refresh_target","spell"]);
    let (mut c,mut h)=pre();h.timing=2;h.target_alive=true;h.fail=Some("search");
    assert_eq!(c.move_next(&mut h).unwrap(),Some(Yield::Post));assert!(!h.log.iter().any(|s|s=="search"));
    let mut c=Cast{state:2,waiting_pre:Some(false),spell_count:Some(1)};
    let mut h=H{timing:3,fail:Some("search"),..Default::default()};
    assert_eq!(c.move_next(&mut h).unwrap(),Some(Yield::Post));assert!(!h.log.iter().any(|s|s=="before"||s=="search"));
    let mut c=Cast{state:2,waiting_pre:Some(false),spell_count:Some(1)};
    let mut h=H{timing:2,target_alive:false,search:false,..Default::default()};
    assert_eq!(c.move_next(&mut h).unwrap(),None);assert_eq!(h.log.last().unwrap(),"finish3");
    assert!(!h.log.iter().any(|s|s=="refresh_target"));
}

#[test]
fn multispell_resume_retains_count_and_owner_tests_are_lazy() {
    let (mut c,mut h)=pre();h.another=true;
    assert_eq!(c.move_next(&mut h).unwrap(),Some(Yield::TriggerDelta));assert_eq!(c.state,2);assert_eq!(c.spell_count,Some(1));
    assert!(!h.log.iter().any(|s|s=="event5"));h.log.clear();h.another=false;
    assert_eq!(c.move_next(&mut h).unwrap(),Some(Yield::Post));assert_eq!(c.spell_count,Some(2));assert!(!h.log.iter().any(|s|s=="before"));
    for (exists,alive,ignore,post,seen_ignore) in [(false,false,true,false,false),(true,false,false,false,true),(true,false,true,true,true),(true,true,false,true,false)] {
        let (mut c,mut h)=pre();h.exists=exists;h.alive=alive;h.ignore=ignore;
        assert_eq!(c.move_next(&mut h).unwrap(),if post {Some(Yield::Post)} else {None});
        assert_eq!(h.log.iter().any(|s|s=="ignore"),seen_ignore);
        assert_eq!(h.log.iter().any(|s|s=="alive"),exists);
        assert_eq!(h.log.iter().any(|s|s=="finish2"),!post);
        assert!(!h.log.iter().any(|s|s=="global15"));
    }
    let mut c=Cast{state:2,waiting_pre:Some(false),spell_count:Some(i32::MAX)};
    let mut h=H::default();assert_eq!(c.move_next(&mut h).unwrap(),Some(Yield::Post));assert_eq!(c.spell_count,Some(i32::MIN));
}

fn battle(mask:u32)->crate::battle::Battle<crate::event::NullSink> {
    crate::battle::Battle::new_with(crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1"),crate::event::NullSink,false,
        crate::battle::BattleOpts{..Default::default()}).unwrap()
}

#[test]
fn actual_parent_executes_spell_prefix_then_refuses_unproduced_casting_without_post() {
    let mut b=battle(0);
    for _ in 0..36000 {b.tick();if !b.active_buff_waits.is_empty(){break;}}
    let (&key,p)=b.active_buff_waits.first_key_value().unwrap();let id=p.id;
    assert_eq!(p.stage,crate::active_buff_wait::Stage::Failed);
    let c=p.cast.as_ref().unwrap();assert_eq!(c.state,-1);assert_eq!(c.waiting_pre,Some(false));assert_eq!(c.spell_count,Some(0));
    assert!(p.failure.as_ref().unwrap().contains("Ability.isCasting producer missing"));
    assert_eq!(p.wait.kind,crate::active_buff_wait::Kind::Pre);assert_eq!(p.wait.state,-1);
    assert!(b.active_buff_spell_states.contains_key(&key));assert!(b.active_buff_casts.is_empty());
    assert!(!b.native_coroutines.iter().any(|(n,_)|*n==id));
    b.tick();assert_eq!(b.active_buff_waits[&key].cast.as_ref().unwrap().spell_count,Some(0));
}

#[test]
fn cast_rollback_keeps_the_previous_wait_candidate_and_existing_default_isolation() {
    let mut b=battle(8);
    for _ in 0..36000 {b.tick();if !b.active_buff_waits.is_empty(){break;}}
    let p=b.active_buff_waits.first_key_value().unwrap().1;
    assert!(p.cast.is_none());assert_eq!(p.stage,crate::active_buff_wait::Stage::Post);
    let mut b=battle(49152|2);
    for _ in 0..2500 {b.tick();}
    assert!(b.active_buff_waits.is_empty());assert!(b.active_buff_spell_states.is_empty());
}

fn before_first_cast(b:&mut crate::battle::Battle<crate::event::NullSink>)->(u32,usize,usize) {
    for _ in 0..2500 {
        b.tick();
        for &u in &b.live_enemies {
            let t=b.world.enemy[u as usize].unwrap().template as usize;
            if let Some(i)=b.level.enemies[t].skills.iter().position(|s|matches!(s,
                crate::enemy_skill::EnemySkillImpl::ActiveBuffCooldown{native_spell:Some(_),..})) {
                assert!(b.active_buff_waits.is_empty());return (u,t,i);
            }
        }
    }
    panic!("authored ActiveBuff owner must spawn before its cooldown");
}

#[test]
fn actual_before_spell_refuses_unknown_subscriber_before_spell_and_keeps_prefix() {
    let mut b=battle(0);let (u,t,i)=before_first_cast(&mut b);
    let spec=crate::buff::BuffSpec::simple("controlled_unknown_ability_events",crate::buff::SourceKind::EnemyTalent,None,vec![]);
    let spec=b.buffs.register(spec);b.add_buff(spec,u,Some(u)).unwrap();
    assert!(!b.buffs.specs[spec as usize].native_ability_events_empty);
    b.active_buff_start_waits(u,t,i).unwrap();let id=b.active_buff_waits[&(u,i)].id;
    let c=b.active_buff_waits[&(u,i)].cast.as_ref().unwrap();assert_eq!(c.state,1);assert_eq!(c.waiting_pre,Some(true));
    assert!(b.active_buff_wait_tick(id,u,i).unwrap_err().contains("OnBeforeAbilitySpellOn"));
    let p=&b.active_buff_waits[&(u,i)];assert_eq!(p.stage,crate::active_buff_wait::Stage::Failed);
    let c=p.cast.as_ref().unwrap();assert_eq!(c.state,-1);assert_eq!(c.waiting_pre,Some(false));assert_eq!(c.spell_count,Some(0));
    assert!(!b.active_buff_spell_states.contains_key(&(u,i)));
}

#[test]
fn child_exception_retains_the_parent_yield_state_written_before_descent() {
    let mut b=battle(0);let (u,t,i)=before_first_cast(&mut b);
    // Controlled field branch; the original input asset itself is untouched.
    let crate::enemy_skill::EnemySkillImpl::ActiveBuffCooldown{native_spell:Some(plan),..}=&mut b.level.enemies[t].skills[i] else{unreachable!()};
    let mut input=plan.input.clone();input.other_fields["_waitForCasting"]=serde_json::json!(1);
    plan.input=Box::leak(Box::new(input));
    assert!(b.active_buff_start_waits(u,t,i).unwrap_err().contains("pre-wait owner/event Host missing"));
    let p=&b.active_buff_waits[&(u,i)];assert_eq!(p.stage,crate::active_buff_wait::Stage::Failed);
    let c=p.cast.as_ref().unwrap();assert_eq!(c.state,1);assert_eq!(c.waiting_pre,Some(true));assert_eq!(c.spell_count,None);
    assert_eq!(p.wait.state,-1);assert!(!b.active_buff_spell_states.contains_key(&(u,i)));
    assert!(!b.native_coroutines.iter().any(|(id,_)|*id==p.id));
}
