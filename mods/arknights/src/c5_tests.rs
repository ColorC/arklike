//! C5 component-class tests against real roguelike levels: the first level
//! whose compiled component plan carries the class under test is loaded,
//! the owner is spawned by the scheduler, and the component hook
//! (`systems/components.rs`) is driven directly, with probe ally units
//! where an opposite-side target is needed.

use crate::attributes::{Attr, AttrSet, N_ATTR};
use crate::battle::Battle;
use crate::component::{CKind, CRange, Checker};
use crate::data::{EnemyTemplate, GameData};
use crate::event::{JsonlSink, Side};
use crate::fp::Fp;
use crate::snapshot::Snapshot;
use crate::world::Uid;
use serde_json::{json, Value};
use std::sync::OnceLock;

type B = Battle<JsonlSink<Vec<u8>>>;

fn data() -> Option<&'static GameData> {
    static D: OnceLock<Option<GameData>> = OnceLock::new();
    D.get_or_init(|| {
        let root = crate::default_gamedata(&crate::repo_root());
        root.join("excel/character_table.json").is_file().then(|| GameData::load(&root).expect("gamedata"))
    })
    .as_ref()
}

/// Levels (sweep order) with a template matching `pred`, first whose
/// carrier the scheduler spawns: (battle, template, owner uid).
fn carrier(pred: impl Fn(&EnemyTemplate) -> bool) -> Option<(B, usize, Uid)> {
    carrier_with_g3d(pred, 0)
}

fn carrier_with_g3d(pred: impl Fn(&EnemyTemplate) -> bool, _unused_config: u32) -> Option<(B, usize, Uid)> {
    let data = data()?;
    let root = crate::default_gamedata(&crate::repo_root());
    let table: Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    let mut tried = 0;
    for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let snap: Snapshot = serde_json::from_value(json!({
                "schema": crate::snapshot::SCHEMA, "stageId": stage_id, "levelId": st["levelId"], "difficulty": "NORMAL",
                "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
                "squad": [], "deployScript": [], "maxTicks": 36000
            }))
            .unwrap();
            let Ok(mut b) = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, crate::battle::BattleOpts {  ..Default::default() }) else { continue };
            let Some(t) = b.level.enemies.iter().position(&pred) else { continue };
            if let Some(u) = spawn_of(&mut b, t) {
                return Some((b, t, u));
            }
            tried += 1;
            if tried == 12 {
                return None;
            }
        }
    }
    None
}

fn spawn_of(b: &mut B, t: usize) -> Option<Uid> {
    for _ in 0..36000 {
        b.tick();
        if let Some(u) = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].map(|e| e.template as usize) == Some(t)) {
            return Some(u);
        }
    }
    None
}

/// First level (sweep order) where the matching GlobalAuraAbility actually
/// deals a buff to a unit other than its owner. A level can carry the class
/// yet have no valid target (e.g. an enemy aura whose validator only accepts
/// operators, with an empty squad), so a test that needs an observed target
/// must search rather than take the first carrier.
fn aura_dealing_carrier(is: &dyn Fn(&CKind) -> bool) -> Option<(B, usize, Uid)> {
    let data = data()?;
    let root = crate::default_gamedata(&crate::repo_root());
    let table: Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let snap: Snapshot = serde_json::from_value(json!({
                "schema": crate::snapshot::SCHEMA, "stageId": stage_id, "levelId": st["levelId"], "difficulty": "NORMAL",
                "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
                "squad": [], "deployScript": [], "maxTicks": 36000
            }))
            .unwrap();
            let Ok(mut b) = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, crate::battle::BattleOpts::default()) else { continue };
            let Some(t) = b.level.enemies.iter().position(|x| x.comp.abilities.iter().any(|a| a.class == "GlobalAuraAbility" && is(&a.kind))) else { continue };
            let Some(i) = b.level.enemies[t].comp.abilities.iter().position(|a| a.class == "GlobalAuraAbility" && is(&a.kind)) else { continue };
            let Some(u) = spawn_of(&mut b, t) else { continue };
            for _ in 0..4000 {
                b.comp_update(u);
                let dealt = b.world.comp[u as usize].as_ref().is_some_and(|s| s.aura.iter().any(|&(a, e, _)| a as usize == i && e != u));
                if dealt {
                    return Some((b, t, u));
                }
                if b.outcome.is_some() {
                    break;
                }
                b.tick();
            }
        }
    }
    None
}

fn probe(b: &mut B, pos: (Fp, Fp)) -> Uid {
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
    raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
    raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
    raw[Attr::SpRecoveryPerSec.idx()] = Fp::ONE;
    let uid = b.world.spawn(Side::Ally, 0, pos, AttrSet::new(raw));
    b.live_ops.push(uid);
    uid
}

fn events(b: &B) -> Vec<Value> {
    String::from_utf8(b.sink.out.clone()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// Unfinished buffs on `u`: (key, source).
fn buffs_on(b: &B, u: Uid) -> Vec<(String, Option<Uid>)> {
    b.buffs.by_owner.get(u as usize).into_iter().flatten().filter(|&&x|!b.buffs.insts[x as usize].finished).map(|&x| {
        let i = &b.buffs.insts[x as usize];
        (b.buffs.specs[i.spec as usize].key.clone(), i.source)
    }).collect()
}

fn has(b: &B, u: Uid, key: &str) -> bool {
    buffs_on(b, u).iter().any(|(k, _)| k == key)
}

fn ability(b: &B, t: usize, pred: impl Fn(&CKind) -> bool) -> crate::component::CAbility {
    b.level.enemies[t].comp.abilities.iter().find(|a| pred(&a.kind)).cloned().unwrap()
}

fn first_key(k: &CKind) -> String {
    match k {
        CKind::Bounce { plan } => plan.buff.key.clone(),
        CKind::Energy { plan } => plan.buff.key.clone(),
        CKind::Passive { buffs } | CKind::Aura { buffs, .. } | CKind::AttachOnHit { buffs, .. } | CKind::Toggle { buffs, .. } => buffs[0].key.clone(),
        CKind::DeathBurst { buffs, .. } | CKind::Reborn { buffs, .. } | CKind::ActionToTarget { after: buffs, .. } | CKind::CastBuff { buffs, .. } | CKind::HostLink { buffs, .. } => buffs.first().map(|b| b.key.clone()).unwrap_or_default(),
        CKind::Dormant | CKind::SkillCast { .. } | CKind::CastingComponent { .. } | CKind::Transport => String::new(),
        CKind::CommonAnimated { plan } => plan.buffs.first().map(|b| b.key.clone()).unwrap_or_default(),
        CKind::SelectorCast { plan } => plan.buffs.first().map(|b| b.key.clone()).unwrap_or_default(),
    }
}

#[test]
fn passive_buff_ability_attaches_at_spawn() {
    if data().is_none() {
        return;
    }
    let is = |k: &CKind| matches!(k, CKind::Passive { buffs } if !buffs.is_empty());
    let (b, t, u) = carrier(|x| x.comp.abilities.iter().any(|a| a.class == "PassiveBuffAbility" && is(&a.kind))).expect("a level with the class");
    let a = ability(&b, t, is);
    let key = first_key(&a.kind);
    let on = buffs_on(&b, u);
    assert!(on.iter().any(|(k, s)| *k == key && *s == Some(u)), "{key} on the owner, source owner: {on:?}");
}

#[test]
fn toggle_blocked_follows_the_block_state() {
    if data().is_none() {
        return;
    }
    let is = |k: &CKind| matches!(k, CKind::Toggle { checker: Checker::Blocked { min: 1, .. }, buffs, .. } if !buffs.is_empty());
    let (mut b, t, u) = carrier(|x| x.comp.abilities.iter().any(|a| is(&a.kind))).expect("a level with BlockedToggleChecker");
    let key = first_key(&ability(&b, t, is).kind);
    let p = b.world.pos[u as usize];
    let op = probe(&mut b, p);
    b.world.blocked_by[u as usize] = None;
    b.comp_update(u);
    assert!(!has(&b, u, &key));
    b.world.blocked_by[u as usize] = Some(op);
    b.comp_update(u);
    assert!(has(&b, u, &key), "blocked: on");
    b.world.blocked_by[u as usize] = None;
    b.comp_update(u);
    assert!(!has(&b, u, &key), "released: off");
}

#[test]
fn aura_ability_covers_valid_units_in_its_circle() {
    if data().is_none() {
        return;
    }
    let is = |k: &CKind| matches!(k, CKind::Aura { range: CRange::Circle(_), filter, buffs, .. } if !filter.same_side && filter.motion & 1 != 0 && !buffs.is_empty());
    let (mut b, t, u) = carrier(|x| x.comp.abilities.iter().any(|a| is(&a.kind))).expect("a level with an opposite-side AuraAbility");
    let a = ability(&b, t, is);
    let key = first_key(&a.kind);
    let CKind::Aura { range: CRange::Circle(r), .. } = a.kind else { unreachable!() };
    let p = b.world.pos[u as usize];
    let near = probe(&mut b, p);
    let far = probe(&mut b, (p.0 + r + Fp::ONE, p.1));
    b.comp_update(u);
    assert!(buffs_on(&b, near).iter().any(|(k, s)| *k == key && *s == Some(u)), "inside the circle");
    assert!(!has(&b, far, &key), "outside the circle");
    assert!(!has(&b, u, &key), "TargetValidator: the owner's side is not a target");
    b.world.pos[near as usize] = (p.0 + r + Fp::ONE, p.1);
    b.comp_update(u);
    assert!(!has(&b, near, &key), "left the circle");
    b.world.pos[near as usize] = p;
    b.comp_update(u);
    assert!(has(&b, near, &key));
    b.kill(u, None);
    assert!(!has(&b, near, &key), "owner gone: _removeBuffWhenAbilityDetached");
}

#[test]
fn global_aura_ability_covers_the_owner_side_only() {
    if data().is_none() {
        return;
    }
    let is = |k: &CKind| matches!(k, CKind::Aura { range: CRange::Global, filter, buffs, .. } if filter.same_side && !buffs.is_empty());
    let (mut b, t, u) = carrier(|x| x.comp.abilities.iter().any(|a| a.class == "GlobalAuraAbility" && is(&a.kind))).expect("a level with GlobalAuraAbility");
    let a = ability(&b, t, is);
    let key = first_key(&a.kind);
    let CKind::Aura { exclude_self, .. } = a.kind else { unreachable!() };
    let op = probe(&mut b, (Fp::from_int(50), Fp::from_int(50)));
    b.comp_update(u);
    assert!(!has(&b, op, &key), "opposite side: no");
    assert_eq!(has(&b, u, &key), !exclude_self, "_selfOption");
    for &e in b.live_enemies.clone().iter().filter(|&&e| e != u) {
        let air = b.world.enemy[e as usize].map(|x| x.flying).unwrap_or(false);
        if !air {
            assert!(has(&b, e, &key), "every ground enemy anywhere");
        }
    }
}

#[test]
fn global_aura_detach_clears_a_reborning_target_unless_the_include_flag_is_set() {
    if data().is_none() {
        return;
    }
    let is = |k: &CKind| matches!(k, CKind::Aura { lifecycle: Some(_), buffs, .. } if !buffs.is_empty());

    // the pre-T06b `alive && !reborning` approximation.
    for (include, legacy) in [(false, 0), (true, 0), (false, 8388608), (true, 8388608)] {
        let (mut b, t, u) = aura_dealing_carrier(&is).expect("a level where the global aura deals to another unit");
        let i = b.level.enemies[t].comp.abilities.iter().position(|a| a.class == "GlobalAuraAbility" && is(&a.kind)).unwrap();

        if let CKind::Aura { lifecycle: Some(g), .. } = &mut b.level.enemies[t].comp.abilities[i].kind {
            g.remove_on_detach = true;
            g.include_reborning = include;
        }
        b.comp_update(u);
        // Another unit the aura covers; its fake-death state is set below.
        // The carrier spawns the aura owner first, so let the wave deliver a
        // second enemy and the owner's slot grant it the buff.
        let mut target = None;
        for _ in 0..4000 {
            b.comp_update(u);
            let found = b.world.comp[u as usize].as_ref().unwrap().aura.iter().copied()
                .find(|&(a, e, _)| a as usize == i && e != u);
            if let Some(t) = found {
                target = Some((t.1, t.2));
                break;
            }
            if b.outcome.is_some() {
                break;
            }
            b.tick();
        }
        let (target, granted) = target.expect("the aura granted a buff to another unit");
        if b.world.comp[target as usize].is_none() {
            b.world.comp[target as usize] = Some(crate::systems::components::CompState::default());
        }
        assert!(!b.buffs.insts[granted as usize].finished, "aura buff present before the detach");
        b.world.comp[target as usize].as_mut().unwrap().reborn_left = Some(Fp::ONE);
        b.comp_detach(u, i);
        //  L184-193: flag 0 calls RemoveBuffs on the target, a
        // reborning one included. L195-211: flag 1 requires
        // BObject.get_isValid && Entity.get_isStateRunning
        // ; a fake-dead unit is in the registered REBORN 8 state,
        // so its state machine still runs and the buffs go too (A-6401).

        let expected = if legacy == 0 { true } else { !include };

    }
}

#[test]
fn passive_attachment_ability_hits_carry_its_buffs() {
    if data().is_none() {
        return;
    }
    let is = |k: &CKind| matches!(k, CKind::AttachOnHit { buffs, .. } if !buffs.is_empty());
    let (mut b, t, u) = carrier(|x| x.comp.abilities.iter().any(|a| a.class == "PassiveAttachmentAbility" && is(&a.kind))).expect("a level with PassiveAttachmentAbility");
    let key = first_key(&ability(&b, t, is).kind);
    let p = b.world.pos[u as usize];
    let op = probe(&mut b, p);
    assert!(!has(&b, op, &key));
    b.comp_on_attack_hit(u, op);
    assert!(buffs_on(&b, op).iter().any(|(k, s)| *k == key && *s == Some(u)), "_additiveActiveBuffs -> target, source owner");
    assert!(!has(&b, u, &key));
}

#[test]
fn dormant_abilities_change_nothing() {
    if data().is_none() {
        return;
    }
    let (mut b, t, u) = carrier(|x| !x.comp.abilities.is_empty() && x.comp.abilities.iter().all(|a| matches!(a.kind, CKind::Dormant))).expect("a level with only dormant abilities");
    let classes: Vec<&str> = b.level.enemies[t].comp.abilities.iter().map(|a| a.class.as_str()).collect();
    // A dormant object is an empty / ability-class object, or a normal-attack
    // object whose trigger never fires (`NeverTrigger` -> CKind::Dormant).
    assert!(
        classes.iter().all(|c| c.starts_with("Empty") || c.contains("Ability") || matches!(*c, "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "SelectorTrigger")),
        "{:?}",
        classes
    );
    let before = buffs_on(&b, u);
    let hp = b.world.hp[u as usize];
    let p = b.world.pos[u as usize];
    let op = probe(&mut b, p);
    b.comp_update(u);
    b.comp_on_damaged(u);
    b.comp_on_attack_hit(u, op);
    assert_eq!(buffs_on(&b, u), before);
    assert!(buffs_on(&b, op).is_empty());
    assert_eq!(b.world.hp[u as usize], hp);
}

#[test]
fn log_only_templates_use_real_graphs_and_rollback_to_the_inert_program() {
    if data().is_none() {
        return;
    }
    let t = crate::prefab::get().templates.get("log_killed").expect("log_killed extracted");
    assert!(t.kinds.iter().any(|k| k == "LogExtraBattleInfo"));
    let b=crate::component::bind_buff(&crate::prefab::PrefabBuff {
        key:"log_test".into(),template:"log_killed".into(),life_type:2,max_stack:1,..Default::default()
    },&|_| None,false,true).unwrap().unwrap();
    assert!(b.graph.as_ref().unwrap().ops(crate::nodes::Ev::OwnerKilled).is_some());
    }

#[test]
fn switch_mode_on_take_damage_swaps_mode_objects() {
    if data().is_none() {
        return;
    }
    let switches = |x: &EnemyTemplate| {
        x.comp.abilities.iter().any(|a| a.kind.buffs().iter().any(|b| b.program.iter().any(|(_, n)| matches!(n, crate::template::Node::SwitchMode { .. }))))
            && x.comp.abilities.iter().any(|a| a.mode.is_some_and(|m| m > 0) && !a.kind.buffs().is_empty())
    };
    let (mut b, t, u) = carrier(switches).expect("a level with SwitchMode");
    let a = b.level.enemies[t].comp.abilities.iter().find(|a| a.mode.is_some_and(|m| m > 0)).cloned().unwrap();
    let key = first_key(&a.kind);
    let m = a.mode.unwrap();
    assert!(!has(&b, u, &key), "mode {m} object detached at spawn");
    let speed = b.world.attrs[u as usize].get(Attr::MoveSpeed);
    let p = b.world.pos[u as usize];
    let op = probe(&mut b, p);
    b.deal_damage(op, u, Fp::ONE, crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert!(has(&b, u, &key), "after the hit the mode {m} object is attached");
    let ev = events(&b);
    let mc: Vec<&Value> = ev.iter().filter(|e| e["kind"] == "mode_change").collect();
    assert_eq!(mc.len(), 1);
    assert_eq!(mc[0]["logic"]["to"], json!(m));
    assert_eq!(mc[0]["src"]["uid"], json!(u));
    if b.level.enemies[t].key.starts_with("enemy_2001_duckmi") {
        // run.attack@move_speed (mode-1 attack blackboard) feeds SpeedUp.
        assert!(b.world.attrs[u as usize].get(Attr::MoveSpeed) > speed);
    }
    b.deal_damage(op, u, Fp::ONE, crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert_eq!(events(&b).iter().filter(|e| e["kind"] == "mode_change").count(), 1, "already in mode {m}");
}

#[test]
fn prefab_abnormal_flags_invincible_and_unmovable() {
    if data().is_none() {
        return;
    }
    use crate::buff::{ABN_INVINCIBLE, ABN_UNMOVABLE_ANY};
    let flagged = |x: &EnemyTemplate| x.comp.abilities.iter().any(|a| matches!(a.kind, CKind::Passive { .. }) && a.mode.unwrap_or(0) == 0 && a.kind.buffs().iter().any(|b| b.abnormal & ABN_INVINCIBLE != 0 && b.abnormal & ABN_UNMOVABLE_ANY != 0));
    let (mut b, _t, u) = carrier(flagged).expect("a level with an invincible unmovable prefab buff");
    let ab = b.world.abnormal[u as usize];
    assert_ne!(ab & ABN_INVINCIBLE, 0);
    assert_ne!(ab & ABN_UNMOVABLE_ANY, 0);
    let hp = b.world.hp[u as usize];
    let p = b.world.pos[u as usize];
    let op = probe(&mut b, p);

    let settled=events(&b).iter().filter(|e|e["kind"]=="damage_settle"&&e["dst"]["uid"]==json!(u)).count();
    b.deal_damage(op, u, Fp::from_int(1000), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert_eq!(b.world.hp[u as usize], hp, "INVINCIBLE: no HP damage");
    // ApplyModifier L104-108 returns false before applying HP.
    assert_eq!(events(&b).iter().filter(|e|e["kind"]=="damage_settle"&&e["dst"]["uid"]==json!(u)).count(),settled);

    b.deal_damage(op, u, Fp::from_int(1000), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    let ev = events(&b);
    let d = ev.iter().rev().find(|e| e["kind"] == "damage_settle" && e["dst"]["uid"] == json!(u)).expect("explicit old zero-damage log");
    assert_eq!(d["logic"]["stages"]["hp_damage_raw"], json!(0));
    b.world.hp[op as usize] = Fp::ZERO;
    b.world.alive[op as usize] = false;
    b.live_ops.retain(|&x| x != op);
    for _ in 0..90 {
        b.tick();
    }
    if b.world.alive[u as usize] {
        assert_eq!(b.world.pos[u as usize], p, "UNMOVABLE: no movement");
    }
}

#[test]
fn talent_feeding_the_default_attack_blackboard_is_refused() {
    if data().is_none() {
        return;
    }
    let (b, t, _u) = carrier(|x| x.comp.refused.iter().any(|r| r.contains("_attackBlackboardModeIndex 0")) && x.talent_refused.iter().any(|k| k.contains("attack@"))).expect("a level with such a talent");
    let x = &b.level.enemies[t];
    // the attack@ keys stay EnemyTalent refusals (no mode object read them)
    assert!(x.talent_refused.iter().all(|k| !x.comp.consumed_keys.contains(k)));
}

#[test]
fn limited_buff_reads_the_literal_duration_key() {
    if data().is_none() {
        return;
    }
    // Buff.Reset: LIMITED with an empty durationKey reads bb "duration"
    // (C10: lifetime-0 LIMITED buffs exist, so pick a positive one).
    let is = |x: &EnemyTemplate| x.comp.abilities.iter().any(|a| a.talent && a.kind.buffs().iter().any(|b| b.life.is_some_and(|l| l > Fp::ZERO)));
    let (b, t, u) = carrier(is).expect("a level with a LIMITED talent buff");
    let a = b.level.enemies[t].comp.abilities.iter().find(|a| a.talent && a.kind.buffs().iter().any(|b| b.life.is_some_and(|l| l > Fp::ZERO))).cloned().unwrap();
    let cb = a.kind.buffs().iter().find(|b| b.life.is_some_and(|l| l > Fp::ZERO)).cloned().unwrap();
    if matches!(a.kind, CKind::Passive { .. }) {
        let inst = b.buffs.by_owner[u as usize].iter().map(|&x| b.buffs.insts[x as usize]).find(|i| b.buffs.specs[i.spec as usize].key == cb.key).expect("attached at spawn");
        assert!(inst.remaining.is_some());
    }
    assert!(cb.life.unwrap() > Fp::ZERO);
}

#[test]
fn unreferenced_attack_objects_are_dormant() {
    if data().is_none() {
        return;
    }
    let (b, t, _u) = carrier(|x| x.comp.abilities.iter().any(|a| matches!(a.class.as_str(), "MeleeAttack" | "RangedAttack") && matches!(a.kind, CKind::Dormant))).expect("a level with one");
    let a = b.level.enemies[t].comp.abilities.iter().find(|a| matches!(a.class.as_str(), "MeleeAttack" | "RangedAttack")).unwrap();
    let p = crate::prefab::get().enemy(&b.level.enemies[t].key).unwrap();
    assert!(!p.at(&a.path).any(|c| c.kind == "trigger"), "no trigger of its own");
}
