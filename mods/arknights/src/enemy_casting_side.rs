//! [STUB SwitchSide/SkipCursorCheckPoint/GainToken]
//! Literal serialized node contracts. The same entities, cursor and token
//! inventory remain authoritative; no prefab or stage dispatch is used.
use crate::{event::Side, nodes::Role, relic::TokenCard};
use serde_json::Value;
pub(crate) const NODE_KINDS: &[&str] = &["SwitchSide", "SkipCursorCheckPoint", "GainToken"];
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    Switch {
        target: Role,
        side: Side,
        show_hp: bool,
        mark_killed: bool,
    },
    SkipCheckpoint {
        owner: Role,
    },
    GainToken {
        target: Role,
        card: TokenCard,
        runtime_key: Option<String>,
        count: crate::nodes::BbRef,
    },
}
fn flag(v: &Value, key: &str) -> Result<bool, String> {
    v[key]
        .as_bool()
        .ok_or_else(|| format!("casting side node required bool {key}"))
}
fn integer(bb: &dyn Fn(&str) -> Option<f64>, key: &str) -> Result<Option<i64>, String> {
    bb(key)
        .map(|v| {
            if !v.is_finite() || v.fract() != 0. || v < i64::MIN as f64 || v >= i64::MAX as f64 {
                Err(format!("GainToken malformed integer {key}"))
            } else {
                Ok(v as i64)
            }
        })
        .transpose()
}
pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    let allowed: &[&str] = match class {
        "SwitchSide" => &[
            "$type",
            "_targetType",
            "_sideType",
            "_alwaysShowEnemyHp",
            "_markEnemyKilled",
        ],
        "SkipCursorCheckPoint" => &["$type", "_ownerType"],
        "GainToken" => &[
            "$type",
            "_rechargeTiming",
            "_getPlayerSideFromActionTargetType",
            "_targetType",
            "_spiltTokenKey",
            "_effectKeys",
            "_extraLogKey",
            "_extraAudioKey",
        ],
        _ => return Err(format!("casting side node {class} unsupported")),
    };
    for key in v
        .as_object()
        .ok_or("casting side node object missing")?
        .keys()
    {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{class} unknown option {key}"));
        }
    }
    match class {
        "SwitchSide" => Ok(Plan::Switch {
            target: crate::nodes::role(&v["_targetType"], "SwitchSide target")?,
            side: match v["_sideType"].as_str() {
                Some("ALLY") => Side::Ally,
                Some("ENEMY") => Side::Enemy,
                Some("NEUTRAL") => Side::Neutral,
                x => return Err(format!("SwitchSide unsupported _sideType {x:?}")),
            },
            show_hp: flag(v, "_alwaysShowEnemyHp")?,
            mark_killed: flag(v, "_markEnemyKilled")?,
        }),
        "SkipCursorCheckPoint" => Ok(Plan::SkipCheckpoint {
            owner: crate::nodes::role(&v["_ownerType"], "SkipCursorCheckPoint owner")?,
        }),
        "GainToken" => {
            if v["_rechargeTiming"] != "NORMAL" {
                return Err("GainToken non-NORMAL recharge timing Host unavailable".into());
            }
            if flag(v, "_getPlayerSideFromActionTargetType")? {
                return Err("GainToken alternate player inventory Host unavailable".into());
            }
            if flag(v, "_spiltTokenKey")? {
                return Err("GainToken split token keys Host unavailable".into());
            }
            // These serialized fields only select presentation; reject bad
            // shapes instead of accepting an unknown gameplay branch.
            if !(v["_effectKeys"].is_null() || v["_effectKeys"]
                .as_array()
                .is_some_and(|a| a.iter().all(Value::is_string)))
                || !(v["_extraLogKey"].is_null() || v["_extraLogKey"].is_string())
                || !(v["_extraAudioKey"].is_null() || v["_extraAudioKey"].is_string())
            {
                return Err("GainToken malformed presentation fields".into());
            }
            // [STUB GainToken] Other Buffs may assign token_key/cnt during
            // this exact event; keep those reads on the live Buff instance.
            let runtime_key=crate::nodes::rt_index("token_key").map(|_|"token_key".to_string());
            let key = if runtime_key.is_some(){None}else{
                Some(strings("token_key").filter(|s|!s.is_empty()).ok_or("GainToken token_key missing")?)
            };
            let count_ref=crate::nodes::rt_index("cnt").map(crate::nodes::BbRef::Rt);
            let count=if count_ref.is_some(){1}else{integer(bb,"cnt")?.unwrap_or(1)};
            if count < 0 {
                return Err("GainToken negative cnt unsupported".into());
            }
            Ok(Plan::GainToken {
                target: crate::nodes::role(&v["_targetType"], "GainToken target")?,
                card: TokenCard {
                    key,
                    cnt: count,
                    level: integer(bb, "level")?,
                    skill: integer(bb, "skill")?,
                },
                runtime_key,
                count: count_ref.unwrap_or(crate::nodes::BbRef::Lit(Some(count as f32))),
            })
        }
        _ => unreachable!(),
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn side_enum_and_unrepresented_branches_are_not_defaulted() {
        let v = serde_json::json!({"_targetType":"TARGET","_sideType":"ALLY","_alwaysShowEnemyHp":true,"_markEnemyKilled":true});
        assert!(matches!(
            compile("SwitchSide", &v, &|_| None, &|_| None).unwrap(),
            Plan::Switch {
                side: Side::Ally,
                show_hp: true,
                mark_killed: true,
                ..
            }
        ));
        let mut bad = v.clone();
        bad["_sideType"] = serde_json::json!("ALL");
        assert!(compile("SwitchSide", &bad, &|_| None, &|_| None).is_err());
        let mut bad = v;
        bad["_unknownGameplayBranch"] = serde_json::json!(true);
        assert!(compile("SwitchSide", &bad, &|_| None, &|_| None).is_err());
    }
}
