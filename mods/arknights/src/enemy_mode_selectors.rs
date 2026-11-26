//! [STUB RangeSelector/AdvancedSelector] Preserve authored targeting across
//! mode changes: side, motion, category, target limits and subclass conditions.
//! This projection includes every enemy selector in the offline bindings;
//! missing source fields still fail the ordinary mode compiler.
use crate::prefab::Comp;
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

pub(crate) fn enrich(c: &mut Comp) {
    static FIELDS: OnceLock<BTreeMap<String, BTreeMap<String, Value>>> = OnceLock::new();
    let fields = FIELDS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_mode_selectors.json"))
            .expect("enemy selector fields")
    });
    if let Some(raw) = fields.get(&format!("{}#{}", c.path, c.class)) {
        for (key, value) in raw {
            c.opts.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
}

#[derive(Clone, Debug)]
pub struct AttackTargets {
    pub(crate) targets: crate::replacement::TargetSpec,
    pub(crate) include_first: bool,
    /// DuoRangedAttack.DoCastOnTargets (f47410): with
    /// `_lastTargetDuoAttack` and exactly one target cast, that cached target
    /// is cast on once more (a second projectile/packet).
    pub(crate) duo_repeat_last: bool,
}

impl AttackTargets {
    pub fn selector(&self)->Option<&crate::selector_runtime::SelectorSpec>{self.targets.selector.as_deref()}
}

/// [STUB AbilityStandard.UpdateTargets] The trigger only decides whether to
/// attack. The actual attack's selector owns its multi-target list (e.g. the
/// handbook's "对两个目标造成远程法术伤害"). Share the ordinary target adapter.
pub(crate) fn attack_targets(
    p: &crate::prefab::EnemyPrefab,
    path: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Option<AttackTargets>, String> {
    let Some(raw) = p.at(path).find(|c| {
        matches!(
            c.class.as_str(),
            "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "DuoRangedAttack"
        )
    }) else {
        return Ok(None);
    };
    let mut c = raw.clone();
    enrich(&mut c);
    match c.opts.get("_selector") {
        Some(Value::Null) => return Ok(None),
        Some(_) => {}
        None => return Err(format!("attack targeting {path} missing _selector source")),
    }
    let number = |key: &str| {
        c.opts
            .get(key)
            .and_then(Value::as_i64)
            .ok_or_else(|| format!("attack targeting {path} missing {key}"))
    };
    let source = number("_selectTargetSource")?;
    if !matches!(source, 1 | 2) {
        return Err(format!(
            "attack targeting source {source} requires its Host"
        ));
    }
    // [STUB BlockedSelector] The ordinary combat wrapper already supplies
    // its actual blocker as the primary target. This selector does not
    // perform a second area search or widen that single-target pool.
    if c.opts.get("_selector").and_then(|v|v["$ref"].as_str()).is_some_and(|r|r.ends_with("#BlockedSelector")) {
        return Ok(None);
    }
    let duo_repeat_last = if c.class == "DuoRangedAttack" { duo_repeat_last(&c)? } else { false };
    let selector = crate::selector_runtime::compile_selector(p, &c, bb)?;
    Ok(Some(AttackTargets {
        targets: crate::replacement::TargetSpec {
            source,
            selector: Some(std::sync::Arc::new(selector)),
            always_include: number("_alwaysIncludeTarget")? != 0,
            allow_no_target: number("_allowNoTarget")? != 0,
        },
        include_first: c.opt_i64("_alwaysPutIncludeTargetFirst") != 0,
        duo_repeat_last,
    }))
}

/// The DuoRangedAttack-only serialized fields (scripts/gen_enemy_duo_ranged.py).
/// DuoRangedAttack extends RangedAttack; its own overrides are
/// DoCastOnTargets (f47410), OnCastOnTarget (f477d0)
/// and CreateProjectile (f47180).
pub(crate) fn duo_repeat_last(c: &Comp) -> Result<bool, String> {
    static ROWS: OnceLock<BTreeMap<String, BTreeMap<String, Value>>> = OnceLock::new();
    let rows = ROWS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_duo_ranged_attacks.json"))
            .expect("duo ranged fields")
    });
    let path = format!("{}#DuoRangedAttack", c.path);
    let row = rows.get(&path).ok_or_else(|| format!("DuoRangedAttack {path} fields missing"))?;
    let int = |k: &str| row.get(k).and_then(Value::as_i64).ok_or_else(|| format!("DuoRangedAttack {path} missing {k}"));
    // f47410: `_multiProjectilePerTarget > 0` emits further projectiles per
    // target from `_multiProjectileMountPointTypes`; that branch has no Host.
    if int("_multiProjectilePerTarget")? != 0 {
        return Err("DuoRangedAttack _multiProjectilePerTarget Host not restored".into());
    }
    // f47180: an odd m_targetCount creates `_duoProjectileKey` instead of
    // `_projectileKey`. Admit only the profile whose two keys are the same
    // projectile; mount points are presentation (not modelled).
    if row.get("_duoProjectileKey") != row.get("_projectileKey") {
        return Err("DuoRangedAttack distinct _duoProjectileKey Host not restored".into());
    }
    match int("_lastTargetDuoAttack")? {
        0 => Ok(false),
        1 => Ok(true),
        v => Err(format!("DuoRangedAttack _lastTargetDuoAttack {v}")),
    }
}

/// [STUB PhysicsRange] The existing collider table also contains circles.
/// Its box-only adapter cannot expose these; retain the authored centred
/// circle radius instead of substituting the database attack range.
pub(crate) fn circle_radius(path: &str) -> Option<crate::fp::Fp> {
    static RADII: OnceLock<BTreeMap<String, f64>> = OnceLock::new();
    RADII
        .get_or_init(|| {
            let table: Value =
                serde_json::from_str(crate::rule_data_str!("prefab_range_colliders.json"))
                    .expect("range colliders");
            let mut out = BTreeMap::new();
            for entity in table["entities"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(_, v)| v)
            {
                for (path, rows) in entity["colliders"].as_object().into_iter().flatten() {
                    let Some(rows) = rows.as_array().filter(|v| v.len() == 1) else {
                        continue;
                    };
                    let c = &rows[0];
                    if c["class"] != "CircleCollider2D"
                        || c["enabled"] != true
                        || c["offset"] != serde_json::json!([0., 0.])
                    {
                        continue;
                    }
                    let Some(a) = c["body_affine"].as_array().filter(|v| v.len() == 6) else {
                        continue;
                    };
                    if a[4].as_f64() != Some(0.)
                        || a[5].as_f64() != Some(0.)
                        || c["skew"].as_f64() != Some(0.)
                    {
                        continue;
                    }
                    if let Some(radius) = c["radius"]
                        .as_f64()
                        .zip(c["uniform_scale"].as_f64())
                        .map(|(r, s)| r * s)
                        .filter(|v| v.is_finite() && *v > 0.)
                    {
                        out.insert(path.clone(), radius);
                    }
                }
            }
            out
        })
        .get(path)
        .copied()
        .map(crate::fp::Fp::from_data)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        battle::Battle,
        event::{NullSink, Side},
        fp::Fp,
    };

    fn field(key: &str) -> (Battle<NullSink>, u32) {
        let members: Value = serde_json::from_str(include_str!(
            "../../ak_game/fixtures/text_enemy_mode_selectors_members.json"
        ))
        .unwrap();
        let row = members["component_objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["enemy"] == key)
            .unwrap();
        let level = row["level"].as_str().unwrap();
        let topic = format!(
            "rogue_{}",
            level.split("/RO").nth(1).unwrap().chars().next().unwrap()
        );
        let snap = crate::c10e_tests::snap(&topic, "mode_selector_text", &serde_json::json!(level));
        let mut b =
            Battle::new(crate::c10e_tests::data().unwrap(), &snap, NullSink, false).unwrap();
        let ti = b.level.enemies.iter().position(|t| t.key == key).unwrap();
        let (wi, fi, ai, route) = b
            .level
            .waves
            .iter()
            .enumerate()
            .find_map(|(wi, w)| {
                w.fragments.iter().enumerate().find_map(|(fi, f)| {
                    f.actions
                        .iter()
                        .enumerate()
                        .find(|(_, a)| a.enemy == Some(ti))
                        .map(|(ai, a)| (wi, fi, ai, a.route))
                })
            })
            .unwrap();
        b.spawn_enemy(ti, route, Fp::ZERO, Fp::ZERO, (wi, fi, ai));
        let e = *b.live_enemies.last().unwrap();
        b.world.mover[e as usize] = None;
        b.world.esm[e as usize] = crate::enemy_sm::EnemySm::default();
        b.world.esm[e as usize].state = crate::enemy_sm::MOVE;
        (b, e)
    }
    fn buffs(b: &mut Battle<NullSink>, e: u32, n: usize) {
        for _ in 0..n {
            b.frame += 1;
            b.play_time += b.dt;
            b.tick_buffs(e);
        }
    }
    fn held(b: &Battle<NullSink>, e: u32, key: &str) -> bool {
        b.buffs.contains_enabled(e, key, None)
    }
    fn target(b: &mut Battle<NullSink>, e: u32, side: Side, offset: f64) -> u32 {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        let p = b.world.pos[e as usize];
        let u = b.world.spawn(
            side,
            1,
            (p.0 + Fp::from_data(offset), p.1),
            AttrSet::new(raw),
        );
        b.buffs.ensure_owner(u);
        b.world.unit_meta[u as usize].created_time = Fp::from_int(u as i64);
        u
    }

    #[test]
    // TEXT enemy_2044_smwiz SpeedUp.duration/move_speed "一定时间不攻击后移动速度大幅提升，攻击时重置"
    fn speedup_waits_five_seconds_resets_on_real_attack_and_cleans_on_exit() {
        let (mut b, e) = field("enemy_2044_smwiz");
        let base = b.world.attrs[e as usize].get(Attr::MoveSpeed);
        assert!(held(&b, e, "enemy_smwiz_speed_up[trigger]"));
        buffs(&mut b, e, 149);
        assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
        buffs(&mut b, e, 3);
        assert_eq!(
            b.world.comp[e as usize].as_ref().unwrap().mode,
            1,
            "{:?}",
            b.refused
        );
        assert!(
            (b.world.attrs[e as usize].get(Attr::MoveSpeed).to_f64() - base.to_f64() * 5.).abs()
                < 0.001
        );
        let ally = target(&mut b, e, Side::Ally, 0.6);
        let friend = target(&mut b, e, Side::Enemy, 0.3);
        let hp = b.world.hp[ally as usize];
        assert_eq!(b.enemy_range_target(e).0, Some(ally));
        for _ in 0..150 {
            b.frame += 1;
            b.play_time += b.dt;
            b.enemy_fsm_update(e);
            b.phase_native_coroutines();
            b.projectiles_tick();
            b.tick_buffs(e);
        }
        assert!(
            b.world.hp[ally as usize] < hp,
            "switched normal attack must deal damage: {:?}",
            b.refused
        );
        assert_eq!(b.world.hp[friend as usize], Fp::from_int(100000));
        assert_eq!(b.world.attrs[e as usize].get(Attr::MoveSpeed), base);
        b.finish_unit(e, None, "text_exit");
        b.tick_buffs(e);
        assert!(!held(&b, e, "enemy_smwiz_speed_up"));
        assert!(!held(&b, e, "enemy_smwiz_speed_up[trigger]"));
    }

    #[test]
    // TEXT enemy_1074_dbskar revive.hp_ratio "初始处于待命状态，不进行攻击；受伤后进入临战状态"
    fn slumber_releases_on_real_hp_loss_and_unloads_its_flags() {
        let (mut b, e) = field("enemy_1074_dbskar");
        let a = target(&mut b, e, Side::Ally, 0.3);
        let c = target(&mut b, e, Side::Ally, 0.6);
        for target in [a, c] {
            for (attr, value) in [(Attr::Def, 10000), (Attr::MagicResistance, 25)] {
                b.world.attrs[target as usize].raw[attr.idx()] = Fp::from_int(value);
                b.world.attrs[target as usize].fin[attr.idx()] = Fp::from_int(value);
            }
            b.world.stats[target as usize] =
                crate::world::Stats::from_attrs(&b.world.attrs[target as usize]);
        }
        let hp = b.world.hp[a as usize];
        assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
        assert!(held(&b, e, "enemy_slumber"));
        buffs(&mut b, e, 12);
        assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
        for _ in 0..30 {
            b.frame += 1;
            b.play_time += b.dt;
            b.enemy_fsm_update(e);
            b.phase_native_coroutines();
        }
        assert_eq!(b.world.hp[a as usize], hp);
        b.world.hp[e as usize] -= b.world.stats[e as usize].max_hp.div(Fp::from_int(100));
        buffs(&mut b, e, 12);
        assert_eq!(
            b.world.comp[e as usize].as_ref().unwrap().mode,
            1,
            "{:?}",
            b.refused
        );
        assert!(!held(&b, e, "enemy_slumber"));
        assert!(!held(&b, e, "dbskar_t[sleep]"));
        assert!(
            (b.world.attrs[e as usize].get(Attr::MoveSpeed).to_f64()
                - b.world.attrs[e as usize].raw[Attr::MoveSpeed.idx()].to_f64() * 3.)
                .abs()
                < 0.001
        );
        for _ in 0..180 {
            b.frame += 1;
            b.play_time += b.dt;
            b.enemy_fsm_update(e);
            b.phase_native_coroutines();
            b.projectiles_tick();
            b.tick_buffs(e);
            if b.world.hp[a as usize] < hp && b.world.hp[c as usize] < hp {
                break;
            }
        }
        assert!(
            b.world.hp[a as usize] < hp && b.world.hp[c as usize] < hp,
            "both real attack-selector targets receive magical damage: {:?}",
            b.refused
        );
        assert_eq!(b.world.hp[a as usize], b.world.hp[c as usize]);
        let expected = b.world.stats[e as usize].atk.mul(Fp::from_data(0.75));
        assert!(
            ((hp - b.world.hp[a as usize]) - expected).to_f64().abs() < 0.001,
            "magical damage uses RES 25 and ignores DEF 10000"
        );
    }

    #[test]
    // TEXT enemy_1171_durokt fly.motion "近地悬浮": a real mode detach clears the flight Buff and its native motion override.
    fn flight_mode_detach_restores_ground_motion() {
        let (mut b, e) = field("enemy_1171_durokt");
        assert!(held(&b, e, "enemy_durokt[fly]"));
        assert_eq!(b.changeable_motion_mode(e), 1);
        b.comp_switch_mode(e, 1, "text_land");
        b.tick_buffs(e);
        assert!(!held(&b, e, "enemy_durokt[fly]"));
        assert_eq!(b.changeable_motion_mode(e), 0);
        b.comp_switch_mode(e, 0, "text_takeoff");
        b.tick_buffs(e);
        assert!(held(&b, e, "enemy_durokt[fly]"));
        assert_eq!(b.changeable_motion_mode(e), 1);
    }

    #[test]
    // TEXT SelectorTrigger side/motion/category/max_target "攻击范围内的目标": the ordinary consumer obeys the restored masks, range, target cap and hatred order.
    fn restored_selector_filters_real_targets_before_limit_and_order() {
        let (mut b, e) = field("enemy_2044_smwiz");
        let first = target(&mut b, e, Side::Ally, 0.3);
        let second = target(&mut b, e, Side::Ally, 0.6);
        target(&mut b, e, Side::Enemy, 0.1);
        target(&mut b, e, Side::Ally, 100.);
        let ti = b.world.enemy[e as usize].unwrap().template as usize;
        let s = b.level.enemies[ti]
            .comp
            .attack_tag_selectors
            .get(&0)
            .unwrap()
            .clone();
        assert_eq!(
            (s.side, s.motion, s.category, s.max, s.post),
            (2, 3, 1, 1, 4)
        );
        assert_eq!(
            b.find_selector_targets(e, e, &s, &[]).unwrap(),
            vec![second]
        );
        b.world.unit_meta[second as usize].category = 2;
        assert_eq!(b.find_selector_targets(e, e, &s, &[]).unwrap(), vec![first]);
        b.world.abnormal[first as usize] |= crate::buff::ABN_TARGET_FREE_SET;
        assert!(b.find_selector_targets(e, e, &s, &[]).unwrap().is_empty());
    }

    #[test]
    // TEXT enemy_1427_lrnazg_2 selector.validator "攻击对自身周围及位于源石污染区内和活性源石风暴内的所有我方单位造成物理伤害"
    fn group_validator_unites_marked_targets_and_the_local_pool() {
        let (mut b, e) = field("enemy_1427_lrnazg_2");
        let marked = target(&mut b, e, Side::Ally, 100.);
        let other = target(&mut b, e, Side::Ally, 0.6);
        let ti = b.world.enemy[e as usize].unwrap().template as usize;
        let s = b.level.enemies[ti]
            .comp
            .attack_tag_selectors
            .get(&1)
            .unwrap()
            .clone();
        let spec = b.buffs.register(crate::buff::BuffSpec::simple(
            "buff_originum[tile]",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let id = b.add_buff(spec, marked, Some(e)).unwrap();
        assert_eq!(
            b.find_selector_targets(e, e, &s, &[]).unwrap(),
            vec![marked, other]
        );
        b.remove_buff(id, "text_mark_expired");
        b.tick_buffs(marked);
        assert_eq!(b.find_selector_targets(e, e, &s, &[]).unwrap(), vec![other]);
        b.add_buff(spec, e, Some(e));
        b.comp_switch_mode(e, 1, "text_originium");
        assert_eq!(b.enemy_range_target(e).0, Some(other));
        b.add_buff(spec, marked, Some(e));
        let hp = b.world.hp[marked as usize];
        // 240 frames: the strike lands RoundToInt(pre/dt)+1 ticks after the
        // cast (AsyncUtil.WaitForFixedSeconds(FP), P3 D1).
        for _ in 0..240 {
            b.frame += 1;
            b.play_time += b.dt;
            b.enemy_fsm_update(e);
            b.phase_native_coroutines();
            b.projectiles_tick();
            b.tick_buffs(e);
        }
        assert!(
            b.world.hp[marked as usize] < hp && b.world.hp[other as usize] < hp,
            "the real area attack includes remote marked targets: {:?}",
            b.refused
        );
    }

    #[test]
    // TEXT enemy_1504_cqbw selector.range "远程攻击": the 2.5 mode
    // radius replaces the 2.25 prefab radius and overlaps the target circle.
    fn authored_circle_range_is_used_by_the_normal_mode_consumer() {
        let (mut b, e) = field("enemy_1504_cqbw");
        let inside = target(&mut b, e, Side::Ally, 2.74);
        let outside = target(&mut b, e, Side::Ally, 2.76);
        for u in [inside, outside] {
            b.world.unit_meta[u as usize].id = "char_279_excu".into();
            b.world.unit_meta[u as usize].actual_character = true;
        }
        let ti = b.world.enemy[e as usize].unwrap().template as usize;
        assert_eq!(b.level.enemies[ti].native_ability_range_radius, Some(2.5));
        let s = b.level.enemies[ti]
            .comp
            .attack_tag_selectors
            .get(&0)
            .unwrap();
        assert_eq!(
            s.range,
            crate::component::CRange::Circle(Fp::from_data(2.25))
        );
        assert_eq!(b.enemy_range_target(e).0, Some(inside));
        b.world.alive[inside as usize] = false;
        assert_eq!(b.enemy_range_target(e).0, None);
    }

    #[test]
    // TEXT SelectorTrigger _targetSide "攻击目标": missing serialized operands still refuse; zero is retained only when it is an explicit source value.
    fn selector_serialization_keeps_zero_operands_and_missing_source_refuses() {
        let raw = serde_json::json!({"go_path":"text_missing/Selector","kind":"selector","class":"AdvancedSelector","fields":{"_targetSide":0,"_targetMotion":0,"_targetCategory":0,"_buffs":[],"_buffKey":""}});
        let c = crate::prefab::comp_of(&raw);
        assert_eq!(c.opts["_targetSide"], 0);
        assert_eq!(c.opts["_buffs"], serde_json::json!([]));
        assert_eq!(c.opts["_buffKey"], "");
        let mut selector = c.clone();
        selector.opts.remove("_targetSide");
        let mode = crate::prefab::Comp {
            path: "text_missing/Mode".into(),
            kind: "mode".into(),
            class: "UnitMode".into(),
            opts: std::collections::BTreeMap::from([(
                "_attackTrigger".into(),
                serde_json::json!({"$ref":"text_missing/Selector#SelectorTrigger"}),
            )]),
            ..Default::default()
        };
        let p = crate::prefab::EnemyPrefab {
            comps: vec![mode, selector],
            ..Default::default()
        };
        assert!(
            crate::enemy_aura_runtime::mode_selector(&p, "text_missing/Mode", &|_| None)
                .unwrap_err()
                .contains("missing _targetSide")
        );
    }
}
