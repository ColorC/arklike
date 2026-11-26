//! [STUB CastTokenSkill] Literal trap-trigger effects from skill text and blackboards.
use crate::{
    crowd_summons,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum Plan {
    Root {
        scale: Fp,
        area: bool,
        duration: Fp,
        single: Option<(usize, Fp)>,
    },
    Defense {
        scale: Fp,
        ratio: Fp,
        duration: Fp,
    },
    Frost {
        trap_scale: Fp,
        root: Fp,
        attack_scale: Fp,
        times: u32,
    },
    Wulfen {
        scale: Fp,
        ratio: Fp,
        duration: Fp,
    },
    Wang {
        scale: Fp,
        slow: Fp,
        duration: Fp,
    },
}

pub fn compile(lv: &Value) -> Option<(crowd_summons::Plan, Plan)> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || lv["durationType"].as_i64()? != 0 {
        return None;
    }
    let plan = if text.starts_with("被动效果：陷阱触发时对目标造成") && text.contains("束缚")
    {
        Plan::Root {
            scale: Fp::from_data(bb["atk_scale"]),
            area: false,
            duration: Fp::from_data(bb["constraint"]),
            single: None,
        }
    } else if text.starts_with("被动效果：迎宾踏垫触发时造成") {
        Plan::Frost {
            trap_scale: Fp::from_data(bb["trap_atk_scale"]),
            root: Fp::from_data(bb["constraint"]),
            attack_scale: Fp::from_data(bb["atk_scale"]),
            times: bb["times"] as u32,
        }
    } else if text.contains("同时引爆所有已准备就绪的矿石") {
        Plan::Wulfen {
            scale: Fp::from_data(bb["atk_scale"]),
            ratio: Fp::from_data(bb["def"]),
            duration: Fp::from_data(bb["duration"]),
        }
    } else if text.starts_with("被动效果：棋子触发时") && text.contains("连线方向上两侧3格") {
        Plan::Wang {
            scale: Fp::from_data(bb["attack@atk_scale"]),
            slow: Fp::from_data(bb["attack@move_speed"]),
            duration: Fp::from_data(bb["attack@duration"]),
        }
    } else if text.starts_with("被动效果：陷阱触发时对目标造成") && text.contains("防御力")
    {
        Plan::Defense {
            scale: Fp::from_data(bb["atk_scale"]),
            ratio: Fp::from_data(bb["def"]),
            duration: Fp::from_data(bb["duration"]),
        }
    } else if text.starts_with("被动效果：陷阱触发时对周围所有目标造成") {
        Plan::Root {
            scale: Fp::from_data(bb["atk_scale"]),
            area: true,
            duration: Fp::from_data(bb["duration"]),
            single: Some((bb["cnt_2"] as usize, Fp::from_data(bb["duration_2"]))),
        }
    } else {
        return None;
    };
    let mut base = if matches!(plan, Plan::Wulfen { .. }) {
        crowd_summons::Plan {
            kind: crowd_summons::Kind::Trap,
            duration: Fp::from_data(lv["duration"].as_f64()?),
            gain: bb["cnt"] as u32,
            atk: Fp::ZERO,
            def: Fp::ZERO,
            res: Fp::ZERO,
            interval: Fp::ONE,
            scale: Fp::from_data(bb["atk_scale"]),
            dtype: crate::data::DamageType::Physical,
            stun: Fp::ZERO,
            sluggish: Fp::ZERO,
            root: Fp::ZERO,
            force: None,
            radius: Fp::from_data(1.7),
            trigger_radius: Fp::from_data(0.4),
            remote: true,
            chain: false,
            stone: false,
            hitrate: Fp::ZERO,
            hitrate_magical: Fp::ZERO,
            shortened: Fp::ZERO,
            targets: 1,
            penetrate: Fp::ZERO,
            magic_fragile: Fp::ONE,
            grant_at_end: false,
            area: true,
            armor_reduction: Fp::ZERO,
            barrier: Fp::ZERO,
            extra_bullets: 0,
            range_extend: 0,
            attack_speed: Fp::ZERO,
            recall_low: Fp::ZERO,
            mode_scale: Fp::ZERO,
            necras: None,
            necras_basic: None,
            cold: Fp::ZERO,
            svash_cost: 0,
            svash_cost_per_interval: 0,
            deck_max_stack: 0,
            range: String::new(),
        }
    } else {
        crowd_summons::compile(lv)?
    };
    base.stone = matches!(&plan, Plan::Wang { .. });
    // Triggering uses the occupied tile; the damage radius is a separate area.
    base.trigger_radius = Fp::from_data(0.4);
    Some((base, plan))
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn root_and_single_target_duration_come_from_the_blackboard() {
        let lv = serde_json::json!({"description":"被动效果：陷阱触发时对周围所有目标造成{atk_scale:0%}的物理伤害，并使其束缚{duration}秒,如果陷阱只命中{cnt_2}名敌人，则使其束缚{duration_2}秒\n主动效果：立即获得一个陷阱","durationType":0,"duration":-1.0,"blackboard":[{"key":"cnt","value":1.0},{"key":"atk_scale","value":3.0},{"key":"cnt_2","value":1.0},{"key":"duration","value":3.5},{"key":"duration_2","value":6.0}]});
        let (base, plan) = compile(&lv).unwrap();
        assert_eq!(base.gain, 1);
        assert_eq!(base.trigger_radius, Fp::from_data(0.4));
        match plan {
            Plan::Root {
                scale,
                area,
                duration,
                single,
            } => {
                assert_eq!(scale, Fp::from_data(3.0));
                assert!(area);
                assert_eq!(duration, Fp::from_data(3.5));
                assert_eq!(single, Some((1, Fp::from_data(6.0))));
            }
            _ => panic!("root plan"),
        }
    }
}
