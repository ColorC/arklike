//! Native buff-template nodes and events hosted for fan rows only.
//!
//! Native rows naming them stay refused: their frames belong to the
//! alignment line, and line C does not move any of the 453 gate levels.
//! This is the one door: a kind / event listed here is known to the node
//! interpreter only while a fan row binds (`nodes::with_fan_row`, set by
//! `fan_buff.rs` fan_row_spec); the node implementations below do not check
//! it themselves. Which native rows use each entry: C progress.md,
//! "只对同人行开的原版节点".
use crate::{
    attributes::Attr,
    data::DamageType,
    nodes::{BbRef, Op, Role},
};
use serde_json::Value;

/// Node kinds hosted for fan rows only.
pub const KINDS: &[&str] = &[
    "HpRatioToAttributeAdd",
    "HpRatioToAttributeMul",
    "AtkAdditionUpBeforeCalcDamage",
    // AssignAttributeToBB / IsCharacterOrTokenOrTrap: the native route also
    // covers them (G1_SAMI_KINDS, enemy_casting_seal::NODE_KINDS); listed
    // here they change nothing for native rows. Fan rows plan
    // IsCharacterOrTokenOrTrap here (operator holders).
    "AssignAttributeToBB",
    "IsCharacterOrTokenOrTrap",
    // C28 heal-share family (reed2_t_2 / reed2_e_002_t, vampir[in_attack]).
    "IfTargetEqual",
    "AssignDamageValueToBlackboard",
    "FixedValueHeal",
    // C30 damage transfer (skadi2_s_1[protect]: the holder's damage goes to
    // its buff source).
    "DamageSplit",
    // C31 operator relic rows (rogue_2_attr_up[limited],
    // rogue_5_get_atk_when_blocked[stack]).
    "FilterByTargetAttribute",
    "AssignCurrentBlockNumToBB",
    // C39 operator relic row atk_up_when_atk_in_ammo_skill_state (acc046).
    "CheckTargetSkillDurationType",
    // C53 (rogue_3_SPChain[trigger_Attack], rogue_5_relic_legacy_141[modify_sp]).
    "FilterByTargetSPType",
    // D1 difficulty rows (phatm2_s_1[unmove]: the holder's SANITY EP damage
    // taken x ep_damage_scale).
    "EpDamageScale",
    // D1 N15 (rogue_6_ep_dark_fix shape on SANITY): compiled by nodes.rs
    // compile_static_op (its fan branch takes any target role and the five
    // recovery types); listed here so `covers` accepts it on fan rows only.
    "FilterEPBreakRecoveryType",
    "CheckBuffAbnormalFlags",
    "CheckMainBuffId",
    "CheckIfDurationBuff",
    "AssignBuffLifeTimeToBB",
    "SetBuffLifeTimeAndRemainingTime",
    // Original game has no such node. Limbus status criteria authorized 11-25.
    "LimbusCheckMainBuffStatus",
];

/// [STUB literal] AssignDamageValueToBlackboard.Execute  assigns
/// to a string literal not resolved in the dump; every native list that
/// writes it reads it back through FixedValueHeal `_healValueKey: "value"`.
pub const DAMAGE_VALUE_KEY: &str = "value";

/// The run-time blackboard key a fan-only writer node assigns (`nodes.rs`
/// rt_scan asks here, so native lists keep their slot layout).
pub fn rt_write<'a>(class: &str, v: &'a Value) -> Option<&'a str> {
    if !kind_hosted(class) {
        return None;
    }
    match class {
        "AssignDamageValueToBlackboard" => Some(DAMAGE_VALUE_KEY),
        "AssignCurrentBlockNumToBB" => v["_blackboardKey"].as_str().filter(|k| !k.is_empty()),
        "AssignBuffLifeTimeToBB" => v["_blackboardKey"].as_str().filter(|k| !k.is_empty()),
        _ => None,
    }
}
/// Buff events hosted for fan rows only.
pub const EVENTS: &[&str] = &[
    "ON_BEING_CALCULATE_DAMAGE", "ON_TAKE_EP_DAMAGE", "ON_EP_BREAK_START", "ON_EP_BREAK_FINISH",
    "ON_OTHER_BUFF_START", "ON_OTHER_RESISTABLE_BUFF_START",
];

/// ON_OUTPUT_ATK_OR_HEAL on operators runs fan-row graphs only
/// (`Battle::gain_sp`): native rows that list it (rogue_3_SPChain) keep their
/// frames. The event itself compiles for every row (enemies run it natively).

pub fn kind_hosted(k: &str) -> bool {
    KINDS.contains(&k) && crate::nodes::fan_row()
}

pub fn event_hosted(e: &str) -> bool {
    EVENTS.contains(&e) && crate::nodes::fan_row()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    ///  reads the Buff's direct flag and combo masks.
    MainBuffAbnormal { flags: i64, combos: i64, all: bool },
    ///  reads Buff.key.
    MainBuffId(String),
    ///  uses MathUtil.GT(Buff.lifeTime, FP.Zero).
    MainBuffDuration,
    ///  writes Buff.lifeTime to the listener's blackboard.
    AssignMainBuffLife { slot: u8 },
    ///  / set both timers on a LIMITED instance.
    SetMainBuffLife { value: BbRef },
    MainBuffStatus { statuses: Vec<MainBuffStatus>, all: bool },
    /// BaseHpRatioToAttribute.CalculateFinalValue  +
    /// HpRatioToAttributeAdd / Mul.Execute ( / ).
    HpRatio {
        /// `_overrideSource` -> `_hpRatioSource`; otherwise the buff owner.
        src: Option<Role>,
        attr: Attr,
        mul: bool,
        min: BbRef,
        max: BbRef,
        min_default: f32,
        max_default: f32,
        lo: BbRef,
        hi: BbRef,
    },
    /// AtkAdditionUpBeforeCalcDamage.Execute: during
    /// ON_BEING_CALCULATE_DAMAGE, AttackInfo.atkAddition += bb[key] (default
    /// `_defaultValue`) when the packet's damage type passes the filter.
    AtkAddition { dtype: Option<DamageType>, value: BbRef, default: f32 },
    /// IsCharacterOrTokenOrTrap.Execute: the target is a
    /// Character entity (operator, token or trap), i.e. not an enemy; no
    /// target -> false.
    IsCharacter { at: Role },
    /// FilterByTargetAttribute.Execute: target not Unity-null
    /// -> MathUtil.CompareFP(target attribute, rhs, `_condType`); rhs =
    /// FP(bb.GetIntOrDefault(literal, `_value`)) or the float twin with
    /// `_valueFP` by `_useFloat`. The literal is the same string global
    /// AssignDamageValueToBlackboard writes ([STUB literal] `DAMAGE_VALUE_KEY`);
    /// a row whose blackboard carries that key is refused, so the field
    /// default is exact for the rows that bind.
    TargetAttr { at: Role, attr: Attr, cmp: crate::nodes::Cmp, rhs: crate::fp::Fp },
    /// AssignCurrentBlockNumToBB.Execute: target not
    /// Unity-null, a blocker (Character.blockedEnemies or
    /// Enemy.blockedEnemies by class), key not empty -> bb[key] = the
    /// blocked count, true; else false. M1 counts the live enemies whose
    /// blocker is the target.
    BlockNum { at: Role, slot: u8 },
    /// CheckTargetSkillDurationType.Execute: target a
    /// Character (not Unity-null) with a skill and its SkillData, and
    /// `_checkTypes` not empty -> `_checkTypes` contains
    /// skillData.durationType; else false. `types`: bit n = durationType n
    /// (SkillDurationType NONE 0, AMMO 1: skill_table levels carry 0 / 1,
    /// the ammo skills 1).
    SkillDuration { at: Role, types: u8 },
    /// IfTargetEqual.Execute: both targets null ->
    /// `_equalIfBothNull`; otherwise reference equality.
    TargetEqual { a: Role, b: Role, both_null: bool },
    /// FilterByTargetSPType.Execute: GetActionTarget
    /// `_targetType`; an entity with an SpController -> its spType ==
    /// `_spType` (equality, not a mask); else false.
    SpType { at: Role, sp_type: i64 },
    /// AssignDamageValueToBlackboard.Execute: owner present,
    /// context modifier not cancelled; value = Modifier.value x bb[scale]
    /// (default 1), passed through BattleFormula.CalculateDamage unless
    /// `_assignValueWithoutCalculate` (HEAL / PURE pass unchanged); a
    /// positive result goes to `DAMAGE_VALUE_KEY`.
    DamageValue { owner: Role, scale: Option<BbRef>, slot: u8 },
    /// FixedValueHeal.Execute: NewHeal(bb[value] x
    /// bb[heal_scale] (default 1), source, target), then ApplyModifier
    /// (HEAL_FREE blocks unless `_ignoreHealFree`).
    FixedHeal { at: Role, src: Role, value: BbRef, scale: BbRef, ignore_free: bool },
    /// DamageSplit.Execute: target present, context modifier
    /// a damage and not cancelled: CalculateDamageByAtkNoSource(value x
    /// max(0, bb[ratio] (default 1)), target, PURE, `_attackType`) applied
    /// to the target. The holder's own share is cut by the template's next
    /// node (DamageScale `_isOneMinus`).
    DamageSplit { at: Role, ratio: BbRef, attack_type: crate::damage_context::SourceAttackType },
    /// EpDamageScale.Execute, non-stackable form: context
    /// modifier not cancelled; `_filterElementType` -> the modifier's element
    /// must be `_elementType` (else false); value x bb[key] (default 1), or
    /// with `_isOneMinus` value x max(0, 1 - bb[key]); true.
    EpScale { element: Option<u8>, one_minus: bool, key: BbRef },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainBuffStatus {
    Slow,
    Weak,
}

/// [STUB literal] EpDamageScale's default keys (an empty `_customKey`) are
/// unresolved string literals. Native rows naming its templates carry one
/// key each: `ep_damage_scale` for the plain form (skchr_phatm2_1 with
/// phatm2_s_1[unmove], "受到的神经损伤提升至 {ep_damage_scale} 倍") and
/// `ep_damage_resistance` for `_isOneMinus` (element_resistance rows). Inferred.
pub const EP_SCALE_KEY: &str = "ep_damage_scale";
pub const EP_ONE_MINUS_KEY: &str = "ep_damage_resistance";

/// Native ElementType names -> the project's element index (element.rs).
pub fn element_index(v: &Value) -> Option<u8> {
    match v.as_str()? {
        "SANITY" => Some(1),
        "WATER" => Some(2),
        "FIRE" => Some(3),
        "DARK" => Some(4),
        "ANGER" => Some(5),
        _ => None,
    }
}

/// [STUB literal] DamageSplit's ratio key is an unresolved string literal;
/// its only native row (skadi2_s_1[protect], skill skchr_skadi2_1) carries
/// one key, `damage_resistance`, which the same template's DamageScale
/// (`_isOneMinus`) reads too. Inferred.
pub const DAMAGE_SPLIT_KEY: &str = "damage_resistance";

/// Kinds planned here; the other KINDS compile through the ordinary
/// `nodes::compile_op` arm once the door lets them in.
const PLANNED: &[&str] = &[
    "CheckBuffAbnormalFlags",
    "CheckMainBuffId",
    "CheckIfDurationBuff",
    "AssignBuffLifeTimeToBB",
    "SetBuffLifeTimeAndRemainingTime",
    "LimbusCheckMainBuffStatus",
    "HpRatioToAttributeAdd",
    "HpRatioToAttributeMul",
    "AtkAdditionUpBeforeCalcDamage",
    "IsCharacterOrTokenOrTrap",
    "IfTargetEqual",
    "AssignDamageValueToBlackboard",
    "FixedValueHeal",
    "DamageSplit",
    "FilterByTargetAttribute",
    "AssignCurrentBlockNumToBB",
    "CheckTargetSkillDurationType",
    "FilterByTargetSPType",
    "EpDamageScale",
];

pub(crate) fn compile(class: &str, a: &Value, bb: &dyn Fn(&str) -> Option<f64>) -> Option<Result<Op, String>> {
    if !PLANNED.contains(&class) || !kind_hosted(class) {
        return None;
    }
    Some((|| {
        use crate::combo_immune::{native_list_mask, NativeListKind};

        if matches!(class, "CheckBuffAbnormalFlags" | "CheckIfDurationBuff"
            | "AssignBuffLifeTimeToBB" | "SetBuffLifeTimeAndRemainingTime" | "LimbusCheckMainBuffStatus")
            && a["_buffType"] != "MAIN_BUFF"
        {
            return Err(format!("{class} requires _buffType MAIN_BUFF"));
        }
        let key = |field: &str| {
            a[field].as_str().filter(|k| !k.is_empty()).ok_or_else(|| format!("{class} requires {field}"))
        };
        let plan = match class {
            "CheckBuffAbnormalFlags" => Plan::MainBuffAbnormal {
                flags: native_list_mask(&a["_abnormalFlags"], NativeListKind::Flags)?,
                combos: native_list_mask(&a["_abnormalCombos"], NativeListKind::Combos)?,
                all: a["_allMustMatch"] == true,
            },
            "CheckMainBuffId" => Plan::MainBuffId(key("_idToFilter")?.into()),
            "CheckIfDurationBuff" => Plan::MainBuffDuration,
            "AssignBuffLifeTimeToBB" => {
                let key = key("_blackboardKey")?;
                let slot = crate::nodes::rt_index(key)
                    .ok_or_else(|| format!("{class} {key}: no run-time slot"))?;
                Plan::AssignMainBuffLife { slot }
            }
            "SetBuffLifeTimeAndRemainingTime" => Plan::SetMainBuffLife {
                value: crate::nodes::bbref_live(key("_lifeTimeKey")?, bb),
            },
            "LimbusCheckMainBuffStatus" => {
                let statuses = a["_statuses"].as_array().filter(|list| !list.is_empty())
                    .ok_or("LimbusCheckMainBuffStatus requires a nonempty _statuses list")?;
                let statuses = statuses.iter().map(|value| match value.as_str() {
                    Some("SLOW") => Ok(MainBuffStatus::Slow),
                    Some("WEAK") => Ok(MainBuffStatus::Weak),
                    _ => Err(format!("LimbusCheckMainBuffStatus unknown status {value}")),
                }).collect::<Result<Vec<_>, _>>()?;
                Plan::MainBuffStatus { statuses, all: a["_allMustMatch"] == true }
            }
            // Blackboard: `min_hp_ratio` / `max_hp_ratio` (defaults: the
            // node fields) and `min_<attr>` / `max_<attr>` (default 0), the
            // keys native rows carry (rogue_2 relics: min_atk / max_atk).
            "HpRatioToAttributeAdd" | "HpRatioToAttributeMul" => {
                let name = a["_attributeType"].as_str().ok_or("hp ratio attribute missing")?.to_ascii_lowercase();
                let attr = Attr::from_bb_key(&name).ok_or("hp ratio attribute not hosted")?;
                Plan::HpRatio {
                    src: if a["_overrideSource"] == true { Some(crate::nodes::role(&a["_hpRatioSource"], class)?) } else { None },
                    attr,
                    mul: class == "HpRatioToAttributeMul",
                    min: crate::nodes::bbref_live("min_hp_ratio", bb),
                    max: crate::nodes::bbref_live("max_hp_ratio", bb),
                    min_default: a["_minHpRatio"].as_f64().unwrap_or(0.0) as f32,
                    max_default: a["_maxHpRatio"].as_f64().unwrap_or(0.0) as f32,
                    lo: crate::nodes::bbref_live(&format!("min_{name}"), bb),
                    hi: crate::nodes::bbref_live(&format!("max_{name}"), bb),
                }
            }
            "AtkAdditionUpBeforeCalcDamage" => {
                // Native: an empty key makes the node return false every time.
                let key = a["_atkAdditionKey"].as_str().filter(|k| !k.is_empty()).ok_or("AtkAdditionUpBeforeCalcDamage _atkAdditionKey empty")?;
                let dtype = if a["_filterDamageType"] == true {
                    Some(match a["_damageType"].as_str() {
                        Some("PHYSICAL") => DamageType::Physical,
                        Some("MAGICAL") => DamageType::Magical,
                        Some("PURE") => DamageType::True,
                        other => return Err(format!("AtkAdditionUpBeforeCalcDamage _damageType {other:?}")),
                    })
                } else {
                    None
                };
                Plan::AtkAddition { dtype, value: crate::nodes::bbref_live(key, bb), default: a["_defaultValue"].as_f64().unwrap_or(0.0) as f32 }
            }
            "IsCharacterOrTokenOrTrap" => Plan::IsCharacter { at: crate::nodes::role(&a["_targetType"], class)? },
            "FilterByTargetAttribute" => {
                let name = a["_attributeType"].as_str().ok_or("FilterByTargetAttribute _attributeType")?.to_ascii_lowercase();
                let attr = Attr::from_bb_key(&name).ok_or_else(|| format!("FilterByTargetAttribute attribute {name} not hosted"))?;
                let cmp = match a["_condType"].as_str() {
                    Some("LT") => crate::nodes::Cmp::Lt,
                    Some("LE") => crate::nodes::Cmp::Le,
                    Some("GT") => crate::nodes::Cmp::Gt,
                    Some("GE") => crate::nodes::Cmp::Ge,
                    Some("EQUALS") => crate::nodes::Cmp::Eq,
                    other => return Err(format!("FilterByTargetAttribute _condType {other:?}")),
                };
                if bb(DAMAGE_VALUE_KEY).is_some() {
                    return Err(format!("FilterByTargetAttribute: blackboard carries the literal key {DAMAGE_VALUE_KEY}; Host pending"));
                }
                let rhs = if a["_useFloat"] == true {
                    crate::fp::Fp::from_f32(a["_valueFP"].as_f64().unwrap_or(0.0) as f32)
                } else {
                    crate::fp::Fp::from_int(a["_value"].as_i64().unwrap_or(0))
                };
                Plan::TargetAttr { at: crate::nodes::role(&a["_target"], class)?, attr, cmp, rhs }
            }
            "AssignCurrentBlockNumToBB" => {
                let key = a["_blackboardKey"].as_str().filter(|k| !k.is_empty()).ok_or("AssignCurrentBlockNumToBB _blackboardKey empty")?;
                let slot = crate::nodes::rt_index(key).ok_or_else(|| format!("AssignCurrentBlockNumToBB {key}: no run-time slot"))?;
                Plan::BlockNum { at: crate::nodes::role(&a["_targetType"], class)?, slot }
            }
            "CheckTargetSkillDurationType" => {
                let mut types = 0u8;
                for t in a["_checkTypes"].as_array().ok_or("CheckTargetSkillDurationType _checkTypes")? {
                    types |= match t.as_str() {
                        Some("NONE") => 1,
                        Some("AMMO") => 2,
                        other => return Err(format!("CheckTargetSkillDurationType type {other:?}")),
                    };
                }
                Plan::SkillDuration { at: crate::nodes::role(&a["_targetType"], class)?, types }
            }
            "FilterByTargetSPType" => Plan::SpType {
                at: crate::nodes::role(&a["_targetType"], class)?,
                // SpType: INCREASE_WITH_TIME 1, INCREASE_WHEN_ATTACK 2, INCREASE_WHEN_TAKEN_DAMAGE 4.
                sp_type: match &a["_spType"] {
                    Value::Number(n) => n.as_i64().ok_or("FilterByTargetSPType _spType")?,
                    Value::String(s) => match s.as_str() {
                        "INCREASE_WITH_TIME" => 1,
                        "INCREASE_WHEN_ATTACK" => 2,
                        "INCREASE_WHEN_TAKEN_DAMAGE" => 4,
                        other => return Err(format!("FilterByTargetSPType _spType {other}")),
                    },
                    other => return Err(format!("FilterByTargetSPType _spType {other}")),
                },
            },
            "IfTargetEqual" => Plan::TargetEqual {
                a: crate::nodes::role(&a["_target1"], class)?,
                b: crate::nodes::role(&a["_target2"], class)?,
                both_null: a["_equalIfBothNull"] == true,
            },
            "AssignDamageValueToBlackboard" => {
                if a["_assignRealDelta"] == true {
                    return Err("AssignDamageValueToBlackboard _assignRealDelta: Modifier real delta not hosted".into());
                }
                if a["_assignValueWithoutCalculate"] != true && !matches!(a["_damageType"].as_str(), Some("HEAL" | "PURE")) {
                    return Err(format!("AssignDamageValueToBlackboard CalculateDamage as {:?} not hosted", a["_damageType"]));
                }
                let scale = a["_scaleKey"].as_str().filter(|k| !k.is_empty()).map(|k| crate::nodes::bbref_live(k, bb));
                let slot = crate::nodes::rt_index(DAMAGE_VALUE_KEY).ok_or("AssignDamageValueToBlackboard: no run-time slot")?;
                Plan::DamageValue { owner: crate::nodes::role(&a["_owner"], class)?, scale, slot }
            }
            "DamageSplit" => Plan::DamageSplit {
                at: crate::nodes::role(&a["_targetType"], class)?,
                ratio: crate::nodes::bbref_live(DAMAGE_SPLIT_KEY, bb),
                attack_type: crate::damage_context::SourceAttackType::parse(&a["_attackType"])?,
            },
            "FixedValueHeal" => Plan::FixedHeal {
                at: crate::nodes::role(&a["_targetType"], class)?,
                src: crate::nodes::role(&a["_sourceType"], class)?,
                value: crate::nodes::bbref_live(a["_healValueKey"].as_str().filter(|k| !k.is_empty()).ok_or("FixedValueHeal _healValueKey empty")?, bb),
                // [STUB literal] the second key (default 1) is unresolved;
                // enemy_global_aura_runtime reads it as heal_scale too.
                scale: crate::nodes::bbref_live("heal_scale", bb),
                ignore_free: a["_ignoreHealFree"] == true,
            },
            "EpDamageScale" => {
                // Snapshot+0x20 is the context modifier: only modifier events.
                if !crate::nodes::current_cx().modifier {
                    return Err("EpDamageScale outside a modifier context".into());
                }
                for k in ["_isStackable", "_filterApplyWay"] {
                    if a[k] == true {
                        return Err(format!("EpDamageScale {k} not hosted"));
                    }
                }
                let element = if a["_filterElementType"] == true {
                    Some(element_index(&a["_elementType"]).ok_or_else(|| format!("EpDamageScale _elementType {}", a["_elementType"]))?)
                } else {
                    None
                };
                let one_minus = a["_isOneMinus"] == true;
                let key = a["_customKey"].as_str().filter(|k| !k.is_empty()).unwrap_or(if one_minus { EP_ONE_MINUS_KEY } else { EP_SCALE_KEY });
                Plan::EpScale { element, one_minus, key: crate::nodes::bbref_live(key, bb) }
            }
            _ => return Err(format!("{class}: fan-only kind without a plan")),
        };
        Ok(Op::FanOnly(Box::new(plan)))
    })())
}
