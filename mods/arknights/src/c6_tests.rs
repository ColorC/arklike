//! C6 tests: the two component classes added this round (driven through the
//! component hook on the first real roguelike level whose plan carries
//! them) and the MoveController invariants on the basic fixture.

use crate::attributes::{Attr, AttrSet, N_ATTR};
use crate::battle::Battle;
use crate::buff::{BuffSpec, SourceKind};
use crate::component::{CKind, Checker};
use crate::data::{EnemyTemplate, GameData};
use crate::event::{JsonlSink, Side};
use crate::fp::Fp;
use crate::snapshot::Snapshot;
use crate::steering::{grid_of, PassMap};
use crate::route::Step;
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

/// First level (sweep order) with a template matching `pred` whose carrier
/// the scheduler spawns: (battle, template, owner uid).
pub(crate) fn carrier(pred: impl Fn(&EnemyTemplate) -> bool) -> Option<(B, usize, Uid)> {
    carrier_with(pred, 0)
}
fn carrier_legacy(pred: impl Fn(&EnemyTemplate) -> bool) -> Option<(B, usize, Uid)> {
    carrier_with(pred, 0)
}
fn carrier_with(pred: impl Fn(&EnemyTemplate) -> bool, _unused_config: u32) -> Option<(B, usize, Uid)> {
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
            for _ in 0..36000 {
                b.tick();
                if let Some(u) = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].map(|e| e.template as usize) == Some(t)) {
                    return Some((b, t, u));
                }
            }
            tried += 1;
            if tried == 12 {
                return None;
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

fn has(b: &B, u: Uid, key: &str) -> bool {
    b.buffs.by_owner.get(u as usize).into_iter().flatten().any(|&x| {
        let i = &b.buffs.insts[x as usize];
        !i.finished && b.buffs.specs[i.spec as usize].key == key
    })
}

fn granted_key(k: &CKind) -> String {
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
fn compound_toggle_is_off_while_blocked_and_back_after_the_delay() {
    if data().is_none() {
        return;
    }
    let is = |k: &CKind| matches!(k, CKind::Toggle { checker: Checker::Compound { .. }, buffs, .. } if !buffs.is_empty());
    let Some((mut b, t, u)) = carrier_legacy(|x| x.comp.abilities.iter().any(|a| is(&a.kind))) else {
        panic!("a level with AdvancedCompoundToggleChecker");
    };
    let a = b.level.enemies[t].comp.abilities.iter().find(|a| is(&a.kind)).cloned().unwrap();
    let key = granted_key(&a.kind);
    let CKind::Toggle { checker: Checker::Compound { delay, .. }, .. } = a.kind else { unreachable!() };
    b.world.blocked_by[u as usize] = None;
    b.comp_update(u);
    assert!(has(&b, u, &key), "_isInitToggled: on");
    let p = b.world.pos[u as usize];
    let op = probe(&mut b, p);
    b.world.blocked_by[u as usize] = Some(op);
    b.comp_update(u);
    assert!(!has(&b, u, &key), "_disableWhenBlocked: off");
    b.world.blocked_by[u as usize] = None;
    b.comp_update(u);
    if delay > Fp::ZERO {
        assert!(!has(&b, u, &key), "released: still off for _restoreDelay");
        b.play_time += delay;
        b.comp_update(u);
    }
    assert!(has(&b, u, &key), "on again after _restoreDelay {delay:?}");
}

#[test]
fn filter_buff_validator_selects_by_the_target_buffs() {
    if data().is_none() {
        return;
    }
    let is = |k: &CKind| matches!(k, CKind::Aura { filter_buffs, filter, buffs, .. } if !filter_buffs.is_empty() && !buffs.is_empty() && filter.motion & 1 != 0);
    let Some((mut b, t, u)) = carrier(|x| x.comp.abilities.iter().any(|a| is(&a.kind))) else {
        panic!("a level with FilterBuffTargetValidator");
    };
    let a = b.level.enemies[t].comp.abilities.iter().find(|a| is(&a.kind)).cloned().unwrap();
    let key = granted_key(&a.kind);
    let CKind::Aura { filter, filter_buffs, filter_exclude, .. } = a.kind.clone() else { unreachable!() };
    let p = b.world.pos[u as usize];
    // A target of the validated side standing on the owner.
    let target = if filter.same_side {
        let raw = b.world.attrs[u as usize].clone();
        let e = b.world.spawn(Side::Enemy, 0, p, raw);
        b.live_enemies.push(e);
        e
    } else {
        probe(&mut b, p)
    };
    b.comp_update(u);
    assert_eq!(has(&b, target, &key), filter_exclude, "no filter buff on the target");
    let spec = b.buffs.register(BuffSpec::simple(filter_buffs[0].clone(), SourceKind::EnemyTalent, None, Vec::new()));
    b.add_buff(spec, target, None).expect("filter buff attached");
    b.comp_update(u);
    assert_eq!(has(&b, target, &key), !filter_exclude, "target carries {}", filter_buffs[0]);
}

/// MoveController invariants on the basic fixture: every steered enemy
/// keeps |velocity| <= moveSpeed and, off the fallback segments, never
/// stands on a grid that is not passable.
#[test]
fn steered_enemies_respect_speed_and_passability() {
    let Some(data) = data() else { return };
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/ro1_n_1_1.basic-squad.snapshot.json");
    let snap = Snapshot::from_json(&std::fs::read_to_string(p).unwrap()).unwrap();
    let mut b: B = Battle::new(data, &snap, JsonlSink::new(Vec::new()), false).unwrap();
    let mut checked = 0u32;
    while b.outcome.is_none() {
        b.tick();
        for &e in &b.live_enemies {
            let Some(st) = b.world.steer[e as usize] else { continue };
            let speed = b.world.attrs[e as usize].get(Attr::MoveSpeed).mul(b.level.options.move_multiplier).to_f64() as f32;
            let v = st.velocity;
            assert!((v.x * v.x + v.y * v.y).sqrt() <= speed * 1.0001 + 1e-6, "uid {e}: |v| over moveSpeed {speed}");
            let mv = b.world.mover[e as usize].unwrap();
            let fallback = matches!(b.plans[mv.plan as usize].as_ref().unwrap().steps.get(mv.step as usize), Some(Step::MoveTo { fallback: true, .. }));
            let map = PassMap { width: b.level.width, height: b.level.height, passable: &b.pass_ground };
            if !fallback {
                assert!(map.passable(grid_of(st.pos)), "uid {e} on an unpassable grid at ({}, {})", st.pos.x, st.pos.y);
            }
            checked += 1;
        }
    }
    assert!(checked > 1000, "steered enemy ticks checked: {checked}");
}

#[test]
fn compound_toggle_with_disable_when_attack_goes_off_on_an_attack() {
    if data().is_none() {
        return;
    }
    // Every `_disableWhenAttack` carrier in the data also grants an
    // invisibility buff (abnormal flag 9, refused), so the flag is set on
    // the first compiled compound toggle instead.
    let is = |k: &CKind| matches!(k, CKind::Toggle { checker: Checker::Compound { .. }, buffs, .. } if !buffs.is_empty());
    let Some((mut b, t, u)) = carrier_legacy(|x| x.comp.abilities.iter().any(|a| is(&a.kind))) else {
        panic!("a level with AdvancedCompoundToggleChecker");
    };
    let i = b.level.enemies[t].comp.abilities.iter().position(|a| is(&a.kind)).unwrap();
    if let CKind::Toggle { checker: Checker::Compound { on_attack, .. }, .. } = &mut b.level.enemies[t].comp.abilities[i].kind {
        *on_attack = true;
    }
    let a = b.level.enemies[t].comp.abilities[i].clone();
    let key = granted_key(&a.kind);
    let CKind::Toggle { checker: Checker::Compound { delay, .. }, .. } = a.kind else { unreachable!() };
    b.world.blocked_by[u as usize] = None;
    b.comp_update(u);
    assert!(has(&b, u, &key), "_isInitToggled: on");
    b.comp_on_attack_start(u);
    assert!(!has(&b, u, &key), "_disableWhenAttack: off at the attack");
    b.play_time += delay;
    b.comp_update(u);
    assert!(has(&b, u, &key), "on again {delay:?} after the attack");
}

/// AutoLoadBoxRange: while a duration skill with a level `rangeId` is
/// active the attack range is that grid, and the phase grid comes back at
/// skill end. (No covered skill's top level has a `rangeId`, so the grid
/// is set on 克洛丝's attribute skill here.)
#[test]
fn skill_range_id_replaces_the_range_while_the_skill_is_active() {
    let Some(data) = data() else { return };
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/ro1_n_1_1.basic-squad.snapshot.json");
    let snap = Snapshot::from_json(&std::fs::read_to_string(p).unwrap()).unwrap();
    let mut b: B = Battle::new(data, &snap, JsonlSink::new(Vec::new()), false).unwrap();
    let t = b.ops.iter().position(|o| o.char_id == "char_124_kroos").unwrap();
    assert!(b.ops[t].skill.as_ref().is_some_and(|s| s.family.supported() && s.range_id.is_none()));
    b.ops[t].skill_range = Some(vec![(0, 0), (0, 1)]);
    let u = loop {
        b.tick();
        if let Some(&u) = b.live_ops.iter().find(|&&u| b.world.op[u as usize].as_ref().is_some_and(|o| o.template as usize == t)) {
            break u;
        }
    };
    let bits = |b: &B| b.world.op[u as usize].as_ref().unwrap().range_bits.iter().map(|w| w.count_ones()).sum::<u32>();
    let phase = bits(&b);
    assert!(phase > 2);
    assert!(b.cast_skill(u, "auto"));
    assert_eq!(bits(&b), 2, "skill rangeId grid while active");
    let active = b.world.op[u as usize].as_ref().unwrap().skill.unwrap().active.unwrap();
    b.remove_buff(active, "time_up");
    b.tick_buffs(u); // native RemoveBuff marks; container cleanup dispatches OnFinish.
    assert_eq!(bits(&b), phase, "phase grid after the skill");
}

/// The C2 skill families run only on the prefab shape they stand for.
#[test]
fn skill_families_follow_the_prefab_component_classes() {
    let Some(data) = data() else { return };
    let fam = |id: &str| crate::skill::compile(&data.skill_table, id, 1).unwrap().family;
    assert_eq!(fam("skcom_atk_up[1]").label(), "prefab", "CastSkill + ActiveBuffAbility (skcom_atk_up), C12-O through the interpreter");
    assert!(fam("skchr_kroos_1").supported(), "ReplacementSkill + MultiRangedAttack");
    assert!(fam("skchr_stward_1").supported(), "ReplacementSkill + RangedAttack");
    assert_eq!(fam("skchr_shining_3").label(), "prefab_classes_other", "AttachOrDetachSkill + AuraAbility: not a self buff");
    assert_eq!(fam("skchr_acast_1").label(), "prefab_classes_other", "GlobalAuraAbility");
    let aliased = crate::skill::compile(&data.skill_table, "skcom_magic_rage[1]", 1).unwrap();
    assert_eq!(aliased.prefab_id.as_deref(), Some("skcom_attack_speed_up"));
    assert_eq!(aliased.family.label(), "prefab", "selected level.prefabId resolves the real CastSkill resource");
}
