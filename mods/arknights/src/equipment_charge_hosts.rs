//! [STUB CastSkillWithCost/RetriggerableCastSkillWithCost/AbilitySequenceGroup]
//! Actual charge talents refine an existing equipment skill consumer.
//! Opener facts are the first sequence child in bindings/skills.json; resource
//! keys select authored data. Shared class/selector rules determine behavior.
use crate::{
    data::GameData,
    fp::Fp,
    skill::{blackboard, render, SkillDef},
};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};
#[derive(Clone, Debug)]
pub struct Talent {
    pub duration_each: Fp,
    pub attack_each: Fp,
    pub predelay_guard: Fp,
}
#[derive(Clone, Debug)]
pub struct Opener {
    pub hits: u32,
    pub scale: Fp,
    pub grid: Vec<(i32, i32)>,
    pub arts: Fp,
    pub animation: String,
    pub guard_seconds: Option<Fp>,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub talent: Talent,
    pub opener: Opener,
}
fn n(x: f64) -> String {
    format!("{x:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
pub fn compile(c: &Value) -> Option<Result<Talent, String>> {
    let bb = blackboard(&c["blackboard"]);
    let (text, _, missing) = render(c["description"].as_str()?, &bb);
    if !missing.is_empty() || bb.values().any(|x| !x.is_finite()) {
        return None;
    }
    let text = text.replace('％', "%");
    let &duration = bb.get("extend_duration_ratio_each")?;
    let &attack = bb.get("catap2_s[atk_equip].atk")?;
    let &guard = bb.get("s2_damage_resistance")?;
    let base=format!("技能期间攻击距离延长。开启技能时施展变形斩造成伤害，同时消耗所有充能，每层使技能持续时间增加{}%",n(duration*100.0));
    // Potential annotations are presentation deltas, already included in BB.
    let mut text = text;
    while let Some(start) = text.find('（') {
        let Some(end) = text[start..].find('）') else {
            break;
        };
        text.replace_range(start..start + end + '）'.len_utf8(), "");
    }
    if text != base && text != format!("{base}且攻击力增加{}%", n(attack * 100.0)) {
        return None;
    }
    Some(
        if bb.len() != 3 || duration < 0.0 || attack < 0.0 || !(0.0..=1.0).contains(&guard) {
            Err("charge talent operands invalid".into())
        } else {
            Ok(Talent {
                duration_each: Fp::from_data(duration),
                attack_each: Fp::from_data(attack),
                predelay_guard: Fp::from_data(guard),
            })
        },
    )
}
#[derive(Deserialize)]
struct Asset {
    sequence_class: String,
    attack_class: String,
    attack: Value,
    range_id: String,
    selector_class: String,
    selector: Value,
    predelay_guard_seconds: Option<f64>,
}
fn assets() -> &'static BTreeMap<String, Asset> {
    static A: OnceLock<BTreeMap<String, Asset>> = OnceLock::new();
    A.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("equipment_charge_openers.json"))
            .expect("equipment charge opener facts")
    })
}
pub fn bind(talent: Talent, skill: &SkillDef, d: &GameData) -> Result<Plan, String> {
    if !skill.prefab.as_ref().and_then(|p|p.talent_probability_cost.as_ref()).is_some_and(|p|matches!(p.kind,crate::talent_probability_cost::Kind::EquipmentCombo|crate::talent_probability_cost::Kind::EquipmentAdapt)) {
        return Err("charge talent active skill host absent".into());
    }
    let key = skill
        .prefab_id
        .as_deref()
        .ok_or("charge skill prefab identity absent")?;
    let a = assets()
        .get(key)
        .ok_or_else(|| format!("charge skill {key} opener asset absent"))?;
    if a.sequence_class != "AbilitySequenceGroup"
        || !matches!(a.attack_class.as_str(), "MeleeAttack" | "MultiMeleeAttack")
        || a.attack["_damageType"] != 1
        || a.attack["_attackType"] != 1
        || a.selector_class != "BlockedOrAdvancedSelector"
        || a.selector["_targetSide"] != 2
        || a.selector["_targetMotion"] != 1
        || a.selector["_limitTargetNum"] != 0
        || a.selector["_limitedMaxTargetNumToBlockedCnt"] != 0
        || a.selector["_ignoreHitRange"] != 0
    {
        return Err("charge opener class/selector contract unsupported".into());
    }
    let key = a.attack["_atkScaleKey"]
        .as_str()
        .ok_or("charge opener atk key absent")?;
    let scale = skill
        .original_blackboard
        .get(key)
        .copied()
        .or_else(|| a.attack["_atkScale"].as_f64())
        .filter(|x| x.is_finite())
        .ok_or("charge opener atk value absent")?;
    let hits = if a.attack_class == "MultiMeleeAttack" {
        1 + a.attack["_additionalTimes"]
            .as_u64()
            .ok_or("charge opener additional count absent")?
    } else {
        1
    };
    let arts = if skill.text.contains("且每一击附带") && skill.text.contains("法术伤害") {
        Fp::from_data(
            *skill
                .original_blackboard
                .get("atk_magic")
                .ok_or("charge opener linked magic operand absent")?,
        )
    } else {
        Fp::ZERO
    };
    Ok(Plan {
        talent,
        opener: Opener {
            hits: hits as u32,
            scale: Fp::from_data(scale),
            grid: d
                .range_grids(&a.range_id)
                .ok_or("charge opener authored range absent")?,
            arts,
            animation: a.attack["_animKey"]
                .as_str()
                .ok_or("charge opener animation absent")?
                .into(),
            guard_seconds: a.predelay_guard_seconds.map(Fp::from_data),
        },
    })
}

/// SpController stores complete extra bars separately from the current bar.
/// Partial SP does not become a full charge and is consumed with the bars.
pub fn charge_count(s: crate::world::SkillState, cost: Fp) -> Result<u32, String> {
    if cost <= Fp::ZERO {
        return Err("charge skill cost must be positive".into());
    }
    let n = s.charges + u32::from(s.sp >= cost);
    if n == 0 {
        return Err("charge skill has no full charge".into());
    }
    Ok(n)
}
