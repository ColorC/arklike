//! [STUB CompareModifierValueWithTargetType/VertifyTarget] Authored conditions
//! read the current packet and the actual source/target; never a preset pass.
use crate::{
    component::TargetFilter,
    fp::Fp,
    nodes::{BbRef, Cmp, Role},
};
use serde_json::Value;

pub const NODE_KINDS: &[&str] = &[
    "FilterByTargetHp",
    "CompareModifierValueWithTargetType",
    "VertifyTarget",
    "InverseDamage",
    "RecordCurrentHpRatio",
    "BleedingDamageIncreasingReset",
    "BleedingDamagePerSec",
    "InterruptCharacterSkill",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// PC91 Execute11eda40: GetActionTarget -> Unity null -> compare
    /// Entity.hp against Blackboard.GetFpOrDefault("hp", serialized FP).
    Hp { at: Role, value: BbRef, fallback: Fp, cmp: Cmp },
    // [STUB RecordCurrentHpRatio/BleedingDamagePerSec/InterruptCharacterSkill]
    // Live Buff time, HP, modifiers and interruption use ordinary Host paths.
    EquipmentDrop {
        choices: Vec<std::sync::Arc<crate::nodes::RuntimeSummonSpec>>,
        no_source: bool,
    },
    KnightCounter {
        normal: Fp,
        enhanced: Fp,
    },
    RecordHp {
        at: Role,
        out: u8,
        offset: Option<BbRef>,
    },
    BleedReset,
    Interrupt {
        at: Role,
        skill: bool,
    },
    Bleed {
        dtype: crate::data::DamageType,
        rate: BbRef,
        base: Option<BbRef>,
        duration: Option<BbRef>,
        max_hp: bool,
        skip: bool,
        ignore_sp: bool,
    },
    Inverse {
        side:i64,
        source: Role,
        dtype: crate::data::DamageType,
        fixed: Option<BbRef>,
        has_source: bool,
        skip: bool,
        filter_cancelled: bool,
    },
    HpRatio {
        at: Role,
        value: BbRef,
        fallback: Fp,
        cmp: Cmp,
    },
    CompareHp {
        at: Role,
        ratio: Fp,
        cmp: Cmp,
    },
    Verify {
        source: Role,
        target: Role,
        filter: TargetFilter,
    },
    OtherBuff {
        at: Role,
        key: String,
        left: String,
        right: Option<String>,
        value: Fp,
        cmp: Cmp,
    },
}

/// [STUB enemy_sydonq_t[inverse_freeze]] Handbook: taking damage applies
/// cold to its source; below half HP the effect is stronger. The two authored
/// freeze blackboard values supply the durations. The old template body uses
/// a flattened frozen flag; use the existing cold/second-cold status path.
pub(crate) fn bind_literal(
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
    enemy: bool,
    known: bool,
) -> Option<Result<Option<crate::component::CBuff>, String>> {
    if b.template == "enemy_vtzepl_equip" {
        return Some(bind_equipment_drop(b, bb, enemy, known));
    }
    if b.template != "enemy_sydonq_t[inverse_freeze]" {
        return None;
    }
    Some((|| {
        let read = |key: &str| {
            b.bb.iter()
                .find(|(k, _, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v, _)| *v)
                .or_else(|| bb(key))
        };
        let normal = read("sydonq_t[freeze1].freeze")
            .ok_or("knight counter normal freeze duration missing")?;
        let enhanced = read("sydonq_t[freeze2].freeze")
            .ok_or("knight counter enhanced freeze duration missing")?;
        if !normal.is_finite() || !enhanced.is_finite() || normal <= 0. || enhanced <= 0. {
            return Err("knight counter invalid durations".into());
        }
        let mut base = b.clone();
        base.template = "empty".into();
        let mut bound = crate::component::bind_buff(&base, bb, enemy, known)?
            .ok_or("knight counter Buff missing")?;
        bound.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
            events: vec![(
                crate::nodes::Ev::TakeDamage,
                vec![crate::nodes::Op::ModifierDamageHost(Box::new(
                    Plan::KnightCounter {
                        normal: Fp::from_data(normal),
                        enhanced: Fp::from_data(enhanced),
                    },
                ))],
            )],
            ..Default::default()
        }));
        Ok(Some(bound))
    })())
}

/// [STUB enemy_vtzepl_equip] "被击倒时…掉落随机装备". The visual
/// projectile does not add a gameplay delay in the prose. Assumption: drop
/// immediately at the corpse tile and choose uniformly among authored items.
/// Spawn through the ordinary runtime-route node, retaining its flags/data.
fn bind_equipment_drop(
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
    enemy: bool,
    known: bool,
) -> Result<Option<crate::component::CBuff>, String> {
    let template = crate::enemy_casting_buff::template_info(&b.template)
        .and_then(|t| t.body.as_ref())
        .ok_or("equipment drop body missing")?;
    let raw = &template["eventToActions"]["ON_OWNER_KILLED"][0]["_actions"][0];
    if !raw["$type"].as_str().is_some_and(|s| {
        s.split(',')
            .next()
            .is_some_and(|s| s.ends_with("+SummonRandomEnemyWithRuntimeRoute"))
    }) {
        return Err("equipment drop action source missing".into());
    }
    let keys = raw["_randomEnemys"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or("equipment drop candidates missing")?;
    let mut choices = Vec::new();
    for key in keys {
        let key = key
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("equipment drop candidate invalid")?;
        let node = serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+SummonEnemyWithRuntimeRoute",
            "_source":raw["_source"],"_target":raw["_source"],"_enemyKey":key,
            "_motionMode":raw["_motionMode"],"_unharmful":raw["_unharmful"],
            "_alwaysCountAsKilled":raw["_alwaysCountAsKilled"],"_waitTime":raw["_waitTime"],
            "_spawnOffset":raw["_offset"],"_addBuffsSource":raw["_source"]});
        let op = crate::nodes::compile_runtime_summon(&node, bb, &|_| None)?;
        let crate::nodes::Op::RuntimeSummon(spec) = op else {
            return Err("equipment drop runtime node missing".into());
        };
        choices.push(spec);
    }
    let no_source = raw["_noSource"]
        .as_bool()
        .ok_or("equipment drop source flag missing")?;
    let mut base = b.clone();
    base.template = "empty".into();
    let mut bound = crate::component::bind_buff(&base, bb, enemy, known)?
        .ok_or("equipment drop Buff missing")?;
    bound.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
        events: vec![(
            crate::nodes::Ev::OwnerKilled,
            vec![crate::nodes::Op::ModifierDamageHost(Box::new(
                Plan::EquipmentDrop { choices, no_source },
            ))],
        )],
        ..Default::default()
    }));
    Ok(Some(bound))
}

pub(crate) fn cmp(v: &Value) -> Result<Cmp, String> {
    Ok(match v.as_str() {
        Some("LT") => Cmp::Lt,
        Some("LE") => Cmp::Le,
        Some("GT") => Cmp::Gt,
        Some("GE") => Cmp::Ge,
        Some("EQUALS" | "EQ") => Cmp::Eq,
        _ => return Err("modifier comparison missing".into()),
    })
}

pub(crate) fn compile(
    class: &str,
    a: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    match class {
        "FilterByTargetHp" => {
            let raw=a["_hpValue"]["_serializedValue"].as_i64()
                .ok_or("FilterByTargetHp serialized FP threshold missing")?;
            Ok(Plan::Hp {
                at:crate::nodes::role(&a["_targetType"],class)?,
                value:crate::nodes::bbref("hp",bb), fallback:Fp::from_raw(raw),
                cmp:cmp(&a["_condType"])? })
        },
        "InterruptCharacterSkill" => {
            if a["_switchOutFromSkillState"]==true || a["_resetAbilityCooldown"] == true
                || a["_resetAbilityCooldownIgnoreAffecting"] == true
            {
                return Err("InterruptCharacterSkill cooldown-reset Host unsupported".into());
            }
            Ok(Plan::Interrupt {
                at: crate::nodes::role(&a["_charFrom"], class)?,
                skill: a["_interruptSkillSelf"] == true,
            })
        }
        "RecordCurrentHpRatio" => {
            let key = a["_recordKey"].as_str().ok_or("HP record key missing")?;
            Ok(Plan::RecordHp {
                at: crate::nodes::role(&a["_ownerType"], class)?,
                out: crate::nodes::rt_index(key).ok_or("HP record slot missing")?,
                offset: (a["_needOffset"] == true).then(|| crate::nodes::bbref(key, bb)),
            })
        }
        "BleedingDamageIncreasingReset" => Ok(Plan::BleedReset),
        "BleedingDamagePerSec" => {
            if a["_isEnvDamage"] == true
                || a["_elementDamageType"] != "NONE"
                || a["_attackType"] != "NORMAL"
            {
                return Err("bleeding alternate packet Host unsupported".into());
            }
            Ok(Plan::Bleed {
                dtype: crate::nodes::dtype(&a["_damageType"])?,
                rate: crate::nodes::bbref(a["_damageKey"].as_str().ok_or("bleed rate key")?, bb),
                base: a["_baseDamageKey"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|k| crate::nodes::bbref(k, bb)),
                duration: if a["_isIncreasingToCap"] == true {
                    Some(crate::nodes::bbref(
                        a["_durationToIncreaseKey"]
                            .as_str()
                            .ok_or("bleed ramp key")?,
                        bb,
                    ))
                } else {
                    None
                },
                max_hp: a["_isRatioToMaxHp"] == true,
                skip: a["_skipModifierEvent"] == true,
                ignore_sp: a["_ignoreForSp"] == true,
            })
        }
        "CompareModifierValueWithTargetType" => {
            if !crate::nodes::current_cx().modifier || a["_targetType"] != "HP" {
                return Err("modifier comparison requires HP packet Host".into());
            }
            Ok(Plan::CompareHp {
                at: crate::nodes::role(&a["_modifierTarget"], class)?,
                ratio: Fp::from_data(
                    a["_ratio"]
                        .as_f64()
                        .ok_or("modifier comparison ratio missing")?,
                ),
                cmp: cmp(&a["_condType"])?,
            })
        }
        "InverseDamage" => {
            if !crate::nodes::current_cx().modifier
                || !matches!(a["_sideMask"].as_str(),Some("ENEMY"|"BOTH_ALLY_AND_ENEMY"|"ALLY"))
                || a["_skipSourceEvent"] == true
                || a["_attackType"] != "NORMAL"
                || a["_damageTypeKey"].as_str().is_some_and(|s| !s.is_empty())
            {
                return Err("InverseDamage alternate packet Host unsupported".into());
            }
            let fixed = if a["_fixValue"] == true {
                Some(crate::nodes::bbref(
                    a["_damageValueKey"]
                        .as_str()
                        .ok_or("inverse value key missing")?,
                    bb,
                ))
            } else {
                None
            };
            if fixed == Some(BbRef::Lit(None)) {
                return Err("inverse fixed damage value missing".into());
            }
            Ok(Plan::Inverse {
                side:match a["_sideMask"].as_str(){Some("ALLY")=>1,Some("BOTH_ALLY_AND_ENEMY")=>3,_=>2},
                source: crate::nodes::role(&a["_sourceType"], class)?,
                dtype: crate::nodes::dtype(&a["_damageType"])?,
                fixed,
                has_source: a["_hasSource"] == true,
                skip: a["_skipModifierEvent"] == true,
                filter_cancelled: a["_filterModifierCancelled"] == true,
            })
        }
        "VertifyTarget" => Ok(Plan::Verify {
            source: crate::nodes::role(&a["_source"], class)?,
            target: crate::nodes::role(&a["_target"], class)?,
            filter: if a["_targetOptions"].is_null() {
                // Assumption: omitted TargetOptions uses hostile units in any motion.
                TargetFilter {
                    same_side: false,
                    side_any: false,
                    motion: 3,
                    category: 1,
                    tf: false,
                    atf: false,
                 selective: None, }
            } else {
                crate::nodes::target_options(&a["_targetOptions"])?
            },
        }),
        _ => Err(format!("modifier Host {class} unsupported")),
    }
}
