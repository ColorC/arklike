//! [STUB DurbusAbility] Literal passenger composition and release.
//! Real unit UIDs are carried; native selector/validator data determine who
//! may join, and ordinary Buffs switch the composed carrier's attack mode.
use crate::{
    component::{CBuff, TargetFilter},
    data::EnemyTemplate,
    fp::Fp,
    nodes::{Op, Role},
    prefab::{Comp, EnemyPrefab},
    selector_runtime::SelectorSpec,
    world::{Mover, Uid},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub const NODE_KINDS: &[&str] = &[
    "DurBusAbilityReleasePassenger",
    "DurBusAbilityCheckPassengers",
];

#[derive(Clone, Debug, PartialEq)]
pub struct CheckOp {
    pub owner: Role,
    pub ability: String,
    pub mark: bool,
    pub search: Option<bool>,
}
pub fn compile_check(node: &Value) -> Result<CheckOp, String> {
    for key in node
        .as_object()
        .ok_or("Durbus check object missing")?
        .keys()
    {
        if ![
            "$type",
            "_targetType",
            "_abilityName",
            "_markCurrentPassengers",
            "_setSearchPassengersStatus",
            "_searchPassengersStatus",
        ]
        .contains(&key.as_str())
        {
            return Err(format!("Durbus check unknown field {key}"));
        }
    }
    let flag = |key: &str| {
        node[key]
            .as_bool()
            .ok_or_else(|| format!("Durbus check flag {key} missing"))
    };
    Ok(CheckOp {
        owner: crate::nodes::role(&node["_targetType"], "Durbus check owner")?,
        ability: node["_abilityName"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("Durbus check ability missing")?
            .into(),
        mark: flag("_markCurrentPassengers")?,
        search: if flag("_setSearchPassengersStatus")? {
            Some(flag("_searchPassengersStatus")?)
        } else {
            None
        },
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReleaseOp {
    pub owner: Role,
    pub ability: String,
    pub last_only: bool,
    pub marked_only: bool,
}

pub fn compile_release(node: &Value) -> Result<ReleaseOp, String> {
    for key in node
        .as_object()
        .ok_or("DurBusAbilityReleasePassenger node object missing")?
        .keys()
    {
        if !matches!(
            key.as_str(),
            "$type"
                | "_targetType"
                | "_abilityName"
                | "_releaseLastOnly"
                | "_releaseOnProjectileTracePos"
                | "_releaseOnProjectileCurrentPos"
                | "_releaseMarkedOnly"
        ) {
            return Err(format!("DurBusAbilityReleasePassenger unknown field {key}"));
        }
    }
    for key in [
        "_releaseOnProjectileTracePos",
        "_releaseOnProjectileCurrentPos",
    ] {
        if node[key].as_bool() != Some(false) {
            return Err(format!(
                "DurBusAbilityReleasePassenger {key} branch not implemented"
            ));
        }
    }
    Ok(ReleaseOp {
        owner: crate::nodes::role(&node["_targetType"], "DurBusAbilityReleasePassenger owner")?,
        ability: node["_abilityName"]
            .as_str()
            .filter(|v| !v.is_empty())
            .ok_or("DurBusAbilityReleasePassenger ability name missing")?
            .to_string(),
        last_only: node["_releaseLastOnly"]
            .as_bool()
            .ok_or("DurBusAbilityReleasePassenger last-only flag missing")?,
        marked_only: node["_releaseMarkedOnly"]
            .as_bool()
            .ok_or("Durbus marked-only flag missing")?,
    })
}

#[derive(Clone, Debug)]
pub(crate) enum Validation {
    Enemy {
        options: TargetFilter,
        levels: i64,
        motion: i64,
        allow_none: bool,
        way: i64,
        blocked: bool,
    },
    Buffs {
        options: TargetFilter,
        keys: Vec<String>,
        exclude: bool,
        source_only: bool,
        host_as_target: bool,
    },
    Group {
        options: TargetFilter,
        and: bool,
        children: Vec<Validation>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Fall {
    pub component_index: usize,
    pub talent_index: usize,
    pub alias: String,
    pub duration: Option<Fp>,
    pub spell: Option<Fp>,
    pub actions: Vec<Op>,
    pub active: Vec<CBuff>,
    pub events: Vec<(u8, Vec<CBuff>)>,
}

#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub path: String,
    pub component_index: usize,
    pub talent_index: usize,
    pub alias: String,
    pub enabled: bool,
    pub selector: Arc<SelectorSpec>,
    pub validator: Validation,
    pub max_count: usize,
    pub search_modes: Option<Vec<u8>>,
    pub use_host_route: bool,
    pub nearest_endpoint: bool,
    pub branch_route: Option<(String, usize)>,
    pub set_host_pos: bool,
    pub assign_count: bool,
    pub appear_center: bool,
    pub release_delay: Fp,
    pub random_offset: Fp,
    pub carry_source_passenger: bool,
    pub ignore_host: bool,
    pub passive: Vec<CBuff>,
    pub carry: Vec<CBuff>,
    pub released: Vec<CBuff>,
    pub carry_mode: Option<u8>,
    pub interrupt_on_detach: bool,
    pub fall: Option<Fall>,
}

fn num(c: &Comp, key: &str) -> Result<f64, String> {
    c.opts
        .get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("DurbusAbility missing number {key}"))
}
fn int(c: &Comp, key: &str) -> Result<i64, String> {
    c.opts
        .get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("DurbusAbility missing integer {key}"))
}
fn flag(c: &Comp, key: &str) -> Result<bool, String> {
    match int(c, key)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(format!("DurbusAbility invalid bool {key}")),
    }
}
fn reference(value: &Value) -> Result<(&str, &str), String> {
    value["$ref"]
        .as_str()
        .and_then(|v| v.rsplit_once('#'))
        .ok_or("DurbusAbility reference missing/malformed".into())
}
fn tuple<'a>(p: &'a EnemyPrefab, path: &str, class: &str) -> Result<&'a Comp, String> {
    let mut matches = p
        .comps
        .iter()
        .filter(|c| c.path == path && c.class == class);
    let c = matches
        .next()
        .ok_or_else(|| format!("DurbusAbility component {path}#{class} missing"))?;
    if matches.next().is_some() {
        return Err(format!("DurbusAbility ambiguous reference {path}#{class}"));
    }
    Ok(c)
}

fn options(c: &Comp) -> Result<TargetFilter, String> {
    let options = c
        .opts
        .get("_targetOptions")
        .and_then(Value::as_object)
        .ok_or("Durbus validator target options missing")?;
    let get = |key: &str| options.get(key).and_then(Value::as_i64).unwrap_or(0);
    for key in [
        "excludeSomeAbnormalFlags",
        "containSomeAbnormalFlags",
        "purposeMask",
        "professionMask",
        "checkUnitType",
        "onlyIgnoreSomeOfTargetFreeCase",
    ] {
        if get(key) != 0 {
            return Err(format!(
                "Durbus validator target option {key} not implemented"
            ));
        }
    }
    let side = options
        .get("targetSide")
        .and_then(Value::as_i64)
        .ok_or("Durbus validator target side missing")?;
    let motion = options
        .get("targetMotion")
        .and_then(Value::as_i64)
        .ok_or("Durbus validator target motion missing")?;
    let category = options
        .get("targetCategory")
        .and_then(Value::as_i64)
        .ok_or("Durbus validator target category missing")?;
    let (tf, atf) = TargetFilter::target_free_checks(&get)?;
    Ok(TargetFilter {
        same_side: side == 1,
        side_any: get("ignoreTargetSide") != 0 || side == 3,
        motion: if get("ignoreMotionMode") != 0 {
            i64::MAX
        } else {
            motion
        },
        category,
        tf,
        atf,
     selective: None, })
}

fn validator(p: &EnemyPrefab, raw: &Value, ancestors: &[String]) -> Result<Validation, String> {
    let (path, class) = reference(raw)?;
    let identity = format!("{path}#{class}");
    if ancestors.contains(&identity) {
        return Err("Durbus validator reference cycle".into());
    }
    let c = tuple(p, path, class)?;
    let options = options(c)?;
    match class {
        "AdvancedEnemyValidator" => Ok(Validation::Enemy {
            options,
            levels: int(c, "_enemyLevelMask")?,
            motion: int(c, "_motionMask")?,
            allow_none: flag(c, "_allowNoneApplyWay")?,
            way: int(c, "_applyWay")?,
            blocked: flag(c, "_checkIsBlockedByOwner")?,
        }),
        "FilterBuffTargetValidator" => {
            let keys = c
                .opts
                .get("_buffs")
                .and_then(Value::as_array)
                .ok_or("Durbus validator buff keys missing")?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .ok_or("Durbus validator invalid buff key".to_string())
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Validation::Buffs {
                options,
                keys,
                exclude: flag(c, "_excludeKey")?,
                source_only: flag(c, "_filterBuffSource")?,
                host_as_target: flag(c, "_hostAsTarget")?,
            })
        }
        "MultiTargetValidator" => {
            if c.opts
                .get("_invertedValidators")
                .and_then(Value::as_array)
                .is_none_or(|v| !v.is_empty())
            {
                return Err("Durbus inverted validators not implemented".into());
            }
            let mut ancestors = ancestors.to_vec();
            ancestors.push(identity);
            let children = c
                .opts
                .get("_validators")
                .and_then(Value::as_array)
                .ok_or("Durbus child validators missing")?
                .iter()
                .map(|v| validator(p, v, &ancestors))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Validation::Group {
                options,
                and: flag(c, "_isAnd")?,
                children,
            })
        }
        other => Err(format!("Durbus validator class {other} not implemented")),
    }
}

fn buffs(c: &Comp, key: &str, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Vec<CBuff>, String> {
    let raw = match c.buffs.get(key) {
        Some(v) => v.clone(),
        None => c
            .opts
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("DurbusAbility {key} list missing"))?
            .iter()
            .map(crate::prefab::buff_of)
            .collect(),
    };
    raw.iter()
        .map(|b| crate::component::bind_buff(b, bb, true, true))
        .filter_map(Result::transpose)
        .collect()
}

fn talent_index(
    p: &EnemyPrefab,
    path: &str,
    ability_index: usize,
    class: &str,
) -> Result<usize, String> {
    if let Some((index, _)) = p.comps.iter().enumerate().find(|(_, c)| {
        c.class == "Talent"
            && c.path == path
            && c.opts
                .get("_ability")
                .and_then(|v| v["$ref"].as_str())
                .is_some_and(|r| r == format!("{path}#{class}"))
    }) {
        return Ok(index);
    }
    // The older input omitted Talent._ability. Literal choice: keep every
    // component's ordinal and pair with its preceding Talent on this object;
    // Durbus and the separately named FallDawn action are never path-deduped.
    p.comps
        .iter()
        .enumerate()
        .take(ability_index)
        .rev()
        .find(|(_, c)| c.path == path && c.class == "Talent")
        .map(|(i, _)| i)
        .ok_or("DurbusAbility talent identity missing".into())
}

pub(crate) fn compile(t: &EnemyTemplate) -> Result<Vec<Plan>, String> {
    let original = crate::prefab::get()
        .enemy(&t.prefab)
        .ok_or("Durbus prefab missing")?;
    if !original.comps.iter().any(|c| c.class == "DurbusAbility") {
        return Ok(vec![]);
    }
    let p = crate::enemy_casting_buff::with_fields(original, &t.prefab)?;
    let mut plans = Vec::new();
    for (component_index, c) in p
        .comps
        .iter()
        .enumerate()
        .filter(|(_, c)| c.class == "DurbusAbility")
    {
        for key in c.opts.keys() {
            if !matches!(
                key.as_str(),
                "m_Enabled"
                    | "_selector"
                    | "_metadata"
                    | "_interruptAbilityOnDetach"
                    | "_attachPassiveBuffsOnDummy"
                    | "_ignoreIfOwnerDead"
                    | "_forceAsDmgOrHealAbility"
                    | "_randomOffsetBound"
                    | "_passengerEffects"
                    | "_noPassengerEffect"
                    | "_passiveBuffs"
                    | "_targetValidator"
                    | "_useHostRoute"
                    | "_appearOnTileCenter"
                    | "_passengerToNearestEndPoint"
                    | "_passengerUseBranchRoute"
                    | "_delayToReleasePassengers"
                    | "_onlySearchPassengerInSpecifiedMode"
                    | "_modeIndex"
                    | "_extraModeIndex"
                    | "_disablePassengerAppearColor"
                    | "_effectOnPassengerWhenRelease"
                    | "_effectWhenAddPassenger"
                    | "_setToHostPosBeforeReassignRoute"
                    | "_assignPassengerCountToBb"
                    | "_buffsWhenCarryPassenger"
                    | "_passengerAsCarryBuffSource"
                    | "_buffsToReleasedPassenger"
                    | "_ignoreHost"
            ) {
                return Err(format!("DurbusAbility field {key} not implemented"));
            }
        }
        // Effect keys, appearance colors and passenger renderers are visual.
        // The owner here is a real unit, so the dummy-only attachment flag
        // does not alter which passive Buffs this host receives.
        let family = c
            .path
            .rsplit('/')
            .next()
            .ok_or("Durbus talent name missing")?;
        let prefix = format!("{}.", family.to_ascii_lowercase());
        let values = t
            .talent_bb
            .iter()
            .filter_map(|(key, value, _)| {
                key.to_ascii_lowercase()
                    .strip_prefix(&prefix)
                    .map(|k| (k.to_string(), *value))
            })
            .collect::<Vec<_>>();
        let strings = t
            .talent_bb
            .iter()
            .filter_map(|(key, _, value)| {
                Some((
                    key.to_ascii_lowercase().strip_prefix(&prefix)?.to_string(),
                    value.clone()?,
                ))
            })
            .collect::<Vec<_>>();
        let branch_route = if flag(c, "_passengerUseBranchRoute")? {
            let id = strings
                .iter()
                .find(|(k, _)| k == "branch_id")
                .map(|(_, v)| v.clone())
                .filter(|s| !s.is_empty())
                .ok_or("Durbus branch_id missing")?;
            // [STUB DurbusAbility] A branch phase selects its authored enemy
            // route; the native optional phase index defaults to zero.
            let phase = values
                .iter()
                .find(|(k, _)| k == "phase_index")
                .map_or(0., |(_, v)| *v);
            if phase < 0. || phase.fract() != 0. {
                return Err("Durbus invalid branch phase_index".into());
            }
            Some((id, phase as usize))
        } else {
            None
        };
        let _strings = crate::component::AbilityBbStr::set(strings);
        let bb = |key: &str| {
            values
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|x| x.1)
        };
        let max = bb("max_cnt")
            .filter(|v| v.is_finite() && *v >= 0.0 && v.fract() == 0.0)
            .ok_or("Durbus max_cnt missing/invalid")?;
        for key in ["_ignoreIfOwnerDead", "_forceAsDmgOrHealAbility"] {
            if flag(c, key)? {
                return Err(format!("DurbusAbility {key} branch not implemented"));
            }
        }
        let release_delay = Fp::from_data(num(c, "_delayToReleasePassengers")?);
        let random_offset = Fp::from_data(num(c, "_randomOffsetBound")?);
        if release_delay < Fp::ZERO || random_offset < Fp::ZERO {
            return Err("Durbus negative delay/offset".into());
        }
        let search_modes = if flag(c, "_onlySearchPassengerInSpecifiedMode")? {
            let mut modes =
                vec![u8::try_from(int(c, "_modeIndex")?).map_err(|_| "Durbus invalid mode index")?];
            for value in c
                .opts
                .get("_extraModeIndex")
                .and_then(Value::as_array)
                .ok_or("Durbus extra mode list missing")?
            {
                modes.push(
                    u8::try_from(value.as_i64().ok_or("Durbus invalid extra mode")?)
                        .map_err(|_| "Durbus extra mode out of range")?,
                );
            }
            Some(modes)
        } else {
            None
        };
        let passive = buffs(c, "_passiveBuffs", &bb)?;
        let carry = buffs(c, "_buffsWhenCarryPassenger", &bb)?;
        let released = buffs(c, "_buffsToReleasedPassenger", &bb)?;
        let mut carry_modes = BTreeSet::new();
        for buff in &carry {
            for (_, node) in &buff.program {
                if let crate::template::Node::SwitchMode { mode, .. } = node {
                    carry_modes.insert(*mode);
                }
            }
            if let Some(graph) = &buff.graph {
                let mut modes = vec![];
                graph.switch_modes(&mut modes);
                carry_modes.extend(modes.into_iter().filter_map(|m| u8::try_from(m).ok()));
            }
        }
        // [STUB DurbusAbility] A carry Buff can switch into its carrying
        // mode on start and restore another mode on finish. Both callbacks
        // execute normally; only a single-mode instant mark needs the
        // transport's empty-cargo restore helper.
        let actions = p
            .comps
            .iter()
            .enumerate()
            .filter(|(_, a)| a.path == c.path && a.class == "AnimatedActionToOwnerAbility")
            .collect::<Vec<_>>();
        if actions.len() > 1 {
            return Err("Durbus sibling action identity ambiguous".into());
        }
        let fall = if let Some((index, a)) = actions.first().copied() {
            let alias = a
                .opts
                .get("_metadata")
                .and_then(|m| m["namedAsAlias"].as_str())
                .filter(|s| !s.is_empty())
                .ok_or("Durbus sibling action alias missing")?
                .to_string();
            if a.opts.get("_selector").is_some_and(|v| !v.is_null()) {
                return Err("Durbus sibling non-owner selector not implemented".into());
            }
            let anim = a.opt_str("_animKey");
            let clip = crate::enemy_casting_buff::animation(&t.prefab, anim);
            let duration = clip.map(|c| c.0).or_else(|| {
                bb(a.opt_str("_cooldownKey"))
                    .filter(|v| *v > 0.0)
                    .map(Fp::from_data)
            });
            let spell = if a.opt_i64("_waitForAttackEvent") != 0 {
                clip.and_then(|c| c.1).or(duration)
            } else {
                Some(Fp::from_data(a.opt_f64("_preDelay")))
            };
            let mut events = Vec::new();
            for b in p.at(&c.path).filter(|b| b.class == "BuffToOwner") {
                if b.opt_i64("_extraCondition") != 0 {
                    return Err("Durbus sibling BuffToOwner condition not implemented".into());
                }
                let event = u8::try_from(b.opt_i64("_runActionOnEvent"))
                    .ok()
                    .filter(|v| (2..=5).contains(v))
                    .ok_or("Durbus sibling BuffToOwner event invalid")?;
                events.push((event, buffs(b, "_buffs", &bb)?));
            }
            let actions = crate::nodes::compile_tile_actions(
                a.actions
                    .as_ref()
                    .ok_or("Durbus sibling action body missing")?,
                &bb,
                &|key| {
                    t.talent_bb
                        .iter()
                        .find(|(k, _, _)| k.eq_ignore_ascii_case(&format!("{family}.{key}")))
                        .and_then(|(_, _, v)| v.clone())
                },
            )?;
            Some(Fall {
                component_index: index,
                talent_index: talent_index(&p, &c.path, index, &a.class)?,
                alias,
                duration,
                spell,
                actions,
                active: buffs(a, "_activeBuffs", &bb)?,
                events,
            })
        } else {
            None
        };
        plans.push(Plan {
            path: c.path.clone(),
            component_index,
            talent_index: talent_index(&p, &c.path, component_index, &c.class)?,
            alias: c
                .opts
                .get("_metadata")
                .and_then(|m| m["namedAsAlias"].as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(family)
                .to_string(),
            enabled: flag(c, "m_Enabled")?,
            selector: Arc::new(crate::selector_runtime::compile_selector(&p, c, &bb)?),
            validator: validator(
                &p,
                c.opts
                    .get("_targetValidator")
                    .ok_or("Durbus target validator missing")?,
                &[],
            )?,
            max_count: max as usize,
            search_modes,
            use_host_route: flag(c, "_useHostRoute")?,
            nearest_endpoint: flag(c, "_passengerToNearestEndPoint")?,
            branch_route,
            set_host_pos: flag(c, "_setToHostPosBeforeReassignRoute")?,
            assign_count: flag(c, "_assignPassengerCountToBb")?,
            appear_center: flag(c, "_appearOnTileCenter")?,
            release_delay,
            random_offset,
            carry_source_passenger: flag(c, "_passengerAsCarryBuffSource")?,
            ignore_host: flag(c, "_ignoreHost")?,
            passive,
            carry,
            released,
            carry_mode: (carry_modes.len() == 1)
                .then(|| carry_modes.first().copied())
                .flatten(),
            interrupt_on_detach: flag(c, "_interruptAbilityOnDetach")?,
            fall,
        });
    }
    Ok(plans)
}

#[derive(Clone, Debug)]
pub(crate) struct Passenger {
    pub uid: Uid,
    pub prior_host: Option<Uid>,
    pub prior_disappeared: bool,
    pub prior_mover: Option<Mover>,
    pub prior_pos: (Fp, Fp),
    pub hidden: u32,
}
#[derive(Clone, Debug)]
pub(crate) struct FallCast {
    pub spell_at: Fp,
    pub end_at: Fp,
    pub spelled: bool,
}
#[derive(Clone, Debug)]
pub(crate) struct Transport {
    pub plan: Arc<Plan>,
    pub cargo: Vec<Passenger>,
    pub carry: Vec<u32>,
    pub passive: Vec<u32>,
    pub fall: Option<FallCast>,
    pub stopped: bool,
    pub search_enabled: bool,
    pub marked: BTreeSet<Uid>,
}
#[derive(Clone, Debug)]
pub(crate) struct Release {
    pub owner: Uid,
    pub index: usize,
    pub at: Fp,
    pub pos: (Fp, Fp),
    pub route: Option<Mover>,
    pub plan: Arc<Plan>,
    pub passengers: Vec<Passenger>,
    pub remaining_count: usize,
}
#[derive(Default)]
pub(crate) struct State {
    pub initialized: BTreeSet<Uid>,
    pub errors: BTreeMap<Uid, String>,
    pub transports: BTreeMap<(Uid, usize), Transport>,
    pub passengers: BTreeMap<Uid, (Uid, usize)>,
    pub releases: Vec<Release>,
}

#[cfg(all(test, feature = "repo-tests"))]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn template() -> EnemyTemplate {
        let data = crate::c10e_tests::data().unwrap();
        let mut t = crate::data::Level::load(data, &crate::c13_tests::basic())
            .unwrap()
            .enemies
            .remove(0);
        t.prefab = "enemy_1347_fyshp".into();
        t.talent_bb = vec![
            ("Bus.enemy_key".into(), 0., Some("enemy_1345_tplamb".into())),
            ("Bus.max_cnt".into(), 1., None),
            ("Bus.mode".into(), 0., None),
        ];
        t
    }

    pub(crate) fn original(id: &str) -> EnemyTemplate {
        let data = crate::c10e_tests::data().unwrap();
        let mut t = template();
        let db: Value = serde_json::from_str(
            &std::fs::read_to_string(data.root.join("levels/enemydata/enemy_database.json"))
                .unwrap(),
        )
        .unwrap();
        let row = &db["enemies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["key"] == id)
            .unwrap()["value"][0]["enemyData"];
        t.key = id.into();
        t.prefab = id.into();
        t.talent_bb = row["talentBlackboard"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                (
                    b["key"].as_str().unwrap().into(),
                    b["value"].as_f64().unwrap(),
                    b["valueStr"].as_str().map(str::to_string),
                )
            })
            .collect();
        t.level_type = 1;
        t.apply_way = 1;
        t
    }

    #[test]
    // TEXT DurbusAbility max_cnt "最多3个 / 最多4个 / 装载最多5名乘客"
    fn literal_capacity_delays_sources_and_shared_asset_fields() {
        for (id, max, delay, host, center) in [
            ("enemy_1263_durbus", 3, 0., true, false),
            ("enemy_1263_durbus_2", 3, 0., true, false),
            ("enemy_1302_ymtro_2", 4, 0., false, true),
            ("enemy_10159_mntrjn", 5, 0., true, false),
            ("enemy_1346_ynshp", 1, 1.2999999523162842, true, false),
            ("enemy_10047_shrknt", 1, 0.8999999761581421, true, false),
        ] {
            let p = compile(&original(id)).unwrap().remove(0);
            assert_eq!(
                (
                    p.max_count,
                    p.release_delay,
                    p.use_host_route,
                    p.appear_center
                ),
                (max, Fp::from_data(delay), host, center)
            );
        }
        let data: Value =
            serde_json::from_str(crate::rule_data_str!("enemy_transport_fields.json")).unwrap();
        assert_eq!(data["enemies"].as_object().unwrap().len(), 20);
        for (id, fields) in data["enemies"].as_object().unwrap() {
            let raw = crate::prefab::get().enemy(id).unwrap();
            let enriched = crate::enemy_casting_buff::with_fields(raw, id).unwrap();
            for f in fields
                .as_array()
                .unwrap()
                .iter()
                .filter(|f| f["class"] == "DurbusAbility")
            {
                let c = &enriched.comps[f["component_index"].as_u64().unwrap() as usize];
                for key in [
                    "_passengerToNearestEndPoint",
                    "_passengerUseBranchRoute",
                    "_assignPassengerCountToBb",
                    "_setToHostPosBeforeReassignRoute",
                ] {
                    assert_eq!(c.opts[key], f["opts"][key], "{id}:{key}");
                }
            }
        }
    }

    #[test]
    // TEXT DurbusAbility Bus.max_cnt "与风情街‘操盘手’一起‘叠叠乐’，组合后可以进行远程攻击"
    fn literal_bus_retains_native_selector_buffs_and_separate_talent_ordinals() {
        let t = template();
        let plans = compile(&t).unwrap();
        assert_eq!(plans.len(), 1);
        let p = &plans[0];
        assert_eq!((p.component_index, p.talent_index), (12, 11));
        assert_eq!(p.max_count, 1);
        assert_eq!(
            p.selector.range,
            crate::component::CRange::Circle(Fp::from_data(0.5))
        );
        assert_eq!(p.search_modes.as_deref(), Some(&[0][..]));
        assert!(p.use_host_route);
        assert_eq!(p.release_delay, Fp::ONE);
        assert_eq!(p.carry[0].key, "enemy_fyshp_mark");
        assert!(!p.carry_source_passenger);
        assert_eq!(p.carry[0].life, Some(Fp::ZERO));
        assert_eq!(p.carry_mode, Some(1));
        assert_eq!(p.passive[0].key, "enemy_fyshp_start");
        let fall = p.fall.as_ref().unwrap();
        assert_eq!((fall.component_index, fall.talent_index), (21, 20));
        assert_eq!(fall.alias, "FallDawn");
        assert_eq!(fall.duration, Some(Fp::ONE));
        assert_eq!(fall.spell, Some(Fp::ONE));
        assert_eq!(fall.events[0].0, 4);
        assert_eq!(fall.events[0].1[0].key, "enemy_fyshp_falldawn");
        let Validation::Group { and, children, .. } = &p.validator else {
            panic!("native group")
        };
        assert!(*and);
        assert!(
            matches!(&children[0], Validation::Buffs { keys, exclude:false, .. } if keys == &["enemy_tplamb_die"])
        );
        assert!(
            matches!(&children[1], Validation::Buffs { keys, exclude:true, .. } if keys == &["cripple"])
        );
        let raw = crate::prefab::get().enemy(&t.prefab).unwrap();
        assert!(raw
            .comps
            .iter()
            .any(|c| c.class == "RangedAttack" && c.path.contains("/Modes/Bus/")));
    }

    #[test]
    // TEXT DurbusAbility Bus.max_cnt "叠叠乐" requires the authored passenger count and named ability.
    fn missing_board_and_unsupported_release_flags_refuse() {
        let mut t = template();
        t.talent_bb.retain(|(k, _, _)| !k.ends_with("max_cnt"));
        assert!(compile(&t).unwrap_err().contains("max_cnt"));
        let mut node = serde_json::json!({"_targetType":"SOURCE", "_abilityName":"Bus",
            "_releaseLastOnly":false, "_releaseOnProjectileTracePos":false,
            "_releaseOnProjectileCurrentPos":false,"_releaseMarkedOnly":false});
        assert_eq!(compile_release(&node).unwrap().ability, "Bus");
        node["_releaseMarkedOnly"] = true.into();
        assert!(compile_release(&node).unwrap().marked_only);
        node["_releaseOnProjectileCurrentPos"] = true.into();
        assert!(compile_release(&node)
            .unwrap_err()
            .contains("_releaseOnProjectileCurrentPos"));
    }
}
