//! [STUB AnimatedActionToTargetAbility] Literal target-cast clauses.
//! Text selects a complete effect shape; numeric operands remain level data.
use crate::{fp::Fp, opskill::SkillPlan};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    BlazeAura,
    BloodGift,
    FlashStun,
    BlockedSlashes,
    TrembleBuff,
    ReinforcementShields,
    ExchangeHealth,
    DroneWave,
    BubbleRelay,
    TokenSelfDestruct,
    ServantRecall,
    MovementCurse,
    OtterDetonate,
    NeuralField,
    ErosionStacks,
    FearField,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub duration: Fp,
    pub values: BTreeMap<String, Fp>,
    pub talent: BTreeMap<String, Fp>,
}
impl Plan {
    pub fn v(&self, key: &str) -> Fp {
        *self
            .values
            .get(key)
            .unwrap_or_else(|| panic!("target cast missing {key}"))
    }
}

pub(crate) fn compile(lv: &Value, components: &[Value]) -> Option<Result<SkillPlan, String>> {
    if !components
        .iter()
        .any(|c| c["class"] == "AnimatedActionToTargetAbility")
        || components.iter().any(|c| {
            matches!(
                c["class"].as_str(),
                Some("AbilitySequenceGroup" | "AbilityParallelGroup")
            )
        })
    {
        return None;
    }
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let (text, _, missing) = crate::skill::render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return Some(Err(format!(
            "target cast unresolved description {missing:?}"
        )));
    }
    use Kind::*;
    let (kind, keys): (Kind, &[&str]) =
        if text.contains("生命上限最高的一名干员") && text.contains("灼燃损伤") {
            (
                BlazeAura,
                &[
                    "atk_scale",
                    "element_multiplier",
                    "max_duration",
                    "range_radius",
                    "interval",
                ],
            )
        } else if text.contains("随机一名我方单位") && text.contains("每秒流失") {
            (BloodGift, &["atk", "hp_ratio", "interval", "duration"])
        } else if text.contains("每次部署后可发动4次技能") && text.contains("特殊能力失效")
        {
            (FlashStun, &["stun", "silence"])
        } else if text.contains("攻击被阻挡的敌人时改为") && text.contains("次斩击") {
            (
                BlockedSlashes,
                &[
                    "dot_scale",
                    "max_target",
                    "blkkgt_s_2[not_blocked].trig_cnt",
                    "blkkgt_s_2[blocked].trig_cnt",
                    "prob",
                ],
            )
        } else if text.contains("战栗") && text.contains("同时攻击阻挡的所有敌人") {
            (TrembleBuff, &["atk", "def", "not_combat"])
        } else if text.contains("自身的援军") && text.contains("部署后每使用过一次技能")
        {
            (
                ReinforcementShields,
                &["cost", "cost_per_add", "cost_add_max", "shield_cnt"],
            )
        } else if text.contains("交换生命上限比例") {
            (ExchangeHealth, &["atk"])
        } else if text.contains("如果目标是【无人机】") && text.contains("冲击波") {
            (
                DroneWave,
                &["atk_scale[drone]", "atk_scale[normal]", "frozen", "stun"],
            )
        } else if text.contains("浮泡破碎时") && text.contains("周围8格") {
            (BubbleRelay, &["attack_speed"])
        } else if text.contains("自毁") && text.contains("周围四格") {
            (TokenSelfDestruct, &["cost", "aoe_damage_scale"])
        } else if text.contains("立刻重新召唤所有") && text.contains("生成和升级时") {
            (ServantRecall, &["atk_scale", "range_radius"])
        } else if text.contains("梦魇效果") && text.contains("正比于距离") {
            (
                MovementCurse,
                &["move_speed", "max_target", "interval", "value", "duration"],
            )
        } else if text.contains("被引爆的机械水獭会被回收") {
            (OtterDetonate, &["atk_scale", "stun"])
        } else if text.contains("迷狂牢笼") && text.contains("直至爆发") {
            (
                NeuralField,
                &[
                    "atk",
                    "ep_damage_ratio",
                    "interval",
                    "phatm2_s_3[token_cooldown].interval",
                    "talent@ep_break_recover_speed",
                ],
            )
        } else if text.contains("受到攻击后消耗1层") && text.contains("侵蚀损伤") {
            (
                ErosionStacks,
                &["def", "ep_damage_ratio", "max_stack_cnt", "cnt"],
            )
        } else if text.contains("第一天赋造成停顿的概率提升至") && text.contains("恐惧")
        {
            (
                FearField,
                &[
                    "attack@atk_scale",
                    "attack@interval",
                    "fear",
                    "talent_scale",
                ],
            )
        } else {
            return None;
        };
    if let Some(key) = keys.iter().find(|&&k| !bb.contains_key(k)) {
        return Some(Err(format!("target cast missing blackboard {key}")));
    }
    if let Some(key) = bb.keys().find(|k| !keys.contains(&k.as_str())) {
        return Some(Err(format!("target cast unhandled blackboard {key}")));
    }
    if bb.values().any(|v| !v.is_finite()) {
        return Some(Err("target cast nonfinite blackboard".into()));
    }
    let cast = components.iter().find(|c| c["class"] == "CastSkill");
    let Some(cast) = cast else {
        return Some(Err("target cast missing CastSkill".into()));
    };
    let duration = Fp::from_data(lv["duration"].as_f64()?).max(Fp::ZERO);
    let limit = cast["fields"]["_maxTriggerTime"]
        .as_i64()
        .filter(|&n| n > 0)
        .map(|n| (n as u32, false));
    let summons = match kind {
        ReinforcementShields | TokenSelfDestruct => Some(crate::crowd_summons::Kind::TacticalPoint),
        ServantRecall => Some(crate::crowd_summons::Kind::Necras),
        OtterDetonate => Some(crate::crowd_summons::Kind::RadianGuard),
        NeuralField => Some(crate::crowd_summons::Kind::EphemeralMelee),
        _ => None,
    }
    .map(|kind| {
        Arc::new(crate::crowd_summons::Plan {
            kind,
            ..Default::default()
        })
    });
    // [STUB BuffDuringSkill] A slash skill changes the ordinary talent's
    // probability through its real marker Buff and blackboard. The talent
    // remains attached outside the skill and owns its own critical/penetration.
    let mut skill_start=Vec::new();
    if kind==BlockedSlashes {
        for raw in components.iter().filter(|c|c["class"]=="BuffDuringSkill") {
            let comp=crate::prefab::comp_of(raw);
            for buff in comp.buffs.get("_buffs").into_iter().flatten(){
                let mut bound=match crate::component::bind_buff(buff,&|k|bb.get(k).copied(),false,true){
                    Ok(Some(b))=>b,Ok(None)=>return Some(Err("slash skill marker Buff absent".into())),Err(e)=>return Some(Err(e)),
                };
                crate::opskill::retain_level_blackboard(&mut bound,&bb);
                skill_start.push(bound);
            }
        }
        if skill_start.is_empty(){return Some(Err("slash skill BuffDuringSkill source missing".into()));}
    }
    Some(Ok(SkillPlan {
        skill_start,
        target_text: Some(Arc::new(Plan {
            kind,
            duration,
            values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            talent: BTreeMap::new(),
        })),
        trigger_limit: limit,
        summons,
        infinite: false,
        recover_sp_when_affecting: cast["fields"]["_allowSpRecoveryWhenAffecting"]
            .as_i64()
            .map(|v| v != 0),
        ..Default::default()
    }))
}

pub(crate) fn bind(skill: &mut crate::skill::SkillDef, c: &Value, sc: &crate::snapshot::SquadChar) {
    let Some(p) = skill
        .prefab
        .as_mut()
        .and_then(|p| Arc::make_mut(p).target_text.as_mut())
    else {
        return;
    };
    let p = Arc::make_mut(p);
    for t in c["talents"].as_array().into_iter().flatten() {
        if let Some(t) = crate::optalent::active_candidate(
            t,
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        ) {
            p.talent.extend(
                crate::skill::blackboard(&t["blackboard"])
                    .into_iter()
                    .map(|(k, v)| (k, Fp::from_data(v))),
            );
        }
    }
}
pub(crate) fn owns_first_talent(s: &crate::skill::SkillDef) -> bool {
    s.prefab
        .as_ref()
        .and_then(|p| p.target_text.as_ref())
        .is_some_and(|p| {
            matches!(
                p.kind,
                Kind::NeuralField | Kind::FearField | Kind::BubbleRelay
            )
        })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn unrelated_and_grouped_abilities_are_not_claimed() {
        let lv = serde_json::json!({"description":"普通攻击","blackboard":[],"duration":0});
        assert!(super::compile(&lv, &[]).is_none());
        assert!(super::compile(
            &lv,
            &[
                serde_json::json!({"class":"AnimatedActionToTargetAbility"}),
                serde_json::json!({"class":"AbilityParallelGroup"})
            ]
        )
        .is_none());
    }
}

pub(crate) fn owns_talent(s: &crate::skill::SkillDef, index: usize) -> bool {
    s.prefab
        .as_ref()
        .and_then(|p| p.target_text.as_ref())
        .is_some_and(|_| index == 0 && owns_first_talent(s))
}
