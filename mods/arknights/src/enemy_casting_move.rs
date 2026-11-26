//! [STUB RushAttack/PycjmpJumpAbility] Literal prepared rush/jump movement.
//! Distance, speed, target ID and end actions come from the native assets and
//! their blackboards. This is constant-speed movement, not push/pull force.
use crate::{
    component::{CBuff, TargetFilter},
    fp::Fp,
    nodes::Op,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
};

#[derive(Deserialize)]
struct FieldFile {
    enemies: BTreeMap<String, Vec<Field>>,
}
#[derive(Deserialize)]
struct Field {
    path: String,
    class: String,
    opts: Value,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Rush,
    Jump,
}
#[derive(Clone, Debug)]
pub(crate) struct Sweep {
    pub path: String,
    pub radius: Fp,
    pub filter: TargetFilter,
    pub buffs: Vec<CBuff>,
}
#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub path: String,
    pub kind: Kind,
    pub speed: Fp,
    pub distance: Option<Fp>,
    pub pre_delay: Fp,
    pub check_reach_target: bool,
    pub backwards: bool,
    pub stop_if_target_dead: bool,
    pub allow_no_target: bool,
    pub invalid_tile_types: u32,
    pub target_id: Option<String>,
    pub target_filter: Option<TargetFilter>,
    pub end_actions: BTreeMap<i64, Vec<Op>>,
    pub sweeps: Vec<Sweep>,
    /// These aura groups are executed by the swept movement Host. The caller
    /// removes their ordinary component plans to avoid two damage sources.
    pub handled_aura_paths: Vec<String>,
}

fn reference(v: &Value) -> Option<(&str, &str)> {
    v["$ref"].as_str()?.rsplit_once('#')
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
}
fn flag(v: &Value) -> bool {
    v.as_bool() == Some(true) || v.as_i64() == Some(1)
}
fn scalar(bb: &dyn Fn(&str) -> Option<f64>, key: &str) -> Result<Fp, String> {
    bb(key)
        .filter(|v| v.is_finite())
        .map(Fp::from_data)
        .ok_or_else(|| format!("movement blackboard {key} missing"))
}
fn actions(v: &Value) -> Result<Value, String> {
    if v.is_null() {
        return Ok(Value::Array(vec![]));
    }
    if let Some(state) = v["SerializedState"].as_str() {
        return serde_json::from_str(state).map_err(|e| format!("movement end-action JSON: {e}"));
    }
    if v.is_array() {
        Ok(v.clone())
    } else {
        Err("movement end actions are not an action array".into())
    }
}

pub(crate) fn compile(
    prefab: &str,
    path: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    static FIELDS: OnceLock<FieldFile> = OnceLock::new();
    let data = FIELDS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_casting_fields.json"))
            .expect("casting movement fields")
    });
    let fields = data
        .enemies
        .get(prefab)
        .ok_or_else(|| format!("movement prefab fields missing: {prefab}"))?;
    let owners = fields
        .iter()
        .filter(|f| {
            f.path == path && matches!(f.class.as_str(), "RushAttack" | "PycjmpJumpAbility")
        })
        .collect::<Vec<_>>();
    if owners.len() != 1 {
        return Err(format!(
            "movement ability identity missing/ambiguous: {path}"
        ));
    }
    let owner = owners[0];
    let f = &owner.opts;
    let kind = if owner.class == "RushAttack" {
        Kind::Rush
    } else {
        Kind::Jump
    };
    let pre_delay = Fp::from_data(number(&f["_preDelay"]).ok_or("movement pre-delay missing")?);
    let speed = match kind {
        Kind::Rush => scalar(bb, "move_speed")?,
        Kind::Jump => Fp::from_data(number(&f["_jumpSpeed"]).ok_or("jump speed missing")?),
    };
    if speed <= Fp::ZERO || pre_delay < Fp::ZERO {
        return Err(format!("movement invalid speed/pre-delay: {path}"));
    }
    let distance = if kind == Kind::Jump {
        let distance = bb("dist")
            .or_else(|| number(&f["_jumpDistance"]))
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(Fp::from_data)
            .ok_or("jump dist must be positive")?;
        Some(distance)
    } else {
        None
    };
    let invalid_tile_types = if kind == Kind::Jump {
        u32::try_from(
            f["_invalidTileTypes"]
                .as_i64()
                .ok_or("jump invalid tile mask missing")?,
        )
        .map_err(|_| "jump invalid tile mask out of range")?
    } else {
        6
    };
    if invalid_tile_types & !14 != 0 {
        return Err(format!(
            "movement invalid tile bits unhandled: {invalid_tile_types}"
        ));
    }
    let root = fields
        .iter()
        .filter(|field| {
            field.class == "EnemySkill"
                && (path == field.path || path.starts_with(&format!("{}/", field.path)))
        })
        .max_by_key(|f| f.path.len());
    let target_selector = root
        .and_then(|root| reference(&root.opts["_trigger"]))
        .and_then(|(trigger, _)| {
            fields
                .iter()
                .find(|field| field.path == trigger && field.class == "AdvancedSelectorWithID")
        });
    let target_id = target_selector
        .and_then(|field| field.opts["_filterID"].as_str())
        .filter(|id| !id.is_empty())
        .map(str::to_string);
    if kind == Kind::Rush && target_id.is_none() {
        return Err(format!(
            "RushAttack asset target-ID selector missing: {path}"
        ));
    }
    let target_filter = target_selector.map(|selector| {
        let n = |key: &str| selector.opts[key].as_i64().unwrap_or(0);
        let side = n("_targetSide");
        TargetFilter {
            same_side: side == 1,
            side_any: !matches!(side, 1 | 2),
            motion: n("_targetMotion"),
            category: n("_targetCategory"),
            tf: n("_ignoreTargetFree") == 0,
            atf: n("_ignoreAllyTargetFree") == 0,
         selective: None, }
    });
    let mut end_actions = BTreeMap::new();
    for behaviour in fields
        .iter()
        .filter(|f| f.path == path && f.class == "PyczogJumpActionBehaviour")
    {
        for entry in behaviour.opts["_jumpEndActions"]
            .as_array()
            .ok_or("jump end-action entries missing")?
        {
            let event = entry["jumpEndType"]
                .as_i64()
                .ok_or("jump end-action type missing")?;
            if !matches!(event, 1 | 2 | 3) {
                return Err(format!("jump end-action type unhandled: {event}"));
            }
            let body = actions(&entry["actions"])?;
            let ops = crate::nodes::with_owner_side(true, || {
                crate::nodes::compile_tile_actions(&body, bb, &|_| None)
            })?;
            end_actions
                .entry(event)
                .or_insert_with(Vec::new)
                .extend(ops);
        }
    }
    let canonical = crate::prefab::get()
        .enemy(prefab)
        .ok_or("movement canonical prefab missing")?;
    let normalized = crate::enemy_casting_buff::with_fields(canonical, prefab)?;
    let p = &normalized;
    let mode = p
        .comps
        .iter()
        .filter(|c| {
            c.kind == "mode" && (path == c.path || path.starts_with(&format!("{}/", c.path)))
        })
        .max_by_key(|c| c.path.len())
        .map(|c| c.path.as_str());
    let marks = p
        .comps
        .iter()
        .filter(|c| {
            c.class == "BuffDuringCastingFixed"
                && (path == c.path || path.starts_with(&format!("{}/", c.path)))
        })
        .flat_map(|c| {
            c.buffs
                .get("_buffs")
                .into_iter()
                .flatten()
                .map(|b| b.key.as_str())
        })
        .collect::<BTreeSet<_>>();
    let mut sweeps = Vec::new();
    let mut handled_aura_paths = Vec::new();
    for group in p.comps.iter().filter(|c| {
        c.class == "ToggleablePassiveAbilityGroup"
            && mode.is_none_or(|mode| c.path.starts_with(&format!("{mode}/")))
    }) {
        let Some((checker_path, checker_class)) = group.opts.get("_checker").and_then(reference)
        else {
            continue;
        };
        if checker_class != "FilterBuffToggleChecker" {
            continue;
        }
        let Some(checker) = p.at(checker_path).find(|c| c.class == checker_class) else {
            return Err("movement aura checker missing".into());
        };
        if checker.opt_i64("_excludeBuff") != 0 || !marks.contains(checker.opt_str("_buffKey")) {
            continue;
        }
        let talent = p
            .comps
            .iter()
            .filter(|c| {
                matches!(
                    c.class.as_str(),
                    "Talent" | "AppearSyncedTalent" | "RebornTalent"
                ) && (group.path == c.path || group.path.starts_with(&format!("{}/", c.path)))
            })
            .max_by_key(|c| c.path.len())
            .ok_or("movement aura talent board missing")?;
        let family = if talent.opt_str("_overwriteTalentKey").is_empty() {
            talent.path.rsplit('/').next().unwrap_or("")
        } else {
            talent.opt_str("_overwriteTalentKey")
        };
        let family_bb = |key: &str| bb(&format!("{family}.{key}")).or_else(|| bb(key));
        for target in group
            .opts
            .get("_abilities")
            .and_then(Value::as_array)
            .ok_or("movement aura children missing")?
        {
            let (aura_path, aura_class) =
                reference(target).ok_or("movement aura child reference malformed")?;
            if aura_class != "AuraAbility" {
                return Err(format!("movement attached child unhandled: {aura_class}"));
            }
            let aura = p
                .at(aura_path)
                .find(|c| c.class == aura_class)
                .ok_or("movement aura input missing")?;
            let radius = family_bb("range_radius")
                .or_else(|| p.circle_ranges.get(aura_path).and_then(|r| r.radius))
                .filter(|r| r.is_finite() && *r > 0.0)
                .map(Fp::from_data)
                .ok_or("movement aura radius missing")?;
            let (vp, vc) = aura
                .opts
                .get("_targetValidator")
                .and_then(reference)
                .ok_or("movement aura validator missing")?;
            if vc != "TargetValidator" {
                return Err(format!("movement aura validator unhandled: {vc}"));
            }
            let validator = p
                .at(vp)
                .find(|c| c.class == vc)
                .ok_or("movement aura validator input missing")?;
            let options = validator
                .opts
                .get("_targetOptions")
                .ok_or("movement aura target options missing")?;
            let n = |key: &str| options[key].as_i64().unwrap_or(0);
            let (tf, atf) = TargetFilter::target_free_checks(&n)?;
            let side = n("targetSide");
            let filter = TargetFilter {
                same_side: side == 1,
                side_any: !matches!(side, 1 | 2),
                motion: n("targetMotion"),
                category: n("targetCategory"),
                tf,
                atf,
             selective: None, };
            let mut buffs = Vec::new();
            for raw in aura.buffs.get("_buffs").into_iter().flatten() {
                if let Some(buff) = crate::component::bind_buff(raw, &family_bb, true, true)? {
                    buffs.push(buff);
                }
            }
            if buffs.is_empty() {
                return Err(format!("movement sweep payload missing: {aura_path}"));
            }
            sweeps.push(Sweep {
                path: aura_path.to_string(),
                radius,
                filter,
                buffs,
            });
            handled_aura_paths.push(aura_path.to_string());
        }
        handled_aura_paths.push(group.path.clone());
    }
    Ok(Plan {
        path: path.to_string(),
        kind,
        speed,
        distance,
        pre_delay,
        check_reach_target: kind == Kind::Rush || flag(&f["_checkReachTarget"]),
        backwards: flag(&f["_jumpBackFromTarget"]),
        stop_if_target_dead: flag(&f["_interuptIfTargetDead"]),
        allow_no_target: flag(&f["_allowNoTarget"]),
        invalid_tile_types,
        target_id,
        target_filter,
        end_actions,
        sweeps,
        handled_aura_paths,
    })
}

#[derive(Clone, Debug)]
pub(crate) struct Move {
    pub id: u64,
    pub plan: Arc<Plan>,
    pub target: Option<u32>,
    pub direction: (Fp, Fp),
    pub remaining: Fp,
    pub start_at: Fp,
    pub last_at: Fp,
    pub released: bool,
    pub hit: Vec<BTreeSet<u32>>,
    pub attached: Vec<u32>,
}
#[derive(Default)]
pub(crate) struct State {
    pub next: u64,
    pub moves: BTreeMap<u32, Move>,
    pub generations: BTreeMap<u32, u64>,
    pub paths: BTreeMap<u32, String>,
    pub specs: BTreeMap<(u32, String, usize), Vec<crate::buff::SpecId>>,
    pub completed: BTreeMap<u32, (String, i64)>,
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    // TEXT RushAttack move_speed "蓄力后冲向锁定目标" (_preDelay=3, move_speed=8)
    fn rush_uses_asset_id_and_its_skill_speed_without_enemy_id_dispatch() {
        let p = compile(
            "enemy_5011_mstrfd",
            "enemy_5011_mstrfd/Modes/Default/Skills/Rush",
            &|key| (key == "move_speed").then_some(8.),
        )
        .unwrap();
        assert_eq!(p.pre_delay, Fp::from_int(3));
        assert_eq!(p.speed, Fp::from_int(8));
        assert_eq!(p.target_id.as_deref(), Some("trap_059_peacokfool"));
    }
    #[test]
    // TEXT enemy_1573_pyczog ReinRush.hit_cnt "御龙期间撞击了2次高台，则倒地一段时间"
    fn riding_jump_keeps_distance_speed_tile_mask_and_original_end_action_branch() {
        let p = compile(
            "enemy_1573_pyczog",
            "enemy_1573_pyczog/Modes/Riding/Body/Skills/ReinRush",
            &|key| match key {
                "dist" => Some(15.),
                "hit_cnt" => Some(2.),
                "CrushEnemy.atk_scale" => Some(3.),
                "CrushEnemy.pollute_atk_scale" => Some(5.),
                "CrushEnemy.range_radius" => Some(0.3),
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(p.distance, Some(Fp::from_int(15)));
        assert_eq!(p.speed, Fp::from_int(2));
        assert_eq!(p.invalid_tile_types, 6);
        let graph = crate::nodes::Graph {
            events: vec![(crate::nodes::Ev::BuffStart, p.end_actions[&2].clone())],
            ..Default::default()
        };
        let mut names = Vec::new();
        graph.enemy_skill_names(&mut names);
        assert!(names.contains(&"HitWall".into()));
        assert!(names.contains(&"HitDown".into()));
        assert!(!p.sweeps.is_empty());
    }
}
