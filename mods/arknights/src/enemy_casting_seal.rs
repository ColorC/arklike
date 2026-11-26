//! [STUB Rogue4DLC2AmiyManager/RO4DLC2TriggerBossSealTileSkill]
//! "逐渐消灭所有场地及其上单位" uses the real field columns, original
//! tile verification, serialized kill Buff and ordinary life/death paths.
use crate::{component::CBuff, fp::Fp, nodes::Role, prefab::TemplateInfo, world::Uid};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
#[derive(serde::Deserialize)]
struct Assets {
    environments: BTreeMap<String, Value>,
    templates: BTreeMap<String, TemplateInfo>,
}
fn assets() -> &'static Assets {
    static D: std::sync::OnceLock<Assets> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_casting_seal.json"))
            .expect("casting seal source schema")
    })
}
pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    assets().templates.get(key)
}
pub(crate) const NODE_KINDS: &[&str] = &[
    "RO4DLC2TriggerBossSealTileSkill",
    "RO4DLC2EndBossSealTileSkill",
    "IsCharacterOrTokenOrTrap",
    "IsRallyPoint",
    "CheckEnemyLevelType",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    Start {
        key: String,
        owner: Role,
        start: i32,
        end: i32,
        interval: Fp,
    },
    End {
        key: String,
    },
    CharacterLike {
        target: Role,
    },
    /// A6 g9e: Nodes.IsRallyPoint.Execute 11ef3b0 with
    /// `_checkIsInRallyPointMode` false.
    RallyPoint {
        target: Role,
    },
    /// A6 g9e: Nodes.CheckEnemyLevelType.Execute 11ce5f0. `level` is the
    /// EnemyLevelType value (NORMAL 0, ELITE 1, BOSS 2).
    EnemyLevel {
        target: Role,
        level: i64,
    },
}
fn text(v: &Value, key: &str) -> Result<String, String> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("seal node {key} missing"))
}
fn scalar(v: &Value, field: &str, bb: &dyn Fn(&str) -> Option<f64>) -> Result<f64, String> {
    let key = text(v, field)?;
    bb(&key)
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("seal blackboard {key} missing"))
}
fn column(v: f64) -> Result<i32, String> {
    if v.fract() != 0. || v < i32::MIN as f64 || v > i32::MAX as f64 {
        return Err("seal column must be int32".into());
    }
    Ok(v as i32)
}
pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    Ok(match class {
        "RO4DLC2TriggerBossSealTileSkill" => {
            let interval = Fp::from_data(scalar(v, "_intervalKey", bb)?);
            if interval <= Fp::ZERO {
                return Err("seal interval must be positive".into());
            }
            Plan::Start {
                key: text(v, "_evnSysKey")?,
                owner: crate::nodes::role(&v["_target"], "seal source")?,
                start: column(scalar(v, "_startColKey", bb)?)?,
                end: column(scalar(v, "_endColKey", bb)?)?,
                interval,
            }
        }
        "RO4DLC2EndBossSealTileSkill" => Plan::End {
            key: text(v, "_evnSysKey")?,
        },
        "IsCharacterOrTokenOrTrap" => Plan::CharacterLike {
            target: crate::nodes::role(&v["_targetType"], "character/token/trap target")?,
        },
        // A6 g9e 11ef3b0: target = GetActionTarget(_targetType) as RallyPoint;
        // null -> false; !_checkIsInRallyPointMode -> true; else
        // RallyPoint.get_inRallyPointMode. That getter's state Host is not
        // modelled, so only the plain class test is admitted.
        "IsRallyPoint" => {
            let mode = match (
                v["_checkIsInRallyPointMode"].as_bool(),
                v["_checkIsInRallyPointMode"].as_i64(),
            ) {
                (Some(b), _) => b,
                (_, Some(0)) => false,
                (_, Some(1)) => true,
                _ => return Err("IsRallyPoint _checkIsInRallyPointMode source missing".into()),
            };
            if mode {
                return Err("IsRallyPoint RallyPoint.inRallyPointMode Host unresolved".into());
            }
            Plan::RallyPoint {
                target: crate::nodes::role(&v["_targetType"], "rally point target")?,
            }
        }
        // A6 g9e 11ce5f0: target as Enemy; null -> false; else
        // Enemy.data.levelType == _targetLevelType.
        "CheckEnemyLevelType" => Plan::EnemyLevel {
            target: crate::nodes::role(&v["_targetType"], "enemy level target")?,
            level: match (&v["_targetLevelType"], v["_targetLevelType"].as_i64()) {
                (_, Some(n @ 0..=2)) => n,
                (Value::String(s), _) => match s.as_str() {
                    "NORMAL" => 0,
                    "ELITE" => 1,
                    "BOSS" => 2,
                    _ => return Err(format!("CheckEnemyLevelType unknown level {s}")),
                },
                _ => return Err("CheckEnemyLevelType _targetLevelType source missing".into()),
            },
        },
        _ => return Err(format!("seal node {class} unsupported")),
    })
}
#[derive(Clone, Debug)]
pub(crate) struct Config {
    pub verify: Value,
    pub buildable: i64,
    pub kill: CBuff,
}
pub(crate) fn config(key: &str) -> Result<Option<Config>, String> {
    let Some(asset) = assets().environments.get(key) else {
        return Ok(None);
    };
    let comps = asset["components"]
        .as_array()
        .ok_or("seal manager components missing")?;
    if comps.len() != 2
        || !comps.iter().all(|c| {
            matches!(
                c["class"].as_str(),
                Some("GlobalEnvSystem" | "Rogue4DLC2AmiyManager")
            )
        })
    {
        return Err("seal manager adjacent component Host missing".into());
    }
    let global = &comps
        .iter()
        .find(|c| c["class"] == "GlobalEnvSystem")
        .ok_or("seal GlobalEnvSystem missing")?["fields"];
    let manager = &comps
        .iter()
        .find(|c| c["class"] == "Rogue4DLC2AmiyManager")
        .ok_or("seal manager missing")?["fields"];
    if global["m_Enabled"] != 1
        || manager["m_Enabled"] != 1
        || global["_lifeTimeSetting"]["allowAutoLoad"] != 0
        || !global["_lifeTimeSetting"]["autoReleaseBehaviour"].is_null()
    {
        return Err("seal environment lifecycle fields unavailable".into());
    }
    let verify = manager["_tileVerifyOptions"].clone();
    for key in [
        "checkExtraBuildableCheckers",
        "checkHeightType",
        "checkTileMode",
        "checkTileMoveCost",
        "checkTileTypes",
        "checkTileHidden",
    ] {
        if verify[key].as_i64() != Some(0) {
            return Err(format!(
                "seal tile verification {key} needs an additional producer"
            ));
        }
    }
    for key in ["allowedTileBlackboardKey", "excludeTileBlackboardKey"] {
        if verify[key].as_str() != Some("") {
            return Err(format!(
                "seal tile verification {key} needs named tile board"
            ));
        }
    }
    let raw = serde_json::json!({"class":"BuffDuringCastingFixed","go_path":key,"fields":{"_buffs":[manager["_buff"].clone()]}});
    let c = crate::prefab::comp_of(&raw);
    let pb = c
        .buffs
        .get("_buffs")
        .and_then(|v| v.first())
        .ok_or("seal authored kill Buff missing")?;
    let kill = crate::component::bind_buff(pb, &|_| None, true, true)?
        .ok_or("seal kill Buff actions absent")?;
    Ok(Some(Config {
        verify,
        buildable: manager["_buildableType"]
            .as_i64()
            .ok_or("seal buildable result missing")?,
        kill,
    }))
}
#[derive(Clone, Debug)]
pub(crate) struct Cast {
    pub source: Uid,
    pub columns: Vec<i32>,
    pub current: usize,
    pub next: Fp,
    pub interval: Fp,
    pub generation: u64,
}
#[derive(Default)]
pub(crate) struct State {
    pub systems: BTreeMap<String, Config>,
    pub casts: BTreeMap<String, Cast>,
    pub sealed: BTreeSet<(i32, i32)>,
    pub specs: BTreeMap<String, u32>,
    pub generations: BTreeMap<String, u64>,
}
impl Config {
    pub(crate) fn matches(&self, tile: &crate::data::Tile) -> bool {
        let n = |key: &str| self.verify[key].as_i64().unwrap_or(0);
        let build = tile.buildable & n("buildableType") != 0
            || (tile.buildable == 0 && n("allowNoneBuildableType") != 0);
        let pass = tile.passable_mask & n("passableMask") != 0
            || (tile.passable_mask == 0 && n("allowNonePassableMask") != 0);
        let basic = if n("checkBuildableOrPassable") != 0 {
            build || pass
        } else {
            build && pass
        };
        let advanced = n("allowAllAdvancedBuildableMask") != 0
            || ((tile.advanced_buildable_mask & n("advancedBuildableMask") != 0)
                != (n("advancedBuildableMaskExcept") != 0));
        basic && advanced
    }
}
