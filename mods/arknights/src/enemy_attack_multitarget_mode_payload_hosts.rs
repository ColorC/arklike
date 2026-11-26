//! [STUB Talent.GenerateAttackBlackboard/AbilityStandard.UpdateTargets]
//! Literal target caps follow the actual attack selector and attached mode.
use crate::{
    component::CompPlan,
    data::EnemyTemplate,
    prefab::{Comp, EnemyPrefab},
};
fn family(c: &Comp) -> &str {
    let k = c.opt_str("_overwriteTalentKey");
    if k.is_empty() {
        c.path.rsplit('/').next().unwrap_or("")
    } else {
        k
    }
}
pub(crate) fn projected<'a>(
    t: &'a EnemyTemplate,
    p: &EnemyPrefab,
    mode: usize,
    key: &str,
) -> Option<&'a (String, f64, Option<String>)> {
    p.comps
        .iter()
        .filter(|c| {
            c.kind == "talent"
                && crate::enemy_element_attack_payload_hosts::talent_in_mode(p, c, mode)
        })
        .find_map(|c| {
            let want = format!("{}.attack@{key}", family(c));
            t.talent_bb
                .iter()
                .find(|(k, _, _)| k.eq_ignore_ascii_case(&want))
        })
        .or_else(|| {
            // [STUB AttackParam] The table's attack-parameter payload also
            // supplies a real attack selector when the sparse prefab has no
            // Talent carrier. Do not create a fake Talent or leak a carrier
            // from another mode (e.g. a final-form-only parameter).
            if p.comps
                .iter()
                .any(|c| c.kind == "talent" && family(c).eq_ignore_ascii_case("AttackParam"))
            {
                return None;
            }
            let want = format!("AttackParam.attack@{key}");
            t.talent_bb
                .iter()
                .find(|(k, _, _)| k.eq_ignore_ascii_case(&want))
        })
}
/// [STUB EmptyAbility] Named Attack/Combat data carriers supply their literal
/// slot operands. Only a matching real slot and empty carrier admit this board.
pub(crate) fn slot_key<'a>(
    t: &'a EnemyTemplate,
    p: &EnemyPrefab,
    path: &str,
    key: &str,
) -> Option<&'a (String, f64, Option<String>)> {
    let name = path.rsplit('/').next()?;
    let mode = p
        .comps
        .iter()
        .find(|c| c.kind == "unit")?
        .opts
        .get("_modes")?
        .as_array()?
        .iter()
        .position(|r| {
            r["$ref"]
                .as_str()
                .and_then(|r| r.rsplit_once('#'))
                .is_some_and(|(m, _)| path.starts_with(&format!("{m}/")))
        })?;
    let c = p.comps.iter().find(|c| {
        c.kind == "talent"
            && crate::enemy_element_attack_payload_hosts::talent_in_mode(p, c, mode)
            && family(c).eq_ignore_ascii_case(name)
            && p.at(&c.path).any(|a| a.class == "EmptyAbility")
    })?;
    let want = format!("{}.{key}", family(c));
    t.talent_bb
        .iter()
        .find(|(k, _, _)| k.eq_ignore_ascii_case(&want))
}
pub(crate) fn bind_targets(t: &EnemyTemplate, p: &EnemyPrefab, out: &mut CompPlan) {
    let original = match crate::enemy_casting_buff::with_fields(p, &t.prefab) {
        Ok(p) => p,
        Err(e) => {
            out.refused.push(e);
            return;
        }
    };
    let p = &original;
    let modes = p
        .comps
        .iter()
        .find(|c| c.kind == "unit")
        .and_then(|c| c.opts.get("_modes"))
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|r| r["$ref"].as_str()?.rsplit_once('#').map(|r| r.0))
        .collect::<Vec<_>>();
    for a in p.comps.iter().filter(|c| {
        matches!(
            c.class.as_str(),
            "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "MultiRangedAttack" | "DuoRangedAttack"
        )
    }) {
        let Some(mode) = modes
            .iter()
            .position(|m| a.path.starts_with(&format!("{m}/")))
        else {
            continue;
        };
        let Some(m) = p.at(modes[mode]).find(|c| c.kind == "mode") else {
            continue;
        };
        if !["_attack", "_combat"].iter().any(|k| {
            m.opts
                .get(*k)
                .and_then(|v| v["$ref"].as_str())
                .and_then(|r| r.rsplit_once('#'))
                .is_some_and(|(r, _)| a.path == r || a.path.starts_with(&format!("{r}/")))
        }) {
            continue;
        }
        let reads = std::cell::RefCell::new(Vec::new());
        let bb = |key: &str| {
            let r = projected(t, p, mode, key)?;
            reads.borrow_mut().push(r.0.clone());
            Some(r.1)
        };
        match crate::enemy_mode_selectors::attack_targets(p, &a.path, &bb) {
            Ok(targets) => {
                let targets = if targets.is_none() && a.opt_i64("_selectTargetSource") == 1 {
                    // [STUB AbstractBasicAttack] A named attack carrier may set the cap
                    // while the attack itself inherits its mode's actual trigger selector.
                    let own = p.comps.iter().find(|c| {
                        c.kind == "talent"
                            && family(c)
                                .eq_ignore_ascii_case(a.path.rsplit('/').next().unwrap_or(""))
                    });
                    if let Some(row) = own.and_then(|c| {
                        t.talent_bb.iter().find(|(k, _, _)| {
                            k.eq_ignore_ascii_case(&format!("{}.attack@max_target", family(c)))
                        })
                    }) {
                        match crate::enemy_aura_runtime::mode_selector(p, modes[mode], &bb) {
                            Ok(Some(mut selector)) => {
                                selector.max = row.1.max(0.).floor() as usize;
                                reads.borrow_mut().push(row.0.clone());
                                Some(crate::enemy_mode_selectors::AttackTargets {
                                    targets: crate::replacement::TargetSpec {
                                        source: 1,
                                        selector: Some(std::sync::Arc::new(selector)),
                                        always_include: a.opt_i64("_alwaysIncludeTarget") != 0,
                                        allow_no_target: a.opt_i64("_allowNoTarget") != 0,
                                    },
                                    include_first: false,
                                    duo_repeat_last: false,
                                })
                            }
                            _ => None,
                        }
                    } else {
                        None
                    }
                } else {
                    targets
                };
                if let Some(targets) = targets {
                    out.attack_slot_targets.insert(a.path.clone(), targets);
                }
                out.consumed_keys.extend(reads.into_inner());
            }
            Err(why) => {
                out.refused_attacks.insert(a.path.clone(), why);
                continue;
            }
        }
        // A damage attachment consumes its scale as a separate magical packet.
        // It must never also multiply the primary physical attack.
        if a.buffs.get("_activeBuffs").is_none_or(|b| b.is_empty()) {
            if let Some(row) = slot_key(t, p, &a.path, a.opt_str("_atkScaleKey")) {
                if row.1.is_finite() && row.1 >= 0. {
                    for combat in [false, true] {
                        let k = if combat { "_combat" } else { "_attack" };
                        if m.opts
                            .get(k)
                            .and_then(|v| v["$ref"].as_str())
                            .and_then(|r| r.rsplit_once('#'))
                            .is_some_and(|(r, _)| r == a.path)
                        {
                            out.attack_literal_scales.insert(
                                (mode as u8, combat),
                                crate::fp::Fp::from_data(a.opt_f64("_atkScale") * row.1),
                            );
                            out.consumed_keys.insert(row.0.clone());
                        }
                    }
                } else {
                    out.refused_attacks
                        .insert(a.path.clone(), "invalid literal attack scale".into());
                }
            }
        }
    }
}

pub(crate) fn merge_fields(fields: &mut crate::enemy_casting_buff::FieldFile) {
    let incoming: crate::enemy_casting_buff::FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_attack_multitarget_mode_payload_hosts_fields.json"))
    .expect("attack target operands");
    for (key, clips) in incoming.animations {
        fields.animations.entry(key).or_default().extend(clips);
    }
    for (key, rows) in incoming.enemies {
        let current = fields.enemies.entry(key).or_default();
        for row in rows {
            if let Some(old) = current
                .iter_mut()
                .find(|r| r.component_index == row.component_index)
            {
                assert_eq!((&old.path, &old.class), (&row.path, &row.class));
                old.opts.extend(row.opts);
            } else {
                current.push(row);
            }
        }
    }
}

pub(crate) fn global_buff_range(pc: Option<&crate::selector_runtime::PostClass>) -> Option<&str> {
    use crate::selector_runtime::PostClass;
    match pc? {
        PostClass::GlobalBuffRange { key } => Some(key),
        PostClass::TargetRules { base, .. } | PostClass::WithProfession { base, .. } => {
            global_buff_range(base.as_deref())
        }
        _ => None,
    }
}

/// Only installed cast producers can account their during-cast operands.
pub(crate) fn finish(t: &EnemyTemplate, p: &EnemyPrefab, out: &mut CompPlan) {
    let mut paths = std::collections::BTreeSet::new();
    for a in &out.abilities {
        if let crate::component::CKind::CastingComponent { plan } = &a.kind {
            if !plan.during.is_empty() {
                paths.insert((plan.mode.unwrap_or(0) as usize, a.path.clone()));
            }
        }
    }
    // Native ordinary slots dispatch the same during-cast Host via comp_cast_event.
    for (mode, m) in crate::enemy_sm::modes_of(&t.prefab).iter().enumerate() {
        for slot in [m.attack.as_ref(), m.combat_own.as_ref()]
            .into_iter()
            .flatten()
        {
            if slot.timing.is_some()
                && !matches!(slot.kind, crate::enemy_sm::SlotKind::Refused(_))
                && !out.refused_attacks.contains_key(&slot.path)
            {
                paths.insert((mode, slot.path.clone()));
            }
        }
    }
    for (mode, path) in paths {
        let reads = std::cell::RefCell::new(Vec::new());
        let bb = |key: &str| {
            let r = projected(t, p, mode, key)?;
            reads.borrow_mut().push(r.0.clone());
            Some(r.1)
        };
        if crate::enemy_casting_buff::compile(p, &path, &bb).is_ok() {
            out.consumed_keys.extend(reads.into_inner());
        }
    }
}

/// [STUB AbilitySelectableGroup] A mode-owned OR trigger with authored
/// selector configs uses the existing literal group dispatcher.
pub(crate) fn ordinary_candidate(p: &EnemyPrefab, c: &Comp) -> bool {
    if column_selector(p, c).is_some() {
        return true;
    }
    let multi = c.class == "MultiMeleeAttack";
    if !multi
        && (c.class != "AbilitySelectableGroup"
            || !p.at(&c.path).any(|c| c.class == "GroupTrigger")
            || c.opts
                .get("_abilityConfigs")
                .and_then(|v| v.as_array())
                .is_none())
    {
        return false;
    }
    let Some(key) = c.path.split('/').next() else {
        return false;
    };
    let native = crate::enemy_sm::modes_of(key);
    let Some(modes) = p
        .comps
        .iter()
        .find(|c| c.kind == "unit")
        .and_then(|c| c.opts.get("_modes"))
        .and_then(|v| v.as_array())
    else {
        return false;
    };
    modes.iter().enumerate().any(|(i, r)| {
        let Some((path, _)) = r["$ref"].as_str().and_then(|r| r.rsplit_once('#')) else {
            return false;
        };
        p.at(path).find(|m| m.class == "UnitMode").is_some_and(|m| {
            [("_attack", false), ("_combat", true)]
                .iter()
                .any(|(key, combat)| {
                    m.opts
                        .get(*key)
                        .and_then(|v| v["$ref"].as_str())
                        .and_then(|r| r.rsplit_once('#'))
                        .is_some_and(|(path, _)| path == c.path)
                        && native
                            .get(i)
                            .and_then(|m| {
                                if *combat {
                                    m.combat_own.as_ref()
                                } else {
                                    m.attack.as_ref()
                                }
                            })
                            .is_none_or(|slot| {
                                matches!(slot.kind, crate::enemy_sm::SlotKind::Refused(_))
                                    || multi && slot.timing.is_none()
                            })
                })
        })
    })
}

#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub caps: Vec<(crate::world::Uid, crate::buff::BuffUid, Cap, usize)>,
    pub column_selectors: std::collections::BTreeMap<
        (usize, String),
        std::sync::Arc<crate::selector_runtime::SelectorSpec>,
    >,
    pub plans: std::collections::BTreeMap<
        (usize, String, i64),
        std::sync::Arc<crate::enemy_casting_buff::Plan>,
    >,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cap {
    Tiles(i64),
    Skill(String),
}
pub(crate) fn literal_count(value: Option<f64>) -> Result<usize, String> {
    let v = value.ok_or("target count missing")?;
    if !v.is_finite() || v < 0. || v.fract() != 0. || v > u32::MAX as f64 {
        return Err("target count invalid".into());
    }
    Ok(v as usize)
}
fn mode_index(p: &EnemyPrefab, path: &str) -> Option<usize> {
    p.comps
        .iter()
        .find(|c| c.kind == "unit")?
        .opts
        .get("_modes")?
        .as_array()?
        .iter()
        .position(|r| {
            r["$ref"]
                .as_str()
                .and_then(|r| r.rsplit_once('#'))
                .is_some_and(|(m, _)| path.starts_with(&format!("{m}/")))
        })
}
pub(crate) fn column_selector<'a>(p: &'a EnemyPrefab, a: &'a Comp) -> Option<&'a Comp> {
    if a.class != "ProjectileToTileAbility" {
        return None;
    }
    let (path, class) = a.opts.get("_selector")?["$ref"]
        .as_str()?
        .rsplit_once('#')?;
    p.at(path)
        .find(|c| c.class == class && class == "SmdeerTileSelector")
}
/// [STUB SmdeerTileSelector/SmdeerAttackHitBehaviour] Handbook: ice deals
/// physical damage to the entire chosen column; Madness.attack@max_cnt is
/// the initial column cap. The shell's zero scale is not its child damage.
pub(crate) fn column_plan(
    t: &EnemyTemplate,
    p: &EnemyPrefab,
    a: &Comp,
    _bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Option<crate::enemy_casting_tile::Plan>, String> {
    let Some(s) = column_selector(p, a) else {
        return Ok(None);
    };
    if s.opt_i64("_selectorIsTile") != 0
        || s.opt_i64("_useValidate") != 0
        || s.opt_i64("_filterType") != 0
        || s.opt_i64("_limitTargetNum") != 1
    {
        return Err("SmdeerTileSelector branch unsupported".into());
    }
    for key in [
        "_fixedDistance",
        "_needProfessionMask",
        "_checkUnitType",
        "_excludeAllCharacter",
        "_excludeOwnerRootTile",
        "_ignoreHitRange",
        "_useValidate",
        "_selectorIsTile",
    ] {
        if s.opt_i64(key) != 0 {
            return Err(format!("column selector {key} unsupported"));
        }
    }
    for key in [
        "checkBuildableOrPassable",
        "checkExtraBuildableCheckers",
        "checkHeightType",
        "checkTileMode",
        "checkTileMoveCost",
        "checkTileTypes",
        "checkTileHidden",
    ] {
        if s.opts.get("_options").and_then(|v| v[key].as_i64()) != Some(0) {
            return Err(format!("column tile option {key} unsupported/missing"));
        }
    }
    if s.opt_i64("_alwaysRandomInTheEnd") != 1
        || s.opt_i64("_targetSide") != 2
        || s.opt_i64("_targetMotion") != 3
        || s.opt_i64("_targetCategory") != 1
    {
        return Err("column selector target variant unsupported".into());
    }
    crate::selector_runtime::compile_selector(p, s, &|_| None)?; // validate the real entity selector before installing its Host
    let mode = mode_index(p, &a.path).ok_or("column attack mode missing")?;
    let row = projected(t, p, mode, "max_cnt").ok_or("column attack max_cnt missing")?;
    let max = literal_count(Some(row.1))?;
    let entries: serde_json::Value =
        serde_json::from_str(crate::rule_data_str!("enemy_attack_column_projectiles.json"))
            .expect("column projectile fields");
    let shell = entries[a.opt_str("_projectileKey")]
        .as_array()
        .ok_or("column projectile missing")?;
    let find = |class: &str| {
        shell
            .iter()
            .find(|c| c["class"] == class)
            .map(|c| &c["fields"])
    };
    let movement = find("FarthestPointMovement").ok_or("column movement missing")?;
    let simple = find("SimpleProjectile").ok_or("column lifetime missing")?;
    let hit = find("SmdeerAttackHitBehaviour").ok_or("column hit behaviour missing")?;
    let child = entries[hit["_projectileKey"]
        .as_str()
        .ok_or("column child key missing")?]
    .as_array()
    .ok_or("column child missing")?;
    let child_simple = &child
        .iter()
        .find(|c| c["class"] == "SimpleProjectile")
        .ok_or("column child lifetime missing")?["fields"];
    let scalar = |v: &serde_json::Value, k: &str| {
        v[k].as_f64()
            .filter(|v| v.is_finite() && *v > 0.)
            .map(crate::fp::Fp::from_data)
            .ok_or_else(|| format!("column {k} missing/invalid"))
    };
    use crate::enemy_casting_tile::{Delivery, Plan, Selector};
    let plan = Plan {
        selector_prefab: std::sync::Arc::new(p.clone()),
        path: a.path.clone(),
        class: a.class.clone(),
        selector: Selector {
            self_tile: false,
            reference: format!("{}#{}", s.path, s.class),
            root: true,
            filter_type: 0,
            filter: crate::component::TargetFilter {
                same_side: false,
                side_any: false,
                motion: 3,
                category: 1,
                tf: false,
                atf: false,
             selective: None, },
            height: None,
            max,
            duplicates: false,
            camouflage: false,
            ground_first: false,
            profession: 0,
            buff_key: String::new(),
            exclude_buff: false,
            prefer_blocker: false,
            owner_buffs: vec![],
        },
        launch_delay: crate::fp::Fp::ZERO,
        repeat_delta: crate::fp::Fp::ZERO,
        launches: 1,
        one_by_one: false,
        deliveries: vec![Delivery::Column {
            speed: scalar(movement, "_speed")?,
            life: scalar(simple, "_lifeTime")?,
            child: Box::new(Delivery::Impact {
                speed: crate::fp::Fp::ZERO,
                life: scalar(child_simple, "_lifeTime")?,
                stop_source: child_simple["_stopWhenSourceInvalid"]
                    .as_i64()
                    .ok_or("column child stop flag missing")?
                    != 0,
                force_reach: true,
                cross: false,
                burn: None,
                pollution: None,
            }),
        }],
        dtype: crate::data::DamageType::Physical,
        atk_scale: crate::fp::Fp::ONE,
        ep_ratio: crate::fp::Fp::ZERO,
        active: vec![],
        tile_actions: vec![],
        listener: None,
        wait_projectile: false,
        handled_buff_keys: vec![],
        handled_paths: vec![],
    };
    Ok(Some(plan))
}
pub(crate) fn column_keys(
    t: &EnemyTemplate,
    p: &EnemyPrefab,
    plan: &crate::enemy_casting_buff::Plan,
) -> Vec<String> {
    if plan
        .tile
        .as_ref()
        .is_none_or(|t| !t.selector.reference.ends_with("#SmdeerTileSelector"))
    {
        return vec![];
    }
    mode_index(p, &plan.path)
        .and_then(|m| projected(t, p, m, "max_cnt"))
        .map(|r| vec![r.0.clone()])
        .unwrap_or_default()
}
