//! Optional declarative profiles for original/custom datasets (such as the
//! bundled `examples/mini/` demo) that follow the gamedata JSON table schema
//! without relying on extracted Unity prefab tables.
//!
//! When `custom_profiles.json` is absent (e.g. external game tables),
//! [`CustomProfiles`] is empty and every lookup returns `None`, preserving
//! strict refusal semantics unchanged.

use crate::attributes::{Attr, FormulaItem};
use crate::attack_timing::Timing;
use crate::component::CBuff;
use crate::cond::{Cond, CondPart};
use crate::data::DamageType;
use crate::enemy_root_geometry::Geometry;
use crate::enemy_sm::{ModeSpec, Slot, SlotKind};
use crate::event::Side;
use crate::fp::Fp;
use crate::native_card_misc::ExtraBuildParameters;
use crate::native_card_placement::Condition;
use crate::opskill::SkillPlan;
use crate::skill::{blackboard, render, Family, HitCc, SkillDef, SkillType};
use crate::steering::MoveControllerFields;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

pub const SCHEMA: &str = "ak_rules.custom-profiles.v1";

#[derive(Clone, Debug, Default, Deserialize)]
pub struct CustomProfiles {
    #[serde(default)]
    pub schema: String,
    #[serde(default)]
    pub operators: BTreeMap<String, OperatorProfile>,
    #[serde(default)]
    pub skills: BTreeMap<String, SkillProfile>,
    #[serde(default)]
    pub enemies: BTreeMap<String, EnemyProfile>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct OperatorProfile {
    pub buildable_type: i32,
    #[serde(default = "default_one_i32")]
    pub advanced_buildable_mask: i32,
    pub attack_class: String,
    pub damage_type: String,
    #[serde(default)]
    pub fly_first: bool,
    #[serde(default = "default_clip")]
    pub clip: f64,
    #[serde(default = "default_pre_delay")]
    pub pre_delay: f64,
    #[serde(default = "default_escape")]
    pub escape_time: f64,
    #[serde(default = "default_op_collider")]
    pub collider_radius: f64,
    #[serde(default)]
    pub talents: Vec<TalentRule>,
}

fn default_op_collider() -> f64 {
    0.25
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TalentRule {
    InitialCost {
        key: String,
    },
    BornSp {
        key: String,
    },
    StackOnKill {
        attr: String,
        formula: String,
        key: String,
        max_stack_key: String,
    },
    AttrWhileBlocking {
        attr: String,
        formula: String,
        key: String,
        cnt_key: String,
    },
    AtkScaleVsFlying {
        key: String,
    },
    PenetrateFixed {
        damage_type: String,
        key: String,
    },
    SelfAttr {
        attr: String,
        formula: String,
        key: String,
    },
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkillProfile {
    #[serde(default)]
    pub recover_sp_when_affecting: bool,
    #[serde(default)]
    pub mods: Vec<SkillModRule>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkillModRule {
    pub attr: String,
    pub formula: String,
    pub key: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EnemyProfile {
    #[serde(default = "default_enemy_side")]
    pub side: String,
    #[serde(default = "default_one_i64")]
    pub block_volume: i64,
    #[serde(default = "default_radius")]
    pub collider_radius: f32,
    #[serde(default = "default_physical")]
    pub damage_type: String,
    #[serde(default = "default_melee")]
    pub attack_class: String,
    #[serde(default)]
    pub ranged: bool,
    #[serde(default = "default_clip")]
    pub clip: f64,
    #[serde(default = "default_pre_delay")]
    pub pre_delay: f64,
    #[serde(default = "default_escape")]
    pub escape_time: f64,
}

fn default_one_i32() -> i32 {
    1
}
fn default_one_i64() -> i64 {
    1
}
fn default_clip() -> f64 {
    1.0
}
fn default_pre_delay() -> f64 {
    0.35
}
fn default_escape() -> f64 {
    0.1
}
fn default_radius() -> f32 {
    0.25
}
fn default_enemy_side() -> String {
    "enemy".into()
}
fn default_physical() -> String {
    "physical".into()
}
fn default_melee() -> String {
    "MeleeAttack".into()
}

pub fn parse_damage_type(s: &str) -> DamageType {
    match s.to_ascii_lowercase().as_str() {
        "magical" | "arts" => DamageType::Magical,
        "true" => DamageType::True,
        "heal" => DamageType::Heal,
        _ => DamageType::Physical,
    }
}

pub fn parse_formula(s: &str) -> FormulaItem {
    match s.to_ascii_lowercase().as_str() {
        "multiplier" | "mul" => FormulaItem::Multiplier,
        "final_addition" => FormulaItem::FinalAddition,
        "final_scaler" => FormulaItem::FinalScaler,
        _ => FormulaItem::Addition,
    }
}

pub fn parse_attr(s: &str) -> Option<Attr> {
    Attr::from_bb_key(&s.to_ascii_lowercase())
}

impl CustomProfiles {
    pub fn from_value(v: Value) -> Result<Self, String> {
        let p: Self =
            serde_json::from_value(v).map_err(|e| format!("custom_profiles.json: {e}"))?;
        if !p.schema.is_empty() && p.schema != SCHEMA {
            return Err(format!(
                "unsupported custom_profiles schema: {}",
                p.schema
            ));
        }
        Ok(p)
    }

    pub fn is_empty(&self) -> bool {
        self.operators.is_empty() && self.skills.is_empty() && self.enemies.is_empty()
    }

    pub fn operator(&self, id: &str) -> Option<&OperatorProfile> {
        self.operators.get(id)
    }

    pub fn skill(&self, id: &str) -> Option<&SkillProfile> {
        self.skills.get(id)
    }

    pub fn enemy(&self, id: &str) -> Option<&EnemyProfile> {
        self.enemies.get(id)
    }

    pub fn enemy_modes(&self, id: &str) -> Option<Vec<ModeSpec>> {
        self.enemies.get(id).map(|e| vec![e.mode_spec(id)])
    }

    pub fn compile_skill(&self, skill_id: &str, lv: &Value) -> Option<SkillDef> {
        let profile = self.skills.get(skill_id)?;
        if lv.is_null() {
            return None;
        }
        let bb = blackboard(&lv["blackboard"]);
        let (text, _, missing) = render(lv["description"].as_str().unwrap_or(""), &bb);
        let duration = Fp::from_data(lv["duration"].as_f64().unwrap_or(0.0));
        let mut mods = Vec::new();
        for m in &profile.mods {
            if let (Some(attr), Some(&val)) = (parse_attr(&m.attr), bb.get(&m.key.to_ascii_lowercase()))
            {
                if val != 0.0 {
                    mods.push((attr, parse_formula(&m.formula), Fp::from_data(val)));
                }
            }
        }
        let mut buffs = Vec::new();
        if !mods.is_empty() {
            buffs.push(CBuff {
                status_resistable: false,
                trigger_actions_known_empty: true,
                trigger_count: Ok(0),
                native_ability_events_empty: true,
                on_event_priority: Ok(0),
                priority: 0,
                key: format!("custom_skill:{skill_id}"),
                template: "empty".into(),
                mods,
                override_type: 0,
                override_key: String::new(),
                disable_override: true,
                max_stack: 1,
                max_valid_stack: 1,
                refresh_when_max: false,
                clear_all_when_time_up: false,
                independent_source: false,
                life: None,
                program: Vec::new(),
                graph: None,
                abnormal: 0,
                abnormal_immune: 0,
                native_abnormal_immune: Ok(0),
                native_abnormal_flags: Ok(0),
                native_abnormal_combos: Ok(0),
                combo_immune: Ok(0),
                limited_zero: false,
                peek: Vec::new(),
            });
        }
        let plan = SkillPlan {
            buffs,
            recover_sp_when_affecting: Some(profile.recover_sp_when_affecting),
            custom_recover_sp: Some(profile.recover_sp_when_affecting),
            infinite: duration <= Fp::ZERO,
            ..Default::default()
        };
        let sp = &lv["spData"];
        Some(SkillDef {
            skill_id: skill_id.to_string(),
            prefab_id: lv["prefabId"].as_str().map(str::to_string),
            original_blackboard: bb,
            native_blackboard: crate::active_buff_lifetime::initialized_skill_board(lv),
            skill_type: match lv["skillType"].as_i64().unwrap_or(0) {
                1 => SkillType::Manual,
                2 => SkillType::Auto,
                _ => SkillType::Passive,
            },
            duration_type: lv["durationType"].as_i64().unwrap_or(0),
            duration,
            sp_type: sp["spType"].as_i64().unwrap_or(1),
            sp_cost: Fp::from_data(sp["spCost"].as_f64().unwrap_or(10.0)),
            init_sp: Fp::from_data(sp["initSp"].as_f64().unwrap_or(0.0)),
            increment: Fp::from_data(sp["increment"].as_f64().unwrap_or(1.0)),
            max_charge: sp["maxChargeTime"].as_i64().unwrap_or(1).max(1) as u32,
            family: Family::Prefab { switch: false },
            text,
            text_unresolved: missing,
            range_id: lv["rangeId"].as_str().map(str::to_string),
            hit_cc: HitCc::default(),
            prefab: Some(Arc::new(plan)),
            refusal: None,
        })
    }
}

impl OperatorProfile {
    pub fn damage_type(&self) -> DamageType {
        parse_damage_type(&self.damage_type)
    }

    pub fn placement_condition(&self) -> Condition {
        Condition {
            extra: ExtraBuildParameters {
                buildable_type: self.buildable_type,
                advanced_mask: self.advanced_buildable_mask,
                exclude_no_target: false,
                exclude_walk_enemy: false,
                allow_walk_enemy_in_host_range: false,
                check_manually: false,
                manually_type: 0,
                dynamic_mask: 0,
                ignore_tile_types: 0,
            },
            tile_key: String::new(),
        }
    }

    pub fn timing(&self) -> Timing {
        Timing {
            clip: Some(Fp::from_data(self.clip.max(0.1))),
            hit: Some(Fp::from_data(self.pre_delay.max(0.05))),
            wait_event: false,
            max_anim_scale: Fp::from_int(-1),
            escape: Fp::from_data(self.escape_time.max(0.0)),
            reselect: false,
            three: None,
            nopre: None,
            spells: [Fp::ZERO; crate::attack_timing::MAX_SPELLS],
            n_spells: 0,
        }
    }

    /// Apply structured custom talent rules against the active talent candidate
    /// blackboard values.
    pub fn apply_talents(
        &self,
        char_id: &str,
        bb: &BTreeMap<String, f64>,
        initial_cost_bonus: &mut i64,
        talent_born_sp: &mut Fp,
        cond_parts: &mut Vec<(String, CondPart)>,
    ) {
        for (idx, rule) in self.talents.iter().enumerate() {
            let tag = format!("custom_talent:{char_id}:{idx}");
            match rule {
                TalentRule::InitialCost { key } => {
                    if let Some(&v) = bb.get(&key.to_ascii_lowercase()) {
                        *initial_cost_bonus += v.round() as i64;
                    }
                }
                TalentRule::BornSp { key } => {
                    if let Some(&v) = bb.get(&key.to_ascii_lowercase()) {
                        *talent_born_sp += Fp::from_data(v);
                    }
                }
                TalentRule::StackOnKill {
                    attr,
                    formula,
                    key,
                    max_stack_key,
                } => {
                    if let (Some(a), Some(&v), Some(&max)) = (
                        parse_attr(attr),
                        bb.get(&key.to_ascii_lowercase()),
                        bb.get(&max_stack_key.to_ascii_lowercase()),
                    ) {
                        cond_parts.push((
                            tag,
                            CondPart::StackOnKill {
                                mods: vec![(a, parse_formula(formula), Fp::from_data(v))],
                                max: max.round().max(1.0) as i32,
                            },
                        ));
                    }
                }
                TalentRule::AttrWhileBlocking {
                    attr,
                    formula,
                    key,
                    cnt_key,
                } => {
                    if let (Some(a), Some(&v), Some(&cnt)) = (
                        parse_attr(attr),
                        bb.get(&key.to_ascii_lowercase()),
                        bb.get(&cnt_key.to_ascii_lowercase()),
                    ) {
                        cond_parts.push((
                            tag,
                            CondPart::AttrWhile {
                                cond: Some(Cond::SelfBlockingAtLeast(cnt.round().max(1.0) as i64)),
                                mods: vec![(a, parse_formula(formula), Fp::from_data(v))],
                            },
                        ));
                    }
                }
                TalentRule::AtkScaleVsFlying { key } => {
                    if let Some(&v) = bb.get(&key.to_ascii_lowercase()) {
                        cond_parts.push((
                            tag,
                            CondPart::AtkScaleVs {
                                cond: Cond::TargetFlying,
                                scale: Fp::from_data(v),
                            },
                        ));
                    }
                }
                TalentRule::PenetrateFixed { damage_type, key } => {
                    if let Some(&v) = bb.get(&key.to_ascii_lowercase()) {
                        let pen = Fp::from_data(v);
                        let (def, res) = match parse_damage_type(damage_type) {
                            DamageType::Magical => (Fp::ZERO, pen),
                            _ => (pen, Fp::ZERO),
                        };
                        cond_parts.push((tag, CondPart::Penetrate { def, res }));
                    }
                }
                TalentRule::SelfAttr { attr, formula, key } => {
                    if let (Some(a), Some(&v)) = (parse_attr(attr), bb.get(&key.to_ascii_lowercase()))
                    {
                        cond_parts.push((
                            tag,
                            CondPart::AttrWhile {
                                cond: None,
                                mods: vec![(a, parse_formula(formula), Fp::from_data(v))],
                            },
                        ));
                    }
                }
            }
        }
    }
}

impl EnemyProfile {
    pub fn side(&self) -> Side {
        match self.side.to_ascii_lowercase().as_str() {
            "ally" => Side::Ally,
            "neutral" => Side::Neutral,
            _ => Side::Enemy,
        }
    }

    pub fn damage_type(&self) -> DamageType {
        parse_damage_type(&self.damage_type)
    }

    pub fn geometry(&self) -> Geometry {
        crate::enemy_root_geometry::circle(self.collider_radius.max(0.05))
    }

    pub fn move_controller(&self) -> MoveControllerFields {
        MoveControllerFields {
            half_body_width: self.collider_radius.max(0.1),
            ..MoveControllerFields::default()
        }
    }

    pub fn mode_spec(&self, key: &str) -> ModeSpec {
        let dtype_id = match self.damage_type() {
            DamageType::Magical => 2,
            DamageType::True => 3,
            _ => 1,
        };
        let timing = Timing {
            clip: Some(Fp::from_data(self.clip.max(0.1))),
            hit: Some(Fp::from_data(self.pre_delay.max(0.05))),
            wait_event: false,
            max_anim_scale: Fp::from_int(-1),
            escape: Fp::from_data(self.escape_time.max(0.0)),
            reselect: false,
            three: None,
            nopre: None,
            spells: [Fp::ZERO; crate::attack_timing::MAX_SPELLS],
            n_spells: 0,
        };
        let slot = |class: &'static str, kind: SlotKind, suffix: &str| Slot {
            class,
            kind,
            path: format!("custom/{key}/Default/{suffix}"),
            interrupt_on_detach: Some(true),
            damage_type: Some(dtype_id),
            clip: Some(Fp::from_data(self.clip.max(0.1))),
            max_anim_scale: Fp::from_int(-1),
            escape_time: Fp::from_data(self.escape_time.max(0.0)),
            timing: Some(timing),
            group: None,
            group_refusal: None,
        };
        if self.ranged {
            let atk = slot("RangedAttack", SlotKind::Ranged(None), "Attack");
            let cbt = slot("MeleeAttack", SlotKind::Melee, "Combat");
            ModeSpec {
                attack: Some(atk),
                combat: Some(cbt.clone()),
                combat_own: Some(cbt),
                self_disarmed: false,
                attack_always: false,
            }
        } else {
            let cbt = slot("MeleeAttack", SlotKind::Melee, "Combat");
            ModeSpec {
                attack: None,
                combat: Some(cbt.clone()),
                combat_own: Some(cbt),
                self_disarmed: false,
                attack_always: false,
            }
        }
    }
}
