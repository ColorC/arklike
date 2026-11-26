//! [STUB BuffToCastTargets] Literal allied triggered effects.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum Plan {
    Pedro {
        targets: usize,
        hp_ratio: Fp,
        scale: Fp,
        duration: Fp,
        taunt: Fp,
    },
    Zebra {
        duration: Fp,
        hot: Fp,
    },
}

pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if missing.iter().any(|key| key != "duration") || lv["durationType"].as_i64()? != 0 {
        return None;
    }
    if text.starts_with("对范围内的") && text.contains("触发型效果") {
        return Some(Plan::Pedro {
            targets: bb["max_target"] as usize,
            hp_ratio: Fp::from_data(bb["hp_ratio"]),
            scale: Fp::from_data(bb["atk_scale"]),
            duration: Fp::from_data(bb["duration"]),
            taunt: Fp::from_data(bb["taunt_level"]),
        });
    }
    if text.starts_with("下一次攻击会使周围血量不足一半") {
        return Some(Plan::Zebra {
            duration: Fp::from_data(lv["duration"].as_f64()?),
            hot: Fp::from_data(bb["hp_recovery_per_sec"]),
        });
    }
    None
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn pedro_reads_every_trigger_operand() {
        let lv = serde_json::json!({"description":"对范围内的{max_target}名干员施加触发型效果：生命值低于{hp_ratio:0%}时，立刻治疗相当于佩德洛{atk_scale:0%}攻击力的生命值且在{duration}秒内不容易受到攻击","durationType":0,"blackboard":[{"key":"max_target","value":3.0},{"key":"hp_ratio","value":0.5},{"key":"atk_scale","value":2.1},{"key":"duration","value":8.0},{"key":"taunt_level","value":-1.0}]});
        match compile(&lv).unwrap() {
            Plan::Pedro {
                targets,
                hp_ratio,
                scale,
                duration,
                taunt,
            } => {
                assert_eq!(targets, 3);
                assert_eq!(hp_ratio, Fp::from_data(0.5));
                assert_eq!(scale, Fp::from_data(2.1));
                assert_eq!(duration, Fp::from_int(8));
                assert_eq!(taunt, -Fp::ONE);
            }
            _ => panic!("pedro plan"),
        }
    }
}
