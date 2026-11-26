//! [STUB AbilitySequenceGroup/AbilityRandomGroup] Literal ordered attacks,
//! Buff-gated repetition and battle-RNG potion selection from authored fields.
use crate::{
    fp::Fp,
    prefab::{Comp, EnemyPrefab},
};

pub(crate) fn bind_sleep(
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
    enemy: bool,
    known: bool,
) -> Result<Option<crate::component::CBuff>, String> {
    // [STUB AbnormalCombo.SLEEPING] Same ordinary status bits as the shared
    // sleep Host; preserve native combo identity for immunity predicates.
    let mut base = b.clone();
    base.abnormal_other = 0;
    base.abnormal_combos = serde_json::json!([]);
    base.abnormal_antis = serde_json::json!([]);
    let mut result = crate::enemy_passive_blackboard::bind_buff(&base, bb, enemy, known)?;
    if let Some(bound) = &mut result {
        bound.abnormal |= crate::buff::ABN_SLEEP
            | crate::buff::ABN_STUNNED
            | crate::buff::ABN_UNMOVABLE
            | crate::buff::ABN_BLOCK_FREE
            | crate::buff::ABN_INVINCIBLE
            | crate::buff::ABN_TARGET_FREE;
        bound.native_abnormal_combos = Ok(1);
    }
    Ok(result)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Summon {
    pub spec: std::sync::Arc<crate::nodes::RuntimeSummonSpec>,
    pub count: u32,
    pub managed: bool,
}
pub(crate) fn summon_node(
    a: &serde_json::Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<crate::nodes::Op, String> {
    // [STUB SummonEnemiesOnTargetTile] Count/key are the Buff's stripped
    // blackboard. Every note follows the existing ordinary summon path.
    if a["_delayTime"].as_f64() != Some(0.)
        || a["_addBuffToEnemy"] == true
        || a["_useProjectileTraceTargetMapPos"] == true
    {
        return Err("target-tile summon delayed/buffed/trace-position branch unsupported".into());
    }
    let count = bb("cnt")
        .or_else(|| a["_summonCount"].as_f64())
        .ok_or("target-tile summon count missing")?;
    if !count.is_finite() || count < 0. || count.fract() != 0. || count > u32::MAX as f64 {
        return Err("target-tile summon count invalid".into());
    }
    let raw = serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+SummonEnemyWithRuntimeRoute","_source":a["_source"],"_target":"BUFF_OWNER","_enemyKey":a["_enemyKey"],"_motionMode":"WALK","_unharmful":a["_unharmful"],"_waitTime":0.,"_spawnOffset":a["_randomOffsetBound"]["_serializedValue"],"_selectTileInSnapshot":a["_selectTileInSnapshot"],"_noEndPosition":false,"_buffs":[],"_addBuffsSource":"SOURCE"});
    let crate::nodes::Op::RuntimeSummon(spec) =
        crate::nodes::compile_runtime_summon(&raw, bb, strings)?
    else {
        unreachable!()
    };
    Ok(crate::nodes::Op::CastingSequenceSummon(Box::new(Summon {
        spec,
        count: count as u32,
        managed: a["_managedByScheduler"].as_bool().ok_or("target-tile summon management flag missing")?,
    })))
}

pub(crate) fn projectile_assets() -> &'static serde_json::Value {
    static A: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    A.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_casting_animation_sequence_hosts_projectiles.json"))
        .expect("casting projectile dependencies")
    })
}

#[derive(Clone, Debug, Default)]
pub struct Group {
    pub refund_no_target: bool,
    pub repeat: Option<(usize, crate::enemy_aura_runtime::Validator)>,
    pub random: Option<Random>,
    pub finish_first: bool,
}
#[derive(Clone, Debug)]
pub struct Random {
    pub sequential: bool,
    pub all_once: bool,
    pub different: bool,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct ChoiceState {
    pub last: Option<usize>,
    pub remaining: Vec<usize>,
}

pub(crate) fn group(p: &EnemyPrefab, a: &Comp, count: usize) -> Result<Group, String> {
    let mut out = Group::default();
    if let Some(c) = p.at(&a.path).find(|c| c.class == "RecoverSpForEnemySkill") {
        out.refund_no_target = match c.opts.get("_recoverSpIfNoTarget").and_then(|v| v.as_i64()) {
            Some(0) => false,
            Some(1) => true,
            _ => return Err("RecoverSpForEnemySkill flag missing/invalid".into()),
        };
    }
    // AbilitySequenceGroup loops are owned by the native completion callback.
    // Do not compile the former terminal-child-only generic timer substitute.
    if a.class == "AbilityRandomGroup" {
        if a.opt_i64("_isConfigurableProb") != 0 {
            return Err("casting random configurable weights unsupported".into());
        }
        if !matches!(a.opt_i64("_selectMethod"), 0 | 1) {
            return Err("casting random selection method unsupported".into());
        }
        if a.opt_i64("_clearInternalCooldownWhenFinish") != 1 {
            return Err("casting random retained child cooldown unsupported".into());
        }
        out.random = Some(Random {
            sequential: a.opt_i64("_selectMethod") == 1,
            all_once: a.opt_i64("_selectAllAtLeastOnce") != 0,
            different: a.opt_i64("_diffFromLastOneIfNotFirst") != 0,
        });
    }
    out.finish_first =
        a.class == "AbilityParallelGroup" && a.opt_i64("_finishAllAbilitiesIfOneFinish") != 0;
    Ok(out)
}

impl ChoiceState {
    // _GetAbilityInternal / _SelectAllAbilitiesAtLeastOnce: choose before
    // readiness. A failed/empty target cast still consumes this selection.
    pub(crate) fn candidates(&mut self, cfg: &Random, count: usize) -> Vec<usize> {
        if count == 0 {
            return vec![];
        }
        if cfg.sequential {
            return vec![self.last.map_or(0, |i| (i + 1) % count)];
        }
        if cfg.all_once {
            if self.remaining.is_empty() {
                self.remaining = (0..count).collect();
            }
            return self.remaining.clone();
        }
        (0..count)
            .filter(|i| !cfg.different || count == 1 || Some(*i) != self.last)
            .collect()
    }
    pub(crate) fn selected(&mut self, cfg: &Random, index: usize) {
        self.last = Some(index);
        if cfg.all_once {
            self.remaining.retain(|i| *i != index);
        }
    }
}

/// Same-owner parallel leaves may wait on the very same animation signal.
/// Read that sibling's real clip/event; never fabricate an OnAttack event.
pub(crate) fn timing(
    prefab: &str,
    p: &EnemyPrefab,
    a: &Comp,
    period: Fp,
) -> Result<Option<(Fp, Fp)>, String> {
    if !matches!(
        a.class.as_str(),
        "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "MultiRangedAttack"
    ) || a.opt_i64("_timeMode") == 2
    {
        return Ok(None);
    }
    let mut key = a.opt_str("_animKey");
    if key.is_empty() && a.opt_i64("_waitForAttackEvent") != 0 {
        let parent = p.comps.iter().find(|g| {
            g.class == "AbilityParallelGroup"
                && g.opts
                    .get("_abilities")
                    .and_then(|v| v.as_array())
                    .is_some_and(|rs| {
                        rs.iter().any(|r| {
                            r["$ref"]
                                .as_str()
                                .and_then(|s| s.rsplit_once('#'))
                                .is_some_and(|(path, _)| path == a.path)
                        })
                    })
        });
        if let Some(parent) = parent {
            for r in parent.opts["_abilities"].as_array().unwrap() {
                if let Some((path, class)) = r["$ref"].as_str().and_then(|r| r.rsplit_once('#')) {
                    if let Some(sibling) = p
                        .at(path)
                        .find(|s| s.class == class && !s.opt_str("_animKey").is_empty())
                    {
                        key = sibling.opt_str("_animKey");
                        break;
                    }
                }
            }
        }
    }
    if key.is_empty() {
        if a.opt_i64("_timeMode") == 1
            && a.opts.get("_animKey").and_then(|v| v.as_str()) == Some("")
        {
            // [STUB AbstractAnimatedAbility] An explicitly empty animation is
            // the instant setup step; the creator's duration belongs to its
            // marker Buff, not an extra wait before the next animation.
            let pre = Fp::from_data(a.opt_f64("_preDelay"));
            return Ok(Some((pre + Fp::from_data(a.opt_f64("_escapeTime")), pre)));
        }
        return Ok(None);
    }
    let (clip, hit) = crate::enemy_casting_buff::animation(prefab, key)
        .ok_or("casting animated attack clip missing")?;
    let hit = if a.opt_i64("_waitForAttackEvent") != 0 {
        hit.ok_or("casting animated attack event missing")?
    } else {
        Fp::from_data(a.opt_f64("_preDelay"))
    };
    if a.opt_i64("_timeMode") == 0 {
        let timing = crate::attack_timing::Timing {
            clip: Some(clip),
            hit: Some(hit),
            wait_event: false,
            max_anim_scale: Fp::from_data(a.opt_f64("_maxAnimScale")),
            escape: Fp::from_data(a.opt_f64("_escapeTime")),
            reselect: false,
            three: None,
            nopre: None,
            spells: [Fp::ZERO; crate::attack_timing::MAX_SPELLS],
            n_spells: 0,
        };
        Ok(Some(timing.times(period)))
    } else {
        Ok(Some((clip, hit)))
    }
}

pub(crate) fn spell_times(prefab: &str, a: &Comp, count: u32) -> Result<Vec<Fp>, String> {
    if a.class != "MultiRangedAttack"
        || a.opt_i64("_waitForAttackEvent") == 0
        || a.opt_str("_animKey").is_empty()
    {
        return Ok(vec![]);
    }
    let Some(times) = crate::enemy_casting_buff::animation_events(prefab, a.opt_str("_animKey"))
    else {
        return Ok(vec![]);
    };
    if times.len() != count as usize {
        return Ok(vec![]);
    }
    // M1 supports the authored fixed-speed animation branch. Other existing
    // ranged multi-hit hosts retain their explicit timer schedule.
    if a.opt_i64("_timeMode") == 1 {
        Ok(times)
    } else {
        Ok(vec![])
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    // TEXT AbilityRandomGroup _selectAllAtLeastOnce "随机药剂": sampling without replacement resets after the complete authored set.
    fn all_once_cycles_and_sequential_failure_keeps_advance() {
        let cfg = Random {
            sequential: false,
            all_once: true,
            different: false,
        };
        let mut s = ChoiceState::default();
        assert_eq!(s.candidates(&cfg, 3), vec![0, 1, 2]);
        s.selected(&cfg, 1);
        assert_eq!(s.candidates(&cfg, 3), vec![0, 2]);
        s.selected(&cfg, 0);
        s.selected(&cfg, 2);
        assert_eq!(s.candidates(&cfg, 3), vec![0, 1, 2]);
        let cfg = Random {
            sequential: true,
            all_once: false,
            different: false,
        };
        let mut s = ChoiceState::default();
        s.selected(&cfg, 0);
        assert_eq!(s.candidates(&cfg, 3), vec![1]);
        assert!(s.candidates(&cfg, 0).is_empty());
    }
}
