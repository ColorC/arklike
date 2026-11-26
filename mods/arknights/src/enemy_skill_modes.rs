//! Enemy.OnAwake's parentMode assignment subchain ( L121-153).
//! Raw PPtrs/Transform ancestry are inputs. This does not run Attach/Detach,
//! infer isEnabled, select current-mode skills, or authorize an unhosted cast.
use crate::enemy_skill_objects::SkillObject;
use serde::Deserialize;
use std::{collections::{BTreeMap, BTreeSet}, sync::OnceLock};

/// A native UnitMode component identity, scoped to this prefab's bundle.
/// Two modes may share a path or even a GameObject; neither is their identity.
/// This is immutable asset input; runtime instances also need their owner UID.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ModeRef {
    #[serde(rename = "cid", alias = "path_id")]
    pub path_id: i64,
    pub game_object: i64,
    pub path: String,
    pub class: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParentMode {
        Unresolved,
    Root,
    Mode(ModeRef),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SkillInput {
    #[serde(rename = "cid", alias = "path_id")]
    pub path_id: i64,
    pub game_object: i64,
    pub ancestors: Vec<i64>,
    pub path: String,
    pub class: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Input {
    pub root_game_object: i64,
    pub modes: Vec<ModeRef>,
    pub skills: Vec<SkillInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Inputs {
    pub schema: String,
    pub enemies: BTreeMap<String, Input>,
}

pub(crate) fn inputs() -> &'static Inputs {
    static INPUT: OnceLock<Inputs> = OnceLock::new();
    INPUT.get_or_init(|| {
        let data: Inputs = serde_json::from_str(crate::rule_data_str!("enemy_skill_modes.json"))
            .expect("EnemySkill mode input schema");
        assert_eq!(data.schema, "ak_game.enemy-skill-mode-inputs.v1");
        data
    })
}

/// The native mode input of `prefab`; for a grafted key (C14) the base's
/// (or an empty one when the base has no EnemySkill), then each donor's
/// skills under the grafted paths hung directly off the base root: outside
/// every mode, so they resolve to Root.
pub(crate) fn input_of(prefab: &str) -> Option<&'static Input> {
    if let Some(i) = inputs().enemies.get(prefab) {
        return Some(i);
    }
    let (base, paths) = crate::prefab::graft_parts(prefab)?;
    crate::prefab::graft_cache("skill_modes", prefab, || {
        let mut i = inputs().enemies.get(base).cloned()
            .unwrap_or(Input { root_game_object: -1, modes: Vec::new(), skills: Vec::new() });
        for p in paths {
            let donor = inputs().enemies.get(p.split('/').next()?)?;
            for s in donor.skills.iter().filter(|s| crate::prefab::under(&s.path, p)) {
                i.skills.push(SkillInput { ancestors: vec![s.game_object, i.root_game_object], ..s.clone() });
            }
        }
        Some(i)
    })
}

pub(crate) fn resolve(prefab: &str, objects: &[SkillObject]) -> Result<Vec<ParentMode>, String> {
    if objects.is_empty() { return Ok(Vec::new()); }
    let input = input_of(prefab).ok_or("EnemySkill native mode input missing")?;
    resolve_input(input, objects)
}

pub(crate) fn resolve_input(input: &Input, objects: &[SkillObject]) -> Result<Vec<ParentMode>, String> {
    if input.root_game_object == 0 || input.skills.len() != objects.len() {
        return Err("EnemySkill native mode input incomplete".into());
    }
    let mut ids = BTreeSet::new();
    for (s, object) in input.skills.iter().zip(objects) {
        if s.path_id == 0 || s.game_object == 0 || !ids.insert(s.path_id)
            || s.path_id != object.path_id || s.path != object.path || s.class != object.class {
            return Err("EnemySkill native component identity mismatch".into());
        }
        if s.ancestors.first() != Some(&s.game_object)
            || s.ancestors.last() != Some(&input.root_game_object)
            || s.ancestors.iter().copied().collect::<BTreeSet<_>>().len() != s.ancestors.len()
            || s.ancestors.contains(&0) {
            return Err("EnemySkill native Transform ancestry incomplete".into());
        }
    }
    let mut modes = BTreeMap::new();
    for mode in &input.modes {
        if mode.path_id == 0 || mode.game_object == 0 || mode.path.is_empty() || mode.class.is_empty() {
            return Err("EnemySkill native UnitMode reference incomplete".into());
        }
        if let Some(prior) = modes.insert(mode.path_id, mode) {
            if prior != mode { return Err("EnemySkill contradictory UnitMode PPtr identity".into()); }
        }
    }
    //  L121-153: _modes is Unit+0x1a0, in authored array order.
    // For each mode, GetComponentsInChildren<EnemySkill>(includeInactive=true),
    // then SetParentMode L38 -> setter. Do not break on the
    // first ancestor: later mode references overwrite the same field.
    // Within a mode every matching skill gets the same reference, so that
    // subtree's iteration order cannot change this setter-only result.
    let mut parents = vec![ParentMode::Root; objects.len()];
    for mode in &input.modes {
        for (i, skill) in input.skills.iter().enumerate() {
            if skill.ancestors.contains(&mode.game_object) {
                parents[i] = ParentMode::Mode(mode.clone());
            }
        }
    }
    // Unassigned reference fields stay native null; get_isRoot tests
    // that reference via Unity equality, not object naming or path depth.
    Ok(parents)
}
