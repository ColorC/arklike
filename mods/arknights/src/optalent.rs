//! Operator talents and traits (C3), classified like skills: by blackboard
//! shape plus a text guard, never by operator list.
//!
//! Talents (`character_table.talents.candidates`, the last candidate the
//! squad entry unlocks by phase / level / potential):
//!
//! * `SelfAttribute` -- every blackboard key is an attribute key and every
//!   clause of the description is "<attribute word> +/-<value>" for one of
//!   them (potential remarks `（+2%）` removed). The value's own `%`
//!   decides MULTIPLIER, a bare number ADDITION (same rule as
//!   `SkillAttrFormula`); `base_attack_time` without a number is ADDITION
//!   假设：. C11-O: a census label only -- the talent runs from its
//!   prefab talent objects through the component interpreter (opcomp.rs,
//!   backend `OperatorPrefabTalent`); C2's direct buff is gone.
//! * `InitialCost` -- blackboard {cost} and the text says 初始部署费用:
//!   + cost to the battle's initial cost when the operator is in the squad
//!   (backend `TalentInitialCost`).
//! * `BornSp` -- blackboard {sp} and the whole text is 部署后立即获得N点技力:
//!   + N SP when deployed (backend `TalentBornSp`).
//! * C4 `Conditional` -- conditional trigger shapes (`cond.rs`: blocking
//!   count, deploy window, field-time / kill stacks, target-conditioned atk /
//!   damage scale, fixed penetration), tried before the labels below.
//! * anything else -> `OperatorTalent` refusal (family in the census).
//!
//! Traits (`character_table.description`, subProfession trait line, plus
//! `trait.candidates.blackboard`): a trait is covered when every clause
//! is one of the executed families (block count from attributes, magic
//! damage, fly-first, cost on kill).

use crate::attributes::{Attr, FormulaItem};
use crate::fp::Fp;
use crate::skill::{blackboard, clauses, render};
use serde_json::Value;
use std::collections::BTreeMap;

pub type Mods = Vec<(Attr, FormulaItem, Fp)>;

#[derive(Clone, Debug, PartialEq)]
pub enum TalentFamily {
    SelfAttribute(Mods),
    InitialCost(i64),
    /// 部署后立即获得N点技力: + N SP on deploy.
    BornSp(Fp),
    /// C4 conditional trigger parts (`cond.rs`).
    Conditional(Vec<crate::cond::CondPart>),
    Unsupported(&'static str),
}

impl TalentFamily {
    pub fn label(&self) -> &'static str {
        match self {
            TalentFamily::SelfAttribute(_) => "self_attribute",
            TalentFamily::InitialCost(_) => "initial_cost",
            TalentFamily::BornSp(_) => "born_sp",
            TalentFamily::Conditional(_) => "conditional",
            TalentFamily::Unsupported(l) => l,
        }
    }
}

/// Words a talent description uses for an attribute.
pub fn words(a: Attr) -> &'static [&'static str] {
    match a {
        Attr::MaxHp => &["生命上限", "最大生命值", "生命值", "生命"],
        Attr::Atk => &["攻击力"],
        Attr::Def => &["防御力"],
        Attr::MagicResistance => &["法术抗性"],
        Attr::Cost => &["部署费用", "费用"],
        Attr::AttackSpeed => &["攻击速度"],
        Attr::BaseAttackTime => &["攻击间隔"],
        Attr::MoveSpeed => &["移动速度"],
        Attr::BlockCnt => &["阻挡数"],
        Attr::TauntLevel => &["嘲讽"],
        Attr::SpRecoveryPerSec => &["技力自然回复速度", "技力回复速度"],
        Attr::SpRecoverRatio => &["技力回复倍率", "技力回复速度"],
        Attr::AbilityRangeForwardExtend => &["攻击范围","攻击距离"],
        Attr::OneMinusStatusResistance => &["状态抗性"],
        // L1: no operator talent text names it (enemy blackboards only).
        Attr::DefPenetrate => &[],
        Attr::HpRecoveryPerSec | Attr::HpRecoveryPerSecByMaxHpRatio => &["每秒回复", "生命回复"],
        Attr::BaseForceLevel => &["力度"],
        Attr::MassLevel => &["重量"],
        Attr::SlowDown => &[], // Raw-only Host; do not infer a new talent.
    }
}

/// Remove potential remarks `（+2%）` / `(+2)`.
fn drop_parens(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in s.chars() {
        match ch {
            '（' | '(' => depth += 1,
            '）' | ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn num_text(v: f64) -> String {
    let t = format!("{v:.4}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Words that put a condition or another target on a clause.
const SCOPE: &[&str] = &["在场时", "所有", "周围", "攻击范围内", "当", "时，", "部署后", "随机", "隐匿", "受到", "优先", "浮游", "自身与", "同类效果", "期间", "每"];

pub fn classify(cand: &Value) -> (TalentFamily, String) {
    let bb = blackboard(&cand["blackboard"]);
    let (text, _, _) = render(cand["description"].as_str().unwrap_or(""), &bb);
    let text = drop_parens(&text);
    let fam = |l: &'static str| (TalentFamily::Unsupported(l), text.clone());
    if bb.is_empty() {
        return fam("no_blackboard");
    }
    let keys: Vec<&str> = bb.keys().map(String::as_str).collect();
    if keys == ["cost"] {
        if text.contains("初始部署费用") && text.contains(&num_text(bb["cost"])) {
            return (TalentFamily::InitialCost(bb["cost"].round() as i64), text);
        }
        return fam("cost_other");
    }
    if keys == ["sp"] {
        let want = format!("部署后立即获得{}点技力", num_text(bb["sp"]));
        if clauses(&text).iter().all(|c| *c == want) {
            return (TalentFamily::BornSp(Fp::from_data(bb["sp"])), text);
        }
        return fam("sp_other");
    }
    // C4: conditional trigger shapes (cond.rs) before the C3 labels.
    if let Some(parts) = crate::cond::classify_operator(&text, &bb) {
        return (TalentFamily::Conditional(parts), text);
    }
    let mut attrs = Vec::new();
    for k in &keys {
        match Attr::from_bb_key(k) {
            Some(a) => attrs.push((a, bb[*k])),
            None => return fam(if keys.iter().any(|k| k.contains("prob")) { "probability" } else { "attribute+other_keys" }),
        }
    }
    if SCOPE.iter().any(|w| text.contains(w)) {
        return fam("conditional_or_other_targets");
    }
    let mut mods = Vec::new();
    let cls = clauses(&text);
    for (a, v) in &attrs {
        let ws = words(*a);
        let pct = format!("{}%", num_text((v * 100.0).abs()));
        let plain = num_text(v.abs());
        let clause = cls.iter().find(|c| ws.iter().any(|w| c.contains(w)));
        let Some(c) = clause else { return fam("text_assert_fail") };
        let item = if c.contains(&pct) {
            FormulaItem::Multiplier
        } else if c.contains(&format!("+{plain}")) || c.contains(&format!("-{plain}")) || c.contains(&format!("{plain}/秒")) {
            FormulaItem::Addition
        } else if *a == Attr::BaseAttackTime {
            FormulaItem::Addition
        } else {
            return fam("text_assert_fail");
        };
        if *v != 0.0 {
            mods.push((*a, item, Fp::from_data(*v)));
        }
    }
    // Every clause must be one of the attribute clauses (增大 / 但 joiners ok).
    for c in &cls {
        if !attrs.iter().any(|(a, _)| words(*a).iter().any(|w| c.contains(w))) {
            return fam("text_extra");
        }
    }
    (TalentFamily::SelfAttribute(mods), text)
}

/// The candidate a squad entry has: the last one whose phase / level /
/// potential requirement is met.
pub fn active_candidate<'a>(talent: &'a Value, phase: i64, level: i64, potential: i64) -> Option<&'a Value> {
    let mut best = None;
    for cand in talent["candidates"].as_array().into_iter().flatten() {
        let u = &cand["unlockCondition"];
        let ph = u["phase"].as_i64().or_else(|| u["phase"].as_str().map(|s| if s.ends_with('2') { 2 } else if s.ends_with('1') { 1 } else { 0 })).unwrap_or(0);
        let lv = u["level"].as_i64().unwrap_or(1);
        let pot = cand["requiredPotentialRank"].as_i64().unwrap_or(0);
        if (phase > ph || (phase == ph && level >= lv)) && potential >= pot {
            best = Some(cand);
        }
    }
    best
}

// ---------------------------------------------------------------- traits ---

#[derive(Clone, Debug, PartialEq)]
pub enum TraitFamily {
    /// Every clause executed; `cost_on_kill` is the charger trait value.
    Covered { cost_on_kill: Option<i64> },
    Unsupported(String),
}

fn trait_clause_ok(c: &str) -> bool {
    (c.starts_with("能够阻挡") && c.ends_with("敌人") && !c.contains("攻击"))
        || c == "攻击造成法术伤害"
        || c == "优先攻击空中单位"
        || c == "击杀敌人后获得1点部署费用"
        || c == "撤退时返还初始部署费用"
        || c == "恢复友方单位生命"
}

/// Trait text rendered with the trait blackboard (last candidate).
pub fn trait_text(ch: &Value) -> String {
    let bb = ch["trait"]["candidates"].as_array().and_then(|a| a.last()).map(|c| blackboard(&c["blackboard"])).unwrap_or_default();
    render(ch["description"].as_str().unwrap_or(""), &bb).0
}

/// C10-O trait clauses the operator prefab's attack modes (opprefab.rs)
/// confirm, or that have no M1 effect:
/// * 同时攻击阻挡的所有敌人 -- the Default mode selector hits every blocked
///   enemy (`ModeAttack::all_blocked`);
/// * 技能开启时普通攻击会造成法术伤害 -- the Default mode attack is
///   PHYSICAL and every skill mode's attack is MAGICAL;
/// * 高精度的近距离射击 -- a plain single-target RangedAttack (no mechanism
///   beyond the range table; PRTS 重射手);
/// * 再部署时间大幅度减少 -- redeploy time only (M1 has no retreat /
///   redeploy, as 撤退时返还初始部署费用).
fn trait_clause_mode_ok(c: &str, char_id: Option<&str>) -> bool {
    use crate::opprefab::{default_mode, modes};
    let Some(id) = char_id else { return c == "再部署时间大幅度减少" };
    let d = default_mode(id);
    match c {
        "同时攻击阻挡的所有敌人" => d.is_some_and(|m| m.all_blocked()),
        "技能开启时普通攻击会造成法术伤害" => {
            let sk: Vec<_> = modes(id).into_iter().flatten().filter(|(k, _)| k.len() == 2 && k[..1].eq_ignore_ascii_case("s")).map(|(_, m)| m).collect();
            d.is_some_and(|m| m.damage_type == 1) && !sk.is_empty() && sk.iter().all(|m| m.damage_type == 2)
        }
        "高精度的近距离射击" => d.is_some_and(|m| m.class == "RangedAttack" && m.single()),
        // lord: UnitMode `_combat` MeleeAttack + `_attack` RangedAttack.
        "可以进行远程攻击" => d.is_some_and(|m| m.combat_split() && m.class == "RangedAttack"),
        "再部署时间大幅度减少" => true,
        // C18 (`2`): the swordmaster's two hits are the
        // Default `_attack` MultiMeleeAttack's two spells (attack_timing.rs).
        "普通攻击连续造成两次伤害" => {
            ["Attack", "Combat"].iter().filter_map(|s| crate::attack_timing::lookup(id, "Default", s)).map(|r| crate::attack_timing::compile(Some(r), false).is_ok_and(|t| t.n_spells == 1)).fold(None, |acc: Option<bool>, ok| Some(acc.unwrap_or(true) && ok)) == Some(true)
        }
        _ => false,
    }
}

pub fn classify_trait(ch: &Value) -> TraitFamily {
    classify_trait_for(ch, None)
}

/// `char_id` lets the trait read the operator prefab (C10-O).
pub fn classify_trait_for(ch: &Value, char_id: Option<&str>) -> TraitFamily {
    let text = trait_text(ch);
    // A7: the CammouTrait object runs as its prefab (opcomp::compile_trait).
    if char_id.is_some_and(crate::cammou_funnel::owns) { return TraitFamily::Unsupported(text); }
    if crate::trait_support::covered(ch) { return TraitFamily::Covered { cost_on_kill: None }; }
    if crate::equipment_trait_hosts::support(ch,2,i64::MAX,5).is_some() { return TraitFamily::Covered { cost_on_kill: None }; }
    if crate::trait_combat::covered(ch) { return TraitFamily::Covered { cost_on_kill: None }; }
    if crate::trait_summon::covered(ch) { return TraitFamily::Covered { cost_on_kill: None }; }
    let mut cost_on_kill = None;
    for c in clauses(&text) {
        // lord: 但此时攻击力降低至N% = the `_attack` atk scale from the trait
        // blackboard (UpdateAtkScaleByTraitData), N shown.
        if c.starts_with("但此时攻击力降低至") {
            let bb = ch["trait"]["candidates"].as_array().and_then(|a| a.last()).map(|c| blackboard(&c["blackboard"])).unwrap_or_default();
            let ok = char_id.and_then(crate::opprefab::default_mode).is_some_and(|m| m.combat_split() && m.trait_atk_scale > 0.0)
                && bb.len() == 1
                && bb.get("atk_scale").is_some_and(|v| c == format!("但此时攻击力降低至{}%", num_text(v * 100.0)));
            if !ok {
                return TraitFamily::Unsupported(text);
            }
            continue;
        }
        if !trait_clause_ok(&c) && !trait_clause_mode_ok(&c, char_id) {
            return TraitFamily::Unsupported(text);
        }
        if c.starts_with("击杀敌人后获得") {
            let bb = ch["trait"]["candidates"].as_array().and_then(|a| a.last()).map(|c| blackboard(&c["blackboard"])).unwrap_or_default();
            match bb.get("cost") {
                Some(v) if bb.len() == 1 && (*v - 1.0).abs() < 1e-9 => cost_on_kill = Some(1),
                _ => return TraitFamily::Unsupported(text),
            }
        }
    }
    TraitFamily::Covered { cost_on_kill }
}

#[derive(Debug, Default, serde::Serialize)]
pub struct OperatorCensus {
    pub talents: usize,
    pub talents_covered: usize,
    pub talents_covered_by_family: BTreeMap<String, usize>,
    pub talents_uncovered_by_family: BTreeMap<String, usize>,
    pub operators: usize,
    pub traits_covered_operators: usize,
    pub traits_covered_by_text: BTreeMap<String, usize>,
    pub traits_uncovered_by_text: BTreeMap<String, usize>,
    /// Review round 1 (F7): of the text-uncovered traits, those whose prefab
    /// trait object compiles (opcomp::compile_trait, top candidate)...
    pub traits_prefab_covered: usize,
    /// ... and the refusal labels of the rest that have a trait object.
    pub traits_prefab_refused: BTreeMap<String, usize>,
    /// UnitMode `_generalAbilities` (opcomp::compile_mode_general): modes
    /// that compile / refusal labels of the modes that do not.
    pub mode_general_modes_ok: usize,
    pub mode_general_modes_refused: BTreeMap<String, usize>,
}

/// Every talent of every playable character at its top candidate, and the
/// trait of every playable character.
pub fn census(character_table: &Value) -> OperatorCensus {
    let mut out = OperatorCensus::default();
    for (id, c) in character_table.as_object().into_iter().flatten() {
        if !id.starts_with("char_") || matches!(c["profession"].as_str(), Some("TOKEN") | Some("TRAP")) {
            continue;
        }
        out.operators += 1;
        for (ti, t) in c["talents"].as_array().into_iter().flatten().enumerate() {
            let Some(top) = t["candidates"].as_array().and_then(|a| a.last()) else { continue };
            out.talents += 1;
            // C11-O: who runs it (opcomp::route, skill 1's mode).
            match crate::opcomp::route(top, id, ti, None) {
                crate::opcomp::Route::Refused(l) => *out.talents_uncovered_by_family.entry(l).or_default() += 1,
                r => {
                    out.talents_covered += 1;
                    let label = match &r {
                        crate::opcomp::Route::Legacy(TalentFamily::Conditional(p)) => format!("conditional/{}", p.iter().map(|x| x.label()).collect::<Vec<_>>().join("+")),
                        crate::opcomp::Route::Legacy(f) => f.label().into(),
                        crate::opcomp::Route::CardCost(_) => "deck_card_cost".into(),
                        _ => "prefab".into(),
                    };
                    *out.talents_covered_by_family.entry(label).or_default() += 1;
                }
            }
        }
        let text = trait_text(c);
        match classify_trait_for(c, Some(id)) {
            TraitFamily::Covered { .. } => {
                out.traits_covered_operators += 1;
                *out.traits_covered_by_text.entry(text).or_default() += 1;
            }
            TraitFamily::Unsupported(_) => {
                *out.traits_uncovered_by_text.entry(text).or_default() += 1;
                let top = c["trait"]["candidates"].as_array().and_then(|a| a.last());
                match top.and_then(|t| crate::opcomp::compile_trait(id, t)) {
                    Some(Ok(_)) => out.traits_prefab_covered += 1,
                    Some(Err(e)) => *out.traits_prefab_refused.entry(crate::opcomp::refusal_label(&e)).or_default() += 1,
                    None => {}
                }
            }
        }
        for (_, r) in crate::opcomp::compile_mode_general(id) {
            match r {
                Ok(_) => out.mode_general_modes_ok += 1,
                Err(e) => *out.mode_general_modes_refused.entry(crate::opcomp::refusal_label(&e)).or_default() += 1,
            }
        }
    }
    out
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn self_attribute_talents_follow_the_text() {
        let melan = json!({"description": "攻击力+8%", "blackboard": [{"key": "atk", "value": 0.08}]});
        assert_eq!(classify(&melan).0, TalentFamily::SelfAttribute(vec![(Attr::Atk, FormulaItem::Multiplier, Fp::from_data(0.08))]));
        let orchid = json!({"description": "攻击速度+9", "blackboard": [{"key": "attack_speed", "value": 9.0}]});
        assert_eq!(classify(&orchid).0, TalentFamily::SelfAttribute(vec![(Attr::AttackSpeed, FormulaItem::Addition, Fp::from_int(9))]));
        let pot = json!({"description": "生命上限+8%<@ba.talpu>（+2%）</>，攻击力+8%<@ba.talpu>（+2%）</>", "blackboard": [{"key": "atk", "value": 0.08}, {"key": "max_hp", "value": 0.08}]});
        assert!(matches!(classify(&pot).0, TalentFamily::SelfAttribute(ref m) if m.len() == 2));
        // a target-priority clause is not executed -> not half-run
        let stward = json!({"description": "攻击力+6%，优先攻击防御力最高的敌人", "blackboard": [{"key": "atk", "value": 0.06}]});
        assert!(matches!(classify(&stward).0, TalentFamily::Unsupported(_)));
        let doberm = json!({"description": "在场时，所有三星干员的攻击力+11%", "blackboard": [{"key": "atk", "value": 0.11}]});
        assert!(matches!(classify(&doberm).0, TalentFamily::Unsupported(_)));
        let lava = json!({"description": "部署后立即获得{sp}<@ba.talpu>（+5）</>点技力", "blackboard": [{"key": "sp", "value": 35.0}]});
        assert_eq!(classify(&lava).0, TalentFamily::BornSp(Fp::from_int(35)));
        let texas = json!({"description": "编入队伍后，额外获得2点初始部署费用", "blackboard": [{"key": "cost", "value": 2.0}]});
        assert_eq!(classify(&texas).0, TalentFamily::InitialCost(2));
    }
}
