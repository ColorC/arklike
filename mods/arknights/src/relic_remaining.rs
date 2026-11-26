//! [STUB RemainingRelicClasses] Literal selectors, card rules and battle data.
use crate::{
    data::{OperatorTemplate, Tile},
    fp::Fp,
    relic::{Bb, Row, Selector},
};
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub key: String,
    pub bb: Bb,
    pub sel: Selector,
    pub layer: i64,
    pub undo: Vec<DataUndo>,
}
pub fn compile(row: &Row) -> Result<Plan, String> {
    match row.key.to_ascii_lowercase().as_str() {
        "char_attribute_add"
        | "layer_char_attribute_mul"
        | "enemy_attribute_add"
        | "layer_char_attribute_final_scaler"
        | "layer_level_char_limit_add"
        | "level_init_cost_add_by_layer"
        | "level_init_cost_add_by_squad"
        | "level_life_point_modify_scale"
        | "global_buff_override_blackboard"
        | "misc_add_env_system"
        | "enemy_ability_new"
        | "enemy_skill_attributedata_assign"
        | "level_add_enemy_data"
        | "level_insert_token_inst"
        | "misc_random_insert_token_card"
        | "global_buff_layer"
        | "global_buff_with_condition"
        | "deck_card_buff"
        | "char_random_target_attribute"
        | "layer_char_random_target_attribute"
        | "char_random_target_attribute_random_multi"
        | "char_specific_target_attribute_cost"
        | "char_squad_attribute_mul_ex"
        | "misc_shuffle_deck_cost"
        | "misc_shuffle_deck_atk" => {}
        _ => return Err(format!("remaining class {} not implemented", row.key)),
    }
    let bb = row.bb.clone();
    validate_shape(row)?;
    Ok(Plan {
        key: row.key.to_ascii_lowercase(),
        bb,
        sel: Selector::parse(&row.bb)?,
        layer: row.layer,
        undo: Vec::new(),
    })
}
impl Plan {
    pub fn matches(&self, t: &OperatorTemplate) -> bool {
        self.sel
            .char_ok_template(t)
    }
    pub fn buildable(&self, t: &OperatorTemplate, tile: &Tile) -> bool {
        self.key == "deck_card_buff"
            && self.matches(t)
            && self
                .bb
                .num("buildable_type")
                .is_some_and(|v| tile.buildable > 0 && (v as i64 & tile.buildable) != 0)
    }
    pub fn slotless(&self, id: &str, profession: &str, sub: &str, melee: bool) -> bool {
        self.key == "deck_card_buff"
            && self.bb.num("dont_occupy_deploy_cnt") == Some(1.)
            && self.sel.char_ok(id, profession, sub, melee)
    }
    pub fn cost_options(&self,t:&OperatorTemplate,used:bool)->crate::native_card_cost::RuntimeCostModifier{
        if self.key!="deck_card_buff"||!self.matches(t)||(self.bb.num("card_buff_life_type")==Some(0.)&&used){return Default::default();}
        crate::native_card_cost::RuntimeCostModifier{
            delta:self.bb.num("value").map_or(0,|v|crate::g3f::pc_blackboard_int(v as f32)),
            raw_scale:self.bb.num("cost_scale").map_or(Fp::ONE,|v|Fp::from_f32(v as f32)),
            multiplier_max_offset:self.bb.num("multiplier_max_offset").map_or(Fp::ZERO,|v|Fp::from_f32(v as f32))}
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn unknown_class_refuses() {
        let r = Row {
            source: crate::buff::SourceKind::Relic,
            owner: "x".into(),
            key: "unknown".into(),
            bb: Bb::default(),
            layer: 1,
        };
        assert!(compile(&r).is_err());
    }
}

/// [STUB LInitCostAddByLayer/LInitCostAddBySquad/ESkillAttributeDataAssign]
/// Pre-battle data changes; the normal options and EnemySkill hosts consume them.
pub fn preprocess(
    p: &mut Plan,
    level: &mut crate::data::Level,
    ops: &mut [OperatorTemplate],
    ri: &crate::snapshot::RoguelikeInput,
) -> Result<(), String> {
    let original = p.bb.clone();
    let key = p.key.clone();
    let n = |k: &str| {
        original
            .num(k)
            .ok_or_else(|| format!("{key}: {k} required"))
    };
    if p.key == "layer_level_char_limit_add" {
        p.undo.push(DataUndo::Limit(level.options.character_limit));
    }
    if p.key.starts_with("level_init_cost") {
        p.undo.push(DataUndo::Cost(level.options.initial_cost));
    }
    if p.key == "enemy_skill_attributedata_assign" {
        for (i, t) in level.enemies.iter().enumerate() {
            if p.sel.enemy_ok_tagged(&t.key, t.level_type, &t.filter_tags) {
                p.undo.push(DataUndo::EnemySkills(i, t.skills_raw.clone()));
            }
        }
    }
    if p.bb.text("divine_type") == Some("DIVINE") {
        p.layer = ri
            .meta
            .rest
            .get("divineCount")
            .and_then(serde_json::Value::as_i64)
            .filter(|n| *n >= 0)
            .ok_or("meta.divineCount required for the coin box")?
            .min(15);
    }
    match p.key.as_str() {
        "layer_level_char_limit_add" => {
            level.options.character_limit += (n("value")? * p.layer as f64) as i64
        }
        "level_init_cost_add_by_squad" => {
            level.options.initial_cost +=
                n("value")? as i64 * ops.iter().filter(|t| p.matches(t)).count() as i64
        }
        "level_init_cost_add_by_layer" => {
            let count = if let Some(key) = p.bb.text("stack_by_res") {
                ri.meta
                    .rest
                    .get("resources")
                    .and_then(|v| v.get(key))
                    .or_else(|| {
                        key.ends_with("_gold")
                            .then(|| ri.meta.rest.get("gold"))
                            .flatten()
                    })
                    .and_then(serde_json::Value::as_i64)
                    .ok_or_else(|| format!("meta.resources.{key} required"))?
                    / (n("stack_by_res_cnt")? as i64)
            } else {
                p.layer
            };
            level.options.initial_cost += n("value")? as i64 * count;
        }
        "enemy_skill_attributedata_assign" => {
            let name = p.bb.text("skill_name").ok_or("skill_name required")?;
            let field = match p.bb.text("key") {
                Some("sp") => "spCost",
                _ => return Err("skill attribute not implemented".into()),
            };
            let value = n("value")?;
            for t in level
                .enemies
                .iter_mut()
                .filter(|t| p.sel.enemy_ok_tagged(&t.key, t.level_type, &t.filter_tags))
            {
                let mut changed = false;
                for row in &mut t.skills_raw {
                    if row["prefabKey"].as_str() == Some(name) {
                        row[field] = serde_json::json!(value);
                        changed = true;
                    }
                }
                if changed {
                    crate::enemy_skill_objects::compile(t);
                }
            }
        }
        _ => {}
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub enum DataUndo {
    Cost(i64),
    Limit(i64),
    EnemySkills(usize, Vec<serde_json::Value>),
}

fn validate_shape(row: &Row) -> Result<(), String> {
    let bb = &row.bb;
    let key = bb.text("key").unwrap_or("").to_ascii_lowercase();
    let n = |k: &str| bb.num(k).is_some_and(f64::is_finite);
    let valid = match row.key.as_str() {
        "global_buff_layer" => match key.as_str() {
            "rogue_1_encore_relic_c01" | "rogue_2_relic_fight_131" => n("atk") && n("max_hp"),
            "rogue_5_copper_f_14[damage_block]" => n("max_stack_cnt"),
            "rogue_5_character_atk_up[extend_by_candle]" => {
                n("atk") && n("duration") && n("extend_duration")
            }
            "rogue_5_relic_fight_14" => n("atk") || n("max_hp"),
            "rogue_5_character_in_candle_holder_buff[battle_god]" | "rogue6_relic_fight_63" => {
                n("atk")
            }
            "rogue_5_character_in_candle_holder_buff[battle_cost]" => n("cost_value"),
            "rogue_5_character_in_candle_holder_buff[respawn_time]" => n("respawn_time_addition"),
            "rogue_6_enemy_layer_multi" => n("atk") && n("max_hp"),
            "rogue_6_start_3" => n("max_hp") && n("max_cnt"),
            _ => false,
        },
        "global_buff_with_condition" => {
            matches!(bb.text("compare"), Some("LT" | "GE"))
                && n("profession")
                && matches!(
                    key.as_str(),
                    "enemy_max_hp_down" | "enemy_def_down" | "enemy_atk_down"
                )
        }
        "deck_card_buff" => [
            "buildable_type",
            "dont_occupy_deploy_cnt",
            "value",
            "cost_scale",
        ]
        .iter()
        .any(|k| n(k)),
        "misc_add_env_system" => matches!(
            key.as_str(),
            "env_001_storm" | "env_022_ro4dlc2_log_final_deploy"
        ),
        "global_buff_override_blackboard" => {
            bb.text("target").is_some() && bb.text("override_key").is_some() && n("value")
        }
        "enemy_skill_attributedata_assign" => {
            bb.text("skill_name").is_some() && bb.text("key") == Some("sp") && n("value")
        }
        "level_insert_token_inst" | "misc_random_insert_token_card" => {
            bb.text("token_key").is_some_and(|s| !s.is_empty())
        }
        "level_add_enemy_data" => bb.text("enemy_key").is_some(),
        "level_life_point_modify_scale"
        | "layer_level_char_limit_add"
        | "level_init_cost_add_by_layer"
        | "level_init_cost_add_by_squad" => n("value"),
        "char_attribute_add" => n("respawn_time") || n("max_deploy_count"),
        "enemy_attribute_add" => n("mass_level"),
        "layer_char_attribute_final_scaler" => n("respawn_time"),
        "layer_char_attribute_mul" => bb.text("divine_type") == Some("DIVINE") && n("atk"),
        "misc_shuffle_deck_atk" | "misc_shuffle_deck_cost" => true,
        "char_random_target_attribute_random_multi" => {
            n("cnt")
                && n("lower_bound@cost")
                && n("upper_bound@cost")
                && n("lower_bound@respawn_time")
                && n("upper_bound@respawn_time")
        }
        "char_squad_attribute_mul_ex" => n("atk"),
        "char_random_target_attribute"
        | "layer_char_random_target_attribute"
        | "char_specific_target_attribute_cost" => {
            n("cnt")
                && bb
                    .keys()
                    .any(|k| k.starts_with("multiplier@") || k.starts_with("addition@"))
        }
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(format!("{}: literal shape not implemented", row.key))
    }
}
