//! [STUB PassiveBuffAbility] Shared literal hosts for authored passive templates.
//! Shield packets and angular ranges retain the template's masks and values.
use crate::fp::Fp;

/// [STUB BlockDamage] Without a dynamic/fixed pool a successful matching
/// packet is entirely blocked. The template itself counts and ends the shield.
pub fn block_packet(damage: Fp, capacity: Option<Fp>) -> (Fp, Option<Fp>) {
    let blocked = capacity
        .unwrap_or(damage)
        .max(Fp::ZERO)
        .min(damage.max(Fp::ZERO));
    (
        damage - blocked,
        capacity.map(|v| (v - blocked).max(Fp::ZERO)),
    )
}

/// [STUB CreateBuffInCircleRange] Angles are authored in degrees relative to
/// facing. Assumption: forward is 90 degrees and positive angles follow
/// map coordinates; the 180..360 arc consequently selects the rear half.
pub fn in_arc(delta: (Fp, Fp), facing: i8, arcs: &[(f64, f64)]) -> bool {
    if arcs.is_empty() {
        return true;
    }
    let x = delta.0.to_f64();
    let y = delta.1.to_f64();
    if x == 0. && y == 0. {
        return true;
    }
    // Native circle arcs use forward as 90 degrees, so 180..360 is behind.
    let angle = (90. + y.atan2(x * facing as f64).to_degrees()).rem_euclid(360.);
    arcs.iter().any(|&(start, end)| {
        if end - start >= 360. {
            true
        } else {
            let start = start.rem_euclid(360.);
            let end = end.rem_euclid(360.);
            if start <= end {
                angle >= start && angle <= end
            } else {
                angle >= start || angle <= end
            }
        }
    })
}

/// Preserve explicit asset arcs; never replace an unreadable range by a full circle.
pub(crate) fn arcs(v: &serde_json::Value) -> Result<Vec<(f64, f64)>, String> {
    if v["_checkInArcCircle"] != true {
        return Ok(vec![]);
    }
    v["_degreeRanges"]
        .as_array()
        .ok_or("circle arc list missing")?
        .iter()
        .map(|r| {
            let start = r["x"]
                .as_f64()
                .filter(|v| v.is_finite())
                .ok_or("arc start missing")?;
            let end = r["y"]
                .as_f64()
                .filter(|v| v.is_finite())
                .ok_or("arc end missing")?;
            Ok((start, end))
        })
        .collect()
}

/// [STUB PassiveBuffAbility] Skills named by actual attached passive graphs
/// use the same ordinary casting producer as automatically triggered skills.
pub(crate) fn skill_dependencies(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
) -> std::collections::BTreeSet<String> {
    let mut names = Vec::new();
    for ability in p.comps.iter().filter(|a| a.class == "PassiveBuffAbility") {
        let board = crate::enemy_casting_buff::board(t, &ability.path);
        let bb = |k: &str| {
            board
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(k))
                .map(|(_, v)| *v)
        };
        let _strings = crate::component::AbilityBbStr::set(
            crate::enemy_casting_buff::board_strings(t, &ability.path),
        );
        for buff in ability.buffs.get("_buffs").into_iter().flatten() {
            if let Ok(Some(buff)) = crate::component::bind_buff(buff, &bb, true, true) {
                if let Some(graph) = &buff.graph {
                    graph.enemy_skill_names(&mut names);
                }
            }
        }
    }
    names.into_iter().collect()
}

/// [STUB HpRatioTrigger] A failed HP event trigger gates every action in the
/// event, including action lists containing presentation AlwaysNext nodes.
pub(crate) fn gate_hp_actions(mut ops: Vec<crate::nodes::Op>) -> Vec<crate::nodes::Op> {
    if matches!(ops.first(),Some(crate::nodes::Op::CastingComplex(p)) if matches!(&**p,crate::enemy_casting_complex::Plan::HpTrigger{..}))
    {
        let cond = ops.remove(0);
        vec![crate::nodes::Op::IfElse {
            cond: Box::new(cond),
            then: ops,
            els: vec![],
        }]
    } else {
        ops
    }
}
/// [STUB Tile.RestoreOptions] Restore the original build masks when the
/// remaining options are unchanged; route/height/token variants still refuse.
pub(crate) fn restore_build_masks(tile: &mut crate::data::Tile) -> Result<(), String> {
    let mut current = crate::tile_options::current(tile)?;
    let origin = tile
        .native_options
        .as_ref()
        .ok_or("tile origin missing")?
        .origin;
    let mut compared = current;
    compared.buildable = origin.buildable;
    compared.advanced = origin.advanced;
    if compared != origin {
        return Err("tile restore changes route/height options".into());
    }
    current.buildable = origin.buildable;
    current.advanced = origin.advanced;
    crate::tile_options::rewrite_zero_dirty_routes(tile, current, false)
}

#[derive(Default, Debug)]
pub(crate) struct State {
    /// [STUB RewriteTileOptions] A Buff restores the cell it actually changed,
    /// including after its owner moves and the finish event has no tile input.
    pub tiles: std::collections::BTreeMap<crate::buff::BuffUid, crate::data::Cell>,
    pub ranges: std::collections::BTreeMap<crate::buff::BuffUid,Vec<(crate::data::Cell,i64,i64)>>,
}

/// [STUB PassiveBuffAbility/TriggerEnemySkill] Install complete ordinary
/// skill handles before the legacy passive validator inspects their names.
pub(crate) fn bind_skill_handles(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) -> std::collections::BTreeSet<String> {
    let names = skill_dependencies(t, p);
    let mut paths = std::collections::BTreeSet::new();
    for object in crate::enemy_skill_objects::catalog()
        .enemies
        .get(&t.prefab)
        .into_iter()
        .flatten()
    {
        if !p.at(&object.path).any(|c| {
            matches!(
                c.class.as_str(),
                "MeleeAttack" | "MultiMeleeAttack" | "RangedAttack" | "MultiRangedAttack" | "AnimatedActionToOwnerAbility" | "AnimatedActionToTargetAbility"
            )
        }) {
            continue;
        }
        if !names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&object.skill_key))
        {
            continue;
        }
        let Some(row) = t.skills_raw.iter().find(|row| {
            row["prefabKey"]
                .as_str()
                .is_some_and(|key| key.eq_ignore_ascii_case(&object.skill_key))
        }) else {
            continue;
        };
        if let Ok(plan) = crate::enemy_casting_buff::compile_skill(t, row, object) {
            if !out.abilities.iter().any(|a| {
                a.path == plan.path && matches!(a.kind, crate::component::CKind::SkillCast { .. })
            }) {
                out.abilities.push(crate::enemy_casting_buff::component(
                    &plan,
                    plan.family_mask,
                ));
            }
            paths.insert(plan.path);
        }
    }
    paths
}
/// [STUB PassiveBuffAbility/SwitchMode] Modern ordinary casts own their
/// complete mode selectors and hit payload. Bind their passive switches on
/// the same component attach path without asking the old single-hit profile
/// to impersonate a MultiRangedAttack.
pub(crate) fn bind_mode_passives(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) -> std::collections::BTreeSet<String> {
    use crate::component::{CAbility, CKind};
    let mut paths = std::collections::BTreeSet::new();
    for ability in p.comps.iter().filter(|a| a.class == "PassiveBuffAbility") {
        let board = crate::enemy_casting_buff::board(t, &ability.path);
        let bb = |k: &str| {
            board
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(k))
                .map(|(_, v)| *v)
        };
        let _strings = crate::component::AbilityBbStr::set(
            crate::enemy_casting_buff::board_strings(t, &ability.path),
        );
        let buffs = ability
            .buffs
            .get("_buffs")
            .into_iter()
            .flatten()
            .map(|b| crate::component::bind_buff(b, &bb, true, true))
            .filter_map(Result::transpose)
            .collect::<Result<Vec<_>, _>>();
        let Ok(buffs) = buffs else {
            continue;
        };
        let mut targets = Vec::new();
        for b in &buffs {
            if let Some(g) = &b.graph {
                g.switch_modes(&mut targets);
            }
        }
        let modern = |mode: u8| {
            p.mode_attacks.get(mode as usize).and_then(Option::as_ref).is_some_and(|attack|attack.class=="MultiRangedAttack"&&out.abilities.iter().any(|a|a.path==attack.path&&matches!(&a.kind,CKind::CastingComponent{plan}if plan.enabled&&plan.attack_triggered)))
        };
        if !targets.iter().any(|&m| modern(m)) || targets.iter().any(|&m| m != 0 && !modern(m)) {
            continue;
        }
        let selector = if ability.opts.get("_selector").is_some_and(|value|!value.is_null()) {
            match crate::selector_runtime::compile_selector(p, ability, &bb) {
                Ok(s) => Some(std::sync::Arc::new(s)),
                Err(_) => continue,
            }
        } else {
            None
        };
        // This subtype has no additional same-object behaviour to discard.
        if p.at(&ability.path)
            .any(|c| !matches!(c.class.as_str(), "PassiveBuffAbility" | "Talent"))
        {
            continue;
        }
        let roots = p
            .comps
            .iter()
            .find(|c| c.kind == "unit")
            .and_then(|c| c.opts.get("_modes"))
            .and_then(|v| v.as_array());
        let mode = roots
            .and_then(|roots| {
                roots.iter().position(|root| {
                    root["$ref"]
                        .as_str()
                        .and_then(|r| r.rsplit_once('#'))
                        .is_some_and(|(root, _)| {
                            ability.path == root || ability.path.starts_with(&format!("{root}/"))
                        })
                })
            })
            .map(|i| i as u8);
        out.abilities.push(CAbility {
            skill_inactive: false,
            toggle_group: None,
            alias: ability.alias.clone().unwrap_or_default(),
            selector,
            path: ability.path.clone(),
            class: ability.class.clone(),
            kind: CKind::Passive { buffs },
            talent: true,
            mode,
        });
        if let Some(talent) = p
            .comps
            .iter()
            .filter(|c| {
                c.kind == "talent"
                    && (ability.path == c.path || ability.path.starts_with(&format!("{}/", c.path)))
            })
            .max_by_key(|c| c.path.len())
        {
            let name = talent.opt_str("_overwriteTalentKey");
            let name = if name.is_empty() {
                talent.path.rsplit('/').next().unwrap_or("")
            } else {
                name
            };
            out.owned_families.insert(name.to_ascii_lowercase());
            out.consumed_keys.extend(
                t.talent_bb
                    .iter()
                    .filter(|(key, _, _)| {
                        key.to_ascii_lowercase()
                            .starts_with(&format!("{}.", name.to_ascii_lowercase()))
                    })
                    .map(|(key, _, _)| key.clone()),
            );
        }
        paths.insert(ability.path.clone());
    }
    paths
}
/// Retire only the old class-only skill diagnostic after its real producer
/// succeeded. Other payload refusals remain visible.
pub(crate) fn finish_preparation(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) {
    use crate::component::CKind;
    let mut old = Vec::new();
    for ability in &out.abilities {
        if matches!(ability.kind, CKind::SkillCast { .. })
            && matches!(
                ability.class.as_str(),
                "MeleeAttack" | "MultiMeleeAttack" | "RangedAttack" | "MultiRangedAttack" | "AnimatedActionToOwnerAbility"
            )
        {
            if let Ok(plan) = crate::enemy_casting_buff::compile_component(t, &ability.path) {
                old.push(format!(
                    "{}:EnemySkill ({} on the skill object)",
                    plan.path, plan.class
                ));
            }
        }
    }
    out.refused.retain(|r| !old.contains(r));
    for ability in &out.abilities {
        if let CKind::CastingComponent { plan } = &ability.kind {
            if plan.class == "MultiRangedAttack" && plan.enabled && plan.attack_triggered {
                if let Some(mode) = ability.mode {
                    if out.attack_modes.is_empty() {
                        out.attack_modes.resize(p.mode_attacks.len(), None);
                        if let Some(base) = out.attack_modes.first_mut() {
                            *base = Some((out.attack_extra_hits, out.attack_split));
                        }
                    }
                    if let Some(slot) = out.attack_modes.get_mut(mode as usize) {
                        *slot = Some((0, false));
                    }
                }
            }
        }
    }
}
