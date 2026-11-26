//! [STUB ReplacementSkill/ReplacementSkillFixed] Literal compound clauses.
//! Operands come from the selected blackboard; shapes come from the complete
//! description. This fallback runs only after the original compiler refuses.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Strength,
    LowHp,
    ChargedMagic,
    DoubleArts,
    TripleRefill,
    SurroundCost,
    Bomb,
    Alchemy,
    Battery,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub projectile: Option<(String, Fp)>,
    pub radius: Option<Fp>,
    pub laterano: BTreeSet<String>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values[k]
    }
}

pub(crate) fn compile(id: &str, lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    if bb.values().any(|v| !v.is_finite()) || lv["durationType"] != 0 || lv["skillType"] != 2 {
        return None;
    }
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let (kind, keys): (Kind, &[&str]) = if text.starts_with("下次攻击的攻击力提高至") {
        (Kind::Strength, &["atk_scale"])
    } else if text.contains("不会选择生命值高于一半的敌人作为目标") {
        (Kind::LowHp, &["atk_scale_s1"])
    } else if text.starts_with("下次攻击额外造成")
        && text.contains("蓄力额外效果")
        && text.contains("并使目标晕眩")
    {
        (
            Kind::ChargedMagic,
            &["atk_scale_2", "judge_s_1_enhance_checker.atk_scale", "stun"],
        )
    } else if text.starts_with("下次攻击造成") && text.contains("法术伤害，并连续攻击两次")
    {
        (Kind::DoubleArts, &["atk_scale", "ct"])
    } else if text.starts_with("下次攻击变为三连击")
        && text.contains("另一名开启弹药类技能的【拉特兰】干员补弹")
    {
        (Kind::TripleRefill, &["atk_scale", "charge"])
    } else if text.starts_with("下次攻击对四周所有敌人") && text.contains("部署费用")
    {
        (Kind::SurroundCost, &["atk_scale", "cost", "ct"])
    } else if text.starts_with("下次攻击变为投掷源石炸弹，爆炸范围扩大") {
        (Kind::Bomb, &["atk_scale"])
    } else if text.starts_with("向友方单位投掷一个炼金单元")
        && text.contains("落点和周围8格的友方单位防御力")
    {
        (
            Kind::Alchemy,
            &[
                "projectile_delay_time",
                "def",
                "hp_recovery_per_sec_ratio",
                "projectile_range",
            ],
        )
    } else if text.starts_with("下次攻击对周围8格内所有地面敌人")
        && text.contains("所有可靠电池的装备者回复")
    {
        (Kind::Battery, &["atk_scale", "attack@sp", "ct"])
    } else {
        return None;
    };
    let expected=match kind {
        Kind::Strength=>"下次攻击的攻击力提高至<@ba.vup>{atk_scale:0%}</>".to_string(),
        Kind::LowHp=>"下次攻击造成相当于攻击力<@ba.vup>{atk_scale_s1:0%}</>的物理伤害，不会选择生命值高于一半的敌人作为目标\\n<@ba.rem>可充能2次</>".to_string(),
        Kind::ChargedMagic=>"下次攻击额外造成相当于攻击力<@ba.vup>{atk_scale_2:0%}</>的法术伤害\\n<$ba.charged>蓄力</>额外效果：攻击时攻击力提升至<@ba.vup>{judge_s_1_enhance_checker.atk_scale:0%}</>并使目标晕眩<@ba.vup>{stun}</>秒".to_string(),
        Kind::DoubleArts=>"下次攻击造成相当于攻击力<@ba.vup>{atk_scale:0%}</>的法术伤害，并连续攻击两次\\n<@ba.rem>可充能{ct}次</>".to_string(),
        Kind::TripleRefill=>"下次攻击变为<@ba.vup>三连击</>，每次造成相当于<@ba.vup>{atk_scale:0%}</>攻击力的物理伤害，并为自身周围另一名开启弹药类技能的【拉特兰】干员<$ba.addbullet>补弹</><@ba.vup>{charge}</>发".to_string(),
        Kind::SurroundCost=>"下次攻击对四周所有敌人造成相当于攻击力<@ba.vup>{atk_scale:0%}</>的物理伤害，并获得<@ba.vup>{cost}</>点部署费用\\n<@ba.rem>可充能{ct}次</>".to_string(),
        Kind::Bomb=>"下次攻击变为投掷源石炸弹，爆炸范围<@ba.vup>扩大</>，造成相当于攻击力<@ba.vup>{atk_scale:0%}</>的物理伤害\\n<@ba.rem>可充能2次</>".replace("可充能2次",&format!("可充能{}次",lv["spData"]["maxChargeTime"].as_u64()?)),
        Kind::Alchemy=>"向友方单位投掷一个炼金单元，在<@ba.vup>{projectile_delay_time}</>秒内使落点和周围8格的友方单位防御力<@ba.vup>+{def}</>，每秒回复相当于攻击力<@ba.vup>{hp_recovery_per_sec_ratio:0%}</>的生命值".to_string(),
        Kind::Battery=>"下次攻击对周围8格内所有地面敌人造成相当于攻击力<@ba.vup>{atk_scale:0%}</>的物理伤害，并为所有可靠电池的装备者回复<@ba.vup>{attack@sp}</>点技力\\n<@ba.rem>可充能{ct}次</>".to_string(),
    };
    // Validate the complete compound description; extra clauses keep refusing.
    if render(&expected, &bb).0 != text || bb.keys().any(|k| !keys.contains(&k.as_str())) {
        return None;
    }
    for key in keys {
        if !bb.contains_key(*key) || bb[*key] < 0.0 {
            return None;
        }
    }
    if let Some(ct) = bb.get("ct") {
        if *ct != lv["spData"]["maxChargeTime"].as_f64()? {
            return None;
        }
    }
    let projectile = crate::replacement::literal_projectile(id)?;
    let radius = if kind == Kind::Bomb {
        Some(Fp::from_data(projectile.as_ref()?.2?))
    } else {
        None
    };
    Some(Plan {
        kind,
        values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
        projectile: projectile.map(|(k, s, _)| (k, Fp::from_data(s))),
        radius,
        laterano: Default::default(),
    })
}

pub(crate) fn bind(skill: &mut crate::skill::SkillDef, characters: &Value) {
    let Some(p) = skill.prefab.as_mut() else {
        return;
    };
    let Some(plan) = std::sync::Arc::make_mut(p).replacement_remaining.as_mut() else {
        return;
    };
    let plan = std::sync::Arc::make_mut(plan);
    if plan.kind == Kind::TripleRefill {
        plan.laterano = characters
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, v)| v["nationId"] == "laterano")
            .map(|(k, _)| k.clone())
            .collect();
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn complete_literal_shape_rejects_missing_numbers_and_extra_clauses() {
        let d = crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let id = "skchr_caper_1";
        let lv = &d.skill_table[id]["levels"][9];
        assert!(super::compile(id, lv).is_some());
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
    #[test]
    fn missing_operands_and_unrelated_shapes_do_not_become_complete() {
        let lv = serde_json::json!({"description":"下次攻击额外造成{atk_scale_2}的法术伤害，蓄力额外效果：并使目标晕眩{stun}秒", "skillType":2,"durationType":0,"blackboard":[{"key":"atk_scale_2","value":2.0},{"key":"stun","value":5.0}]});
        assert!(super::compile("skchr_judge_1", &lv).is_none());
        assert!(super::compile("",&serde_json::json!({"description":"永久改变地形","skillType":2,"durationType":0,"blackboard":[]})).is_none());
    }
}
