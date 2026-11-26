//! Production-path device checks: real assets, normal creation and events.

use crate::attributes::Attr;
use crate::backend::Mech;
use crate::battle::{Battle, BattleOpts};
use crate::event::{NullSink, Side};
use crate::fp::Fp;

fn battle(stage: &str, _unused_config: u32) -> Battle<NullSink> {
    battle_topic(stage, "rogue_3", 0)
}

fn battle_topic(stage: &str, topic: &str, _unused_config: u32) -> Battle<NullSink> {
    let d = crate::c10e_tests::data().expect("gamedata");
    let s = crate::c13_tests::level_snap(stage, topic);
    Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap()
}

fn character(b: &Battle<NullSink>, id: &str) -> u32 {
    b.world.op.iter().enumerate().find_map(|(uid, op)| {
        op.as_ref().filter(|o| b.ops[o.template as usize].char_id == id && b.world.alive[uid]).map(|_| uid as u32)
    }).unwrap_or_else(|| panic!("{id}: no created character; {:?}", b.refused))
}

fn missing_creation_dependency(stage: &str, topic: &str, key: &str) {
    let data=crate::c10e_tests::data().unwrap();
    let mut level=crate::data::Level::load(data,&crate::c13_tests::level_snap(stage,topic)).unwrap();
    for p in level.predefined.iter_mut().filter(|p|p.key==key) {
        p.raw["overrideTalents"]=serde_json::json!([{"prefabKey":"unhosted_override"}]);
    }
    let plans=crate::predefined::plan(data,&mut level,&mut Vec::new());
    assert!(level.load_refusals.iter().any(|(m,k)|*m==Mech::PredefinedToken&&k.starts_with(key)&&k.contains("talent override")));
    assert!(!plans.iter().any(|p|p.inst.key==key));
}

#[test]
fn g3b_wdfarm_real_prefab_finishes_into_max_cost_and_cost() {
    let mut b = battle("Obt/Roguelike/RO3/level_rogue3_2-4", 0);
    assert!(!b.refused.iter().any(|(m, k)| *m == Mech::PredefinedToken && k.starts_with("trap_111_wdfarm")), "{:?}", b.refused);
    let uid = character(&b, "trap_111_wdfarm");
    assert_eq!(b.world.side[uid as usize], Side::Enemy);
    assert_eq!(b.calib_unit(uid)["unit_kind"], "Trap");
    let sample=b.calib_sample();
    let row=sample["units"].as_array().unwrap().iter().find(|u| u["uid"]==uid).unwrap();
    assert_eq!(row["kind"],"Trap");
    assert_eq!(row["side"],2);
    assert!(b.world.enemy[uid as usize].is_none(), "Trap inherits Character, never Enemy");
    assert_eq!(b.world.blocker[uid as usize].unwrap().capacity, 5);
    assert!(b.world.op[uid as usize].as_ref().unwrap().skill.is_none(), "invalid SkillData prefab creates no BasicSkill");
    let (cap, killed, live) = (b.level.options.max_cost, b.killed, b.sched.wave_live);
    b.cost = 0;
    b.kill(uid, None);
    assert_eq!((b.level.options.max_cost, b.cost), ((cap + 5).min(b.max_cost_ceil), 5));
    assert_eq!((b.killed, b.sched.wave_live), (killed, live));
    assert!(!b.live_ops.contains(&uid));
}

#[test]
fn g3b_wpnsts_predefined_restores_immunity_and_audio_owner_contract() {
    let b = battle_topic("Obt/Roguelike/RO2/level_rogue2_4-8", "rogue_2", 0);
    assert!(!b.refused.iter().any(|(m, k)| *m == Mech::PredefinedToken && k.contains("trap_057_wpnsts")), "{:?}", b.refused);
    let uid = character(&b, "trap_057_wpnsts");
    assert!(b.buffs.contains_enabled(uid, "wpnsts_abnormalimmunes", None));
    assert!(b.ops.iter().any(|t| t.char_id == "trap_057_wpnsts" && t.comp_talents.iter().any(|a| a.path.contains("Modes/Ally/Talents/1"))));
}

#[test]
fn g3b_max_cost_runtime_caps_at_preprocessed_ceiling_and_optional_current_clamp() {
    use crate::nodes::Role;
    use crate::systems::nodes::Ctx;
    use crate::trap_runtime::TrapOp;
    let mut b=battle("Obt/Roguelike/RO3/level_rogue3_1-3", 0);
    b.max_cost_ceil=110;
    b.level.options.max_cost=105;
    b.cost=109;
    assert!(b.run_trap_op(&Ctx::default(),&TrapOp::MaxCost{source:Role::Source,delta:20,clamp_current:false}));
    assert_eq!((b.level.options.max_cost,b.cost),(110,109));
    assert!(b.run_trap_op(&Ctx::default(),&TrapOp::MaxCost{source:Role::Source,delta:-7,clamp_current:true}));
    assert_eq!((b.level.options.max_cost,b.cost),(103,103));
    assert!(b.run_trap_op(&Ctx::default(),&TrapOp::MaxCost{source:Role::Source,delta:-200,clamp_current:false}));
    assert_eq!((b.level.options.max_cost,b.cost),(-97,103),"SetMaxCost's lower side has no zero clamp");
}

#[test]
fn g3b_predefined_actual_circle_asset_reaches_ranged_candidate_host() {
    use crate::physical_range::{overlaps_character_with_predefined as hit,CollisionError};
    assert!(hit("trap_008_farm",(0.0,0.0),1.0,(1.2,0.0),true).unwrap());
    assert!(!hit("trap_008_farm",(0.0,0.0),1.0,(1.3,0.0),true).unwrap());
    assert!(matches!(hit("trap_008_farm",(0.0,0.0),1.0,(1.2,0.0),false),Err(CollisionError::MissingAsset(_))));
    assert!(matches!(hit("trap_111_wdfarm",(0.0,0.0),1.0,(0.0,0.0),true),Err(CollisionError::UnsupportedAsset{..})),"original prefab layer9 is not silently rewritten to layer10");
    let mut b=battle("Obt/Roguelike/RO3/level_rogue3_2-6", 0);
    let farm=character(&b,"trap_008_farm");
    let enemy=loop {
        if let Some(e)=b.live_enemies.iter().copied().find(|&u|b.world.enemy[u as usize].unwrap().range_radius>Fp::ZERO) {break e;}
        assert!(b.frame<12_000 && b.outcome.is_none());b.tick();
    };
    let centre=b.world.pos[farm as usize];
    for &u in &b.live_ops {if u!=farm {b.world.pos[u as usize]=(Fp::from_int(999),Fp::from_int(999));}}
    let r=b.world.enemy[enemy as usize].unwrap().range_radius;
    // Isolate the collider after checking the authored target-free filter.
    // MarkFinish alone does not remove the Buff's abnormal attributes; the
    // normal container cleanup must run before selection can see the change.
    b.world.pos[enemy as usize]=(centre.0-r-Fp::from_data(0.2),centre.1);
    assert_ne!(b.world.abnormal[farm as usize]&crate::buff::ABN_ALLY_TARGET_FREE,0);
    assert_eq!(b.enemy_range_target(enemy).0,None,"the authored target-free device is excluded independently of collider size");
    let free=b.buffs.by_owner[farm as usize].iter().copied().find(|&id|b.buffs.spec_of(id).key=="farm_target_free").unwrap();
    b.remove_buff(free,"isolate_collider");
    b.flush_finished_buffs_native(farm);
    assert_eq!(b.world.abnormal[farm as usize]&crate::buff::ABN_ALLY_TARGET_FREE,0);
    // The current asset also has a compiled selector. This regression is
    // specifically for the rangeRadius collider candidate adapter below,
    // so exercise that adapter rather than the separate point-range selector.
    let template=b.world.enemy[enemy as usize].unwrap().template as usize;
    b.level.enemies[template].comp.attack_tag_selectors.clear();
    assert_eq!(b.enemy_range_target(enemy).0,Some(farm),"real range candidate uses the original .25 collider rather than point radius or absent operator table entry");
    b.world.pos[enemy as usize]=(centre.0-r-Fp::from_data(0.3),centre.1);
    assert_ne!(b.enemy_range_target(enemy).0,Some(farm));
}

#[test]
fn g3b_farm_real_skill_spends_cost_changes_mode_and_deploy_limit() {
    let mut b = battle("Obt/Roguelike/RO3/level_rogue3_2-6", 0);
    assert!(!b.refused.iter().any(|(m, k)| *m == Mech::PredefinedToken && k.starts_with("trap_008_farm")), "{:?}", b.refused);
    let uid = character(&b, "trap_008_farm");
    let u = uid as usize;
    let t = b.world.op[u].as_ref().unwrap().template as usize;
    let cost = b.ops[t].skill.as_ref().unwrap().prefab.as_ref().unwrap().required_cost.unwrap();
    assert_eq!(cost, 20);
    let (limit, life) = (b.level.options.character_limit, b.life);
    b.world.op[u].as_mut().unwrap().skill.as_mut().unwrap().sp = Fp::from_int(120);
    b.cost = 50;
    assert!(b.skill_ready(uid));
    assert!(b.cast_skill(uid, "manual"));
    assert_eq!(b.cost, 30);
    for _ in 0..3 { b.frame += 1; b.tick_predefined_character(uid); }
    assert_eq!(b.level.options.character_limit, limit + 1);
    assert_eq!(b.world.comp[u].as_ref().unwrap().mode, 1);
    assert_eq!(b.world.attrs[u].get(Attr::Def), b.ops[t].def.mul(Fp::from_int(3)));
    assert_eq!(b.world.attrs[u].get(Attr::MagicResistance), Fp::from_int(30));
    assert_eq!(b.world.attrs[u].get(Attr::HpRecoveryPerSec), Fp::from_int(10));
    assert!(b.world.abnormal[u] & crate::buff::ABN_HEAL_FREE != 0);
    b.world.hp[u] = Fp::from_int(1000);
    for _ in 0..30 { b.tick_hp_recovery(uid); }
    assert!((b.world.hp[u].to_f64() - 1010.0).abs() < 0.001, "natural recovery bypasses HEAL_FREE");
    b.kill(uid, None);
    assert_eq!(b.life, life - 1, "farm_t_1 executes ON_OWNER_FINISH");
}

#[test]
fn g3b_farm_cost_failure_keeps_sp_and_revert_restores_refusal() {
    let mut b = battle("Obt/Roguelike/RO3/level_rogue3_2-6", 0);
    let uid = character(&b, "trap_008_farm");
    let u = uid as usize;
    b.world.op[u].as_mut().unwrap().skill.as_mut().unwrap().sp = Fp::from_int(120);
    b.cost = 19;
    assert!(!b.skill_ready(uid));
    assert!(!b.cast_skill(uid, "manual"));
    assert_eq!(b.cost, 19);
    assert_eq!(b.world.op[u].as_ref().unwrap().skill.unwrap().sp, Fp::from_int(120));
    // Default-on lifecycle has no rollback switch. A real missing creation
    // dependency must still refuse before a partial character is published.
    missing_creation_dependency("Obt/Roguelike/RO3/level_rogue3_2-6","rogue_3","trap_008_farm");
}

#[test]
fn g3b_wdfarm_environment_flag_filters_only_environment_packets() {
    let mut b = battle("Obt/Roguelike/RO3/level_rogue3_2-4", 0);
    let uid = character(&b, "trap_111_wdfarm");
    let pre = b.world.hp[uid as usize];

    // The actual template scales this packet to zero. Native ApplyModifier
    //  L104-108 returns false after that callback, before HP writing.
    assert!(!b.environment_damage(None, uid, Fp::from_int(100), crate::data::DamageType::True));
    assert_eq!(b.world.hp[uid as usize], pre);

    assert!(!b.environment_damage(None, uid, Fp::from_int(100), crate::data::DamageType::True), "a repeated zero packet has the same native false result");
    assert_eq!(b.world.hp[uid as usize], pre);

    b.no_source_damage(uid, Fp::from_int(100), false);
    assert_eq!(b.world.hp[uid as usize], pre - Fp::from_int(100), "no-source alone is not environment");
}

#[test]
fn g3b_hp_recovery_reads_flat_and_max_hp_ratio_attributes() {
    let mut b = battle("Obt/Roguelike/RO3/level_rogue3_2-6", 0);
    let uid = character(&b, "trap_008_farm");
    let u = uid as usize;
    b.world.hp[u] = Fp::from_int(1000);
    let mut raw = b.world.attrs[u].raw;
    raw[Attr::HpRecoveryPerSec.idx()] = Fp::from_int(10);
    raw[Attr::HpRecoveryPerSecByMaxHpRatio.idx()] = Fp::from_f32(0.02);
    b.world.attrs[u] = crate::attributes::AttrSet::new(raw);
    b.tick_hp_recovery(uid);
    let gain = (Fp::from_int(10) + b.world.stats[u].max_hp.mul(Fp::from_f32(0.02))).mul(b.dt);
    assert_eq!(b.world.hp[u], Fp::from_int(1000) + gain);
}

fn aura_buff(b: &Battle<NullSink>, target: u32) -> Option<u32> {
    b.buffs.by_owner[target as usize].iter().copied().find(|&n| {
        let x = &b.buffs.insts[n as usize];
        !x.finished && b.buffs.specs[x.spec as usize].key == "vgctrl_s[aura]"
    })
}

/// A control entity registered through the shared World and birth event,
/// with no attack/scheduler behaviour to interfere with aura observations.
fn aura_target(b: &mut Battle<NullSink>, owner: u32, notify: bool) -> u32 {
    let mut raw = b.world.attrs[owner as usize].raw;
    raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
    raw[Attr::Atk.idx()] = Fp::from_int(100);
    raw[Attr::Def.idx()] = Fp::from_int(100);
    let uid = b.world.spawn(b.world.side[owner as usize], b.world.class[owner as usize], b.world.pos[owner as usize], crate::attributes::AttrSet::new(raw));
    b.world.unit_meta[uid as usize].category = 1;
    b.buffs.ensure_owner(uid);
    b.live_ops.push(uid);
    if notify { b.owner_born_event(uid); b.owner_post_born_event(uid); }
    uid
}

#[test]
fn g3b_vgctrl_wrapper_real_cast_birth_periodic_filter_and_stop() {
    let mut b = battle("Obt/Roguelike/RO3/level_rogue3_ev-5", 0);
    let owner = character(&b, "trap_092_vgctrl");
    let u = owner as usize;
    let t = b.world.op[u].as_ref().unwrap().template as usize;
    let def = b.ops[t].skill.as_ref().unwrap();
    assert_eq!(def.skill_type, crate::skill::SkillType::Auto);
    assert_eq!(def.duration, Fp::from_int(35));
    let wrapped = def.prefab.as_ref().unwrap().wrapped_indices.clone();
    assert_eq!(wrapped.len(), 1);
    let target = aura_target(&mut b, owner, true);
    assert!(aura_buff(&b, target).is_none(), "wrapper members stay detached before cast");
    b.world.op[u].as_mut().unwrap().skill.as_mut().unwrap().sp = Fp::from_int(500);
    b.tick_predefined_character(owner);
    assert!(b.world.op[u].as_ref().unwrap().skill.unwrap().active.is_some());
    assert!(aura_buff(&b, target).is_some(), "DoAttach deals existing units immediately");
    assert_eq!(b.world.attrs[target as usize].get(Attr::Atk), Fp::from_int(100).mul(Fp::ONE + Fp::from_data(0.2)));
    let born = aura_target(&mut b, owner, true);
    assert!(aura_buff(&b, born).is_some(), "UNIT_BORN is independent of refresh timer");
    // Consume Reset(waitFirstPeriod=false)'s initial ready tick, then the
    // target stays until the next one-second periodic pass.
    b.comp_update(owner);
    // A-6002: Unit.get_category is the constant 1 and this aura's motion
    // mask is 3, so the native way out is its `_VerifyAdvanced` same-side
    // isAllyTargetFree check (Entity.get_isAllyTargetFree, flag 15).
    b.world.abnormal[target as usize] |= crate::buff::ABN_ALLY_TARGET_FREE;
    b.comp_update(owner);
    assert!(aura_buff(&b, target).is_some());
    for _ in 0..31 { b.comp_update(owner); }
    assert!(aura_buff(&b, target).is_none());
    let active = b.world.op[u].as_ref().unwrap().skill.unwrap().active.unwrap();
    b.remove_buff(active, "test_skill_end");
    // MarkFinish is followed by the native BuffContainer cleanup pass;
    // that pass dispatches the skill's OnFinish/StopAffect callback.
    b.tick_buffs(owner);
    assert!(aura_buff(&b, born).is_none(), "StopAffect detaches wrapped member and its target buffs");
    assert_eq!(b.world.attrs[born as usize].get(Attr::Atk), Fp::from_int(100));
}

#[test]
fn g3b_global_aura_target_dictionary_does_not_readd_expired_buff() {
    let mut b = battle("Obt/Roguelike/RO3/level_rogue3_ev-5", 0);
    let owner = character(&b, "trap_092_vgctrl");
    let target = aura_target(&mut b, owner, true);
    b.world.op[owner as usize].as_mut().unwrap().skill.as_mut().unwrap().sp = Fp::from_int(500);
    b.tick_predefined_character(owner);
    let buff = aura_buff(&b, target).unwrap();
    b.remove_buff(buff, "test_buff_expired");
    for _ in 0..32 { b.comp_update(owner); }
    assert!(aura_buff(&b, target).is_none(), "native target record survives buff expiry");
    b.world.abnormal[target as usize] |= crate::buff::ABN_ALLY_TARGET_FREE;
    for _ in 0..32 { b.comp_update(owner); }
    b.world.abnormal[target as usize] &= !crate::buff::ABN_ALLY_TARGET_FREE;
    for _ in 0..32 { b.comp_update(owner); }
    assert!(aura_buff(&b, target).is_some(), "leaving target map allows a fresh DealTarget");
}

#[test]
fn g3b_global_aura_reads_registered_units_before_live_list_insertion() {
    let mut b=battle("Obt/Roguelike/RO3/level_rogue3_ev-5", 0);
    let owner=character(&b,"trap_092_vgctrl");
    let target=aura_target(&mut b,owner,false);
    b.live_ops.retain(|&u|u!=target);
    b.world.op[owner as usize].as_mut().unwrap().skill.as_mut().unwrap().sp=Fp::from_int(500);
    b.tick_predefined_character(owner);
    assert!(aura_buff(&b,target).is_some(),"DoAttach enumerates allUnits instead of managed/scheduler lists");
    b.kill(owner,None);
    assert!(!b.world.registered_units.contains(&owner));
    assert!(b.world.registered_units.contains(&target));
}

#[test]
fn g3b_global_aura_death_honours_remove_on_detach_switch() {
    for remove in [false, true] {
        let mut b = battle("Obt/Roguelike/RO3/level_rogue3_ev-5", 0);
        let owner = character(&b, "trap_092_vgctrl");
        let target = aura_target(&mut b, owner, true);
        let t = b.level.enemies.len() + b.world.op[owner as usize].as_ref().unwrap().template as usize;
        let i = b.ops[b.world.op[owner as usize].as_ref().unwrap().template as usize].skill.as_ref().unwrap().prefab.as_ref().unwrap().wrapped_indices[0];
        if let crate::component::CKind::Aura { lifecycle: Some(g), .. } = &mut std::sync::Arc::make_mut(&mut b.comp_abs[t - b.level.enemies.len()])[i].kind { g.remove_on_detach = remove; }
        else { panic!("wrapper is not native global aura"); }
        b.world.op[owner as usize].as_mut().unwrap().skill.as_mut().unwrap().sp = Fp::from_int(500);
        b.tick_predefined_character(owner);
        assert!(aura_buff(&b, target).is_some());
        b.comp_on_death(owner);
        assert_eq!(aura_buff(&b, target).is_none(), remove);
        assert!(b.world.comp[owner as usize].as_ref().unwrap().aura_targets.is_empty());
    }
}

#[test]
fn g3b_airsup_real_passive_skill_attaches_native_flags_once() {
    let d=crate::c10e_tests::data().unwrap();
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO4/level_rogue4_1-3","rogue_4");
    let strict=Battle::new_with(d,&snap,NullSink,false,BattleOpts{..Default::default()}).unwrap();
    assert!(!strict.refused.iter().any(|(m,k)|*m==Mech::PredefinedToken && k.starts_with("trap_037_airsup")),"{:?}",strict.refused);
    // The current Rune comparison Host is installed; use its normal path.
    let b = battle_topic("Obt/Roguelike/RO4/level_rogue4_1-3", "rogue_4", 0);
    let uid = character(&b, "trap_037_airsup");
    let u = uid as usize;
    let t = b.world.op[u].as_ref().unwrap().template as usize;
    assert_eq!(b.ops[t].skill.as_ref().unwrap().skill_type, crate::skill::SkillType::Passive);
    assert!(b.world.op[u].as_ref().unwrap().skill.unwrap().active.is_none());
    assert_ne!(b.world.abnormal[u] & crate::buff::ABN_INVINCIBLE, 0);
    assert_ne!(b.world.abnormal[u] & crate::buff::ABN_HIDDEN, 0);
    let n = b.buffs.by_owner[u].iter().filter(|&&n| {
        let x = &b.buffs.insts[n as usize];
        !x.finished && b.buffs.specs[x.spec as usize].key == "trap_airsup_base"
    }).count();
    assert_eq!(n, 1);
    missing_creation_dependency("Obt/Roguelike/RO4/level_rogue4_1-3","rogue_4","trap_037_airsup");
    let old_selector = battle_topic("Obt/Roguelike/RO4/level_rogue4_1-3", "rogue_4", 0);
    assert!(old_selector.world.unit_meta.iter().any(|m|m.id=="trap_037_airsup"), "passive skill without an explicit selector is independent of bit2");
}

#[test]
fn g3b_predefined_skill_override_flows_into_real_cost_skill() {
    let b = battle("Obt/Roguelike/RO3/level_rogue3_2-6", 0);
    let uid = character(&b, "trap_008_farm");
    let mut inst = b.level.predefined.iter().find(|p| p.key == "trap_008_farm").unwrap().clone();
    inst.raw["overrideSkillBlackboard"] = serde_json::json!([{"key":"COST", "value":7.0, "valueStr":null}]);
    let mut t = b.ops[b.world.op[uid as usize].as_ref().unwrap().template as usize].clone();
    crate::trap_runtime::compile_predefined_skill(crate::c10e_tests::data().unwrap(), &inst, &mut t,
        crate::predefined_assets::entity(&inst.key).unwrap(), crate::predefined_assets::doc()["skills"].get("sktok_farm")).unwrap();
    assert_eq!(t.skill.as_ref().unwrap().prefab.as_ref().unwrap().required_cost, Some(7));
}

#[test]
fn g3b_predefined_override_keeps_strings_and_preserves_skill_database() {
    let raw = serde_json::json!({"blackboard":[{"key":"Branch_Id","value":3.0,"valueStr":"old"},{"key":"keep","value":4.0,"valueStr":null}]});
    let converted = crate::trap_runtime::override_skill_blackboard(&raw, &serde_json::json!([
        {"key":"branch_id","value":0.0,"valueStr":"actual_branch"},
        {"key":"count","value":2.0,"valueStr":null}
    ])).unwrap();
    assert_eq!(converted["blackboard"][0]["valueStr"], "actual_branch");
    assert_eq!(converted["blackboard"][0]["value"], 0.0);
    assert_eq!(converted["blackboard"][1]["key"], "keep");
    assert_eq!(converted["blackboard"][2]["key"], "count");
    assert_eq!(raw["blackboard"][0]["valueStr"], "old", "conversion is per instance");
}

#[test]
fn g3b_vgctrl_wrapper_natural_expiry_detaches_members() {
    let mut b = battle("Obt/Roguelike/RO3/level_rogue3_ev-5", 0);
    let owner = character(&b, "trap_092_vgctrl");
    let target = aura_target(&mut b, owner, true);
    b.world.op[owner as usize].as_mut().unwrap().skill.as_mut().unwrap().sp = Fp::from_int(500);
    b.tick_predefined_character(owner);
    assert!(aura_buff(&b, target).is_some());
    for _ in 0..1049 {
        b.frame += 1;
        b.tick_buffs(owner);
        b.tick_predefined_character(owner);
    }
    assert!(b.world.op[owner as usize].as_ref().unwrap().skill.unwrap().active.is_some());
    // Q32 dt is not the rational 1/30; cross the native 35-second FP
    // deadline without replacing it with an integer frame threshold.
    for _ in 0..3 {
        b.frame += 1;
        b.tick_buffs(owner);
        b.tick_predefined_character(owner);
    }
    assert!(b.world.op[owner as usize].as_ref().unwrap().skill.unwrap().active.is_none());
    assert!(aura_buff(&b, target).is_none());
}
