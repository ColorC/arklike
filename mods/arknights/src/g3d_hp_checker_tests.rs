//! Native HP checker through actual LoadedBattle, source prefab binder,
//! scheduler spawn, and the ordinary buff/mode hosts. Controlled mutations
//! exercise class fields, never introduce enemy-ID production branches.
use crate::battle::{ Battle, BattleOpts};
use crate::component::{CKind, Checker, CompPlan};
use crate::data::{DamageType, EnemyTemplate};
use crate::event::JsonlSink;
use crate::fp::Fp;
use crate::g3d_hp_checker::HpCheckerState;
use crate::prefab::EnemyPrefab;
use crate::world::Uid;
use serde_json::{json, Value};

type B = Battle<JsonlSink<Vec<u8>>>;
type Edit = dyn Fn(&mut EnemyPrefab, &mut EnemyTemplate);

fn loaded_for(topic: &str, level: &str, key: &str, _unused_config: u32, edit: Option<&Edit>) -> (B, usize) {
    let data = crate::c10e_tests::data().expect("real gamedata installed");
    let snap = crate::c10e_tests::snap(topic, "native_hp_checker", &json!(level));
    let mut b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false,
        BattleOpts {   ..Default::default() }).unwrap();
    let ti = b.level.enemies.iter().position(|e| e.prefab == key).expect("real level carrier");
    if let Some(edit) = edit {
        let mut p = crate::prefab::get().enemy(key).expect("source prefab").clone();
        let t = &mut b.level.enemies[ti];
        edit(&mut p, t);

        let mut plan = CompPlan::default();
        crate::component::compile_prefab(Some(t), &t.talent_bb, &p, &|_| false, &mut plan, false);
        t.comp = plan;
        b.register_comp_specs();
    }
    (b, ti)
}

fn loaded(_unused_config: u32, edit: Option<&Edit>) -> (B, usize) {
    loaded_for("rogue_5", "Obt/Roguelike/RO5/level_rogue5_1-4", "enemy_2102_dytmbr", 0, edit)
}

fn spawn(mut b: B, ti: usize) -> (B, usize, Uid, usize) {
    let (wave, frag, action) = b.level.waves.iter().enumerate().find_map(|(wi,w)|
        w.fragments.iter().enumerate().find_map(|(fi,f)| f.actions.iter().position(|a| a.ty == 0 && a.enemy == Some(ti)).map(|ai| (wi,fi,ai)))).expect("original spawn action");
    let route_count = b.level.routes.len();
    assert!(route_count > 0);
    b.execute_action(crate::systems::scheduler::Entry { wave_start: Some(b.play_time), time: Fp::ZERO,
        frag_start: Fp::ZERO, wave, frag, action, k: 0 });
    let e = *b.live_enemies.iter().find(|&&e| b.world.enemy[e as usize].is_some_and(|x| x.template as usize == ti)).expect("scheduler spawned source carrier");
    let i = b.level.enemies[ti].comp.abilities.iter().position(|a| matches!(a.kind,
        CKind::Toggle { checker: Checker::NativeHpRatio { .. } | Checker::HpRatio { .. }, .. })).unwrap_or_else(|| panic!("{:?}", b.level.enemies[ti].comp.refused));
    b.sink.out.clear();
    (b, ti, e, i)
}

fn cfg(b: &B, ti: usize, i: usize) -> crate::g3d_hp_checker::HpCheckerConfig {
    let CKind::Toggle { checker: Checker::NativeHpRatio { config, .. }, .. } = b.level.enemies[ti].comp.abilities[i].kind else { panic!("native binder required") };
    config
}

fn on(b: &B, e: Uid, i: usize) -> bool { b.world.comp[e as usize].as_ref().unwrap().on[i] }
fn state(b: &B, e: Uid, i: usize) -> HpCheckerState { b.world.comp[e as usize].as_ref().unwrap().native_hp[i].unwrap() }
fn mode(b: &B, e: Uid) -> u8 { b.world.comp[e as usize].as_ref().unwrap().mode }
fn set_bb(t: &mut EnemyTemplate, key: &str, value: f64) {
    if let Some(x) = t.talent_bb.iter_mut().find(|(k,_,_)| k.eq_ignore_ascii_case(key)) { x.1=value; }
    else { t.talent_bb.push((key.to_string(), value, None)); }
}
fn checker(p: &mut EnemyPrefab) -> &mut crate::prefab::Comp {
    p.comps.iter_mut().find(|c| c.class == "HpRatioToggleChecker" && c.path.ends_with("/Eat")).unwrap()
}
fn damage_to(b: &mut B, e: Uid, hp: Fp) {
    let amount = b.world.hp[e as usize] - hp;
    assert!(amount > Fp::ZERO);
    assert!(b.node_damage(crate::systems::damage::NodePacket { attack_type: None, src: None, at: e, dst: e,
        atk: amount, dtype: DamageType::True, calc: false, skip: true, unhurtable: false, ignore_for_sp: true }));
}

#[test]
fn native_eat_actual_bb_and_spawn_switch_only_in_ability_tick_after_crossing_point_four() {
    let (b, ti) = loaded(0, None);
    let (mut b, ti, e, i) = spawn(b, ti);
    assert_eq!(cfg(&b, ti, i).max, 0.4_f32);
    assert!(!b.level.enemies[ti].talent_refused.iter().any(|k|k.eq_ignore_ascii_case("Eat.hp_ratio")),
        "the source LoadData consumer must own this exact BB key");
    assert!(!on(&b,e,i));
    let mh = b.world.stats[e as usize].max_hp;
    damage_to(&mut b,e,mh.mul(Fp::from_data(0.45)));
    assert_eq!(mode(&b,e),0,"the old serialized 0.5 threshold must not switch");
    b.comp_tick_native_hp_checker(e,i).unwrap();
    assert!(!on(&b,e,i));
    damage_to(&mut b,e,mh.mul(Fp::from_data(0.35)));
    assert_eq!(mode(&b,e),0,"normal damage callback must not run native checker immediately");
    let before=b.buffs.insts.len();
    b.comp_tick_native_hp_checker(e,i).unwrap();
    assert!(on(&b,e,i) && state(&b,e,i).has_changed);
    assert_eq!(mode(&b,e),1,"real unmanaged switch_mode_no_restore_no_restart_fsm executed");
    assert!(b.buffs.insts[before..].iter().any(|x| b.buffs.specs[x.spec as usize].key=="enemy_dytmbr_switch_mode"));
    let after=b.buffs.insts.len();
    b.world.hp[e as usize]=b.world.stats[e as usize].max_hp;
    b.comp_tick_native_hp_checker(e,i).unwrap();
    assert!(on(&b,e,i));
    assert_eq!(b.buffs.insts.len(),after,"once lock does not emit a second unmanaged buff");
    let ev=crate::c10o_tests::events(&b);
    let damage=ev.iter().rposition(|x| x["kind"]=="damage_settle").unwrap();
    let change=ev.iter().position(|x| x["kind"]=="mode_change").unwrap();
    assert!(damage<change);
}

#[test]
fn formal_binder_zero_elision_min_loading_and_fp_epsilon_edges_drive_live_toggle() {
    // Each case loads and spawns the original carrier, then controls its
    // exact FP HP/maxHp to isolate the primitive comparison edge.
    let min=Fp::from_f32(0.25);let max=Fp::from_f32(0.75);let eps=Fp::from_raw(42950);
    for (lt,hp,want) in [(false,min-eps,false),(false,min-eps+Fp::from_raw(1),true),
        (false,max+eps-Fp::from_raw(1),true),(false,max+eps,false),
        (true,max-eps-Fp::from_raw(1),true),(true,max-eps,false)] {
        let edit=move |p:&mut EnemyPrefab,t:&mut EnemyTemplate| {
            let c=checker(p);c.opts.insert("_maxHpRatio".into(),json!(0.75));
            c.opts.insert("_loadMinHpRatioFromBlackboard".into(),json!(1));
            c.opts.insert("_useLTForMax".into(),json!(i32::from(lt)));
            c.opts.insert("_toggleOnce".into(),json!(0));
            c.opts.insert("_setInitialToggle".into(),json!(1));c.opts.remove("_initialToggle");
            set_bb(t,"Eat.hp_ratio",0.25);
        };
        let (b,ti)=loaded(0, Some(&edit));let (mut b,ti,e,i)=spawn(b,ti);
        assert_eq!(cfg(&b,ti,i).min,0.25);assert_eq!(cfg(&b,ti,i).max,0.75);
        b.world.stats[e as usize].max_hp=Fp::ONE;b.world.hp[e as usize]=hp;
        b.comp_tick_native_hp_checker(e,i).unwrap();
        assert_eq!(on(&b,e,i),want,"lt={lt},hp={hp:?}");
    }
    let edit=|p:&mut EnemyPrefab,t:&mut EnemyTemplate| {checker(p).opts.remove("_maxHpRatio");set_bb(t,"Eat.hp_ratio",0.25);};
    let (b,ti)=loaded(0, Some(&edit));let (b,ti,_,i)=spawn(b,ti);
    assert_eq!(cfg(&b,ti,i).max,0.25,"elided serialized zero is overridden by BB, never ctor1");
}

#[test]
fn forced_initial_can_lock_off_and_once_does_not_mean_latch_on() {
    let edit=|p:&mut EnemyPrefab,_:&mut EnemyTemplate| {let c=checker(p);
        c.opts.insert("_setInitialToggle".into(),json!(1));c.opts.insert("_initialToggle".into(),json!(1));};
    let (b,ti)=loaded(0, Some(&edit));let (mut b,_,e,i)=spawn(b,ti);
    assert!(on(&b,e,i));assert!(!state(&b,e,i).has_changed);
    b.comp_tick_native_hp_checker(e,i).unwrap();
    assert!(!on(&b,e,i) && state(&b,e,i).has_changed);
    b.world.hp[e as usize]=b.world.stats[e as usize].max_hp.mul(Fp::from_data(0.2));
    b.comp_tick_native_hp_checker(e,i).unwrap();
    assert!(!on(&b,e,i),"first change latched OFF");
}

#[test]
fn detach_attach_retains_once_latch_but_real_setdata_resets_it() {
    let (b,ti)=loaded(0, None);let (mut b,ti,e,i)=spawn(b,ti);
    b.world.hp[e as usize]=b.world.stats[e as usize].max_hp.mul(Fp::from_data(0.2));
    b.comp_tick_native_hp_checker(e,i).unwrap();assert!(state(&b,e,i).has_changed);
    b.comp_detach(e,i);assert!(!on(&b,e,i));assert!(state(&b,e,i).has_changed);
    b.comp_attach(e,ti,i);assert!(on(&b,e,i));assert!(state(&b,e,i).has_changed);
    b.world.hp[e as usize]=b.world.stats[e as usize].max_hp;
    b.comp_tick_native_hp_checker(e,i).unwrap();assert!(on(&b,e,i));
    let retained_time=b.play_time+Fp::ONE;
    b.world.comp[e as usize].as_mut().unwrap().native_hp[i].as_mut().unwrap().next_active=retained_time;
    b.comp_load_native_hp_checker(e,i).unwrap();assert!(!state(&b,e,i).has_changed);
    assert_eq!(state(&b,e,i).next_active,retained_time,"LoadData does not reset the ability-owned nextActiveTime");
    b.comp_tick_native_hp_checker(e,i).unwrap();assert!(!on(&b,e,i));
}

#[test]
fn synchronous_callback_reads_old_time_then_writes_original_ability_after_mode_switch() {
    let (b,ti)=loaded(0, None);let (mut b,ti,e,i)=spawn(b,ti);
    let n=b.comp_n(ti);let sentinel=Fp::from_int(-777);
    let st=b.world.comp[e as usize].as_mut().unwrap();st.native_hp.resize(n,None);
    for j in 0..n {if j!=i {st.native_hp[j]=Some(HpCheckerState{has_changed:false,next_active:sentinel});}}
    st.native_hp[i].as_mut().unwrap().next_active=b.play_time+Fp::ONE;
    assert!(b.comp_set_native_hp_toggle(e,i,true,true).unwrap());
    assert!(on(&b,e,i));assert_eq!(mode(&b,e),0,"callback must see OLD future nextActiveTime");
    assert_eq!(state(&b,e,i).next_active,b.play_time);
    assert!(!b.comp_set_native_hp_toggle(e,i,true,false).unwrap());assert_eq!(mode(&b,e),0);
    assert!(b.comp_set_native_hp_toggle(e,i,true,true).unwrap());
    assert_eq!(mode(&b,e),1,"same-value force executes the actual unmanaged callback");
    assert_eq!(state(&b,e,i).next_active,b.play_time);
    for j in 0..n {if j!=i {assert_eq!(state(&b,e,j).next_active,sentinel,"different ability identity untouched");}}
}

#[test]
fn formal_effective_nonzero_delay_unknown_behaviour_and_inverse_are_refused() {
    let delay=|_:&mut EnemyPrefab,t:&mut EnemyTemplate|set_bb(t,"Eat.delay",0.1);
    let (b,ti)=loaded(0, Some(&delay));
    assert!(b.level.enemies[ti].comp.refused.iter().any(|x|x.contains("effective delay 0.1")),"{:?}",b.level.enemies[ti].comp.refused);
    assert!(!b.level.enemies[ti].comp.abilities.iter().any(|a|a.path.ends_with("/Eat")));
    let edit=|p:&mut EnemyPrefab,_:&mut EnemyTemplate|{p.comps.iter_mut().find(|c|c.class=="ToggleablePassiveBuffAbility"&&c.path.ends_with("/Eat")).unwrap().opts.insert("_isInverseToggle".into(),json!(1));};
    let (b,ti)=loaded(0, Some(&edit));assert!(b.level.enemies[ti].comp.refused.iter().any(|x|x.contains("inverse / toggle-off")));
    let unknown=|p:&mut EnemyPrefab,_:&mut EnemyTemplate|{let path=checker(p).path.clone();p.comps.push(crate::prefab::Comp{path,kind:"behaviour".into(),class:"BuffAfterAffecting".into(),..Default::default()});};
    let (b,ti)=loaded(0, Some(&unknown));assert!(b.level.enemies[ti].comp.refused.iter().any(|x|x.contains("behaviour OnTick Host")));
    let overflow=|_:&mut EnemyPrefab,t:&mut EnemyTemplate|set_bb(t,"Eat.hp_ratio",1e30);
    let (b,ti)=loaded(0, Some(&overflow));assert!(b.level.enemies[ti].comp.refused.iter().any(|x|x.contains("FP conversion range")));
}

#[test]
fn actual_evade_held_buff_and_initial_off_use_shared_native_lifecycle() {
    // The actual HP-checker reference migrates this family's producer;
    // the normal loader must neither bypass the binder nor run two models.
    let (b,ti)=loaded_for("rogue_2", "Obt/Roguelike/RO2/level_rogue2_ev-4", "enemy_1259_durwar", 0, None);
    assert!(!b.level.enemies[ti].talents.iter().any(|x| matches!(x, crate::systems::talent::TalentImpl::Evade { .. })), "old text/shape-derived producer is disabled for the actual native class");
    let (mut b,ti,e,i)=spawn(b,ti);assert!(!on(&b,e,i));
    let CKind::Toggle{buffs,..}=&b.level.enemies[ti].comp.abilities[i].kind else{unreachable!()};
    let key=buffs[0].key.clone();
    b.world.hp[e as usize]=b.world.stats[e as usize].max_hp.mul(Fp::from_data(0.2));
    b.comp_tick_native_hp_checker(e,i).unwrap();
    let held=b.world.comp[e as usize].as_ref().unwrap().held.iter().find(|(a,_)|*a as usize==i).unwrap().1;
    assert_eq!(b.buffs.specs[b.buffs.insts[held as usize].spec as usize].key,key);
    assert_eq!(b.buffs.insts[held as usize].source,Some(e));assert!(!b.buffs.insts[held as usize].finished);
    b.comp_detach(e,i);assert!(b.buffs.insts[held as usize].finished);
    assert!(on(&b,e,i),"actual _setToggleFalseOnDetached=0 retains the ability toggle field");
}

#[test]
fn native_ratio_errors_and_refused_callbacks_propagate_instead_of_false_success() {
    let (b,ti)=loaded(0, None);let (mut b,_,e,i)=spawn(b,ti);
    b.world.stats[e as usize].max_hp=Fp::ZERO;
    assert!(b.comp_tick_native_hp_checker(e,i).unwrap_err().contains("division exceptional"));
    assert!(!on(&b,e,i));assert!(!state(&b,e,i).has_changed);
    let (b,ti)=loaded(0, None);let (mut b,ti,e,i)=spawn(b,ti);
    let spec=b.comp_specs[ti][i].unmanaged[0] as usize;
    b.buffs.specs[spec].graph=Some(std::sync::Arc::new(crate::nodes::Graph{events:vec![(crate::nodes::Ev::BuffStart,vec![crate::nodes::Op::SetBodyDirection{
        at:crate::nodes::Role::BuffOwner,direction:99,value:None,source:None,include_face:false,only_face:false,force:false}])],..Default::default()}));
    assert!(b.comp_set_native_hp_toggle(e,i,true,false).unwrap_err().contains("unmanaged callback refused"));
    assert!(b.refused.iter().any(|(_,x)|x.contains("shared array index 99")));
    assert_eq!(mode(&b,e),0,"refused callback did not substitute the real mode effect");
}

#[test]
fn explicit_hp_order_runs_through_real_battle_tick_after_damage() {
    let (b, ti) = loaded(0, None);
    let (mut b, _, e, i) = spawn(b, ti);
    let hp = b.world.stats[e as usize].max_hp.mul(Fp::from_data(0.35));
    damage_to(&mut b, e, hp);
    assert_eq!(mode(&b, e), 0, "damage is not an HP-checker tick");
    let frame = b.frame;
    b.tick();
    assert_eq!(b.frame, frame + 1);
    assert_eq!(mode(&b, e), 1, "real FSM/ability schedule dispatches the opt-in checker");
    assert!(state(&b, e, i).has_changed);
}

#[test]
fn default_native_hp_checker_ticks_from_the_ability_tail_without_the_opt_in_flag() {
    // T09b: the checker is the owning ability's OnTick; the old
    // --enable-g3d-hp-checker provisional call is gone.
    let (mut b, ti) = loaded(0, None);

    let (mut b, _, e, i) = spawn(b, ti);
    assert!(!on(&b, e, i));
    let hp = b.world.stats[e as usize].max_hp.mul(Fp::from_data(0.35));
    damage_to(&mut b, e, hp);
    assert_eq!(mode(&b, e), 0, "damage is not an HP-checker tick");
    b.tick();
    assert_eq!(mode(&b, e), 1, "the ability tail dispatches the checker by default");
    assert!(state(&b, e, i).has_changed);
    // A second tail call in the same frame is the same ability OnTick once.
    let changed = state(&b, e, i).has_changed;
    b.native_hp_tail(e);
    assert_eq!(state(&b, e, i).has_changed, changed);
}
