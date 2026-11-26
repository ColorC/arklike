//! [STUB ActiveBuffAbility/ReplacementSkill/AuraAbility] Literal O01 control
//! clauses. Selected-level operands stay in the ordinary skill definition.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    SlowAura,
    AllyDefense,
    RandomBurst,
    ChainNext,
    SleepExplosion,
    Piercing,
    BlockedBurst,
    SleepNext,
    Orb,
    SlowNext,
    SilenceBurst,
    Storm,
    Charged,
    Toggle,
    Retaliate,
    Hibernation,
    Regen,
    Glue,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub style: Style,
    pub bb: BTreeMap<String, f64>,
    pub duration: Fp,
    pub text: String,
    pub first_talent_scale: Option<Fp>,
    pub literal_first_talent: bool,
}
impl Plan {
    pub fn v(&self, key: &str) -> Fp {
        Fp::from_data(self.bb.get(key).copied().unwrap_or(0.0))
    }
    pub fn n(&self, key: &str) -> usize {
        self.bb.get(key).copied().unwrap_or(0.0).max(0.0) as usize
    }
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let has = |s: &str| text.contains(s);
    let style = if has("停止攻击") && has("每") && has("受到一次") && bb.contains_key("interval")
    {
        Style::SlowAura
    } else if has("阻挡数最高") && has("近战干员") {
        Style::AllyDefense
    } else if has("连发") && has("随机攻击范围内") {
        Style::RandomBurst
    } else if has("下次攻击") && bb.contains_key("chain.max_target") {
        Style::ChainNext
    } else if has("在其醒来时") {
        Style::SleepExplosion
    } else if has("毒性鳍刺") && has("穿过") {
        Style::Piercing
    } else if has("所有阻挡单位") && has("第一天赋") {
        Style::BlockedBurst
    } else if (has("下一次攻击") || has("下次攻击")) && has("沉睡") {
        Style::SleepNext
    } else if has("雷电球") && bb.contains_key("projectile_delay_time") {
        Style::Orb
    } else if has("下次攻击") && has("稍微延长特性") {
        Style::SlowNext
    } else if has("失去特殊能力") && has("之后自身攻击间隔") {
        Style::SilenceBurst
    } else if has("雷暴区域") && has("生命值最高") {
        Style::Storm
    } else if has("蓄力") && has("停顿变为束缚") {
        Style::Charged
    } else if has("初始状态间切换") && !has("金币") {
        Style::Toggle
    } else if has("每次受到攻击") && has("失去特殊能力") {
        Style::Retaliate
    } else if has("无法行动且不受到伤害") && has("该状态结束后") {
        Style::Hibernation
    } else if has("每秒恢复") && has("技能结束后自身晕眩") {
        Style::Regen
    } else if has("强力胶") && has("侵蚀损伤") {
        Style::Glue
    } else {
        return None;
    };
    Some(Plan {
        style,
        bb,
        duration: Fp::from_data(lv["duration"].as_f64()?),
        text,
        first_talent_scale: None,
        literal_first_talent: false,
    })
}

/// [STUB Talent._applyTalentScale] The selected first talent supplies the
/// multiplier; the skill's talent_scale strengthens that same effect.
pub(crate) fn bind(
    skill: &mut crate::skill::SkillDef,
    character: &Value,
    squad: &crate::snapshot::SquadChar,
) {
    if !skill
        .prefab
        .as_ref()
        .and_then(|p| p.crowd.as_ref())
        .is_some_and(|p| p.style == Style::BlockedBurst)
    {
        return;
    }
    let selected = character["talents"]
        .as_array()
        .and_then(|ts| ts.first())
        .and_then(|t| {
            crate::optalent::active_candidate(
                t,
                squad.evolve_phase as i64,
                squad.level,
                squad.potential_rank,
            )
        });
    let Some(c) = selected else {
        return;
    };
    let board = blackboard(&c["blackboard"]);
    let Some(scale) = board.get("atk_scale").copied() else {
        return;
    };
    let literal = matches!(
        crate::opcomp::route(c, &squad.char_id, 0, None),
        crate::opcomp::Route::Refused(_)
    );
    let p = std::sync::Arc::make_mut(
        std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap())
            .crowd
            .as_mut()
            .unwrap(),
    );
    p.first_talent_scale = Some(Fp::from_data(scale));
    p.literal_first_talent = literal;
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn unrelated_control_descriptions_are_not_partially_accepted() {
        let lv = serde_json::json!({"description":"晕眩敌人并复活所有友军","blackboard":[],"duration":10});
        assert!(super::compile(&lv).is_none());
    }
}
