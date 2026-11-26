//! C11-O operator prefabs through the component interpreter.
//!
//! An operator talent is the prefab's talent object(s) -- `Talents/<n>`,
//! `Others/Talents/<n>`, `Others/Direction/Talents/<n>`,
//! `Modes/Default[/Body]/Talent(s)/<n>` and their child objects -- with the
//! character_table talent candidate `n` (1-based) as the Talent container's
//! blackboard. `compile_talent` hands those objects to the same compiler
//! enemy prefabs use (`component::compile_operator`: PassiveBuffAbility,
//! ToggleablePassiveBuffAbility + checkers, AuraAbility / GlobalAuraAbility
//! + validators, buffs bound by `component::bind_buff`, templates through
//! the C8 node interpreter or the C3 subset); `systems/components.rs` runs
//! the result on the operator. An object that does not compile refuses the
//! whole talent.
//!
//! Text: the description is still asserted against what runs
//! (`text_check`): every attribute modifier's word and value is shown, and
//! every blackboard key the description renders is read by the compiled
//! objects. The prefab is the original method, so a mismatch does not
//! refuse; it is listed (`TalentPlan::text_diff`, census
//! `talent_text_diffs`).
//!
//! `data/operator_prefabs.json` is made by `m1run --extract-operator-prefabs
//! <bindings dir> <out> [buff_template_data.json]` from
//! `runtime/local/interpreter/bindings/operators.json` (rule-spec APK).

use crate::component::{CAbility, CKind};
use crate::prefab::{Comp, EnemyPrefab, TemplateInfo};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// One talent's objects.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TalentObjs {
    /// Logic components of the base objects (outside `Modes`, or under
    /// `Modes/Default`), prefab order.
    pub comps: Vec<Comp>,
    /// Modes whose copy of the objects differs from the base (`*`: no base
    /// object at all). The talent changes when that mode is current, which
    /// M1 does not switch for operators: a skill mode `S<n>` refuses the
    /// talent when skill n is the selected one, any other mode always.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variant_modes: Vec<String>,
    /// C12-O (only added): the objects of each variant mode (`Modes/<m>`
    /// copy), compiled when the selected skill switches into that mode.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mode_comps: BTreeMap<String, Vec<Comp>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OpPrefabs {
    pub schema: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// char id -> Talent object name (`1`, `1+`, `-1`...; a candidate's
    /// `prefabKey`) -> objects.
    pub ops: BTreeMap<String, BTreeMap<String, TalentObjs>>,
    /// C12-O (only added): char id -> `Character._modes` in order (mode
    /// object names under `Modes/`; SwitchMode indexes this list).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modes: BTreeMap<String, Vec<String>>,
    /// C12-O (only added): char id -> mode -> logic objects under that mode
    /// outside its normal attack and talents (`<rel path>:<Class>`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mode_others: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// C12-O (only added): skill id -> logic components of the skill prefab
    /// (`bindings/skills.json`), for prefabs whose logic classes are
    /// CastSkill + ActiveBuffAbility (+ SelfSelector, BuffAfterAffecting)
    /// only (opskill.rs).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub skills: BTreeMap<String, Vec<Comp>>,
    /// P3 (11-19, only added): skill id -> logic components of the skill
    /// prefabs whose logic classes are one CastSkill + one attack ability
    /// (MeleeAttack / RangedAttack / MultiMeleeAttack / MultiRangedAttack)
    /// + its selector (and its AutoLoadBoxRange), with an optional
    /// BuffToOwner (texas S2: CastSkill +
    /// MultiRangedAttack + BuffToOwner ON_SPELL_ON charge_cost). Kept apart
    /// from `skills`, which routes to the CastSkill + ActiveBuffAbility host.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cast_skills: BTreeMap<String, Vec<Comp>>,
    /// Buff templates the operator objects reference and that the enemy
    /// closure (`data/unit_prefabs.json`) lacks; body only when every node
    /// kind is executable (same rule as the enemy extractor).
    pub templates: BTreeMap<String, TemplateInfo>,
}


pub fn data() -> &'static OpPrefabs {
    static P: OnceLock<OpPrefabs> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str(crate::rule_data_str!("operator_prefabs.json")).expect("data/operator_prefabs.json"))
}

/// (mode name or None, talent name, object root path) of a component path.
fn talent_of(path: &str) -> Option<(Option<String>, String, String)> {
    let segs: Vec<&str> = path.split('/').collect();
    let i = segs.iter().position(|s| *s == "Talents" || *s == "Talent")?;
    let name = segs.get(i + 1)?;
    let mode = segs.iter().position(|s| *s == "Modes").and_then(|m| segs.get(m + 1)).map(|s| s.to_string());
    Some((mode, name.to_string(), segs[..i + 2].join("/")))
}

/// Build `data/operator_prefabs.json` from the bindings directory.
pub fn extract(dir: &std::path::Path, templates_path: &std::path::Path) -> Result<Value, String> {
    let rd = |p: &std::path::Path| -> Result<Value, String> {
        let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let t = t.replace(": -Infinity", ": null").replace(": Infinity", ": null").replace(": NaN", ": null");
        serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
    };
    let all_templates = rd(templates_path)?;
    let ops = rd(&dir.join("operators.json"))?;
    let mut out = OpPrefabs { schema: "ak_game.operator-prefabs.v1".into(), source: format!("{} ({})", ops["apk"].as_str().unwrap_or(""), ops["generated_at"].as_str().unwrap_or("")), ..Default::default() };
    let mut used = BTreeSet::new();
    for (id, e) in ops["entities"].as_object().into_iter().flatten() {
        // talent name -> mode ("" = base) -> (relative path, class, fields) signature + comps
        let mut by: BTreeMap<String, BTreeMap<String, (Vec<String>, Vec<Comp>)>> = BTreeMap::new();
        for c in e["components"].as_array().into_iter().flatten() {
            let path = c["go_path"].as_str().unwrap_or("");
            // every object name under Talents (`1`, `2`, `1+`, `-1`, `0`,
            // ...): a talent candidate names its object by `prefabKey`
            let Some((mode, name, root)) = talent_of(path) else { continue };
            let class = c["class"].as_str().unwrap_or("");
            let kind = c["kind"].as_str().unwrap_or("");
            if class.is_empty() || crate::component::is_presentation(class) || !crate::component::is_logic_kind(kind, class) {
                continue;
            }
            let m = match mode.as_deref() {
                None | Some("Default") => String::new(),
                Some(o) => o.to_string(),
            };
            let rel = path.strip_prefix(root.as_str()).unwrap_or("").to_string();
            let mut fields = c["fields"].clone();
            if let Some(o) = fields.as_object_mut() {
                o.remove("_metadata");
            }
            // refs inside the object name the mode path: compare with the
            // object root and any `Modes/<mode>/` segment masked.
            let mut fs = fields.to_string().replace(&root, "");
            for m in mode.iter() {
                fs = fs.replace(&format!("/Modes/{m}/"), "/Modes/*/");
            }
            let sig = format!("{rel}|{class}|{fs}");
            let slot = by.entry(name).or_default().entry(m).or_default();
            slot.0.push(sig);
            crate::prefab::template_refs(&c["fields"], &all_templates, &mut used);
            slot.1.push(crate::prefab::comp_of(c));
        }
        // C12-O: `Character._modes` order and the other logic objects of
        // each mode (outside `Body/Attack` and the talents).
        let mut mode_names = Vec::new();
        for c in e["components"].as_array().into_iter().flatten().filter(|c| c["class"] == "Character") {
            for r in c["fields"]["_modes"].as_array().into_iter().flatten() {
                let p = r["$ref"].as_str().unwrap_or("").split('#').next().unwrap_or("");
                mode_names.push(p.split_once("/Modes/").map(|x| x.1.to_string()).unwrap_or_default());
            }
        }
        if !mode_names.is_empty() {
            out.modes.insert(id.clone(), mode_names.clone());
        }
        let mut others: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for c in e["components"].as_array().into_iter().flatten() {
            let path = c["go_path"].as_str().unwrap_or("");
            let class = c["class"].as_str().unwrap_or("");
            let Some((_, rest)) = path.split_once("/Modes/") else { continue };
            let (m, rel) = rest.split_once('/').unwrap_or((rest, ""));
            if rel.is_empty() || class.is_empty() || crate::component::is_presentation(class) || !crate::component::is_logic_kind(c["kind"].as_str().unwrap_or(""), class) {
                continue;
            }
            // the mode's normal attack (`_attack` / `_combat` objects, read by
            // opprefab.rs ModeAttack) and its talents are compiled elsewhere
            if ["Body/Attack", "Body/Combat"].iter().any(|a| rel == *a || rel.starts_with(&format!("{a}/"))) || talent_of(path).is_some() {
                continue;
            }
            others.entry(m.to_string()).or_default().push(format!("{rel}:{class}"));
        }
        if !others.is_empty() {
            out.mode_others.insert(id.clone(), others);
        }
        let mut talents = BTreeMap::new();
        for (name, modes) in by {
            let base = modes.get("").map(|x| {
                let mut s = x.0.clone();
                s.sort();
                s
            });
            let variant_modes: Vec<String> = match &base {
                None => vec!["*".to_string()],
                Some(b) => modes
                    .iter()
                    .filter(|(m, _)| !m.is_empty())
                    .filter(|(_, x)| {
                        let mut s = x.0.clone();
                        s.sort();
                        &s != b
                    })
                    .map(|(m, _)| m.clone())
                    .collect(),
            };
            let comps = modes.get("").map(|x| x.1.clone()).unwrap_or_default();
            let mode_comps = variant_modes.iter().filter_map(|m| modes.get(m).map(|x| (m.clone(), x.1.clone()))).collect();
            talents.insert(name, TalentObjs { comps, variant_modes, mode_comps });
        }
        if !talents.is_empty() {
            out.ops.insert(id.clone(), talents);
        }
    }
    // C12-O: skill prefabs whose logic classes are CastSkill +
    // ActiveBuffAbility only (opskill.rs compiles them).
    if let Ok(skills) = rd(&dir.join("skills.json")) {
        for (id, e) in skills["entities"].as_object().into_iter().flatten() {
            let comps: Vec<&Value> = e["components"].as_array().into_iter().flatten().filter(|c| {
                let class = c["class"].as_str().unwrap_or("");
                let kind = c["kind"].as_str().unwrap_or("");
                !class.is_empty() && !crate::component::is_presentation(class) && (kind == "skill" || crate::component::is_logic_kind(kind, class))
            }).collect();
            let n = |k: &str| comps.iter().filter(|c| c["class"].as_str() == Some(k)).count();
            // + an optional SelfSelector (the ability's `_selector`) and
            // BuffAfterAffecting (opskill.rs); R2: the cast may be a
            // CastSkillWithSuspendable, with an optional BuffDuringSkill.
            let casts = n("CastSkill") + n("CastSkillWithSuspendable");
            if casts != 1 || n("ActiveBuffAbility") != 1 || n("SelfSelector") > 1 || n("BuffAfterAffecting") > 1 || n("BuffDuringSkill") > 1
                || comps.len() != 2 + n("SelfSelector") + n("BuffAfterAffecting") + n("BuffDuringSkill") {
                continue;
            }
            for c in &comps {
                crate::prefab::template_refs(&c["fields"], &all_templates, &mut used);
            }
            out.skills.insert(id.clone(), comps.iter().map(|c| crate::prefab::comp_of(c)).collect());
        }
        // P3: CastSkill + one attack ability (+ selector, + BuffToOwner).
        for (id, e) in skills["entities"].as_object().into_iter().flatten() {
            let comps: Vec<&Value> = e["components"].as_array().into_iter().flatten().filter(|c| {
                let class = c["class"].as_str().unwrap_or("");
                let kind = c["kind"].as_str().unwrap_or("");
                !class.is_empty() && !crate::component::is_presentation(class) && (kind == "skill" || crate::component::is_logic_kind(kind, class))
            }).collect();
            let n = |k: &str| comps.iter().filter(|c| c["class"].as_str() == Some(k)).count();
            let attacks = ["MeleeAttack", "RangedAttack", "MultiMeleeAttack", "MultiRangedAttack"].iter().map(|k| n(k)).sum::<usize>();
            let selectors = ["AdvancedSelector", "BlockedOrAdvancedSelector", "SelfSelector"].iter().map(|k| n(k)).sum::<usize>();
            if n("CastSkill") != 1 || attacks != 1 || selectors > 1 || n("BuffToOwner") > 1 || n("AutoLoadBoxRange") > 1
                || comps.len() != 2 + selectors + n("BuffToOwner") + n("AutoLoadBoxRange") {
                continue;
            }
            for c in &comps {
                crate::prefab::template_refs(&c["fields"], &all_templates, &mut used);
            }
            out.cast_skills.insert(id.clone(), comps.iter().map(|c| crate::prefab::comp_of(c)).collect());
        }
    }
    // Template closure over nested templateKey / _templateKey.
    let mut stack: Vec<String> = used.iter().cloned().collect();
    while let Some(k) = stack.pop() {
        let mut refs = BTreeSet::new();
        crate::prefab::template_refs(&all_templates[&k], &all_templates, &mut refs);
        for r in refs {
            if used.insert(r.clone()) {
                stack.push(r);
            }
        }
    }
    let enemy = &crate::prefab::get().templates;
    for k in used {
        if enemy.contains_key(&k) {
            continue;
        }
        let t = &all_templates[&k];
        let mut kinds = Vec::new();
        crate::prefab::node_kinds(&t["eventToActions"], &mut kinds);
        let body = kinds.iter().all(|n| crate::component::EXECUTABLE_NODES.contains(&n.as_str())).then(|| json!({"eventToActions": t["eventToActions"]}));
        out.templates.insert(k, TemplateInfo { kinds, body, on_event_priority: t.get("onEventPriority").cloned() });
    }
    serde_json::to_value(&out).map_err(|e| e.to_string())
}

/// A compiled operator talent.
#[derive(Clone, Debug, Default)]
pub struct TalentPlan {
    pub abilities: Vec<CAbility>,
    /// [STUB Talent._overrideDefaultRangeId] Consumed by the ordinary template.
    pub range_override: Option<String>,
    /// Text assertion differences (the prefab runs regardless).
    pub text_diff: Vec<String>,
}

/// Compile talent `talent_index` (0-based) of `char_id` with candidate
/// `cand`; `skill_mode`: the `_modes` index and name the selected skill
/// switches into (opskill.rs), None when it does not switch. Ok(None): the
/// prefab has no object for this talent (the caller falls back to its other
/// rules). Err: an object refused.
///
/// C12-O modes: a unit enters a mode only by SwitchMode (Unit.SwitchMode);
/// the operator's compiled objects switch only into the skill's mode (a
/// talent object that switches refuses), so a talent copy of any other
/// mode is never attached. When the skill mode has its own copy, the base
/// objects belong to mode 0 and the copy to the skill mode (UnitMode
/// OnInactivate / OnActivate detach / attach them, `comp_switch_mode`);
/// identical copies stay mode-less (detach + attach of the same objects).
pub fn compile_talent(cand: &Value, char_id: &str, talent_index: usize, skill_mode: Option<(u8, &str)>) -> Option<Result<TalentPlan, String>> {
    // The candidate's `prefabKey` names its Talent object (char_4102_threye
    // talent 1 -> `Talents/2`; potential variants `1+`); none -> index + 1.
    let n = cand["prefabKey"].as_str().map(str::to_string).unwrap_or_else(|| (talent_index + 1).to_string());
    let objs = talent_objects(cand, char_id, &n)?;
    let lowered=match crate::equipment_runtime::lower_first_entry(cand,objs){Ok(p)=>p,Err(e)=>return Some(Err(e))};
    let objs=lowered.as_ref().unwrap_or(objs);
    let range_override=if objs.comps.iter().any(|c|c.kind=="talent"&&c.opt_i64("_overrideDefaultRangeId")!=0) {
        if cand["validModeIndices"].as_array().is_some_and(|a|!a.is_empty()) {
            return Some(Err("mode-specific Talent default range host pending".into()));
        }
        let Some(id)=cand["rangeId"].as_str().filter(|s|!s.is_empty()) else{return Some(Err("Talent default rangeId missing".into()));};
        Some(id.to_string())
    }else{None};
    let in_mode = skill_mode.and_then(|(m, name)| objs.mode_comps.get(name).map(|c| (m, c)));
    if objs.comps.is_empty() && in_mode.is_none() {
        return None;
    }
    // Child objects (`Talents/1/Aura`...) bind the root container's
    // blackboard (component::compile_operator: nearest Talent ancestor).
    let all: Vec<&Comp> = objs.comps.iter().chain(in_mode.into_iter().flat_map(|x| x.1.iter())).collect();
    let roots: BTreeSet<String> = all.iter().filter_map(|c| talent_of(&c.path).map(|x| x.2)).collect();
    let bb: Vec<(String, f64, Option<String>)> = cand["blackboard"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((e["key"].as_str()?.to_string(), e["value"].as_f64().unwrap_or(0.0), e["valueStr"].as_str().filter(|s| !s.is_empty()).map(str::to_string))))
        .collect();
    // Every root must bind the candidate blackboard: a Talent container whose
    // family is the talent number (`_overwriteTalentKey` renames it).
    let mut talent_bb = Vec::new();
    for root in &roots {
        let tc = all.iter().find(|c| &c.path == root && c.kind == "talent");
        let Some(tc) = tc else { return Some(Err(format!("{root}: no Talent container"))) };
        let ow = tc.opt_str("_overwriteTalentKey");
        let fam = if ow.is_empty() { crate::component::talent_name(root).unwrap_or(&n).to_string() } else { ow.to_string() };
        for (k, v, s) in &bb {
            let key = format!("{}.{k}", fam.to_ascii_lowercase());
            if !talent_bb.iter().any(|x: &(String, f64, Option<String>)| x.0 == key) {
                talent_bb.push((key, *v, s.clone()));
            }
        }
    }
    // The candidate's own rangeId (AutoLoadBoxRange reads it 假设：):
    // a marker entry, which no blackboard read matches.
    if cand["rangeId"].as_str().is_some_and(|s| !s.is_empty()) {
        talent_bb.push(("$range_id".into(), 0.0, cand["rangeId"].as_str().map(str::to_string)));
    }
    let mut abilities = Vec::new();
    let mut reads = BTreeSet::new();
    let sets: Vec<(Option<u8>, &Vec<Comp>)> = match in_mode {
        Some((m, c)) => vec![(Some(0), &objs.comps), (Some(m), c)],
        None => vec![(None, &objs.comps)],
    };
    for (mode, comps) in sets {
        if comps.is_empty() {
            continue;
        }
        let p = EnemyPrefab { comps: comps.clone(), ..Default::default() };
        let plan = crate::component::compile_operator(&p, &talent_bb);
        if !plan.refused.is_empty() {
            return Some(Err(plan.refused.join("; ")));
        }
        for mut a in plan.abilities {
            a.skill_inactive = cand["description"].as_str().is_some_and(|s| s.contains("技能未开启时"));
            if a.kind.buffs().iter().any(|b| b.graph.as_ref().is_some_and(|g| {
                let mut ms = Vec::new();
                g.switch_modes(&mut ms);
                !ms.is_empty()
            })) {
                return Some(Err("talent object switches the operator mode".into()));
            }
            // [STUB EquipmentData.validModeIndices] Each allowed mode uses
            // the ordinary component attach/detach lifetime. Variant object
            // modes intersect the table constraint rather than overriding it.
            let allowed=cand["validModeIndices"].as_array().filter(|v|!v.is_empty());
            if let Some(allowed)=allowed {
                for v in allowed {
                    let Some(m)=v.as_u64().and_then(|v|u8::try_from(v).ok()) else{return Some(Err("talent validModeIndices invalid".into()));};
                    if mode.is_none_or(|old|old==m){let mut copy=a.clone();copy.mode=Some(m);abilities.push(copy);}
                }
            }else{a.mode=mode;abilities.push(a);}
        }
        reads.extend(plan.bb_reads);
    }
    if abilities.iter().all(|a| matches!(a.kind, CKind::Dormant)) {
        // R2: the talent's effect is its `attack@` keys, read by the normal
        // attack (char_212_ansel attack@prob -> AdvancedSelectorWithRandomTarget
        // `_additionalNum`, OnPostFilter / SetData, no
        // body in the rule-spec spec; a random draw). Name that reader.
        let attack_keys: Vec<&str> = bb.iter().filter_map(|(k, _, _)| k.strip_prefix("attack@")).collect();
        if !attack_keys.is_empty() {
            return Some(Err(format!("talent objects have no effect; attack@{} go to the normal attack blackboard, which no M1 attack reads", attack_keys.join(",attack@"))));
        }
        if range_override.is_none(){return Some(Err("talent objects have no effect".into()));}
    }
    let text_diff = text_check(cand, &abilities, &reads);
    Some(Ok(TalentPlan { abilities, text_diff, range_override }))
}

/// Who runs a talent candidate (C11-O, one representation per talent).
#[derive(Debug)]
pub enum Route {
    /// Ordinary native projectile/ammo listeners use the same executable plan
    /// as their equipped callers, including in the content inventory.
    AttackText(crate::equipment_attack_hosts::Plan),
    SmallAText(crate::talent_small_a::Plan),
    SmallCText(crate::talent_small_c::Plan),
    SmallBText(crate::talent_small_b::Plan),
    MiscText(crate::talent_misc::Plan),
    AuraText(crate::talent_aura::Plan),
    PassiveText(crate::talent_passive_buff::Plan),
    GlobalText(crate::talent_global_aura::Plan),
    /// The prefab talent objects through the component interpreter.
    Prefab(TalentPlan),
    /// Transitional C3 / C4 rules for what the interpreter refuses or what
    /// has no prefab object: conditional parts (cond.rs), the squad's
    /// initial cost (a deck talent, not a unit object), born SP.
    Legacy(crate::optalent::TalentFamily),
    /// Refused (census label).
    Refused(String),
    /// Review round 1 (F5): a DeckTalentToAddCardCost talent selecting the
    /// owner's own card -- the card cost delta (deck_card_cost).
    CardCost(i64),
}

/// Review round 1 (F5): the talent object is a `DeckTalentToAddCardCost`
/// (a deck talent, not a unit object). DeckTalentToAddCardCost.AssignData
/// : BasicTalent.AssignData, then m_cost (+0x80) =
/// `Blackboard.GetIntOrDefault(talentData.blackboard, "cost", 0)`;
/// CreateDeckModifier makes a DeckModifierToAddCardCost whose
/// TryGetCardCostDelta (body missing) gives the cards its
/// `_selector` selects that delta 假设：; Deck.Card.get_cost
///  hands the card delta (+0x1a0) to
/// BattleFormula.CalculateRuntimeCardCost: max(0,
/// min(FloorToInt(raw x scale) + delta, the ObscuredInt cap)). Only the
/// `onlySelectMe` selector (the owner's own card) with no other filter is
/// run; anything else refuses. None: not such a talent.
pub fn deck_card_cost(cand: &Value, char_id: &str, talent_index: usize) -> Option<Result<i64, String>> {
    let n = cand["prefabKey"].as_str().map(str::to_string).unwrap_or_else(|| (talent_index + 1).to_string());
    let objs = talent_objects(cand, char_id, &n)?;
    let t = objs.comps.iter().find(|c| c.kind == "talent" && c.class == "DeckTalentToAddCardCost")?;
    let sel = &t.opts.get("_selector").cloned().unwrap_or(Value::Null);
    for (k, v) in sel.as_object().into_iter().flatten() {
        let zero = match k.as_str() {
            "onlySelectMe" => v.as_i64() == Some(1),
            _ => v.as_i64() == Some(0) || v.as_str() == Some("") || v.as_array().is_some_and(|a| a.is_empty()),
        };
        if !zero {
            return Some(Err(format!("comp:DeckTalentToAddCardCost _selector {k}")));
        }
    }
    if sel["onlySelectMe"].as_i64() != Some(1) {
        return Some(Err("comp:DeckTalentToAddCardCost _selector without onlySelectMe".into()));
    }
    if let Some(k) = t.opts.keys().find(|k| *k != "_selector") {
        return Some(Err(format!("comp:DeckTalentToAddCardCost {k}")));
    }
    // The talent's own EmptyAbility (no buffs, no actions) is the only other object.
    if let Some(o) = objs.comps.iter().find(|c| !std::ptr::eq(*c, t) && !(c.class == "EmptyAbility" && c.buffs.is_empty() && c.nodes.is_empty() && c.opts.keys().all(|k| k == "_attachPassiveBuffsOnDummy"))) {
        return Some(Err(format!("comp:DeckTalentToAddCardCost with {}", o.class)));
    }
    if !objs.mode_comps.is_empty() {
        return Some(Err("comp:DeckTalentToAddCardCost mode copies".into()));
    }
    let bb = cand["blackboard"].as_array().into_iter().flatten();
    let mut cost = 0;
    for e in bb {
        match e["key"].as_str() {
            Some(k) if k.eq_ignore_ascii_case("cost") => cost = e["value"].as_f64().unwrap_or(0.0) as i64,
            Some(k) => return Some(Err(format!("comp:DeckTalentToAddCardCost blackboard {k}"))),
            None => {}
        }
    }
    Some(Ok(cost))
}

/// Resource-bearing module candidates never fall back to base objects.
pub(crate) fn talent_objects(cand: &Value, char_id: &str, key: &str) -> Option<&'static TalentObjs> {
    if cand["$equipmentResource"].is_string() { crate::equipment_runtime::objects(cand) }
    else { data().ops.get(char_id).and_then(|o|o.get(key)) }
}

pub fn route(cand: &Value, char_id: &str, talent_index: usize, skill_mode: Option<(u8, &str)>) -> Route {
    use crate::optalent::TalentFamily as T;
    if let Some(result)=crate::operator_passive_carriers::priority_talent(cand,char_id,talent_index,skill_mode) {
        return match result {Ok(plan)=>Route::Prefab(plan),Err(why)=>Route::Refused(why)};
    }
    if let Some(p)=crate::module_runtime_wave53_talents::route(cand,char_id){return p;}
    if let Some(p)=crate::equipment_wave48_b::route(cand){return p;}
    if let Some(p)=crate::equipment_wave48_c::route(cand,char_id){return p;}
    if cand["$equipmentResource"].is_string() && crate::equipment_runtime::objects(cand).is_none() {
        return Route::Refused("module resource binding absent".into());
    }
    if cand["$equipmentResource"].is_string() && cand["validModeIndices"].as_array().is_some_and(|a|!a.is_empty()) {
        return match compile_talent(cand,char_id,talent_index,skill_mode) {
            Some(Ok(plan))=>Route::Prefab(plan),
            Some(Err(e))=>Route::Refused(refusal_label(&e)),
            None=>Route::Refused("module mode-constrained talent objects absent".into()),
        };
    }
    let key=cand["prefabKey"].as_str().map(str::to_string).unwrap_or_else(||(talent_index+1).to_string());
    if let Some(p)=talent_objects(cand,char_id,&key).and_then(|o|crate::equipment_attack_hosts::compile_native_projectile(cand,o)){return Route::AttackText(p);}
    if let Some(token)=talent_objects(cand,char_id,&key).and_then(|o|crate::equipment_talent_hosts::decoy_token(cand,o)) {
        return Route::PassiveText(crate::talent_passive_buff::Plan{
            source_talent: Some(talent_index),
            kind:crate::talent_passive_buff::Kind::TokenAccess,
            bb:crate::skill::blackboard(&cand["blackboard"]).into_iter().map(|(k,v)|(k,crate::fp::Fp::from_data(v))).collect(),
            tag:String::new(),attack_modes:vec![],priority_name:String::new(),trait_bb:Default::default(),token:Some(token),
        });
    }
    if let Some(p)=crate::talent_small_a::compile(cand,talent_objects(cand,char_id,&key)){return Route::SmallAText(p);}
    if let Some(p)=talent_objects(cand,char_id,&key).and_then(|o|crate::talent_small_b::compile(cand,o)){
        if p.kind == crate::talent_small_b::Kind::FirstMark {
            // The prefab dispatches the additional packet during
            // ON_OUTPUT_MODIFIER, before the original packet settles.
            return match compile_talent(cand, char_id, talent_index, skill_mode) {
                Some(Ok(plan)) => Route::Prefab(plan),
                Some(Err(e)) => Route::Refused(refusal_label(&e)),
                None => Route::Refused("first-damage mark prefab missing".into()),
            };
        }
        return Route::SmallBText(p);
    }
    if let Some(p)=crate::talent_misc::compile(cand,talent_objects(cand,char_id,&key)){return Route::MiscText(p);}
    match deck_card_cost(cand, char_id, talent_index) {
        Some(Ok(v)) => return Route::CardCost(v),
        Some(Err(e)) => return Route::Refused(e),
        None => {}
    }
    let key=cand["prefabKey"].as_str().map(str::to_string).unwrap_or_else(||(talent_index+1).to_string());
    if let Some(p)=talent_objects(cand,char_id,&key).and_then(|o|crate::talent_aura::compile(cand,o)){return Route::AuraText(p);}
    if let Some(p)=talent_objects(cand,char_id,&key).and_then(|o|crate::talent_passive_buff::compile(cand,o)){return Route::PassiveText(p);}
    if let Some(p)=talent_objects(cand,char_id,&key).and_then(|o|crate::talent_global_aura::compile(cand,o)){return Route::GlobalText(p);}
    if let Some(p)=crate::talent_small_c::compile(cand,talent_objects(cand,char_id,&key)){return Route::SmallCText(p);}
    let err = match compile_talent(cand, char_id, talent_index, skill_mode) {
        Some(Ok(p)) => return Route::Prefab(p),
        Some(Err(e)) => Some(refusal_label(&e)),
        None => None,
    };
    match crate::optalent::classify(cand).0 {
        f @ (T::Conditional(_) | T::InitialCost(_) | T::BornSp(_)) => Route::Legacy(f),
        T::SelfAttribute(_) => Route::Refused(err.unwrap_or_else(|| "self_attribute without a prefab talent object".into())),
        T::Unsupported(l) => Route::Refused(err.unwrap_or_else(|| l.to_string())),
    }
}

fn num_text(v: f64) -> String {
    let t = format!("{v:.4}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Description vs the compiled objects (see the module doc).
pub fn text_check(cand: &Value, abilities: &[CAbility], reads: &BTreeSet<String>) -> Vec<String> {
    let bb = crate::skill::blackboard(&cand["blackboard"]);
    let (text, shown, _) = crate::skill::render(cand["description"].as_str().unwrap_or(""), &bb);
    let mut out = Vec::new();
    let read = |k: &str| reads.iter().any(|r| r.rsplit_once('.').map(|x| x.1).unwrap_or(r).eq_ignore_ascii_case(k));
    for k in shown.keys() {
        if !read(k) {
            out.push(format!("text shows {k} that no compiled object reads"));
        }
    }
    for a in abilities {
        for b in a.kind.buffs() {
            for (attr, item, v) in &b.mods {
                let word = crate::optalent::words(*attr).iter().any(|w| text.contains(w)) || (*attr == crate::attributes::Attr::AttackSpeed && text.contains("攻速"));
                let x = v.to_f64();
                let num = match item {
                    crate::attributes::FormulaItem::Multiplier | crate::attributes::FormulaItem::FinalScaler => text.contains(&format!("{}%", num_text((x * 100.0).abs()))),
                    _ => text.contains(&num_text(x.abs())),
                };
                // [STUB TextGlossary] The prose deliberately leaves these
                // magnitudes implicit. Read their authored modifier instead of
                // requiring a percentage token that the game never displays.
                let implicit = (*attr == crate::attributes::Attr::BaseAttackTime
                    && *item == crate::attributes::FormulaItem::Addition && x > 0.0
                    && text.contains("攻击间隔略微增大")
                    && bb.get("base_attack_time").is_some_and(|v| (*v-x).abs()<0.000001))
                    || (*attr == crate::attributes::Attr::MoveSpeed
                    && *item == crate::attributes::FormulaItem::FinalScaler
                    && (x+0.8).abs()<0.000001 && b.key=="sluggish"
                    && text.contains("停顿"));
                if (!word || !num) && !implicit {
                    out.push(format!("buff {}: {:?} {:?} {} not shown", b.key, attr, item, num_text(x)));
                }
            }
        }
    }
    out
}

/// Census label of an interpreter refusal: object paths, buff / template
/// names and numbers dropped, no parentheses (the refusal detail keeps its
/// `(label)` tail parseable).
pub fn refusal_label(e: &str) -> String {
    let first = e.split("; ").next().unwrap_or(e);
    // `<path>:<Class> (<reason>)` -> `<Class>: <reason>`
    let s = match first.split_once(':') {
        Some((p, rest)) if p.contains('/') => rest.to_string(),
        _ => first.to_string(),
    };
    let mut out = String::new();
    let mut skip_word = false;
    for w in s.replace(['(', ')'], " ").split_whitespace() {
        if skip_word {
            skip_word = false;
            continue;
        }
        if matches!(w, "buff" | "template") {
            out.push_str(w);
            out.push(' ');
            skip_word = true;
            continue;
        }
        let w: String = w.chars().map(|c| if c.is_ascii_digit() { 'N' } else { c }).collect();
        out.push_str(&w);
        out.push(' ');
    }
    format!("comp:{}", out.trim().trim_end_matches(':'))
}

// ------------------------------------------------- traits / mode abilities ---

/// Review round 1 (F7): the operator objects outside the talents, the
/// normal attacks and the skills that the original attaches unconditionally
/// -- `data/operator_traits.json`, made by `m1run --extract-operator-traits
/// <bindings dir> <out>` (`extract_traits`).
///
/// * `traits`: Character `_traitAbility` (`get_traitAbility`,
///   field +0x4d8) and its child objects. Character._AssignTrait:
///   when the object exists and the trait is not `traitAsTalent`, the
///   ability blackboard is a new Blackboard of TraitData.blackboard (+0x20),
///   merged with the module delta, then `Ability.SetData(traitAbility,
///   owner, bb)` -- the trait candidate's keys as they are.
/// * `mode_general`: UnitMode `_generalAbilities` of every `Character._modes`
///   entry. UnitMode._SetAbilityDataAndAttachIfNeed: SetData,
///   then `Ability.Attach` only while `Unit.currentModeIndex` is the mode's
///   index (+0xb0); UnitMode.OnActivate / OnInactivate
///   attach / detach them on a switch (systems/components.rs
///   `comp_switch_mode` gates `CAbility::mode`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OpTraits {
    pub schema: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default)]
    pub traits: BTreeMap<String, Vec<Comp>>,
    /// char id -> `_modes` index -> logic components.
    #[serde(default)]
    pub mode_general: BTreeMap<String, BTreeMap<u8, Vec<Comp>>>,
    /// "<go_path>#<class>" -> `_mountPointType` of the trait / mode general
    /// components that have it (`prefab::comp_of` drops the field).
    #[serde(default)]
    pub mount_point_types: BTreeMap<String, i64>,
}


pub fn traits_data() -> &'static OpTraits {
    static T: OnceLock<OpTraits> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(crate::rule_data_str!("operator_traits.json")).expect("data/operator_traits.json"))
}

/// Build `data/operator_traits.json` from the bindings directory.
pub fn extract_traits(dir: &std::path::Path) -> Result<Value, String> {
    let p = dir.join("operators.json");
    let t = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let t = t.replace(": -Infinity", ": null").replace(": Infinity", ": null").replace(": NaN", ": null");
    let ops: Value = serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut out = OpTraits { schema: "ak_game.operator-traits.v1".into(), source: format!("{} ({})", ops["apk"].as_str().unwrap_or(""), ops["generated_at"].as_str().unwrap_or("")), ..Default::default() };
    let ref_path = |v: &Value| v["$ref"].as_str().and_then(|r| r.split('#').next()).filter(|s| !s.is_empty()).map(str::to_string);
    for (id, e) in ops["entities"].as_object().into_iter().flatten() {
        let comps: Vec<&Value> = e["components"].as_array().into_iter().flatten().collect();
        // Logic components of the object at `root` and its children, minus
        // talent objects and normal-attack objects (compiled elsewhere).
        let under = |root: &str| -> Vec<Comp> {
            comps.iter().filter(|c| {
                let path = c["go_path"].as_str().unwrap_or("");
                let class = c["class"].as_str().unwrap_or("");
                (path == root || path.starts_with(&format!("{root}/")))
                    && !class.is_empty() && !crate::component::is_presentation(class)
                    && crate::component::is_logic_kind(c["kind"].as_str().unwrap_or(""), class)
                    && talent_of(path).is_none()
                    && !path.split('/').collect::<Vec<_>>().windows(2).any(|w| w[0] == "Body" && matches!(w[1], "Attack" | "Combat"))
            }).map(|c| crate::prefab::comp_of(c)).collect()
        };
        let mount = |out: &mut OpTraits, v: &[Comp]| {
            for k in v {
                let raw = comps.iter().find(|c| c["go_path"].as_str() == Some(k.path.as_str()) && c["class"].as_str() == Some(k.class.as_str()));
                if let Some(t) = raw.and_then(|c| c["fields"]["_mountPointType"].as_i64()) {
                    out.mount_point_types.insert(format!("{}#{}", k.path, k.class), t);
                }
            }
        };
        let Some(ch) = comps.iter().find(|c| c["class"] == "Character") else { continue };
        if let Some(root) = ref_path(&ch["fields"]["_traitAbility"]) {
            let v = under(&root);
            if !v.is_empty() {
                mount(&mut out, &v);
                out.traits.insert(id.clone(), v);
            }
        }
        for (i, m) in ch["fields"]["_modes"].as_array().into_iter().flatten().enumerate() {
            let Some(mp) = ref_path(m) else { continue };
            let Some(um) = comps.iter().find(|c| c["class"] == "UnitMode" && c["go_path"].as_str() == Some(mp.as_str())) else { continue };
            let mut v = Vec::new();
            for g in um["fields"]["_generalAbilities"].as_array().into_iter().flatten() {
                if let Some(root) = ref_path(g) {
                    v.extend(under(&root));
                }
            }
            if !v.is_empty() {
                mount(&mut out, &v);
                out.mode_general.entry(id.clone()).or_default().insert(i as u8, v);
            }
        }
    }
    serde_json::to_value(&out).map_err(|e| e.to_string())
}

/// The ability switches the operator mode through a template graph.
fn switches_mode(a: &CAbility) -> bool {
    a.kind.buffs().iter().any(|b| b.graph.as_ref().is_some_and(|g| {
        let mut ms = Vec::new();
        g.switch_modes(&mut ms);
        !ms.is_empty()
    }))
}

/// Review round 1 (F7): compile the trait object of `char_id` with the
/// trait candidate `cand` (Character._AssignTrait ). None: the
/// prefab has no trait object. The trait blackboard is bound through a
/// Talent container standing for `Ability.SetData(traitAbility, bb)` (family
/// `trait`, the candidate keys under it), so the compiler's blackboard rules
/// are the talents' ones. The talents' own pass over the trait blackboard
/// (_AssignTrait: every valid root talent's virtual hook with the trait
/// blackboard) and the module delta are not applied 假设：.
/// An ability compiled from `char_id`'s trait object (compile_trait): the
/// Character `m_traitAbility`, attached by Character.OnBorn aa2b30 after
/// Unit.OnBorn, not with the Talents in OnInit.
pub fn is_trait_ability(char_id: &str, path: &str) -> bool {
    traits_data().traits.get(char_id).and_then(|v| v.first()).is_some_and(|r| path == r.path || path.strip_prefix(r.path.as_str()).is_some_and(|s| s.starts_with('/')))
}

pub fn compile_trait(char_id: &str, cand: &Value) -> Option<Result<TalentPlan, String>> {
    let comps = traits_data().traits.get(char_id)?;
    let root = comps.first().map(|c| c.path.clone())?;
    // The container is not a Talent object: _AssignTrait never runs
    // Talent.GenerateAttackBlackboard, so `_attackBlackboardModeIndex` -1
    // (no mode-gated refusal) and an `attack@` trait key refuses below.
    let opts = [("_overwriteTalentKey".to_string(), json!("trait")), ("_attackBlackboardModeIndex".to_string(), json!(-1))].into_iter().collect();
    let mut all = vec![Comp { path: root, kind: "talent".into(), class: "Talent".into(), opts, ..Default::default() }];
    all.extend(comps.iter().cloned());
    let bb: Vec<(String, f64, Option<String>)> = cand["blackboard"].as_array().into_iter().flatten()
        .filter_map(|e| Some((format!("trait.{}", e["key"].as_str()?.to_ascii_lowercase()), e["value"].as_f64().unwrap_or(0.0), e["valueStr"].as_str().filter(|s| !s.is_empty()).map(str::to_string))))
        .collect();
    if let Some((k, _, _)) = bb.iter().find(|(k, _, _)| k.contains("attack@")) {
        return Some(Err(format!("trait key {k}: attack blackboard not produced by _AssignTrait")));
    }
    let p = EnemyPrefab { comps: all, ..Default::default() };
    let plan = crate::component::compile_operator(&p, &bb);
    if !plan.refused.is_empty() {
        return Some(Err(plan.refused.join("; ")));
    }
    if plan.abilities.iter().all(|a| matches!(a.kind, CKind::Dormant)) {
        return Some(Err("trait objects have no effect".into()));
    }
    if plan.abilities.iter().any(switches_mode) {
        return Some(Err("trait object switches the operator mode".into()));
    }
    let text_diff = text_check(cand, &plan.abilities, &plan.bb_reads);
    Some(Ok(TalentPlan { abilities: plan.abilities, text_diff, range_override:None }))
}

/// Review round 1 (F7): the UnitMode `_generalAbilities` of every mode of
/// `char_id`, each ability gated by its mode (`CAbility::mode`). The
/// blackboard UnitMode._InitAbilities hands them is not read: an
/// object reading a blackboard key refuses (no value is invented). One
/// result per mode: Err when an object of that mode refused (the caller
/// refuses; that mode's objects do not run, the other modes' do).
#[derive(Clone,Debug)]
pub struct GeneralPlan{
    pub abilities:Vec<CAbility>,
    pub controlled_marks:Vec<crate::equipment_attack_hosts::ControlledMark>,
}
pub fn compile_mode_general(char_id: &str) -> Vec<(u8, Result<GeneralPlan, String>)> {compile_mode_general_with_device(char_id,false)}
pub(crate) fn compile_mode_general_with_device(char_id:&str,device:bool)->Vec<(u8,Result<GeneralPlan,String>)>{
    compile_mode_general_with_context(char_id,device,None)
}
pub(crate) fn compile_mode_general_with_context(char_id:&str,device:bool,context:Option<(&crate::data::GameData,&Value,&crate::snapshot::SquadChar,Option<&crate::skill::SkillDef>)>)->Vec<(u8,Result<GeneralPlan,String>)>{
    let Some(modes) = traits_data().mode_general.get(char_id) else { return Vec::new() };
    modes.iter().map(|(&m, comps)| {
        if let Some((data,c,sc,skill))=context {
            if let Some(plan)=crate::module_runtime_modes::funnel(c,sc,comps){return (m,plan);}
            if let Some(plan)=crate::equipment_wave48_a::general(data,c,sc,skill,m,comps){return (m,plan);}
            if let Some(plan)=crate::operator_mode_aura::general(data,c,sc,skill,m,comps){return (m,plan);}
        }
        let mut comps=comps.clone();let mut delegated=Vec::new();
        // A7: a CammouTrait / MultiFunnelTrait owner's (Multi)FunnelNormalAttack
        // object is cast by its trait buff's TriggerAbility
        // (systems/cammou_funnel.rs).
        if crate::cammou_funnel::owns(char_id) {
            let roots:Vec<String>=comps.iter().filter(|c|matches!(c.class.as_str(),"FunnelNormalAttack"|"MultiFunnelNormalAttack")).map(|c|c.path.clone()).collect();
            comps.retain(|c|!roots.iter().any(|r|c.path==*r||c.path.starts_with(&format!("{r}/"))));
        }
        // [STUB GlobalAuraAbility/switch_mode] Battery S2 changes its linked
        // device mode. The ordinary DeviceAttack host consumes talent_scale
        // for every live battery while the real owner skill is active.
        if device&&comps.len()==2&&comps.iter().any(|c|c.class=="TokenOrHostTargetValidator")&&comps.iter().any(|c|c.class=="GlobalAuraAbility"&&c.buffs.get("_buffs").is_some_and(|b|b.len()==1&&b[0].template=="switch_mode"&&b[0].bb==vec![("Mode".into(),1.0,None)])&&c.buffs.get("_passiveBuffs").is_some_and(|b|b.len()==1&&b[0].template=="empty"&&b[0].mods.is_empty())){comps.clear();}

        for a in comps.iter().filter(|a|a.class=="RangedAttackWithControllProjectile") {
            if let Some(ability)=crate::equipment_attack_hosts::compile_controlled_mark(a,&comps){
                match ability{Ok(ability)=>delegated.push(ability),Err(e)=>return (m,Err(e))}
            }
        }
        let normal = comps.iter().find(|c|c.class=="UnitMode")
            .and_then(|c|c.opts.get("_attack")).and_then(|v|v["$ref"].as_str())
            .and_then(|r|r.split_once('#')).map(|(p,_)|p.to_string());
        let hosted_normal = normal.as_ref().is_some_and(|path| {
            comps.iter().find(|c|&c.path==path && matches!(c.class.as_str(),"RangedAttack"|"MeleeAttack"))
                .is_some_and(|c|c.buffs.is_empty() && c.opt_i64("_damageType")>0)
        });
        comps.retain(|a|!delegated.iter().any(|d|a.path==d.path)
            && !(hosted_normal && normal.as_ref().is_some_and(|p|a.path==*p || a.path.starts_with(&format!("{p}/")))));
        let p = EnemyPrefab { comps, ..Default::default() };
        let mut plan = crate::component::compile_operator(&p, &[]);

        if !plan.refused.is_empty() {
            return (m, Err(plan.refused.join("; ")));
        }
        if plan.abilities.iter().any(switches_mode) {
            return (m, Err("general ability switches the operator mode".into()));
        }
        (m, Ok(GeneralPlan{abilities:plan.abilities.into_iter().map(|mut a| { a.mode = Some(m); a }).collect(),controlled_marks:delegated.into_iter().map(|mut a|{a.mode=m;a}).collect()}))
    }).collect()
}
