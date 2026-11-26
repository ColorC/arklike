//! [STUB EnemySkill] One object owns one ordinary cast plan. Both automatic
//! skills and TriggerEnemySkill retain that object's path and skill key.
use crate::{
    component::{CKind, CompPlan},
    data::EnemyTemplate,
    prefab::EnemyPrefab,
};
use std::collections::BTreeSet;

pub(crate) fn owns(p: &EnemyPrefab, path: &str) -> bool {
    p.at(path).any(|c| {
        matches!(
            c.class.as_str(),
            "MeleeAttack" | "MultiMeleeAttack" | "RangedAttack"
                | "RangedAttackWithExtraActions"
                | "ActiveBuffAbility"
                | "AnimatedActionToOwnerAbility"
                | "AnimatedActionToTargetAbility"
                | "AbilityRandomGroup"
                | "AbilityFirstSucceedGroup"
                | "AbilitySequenceGroup"
                | "AbilityParallelGroup"
                | "SummonEnemyToTileAbility"
                | "ProjectileToTileAbility"
                | "MultiProjectileToTileAbility"
                | "AttachListenerToTileAbility"
                | "SpawnTokenOnTileAbility"
        )
    })
}

pub(crate) fn prepare(t: &EnemyTemplate, p: &EnemyPrefab, out: &mut CompPlan) -> BTreeSet<String> {
    fn own(plan: &crate::enemy_casting_buff::Plan, paths: &mut BTreeSet<String>) {
        paths.insert(plan.path.clone());
        for child in &plan.children {
            own(child, paths);
        }
    }
    let mut paths = BTreeSet::new();
    for object in crate::enemy_skill_objects::catalog()
        .enemies
        .get(&t.prefab)
        .into_iter()
        .flatten()
    {
        if !owns(p, &object.path) {
            continue;
        }
        let Some(row) = t
            .skills_raw
            .iter()
            .find(|r| r["prefabKey"].as_str() == Some(&object.skill_key))
        else {
            continue;
        };
        // A failed producer remains refused. Never install a dormant alias to
        // satisfy a caller whose actual payload could not be compiled.
        if let Ok(plan) = crate::enemy_casting_buff::compile_skill(t, row, object) {
            if !out
                .abilities
                .iter()
                .any(|a| a.path == plan.path && matches!(a.kind, CKind::SkillCast { .. }))
            {
                out.abilities.push(crate::enemy_casting_buff::component(
                    &plan,
                    plan.family_mask,
                ));
            }
            own(&plan, &mut paths);
        }
    }
    paths
}

pub(crate) fn finish(p: &EnemyPrefab, out: &mut CompPlan) {
    // Retire the legacy class whitelist diagnostic only for a real producer
    // already installed before direct-call validation. Other failures survive.
    let obsolete: BTreeSet<_> = out
        .abilities
        .iter()
        .filter(|a| matches!(a.kind, CKind::SkillCast { .. }) && owns(p, &a.path))
        .map(|a| format!("{}:EnemySkill ({} on the skill object)", a.path, a.class))
        .collect();
    out.refused.retain(|r| !obsolete.contains(r));
}

/// [STUB AbstractAnimatedAbility] Use the authored clip and attack event for
/// same-object animated payloads too. If an animation has no attack event,
/// assume its spell occurs at clip completion, as for existing empty skills.
pub(crate) fn animated_timing(
    prefab: &str,
    a: &crate::prefab::Comp,
    period: crate::fp::Fp,
) -> Result<Option<(crate::fp::Fp, crate::fp::Fp)>, String> {
    use crate::fp::Fp;
    if !matches!(
        a.class.as_str(),
        "RangedAttackWithExtraActions"
            | "AnimatedActionToOwnerAbility"
            | "AnimatedActionToTargetAbility"
            | "SummonEnemyToTileAbility"
            | "ProjectileToTileAbility"
            | "SpawnTokenOnTileAbility"
    ) || a.opt_i64("_timeMode") == 2
        || a.opt_str("_animKey").is_empty()
    {
        return Ok(None);
    }
    let (clip, hit) = crate::enemy_casting_buff::animation(crate::prefab::owner_key(prefab, &a.path), a.opt_str("_animKey"))
        .ok_or("skill object animation missing")?;
    if a.opt_i64("_timeMode")==1 {
        // DoAttach f90640 overwrites _cooldown with GetAnimationTime.
        // Read original clip/event data; EnemySkill duration/CD is not this clock.
        let pre=if a.opt_i64("_waitForAttackEvent")!=0{hit.unwrap_or(clip)}else{Fp::from_data(a.opt_f64("_preDelay")).min(clip)};
        return Ok(Some((clip,pre)));
    }
    let timing = crate::attack_timing::Timing {
        clip: Some(clip),
        hit: if a.opt_i64("_waitForAttackEvent") != 0 {
            hit
        } else {
            Some(Fp::from_data(a.opt_f64("_preDelay")))
        },
        wait_event: false,
        max_anim_scale: Fp::from_data(a.opt_f64("_maxAnimScale")),
        escape: Fp::ZERO,
        reselect: false,
        three: None,
        nopre: None,
        spells: [Fp::ZERO; crate::attack_timing::MAX_SPELLS],
        n_spells: 0,
    };
    Ok(Some(timing.times(if period > Fp::ZERO {
        period
    } else {
        clip
    })))
}

/// [STUB AnimatedActionToOwnerAbility/MostCharacterSurroundTileSelector]
/// The handbook's flowers are summoned on selected empty tiles. Keep tile
/// identity through the existing summon Host; never substitute the owner tile.
pub(crate) fn tile_summons(
    p: &EnemyPrefab,
    a: &crate::prefab::Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<Vec<crate::nodes::Op>>, String> {
    if a.class != "AnimatedActionToOwnerAbility"
        || !a
            .opts
            .get("_selector")
            .and_then(|v| v["$ref"].as_str())
            .is_some_and(|s| s.ends_with("#MostCharacterSurroundTileSelector"))
    {
        return Ok(None);
    }
    let selector = std::sync::Arc::new(crate::selector_runtime::compile_selector(p, a, bb)?);
    let actions = a
        .actions
        .as_ref()
        .and_then(|v| v.as_array())
        .ok_or("tile action list missing")?;
    let mut out = Vec::new();
    for action in actions {
        if !action["$type"].as_str().is_some_and(|s| {
            s.split(',')
                .next()
                .unwrap_or(s)
                .ends_with("+SummonEnemiesOnTargetTile")
        }) || action["_addBuffToEnemy"] == true
            || action["_selectTileInSnapshot"] == true
            || action["_useProjectileTraceTargetMapPos"] == true
            || action["_delayTime"].as_f64() != Some(0.)
        {
            return Err("tile action requires its explicit summon branch".into());
        }
        let raw = serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+SummonEnemyWithRuntimeRoute",
            "_source":action["_source"],"_target":action["_source"],"_enemyKey":action["_enemyKey"],
            "_motionMode":"WALK","_unharmful":action["_unharmful"],"_waitTime":0.,
            "_spawnOffset":action["_randomOffsetBound"]["_serializedValue"],"_noEndPosition":false,"_buffs":[],"_addBuffsSource":"SOURCE"});
        let crate::nodes::Op::RuntimeSummon(spec) =
            crate::nodes::compile_runtime_summon(&raw, bb, strings)?
        else {
            unreachable!()
        };
        let count = action["_summonCount"]
            .as_u64()
            .ok_or("tile summon count missing")?;
        if count != 1 {
            return Err("tile action multiple summons per selected tile unsupported".into());
        }
        out.push(crate::nodes::Op::CastingComplex(Box::new(
            crate::enemy_casting_complex::Plan::Summon {
                end_at_owner:false,
                source: crate::nodes::Role::Source,
                selector: None,
                inline: Some(selector.clone()),
                specs: vec![spec],
                count: u32::MAX,
                nearest_passable: false,
                ignore_missing_end: false,
                managed: action["_managedByScheduler"] == true,
            },
        )));
    }
    Ok(Some(out))
}

impl<S: crate::event::Sink> crate::battle::Battle<S> {
    pub(crate) fn skill_object_surround_tiles(
        &mut self,
        raw: &crate::prefab::Comp,
    ) -> Result<Vec<crate::data::Cell>, String> {
        use crate::{data::Cell, world::World};
        let options = &raw.opts["_options"];
        let on_characters=raw.opt_i64("_onlyCalculateTilesWhichCharacterLocateOn")!=0;
        if (!on_characters&&raw.opt_i64("_filterType")!=17)
            || (on_characters&&raw.opt_i64("_filterType")!=1) {
            return Err("surround selector filter/occupied branch unsupported".into());
        }
        for key in [
            "checkTileMode",
            "checkTileMoveCost",
            "checkTileTypes",
            "checkTileHidden",
            "checkExtraBuildableCheckers",
        ] {
            if options[key].as_i64() != Some(0) {
                return Err(format!("surround tile option {key} unsupported"));
            }
        }
        let characters: Vec<_> = self
            .world
            .registered_units
            .iter()
            .copied()
            .filter(|&u| {
                self.world.alive[u as usize]
                    && !self.world.disappeared[u as usize]
                    && self.world.side[u as usize] == crate::event::Side::Ally
                    && (self.world.unit_meta[u as usize].actual_character
                        || self.world.op[u as usize].is_some())
            })
            .map(|u| World::cell_of(self.world.pos[u as usize]))
            .collect();
        let occupied: std::collections::BTreeSet<_> = self
            .world
            .registered_units
            .iter()
            .copied()
            .filter(|&u| {
                self.world.alive[u as usize]
                    && self.world.enemy[u as usize].is_some_and(|e| {
                        raw.opts.get("_specifiedEnemyKeys")
                            .and_then(|v|v.as_array())
                            .is_some_and(|keys| {
                                keys.iter().any(|k| {
                                    k.as_str()
                                        == Some(&self.level.enemies[e.template as usize].prefab)
                                })
                            })
                    })
            })
            .map(|u| {
                let c = World::cell_of(self.world.pos[u as usize]);
                (c.row, c.col)
            })
            .collect();
        let mut cells = Vec::new();
        if on_characters {
            // [STUB MostCharacterSurroundTileSelector] "锁定身边我方单位数
            // 最多的我方目标": this branch searches existing Character roots,
            // not places on which another unit may be deployed. Consequently
            // _exceptTilesWhichCharacterLocateOn belongs to the empty-tile
            // branch; applying it here would discard every promised target.
            for &cell in &characters {
                if self.level.tile(cell).is_some()&&!cells.contains(&cell){cells.push(cell);}
            }
        } else {
        for row in 0..self.level.height {
            for col in 0..self.level.width {
                let cell = Cell { row, col };
                let tile = self.level.tile(cell).ok_or("surround tile missing")?;
                let current = crate::tile_options::current(tile)?;
                let number = |k: &str| {
                    options[k]
                        .as_i64()
                        .ok_or_else(|| format!("surround option {k} missing"))
                };
                let build = (current.buildable == 0 && number("allowNoneBuildableType")? != 0)
                    || i64::from(current.buildable) & number("buildableType")? != 0;
                let pass = (current.passable == 0 && number("allowNonePassableMask")? != 0)
                    || i64::from(current.passable) & number("passableMask")? != 0;
                let eligible = if number("checkBuildableOrPassable")? != 0 {
                    build || pass
                } else {
                    build && pass
                };
                if eligible
                    && (number("checkHeightType")? == 0
                        || i64::from(current.height) == number("heightType")?)
                    && !occupied.contains(&(row, col))
                    && (raw.opt_i64("_exceptTilesWhichCharacterLocateOn") == 0
                        || !characters.contains(&cell))
                {
                    cells.push(cell);
                }
            }
        }
        }
        // [STUB MostCharacterSurroundTileSelector] Text does not prescribe tie
        // order or adjacency geometry. Assume the surrounding eight cells;
        // shuffle ties with the battle RNG, then prefer the most characters.
        if raw.opt_i64("_disableRandomShuffle") == 0 {
            for i in (1..cells.len()).rev() {
                let j = self.roll_index(i + 1);
                cells.swap(i, j);
            }
        }
        cells.sort_by_key(|cell| {
            std::cmp::Reverse(
                characters
                    .iter()
                    .filter(|c| (c.row - cell.row).abs() <= 1 && (c.col - cell.col).abs() <= 1)
                    .count(),
            )
        });
        Ok(cells)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "enemy_skill_object_hosts_tests.rs"]
mod tests;
