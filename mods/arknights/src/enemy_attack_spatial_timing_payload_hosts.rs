//! [STUB Talent.GenerateAttackBlackboard/ChainedSelector/MultiRangedAttack]
//! Literal spatial and timing operands on the ordinary attack/cast path.
use crate::{
    component::CompPlan,
    data::EnemyTemplate,
    prefab::{Comp, EnemyPrefab},
};
use serde_json::Value;
use std::sync::OnceLock;
pub(crate) fn assets() -> &'static Value {
    static A: OnceLock<Value> = OnceLock::new();
    A.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_attack_spatial_timing_payload_hosts_fields.json"))
        .expect("spatial timing assets")
    })
}
pub(crate) fn merge_fields(fields: &mut crate::enemy_casting_buff::FieldFile) {
    let incoming: crate::enemy_casting_buff::FieldFile =
        serde_json::from_value(assets().clone()).unwrap();
    for (key, rows) in incoming.enemies {
        let current = fields.enemies.entry(key).or_default();
        for row in rows {
            if let Some(old) = current
                .iter_mut()
                .find(|c| c.component_index == row.component_index)
            {
                assert_eq!((&old.path, &old.class), (&row.path, &row.class));
                old.opts.extend(row.opts);
                if row.actions.is_some() {
                    old.actions = row.actions;
                }
            } else {
                current.push(row);
            }
        }
    }
    for (key, value) in incoming.templates {
        fields.templates.entry(key).or_insert(value);
    }
    for (key, value) in incoming.animations {
        fields.animations.entry(key).or_default().extend(value);
    }
}
pub(crate) fn chain_attack(c: &Comp) -> bool {
    c.class == "RangedAttack"
        && assets()["projectiles"][c.opt_str("_projectileKey")]["components"]
            .as_array()
            .is_some_and(|cs| cs.iter().any(|c| c["class"] == "ChainedSelector"))
}
/// Count reads only after the ordinary compiled plan supplies their consumers.
pub(crate) fn attack_keys(
    t: &EnemyTemplate,
    plan: &crate::enemy_casting_buff::Plan,
) -> Vec<String> {
    let mut operands = vec![];
    if plan.hit_count > 1 {
        operands.push("times");
        if plan.hit_interval > crate::fp::Fp::ZERO {
            operands.push("hit_interval");
        }
    }
    if let Some(d) = &plan.special {
        if d.radius.is_some() {
            operands.push("projectile_range");
        }
        if d.offset > crate::fp::Fp::ZERO {
            operands.push("offset_bound");
        }
        if let Some(p) = &d.payload {
            if p.chain.is_some() {
                operands.extend(["chain.max_target", "chain.atk_scale", "projectile_range"]);
            }
        }
    }
    let p = crate::enemy_casting_buff::with_fields(
        crate::prefab::get().enemy(&t.prefab).unwrap(),
        &t.prefab,
    )
    .unwrap();
    if let Some(a) = p.at(&plan.path).find(|c| c.class == plan.class) {
        if channel(&p, a) {
            operands.push("cooldown");
        }
        for c in p.at(&plan.path) {
            for b in c.buffs.values().flatten() {
                if b.life_type == 1
                    && plan
                        .events
                        .iter()
                        .flat_map(|(_, _, bs)| bs)
                        .chain(plan.during.iter().flat_map(|d| &d.buffs))
                        .any(|bound| bound.key == b.key && bound.life.is_some())
                {
                    operands.push(&b.duration_key);
                }
            }
        }
    }
    let prefixes = crate::enemy_casting_buff::prefixes(t, &plan.path);
    let mut keys = t
        .talent_bb
        .iter()
        .filter(|(key, _, _)| {
            prefixes.iter().any(|prefix| {
                key.to_ascii_lowercase()
                    .strip_prefix(prefix)
                    .is_some_and(|tail| operands.iter().any(|op| tail.eq_ignore_ascii_case(op)))
            })
        })
        .map(|(k, _, _)| k.clone())
        .collect::<Vec<_>>();
    for child in &plan.children {
        keys.extend(attack_keys(t, child));
    }
    keys
}
/// [STUB CircleRange] A mode's actual spatial query consumes range_scale;
/// mode-local Talents detach with their owning UnitMode.
pub(crate) fn bind_ranges(t: &EnemyTemplate, p: &EnemyPrefab, out: &mut CompPlan) {
    let Some(modes) = p
        .comps
        .iter()
        .find(|c| c.kind == "unit")
        .and_then(|c| c.opts.get("_modes"))
        .and_then(Value::as_array)
    else {
        return;
    };
    // Named selector-only carriers (continuous rotation) also read their own board.
    for a in &out.abilities {
        if let Some(selector) = &a.selector {
            if p.circle_ranges
                .get(&selector.range_path)
                .is_some_and(|r| r.scaleble)
                && (matches!(selector.range, crate::component::CRange::Circle(_))
                    || crate::enemy_target_range_selector_hosts::target_rules(
                        selector.post_class.as_ref(),
                    )
                    .is_some_and(|r| r.range.is_some()))
            {
                let prefixes = crate::enemy_casting_buff::prefixes(t, &a.path);
                out.consumed_keys.extend(
                    t.talent_bb
                        .iter()
                        .filter(|(k, _, _)| {
                            prefixes
                                .iter()
                                .any(|p| k.eq_ignore_ascii_case(&format!("{p}range_radius")))
                        })
                        .map(|(k, _, _)| k.clone()),
                );
            }
        }
    }
    for (i, mode) in modes.iter().enumerate() {
        let Some((path, _)) = mode["$ref"].as_str().and_then(|s| s.rsplit_once('#')) else {
            continue;
        };
        let has_scale = crate::component::mode_attack_bb(t, i, "range_scale").is_some();
        if !has_scale
            && !t
                .talent_bb
                .iter()
                .any(|(key, _, _)| key.to_ascii_lowercase().ends_with(".attack@range_scale"))
        {
            continue;
        }
        // The unmodified mode uses the same owner range with a factor of one.
        let bb = |key: &str| {
            if key == "range_scale" {
                Some(crate::component::mode_attack_bb(t, i, key).unwrap_or(1.))
            } else {
                crate::component::mode_attack_bb(t, i, key)
            }
        };
        match crate::enemy_aura_runtime::mode_selector(p, path, &bb) {
            Ok(Some(selector)) => {
                if has_scale
                    && (t.native_ability_range_radius.is_none()
                        || !matches!(
                            crate::enemy_target_range_selector_hosts::target_rules(
                                selector.post_class.as_ref()
                            )
                            .and_then(|r| r.range.as_ref()),
                            Some(
                                crate::enemy_target_range_selector_hosts::RangeRule::ScaledCircle { .. }
                            )
                        ))
                {
                    out.refused.push(format!(
                        "{path}:range_scale requires an owner radius and scalable circle query"
                    ));
                    continue;
                }
                out.attack_tag_selectors.insert(i as u8, selector);
                // The actual spell uses the same radius as its trigger. Preserve
                // the existing target selector's ordering and target count.
                let slots = out
                    .attack_slot_targets
                    .keys()
                    .filter(|slot| slot.starts_with(&format!("{path}/")))
                    .cloned()
                    .collect::<Vec<_>>();
                for slot in slots {
                    match crate::enemy_mode_selectors::attack_targets(p, &slot, &bb) {
                        Ok(Some(targets)) => {
                            out.attack_slot_targets.insert(slot, targets);
                        }
                        Ok(None) => {}
                        Err(why) => {
                            out.refused_attacks.insert(slot, why);
                        }
                    }
                }
                for tc in p.comps.iter().filter(|c| {
                    c.kind == "talent"
                        && crate::enemy_element_attack_payload_hosts::talent_in_mode(p, c, i)
                }) {
                    let family = if tc.opt_str("_overwriteTalentKey").is_empty() {
                        tc.path.rsplit('/').next().unwrap()
                    } else {
                        tc.opt_str("_overwriteTalentKey")
                    };
                    out.consumed_keys.extend(
                        t.talent_bb
                            .iter()
                            .filter(|(k, _, _)| {
                                k.eq_ignore_ascii_case(&format!("{family}.attack@range_scale"))
                            })
                            .map(|(k, _, _)| k.clone()),
                    );
                }
            }
            Ok(None) => {}
            Err(why) => out.refused.push(format!("{path}:spatial range ({why})")),
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../ak_game/tests/support/text_enemy_attack_spatial_timing_payload_hosts_runtime.rs"]
mod tests;
/// [STUB CreateBuffUseAbilitySelector] Named spatial attacks use the caller's
/// projected attack board, just like TriggerAbility; keep the real owner.
pub(crate) fn selector_prefixes(p: &EnemyPrefab, alias: &str) -> Vec<String> {
    fn names(v: &Value, name: &str) -> bool {
        match v {
            Value::Object(m) => {
                (v["$type"]
                    .as_str()
                    .is_some_and(|s| s.contains("+CreateBuffUseAbilitySelector,"))
                    && v["_abilityName"].as_str() == Some(name))
                    || m.values().any(|v| names(v, name))
            }
            Value::Array(a) => a.iter().any(|v| names(v, name)),
            _ => false,
        }
    }
    p.comps
        .iter()
        .filter(|c| {
            matches!(
                c.class.as_str(),
                "PassiveBuffAbility" | "ToggleablePassiveBuffAbility"
            )
        })
        .filter(|c| {
            c.buffs.values().flatten().any(|b| {
                crate::prefab::template_info(&b.template)
                    .and_then(|t| t.body.as_ref())
                    .is_some_and(|v| names(v, alias))
            })
        })
        .filter_map(|c| {
            p.comps
                .iter()
                .filter(|tc| {
                    tc.kind == "talent"
                        && (c.path == tc.path || c.path.starts_with(&format!("{}/", tc.path)))
                })
                .max_by_key(|tc| tc.path.len())
        })
        .map(|tc| {
            let family = if tc.opt_str("_overwriteTalentKey").is_empty() {
                tc.path.rsplit('/').next().unwrap()
            } else {
                tc.opt_str("_overwriteTalentKey")
            };
            format!("{}.attack@", family.to_ascii_lowercase())
        })
        .collect()
}
pub(crate) fn channel(p: &EnemyPrefab, a: &Comp) -> bool {
    a.class == "MultiMeleeAttack"
        && a.opt_i64("_waitAttackEventForAllAttacks") != 0
        && a.opt_i64("_waitForAttackEvent") != 0
        && a.opt_str("_animKey").is_empty()
        && p.at(&a.path)
            .any(|c| c.class == "ThreePartChannelingAnimation")
}
/// [STUB ThreePartChannelingAnimation/MultiMeleeAttack] Each loop's actual
/// OnAttack drives one hit; begin/end are the authored clips, not interpolated.
pub(crate) fn channel_schedule(
    prefab: &str,
    p: &EnemyPrefab,
    a: &Comp,
    count: u32,
) -> Result<Option<(crate::fp::Fp, Vec<crate::fp::Fp>)>, String> {
    if !channel(p, a) {
        return Ok(None);
    }
    use crate::{
        enemy_casting_buff::{animation, animation_events},
        fp::Fp,
    };
    if a.opt_i64("_timeMode") != 3
        || a.opt_i64("_waitAttackEventForAllAttacks") != 1
        || [
            "_refreshTimesOnCastStart",
            "_refreshTimesOnCheckAnotherSpell",
            "_refreshInputTargetOnCheckSpell",
        ]
        .iter()
        .any(|key| a.opt_i64(key) != 0)
        || a.opts
            .get("_refreshInputTargetTrigger")
            .is_some_and(|v| !v.is_null())
    {
        return Err("channel dynamic count/input/animation speed branch unsupported".into());
    }

    let c = p
        .at(&a.path)
        .find(|c| c.class == "ThreePartChannelingAnimation")
        .unwrap();
    let key = |name: &str| {
        c.opts
            .get("_default")
            .and_then(|v| v[name].as_str())
            .ok_or_else(|| format!("channel {name} missing"))
    };
    let begin = animation(prefab, key("beginAnim")?)
        .ok_or("channel begin clip missing")?
        .0;
    let loop_key = key("loopAnim")?;
    let cycle = animation(prefab, loop_key)
        .ok_or("channel loop clip missing")?
        .0;
    let events = animation_events(prefab, loop_key)
        .filter(|e| e.len() == 1)
        .ok_or("channel loop requires one authored attack event")?;
    let end = animation(prefab, key("endAnim")?)
        .ok_or("channel end clip missing")?
        .0;
    let times = (0..count)
        .map(|i| begin + cycle.mul(Fp::from_int(i as i64)) + events[0])
        .collect();
    Ok(Some((
        begin + cycle.mul(Fp::from_int(count as i64)) + end,
        times,
    )))
}
