//! [STUB Act47SideAddForceToBalloon/Act31SideAddAreaPollute/Act31SideCheckRootTilePolluteValue/Act31SideAssignAreaPolluteValueToBB/ApplyFixedElementDamage]
//! Only the original node shapes used by this casting family. Blackboard
//! operands preserve the ordinary runtime family slots, including tile coords.
use crate::{
    fp::Fp,
    nodes::{BbRef, Cmp, Role},
};
use serde_json::Value;

pub(crate) const NODE_KINDS: &[&str] = &[
    "Act47SideAddForceToBalloon",
    "Act31SideAddAreaPollute",
    "Act31SidePurifyAreaPollute",
    "Act31SideCheckRootTilePolluteValue",
    "Act31SideCheckInPolluteArea",
    "Act31SideAssignAreaPolluteValueToBB",
    "ApplyFixedElementDamage",
    "AssignPlayTimeToBB",
    "AssignBuffBlackboard",
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Scalar {
    pub value: BbRef,
    pub fallback: Option<Fp>,
    pub key: String,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    PurifyPollution {
        source: Role,
        value: i32,
    },
    PlayTime {
        slot: u8,
    },
    AssignBuffBlackboard {
        target: Role,
        buff_key: String,
        output: String,
        input: Scalar,
        string: Option<(String, Option<String>)>,
        first: bool,
        source: Option<Role>,
    },
    Balloon {
        at: Role,
        force: Scalar,
        up: bool,
        minus: bool,
        coords: Option<(Scalar, Scalar)>,
        relocate: bool,
    },
    AddPollution {
        source: Role,
        snapshot: bool,
        radius: Fp,
        amount: i32,
        check_tile: bool,
    },
    CheckPollution {
        source: Role,
        compare: Cmp,
        threshold: Scalar,
    },
    InPollution {
        source: Role,
    },
    AssignPollution {
        source: Role,
        slot: u8,
        ratio: bool,
    },
    FixedElement {
        source: Role,
        target: Role,
        element: u8,
        amount: Scalar,
        scale: Scalar,
        allow_no_source: bool,
        environment: bool,
        calculate: bool,
    },
}
fn flag(v: &Value, key: &str, default: bool) -> Result<bool, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(Value::Number(n)) if n.as_i64() == Some(0) => Ok(false),
        Some(Value::Number(n)) if n.as_i64() == Some(1) => Ok(true),
        _ => Err(format!("casting node malformed {key}")),
    }
}
fn finite(v: &Value, key: &str) -> Result<f64, String> {
    v[key]
        .as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("casting node required numeric {key} missing"))
}
fn key<'a>(v: &'a Value, name: &str) -> Result<Option<&'a str>, String> {
    match v.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok((!s.is_empty()).then_some(s)),
        _ => Err(format!("casting node malformed key {name}")),
    }
}
fn reference(name: &str, bb: &dyn Fn(&str) -> Option<f64>) -> BbRef {
    crate::nodes::rt_index(name)
        .map(BbRef::Rt)
        .unwrap_or_else(|| BbRef::Lit(bb(name).filter(|v| v.is_finite()).map(|v| v as f32)))
}
fn scalar(
    v: &Value,
    key_field: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
    fallback: Option<Fp>,
    required_key: bool,
) -> Result<Scalar, String> {
    let k = key(v, key_field)?;
    if required_key && k.is_none() {
        return Err(format!("casting node required {key_field} missing"));
    }
    let value = k.map(|k| reference(k, bb)).unwrap_or(BbRef::Lit(None));
    if matches!(value, BbRef::Lit(None)) && fallback.is_none() {
        return Err(format!(
            "casting node missing blackboard {}",
            k.unwrap_or(key_field)
        ));
    }
    Ok(Scalar {
        value,
        fallback,
        key: k.unwrap_or(key_field).to_string(),
    })
}
fn role(v: &Value, field: &str) -> Result<Role, String> {
    crate::nodes::role(&v[field], &format!("casting node {field}"))
}
fn compare(v: &Value) -> Result<Cmp, String> {
    match v["_condType"].as_str() {
        Some("LT") => Ok(Cmp::Lt),
        Some("LE") => Ok(Cmp::Le),
        Some("GT") => Ok(Cmp::Gt),
        Some("GE") => Ok(Cmp::Ge),
        Some("EQUALS") => Ok(Cmp::Eq),
        _ => Err("Act31SideCheckRootTilePolluteValue _condType unsupported".into()),
    }
}

pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    bb_str: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    match class {
        "AssignPlayTimeToBB" => {
            let name = key(v, "_blackboardKey")?.ok_or("AssignPlayTimeToBB output key missing")?;
            let slot = crate::nodes::rt_index(name)
                .ok_or_else(|| format!("AssignPlayTimeToBB {name}: runtime family slot missing"))?;
            Ok(Plan::PlayTime { slot })
        }
        "AssignBuffBlackboard" => {
            let string=if flag(v,"_assignString",false)? {
                let key=key(v,"_valueKey")?.ok_or("AssignBuffBlackboard string input missing")?;
                Some((key.to_ascii_lowercase(),if flag(v,"_useCurBuffBB",false)?{bb_str(key)}else{Some(key.to_string())}))
            } else {None};
            if flag(v, "_assignToMainBuff", false)? {
                return Err("AssignBuffBlackboard main-parent assignment not represented".into());
            }
            if flag(v, "_useCurBuffBB", false)? {
                return Err(
                    "AssignBuffBlackboard alternate current-buff board not represented".into(),
                );
            }
            let assigned = key(v, "_buffKeyAssignFrom")?.and_then(bb_str);
            let buff_key = assigned
                .or_else(|| key(v, "_buffKey").ok().flatten().map(str::to_string))
                .filter(|s| !s.is_empty())
                .ok_or("AssignBuffBlackboard target buff key missing")?;
            let output = key(v, "_blackboardKey")?
                .ok_or("AssignBuffBlackboard output key missing")?
                .into();
            let input = scalar(
                v,
                "_valueKey",
                bb,
                Some(Fp::from_data(finite(v, "_defaultValue")?)),
                false,
            )?;
            Ok(Plan::AssignBuffBlackboard {
                target: role(v, "_targetType")?,
                buff_key,
                output,
                input,
                string,
                first: flag(v, "_assignFirstBuff", false)?,
                source: if flag(v, "_checkAssignToBuffSource", false)? {
                    Some(role(v, "_assignToBuffSourceType")?)
                } else {
                    None
                },
            })
        }
        "Act47SideAddForceToBalloon" => {
            let row = key(v, "_tileKeyRow")?;
            let col = key(v, "_tileKeyCol")?;
            let coords = match (row, col) {
                (None, None) => None,
                (Some(_), Some(_)) => Some((
                    scalar(v, "_tileKeyRow", bb, None, true)?,
                    scalar(v, "_tileKeyCol", bb, None, true)?,
                )),
                _ => return Err("Act47SideAddForceToBalloon requires both row and col keys".into()),
            };
            Ok(Plan::Balloon {
                at: role(v, "_targetType")?,
                force: scalar(
                    v,
                    "_forceKey",
                    bb,
                    Some(Fp::from_data(finite(v, "_force")?)),
                    false,
                )?,
                up: flag(v, "_isUpForce", false)?,
                minus: flag(v, "_isMinus", false)?,
                relocate: flag(v, "_updateOldTileVal", false)?,
                coords,
            })
        }
        "Act31SidePurifyAreaPollute" => {
            let value = finite(v, "_addPolluteV")?;
            if value.fract() != 0. || !(0.0..=100.0).contains(&value) {
                return Err(
                    "Act31SidePurifyAreaPollute value outside native pollution counter".into(),
                );
            }
            Ok(Plan::PurifyPollution {
                source: role(v, "_sourceType")?,
                value: value as i32,
            })
        }
        "Act31SideAddAreaPollute" => {
            let amount = finite(v, "_addPolluteV")?;
            if amount.fract() != 0. || amount < i32::MIN as f64 || amount > i32::MAX as f64 {
                return Err(
                    "Act31SideAddAreaPollute _addPolluteV must be an i32 counter delta".into(),
                );
            }
            let radius = Fp::from_data(finite(v, "_rangeRadius")?);
            if radius < Fp::ZERO {
                return Err("Act31SideAddAreaPollute negative _rangeRadius".into());
            }
            Ok(Plan::AddPollution {
                source: role(v, "_sourceType")?,
                snapshot: flag(v, "_useSnapshotTile", false)?,
                radius,
                amount: amount as i32,
                check_tile: flag(v, "_needCheckTile", false)?,
            })
        }
        "Act31SideCheckRootTilePolluteValue" => {
            if flag(v, "_checkSourceBehindTile", false)? {
                return Err("Act31SideCheckRootTilePolluteValue _checkSourceBehindTile footprint branch unsupported".into());
            }
            if flag(v, "_needAreaPV", false)? {
                return Err(
                    "Act31SideCheckRootTilePolluteValue _needAreaPV area aggregator unsupported"
                        .into(),
                );
            }
            Ok(Plan::CheckPollution {
                source: role(v, "_sourceType")?,
                compare: compare(v)?,
                threshold: scalar(
                    v,
                    "_checkValueKey",
                    bb,
                    Some(Fp::from_data(finite(v, "_checkValue")?)),
                    false,
                )?,
            })
        }
        "Act31SideCheckInPolluteArea" => Ok(Plan::InPollution {
            source: role(v, "_sourceType")?,
        }),
        "Act31SideAssignAreaPolluteValueToBB" => {
            if !flag(v, "_assignTilePV", false)? {
                return Err("Act31SideAssignAreaPolluteValueToBB area PV requires an area aggregator; this Host provides tile PV".into());
            }
            let name = key(v, "_polluteVKey")?
                .ok_or("Act31SideAssignAreaPolluteValueToBB _polluteVKey missing")?;
            let slot = crate::nodes::rt_index(name).ok_or_else(|| {
                format!("Act31SideAssignAreaPolluteValueToBB {name}: not a runtime family slot")
            })?;
            Ok(Plan::AssignPollution {
                source: role(v, "_sourceType")?,
                slot,
                ratio: flag(v, "_assignPVRatio", false)?,
            })
        }
        "ApplyFixedElementDamage" => {
            let element = match v["_elementType"].as_str() {
                Some("SANITY") => 1,
                Some("WATER") => 2,
                Some("FIRE") => 3,
                Some("DARK") => 4,
                other => {
                    return Err(format!(
                        "ApplyFixedElementDamage _elementType {other:?} unsupported"
                    ))
                }
            };
            Ok(Plan::FixedElement {
                source: role(v, "_sourceType")?,
                target: role(v, "_targetType")?,
                element,
                amount: scalar(v, "_damageValueKey", bb, None, true)?,
                scale: scalar(v, "_damageScaleKey", bb, Some(Fp::ONE), false)?,
                allow_no_source: flag(v, "_allowNoSourceDamage", false)?,
                environment: flag(v, "_isEnvDamage", false)?,
                calculate: flag(v, "_calculateDamage", false)?,
            })
        }
        _ => Err(format!("casting native node {class} outside this Host")),
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    // TEXT Act47SideAddForceToBalloon "额外抵消2层浮力" keeps authored defaults and does not freeze runtime row/col operands.
    fn coordinates_and_force_are_bound_as_real_runtime_operands() {
        crate::nodes::with_rt_keys(&["row", "col", "force_extra"], || {
            let p=compile("Act47SideAddForceToBalloon",&serde_json::json!({"_force":2,"_forceKey":"force_extra","_isUpForce":false,"_targetType":"TARGET","_isMinus":false,"_tileKeyRow":"row","_tileKeyCol":"col"}),&|_|None,&|_|None).unwrap();
            let Plan::Balloon {
                force,
                coords: Some((row, col)),
                ..
            } = p
            else {
                panic!("balloon")
            };
            assert_eq!(force.value, BbRef::Rt(2));
            assert_eq!(row.value, BbRef::Rt(0));
            assert_eq!(col.value, BbRef::Rt(1));
        });
    }
    #[test]
    // TEXT ApplyFixedElementDamage fixed ep_damage_fixed is required; an absent source is distinct from a missing amount.
    fn fixed_element_refuses_missing_amount_and_nonpaired_coordinates() {
        let v = serde_json::json!({"_elementType":"FIRE","_sourceType":"SOURCE","_targetType":"TARGET","_damageValueKey":"ep_damage_fixed","_allowNoSourceDamage":true,"_isEnvDamage":true,"_calculateDamage":true});
        assert!(compile("ApplyFixedElementDamage", &v, &|_| None, &|_| None)
            .unwrap_err()
            .contains("ep_damage_fixed"));
        let p = compile(
            "ApplyFixedElementDamage",
            &v,
            &|k| (k == "ep_damage_fixed").then_some(40.),
            &|_| None,
        )
        .unwrap();
        assert!(matches!(
            p,
            Plan::FixedElement {
                allow_no_source: true,
                environment: true,
                ..
            }
        ));
        assert!(compile(
            "Act47SideAddForceToBalloon",
            &serde_json::json!({"_force":2,"_targetType":"TARGET","_tileKeyRow":"row"}),
            &|_| Some(1.),
            &|_| None
        )
        .unwrap_err()
        .contains("both row and col"));
    }
}
