//! [STUB RebornTalent/ManualTriggerRebornTalent] Literal death/phase rules.
//! Values come from the selected talent board and serialized retained keys.
use crate::{
    component::{CAbility, CKind, CompPlan},
    data::EnemyTemplate,
    enemy_casting_component::Reborn,
    fp::Fp,
    prefab::{Comp, EnemyPrefab},
};
use std::{collections::BTreeSet, sync::Arc};

pub(crate) fn mode(p: &EnemyPrefab, path: &str) -> Option<u8> {
    p.comps
        .iter()
        .find(|c| c.kind == "unit")?
        .opts
        .get("_modes")?
        .as_array()?
        .iter()
        .position(|v| {
            v["$ref"]
                .as_str()
                .and_then(|s| s.rsplit_once('#'))
                .is_some_and(|(m, _)| path == m || path.starts_with(&format!("{m}/")))
        })
        .and_then(|n| u8::try_from(n).ok())
}
pub(crate) fn bind(
    t: &EnemyTemplate,
    p: &EnemyPrefab,
    c: &Comp,
    ability: Option<&crate::enemy_casting_buff::Plan>,
) -> Result<CAbility, String> {
    if c.opt_i64("_keepAlive") != 0 || c.opt_i64("_rebornAfterWave") != 0 {
        return Err("reborn keepAlive/wave scheduler not implemented".into());
    }
    if c.opts
        .get("_extraRebornDataPresets")
        .and_then(|v| v.as_array())
        .is_some_and(|v| !v.is_empty())
    {
        return Err("reborn preset selection not implemented".into());
    }
    let board = crate::enemy_casting_buff::board(t, &c.path);
    let bb = |key: &str| {
        board
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|v| v.1)
            // Assumption for an unbound variant selector, as on the existing host.
            .or_else(|| (key == "dynamic").then_some(0.))
    };
    let _strings =
        crate::component::AbilityBbStr::set(crate::enemy_casting_buff::board_strings(t, &c.path));
    let buffs = c
        .buffs
        .get("_buffs")
        .into_iter()
        .flatten()
        .map(|b| crate::enemy_casting_buff::bind_literal(b, &bb, true, true))
        .filter_map(Result::transpose)
        .collect::<Result<Vec<_>, _>>()?;
    let retained = c
        .opts
        .get("_buffsRetainedWhenReborn")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .map(|v| {
            v.as_str()
                .map(str::to_string)
                .ok_or("invalid retained Buff key".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let hp_ratio = bb("hp_ratio").unwrap_or(1.);
    let recharge = c
        .opts
        .get("_hpRechargeRatio")
        .and_then(|v| v.as_f64())
        .ok_or("reborn recharge ratio missing")?;
    if !hp_ratio.is_finite() || hp_ratio <= 0. || !recharge.is_finite() || recharge < 0. {
        return Err("invalid reborn HP/recharge ratio".into());
    }
    let duration = bb("duration").unwrap_or_else(|| ability.map_or(1., |a| a.duration.to_f64()));
    if !duration.is_finite() || duration < 0. {
        return Err("invalid reborn duration".into());
    }
    let index = c.opt_i64("_modeIndex");
    let count = crate::mode_data::mode_count(p).ok_or("reborn modes missing")?;
    let use_ability = c.opt_i64("_useAbilityToHandle") != 0;
    if use_ability && ability.is_none() {
        return Err("reborn named ability missing".into());
    }
    Ok(CAbility {
        skill_inactive: false,
        toggle_group: None,
        alias: String::new(),
        selector: None,
        path: c.path.clone(),
        class: c.class.clone(),
        talent: true,
        mode: mode(p, &c.path),
        kind: CKind::Reborn {
            max: bb("max_respawn_cnt").unwrap_or(c.opt_i64("_maxRespawnCnt") as f64) as i64,
            duration: Fp::from_data(duration),
            hp_ratio: Fp::from_data(hp_ratio),
            buffs,
            handle: Some(Arc::new(Reborn {
                ability_path: if use_ability {
                    ability.map(|a| a.path.clone())
                } else {
                    None
                },
                mode: (index >= 0 && (index as usize) < count).then_some(index as u8),
                retained,
                valid_buff: c.opt_str("_validWhenContainsBuff").into(),
                finish_ability: c.opt_i64("_finishHandleAbilityAfterReborn") != 0,
                detach_ability: c.opt_i64("_detachAbilityWhenReborn") != 0,
                manual: c.class == "ManualTriggerRebornTalent",
                recharge: Fp::from_data(recharge),
            })),
        },
    })
}

/// Install every talent through its ordinary owner. Named handles retain the
/// full sequence/parallel plan; a successfully compiled dependency is callable.
pub(crate) fn prepare(t: &EnemyTemplate, p: &EnemyPrefab, out: &mut CompPlan) -> BTreeSet<String> {
    crate::enemy_damage_acceptance_defense_hosts::bind_prop(p, out);
    let mut paths = BTreeSet::new();
    for c in p.comps.iter().filter(|c| {
        matches!(
            c.class.as_str(),
            "RebornTalent" | "ManualTriggerRebornTalent"
        )
    }) {
        if out
            .abilities
            .iter()
            .any(|a| a.path == c.path && matches!(a.kind, CKind::Reborn { .. }))
        {
            continue;
        }
        // Older sparse assets keep their existing simple binder; this Host
        // requires the explicit recharge field supplied by original data.
        if !c.opts.contains_key("_hpRechargeRatio") {
            continue;
        }
        let result = (|| {
            let handle = if c.opt_i64("_useAbilityToHandle") != 0 {
                let name = c.opt_str("_abilityName");
                let mut found = p.comps.iter().filter(|a| {
                    a.kind == "ability"
                        && (a
                            .opts
                            .get("_metadata")
                            .and_then(|m| m["namedAsAlias"].as_str())
                            .filter(|s| !s.is_empty())
                            .or(a.alias.as_deref())
                            .unwrap_or_else(|| a.path.rsplit('/').next().unwrap_or(""))
                            == name)
                });
                let a = found
                    .next()
                    .ok_or_else(|| format!("reborn handle {name} missing"))?;
                if found.next().is_some() {
                    return Err(format!("reborn handle {name} ambiguous"));
                }
                Some(crate::enemy_casting_buff::compile_component(t, &a.path)?)
            } else {
                None
            };
            let bound = bind(t, p, c, handle.as_ref())?;
            if let Some(plan) = handle {
                if !out.abilities.iter().any(|a| {
                    a.path == plan.path
                        && matches!(
                            a.kind,
                            CKind::CastingComponent { .. } | CKind::SkillCast { .. }
                        )
                }) {
                    let a = p
                        .at(&plan.path)
                        .find(|a| a.class == plan.class)
                        .ok_or("reborn ability owner missing")?;
                    out.abilities.push(CAbility {
                        skill_inactive: false,
                        toggle_group: None,
                        alias: c.opt_str("_abilityName").into(),
                        selector: plan.selector.clone(),
                        path: plan.path.clone(),
                        class: a.class.clone(),
                        kind: CKind::CastingComponent {
                            plan: Arc::new(plan.clone()),
                        },
                        talent: true,
                        mode: mode(p, &plan.path),
                    });
                }
                fn children(plan: &crate::enemy_casting_buff::Plan, paths: &mut BTreeSet<String>) {
                    paths.insert(plan.path.clone());
                    for c in &plan.children {
                        children(c, paths);
                    }
                }
                children(&plan, &mut paths);
            }
            Ok(bound)
        })();
        match result {
            Ok(bound) => {
                out.abilities.push(bound);
                paths.insert(c.path.clone());
                let family = c.opt_str("_overwriteTalentKey");
                let family = if family.is_empty() {
                    c.path.rsplit('/').next().unwrap_or("")
                } else {
                    family
                };
                let prefix = format!("{}.", family.to_ascii_lowercase());
                out.owned_families.insert(family.to_ascii_lowercase());
                out.consumed_keys.extend(
                    t.talent_bb
                        .iter()
                        .filter(|(k, _, _)| k.to_ascii_lowercase().starts_with(&prefix))
                        .map(|v| v.0.clone()),
                );
            }
            Err(why) => out.refused.push(format!("{}:{} ({why})", c.path, c.class)),
        }
    }
    paths
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "enemy_reborn_lifecycle_tests.rs"]
mod tests;
