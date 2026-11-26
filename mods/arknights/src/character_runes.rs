//! Character Rune preprocessing, shared by squad and predefined templates.
//!
//! rule-spec: BasicCharacterRune.PreprocessCharacter verifies the
//! Character, then CAttributesMul.DoPreprocessChar calls
//! Rune.ApplyChangesToAttributesMul -> -> FP multiply
//! callback. This is direct data multiplication, distinct from the
//! Roguelike relic accumulator (1 + sum of multipliers).
use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::attributes::{self, Attr};
use crate::data::OperatorTemplate;
use crate::fp::Fp;

#[derive(Clone, Debug)]
pub struct CharacterMeta {
    pub char_id: String,
    pub profession_mask: u32,
    pub buildable_mask: u32,
}

impl CharacterMeta {
    /// Use the raw character-table position: NONE is zero, not RANGED.
    pub fn from_table(id: &str, character: &Value) -> Result<Self, String> {
        let profession = character["profession"]
            .as_str()
            .ok_or("character profession missing")?;
        let profession_mask = crate::template::profession_bit(profession);
        if profession_mask == 0 {
            return Err(format!(
                "character profession {profession:?} has no native mask"
            ));
        }
        let position = character["position"]
            .as_str()
            .ok_or("character position missing")?;
        let buildable_mask = match position {
            "NONE" => 0,
            "MELEE" => 1,
            "RANGED" => 2,
            "ALL" => 3,
            other => return Err(format!("character position {other:?} has no native mask")),
        };
        Ok(Self {
            char_id: id.into(),
            profession_mask,
            buildable_mask,
        })
    }
}

#[derive(Clone, Debug)]
struct Selector {
    profession: u32,
    buildable: u32,
    include: Option<Vec<String>>,
    exclude: Option<Vec<String>>,
    native_filters: bool,
    map_accepts: bool,
}

impl Selector {
    fn matches(&self, meta: &CharacterMeta) -> Result<bool,String> {
        // CreateRune L54-68 verifies self before registration; this
        // predicate is not per-Character profession/identity selection.
        if !self.map_accepts{return Ok(false);}
        // Rune.Verify L47-64: masks short-circuit before any ID read.
        if self.profession==0 || self.profession & meta.profession_mask!=meta.profession_mask
            || self.buildable & meta.buildable_mask!=meta.buildable_mask {return Ok(false);}
        let contains=|ids:&[String]| if self.native_filters {
            crate::rune_filters::contains_item(ids,&meta.char_id)
        }else{
            // 假设： e69f5a41 legacy selector transport, not Verify.
            Ok(ids.iter().any(|id|id.eq_ignore_ascii_case(&meta.char_id)))
        };
        //  L65-80: null skips; nonnull empty include rejects.
        if let Some(ids)=&self.include {if !contains(ids)? {return Ok(false);}}
        if let Some(ids)=&self.exclude {if contains(ids)? {return Ok(false);}}
        Ok(true)
    }
}

#[derive(Clone, Debug)]
struct Rule {
    selector: Selector,
    effect: RuneEffect,
}
#[derive(Clone, Debug)]
enum RuneEffect {
    Attributes(Vec<(Attr, Fp)>),
    AttributesAdd(Vec<(Attr, Fp)>),
    CostAdd(Option<f32>),
    RespawnTimeMul(Option<f32>),
    SkillCd(Option<f32>),
    SkillCdAdd(Option<f32>),
    SkillBlackboard(Vec<(String, f32)>),
}

#[derive(Clone, Debug)]
struct Entry {
    key: String,
    rule: Result<Rule, String>,
}

#[derive(Clone, Debug)]
pub struct RunePlan {
    entries: Vec<Entry>,
    /// Every unsupported original row retains its own reason.
    pub refused: Vec<String>,
    /// A key is supported only when every selected row with that key is.
    pub supported_keys: Vec<String>,
}

impl RunePlan {
    /// The caller supplies the original rows already selected by difficulty.
    /// Supported classes keep native priority; unsupported rows retain errors.
    pub fn compile(runes: &[Value]) -> Self {Self::compile_in_map(runes,None)}

    pub fn compile_in_map(runes:&[Value],map_data:Option<&Value>)->Self {
        let mut entries = Vec::new();
        let mut refused = Vec::new();
        let mut supported = BTreeMap::<String, bool>::new();
        for (index, raw) in runes.iter().enumerate() {
            let key = raw["key"]
                .as_str()
                .unwrap_or("<missing rune key>")
                .to_string();
            let result = if matches!(
                key.as_str(),
                "char_attribute_mul" | "char_attribute_add" | "char_cost_add"
                    | "char_respawntime_mul" | "char_skill_cd_mul" | "char_skill_blackb_mul"
            ) || (key == "char_skill_cd_add") {
                compile_rule(raw,map_data)
            } else {
                Err(format!(
                    "native character Rune {key}: preprocessing is not implemented"
                ))
            };
            let result = result.map_err(|e| format!("{key} row {index}: {e}"));
            if let Err(e) = &result {
                refused.push(e.clone());
            }
            *supported.entry(key.clone()).or_insert(true) &= result.is_ok();
            entries.push(Entry { key, rule: result });
        }
        // Native PriorityQueue.Add inserts before the first CompareTo<=0.
        // CdAdd/SkillBlackboard use the base500; explicit mul classes use501.
        // _InitRunes creates them in raw order.
        entries.reverse();
        entries.sort_by_key(|e| {
            if matches!(e.key.as_str(), "char_attribute_mul" | "char_skill_cd_mul" | "char_respawntime_mul") {
                501
            } else {
                500
            }
        });
        let supported_keys = supported
            .into_iter()
            .filter_map(|(key, ok)| ok.then_some(key))
            .collect();
        Self {
            entries,
            refused,
            supported_keys,
        }
    }

    pub fn is_supported_key(&self, key: &str) -> bool {
        self.supported_keys.iter().any(|k| k == key)
    }

    /// Apply once at native CharacterInOut preprocessing, before relics.
    /// Refuse the entire pending update if a row cannot execute; captured
    /// BattleCharacterData already contains these modifications.
    pub fn apply_attributes(
        &self,
        meta: &CharacterMeta,
        template: &mut OperatorTemplate,
    ) -> Result<(), String> {
        if template.battle_attrs {
            return Ok(());
        }
        let mut next = template.clone();
        for entry in &self.entries {
            let rule = entry.rule.as_ref().map_err(Clone::clone)?;
            if !rule.selector.matches(meta)? {
                continue;
            }
            match &rule.effect {
                RuneEffect::Attributes(values) | RuneEffect::AttributesAdd(values) => {
                    // CAttributesAdd.DoPreprocessChar uses the same
                    // data-field writeback as CAttributesMul, with addition.
                    for &(attribute, operand) in values {
                        let original = read_attribute(&next, attribute)?;
                        let value = if matches!(&rule.effect, RuneEffect::AttributesAdd(_)) {
                            original + operand
                        } else { original.mul(operand) };
                        write_attribute(&mut next, attribute, value)?;
                    }
                }
                RuneEffect::CostAdd(Some(delta)) => {
                    // CCostAdd: value modifies deploy-card data, once.
                    let value = next.cost as f32 + delta;
                    next.cost = card_integer(value, "cost")?;
                }
                RuneEffect::RespawnTimeMul(Some(scale)) => {
                    // CRespawnTimeMul: direct scale, not 1 + scale.
                    // Keep the table and optional card snapshot consistent.
                    next.respawn_time = card_integer(next.respawn_time as f32 * scale, "respawnTime")?;
                    if let Some(seconds) = next.respawn_time_data {
                        next.respawn_time_data = Some(card_integer(seconds as f32 * scale, "respawnTime")?);
                    }
                }
                _ => {}
            }
        }
        *template = next;
        Ok(())
    }

    /// Preprocess the actual main SkillData before InitIfNot/prefab binding.
    pub fn preprocess_skill_level(
        &self,
        meta: &CharacterMeta,
        level: &mut Value,
    ) -> Result<(), String> {
        let mut next = level.clone();
        for entry in &self.entries {
            let rule = entry.rule.as_ref().map_err(Clone::clone)?;
            if !rule.selector.matches(meta)? {
                continue;
            }
            if let RuneEffect::SkillBlackboard(values) = &rule.effect {
                if let Some(raw) = next.get_mut("blackboard").filter(|v| !v.is_null()) {
                    for pair in raw
                        .as_array_mut()
                        .ok_or("SkillData.blackboard must be an array")?
                    {
                        let key = pair["key"].as_str().ok_or("skill blackboard key missing")?;
                        // DataPair.isNumericValue is String.IsNullOrEmpty.
                        if pair["valueStr"].as_str().is_some_and(|s| !s.is_empty()) {
                            continue;
                        }
                        if let Some((_, scale)) = values.iter().find(|(k, _)| k == key) {
                            let original = pair["value"]
                                .as_f64()
                                .filter(|v| v.is_finite() && (*v as f32).is_finite())
                                .ok_or("skill blackboard finite numeric value missing")?
                                as f32;
                            let value = original * scale;
                            if !value.is_finite() {
                                return Err(format!(
                                    "skill blackboard {key}: float result not finite"
                                ));
                            }
                            //  creates a new numeric DataPair at the same index.
                            pair["value"] = Value::from(value as f64);
                            pair["valueStr"] = Value::Null;
                        }
                    }
                }
            }
            if let RuneEffect::SkillCdAdd(Some(delta)) = rule.effect {
                // CSkillCdAdd full ARM2c9b2cc..4f8: Int->Single,
                // fadd, ties-to-even, then the native integer wrapper setter.
                let original = next["spData"]["spCost"].as_i64().ok_or("native SkillData.spData.spCost missing")?;
                let value = original as f32 + delta;
                if !value.is_finite() || value < i32::MIN as f32 || value >= 2147483648.0 {
                    return Err(format!("{}: native skill cost conversion outside supported int32 domain",entry.key));
                }
                next["spData"]["spCost"] = Value::from(value.round_ties_even() as i32);
            }
            if let RuneEffect::SkillCd(Some(scale)) = rule.effect {
                let original = next["spData"]["spCost"]
                    .as_i64()
                    .ok_or("native SkillData.spData.spCost missing")?;
                let value = original as f32 * scale;
                if !value.is_finite() || value < i32::MIN as f32 || value >= 2147483648.0 {
                    return Err(format!(
                        "{}: native skill cost conversion outside supported int32 domain",
                        entry.key
                    ));
                }
                next["spData"]["spCost"] = Value::from(value.round_ties_even() as i32);
            }
        }
        *level = next;
        Ok(())
    }
}

fn card_integer(value: f32, field: &str) -> Result<i64, String> {
    if !value.is_finite() || value >= 2147483648.0 || value < i32::MIN as f32 {
        return Err(format!("Rune {field}: result outside int32 domain"));
    }
    Ok(value.round_ties_even().max(0.0) as i64)
}

fn compile_rule(raw: &Value,map_data:Option<&Value>) -> Result<Rule, String> {
    let object = raw.as_object().ok_or("Rune row must be an object")?;
    for key in object.keys() {
        if !matches!(
            key.as_str(),
            "key" | "difficultyMask" | "professionMask" | "buildableMask" | "blackboard"
        ) {
            return Err(format!(
                "Rune input field {key}: selector Host is not implemented"
            ));
        }
    }
    let mask = |key: &str| -> Result<u32, String> {
        raw[key]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| format!("explicit Rune {key} missing or outside uint32"))
    };
    let mut selector = Selector {
        profession: mask("professionMask")?,
        buildable: mask("buildableMask")?,
        include: None,
        exclude: None,
        native_filters: false,
        map_accepts: true,
    };
    if selector.native_filters {
        let board=raw["blackboard"].as_array().ok_or("Rune blackboard missing")?;
        // InitIfNot calls mask production BEFORE filter production.
        // Nonempty mask strings require TryParseMaskEnum, still unhosted here.
        for key in crate::rune_filters::MASK_KEYS {
            if crate::rune_filters::try_string(Some(board),key)?.is_some(){
                return Err(format!("Rune selector {key}: additional mask enum parser Host unresolved"));
            }
        }
        let mut filters=crate::rune_filters::Filters::default();
        filters.populate(Some(board))?;
        for (i,values) in filters.lists.iter().enumerate().skip(2){
            if i==12 && crate::rune_map_tags::enabled(){continue;}
            if values.is_some(){return Err(format!("Rune selector {}: Character consumer Host unresolved",crate::rune_filters::KEYS[i]));}
        }
        selector.include=filters.lists[0].take();
        selector.exclude=filters.lists[1].take();
    }
    if crate::rune_map_tags::enabled(){selector.map_accepts=crate::rune_map_tags::from_rune(raw,map_data)?;}
    let skill_cd = raw["key"] == "char_skill_cd_mul";
    let skill_cd_add = raw["key"] == "char_skill_cd_add";
    let skill_bb = raw["key"] == "char_skill_blackb_mul";
    let cost_add = raw["key"] == "char_cost_add";
    let respawn_mul = raw["key"] == "char_respawntime_mul";
    let mut blackboard_values = Vec::new();
    let mut scale = None;
    let mut multipliers = Vec::new();
    let mut keys = BTreeSet::new();
    for row in raw["blackboard"]
        .as_array()
        .ok_or("Rune blackboard missing")?
    {
        let key = row["key"].as_str().ok_or("Rune blackboard key missing")?;
        if crate::rune_map_tags::enabled() && crate::rune_map_tags::is_key(key){
            // Map selector strings are not attribute/CD requests. Numeric
            // CSkillBlackboardMul entries still feed its actual BB effect.
            if skill_bb && row["valueStr"].as_str().is_none_or(str::is_empty){
                if !keys.insert(key.to_ascii_lowercase()){return Err("duplicate Rune numeric map-tag key: BB lookup Host unresolved".into());}
                let v=row["value"].as_f64().filter(|v|v.is_finite()&&(*v as f32).is_finite()).ok_or("Rune BB finite numeric value missing")? as f32;
                blackboard_values.push((key.into(),v));
            }
            continue;
        }
        if !keys.insert(key.to_ascii_lowercase()) {
            return Err(format!(
                "duplicate Rune blackboard key {key}: dictionary binding is not implemented"
            ));
        }
        if skill_bb && row["valueStr"].as_str().is_none_or(|v| v.is_empty()) {
            let value = row["value"]
                .as_f64()
                .filter(|v| v.is_finite() && (*v as f32).is_finite())
                .ok_or("Rune BB finite numeric value missing")? as f32;
            blackboard_values.push((key.into(), value));
        }
        if selector.native_filters && crate::rune_filters::is_filter_key(key)
            && row["valueStr"].as_str().is_some_and(|v|!v.is_empty()) {
            // Already consumed by/38. Numeric entries still flow to
            // the existing effect compiler; they are not silently discarded.
            continue;
        }
        if matches!(key, "char" | "char_exclude") {
            let id = row["valueStr"]
                .as_str()
                .ok_or_else(|| format!("Rune selector {key}: string binding missing"))?;

            // The native pipe-list producer is consumed above when enabled.
            if !id.is_ascii() || id.contains(['|', ',', ';']) {
                return Err(format!(
                    "Rune selector {key}: multi-value/string separator Host is not implemented"
                ));
            }
            if !id.is_empty() {
                if key == "char" {
                    selector.include = Some(vec![id.into()]);
                } else {
                    selector.exclude = Some(vec![id.into()]);
                }
            }
            continue;
        }
        if skill_bb {
            continue;
        }
        if skill_cd || skill_cd_add || cost_add || respawn_mul {
            if row["valueStr"].as_str().is_some_and(|s| !s.is_empty()) {
                continue;
            }
            if key != if skill_cd_add || cost_add { "value" } else { "scale" } {
                return Err(format!(
                    "{} blackboard {key}: binding Host not implemented",
                    raw["key"].as_str().unwrap_or("<missing>")
                ));
            }
            scale = Some(
                row["value"]
                    .as_f64()
                    .filter(|v| v.is_finite() && (*v as f32).is_finite())
                    .ok_or("skill scale finite float missing")? as f32,
            );
            continue;
        }
        let attribute = match key {
            "max_hp" => Attr::MaxHp,
            "atk" => Attr::Atk,
            "def" => Attr::Def,
            "magic_resistance" => Attr::MagicResistance,
            "cost" => Attr::Cost,
            "block_cnt" => Attr::BlockCnt,
            "attack_speed" => Attr::AttackSpeed,
            "base_attack_time" => Attr::BaseAttackTime,
            "sp_recovery_per_sec" => Attr::SpRecoveryPerSec,
            other => {
                return Err(format!(
                    "Rune blackboard {other}: attribute/selector Host is not implemented"
                ))
            }
        };
        if row["valueStr"].as_str().is_some_and(|s| !s.is_empty()) {
            return Err(format!(
                "Rune attribute {key}: string numeric binding is not implemented"
            ));
        }
        let value = row["value"]
            .as_f64()
            .filter(|v| v.is_finite() && (*v as f32).is_finite())
            .ok_or_else(|| format!("Rune attribute {key}: finite float missing"))?;
        multipliers.push((attribute, Fp::from_data(value)));
    }
    // Default subfilters are shared: null group/subprofession/tag
    // lists return true in /43/41/42; absent UID in does too.
    // Selector side=7 includes every native SideType; playerSide mask=0
    // returns true (Common CheckBelongToMask @, complete 84B ARM).
    // Height returns true for the native preprocessing dummy, before
    // querying a tile. Non-default blackboard selectors are refused above.
    Ok(Rule {
        selector,
        effect: if cost_add {
            RuneEffect::CostAdd(scale)
        } else if respawn_mul {
            RuneEffect::RespawnTimeMul(scale)
        } else if raw["key"] == "char_attribute_add" {
            RuneEffect::AttributesAdd(multipliers)
        } else if skill_cd_add {
            RuneEffect::SkillCdAdd(scale)
        } else if skill_cd {
            RuneEffect::SkillCd(scale)
        } else if skill_bb {
            RuneEffect::SkillBlackboard(blackboard_values)
        } else {
            RuneEffect::Attributes(multipliers)
        },
    })
}

/// AttributesData.ReadAttributesField returns float before FP(float).
pub(crate) fn read_attribute(template: &OperatorTemplate, attribute: Attr) -> Result<Fp, String> {
    let value = match attribute {
        Attr::MaxHp => template.max_hp,
        Attr::Atk => template.atk,
        Attr::Def => template.def,
        Attr::MagicResistance => template.res,
        Attr::Cost => Fp::from_int(template.cost),
        Attr::BlockCnt => Fp::from_int(template.block_cnt),
        Attr::AttackSpeed => template.attack_speed,
        Attr::BaseAttackTime => template.base_attack_time,
        Attr::SpRecoveryPerSec => template.sp_recovery,
        _ => {
            return Err(format!(
                "native AttributesData field {} has no OperatorTemplate storage",
                attribute.bb_key()
            ))
        }
    };
    Ok(Fp::from_f32(value.as_f32()))
}

/// Clamp and preserve native integer versus ObscuredFloat data writeback.
pub(crate) fn write_attribute(
    template: &mut OperatorTemplate,
    attribute: Attr,
    value: Fp,
) -> Result<(), String> {
    let (min, max) = attributes::range(attribute);
    let value = value.clamp(min, max);
    let integer = matches!(
        attribute,
        Attr::MaxHp | Attr::Atk | Attr::Def | Attr::Cost | Attr::BlockCnt
    );
    let stored = if integer {
        Fp::from_int(crate::systems::relics::write_integer_attribute(value))
    } else {
        Fp::from_f32(value.as_f32())
    };
    match attribute {
        Attr::MaxHp => template.max_hp = stored,
        Attr::Atk => template.atk = stored,
        Attr::Def => template.def = stored,
        Attr::MagicResistance => template.res = stored,
        Attr::Cost => template.cost = stored.floor_int(),
        Attr::BlockCnt => template.block_cnt = stored.floor_int(),
        Attr::AttackSpeed => template.attack_speed = stored,
        Attr::BaseAttackTime => template.base_attack_time = stored,
        Attr::SpRecoveryPerSec => template.sp_recovery = stored,
        _ => {
            return Err(format!(
                "native AttributesData field {} has no OperatorTemplate storage",
                attribute.bb_key()
            ))
        }
    }
    Ok(())
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{data::GameData, snapshot::SquadChar};
    use serde_json::json;

    fn data() -> &'static GameData {
        crate::c10e_tests::data().expect("real gamedata required")
    }
    fn template(id: &str) -> OperatorTemplate {
        let sc: SquadChar = serde_json::from_value(json!({"charId":id,"evolvePhase":0,"level":1})).unwrap();
        data().operator(&sc).unwrap()
    }
    fn rows(level: &str) -> Vec<Value> {
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(data().level_path(level)).unwrap()).unwrap();
        raw["runes"].as_array().unwrap().iter()
            .filter(|r| r["key"].as_str().unwrap().starts_with("char_")).cloned().collect()
    }
    fn apply(rows: &[Value], t: &mut OperatorTemplate) {
        let plan = RunePlan::compile(rows);
        assert!(plan.refused.is_empty(), "{:?}", plan.refused);
        let meta = CharacterMeta::from_table(&t.char_id, &data().character_table[&t.char_id]).unwrap();
        plan.apply_attributes(&meta, t).unwrap();
    }
    fn state(t: &OperatorTemplate) -> (Fp, Fp, Fp, i64, i64, Option<i64>) {
        (t.max_hp, t.atk, t.def, t.cost, t.respawn_time, t.respawn_time_data)
    }

    fn battle(level: &str) -> crate::battle::Battle<crate::event::NullSink> {
        let mut snap = crate::c10e_tests::snap("rogue_3", "rune-test", &json!(level));
        snap.squad = vec![serde_json::from_value(json!({
            "charId":"char_128_plosis", "evolvePhase":0, "level":1
        })).unwrap()];
        crate::battle::Battle::new(data(), &snap, crate::event::NullSink, false).unwrap()
    }

    // TEXT 险路勿近“再部署时间加倍”：完整战斗构造保留倍率，
    // 角色符文也不能再作为未实现的关卡效果或主技能依赖拒绝。
    #[test]
    fn text_battle_construction_executes_supported_character_runes() {
        let b = battle("Obt/Roguelike/RO2/level_rogue2_b-10");
        let t = b.ops.iter().find(|t| t.char_id == "char_128_plosis").unwrap();
        assert_eq!(t.respawn_time, template("char_128_plosis").respawn_time * 2);
        assert!(!b.refused.iter().chain(&b.level.load_refusals)
            .any(|(m, why)| *m == crate::backend::Mech::RuneOther && why.starts_with("char_")));
    }

    // TEXT 山海密语仪“生命值+10000”、障碍物“部署费用+5”仅作用于
    // 指定装置：完整构造不改其他干员属性，也不能阻断其主技能编译。
    #[test]
    fn text_battle_character_runes_do_not_modify_unselected_operators() {
        let original = template("char_128_plosis");
        assert!(original.skill.is_some());
        for level in ["Obt/Roguelike/RO3/level_rogue3_5-6", "Obt/Roguelike/RO6/level_rogue6_c-2"] {
            let b = battle(level);
            let t = b.ops.iter().find(|t| t.char_id == original.char_id).unwrap();
            assert_eq!(state(t), state(&original), "{level}");
            assert!(t.skill.is_some(), "{level}");
            assert!(!b.refused.iter().chain(&b.level.load_refusals)
                .any(|(m, why)| *m == crate::backend::Mech::RuneOther && why.starts_with("char_")), "{level}");
        }
    }

    // TEXT 险路勿近“再部署时间加倍”、紧急授课“我方单位再部署时间减半”；
    // 山海密语仪 char_attribute_add(max_hp=10000)；障碍物 char_cost_add(value=5)。
    #[test]
    fn text_character_runes_apply_authored_card_and_attribute_changes() {
        for (level, scale) in [("Obt/Roguelike/RO2/level_rogue2_b-10", 2.0), ("Obt/Roguelike/RO4/level_rogue4_b-4", 0.5)] {
            let mut t = template("char_128_plosis");
            t.respawn_time = 70;
            t.respawn_time_data = Some(68);
            apply(&rows(level), &mut t);
            assert_eq!((t.respawn_time, t.respawn_time_data), ((70.0_f32 * scale) as i64, Some((68.0_f32 * scale) as i64)));
        }
        let mut flag = template("trap_096_gflag");
        let hp = flag.max_hp;
        apply(&rows("Obt/Roguelike/RO3/level_rogue3_5-6"), &mut flag);
        assert_eq!(flag.max_hp, hp + Fp::from_int(10000));
        let mut crate_card = template("trap_001_crate");
        let cost = crate_card.cost;
        apply(&rows("Obt/Roguelike/RO6/level_rogue6_c-2"), &mut crate_card);
        assert_eq!(crate_card.cost, cost + 5);
    }

    // TEXT 上述效果只修改所选单位；水汽汽水瓶再部署倍率、密语仪生命加法、
    // 障碍物费用加法均不修改其他干员。已捕获的战斗属性不可重复套用。
    #[test]
    fn text_character_runes_leave_unselected_and_captured_cards_unchanged() {
        for level in ["Obt/Roguelike/RO3/level_rogue3_5-6", "Obt/Roguelike/RO6/level_rogue6_c-2", "Obt/Roguelike/RO6/level_rogue6_c-5"] {
            let mut t = template("char_128_plosis");
            let before = state(&t);
            apply(&rows(level), &mut t);
            assert_eq!(state(&t), before, "{level}");
        }
        for (level, id) in [("Obt/Roguelike/RO3/level_rogue3_5-6", "trap_096_gflag"), ("Obt/Roguelike/RO6/level_rogue6_c-2", "trap_001_crate"), ("Obt/Roguelike/RO4/level_rogue4_b-4", "char_128_plosis")] {
            let mut t = template(id);
            t.battle_attrs = true;
            let before = state(&t);
            apply(&rows(level), &mut t);
            assert_eq!(state(&t), before);
        }
    }

    #[test]
    fn card_integer_rounds_ties_clamps_and_rejects_invalid_domain() {
        assert_eq!(card_integer(34.5, "respawnTime").unwrap(), 34);
        assert_eq!(card_integer(35.5, "respawnTime").unwrap(), 36);
        assert_eq!(card_integer(-5.0, "cost").unwrap(), 0);
        assert!(card_integer(f32::NAN, "cost").is_err());
        assert!(card_integer(2147483648.0, "respawnTime").is_err());
    }

    #[test]
    fn additions_precede_multipliers_and_bad_rows_are_atomic() {
        let row = |key: &str, field: &str, v: f64| json!({"key":key,"professionMask":1023,"buildableMask":3,"blackboard":[{"key":field,"value":v,"valueStr":null}]});
        let mut t = template("char_128_plosis");
        t.cost = 10;
        t.max_hp = Fp::from_int(100);
        apply(&[row("char_attribute_mul", "cost", 2.0), row("char_cost_add", "value", 5.0), row("char_attribute_mul", "max_hp", 2.0), row("char_attribute_add", "max_hp", 50.0)], &mut t);
        assert_eq!((t.cost, t.max_hp), (30, Fp::from_int(300)));
        let before = state(&t);
        let plan = RunePlan::compile(&[row("char_attribute_add", "max_hp", 50.0), row("char_cost_add", "unknown", 5.0)]);
        let meta = CharacterMeta::from_table(&t.char_id, &data().character_table[&t.char_id]).unwrap();
        assert!(plan.apply_attributes(&meta, &mut t).is_err());
        assert_eq!(state(&t), before);
    }
}
