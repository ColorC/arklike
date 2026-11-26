//! [STUB BattleDataConverter] Potential, trust and equipment attribute data.
//! Composition and field writeback follow `AttributesCalculator.TryGetFinalData`
//! (attributes_data.rs); this module only gathers the card's operands.
use crate::{attributes_data, fp::Fp, snapshot::SquadChar};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Plan {
    /// `AttributesCalculator.Input.favorBattlePhase`: the favor_table frame
    /// of the card's favorPoint (0 without trust).
    favor_battle_phase: i64,
    /// Module attribute additions (`FetchUniEquipAttributeAddition`, the
    /// `equipAddValue` operand).
    equip: BTreeMap<String, Fp>,
    /// Potential modifiers (formulaItem, value).
    modifiers: BTreeMap<String, Vec<(i64, Fp)>>,
}
fn field(native: i64) -> Result<&'static str, String> {
    Ok(match native {
        0 => "maxHp",
        1 => "atk",
        2 => "def",
        3 => "magicResistance",
        4 => "cost",
        5 => "blockCnt",
        6 => "moveSpeed",
        7 => "attackSpeed",
        8 => "baseAttackTime",
        13 => "hpRecoveryPerSec",
        14 => "spRecoveryPerSec",
        20 => "tauntLevel",
        21 => "respawnTime",
        24 => "baseForceLevel",
        _ => return Err(format!("potential attribute {native} unsupported")),
    })
}
fn snake(key: &str) -> Result<&'static str, String> {
    Ok(match key {
        "max_hp" => "maxHp",
        "atk" => "atk",
        "def" => "def",
        "magic_resistance" => "magicResistance",
        "cost" => "cost",
        "block_cnt" => "blockCnt",
        "move_speed" => "moveSpeed",
        "attack_speed" => "attackSpeed",
        "base_attack_time" => "baseAttackTime",
        "respawn_time" => "respawnTime",
        "hp_recovery_per_sec" => "hpRecoveryPerSec",
        "sp_recovery_per_sec" => "spRecoveryPerSec",
        "taunt_level" => "tauntLevel",
        "base_force_level" => "baseForceLevel",
        _ => return Err(format!("equipment attribute {key} unsupported")),
    })
}
impl Plan {
    /// Read-only explanation of the actual progression channels. The judge
    /// independently reconstructs these from the selected table inputs.
    pub(crate) fn evidence_terms(&self, name: &str) -> Value {
        serde_json::json!({"favor_battle_phase":self.favor_battle_phase,
            "equipment_addition_raw":self.equip.get(name).copied().unwrap_or(Fp::ZERO).raw(),
            "modifiers":self.modifiers.get(name).into_iter().flatten().map(|&(formula,value)|
                serde_json::json!({"formula":formula,"value_raw":value.raw()})).collect::<Vec<_>>()})
    }

    /// `AttributesCalculator.TryGetFinalData` for the card's
    /// character data `c`: basic data (level and trust frames), then the
    /// attributes potentials or the module touch (L241-317).
    pub(crate) fn attributes(&self, c: &Value, phase: usize, level: i64) -> Result<attributes_data::Data, String> {
        let mut data = attributes_data::basic(c, phase, level, self.favor_battle_phase)?;
        let touched: std::collections::BTreeSet<&String> = self.modifiers.keys().chain(self.equip.keys()).collect();
        for name in touched {
            // _LoadAttributeModifiers: additions / multipliers /
            // final additions add FP(value); final scalers multiply by
            // SharedUtils.ProcessFinalScaler(FP(value)).
            let mut o = attributes_data::Operands::default();
            for &(formula, v) in self.modifiers.get(name).into_iter().flatten() {
                match formula {
                    0 => o.add += v,
                    1 => o.mul += v,
                    2 => o.final_add += v,
                    3 => o.final_scale = o.final_scale.mul(crate::attributes::process_final_scaler(v)),
                    _ => unreachable!(),
                }
            }
            o.equip_add = self.equip.get(name).copied().unwrap_or(Fp::ZERO);
            attributes_data::finish(&mut data, name, o);
        }
        Ok(data)
    }
}
/// favor_table `favorFrames`: the battlePhase of the last frame whose level
/// is at most `favor_point` (the card's `favorBattlePhase`); 0 without trust.
pub(crate) fn favor_battle_phase(favor: &Value, favor_point: i64) -> Result<i64, String> {
    if favor_point < 0 {
        return Err("favorPoint negative".into());
    }
    if favor_point == 0 {
        return Ok(0);
    }
    let frame = favor["favorFrames"]
        .as_array()
        .ok_or("favorFrames missing")?
        .iter()
        .filter(|f| f["level"].as_i64().is_some_and(|v| v <= favor_point))
        .last()
        .ok_or("favorPoint frame missing")?;
    frame["data"]["battlePhase"].as_i64().ok_or_else(|| "favor battlePhase missing".into())
}
pub(crate) fn compile(
    c: &Value,
    sc: &SquadChar,
    favor: &Value,
    equipment: Option<&Value>,
) -> Result<Plan, String> {
    let mut plan = Plan::default();
    let ranks = c["potentialRanks"]
        .as_array()
        .ok_or("potentialRanks missing")?;
    if sc.potential_rank < 0 || sc.potential_rank as usize > ranks.len() {
        return Err("potential rank outside table".into());
    }
    for rank in ranks.iter().take(sc.potential_rank as usize) {
        if rank["buff"].is_null() {
            continue;
        }
        for m in rank["buff"]["attributes"]["attributeModifiers"]
            .as_array()
            .ok_or("potential modifiers missing")?
        {
            if m["loadFromBlackboard"] != false || m["fetchBaseValueFromSourceEntity"] != false {
                return Err("potential dynamic modifier unsupported".into());
            }
            let name = field(
                m["attributeType"]
                    .as_i64()
                    .ok_or("potential attribute type missing")?,
            )?;
            let formula = m["formulaItem"]
                .as_i64()
                .filter(|v| (0..=3).contains(v))
                .ok_or("potential formula invalid")?;
            let v = m["value"]
                .as_f64()
                .filter(|v| v.is_finite())
                .ok_or("potential value invalid")?;
            plan.modifiers
                .entry(name.into())
                .or_default()
                .push((formula, Fp::from_data(v)));
        }
    }
    plan.favor_battle_phase = favor_battle_phase(favor, sc.favor_point)?;
    if let Some(attrs) = equipment {
        for entry in attrs.as_array().ok_or("equipment attributes missing")? {
            let name = snake(
                entry["key"]
                    .as_str()
                    .ok_or("equipment attribute key missing")?,
            )?;
            let v = entry["value"]
                .as_f64()
                .filter(|n| n.is_finite())
                .ok_or("equipment attribute value invalid")?;
            *plan.equip.entry(name.into()).or_default() += Fp::from_data(v);
        }
    }
    Ok(plan)
}
