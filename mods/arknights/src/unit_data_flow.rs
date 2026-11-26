//! `Character._preprocessData` / `UnitDataFlowConfig` (PC rule-spec,
//! `rule spec`).
//!
//! Native order on one Character (Trap / Token included):
//! - `Character.OnAwake` (aa2280) L96-106: with `_preprocessData`
//!   it caches `GetComponent<UnitDataFlowConfig>` in `m_dataFlowConfig`.
//! - `Character._AssignData` (aa9900) L168-178: after
//!   `_PreprocessTalents` (talentMap) and `_PreprocessSkill` (SkillData
//!   `InitIfNot`), `_preprocessData && m_dataFlowConfig` runs
//!   `UnitDataFlowConfig.Init(data, talentMap)`; then `_AssignSkill`,
//!   `_AssignTalents`, `_AssignTrait` each ask `GetDelta` for their own
//!   DataType and merge the Delta into the blackboard they assign.
//! - `UnitDataFlowConfig.Init` (b0fe90 L63-130): clear `m_modifiers`, walk `_config`
//!   in order, `ModifierConfig.CreateModifier` (, b0d4a0) and keep
//!   a modifier whose targetKey or rangeId is non-empty. The source values
//!   are therefore frozen at Init.
//! - `UnitDataFlowConfig.GetDelta` (b0fbe0 L76-145): a fresh Blackboard and
//!   `rangeId = String.Empty`; TALENT (0) skips a modifier whose
//!   targetTalentKey is empty or differs (ordinal) from the asked talent key,
//!   other DataTypes do not test it; every passed modifier runs
//!   `Modifier.Execute` (b0e620 L41-44) = `_ModifyBlackboard`
//!    (b0e6e0), then `result.rangeId = modifier.rangeId`
//!   unconditionally (even when `_ModifyBlackboard` returned on a target
//!   mismatch).
//!
//! DataType: 0 TALENT, 1 SKILL (BattleCharacterData.mainSkill), 2 TRAIT
//! (`ModifierConfig.GetSource`, b0dae0).
//!
//! The predefined adapter (`apply_predefined`) runs the TALENT consumer
//! (`BasicTalent.AssignData`, 9bea90 L129-136: `Blackboard.MergeTo`
//! of a non-null Delta, a non-empty Delta rangeId replaces the talent range).
//! A non-null SKILL Delta or a non-empty TALENT range Delta has no installed
//! consumer here and refuses explicitly.

use serde_json::Value;

use crate::fp::Fp;

pub(crate) const TALENT: i64 = 0;
pub(crate) const SKILL: i64 = 1;
pub(crate) const TRAIT: i64 = 2;

/// `Blackboard.DataPair` (key, float value, valueStr).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pair {
    pub key: String,
    pub value: f32,
    pub text: Option<String>,
}

/// `Blackboard`: an ordered DataPair list.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Board(pub Vec<Pair>);

impl Board {
    /// A gamedata DataPair list. JSON numbers narrow to float32, as the
    /// client deserializer stores them. `null` is a null Blackboard.
    pub(crate) fn read(raw: &Value) -> Result<Option<Board>, String> {
        if raw.is_null() {
            return Ok(None);
        }
        let rows = raw.as_array().ok_or("UnitDataFlow: Blackboard is not a DataPair list")?;
        let mut out = Board::default();
        for row in rows {
            let key = row["key"].as_str().ok_or("UnitDataFlow: Blackboard DataPair key missing")?;
            // String.Compare(ignoreCase) is culture aware; only the ASCII
            // fold is represented.
            if !key.is_ascii() {
                return Err(format!("UnitDataFlow: non-ASCII Blackboard key {key:?} (culture case fold not modeled)"));
            }
            let value = row["value"].as_f64().filter(|v| v.is_finite()).ok_or_else(|| format!("UnitDataFlow: Blackboard {key} value missing"))? as f32;
            let text = match &row["valueStr"] {
                Value::Null => None,
                Value::String(s) => Some(s.clone()),
                _ => return Err(format!("UnitDataFlow: Blackboard {key} valueStr is not a string")),
            };
            out.0.push(Pair { key: key.to_string(), value, text });
        }
        Ok(Some(out))
    }

    /// `Blackboard._TryGetNumber` (2379d90), used by TryGetFloat
    /// (23796e0) and TryGetFP (23795f0): an empty key is false; otherwise the
    /// first pair whose key matches ignoring case AND whose valueStr is null
    /// or empty.
    pub(crate) fn number(&self, key: &str) -> Option<f32> {
        if key.is_empty() {
            return None;
        }
        self.0.iter().find(|p| p.key.eq_ignore_ascii_case(key) && p.text.as_deref().is_none_or(str::is_empty)).map(|p| p.value)
    }

    /// `Blackboard.TryGetString` (23799c0): the first pair whose
    /// key matches ignoring case AND whose valueStr is non-empty.
    pub(crate) fn text(&self, key: &str) -> Option<&str> {
        if key.is_empty() {
            return None;
        }
        self.0.iter().find(|p| p.key.eq_ignore_ascii_case(key) && p.text.as_deref().is_some_and(|s| !s.is_empty())).and_then(|p| p.text.as_deref())
    }

    /// `Blackboard.Assign(string, float)` (2377ce0) /
    /// `Assign(string, FP)` (23776c0, stores `FP.AsFloat`) /
    /// `Assign(string, string)` (2377b30, value 0): the stored key
    /// is the lowered key (FUN_186020080 【猜想】 String.ToLower); the first
    /// ignore-case match is replaced in place, otherwise the pair is appended.
    pub(crate) fn assign(&mut self, key: &str, value: f32, text: Option<String>) {
        let pair = Pair { key: key.to_ascii_lowercase(), value, text };
        match self.0.iter_mut().find(|p| p.key.eq_ignore_ascii_case(key)) {
            Some(p) => *p = pair,
            None => self.0.push(pair),
        }
    }
}

/// A source DataType's (blackboard, rangeId).
#[derive(Clone, Debug, Default)]
pub(crate) struct Source {
    pub board: Option<Board>,
    pub range: Option<String>,
}

impl Source {
    /// A SkillData level / TalentData candidate / TraitData candidate row.
    pub(crate) fn read(row: &Value) -> Result<Source, String> {
        let range = match &row["rangeId"] {
            Value::Null => None,
            Value::String(s) => Some(s.clone()),
            _ => return Err("UnitDataFlow: rangeId is not a string".into()),
        };
        Ok(Source { board: Board::read(&row["blackboard"])?, range })
    }
}

/// One `UnitDataFlowConfig.ModifierConfig` row (`_config[i]`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ModifierConfig {
    pub formula: i64,
    pub accept_empty: bool,
    pub validate_skill: bool,
    pub skill_indices: Vec<i64>,
    pub source: i64,
    pub source_talent: Option<String>,
    pub source_key: Option<String>,
    pub source2: i64,
    pub source_talent2: Option<String>,
    pub source_key2: Option<String>,
    pub target: i64,
    pub target_talent: Option<String>,
    pub target_key: Option<String>,
    pub override_range: bool,
    pub kind: i64,
}

const FIELDS: &[&str] = &[
    "_formulaType", "_acceptEmptyBB", "_validateSkillIndices", "_skillIndices", "_source", "_sourceTalentKey", "_sourceKey",
    "_source2", "_sourceTalentKey2", "_sourceKey2", "_target", "_targetTalentKey", "_targetKey", "_overrideRangeId", "_type",
];

fn nullable(v: &Value, key: &str) -> Result<Option<String>, String> {
    match &v[key] {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s.clone())),
        _ => Err(format!("UnitDataFlow ModifierConfig {key}: string expected")),
    }
}

fn int(v: &Value, key: &str) -> Result<i64, String> {
    v[key].as_i64().ok_or_else(|| format!("UnitDataFlow ModifierConfig {key}: integer expected"))
}

fn flag(v: &Value, key: &str) -> Result<bool, String> {
    match &v[key] {
        Value::Bool(b) => Ok(*b),
        n => match n.as_i64() {
            Some(0) => Ok(false),
            Some(1) => Ok(true),
            _ => Err(format!("UnitDataFlow ModifierConfig {key}: flag expected")),
        },
    }
}

impl ModifierConfig {
    pub(crate) fn parse(v: &Value) -> Result<ModifierConfig, String> {
        // `_config[i]` null: Init raises a null reference (b0fe90 L84 -> L130).
        let obj = v.as_object().ok_or("UnitDataFlow ModifierConfig null (Init null reference)")?;
        if let Some(k) = obj.keys().find(|k| !FIELDS.contains(&k.as_str())) {
            return Err(format!("UnitDataFlow ModifierConfig field {k} not translated"));
        }
        let mut skill_indices = Vec::new();
        for i in v["_skillIndices"].as_array().into_iter().flatten() {
            skill_indices.push(i.as_i64().ok_or("UnitDataFlow ModifierConfig _skillIndices entry not an integer")?);
        }
        let validate_skill = flag(v, "_validateSkillIndices")?;
        if validate_skill && v["_skillIndices"].is_null() {
            // List.Contains on a null list (b0d4a0 L295).
            return Err("UnitDataFlow ModifierConfig _skillIndices null (CreateModifier null reference)".into());
        }
        let keys = [nullable(v, "_sourceKey")?, nullable(v, "_sourceKey2")?, nullable(v, "_targetKey")?];
        if keys.iter().flatten().any(|k| !k.is_ascii()) {
            return Err("UnitDataFlow: non-ASCII Blackboard key (culture case fold not modeled)".into());
        }
        let [source_key, source_key2, target_key] = keys;
        Ok(ModifierConfig {
            formula: int(v, "_formulaType")?,
            accept_empty: flag(v, "_acceptEmptyBB")?,
            validate_skill,
            skill_indices,
            source: int(v, "_source")?,
            source_talent: nullable(v, "_sourceTalentKey")?,
            source_key,
            source2: int(v, "_source2")?,
            source_talent2: nullable(v, "_sourceTalentKey2")?,
            source_key2,
            target: int(v, "_target")?,
            target_talent: nullable(v, "_targetTalentKey")?,
            target_key,
            override_range: flag(v, "_overrideRangeId")?,
            kind: int(v, "_type")?,
        })
    }
}

/// The Character root's data-flow configuration: `None` when
/// `_preprocessData` is off. With the flag on, the root object's
/// `UnitDataFlowConfig` must exist: `_AssignData` then skips Init, but
/// `_AssignTalents` / `_AssignSkill` dereference the null config (rule-spec
///  `param_1 + 0x460 == 0 -> break -> NRE`; aa9fe0 L91-96).
pub(crate) fn configs(raw: &Value) -> Result<Option<Vec<ModifierConfig>>, String> {
    // No component list / Character root: no `_preprocessData` to read (the
    // callers own those refusals; source_template keeps its old behaviour).
    let Some(comps) = raw["components"].as_array() else { return Ok(None) };
    let Some(root) = comps.iter().find(|c| c["kind"] == "unit") else { return Ok(None) };
    // An absent field is the serialized default (false).
    if root["fields"]["_preprocessData"].is_null() || !flag(&root["fields"], "_preprocessData").map_err(|e| format!("Character {e}"))? {
        return Ok(None);
    }
    let path = root["go_path"].as_str().or_else(|| root["path"].as_str()).ok_or("UnitDataFlow: Character root path missing")?;
    let mut on_root = comps.iter().filter(|c| c["class"] == "UnitDataFlowConfig" && c["go_path"].as_str().or_else(|| c["path"].as_str()) == Some(path));
    let config = on_root.next().ok_or("Character _preprocessData: UnitDataFlowConfig component missing (m_dataFlowConfig null reference)")?;
    if on_root.next().is_some() {
        return Err("Character _preprocessData: several UnitDataFlowConfig components (GetComponent order not modeled)".into());
    }
    // Init walks `_config`; a null array raises (b0fe90 L73 -> L130).
    let rows = config["fields"]["_config"].as_array().ok_or("UnitDataFlowConfig._config null (Init null reference)")?;
    rows.iter().map(ModifierConfig::parse).collect::<Result<Vec<_>, _>>().map(Some)
}

/// `UnitDataFlowConfig.Modifier` (Init output).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Modifier {
    pub formula: i64,
    pub target: i64,
    pub target_key: Option<String>,
    pub target_talent: Option<String>,
    pub kind: i64,
    pub value: f32,
    pub value2: f32,
    pub text: Option<String>,
    pub range: Option<String>,
}

/// CreateModifier's dataSource / talentMap view.
pub(crate) struct Inputs<'a> {
    /// `BattleCharacterData.mainSkillIndex`.
    pub skill_index: i64,
    /// `dataSource.mainSkill` (None: null).
    pub skill: Option<&'a Source>,
    /// `dataSource.trait` (None: null).
    pub trait_data: Option<&'a Source>,
    /// talentMap (Dictionary<string, TalentData>, ordinal keys).
    pub talents: &'a [(String, Source)],
}

/// `ModifierConfig.GetSource` (b0dae0) as inlined by
/// CreateModifier: (blackboard, rangeId); rangeId defaults to String.Empty.
fn source(kind: i64, talent_key: Option<&str>, input: &Inputs<'_>) -> Result<(Option<Board>, Option<String>), String> {
    match kind {
        TALENT => {
            // Dictionary.TryGetValue(null) throws ArgumentNullException.
            let key = talent_key.ok_or("UnitDataFlow: null source talent key (Dictionary.TryGetValue throws)")?;
            Ok(match input.talents.iter().find(|(k, _)| k == key) {
                Some((_, s)) => (s.board.clone(), s.range.clone()),
                None => (None, Some(String::new())),
            })
        }
        SKILL => input.skill.map(|s| (s.board.clone(), s.range.clone())).ok_or_else(|| "UnitDataFlow: mainSkill null (CreateModifier null reference)".to_string()),
        TRAIT => input.trait_data.map(|s| (s.board.clone(), s.range.clone())).ok_or_else(|| "UnitDataFlow: trait null (CreateModifier null reference)".to_string()),
        _ => Ok((None, Some(String::new()))),
    }
}

/// `ModifierConfig.CreateModifier` (b0d4a0). `None` is
/// `Modifier.EMPTY` (null targetKey and rangeId: Init skips it).
pub(crate) fn create_modifier(c: &ModifierConfig, input: &Inputs<'_>) -> Result<Option<Modifier>, String> {
    // L87 / L292-299: `_validateSkillIndices` and mainSkillIndex not listed -> EMPTY (L300-318).
    if c.validate_skill && !c.skill_indices.contains(&input.skill_index) {
        return Ok(None);
    }
    let (first, first_range) = source(c.source, c.source_talent.as_deref(), input)?;
    // `_overrideRangeId` takes the FIRST source's rangeId, else String.Empty.
    let range = if c.override_range { first_range } else { Some(String::new()) };
    let key = c.source_key.as_deref().unwrap_or("");
    let build = |formula: i64, value: f32, value2: f32, text: Option<String>| Modifier {
        formula, target: c.target, target_key: c.target_key.clone(), target_talent: c.target_talent.clone(),
        kind: c.kind, value, value2, text, range: range.clone(),
    };
    match c.formula {
        // L136-197: a null source Blackboard or a missing key is EMPTY.
        0 => {
            let Some(board) = first else { return Ok(None) };
            if c.kind == 4 {
                Ok(board.text(key).map(|s| build(0, 0.0, 0.0, Some(s.to_string()))))
            } else {
                Ok(board.number(key).map(|v| build(0, v, 0.0, None)))
            }
        }
        // L198-291: second source; `_acceptEmptyBB` replaces a NULL board
        // (only) with one holding the asked key at 0.
        1 => {
            let (second, _) = source(c.source2, c.source_talent2.as_deref(), input)?;
            let key2 = c.source_key2.as_deref().unwrap_or("");
            let (mut first, mut second) = (first, second);
            if c.accept_empty {
                if first.is_none() {
                    let k = c.source_key.as_deref().ok_or("UnitDataFlow: null _sourceKey (Blackboard.Assign null reference)")?;
                    let mut b = Board::default();
                    b.assign(k, 0.0, None);
                    first = Some(b);
                }
                if second.is_none() {
                    let k = c.source_key2.as_deref().ok_or("UnitDataFlow: null _sourceKey2 (Blackboard.Assign null reference)")?;
                    let mut b = Board::default();
                    b.assign(k, 0.0, None);
                    second = Some(b);
                }
            }
            let (Some(a), Some(b)) = (first.as_ref().and_then(|b| b.number(key)), second.as_ref().and_then(|b| b.number(key2))) else { return Ok(None) };
            Ok(Some(build(1, a, b, None)))
        }
        // Any other FormulaType falls through to EMPTY (L300-318).
        _ => Ok(None),
    }
}

/// The Delta handed to a consumer.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Delta {
    pub board: Board,
    pub range: Option<String>,
}

impl Delta {
    /// `Delta.IsNull` (b0d450): no pair and an empty rangeId.
    pub(crate) fn is_null(&self) -> bool {
        self.board.0.is_empty() && self.range.as_deref().is_none_or(str::is_empty)
    }
}

/// `UnitDataFlowConfig` after Init (`m_modifiers`).
#[derive(Clone, Debug, Default)]
pub(crate) struct Flow {
    pub modifiers: Vec<Modifier>,
}

impl Flow {
    /// `UnitDataFlowConfig.Init` (b0fe90).
    pub(crate) fn init(rows: &[ModifierConfig], input: &Inputs<'_>) -> Result<Flow, String> {
        let mut modifiers = Vec::new();
        for c in rows {
            let Some(m) = create_modifier(c, input)? else { continue };
            // L101-122: kept when targetKey or (failing that) rangeId is non-empty.
            if m.target_key.as_deref().is_none_or(str::is_empty) && m.range.as_deref().is_none_or(str::is_empty) {
                continue;
            }
            modifiers.push(m);
        }
        Ok(Flow { modifiers })
    }

    /// `UnitDataFlowConfig.GetDelta` (b0fbe0). `original` is the consumer's
    /// own source blackboard (`blackboardSource`); `talent_key` the asked
    /// talent key for TALENT.
    pub(crate) fn get_delta(&self, original: Option<&Board>, target: i64, talent_key: Option<&str>) -> Result<Delta, String> {
        let mut out = Delta { board: Board::default(), range: Some(String::new()) };
        for m in &self.modifiers {
            if target == TALENT {
                // IsNullOrEmpty(targetTalentKey) -> skip; String inequality
                // (FUN_186020b40 【猜想】 op_Inequality, ordinal) -> skip.
                match m.target_talent.as_deref() {
                    None | Some("") => continue,
                    Some(k) if Some(k) != talent_key => continue,
                    _ => {}
                }
            }
            modify(m, &mut out.board, original, target)?;
            // Execute: rangeId is written after _ModifyBlackboard
            // whether or not the target matched.
            out.range = m.range.clone();
        }
        Ok(out)
    }
}

fn assign_key(m: &Modifier) -> Result<&str, String> {
    m.target_key.as_deref().ok_or_else(|| "UnitDataFlow: null _targetKey (Blackboard.Assign null reference)".to_string())
}

/// `Modifier._ModifyBlackboard` (b0e6e0).
fn modify(m: &Modifier, out: &mut Board, original: Option<&Board>, target: i64) -> Result<(), String> {
    if target != m.target {
        return Ok(());
    }
    match m.formula {
        // L53-78: float arithmetic on the two frozen source values.
        1 => {
            let v = match m.kind {
                1 => m.value2 + m.value,
                2 => m.value2 * m.value,
                3 => (m.value - 1.0) * m.value2 + 1.0,
                _ => return Ok(()),
            };
            out.assign(assign_key(m)?, v, None);
        }
        0 => match m.kind {
            // L80-87: the frozen value.
            0 => out.assign(assign_key(m)?, m.value, None),
            // L88-95: the frozen string (value 0).
            4 => out.assign(assign_key(m)?, 0.0, m.text.clone()),
            // L96-145: TryGetFP on the consumer's ORIGINAL blackboard, FP
            // arithmetic, Assign(FP) (FP.AsFloat). A null original raises.
            _ => {
                let board = original.ok_or("UnitDataFlow: consumer Blackboard null (_ModifyBlackboard null reference)")?;
                let Some(cur) = board.number(m.target_key.as_deref().unwrap_or("")) else { return Ok(()) };
                let (cur, x) = (Fp::from_f32(cur), Fp::from_f32(m.value));
                // ICF FastAdd / FastSub / FastMul 【猜想】 = Fp `+` / `-` / `mul`.
                let r = match m.kind {
                    1 => cur + x,
                    2 => cur.mul(x),
                    3 => x.mul(cur - Fp::ONE) + Fp::ONE,
                    _ => return Ok(()),
                };
                out.assign(assign_key(m)?, r.as_f32(), None);
            }
        },
        _ => {}
    }
    Ok(())
}

/// One active talent of a predefined declaration (character_table candidate).
pub(crate) struct TalentSource<'a> {
    /// The board prefix: the candidate `prefabKey`, else the 1-based index.
    pub key: String,
    /// The candidate carried a non-empty `prefabKey` (the talentMap key).
    pub explicit_key: bool,
    pub data: &'a Value,
}

/// `BattleCharacterData.mainSkill` as `UnitDataFlowConfig.Init` reads it:
/// the declaration's level after `overrideSkillBlackboard`
/// (`_CreatePredefinedCharacter` ), Character Rune skill
/// preprocessing (the same producer `source_template` uses) and
/// `SkillData.InitIfNot` (257a5a0 L54-60; called first by
/// `Character._PreprocessSkill` L59): duration >= 0 ->
/// `blackboard.Assign("duration", duration)` (constant name 【猜想】; the write and
/// its order are in the bodies). `SpData.Init` reads the board only 【猜想】.
pub(crate) fn main_skill_source(data: &crate::data::GameData, p: &crate::data::PredefinedInst, runes: &[Value], map: Option<&Value>) -> Result<Option<Source>, String> {
    if p.skill_index < 0 {
        return Ok(None);
    }
    let ch = &data.character_table[&p.key];
    let Some(sid) = ch["skills"][p.skill_index as usize]["skillId"].as_str() else { return Ok(None) };
    let lv = &data.skill_table[sid]["levels"][p.main_skill_lvl.max(1) as usize - 1];
    if lv.is_null() {
        return Err(format!("UnitDataFlow: {sid} level {} missing", p.main_skill_lvl.max(1)));
    }
    let mut lv = crate::trap_runtime::override_skill_blackboard(lv, &p.raw["overrideSkillBlackboard"])?;
    let meta = crate::character_runes::CharacterMeta::from_table(&p.key, ch)?;
    crate::character_runes::RunePlan::compile_in_map(runes, map).preprocess_skill_level(&meta, &mut lv)?;
    let mut src = Source::read(&lv)?;
    let duration = lv["duration"].as_f64().ok_or_else(|| format!("UnitDataFlow: {sid} duration missing"))? as f32;
    // MathUtil.GE(duration, 0) 【猜想】 plain >= (durations are -1 or >= 0).
    if duration >= 0.0 {
        src.board.as_mut().ok_or("SkillData.InitIfNot: blackboard null (null reference)")?.assign("duration", duration, None);
    }
    Ok(Some(src))
}

/// Runs the flow of a predefined Trap/Token declaration and merges each
/// TALENT Delta into the flattened talent board `bb` (`"<talent>.<key>"`).
/// `Ok(false)`: `_preprocessData` is off and nothing ran.
pub(crate) fn apply_predefined(
    data: &crate::data::GameData,
    p: &crate::data::PredefinedInst,
    raw: &Value,
    talents: &[TalentSource<'_>],
    runes: &[Value],
    map: Option<&Value>,
    bb: &mut Vec<(String, f64, Option<String>)>,
) -> Result<bool, String> {
    let Some(rows) = configs(raw)? else { return Ok(false) };
    // talentMap (Character._PreprocessTalents ): keyed by the
    // TalentData prefabKey. Its merge of repeated keys and the empty-key
    // case are not represented here.
    let mut talent_map: Vec<(String, Source)> = Vec::new();
    for t in talents {
        if !t.explicit_key {
            return Err(format!("UnitDataFlow: talent {} without prefabKey (_PreprocessTalents key not modeled)", t.key));
        }
        if talent_map.iter().any(|(k, _)| *k == t.key) {
            return Err(format!("UnitDataFlow: repeated talent key {} (_PreprocessTalents merge not modeled)", t.key));
        }
        talent_map.push((t.key.clone(), Source::read(t.data)?));
    }
    let ch = &data.character_table[&p.key];
    let skill = main_skill_source(data, p, runes, map)?;
    let trait_data = crate::optalent::active_candidate(&ch["trait"], p.phase as i64, p.level, p.potential_rank).map(Source::read).transpose()?;
    let flow = Flow::init(&rows, &Inputs { skill_index: p.skill_index, skill: skill.as_ref(), trait_data: trait_data.as_ref(), talents: &talent_map })?;
    // Character._AssignSkill (aa9fe0) L90-101: GetDelta(skill
    // blackboard, SKILL) feeds BasicSkill.AssignData.
    if let Some(s) = &skill {
        if !flow.get_delta(s.board.as_ref(), SKILL, None)?.is_null() {
            return Err("UnitDataFlow SKILL Delta: BasicSkill.AssignData 0x06012085 merge into the predefined skill not installed".into());
        }
    }
    // Character._AssignTrait (aaa6c0) L81-88 returns before any
    // GetDelta when m_traitAbility is null; profile_of refuses a predefined
    // root with `_traitAbility`, so the TRAIT Delta has no consumer here.
    // Character._AssignTalents (rule-spec, the PC body's
    // branch is cut by the spec): for every talent found in talentMap,
    // GetDelta(talentData.blackboard, TALENT, talentKey) ->
    // BasicTalent.AssignData (9bea90) L129-136.
    for (key, src) in &talent_map {
        let delta = flow.get_delta(src.board.as_ref(), TALENT, Some(key.as_str()))?;
        if delta.is_null() {
            continue;
        }
        if delta.range.as_deref().is_some_and(|s| !s.is_empty()) {
            return Err(format!("UnitDataFlow TALENT {key} rangeId Delta: Ability.SetData range consumer not installed"));
        }
        // Blackboard.MergeTo -> Assign(IList): same
        // key (ignore case) replaced in place, others appended.
        for pair in &delta.board.0 {
            let full = format!("{key}.{}", pair.key);
            let row = (full.clone(), f64::from(pair.value), pair.text.clone());
            match bb.iter_mut().find(|(k, _, _)| k.eq_ignore_ascii_case(&full)) {
                Some(e) => *e = row,
                None => bb.push(row),
            }
        }
    }
    Ok(true)
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "unit_data_flow_tests.rs"]
mod tests;
