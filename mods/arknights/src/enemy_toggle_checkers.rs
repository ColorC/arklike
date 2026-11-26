//! [STUB ToggleablePassiveBuffAbility] Literal checker operands from authored
//! fields and blackboards. Unknown conditions remain explicit errors.
use crate::{
    fp::Fp,
    nodes::Role,
    prefab::{Comp, EnemyPrefab},
};
use serde_json::Value;

pub(crate) const NODE_KINDS: &[&str] = &[
    "AddEnemyBlockVolume",
    "AddFearTargetTiles",
    "RemoveFearTargetTiles",
    "Act27sideModifyTileCachedSideType",
];

fn assets() -> &'static Value {
    static DATA: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_toggle_checkers_fields.json"))
            .expect("toggle fields")
    })
}
pub(crate) fn fields(path: &str, class: &str) -> Result<&'static Value, String> {
    let owner = path.split('/').next().ok_or("checker owner missing")?;
    let fields = assets()["enemies"][owner]
        .as_array()
        .ok_or_else(|| format!("checker original fields missing: {owner}"))?;
    let mut found = fields
        .iter()
        .filter(|c| c["path"] == path && c["class"] == class);
    let c = found
        .next()
        .ok_or_else(|| format!("checker original identity missing: {path}#{class}"))?;
    if found.next().is_some() {
        return Err(format!("checker duplicate identity: {path}#{class}"));
    }
    Ok(&c["opts"])
}
fn int(v: &Value, key: &str) -> Result<i64, String> {
    v[key]
        .as_i64()
        .ok_or_else(|| format!("checker integer missing: {key}"))
}
fn flag(v: &Value, key: &str) -> Result<bool, String> {
    match (&v[key], v[key].as_i64()) {
        (Value::Bool(b), _) => Ok(*b),
        (_, Some(0)) => Ok(false),
        (_, Some(1)) => Ok(true),
        _ => Err(format!("checker boolean missing: {key}")),
    }
}
fn real(v: &Value, key: &str) -> Result<Fp, String> {
    v[key]
        .as_f64()
        .filter(|v| v.is_finite())
        .map(Fp::from_data)
        .ok_or_else(|| format!("checker number missing: {key}"))
}
fn reference<'a>(v: &'a Value, key: &str) -> Result<(&'a str, &'a str), String> {
    v[key]["$ref"]
        .as_str()
        .and_then(|s| s.rsplit_once('#'))
        .ok_or_else(|| format!("checker reference missing: {key}"))
}
fn only(v: &Value, keys: &[&str]) -> Result<(), String> {
    let object = v.as_object().ok_or("checker/node object missing")?;
    if let Some(key) = object.keys().find(|key| !keys.contains(&key.as_str())) {
        return Err(format!("checker/node field {key} unsupported"));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Check {
    TileMask(i64),
    Center(Fp),
    Abnormal {
        flags: i64,
        combos: u8,
        disable: bool,
    },
    TileSide(i64),
    RangeTiles {
        radius: Fp,
        min: i64,
        mode: Option<i32>,
        keys: &'static Value,
    },
}
pub(crate) fn compile_checker(
    p: &EnemyPrefab,
    ch: &Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Check, String> {
    let v = fields(&ch.path, &ch.class)?;
    only(
        v,
        match ch.class.as_str() {
            "RootTileBuildableMaskToggleChecker" => &["m_Enabled", "_condition"],
            "EnemyOnTileCenterChecker" => &["m_Enabled", "_maxDistance"],
            "Act27SideChecker" => &["m_Enabled", "_targetSideType"],
            "AbnormalFlagsToggleChecker" => &[
                "m_Enabled",
                "_abnormalFlags",
                "_abnormalCombos",
                "_disableWhenAbnormalFlag",
            ],
            "RangeTileToggleChecker" => &["m_Enabled", "_selector", "_rangeToLoad"],
            other => return Err(format!("checker {other} unsupported")),
        },
    )?;
    if !flag(v, "m_Enabled")? {
        return Err("disabled checker requires its disabled lifecycle".into());
    }
    match ch.class.as_str() {
        "RootTileBuildableMaskToggleChecker" => {
            Ok(Check::TileMask(int(&v["_condition"], "_toggleOnMask")?))
        }
        "EnemyOnTileCenterChecker" => {
            let distance = real(v, "_maxDistance")?;
            if distance < Fp::ZERO {
                return Err("negative tile-center distance".into());
            }
            Ok(Check::Center(distance))
        }
        "Act27SideChecker" => {
            let side = int(v, "_targetSideType")?;
            if !(0..=1).contains(&side) {
                return Err(format!("unsupported steam side {side}"));
            }
            Ok(Check::TileSide(side))
        }
        "AbnormalFlagsToggleChecker" => {
            let mut flags = 0;
            let mut combos = 0;
            for x in v["_abnormalFlags"]
                .as_array()
                .ok_or("abnormal checker flags missing")?
            {
                let i = x
                    .as_i64()
                    .filter(|i| (0..46).contains(i))
                    .ok_or("abnormal checker flag index invalid")?;
                flags |= 1i64 << i;
            }
            for x in v["_abnormalCombos"]
                .as_array()
                .ok_or("abnormal checker combos missing")?
            {
                let i = x
                    .as_u64()
                    .filter(|i| *i < 3)
                    .ok_or("abnormal checker combo index invalid")?;
                combos |= 1u8 << i;
            }
            Ok(Check::Abnormal {
                flags,
                combos,
                disable: flag(v, "_disableWhenAbnormalFlag")?,
            })
        }
        "RangeTileToggleChecker" => {
            let (path, class) = reference(v, "_selector")?;
            if class != "TileSelector" {
                return Err(format!("range tile selector {class} unsupported"));
            }
            let s = fields(path, class)?;
            // Text: near burning reeds. Use the authored reed tile list
            // together with its burning mode, never arbitrary mode-1 tiles.
            if int(s, "_filterType")? != 8 || flag(s, "_limitTargetNum")? {
                return Err("range tile selector branch unsupported".into());
            }
            let o = &s["_options"];
            if flag(o, "checkTileMoveCost")?
                || flag(o, "checkTileTypes")?
                || flag(o, "checkTileHidden")?
                || flag(o, "checkExtraBuildableCheckers")?
            {
                return Err("range tile extra option unsupported".into());
            }
            let mode = if flag(o, "checkTileMode")? {
                Some(i32::try_from(int(o, "modeIndex")?).map_err(|_| "tile mode overflow")?)
            } else {
                None
            };
            let keys = &s["_tileOrTokenIdListPreferred"];
            if keys
                .as_array()
                .is_none_or(|a| a.is_empty() || a.iter().any(|k| k.as_str().is_none()))
            {
                return Err("range tile ID list missing".into());
            }
            let (rp, rc) = reference(v, "_rangeToLoad")?;
            if rc != "CircleRange" {
                return Err(format!("range tile shape {rc} unsupported"));
            }
            let r = p
                .circle_ranges
                .get(rp)
                .ok_or("range tile real circle missing")?;
            if r.extendable || r.bb_range_id || r.scaleble {
                return Err("range tile dynamic circle unsupported".into());
            }
            let radius = bb("range_radius")
                .or(r.radius)
                .filter(|x| x.is_finite() && *x >= 0.)
                .ok_or("range tile radius missing")?;
            // [STUB RangeTileToggleChecker] 假设：文字“附近”没有数量
            // 要求，按至少一个符合原地块类型、燃烧模式与范围的格子。
            Ok(Check::RangeTiles {
                radius: Fp::from_data(radius),
                min: 1,
                mode,
                keys,
            })
        }
        other => Err(format!("checker {other} unsupported")),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    BlockVolume {
        at: Role,
        delta: crate::nodes::BbRef,
        minus: bool,
    },
    FearAdd {
        at: Role,
        source: Role,
        radius: Fp,
        degree: Fp,
    },
    FearRemove {
        at: Role,
    },
    Steam {
        source: Role,
        snapshot: bool,
        range: Option<Vec<(i32, i32)>>,
        side: i64,
    },
}
pub(crate) fn compile_node(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Node, String> {
    only(
        v,
        match class {
            "Act27sideModifyTileCachedSideType" => &[
                "$type",
                "_sourceType",
                "_useRangeId",
                "_useTileInSnapShot",
                "_sideType",
            ],
            "AddEnemyBlockVolume" => &["$type", "_targetType", "_additionVolume", "_isMinus"],
            "AddFearTargetTiles" => &[
                "$type",
                "_targetType",
                "_sourceType",
                "_rangeRadius",
                "_maxDegree",
            ],
            "RemoveFearTargetTiles" => &["$type", "_targetType"],
            other => return Err(format!("toggle node {other} unsupported")),
        },
    )?;
    if class == "Act27sideModifyTileCachedSideType" {
        let side = match v["_sideType"].as_str() {
            Some("ALLY") => 1,
            Some("ENEMY") => 2,
            Some("NONE") => 0,
            _ => return Err("steam cached side missing".into()),
        };
        let range = if flag(v, "_useRangeId")? {
            let key = strings("range_id").ok_or("steam range_id missing")?;
            Some(if let Some(grid) = crate::replacement::fixed_grid(&key) {
                grid.clone()
            } else {
                assets()["ranges"][&key]
                    .as_array()
                    .ok_or_else(|| format!("steam real range grid missing: {key}"))?
                    .iter()
                    .map(|cell| {
                        let row = cell[0]
                            .as_i64()
                            .and_then(|v| i32::try_from(v).ok())
                            .ok_or("steam range row missing")?;
                        let col = cell[1]
                            .as_i64()
                            .and_then(|v| i32::try_from(v).ok())
                            .ok_or("steam range column missing")?;
                        Ok((row, col))
                    })
                    .collect::<Result<Vec<_>, String>>()?
            })
        } else {
            None
        };
        return Ok(Node::Steam {
            source: crate::nodes::role(&v["_sourceType"], "steam source")?,
            snapshot: flag(v, "_useTileInSnapShot")?,
            range,
            side,
        });
    }
    let at = crate::nodes::role(&v["_targetType"], "toggle node target")?;
    match class {
        "AddEnemyBlockVolume" => {
            // [STUB AddEnemyBlockVolume] Text “占用阻挡数提升”; the
            // native template's block_volume blackboard supplies the amount.
            let dynamic = crate::nodes::rt_index("block_volume").is_some();
            let amount = (if dynamic { None } else { bb("block_volume") })
                .or_else(|| v["_additionVolume"].as_f64())
                .filter(|x| {
                    x.is_finite()
                        && x.fract() == 0.
                        && *x >= i32::MIN as f64
                        && *x <= i32::MAX as f64
                })
                .ok_or("block volume addition missing")?;
            Ok(Node::BlockVolume {
                at,
                delta: if dynamic {
                    crate::nodes::bbref_live("block_volume",bb)
                } else {crate::nodes::BbRef::Lit(Some(amount as f32))},
                minus: flag(v,"_isMinus")?,
            })
        }
        "AddFearTargetTiles" => {
            let radius = real(v, "_rangeRadius")?;
            let degree = real(v, "_maxDegree")?;
            if radius <= Fp::ZERO || degree < Fp::ZERO || degree > Fp::from_int(180) {
                return Err("fear target range invalid".into());
            }
            Ok(Node::FearAdd {
                at,
                source: crate::nodes::role(&v["_sourceType"], "fear source")?,
                radius,
                degree,
            })
        }
        "RemoveFearTargetTiles" => Ok(Node::FearRemove { at }),
        _ => Err(format!("toggle node {class} unsupported")),
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub fear: std::collections::BTreeMap<u32, (u32, Vec<crate::data::Cell>)>,
    pub fear_destination: std::collections::BTreeMap<u32, crate::data::Cell>,
}

/// [STUB ToggleablePassiveBuffAbility] Both held and edge-created Buffs
/// call the same ordinary named ability/EnemySkill hosts as passive Buffs.
pub(crate) fn dependencies(
    t: &crate::data::EnemyTemplate,
    p: &EnemyPrefab,
    skill: bool,
) -> std::collections::BTreeSet<String> {
    let mut names = Vec::new();
    for ability in p
        .comps
        .iter()
        .filter(|a| a.class == "ToggleablePassiveBuffAbility")
    {
        let board = crate::enemy_casting_buff::board(t, &ability.path);
        let bb = |key: &str| {
            board
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| *v)
        };
        let _strings = crate::component::AbilityBbStr::set(
            crate::enemy_casting_buff::board_strings(t, &ability.path),
        );
        for buff in ability.buffs.get("_buffs").into_iter().flatten().chain(
            ability
                .buffs
                .get("_unmanagedBuffsWhenToggleOn")
                .into_iter()
                .flatten(),
        ) {
            if let Ok(Some(bound)) = crate::enemy_casting_buff::bind_literal(buff, &bb, true, true)
            {
                if let Some(graph) = &bound.graph {
                    if skill {
                        graph.enemy_skill_names(&mut names);
                    } else {
                        graph.trigger_names(&mut names);
                    }
                }
            }
        }
    }
    names.into_iter().collect()
}

/// [STUB TriggerEnemySkill] Toggle events call ordinary, table-bound skills.
pub(crate) fn bind_skill_handles(
    t: &crate::data::EnemyTemplate,
    p: &EnemyPrefab,
    out: &mut crate::component::CompPlan,
) -> std::collections::BTreeSet<String> {
    let names = dependencies(t, p, true);
    let mut paths = std::collections::BTreeSet::new();
    for object in crate::enemy_skill_objects::catalog()
        .enemies
        .get(&t.prefab)
        .into_iter()
        .flatten()
    {
        if !names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&object.skill_key))
        {
            continue;
        }
        let Some(row) = t.skills_raw.iter().find(|r| {
            r["prefabKey"]
                .as_str()
                .is_some_and(|key| key.eq_ignore_ascii_case(&object.skill_key))
        }) else {
            continue;
        };
        if let Ok(plan) = crate::enemy_casting_buff::compile_skill(t, row, object) {
            if !out.abilities.iter().any(|a| {
                a.path == plan.path && matches!(a.kind, crate::component::CKind::SkillCast { .. })
            }) {
                out.abilities.push(crate::enemy_casting_buff::component(
                    &plan,
                    plan.family_mask,
                ));
            }
            paths.insert(plan.path);
        }
    }
    paths
}

/// [STUB TriggerAbility] A toggle's named attack reads its caller's attack@
/// operands. The fixed damage in the text is authored on that Talent board.
pub(crate) fn named_attack_prefixes(p: &EnemyPrefab, alias: &str) -> Vec<String> {
    fn names(v: &Value, alias: &str) -> bool {
        match v {
            Value::Object(m) => {
                (m.get("$type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.contains("+TriggerAbility,"))
                    && m.get("_abilityName")
                        .and_then(Value::as_str)
                        .is_some_and(|n| n.eq_ignore_ascii_case(alias)))
                    || m.values().any(|v| names(v, alias))
            }
            Value::Array(a) => a.iter().any(|v| names(v, alias)),
            _ => false,
        }
    }
    p.comps
        .iter()
        // [STUB TriggerAbility] Both ordinary and toggleable passive callers
        // pass their attack board to the named child.
        .filter(|a| matches!(a.class.as_str(), "ToggleablePassiveBuffAbility" | "PassiveBuffAbility"))
        .filter(|a| {
            a.buffs.values().flatten().any(|b| {
                b.bb.iter().any(|(k, _, v)| {
                    k.eq_ignore_ascii_case("ability_name")
                        && v.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(alias))
                }) || crate::prefab::template_info(&b.template)
                    .and_then(|t| t.body.as_ref())
                    .is_some_and(|v| names(v, alias))
            })
        })
        .filter_map(|a| {
            p.comps
                .iter()
                .filter(|c| {
                    c.kind == "talent"
                        && (a.path == c.path || a.path.starts_with(&format!("{}/", c.path)))
                })
                .max_by_key(|c| c.path.len())
        })
        .map(|c| {
            let family = c.opt_str("_overwriteTalentKey");
            let family = if family.is_empty() {
                c.path.rsplit('/').next().unwrap_or("")
            } else {
                family
            };
            format!("{}.attack@", family.to_ascii_lowercase())
        })
        .collect()
}
