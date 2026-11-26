//! [STUB CheckDistance/FilterAbilityFamily] Literal owner-action predicates.
use crate::{
    fp::Fp,
    nodes::{BbRef, Role},
};
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Distance {
        source: Role,
        target: Role,
        radius: BbRef,
        fallback: Fp,
        position: Option<(BbRef, BbRef)>,
    },
    Heal {
        source: Role,
        target: Role,
        scale: BbRef,
    },
    Family(u32),
    FaceDirection { target: Role, direction: crate::facing::Direction },
    Remaining {attr:crate::attributes::Attr,formula:usize,value:BbRef,inverse:bool,end:Fp},
    ClearSp(Role),
}
pub const NODE_KINDS: &[&str] = &[
    "CheckDistance",
    "CheckFaceDirection",
    "FilterAbilityFamily",
    "RemainingRatioToAttributeModifier",
    "ClearEnemySp",
    "AdvancedApplyHeal",
];
pub(crate) fn compile(
    class: &str,
    v: &serde_json::Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Node, String> {
    Ok(match class {
        "CheckFaceDirection" => {
            use crate::facing::Direction;
            let direction = match v["_direction"].as_str() {
                Some("UP") => Direction::Up,
                Some("RIGHT") => Direction::Right,
                Some("DOWN") => Direction::Down,
                Some("LEFT") => Direction::Left,
                _ => return Err("CheckFaceDirection direction missing or invalid".into()),
            };
            Node::FaceDirection { target: crate::nodes::role(&v["_target"], "CheckFaceDirection target")?, direction }
        }
        "CheckDistance" => Node::Distance {
            source: crate::nodes::role(&v["_source"], "CheckDistance source")?,
            target: crate::nodes::role(&v["_target"], "CheckDistance target")?,
            radius: crate::nodes::bbref(v["_radiusBbKey"].as_str().unwrap_or(""), bb),
            fallback: Fp::from_data(
                v["_radius"]
                    .as_f64()
                    .ok_or("CheckDistance radius missing")?,
            ),
            position: if v["_checkCertainPosition"] == true {
                Some((
                    crate::nodes::bbref(v["_rowKey"].as_str().ok_or("CheckDistance row key")?, bb),
                    crate::nodes::bbref(v["_colKey"].as_str().ok_or("CheckDistance col key")?, bb),
                ))
            } else {
                None
            },
        },
        // [STUB AdvancedApplyHeal] The authored explosion heals each selected
        // friendly target by source ATK * heal_scale (serialized default 1).
        "AdvancedApplyHeal" => {
            for key in [
                "_useDynamicVar",
                "_scaleUpIfUnderHpRatio",
                "_useInputTargetAsHealTarget",
                "_ignoreHealFree",
            ] {
                if v[key] == true {
                    return Err(format!("AdvancedApplyHeal {key} branch unavailable"));
                }
            }
            if v["_customModifierKey"]
                .as_str()
                .is_some_and(|k| !k.is_empty())
            {
                return Err("AdvancedApplyHeal custom modifier unavailable".into());
            }
            let key = v["_healScaleKey"]
                .as_str()
                .ok_or("AdvancedApplyHeal scale key missing")?;
            Node::Heal {
                source: crate::nodes::role(&v["_sourceType"], "AdvancedApplyHeal source")?,
                target: crate::nodes::role(&v["_targetType"], "AdvancedApplyHeal target")?,
                scale: crate::nodes::bbref(key, &|k| Some(bb(k).unwrap_or(1.))),
            }
        }
        // [STUB ClearEnemySp] Reset the selected enemy's existing SP account.
        "ClearEnemySp" => Node::ClearSp(crate::nodes::role(&v["_enemy"], "ClearEnemySp owner")?),
        "RemainingRatioToAttributeModifier" => {
            let name=v["_attributeType"].as_str().ok_or("remaining modifier attribute missing")?.to_ascii_lowercase();
            let attr=crate::attributes::Attr::from_bb_key(&name).ok_or("remaining modifier attribute not hosted")?;
            let formula=match v["_formulaType"].as_str(){Some("ADDITION")=>0,Some("MULTIPLIER")=>1,Some("FINAL_ADDITION")=>2,Some("FINAL_SCALER")=>3,_=>return Err("remaining modifier formula missing".into())};
            Node::Remaining{attr,formula,value:crate::nodes::bbref(&name,bb),inverse:v["_isInversed"].as_bool().ok_or("remaining modifier inversion missing")?,end:Fp::from_data(v["_endTime"].as_f64().ok_or("remaining modifier endTime missing")?)}
        },
        "FilterAbilityFamily" => Node::Family(match v["_familyGroupMask"].as_str() {
            Some("ATTACK_OR_COMBAT") => 3,
            Some("SKILL") => 4,
            Some("ATTACK") => 1,
            Some("COMBAT") => 2,
            Some("ALL") => u32::MAX,
            other => return Err(format!("FilterAbilityFamily unsupported mask {other:?}")),
        }),
        _ => return Err(format!("owner action node {class} unsupported")),
    })
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "enemy_casting_owner_action_hosts_tests.rs"]
mod tests;

/// PC10d74c0 -> Buff.get_remainingRatio6de450 -> TSMath.Lerp695fd70.
/// The native remaining-time sentinel is supplied explicitly by the caller.
pub(crate) fn remaining_value(value:Fp,life:Fp,left:Fp,end:Fp,inverse:bool)->Fp {
    let ratio=if crate::nodes::Cmp::Gt.test_source(end,Fp::ZERO,true) {
        let span=life-end;
        if crate::nodes::Cmp::Gt.test_source(span,Fp::ZERO,true){(left-end).div(span).clamp(Fp::ZERO,Fp::ONE)}else{Fp::ONE}
    }else if left>=Fp::ZERO{left.div(life)}else{Fp::ONE};
    let (from,to)=if inverse{(value,Fp::ZERO)}else{(Fp::ZERO,value)};
    from+(to-from).mul(ratio)
}

#[cfg(all(test, feature = "repo-tests"))]mod e1e_remaining_tests {
    use super::*;
    #[test]fn e1e_remaining_modifier_keeps_source_lerp_and_end_time_branches(){
        assert_eq!(remaining_value(Fp::from_int(-1),Fp::from_int(10),Fp::from_int(5),Fp::ZERO,true),Fp::from_f32(-0.5));
        assert_eq!(remaining_value(Fp::from_int(4),Fp::from_int(10),Fp::from_int(6),Fp::from_int(2),false),Fp::from_int(2));
        assert_eq!(remaining_value(Fp::from_int(4),Fp::from_int(2),Fp::ONE,Fp::from_int(2),true),Fp::ZERO);
        assert_eq!(remaining_value(Fp::from_int(4),Fp::from_int(-1),Fp::from_int(-1),Fp::ZERO,true),Fp::ZERO);
    }
}
