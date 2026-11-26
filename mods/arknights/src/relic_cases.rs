//! Relic cases (C3): one structured case per applied relic row of
//! `roguelike_topic_table`, its expectation read off the row's *usage
//! text* (not off the compiled effect), checked by running the probe
//! battle with and without the row (`tests/relic_cases.rs`).
//!
//! `m1run --gen-relic-cases > fixtures/relic-cases.json` regenerates the
//! file. Check types:
//!
//! * `unit_attr` -- each target class's attributes right after it is born
//!   (deploy / spawn `post.attrs` folded with the born buffs of that frame):
//!   `mul` -> with = without x (1 + value), `add` -> with = without + value;
//!   value from the text, x the number of matching squad members when the
//!   text says 每有. Units of the same side outside the targets are unchanged.
//! * `level` -- `relic_apply` field post vs pre (`add` / `mul`); the text
//!   value (费用自然回复速度降低 x% -> cost time x 1 / (1 - x)).
//! * `life_point` -- also battle_end life point with - without = value.
//! * `sp_cost` -- each target's `<char>.sp_cost` x (1 - text %).
//! * `born_sp` -- an `sp_change` (buff_owner_born) of the text value on each
//!   target.
//! * `damage_taken` -- every settled packet of the type on a target side
//!   unit: after_fragile_protect / formula = 1 + text %.
//! * `evade` -- every `dodge` (buff_evade) carries prob = text %.

use crate::data::{GameData, Level};
use crate::optalent;
use crate::relic::{self, Effect as RE, LevelEffect, Resolution};
use crate::snapshot::Snapshot;
use crate::template::{profession_bit, Node, Trigger};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const PROBE: &str = "ro1_n_1_1.relic-probe.snapshot.json";

pub fn fixtures_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

pub fn probe() -> Snapshot {
    Snapshot::from_json(&std::fs::read_to_string(fixtures_dir().join(PROBE)).expect("probe snapshot")).expect("probe snapshot json")
}

// ------------------------------------------------------------- text ------

fn clauses(t: &str) -> Vec<String> {
    crate::skill::clauses(&crate::skill::render(t, &Default::default()).0)
}

/// First signed number after `word` in the clause (所有我方单位的攻击力和防御力+35%
/// -> 0.35 for 攻击力). 下降 / 降低 / 减少 before the number make it negative.
fn number_after(clause: &str, word: &str) -> Option<(f64, bool)> {
    // skip 目标生命值 (the life point, not a unit's HP)
    let i = clause.match_indices(word).map(|(i, _)| i).find(|&i| !clause[..i].ends_with("目标") && !clause[..i].ends_with("临时"))?;
    let rest = &clause[i + word.len()..];
    let start = rest.find(|c: char| c.is_ascii_digit())?;
    let between = &rest[..start];
    let mut end = start;
    for (j, c) in rest[start..].char_indices() {
        if c.is_ascii_digit() || c == '.' {
            end = start + j + c.len_utf8();
        } else {
            break;
        }
    }
    let mut v: f64 = rest[start..end].parse().ok()?;
    let pct = rest[end..].starts_with('%') || rest[end..].starts_with('％');
    if pct {
        v /= 100.0;
    }
    let neg = between.ends_with('-') || between.ends_with('－') || ["下降", "降低", "减少", "缩短"].iter().any(|w| between.contains(w));
    if neg {
        v = -v;
    }
    Some((v, pct))
}

fn text_value(usage: &str, words: &[&str]) -> Option<(f64, bool, bool)> {
    for c in clauses(usage) {
        for w in words {
            if let Some((v, pct)) = number_after(&c, w) {
                return Some((v, pct, usage.contains("每有")));
            }
        }
    }
    None
}

/// Last number before `word` in a clause (获得4点临时目标生命值, 失去15点技力).
fn text_value_before(usage: &str, word: &str) -> Option<f64> {
    for c in clauses(usage) {
        let Some(i) = c.find(word) else { continue };
        let head = &c[..i];
        let end = head.rfind(|ch: char| ch.is_ascii_digit())? + 1;
        let start = head[..end].rfind(|ch: char| !(ch.is_ascii_digit() || ch == '.')).map(|j| j + head[j..].chars().next().unwrap().len_utf8()).unwrap_or(0);
        let mut v: f64 = head[start..end].parse().ok()?;
        if ["失去", "减少", "降低", "扣除"].iter().any(|w| head[..start].contains(w)) {
            v = -v;
        }
        return Some(v);
    }
    None
}

fn num_text(v: f64) -> String {
    let t = format!("{v:.4}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 + 1e-6 * b.abs()
}

// -------------------------------------------------------------- targets ---

struct ProbeUnits {
    ops: Vec<(String, String, String, bool)>,
    enemies: Vec<(String, i64)>,
}

fn probe_units(data: &GameData, snap: &Snapshot) -> ProbeUnits {
    let ops = snap
        .squad
        .iter()
        .filter_map(|sc| data.operator(sc).ok())
        .map(|t| (t.char_id, t.profession, t.sub_profession, t.melee))
        .collect();
    let enemies = Level::load(data, snap).map(|l| l.enemies.iter().map(|e| (e.key.clone(), e.level_type)).collect()).unwrap_or_default();
    ProbeUnits { ops, enemies }
}

fn op_targets(p: &ProbeUnits, sel: &relic::Selector, mask: Option<u32>) -> Vec<String> {
    p.ops
        .iter()
        .filter(|(c, pr, sp, m)| sel.char_ok(c, pr, sp, *m) && mask.map(|k| k & profession_bit(pr) != 0).unwrap_or(true))
        .map(|o| o.0.clone())
        .collect()
}

fn enemy_targets(p: &ProbeUnits, sel: &relic::Selector) -> Vec<String> {
    p.enemies.iter().filter(|(k, lt)| sel.enemy_ok(k, *lt)).map(|e| e.0.clone()).collect()
}

fn attr_words(a: crate::attributes::Attr) -> Vec<&'static str> {
    use crate::attributes::Attr;
    let mut w: Vec<&'static str> = optalent::words(a).to_vec();
    if a == Attr::AttackSpeed {
        w.insert(0, "攻速");
    }
    if a == Attr::SpRecoveryPerSec {
        w.extend(["自然技力恢复", "技力恢复", "技力自然恢复", "技力自然回复"]);
    }
    w
}

// ------------------------------------------------------------ generator ---

pub fn generate(data: &GameData) -> Value {
    let table = data.roguelike_topic_table().expect("roguelike_topic_table");
    let snap = probe();
    let units = probe_units(data, &snap);
    let mut cases = Vec::new();
    let mut per_key: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for (topic, relic_id, usage, row) in relic::table_rows(&table) {
        let Resolution::Applied(eff) = relic::compile(&row) else { continue };
        let pk = per_key.entry(row.key.clone()).or_default();
        pk.0 += 1;
        let mut checks = Vec::new();
        let mut text_fail: Vec<String> = Vec::new();
        let attr_check = |side: &str, targets: Vec<String>, mods: &[(crate::attributes::Attr, crate::attributes::FormulaItem, crate::fp::Fp)], squad: Option<usize>, text_fail: &mut Vec<String>, checks: &mut Vec<Value>| {
            for &(a, item, v) in mods {
                let Some((tv, pct, per)) = text_value(&usage, &attr_words(a)) else {
                    text_fail.push(format!("{}: no value in text", a.bb_key()));
                    continue;
                };
                use crate::attributes::FormulaItem as F;
                let raw = v.to_f64() / squad.map(|n| n.max(1) as f64).unwrap_or(1.0);
                // FINAL_SCALER data is a factor (ProcessFinalScaler: v >= 0 ? v: 1 + v)
                let fs = matches!(item, F::FinalScaler | F::BaseFinalScaler);
                let data_v = if fs { (if raw >= 0.0 { raw } else { 1.0 + raw }) - 1.0 } else { raw };
                if !close(tv, data_v) && !close(tv, data_v * row.layer as f64) {
                    text_fail.push(format!("{}: text {tv} vs blackboard {data_v}", a.bb_key()));
                    continue;
                }
                let op = match item {
                    F::Multiplier | F::BaseMultiplier | F::FinalScaler | F::BaseFinalScaler => "mul",
                    F::Addition | F::BaseAddition | F::FinalAddition => "add",
                };
                if (op == "mul") != pct {
                    text_fail.push(format!("{}: text {} vs formula {}", a.bb_key(), if pct { "%" } else { "plain" }, item.name()));
                    continue;
                }
                let n = squad.unwrap_or(1);
                if squad.is_some() && !per {
                    text_fail.push(format!("{}: squad row without 每有 in text", a.bb_key()));
                    continue;
                }
                checks.push(json!({"type": "unit_attr", "side": side, "targets": targets, "attr": a.bb_key(), "op": op, "value": tv * n as f64}));
            }
        };
        match &eff {
            RE::CharAttr { sel, mods, cost, .. } => {
                let targets = op_targets(&units, sel, None);
                attr_check("ally", targets.clone(), mods, None, &mut text_fail, &mut checks);
                for &(item, v) in cost {
                    match (item, text_value(&usage, &["部署费用"])) {
                        (crate::attributes::FormulaItem::BaseAddition, Some((tv, false, _))) if close(tv, v.to_f64()) => {
                            checks.push(json!({"type": "deploy_cost", "targets": targets, "value": tv}))
                        }
                        (_, t) => text_fail.push(format!("deploy cost: text {t:?} vs {} {}", item.name(), v.to_f64())),
                    }
                }
            }
            RE::SquadAttr { sel, mods } => {
                let t = op_targets(&units, sel, None);
                let n = t.len();
                let per: Vec<_> = mods.iter().map(|&(a, i, v)| (a, i, v.mul(crate::fp::Fp::from_int(n.max(1) as i64)))).collect();
                attr_check("ally", t, &per, Some(n), &mut text_fail, &mut checks);
            }
            RE::EnemyAttr { sel, mods } => attr_check("enemy", enemy_targets(&units, sel), mods, None, &mut text_fail, &mut checks),
            RE::SkillCostMul { sel, scale } => match text_value(&usage, &["技力消耗"]) {
                Some((tv, true, _)) if close(1.0 + tv, scale.to_f64()) => {
                    checks.push(json!({"type": "sp_cost", "targets": op_targets(&units, sel, None), "scale": 1.0 + tv}))
                }
                other => text_fail.push(format!("sp cost: text {other:?} vs scale {}", scale.to_f64())),
            },
            RE::Level(le) => {
                let (words, field): (&[&str], &str) = match le {
                    LevelEffect::CharLimitAdd(_) => (&["可同时部署人数", "部署人数"], "character_limit"),
                    LevelEffect::InitCostAdd(_) => (&["初始部署费用", "部署费用"], "initial_cost"),
                    LevelEffect::MaxCostAdd { .. } => (&["部署费用上限", "费用上限"], "max_cost"),
                    LevelEffect::LifePointAdd(_) => (&["目标生命值+"], "life_point"),
                    LevelEffect::CostIncreaseTimeMul(_) => (&["费用自然回复速度", "费用回复速度"], "cost_increase_time"),
                    LevelEffect::HiddenGroupEnable(_) | LevelEffect::HiddenGroupDisable(_) => (&[], "hidden_groups"),
                };
                let data_v = match le {
                    LevelEffect::CharLimitAdd(v) | LevelEffect::InitCostAdd(v) | LevelEffect::LifePointAdd(v) => *v as f64,
                    LevelEffect::MaxCostAdd { value, .. } => *value as f64,
                    LevelEffect::CostIncreaseTimeMul(s) => s.to_f64(),
                    _ => 0.0,
                };
                if words.is_empty() {
                    checks.push(json!({"type": "level_hidden_group", "field": field}));
                } else {
                    let tv = text_value(&usage, words).or_else(|| if field == "life_point" { text_value_before(&usage, "点临时目标生命值").map(|v| (v, false, false)) } else { None });
                    match tv {
                        Some((tv, pct, _)) => {
                            let (op, val) = if field == "cost_increase_time" { ("mul", if pct { 1.0 / (1.0 + tv) } else { f64::NAN }) } else { ("add", tv) };
                            if close(val, data_v) {
                                checks.push(json!({"type": if field == "life_point" { "life_point" } else { "level" }, "field": field, "op": op, "value": val}));
                            } else {
                                text_fail.push(format!("{field}: text {tv} vs blackboard {data_v}"));
                            }
                        }
                        None => text_fail.push(format!("{field}: no value in text")),
                    }
                }
            }
            // The inserted card only matters once the token is deployed; the
            // snapshot deploy scripts carry no token deploys, so no battle case.
            RE::RemainingHost{..}=>text_fail.push("run effect assertions: text_relic_global_remaining".into()),
            RE::Remaining(_)=>text_fail.push("remaining relic assertions: text_relic_remaining".into()),
            RE::DynamicAbility(_)=>text_fail.push("dynamic ability assertions: text_relic_dynamic_abilities".into()),
            RE::Spatial(_)=>text_fail.push("spatial effect assertions: text_relic_global_remaining".into()),
            RE::TokenCard(_) => text_fail.push("token card: no battle-observable case (no token deploy in the probe)".into()),
            RE::Global { ally, sel, profession_mask, buffs, .. } => {
                let side = if *ally { "ally" } else { "enemy" };
                let targets = if *ally { op_targets(&units, sel, *profession_mask) } else { enemy_targets(&units, sel) };
                for gb in buffs {
                    attr_check(side, targets.clone(), &gb.mods, None, &mut text_fail, &mut checks);
                    for &(trig, node) in &gb.program {
                        match (trig, node) {
                            (Trigger::OwnerBorn, Node::ModifySp { value }) => {
                                let tv = text_value(&usage, &["初始技力"]).filter(|t| !t.1).map(|t| t.0).or_else(|| text_value_before(&usage, "点技力"));
                                match tv {
                                    Some(tv) if close(tv, value.to_f64()) => checks.push(json!({"type": "born_sp", "targets": targets, "value": tv})),
                                    other => text_fail.push(format!("born sp: text {other:?} vs {}", value.to_f64())),
                                }
                            }
                            (Trigger::TakeDamage | Trigger::OutputDamage, Node::ModifySp { value }) => match text_value_before(&usage, "点技力") {
                                Some(tv) if close(tv, value.to_f64()) => checks.push(json!({"type": "hit_sp", "targets": targets, "value": tv,
                                    "reason": if trig == Trigger::TakeDamage { "buff_on_take_damage" } else { "buff_on_output_damage" }})),
                                other => text_fail.push(format!("hit sp: text {other:?} vs {}", value.to_f64())),
                            },
                            (Trigger::OutputDamage, Node::DamageScale { mask, scale }) => {
                                let dt = match mask.0 {
                                    0b001 => Some(("PHYSICAL", &["造成的物理伤害"][..])),
                                    0b010 => Some(("MAGICAL", &["造成的法术伤害"][..])),
                                    _ => None,
                                };
                                match dt.and_then(|(n, w)| text_value(&usage, w).map(|t| (n, t))) {
                                    Some((n, (tv, true, _))) if close(1.0 + tv, scale.to_f64()) => {
                                        checks.push(json!({"type": "damage_dealt", "side": side, "targets": targets, "damage_type": n, "scale": 1.0 + tv}))
                                    }
                                    other => text_fail.push(format!("output damage scale: text {other:?} vs {}", scale.to_f64())),
                                }
                            }
                            (Trigger::TakeDamage, Node::DamageScale { mask, scale }) => {
                                let dt = match mask.0 {
                                    0b001 => Some(("PHYSICAL", &["受到的物理伤害", "物理伤害"][..])),
                                    0b010 => Some(("MAGICAL", &["受到的法术伤害", "法术伤害"][..])),
                                    0b100 => Some(("TRUE", &["受到的真实伤害", "真实伤害"][..])),
                                    _ => None,
                                };
                                match dt.and_then(|(n, w)| text_value(&usage, w).map(|t| (n, t))) {
                                    Some((n, (tv, true, _))) if close(1.0 + tv, scale.to_f64()) => {
                                        checks.push(json!({"type": "damage_taken", "side": side, "targets": targets, "damage_type": n, "scale": 1.0 + tv}))
                                    }
                                    other => text_fail.push(format!("damage scale: text {other:?} vs {}", scale.to_f64())),
                                }
                            }
                            (Trigger::TakeDamage, Node::Evade { prob, .. }) => {
                                // 有20%的概率闪避: the percentage precedes the word
                                let pct = format!("{}%", num_text(prob.to_f64() * 100.0));
                                if usage.contains(&pct) && usage.contains("闪避") {
                                    checks.push(json!({"type": "evade", "side": side, "targets": targets, "prob": prob.to_f64()}));
                                } else {
                                    text_fail.push(format!("evade: text lacks {pct} 闪避"));
                                }
                            }
                            (t, n) => text_fail.push(format!("node {n:?} at {t:?}: no case check")),
                        }
                    }
                }
            }
        }
        if !checks.is_empty() {
            pk.1 += 1;
        }
        if !text_fail.is_empty() {
            pk.2 += 1;
        }
        cases.push(json!({
            "id": format!("{topic}:{relic_id}:{}", row.key),
            "topic": topic,
            "relic": relic_id,
            "key": row.key,
            "usage": usage,
            "buff": {"key": row.key, "blackboard": row.bb.to_json()},
            "checks": checks,
            "text_unchecked": text_fail,
        }));
    }
    // de-duplicate identical (key, blackboard) rows: one battle per distinct row
    let mut seen = std::collections::BTreeSet::new();
    let mut uniq = Vec::new();
    let mut dups = 0;
    for c in cases {
        let sig = format!("{}|{}", c["buff"], c["checks"]);
        if seen.insert(sig) {
            uniq.push(c);
        } else {
            dups += 1;
        }
    }
    json!({
        "schema": "ak_game.relic-cases.v1",
        "probe": PROBE,
        "generator": "m1run --gen-relic-cases (src/relic_cases.rs)",
        "applied_rows": per_key.values().map(|v| v.0).sum::<usize>(),
        "duplicate_rows_folded": dups,
        "per_key": per_key.iter().map(|(k, v)| (k.clone(), json!({"applied_rows": v.0, "rows_with_checks": v.1, "rows_with_unchecked_text": v.2}))).collect::<serde_json::Map<_, _>>(),
        "cases": uniq,
    })
}

// ------------------------------------------------------------ evaluator ---

/// Per class: attributes right after the first unit of that class is born.
fn born_attrs(events: &[Value], side: &str) -> BTreeMap<String, BTreeMap<String, f64>> {
    let mut out: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
    let mut uid_class: BTreeMap<u64, (String, u64)> = BTreeMap::new();
    for e in events {
        let k = e["kind"].as_str().unwrap_or("");
        if (k == "deploy" || k == "spawn") && e["src"]["side"] == side {
            let class = e["src"]["class"].as_str().unwrap_or("").to_string();
            let uid = e["src"]["uid"].as_u64().unwrap_or(0);
            if out.contains_key(&class) {
                continue;
            }
            let m = e["post"]["attrs"].as_object().map(|o| o.iter().map(|(a, v)| (a.clone(), v.as_f64().unwrap_or(0.0))).collect()).unwrap_or_default();
            out.insert(class.clone(), m);
            uid_class.insert(uid, (class, e["frame"].as_u64().unwrap_or(0)));
        } else if k.starts_with("buff_") && e["dst"]["side"] == side {
            let uid = e["dst"]["uid"].as_u64().unwrap_or(u64::MAX);
            if let Some((class, frame)) = uid_class.get(&uid) {
                if e["frame"].as_u64() == Some(*frame) {
                    let m = out.get_mut(class).unwrap();
                    for (a, v) in e["post"].as_object().into_iter().flatten() {
                        if a != "stack" {
                            m.insert(a.clone(), v.as_f64().unwrap_or(0.0));
                        }
                    }
                }
            }
        }
    }
    out
}

fn approx(a: f64, b: f64) -> bool {
    // event values are rounded to 1e-6; clamps are not modelled here
    (a - b).abs() <= 2e-3 + 2e-4 * b.abs()
}

/// Evaluate one case's checks on (with, without) event logs. Returns the
/// failures (empty = pass) and the number of individual assertions made.
pub fn evaluate(case: &Value, with: &[Value], without: &[Value]) -> (Vec<String>, usize) {
    let mut fails = Vec::new();
    let mut n = 0usize;
    let applied = with.iter().any(|e| e["kind"] == "relic_apply" && e["logic"]["source_kind"] == "relic" && e["logic"]["result"] == "applied");
    n += 1;
    if !applied {
        fails.push("no applied relic_apply event".into());
    }
    for c in case["checks"].as_array().into_iter().flatten() {
        let ty = c["type"].as_str().unwrap_or("");
        let targets: Vec<&str> = c["targets"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
        match ty {
            "unit_attr" => {
                let side = c["side"].as_str().unwrap_or("ally");
                let (w, wo) = (born_attrs(with, side), born_attrs(without, side));
                let attr = c["attr"].as_str().unwrap_or("");
                let v = c["value"].as_f64().unwrap_or(0.0);
                for (class, a1) in &w {
                    let Some(a0) = wo.get(class) else { continue };
                    let (x1, x0) = (a1.get(attr).copied().unwrap_or(0.0), a0.get(attr).copied().unwrap_or(0.0));
                    n += 1;
                    if targets.contains(&class.as_str()) {
                        let want = if c["op"] == "mul" { x0 * (1.0 + v) } else { x0 + v };
                        if !approx(x1, want) {
                            fails.push(format!("{class}.{attr}: with {x1} want {want} (without {x0})"));
                        }
                    } else if !approx(x1, x0) {
                        fails.push(format!("{class}.{attr} not a target but changed {x0} -> {x1}"));
                    }
                }
            }
            "level" | "life_point" => {
                let f = c["field"].as_str().unwrap_or("");
                let v = c["value"].as_f64().unwrap_or(0.0);
                let ev = with.iter().find(|e| e["kind"] == "relic_apply" && e["logic"]["source_kind"] == "relic" && e["post"].get(f).is_some());
                n += 1;
                match ev {
                    Some(e) => {
                        let (p, q) = (e["pre"][f].as_f64().unwrap_or(0.0), e["post"][f].as_f64().unwrap_or(0.0));
                        let want = if c["op"] == "mul" { p * v } else { p + v };
                        if !approx(q, want) {
                            fails.push(format!("{f}: {p} -> {q}, want {want}"));
                        }
                    }
                    None => fails.push(format!("{f}: no relic_apply change")),
                }
                if ty == "life_point" {
                    let end = |l: &[Value]| l.last().map(|e| (e["post"]["life_point"].as_f64().unwrap_or(0.0), e["post"]["escaped"].as_f64().unwrap_or(0.0)));
                    if let (Some((l1, e1)), Some((l0, e0))) = (end(with), end(without)) {
                        if e1 == 0.0 && e0 == 0.0 {
                            n += 1;
                            if !approx(l1 - l0, v) {
                                fails.push(format!("battle_end life {l1} - {l0} != {v}"));
                            }
                        }
                    }
                }
            }
            "sp_cost" => {
                let s = c["scale"].as_f64().unwrap_or(1.0);
                for t in &targets {
                    let f = format!("{t}.sp_cost");
                    let Some(e) = with.iter().find(|e| e["kind"] == "relic_apply" && e["post"].get(&f).is_some()) else { continue };
                    n += 1;
                    let (p, q) = (e["pre"][&f].as_f64().unwrap_or(0.0), e["post"][&f].as_f64().unwrap_or(0.0));
                    // CSkillCostMul writes ObscuredInt after Single
                    // multiplication and ties-even RoundToInt; the text ratio
                    // is applied before the integer conversion.
                    let want=(p as f32*s as f32).round_ties_even() as f64;
                    if !approx(q, want) {
                        fails.push(format!("{f}: {p} -> {q}, want RoundToInt({p} * {s})={want}"));
                    }
                }
            }
            "born_sp" => {
                let v = c["value"].as_f64().unwrap_or(0.0);
                for t in &targets {
                    let born = with.iter().any(|e| e["kind"] == "deploy" && e["src"]["class"] == *t);
                    if !born {
                        continue;
                    }
                    n += 1;
                    let hit = with.iter().any(|e| e["kind"] == "sp_change" && e["dst"]["class"] == *t && e["logic"]["reason"] == "buff_owner_born" && approx(e["logic"]["value"].as_f64().unwrap_or(0.0), v));
                    if !hit {
                        fails.push(format!("{t}: no born sp_change {v}"));
                    }
                }
            }
            "damage_taken" => {
                let s = c["scale"].as_f64().unwrap_or(1.0);
                let side = c["side"].as_str().unwrap_or("enemy");
                let dtype = c["damage_type"].as_str().unwrap_or("");
                let mut seen = 0;
                for e in with.iter().filter(|e| e["kind"] == "damage_settle" && e["dst"]["side"] == side && e["logic"]["damage_type"] == dtype) {
                    if !targets.contains(&e["dst"]["class"].as_str().unwrap_or("")) {
                        continue;
                    }
                    let f = e["logic"]["stages"]["formula"].as_f64().unwrap_or(0.0);
                    let a = e["logic"]["stages"]["after_fragile_protect"].as_f64().unwrap_or(0.0);
                    seen += 1;
                    if f > 0.0 && !approx(a, f * s) {
                        fails.push(format!("packet to {}: {f} -> {a}, want x{s}", e["dst"]["class"]));
                        break;
                    }
                }
                n += seen.min(1);
            }
            "evade" => {
                let p = c["prob"].as_f64().unwrap_or(0.0);
                for e in with.iter().filter(|e| e["kind"] == "dodge" && e["logic"]["rule"] == "buff_evade") {
                    n += 1;
                    if !approx(e["logic"]["prob"].as_f64().unwrap_or(0.0), p) {
                        fails.push(format!("dodge prob {} != {p}", e["logic"]["prob"]));
                        break;
                    }
                }
            }
            "deploy_cost" => {
                let v = c["value"].as_f64().unwrap_or(0.0);
                let paid = |l: &[Value], t: &str| l.iter().find(|e| e["kind"] == "deploy" && e["src"]["class"] == t).map(|e| e["pre"]["cost"].as_f64().unwrap_or(0.0) - e["post"]["cost"].as_f64().unwrap_or(0.0));
                for t in &targets {
                    if let (Some(a), Some(b)) = (paid(with, t), paid(without, t)) {
                        n += 1;
                        if !approx(a - b, v) && !(b + v < 0.0 && a == 0.0) {
                            fails.push(format!("{t}: deploy cost {b} -> {a}, want {v:+}"));
                        }
                    }
                }
            }
            "hit_sp" => {
                let v = c["value"].as_f64().unwrap_or(0.0);
                let reason = c["reason"].as_str().unwrap_or("");
                for e in with.iter().filter(|e| e["kind"] == "sp_change" && e["logic"]["reason"] == reason) {
                    n += 1;
                    if !targets.contains(&e["dst"]["class"].as_str().unwrap_or("")) || !approx(e["logic"]["value"].as_f64().unwrap_or(0.0), v) {
                        fails.push(format!("sp_change {e}"));
                        break;
                    }
                }
            }
            "damage_dealt" => {
                let s = c["scale"].as_f64().unwrap_or(1.0);
                let dtype = c["damage_type"].as_str().unwrap_or("");
                let mut seen = 0;
                for e in with.iter().filter(|e| e["kind"] == "damage_settle" && e["logic"]["damage_type"] == dtype) {
                    if !targets.contains(&e["src"]["class"].as_str().unwrap_or("")) {
                        continue;
                    }
                    let f = e["logic"]["stages"]["formula"].as_f64().unwrap_or(0.0);
                    let a = e["logic"]["stages"]["after_fragile_protect"].as_f64().unwrap_or(0.0);
                    seen += 1;
                    if f > 0.0 && !approx(a, f * s) {
                        fails.push(format!("packet from {}: {f} -> {a}, want x{s}", e["src"]["class"]));
                        break;
                    }
                }
                n += seen.min(1);
            }
            "level_hidden_group" => {}
            other => fails.push(format!("unknown check {other}")),
        }
    }
    (fails, n)
}
