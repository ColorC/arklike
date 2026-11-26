//! [STUB ReplacementSkill] Literal additional damage on the next attack.
//! Description supplies targets/type; selected atk_scale and rangeId supply operands.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub scale: Fp,
}

pub(crate) fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let expected = "下次攻击对四周所有地面敌人额外造成相当于攻击力<@ba.vup>{atk_scale:0%}</>的<@ba.vup>真实</>伤害";
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if lv["skillType"] != 2
        || lv["durationType"] != 0
        || lv["duration"].as_f64()? != 0.0
        || lv["rangeId"].as_str()?.is_empty()
        || lv["spData"]["maxChargeTime"] != 1
        || !missing.is_empty()
        || text != render(expected, &bb).0
        || bb.len() != 1
    {
        return None;
    }
    let scale = *bb.get("atk_scale")?;
    (scale.is_finite() && scale > 0.0).then(|| Plan {
        scale: Fp::from_data(scale),
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn ordinary_body_uses_the_authored_clip_and_attack_event() {
        let r = crate::attack_timing::lookup("char_1019_siege2", "Default", "Attack").unwrap();
        assert_eq!(r.clip, Some(1.2666666507720947));
        assert_eq!(r.event, Some(0.5));
        assert!(r.refused.is_none());
        for back in [false, true] {
            assert!(crate::attack_timing::compile_dir(Some(r), back, Some(false)).is_ok());
        }
    }

    #[test]
    fn description_and_operands_are_required_without_identity_grants() {
        let d = crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let lv = &d.skill_table["skchr_siege2_1"]["levels"][9];
        assert!(super::compile(lv).is_some());
        for (key, value) in [
            ("blackboard", serde_json::json!([])),
            ("rangeId", serde_json::Value::Null),
            ("duration", serde_json::json!(1)),
            ("description", serde_json::json!("下次攻击造成真实伤害")),
        ] {
            let mut wrong = lv.clone();
            wrong[key] = value;
            assert!(super::compile(&wrong).is_none(), "{key}");
        }
        let mut renamed = lv.clone();
        renamed["prefabId"] = serde_json::json!("text_same_effect");
        assert_eq!(super::compile(lv), super::compile(&renamed));
    }
}
