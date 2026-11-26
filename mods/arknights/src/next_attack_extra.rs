//! [STUB ReplacementSkill/ReplacementSkillFixed] O09 compound next-attack text.
//! The selected description supplies the branch; atk_scale/times and spData
//! supply all level operands. No character identity grants support.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bounce,
    Cleanse,
    KillRefill,
    ChargedCombo,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub kind: Kind,
    pub scale: Fp,
    pub max_hits: u32,
    pub projectile: Option<(String, Fp)>,
}

pub(crate) fn compile(id: &str, lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    if lv["durationType"] != 0
        || lv["skillType"] != 2
        || lv["duration"].as_f64()? > 0.0
        || lv["rangeId"].as_str().is_some()
        || bb.values().any(|v| !v.is_finite())
    {
        return None;
    }
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let charges = lv["spData"]["maxChargeTime"].as_u64()?;
    let shapes = [
        (Kind::Bounce, "下次攻击造成相当于攻击力<@ba.vup>{atk_scale:0%}</>的物理伤害，并且回旋投射物可以在敌人间重复弹射（最多弹跳<@ba.vup>{times}</>次）".to_string()),
        (Kind::Cleanse, format!("下次攻击造成相当于攻击力<@ba.vup>{{atk_scale:0%}}</>的物理伤害，处于<$ba.debuff>异常状态</>时可以释放技能并清除<$ba.debuff>异常状态</>\\n<@ba.rem>可充能{charges}次</>")),
        (Kind::KillRefill, "下次攻击的攻击力提升至<@ba.vup>{atk_scale:0%}</>，如果将目标击倒则立即恢复所有技力".to_string()),
        (Kind::ChargedCombo, "下次攻击的攻击力提高至<@ba.vup>{atk_scale:0%}</>，并连续攻击两次；\\n<$ba.charged>蓄力</>额外效果：攻击距离<@ba.vup>+2</>，改为连续攻击三次".to_string()),
    ];
    let kind = shapes
        .into_iter()
        .find(|(_, expected)| render(expected, &bb).0 == text)?
        .0;
    let keys: &[&str] = if kind == Kind::Bounce {
        &["atk_scale", "times"]
    } else {
        &["atk_scale"]
    };
    if bb.len() != keys.len()
        || keys.iter().any(|k| !bb.contains_key(*k))
        || bb["atk_scale"] <= 0.0
        || charges == 0
        || (kind == Kind::ChargedCombo && charges != 2)
    {
        return None;
    }
    let max_hits = if kind == Kind::Bounce {
        let n = bb["times"];
        if n < 1.0 || n.fract() != 0.0 || n > u32::MAX as f64 {
            return None;
        }
        n as u32
    } else {
        1
    };
    let projectile = if kind == Kind::Bounce {
        let (key, speed, _) = crate::replacement::literal_projectile(id)??;
        Some((key, Fp::from_data(speed)))
    } else {
        None
    };
    Some(Plan {
        kind,
        scale: Fp::from_data(bb["atk_scale"]),
        max_hits,
        projectile,
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn missing_operands_extra_clauses_and_wrong_charge_contract_refuse() {
        let d = crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        for id in [
            "skchr_brigid_1",
            "skchr_pepe_1",
            "skchr_surtr_1",
            "skchr_vvana_1",
        ] {
            let lv = &d.skill_table[id]["levels"][9];
            assert!(super::compile(id, lv).is_some(), "{id}");
            let mut missing = lv.clone();
            missing["blackboard"] = serde_json::json!([]);
            assert!(super::compile(id, &missing).is_none());
            let mut extra = lv.clone();
            extra["description"] = serde_json::json!(format!(
                "{}，并永久改变地形",
                lv["description"].as_str().unwrap()
            ));
            assert!(super::compile(id, &extra).is_none());
        }
        let mut lv = d.skill_table["skchr_vvana_1"]["levels"][9].clone();
        lv["spData"]["maxChargeTime"] = serde_json::json!(1);
        assert!(super::compile("skchr_vvana_1", &lv).is_none());
    }
}
