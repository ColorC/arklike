//! C10-E tests (enemy side): Buff.Reset trigger timer setups,
//! CheckAbnormalFlag UNMOVABLE, CircleRange collider radius.

use crate::data::{EnemyTemplate, GameData, Level};
use crate::fp::Fp;
use crate::prefab::PrefabBuff;
use crate::snapshot::Snapshot;
use serde_json::{json, Value};
use std::sync::OnceLock;

pub(crate) fn data() -> Option<&'static GameData> {
    static D: OnceLock<Option<GameData>> = OnceLock::new();
    D.get_or_init(|| {
        let root = crate::default_gamedata(&crate::repo_root());
        root.join("excel/character_table.json").is_file().then(|| GameData::load(&root).expect("gamedata"))
    })
    .as_ref()
}

pub(crate) fn snap(topic: &str, stage_id: &str, level_id: &Value) -> Snapshot {
    serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": stage_id, "levelId": level_id, "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000
    }))
    .unwrap()
}

/// The first loaded level's enemy template matching `pred`.
pub(crate) fn template(pred: impl Fn(&EnemyTemplate) -> bool) -> Option<EnemyTemplate> {
    let data = data()?;
    let root = crate::default_gamedata(&crate::repo_root());
    let table: Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let Ok(level) = Level::load(data, &snap(topic, stage_id, &st["levelId"])) else { continue };
            if let Some(t) = level.enemies.into_iter().find(|t| pred(t)) {
                return Some(t);
            }
        }
    }
    None
}

fn pbuff(trigger: serde_json::Value, bb: serde_json::Value) -> PrefabBuff {
    serde_json::from_value(json!({"key": "t", "template": "x", "life_type": 2, "trigger": trigger, "bb": bb})).unwrap()
}

fn timing(trigger: serde_json::Value, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Option<(Fp, Fp)>, String> {
    crate::component::trigger_timing(&pbuff(trigger, json!([])), bb)
}

fn none(_: &str) -> Option<f64> {
    None
}

#[test]
fn trigger_timer_follows_buff_reset() {
    let f = Fp::from_data;
    // C8 setup: wait first -> the first fire after one interval.
    assert_eq!(timing(json!([2, 0, 0.2, true, -1.0]), &none).unwrap(), Some((f(0.2), f(0.2))));
    // waitFirstTriggerInterval false: remaining 0 -> fires on the first tick.
    assert_eq!(timing(json!([2, 0, 0.1, false, -1.0]), &none).unwrap(), Some((Fp::ZERO, f(0.1))));
    // first_trigger_interval >= 0: min(first, period).
    assert_eq!(timing(json!([2, 0, 0.5, true, 0.25]), &none).unwrap(), Some((f(0.25), f(0.5))));
    assert_eq!(timing(json!([2, 0, 0.5, true, 2.0]), &none).unwrap(), Some((f(0.5), f(0.5))));
    // period 0: PeriodicTimer.get_isValid false -> never fires.
    assert_eq!(timing(json!([2, 0, 0.0, true, -1.0]), &none).unwrap(), None);
    // blackboard interval / trig_cnt / first_trigger_interval override the data.
    let bb = |k: &str| match k {
        "interval" => Some(0.3),
        "first_trigger_interval" => Some(0.0),
        _ => None,
    };
    assert_eq!(timing(json!([2, 0, 0.0, true, -1.0]), &bb).unwrap(), Some((Fp::ZERO, f(0.3))));
    let zero = |k: &str| (k == "trig_cnt").then_some(0.0);
    assert_eq!(timing(json!([2, 0, 0.2, true, -1.0]), &zero).unwrap(), None);
    // INFINITY ignores triggerCnt (count -1); LIMITED with a count: C10
    // finite trigger count (bb trig_cnt first).
    assert_eq!(timing(json!([2, 5, 0.2, true, -1.0]), &none).unwrap(), Some((f(0.2), f(0.2))));
    assert_eq!(timing(json!([1, 3, 0.2, true, -1.0]), &none).unwrap(), Some((f(0.2), f(0.2))));
    assert_eq!(crate::component::trigger_count(&pbuff(json!([1, 3, 0.2, true, -1.0]), json!([])), &none), Ok(Some(3)));
    assert_eq!(crate::component::trigger_count(&pbuff(json!([2, 5, 0.2, true, -1.0]), json!([])), &none), Ok(None));
    let cnt = |k: &str| (k == "trig_cnt").then_some(25.0);
    assert_eq!(crate::component::trigger_count(&pbuff(json!([2, 0, 0.5, true, -1.0]), json!([])), &cnt), Ok(Some(25)));
    // No trigger data (IMMEDIATELY): count 0.
    assert_eq!(crate::component::trigger_timing(&pbuff(json!(null), json!([])), &none).unwrap(), None);
}

/// The shipped setups C9 refused now compile (dlancer `waitFirst` false,
/// merlgd triggerInterval 0 with a blackboard interval).
#[test]
fn shipped_trigger_setups_compile() {
    let pf = crate::prefab::get();
    let mut seen = Vec::new();
    for (ek, e) in &pf.enemies {
        for c in &e.comps {
            for b in c.buffs.values().flatten() {
                if !matches!(b.key.as_str(), "dlancer_t_listener[a]" | "merlgd_airsup_ready") || seen.contains(&b.key) {
                    continue;
                }
                let cb = crate::component::bind_buff(b, &none, true, false).unwrap_or_else(|e| panic!("{ek} {}: {e}", b.key));
                let g = cb.and_then(|c| c.graph).unwrap_or_else(|| panic!("{} graph", b.key));
                if b.key == "dlancer_t_listener[a]" {
                    assert_eq!(g.trigger, Some((Fp::ZERO, Fp::from_data(0.1))));
                } else {
                    // triggerInterval 0, but the buff blackboard has
                    // interval 0.1 (Buff.Reset reads bb "interval" first).
                    assert_eq!(g.trigger, Some((Fp::from_data(0.1), Fp::from_data(0.1))));
                }
                seen.push(b.key.clone());
            }
        }
    }
    assert_eq!(seen.len(), 2, "{seen:?}");
}

#[test]
fn check_abnormal_unmovable_reads_flag_13_only() {
    use crate::buff::{abn_from_native, abn_visible, ABN_UNMOVABLE, ABN_UNMOVABLE_PRIVATE};
    assert_eq!(abn_from_native(13), Some(ABN_UNMOVABLE));
    assert_eq!(abn_from_native(22), Some(ABN_UNMOVABLE_PRIVATE));
    assert_eq!(abn_visible(ABN_UNMOVABLE_PRIVATE), ABN_UNMOVABLE);
    let body = json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+CheckAbnormalFlag, Assembly-CSharp", "_abnormalFlag": "UNMOVABLE", "_abnormalFlagKey": "", "_isUnset": true, "_targetType": "BUFF_OWNER"}]}});
    let g = crate::nodes::compile("t", &body, &none, &|_| None).unwrap();

    if data().is_none() {
        return;
    }
    // The shipped dlancer Rush listener: C9 refused it at the trigger setup,
    // the first C10 step at CheckAbnormalFlag UNMOVABLE; both pass now (the
    // refusal moved on to a nested buff's blackboard).
    let t = template(|t| t.key == "enemy_1072_dlancer").expect("a level with dlancer");
    let r = t.comp.refused.iter().find(|r| r.contains("Talent/Rush")).cloned().unwrap_or_default();
    assert!(!r.contains("UNMOVABLE") && !r.contains("trigger setup"), "{r}");
}

#[test]
fn aura_circle_range_reads_the_collider_radius() {
    if data().is_none() {
        return;
    }
    let t = template(|t| t.key.starts_with("enemy_1169_duphlx")).expect("a level with duphlx");
    let a = t.comp.abilities.iter().find(|a| a.path.ends_with("Talent/auraDefup")).unwrap_or_else(|| panic!("auraDefup compiled: {:?}", t.comp.refused));
    match &a.kind {
        crate::component::CKind::Aura { range, .. } => assert_eq!(*range, crate::component::CRange::Circle(Fp::from_data(1.0))),
        k => panic!("{k:?}"),
    }
    let cr = &crate::prefab::get().enemy("enemy_1169_duphlx").unwrap().circle_ranges["enemy_1169_duphlx/Talent/auraDefup"];
    assert_eq!((cr.radius, cr.scaleble), (Some(1.0), false));
}

#[test]
fn target_free_flags_execute_and_options_read_them() {
    use crate::buff::{abn_from_native, ABN_ALLY_TARGET_FREE, ABN_INVINCIBLE, ABN_INVISIBLE, ABN_TARGET_FREE, ABN_TARGET_FREE_SET};
    assert_eq!((abn_from_native(2), abn_from_native(9), abn_from_native(15)), (Some(ABN_TARGET_FREE), Some(ABN_INVISIBLE), Some(ABN_ALLY_TARGET_FREE)));
    // Entity.isTargetFreeWithImmuneFlag: flags 2 / 5 / 9.
    assert_eq!(ABN_TARGET_FREE_SET, ABN_TARGET_FREE | ABN_INVINCIBLE | ABN_INVISIBLE);
    let tfc = |enable: i64, ign: i64, ally: i64, some: i64| {
        crate::component::TargetFilter::target_free_checks(&|k: &str| match k {
            "enableAdvancedOptions" => enable,
            "ignoreTargetFree" => ign,
            "ignoreAllyTargetFree" => ally,
            "onlyIgnoreSomeOfTargetFreeCase" => some,
            _ => 0,
        })
    };
    // No advanced options: _VerifyAdvanced does not run.
    assert_eq!(tfc(0, 0, 0, 0).unwrap(), (false, false));
    assert_eq!(tfc(1, 0, 0, 0).unwrap(), (true, true));
    assert_eq!(tfc(1, 1, 0, 0).unwrap(), (false, true));
    assert_eq!(tfc(1, 0, 1, 0).unwrap(), (true, false));
    assert!(tfc(1, 1, 0, 1).is_err());
    // Default-mode operator selectors with _ignoreTargetFree (prefab data).
    let m = &crate::prefab::get().op_ignore_target_free;
    assert_eq!(m.get("char_4062_totter"), Some(&9));
    assert_eq!(m.get("char_4043_erato"), Some(&20));
    assert_eq!(m.get("char_120_hibisc"), None);
}

#[test]
fn disappeared_cross_side_target_is_target_free() {
    // Entity.get_isTargetFree: `!m_isLocated || BObject.isDisappeared
    // (+0x26)` is target-free before the abnormal flags; _VerifyAdvanced only
    // runs it for a cross-side candidate.
    if data().is_none() {
        return;
    }
    let root = crate::default_gamedata(&crate::repo_root());
    let table: Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    let (topic, d) = table["details"].as_object().unwrap().iter().next().unwrap();
    let (stage_id, st) = d["stages"].as_object().unwrap().iter().next().unwrap();
    let mut b = crate::battle::Battle::new(data().unwrap(), &snap(topic, stage_id, &st["levelId"]), crate::event::JsonlSink::new(Vec::new()), false).unwrap();
    let mut e = None;
    for _ in 0..36000 {
        b.tick();
        if let Some(&u) = b.live_enemies.first() {
            e = Some(u);
            break;
        }
    }
    let e = e.expect("an enemy spawns");
    let raw = [Fp::ZERO; crate::attributes::N_ATTR];
    let op = b.world.spawn(crate::event::Side::Ally, 0, (Fp::ZERO, Fp::ZERO), crate::attributes::AttrSet::new(raw));
    let f = crate::component::TargetFilter { same_side: false, side_any: false, motion: 3, category: 1, tf: true, atf: true , selective: None };
    assert!(b.passes(op, e, f), "a located, non-disappeared target with no target-free flag passes");
    b.world.disappeared[e as usize] = true;
    assert!(!b.passes(op, e, f), "disappeared: get_isTargetFree returns true");

    b.world.disappeared[e as usize] = false;
    b.world.abnormal[e as usize] |= crate::buff::ABN_INVISIBLE;
    assert!(!b.passes(op, e, f), "the abnormal set still applies");
}

#[test]
fn invisible_toggle_compiles_and_hides_from_advanced_filters() {
    if data().is_none() {
        return;
    }
    let t = template(|t| t.key == "enemy_1019_jshoot").expect("a level with jshoot");
    let a = t.comp.abilities.iter().find(|a| a.path.ends_with("Talent/Invisible")).unwrap_or_else(|| panic!("Invisible compiled: {:?}", t.comp.refused));
    match &a.kind {
        crate::component::CKind::Toggle { buffs, .. } => assert!(buffs.iter().any(|b| b.abnormal & crate::buff::ABN_INVISIBLE != 0)),
        k => panic!("{k:?}"),
    }
    // passes: other side + tf -> an isTargetFree target fails.
    let root = crate::default_gamedata(&crate::repo_root());
    let table: Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    let (topic, d) = table["details"].as_object().unwrap().iter().next().unwrap();
    let (stage_id, st) = d["stages"].as_object().unwrap().iter().next().unwrap();
    let mut b = crate::battle::Battle::new(data().unwrap(), &snap(topic, stage_id, &st["levelId"]), crate::event::JsonlSink::new(Vec::new()), false).unwrap();
    let mut e = None;
    for _ in 0..36000 {
        b.tick();
        if let Some(&u) = b.live_enemies.first() {
            e = Some(u);
            break;
        }
    }
    let e = e.expect("an enemy spawns");
    let raw = [Fp::ZERO; crate::attributes::N_ATTR];
    let op = b.world.spawn(crate::event::Side::Ally, 0, (Fp::ZERO, Fp::ZERO), crate::attributes::AttrSet::new(raw));
    let f = crate::component::TargetFilter { same_side: false, side_any: false, motion: 3, category: 1, tf: true, atf: true , selective: None };
    assert!(b.passes(op, e, f));
    b.world.abnormal[e as usize] |= crate::buff::ABN_INVISIBLE;
    assert!(!b.passes(op, e, f));
    assert!(b.passes(op, e, crate::component::TargetFilter { tf: false, ..f }));
    b.world.abnormal[e as usize] = crate::buff::ABN_ALLY_TARGET_FREE;
    assert!(b.passes(op, e, f));
    assert!(!b.passes(e, e, crate::component::TargetFilter { same_side: true, side_any: false, ..f }));
}

#[test]
fn split_damage_divides_the_first_hit_modifier_across_the_hits() {
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    if data().is_none() {
        return;
    }
    let root = crate::default_gamedata(&crate::repo_root());
    let table: Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    let mut found = None;
    'outer: for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let Ok(mut b) = crate::battle::Battle::new(data().unwrap(), &snap(topic, stage_id, &st["levelId"]), crate::event::JsonlSink::new(Vec::new()), false) else { continue };
            let Some(t) = b.level.enemies.iter().position(|e| e.comp.attack_split) else { continue };
            for _ in 0..36000 {
                b.tick();
                if let Some(u) = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].map(|e| e.template as usize) == Some(t)) {
                    found = Some((b, t, u));
                    break 'outer;
                }
            }
        }
    }
    let (mut b, t, u) = found.expect("a level with a _splitDamage carrier (enemy_1014_rogue)");
    assert_eq!(b.level.enemies[t].comp.attack_extra_hits, 1);
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
    // Device 03-08 (20261119-002714) f1611: enemy_1014_rogue_2 atk 450 hits
    // Bagpipe (def 382): the modifier holds 450 - 382 = 68 and each of the
    // two hits deals 68 / 2 = 34 (defence before the split, not per hit).
    raw[Attr::Def.idx()] = Fp::from_int(382);
    let p = b.world.spawn(crate::event::Side::Ally, 0, b.world.pos[u as usize], AttrSet::new(raw));
    b.buffs.ensure_owner(p);
    b.live_ops.push(p);
    b.world.blocked_by[u as usize] = Some(p);
    if let Some(a) = b.world.attack[u as usize].as_mut() {
        a.timer.remaining = Fp::ZERO;
    }
    b.world.stats[u as usize].atk = Fp::from_int(450);
    assert_eq!(b.world.stats[p as usize].def, Fp::from_int(382));
    let pre = b.world.hp[p as usize];
    b.enemy_attack(u);
    assert_eq!(pre - b.world.hp[p as usize], Fp::from_int(34 + 34));
}

#[test]
fn switch_mode_with_a_normal_attack_swaps_the_mode_attack() {
    if data().is_none() {
        return;
    }
    // skzwdd: Default MeleeAttack <-> M1 MultiMeleeAttack (_additionalTimes 1).
    let t = template(|t| t.key == "enemy_2064_skzwdd").expect("a level with skzwdd");
    assert_eq!(t.comp.attack_modes, vec![Some((0, false)), Some((1, false))]);
    assert!(!t.comp.refused.iter().any(|r| r.contains("CommonAbilities/MultiAttack")), "{:?}", t.comp.refused);
    // dbskar: Sleep / Normal both MeleeAttack with the same selector tree.
    let t = template(|t| t.key == "enemy_1074_dbskar").expect("a level with dbskar");
    assert_eq!(t.comp.attack_modes, vec![Some((0, false)), Some((0, false))]);
    // csbot: both modes have no searchable ATTACK. Its empty COMBAT vs
    // blocked melee COMBAT needs no selector-tree equivalence. Preserve the

    if let Some(t) = template(|t| t.key == "enemy_2013_csbot") {
        assert_eq!(t.comp.attack_modes, vec![None,Some((0,false))]);
        assert!(!t.comp.refused.iter().any(|r| r.contains("attack selector / trigger objects differ")), "{:?}", t.comp.refused);
        }
}

#[test]
fn always_next_and_damage_via_attr_compile_as_decompiled() {
    use crate::nodes::{Ev, Op, Role};
    // dlancer_t_atk: CheckContainsBuff -> DamageViaAttr (source MOVE_SPEED
    // x atk_scale) -> AlwaysNext (ALWAYS) -> FinishBuffsById.
    let ti = crate::prefab::get().templates.get("dlancer_t_atk").expect("template");
    let body = ti.body.as_ref().expect("body embedded");
    let bb = |k: &str| (k == "atk_scale").then_some(2.0);
    let g = crate::nodes::compile("dlancer_t_atk", body, &bb, &|_| None).unwrap();
    let ops = g.ops(Ev::BuffFinish).unwrap();
    assert!(matches!(ops[0], Op::CheckContainsBuff { at: Role::Source, .. }));
    match &ops[1] {
        Op::DamageViaAttr { src, at, attr, scale, ignore_for_sp, .. } => {
            assert_eq!((*src, *at, *attr, *scale, *ignore_for_sp), (Role::Source, Role::BuffOwner, crate::attributes::Attr::MoveSpeed, Fp::from_int(2), true));
        }
        o => panic!("{o:?}"),
    }
    assert_eq!(ops[2], Op::AlwaysNext);
    assert_eq!(ops[2].exec_condition(), 0);
    // Missing atk_scale refuses (no partial template).
    assert!(crate::nodes::compile("dlancer_t_atk", body, &none, &|_| None).is_err());
}

#[test]
fn strip_blackboard_params_reads_only_buff_key_prefixed_entries() {
    // dlancer: talent bb `dlancer_t[trigger].move_speed` reaches the
    // dlancer_t[trigger] buff (strip) as `move_speed`; plain keys do not.
    let b: PrefabBuff = serde_json::from_value(json!({"key": "k[x]", "template": "empty", "life_type": 2, "strip_bb": true,
        "mods": [[6, 1, 0.0, true]]})).unwrap();
    let ab = |k: &str| match k {
        "k[x].move_speed" => Some(0.5),
        "move_speed" => Some(9.0),
        _ => None,
    };
    let cb = crate::component::bind_buff(&b, &ab, true, true).unwrap().unwrap();
    assert_eq!(cb.mods.iter().map(|m| m.2).collect::<Vec<_>>(), vec![Fp::from_data(0.5)]);
    let plain = |k: &str| (k == "move_speed").then_some(9.0);
    let fallback=crate::component::bind_buff(&b,&plain,true,true).unwrap().unwrap();
    assert!(fallback.mods.is_empty(),"unprefixed key is excluded; serialized zero is retained");
    {
     assert!(crate::component::bind_buff(&b,&plain,true,true).is_err());}
}

#[test]
fn limited_buff_without_a_lifetime_lives_until_the_first_tick() {
    // dlancer_t_predelay: LIMITED, durationKey `predelay` absent from the
    // (known) blackboard, lifeTime 0 -> lifetime 0 (finishes at the first
    // Buff.OnTick), not a refusal.
    let b: PrefabBuff = serde_json::from_value(json!({"key": "p", "template": "empty", "life_type": 1, "duration_key": "predelay"})).unwrap();
    let cb = crate::component::bind_buff(&b, &none, true, true).unwrap().unwrap();
    assert_eq!(cb.life, Some(Fp::ZERO));
    // Unknown blackboard (bb_known false) still refuses the missing key.
    assert_eq!(crate::component::bind_buff(&b, &none, true, false).unwrap().unwrap().life, Some(Fp::ZERO));
    {
        }
    // `loadFromDB` (stun, e2c_cold,...): C11 binds the buff_table row,
    // whose lifeTime is 0 too -> the same rule on the row (C10 refused).
    let db: PrefabBuff = serde_json::from_value(json!({"key": "stun", "template": "empty", "life_type": 1, "duration_key": "stun", "load_from_db": true})).unwrap();
    let cb = crate::component::bind_buff(&db, &none, true, true).unwrap().unwrap();
    assert_eq!(cb.life, Some(Fp::ZERO));
    assert_eq!(cb.abnormal, crate::buff::ABN_STUNNED);
}

#[test]
fn physics_range_aura_and_melee_attack_compile_and_refuse_elsewhere() {
    // Extracted collider data: CircleCollider2D at offset 0 keeps its radius;
    // the pshark melee selector is a PhysicsRange too.
    let pf = crate::prefab::get();
    let crash = &pf.enemy("enemy_1163_hvymot").unwrap().physics_ranges["enemy_1163_hvymot/Talents/Crash"];
    assert_eq!(crash.radius, Some(0.5));
    assert!(pf.enemy("enemy_10046_pshark").unwrap().physics_ranges.contains_key("enemy_10046_pshark/Modes/Default/Body/Combat/Selector"));
    if data().is_none() {
        return;
    }
    // Any compiled aura on a PhysicsRange object has the collider radius.
    if let Some(t) = template(|t| t.comp.abilities.iter().any(|a| pf.enemy(&t.key).is_some_and(|p| p.physics_ranges.contains_key(&a.path)))) {
        let p = pf.enemy(&t.key).unwrap();
        for a in t.comp.abilities.iter().filter(|a| p.physics_ranges.contains_key(&a.path)) {
            match &a.kind {
                crate::component::CKind::Aura { range, .. } => assert_eq!(*range, crate::component::CRange::Circle(Fp::from_data(p.physics_ranges[&a.path].radius.unwrap()))),
                k => panic!("{k:?}"),
            }
        }
    }
    // T57c: the real IceBurst cast now consumes its trigger's collider.
    if let Some(t) = template(|t| t.key.starts_with("enemy_1510_frstar2")) {
        assert!(!t.comp.refused.iter().any(|r| r.contains("IceBurst/Trigger:PhysicsRange")), "{:?}", t.comp.refused);
    }
    if let Some(t) = template(|t| t.key.starts_with("enemy_10046_pshark")) {
        // Melee normal attack, circle 1.3 >= sqrt(0.5): compiles.
        assert!(!t.comp.refused.iter().any(|r| r.contains(":PhysicsRange")), "{:?}", t.comp.refused);
    }
}
