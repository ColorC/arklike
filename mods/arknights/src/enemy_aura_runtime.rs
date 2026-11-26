//! [STUB AuraAbility] Literal contact Buffs from descriptions and authored BuffData.
use std::{collections::BTreeMap, sync::OnceLock};
pub(crate) fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    static DATA: OnceLock<BTreeMap<String, crate::prefab::TemplateInfo>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_aura_templates.json"))
            .expect("aura templates")
    })
    .get(key)
}
use crate::{
    component::TargetFilter,
    fp::Fp,
    prefab::{Comp, EnemyPrefab},
};
use serde::Deserialize;
use serde_json::Value;
#[derive(Deserialize)]
struct Fields {
    validators: BTreeMap<String, BTreeMap<String, Value>>,
    auras: BTreeMap<String, BTreeMap<String, Value>>,
    geometry: BTreeMap<String, Vec<Collider>>,
    #[serde(default)]
    selectors: BTreeMap<String, BTreeMap<String, Value>>,
}
fn fields() -> &'static Fields {
    static DATA: OnceLock<Fields> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_aura_fields.json")).expect("aura fields")
    })
}
pub(crate) fn enriched(c: &Comp) -> Comp {
    let mut c = crate::enemy_global_aura_runtime::enriched(c);
    crate::enemy_target_range_selector_hosts::enrich(&mut c);
    crate::enemy_mode_selectors::enrich(&mut c);
    let raw = if c.class == "AuraAbility" {
        fields().auras.get(&c.path)
    } else {
        fields().validators.get(&format!("{}#{}", c.path, c.class))
            .or_else(|| fields().selectors.get(&format!("{}#{}", c.path, c.class)))
    };
    if let Some(raw) = raw.or_else(||crate::operator_mode_aura::validator_fields(&c)) {
        for (k, v) in raw {
            c.opts.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    c
}
#[derive(Clone, Debug, PartialEq)]
pub struct Validator {
    pub filter: TargetFilter,
    pub profession: i64,
    pub rarity: i64,
    pub condition: Condition,
    /// TargetOptions._VerifyAdvanced abnormal filters of this validator's `_targetOptions`
    /// ((M1 abnormal bit, must carry)); read only for attachment validators (`compile_attach_validator`),
    /// empty everywhere else.
    pub abnormal: Vec<(u32, bool)>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    Any,
    /// [STUB TokenOrHostTargetValidator] Only the linked host/token family.
    TokenOrHost { same_host: bool },
    RootTile,
    Id {
        value: String,
        reverse: bool,
    },
    Tags {
        values: Vec<String>,
        and: bool,
        unset: bool,
    },
    Buffs {
        keys: Vec<String>,
        exclude: bool,
        source: bool,
        host: bool,
    },
    Enemy {
        levels: i64,
        motion: i64,
        allow_none: bool,
        way: i64,
        blocked: bool,
    },
    Multi {
        and: bool,
        children: Vec<Validator>,
        inverted: Vec<Validator>,
    },
}
fn list(c: &Comp, key: &str) -> Vec<String> {
    c.opts
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}
pub fn compile_validator(p: &EnemyPrefab, c: &Comp) -> Result<Validator, String> {
    validator(p, c, &[], false)
}
/// A PassiveAttachmentAbility `_targetValidator`: as `compile_validator`, and every validator of the tree
/// (MultiTargetValidator children included) also keeps its `_targetOptions` advanced abnormal filters
/// (`excludeSomeAbnormalFlags` / `containSomeAbnormalFlags`, flag by number or name) instead of refusing them.
pub fn compile_attach_validator(p: &EnemyPrefab, c: &Comp) -> Result<Validator, String> {
    validator(p, c, &[], true)
}
fn abnormal_filters(c: &mut Comp) -> Result<Vec<(u32, bool)>, String> {
    let mut out = Vec::new();
    let Some(Value::Object(o)) = c.opts.get_mut("_targetOptions") else { return Ok(out) };
    let n = |o: &serde_json::Map<String, Value>, k: &str| -> Result<i64, String> {
        match o.get(k) {
            None | Some(Value::Null) => Ok(0),
            Some(Value::String(s)) => crate::prefab::abnormal_flag_value(s).ok_or_else(|| format!("abnormal flag {s}")),
            Some(v) => v.as_i64().ok_or_else(|| format!("{k} {v}")),
        }
    };
    let bit = |f: i64| crate::buff::abn_from_native(f).or_else(|| crate::buff::abn_from_native_c23(f)).ok_or_else(|| format!("attachment validator abnormal flag {f} not executed"));
    if n(o, "enableAdvancedOptions")? != 0 {
        if n(o, "excludeSomeAbnormalFlags")? != 0 { out.push((bit(n(o, "excludeAbnormalFlag")?)?, false)); }
        if n(o, "containSomeAbnormalFlags")? != 0 { out.push((bit(n(o, "containAbnormalFlag")?)?, true)); }
    }
    for k in ["excludeSomeAbnormalFlags", "excludeAbnormalFlag", "containSomeAbnormalFlags", "containAbnormalFlag"] { o.remove(k); }
    Ok(out)
}
fn validator(p: &EnemyPrefab, c: &Comp, parents: &[String], abn: bool) -> Result<Validator, String> {
    let mut c = enriched(c);
    let id = format!("{}#{}", c.path, c.class);
    if parents.contains(&id) {
        return Err("aura validator cycle".into());
    }
    let abnormal = if abn { abnormal_filters(&mut c)? } else { Vec::new() };
    let mut plain = c.clone();
    plain.class = "TargetValidator".into();
    let (filter, profession, rarity) = if c.class == "TargetRootTileValidator" {
        (crate::component::target_filter(&c)?, 0, 0)
    } else {
        crate::component::op_validator(&plain)?
    };
    let condition = match c.class.as_str() {
        "TargetValidator" => Condition::Any,
        "TokenOrHostTargetValidator" => {
            if ["_isTargetEnemy","_isOwnerEnemy","_checkIsSameHost"].iter().any(|k|!c.opts.contains_key(*k)) {
                return Err("TokenOrHostTargetValidator relationship fields not extracted".into());
            }
            if c.opt_i64("_isTargetEnemy") != 0 || c.opt_i64("_isOwnerEnemy") != 0 {
                return Err("TokenOrHostTargetValidator enemy-host relation missing".into());
            }
            Condition::TokenOrHost { same_host: c.opt_i64("_checkIsSameHost") != 0 }
        }
        "TargetRootTileValidator" => Condition::RootTile,
        "AdvancedCharacterValidator" => {
            let (f, prof, rar) = crate::component::op_validator(&c)?;
            return Ok(Validator {
                filter: f,
                profession: prof,
                rarity: rar,
                condition: Condition::Any,
                abnormal,
            });
        }
        "SingleIdTargetValidator" => {
            if c.opt_i64("_loadFromBlackboard") != 0 {
                return Err("aura runtime ID blackboard unsupported".into());
            }
            let value = c.opt_str("_targetId").to_string();
            if value.is_empty() {
                return Err("aura target ID missing".into());
            }
            Condition::Id {
                value,
                reverse: c.opt_i64("_reverse") != 0,
            }
        }
        "FilterTagTargetValidator" => Condition::Tags {
            values: list(&c, "_tags"),
            and: c.opt_i64("_isAnd") != 0,
            unset: c.opt_i64("_isUnset") != 0,
        },
        "FilterBuffTargetValidator" => Condition::Buffs {
            keys: list(&c, "_buffs"),
            exclude: c.opt_i64("_excludeKey") != 0,
            source: c.opt_i64("_filterBuffSource") != 0,
            host: c.opt_i64("_hostAsTarget") != 0,
        },
        "AdvancedEnemyValidator" => Condition::Enemy {
            levels: c.opt_i64("_enemyLevelMask"),
            motion: c.opt_i64("_motionMask"),
            allow_none: c.opt_i64("_allowNoneApplyWay") != 0,
            way: c.opt_i64("_applyWay"),
            blocked: c.opt_i64("_checkIsBlockedByOwner") != 0,
        },
        "MultiTargetValidator" => {
            let mut parents = parents.to_vec();
            parents.push(id);
            let children = |key: &str| -> Result<Vec<Validator>, String> {
                c.opts
                    .get(key)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|r| {
                        let id = r["$ref"].as_str().ok_or("aura child validator reference")?;
                        let (path, class) =
                            id.rsplit_once('#').ok_or("aura child validator identity")?;
                        let v = p
                            .at(path)
                            .find(|v| v.class == class)
                            .ok_or("aura child validator missing")?;
                        validator(p, v, &parents, abn)
                    })
                    .collect()
            };
            Condition::Multi {
                and: c.opt_i64("_isAnd") != 0,
                children: children("_validators")?,
                inverted: children("_invertedValidators")?,
            }
        }
        other => return Err(format!("aura validator {other}")),
    };
    Ok(Validator {
        filter,
        profession,
        rarity,
        condition,
        abnormal,
    })
}
#[derive(Clone, Debug)]
pub struct Physics {
    pub validator: Validator,
    pub fixed_grid: Option<std::sync::Arc<Vec<(i32,i32)>>>,
    pub once: bool,
    pub ignore_fake_death: bool,
    pub remove_leave: bool,
    pub remove_detach: bool,
    pub geometry: Option<Vec<Collider>>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Collider {
    pub class: String,
    pub enabled: bool,
    pub offset: [f64; 2],
    pub size: Option<[f64; 2]>,
    pub radius: Option<f64>,
    pub body_affine: [f64; 6],
}
impl Collider {
    /// [STUB AuraAbility] Point-in-authored-contact-shape query. Text does not
    /// specify contact manifolds: use target centre, and invert the complete
    /// static affine so translation, rotation, scale and collider offset apply.
    pub fn contains(&self, relative: (Fp, Fp)) -> bool {
        if !self.enabled {
            return false;
        }
        let [a, b, c, d, tx, ty] = self.body_affine;
        let det = a * d - b * c;
        if det.abs() < 1e-12 {
            return false;
        }
        let x = relative.0.to_f64() - tx;
        let y = relative.1.to_f64() - ty;
        let px = (d * x - b * y) / det - self.offset[0];
        let py = (-c * x + a * y) / det - self.offset[1];
        match self.class.as_str() {
            "CircleCollider2D" => self
                .radius
                .is_some_and(|r| px * px + py * py <= r * r + 1e-12),
            "BoxCollider2D" => self
                .size
                .is_some_and(|s| px.abs() <= s[0] / 2. && py.abs() <= s[1] / 2.),
            _ => false,
        }
    }
}
pub(crate) fn physics(p: &EnemyPrefab, a: &Comp) -> Result<Physics, String> {
    let a = enriched(a);
    let id = a
        .opts
        .get("_targetValidator")
        .and_then(|r| r["$ref"].as_str())
        .ok_or("aura validator reference")?;
    let (path, class) = id.rsplit_once('#').ok_or("aura validator identity")?;
    let c = p
        .at(path)
        .find(|c| c.class == class)
        .ok_or("aura validator missing")?;
    let geometry = fields().geometry.get(&a.path).cloned();
    if geometry.as_ref().is_some_and(|v| {
        v.is_empty()
            || v.iter().any(|c| {
                !matches!(c.class.as_str(), "CircleCollider2D" | "BoxCollider2D")
                    || c.body_affine.iter().any(|v| !v.is_finite())
            })
    }) {
        return Err("aura collider invalid".into());
    }
    let fixed_grid = p.at(&a.path).find(|c|c.class=="ConstBoxRange").map(|c|{
            if c.opt_i64("_extendable")!=0||c.opt_i64("_useBlackboardRangeId")!=0{return Err("aura fixed range dynamic options".into());}
            crate::selector_runtime::fixed_grid(c.opt_str("_rangeId")).cloned().map(std::sync::Arc::new).ok_or_else(||"aura fixed range grids missing".to_string())
        }).transpose()?;
    Ok(Physics {
        validator: compile_validator(p, c)?,
        fixed_grid,
        once: a.opt_i64("_onlyAddBuffOnceForEachTarget") != 0,
        ignore_fake_death: a.opt_i64("_ignoreOwnerFakeDeath") != 0,
        remove_leave: a.opt_i64("_removeBuffWhenTargetLeave") != 0,
        remove_detach: a.opt_i64("_removeBuffWhenAbilityDetached") != 0,
        geometry,
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod const_box_tests {
    use super::*;

    #[test]
    // TEXT AuraAbility ConstBoxRange "附着到目标身上时": retain authored range operands across the family and bind the attachment to its own tile.
    fn fixed_aura_operands_and_attachment_grid_survive_extraction() {
        let data = crate::c10e_tests::data().unwrap();
        let mut count = 0;
        for prefab in crate::prefab::get().enemies.values() {
            for range in prefab.comps.iter().filter(|c| c.class == "ConstBoxRange"
                && prefab.at(&c.path).any(|a| a.class == "AuraAbility")) {
                let id = range.opt_str("_rangeId");
                assert!(data.range_grids(id).is_some(), "{}: missing range {id}", range.path);
                assert!(range.opts.contains_key("_extendable"), "{}", range.path);
                assert!(range.opts.contains_key("_useBlackboardRangeId"), "{}", range.path);
                count += 1;
            }
        }
        assert_eq!(count, 29);
        let prefab = crate::prefab::get().enemy("enemy_2121_dyspl2").unwrap();
        let aura = prefab.comps.iter().find(|c| c.class == "AuraAbility"
            && c.path.ends_with("/CheckAlive")).unwrap();
        assert_eq!(physics(prefab, aura).unwrap().fixed_grid.as_deref(), Some(&vec![(0, 0)]));
    }

    #[test]
    // TEXT AuraAbility ConstBoxRange "附着到目标身上时": missing range operands must refuse rather than become an unrestricted host-marking aura.
    fn missing_fixed_range_never_binds_as_global() {
        let mut prefab = crate::prefab::get().enemy("enemy_2121_dyspl2").unwrap().clone();
        let aura = prefab.comps.iter().find(|c| c.class == "AuraAbility"
            && c.path.ends_with("/CheckAlive")).unwrap().clone();
        prefab.comps.iter_mut().find(|c| c.class == "ConstBoxRange"
            && c.path == aura.path).unwrap().opts.remove("_rangeId");
        assert_eq!(physics(&prefab, &aura).unwrap_err(), "aura fixed range grids missing");
    }
}

/// [STUB SelectorTrigger] Every switched mode uses its authored selector
/// through the ordinary query adapter, including side, range and filters.
pub(crate) fn mode_selector(
    p: &EnemyPrefab,
    path: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Option<crate::selector_runtime::SelectorSpec>, String> {
    let Some(mode) = p.at(path).find(|c| c.kind == "mode") else {
        return Ok(None);
    };
    let Some(id) = mode
        .opts
        .get("_attackTrigger")
        .and_then(|v| v["$ref"].as_str())
    else {
        return Ok(None);
    };
    let (tp, tc) = id.rsplit_once('#').ok_or("mode trigger identity")?;
    if tc == "NeverTrigger" {
        return Ok(None);
    }
    // [STUB AlwaysTrigger/AnimatedActionToTargetAbility] An authored
    // no-target recovery cast has its own ordinary component timer and end
    // event. It does not perform a spatial target search.
    if tc=="AlwaysTrigger" && mode.opts.get("_attack").and_then(|v|v["$ref"].as_str())
        .and_then(|r|r.rsplit_once('#')).is_some_and(|(ap,_)|crate::enemy_owner_buff_hosts::has_target_host(p,ap)
            && p.at(ap).any(|a|a.class=="AnimatedActionToTargetAbility"&&a.opt_i64("_allowNoTarget")!=0)) {
        return Ok(None);
    }
    // A6 g9b: an AlwaysTrigger whose `_attack` is the admitted
    // AnimatedActionToOwnerAbility action-list slot. AttackWrapper.SearchTarget
    // ad3d50 takes AlwaysTrigger.Search a82240 (true) and get_target a823c0
    // (null): there is no spatial selector to compile.
    if tc=="AlwaysTrigger" && mode.opts.get("_attack").and_then(|v|v["$ref"].as_str())
        .and_then(|r|r.rsplit_once('#')).is_some_and(|(ap,ac)|ac=="AnimatedActionToOwnerAbility"
            && crate::enemy_owner_action_slot::eligible(ap).is_ok()) {
        return Ok(None);
    }
    if tc != "SelectorTrigger" {
        return Err(format!("mode trigger {tc}"));
    }
    let selector = p
        .at(tp)
        .find(|c| c.kind == "selector")
        .ok_or("mode selector missing")?;
    let selector = enriched(selector);
    // [STUB BlockedSelector] targets the units blocking the owner; it has
    // no side/motion/category fields (only `_maxTargetNum`).
    for key in ["_targetSide", "_targetMotion", "_targetCategory"].into_iter().filter(|_| !matches!(selector.class.as_str(), "SelfSelector" | "SelfSelectorInCertainCondition" | "EnemyHostSelector" | "TileSelector" | "TargetOffsetTileSelector" | "EmptyRangeSelector" | "GroupSelector" | "ParallelGroupSelector" | "BlockedSelector")) {
        if !selector.opts.contains_key(key) {
            return Err(format!("mode selector {} missing {key}", selector.path));
        }
    }
    let mut holder = selector.clone();
    holder.opts.insert(
        "_selector".into(),
        serde_json::json!({"$ref":format!("{}#{}",selector.path,selector.class)}),
    );
    crate::selector_runtime::compile_selector(p, &holder, bb).map(Some)
}

pub(crate) const NODE_KINDS: &[&str] = &[
    "RistarRecordDirection",
    "HasTileAlongDirection",
    "RistarMove",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PushPlan {
    Record { source: crate::nodes::Role },
    HasTile { keys: Vec<String> },
    Move { keys: Vec<String> },
}
pub(crate) fn compile_push(class: &str, a: &Value) -> Result<PushPlan, String> {
    let keys = || -> Result<Vec<String>, String> {
        a["_tileKeyList"]
            .as_array()
            .ok_or("Ristar tile keys")?
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or("Ristar tile key".into())
            })
            .collect()
    };
    match class {
        "RistarRecordDirection" => Ok(PushPlan::Record {
            source: crate::nodes::role(&a["_source"], "Ristar source")?,
        }),
        "HasTileAlongDirection" => {
            if a["_isGravity"] == true {
                return Err("gravity Ristar direction unsupported".into());
            }
            Ok(PushPlan::HasTile { keys: keys()? })
        }
        "RistarMove" => Ok(PushPlan::Move { keys: keys()? }),
        _ => Err("unknown Ristar node".into()),
    }
}
