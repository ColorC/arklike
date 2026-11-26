//! [STUB BasicSkill/ReplacementSkill] Remaining literal cloud and healing barriers.
//! Description clauses select behavior; selected-level blackboard keys supply values.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum Effect {
    Spores {
        duration: Fp,
    },
    Barrier {
        duration: Fp,
        defense: Option<Fp>,
        next_heal: bool,
    },
}

pub fn compile(lv: &Value) -> Option<Effect> {
    let bb = blackboard(&lv["blackboard"]);
    if bb.values().any(|v| !v.is_finite()) {
        return None;
    }
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let value = |key: &str| bb.get(key).copied().map(Fp::from_data);
    if text.starts_with("立即投掷一个小瓶")
        && text.contains("孢子群范围内所有敌人")
        && text.contains("停顿")
        && text.contains("失去特殊能力")
        && text.contains("每秒")
    {
        Some(Effect::Spores {
            duration: value("projectile_delay_time")?,
        })
    } else if text.starts_with("下次治疗") && text.contains("屏障") && text.contains("防御力")
    {
        Some(Effect::Barrier {
            duration: value("duration")?,
            defense: Some(value("def")?),
            next_heal: true,
        })
    } else if text.starts_with("立即进行一次治疗") && text.contains("屏障") {
        Some(Effect::Barrier {
            duration: value("duration")?,
            defense: None,
            next_heal: false,
        })
    } else {
        None
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn required_operands_are_not_defaulted() {
        let mut lv = serde_json::json!({"description":"下次治疗使目标获得屏障，同时使目标防御力提升", "blackboard":[{"key":"duration","value":3.0}]});
        assert!(super::compile(&lv).is_none());
        lv["blackboard"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"key":"def","value":0.5}));
        assert!(matches!(
            super::compile(&lv),
            Some(super::Effect::Barrier {
                next_heal: true,
                ..
            })
        ));
    }
}
