//! [STUB AbilitySequenceGroup/AbilityParallelGroup] Literal compound effects.
//! Inputs are the authored child references plus selected description/blackboard.
use crate::{
    fp::Fp,
    opskill::SkillPlan,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    SleepRegen,
    LockCost,
    PhysicalRings,
    MagicRings,
    RiskSupport,
    EnemyMark,
    CounterHeal,
    Firewall,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Child {
    Owner,
    Target,
    Animation,
    Aura,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub talent: BTreeMap<String, Fp>,
    pub children: Vec<Child>,
    pub parallel: bool,
    pub duration: Fp,
    pub allow_no_target: bool,
    pub ring_grid: Vec<(i32, i32)>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values
            .get(k)
            .copied()
            .expect("validated group operand")
    }
}
pub(crate) fn compile(components: &[Value], lv: &Value) -> Option<Result<SkillPlan, String>> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    let (kind, keys): (Kind, &[&str]) = if text.contains("自身这格")
        && text.contains("每秒恢复相当于攻击力")
    {
        (
            Kind::SleepRegen,
            &["atk", "attack@atk_to_hp_recovery_ratio"],
        )
    } else if text.contains("锁定周围") && text.contains("部署费用") {
        (
            Kind::LockCost,
            &[
                "max_target",
                "move_speed",
                "def",
                "value",
                "interval",
                "cost",
            ],
        )
    } else if text.contains("召唤血镰") {
        (Kind::PhysicalRings, &["atk_scale", "interval"])
    } else if text.contains("火环笼罩") {
        (Kind::MagicRings, &["atk_scale", "interval"])
    } else if text.contains("狙击") && text.contains("自身和该") && text.contains("晕眩") {
        (
            Kind::RiskSupport,
            &["atk", "attack_speed", "stun_time", "prob"],
        )
    } else if text.contains("立即标记一个敌方单位") {
        (Kind::EnemyMark, &["attack@atk_scale", "def", "taunt_level"])
    } else if text.contains("该角色受到攻击时") && text.contains("仅对该角色") {
        (Kind::CounterHeal, &["atk", "atk_scale", "taunt_level"])
    } else if text.contains("跨越整个战场的火墙") {
        (
            Kind::Firewall,
            &["max_hp", "atk", "def", "ep_damage_ratio", "prob"],
        )
    } else {
        return None;
    };
    Some((|| {
        if !missing.is_empty()
            || bb.values().any(|v| !v.is_finite())
            || keys.iter().any(|k| !bb.contains_key(*k))
        {
            return Err("compound group text operands absent".into());
        }
        let cast = components
            .iter()
            .find(|c| c["class"] == "CastSkill")
            .ok_or("group CastSkill absent")?;
        let root = cast["go_path"].as_str().ok_or("group root path absent")?;
        let group = components
            .iter()
            .find(|c| {
                c["go_path"] == root
                    && matches!(
                        c["class"].as_str(),
                        Some("AbilitySequenceGroup" | "AbilityParallelGroup")
                    )
            })
            .ok_or("compound group root absent")?;
        let mut children = Vec::new();
        for r in group["fields"]["_abilities"]
            .as_array()
            .ok_or("group children absent")?
        {
            let reference = r["$ref"].as_str().ok_or("group child reference absent")?;
            let (path, class) = reference
                .rsplit_once('#')
                .ok_or("group child reference invalid")?;
            if !components
                .iter()
                .any(|c| c["go_path"] == path && c["class"] == class)
            {
                return Err(format!("group child absent {reference}"));
            }
            children.push(match class {
                "ActiveBuffAbility" => Child::Owner,
                "AnimatedActionToTargetAbility" if kind == Kind::Firewall => Child::Animation,
                "AnimatedActionToTargetAbility" => Child::Target,
                "ActiveAbilityWrapper" => Child::Aura,
                _ => return Err(format!("compound child {class} unsupported")),
            });
        }
        if children.len() != 2 {
            return Err("compound group requires both authored children".into());
        }
        let duration = lv["duration"]
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.)
            .ok_or("compound duration absent")?;
        Ok(SkillPlan {
            ability_group: Some(Arc::new(Plan {
                kind,
                values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
                talent: BTreeMap::new(),
                children,
                parallel: group["class"] == "AbilityParallelGroup",
                duration: Fp::from_data(duration),
                allow_no_target: cast["fields"]["_allowNoTarget"] == 1,
                ring_grid: Vec::new(),
            })),
            recover_sp_when_affecting: Some(cast["fields"]["_allowSpRecoveryWhenAffecting"] == 1),
            ..Default::default()
        })
    })())
}
pub(crate) fn bind(
    skill: &mut crate::skill::SkillDef,
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
) {
    if skill.text.contains("天赋的发动概率提升") {
        let mut scale = None;
        let mut duration = None;
        let mut penetration = Fp::ZERO;
        for talent in c["talents"].as_array().into_iter().flatten() {
            let Some(t) = crate::optalent::active_candidate(
                talent,
                sc.evolve_phase as i64,
                sc.level,
                sc.potential_rank,
            ) else {
                continue;
            };
            let bb = blackboard(&t["blackboard"]);
            let text = t["description"].as_str().unwrap_or("");
            if text.contains("造成伤害时") && text.contains("战栗") {
                scale = bb.get("atk_scale").copied();
                duration = bb.get("not_combat").copied();
            }
            if text.contains("无视目标") {
                if let Some(&v) = bb.get("def_penetrate") {
                    penetration = Fp::from_data(v);
                }
            }
        }
        if let (Some(scale), Some(duration)) = (scale, duration) {
            let probability = Fp::from_data(skill.original_blackboard["prob"]);
            if let Some(group) = skill
                .prefab
                .as_mut()
                .and_then(|p| Arc::make_mut(p).group_cast.as_mut())
            {
                Arc::make_mut(group).proc = Some(crate::group_skill::Proc {
                    probability,
                    scale: Fp::from_data(scale),
                    duration: Fp::from_data(duration),
                    penetration,
                });
            }
        }
    }
    let skill_grid = skill
        .range_id
        .as_deref()
        .and_then(|id| data.range_grids(id));
    let Some(p) = skill
        .prefab
        .as_mut()
        .and_then(|p| Arc::make_mut(p).ability_group.as_mut())
        .map(Arc::make_mut)
    else {
        return;
    };
    if p.kind == Kind::CounterHeal {
        if let Some(t) = crate::optalent::active_candidate(
            &c["trait"],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        ) {
            if let Some(&scale) = blackboard(&t["blackboard"]).get("scale") {
                p.talent.insert("trait_scale".into(), Fp::from_data(scale));
            }
        }
    }
    if p.kind == Kind::SleepRegen {
        p.ring_grid = skill_grid.expect("authored healing aura skill range");
    } else if matches!(p.kind, Kind::PhysicalRings | Kind::MagicRings) {
        p.ring_grid = data.range_grids("x-4").expect("authored ring range x-4");
    }
    for t in c["talents"].as_array().into_iter().flatten() {
        let Some(t) = crate::optalent::active_candidate(
            t,
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        ) else {
            continue;
        };
        let text = t["description"].as_str().unwrap_or("");
        if (p.kind == Kind::Firewall && text.contains("场上干员数量"))
            || (p.kind == Kind::CounterHeal && text.contains("受到的治疗"))
            || (p.kind == Kind::LockCost && text.contains("狙击"))
            || (p.kind == Kind::SleepRegen && text.contains("可以攻击并优先攻击"))
        {
            p.talent.extend(
                blackboard(&t["blackboard"])
                    .into_iter()
                    .map(|(k, v)| (k, Fp::from_data(v))),
            );
        }
    }
}
