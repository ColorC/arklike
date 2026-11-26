//! [STUB DecklikeRuntimeCostTalent/PassiveBuffAbility] The selected module's prose
//! supplies a first-card discount, one immediate redeployment and range echo.
use crate::{
    equipment_talent_hosts::{Kind as Host, Plan},
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum Kind {
    CostRevive {
        scale: Fp,
    },
    Peak {
        interval: Fp,
        drain: Fp,
        stop: Fp,
        low: Fp,
        high: Fp,
        low_atk: Fp,
        high_atk: Fp,
    },
    Echo {
        speed: Fp,
    },
}
fn plan(kind: Kind) -> Plan {
    Plan {
        kind: Host::Wave54Phoenix(kind),
        profession: String::new(),
        tag: String::new(),
        members: Default::default(),
        skill_index: 0,
        heal_received: Fp::ONE,
        range_override: None,
    }
}
pub fn talent(c: &Value) -> Option<Plan> {
    if !c["$equipmentResource"].is_string() {
        return None;
    }
    let b = blackboard(&c["blackboard"]);
    if b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let phase = render(c["$equipmentPhaseText"].as_str()?, &Default::default()).0;
    if c["$equipmentGameTag"] != "roguelike" {
        return None;
    }
    let v = |key: &str| b.get(key).copied().map(Fp::from_data);
    if phase.contains("首次部署时降低50%部署费用")
        && phase.contains("倒下时仅一次立即重新部署")
        && b.len() == 1
        && b.get("cost_scale") == Some(&0.5)
    {
        return Some(plan(Kind::CostRevive {
            scale: v("cost_scale")?,
        }));
    }
    if !phase.contains("精力充沛")
        || !phase.contains("攻击力加成提升100%")
        || !phase.contains("最近部署的另一名干员的攻击范围再度施放")
    {
        return None;
    }
    if b.len() == 7 && b.contains_key("phenxi_t_1[peak_1].peak_performance.atk") {
        let k = Kind::Peak {
            interval: v("interval")?,
            drain: v("hp_ratio")?,
            stop: v("min_hp_ratio")?,
            low: v("phenxi_t_1[peak_1].peak_performance.hp_ratio")?,
            high: v("phenxi_t_1[peak_2].peak_performance.hp_ratio")?,
            low_atk: v("phenxi_t_1[peak_1].peak_performance.atk")?,
            high_atk: v("phenxi_t_1[peak_2].peak_performance.atk")?,
        };
        if let Kind::Peak {
            interval,
            drain,
            stop,
            low,
            high,
            low_atk,
            high_atk,
        } = k
        {
            if interval <= Fp::ZERO
                || drain < Fp::ZERO
                || stop < Fp::ZERO
                || low != Fp::from_data(0.5)
                || high != Fp::from_data(0.8)
                || low_atk != Fp::from_data(0.5)
                || high_atk != Fp::ONE
            {
                return None;
            }
        }
        return Some(plan(k));
    }
    if b.is_empty() {
        return Some(plan(Kind::Echo { speed: Fp::ZERO }));
    }
    if b.len() == 1 && b.get("attack_speed") == Some(&30.) && phase.contains("该干员额外获得30攻速")
    {
        return Some(plan(Kind::Echo {
            speed: v("attack_speed")?,
        }));
    }
    None
}

/// [STUB PassiveBuffAbility/phenxi_e_004_tr] This empty trait board installs
/// the redeployment half of the same DISPLAY sentence whose cost talent owns
/// the executable CostRevive host. Validate both selected native carriers so
/// the trait neither duplicates that host nor silently accepts an unknown buff.
pub fn trait_plan(
    c: &Value,
    phase: &Value,
    elite: i64,
    level: i64,
    potential: i64,
) -> Option<crate::equipment_trait_hosts::Plan> {
    if c["blackboard"].as_array().is_none_or(|b| !b.is_empty())
        || phase["$equipmentGameTag"] != "roguelike"
    {
        return None;
    }
    let parts = phase["parts"].as_array()?;
    let display = parts
        .iter()
        .filter(|p| p["target"] == "DISPLAY" && p["isToken"] == false)
        .filter_map(|p| {
            crate::optalent::active_candidate(
                &p["overrideTraitDataBundle"],
                elite,
                level,
                potential,
            )
        })
        .filter_map(|c| c["additionalDescription"].as_str())
        .map(|s| render(s, &Default::default()).0)
        .find(|s| s == "在集成战略中，首次部署时降低50%部署费用，且在倒下时仅一次立即重新部署")?;
    let paired_trait = parts
        .iter()
        .filter(|p| p["target"] == "TRAIT" && p["isToken"] == false)
        .any(|p| {
            let Some(raw) = crate::optalent::active_candidate(
                &p["overrideTraitDataBundle"],
                elite,
                level,
                potential,
            ) else {
                return false;
            };
            if raw != c {
                return false;
            }
            let Some(resource) = p["resKey"].as_str() else {
                return false;
            };
            crate::equipment_runtime::objects(&crate::equipment_runtime::candidate(raw, resource))
                .is_some_and(|o| {
                    o.comps.iter().any(|part| {
                        part.class == "PassiveBuffAbility"
                            && part
                                .buffs
                                .values()
                                .flatten()
                                .any(|buff| buff.template == "phenxi_e_004_tr")
                    })
                })
        });
    if !paired_trait {
        return None;
    }
    let paired_host=parts.iter().filter(|p|p["target"]=="TALENT"&&p["isToken"]==false).any(|p|{
        let Some(raw)=crate::optalent::active_candidate(&p["addOrOverrideTalentDataBundle"],elite,level,potential)else{return false;};
        let Some(resource)=p["resKey"].as_str()else{return false;};
        let mut selected=crate::equipment_runtime::candidate(raw,resource);
        if !crate::equipment_runtime::objects(&selected).is_some_and(|o|o.comps.iter().any(|part|part.class=="DecklikeRuntimeCostTalent")){return false;}
        selected["$equipmentGameTag"]=phase["$equipmentGameTag"].clone();selected["$equipmentPhaseText"]=serde_json::json!(display);
        talent(&selected).is_some_and(|p|matches!(p.kind,Host::Wave54Phoenix(Kind::CostRevive{scale})if scale==Fp::from_data(0.5)))
    });
    paired_host.then(crate::equipment_trait_hosts::Plan::default)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn a_partial_or_non_roguelike_echo_does_not_compile() {
        let mut c = serde_json::json!({"$equipmentResource":"resource","$equipmentGameTag":"roguelike","$equipmentPhaseText":"精力充沛时攻击力加成提升100%，最近部署的另一名干员的攻击范围再度施放","blackboard":[{"key":"attack_speed","value":30.0}]});
        assert!(talent(&c).is_none());
        c["blackboard"] = serde_json::json!([]);
        assert!(talent(&c).is_some());
        c["$equipmentGameTag"] = serde_json::json!("normal");
        assert!(talent(&c).is_none());
    }
}
