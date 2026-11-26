//! [STUB UnitMode/AuraAbility] Shared authored mode inputs and literal hosts.
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};
#[derive(Deserialize)]
struct Inputs {
    validators: BTreeMap<String, BTreeMap<String, Value>>,
    grids: BTreeMap<String, Vec<(i32, i32)>>,
    skill_modes: BTreeMap<String, Vec<u8>>,
    skill_stems: BTreeMap<String, Vec<String>>,
    unit_modes: BTreeMap<String, Vec<String>>,
}
fn inputs() -> &'static Inputs {
    static D: OnceLock<Inputs> = OnceLock::new();
    D.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("operator_mode_aura.json"))
            .expect("operator mode aura inputs")
    })
}
/// `mode` is entered by a skill of `c` other than the equipped one
/// (`skill_modes`, by the level's prefabId) and not by the equipped one.
pub(crate) fn mode_of_other_skill(data: &crate::data::GameData, c: &Value, sc: &crate::snapshot::SquadChar, mode: u8) -> bool {
    let claims = |id: &str| {
        data.skill_table[id]["levels"][sc.main_skill_lvl.saturating_sub(1)]["prefabId"].as_str()
            .and_then(|p| inputs().skill_modes.get(p))
            .is_some_and(|ms| ms.contains(&mode))
    };
    let mut other = false;
    for (i, s) in c["skills"].as_array().into_iter().flatten().enumerate() {
        let Some(id) = s["skillId"].as_str() else { continue };
        if claims(id) {
            if i == sc.skill_index {
                return false;
            }
            other = true;
        }
    }
    other
}
pub(crate) fn validator_fields(
    c: &crate::prefab::Comp,
) -> Option<&'static BTreeMap<String, Value>> {
    inputs().validators.get(&format!("{}#{}", c.path, c.class))
}
pub(crate) fn fixed_grid(id: &str) -> Option<&'static Vec<(i32, i32)>> {
    inputs().grids.get(id)
}
pub(crate) fn mode_count(id: &str) -> Option<usize> {
    inputs().unit_modes.get(id).map(Vec::len)
}
pub(crate) fn channel_grid(id: &str, mode: u8) -> Option<&'static Vec<(i32, i32)>> {
    let comps = crate::opcomp::traits_data()
        .mode_general
        .get(id)?
        .get(&mode)?;
    let range = comps.iter().find(|c| c.class == "ConstBoxRange")?;
    fixed_grid(range.opt_str("_rangeId"))
}

/// [STUB bgsnow_t_2] Token's complete selected module description/blackboard.
pub(crate) fn typewriter_token(c: &Value) -> Option<crate::equipment_token_hosts::Effect> {
    let b = crate::skill::blackboard(&c["blackboard"]);
    let text = crate::skill::render(
        c["upgradeDescription"]
            .as_str()
            .or_else(|| c["description"].as_str())?,
        &b,
    )
    .0;
    if !text.contains("打字机")
        || !text.contains("防御力下降")
        || !text.contains("周围八格")
        || b.len() != 3
    {
        return None;
    }
    Some(crate::equipment_token_hosts::Effect::TypewriterArmor {
        far: crate::fp::Fp::from_data(*b.get("bgsnow_token[def_down]_1.def")?),
        near: crate::fp::Fp::from_data(*b.get("bgsnow_token[def_down]_2.def")?),
        duration: crate::fp::Fp::from_data(*b.get("duration")?),
    })
}

/// [STUB ascln_e_003_t_1] "拥有该效果的敌人被击倒时回复生命".
pub(crate) fn dot_death_recovery(p: &crate::talent_passive_buff::Plan) -> Option<crate::fp::Fp> {
    (p.kind == crate::talent_passive_buff::Kind::AttackStackDot
        && p.bb.len() == 6
        && [
            "move_speed",
            "atk_ratio",
            "max_stack_cnt",
            "debuff_duration",
            "interval",
        ]
        .iter()
        .all(|k| p.bb.contains_key(*k)))
    .then(|| p.bb.get("hp_ratio").copied())
    .flatten()
}

/// [STUB UnitMode._SetAbilityDataAndAttachIfNeed] An authored carrier may
/// already be consumed by a complete literal skill host. Validate every mode,
/// including unselected skills; only delegate the exact carried effect. This
/// prevents native and literal paths from applying the same effect twice.
pub(crate) fn general(
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    selected: Option<&crate::skill::SkillDef>,
    mode: u8,
    comps: &[crate::prefab::Comp],
) -> Option<Result<crate::opcomp::GeneralPlan, String>> {
    let empty = || {
        Ok(crate::opcomp::GeneralPlan {
            abilities: vec![],
            controlled_marks: vec![],
        })
    };
    if crate::module_runtime_wave53_modes::fixed(c,sc,comps)||crate::module_runtime_skill_modes::fixed_general(data,c,sc,comps)
        || c["skills"].as_array().into_iter().flatten().filter_map(|s|s["skillId"].as_str()).any(|id|
            crate::skill::compile_for(&data.skill_table,id,sc.main_skill_lvl,Some(&sc.char_id))
                .filter(|s|s.refusal.is_none()).and_then(|s|s.prefab)
                .is_some_and(|p|crate::module_runtime_skill_modes::delegate(&p,comps,""))) {
        return Some(empty());
    }
    // [STUB AtkToHpRecovery] Bard's full trait is continuous regeneration,
    // including heal-free recipients. Its ordinary trait consumer replaces
    // the rate for each selected skill, and removes it on departure.
    let bard =
        crate::trait_support::compile(c, sc.evolve_phase as i64, sc.level, sc.potential_rank)
            .is_some_and(|p| p.kind == crate::trait_support::Kind::Bard);
    if bard
        && shape(comps, &["atk_to_hp_recovery", "empty"], None)
        && comps.iter().any(|a| a.class == "AuraAbility")
    {
        return Some(empty());
    }
    for (index, entry) in c["skills"].as_array().into_iter().flatten().enumerate() {
        let Some(id) = entry["skillId"].as_str() else {
            continue;
        };
        let lv = &data.skill_table[id]["levels"][sc.main_skill_lvl.saturating_sub(1)];
        let Some(prefab) = lv["prefabId"].as_str() else {
            continue;
        };
        if !inputs()
            .skill_modes
            .get(prefab)
            .is_some_and(|ms| ms.contains(&mode))
        {
            continue;
        }
        let def = selected.filter(|s| s.skill_id == id).cloned().or_else(|| {
            crate::skill::compile_for(&data.skill_table, id, sc.main_skill_lvl, Some(&sc.char_id))
        });
        let Some(def) = def.filter(|s| s.refusal.is_none() && s.text_unresolved.is_empty()) else {
            continue;
        };
        let Some(p) = def.prefab.as_ref() else {
            continue;
        };
        let Some(stems) = inputs().skill_stems.get(prefab) else {
            continue;
        };
        if stems
            .iter()
            .any(|stem| shape(comps, &["[token_trigger]", "[tokeneff]"], Some(stem)))
            && comps
                .iter()
                .any(|a| a.class == "TokenOrHostTargetValidator")
        {
            let mut choice = sc.clone();
            choice.skill_index = index;
            if same_skill_token(data, c, &choice) {
                return Some(empty());
            }
            return Some(Err(
                "same-skill token selected candidate did not bind".into()
            ));
        }
        if stems.iter().any(|stem|crate::module_runtime_skill_modes::delegate(p,comps,stem)) {
            return Some(empty());
        }
        let Some(allowed) = contract(p) else { continue };
        if !stems.iter().any(|stem| shape(comps, allowed, Some(stem))) {
            continue;
        }
        return Some(empty());
    }
    None
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn a_mode_of_the_unequipped_skill_is_not_entered() {
        // char_1021_kroos2: mode 2 (S2 [warming]) belongs to skchr_kroos2_2.
        let root = crate::default_gamedata(&crate::repo_root());
        if !root.join("excel/skill_table.json").is_file() {
            return;
        }
        let data = crate::data::GameData::load(&root).expect("gamedata");
        let c = &data.character_table["char_1021_kroos2"];
        let sc = |skill_index: usize| -> crate::snapshot::SquadChar {
            serde_json::from_value(serde_json::json!({"charId": "char_1021_kroos2", "evolvePhase": 1, "level": 1, "mainSkillLvl": 4, "skillIndex": skill_index})).unwrap()
        };
        // S1 equipped: mode 2 is never entered, its refusal is skipped.
        assert!(mode_of_other_skill(&data, c, &sc(0), 2));
        // S2 equipped (counterexample): the mode is entered, the refusal stands.
        assert!(!mode_of_other_skill(&data, c, &sc(1), 2));
        assert!(!mode_of_other_skill(&data, c, &sc(0), 0));
    }
    #[test]
    fn unknown_carrier_or_template_is_not_delegated() {
        let mut a = crate::prefab::Comp {
            kind: "ability".into(),
            class: "AuraAbility".into(),
            ..Default::default()
        };
        a.buffs.insert(
            "_buffs".into(),
            vec![crate::prefab::PrefabBuff {
                template: "test[unknown]".into(),
                ..Default::default()
            }],
        );
        assert!(!shape(&[a.clone()], &["[aura]"], Some("test")));
        a.buffs.get_mut("_buffs").unwrap()[0].template = "test[aura]".into();
        assert!(shape(&[a.clone()], &["[aura]"], Some("test")));
        a.class = "UnknownAbility".into();
        assert!(!shape(&[a], &["[aura]"], Some("test")));
    }
    #[test]
    fn fixed_grid_is_the_authored_directional_asset() {
        assert_eq!(fixed_grid("1-1"), Some(&vec![(0, 0), (0, 1)]));
        assert!(fixed_grid("missing").is_none());
    }
}

fn same_skill_token(
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
) -> bool {
    c["talents"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .any(|(i, t)| {
            let Some(v) = crate::optalent::active_candidate(
                t,
                sc.evolve_phase as i64,
                sc.level,
                sc.potential_rank,
            ) else {
                return false;
            };
            let crate::opcomp::Route::PassiveText(mut p) =
                crate::opcomp::route(v, &sc.char_id, i, None)
            else {
                return false;
            };
            crate::talent_passive_buff::bind(&mut p, c, sc, data).is_ok()
                && p.token
                    .as_ref()
                    .and_then(|p| p.bound.as_ref())
                    .is_some_and(|p| p.same_skill.is_some())
        })
}

/// [STUB UnitMode.OnActivate/OnInactivate] Literal effects keep the actual
/// authored mode lifecycle too. Their typed consumers own the effects; no
/// duplicate native Buff copy is attached by this adapter.
pub(crate) fn bind_modes(
    skill: &mut crate::skill::SkillDef,
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
) {
    let Some(p) = skill.prefab.as_ref() else {
        return;
    };
    let lv = &data.skill_table[&skill.skill_id]["levels"][sc.main_skill_lvl.saturating_sub(1)];
    let Some(key) = lv["prefabId"].as_str() else {
        return;
    };
    let Some(indices) = inputs().skill_modes.get(key) else {
        return;
    };
    let Some(stems) = inputs().skill_stems.get(key) else {
        return;
    };
    let Some(general) = crate::opcomp::traits_data().mode_general.get(&sc.char_id) else {
        return;
    };
    let bard =
        crate::trait_support::compile(c, sc.evolve_phase as i64, sc.level, sc.potential_rank)
            .is_some_and(|p| p.kind == crate::trait_support::Kind::Bard);
    let mut modes = general
        .iter()
        .filter(|(m, comps)| {
            **m > 0
                && indices.contains(m)
                && (bard && shape(comps, &["atk_to_hp_recovery", "empty"], None)
                    || contract(p).is_some_and(|allowed| {
                        stems.iter().any(|s| shape(comps, allowed, Some(s)))
                    })
                    || stems
                        .iter()
                        .any(|s| shape(comps, &["[token_trigger]", "[tokeneff]"], Some(s)))
                        && same_skill_token(data, c, sc))
        })
        .map(|(m, _)| *m)
        .collect::<Vec<_>>();
    modes.sort();
    modes.dedup();
    let route = match modes.as_slice() {
        [m] => Some((*m, None)),
        [a, b]
            if p.other_ak
                .as_ref()
                .and_then(|p| p.modes.as_ref())
                .is_some_and(|p| p.kind == crate::prefab_other_ak_modes::Kind::ChargedRamp) =>
        {
            Some((*a, Some(*b)))
        }
        _ => None,
    };
    let token_mode = route
        .and_then(|(mode, _)| general.get(&mode))
        .filter(|cs| cs.iter().any(|c| c.class == "TokenOrHostTargetValidator"))
        .and_then(|cs| {
            let mut values = cs
                .iter()
                .flat_map(|c| c.buffs.values().flatten())
                .filter(|b| b.template == "switch_mode")
                .flat_map(|b| b.bb.iter())
                .filter_map(|(k, v, _)| {
                    (k.eq_ignore_ascii_case("mode")
                        && v.is_finite()
                        && v.fract() == 0.
                        && *v >= 0.
                        && *v <= 255.)
                        .then_some(*v as u8)
                })
                .collect::<Vec<_>>();
            values.sort();
            values.dedup();
            if let [mode] = values.as_slice() {
                Some(*mode)
            } else {
                None
            }
        });
    let p = std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap());
    p.literal_general_modes = route;
    p.literal_general_token_mode = token_mode;
}

fn contract(p: &crate::opskill::SkillPlan) -> Option<&'static [&'static str]> {
    let a = p.active_buff_text.as_ref();
    if let Some(k) = a.and_then(|p| p.extra.as_ref()).map(|p| p.kind) {
        use crate::prefab_active_extra::Kind::*;
        match k {
            Landing => return Some(&[""]),
            Hitrate => return Some(&["empty", "[self]"]),
            _ => {}
        }
    }
    if let Some(k) = a.and_then(|p| p.clauses.as_ref()).map(|p| p.kind) {
        use crate::prefab_active_clauses::Kind::*;
        match k {
            WeakAura => return Some(&["empty", "[enemy_killed]", "[modify_talent]"]),
            LinkedDef => return Some(&["empty"]),
            _ => {}
        }
    }
    if a.and_then(|p| p.lp_support.as_ref())
        .is_some_and(|p| p.kind == crate::prefab_active_lp_support::Kind::FrontVigor)
    {
        return Some(&["[peak]"]);
    }
    if let Some(k) = a.and_then(|p| p.recovery.as_ref()).map(|p| p.kind) {
        use crate::prefab_active_recovery::Kind::*;
        match k {
            Debt => return Some(&["[ally]"]),
            SeedAttack => return Some(&["[in_range]", "[enemy][enter]", "[enemy][leave]"]),
            _ => {}
        }
    }
    if a.and_then(|p| p.lp_special.as_ref())
        .is_some_and(|p| p.kind == crate::prefab_active_lp_special::Kind::Lure)
    {
        return Some(&["[die]"]);
    }
    if a.and_then(|p| p.wz.as_ref())
        .is_some_and(|p| p.kind == crate::prefab_active_wz::Kind::TalentHeal)
    {
        return Some(&["atk_to_hp_recovery"]);
    }
    if let Some(k) = p.ability_group.as_ref().map(|p| p.kind) {
        use crate::prefab_ability_group::Kind::*;
        match k {
            SleepRegen => return Some(&["atk_to_hp_recovery", "empty"]),
            MagicRings => return Some(&["[aura]"]),
            _ => {}
        }
    }
    if p.other_lz
        .as_ref()
        .is_some_and(|p| p.kind == crate::prefab_other_lz::Kind::Camouflage)
    {
        return Some(&[""]);
    }
    if p.tv_support
        .as_ref()
        .is_some_and(|p| p.kind == crate::prefab_active_tv_support::Kind::DodgeReveal)
    {
        return Some(&["empty", "evade"]);
    }
    if p.healing
        .as_ref()
        .and_then(|p| p.channel.as_ref())
        .is_some_and(|p| p.same_direction_speed > crate::fp::Fp::ZERO)
    {
        return Some(&["[buff]"]);
    }
    if let Some(k) = p.talent_probability_cost.as_ref().map(|p| p.kind) {
        use crate::talent_probability_cost::Kind::*;
        match k {
            DeathHealEvade => return Some(&[""]),
            CrabCostAura => return Some(&["empty", "[finish]"]),
            ProtectHealTalent => return Some(&["atk_to_hp_recovery"]),
            _ => {}
        }
    }
    if p.summons
        .as_ref()
        .is_some_and(|p| p.kind == crate::crowd_summons::Kind::EphemeralMelee)
    {
        return Some(&["[token]"]);
    }
    if p.other_ak
        .as_ref()
        .and_then(|p| p.tokens.as_ref())
        .is_some_and(|p| p.bound())
    {
        return Some(&["switch_mode", "[ratio_atk]"]);
    }
    if p.other_ak
        .as_ref()
        .and_then(|p| p.modes.as_ref())
        .is_some_and(|p| p.kind == crate::prefab_other_ak_modes::Kind::ChargedRamp)
    {
        return Some(&["empty", "[mark_effect]"]);
    }
    // The same-skill token's synchronized normal-attack consumer is typed by
    // its own authored pair of atk_scale/base_attack_time, below at binding.
    if p.ranged_extra.is_some() {
        return None;
    }
    None
}

fn shape(comps: &[crate::prefab::Comp], allowed: &[&str], stem: Option<&str>) -> bool {
    let prefab = crate::prefab::EnemyPrefab {
        comps: comps.to_vec(),
        ..Default::default()
    };
    let abilities = comps
        .iter()
        .filter(|a| matches!(a.kind.as_str(), "ability" | "behaviour"))
        .count();
    abilities > 0
        && comps.iter().all(|a| {
            matches!(
                a.class.as_str(),
                "AuraAbility"
                    | "GlobalAuraAbility"
                    | "PassiveBuffAbility"
                    | "TargetValidator"
                    | "TokenOrHostTargetValidator"
                    | "FilterBuffTargetValidator"
                    | "AdvancedEnemyValidator"
                    | "AutoLoadBoxRange"
                    | "ConstBoxRange"
                    | "EmptyRangeSelector"
                    | "NeverTrigger"
                    | "AttachListenerToTileAbility"
                    | "BuffToEnemyTileListener"
                    | "TileSelector"
            ) && a.nodes.is_empty()
                && (!a.class.ends_with("Validator")
                    || crate::enemy_aura_runtime::compile_validator(&prefab, a).is_ok())
                && (a.class != "ConstBoxRange"
                    || a.opt_i64("_extendable") == 0
                        && a.opt_i64("_useBlackboardRangeId") == 0
                        && fixed_grid(a.opt_str("_rangeId")).is_some())
                && a.opts.get("_selector").is_none_or(|r| {
                    r.is_null()
                        || r["$ref"].as_str().is_some_and(|r| {
                            r.rsplit_once('#').is_some_and(|(path, class)| {
                                comps.iter().any(|c| {
                                    c.path == path
                                        && c.class == class
                                        && class == "EmptyRangeSelector"
                                        || c.path == path
                                            && c.class == class
                                            && class == "TileSelector"
                                })
                            })
                        })
                })
                && a.buffs.values().flatten().all(|b| {
                    allowed.iter().any(|k| {
                        if matches!(*k, "empty" | "switch_mode" | "atk_to_hp_recovery" | "evade") {
                            b.template == *k
                        } else {
                            stem.is_some_and(|s| b.template == format!("{s}{k}"))
                        }
                    })
                })
        })
}

/// [STUB Character._GetDefaultModeIndex/BlemshSleepingFirstSelector]
/// The shared SleepAttack talent already grants permission, priority and the
/// selected candidate's bonus through normal targeting/damage consumers.
pub(crate) fn default_attack_host(
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    mode: &crate::opprefab::ModeAttack,
) -> bool {
    mode.class=="MeleeAttack" && mode.damage_type==1 && mode.combat_class.is_empty() && mode.selector=="BlemshSleepingFirstSelector"
        && mode.single() && mode.active_buffs.is_empty()
        && c["talents"].as_array().into_iter().flatten().enumerate().any(|(i,t)|{
            let Some(v)=crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank) else{return false};
            matches!(crate::opcomp::route(v,&sc.char_id,i,None),crate::opcomp::Route::SmallBText(p) if p.kind==crate::talent_small_b::Kind::SleepAttack)
        })
}
