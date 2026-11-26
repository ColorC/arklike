use crate::{fp::Fp,selectable_group::{self as s,ConfigHost,Trigger}};

#[test]
fn buff_trigger_quantifiers_keep_empty_arrays_and_native_short_circuit() {
    let expected=[true,false,true,false];
    for (kind,want) in [0,1,2,99].into_iter().zip(expected) {
        assert_eq!(Trigger::Buff{keys:vec![],check_type:kind}.search(|_|panic!("empty input read a key")),Ok(want));
    }
    let keys=vec!["first".into(),"unavailable".into()];
    assert_eq!(Trigger::Buff{keys:keys.clone(),check_type:1}.search(|k|if k=="first"{Ok(true)}else{Err("unavailable".into())}),Ok(true));
    assert!(Trigger::Buff{keys,check_type:2}.search(|k|if k=="first"{Ok(true)}else{Err("unavailable".into())}).is_err());
    assert_eq!(Trigger::Always.search(|_|Err("should not query".into())),Ok(true));
}

struct H {log:Vec<String>,ready:Vec<bool>,search:Vec<bool>,cast:Vec<bool>,fail:Option<String>}
impl H {fn call(&mut self,n:String)->Result<(),String>{self.log.push(n.clone());if self.fail.as_ref()==Some(&n){Err(n)}else{Ok(())}}}
impl ConfigHost for H {
    fn ready(&mut self,i:usize)->Result<bool,String>{self.call(format!("ready{i}"))?;Ok(self.ready[i])}
    fn search(&mut self,i:usize,force:bool)->Result<bool,String>{assert!(force);self.call(format!("search{i}"))?;Ok(self.search[i])}
    fn target(&mut self,i:usize)->Result<Option<u32>,String>{self.call(format!("target{i}"))?;Ok(Some(7))}
    fn cast(&mut self,i:usize,t:Option<u32>)->Result<bool,String>{assert_eq!(t,Some(7));self.call(format!("cast{i}"))?;Ok(self.cast[i])}
}
#[test]
fn failed_ready_search_and_real_child_cast_preserve_authored_order() {
    let mut h=H{log:vec![],ready:vec![false,true,true,true],search:vec![true,false,true,true],cast:vec![true,true,false,true],fail:None};
    assert_eq!(s::cast_to_target(4,&mut h),Ok(Some(3)));
    assert_eq!(h.log, ["ready0","ready1","search1","ready2","search2","target2","cast2","ready3","search3","target3","cast3"]);
}
#[test]
fn unavailable_child_host_does_not_select_a_fallback() {
    let mut h=H{log:vec![],ready:vec![true,true],search:vec![true,true],cast:vec![true,true],fail:Some("target0".into())};
    assert_eq!(s::cast_to_target(2,&mut h),Err("target0".into()));
    assert_eq!(h.log,["ready0","search0","target0"]);
}

#[test]
fn missing_source_animation_refuses_both_variants_but_preserves_child_ownership() {
    for key in ["enemy_10190_pppham","enemy_10190_pppham_2"] {
        let modes=crate::enemy_sm::modes_of(key);
        let slot=modes[0].combat_own.as_ref().unwrap();
        assert!(slot.group.is_none(),"missing source clips must not become a default cast");
        let raw=crate::enemy_sm::data()[key][0].as_ref().unwrap().combat.as_ref().unwrap();
        assert!(raw.group.as_ref().unwrap().children.iter().flatten().all(|c|
            c.timing.as_ref().unwrap().refused.as_deref()==Some("group child animation missing or zero length")));
        assert!(crate::enemy_sm::selectable_group_of(raw).is_err());
        let (b,_,e)=field(key);
        let t=&b.level.enemies[b.world.enemy[e as usize].unwrap().template as usize];
        let g=b.sm_modes[b.world.enemy[e as usize].unwrap().template as usize][0].combat_own.as_ref().unwrap().group.as_ref().unwrap();
        let power=&g.children[0];let normal=&g.children[1];
        assert!(!t.comp.refused_attacks.contains_key(&power.path));
        assert!(t.comp.abilities.iter().any(|a|a.path==power.path && matches!(a.kind,crate::component::CKind::CastBuff{event:5,..})));
        assert!(!t.comp.refused_attacks.contains_key(&normal.path),"060177ee + the complete original finish body now bind the real child");
        assert!(t.comp.abilities.iter().any(|a|a.path==g.children[0].path && matches!(a.kind,crate::component::CKind::AttachOnHit{..})),"power child active buff must compile separately");
    }
    // Concrete selector and MultiRanged child lifetimes remain unavailable.
    assert!(crate::enemy_sm::modes_of("enemy_10162_mnctpt")[0].combat_own.as_ref().unwrap().group.is_none());
}

pub(crate) fn field(key:&str)->(crate::c10o_tests::B,u32,u32) {
    let data=crate::c10o_tests::data().unwrap();
    let(mut b,op)=crate::c10o_tests::field(data,crate::c10o_tests::top(data,"char_102_texas",0),1);
    let e=b.live_enemies[0];let u=e as usize;let ti=b.world.enemy[u].unwrap().template as usize;
    // Controlled source fixture, NOT a DB row or observation: retain the
    // ordinary field template's attributes; name the real serialized prefab
    // and explicitly supply its attack blackboard as a test parameter.
    let mut t=b.level.enemies[ti].clone();t.prefab=key.into();t.talents.clear();
    t.talent_bb=vec![("totalattack.attack@stun".into(),2.0,None)];
    t.comp=crate::component::compile(&t,&|_|false);
    // The old source clips are absent. Only this unit test supplies a 1s
    // clip / 0.2s event; production embedded data and refusal stay unchanged.
    let mut raw=crate::enemy_sm::data()[key][0].as_ref().unwrap().combat.as_ref().unwrap().clone();
    for c in raw.group.as_mut().unwrap().children.iter_mut().flatten() {
        c.clip=Some(1.0);let r=c.timing.as_mut().unwrap();
        r.clip=Some(1.0);r.event=Some(0.2);r.refused=None;
    }
    let group=crate::enemy_sm::selectable_group_of(Box::leak(Box::new(raw))).unwrap();
    let mut modes=crate::enemy_sm::modes_of(key);
    let slot=modes[0].combat_own.as_mut().unwrap();
    slot.kind=crate::enemy_sm::SlotKind::RandomGroup;
    slot.group=Some(std::sync::Arc::new(group));slot.group_refusal=None;
    modes[0].combat=modes[0].combat_own.clone();
    // Execute only the group, not the unrelated prefab talents/skills.
    t.comp.abilities.retain(|a|a.path.contains("/Body/Combat/") && matches!(a.kind,crate::component::CKind::CastBuff{..}|crate::component::CKind::AttachOnHit{..}));
    b.level.enemies[ti]=t;b.sm_modes[ti]=modes;
    b.register_comp_specs();b.comp_on_spawn(e);
    b.world.esm[u]=crate::enemy_sm::EnemySm::default();
    b.world.blocked_by[u]=Some(op);
    b.world.attack[u].as_mut().unwrap().timer.period=Fp::from_int(3);
    b.sink.out.clear();(b,op,e)
}

#[test]
fn normal_child_finish_executes_the_actual_node_and_selected_receiver_without_rng() {
    // T19a /: the former negative fixture was blocked only
    // by this now-hosted node/body. Keep its real payload/finish assertions.
    let(mut b,op,e)=field("enemy_10190_pppham");let u=e as usize;
    let rolls=b.rng_rolls;let hp=b.world.hp[op as usize];
    b.enemy_fsm_update(e); b.phase_native_coroutines();
    assert_eq!(b.world.esm[u].groups[1].current,Some(1));
    for _ in 0..200 {b.enemy_fsm_update(e); b.phase_native_coroutines();if b.world.esm[u].casting==0 {break;}}
    assert!(b.world.hp[op as usize]<hp,"the actual normal child must execute its melee payload");
    let ev=crate::c10o_tests::events(&b);
    let text=serde_json::to_string(&ev).unwrap();
    assert!(text.contains("normal_attack_finish"),"selected normal child's real finish buff runs");
    assert!(ev.iter().any(|e|e["kind"]=="attack_start"));
    assert!(!ev.iter().any(|e|e["kind"]=="refuse"),"{:?}",ev);
    assert!(!text.contains("power_attack_finish"),"unselected child behaviour must not run");
    assert_eq!(b.world.esm[u].groups[1].current,None);
    assert_eq!(b.rng_rolls,rolls);
}

#[test]
fn enabled_buff_trigger_chooses_power_child_with_actual_active_and_owner_buffs() {
    let(mut b,op,e)=field("enemy_10190_pppham_2");let u=e as usize;
    let spec=b.buffs.register(crate::buff::BuffSpec::simple("enemy_pppham[power_attack_flag]",crate::buff::SourceKind::EnemyTalent,None,vec![]));
    b.add_buff(spec,e,Some(e));b.sink.out.clear();let rolls=b.rng_rolls;let hp=b.world.hp[op as usize];
    b.enemy_fsm_update(e); b.phase_native_coroutines();assert_eq!(b.world.esm[u].groups[1].current,Some(0));
    for _ in 0..200 {b.enemy_fsm_update(e); b.phase_native_coroutines();if b.world.esm[u].casting==0 {break;}}
    let text=serde_json::to_string(&crate::c10o_tests::events(&b)).unwrap();
    assert!(text.contains("power_attack_finish"));assert!(!text.contains("normal_attack_finish"));
    assert!(text.contains("stun"),"power child must not drop its actual active buff");
    assert!(b.world.hp[op as usize]<hp);
    assert!(!b.buffs.contains_enabled(e,"enemy_pppham[power_attack_flag]",None),"real finish template removes the actual flag");
    assert_eq!(b.world.esm[u].casting,0);assert!(b.world.esm[u].groups[1].current.is_none());
    assert_eq!(b.rng_rolls,rolls);assert!(b.world.alive[op as usize]);
}

#[test]
fn unavailable_blackboard_does_not_initialize_or_cast_a_selectable_group() {
    let(mut b,op,e)=field("enemy_10190_pppham");let u=e as usize;
    let ti=b.world.enemy[u].unwrap().template as usize;
    b.level.enemies[ti].talent_bb.push(("totalattack.attack@atk_scale".into(),2.0,None));
    let hp=b.world.hp[op as usize];b.enemy_fsm_update(e);
    assert!(b.world.esm[u].groups[1].current.is_none());
    assert_eq!(b.world.esm[u].groups[1].mode,u8::MAX);
    assert_eq!(b.world.hp[op as usize],hp);
}
