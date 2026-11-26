//! [STUB AuraAbility/PassiveBuffAbility/EquipmentData] Selected prose and boards.
//! Same prose selects the same ordinary Host regardless of character identity.
use crate::{
    attributes::{Attr, FormulaItem as F},
    cond::{Cond, CondPart},
    equipment_talent_hosts::{Kind as H, Plan},
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone, Debug)]
pub enum Kind {
    AllyCountAttack {
        count: usize,
        attack: Fp,
    },
    ElementWeak {
        increase: Fp,
        fragile: Fp,
    },
    EnvironmentImmune {
        duration: Fp,
    },
    OnceHeal {
        threshold: Fp,
        heal: Fp,
        physical_reduction: Fp,
    },
    BehindGuard {
        reduction: Fp,
        physical_scale: Fp,
    },
    PalsyAttack {
        scale: Fp,
    },
    SkillSpReceived {
        scale: Fp,
    },
    TacticalTaken {
        scale: Fp,
    },
    BubbleSp {
        chance: f64,
        sp: Fp,
        heal: Fp,
    },
}
fn prose(c: &Value) -> Option<(String, BTreeMap<String, f64>)> {
    let b = blackboard(&c["blackboard"]);
    if b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let raw = [
        "description",
        "upgradeDescription",
        "additionalDescription",
        "overrideDescripton",
    ]
    .into_iter()
    .filter_map(|key| c[key].as_str())
    .find(|s| !s.is_empty())
    .unwrap_or("");
    let (mut t, _, missing) = render(raw, &b);
    if !missing.is_empty() {
        return None;
    }
    if t.is_empty() {
        t = c["$equipmentPhaseText"].as_str().unwrap_or("").to_owned();
    }
    Some((t.replace('％', "%"), b))
}
fn plan(k: Kind) -> Plan {
    Plan {
        kind: H::Wave48B(k),
        profession: String::new(),
        tag: String::new(),
        members: Default::default(),
        skill_index: 0,
        heal_received: Fp::ONE,
        range_override: None,
    }
}
pub fn talent(c: &Value) -> Option<Plan> {
    let (t, b) = prose(c)?;
    let phase = c["$equipmentPhaseText"].as_str().unwrap_or(&t);
    let v = |k: &str| b.get(k).copied().map(Fp::from_data);
    let k = if b.len() == 2
        && b.contains_key("cnt")
        && b.contains_key("atk")
        && t.contains("名及以上其他干员时")
        && t.contains("不受技能影响")
    {
        Kind::AllyCountAttack {
            count: b["cnt"] as usize,
            attack: v("atk")?,
        }
    } else if b.len() == 2
        && b.contains_key("ep_damage_scale")
        && b.contains_key("damage_scale")
        && t.contains("凋亡损伤提高")
        && t.contains("元素脆弱")
    {
        Kind::ElementWeak {
            increase: v("ep_damage_scale")?,
            fragile: v("damage_scale")?,
        }
    } else if b.len() == 1
        && b.contains_key("immune_duration")
        && t.contains("不会受到来自自然环境的伤害和元素损伤")
    {
        Kind::EnvironmentImmune {
            duration: v("immune_duration")?,
        }
    } else if b.contains_key("etlchi_t_2[heal].hp_ratio")
        && t.contains("仅一次立刻回复")
        && t.contains("受到的物理伤害降低")
    {
        Kind::OnceHeal {
            threshold: v("hp_ratio")?,
            heal: v("etlchi_t_2[heal].hp_ratio")?,
            physical_reduction: v("damage_resistance")?,
        }
    } else if b.len() == 2
        && b.contains_key("damage_resistance")
        && b.contains_key("damage_scale")
        && t.contains("自身与身后一格的友军")
        && t.contains("造成的物理伤害提升")
    {
        Kind::BehindGuard {
            reduction: v("damage_resistance")?,
            physical_scale: v("damage_scale")?,
        }
    } else if b.len() == 1
        && b.contains_key("atk_scale")
        && t.contains("攻击处于麻痹状态的目标时")
        && c["$equipmentResource"].is_string()
    {
        Kind::PalsyAttack {
            scale: v("atk_scale")?,
        }
    } else if b.len() == 1
        && b.contains_key("sp_scale_up")
        && phase.contains("技能期间")
        && c["$equipmentResource"].is_string()
    {
        // [STUB SpGainScale] No selected resource body is embedded. The
        // hidden board's sp_scale_up is taken literally as positive SP gain
        // scaling during the selected phase's skill clause; this detail has
        // no independent visible magnitude in the game description.
        Kind::SkillSpReceived {
            scale: v("sp_scale_up")?,
        }
    } else if b.len() == 1
        && b.contains_key("damage_scale")
        && phase.contains("援军受到来自自身阻挡单位的伤害降低")
        && c["$equipmentResource"].is_string()
    {
        Kind::TacticalTaken {
            scale: v("damage_scale")?,
        }
    } else if t.contains("浮泡破碎时")
        && b.contains_key("heal_scale")
        && b.contains_key("prob")
        && b.contains_key("sp")
    {
        Kind::BubbleSp {
            chance: b["prob"],
            sp: v("sp")?,
            heal: v("heal_scale")?,
        }
    } else {
        return None;
    };
    Some(plan(k))
}
/// [STUB AuraAbility] Reuse the already executed literal aura plan; no native
/// component/asset is invented to satisfy its historical prefab classifier.
fn aura(c: &Value, k: crate::talent_aura::Kind, keys: &[&str]) -> Option<crate::opcomp::Route> {
    let (t, b) = prose(c)?;
    if keys.iter().any(|k| !b.contains_key(*k)) {
        return None;
    }
    Some(crate::opcomp::Route::AuraText(crate::talent_aura::Plan {
        kind: k,
        bb: b.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
        range_id: c["rangeId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        grids: None,
        tag: String::new(),
        skill_index: 0,
        text: t,
        groups: Default::default(),
        fever: None,
        source: String::new(),
        candidate: c.clone(),
        token_id: None,
        token_bb: Default::default(),
        summon: None,
    }))
}
pub fn route(c: &Value) -> Option<crate::opcomp::Route> {
    if !c["$equipmentResource"].is_string() {
        return None;
    }
    let (t, mut b) = prose(c)?;
    let number = |v: f64| {
        format!("{v:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    if b.len() == 2
        && b.get("value")
            .is_some_and(|v| *v >= 0. && v.fract() == 0. && *v < i64::MAX as f64)
        && b.get("atk_scale").is_some_and(|v| *v >= 1.)
        && t == format!(
            "攻击重量较重（重量等级大于等于{}）的敌人时，攻击力提升至{}%",
            number(b["value"]),
            number(b["atk_scale"] * 100.)
        )
    {
        // [STUB FilterByTargetMass/AtkScaleUp] Keep existing native bindings
        // on their ordinary compiler path. A complete literal clause whose
        // selected resource has no binding feeds that same HeavyScale host.
        if crate::equipment_runtime::objects(c)
            .and_then(|o| crate::equipment_attack_hosts::compile(c, o))
            .is_some()
        {
            return None;
        }
        return Some(crate::opcomp::Route::AttackText(
            crate::equipment_attack_hosts::Plan {
                source_talent: None,
                kind: crate::equipment_attack_hosts::Kind::HeavyScale {
                    mass: b["value"] as i64,
                    scale: Fp::from_data(b["atk_scale"]),
                },
                initial_cost: 0,
                members: Default::default(),
                range_id: None,
                grids: None,
            },
        ));
    }
    if t.contains("造成致命伤害时使敌人保留1点生命") {
        for (k, v) in blackboard(&c["$equipmentBaseCandidate"]["blackboard"]) {
            if matches!(k.as_str(), "move_speed" | "sp" | "interval") {
                b.entry(k).or_insert(v);
            }
        }
    }
    if (t.contains("持续围绕") && t.contains("微尘")) || t.starts_with("未阻挡敌人时攻击速度")
    {
        return crate::talent_small_a::compile(c, None).map(crate::opcomp::Route::SmallAText);
    }
    use crate::talent_aura::Kind as A;
    if t.contains("装备技能1时") && t.contains("装备技能2时") {
        return aura(c, A::SkillStats, &["atk", "def"]);
    }
    if t.contains("攻击范围内的远程干员最大生命值") {
        return aura(c, A::RangedHp, &["max_hp"]);
    }
    if t.contains("元素损伤累计超过一半") {
        return aura(c, A::ElementGuardHalf, &["ep_damage_resistance"]);
    }
    if t.contains("对空庇护") {
        return aura(c, A::AirGuard, &["damage_resistance"]);
    }
    if t.contains("存在处于凋亡损伤爆发期间") {
        return aura(c, A::BurstAttack, &["atk"]);
    }
    if t.contains("触发麻痹时立即受到") {
        return aura(c, A::PalsyDamage, &["atk_scale"]);
    }
    // [STUB Dying] The selected module replaces only low-health amplification;
    // the original merged board retains down duration, movement and killer SP.
    if t.contains("造成致命伤害时使敌人保留1点生命")
        && ["move_speed", "sp", "interval"]
            .iter()
            .all(|k| b.contains_key(*k))
    {
        return Some(crate::opcomp::Route::SmallBText(
            crate::talent_small_b::Plan {
                kind: crate::talent_small_b::Kind::Dying,
                bb: b.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
                members: vec![],
                definition: Value::Null,
                candidate: c.clone(),
                token: None,
            },
        ));
    }
    None
}
/// [STUB PassiveBuffAbility] Complete trait clauses use ordinary conditions.
pub fn parts(c: &Value) -> Option<Vec<CondPart>> {
    let (t, b) = prose(c)?;
    if t == "不容易受到敌方攻击" && b.len() == 1 && b.get("taunt_level") == Some(&-1.0) {
        return Some(vec![CondPart::AttrWhile {
            cond: None,
            mods: vec![(Attr::TauntLevel, F::Addition, Fp::from_int(-1))],
        }]);
    }
    if b.len() == 2
        && b.contains_key("attack_speed")
        && b.contains_key("hp_ratio")
        && t.starts_with("能够阻挡一个敌人，生命值高于")
        && t.contains("时攻击速度+")
    {
        return Some(vec![CondPart::AttrWhile {
            cond: Some(Cond::SelfHpAbove(Fp::from_data(b["hp_ratio"]))),
            mods: vec![(
                Attr::AttackSpeed,
                F::Addition,
                Fp::from_data(b["attack_speed"]),
            )],
        }]);
    }
    None
}

#[derive(Clone, Debug)]
pub enum Trait {
    HealReceived { scale: Fp },
    FirstRespawnExtra { scale: Fp },
}
pub fn trait_plan(c: &Value) -> Option<crate::equipment_trait_hosts::Plan> {
    let (t, b) = prose(c)?;
    if b.len() == 2
        && b.contains_key("hp_ratio")
        && b.contains_key("attack_speed")
        && t.starts_with("能够阻挡一个敌人，生命值高于")
        && t.contains("时攻击速度+")
    {
        return Some(crate::equipment_trait_hosts::Plan {
            parts: parts(c)?,
            ordinary_description: Some("能够阻挡一个敌人".into()),
            ..Default::default()
        });
    }
    let e = if b.len() == 1 && b.contains_key("heal_scale") && t.contains("受到的治疗效果提升")
    {
        Trait::HealReceived {
            scale: Fp::from_data(b["heal_scale"]),
        }
    } else if b.len() == 1
        && b.contains_key("respawn_time")
        && t.contains("首次撤退再部署时间额外减少")
    {
        Trait::FirstRespawnExtra {
            scale: Fp::from_data(1. + b["respawn_time"]),
        }
    } else {
        return None;
    };
    Some(crate::equipment_trait_hosts::Plan {
        effects: vec![crate::equipment_trait_hosts::Effect::Wave48B(e)],
        ..Default::default()
    })
}
/// [STUB DecklikeRuntimeCostTalent] The authored advanced build state1
/// selects the first deployment; _checkValidBySkillIndex filters the installed
/// definition. The existing ordinary first-cost consumer owns its card lifetime.
pub fn hidden_cost(
    c: &Value,
    o: &crate::opcomp::TalentObjs,
    skill_index: usize,
) -> Option<Result<Option<crate::equipment_attack_hosts::Plan>, String>> {
    let b = blackboard(&c["blackboard"]);
    if b.len() != 1 || !b.contains_key("runtime_cost") {
        return None;
    }
    // Complete first-deployment prose already owns the ordinary price path.
    // The hidden metadata adapter must not replace that proven consumer.
    if crate::equipment_attack_hosts::compile(c,o).is_some(){return None;}
    let tc = o
        .comps
        .iter()
        .find(|x| x.class == "DecklikeRuntimeCostTalent")?;
    Some((|| {
        let value = b["runtime_cost"];
        if !value.is_finite() || value.fract() != 0.0 {
            return Err("hidden runtime cost must be a finite integer".into());
        }
        if tc
            .opts
            .get("_advancedCardBuildState")
            .and_then(Value::as_i64)
            != Some(1)
        {
            return Err("hidden runtime cost build-state branch not first deployment".into());
        }
        let scale = tc
            .opts
            .get("_costScale")
            .ok_or("hidden cost scale absent")?;
        if scale["_serializedValue"].as_i64() != Some(Fp::ONE.raw()) && scale.as_f64() != Some(1.) {
            return Err("hidden runtime cost scale unsupported".into());
        }
        let options = tc
            .opts
            .get("_options")
            .ok_or("hidden runtime cost selector absent")?;
        let selector = options["selector"]
            .as_object()
            .ok_or("hidden runtime cost selector invalid")?;
        if selector.get("onlySelectMe").and_then(Value::as_i64) != Some(1)
            || selector.iter().any(|(k, v)| {
                k != "onlySelectMe"
                    && !(v.as_i64() == Some(0)
                        || v.as_bool() == Some(false)
                        || v.as_str() == Some("")
                        || v.as_array().is_some_and(Vec::is_empty))
            })
        {
            return Err("hidden runtime cost requires authored only-self selector".into());
        }
        let skills = tc
            .opts
            .get("_checkValidBySkillIndex")
            .and_then(Value::as_array)
            .ok_or("hidden runtime cost skill filter absent")?;
        if skills.iter().any(|s| s.as_u64().is_none()) {
            return Err("hidden runtime cost skill index invalid".into());
        }
        if !skills.is_empty()
            && !skills
                .iter()
                .any(|s| s.as_u64() == Some(skill_index as u64))
        {
            return Ok(None);
        }
        Ok(Some(crate::equipment_attack_hosts::Plan {
            source_talent: None,
            kind: crate::equipment_attack_hosts::Kind::FirstDeployCost {
                delta: value as i64,
            },
            initial_cost: 0,
            members: Default::default(),
            range_id: None,
            grids: None,
        }))
    })())
}

#[cfg(all(test, feature = "repo-tests"))]
mod first_cost_tests {
    use super::*;
    #[test]
    fn complete_first_cost_text_keeps_the_existing_consumer(){
        let c=serde_json::json!({"$equipmentResource":"first_cost","description":"首次部署时部署费用-4","blackboard":[{"key":"runtime_cost","value":-4}]});
        let mut o=crate::opcomp::TalentObjs::default();
        o.comps.push(crate::prefab::Comp{class:"DecklikeRuntimeCostTalent".into(),..Default::default()});
        assert!(matches!(crate::equipment_attack_hosts::compile(&c,&o).unwrap().kind,crate::equipment_attack_hosts::Kind::FirstDeployCost{delta:-4}));
        assert!(hidden_cost(&c,&o,0).is_none());
    }
}
