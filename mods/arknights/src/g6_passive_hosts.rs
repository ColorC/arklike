//! A6 / A5 list group 6: passive Buff template nodes that had no Host.
//!
//! `FetchEnemyHpToHost` (rule-spec `Nodes.FetchEnemyHpToHost.Execute`
//! token, RVA ): a summoned enemy's ON_BUFF_START takes
//! PURE damage `owner.maxHp x (1 - host.hpRatio)` so that it is born with its
//! host's current HP ratio (enemy_2033_syboys `syboys_t[fetch_hp]`).
//!
//! `CheckEnemyCurrentCheckpoint` (rule-spec `Nodes.CheckEnemyCurrentCheckpoint`
//! .Execute token, RVA; `DirectionCursor.GetCurCheckpointType`
//! RVA ): the BUFF_OWNER Enemy's current route checkpoint type is one
//! of `_checkpointTypes` (enemy_3005_lpeopl `lpeopl_t[move_next_tri]`).
//!
//! Template bodies whose kinds include these classes are embedded in
//! `data/g6_passive_hosts.json` (`scripts/m1_extract_g6_passive_hosts.py`,
//! selected by node class, never by unit ID). They are only consulted when no
//! other source carries a body (`prefab::template_info` fallback chain), and
//! only for a template the node interpreter covers (`nodes::covers`): an
//! uncovered template keeps its body-less entry and its former refusal text.
use crate::{data::DamageType, prefab::TemplateInfo};
use serde_json::Value;
use std::collections::BTreeMap;

pub const NODE_KINDS: &[&str] = &["FetchEnemyHpToHost", "CheckEnemyCurrentCheckpoint"];

pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    static T: std::sync::OnceLock<BTreeMap<String, TemplateInfo>> = std::sync::OnceLock::new();
    T.get_or_init(|| serde_json::from_str(crate::rule_data_str!("g6_passive_hosts.json")).expect("g6 passive templates"))
        .get(key)
        .filter(|t| crate::nodes::covers(&t.kinds))
}

/// `CheckpointType` (rule-symbols fields.jsonl typedef 4686, token
/// .., declaration order = value).
pub(crate) const CHECKPOINT_TYPES: &[&str] = &[
    "MOVE", "WAIT_FOR_SECONDS", "WAIT_FOR_PLAY_TIME", "WAIT_CURRENT_FRAGMENT_TIME", "WAIT_CURRENT_WAVE_TIME",
    "DISAPPEAR", "APPEAR_AT_POS", "ALERT", "PATROL_MOVE", "WAIT_BOSSRUSH_WAVE", "MAP_OFFSET_MOVE", "INVALID",
];
/// `GetCurCheckpointType`: `m_cursor >= m_checkpointsNextMap.Length`
/// returns 0xb (INVALID).
pub(crate) const CHECKPOINT_INVALID: i32 = 11;

fn checkpoint_type(v: &Value) -> Result<i32, String> {
    if let Some(n) = v.as_i64() {
        return i32::try_from(n).ok().filter(|n| (0..CHECKPOINT_TYPES.len() as i32).contains(n))
            .ok_or_else(|| format!("CheckEnemyCurrentCheckpoint unknown CheckpointType {n}"));
    }
    let name = v.as_str().ok_or_else(|| format!("CheckEnemyCurrentCheckpoint malformed CheckpointType {v}"))?;
    CHECKPOINT_TYPES.iter().position(|t| *t == name).map(|i| i as i32)
        .ok_or_else(|| format!("CheckEnemyCurrentCheckpoint unknown CheckpointType {name}"))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// FetchEnemyHpToHost.Execute:
    /// - snapshot+0x08 (TARGET) as Enemy; null / not an Enemy -> false
    ///   (L148-153 `FUN_186dcf290(owner)` = UnityEngine.Object == null).
    /// - atk = FP 0; for every unit of `UnitManager.enemies` that is valid
    ///   (`BObject.get_isValid`) and passes virtual hook (alive) and whose
    ///   instanceUid == owner.hostUid: atk = owner.maxHp x (1 - unit.hpRatio)
    ///   (L196-210: get_maxHp, FP 1, get_hpRatio, FastSub, FastMul).
    /// - snapshot+0x00 (SOURCE) present -> CalculateDamageByAtkWithSourceNoOnCalDmg
    ///   (atk, source, owner, `_damageType`, applyWay 0, atkScale FP 1,
    ///   attackType 1 = NORMAL); else CalculateDamageByAtkNoSource with the
    ///   same operands (L219-241).
    /// - Modifier.SetSharedFlag(7 = SKIP_MODIFIER_EVENT) (L262), then
    ///   owner.ApplyModifier(modifier, false); returns its result.
    /// `_damageType` default 3 in.ctor; `PURE` in the only
    /// template (enemy_syboys_t).
    FetchEnemyHpToHost { dtype: DamageType },
    /// CheckEnemyCurrentCheckpoint.Execute:
    /// - GetActionTarget(snapshot, 3 = BUFF_OWNER) isinst Enemy; null / not an
    ///   Enemy -> false (L57-85, `FUN_186dcf290` = UnityEngine.Object == null).
    /// - Enemy vslot klass[0xb]+0xe0 (cursor) null -> false; BasicCursor.get_route
    ///   null -> false (L86-104).
    /// - else `_checkpointTypes` contains DirectionCursor.GetCurCheckpointType
    ///   (L105-111; FUN_184691e10 = array Contains). GetCurCheckpointType:
    ///   cursor >= m_checkpointsNextMap.Length (= RouteData.checkpoints.Count,
    ///   Route..ctor L59-61) -> 0xb INVALID, else
    ///   m_checkpoints[m_cursor].data.type.
    /// `_checkpointTypes` +0x10 (`CheckpointType`, token ) is the only
    /// field;.ctor leaves it null (Contains(null) throws -> refused).
    CheckEnemyCurrentCheckpoint { types: Vec<i32> },
}

/// Graph compile hook (`nodes::compile_op`); None = not a G6 class.
pub(crate) fn compile(class: &str, a: &Value) -> Option<Result<crate::nodes::Op, String>> {
    let plan = match class {
        "FetchEnemyHpToHost" => (|| {
            if !crate::nodes::current_cx().buff {
                return Err("FetchEnemyHpToHost outside a Buff action list".to_string());
            }
            if let Some(k) = a.as_object().and_then(|o| o.keys().find(|k| !["$type", "_damageType"].contains(&k.as_str()))) {
                return Err(format!("FetchEnemyHpToHost unknown field {k}"));
            }
            // .ctor: `_damageType = 3`; an absent field keeps the
            // native default, which DamageType does not name here -> refuse.
            Ok(Plan::FetchEnemyHpToHost { dtype: crate::nodes::dtype(&a["_damageType"])? })
        })(),
        "CheckEnemyCurrentCheckpoint" => (|| {
            if let Some(k) = a.as_object().and_then(|o| o.keys().find(|k| !["$type", "_checkpointTypes"].contains(&k.as_str()))) {
                return Err(format!("CheckEnemyCurrentCheckpoint unknown field {k}"));
            }
            let list = a["_checkpointTypes"].as_array()
                .ok_or("CheckEnemyCurrentCheckpoint _checkpointTypes missing (null array: Contains throws)")?;
            Ok(Plan::CheckEnemyCurrentCheckpoint { types: list.iter().map(checkpoint_type).collect::<Result<_, _>>()? })
        })(),
        _ => return None,
    };
    Some(plan.map(|p| crate::nodes::Op::G6Passive(Box::new(p))))
}
