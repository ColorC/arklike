//! [STUB BasicSkill/ReplacementSkill] Special O04 prose plans.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum Special {
    Chyue { required_casts: u32, radius: Fp },
    Fuze { max_uses: u32, count: u32, radius: Fp },
    Headb2 { atk_base: Fp, atk_step: Fp, hits: u32, splash_bonus: Fp, root: Fp },
    Melnte { minimum_scale: Fp },
    Oblvns { scales: Vec<Fp> },
    Phenxi { trail_scale: Fp, distance: Fp },
    Zuole { hits: u32, targets: usize, last_bonus: Fp, stun: Fp, shield_scale: Fp, shield_cap: Fp, shield_duration: Fp },
    Narant { scale: Fp, range_delta: i32, bounces: usize },
}

pub fn compile(lv: &Value) -> Option<Special> {
    let bb = blackboard(&lv["blackboard"]);
    if bb.values().any(|v| !v.is_finite()) || lv["durationType"].as_i64()? != 0 {
        return None;
    }
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let value = |key: &str| bb.get(key).copied().map(Fp::from_data);
    if text.starts_with("对目标及其周围") && text.contains("累计使用五次技能后") {
        Some(Special::Chyue { required_casts: value("cast_cnt")?.to_f64().max(1.0) as u32, radius: Fp::from_data(1.1) })
    } else if text.starts_with("开启技能时") && text.contains("霰射炸药") {
        Some(Special::Fuze { max_uses: value("skill_max_trigger_time")?.to_f64().max(1.0) as u32, count: 5, radius: Fp::from_data(1.1) })
    } else if text.starts_with("攻击力+") && text.contains("五次") && text.contains("高台") {
        Some(Special::Headb2 {
            atk_base: value("atk_base")?,
            atk_step: value("atk_step")?,
            hits: 5,
            splash_bonus: value("splash_atk_scale_bonus")?,
            root: value("unmovable")?,
        })
    } else if text.starts_with("向正前方射击穿透弹") {
        Some(Special::Melnte { minimum_scale: value("scale")? })
    } else if text.starts_with("演奏出8个音符") {
        let keys = ["atk_scale", "atk_scale_2", "atk_scale_3", "atk_scale_4", "atk_scale_5", "atk_scale_6", "atk_scale_7", "atk_scale_8"];
        let mut scales = Vec::new();
        for key in keys { scales.push(value(key)?); }
        Some(Special::Oblvns { scales })
    } else if text.starts_with("向前发射灼痕弹") {
        Some(Special::Phenxi { trail_scale: value("atk_scale_2")?, distance: value("dist")? })
    } else if text.starts_with("立刻对前方进行") && text.contains("屏障") {
        Some(Special::Zuole {
            hits: value("times")?.to_f64().max(1.0) as u32,
            targets: 3,
            last_bonus: value("last_atk_bonus")?,
            stun: value("stun")?,
            shield_scale: value("shield_scale")?,
            shield_cap: value("max_scale")?,
            shield_duration: value("shield_duration")?,
        })
    } else if text.starts_with("可以在下列状态和初始状态间切换") && text.contains("回旋投射物") {
        Some(Special::Narant {
            scale: value("attack@atk_scale")?,
            range_delta: value("ability_range_forward_extend")?.to_f64() as i32,
            bounces: value("attack@times")?.to_f64().max(1.0) as usize,
        })
    } else {
        None
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn missing_note_scale_refuses_the_whole_sequence() {
        let lv = serde_json::json!({"description":"演奏出8个音符。每个音符造成法术伤害", "durationType":0, "blackboard":[{"key":"atk_scale","value":1.0}]});
        assert!(super::compile(&lv).is_none());
    }
}
