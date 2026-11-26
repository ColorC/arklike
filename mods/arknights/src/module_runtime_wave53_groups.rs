//! [STUB DelegateTalent/EquipmentData] Fold authored parts with one shared
//! literal effect into its visible owner. All selected operands are mandatory.
use crate::{
    skill::{blackboard, render},
    snapshot::SquadChar,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
fn selected<'a>(phase: &'a Value, sc: &SquadChar) -> Vec<&'a Value> {
    phase["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["isToken"] == false)
        .filter_map(|p| {
            crate::optalent::active_candidate(
                &p["addOrOverrideTalentDataBundle"],
                sc.evolve_phase as i64,
                sc.level,
                sc.potential_rank,
            )
        })
        .collect()
}
fn text(c: &Value) -> String {
    render(
        c["upgradeDescription"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| c["description"].as_str())
            .unwrap_or(""),
        &blackboard(&c["blackboard"]),
    )
    .0
}
fn fist(phase: &Value, sc: &SquadChar) -> Result<Option<BTreeMap<String, f64>>, String> {
    let cs = selected(phase, sc);
    if !cs.iter().any(|c| {
        blackboard(&c["blackboard"]).is_empty() && text(c).contains("触发闪避时下次攻击使目标战栗")
    }) {
        return Ok(None);
    }
    let mut out = BTreeMap::new();
    for c in cs {
        for (k, v) in blackboard(&c["blackboard"]) {
            if matches!(k.as_str(), "def" | "prob" | "not_combat") {
                if !v.is_finite() || out.insert(k, v).is_some() {
                    return Err("module dodge/fear operand duplicate or nonfinite".into());
                }
            }
        }
    }
    if out.len() != 3 {
        return Err("module dodge/fear operands missing".into());
    }
    Ok(Some(out))
}
fn rebirth(phase: &Value, sc: &SquadChar) -> Result<Option<BTreeMap<String, f64>>, String> {
    let cs = selected(phase, sc);
    if !cs
        .iter()
        .any(|c| text(c).contains("攻击速度改为+") && text(c).contains("防御力改为+"))
    {
        return Ok(None);
    }
    let mut out = BTreeMap::new();
    for c in cs {
        for (k, v) in blackboard(&c["blackboard"]) {
            if k.ends_with("[attr].attack_speed") {
                out.insert("$pre_speed".into(), v);
            }
            if k.ends_with("[attr].def") {
                out.insert("$pre_defense".into(), v);
            }
        }
    }
    if out.len() != 2 || out.values().any(|v| !v.is_finite()) {
        return Err("module rebirth initial attribute operands missing".into());
    }
    Ok(Some(out))
}
pub fn project(raw: &Value, phase: &Value, sc: &SquadChar) -> Result<Option<Value>, String> {
    let b = blackboard(&raw["blackboard"]);
    let t = text(raw);
    let extra = if b.is_empty() && t.contains("触发闪避时下次攻击使目标战栗") {
        fist(phase, sc)?
    } else if t.contains("攻击速度改为+") && t.contains("防御力改为+") {
        rebirth(phase, sc)?
    } else {
        None
    };
    // [STUB TextProbability] A displayed potential upgrade is the authored
    // probability even when the replacement board retains its pre-potential value.
    let extra = if extra.is_none()
        && t.starts_with("对目标普通攻击时，有")
        && b.contains_key("prob")
        && b.contains_key("damage_scale")
        && b.contains_key("up_duration")
    {
        let percent = t
            .split_once("有")
            .and_then(|(_, s)| s.split_once('%'))
            .and_then(|(n, _)| n.parse::<f64>().ok())
            .filter(|n| n.is_finite() && (0.0..=100.).contains(n))
            .ok_or("module rendered attack probability missing")?;
        Some(BTreeMap::from([("prob".into(), percent / 100.)]))
    } else {
        extra
    };
    let extra = if extra.is_none()
        && t.contains("原地生成一个属性更强的木偶舞者")
        && !b.contains_key("max_token_cnt")
    {
        let n = t
            .split_once("最多存在")
            .and_then(|(_, s)| s.split_once('个'))
            .and_then(|(s, _)| s.parse::<u32>().ok())
            .filter(|n| *n > 0)
            .ok_or("module corpse summon literal capacity missing")?;
        Some(BTreeMap::from([("max_token_cnt".into(), n as f64)]))
    } else {
        extra
    };
    let Some(extra) = extra else {
        return Ok(None);
    };
    let mut c = raw.clone();
    let bb = c["blackboard"]
        .as_array_mut()
        .ok_or("module grouped blackboard missing")?;
    for (k, v) in extra {
        if let Some(existing) = bb.iter_mut().find(|x| x["key"] == k) {
            existing["value"] = json!(v);
        } else {
            bb.push(json!({"key":k,"value":v}));
        }
    }
    Ok(Some(c))
}
pub fn consumed(raw: &Value, phase: &Value, sc: &SquadChar) -> Result<bool, String> {
    let b = blackboard(&raw["blackboard"]);
    if text(raw).is_empty() {
        if (b.len() == 2 && b.contains_key("prob") && b.contains_key("def")
            || b.len() == 1 && b.contains_key("not_combat"))
            && fist(phase, sc)?.is_some()
        {
            return Ok(true);
        }
        if b.len() == 2
            && b.keys().any(|k| k.ends_with("[attr].attack_speed"))
            && b.keys().any(|k| k.ends_with("[attr].def"))
            && rebirth(phase, sc)?.is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn incomplete_compound_never_claims_its_companions() {
        let sc: SquadChar =
            serde_json::from_value(json!({"charId":"test","evolvePhase":2,"level":60})).unwrap();
        let c = json!({"upgradeDescription":"触发闪避时下次攻击使目标战栗1秒","unlockCondition":{"phase":2,"level":60},"requiredPotentialRank":0,"blackboard":[]});
        assert!(project(&c,&json!({"parts":[{"isToken":false,"addOrOverrideTalentDataBundle":{"candidates":[c.clone()]}}]}),&sc).is_err());
    }
}
