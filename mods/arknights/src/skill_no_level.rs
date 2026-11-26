//! [STUB BasicSkill/AuraAbility] Literal skills with table data but no prefab.
use crate::{
    fp::Fp,
    skill::{self, Family, HitCc, SkillDef, SkillType},
};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    TokenEvade { probability: Fp, adjacent: bool },
}

/// Legacy token-evasion contract; a null shared cost level needs its caller resource override.
/// Select by description + blackboard shape; shared skills need no caller IDs.
/// The physical/arts-evasion sentence reads `prob`. Shared cost skills are
/// compiled from original ActiveBuff resources after MainSkill resolution.
pub fn compile(skill_id: &str, lv: &Value) -> Option<SkillDef> {
    if !lv.get("prefabId")?.is_null() {
        return None;
    }
    let bb = skill::blackboard(&lv["blackboard"]);
    let (text, _, missing) = skill::render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let probability = "所有机械水獭获得";
    let plan = if text.starts_with(probability) && bb.len() == 1 && lv["skillType"] == 0 {
        let p = *bb.get("prob")?;
        if !(0.0..=1.0).contains(&p) {
            return None;
        }
        let base = format!("所有机械水獭获得{:.0}%的物理和法术闪避", p * 100.0);
        let adjacent = text == format!("{base}\n机械水獭周围四格的友军也获得同样的效果");
        if text != base && !adjacent {
            return None;
        }
        if adjacent && lv["rangeId"] != "x-5" {
            return None;
        }
        Plan::TokenEvade {
            probability: Fp::from_data(p),
            adjacent,
        }
    } else {
        return None;
    };
    let summons = Some({
        Arc::new(crate::crowd_summons::Plan {
            kind: crate::crowd_summons::Kind::Basic,
            ..Default::default()
        })
    });
    let sp = &lv["spData"];
    Some(SkillDef {
        skill_id: skill_id.into(),
        prefab_id: None,
        original_blackboard: bb,
        native_blackboard: crate::active_buff_lifetime::initialized_skill_board(lv),
        skill_type: if lv["skillType"] == 0 {
            SkillType::Passive
        } else {
            SkillType::Manual
        },
        duration_type: lv["durationType"].as_i64()?,
        duration: Fp::from_data(lv["duration"].as_f64()?),
        sp_type: sp["spType"].as_i64()?,
        sp_cost: Fp::from_data(sp["spCost"].as_f64()?),
        init_sp: Fp::from_data(sp["initSp"].as_f64()?),
        increment: Fp::from_data(sp["increment"].as_f64()?),
        max_charge: sp["maxChargeTime"].as_u64()?.max(1) as u32,
        family: Family::Prefab { switch: false },
        text,
        text_unresolved: missing,
        range_id: lv["rangeId"].as_str().map(str::to_string),
        hit_cc: HitCc::default(),
        refusal: None,
        prefab: Some(Arc::new(crate::opskill::SkillPlan {
            no_level: Some(Arc::new(plan)),
            summons,
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        })),
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn refuses_partial_or_unexplained_contracts() {
        let lv = json!({"prefabId":null,"skillType":1,"durationType":0,"duration":8,
            "description":"停止攻击，持续时间内回复总共{value}点部署费用",
            "blackboard":[{"key":"value","value":14},{"key":"cost","value":1},{"key":"interval","value":0.57}],
            "spData":{"spType":1,"spCost":22,"initSp":13,"increment":1,"maxChargeTime":1}});
        assert!(compile("shared", &lv).is_none(), "a null SkillData resource cannot synthesize periodic cost from prose");
        let mut bad = lv.clone();
        bad["description"] = json!("停止攻击，持续时间内回复总共{value}点部署费用并治疗友军");
        assert!(compile("shared", &bad).is_none());
        let mut bad = lv.clone();
        bad["blackboard"][2]["value"] = json!(0);
        assert!(compile("shared", &bad).is_none());
        let mut bad = lv;
        bad["blackboard"].as_array_mut().unwrap().pop();
        assert!(compile("shared", &bad).is_none());
    }
}
