//! Relic / outer / extra buff rows -> battle effects (C3).
//!
//! The snapshot carries the native `RoguelikeInput` lists:
//! `relicBuffs: List<BattleRoguelikeRelicBuff{relicData{id, buffs}, layer}>`,
//! `outerBuffs: List<RoguelikeBuff{key, blackboard}>`,
//! `extraBuffs: List<RoguelikeTopicExtraBuffData{id, buffs, layer}>`.
//! Every `RoguelikeBuff` is one *row*. Its key is looked up (ToLower) in the
//! rule-spec relic class registry (`RoguelikeBattleManager._RegisterRelicClasses`
//! a key that is not registered creates nothing in battle
//! (`_CreateInternal` logs an error and returns null), which is
//! how out-of-battle keys (rewards, map, shop...) end up with no battle
//! effect. Registered rows compile by class and blackboard *shape* into an
//! [`Effect`]; a shape the class implementation here does not cover is
//! refused for that row, never half-run.
//!
//! Blackboards come in the gamedata form (`[{key, value, valueStr}]`) or the
//! memory-collector form (`{_items, _size}` / `{items}`); `$bad_ptr` /
//! `$bad_list` holes (rogue-collect §4) are treated as missing input.

use crate::attributes::{Attr, FormulaItem};
use crate::buff::SourceKind;
use crate::fp::Fp;
use crate::template::{self, Program};
use serde_json::Value;

// ------------------------------------------------------------ blackboard ---

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bb {
    pub items: Vec<(String, f64, Option<String>)>,
}

fn is_bad(v: &Value) -> bool {
    v.get("$bad_ptr").is_some() || v.get("$bad_list").is_some()
}

impl Bb {
    pub fn parse(v: &Value) -> Result<Bb, String> {
        if v.is_null() {
            return Ok(Bb::default());
        }
        if is_bad(v) {
            return Err("blackboard $bad_ptr".into());
        }
        let list: Vec<Value> = if let Some(a) = v.as_array() {
            a.clone()
        } else if let Some(items) = v.get("_items") {
            let a = items.as_array().cloned().unwrap_or_default();
            let n = v["_size"].as_u64().map(|n| n as usize).unwrap_or(a.len());
            a.into_iter().take(n).collect()
        } else if let Some(items) = v.get("items") {
            if is_bad(items) {
                return Err("blackboard items $bad_list".into());
            }
            items.as_array().cloned().unwrap_or_default()
        } else if let Some(o) = v.as_object() {
            // plain map {key: number | string}
            return Ok(Bb {
                items: o
                    .iter()
                    .filter(|(k, _)| !k.starts_with('$'))
                    .map(|(k, x)| (k.clone(), x.as_f64().unwrap_or(0.0), x.as_str().map(str::to_string)))
                    .collect(),
            });
        } else {
            return Err(format!("blackboard of unknown shape: {v}"));
        };
        let mut items = Vec::new();
        for it in list {
            if it.is_null() || is_bad(&it) {
                continue;
            }
            let Some(k) = it["key"].as_str() else { continue };
            items.push((k.to_string(), it["value"].as_f64().unwrap_or(0.0), it["valueStr"].as_str().map(str::to_string)));
        }
        Ok(Bb { items })
    }

    fn norm(k: &str) -> String {
        k.trim().to_ascii_lowercase()
    }

    pub fn num(&self, k: &str) -> Option<f64> {
        let k = Bb::norm(k);
        self.items.iter().find(|i| Bb::norm(&i.0) == k).map(|i| i.1)
    }

    pub fn text(&self, k: &str) -> Option<&str> {
        let k = Bb::norm(k);
        self.items.iter().find(|i| Bb::norm(&i.0) == k).and_then(|i| i.2.as_deref())
    }

    pub fn keys(&self) -> impl Iterator<Item = String> + '_ {
        self.items.iter().map(|i| Bb::norm(&i.0))
    }

    pub fn to_json(&self) -> Value {
        Value::Array(self.items.iter().map(|(k, v, s)| serde_json::json!({"key": k, "value": v, "valueStr": s})).collect())
    }

    /// Blackboard.AddBlackboard[BaseOne]Strictly/84:55-96.
    /// Only existing numeric destinations participate; missing incoming
    /// keys and string-valued incoming pairs leave the destination intact.
    fn add_strictly(&mut self, other: &Bb, base_one: bool) {
        for (key, value, text) in &mut self.items {
            if text.as_deref().is_some_and(|s| !s.is_empty()) { continue; }
            let Some((_, add, incoming_text)) = other.items.iter().find(|(k, _, _)| Self::norm(k) == Self::norm(key)) else { continue; };
            if incoming_text.as_deref().is_some_and(|s| !s.is_empty()) { continue; }
            // Native Blackboard stores float and rounds after each operation.
            let sum = *value as f32 + *add as f32;
            *value = (if base_one { sum - 1.0 } else { sum }) as f64;
            *text = None;
        }
    }
}

// ------------------------------------------------------------------ rows ---

#[derive(Clone, Debug)]
pub struct Row {
    pub source: SourceKind,
    /// Relic id / extra-buff id / "outer".
    pub owner: String,
    pub key: String,
    pub bb: Bb,
    pub layer: i64,
}

/// Relic Preprocess builds GlobalBuffData before any global prefab is bound.
/// GBuffStack / BaseOne merge into the first existing exact
/// data key, including one created by GBuffNormal; normal rows always append.
/// Keep every input row for the relic event, but bind only the surviving data.
pub(crate) fn preprocess_globals(rows: Vec<Row>) -> (Vec<Row>, Vec<Option<usize>>) {
    let enabled=vec![true;rows.len()];preprocess_globals_enabled(rows,&enabled)
}
pub(crate) fn preprocess_globals_enabled(mut rows: Vec<Row>,enabled:&[bool]) -> (Vec<Row>, Vec<Option<usize>>) {
    // [STUB GBuffOverrideBlackboard] Rewrite the named destination board before binding it.
    let overrides:Vec<_>=rows.iter().enumerate().filter(|(i,r)|enabled[*i]&&r.key=="global_buff_override_blackboard").filter_map(|(_,r)|Some((r.bb.text("target")?.to_string(),r.bb.text("override_key")?.to_string(),r.bb.num("value")?))).collect();
    for (target,key,value) in overrides{for row in &mut rows{if row.bb.text("key")==Some(target.as_str()){if let Some(item)=row.bb.items.iter_mut().find(|i|i.0==key){item.1=value;}else{row.bb.items.push((key.clone(),value,None));}}}}
    let mut globals: Vec<(String, usize)> = Vec::new();
    let mut merged = vec![None; rows.len()];
    for i in 0..rows.len() {
        if !enabled[i]{continue}
        let class = native_class(&rows[i].key);
        if !matches!(class, Some("GBuffNormal" | "GBuffStack" | "GBuffStackBaseOne")) { continue; }
        let Some(key) = rows[i].bb.text("key").map(str::to_string) else { continue; };
        if class != Some("GBuffNormal") {
            if let Some((_, dst)) = globals.iter().find(|(k, _)| *k == key) {
                let incoming = rows[i].bb.clone();
                rows[*dst].bb.add_strictly(&incoming, class == Some("GBuffStackBaseOne"));
                merged[i] = Some(*dst);
                continue;
            }
        }
        globals.push((key, i));
    }
    (rows, merged)
}

/// A row that could not be read (collector holes).
#[derive(Clone, Debug)]
pub struct Missing {
    pub source: SourceKind,
    pub owner: String,
    pub key: String,
    pub why: String,
}

fn buff_rows(source: SourceKind, owner: &str, buffs: &Value, layer: i64, out: &mut Vec<Row>, missing: &mut Vec<Missing>) {
    if is_bad(buffs) {
        missing.push(Missing { source, owner: owner.into(), key: String::new(), why: "buffs $bad_ptr".into() });
        return;
    }
    if buffs.is_null() && source != SourceKind::Outer {
        missing.push(Missing { source, owner: owner.into(), key: String::new(), why: "buffs field missing".into() });
        return;
    }
    for b in buffs.as_array().into_iter().flatten() {
        let Some(key) = b["key"].as_str() else {
            if !b.is_null() {
                missing.push(Missing { source, owner: owner.into(), key: String::new(), why: "key missing".into() });
            }
            continue;
        };
        // // call GetInt(value), not a missing-field zero.
        {}
        match Bb::parse(&b["blackboard"]) {
            Ok(mut bb) => {
                // [STUB GBuffWithLayer] Carry the ordinary run-data counter
                // destination alongside its combat row, without duplicating IDs.
                if key=="global_buff_layer"{
                    for sibling in buffs.as_array().into_iter().flatten().filter(|b|b["key"]=="layer_after_battle_data"){
                        if let Ok(board)=Bb::parse(&sibling["blackboard"]){if let Some(suffix)=board.text("suffix"){bb.items.push(("run_counter".into(),0.,Some(suffix.into())));}}
                    }
                }
                out.push(Row { source, owner: owner.into(), key: key.to_string(), bb, layer });
            },
            Err(e) => missing.push(Missing { source, owner: owner.into(), key: key.into(), why: e }),
        }
    }
}

pub fn rows(relic_buffs: &[Value], outer_buffs: &[Value], extra_buffs: &[Value]) -> (Vec<Row>, Vec<Missing>) {
    let mut out = Vec::new();
    let mut missing = Vec::new();
    for r in relic_buffs {
        if r.is_null() {
            continue;
        }
        if is_bad(r) {
            missing.push(Missing { source: SourceKind::Relic, owner: String::new(), key: String::new(), why: "relic $bad_ptr".into() });
            continue;
        }
        let rd = if r.get("relicData").is_some() { &r["relicData"] } else { r };
        let id = rd["id"].as_str().unwrap_or("?").to_string();
        let layer = r["layer"].as_i64().unwrap_or(0);
        buff_rows(SourceKind::Relic, &id, &rd["buffs"], layer, &mut out, &mut missing);
    }
    let outer = Value::Array(outer_buffs.to_vec());
    buff_rows(SourceKind::Outer, "outer", &outer, 0, &mut out, &mut missing);
    for x in extra_buffs {
        if x.is_null() {
            continue;
        }
        let id = x["id"].as_str().unwrap_or("?").to_string();
        let layer = x["layer"].as_i64().unwrap_or(0);
        buff_rows(SourceKind::Extra, &id, &x["buffs"], layer, &mut out, &mut missing);
    }
    (out, missing)
}

// -------------------------------------------------------------- registry ---

/// rule-spec relic class registry (key, native class).
pub const REGISTRY81: &[(&str, &str)] = &[
    ("char_attribute_add", "CAttributeAdd"),
    ("char_attribute_mul", "CAttributeMul"),
    ("char_attribute_final_scaler", "CAttributeFinalScaler"),
    ("char_ability_new", "CDynamicAbilityNew"),
    ("char_ability_new_at_root", "CDynamicAbilityNewAtRoot"),
    ("char_skill_cost_mul", "CSkillCostMul"),
    ("char_squad_attribute_mul", "CSquadAttributeMul"),
    ("char_squad_attribute_add", "CSquadAttributeAdd"),
    ("char_squad_attribute_mul_ex", "CSquadAttributeMulEx"),
    ("char_squad_attribute_add_ex", "CSquadAttributeAddEx"),
    ("char_random_target_attribute", "CRandomTargetAttribute"),
    ("char_specific_target_attribute_cost", "CSpecificTargetAttributeCost"),
    ("char_random_target_attribute_random_multi", "CRandomTargetAttributeRandomMulti"),
    ("layer_char_attribute_add", "CAttributeAddByLayer"),
    ("layer_char_attribute_mul", "CAttributeMulByLayer"),
    ("layer_char_attribute_mul_by_prob", "CAttributeMulByProb"),
    ("layer_char_attribute_final_scaler", "CAttributeFinalScalerByLayer"),
    ("layer_char_random_target_attribute", "CRandomTargetAttributeByLayer"),
    ("char_shared_data", "CSharedData"),
    ("char_cost_add", "CCostAdd"),
    ("level_char_limit_add", "LCharacterLimitAdd"),
    ("layer_level_char_limit_add", "LCharacterLimitAddByLayer"),
    ("level_init_cost_add", "LInitCostAdd"),
    ("level_init_cost_add_by_layer", "LInitCostAddByLayer"),
    ("level_init_cost_add_by_squad", "LInitCostAddBySquad"),
    ("level_max_cost_set", "LMaxCostSet"),
    ("level_max_cost_add", "LMaxCostAdd"),
    ("level_life_point_add", "LMaxLifePointAdd"),
    ("level_life_point_modify_add", "LLifePointModifyAddition"),
    ("level_life_point_modify_scale", "LLifePointModifyScale"),
    ("level_hidden_group_enable", "LHiddenGroupEnable"),
    ("level_hidden_group_enable_layer", "LHiddenGroupEnableByLayer"),
    ("level_hidden_group_disable", "LHiddenGroupDisable"),
    ("level_cost_increase_time_mul", "LCostIncreaseTimeMul"),
    ("level_insert_token_inst", "LInsertTokenInst"),
    ("level_add_enemy_data", "LAddEnemyData"),
    ("enemy_attribute_add", "EAttributeAdd"),
    ("enemy_attribute_mul", "EAttributeMul"),
    ("enemy_ability_new", "EDynamicAbilityNew"),
    ("enemy_talent_blackboard_assign", "ETalentBlackboardAssign"),
    ("enemy_skill_blackboard_assign", "ESkillBlackboardAssign"),
    ("enemy_skill_attributedata_assign", "ESkillAttributeDataAssign"),
    ("global_buff_normal", "GBuffNormal"),
    ("global_buff_stack", "GBuffStack"),
    ("global_buff_stack_base_one", "GBuffStackBaseOne"),
    ("global_buff_layer", "GBuffWithLayer"),
    ("global_buff_override_blackboard", "GBuffOverrideBlackboard"),
    ("global_buff_with_condition", "GBuffWithCondition"),
    ("deck_card_buff", "DCardBuff"),
    ("deck_mutation_effect", "DMutationEffectBuff"),
    ("roguelike_character_in_candle", "DCandleEffectBuff"),
    ("misc_shuffle_deck_cost", "MShuffleDeckCost"),
    ("misc_shuffle_deck_atk", "MShuffleCharAtk"),
    ("misc_insert_token_card", "MInsertTokenCard"),
    ("misc_random_insert_token_card", "MRandomInsertTokenCard"),
    ("misc_rogue_message_list", "MMessageList"),
    ("misc_add_env_system", "MAddEvnSystem"),
];

pub fn native_class(key: &str) -> Option<&'static str> {
    let k = key.to_ascii_lowercase();
    REGISTRY81.iter().find(|(r, _)| *r == k).map(|(_, c)| *c)
}

// ------------------------------------------------------------- selectors ---

/// `BasicRelic.RelicTargetSelector` fields read off the row blackboard
/// (`selector.*`). None = no constraint.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selector {
    pub profession: Option<Vec<String>>,
    pub sub_profession: Option<Vec<String>>,
    /// Some(true) melee, Some(false) ranged.
    pub melee: Option<bool>,
    pub chars: Option<Vec<String>>,
    pub enemies: Option<Vec<String>>,
    pub enemy_exclude: Vec<String>,
    /// enemy levelType: 0 NORMAL, 1 ELITE, 2 BOSS.
    pub enemy_level: Option<Vec<i64>>,
    /// Some(true) ally only, Some(false) enemy only.
    pub ally: Option<bool>,
    pub tags: Option<Vec<String>>,
    pub boss: Option<bool>,
}

fn split(s: &str) -> Vec<String> {
    s.split('|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
}

impl Selector {
    /// Parse `selector.*` keys; Err for selectors C3 does not evaluate.
    pub fn parse(bb: &Bb) -> Result<Selector, String> {
        let mut s = Selector::default();
        for (k, _, v) in &bb.items {
            let k = Bb::norm(k);
            let Some(field) = k.strip_prefix("selector.") else { continue };
            let v = v.as_deref().unwrap_or("").trim();
            match field {
                "profession" => s.profession = Some(split(v).into_iter().map(|p| p.to_ascii_uppercase()).collect()),
                "sub_profession" => s.sub_profession = Some(split(v).into_iter().map(|p| p.to_ascii_lowercase()).collect()),
                "buildable" => {
                    s.melee = Some(match v.to_ascii_lowercase().as_str() {
                        "melee" => true,
                        "ranged" => false,
                        other => return Err(format!("selector.buildable {other}")),
                    })
                }
                "char" => s.chars = Some(split(v)),
                "enemy" => s.enemies = Some(split(v)),
                "enemy_exclude" => s.enemy_exclude = split(v),
                "enemy_level_type" => {
                    let mut l = Vec::new();
                    for x in split(v) {
                        l.push(match x.as_str() {
                            "NORMAL" => 0,
                            "ELITE" => 1,
                            "BOSS" => 2,
                            other => return Err(format!("selector.enemy_level_type {other}")),
                        });
                    }
                    s.enemy_level = Some(l);
                }
                "tag"=>s.tags=Some(split(v).into_iter().map(|v|v.to_ascii_lowercase()).collect()),
                "boss_option"=>s.boss=Some(match v.to_ascii_lowercase().as_str(){"boss"=>true,"not_boss"=>false,_=>return Err(format!("selector.boss_option {v}"))}),
                "side" => {
                    s.ally = Some(match v.to_ascii_lowercase().as_str() {
                        "ally" => true,
                        "enemy" => false,
                        other => return Err(format!("selector.side {other}")),
                    })
                }
                other => return Err(format!("selector.{other} not evaluated")),
            }
        }
        Ok(s)
    }

    pub fn char_ok_template(&self,t:&crate::data::OperatorTemplate)->bool { self.char_ok_with_extra(&t.char_id,&t.profession,&t.sub_profession,t.melee,&t.relic_extra_professions) }
    pub fn char_ok_with_extra(&self,id:&str,profession:&str,sub:&str,melee:bool,extra:&std::collections::BTreeSet<String>)->bool { self.char_ok(id,profession,sub,melee)||!matches!(profession,"TOKEN"|"TRAP")&&extra.iter().any(|p|self.char_ok(id,p,sub,melee)) }
    pub fn char_ok(&self, char_id: &str, profession: &str, sub_profession: &str, melee: bool) -> bool {
        if self.ally == Some(false) || self.tags.is_some() || self.boss.is_some() {
            return false;
        }
        self.profession.as_ref().map(|l| l.iter().any(|p| p == profession)).unwrap_or(true)
            && self.sub_profession.as_ref().map(|l| l.iter().any(|p| p == sub_profession)).unwrap_or(true)
            && self.melee.map(|m| m == melee).unwrap_or(true)
            && self.chars.as_ref().map(|l| l.iter().any(|c| c == char_id)).unwrap_or(true)
    }

    pub fn enemy_ok(&self, enemy_id:&str, level_type:i64)->bool {self.tags.is_none()&&self.enemy_ok_tagged(enemy_id,level_type,&[])}
    pub fn enemy_ok_tagged(&self,enemy_id:&str,level_type:i64,tags:&[String])->bool {
        self.ally!=Some(true)
            && self.boss.is_none_or(|boss|boss==(level_type==2))
            && self.tags.as_ref().is_none_or(|wanted|wanted.iter().any(|w|tags.iter().any(|t|t.eq_ignore_ascii_case(w))))
            && self.enemies.as_ref().is_none_or(|l|l.iter().any(|e|e==enemy_id))
            && self.chars.as_ref().is_none_or(|l|l.iter().any(|e|e==enemy_id))
            && !self.enemy_exclude.iter().any(|e|e==enemy_id)
            && self.enemy_level.as_ref().is_none_or(|l|l.contains(&level_type))
    }

}

// --------------------------------------------------------------- effects ---

#[derive(Clone, Debug, PartialEq)]
pub enum LevelEffect {
    CharLimitAdd(i64),
    InitCostAdd(i64),
    MaxCostAdd { value: i64, ceil: Option<i64> },
    LifePointAdd(i64),
    CostIncreaseTimeMul(Fp),
    HiddenGroupEnable(String),
    HiddenGroupDisable(String),
}

impl LevelEffect {
    pub fn field(&self) -> &'static str {
        match self {
            LevelEffect::CharLimitAdd(_) => "character_limit",
            LevelEffect::InitCostAdd(_) => "initial_cost",
            LevelEffect::MaxCostAdd { .. } => "max_cost",
            LevelEffect::LifePointAdd(_) => "life_point",
            LevelEffect::CostIncreaseTimeMul(_) => "cost_increase_time",
            LevelEffect::HiddenGroupEnable(_) | LevelEffect::HiddenGroupDisable(_) => "hidden_groups",
        }
    }
}

/// One buff of a global-buff prefab, bound to the row blackboard.
#[derive(Clone, Debug, PartialEq)]
pub struct GlobalBuff {
    pub buff_key: String,
    pub life: Option<Fp>,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub program: Program,
    pub override_type: i64,
    pub override_key: String,
    pub disable_override: bool,
    pub max_stack: i64,
    /// C19 (`1`): the template as a node-interpreter graph
    /// (`nodes.rs`) when the interpreter covers its kinds and the C3 subset
    /// does not bind it (e.g. `rogue_3_atk_speed_boost[when_take_dmg]`:
    /// ON_APPLIED_MODIFIER IsDamage -> CreateBuff).
    pub graph: Option<std::sync::Arc<crate::nodes::Graph>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Pre-battle attribute data of matching operators
    /// (`BasicCharacterRelic.Preprocess` -> `_ApplyFinalAttributes`).
    /// `cost` rewrites the deploy cost the same way, `respawn` the card's
    /// respawnTime (both deploy-card AttributesData fields, folded once with
    /// the other rows' terms); `inert` lists data fields nothing in M1 reads.
    CharAttr { sel: Selector, mods: Vec<(Attr, FormulaItem, Fp)>, cost: Vec<(FormulaItem, Fp)>, respawn: Vec<(FormulaItem, Fp)>, inert: Vec<String> },
    /// Same, value x the number of squad members the selector matches.
    SquadAttr { sel: Selector, mods: Vec<(Attr, FormulaItem, Fp)> },
    /// Pre-battle attribute data of matching enemies (`PreprocessEnemy`).
    EnemyAttr { sel: Selector, mods: Vec<(Attr, FormulaItem, Fp)> },
    Level(LevelEffect),
    /// Skill SP cost x scale for matching operators.
    SkillCostMul { sel: Selector, scale: Fp },
    /// A global-buff prefab on every matching unit of one side.
    Global { sub_key: String, ally: bool, sel: Selector, profession_mask: Option<u32>, buffs: Vec<GlobalBuff> },
    /// Review round 3: MInsertTokenCard.OnInit -- a token card
    /// added to `battlePlayerData.tokens` (Prep::token_cards). `key` None:
    /// no `token_key`, nothing inserted (_TryAddCntIfAlreadyExist
    ///  returns true).
    TokenCard(TokenCard),
    Remaining(crate::relic_remaining::Plan),
    DynamicAbility(crate::relic_dynamic_abilities::Plan),
    Spatial(crate::relic_global_remaining_spatial::Plan),
    RemainingHost { key:String,bb:Bb,sel:Selector },
}

/// Review round 3: one token card of `battlePlayerData.tokens`, as
/// BattleDataConverter.CreateTokenData builds it from the relic
/// blackboard: the AdvancedCharacterInst read off the blackboard (token id
/// `token_key`, `level`, `skill`) and `cnt` (+0xa4) =
/// GetIntOrDefault("cnt", 1).
#[derive(Clone, Debug, PartialEq)]
pub struct TokenCard {
    pub key: Option<String>,
    pub level: Option<i64>,
    pub skill: Option<i64>,
    pub cnt: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Resolution {
    Applied(Effect),
    /// Key not in the rule-spec registry: no battle object is created.
    NoBattleClass,
    Refused(String),
}

impl Resolution {
    pub fn name(&self) -> &'static str {
        match self {
            Resolution::Applied(_) => "applied",
            Resolution::NoBattleClass => "no_battle_class",
            Resolution::Refused(_) => "refused",
        }
    }
}

/// Attribute keys of a pre-battle attribute class. `cost` / `respawn_time`
/// are separate (deploy-card data); anything else refuses.
#[allow(clippy::type_complexity)]
fn attr_rows(bb: &Bb, item: FormulaItem, scale: f64, allow_card: bool) -> Result<(Vec<(Attr, FormulaItem, Fp)>, Vec<(FormulaItem, Fp)>, Vec<(FormulaItem, Fp)>, Vec<String>), String> {
    let mut mods = Vec::new();
    let mut cost = Vec::new();
    let mut respawn = Vec::new();
    let inert = Vec::new();
    for (k, v, _) in &bb.items {
        let k = Bb::norm(k);
        if k=="trig_type" || k.starts_with("validator.") || k.starts_with("selector.") || k == "stack_by_res" || k == "stack_by_res_cnt" || k=="condition_key" || k=="condition_value" || k=="prob" {
            continue;
        }
        // CAttributeFinalScaler -> ApplyFinalScalers:
        // ProcessFinalScaler runs before every consumer receives this value.
        let value = Fp::from_data(v * scale);
        let value = if item == FormulaItem::BaseFinalScaler {
            crate::attributes::process_final_scaler(value)
        } else { value };
        if allow_card && k == "cost" {
            // Pre-battle AttributesData is written once, before battle buffs.
            cost.push((item, value));
        } else if let Some(a) = Attr::from_bb_key(&k).filter(|a| *a != Attr::Cost) {
            mods.push((a, item, value));
        } else if allow_card && k == "respawn_time" {
            // `_ApplyFinalAttributes` folds respawnTime as it folds cost (line C C52: it was left inert, so a
            // relic's respawn multiplier / final scaler never reached the card)
            respawn.push((item, value));
        } else {
            return Err(format!("attribute {k} not executed"));
        }
    }
    Ok((mods, cost, respawn, inert))
}

fn global(sub_key: &str, bb: &Bb, sel: Selector) -> Result<Effect, String> {
    {}
    // The extracted GlobalBuff prefabs are keyed by their lower-case asset
    // names while relic blackboards spell the key in mixed case
    // (rogue_3_rangedATKUp); the level path looks them up the same way
    // (level_globals: `prefabs.get(&key.to_ascii_lowercase)`).
    let key=sub_key.to_ascii_lowercase();
    crate::relic_global_remaining_events::validate(&key,bb)?;
    if crate::relic_global_remaining_events::host_supports(&key){return Ok(Effect::RemainingHost{key,bb:bb.clone(),sel});}
    let p = template::prefabs().globals.get(&sub_key.to_ascii_lowercase()).ok_or_else(|| format!("global buff prefab {sub_key} not found"))?;
    if let Some(plan)=crate::relic_global_remaining_spatial::plan(sub_key,bb,sel.clone()){crate::relic_global_remaining_spatial::validate(&plan)?;return Ok(Effect::Spatial(plan));}
    if p.classes.iter().any(|c| c != "GlobalBuff") {
        return Err(format!("global buff {sub_key}: component {}", p.classes.join(",")));
    }
    let part = match p.parts.as_slice() {
        [one] => one,
        _ => return Err(format!("global buff {sub_key}: {} GlobalBuff parts", p.parts.len())),
    };
    let ally = match part.target_side {
        1 => true,
        2 => false,
        s => return Err(format!("global buff {sub_key}: targetSide {s}")),
    };
    let look = |k: &str| bb.num(k);
    let mut buffs = Vec::new();
    for b in &part.buffs {
        if b.abnormal > 0 && key!="enemy_damage_resistance[inf]" {
            return Err(format!("global buff {sub_key}: abnormal flags"));
        }
        if !matches!(b.life_type,1|2) {
            return Err(format!("global buff {sub_key}: lifeTimeType {}", b.life_type));
        }
        let life=if b.life_type==1{Some(Fp::from_data(bb.num("duration").or_else(||bb.num("pair_duration")).unwrap_or(b.life)))}else{None};
        let mods = match crate::relic_global_remaining::bind_mods(sub_key, b, bb)? { Some(mods) => mods, None => template::bind_mods(b, &look)? };
        let (program, graph) = if let Some(g) = crate::relic_global_remaining_events::compile(&key, bb).or(crate::relic_global_remaining::compile(sub_key, bb)?) { (Vec::new(), Some(g)) } else { match template::compile_template(&b.template, &look) {
            Ok(p) => (p, None),
            Err(e) => {
                let event_graph = crate::relic_buff_lifecycle::compile(&b.template,bb)?
                    .or(crate::relic_buff_damage::compile(&b.template,bb)?)
                    .or(crate::relic_buff_events::compile(sub_key, &b.template, &b.buff_key, bb, ally)?);
                (Vec::new(), Some(event_graph.or_else(|| global_graph(b, bb, ally)).ok_or(e)?))
            },
        }
        };
        // Review round 3: a buff on the `empty` template with no modifier is
        // a marker -- the native GlobalBuff still adds it (stack count and
        // ContainsBuff readers see it); anything else that compiles to
        // nothing refuses.
        if mods.is_empty() && program.is_empty() && graph.is_none() && b.template != "empty" {
            return Err(format!("global buff {sub_key}: buff {} does nothing executable", b.buff_key));
        }
        buffs.push(GlobalBuff {
            buff_key: b.buff_key.clone(),
            life,
            mods,
            program,
            override_type: b.override_type,
            override_key: b.override_key.clone(),
            disable_override: b.disable_override,
            max_stack: b.max_stack,
            graph,
        });
    }
    if buffs.is_empty() {
        return Err(format!("global buff {sub_key}: no buffs"));
    }
    Ok(Effect::Global { sub_key: sub_key.to_string(), ally, sel, profession_mask: part.profession_mask, buffs })
}

/// C19 (`1`): a global-buff template the C3 subset refuses, as a
/// node-interpreter graph bound against the relic blackboard (the GlobalBuff
/// passes the row's blackboard to its buffs: `GBuffNormal.Preprocess`
/// ). None: the switch is off, the template is not extracted, or
/// a kind / event / option is outside the interpreter (the C3 refusal text
/// stays).
fn global_graph(b: &template::PrefabBuff, bb: &Bb, ally: bool) -> Option<std::sync::Arc<crate::nodes::Graph>> {
    let key = b.template.as_str();
    let body = template::prefabs().templates.get(key)?;
    let mut kinds = Vec::new();
    crate::prefab::node_kinds(&body["eventToActions"], &mut kinds);
    if !crate::nodes::covers(&kinds) {
        return None;
    }
    let look = |k: &str| bb.num(k);
    let look_str = |k: &str| bb.text(k).map(str::to_string);
    let mut g = crate::nodes::with_owner_side(!ally, || crate::nodes::compile(key, body, &look, &look_str)).ok()?;
    if g.events.is_empty() {
        return None;
    }
    // ON_BUFF_TRIGGER runs on the BuffData's own clock (Buff.OnTick: triggerLifeType / triggerInterval, the
    // blackboard `interval` overriding a negative interval -- component::trigger_timing); a buff without a
    // periodic clock cannot run it.
    if g.ops(crate::nodes::Ev::BuffTrigger).is_some() {
        let data = crate::prefab::PrefabBuff { trigger: b.trigger, ..Default::default() };
        g.trigger = Some(crate::component::trigger_timing(&data, &look).ok()??);
        g.trigger_count = crate::component::trigger_count(&data, &look).ok()?;
    }
    Some(std::sync::Arc::new(g))
}

/// Compile one row (context-free: which units match is decided in battle).
pub fn compile(row: &Row) -> Resolution {
    let Some(class) = native_class(&row.key) else { return Resolution::NoBattleClass };
    match compile_class(class, row) {
        Ok(e) => Resolution::Applied(e),
        Err(e) => Resolution::Refused(format!("{class}: {e}")),
    }
}

// Preserve missing transport values before the historical Bb parser folds them.
fn int_transport(v:&Value,key:&str)->Result<(),String>{
    let source=if let Some(a)=v.as_array(){a.iter().find(|x|x["key"].as_str().is_some_and(|k|Bb::norm(k)==key)).and_then(|x|x.get("value"))}
        else if let Some(a)=v.get("_items").or_else(||v.get("items")).and_then(Value::as_array){
            let n=v["_size"].as_u64().map(|n|n as usize).unwrap_or(a.len());
            a.iter().take(n).find(|x|x["key"].as_str().is_some_and(|k|Bb::norm(k)==key)).and_then(|x|x.get("value"))
        }else{v.as_object().and_then(|o|o.iter().find(|(k,_)|Bb::norm(k)==key).map(|(_,v)|v))};
    source.and_then(Value::as_f64).ok_or_else(||format!("blackboard {key}: numeric source missing"))?;Ok(())
}
fn int(bb: &Bb, k: &str) -> Result<i64, String> {
    let v=bb.num(k).ok_or_else(||format!("blackboard {k} missing"))?;
    {Ok(v.round() as i64)}
}

fn compile_class(class: &str, row: &Row) -> Result<Effect, String> {
    let bb = &row.bb;
    crate::relic_global_remaining_conditions::validate(bb)?;
    let sel = Selector::parse(bb)?;
    if class=="EDynamicAbilityNew" {
        // [STUB EDynamicAbilityNew] An ordinary enemy Buff graph owns the
        // periodic callback; all spawning, damage and removal use existing Hosts.
        let key=bb.text("key").ok_or("enemy ability key missing")?.to_ascii_lowercase();
        if key!="take_damage_via_max_hp_blocked[magic]"{return Err(format!("enemy ability {key} not implemented"));}
        crate::relic_global_remaining_events::validate(&key,bb)?;
        let graph=crate::relic_global_remaining_events::compile(&key,bb).ok_or("enemy ability event graph missing")?;
        return Ok(Effect::Global{sub_key:key.clone(),ally:false,sel,profession_mask:None,buffs:vec![GlobalBuff{buff_key:key.clone(),life:None,mods:vec![],program:vec![],override_type:0,override_key:key,disable_override:true,max_stack:1,graph:Some(graph)}]});
    }
    if matches!(class,"CAttributeAdd"|"CAttributeMulByLayer"|"EAttributeAdd") && ["max_deploy_count","mass_level","respawn_time","divine_type"].iter().any(|k|bb.num(k).is_some()) {return Ok(Effect::Remaining(crate::relic_remaining::compile(row)?));}
    let layer = row.layer as f64;
    let only = |allowed: &[&str]| -> Result<(), String> {
        for k in bb.keys() {
            if !allowed.contains(&k.as_str()) && !k.starts_with("selector.") && k!="trig_type" && !k.starts_with("validator.") {
                return Err(format!("blackboard key {k} not evaluated"));
            }
        }
        Ok(())
    };
    Ok(match class {
        "GBuffWithLayer" | "GBuffWithCondition" | "CAttributeFinalScalerByLayer" | "LCharacterLimitAddByLayer" | "LInitCostAddByLayer" | "LInitCostAddBySquad" | "LLifePointModifyScale" | "GBuffOverrideBlackboard" | "MAddEvnSystem" | "EDynamicAbilityNew" | "ESkillAttributeDataAssign" | "LAddEnemyData" | "LInsertTokenInst" | "MRandomInsertTokenCard" | "DCardBuff" | "CRandomTargetAttribute" | "CRandomTargetAttributeByLayer" | "CRandomTargetAttributeRandomMulti" | "CSpecificTargetAttributeCost" | "CSquadAttributeMulEx" | "MShuffleDeckCost" | "MShuffleCharAtk" => Effect::Remaining(crate::relic_remaining::compile(row)?),
        "CDynamicAbilityNewAtRoot" => Effect::DynamicAbility(crate::relic_dynamic_abilities::compile_root(bb)?),
        "CDynamicAbilityNew" => Effect::DynamicAbility(crate::relic_dynamic_abilities::compile(bb)?),
        "CAttributeAdd" | "CAttributeMul" | "CAttributeFinalScaler" | "CAttributeAddByLayer" | "CAttributeMulByLayer" => {
            let item = match class {
                "CAttributeAdd" | "CAttributeAddByLayer" => FormulaItem::BaseAddition,
                "CAttributeMul" | "CAttributeMulByLayer" => FormulaItem::BaseMultiplier,
                _ => FormulaItem::BaseFinalScaler,
            };
            // `ApplyAdditionsToAttribute(relic, inOut, scale)`: CAttributeAdd
            // passes 1; the ByLayer classes scale by the stack layer.
            let scale = if class.ends_with("ByLayer") { layer } else { 1.0 };
            let (mods, cost, respawn, inert) = attr_rows(bb, item, scale, true)?;
            if mods.is_empty() && cost.is_empty() && respawn.is_empty() && inert.is_empty() {
                return Err("no attribute keys".into());
            }
            Effect::CharAttr { sel, mods, cost, respawn, inert }
        }
        "CSquadAttributeMul" | "CSquadAttributeAdd" => {
            let item = if class == "CSquadAttributeMul" { FormulaItem::BaseMultiplier } else { FormulaItem::BaseAddition };
            let (mods, cost, _, inert) = attr_rows(bb, item, 1.0, false)?;
            if mods.is_empty() || !cost.is_empty() || !inert.is_empty() {
                return Err("no attribute keys".into());
            }
            Effect::SquadAttr { sel, mods }
        }
        "EAttributeAdd" | "EAttributeMul" => {
            let item = if class == "EAttributeAdd" { FormulaItem::BaseAddition } else { FormulaItem::BaseMultiplier };
            let (mods, _, _, _) = attr_rows(bb, item, 1.0, false)?;
            if mods.is_empty() {
                return Err("no attribute keys".into());
            }
            Effect::EnemyAttr { sel, mods }
        }
        "CSkillCostMul" => {
            only(&["scale"])?;
            Effect::SkillCostMul { sel, scale: Fp::from_data(bb.num("scale").ok_or("blackboard scale missing")?) }
        }
        "LCharacterLimitAdd" => {
            only(&["value"])?;
            Effect::Level(LevelEffect::CharLimitAdd(int(bb, "value")?))
        }
        "LInitCostAdd" => {
            only(&["value"])?;
            Effect::Level(LevelEffect::InitCostAdd(int(bb, "value")?))
        }
        "LMaxCostAdd" => {
            only(&["max_cost", "max_cost_ceil"])?;
            {
                // Preprocess:58-87: neither write runs unless both
                // TryGetInt calls succeed. Missing is a native no-op branch.
                let get = |key: &str| bb.items.iter().find(|(k, _, _)| Bb::norm(k) == key)
                    .filter(|(_, _, s)| s.as_deref().is_none_or(str::is_empty))
                    .map(|(_, v, _)| (*v as f32).floor() as i32 as i64);
                let pair = get("max_cost").zip(get("max_cost_ceil"));
                Effect::Level(LevelEffect::MaxCostAdd { value: pair.map(|p| p.0).unwrap_or(0), ceil: pair.map(|p| p.1) })
            }
        }
        "LMaxLifePointAdd" => {
            only(&["value"])?;
            Effect::Level(LevelEffect::LifePointAdd(int(bb, "value")?))
        }
        "LCostIncreaseTimeMul" => {
            only(&["scale"])?;
            Effect::Level(LevelEffect::CostIncreaseTimeMul(Fp::from_data(bb.num("scale").ok_or("blackboard scale missing")?)))
        }
        "LHiddenGroupEnable" | "LHiddenGroupDisable" => {
            only(&["key"])?;
            let k = bb.text("key").ok_or("blackboard key missing")?.to_string();
            Effect::Level(if class == "LHiddenGroupEnable" { LevelEffect::HiddenGroupEnable(k) } else { LevelEffect::HiddenGroupDisable(k) })
        }
        "GBuffNormal" | "GBuffStack" | "GBuffStackBaseOne" => {
            let sub = bb.text("key").ok_or("blackboard key missing")?.to_string();
            global(&sub, bb, sel)?
        }
        "MInsertTokenCard" => {
            // OnInit / _TryAddCntIfAlreadyExist /
            // InsertToken; literals "token_key",
            //  "cnt" (resolve_81_literal.py --layout direct-tag).
            only(&["token_key", "level", "skill", "cnt"])?;
            let key = bb.text("token_key").filter(|s| !s.is_empty()).map(str::to_string);
            let opt = |k: &str| bb.num(k).map(|_| int(bb, k)).transpose();
            let cnt = if bb.num("cnt").is_some() { int(bb, "cnt")? } else { 1 };
            Effect::TokenCard(TokenCard { key, level: opt("level")?, skill: opt("skill")?, cnt })
        }
        other => return Err(format!("class {other} not implemented")),
    })
}

/// Census row of one key.
#[derive(Debug, Default, serde::Serialize)]
pub struct KeyCensus {
    pub key: String,
    pub native_class: Option<&'static str>,
    pub rows: usize,
    pub applied: usize,
    pub refused: usize,
    pub refuse_reasons: std::collections::BTreeMap<String, usize>,
}

/// Every relic buff row of every topic in `roguelike_topic_table`.
pub fn table_rows(table: &Value) -> Vec<(String, String, String, Row)> {
    let mut out = Vec::new();
    for (topic, d) in table["details"].as_object().into_iter().flatten() {
        for (id, r) in d["relics"].as_object().into_iter().flatten() {
            let usage = d["items"][id]["usage"].as_str().unwrap_or("").to_string();
            for b in r["buffs"].as_array().into_iter().flatten() {
                let Some(key) = b["key"].as_str() else { continue };
                let Ok(bb) = Bb::parse(&b["blackboard"]) else { continue };
                out.push((topic.clone(), id.clone(), usage.clone(), Row { source: SourceKind::Relic, owner: id.clone(), key: key.to_string(), bb, layer: 1 }));
            }
        }
    }
    out
}

pub fn census(table: &Value) -> Value {
    let mut by: std::collections::BTreeMap<String, KeyCensus> = Default::default();
    for (_, _, _, row) in table_rows(table) {
        let e = by.entry(row.key.clone()).or_insert_with(|| KeyCensus { key: row.key.clone(), native_class: native_class(&row.key), ..Default::default() });
        e.rows += 1;
        match compile(&row) {
            Resolution::Applied(_) => e.applied += 1,
            Resolution::NoBattleClass => {}
            Resolution::Refused(why) => {
                e.refused += 1;
                *e.refuse_reasons.entry(why).or_default() += 1;
            }
        }
    }
    let mut keys: Vec<KeyCensus> = by.into_values().collect();
    keys.sort_by(|a, b| b.rows.cmp(&a.rows).then(a.key.cmp(&b.key)));
    let battle: Vec<&KeyCensus> = keys.iter().filter(|k| k.native_class.is_some()).collect();
    let battle_rows: usize = battle.iter().map(|k| k.rows).sum();
    let applied_rows: usize = battle.iter().map(|k| k.applied).sum();
    let keys_with_applied = battle.iter().filter(|k| k.applied > 0).count();
    let top20: Vec<&&KeyCensus> = battle.iter().take(20).collect();
    serde_json::json!({
        "rows": keys.iter().map(|k| k.rows).sum::<usize>(),
        "keys": keys.len(),
        "battle_keys": battle.len(),
        "battle_rows": battle_rows,
        "battle_rows_applied": applied_rows,
        "battle_rows_applied_ratio": applied_rows as f64 / battle_rows.max(1) as f64,
        "battle_keys_with_applied_rows": keys_with_applied,
        "top20_battle_keys_with_applied_rows": top20.iter().filter(|k| k.applied > 0).count(),
        "by_key": keys,
    })
}

/// outerBuffs / relicBuffs / extraBuffs of collected battle inputs
/// (`battle-input.jsonl`, one RoguelikeInput per line): every key, how many
/// times it appears, and what `compile` does with it.
pub fn outer_census(files: &[String]) -> Value {
    let mut by: std::collections::BTreeMap<(String, String), (usize, std::collections::BTreeMap<String, usize>, Value)> = Default::default();
    let mut missing: std::collections::BTreeMap<String, usize> = Default::default();
    let mut battles = 0usize;
    for f in files {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        for line in text.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
            let input = &v["input"];
            if input.is_null() {
                continue;
            }
            battles += 1;
            let arr = |k: &str| input[k].as_array().cloned().unwrap_or_default();
            let (rows, miss) = rows(&arr("relicBuffs"), &arr("outerBuffs"), &arr("extraBuffs"));
            for m in miss {
                *missing.entry(format!("{}: {}", m.source.name(), m.why)).or_default() += 1;
            }
            for r in rows {
                let res = compile(&r);
                let detail = match &res {
                    Resolution::Applied(_) => "applied".to_string(),
                    Resolution::NoBattleClass => "no_battle_class (key not in the 2.7.81 relic registry)".to_string(),
                    Resolution::Refused(w) => format!("refused: {w}"),
                };
                let e = by.entry((r.source.name().to_string(), r.key.clone())).or_insert_with(|| (0, Default::default(), r.bb.to_json()));
                e.0 += 1;
                *e.1.entry(detail).or_default() += 1;
            }
        }
    }
    let keys: Vec<Value> = by
        .into_iter()
        .map(|((src, key), (n, res, bb))| serde_json::json!({"source": src, "key": key, "native_class": native_class(&key), "rows": n, "results": res, "sample_blackboard": bb}))
        .collect();
    serde_json::json!({"files": files, "battles": battles, "keys": keys, "missing": missing})
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn blackboard_shapes_and_holes() {
        let a = Bb::parse(&json!({"_items": [{"key": "atk", "value": 0.1}, {"key": "def", "value": 0.2}, {"key": null, "value": 0.0}], "_size": 1})).unwrap();
        assert_eq!(a.num("atk"), Some(0.1));
        assert_eq!(a.num("def"), None, "_size cuts the list");
        let b = Bb::parse(&json!({"items": [{"key": "max_hp", "value": 0.03, "valueStr": null}]})).unwrap();
        assert_eq!(b.num("max_hp"), Some(0.03));
        assert!(Bb::parse(&json!({"$bad_ptr": "0x1"})).is_err());
        assert!(Bb::parse(&json!({"items": {"$bad_list": "0x1"}})).is_err());
        let (rows, missing) = rows(&[json!({"relicData": {"id": "r1", "buffs": [{"key": "char_attribute_mul", "blackboard": [{"key": "atk", "value": 0.1}]}]}, "layer": 0})], &[json!({"key": "x", "blackboard": {"$bad_ptr": "0x2"}})], &[]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source, SourceKind::Relic);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].source, SourceKind::Outer);
    }

    fn row(key: &str, bb: serde_json::Value) -> Row {
        Row { source: SourceKind::Relic, owner: "t".into(), key: key.into(), bb: Bb::parse(&bb).unwrap(), layer: 1 }
    }

    #[test]
    fn classes_compile_by_shape() {
        // unregistered key: no battle object (original _CreateInternal)
        assert_eq!(compile(&row("unlock_node", json!([]))), Resolution::NoBattleClass);
        match compile(&row("char_attribute_mul", json!([{"key": "selector.profession", "valueStr": "pioneer|warrior"}, {"key": "atk", "value": 0.08}]))) {
            Resolution::Applied(Effect::CharAttr { sel, mods, .. }) => {
                assert_eq!(mods, vec![(Attr::Atk, FormulaItem::BaseMultiplier, Fp::from_data(0.08))]);
                assert!(sel.char_ok("x", "PIONEER", "", true) && !sel.char_ok("x", "SNIPER", "", false));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(compile(&row("char_attribute_mul", json!([{"key": "trig_type", "valueStr": "TAKE_OUT"}, {"key": "atk", "value": 0.1}]))), Resolution::Applied(_)));
        assert_eq!(compile(&row("level_init_cost_add", json!([{"key": "value", "value": 10.0}]))), Resolution::Applied(Effect::Level(LevelEffect::InitCostAdd(10))));
        // global buff prefab: enemy_max_hp_down -> enemy side, MAX_HP FINAL_SCALER from the blackboard
        match compile(&row("global_buff_normal", json!([{"key": "key", "valueStr": "enemy_max_hp_down"}, {"key": "max_hp", "value": -0.15}]))) {
            Resolution::Applied(Effect::Global { ally, buffs, .. }) => {
                assert!(!ally);
                assert_eq!(buffs[0].mods, vec![(Attr::MaxHp, FormulaItem::FinalScaler, Fp::from_data(-0.15))]);
            }
            other => panic!("{other:?}"),
        }
        // template program: enemy_damage_scale[phy] -> ON_TAKE_DAMAGE DamageScale PHYSICAL
        match compile(&row("global_buff_stack_base_one", json!([{"key": "key", "valueStr": "enemy_damage_scale[phy]"}, {"key": "damage_scale", "value": 1.15}]))) {
            Resolution::Applied(Effect::Global { buffs, .. }) => {
                assert_eq!(buffs[0].program, vec![(crate::template::Trigger::TakeDamage, crate::template::Node::DamageScale { mask: crate::template::DamageMask(0b001), scale: Fp::from_data(1.15) })]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn global_stack_preprocess_merges_first_data_key_with_native_numeric_rules() {
        let normal = row("global_buff_normal", json!({"key":"enemy_max_hp_down","max_hp":0.25,"existing_only":3,"text":"keep","bad_incoming":9}));
        let duplicate = row("global_buff_normal", json!({"key":"enemy_max_hp_down","max_hp":8}));
        let stack = row("global_buff_stack", json!({"key":"enemy_max_hp_down","MAX_HP":0.5,"new_only":99,"text":"replace","bad_incoming":"not_numeric"}));
        let base_one = row("global_buff_stack_base_one", json!({"key":"enemy_max_hp_down","max_hp":1.125}));
        let (rows, merged) = preprocess_globals(vec![normal, duplicate, stack, base_one]);
        assert_eq!(merged, [None,None,Some(0),Some(0)]);
        assert_eq!(rows[0].bb.num("max_hp"),Some(0.875));
        assert_eq!(rows[1].bb.num("max_hp"),Some(8.0),"Normal always creates separate data; stack chooses first match");
        assert_eq!(rows[0].bb.num("existing_only"),Some(3.0));
        assert_eq!(rows[0].bb.num("new_only"),None);
        assert_eq!(rows[0].bb.text("text"),Some("keep"));
        assert_eq!(rows[0].bb.num("bad_incoming"),Some(9.0));
    }

    #[test]
    fn global_stack_preprocess_runs_in_real_battle_before_prefab_binding() {
        let d=crate::c10e_tests::data().expect("gamedata required");
        let mut snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-3","rogue_3");
        snap.roguelike_input.outer_buffs=vec![
            json!({"key":"global_buff_stack_base_one","blackboard":{"key":"enemy_damage_scale[phy]","damage_scale":1.125}}),
            json!({"key":"global_buff_stack_base_one","blackboard":{"key":"enemy_damage_scale[phy]","damage_scale":1.25}}),
        ];
        let native=crate::battle::Battle::new(d,&snap,crate::event::NullSink,false).unwrap();
        let old=crate::battle::Battle::new_with(d,&snap,crate::event::NullSink,false,crate::battle::BattleOpts{..Default::default()}).unwrap();
        let scales=|b:&crate::battle::Battle<crate::event::NullSink>| b.programs.iter().flat_map(|p|p.iter()).filter_map(|(_,n)|match n {crate::template::Node::DamageScale{scale,..}=>Some(*scale),_=>None}).collect::<Vec<_>>();
        assert_eq!(scales(&native),[Fp::from_data(1.375)]);
        // Both public constructors now use the ordinary preprocessing path.
        assert_eq!(scales(&old),[Fp::from_data(1.375)]);
    }

    #[test]
    fn max_cost_preprocess_requires_both_fields_and_keeps_separate_ceiling() {
        let d=crate::c10e_tests::data().expect("gamedata required");
        let base=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-3","rogue_3");
        let original=crate::battle::Battle::new(d,&base,crate::event::NullSink,false).unwrap().level.options.max_cost;
        for (have_cost,have_ceil) in [(false,false),(true,false),(false,true),(true,true)] {
            let mut snap=base.clone();let mut bb=json!({});
            if have_cost {bb["max_cost"]=json!(7.9);}
            if have_ceil {bb["max_cost_ceil"]=json!(12.9);}
            snap.roguelike_input.outer_buffs=vec![json!({"key":"level_max_cost_add","blackboard":bb})];
            let b=crate::battle::Battle::new(d,&snap,crate::event::NullSink,false).unwrap();
            assert_eq!(b.level.options.max_cost, original+if have_cost&&have_ceil {7}else{0});
            assert_eq!(b.max_cost_ceil,if have_cost&&have_ceil {111}else{original});
            assert!(!b.refused.iter().any(|(_,why)|why.contains("LMaxCostAdd")),"missing pair is the original no-op, not a missing implementation");
        }
    }
}
