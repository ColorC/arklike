//! Operator skill definitions, compiled from `skill_table` (C2).
//!
//! * `Prefab` (C12-O, backend `SkillCastPrefab`) -- the skill prefab is
//!   CastSkill + ActiveBuffAbility: its `_buffs` run through the component
//!   interpreter as the prefab says (`opskill.rs`: modifiers, templates,
//!   SwitchMode into the skill mode). This replaced the C2 blackboard /
//!   text `Attribute` family (one representation per skill).
//! * `NextAttack` -- duration 0, keys within {`atk_scale`, `times`}, and the
//!   description says 下次攻击: the next attack deals `times` packets of
//!   atk x `atk_scale` (backend `SkillCastNextAttack`); it requires the text
//!   guard: every clause of the rendered description must be explained
//!   (下次攻击 + 伤害, 连射/连续) or be a neutral remark (技能会自动开启...).
//! * anything else is a census label (`SkillCastOther`), never run.

use crate::buff::AttackMod;
use crate::data::DamageType;
use crate::fp::Fp;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SkillType {
    Passive,
    Manual,
    Auto,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Family {
    /// C12-O: the skill prefab through the interpreter (`SkillDef::prefab`);
    /// `switch`: its buffs switch the operator into a skill mode.
    Prefab { switch: bool },
    NextAttack(AttackMod),
    /// Not executed; the label is the census family.
    Unsupported(&'static str),
}

impl Family {
    pub fn label(&self) -> &'static str {
        match self {
            Family::Prefab { switch: false } => "prefab",
            Family::Prefab { switch: true } => "prefab+switch_mode",
            Family::NextAttack(_) => "next_attack",
            Family::Unsupported(l) => l,
        }
    }

    pub fn supported(&self) -> bool {
        !matches!(self, Family::Unsupported(_))
    }
}

#[derive(Clone, Debug)]
pub struct SkillDef {
    pub skill_id: String,
    /// SkillData.prefabKey (+0x50), supplied by the selected level.prefabId.
    /// None is an explicit unsupported producer, never the semantic skillId.
    pub prefab_id: Option<String>,
    /// Selected level blackboard, preserving authored keys before family reduction.
    pub original_blackboard: BTreeMap<String, f64>,
    /// Original selected SkillData after InitIfNot; failures remain explicit.
    pub native_blackboard: Result<Value, String>,
    pub skill_type: SkillType,
    pub duration_type: i64,
    pub duration: Fp,
    pub sp_type: i64,
    pub sp_cost: Fp,
    pub init_sp: Fp,
    pub increment: Fp,
    pub max_charge: u32,
    pub family: Family,
    /// Rendered plain description (blackboard substituted).
    pub text: String,
    pub text_unresolved: Vec<String>,
    /// C6 skill level `rangeId`: the attack range while the skill is active
    /// (AutoLoadBoxRange reloads the unit's range id).
    pub range_id: Option<String>,
    /// C10-O skill hit crowd control (opskillcc.rs).
    pub hit_cc: HitCc,
    /// C12-O compiled skill prefab (Family::Prefab).
    pub prefab: Option<std::sync::Arc<crate::opskill::SkillPlan>>,
    /// C12-O: the interpreter's refusal label of a prefab skill.
    pub refusal: Option<String>,
}

impl SkillDef {
    pub(crate) fn blackboard_value(&self, key: &str) -> Option<f64> {
        let key=key.to_ascii_lowercase();
        self.original_blackboard.get(&key).copied()
            .or_else(|| (key == "duration" && self.duration > Fp::ZERO).then_some(self.duration.to_f64()))
    }

    /// Resolve from the compiled plan or the original asset leaf, including
    /// next-attack skills whose prefab is outside the CastSkill plan shape.
    pub(crate) fn recover_sp_when_affecting(&self) -> Option<bool> {
        if let Some(v) = self.prefab.as_ref().and_then(|p| p.custom_recover_sp) {
            return Some(v);
        }
        self.prefab_id.as_deref().and_then(crate::opskill::sp_recovery_asset)
    }
}

/// C10-O (backend `OperatorSkillHitCc`): buffs the skill's attack puts on
/// each hit target (buff key, life). (The owner's stun at the skill end is
/// the prefab BuffAfterAffecting since C12-O, opskill.rs.)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HitCc {
    pub on_hit: Vec<(String, Fp)>,
}

/// The prefab buffs a skill's crowd-control keys must match (opskillcc.rs):
/// the skill prefab attack's `_activeBuffs` (next attack), the skill mode
/// attack's `_activeBuffs` (duration skill) and `BuffAfterAffecting`.
#[derive(Clone, Copy, Debug, Default)]
pub struct CcSrc<'a> {
    pub attack: &'a [String],
    pub mode_attack: &'a [String],
    pub after: &'a [String],
}

const CC_KEYS: [&str; 10] = ["stun", "sluggish", "silence", "sleep", "levitate", "attack@stun", "attack@sluggish", "attack@silence", "force", "attack@force"];

/// The crowd-control keys M1 runs: next attack `stun` / `sluggish`, duration
/// `attack@stun` / `attack@sluggish` on hit, duration `stun` on the owner at
/// the end; each matched by the prefab buff of the same key. None: the
/// skill stays `crowd_control`.
pub(crate) fn cc_plan(bb: &BTreeMap<String, f64>, keys: &[&str], duration: f64, src: &CcSrc) -> Option<(HitCc, Vec<String>)> {
    if keys.iter().any(|k| matches!(*k, "prob" | "attack@prob" | "attack@buff_prob" | "stun_prob" | "talent@prob")) {
        return None;
    }
    let mut h = HitCc::default();
    let mut used = Vec::new();
    for k in keys.iter().filter(|k| CC_KEYS.contains(k)) {
        let v = Fp::from_data(bb[*k]);
        match (*k, duration > 0.0) {
            ("stun" | "sluggish", false) => h.on_hit.push((k.to_string(), v)),
            ("attack@stun" | "attack@sluggish", true) => h.on_hit.push((k["attack@".len()..].to_string(), v)),
            _ => return None,
        }
        used.push(k.to_string());
    }
    let attack = if duration > 0.0 { src.mode_attack } else { src.attack };
    let mut want: Vec<&str> = h.on_hit.iter().map(|x| x.0.as_str()).collect();
    let mut have: Vec<&str> = attack.iter().map(String::as_str).collect();
    want.sort_unstable();
    have.sort_unstable();
    if want != have {
        return None;
    }
    Some((h, used))
}

/// A clause stating a planned crowd control: 停顿 / 晕眩 with the rendered
/// seconds; the owner stun as 技能结束后...晕眩N秒.
fn cc_clause(c: &str, h: &HitCc, shown: &dyn Fn(&str, Fp) -> String) -> bool {
    let word = |k: &str| if k == "stun" { "晕眩" } else { "停顿" };
    h.on_hit.iter().any(|(k, v)| c.contains(word(k)) && c.contains(&format!("{}秒", shown(k, *v))) && !c.contains("技能结束后"))
}

// --------------------------------------------------------------- render ---

fn strip_tags(s: &str) -> String {
    // <@ba.vup> / <$ba.x>... </>
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let is_tag = tail.starts_with("</>") || tail.starts_with("<@") || tail.starts_with("<$");
        if is_tag {
            if let Some(j) = tail.find('>') {
                rest = &tail[j + 1..];
                continue;
            }
        }
        out.push('<');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

fn fmt_number(value: f64, spec: Option<&str>) -> String {
    // scripts/arknights_text_alignment.py fmt_number
    if let Some(spec) = spec {
        let percent = spec.ends_with('%');
        let body = if percent { &spec[..spec.len() - 1] } else { spec };
        let decimals = body.split_once('.').map(|(_, d)| d.len()).unwrap_or(0);
        let shown = if percent { value * 100.0 } else { value };
        let mut t = format!("{:.*}", decimals, shown);
        if t == "-0" {
            t = "0".into();
        }
        return if percent { t + "%" } else { t };
    }
    if value.fract() == 0.0 {
        return format!("{}", value as i64);
    }
    let t = format!("{value:.4}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Interpolate a description with a blackboard (same rules as
/// `scripts/arknights_text_alignment.py render`). Returns (plain text,
/// placeholder formats by key, unresolved keys).
pub fn render(text: &str, bb: &BTreeMap<String, f64>) -> (String, BTreeMap<String, Option<String>>, Vec<String>) {
    let text = text.replace("\\n", "\n");
    let mut out = String::new();
    let mut fmts = BTreeMap::new();
    let mut missing = Vec::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let Some(j) = tail.find('}') else {
            out.push_str(&rest[i..]);
            rest = "";
            break;
        };
        let inner = &tail[..j];
        let (neg, inner) = inner.strip_prefix('-').map(|x| (true, x)).unwrap_or((false, inner));
        let (key, spec) = match inner.split_once(':') {
            Some((k, s)) => (k.trim(), Some(s.trim())),
            None => (inner.trim(), None),
        };
        match bb.get(&key.to_ascii_lowercase()) {
            Some(&v) => {
                out.push_str(&fmt_number(if neg { -v } else { v }, spec));
                fmts.insert(key.to_ascii_lowercase(), spec.map(str::to_string));
            }
            None => {
                missing.push(key.to_string());
                out.push('{');
                out.push_str(&tail[..j]);
                out.push('}');
            }
        }
        rest = &tail[j + 1..];
    }
    out.push_str(rest);
    (strip_tags(&out), fmts, missing)
}

pub fn blackboard(v: &Value) -> BTreeMap<String, f64> {
    let mut bb = BTreeMap::new();
    for item in v.as_array().into_iter().flatten() {
        if let (Some(k), Some(x)) = (item["key"].as_str(), item["value"].as_f64()) {
            bb.insert(k.to_ascii_lowercase(), x);
        }
    }
    bb
}

/// Text clauses (split on ，；。 and newlines).
pub fn clauses(text: &str) -> Vec<String> {
    text.split(|c| matches!(c, '，' | '；' | '。' | '\n' | ',' | ';'))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Neutral remarks that do not describe an effect.
const NEUTRAL: &[&str] = &["技能会自动开启", "自动开启", "可充能", "可以充能", "持续时间无限"];

fn clause_neutral(c: &str) -> bool {
    NEUTRAL.iter().any(|n| c.contains(n))
}

/// A clause that talks about the number of targets (同时攻击3个目标,
/// 攻击目标数+1, 额外攻击一个目标, 可以攻击5个敌人...).
fn mentions_targets(c: &str) -> bool {
    ["同时攻击", "攻击目标数", "额外攻击", "可以攻击", "个目标", "名敌人", "个敌人"].iter().any(|n| c.contains(n))
}

const CN_DIGITS: [&str; 10] = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];

/// The text shows count `n` as a digit or a Chinese numeral (两 = 2).
fn shows_count(text: &str, n: u32) -> bool {
    if text.contains(&n.to_string()) {
        return true;
    }
    match n {
        2 => text.contains('两') || text.contains('二'),
        1..=9 => text.contains(CN_DIGITS[n as usize]),
        _ => false,
    }
}

/// Target count in the text: N for 同时攻击N个, N-1 for 额外攻击N个 /
/// 攻击目标数+N.
fn shows_target_count(text: &str, max_target: u32) -> bool {
    let extra = text.contains("额外") || text.contains("目标数+");
    shows_count(text, max_target) || (extra && shows_count(text, max_target - 1))
}

/// C10-O: what the operator prefab's skill mode (`Modes/<m>` the skill
/// switches into, opprefab.rs) changes about the normal attack while the
/// operator is in it. Default: nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModeCtx {
    /// The skill mode's selector hits every blocked enemy.
    pub all_blocked: bool,
    /// The skill mode's attack damage type differs from the Default mode's.
    pub dtype: Option<DamageType>,
}

/// Classify one skill level by its blackboard / text (the C2 next-attack
/// family and the census labels; a CastSkill + ActiveBuffAbility prefab is
/// compiled by `opskill.rs` instead, see `compile_for`).
pub fn classify(level: &Value) -> (Family, String, Vec<String>) {
    let (f, t, m, _) = classify_full(level, &CcSrc::default());
    (f, t, m)
}

/// `classify` plus the C10-O hit crowd control against the prefab buffs
/// `cc`.
pub fn classify_full(level: &Value, cc: &CcSrc) -> (Family, String, Vec<String>, HitCc) {
    let (f, t, m, h) = classify_inner(level, cc);
    if f.supported() {
        (f, t, m, h)
    } else {
        (f, t, m, HitCc::default())
    }
}

fn classify_inner(level: &Value, cc: &CcSrc) -> (Family, String, Vec<String>, HitCc) {
    let bb = blackboard(&level["blackboard"]);
    let (text, fmts, missing) = render(level["description"].as_str().unwrap_or(""), &bb);
    let skill_type = level["skillType"].as_i64().unwrap_or(0);
    let duration_type = level["durationType"].as_i64().unwrap_or(0);
    let duration = level["duration"].as_f64().unwrap_or(0.0);
    let sp_type = level["spData"]["spType"].as_i64().unwrap_or(0);
    let keys: Vec<&str> = bb.keys().map(String::as_str).collect();
    let fam = |l: &'static str| (Family::Unsupported(l), text.clone(), missing.clone(), HitCc::default());
    if skill_type == 0 || sp_type == 8 {
        return fam("passive");
    }
    if duration_type != 0 {
        return fam("ammo_or_special_duration");
    }
    if keys.iter().any(|k| k.contains("heal")) {
        return fam("heal");
    }
    // C10-O: the crowd-control keys the prefab buffs match are taken out
    // of the key set and their clauses explained (cc_plan / cc_clause).
    let mut hit = HitCc::default();
    let mut keys = keys;
    if keys.iter().any(|k| CC_KEYS.contains(k)) {
        let Some((h, used)) = cc_plan(&bb, &keys, duration, cc) else { return fam("crowd_control") };
        keys.retain(|k| !used.iter().any(|u| u == k));
        hit = h;
    }
    let shown = |k: &str, v: Fp| {
        let bk = if duration > 0.0 && hit.on_hit.iter().any(|x| x.0 == k) { format!("attack@{k}") } else { k.to_string() };
        fmt_number(v.to_f64(), fmts.get(&bk).cloned().flatten().as_deref())
    };
    let cls_all = clauses(&text);
    if !hit.on_hit.is_empty() {
        let n = hit.on_hit.len();
        let each = (0..n).all(|i| {
            let one = HitCc { on_hit: vec![hit.on_hit[i].clone()] };
            cls_all.iter().any(|c| cc_clause(c, &one, &shown))
        });
        if !each {
            return fam("crowd_control_unstated");
        }
    }
    if keys.iter().any(|k| *k == "cnt" || *k == "attack@cnt" || (k.contains("range") && *k != "ability_range_forward_extend")) {
        return fam("multi_target_or_area");
    }
    if keys.iter().any(|k| matches!(*k, "cost" | "talent_scale" | "talent@prob" | "prob" | "attack@prob")) {
        return fam("talent_or_probability_or_cost");
    }
    let cls = clauses(&text);
    if duration > 0.0 {
        // C12-O: duration skills run only as their prefab (opskill.rs).
        return fam("duration_not_prefab_shape");
    }
    // duration 0
    if keys.iter().all(|k| matches!(*k, "atk_scale" | "times" | "max_target")) && keys.contains(&"atk_scale") && text.contains("下次攻击") {
        let max_target = bb.get("max_target").copied().unwrap_or(1.0).max(1.0) as u32;
        for c in &cls {
            let explained = clause_neutral(c)
                || cc_clause(c, &hit, &shown)
                || c.contains("下次攻击")
                || c.contains("伤害")
                || c.contains("连续")
                || c.contains("射击")
                || (max_target > 1 && mentions_targets(c));
            if !explained {
                return fam("next_attack+text_extra");
            }
        }
        let dtype = if text.contains("法术伤害") {
            Some(DamageType::Magical)
        } else if text.contains("真实伤害") {
            Some(DamageType::True)
        } else if text.contains("物理伤害") {
            Some(DamageType::Physical)
        } else {
            None
        };
        let times = bb.get("times").copied().unwrap_or(1.0).max(1.0) as u32;
        return (Family::NextAttack(AttackMod { scale: Fp::from_data(bb["atk_scale"]), times, max_target, dtype }), text, missing, hit);
    }
    if keys.iter().any(|k| k.contains("max_target")) {
        return fam("multi_target_or_area");
    }
    if keys.contains(&"atk_scale") || keys.contains(&"attack@atk_scale") {
        return fam("instant_damage_other");
    }
    fam("other")
}

pub fn compile(skill_table: &Value, skill_id: &str, level: usize) -> Option<SkillDef> {
    compile_for(skill_table, skill_id, level, None)
}

/// Compile skill `skill_id` at `level` for operator `char_id` (None: the
/// skill-id census; a mode switch then refuses). A CastSkill +
/// ActiveBuffAbility prefab compiles through `opskill.rs` (Family::Prefab,
/// or refused with `refusal` = the interpreter label); any other skill by
/// the C2 next-attack family and the C6 prefab gate.
/// BattleController.CreateSkill consumes SkillData.prefabKey,
/// not skillId. The caller must first select the actual skill-table level.
pub(crate) fn level_prefab_id(level: &Value) -> Result<Option<&str>, String> {
    match level.get("prefabId") {
        Some(Value::String(id)) => Ok((!id.is_empty()).then_some(id.as_str())),
        Some(Value::Null) => Ok(None), // SkillData.isValid false: native creates no skill
        _ => Err("selected skill level.prefabId missing or invalid".into()),
    }
}

pub fn compile_for(skill_table: &Value, skill_id: &str, level: usize, char_id: Option<&str>) -> Option<SkillDef> {
    let lv = &skill_table[skill_id]["levels"][level.saturating_sub(1)];
    compile_level(skill_id,lv,char_id)
}

/// Compile the selected SkillData level after the native caller supplied its
/// MainSkill.overridePrefabKey and preprocessing. The semantic skillId stays
/// separate from the physical prefab identity.
pub(crate) fn compile_level(skill_id:&str,lv:&Value,char_id:Option<&str>)->Option<SkillDef>{
    if lv.is_null() {
        return None;
    }
    let prefab_id = match level_prefab_id(lv) {
        Ok(Some(id)) => Some(id.to_string()),
        Ok(None) => return crate::skill_no_level::compile(skill_id, lv),
        Err(_) => None, // an explicit unsupported SkillDef below, not native no-skill
    };
    // One physical-resource producer is shared by mode, replacement-cast
    // and SP-recovery hosts. Only disabling all three restores the old
    // skillId resource lookup; the original prefab_id field stays truthful.
    let native_resources = true;
    let asset_key = { prefab_id.as_deref().unwrap_or("") };
    let mut prefab = None;
    let mut refusal = None;
    let (mut family, text, text_unresolved, hit_cc) = match crate::opskill::compile(char_id, asset_key, lv) {
        Some(r) => {
            let bb = blackboard(&lv["blackboard"]);
            let (text, _, missing) = render(lv["description"].as_str().unwrap_or(""), &bb);
            match r {
                Ok(p) => {
                    let h = p.hit_cc.clone();
                    let f = Family::Prefab { switch: p.mode.is_some() };
                    prefab = Some(std::sync::Arc::new(p));
                    (f, text, missing, h)
                }
                Err(e) => {
                    refusal = Some(crate::opcomp::refusal_label(&e));
                    (Family::Unsupported("prefab_refused"), text, missing, HitCc::default())
                }
            }
        }
        None => {
            if let Some(result)=crate::replacement::compile_extended(char_id,asset_key,lv) {
                let (text,_,missing)=render(lv["description"].as_str().unwrap_or(""),&blackboard(&lv["blackboard"]));
                match result {
                    Ok((am,plan))=>{prefab=Some(std::sync::Arc::new(plan));(Family::NextAttack(am),text,missing,HitCc::default())},
                    Err(why)=>{refusal=Some(why);(Family::Unsupported("replacement_source_refused"),text,missing,HitCc::default())}
                }
            } else {
            let pb = crate::opskillcc::get(asset_key);
            let cc = CcSrc { attack: pb.map(|p| p.attack.as_slice()).unwrap_or(&[]), mode_attack: &[], after: pb.map(|p| p.after.as_slice()).unwrap_or(&[]) };
            let (mut family, text, text_unresolved, mut hit_cc) = classify_full(lv, &cc);
            if text_assert(lv, &family).is_err() {
                family = Family::Unsupported("text_assert_fail");
            }
            family = prefab_gate(asset_key, range_gate(lv, family));
            // a duration skill whose prefab is another shape: the census
            // reads that prefab's classes
            if family == Family::Unsupported("duration_not_prefab_shape") {
                family = Family::Unsupported(if prefab_classes(asset_key).is_some() { "prefab_classes_other" } else { "no_skill_prefab" });
            }
            if !family.supported() {
                hit_cc = HitCc::default();
            }
            (family, text, text_unresolved, hit_cc)
            }
        }
    };
    if family == Family::Unsupported("next_attack+range_change") {
        if let Some(plan) = crate::next_attack_range::compile(lv) {
            prefab = Some(std::sync::Arc::new(crate::opskill::SkillPlan {
                next_attack_range: Some(std::sync::Arc::new(plan)),
                recover_sp_when_affecting: Some(false), ..Default::default()
            }));
            family = Family::Prefab { switch: false }; refusal = None;
        }
    }
    if family == Family::Unsupported("next_attack+text_extra") {
        if let Some(plan) = crate::next_attack_extra::compile(asset_key,lv) {
            prefab = Some(std::sync::Arc::new(crate::opskill::SkillPlan {
                next_attack_extra: Some(std::sync::Arc::new(plan)),
                recover_sp_when_affecting: Some(false), ..Default::default()
            }));
            family = Family::Prefab {switch:false}; refusal = None;
        }
    }
    if family == Family::Unsupported("replacement_source_refused") {
        if let Some(plan)=crate::replacement_remaining::compile(asset_key,lv) {
            prefab=Some(std::sync::Arc::new(crate::opskill::SkillPlan{
                replacement_remaining:Some(std::sync::Arc::new(plan)),recover_sp_when_affecting:Some(false),
                ..Default::default()
            }));
            family=Family::Prefab{switch:false};refusal=None;
        }
    }
    // [STUB CastSkill/ReplacementSkill] Dispatch only the original O01
    // classification. Literal compilers explain every compound clause;
    // they do not capture another worker's area/healing family.
    if matches!(family,Family::Unsupported("crowd_control"|"crowd_control_unstated")) {
        let mut p=crate::opskill::SkillPlan::default();
        p.infinite=true;
        p.recover_sp_when_affecting=Some(false);
        if let Some(plan)=crate::crowd_control::compile(lv){p.crowd=Some(std::sync::Arc::new(plan));}
        else if let Some(plan)=crate::crowd_displacement::compile(lv){p.infinite=plan.infinite();p.displacement=Some(std::sync::Arc::new(plan));}
        else if let Some(plan)=crate::crowd_summons::compile(lv){p.infinite=plan.infinite();p.summons=Some(std::sync::Arc::new(plan));}
        else if let Some(plan)=crate::crowd_special::compile(lv){p.special_cc=Some(std::sync::Arc::new(plan));}
        if p.crowd.is_some()||p.displacement.is_some()||p.summons.is_some()||p.special_cc.is_some(){
            family=Family::Prefab{switch:false};refusal=None;prefab=Some(std::sync::Arc::new(p));
        }
    }
    if family == Family::Unsupported("ammo_or_special_duration") {
        if let Some(plan) = crate::ammo::compile(lv) {
            let mut p = crate::opskill::SkillPlan {
                ammo: Some(std::sync::Arc::new(plan.clone())),
                attack: Some(plan.attack),
                trigger_limit: plan.max_triggers.map(|count| (count, false)),
                infinite: true,
                recover_sp_when_affecting: Some(false),
                discard: Some(vec![]),
                ..Default::default()
            };
            if let Some(token) = &plan.token {
                p.summons = Some(token.summon.clone());
            }
            p.text_diff.clear();
            family = Family::Prefab { switch: false };
            refusal = None;
            prefab = Some(std::sync::Arc::new(p));
        }
    }
    if family == Family::Unsupported("instant_damage_other") {
        if let Some(plan) = crate::instant_damage::compile(lv) {
            let mut p = crate::opskill::SkillPlan::default();
            p.instant_damage = Some(std::sync::Arc::new(plan));
            p.recover_sp_when_affecting = Some(false);
            family = Family::Prefab { switch: false };
            refusal = None;
            prefab = Some(std::sync::Arc::new(p));
        }
    }
    if family == Family::Unsupported("talent_or_probability_or_cost") {
        if let Some(plan) = crate::talent_probability_cost::compile(lv) {
            let mut p = crate::opskill::SkillPlan::default();
            let needs_summon = plan.needs_summon_plan();
            p.infinite = plan.infinite();
            p.discard = plan.manual_close().then_some(vec![]);
            if needs_summon {
                p.summons = Some(std::sync::Arc::new(crate::crowd_summons::Plan::default()));
            }
            let max_uses = plan.value("skill_max_trigger_time").floor_int();
            if max_uses > 0 {
                p.trigger_limit = Some((max_uses as u32, true));
            }
            p.talent_probability_cost = Some(std::sync::Arc::new(plan));
            p.recover_sp_when_affecting = Some(false);
            family = Family::Prefab { switch: false };
            refusal = None;
            prefab = Some(std::sync::Arc::new(p));
        }
    }
    if family == Family::Unsupported("passive") {
        if let Some(plan) = crate::passive::compile(lv) {
            prefab = Some(std::sync::Arc::new(crate::opskill::SkillPlan {
                passive: Some(std::sync::Arc::new(plan)), recover_sp_when_affecting: Some(false), ..Default::default()
            }));
            family = Family::Prefab { switch: false };
            refusal = None;
        }
    }
    if let Some(plan)=prefab.as_mut() {
        if let Err(why)=crate::opskill::bind_cast_fields(std::sync::Arc::make_mut(plan),asset_key)
            .and_then(|()|crate::skill_root_inputs::bind_early_root_buffs(std::sync::Arc::make_mut(plan),asset_key,lv)){
            family=Family::Unsupported("native_cast_fields_missing");
            refusal=Some(why);prefab=None;
        }
    }
    if prefab_id.is_none() {
        family = Family::Unsupported("prefab_id_missing");
        refusal = Some("selected skill level.prefabId missing".into());
        prefab = None;
    }
    let literal_duration=prefab.as_ref().and_then(|p|p.active_buff_text.as_ref()).and_then(|p|p.lp_core.as_ref().and_then(|p|p.duration).or_else(||p.lp_support.as_ref().filter(|p|p.kind==crate::prefab_active_lp_support::Kind::DeckRightmost).map(|_|Fp::ZERO)));
    let sp = &lv["spData"];
    Some(SkillDef {
        skill_id: skill_id.to_string(),
        prefab_id,
        original_blackboard: blackboard(&lv["blackboard"]),
        native_blackboard: crate::active_buff_lifetime::initialized_skill_board(lv),
        skill_type: match lv["skillType"].as_i64().unwrap_or(0) {
            1 => SkillType::Manual,
            2 => SkillType::Auto,
            _ => SkillType::Passive,
        },
        duration_type: lv["durationType"].as_i64().unwrap_or(0),
        duration: literal_duration.unwrap_or_else(||Fp::from_data(lv["duration"].as_f64().unwrap_or(0.0))),
        sp_type: sp["spType"].as_i64().unwrap_or(0),
        sp_cost: Fp::from_data(sp["spCost"].as_f64().unwrap_or(0.0)),
        init_sp: Fp::from_data(sp["initSp"].as_f64().unwrap_or(0.0)),
        increment: Fp::from_data(sp["increment"].as_f64().unwrap_or(0.0)),
        max_charge: sp["maxChargeTime"].as_i64().unwrap_or(1).max(1) as u32,
        family,
        text,
        text_unresolved,
        range_id: lv["rangeId"].as_str().map(str::to_string),
        hit_cc,
        prefab,
        refusal,
    })
}

/// C6 skill prefab logic classes (`data/skill_prefab_classes.json`, made by
/// `m1run --extract-skill-classes <skills.json>`).

/// Skill id -> sorted logic component classes of its prefab (presentation
/// classes dropped).
pub fn extract_prefab_classes(skills_json: &Value) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for (id, e) in skills_json["entities"].as_object().into_iter().flatten() {
        let mut cls: Vec<String> = e["component_classes"].as_object().into_iter().flatten().map(|(k, _)| k.clone()).filter(|k| !crate::component::is_presentation(k)).collect();
        cls.sort();
        cls.dedup();
        out.insert(id.clone(), cls);
    }
    out
}

/// The prefab classes of `skill_id` (`skcom_x[n]` falls back to `skcom_x`).
pub fn prefab_classes(skill_id: &str) -> Option<&'static [String]> {
    static P: std::sync::OnceLock<BTreeMap<String, Vec<String>>> = std::sync::OnceLock::new();
    let p = P.get_or_init(|| serde_json::from_str(crate::rule_data_str!("skill_prefab_classes.json")).expect("data/skill_prefab_classes.json"));
    p.get(skill_id).or_else(|| skill_id.split_once('[').and_then(|(base, _)| p.get(base))).map(Vec::as_slice)
}

/// C6 migration of the C2 families onto the skill prefab classes: a family
/// runs only when the prefab is the component shape it stands for --
/// attribute: CastSkill + ActiveBuffAbility (the skill buff on the owner;
/// `SelfSelector` allowed); next attack: ReplacementSkill /
/// ReplacementSkillFixed + one normal-attack class (MeleeAttack /
/// RangedAttack / MultiMeleeAttack / MultiRangedAttack) with the C1 attack
/// selectors (`ReadySkillEffect` taken as the skill-ready visual 假设：
///). Any other prefab class (auras, wrappers, attach/detach
/// skills, secondary filters,...) is refused; a skill without a prefab
/// entry is refused.
/// The ordinary next-attack classification below (no extended replacement
/// shape) plus a compiling native ReplacementSkill profile.
pub(crate) fn native_next_attack(char_id: Option<&str>, asset_key: &str, lv: &Value) -> bool {
    if crate::replacement::compile_extended(char_id, asset_key, lv).is_some() {
        return false;
    }
    let pb = crate::opskillcc::get(asset_key);
    let cc = CcSrc { attack: pb.map(|p| p.attack.as_slice()).unwrap_or(&[]), mode_attack: &[], after: pb.map(|p| p.after.as_slice()).unwrap_or(&[]) };
    let family = classify_full(lv, &cc).0;
    if text_assert(lv, &family).is_err() {
        return false;
    }
    let Family::NextAttack(am) = prefab_gate(asset_key, range_gate(lv, family)) else {
        return false;
    };
    let bb = blackboard(&lv["blackboard"]);
    crate::replacement::hosts(char_id, asset_key, am.times, am.max_target, &|k| bb.get(&k.to_ascii_lowercase()).copied())
}

pub fn prefab_gate(skill_id: &str, family: Family) -> Family {
    if !family.supported() {
        return family;
    }
    let Some(cls) = prefab_classes(skill_id) else {
        return Family::Unsupported("no_skill_prefab");
    };
    let has = |c: &str| cls.iter().any(|x| x == c);
    let ok = match family {
        // compiled from the prefab itself (opskill.rs)
        Family::Prefab { .. } => true,
        Family::NextAttack(_) => {
            (has("ReplacementSkill") || has("ReplacementSkillFixed"))
                && cls.iter().filter(|c| matches!(c.as_str(), "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "MultiRangedAttack")).count() == 1
                && cls.iter().all(|c| {
                    matches!(
                        c.as_str(),
                        "ReplacementSkill" | "ReplacementSkillFixed" | "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "MultiRangedAttack" | "AdvancedSelector" | "BlockedOrAdvancedSelector" | "AutoLoadBoxRange" | "SelectorTrigger" | "ReadySkillEffect"
                    )
                })
        }
        Family::Unsupported(_) => true,
    };
    if ok {
        family
    } else {
        Family::Unsupported("prefab_classes_other")
    }
}

/// C6 AutoLoadBoxRange: a duration skill with a level `rangeId` runs with
/// that range while active; a next-attack skill with one is refused (when
/// the armed skill's range applies is not read 假设：).
pub fn range_gate(level: &Value, family: Family) -> Family {
    if level["rangeId"].as_str().is_some() && matches!(family, Family::NextAttack(_)) {
        return Family::Unsupported("next_attack+range_change");
    }
    family
}

/// Text assertion for a covered skill: every executed modifier's attribute
/// word and rendered value appear in the description; next-attack skills
/// say 下次攻击 and show atk_scale (and times when > 1).
pub fn text_assert(level: &Value, family: &Family) -> Result<(), String> {
    let key = level["prefabId"].as_str().and_then(crate::replacement::scale_key).unwrap_or("atk_scale");
    text_assert_scale_key(level,family,key)
}
pub(crate) fn text_assert_scale_key(level:&Value,family:&Family,scale_key:&str)->Result<(),String>{
    let bb = blackboard(&level["blackboard"]);
    let (text, fmts, _) = render(level["description"].as_str().unwrap_or(""), &bb);
    match family {
        // C12-O: opcomp::text_check at compile (opskill.rs); a mismatch is
        // listed, the prefab runs.
        Family::Prefab { .. } => Ok(()),
        Family::NextAttack(AttackMod { scale, times, max_target, .. }) => {
            if *max_target > 1 && !shows_target_count(&text, *max_target) {
                return Err(format!("max_target {max_target} missing in {text}"));
            }
            if !text.contains("下次攻击") {
                return Err(format!("下次攻击 missing in {text}"));
            }
            let spec = fmts.get(scale_key).cloned().flatten();
            let shown = fmt_number(scale.to_f64(), spec.as_deref());
            if !text.contains(&shown) {
                return Err(format!("atk_scale {shown} missing in {text}"));
            }
            if *times > 1 && !shows_count(&text, *times) {
                return Err(format!("times {times} missing in {text}"));
            }
            Ok(())
        }
        Family::Unsupported(_) => Ok(()),
    }
}

/// Census over every skill of every playable character (profession not
/// TOKEN / TRAP), at the skill's top level.
#[derive(Debug, Default, serde::Serialize)]
pub struct SkillCensus {
    pub skills: usize,
    pub covered: usize,
    /// C6: covered skills that change the attack range (level `rangeId`).
    pub covered_with_range_change: usize,
    /// C6: the covered skill ids (family label), for the prefab class map.
    pub covered_ids: BTreeMap<String, String>,
    pub covered_by_family: BTreeMap<String, usize>,
    pub uncovered_by_family: BTreeMap<String, usize>,
    pub text_assert_pass: usize,
    pub text_assert_fail: Vec<String>,
    pub by_skill_type: BTreeMap<String, usize>,
}

pub fn census(character_table: &Value, skill_table: &Value) -> SkillCensus {
    let mut ids = std::collections::BTreeSet::new();
    for (_, c) in character_table.as_object().into_iter().flatten() {
        if matches!(c["profession"].as_str(), Some("TOKEN") | Some("TRAP")) {
            continue;
        }
        for s in c["skills"].as_array().into_iter().flatten() {
            if let Some(id) = s["skillId"].as_str() {
                ids.insert(id.to_string());
            }
        }
    }
    let mut out = SkillCensus::default();
    for id in ids {
        let levels = skill_table[&id]["levels"].as_array().cloned().unwrap_or_default();
        let Some(top) = levels.last() else { continue };
        out.skills += 1;
        let n = levels.len();
        let fam = compile(skill_table, &id, n).map(|d| d.family).unwrap_or(Family::Unsupported("no_level"));
        let st = match top["skillType"].as_i64().unwrap_or(0) {
            1 => "manual",
            2 => "auto",
            _ => "passive",
        };
        *out.by_skill_type.entry(st.to_string()).or_default() += 1;
        let checked = if fam.supported() { text_assert(top, &fam) } else { Ok(()) };
        if let Err(e) = &checked {
            // A covered shape whose numbers the text does not show is not
            // run (compile demotes it the same way).
            out.text_assert_fail.push(format!("{id}: {e}"));
            *out.uncovered_by_family.entry("text_assert_fail".to_string()).or_default() += 1;
        } else if fam.supported() {
            out.covered += 1;
            out.covered_with_range_change += usize::from(top["rangeId"].as_str().is_some());
            out.covered_ids.insert(id.clone(), fam.label().to_string());
            out.text_assert_pass += 1;
            *out.covered_by_family.entry(fam.label().to_string()).or_default() += 1;
        } else {
            *out.uncovered_by_family.entry(fam.label().to_string()).or_default() += 1;
        }
    }
    out
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn render_matches_python_rules() {
        let mut bb = BTreeMap::new();
        bb.insert("atk".to_string(), 0.1);
        bb.insert("attack_speed".to_string(), 10.0);
        let (t, f, m) = render("攻击力<@ba.vup>+{atk:0%}</>，攻击速度<@ba.vup>+{attack_speed}</>", &bb);
        assert_eq!(t, "攻击力+10%，攻击速度+10");
        assert_eq!(f["atk"], Some("0%".to_string()));
        assert_eq!(f["attack_speed"], None);
        assert!(m.is_empty());
    }

    #[test]
    fn classify_next_attack_and_duration_skills() {
        let atk_up = json!({"description": "攻击力<@ba.vup>+{atk:0%}</>", "skillType": 1, "durationType": 0, "duration": 20.0,
            "spData": {"spType": 1, "maxChargeTime": 1, "spCost": 50, "initSp": 0, "increment": 1.0},
            "blackboard": [{"key": "atk", "value": 0.1}]});
        // C12-O: a duration skill runs only as its prefab (opskill.rs).
        let (f, _, _) = classify(&atk_up);
        assert_eq!(f, Family::Unsupported("duration_not_prefab_shape"));
        let kroos = json!({"description": "下次攻击时连续射击<@ba.vup>{times}</>次，每次射击造成相当于攻击力<@ba.vup>{atk_scale:0%}</>的物理伤害",
            "skillType": 2, "durationType": 0, "duration": 0.0, "spData": {"spType": 2, "maxChargeTime": 1, "spCost": 5, "initSp": 0, "increment": 1.0},
            "blackboard": [{"key": "atk_scale", "value": 1.0}, {"key": "times", "value": 2.0}]});
        let (f, _, _) = classify(&kroos);
        assert_eq!(f, Family::NextAttack(AttackMod { scale: Fp::ONE, times: 2, max_target: 1, dtype: Some(DamageType::Physical) }));
        assert!(text_assert(&kroos, &f).is_ok());
        // an unexplained clause keeps the skill uncovered
        let excu = json!({"description": "攻击力<@ba.vup>+{atk:0%}</>，攻击时对攻击范围内的所有敌人应用特性加成", "skillType": 1, "durationType": 0, "duration": 25.0,
            "spData": {"spType": 1, "maxChargeTime": 1, "spCost": 45, "initSp": 11, "increment": 1.0}, "blackboard": [{"key": "atk", "value": 0.2}]});
        assert_eq!(classify(&excu).0, Family::Unsupported("duration_not_prefab_shape"));
    }
}
