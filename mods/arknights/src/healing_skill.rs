//! [STUB Heal/ReplacementSkill] Literal healing operands from skill prose
//! and the selected level's blackboard. All operators share these effects.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Immediate,
    NextHeal,
}
impl Default for Trigger {
    fn default() -> Self {
        Self::Immediate
    }
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub trigger: Trigger,
    pub scale: Fp,
    pub self_max_hp: bool,
    pub targets: usize,
    pub below_half: bool,
    pub include_full: bool,
    pub allow_heal_free: bool,
    pub hot: Option<Hot>,
    pub resistance: Option<Fp>,
    pub defense: Option<(Fp, Fp)>,
    pub abnormal_first: bool,
    pub splash: bool,
    pub channel: Option<std::sync::Arc<crate::healing_channel::Plan>>,
    pub elemental: Fp,
    pub elemental_first: bool,
    pub chain: bool,
    pub shield_multiplier: Option<Fp>,
    pub talent_shield: Option<(Fp, Fp)>,
    pub charged_cleanse: bool,
    pub mode: Option<std::sync::Arc<crate::healing_modes::Plan>>,
    pub special: Option<crate::healing_special::Plan>,
}
impl Default for Plan {
    fn default() -> Self {
        Self {
            trigger: Trigger::Immediate,
            scale: Fp::ONE,
            self_max_hp: false,
            targets: 1,
            below_half: false,
            include_full: false,
            allow_heal_free: false,
            hot: None,
            resistance: None,
            defense: None,
            abnormal_first: false,
            splash: false,
            channel: None,
            elemental: Fp::ZERO,
            elemental_first: false,
            chain: false,
            shield_multiplier: None,
            talent_shield: None,
            charged_cleanse: false,
            mode: None,
            special: None,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Hot {
    pub scale: Fp,
    pub low_scale: Fp,
    pub duration: Fp,
    pub interval: Fp,
    pub element: bool,
}

/// Deliberately accept complete, simple descriptions; compound skills are
/// compiled separately so a healing keyword never labels extra clauses done.
pub fn compile(lv: &Value) -> Option<Plan> {
    if let Some(channel) = crate::healing_channel::compile(lv) {
        return Some(Plan {
            trigger: Trigger::Immediate,
            scale: Fp::ZERO,
            self_max_hp: false,
            targets: usize::MAX,
            below_half: false,
            hot: None,
            resistance: None,
            defense: None,
            abnormal_first: false,
            splash: false,
            channel: Some(std::sync::Arc::new(channel)),
            ..Default::default()
        });
    }
    if let Some(mode) = crate::healing_modes::compile(lv) {
        return Some(Plan {
            scale: Fp::ZERO,
            targets: usize::MAX,
            mode: Some(std::sync::Arc::new(mode)),
            ..Default::default()
        });
    }
    if let Some(special) = crate::healing_special::compile(lv) {
        return Some(Plan {
            special: Some(special),
            ..Default::default()
        });
    }
    let bb = blackboard(&lv["blackboard"]);
    if bb.values().any(|v| !v.is_finite()) {
        return None;
    }
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let value = |k: &str| bb.get(k).copied().map(Fp::from_data);
    if text.starts_with("立即进行一次治疗") && text.contains("元素损伤") {
        return Some(Plan {
            trigger: Trigger::Immediate,
            scale: Fp::ONE,
            elemental: value("trait_scale")?,
            elemental_first: true,
            ..Default::default()
        });
    }
    if text.starts_with("下次治疗") && text.contains("元素损伤") {
        if text.contains("秒内每秒恢复") {
            return Some(Plan {
                trigger: Trigger::NextHeal,
                targets: 2,
                elemental: Fp::from_data(0.5),
                elemental_first: true,
                hot: Some(Hot {
                    scale: value("glider_s_1.ep_heal_ratio")?,
                    low_scale: value("glider_s_1.ep_heal_ratio")?,
                    duration: value("glider_s_1.duration")?,
                    interval: value("glider_s_1.interval")?,
                    element: true,
                }),
                ..Default::default()
            });
        }
        return Some(Plan {
            trigger: Trigger::NextHeal,
            scale: value("heal_scale")?,
            elemental: value("ep_heal_ratio")?,
            elemental_first: true,
            ..Default::default()
        });
    }
    if text.starts_with("下次治疗") && text.contains("治疗的跳跃次数") {
        return Some(Plan {
            trigger: Trigger::NextHeal,
            scale: value("heal_scale")?,
            targets: bb.get("chain.max_target").copied()? as usize,
            chain: true,
            ..Default::default()
        });
    }
    if text.starts_with("下次治疗") && text.contains("天赋附加屏障效果") {
        return Some(Plan {
            trigger: Trigger::NextHeal,
            scale: value("heal_scale")?,
            targets: 3,
            chain: true,
            shield_multiplier: Some(value("shield_scale_skill")?),
            ..Default::default()
        });
    }
    if text.starts_with("立刻恢复攻击范围内最多") && text.contains("蓄力额外效果")
    {
        return Some(Plan {
            scale: value("heal_scale")?,
            targets: bb.get("max_target").copied()? as usize,
            charged_cleanse: true,
            ..Default::default()
        });
    }
    let hot = if text.contains("每秒持续恢复") {
        Some(Hot {
            scale: value("heal_scale")?,
            low_scale: value("heal_scale_2")?,
            duration: value("duration")?,
            interval: value("interval")?,
            element: false,
        })
    } else if text.contains("每秒受到一次") && text.contains("并获得抵抗") {
        Some(Hot {
            scale: value("heal_scale")?,
            low_scale: value("heal_scale")?,
            duration: value("status_resistance[limit]")?,
            interval: value("interval")?,
            element: false,
        })
    } else if text.contains("下次攻击使目标和周围的友军每秒受到") {
        Some(Hot {
            scale: value("aura.heal_scale")?,
            low_scale: value("aura.heal_scale")?,
            duration: value("aura.projectile_life_time")?,
            interval: value("aura.interval")?,
            element: false,
        })
    } else {
        None
    };
    if let Some(hot) = hot {
        if hot.interval <= Fp::ZERO || hot.duration <= Fp::ZERO {
            return None;
        }
        let next = text.starts_with("下次");
        return Some(Plan {
            trigger: if next {
                Trigger::NextHeal
            } else {
                Trigger::Immediate
            },
            scale: if next { Fp::ONE } else { Fp::ZERO },
            self_max_hp: false,
            targets: if text.contains("所有友方单位") {
                usize::MAX
            } else {
                bb.get("max_target").copied().unwrap_or(1.0) as usize
            },
            below_half: false,
            include_full: !next,
            resistance: text.contains("并获得抵抗").then_some(hot.duration),
            defense: None,
            abnormal_first: text.contains("优先选择处于异常"),
            splash: text.contains("目标和周围"),
            hot: Some(hot),
            channel: None,
            ..Default::default()
        });
    }
    let scale = value("heal_scale")?;
    let next = text.starts_with("下次治疗")
        || text.starts_with("下一次攻击")
        || text.starts_with("下次攻击会恢复");
    let self_max_hp = text.starts_with("立即恢复最大生命的");
    let area = text.starts_with("立即恢复攻击范围内所有友方单位")
        || text.starts_with("治疗附近一定范围内的所有友军")
        || text.starts_with("立即对攻击范围内的所有目标进行一次治疗");
    let resistance = if text.contains("并使其获得抵抗") {
        Some(value("status_resistance[limit]")?)
    } else {
        None
    };
    let defense = if text.contains("目标防御力+") && text.contains("不可叠加") {
        Some((value("def")?, value("duration")?))
    } else {
        None
    };
    let plain_keys = bb.keys().all(|k| {
        matches!(
            k.as_str(),
            "heal_scale"
                | "ct"
                | "cnt"
                | "max_target"
                | "status_resistance[limit]"
                | "def"
                | "duration"
                | "one_minus_status_resistance"
        )
    });
    let instant_single = text.starts_with("立即进行一次治疗") && defense.is_some();
    if !plain_keys || !(self_max_hp || area || next || instant_single) {
        return None;
    }
    // A replacement containing secondary effects needs its own complete plan.
    if text.contains("屏障") || text.contains("元素") || text.contains("跳跃") {
        return None;
    }
    let targets = if area {
        usize::MAX
    } else if text.contains("额外治疗") {
        bb.get("max_target").copied().unwrap_or(2.0) as usize
    } else {
        1
    };
    Some(Plan {
        trigger: if next {
            Trigger::NextHeal
        } else {
            Trigger::Immediate
        },
        scale,
        self_max_hp,
        targets,
        below_half: text.contains("血量不足一半"),
        hot: None,
        resistance,
        defense,
        abnormal_first: text.contains("优先选择处于异常"),
        splash: false,
        channel: None,
        ..Default::default()
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn refuses_a_healing_word_with_unimplemented_extra_effects() {
        let lv = json!({"description":"下次治疗可以恢复相当于攻击力{heal_scale:0%}的生命，并永久改变地形", "blackboard":[{"key":"heal_scale","value":2.0},{"key":"terrain","value":2.0}]});
        assert!(compile(&lv).is_none());
    }
    #[test]
    fn missing_authored_scale_is_not_zero_healing() {
        assert!(compile(
            &json!({"description":"立即恢复最大生命的{heal_scale:0%}","blackboard":[]})
        )
        .is_none());
    }
}
