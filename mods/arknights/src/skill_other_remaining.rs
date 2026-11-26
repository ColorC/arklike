//! [STUB ReplacementSkill/AttachOrDetachSkill/CastSkill] O09 literal clauses.
//! Dispatch is by complete prose and required selected-level operands.
use crate::{
    fp::Fp,
    opskill::SkillPlan,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ExtraMagic,
    AttackDown,
    Penetrate,
    RootBomb,
    Aftershock,
    Toggle,
    StationaryBurst,
    Directions,
    Lifesteal,
    Execute,
    Mark,
    ConditionalHeal,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub extra_key: String,
    pub radius: Fp,
    pub blocked: bool,
    pub selected: BTreeMap<String, Fp>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values[k]
    }
}
pub fn compile(lv: &Value) -> Option<Result<SkillPlan, String>> {
    let bb = blackboard(&lv["blackboard"]);
    let (t, _, missing) = render(lv["description"].as_str()?, &bb);
    let (kind, keys): (Kind, &[&str]) = if t.starts_with("下次攻击额外造成一次相当于攻击力")
        && t.ends_with("的法术伤害")
    {
        (Kind::ExtraMagic, &[])
    } else if t.starts_with("下次攻击时攻击力+") && t.contains("使击中目标攻击力-")
    {
        (
            Kind::AttackDown,
            &[
                "atk",
                "frncat_s_1[debuff].atk",
                "frncat_s_1[debuff].duration",
            ],
        )
    } else if t.starts_with("下次攻击的攻击力+") && t.contains("无视目标防御") {
        (Kind::Penetrate, &["atk", "def_penetrate"])
    } else if t.starts_with("下次攻击使目标束缚") && t.contains("该次束缚结束时") {
        (Kind::RootBomb, &["duration", "aoe_scale"])
    } else if t.starts_with("下次攻击额外造成2次余震") && t.contains("溅射范围") {
        (Kind::Aftershock, &["append_atk_scale", "stun_duration"])
    } else if t.starts_with("可以在下列状态和初始状态间切换") && t.contains("每秒恢复最大生命")
    {
        (
            Kind::Toggle,
            &["def", "hp_recovery_per_sec_by_max_hp_ratio"],
        )
    } else if t.starts_with("立即使用特殊子弹") && t.contains("对非移动敌人提升至")
    {
        (Kind::StationaryBurst, &["atk_scale_1", "atk_scale_2", "ct"])
    } else if t.contains("对三个方向的地面敌人各造成") && t.contains("充能耗尽前特性不重置")
    {
        (Kind::Directions, &["attack@atk_scale_s1"])
    } else if t.starts_with("攻击力+")
        && t.contains("每次攻击治疗周围一名友方单位相当于造成伤害")
        && t.contains("持续时间无限")
    {
        (Kind::Lifesteal, &["atk", "scale"])
    } else if t.contains("的敌人立刻倒下、并对另一个随机目标造成") && t.contains("持续时间无限")
    {
        (
            Kind::Execute,
            &["atk", "attack@kill_atk_scale", "attack@kill_damage"],
        )
    } else if t.contains("主动开启：标记目标使其更易受我方攻击")
        && t.contains("达到上限或目标被击倒时提前爆炸")
    {
        (
            Kind::Mark,
            &[
                "attack_speed",
                "paper_duration",
                "taunt_level",
                "default_atk_scale",
                "factor_atk_scale",
                "max_stack_cnt",
            ],
        )
    } else if t.starts_with("下次治疗额外回复目标最大生命值")
        && t.contains("只当目标生命值不满一半时才会触发")
    {
        (Kind::ConditionalHeal, &["hp_ratio", "ct"])
    } else {
        return None;
    };
    Some((|| {
        if !missing.is_empty() || keys.iter().any(|k| !bb.contains_key(*k)) {
            return Err("O09 remaining selected operand missing".into());
        }
        let extra_key = if kind == Kind::ExtraMagic {
            let ks: Vec<_> = bb
                .keys()
                .filter(|k| k.as_str() == "extra_atk_scale" || k.ends_with(".atk_scale"))
                .cloned()
                .collect();
            if ks.len() != 1 {
                return Err("next attack extra scale ambiguous".into());
            }
            ks[0].clone()
        } else {
            String::new()
        };
        let next = matches!(
            kind,
            Kind::ExtraMagic
                | Kind::AttackDown
                | Kind::Penetrate
                | Kind::RootBomb
                | Kind::Aftershock
                | Kind::ConditionalHeal
        );
        // Prose does not quantify nearby/small splash: use the ordinary 1.0
        // tile circle, 1.2 for the expressly enlarged aftershock attack.
        let p = Plan {
            selected: BTreeMap::new(),
            kind,
            values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            extra_key,
            radius: Fp::from_data(if kind == Kind::Aftershock { 1.2 } else { 1.0 }),
            blocked: t.contains("同时攻击阻挡的所有敌人"),
        };
        Ok(SkillPlan {
            other_remaining: Some(Arc::new(p)),
            infinite: next || lv["duration"].as_f64().is_some_and(|d| d <= 0.),
            recover_sp_when_affecting: Some(kind == Kind::Toggle),
            ..Default::default()
        })
    })())
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn compound_contracts_require_operands() {
        assert!(super::compile(&serde_json::json!({"description":"下次攻击的攻击力+50%，无视目标防御35%","blackboard":[]})).unwrap().is_err());
        assert!(super::compile(&serde_json::json!({"description":"攻击力+50%"})).is_none());
    }
}

pub(crate) fn bind(s: &mut crate::skill::SkillDef, c: &Value, sc: &crate::snapshot::SquadChar) {
    let Some(p) = s
        .prefab
        .as_mut()
        .and_then(|p| Arc::make_mut(p).other_remaining.as_mut())
        .map(Arc::make_mut)
    else {
        return;
    };
    if p.kind == Kind::Directions {
        let t = crate::optalent::active_candidate(
            &c["trait"],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        )
        .expect("charged liberator trait");
        p.selected = blackboard(&t["blackboard"])
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect();
    }
}
