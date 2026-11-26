//! [STUB UnitMode._generalAbilities] Literal consumers own these exact carriers.
use crate::{opskill::SkillPlan, prefab::Comp};
use serde_json::Value;
fn shape(cs: &[Comp], abilities: &[&str], templates: &[&str], stem: &str) -> bool {
    !cs.is_empty()
        && cs.iter().all(|a| {
            a.nodes.is_empty()
                && (abilities.contains(&a.class.as_str())
                    || matches!(
                        a.class.as_str(),
                        "NecromancerQueueTileSelector"
                            | "AdvancedSelectorWithAbnormalFlag"
                            | "CircleRange"
                            | "WangTileSelector"
                            | "GridPositionRange"
                            | "ActionToOwner"
                            | "BuffToOwner"
                            | "SelfSelector"
                            | "AdvancedSelector"
                            | "SelectorTrigger"
                            | "AutoLoadBoxRange"
                            | "ConstBoxRange"
                            | "NeverTrigger"
                            | "TargetValidator"
                            | "AbnormalFlagsToggleChecker"
                            | "EmptyRangeSelector"
                            | "GroupSelector"
                            | "GlobalRange"
                            | "BlockedToggleChecker"
                            | "PhysicsRange"
                            | "CircleColliderOverlapFixed"
                            | "TileSelector"
                            | "AbilityTriggeredScheduler"
                            | "AdvancedSelectorWithTagAndBuffKey"
                            | "SkillIndexToggleChecker"
                            | "RangeSelector"
                    ))
                && a.buffs.values().flatten().all(|b| {
                    templates
                        .iter()
                        .any(|t| b.template == *t || b.template == format!("{stem}{t}"))
                })
        })
}
pub(crate) fn delegate(p: &SkillPlan, cs: &[Comp], stem: &str) -> bool {
    if p.passive.as_ref().is_some_and(|p| {
        matches!(
            p.kind,
            crate::passive::Kind::Poison | crate::passive::Kind::SilenceDot
        )
    }) {
        return shape(
            cs,
            &["PassiveAttachmentAbility"],
            &["empty", "[dot]", "texas2_s_1[dot]"],
            stem,
        );
    }
    if let Some(p) = &p.special_cc {
        match p.kind {
            crate::crowd_special::Kind::SleepCascade => {
                return shape(cs, &["EmptyAbility"], &[], stem)
            }
            crate::crowd_special::Kind::Coins => {
                return shape(
                    cs,
                    &["PassiveBuffAbility"],
                    &["[end_passive]", "swire2_s_3[end_passive]"],
                    stem,
                )
            }
            crate::crowd_special::Kind::Anchor => {
                return shape(
                    cs,
                    &["PassiveBuffAbility"],
                    &["ulpia_s3_respawn_buff", "ulpia_s3_restore"],
                    stem,
                )
            }
            _ => {}
        }
    }
    if p.talent_probability_cost
        .as_ref()
        .is_some_and(|p| p.kind == crate::talent_probability_cost::Kind::SleepCascadeTalent)
    {
        return shape(cs, &["EmptyAbility"], &[], stem);
    }
    if let Some(p) = &p.tv_attack {
        match p.kind {
            crate::prefab_active_tv_attack::Kind::RandomEffects => {
                return shape(cs, &["MeleeAttack"], &[], stem)
            }
            crate::prefab_active_tv_attack::Kind::Steal => {
                return shape(cs, &["StealAttributeAbility"], &[], stem)
            }
            _ => {}
        }
    }
    if let Some(p) = p.active_buff_text.as_ref().and_then(|p| p.wz.as_ref()) {
        match p.kind {
            crate::prefab_active_wz::Kind::Burning => {
                return shape(cs, &["PassiveBuffAbility"], &["empty"], stem)
            }
            crate::prefab_active_wz::Kind::BlockStun => {
                return shape(cs, &["ToggleablePassiveBuffAbility"], &["empty"], stem)
            }
            crate::prefab_active_wz::Kind::ChaseDrones => {
                return shape(
                    cs,
                    &[
                        "PassiveBuffAbility",
                        "Whitw2Skill3FunnelRangedAttack",
                        "RangedAttack",
                    ],
                    &[
                        "empty",
                        "whitw2_m3_t[trigger_ability]",
                        "whitw2_s3_t[slow_and_damage]",
                        "whitw2_t[try_silenced]",
                    ],
                    stem,
                )
            }
            _ => {}
        }
    }
    if p.passive.as_ref().is_some_and(|p| {
        p.kind == crate::passive::Kind::Stats
            && p.values.contains_key("magic_resistance")
            && p.values.contains_key("max_hp")
    }) && shape(
        cs,
        &["PassiveBuffAbility"],
        &["vrdant_a[skill01_eff]"],
        stem,
    ) {
        return true;
    }
    if p.summons
        .as_ref()
        .is_some_and(|p| p.kind == crate::crowd_summons::Kind::Trap)
        && shape(cs, &["PassiveBuffAbility"], &["wang_token_deckbuff"], stem)
    {
        return true;
    }
    if p.active_buff_text.as_ref().is_some_and(|p| {
        p.mods.iter().any(|m| m.0 == crate::attributes::Attr::MaxHp)
            && p.mods
                .iter()
                .any(|m| m.0 == crate::attributes::Attr::MagicResistance)
    }) && shape(
        cs,
        &["PassiveBuffAbility"],
        &["vrdant_a[skill01_eff]"],
        stem,
    ) {
        return true;
    }
    if p.other_ak
        .as_ref()
        .and_then(|p| p.social.as_ref())
        .is_some_and(|p| {
            matches!(
                p.kind,
                crate::prefab_other_ak_social::Kind::Highest
                    | crate::prefab_other_ak_social::Kind::ElementShare
            )
        })
        && shape(
            cs,
            &["AuraAbility", "EmptyAbility"],
            &["cello_s[aura_trigger]"],
            stem,
        )
    {
        return true;
    }
    false
}
pub(crate) fn fixed(c: &Value, sc: &crate::snapshot::SquadChar, cs: &[Comp]) -> bool {
    for t in c["talents"].as_array().into_iter().flatten() {
        let Some(cand) = crate::optalent::active_candidate(
            t,
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        ) else {
            continue;
        };
        let key = cand["prefabKey"].as_str().unwrap_or("");
        let routed = crate::module_runtime_wave53_talents::route(cand, &sc.char_id);
        if matches!(routed,Some(crate::opcomp::Route::AuraText(p))if p.kind==crate::talent_aura::Kind::DeathSummon)
            && shape(
                cs,
                &[
                    "AbilityFirstSucceedGroup",
                    "SpawnTokenOnTileByIDAbility",
                    "ActiveBuffAbility",
                ],
                &["tecno_t_1[heal_token]"],
                "",
            )
        {
            return true;
        }
        let Some(o) = crate::opcomp::talent_objects(cand, &sc.char_id, key) else {
            continue;
        };
        if crate::talent_aura::compile(cand, o)
            .is_some_and(|p| p.kind == crate::talent_aura::Kind::DeathSummon)
            && shape(
                cs,
                &[
                    "AbilityFirstSucceedGroup",
                    "SpawnTokenOnTileByIDAbility",
                    "ActiveBuffAbility",
                ],
                &["tecno_t_1[heal_token]"],
                "",
            )
        {
            return true;
        }
        if matches!(crate::talent_misc::compile(cand,Some(o)),Some(crate::talent_misc::Plan::Empty(p))if p.kind==crate::talent_misc::EmptyKind::Chess)
        {
            // [STUB WangVisualStoneMarkAbility] The ordinary manual pawn
            // producer creates the connected stones and updates their count.
            let mut carriers = cs.to_vec();
            for a in &mut carriers {
                if a.class == "WangVisualStoneMarkAbility" && a.nodes == ["CreateBuffAllowAll"]
                    || a.class == "ActionToOwner" && a.nodes == ["ModifyAbilityBlackboard"]
                {
                    a.nodes.clear();
                }
            }
            if shape(
                &carriers,
                &["WangVisualStoneCtrlAbility", "WangVisualStoneMarkAbility"],
                &[],
                "",
            ) {
                return true;
            }
        }
    }
    false
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn unknown_ability_is_never_delegated() {
        let p = SkillPlan::default();
        assert!(!delegate(
            &p,
            &[Comp {
                class: "UnknownAbility".into(),
                ..Default::default()
            }],
            ""
        ));
    }
}

/// [STUB AppearSkill/CoinSkill] These literal producers also own their
/// default attack when the native mode has no separate normal-attack record.
pub(crate) fn default_hosted(
    d: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
) -> bool {
    c["skills"][sc.skill_index]["skillId"]
        .as_str()
        .and_then(|id| {
            crate::skill::compile_for(&d.skill_table, id, sc.main_skill_lvl, Some(&sc.char_id))
        })
        .filter(|s| s.refusal.is_none())
        .and_then(|s| s.prefab)
        .is_some_and(|p| {
            p.special_cc
                .as_ref()
                .is_some_and(|p| p.kind == crate::crowd_special::Kind::Coins)
                || p.passive.as_ref().is_some_and(|p| {
                    matches!(
                        p.kind,
                        crate::passive::Kind::CoinHeal
                            | crate::passive::Kind::CoinBomb
                            | crate::passive::Kind::Dash
                            | crate::passive::Kind::Sixteen
                    )
                })
        })
}
