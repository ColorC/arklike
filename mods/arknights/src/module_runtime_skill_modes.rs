//! [STUB UnitMode._generalAbilities] Delegate only carriers whose complete
//! effect is already executed by the corresponding ordinary literal host.
use crate::{opskill::SkillPlan, prefab::Comp};
use serde_json::Value;

/// [STUB Talent.get_defaultModeIndex] Literal attack consumers already own
/// the selected mode's poison, double hit, charge storage or deployment cast.
pub(crate) fn default_attack(
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    m: &crate::opprefab::ModeAttack,
) -> bool {
    if m.class == "MultiChargeRangedAttack"
        && crate::trait_combat::compile(c, sc.evolve_phase as i64, sc.level, sc.potential_rank)
            .is_some_and(|p| p.kind == crate::trait_combat::Kind::Charge)
    {
        return true;
    }
    if m.class == "RangedAttack"
        && m.damage_type == 1
        && m.selector.is_empty()
        && m.active_buffs.is_empty()
        && c["talents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                crate::optalent::active_candidate(
                    t,
                    sc.evolve_phase as i64,
                    sc.level,
                    sc.potential_rank,
                )
            })
            .any(|t| {
                crate::module_runtime_effects::talent(t).is_some_and(|p| {
                    matches!(
                        p.kind,
                        crate::equipment_talent_hosts::Kind::RuntimeNext(
                            crate::module_runtime_effects::Kind::StunHunter { .. }
                        )
                    )
                })
            })
    {
        return true;
    }
    let Some(id) = c["skills"][sc.skill_index]["skillId"].as_str() else {
        return false;
    };
    let Some(p) =
        crate::skill::compile_for(&data.skill_table, id, sc.main_skill_lvl, Some(&sc.char_id))
            .filter(|s| s.refusal.is_none())
            .and_then(|s| s.prefab)
    else {
        return false;
    };
    p.special_cc.as_ref().is_some_and(|p|p.kind==crate::crowd_special::Kind::Coins)||p.passive.as_ref().is_some_and(|p| {
        matches!(
            p.kind,
            crate::passive::Kind::CoinHeal | crate::passive::Kind::CoinBomb | crate::passive::Kind::Dash | crate::passive::Kind::Sixteen | crate::passive::Kind::TripleAttack | crate::passive::Kind::Poison
                | crate::passive::Kind::TileMagic
                | crate::passive::Kind::SmokeBurst
                | crate::passive::Kind::SmokeAmbush
                | crate::passive::Kind::TalentDouble
        )
    })
}

pub(crate) fn fixed_general(
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    cs: &[Comp],
) -> bool {
    if cs.iter().any(|a| a.class == "SpawnTokenOnTileByIDAbility")
        && shape(cs, &["SpawnTokenOnTileByIDAbility"], &[], "")
    {
        for talent in c["talents"].as_array().into_iter().flatten() {
            let Some(cand) = crate::optalent::active_candidate(
                talent,
                sc.evolve_phase as i64,
                sc.level,
                sc.potential_rank,
            ) else {
                continue;
            };
            let key = cand["prefabKey"].as_str().unwrap_or("");
            let Some(mut p) = crate::opcomp::talent_objects(cand, &sc.char_id, key)
                .and_then(|o| crate::talent_passive_tokens::compile(cand, o))
            else {
                continue;
            };
            if crate::talent_passive_tokens::bind(&mut p, data, c, sc).is_ok() {
                if let Some(p) = p.bound {
                    if p.host
                        .get("attack@max_cnt")
                        .is_some_and(|n| *n > crate::fp::Fp::ZERO)
                        && cs
                            .iter()
                            .filter(|a| a.class == "SpawnTokenOnTileByIDAbility")
                            .all(|a| a.opt_str("_tokenId") == p.id)
                    {
                        return true;
                    }
                }
            }
        }
    }
    if shape(
        cs,
        &["EmptyAbility", "PassiveBuffAbility"],
        &["leizi2_t_1[fly]"],
        "",
    ) {
        for talent in c["talents"].as_array().into_iter().flatten() {
            let Some(cand) = crate::optalent::active_candidate(
                talent,
                sc.evolve_phase as i64,
                sc.level,
                sc.potential_rank,
            ) else {
                continue;
            };
            if let Some(mut p) = crate::talent_small_a::compile(cand, None) {
                if p.kind == crate::talent_small_a::Kind::Lightning
                    && crate::talent_small_a::bind(&mut p, c, sc, data).is_ok()
                {
                    return true;
                }
            }
        }
    }
    if shape(
        cs,
        &["PassiveBuffAbility"],
        &["orchd2_s_1[damage_scale]", "orchd2_s_2[try_ground]"],
        "",
    ) {
        return c["skills"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["skillId"].as_str())
            .any(|id| {
                crate::skill::compile_for(
                    &data.skill_table,
                    id,
                    sc.main_skill_lvl,
                    Some(&sc.char_id),
                )
                .filter(|s| s.refusal.is_none())
                .and_then(|s| s.prefab)
                .and_then(|p| p.special_cc.clone())
                .is_some_and(|p| p.kind == crate::crowd_special::Kind::ChargeBurst)
            });
    }
    false
}

fn shape(cs: &[Comp], classes: &[&str], templates: &[&str], stem: &str) -> bool {
    !cs.is_empty()
        && cs.iter().all(|c| {
            c.nodes.is_empty()
                && (c.class != "RangedAttack" || c.opt_i64("_damageType") == 2)
                && (classes.contains(&c.class.as_str())
                    || matches!(
                        c.class.as_str(),
                        "SelfSelector"
                            | "AdvancedSelector"
                            | "SelectorTrigger"
                            | "AutoLoadBoxRange"
                            | "ConstBoxRange"
                            | "NeverTrigger"
                            | "EmptyRangeSelector"
                            | "TargetValidator"
                            | "AbnormalFlagsToggleChecker"
                            | "AbilityTriggeredScheduler"
                            | "TileSelector"
                            | "GlobalRange"
                            | "PhysicsRange"
                            | "CircleColliderOverlapFixed"
                            | "GroupSelector"
                            | "AdvancedSelectorWithTagAndBuffKey"
                    ))
                && c.buffs.values().flatten().all(|b| {
                    templates
                        .iter()
                        .any(|t| b.template == *t || b.template == format!("{stem}{t}"))
                })
        })
}

pub(crate) fn delegate(p: &SkillPlan, cs: &[Comp], stem: &str) -> bool {
    if crate::module_runtime_wave53_modes::delegate(p,cs,stem){return true;}
    let a = p.active_buff_text.as_ref();
    if a.and_then(|p| p.extra.as_ref())
        .is_some_and(|p| p.kind == crate::prefab_active_extra::Kind::ElementVolley)
    {
        return shape(cs, &["AnimatedActionToTargetAbility", "Heal"], &[], stem);
    }
    if p.talent_probability_cost
        .as_ref()
        .is_some_and(|p| p.kind == crate::talent_probability_cost::Kind::EquipmentAdapt)
    {
        return shape(cs, &["EmptyAbility"], &[], stem);
    }
    if p.other_ak
        .as_ref()
        .and_then(|p| p.moves.as_ref())
        .is_some_and(|p| p.kind == crate::prefab_other_ak_moves::Kind::Slash)
    {
        return shape(
            cs,
            &["PassiveBuffAbility"],
            &["chen3_s2[respawn_default]", "chen3_s2[ban_sp]"],
            stem,
        );
    }
    if p.instant_damage.as_ref().is_some_and(|p| {
        matches!(
            p.special,
            Some(crate::instant_damage_special::Special::Chyue { .. })
        )
    }) {
        return shape(cs, &["PassiveBuffAbility"], &["chyue_s_3_enhance"], stem);
    }
    if p.passive
        .as_ref()
        .is_some_and(|p| p.kind == crate::passive::Kind::SmokeBurst)
    {
        return shape(cs, &["PassiveBuffAbility"], &["[end]"], stem);
    }
    if p.other_ak
        .as_ref()
        .and_then(|p| p.social.as_ref())
        .is_some_and(|p| p.kind == crate::prefab_other_ak_social::Kind::Link)
    {
        return shape(cs, &["LockTargetAbility"], &["_link"], stem);
    }
    if let Some(p) = a.and_then(|p| p.clauses.as_ref()) {
        match p.kind {
            crate::prefab_active_clauses::Kind::WarmVolley => {
                return shape(cs, &["PassiveBuffAbility"], &["[warming]"], stem)
            }
            crate::prefab_active_clauses::Kind::Tornado => {
                return shape(
                    cs,
                    &["AbilityParallelGroup", "RangedAttack", "CastToTarget"],
                    &["[hit_levitate]"],
                    stem,
                )
            }
            _ => {}
        }
    }
    if p.other_remaining
        .as_ref()
        .is_some_and(|p| p.kind == crate::skill_other_remaining::Kind::Directions)
    {
        return shape(cs, &["EmptyAbility"], &[], stem);
    }
    if let Some(p) = p.other_lz.as_ref() {
        match p.kind {
            crate::prefab_other_lz::Kind::Beam => {
                return shape(cs, &["PassiveBuffAbility"], &["[focus]", "[effect]"], stem)
            }
            crate::prefab_other_lz::Kind::ProjectileField => {
                return shape(cs, &["PassiveBuffAbility"], &["[force_end]"], stem)
            }
            _ => {}
        }
    }
    if p.summons
        .as_ref()
        .is_some_and(|p| p.kind == crate::crowd_summons::Kind::DroneAura)
    {
        return shape(
            cs,
            &["PassiveBuffAbility"],
            &["[passive]", "[active]"],
            stem,
        );
    }
    if p.ability_group
        .as_ref()
        .is_some_and(|p| p.kind == crate::prefab_ability_group::Kind::RiskSupport)
    {
        return shape(cs, &["ToggleablePassiveBuffAbility"], &["empty"], stem);
    }
    false
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn matching_literal_consumer_rejects_an_extra_unknown_payload() {
        let d = crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let p =
            crate::skill::compile_for(&d.skill_table, "skchr_halo2_3", 1, Some("char_1047_halo2"))
                .unwrap()
                .prefab
                .unwrap();
        let mut cs = crate::opcomp::traits_data().mode_general["char_1047_halo2"][&2].clone();
        assert!(delegate(&p, &cs, "halo2_s_3"));
        cs.push(Comp {
            class: "UnknownAbility".into(),
            ..Default::default()
        });
        assert!(!delegate(&p, &cs, "halo2_s_3"));
    }
}
