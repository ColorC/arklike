//! Unit prefab facts (C4): the parts of the rule-spec enemy / operator prefabs
//! that gamedata tables do not carry.
//!
//! * enemy normal attack ability (`UnitMode._attack` / `_combat`):
//!   `_damageType`, `_elementDamageType`, `_epDamageRatio`, `_projectileKey`;
//! * enemy talent abilities (game objects under `Talent/<name>` or
//!   `Talents/<name>`, matched to a talentBlackboard family by name, case
//!   folded): ability class, `_buffs` (attribute modifiers, override settings,
//!   `templateKey`, `maxValidStackCnt`), the projectile a buff blackboard
//!   names and the node types / damage type of `_projectileActions`;
//! * projectile prefabs: movement `_speed`, collider radius;
//! * operator normal attack projectile key;
//! * Spine `Attack` clip length and its `OnAttack` event time (render hints).
//!
//! `data/unit_prefabs.json` is made by `m1run --extract-unit-prefabs
//! <bindings dir> <out>` from `runtime/local/interpreter/bindings`
//! (`enemies.json`, `operators.json`, `projectiles.json`, `colliders.json`,
//! `spine-clips.json`; `scripts/arknights_extract_bindings.py`, rule-spec APK).
//! It is embedded at compile time, like `data/global_buffs.json`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;


fn is_zero_i(v: &i64) -> bool {
    *v == 0
}
fn is_zero_f(v: &f64) -> bool {
    *v == 0.0
}
fn is_one(v: &i64) -> bool {
    *v == 1
}
fn is_minus_one(v: &i64) -> bool {
    *v == -1
}
fn one() -> i64 {
    1
}
fn minus_one() -> i64 {
    -1
}
fn is_false(v: &bool) -> bool {
    !*v
}
fn is_zero_u(v: &usize) -> bool {
    *v == 0
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PrefabBuff {
    /// [STUB BuffData.statusResistable] Explicit YES/NO; None is AUTOMATIC
    /// (or an older sparse projection) and keeps the abnormal-type rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_resistable: Option<bool>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub durable: bool,
    pub key: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub template: String,
    /// BuffData priority fields; absent source remains None. Independent of overrideType.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_on_event_priority: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_event_priority: Option<Value>,
    /// `lifeTimeType` (2 = permanent).
    #[serde(default, skip_serializing_if = "is_zero_i")]
    pub life_type: i64,
    #[serde(default, skip_serializing_if = "is_zero_f")]
    pub life: f64,
    #[serde(default, skip_serializing_if = "is_zero_i")]
    pub override_type: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub override_key: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub disable_override: bool,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub max_stack: i64,
    #[serde(default = "minus_one", skip_serializing_if = "is_minus_one")]
    pub max_valid_stack: i64,
    /// (attributeType, formulaItem, value, loadFromBlackboard)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mods: Vec<(i64, i64, f64, bool)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abnormal_flags: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub silenceable: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disable_on_status: Vec<i32>,
    /// C5: `durationKey` (blackboard key of the lifetime), "" when none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub duration_key: String,
    /// C5: `refreshRemainingTimeWhenStackMax` / `clearAllStackCntWhenTimeUp`
    /// / `independentCharacterSource`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub refresh_when_max: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_all_when_time_up: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub independent_source: bool,
    /// C5: count of abnormalAntis / abnormalCombos entries (not executed).
    #[serde(default, skip_serializing_if = "is_zero_u")]
    pub abnormal_other: usize,
    /// Original lists; null here means an older projection lost the input.
    /// Explicit native null lists are normalized to (/f1 L50-53).
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub abnormal_antis: Value,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub abnormal_combos: Value,
    /// C5: `abnormalImmunes` (native AbnormalFlag values).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abnormal_immunes: Vec<String>,
    /// C5: count of `abnormalComboImmunes` entries (M1 forms no combos).
    #[serde(default, skip_serializing_if = "is_zero_u")]
    pub abnormal_combo_immunes: usize,
    /// T08a: the serialized `abnormalComboImmunes` entries themselves
    /// (`AbnormalCombo` names or indices). None: an older extractor kept
    /// only the count, so a non-zero count cannot be reconstructed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abnormal_combo_immune_values: Option<Vec<String>>,
    /// C8 (only added): the buff data's own `blackboard` (key, value,
    /// valueStr), e.g. bsthmr_range `range_id` "x-5".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bb: Vec<(String, f64, Option<String>)>,
    /// C8 (only added): periodic trigger of the buff data when
    /// `triggerLifeType` != 0: (triggerLifeType, triggerCnt,
    /// triggerInterval, waitFirstTriggerInterval, firstTriggerInterval).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<(i64, i64, f64, bool, f64)>,
    /// C10 (only added): `stripBlackboardParamsWithBuffKey` -- Buff.Reset
    /// takes from the creator's blackboard only `<buffKey>.<k>` entries, as
        #[serde(default, skip_serializing_if = "is_false")]
    pub strip_bb: bool,
    /// C10 (only added): `loadFromDB` -- the buff's data comes from the buff
    /// database at runtime, not from these inline fields.
    #[serde(default, skip_serializing_if = "is_false")]
    pub load_from_db: bool,
    /// BuffData.priority (+0xa0) when not auto (`isAutoPriority` = priority
    /// < 0); None = auto. Buff._CalculatePriority (rule-spec body
    /// rule offset): a fixed priority is used as is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i64>,
    /// BuffData.priorityBBKeys (+0xa8): an auto priority with keys is
    /// RoundToInt(1000 x sum |Buff.blackboard.GetFpOrDefault(k, 0)|).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub priority_bb_keys: Vec<String>,
}

/// C5: one logic component of an enemy prefab, as `component.rs` reads it.
/// `opts` keeps the non-default scalar and small-object fields (refs such as
/// `_checker`, `_targetOptions`), `buffs` the buff lists by field name, and
/// `nodes` the node kinds of `SerializedState` action lists in its fields.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Comp {
    #[serde(default, rename = "cid", alias = "source_path_id", skip_serializing_if = "Option::is_none")]
    pub source_path_id:Option<i64>,
    pub path: String,
    pub kind: String,
    pub class: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub opts: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub buffs: BTreeMap<String, Vec<PrefabBuff>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// C16: AnimatedActionToTargetAbility only -- `_metadata.namedAsAlias`
    /// (the name TriggerAbility finds it by) and the `_actions` node list
    /// (SerializedState, parsed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<Value>,
}

impl Comp {
    pub fn opt_i64(&self, k: &str) -> i64 {
        self.opts.get(k).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).unwrap_or(0)
    }
    pub fn opt_f64(&self, k: &str) -> f64 {
        self.opts.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
    }
    pub fn opt_str(&self, k: &str) -> &str {
        self.opts.get(k).and_then(|v| v.as_str()).unwrap_or("")
    }
}

/// C5: a buff template as embedded: node kinds per event always; the body
/// only when every node kind is in `component::EXECUTABLE_NODES`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TemplateInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_event_priority: Option<Value>,
    pub kinds: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TalentAbility {
    pub class: String,
    pub buffs: Vec<PrefabBuff>,
    /// Projectile a buff blackboard names (`projectile` valueStr).
    pub projectile: Option<String>,
    /// `_projectileActions` node type short names, in order.
    pub actions: Vec<String>,
    /// First AdvancedApplyDamage / ApplyDamage `_damageType` of the actions.
    pub action_damage_type: Option<String>,
    pub action_atk_scale_var: Option<String>,
    /// `_animKey` (skills).
    pub anim_key: String,
    /// C7: fields of that first ApplyDamage node that differ from the plain
    /// form (`_sourceType` SOURCE, `_targetType` TARGET, `_applyWay` NONE,
    /// every bool false, `_ignoreMissFlag` / `_ignoreCancelReasonMask` NONE,
    /// `_modifierKey` ""), as `name=value`; and its `_defaultAtkScale`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_flags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_default_scale: Option<f64>,
}

/// C7: a projectile's `HitBehaviour` (who it hits) and component classes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HitPrefab {
    /// `_targetOptions.targetSide` / `targetMotion` / `targetCategory`.
    pub side: i64,
    pub motion: i64,
    pub category: i64,
    /// `_onlyCheckHitWhenReachTarget`.
    pub on_reach: bool,
    /// C10 (only added): `_targetOptions.enableAdvancedOptions` -- the
    /// target-free checks run (non-zero ignore flags land in `other`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub advanced: bool,
    /// Other non-default HitBehaviour / `_targetOptions` fields (`name=value`;
    /// `enableAdvancedOptions`, `_goThroughWall`, `_ignoreCamouflage` are
    /// not listed: no advanced filter / wall / camouflage in M1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other: Vec<String>,
    /// Component classes of the projectile prefab.
    pub classes: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AttackPrefab {
    pub class: String,
    pub damage_type: i64,
    pub element: i64,
    pub ep_ratio: f64,
    pub projectile: Option<String>,
}

/// C10 (only added): one UnitMode's normal attack object (`_attack`, else
/// `_combat`) with the raw fields the mode switch compares.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModeAttackPrefab {
    pub path: String,
    pub class: String,
    pub damage_type: i64,
    pub element: i64,
    pub ep_ratio: f64,
    pub projectile: Option<String>,
    /// `_atkScale` (absent -> 1).
    pub atk_scale: f64,
    /// `_activeBuffs` non-empty.
    #[serde(default, skip_serializing_if = "is_false")]
    pub active_buffs: bool,
}

/// T11a (`A-6704`): one UnitMode `_attack` / `_combat` ability's atk-scale
/// source. `AbstractBasicAttack.DoSetData ` L96-107 resolves
/// `get_atkScale` (+0x1f0) as `BattleUtil.MergeScale (_atkScale,
/// blackboard.GetFloatOrDefault(_atkScaleKey, 1.0))`; the ability's blackboard
/// is the mode's attack blackboard (`<family>.attack@<key>`,
/// Talent.GenerateAttackBlackboard) and `_metadata.blackboardPrefix`
/// namespaces the key (the same read `component::mode_attack_bb` does).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModeAtkScale {
    /// `_atkScale` (absent -> 1).
    pub atk_scale: f64,
    /// `_atkScaleKey` (absent -> "atk_scale").
    pub key: String,
    /// `_metadata.blackboardPrefix` (absent -> "").
    pub prefix: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EnemyPrefab {
    /// Actual serialized animator kind and FaceSwitcher presence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facing_animator: Option<(String, bool)>,
    pub attack: Option<AttackPrefab>,
    /// T11a: each `_modes` entry's `_attack` / `_combat` atk-scale source, in
    /// `_modes` order (empty vec entry = the mode has no such slot).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mode_attack_scale: Vec<Option<ModeAtkScale>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mode_combat_scale: Vec<Option<ModeAtkScale>>,
    /// C10 (only added): units with more than one `_modes` entry -- each
    /// mode's normal attack (None: the mode has none), in `_modes` order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mode_attacks: Vec<Option<ModeAttackPrefab>>,
    /// Talent game-object name (lower case) -> abilities on it.
    pub talents: BTreeMap<String, Vec<TalentAbility>>,
    /// Skill game-object name (lower case, = skills.prefabKey) -> abilities.
    pub skills: BTreeMap<String, Vec<TalentAbility>>,
    /// Skill game-object name -> trigger / selector component classes.
    pub skill_triggers: BTreeMap<String, Vec<String>>,
    /// C5: every logic component (presentation classes dropped), in prefab
    /// order.
    #[serde(default)]
    pub comps: Vec<Comp>,
    /// C5: buff templates the prefab references (`template_refs`).
    #[serde(default)]
    pub template_refs: Vec<String>,
    /// C10 (only added): CircleRange objects by path -- the same object's
    /// CircleCollider2D radius (`colliders.json`) and the CircleRange flags.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub circle_ranges: BTreeMap<String, CircleRangePrefab>,
    /// C10 (only added): PhysicsRange objects by path. `radius` is set only
    /// when the object's collider (`colliders.json`) is a CircleCollider2D
    /// with offset (0, 0); a BoxCollider2D / offset / no collider leaves it
    /// None. `scaleble` is unused (PhysicsRange has no such field).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub physics_ranges: BTreeMap<String, CircleRangePrefab>,
}

/// C10: a CircleRange component. CircleRange.get_radius (rule-spec
/// ) is the object's CircleCollider2D radius; InitCollidersIfNot
/// keeps the collider's original radius and, when the range
/// options radius is >= 0, sets it to that radius (`_scaleble`: original x
/// it), else restores the original.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CircleRangePrefab {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub scaleble: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub extendable: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bb_range_id: bool,
}

/// C6: serialized fields of the root `Battle.MoveController`
/// (rule-spec field layout: `_steeringFactor` +0x18, `_maxSteeringForce` +0x1c,
/// `_halfBodyWidth` +0x20; float32). A field equal to its default 0 is not
/// kept by the extractor, so absent reads as 0.
pub use crate::steering::MoveControllerFields;

impl EnemyPrefab {
    /// The root MoveController (an object path without `/`), if any.
    /// `key` is this prefab's key in data/enemy_foot_offsets.json; a root
    /// MoveController whose foot offset is not there is an error (no 0
    /// default: the foot moves the avoidance probe, S23).
    pub fn move_controller(&self, key: &str) -> Option<Result<MoveControllerFields, String>> {
        // A7: SeparateMoveController  derives from
        // MoveController and carries the same steering fields; the compact
        // table drops them, data/separate_move_controllers.json keeps them.
        let c = self.comps.iter().find(|c| matches!(c.class.as_str(), "MoveController" | "SeparateMoveController") && !c.path.contains('/'))?;
        let separate = c.class == "SeparateMoveController";
        let f = |k: &str| -> Result<f32, String> {
            if !separate { return Ok(c.opt_f64(k) as f32); }
            separate_move_fields(key).and_then(|m| m.get(k)).and_then(Value::as_f64).map(|v| v as f32)
                .ok_or_else(|| format!("SeparateMoveController {key} {k} not extracted"))
        };
        Some((|| Ok(MoveControllerFields {
            steering_factor: f("_steeringFactor")?,
            max_steering_force: f("_maxSteeringForce")?,
            half_body_width: f("_halfBodyWidth")?,
            foot_offset: enemy_foot_offset(key)?,
        }))())
    }

    /// A7: the root `SeparateMoveController` fields (+0x60 factor, +0x64
    /// radius, +0x68 min sum delta, +0x6c tick period).
    pub fn separation(&self, key: &str) -> Option<crate::steering::Separation> {
        self.comps.iter().find(|c| c.class == "SeparateMoveController" && !c.path.contains('/'))?;
        let m = separate_move_fields(key)?;
        let f = |k: &str| m.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        Some(crate::steering::Separation {
            factor: f("_separationForceFactor") as f32,
            radius: f("_separationRadius") as f32,
            min_sum: f("_minSeparationSumDelta") as f32,
            ticker: crate::steering::Ticker::new(f("_separationTickPeriod") as i32),
            last: crate::steering::V2::ZERO,
        })
    }

    /// Components on exactly this game object.
    pub fn at<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a Comp> + 'a {
        self.comps.iter().filter(move |c| c.path == path)
    }
}

/// S23: `MoveController.m_footOffset` per enemy prefab. `OnStart` (rule-spec
///  L79-80) stores `Enemy.footMapPosition` (: footMountPoint
/// mapPosition) minus `mapPosition` once; the mount point is the animator foot
/// transform (`SingleSpineAnimator.get_footTransform` `_skeleton`,
/// `EmptyAnimator` itself, `MultiSpineAnimator` face 0,
/// `MeshAnimator` graphic foot / renderer). The data file holds the
/// map-plane (x, y) of that transform below the prefab root, generated from the
/// device bundles (its `source` / `rule` name the generator); prefabs it could
/// not resolve are listed under `unresolved` with the reason.
pub fn enemy_foot_offset(key: &str) -> Result<crate::steering::V2, String> {
    let key = base_key(key);
    static T: OnceLock<Value> = OnceLock::new();
    let t = T.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_foot_offsets.json"))
            .expect("data/enemy_foot_offsets.json")
    });
    match t["offsets"].get(key).and_then(Value::as_array).map(|a| a.as_slice()) {
        Some([x, y]) => Ok(crate::steering::V2 {
            x: x.as_f64().expect("foot offset x") as f32,
            y: y.as_f64().expect("foot offset y") as f32,
        }),
        _ => Err(format!(
            "{key}: MoveController.m_footOffset not in data/enemy_foot_offsets.json ({})",
            t["unresolved"].get(key).and_then(Value::as_str).unwrap_or("no entry")
        )),
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod foot_offset_tests {
    use super::*;

    #[test]
    fn every_root_move_controller_reads_a_foot_offset_or_refuses_by_name() {
        let mut refused: Vec<String> = get().enemies.iter()
            .filter_map(|(key, p)| p.move_controller(key)?.err())
            .collect();
        refused.sort();
        // enemy_1122_sphond_2: its prefab root carries Graphic's rotation /
        // scale, so the foot depends on whether spawning keeps them.
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(refused[0].starts_with("enemy_1122_sphond_2: ") && refused[0].contains("rotation/scale"), "{refused:?}");
        let f = get().enemy("enemy_1007_slime_2").unwrap().move_controller("enemy_1007_slime_2").unwrap().unwrap();
        assert_eq!((f.foot_offset.x, f.foot_offset.y), (0.01, -0.2));
        assert!(enemy_foot_offset("enemy_no_such_prefab").unwrap_err().contains("no entry"));
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct AttackAnim {
    pub duration: f64,
    /// First OnAttack event time in the clip (s).
    pub on_attack: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProjectilePrefab {
    pub speed: Option<f64>,
    pub radius: Option<f64>,
    /// C7 (only added): HitBehaviour options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit: Option<HitPrefab>,
    /// C26 (only added): LassoProjectile fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lasso: Option<LassoPrefab>,
}

/// C26: a LassoProjectile's serialized link fields (LinkProjectile.DoLink /
/// LassoProjectile._DoLink d__1 ).
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct LassoPrefab {
    /// `_keepAlreadyHitTime`.
    pub keep_hit_time: f64,
    /// `_linkDuration` (EnsureLifeTime).
    pub link_duration: f64,
    /// `_keepHitTarget`: DealHitTarget(target, 1) while linked.
    pub keep_hit_target: bool,
    /// `_actionController._detachAllBuffsWhenStopped`.
    pub detach_when_stopped: bool,
    /// Non-default `_actionController` / hit-count fields other than those.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Prefabs {
    pub schema: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    pub enemies: BTreeMap<String, EnemyPrefab>,
    pub op_projectile: BTreeMap<String, String>,
    /// C10 (only added): operators whose Default-mode normal-attack selector
    /// (first selector under `Modes/Default/Body/Attack/`) has
    /// `_ignoreTargetFree`: -1 = every target-free case ignored, else
    /// `_onlyIgnoreSomeOfTargetFreeCase` with that `_abnormalFlag` (the
    /// IsStillTargetFreeWithImmuneFlag immune flag, native value).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub op_ignore_target_free: BTreeMap<String, i64>,
    pub projectiles: BTreeMap<String, ProjectilePrefab>,
    pub attack_anims: BTreeMap<String, AttackAnim>,
    /// C5: closure of the templates enemy prefabs reference.
    #[serde(default)]
    pub templates: BTreeMap<String, TemplateInfo>,
    /// C11 (only added): the buff database (`buff_table.json`) rows as
    /// `PrefabBuff`, for `loadFromDB` buffs (BuffDBUtil.TryGetBuff(BuffData)
    /// rule-spec: `loadFromDB` -> TryGetBuff(buffKey, out config,
    /// data.blackboard); see `db_buff_of`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub db_buffs: BTreeMap<String, PrefabBuff>,
    /// C11 (only added): buff database rows `db_buff_of` cannot express
    /// (key -> reason); a `loadFromDB` buff of such a key refuses.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub db_buff_refusals: BTreeMap<String, String>,
    /// C11 (only added): enemies whose normal-attack objects (the UnitMode
    /// `_attack` / `_combat` of every mode, and their children) carry a
    /// selector with `_ignoreTargetFree`: -1 = every target-free case
    /// ignored, else `_onlyIgnoreSomeOfTargetFreeCase` with that
    /// `_abnormalFlag` (native value), as `op_ignore_target_free`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub enemy_ignore_target_free: BTreeMap<String, i64>,
}

/// dump.cs): `buff_table.json` spells the flags by name, prefabs by value.
const ABNORMAL_FLAG_NAMES: [&str; 47] = [
    "STUNNED", "SP_RECOVER_STOPPED", "TARGET_FREE", "BLOCK_FREE", "HIDDEN", "INVINCIBLE", "UNDEADABLE", "HEAL_FREE", "UNBALANCE_IMMUNE", "INVISIBLE",
    "UNUSED_PLACEHOLDER_1", "DISARMED", "SILENCED", "UNMOVABLE", "UNUSED_PLACEHOLDER_2", "ALLY_TARGET_FREE", "FROZEN", "CAMOUFLAGE", "FORCE_DISARMED",
    "STUNNED_NO_AMPLIFY_DAMAGE", "DISABLE_COMBAT", "ELEMENT_FREE_ALL", "UNMOVABLE_PRIVATE", "COLD", "SKILL_NOT_ACTIVATABLE", "LEVITATE", "DURANCE",
    "NOT_WITHDRAWABLE", "OUT_OF_GROUND", "SP_MODIFY_STOPPED", "ANTI_STATUS_RESISTABLE", "DISARMED_COMBAT", "TOWER_TARGET_FREE", "FEARED",
    "SKILL_ACTIVABLE_IN_ABNORMAL", "MOTION_TARGET_FREE", "FORCE_LEVITATE", "BUFF_ADD_CAN_BE_CANCELED_IF_DEFENSE", "DEFENSE_BUFF_ADD_IF_CANCELABLE_BUFF",
    "PALSY", "PALSYING", "ATTRACTED", "FEARED_PRIVATE", "DOZE", "TELEPORTED", "GROUND_BOUND", "E_NUM",
];

/// Shared named-enum decoder for database and inline template BuffData.
/// Host support is checked separately by bind_buff / template compilation.
pub(crate) fn abnormal_flag_value(name: &str) -> Option<i64> {
    ABNORMAL_FLAG_NAMES.iter().position(|n| *n == name).map(|i| i as i64)
}

/// C11: one `buff_table.json` row (a full BuffData) as the prefab
/// extractor's `PrefabBuff`. The table spells bools as true / false,
/// abnormal flags by name, and the byte enums (`lifeTimeType`,
/// `triggerLifeType`, `overrideType`) with garbage above the low byte
/// (257, 258, 65794, -2147483647, -2147483646, -858993406 = ):
/// every row's low byte is a valid enum value). Attribute types and
/// formula items are already native numbers.
pub fn db_buff_of(b: &Value) -> Result<PrefabBuff, String> {
    let key = b["buffKey"].as_str().unwrap_or("").to_string();
    let byte = |f: &str, max: i64| -> Result<i64, String> {
        let v = b[f].as_i64().unwrap_or(0) & 0xFF;
        if v > max {
            return Err(format!("{f} low byte {v}"));
        }
        Ok(v)
    };
    let a = &b["attributes"];
    let flags = |f: &str| -> Result<Vec<String>, String> {
        a[f].as_array()
            .into_iter()
            .flatten()
            .map(|x| {
                let n = x.as_str().unwrap_or("");
                abnormal_flag_value(n).map(|i| i.to_string()).ok_or_else(|| format!("{f} {n}"))
            })
            .collect()
    };
    let n = |f: &str| a[f].as_array().map(|x| x.len()).unwrap_or(0);
    // BuffData.attributes (+0x10) owns AttributeModifierData's list (+0x30).
    //  L76-79 passes it to _CalcAbnormalCombo L50-53/98-101.
    // The count and values must come from the same native list. A top-level
    // lookalike is not a producer; malformed list input must not become empty.
    let combo_immune_values = {
        match a.get("abnormalComboImmunes") {
            None => return Err(format!("buff {key}: attributes.abnormalComboImmunes input missing")),
            Some(Value::Null) => None, // native null IList produces zero
            Some(Value::Array(v)) => Some(v.iter().map(|x| x.to_string()).collect()),
            Some(_) => return Err(format!("buff {key}: attributes.abnormalComboImmunes must be a list or null")),
        }
    };
    let trig = byte("triggerLifeType", 3)?;
    Ok(PrefabBuff {
        status_resistable: explicit_status_resistable(b),
        durable: explicit_bool(b.get("isDurableBuff")).unwrap_or(false),
        key,
        template: b["templateKey"].as_str().unwrap_or("").into(),
        override_on_event_priority: explicit_bool(b.get("overrideOnEventPriority")),
        on_event_priority: b.get("onEventPriority").cloned(),
        life_type: byte("lifeTimeType", 3)?,
        life: b["lifeTime"].as_f64().unwrap_or(0.0),
        override_type: byte("overrideType", 4)?,
        override_key: b["overrideKey"].as_str().unwrap_or("").into(),
        disable_override: b["disableOverride"] == true,
        max_stack: b["maxStackCnt"].as_i64().unwrap_or(1),
        max_valid_stack: b["maxValidStackCnt"].as_i64().unwrap_or(-1),
        mods: a["attributeModifiers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| (m["attributeType"].as_i64().unwrap_or(-1), m["formulaItem"].as_i64().unwrap_or(0), m["value"].as_f64().unwrap_or(0.0), m["loadFromBlackboard"] == true))
            .collect(),
        abnormal_flags: flags("abnormalFlags")?,
        silenceable: b["isSilenceable"] == true,
        disable_on_status: buff_disable_status(b),
        duration_key: b["durationKey"].as_str().unwrap_or("").into(),
        refresh_when_max: b["refreshRemainingTimeWhenStackMax"] == true,
        clear_all_when_time_up: b["clearAllStackCntWhenTimeUp"] == true,
        independent_source: b["independentCharacterSource"] == true,
        abnormal_other: n("abnormalAntis") + n("abnormalCombos"),
        abnormal_antis: original_abnormal_list(a, "abnormalAntis"),
        abnormal_combos: original_abnormal_list(a, "abnormalCombos"),
        abnormal_immunes: flags("abnormalImmunes")?,
        abnormal_combo_immunes: n("abnormalComboImmunes"),
        abnormal_combo_immune_values: combo_immune_values,
        bb: b["blackboard"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| Some((e["key"].as_str()?.to_string(), e["value"].as_f64().unwrap_or(0.0), e["valueStr"].as_str().filter(|s| !s.is_empty()).map(str::to_string))))
            .collect(),
        trigger: (trig != 0).then(|| (trig, b["triggerCnt"].as_i64().unwrap_or(0), b["triggerInterval"].as_f64().unwrap_or(0.0), b["waitFirstTriggerInterval"] == true, b["firstTriggerInterval"].as_f64().unwrap_or(-1.0))),
        strip_bb: b["stripBlackboardParamsWithBuffKey"] == true,
        // a database row is the data itself
        load_from_db: false,
        priority: native_fixed_priority(b),
        priority_bb_keys: native_priority_keys(b),
    })
}

pub fn get() -> &'static Prefabs {
    static P: OnceLock<Prefabs> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str(crate::rule_data_str!("unit_prefabs.json")).expect("data/unit_prefabs.json"))
}

#[cfg(all(test, feature = "repo-tests"))]
mod const_box_range_tests {
    use super::*;

    #[test]
    fn extraction_preserves_const_box_range_operands() {
        let c = comp_of(&json!({"class":"ConstBoxRange", "kind":"other", "go_path":"range",
            "fields":{"_rangeId":"0-1", "_extendable":0, "_useBlackboardRangeId":0}}));
        assert_eq!(c.opts, serde_json::from_value(json!({"_rangeId":"0-1",
            "_extendable":0,"_useBlackboardRangeId":0})).unwrap());
        let ranges = get().enemies.values().flat_map(|e| &e.comps)
            .filter(|c| c.class == "ConstBoxRange").collect::<Vec<_>>();
        assert_eq!(ranges.len(), 93);
        for c in ranges {
            for key in ["_rangeId", "_extendable", "_useBlackboardRangeId"] {
                assert!(c.opts.contains_key(key), "{} missing {key}", c.path);
            }
        }
    }
}

impl Prefabs {
    /// An extracted enemy prefab, or a grafted one (`<base>+<object path>+...`,
    /// see [`graft_parts`]).
    pub fn enemy(&self, id: &str) -> Option<&EnemyPrefab> {
        match self.enemies.get(id) {
            Some(p) => Some(p),
            None if id.contains('+') => graft_cache("prefab", id, || graft(self, id)),
            None => None,
        }
    }
}

/// Fan enemies that combine abilities of several native enemies (C14).
///
/// An enemy row's `prefabKey` may read `<base prefab>+<object path>+...`:
/// the base prefab with the named ability objects of other extracted enemy
/// prefabs added, each object path as the extraction writes it (the donor
/// prefab key first, e.g. `enemy_1539_reid/Modes/Default/Skills/Rush`).
/// The object keeps its own path, so every table keyed by (prefab, path)
/// reads the donor's row for it ([`owner_key`]); a table keyed by the
/// prefab alone reads the base's ([`base_key`]) or, for object lists, the
/// base's objects followed by the donors' objects under the grafted paths.
/// A grafted object hangs off the root, outside every mode of the base, so
/// it runs in all of them. Its numbers come from the fan row (skills
/// blackboard, talentBlackboard), as for the donor. An unknown base,
/// donor or object makes the whole key unknown.
pub fn graft_parts(key: &str) -> Option<(&str, Vec<&str>)> {
    let mut parts = key.split('+');
    let base = parts.next()?;
    let paths: Vec<&str> = parts.collect();
    (!paths.is_empty()).then_some((base, paths))
}

/// The base prefab of a grafted key (the key itself otherwise).
pub fn base_key(key: &str) -> &str {
    key.split('+').next().unwrap_or(key)
}

/// The prefab whose tables describe the object at `path`: the donor of a
/// grafted object, else the base.
pub fn owner_key<'a>(key: &'a str, path: &str) -> &'a str {
    match graft_parts(key) {
        Some((base, paths)) => paths.into_iter().find(|g| under(path, g)).map_or(base, |g| g.split('/').next().unwrap_or(base)),
        None => key,
    }
}

/// `path` is the object `root` or below it.
pub fn under(path: &str, root: &str) -> bool {
    path.strip_prefix(root).is_some_and(|r| r.is_empty() || r.starts_with('/'))
}

/// Grafted rows of any prefab-keyed table, built once per (table, key) and
/// kept for the process (keys come from level data, a handful per run).
pub fn graft_cache<T: Send + Sync + 'static>(table: &str, key: &str, build: impl FnOnce() -> Option<T>) -> Option<&'static T> {
    type Cache = std::sync::Mutex<BTreeMap<(String, String), Option<&'static (dyn std::any::Any + Send + Sync)>>>;
    static C: OnceLock<Cache> = OnceLock::new();
    let c = C.get_or_init(Default::default);
    let k = (table.to_string(), key.to_string());
    if let Some(hit) = c.lock().expect("graft cache").get(&k) {
        return hit.and_then(|a| a.downcast_ref::<T>());
    }
    let built = build().map(|v| &*Box::leak(Box::new(v)) as &'static (dyn std::any::Any + Send + Sync));
    let mut g = c.lock().expect("graft cache");
    let hit = *g.entry(k).or_insert(built);
    hit.and_then(|a| a.downcast_ref::<T>())
}

fn graft(all: &Prefabs, id: &str) -> Option<EnemyPrefab> {
    let (base, paths) = graft_parts(id)?;
    let mut out = all.enemies.get(base)?.clone();
    for path in paths {
        let donor = all.enemies.get(path.split('/').next()?)?;
        let name = path.rsplit('/').next()?.to_ascii_lowercase();
        let comps: Vec<Comp> = donor.comps.iter().filter(|c| under(&c.path, path)).cloned().collect();
        if comps.is_empty() {
            return None;
        }
        out.comps.extend(comps);
        let segs: Vec<&str> = path.split('/').collect();
        if segs.iter().any(|s| matches!(*s, "Skill" | "Skills")) {
            out.skills.insert(name.clone(), donor.skills.get(&name)?.clone());
            if let Some(t) = donor.skill_triggers.get(&name) {
                out.skill_triggers.insert(name.clone(), t.clone());
            }
        } else if segs.iter().any(|s| matches!(*s, "Talent" | "Talents")) {
            out.talents.insert(name.clone(), donor.talents.get(&name)?.clone());
        }
        for (k, v) in donor.circle_ranges.iter().filter(|(k, _)| under(k, path)) {
            out.circle_ranges.insert(k.clone(), v.clone());
        }
        for (k, v) in donor.physics_ranges.iter().filter(|(k, _)| under(k, path)) {
            out.physics_ranges.insert(k.clone(), v.clone());
        }
        for t in &donor.template_refs {
            if !out.template_refs.contains(t) {
                out.template_refs.push(t.clone());
            }
        }
    }
    Some(out)
}

impl EnemyPrefab {
    pub fn talent(&self, family: &str) -> Option<&[TalentAbility]> {
        self.talents.get(&family.to_ascii_lowercase()).map(|v| v.as_slice())
    }

    pub fn skill(&self, prefab_key: &str) -> Option<&[TalentAbility]> {
        self.skills.get(&prefab_key.to_ascii_lowercase()).map(|v| v.as_slice())
    }
}

// ------------------------------------------------------------- extractor ---

fn short_type(t: &str) -> String {
    // "Battle.Action.Nodes+AdvancedApplyDamage, rule engine"
    let t = t.split(',').next().unwrap_or(t);
    t.rsplit(['+', '.']).next().unwrap_or(t).to_string()
}

fn explicit_bool(v: Option<&Value>) -> Option<bool> {
    match v { Some(Value::Bool(b)) => Some(*b), Some(Value::Number(n)) if n.as_i64() == Some(0) => Some(false), Some(Value::Number(n)) if n.as_i64() == Some(1) => Some(true), _ => None }
}

/// All template priorities, including templates outside the executable body closure.
pub fn template_event_priority(key: &str) -> Option<&'static Value> {
    static P: OnceLock<BTreeMap<String, Value>> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str(crate::rule_data_str!("buff_event_priorities.json")).expect("buff event priorities")).get(key)
}

/// _CalcAbnormalMask/Combo/f1 L50-53: explicit null and empty
/// lists both produce zero. Missing input remains distinguishable as Null;
/// malformed non-list values survive until the binder rejects them.
pub(crate) fn original_abnormal_list(attributes: &Value, key: &str) -> Value {
    match attributes.get(key) {
        Some(Value::Null) => Value::Array(Vec::new()),
        Some(v) => v.clone(),
        None => Value::Null,
    }
}

pub(crate) fn buff_of(b: &Value) -> PrefabBuff {
    let a = &b["attributes"];
    PrefabBuff {
        status_resistable: explicit_status_resistable(b),
        durable: explicit_bool(b.get("isDurableBuff")).unwrap_or(false),
        key: b["buffKey"].as_str().unwrap_or("").into(),
        template: b["templateKey"].as_str().unwrap_or("").into(),
        override_on_event_priority: explicit_bool(b.get("overrideOnEventPriority")),
        on_event_priority: b.get("onEventPriority").cloned(),
        life_type: b["lifeTimeType"].as_i64().unwrap_or(0),
        life: b["lifeTime"].as_f64().unwrap_or(0.0),
        override_type: b["overrideType"].as_i64().unwrap_or(0),
        override_key: b["overrideKey"].as_str().unwrap_or("").into(),
        disable_override: b["disableOverride"].as_i64() == Some(1),
        max_stack: b["maxStackCnt"].as_i64().unwrap_or(1),
        max_valid_stack: b["maxValidStackCnt"].as_i64().unwrap_or(-1),
        mods: a["attributeModifiers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| (m["attributeType"].as_i64().unwrap_or(-1), m["formulaItem"].as_i64().unwrap_or(0), m["value"].as_f64().unwrap_or(0.0), m["loadFromBlackboard"].as_i64() == Some(1)))
            .collect(),
        abnormal_flags: a["abnormalFlags"].as_array().into_iter().flatten().map(|x| x.to_string()).collect(),
        silenceable: b["isSilenceable"].as_i64() == Some(1),
        disable_on_status: buff_disable_status(b),
        duration_key: b["durationKey"].as_str().unwrap_or("").into(),
        refresh_when_max: b["refreshRemainingTimeWhenStackMax"].as_i64() == Some(1),
        clear_all_when_time_up: b["clearAllStackCntWhenTimeUp"].as_i64() == Some(1),
        independent_source: b["independentCharacterSource"].as_i64() == Some(1),
        abnormal_other: ["abnormalAntis", "abnormalCombos"].iter().map(|k| a[*k].as_array().map(|x| x.len()).unwrap_or(0)).sum(),
        abnormal_antis: original_abnormal_list(a, "abnormalAntis"),
        abnormal_combos: original_abnormal_list(a, "abnormalCombos"),
        abnormal_immunes: a["abnormalImmunes"].as_array().into_iter().flatten().map(|x| x.to_string()).collect(),
        abnormal_combo_immunes: a["abnormalComboImmunes"].as_array().map(|x| x.len()).unwrap_or(0),
        abnormal_combo_immune_values: a["abnormalComboImmunes"].as_array().map(|v| v.iter().map(|x| x.to_string()).collect()),
        bb: b["blackboard"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| Some((e["key"].as_str()?.to_string(), e["value"].as_f64().unwrap_or(0.0), e["valueStr"].as_str().filter(|s| !s.is_empty()).map(str::to_string))))
            .collect(),
        trigger: match b["triggerLifeType"].as_i64().unwrap_or(0) {
            0 => None,
            t => Some((
                t,
                b["triggerCnt"].as_i64().unwrap_or(0),
                b["triggerInterval"].as_f64().unwrap_or(0.0),
                b["waitFirstTriggerInterval"].as_i64() == Some(1),
                b["firstTriggerInterval"].as_f64().unwrap_or(-1.0),
            )),
        },
        strip_bb: b["stripBlackboardParamsWithBuffKey"].as_i64() == Some(1),
        load_from_db: b["loadFromDB"].as_i64() == Some(1),
        priority: native_fixed_priority(b),
        priority_bb_keys: native_priority_keys(b),
    }
}

/// BuffData.priority when fixed (>= 0; `BuffData.get_isAutoPriority` is
/// priority < 0). Missing input stays auto, as the former projection.
pub(crate) fn native_fixed_priority(b: &Value) -> Option<i64> {
    b["priority"].as_i64().filter(|p| *p >= 0)
}

/// BuffData.priorityBBKeys entries (null / missing = none).
pub(crate) fn native_priority_keys(b: &Value) -> Vec<String> {
    b["priorityBBKeys"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_string)).collect()
}

/// Node kinds (`Battle.Action.Nodes+<Kind>`, nested types skipped)
/// anywhere inside `v`, in first-seen order.
pub fn node_kinds(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            if let Some(t) = m.get("$type").and_then(|t| t.as_str()) {
                let head = t.split(',').next().unwrap_or(t);
                if let Some(rest) = head.split("Action.Nodes+").nth(1) {
                    if !rest.contains('+') && !out.iter().any(|x| x == rest) {
                        out.push(rest.to_string());
                    }
                }
            }
            for x in m.values() {
                node_kinds(x, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| node_kinds(x, out)),
        _ => {}
    }
}

pub(crate) fn template_refs(v: &Value, templates: &Value, out: &mut std::collections::BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if k == "templateKey" || k == "_templateKey" {
                    if let Some(s) = x.as_str() {
                        if templates.get(s).is_some() {
                            out.insert(s.to_string());
                        }
                    }
                }
                template_refs(x, templates, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| template_refs(x, templates, out)),
        _ => {}
    }
}

/// C5 component record of one binding component.
pub(crate) fn comp_of(c: &Value) -> Comp {
    let mut out = Comp {
        source_path_id:c["cid"].as_i64().or_else(|| c["path_id"].as_i64()),
        path: c["go_path"].as_str().unwrap_or("").into(),
        kind: c["kind"].as_str().unwrap_or("").into(),
        class: c["class"].as_str().unwrap_or("").into(),
        ..Default::default()
    };
    let action_ability = out.class == "AnimatedActionToTargetAbility";
    for (k, v) in c["fields"].as_object().into_iter().flatten() {
        if k == "_metadata" {
            out.alias = v["namedAsAlias"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        }
        if k == "m_Enabled" || k == "_metadata" {
            continue;
        }
        if let Some(s) = v.get("SerializedState").and_then(|s| s.as_str()) {
            if let Ok(nodes) = serde_json::from_str::<Value>(s) {
                node_kinds(&nodes, &mut out.nodes);
                if action_ability && k == "_actions" {
                    out.actions = Some(nodes);
                }
            }
            continue;
        }
        if let Some(a) = v.as_array() {
            if a.iter().any(|b| b.get("buffKey").is_some()) {
                out.buffs.insert(k.clone(), a.iter().filter(|b| b.get("buffKey").is_some()).map(buff_of).collect());
                continue;
            }
            if a.iter().any(|b| b.get("buff").and_then(|x| x.get("buffKey")).is_some()) {
                out.buffs.insert(k.clone(), a.iter().filter_map(|b| b.get("buff")).map(buff_of).collect());
                continue;
            }
        }
        if v.get("buffKey").is_some() {
            out.buffs.insert(k.clone(), vec![buff_of(v)]);
            continue;
        }
        let default = matches!(v, Value::Null) || v == &json!(0) || v == &json!(0.0) || v == &json!("") || v == &json!([]) || v == &json!({});
        // [STUB RangeSelector] Zero/empty operands are serialized facts too:
        // dropping them loses explicit side masks and subclass conditions.
        if default && out.kind != "selector" && out.class != "ConstBoxRange" {
            continue;
        }
        // Refs to non-logic objects (transforms, animators, shadows...) and
        // render-only fields carry no battle rule.
        if let Some(r) = v.get("$ref").and_then(|r| r.as_str()) {
            let class = r.rsplit('#').next().unwrap_or("");
            if class == "Transform" || crate::component::is_presentation(class) || class.ends_with("Animator") || class.ends_with("Renderer") {
                continue;
            }
        }
        if matches!(out.kind.as_str(), "unit" | "mode") && !matches!(k.as_str(), "_modes" | "_attack" | "_combat" | "_attackTrigger" | "_specialBlockCondition" | "_blockVolume" | "_isFixedRotation" | "_bodyDirectionPolicy" | "_useMoveDirAsFaceDir" | "_dontSetEnemyFaceByCursorWhenBorn") {
            continue;
        }
        if matches!(k.as_str(), "_defaultBodyColor" | "_alwaysHideHp" | "_alwaysHideSp" | "_mountGroup" | "_scaleMoveAnimationRange" | "_groundBoundHeightZOffset" | "_spineLikeHeightUpdateRatio" | "_overrideGraphicBound" | "_effects" | "_endAnimKey" | "_animKey" | "_maxAnimScale" | "_mountPointType" | "_hudPluginReplacePairs") {
            continue;
        }
        let s = v.to_string();
        if s.len() <= 1200 {
            out.opts.insert(k.clone(), v.clone());
        } else {
            out.opts.insert(k.clone(), json!("$large"));
        }
    }
    out
}

fn ref_path(v: &Value) -> Option<(String, String)> {
    let r = v["$ref"].as_str()?;
    let (p, c) = r.split_once('#')?;
    Some((p.to_string(), c.to_string()))
}

/// Build `data/unit_prefabs.json` from the bindings directory.
pub fn extract(dir: &std::path::Path, templates_path: &std::path::Path, buff_table_path: &std::path::Path) -> Result<Value, String> {
    let all_templates: Value = serde_json::from_str(&std::fs::read_to_string(templates_path).map_err(|e| format!("{}: {e}", templates_path.display()))?).map_err(|e| e.to_string())?;
    let mut used_templates = std::collections::BTreeSet::new();
    let rd = |n: &str| -> Result<Value, String> {
        let p = dir.join(n);
        // The Python dumper writes bare Infinity / NaN (Spine curve slopes).
        let t = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let t = t.replace(": -Infinity", ": null").replace(": Infinity", ": null").replace(": NaN", ": null");
        serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
    };
    let enemies = rd("enemies.json")?;
    let cols = rd("colliders.json")?;
    let mut out = Prefabs { schema: "ak_game.unit-prefabs.v1".into(), source: format!("{} ({})", enemies["apk"].as_str().unwrap_or(""), enemies["generated_at"].as_str().unwrap_or("")), ..Default::default() };
    for (id, e) in enemies["entities"].as_object().into_iter().flatten() {
        let comps: Vec<&Value> = e["components"].as_array().into_iter().flatten().collect();
        let find = |p: &str, c: &str| comps.iter().copied().find(|x| x["go_path"].as_str() == Some(p) && x["class"].as_str() == Some(c));
        let mut ep = EnemyPrefab::default();
        if let Some(a) = comps.iter().find(|c| c["class"].as_str().is_some_and(|n| n.ends_with("Animator"))) {
            ep.facing_animator=Some((a["class"].as_str().unwrap().to_string(), comps.iter().any(|c|c["class"]=="FaceSwitcher")));
        }
        for c in &comps {
            let class = c["class"].as_str().unwrap_or("");
            let kind = c["kind"].as_str().unwrap_or("");
            if class.is_empty() || crate::component::is_presentation(class) || !crate::component::is_logic_kind(kind, class) {
                continue;
            }
            let mut rec = comp_of(c);
            // Only classes component.rs reads keep their fields; the rest
            // (refused, or run by C1-C4 systems: attacks, movement, skills)
            // keep path + class, which is all the refusal detail needs.
            let keep = crate::component::class_info(class).map(|ci| !matches!(ci.name, "MeleeAttack" | "RangedAttack" | "MoveController" | "SelectorTrigger" | "AdvancedSelector" | "CircleRange") && !ci.role.ends_with(":operator")).unwrap_or(false);
            // C26: a common-ability RangedAttack whose selector is an
            // EnemyHostSelector (component.rs HostLink) keeps its fields.
            let host_link = class == "RangedAttack" && rec.path.contains("/CommonAbility/") && c["fields"]["_selector"]["$ref"].as_str().is_some_and(|r| r.ends_with("#EnemyHostSelector"));
            let skill_shape=rec.path.split('/').any(|s|matches!(s,"Skill"|"Skills")) && matches!(class,"MeleeAttack"|"SelectorTrigger"|"AdvancedSelector");
            // ConstBoxRange consumers need the authored id and explicit
            // dynamic-option flags, including assets extracted before this
            // class had a registered host.
            let keep = keep || host_link || skill_shape || class == "ConstBoxRange";
            if skill_shape && class=="SelectorTrigger" {
                // Zero is an explicit ticker override, while the native
                // default is -1; retain it even though comp_of drops zeros.
                if let Some(v)=c["fields"].get("_overrideSearchTargetTick") {rec.opts.insert("_overrideSearchTargetTick".into(),v.clone());}
            }
            if !keep {
                // C6: the root MoveController keeps its three serialized
                // steering fields (systems/steering.rs).
                let mc = class == "MoveController";
                rec.opts.retain(|k, _| {
                    matches!(k.as_str(), "_modes" | "_attack" | "_combat" | "_attackTrigger")
                        || (mc && matches!(k.as_str(), "_steeringFactor" | "_maxSteeringForce" | "_halfBodyWidth"))
                });
                // C8: attack abilities keep their buff lists (the normal
                // attack's `_activeBuffs` are compiled or refused).
                if !matches!(class, "MeleeAttack" | "RangedAttack") {
                    rec.buffs.clear();
                }
            }
            ep.comps.push(rec);
        }
        // C10: CircleRange collider radius + flags.
        for c in comps.iter().filter(|c| c["class"].as_str() == Some("CircleRange")) {
            let path = c["go_path"].as_str().unwrap_or("");
            let f = &c["fields"];
            let col = &cols["entities"][id][path];
            ep.circle_ranges.insert(
                path.to_string(),
                CircleRangePrefab {
                    radius: if col["class"].as_str() == Some("CircleCollider2D") { col["radius"].as_f64() } else { None },
                    scaleble: f["_scaleble"].as_i64() == Some(1),
                    extendable: f["_extendable"].as_i64() == Some(1),
                    bb_range_id: f["_useBlackboardRangeId"].as_i64() == Some(1),
                },
            );
        }
        // C10: PhysicsRange collider (circle at offset 0 only) + flags.
        for c in comps.iter().filter(|c| c["class"].as_str() == Some("PhysicsRange")) {
            let path = c["go_path"].as_str().unwrap_or("");
            let f = &c["fields"];
            let col = &cols["entities"][id][path];
            let at_origin = col["offset"].as_array().is_some_and(|o| o.iter().all(|x| x.as_f64() == Some(0.0)));
            ep.physics_ranges.insert(
                path.to_string(),
                CircleRangePrefab {
                    radius: if col["class"].as_str() == Some("CircleCollider2D") && at_origin { col["radius"].as_f64() } else { None },
                    scaleble: false,
                    extendable: f["_extendable"].as_i64() == Some(1),
                    bb_range_id: f["_useBlackboardRangeId"].as_i64() == Some(1),
                },
            );
        }
        for r in e["template_refs"].as_array().into_iter().flatten() {
            if let Some(k) = r["key"].as_str() {
                if r["exists"].as_bool() == Some(true) && !ep.template_refs.iter().any(|x| x == k) {
                    ep.template_refs.push(k.to_string());
                    used_templates.insert(k.to_string());
                }
            }
        }
        // T11a: every mode's `_attack` / `_combat` atk-scale source (the
        // `_atkScale` x `_atkScaleKey` through the talent attack blackboard,
        // `AbstractBasicAttack.DoSetData `).
        if let Some(list) = comps.iter().find_map(|c| c["fields"]["_modes"].as_array()) {
            for r in list {
                let mode = ref_path(r).and_then(|(p, c)| find(&p, &c));
                let slot = |k: &str| -> Option<ModeAtkScale> {
                    let m = mode?;
                    let a = ref_path(&m["fields"][k]).and_then(|(p, c)| find(&p, &c))?;
                    let f = &a["fields"];
                    let bc = &f["_metadata"]["blackboardPrefix"];
                    Some(ModeAtkScale {
                        atk_scale: f["_atkScale"].as_f64().unwrap_or(1.0),
                        key: f["_atkScaleKey"].as_str().filter(|s| !s.is_empty()).unwrap_or("atk_scale").to_string(),
                        prefix: bc.as_str().unwrap_or("").to_string(),
                    })
                };
                ep.mode_attack_scale.push(slot("_attack"));
                ep.mode_combat_scale.push(slot("_combat"));
            }
        }
        if let Some(list) = comps.iter().find_map(|c| c["fields"]["_modes"].as_array()).filter(|l| l.len() > 1) {            for r in list {
                let mode = ref_path(r).and_then(|(p, c)| find(&p, &c));
                let atk = mode.and_then(|m| ref_path(&m["fields"]["_attack"]).or_else(|| ref_path(&m["fields"]["_combat"]))).and_then(|(p, c)| find(&p, &c));
                ep.mode_attacks.push(atk.map(|a| {
                    let f = &a["fields"];
                    ModeAttackPrefab {
                        path: a["go_path"].as_str().unwrap_or("").into(),
                        class: a["class"].as_str().unwrap_or("").into(),
                        damage_type: f["_damageType"].as_i64().unwrap_or(0),
                        element: f["_elementDamageType"].as_i64().unwrap_or(0),
                        ep_ratio: f["_epDamageRatio"].as_f64().unwrap_or(0.0),
                        projectile: f["_projectileKey"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
                        atk_scale: f["_atkScale"].as_f64().unwrap_or(1.0),
                        active_buffs: f["_activeBuffs"].as_array().is_some_and(|l| !l.is_empty()),
                    }
                }));
            }
        }
        // C11: `_ignoreTargetFree` on a normal-attack selector (any mode).
        {
            let roots: Vec<String> = comps
                .iter()
                .filter(|c| c["class"].as_str() == Some("UnitMode"))
                .filter_map(|m| ref_path(&m["fields"]["_attack"]).or_else(|| ref_path(&m["fields"]["_combat"])).map(|(p, _)| p))
                .collect();
            let under = |p: &str| roots.iter().any(|r| p == r || p.starts_with(&format!("{r}/")));
            let mut flag: Option<i64> = None;
            for c in &comps {
                let f = &c["fields"];
                if c["class"].as_str().is_some_and(|k| k.contains("Selector")) && under(c["go_path"].as_str().unwrap_or("")) && f["_ignoreTargetFree"].as_i64() == Some(1) {
                    let v = if f["_onlyIgnoreSomeOfTargetFreeCase"].as_i64() == Some(1) { f["_abnormalFlag"].as_i64().unwrap_or(0) } else { -1 };
                    // two selectors that disagree -> -2 (the compile
                    // refuses the normal attack).
                    flag = Some(match flag {
                        None => v,
                        Some(x) if x == v => x,
                        Some(_) => -2,
                    });
                }
            }
            if let Some(v) = flag {
                out.enemy_ignore_target_free.insert(id.clone(), v);
            }
        }
        if let Some(mode) = comps.iter().find(|c| c["class"].as_str() == Some("UnitMode")) {
            let r = ref_path(&mode["fields"]["_attack"]).or_else(|| ref_path(&mode["fields"]["_combat"]));
            if let Some(a) = r.and_then(|(p, c)| find(&p, &c)) {
                let f = &a["fields"];
                ep.attack = Some(AttackPrefab {
                    class: a["class"].as_str().unwrap_or("").into(),
                    damage_type: f["_damageType"].as_i64().unwrap_or(0),
                    element: f["_elementDamageType"].as_i64().unwrap_or(0),
                    ep_ratio: f["_epDamageRatio"].as_f64().unwrap_or(0.0),
                    projectile: f["_projectileKey"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
                });
            }
        }
        for c in &comps {
            let path = c["go_path"].as_str().unwrap_or("");
            let segs: Vec<&str> = path.split('/').collect();
            let talent_at = segs.iter().position(|s| *s == "Talent" || *s == "Talents");
            let skill_at = segs.iter().position(|s| *s == "Skill" || *s == "Skills");
            let (is_skill, i) = match (talent_at, skill_at) {
                (Some(i), _) => (false, i),
                (None, Some(i)) => (true, i),
                _ => continue,
            };
            let Some(name) = segs.get(i + 1) else { continue };
            if segs.len() != i + 2 {
                // a selector / trigger child object of the ability
                if is_skill && segs.len() > i + 2 {
                    ep.skill_triggers.entry(name.to_ascii_lowercase()).or_default().push(c["class"].as_str().unwrap_or("").into());
                }
                continue;
            }
            if c["kind"].as_str() != Some("ability") {
                if is_skill {
                    ep.skill_triggers.entry(name.to_ascii_lowercase()).or_default().push(c["class"].as_str().unwrap_or("").into());
                }
                continue;
            }
            let f = &c["fields"];
            let mut ab = TalentAbility { class: c["class"].as_str().unwrap_or("").into(), anim_key: f["_animKey"].as_str().unwrap_or("").into(), ..Default::default() };
            for key in ["_buffs", "_additiveActiveBuffs", "_activeBuffs"] {
                for b in f[key].as_array().into_iter().flatten() {
                    for bb in b["blackboard"].as_array().into_iter().flatten() {
                        if bb["key"].as_str() == Some("projectile") {
                            ab.projectile = bb["valueStr"].as_str().map(str::to_string);
                        }
                    }
                    ab.buffs.push(buff_of(b));
                }
            }
            if let Some(s) = f["_projectileActions"]["SerializedState"].as_str() {
                if let Ok(Value::Array(nodes)) = serde_json::from_str::<Value>(s) {
                    for n in &nodes {
                        let t = short_type(n["$type"].as_str().unwrap_or(""));
                        if ab.action_damage_type.is_none() && t.contains("ApplyDamage") {
                            ab.action_damage_type = n["_damageType"].as_str().map(str::to_string);
                            ab.action_atk_scale_var = n["_atkScaleVar"].as_str().map(str::to_string);
                            ab.action_default_scale = n["_defaultAtkScale"].as_f64();
                            for (k, v) in n.as_object().into_iter().flatten() {
                                let plain = match k.as_str() {
                                    "$type" | "_damageType" | "_atkScaleVar" | "_defaultAtkScale" | "_attackType" | "_cachedAtkKey" | "_sharedFlagIndex" => true,
                                    "_sourceType" => v == "SOURCE",
                                    "_targetType" => v == "TARGET",
                                    "_applyWay" | "_ignoreMissFlag" | "_ignoreCancelReasonMask" => v == "NONE",
                                    "_modifierKey" => v == "",
                                    _ => v == &json!(false),
                                };
                                if !plain {
                                    ab.action_flags.push(format!("{k}={v}"));
                                }
                            }
                        }
                        ab.actions.push(t);
                    }
                }
            }
            if is_skill {
                ep.skills.entry(name.to_ascii_lowercase()).or_default().push(ab);
            } else {
                ep.talents.entry(name.to_ascii_lowercase()).or_default().push(ab);
            }
        }
        out.enemies.insert(id.clone(), ep);
    }
    drop(enemies);
    // C11: the buff database rows (their templates join the closure).
    let table: Value = serde_json::from_str(&std::fs::read_to_string(buff_table_path).map_err(|e| format!("{}: {e}", buff_table_path.display()))?).map_err(|e| e.to_string())?;
    for (k, row) in table.as_object().into_iter().flatten() {
        match db_buff_of(row) {
            Ok(pb) => {
                if !pb.template.is_empty() && pb.template != "empty" && !all_templates[&pb.template].is_null() {
                    used_templates.insert(pb.template.clone());
                }
                out.db_buffs.insert(k.clone(), pb);
            }
            Err(e) => {
                out.db_buff_refusals.insert(k.clone(), e);
            }
        }
    }
    // Template closure over nested templateKey / _templateKey (same rule as
    // scripts/arknights_stage_readiness.py `closure`).
    let mut stack: Vec<String> = used_templates.iter().cloned().collect();
    while let Some(k) = stack.pop() {
        let mut refs = std::collections::BTreeSet::new();
        template_refs(&all_templates[&k], &all_templates, &mut refs);
        for r in refs {
            if used_templates.insert(r.clone()) {
                stack.push(r);
            }
        }
    }
    for k in used_templates {
        let t = &all_templates[&k];
        let mut kinds = Vec::new();
        node_kinds(&t["eventToActions"], &mut kinds);
        let body = kinds.iter().all(|n| crate::component::EXECUTABLE_NODES.contains(&n.as_str())).then(|| json!({"eventToActions": t["eventToActions"]}));
        out.templates.insert(k, TemplateInfo { kinds, body, on_event_priority: t.get("onEventPriority").cloned() });
    }
    let ops = rd("operators.json")?;
    for (id, e) in ops["entities"].as_object().into_iter().flatten() {
        let attack = format!("{id}/Modes/Default/Body/Attack/");
        if let Some(f) = e["components"].as_array().into_iter().flatten().find(|c| c["go_path"].as_str().is_some_and(|p| p.starts_with(&attack)) && !c["fields"]["_ignoreTargetFree"].is_null()).map(|c| &c["fields"]) {
            if f["_ignoreTargetFree"].as_i64() == Some(1) {
                let v = if f["_onlyIgnoreSomeOfTargetFreeCase"].as_i64() == Some(1) { f["_abnormalFlag"].as_i64().unwrap_or(0) } else { -1 };
                out.op_ignore_target_free.insert(id.clone(), v);
            }
        }
        for c in e["components"].as_array().into_iter().flatten() {
            if c["class"].as_str() == Some("RangedAttack") {
                if let Some(p) = c["fields"]["_projectileKey"].as_str().filter(|s| !s.is_empty()) {
                    out.op_projectile.insert(id.clone(), p.to_string());
                    break;
                }
            }
        }
    }
    drop(ops);
    let projs = rd("projectiles.json")?;
    for (id, e) in projs["entities"].as_object().into_iter().flatten() {
        let mut p = ProjectilePrefab::default();
        let classes: Vec<String> = e["components"].as_array().into_iter().flatten().filter_map(|c| c["class"].as_str().map(str::to_string)).collect();
        for c in e["components"].as_array().into_iter().flatten() {
            if let Some(s) = c["fields"]["_speed"].as_f64() {
                p.speed.get_or_insert(s);
            }
            // C26: LassoProjectile link fields.
            if c["class"].as_str() == Some("LassoProjectile") && p.lasso.is_none() {
                let f = &c["fields"];
                let ac = &f["_actionController"];
                let mut l = LassoPrefab {
                    keep_hit_time: f["_keepAlreadyHitTime"].as_f64().unwrap_or(0.0),
                    link_duration: f["_linkDuration"].as_f64().unwrap_or(0.0),
                    keep_hit_target: f["_keepHitTarget"].as_i64() == Some(1),
                    detach_when_stopped: ac["_detachAllBuffsWhenStopped"].as_i64() == Some(1),
                    other: Vec::new(),
                };
                for (k, v) in ac.as_object().into_iter().flatten() {
                    if k != "_detachAllBuffsWhenStopped" && v != &json!(0) && v != &json!([]) && !v.is_null() {
                        l.other.push(format!("_actionController.{k}={v}"));
                    }
                }
                for k in ["_canHitSameTargetMultipleTimes", "_fixDealHitTargetLeft", "_managedBySource", "_dontHitInvincibleTarget"] {
                    if f[k].as_i64().is_some_and(|x| x != 0) {
                        l.other.push(format!("{k}={}", f[k]));
                    }
                }
                if f["_maxHitTimes"].as_i64().is_some_and(|x| x != -1) {
                    l.other.push(format!("_maxHitTimes={}", f["_maxHitTimes"]));
                }
                p.lasso = Some(l);
            }
            if c["class"].as_str() == Some("HitBehaviour") && p.hit.is_none() {
                let f = &c["fields"];
                let o = &f["_targetOptions"];
                let mut h = HitPrefab {
                    side: o["targetSide"].as_i64().unwrap_or(0),
                    motion: o["targetMotion"].as_i64().unwrap_or(0),
                    category: o["targetCategory"].as_i64().unwrap_or(0),
                    on_reach: f["_onlyCheckHitWhenReachTarget"].as_i64() == Some(1),
                    advanced: o["enableAdvancedOptions"].as_i64() == Some(1),
                    classes: classes.clone(),
                    ..Default::default()
                };
                for (k, v) in o.as_object().into_iter().flatten() {
                    if !matches!(k.as_str(), "targetSide" | "targetMotion" | "targetCategory" | "enableAdvancedOptions") && v != &json!(0) {
                        h.other.push(format!("{k}={v}"));
                    }
                }
                for (k, v) in f.as_object().into_iter().flatten() {
                    if !matches!(k.as_str(), "m_Enabled" | "_targetOptions" | "_onlyCheckHitWhenReachTarget" | "_goThroughWall" | "_ignoreCamouflage") && v != &json!(0) && !v.is_null() {
                        h.other.push(format!("{k}={v}"));
                    }
                }
                p.hit = Some(h);
            }
        }
        if let Some(r) = cols["entities"][id].as_object().and_then(|m| m.values().find_map(|v| v["radius"].as_f64())) {
            p.radius = Some(r);
        }
        if p.speed.is_some() || p.radius.is_some() {
            out.projectiles.insert(id.clone(), p);
        }
    }
    drop(projs);
    let clips = rd("spine-clips.json")?;
    for (id, u) in clips["units"].as_object().into_iter().flatten() {
        let name = u["animator"]["animations"].as_array().into_iter().flatten().find(|a| a["animKey"].as_str() == Some("Attack")).and_then(|a| a["animName"].as_str()).unwrap_or("Attack").to_string();
        let sets = &u["sets"];
        let set = ["front", "main"].iter().find_map(|s| sets.get(*s)).or_else(|| sets.as_object().and_then(|m| m.values().next()));
        if let Some(clip) = set.and_then(|s| s["animations"].get(&name)) {
            let on = clip["events"].as_array().into_iter().flatten().find(|ev| ev["name"].as_str() == Some("OnAttack")).and_then(|ev| ev["t"].as_f64());
            out.attack_anims.insert(id.clone(), AttackAnim { duration: clip["duration"].as_f64().unwrap_or(0.0), on_attack: on });
        }
    }
    let v = serde_json::to_value(&out).map_err(|e| e.to_string())?;
    Ok(json!(v))
}

/// C11-O: a buff template from the enemy prefab closure
/// (`data/unit_prefabs.json`), else the operator prefab closure
/// (`data/operator_prefabs.json`, opcomp.rs).
pub fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    if let Some(t) = crate::operator_mode_buff_skill::template_info(key) { return Some(t); }
    if let Some(t)=crate::act44_environment_battle::template_info(key){return Some(t);}
    if let Some(t)=crate::faction_buffs::template_info(key){return Some(t);}
    if let Some(t)=crate::operator_passive_carriers::template_info(key){return Some(t);}
    if let Some(t)=crate::skill_root_inputs::template(key){return Some(t);}
    if let Some(t)=crate::projectile_stop_buffs::template_info(key){return Some(t);}
    if let Some(t)=crate::enemy_bounce_physics_hosts::template_info(key){return Some(t);}
    if let Some(t)=crate::enemy_energy_buff_hosts::template_info(key){return Some(t);}
    if let Some(t)=crate::enemy_skill_binding_equipment_hosts::inventory_template(key){return Some(t);}
    if let Some(t)=crate::enemy_environment_tile_condition_hosts::template_info(key){return Some(t);}
    let primary=crate::enemy_route_movement_lifecycle_hosts::template_info(key).or_else(||crate::enemy_buff_lifecycle_hosts::template_info(key)).or_else(||crate::enemy_damage_event_hosts::template_info(key)).or_else(||crate::level_globals::template_info(key)).or_else(||crate::predefined_assets::template_info(key)).or_else(||get().templates.get(key)).or_else(||crate::opcomp::data().templates.get(key)).or_else(||crate::operator_wrapped_skills::template_info(key)).or_else(||crate::equipment_runtime::template_info(key));
    match primary {Some(p)if p.body.is_some()=>Some(p),_=>crate::g6_passive_hosts::template_info(key).or_else(||crate::enemy_global_aura_runtime::template_info(key)).or_else(||crate::enemy_aura_runtime::template_info(key)).or_else(||crate::enemy_casting_seal::template_info(key)).or_else(||crate::enemy_casting_sui::template_info(key)).or_else(||crate::enemy_casting_rope::template_info(key)).or_else(||crate::enemy_casting_buff::template_info(key)).or_else(||crate::target_skill::template_info(key)).or_else(||crate::replacement::template_info(key)).or_else(||crate::tiles::template_info(key)).or_else(||crate::level_globals::template_info(key)).or_else(||crate::equipment_runtime::template_info(key)).or_else(||crate::enemy_projectile_talents::template_info(key)).or_else(||crate::enemy_element_block_nodes::template_info(key)).or_else(||crate::opera_gameplay::template_info(key)).or(primary).or_else(||crate::fan_templates::template_info(key))}
}

/// A7: the original `eventToActions` of a template the prefab extracts left
/// body-less (its kinds were not executable at extraction time;
/// `data/template_body_fallback.json`, scripts/m1_template_body_fallback.py).
/// Read only where a template the interpreter now covers has no body.
pub(crate) fn template_body(key: &str) -> Option<&'static Value> {
    template_info(key).and_then(|t| t.body.as_ref()).or_else(|| fallback_body(key))
}

/// A7: root SeparateMoveController fields per enemy prefab
/// (scripts/m1_separate_move_controllers.py).
pub(crate) fn separate_move_fields(key: &str) -> Option<&'static serde_json::Map<String, Value>> {
    static D: OnceLock<Value> = OnceLock::new();
    D.get_or_init(|| serde_json::from_str(crate::rule_data_str!("separate_move_controllers.json")).expect("data/separate_move_controllers.json"))["enemies"].get(key)?.as_object()
}
pub(crate) fn fallback_body(key: &str) -> Option<&'static Value> {
    static D: OnceLock<Value> = OnceLock::new();
    D.get_or_init(|| serde_json::from_str(crate::rule_data_str!("template_body_fallback.json")).expect("data/template_body_fallback.json"))["templates"].get(key)
}

/// [STUB BuffData.isStunnable/isFreezable/isLevitatable/isGroundBoundable] These flags disable the Buff itself while the named abnormal state is present.
pub(crate) fn buff_disable_status(v:&Value)->Vec<i32>{
    [("isStunnable",0),("isFreezable",16),("isLevitatable",25),("isGroundBoundable",45)].into_iter().filter_map(|(key,flag)|(v[key]==true||v[key]==1).then_some(flag)).collect()
}

pub(crate) fn explicit_status_resistable(b:&Value)->Option<bool>{
    match (b["statusResistable"].as_i64(),b["statusResistable"].as_str()) {
        (Some(1 | -255),_)|(_,Some("YES"))=>Some(true),
        (Some(0),_)|(_,Some("NO"))=>Some(false),
        _=>None,
    }
}
