//! Conditional trigger effects shared by operator talents and enemy talents
//! (C4). A conditional talent is split into parts; each part is an
//! attribute buff, an attack-time scale or a damage-stage scale gated by one
//! [`Cond`], or a stack counter fed by an event. Classification is by
//! blackboard shape plus the rendered description text -- never by unit id.
//!
//! | shape (blackboard) | text | part | backend |
//! |---|---|---|---|
//! | ATTR + cnt | 阻挡N个(及)以上的敌人时，<attr clauses> | `AttrWhile(SelfBlockingAtLeast(cnt))` | `CondSelfBlocking` |
//! | ATTR + duration | 部署后N秒内<attr clauses> | `AttrWhile(SelfDeployedWithin(duration))` | `CondSelfDeployedWithin` |
//! | ATTR + interval | 在战场停留N秒后，<attr clauses> | `StackEvery { max 1 }` | `CondStackOnField` |
//! | ATTR + interval + max_stack_cnt | 每在场上停留N秒，<attr clauses>，最多可以叠加M次 | `StackEvery { max M }` | `CondStackOnField` |
//! | ATTR + max_stack_cnt | 每击杀一名/一个敌人(后)<attr clauses>(，最多叠加M次) | `StackOnKill` | `CondStackOnKill` |
//! | atk_scale | 攻击飞行/空中目标时 / 攻击(未)被阻挡的敌人(时) + 攻击力+X% / 提升至Y% / 伤害提升X% | `AtkScaleVs` | `CondAtkScaleVsTarget` |
//! | damage_scale | 对未被自身阻挡的敌人造成的伤害提升X% / 攻击未被自身阻挡的敌人时，自身造成的伤害+X% | `DamageScaleVs(TargetNotBlockedBySelf)` | `CondDamageScaleVsTarget` |
//! | damage_scale + hp_ratio | 攻击生命值低于/高于X%的敌人(时造成的)伤害提高Y% | `DamageScaleVs(TargetHpBelow/Above)` | `CondDamageScaleVsTarget` |
//! | def_penetrate_fixed / magic_resist_penetrate_fixed (+ ATTR) | 攻击(时)无视目标N(的)防御力 / 法术抗性 | `Penetrate` (+ `AttrWhile(None)`) | `CondPenetrateFixed` |
//!
//! Any other text on a matched shape falls through to the C3 refusal labels.

use crate::attributes::{Attr, FormulaItem};
use crate::fp::Fp;
use crate::optalent::Mods;
use crate::skill::clauses;
use std::collections::BTreeMap;

/// A condition on the owner or on the attacked target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cond {
    /// [STUB GlobalAuraAbility] Actual deployed attack-recovery skill carriers.
    SelfAttackSpAllyCount(i64),
    /// [STUB AdjacentAllyToggleChecker] Eight surrounding cells, operators only.
    SelfNoNearbyAllies,
    /// [STUB CheckEnemyInRange] A live ground enemy inside current attack range.
    SelfGroundEnemyInRange,
    /// [STUB CheckEPInjury] A friendly operator with injury inside current range.
    SelfElementInjuryInRange,
    /// [STUB FilterAbilityFamily] Skill effect/empowered attack lifetime.
    OwnerSkillActive,
    /// [STUB HpRatioToggleChecker] Strict pre-update owner HP threshold.
    SelfHpAbove(Fp),
    /// [STUB CheckCharacterAround] Four orthogonally adjacent operator tiles.
    SelfNoAdjacentAllies,
    /// The owner blocks at least n enemies (`Blocker.used >= n`).
    SelfBlockingAtLeast(i64),
    /// [STUB BlockedToggleChecker] No enemy currently blocked by this owner.
    SelfNotBlocking,
    /// The owner was deployed less than t seconds ago.
    SelfDeployedWithin(Fp),
    TargetFlying,
    /// The target is blocked by any unit.
    TargetBlocked,
    TargetUnblocked,
    TargetNotBlockedBySelf,
    /// hp / max_hp < ratio 假设：.
    TargetHpBelow(Fp),
    /// hp / max_hp > ratio 假设：.
    TargetHpAbove(Fp),
    /// Target carries the abnormal flag bit.
    TargetAbnormal(u32),
}

impl Cond {
    pub fn label(&self) -> &'static str {
        match self {
            Cond::SelfAttackSpAllyCount(_) => "self_attack_sp_ally_count",
            Cond::SelfNoNearbyAllies => "self_no_nearby_allies",
            Cond::SelfGroundEnemyInRange => "self_ground_enemy_in_range",
            Cond::SelfElementInjuryInRange => "self_element_injury_in_range",
            Cond::OwnerSkillActive => "owner_skill_active",
            Cond::SelfHpAbove(_) => "self_hp_above",
            Cond::SelfNoAdjacentAllies => "self_no_adjacent_allies",
            Cond::SelfBlockingAtLeast(_) => "self_blocking_at_least",
            Cond::SelfNotBlocking => "self_not_blocking",
            Cond::SelfDeployedWithin(_) => "self_deployed_within",
            Cond::TargetFlying => "target_flying",
            Cond::TargetBlocked => "target_blocked",
            Cond::TargetUnblocked => "target_unblocked",
            Cond::TargetNotBlockedBySelf => "target_not_blocked_by_self",
            Cond::TargetHpBelow(_) => "target_hp_below",
            Cond::TargetHpAbove(_) => "target_hp_above",
            Cond::TargetAbnormal(_) => "target_abnormal",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CondPart {
    /// [STUB AuraAbility] One operator in the forward tile during the skill.
    FrontBlockDuringSkill { count: Fp },
    /// [STUB AuraAbility] Once for each ground enemy entering attack range.
    TrembleOnFirstEntry { duration: Fp, modes: Vec<u8> },
    /// Attribute buff on the owner while the owner condition holds
    /// (`None` = permanent from deploy).
    AttrWhile { cond: Option<Cond>, mods: Mods },
    /// Attack packet atk x scale when the target condition holds.
    AtkScaleVs { cond: Cond, scale: Fp },
    /// Damage after the formula x scale when the target condition holds.
    DamageScaleVs { cond: Cond, scale: Fp },
    /// One STACK of `mods` per kill by the owner, at most `max`.
    StackOnKill { mods: Mods, max: i32 },
    /// One STACK of `mods` each `interval` seconds on the field, at most `max`.
    StackEvery { interval: Fp, mods: Mods, max: i32 },
    /// Fixed defence / resistance penetration on the owner's packets.
    Penetrate { def: Fp, res: Fp },
}

impl CondPart {
    pub fn label(&self) -> &'static str {
        match self {
            CondPart::FrontBlockDuringSkill{..} => "front_block_during_skill",
            CondPart::TrembleOnFirstEntry { .. } => "tremble_on_first_entry",
            CondPart::AttrWhile { cond: None, .. } => "attr_permanent",
            CondPart::AttrWhile { cond: Some(c), .. } => c.label(),
            CondPart::AtkScaleVs { .. } => "atk_scale_vs_target",
            CondPart::DamageScaleVs { .. } => "damage_scale_vs_target",
            CondPart::StackOnKill { .. } => "stack_on_kill",
            CondPart::StackEvery { .. } => "stack_on_field",
            CondPart::Penetrate { .. } => "penetrate_fixed",
        }
    }
}

fn num_text(v: f64) -> String {
    let t = format!("{v:.4}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn pct(v: f64) -> String {
    format!("{}%", num_text(v * 100.0))
}

/// Ways a count is written (digit or Chinese numeral).
fn count_forms(n: i64) -> Vec<String> {
    let cn = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九", "十"];
    let mut v = vec![n.to_string()];
    if (0..=10).contains(&n) {
        v.push(cn[n as usize].to_string());
    }
    if n == 2 {
        v.push("两".into());
    }
    v
}

fn attr_words(a: Attr) -> Vec<&'static str> {
    let mut w = crate::optalent::words(a).to_vec();
    if a == Attr::AttackSpeed {
        w.push("攻速");
    }
    w
}

/// Every attribute of `attrs` named in `part` with its value (`%` ->
/// MULTIPLIER, bare number -> ADDITION), and every clause of `part` names
/// one of them.
fn attr_part(part: &str, attrs: &[(Attr, f64)]) -> Option<Mods> {
    let cls = clauses(part);
    if cls.is_empty() {
        return None;
    }
    let mut mods = Vec::new();
    for (a, v) in attrs {
        let ws = attr_words(*a);
        let c = cls.iter().find(|c| ws.iter().any(|w| c.contains(w)))?;
        let item = if c.contains(&pct(v.abs())) {
            FormulaItem::Multiplier
        } else if c.contains(&num_text(v.abs())) {
            FormulaItem::Addition
        } else {
            return None;
        };
        mods.push((*a, item, Fp::from_data(*v)));
    }
    for c in &cls {
        if !attrs.iter().any(|(a, _)| attr_words(*a).iter().any(|w| c.contains(w))) {
            return None;
        }
    }
    Some(mods)
}

fn strip_any<'a>(s: &'a str, prefixes: &[String]) -> Option<&'a str> {
    prefixes.iter().find_map(|p| s.strip_prefix(p.as_str()))
}

/// Words that mean the effect reaches other units or has another trigger.
const OTHER_SCOPE: &[&str] = &["所有", "周围", "攻击范围内", "召唤", "仅一次", "优先", "技能", "部署区"];

/// Try the conditional shapes on a rendered talent text. `None` = not one
/// of them (the caller keeps its C3 labels).
pub fn classify_operator(text: &str, bb: &BTreeMap<String, f64>) -> Option<Vec<CondPart>> {
    let mut attrs = Vec::new();
    let mut other: Vec<&str> = Vec::new();
    for (k, v) in bb {
        match Attr::from_bb_key(k) {
            Some(a) => attrs.push((a, *v)),
            None => other.push(k.as_str()),
        }
    }
    let text = text.trim().trim_end_matches(['。', '）', ')']);
    if OTHER_SCOPE.iter().any(|w| text.contains(w)) {
        return None;
    }
    let secs = |v: f64| vec![format!("{}秒", num_text(v))];
    match (other.as_slice(), attrs.is_empty()) {
        (["cnt"], false) => {
            let n = bb["cnt"].round() as i64;
            let rest = text.strip_prefix("阻挡")?;
            let rest = strip_any(rest, &count_forms(n))?;
            let rest = rest.strip_prefix("个及以上的敌人时，").or_else(|| rest.strip_prefix("个以上的敌人时，"))?;
            let mods = attr_part(rest, &attrs)?;
            Some(vec![CondPart::AttrWhile { cond: Some(Cond::SelfBlockingAtLeast(n)), mods }])
        }
        (["duration"], false) => {
            let d = bb["duration"];
            let rest = text.strip_prefix("部署后")?;
            let rest = strip_any(rest, &secs(d))?.strip_prefix('内')?;
            let mods = attr_part(rest, &attrs)?;
            Some(vec![CondPart::AttrWhile { cond: Some(Cond::SelfDeployedWithin(Fp::from_data(d))), mods }])
        }
        (["interval"], false) => {
            let iv = bb["interval"];
            let rest = text.strip_prefix("在战场停留")?;
            let rest = strip_any(rest, &secs(iv))?.strip_prefix("后，")?;
            let rest = rest.strip_prefix("自身").unwrap_or(rest);
            let mods = attr_part(rest, &attrs)?;
            Some(vec![CondPart::StackEvery { interval: Fp::from_data(iv), mods, max: 1 }])
        }
        (["interval", "max_stack_cnt"], false) => {
            let (iv, mx) = (bb["interval"], bb["max_stack_cnt"]);
            let rest = text.strip_prefix("每在场上停留")?;
            let rest = strip_any(rest, &secs(iv))?.strip_prefix('，')?;
            let tail = format!("，最多可以叠加{}次", mx as i64);
            let rest = rest.strip_suffix(tail.as_str())?;
            let mods = attr_part(rest, &attrs)?;
            Some(vec![CondPart::StackEvery { interval: Fp::from_data(iv), mods, max: mx as i32 }])
        }
        (["max_stack_cnt"], false) => {
            let mx = bb["max_stack_cnt"] as i64;
            let rest = ["每击杀一名敌人后", "每击杀一个敌人后", "每击杀一名敌人", "每击杀一个敌人"].iter().find_map(|p| text.strip_prefix(p))?;
            let rest = rest.strip_prefix("获得").or_else(|| rest.strip_prefix("自身的")).unwrap_or(rest);
            let rest = [format!("，最多可以叠加{mx}次"), format!("，最多叠加{mx}次"), format!("，最多可叠加{mx}层")]
                .iter()
                .find_map(|t| rest.strip_suffix(t.as_str()))
                .unwrap_or(rest);
            let mods = attr_part(rest, &attrs)?;
            Some(vec![CondPart::StackOnKill { mods, max: mx as i32 }])
        }
        (["atk_scale"], true) => {
            let s = bb["atk_scale"];
            let (cond, rest) = if let Some(r) = text.strip_prefix("攻击飞行目标时").or_else(|| text.strip_prefix("攻击空中目标时")) {
                (Cond::TargetFlying, r)
            } else if let Some(r) = text.strip_prefix("攻击未被阻挡的敌人时") {
                (Cond::TargetUnblocked, r)
            } else if let Some(r) = text.strip_prefix("攻击被阻挡的敌人时").or_else(|| text.strip_prefix("攻击被阻挡的敌人")) {
                (Cond::TargetBlocked, r)
            } else {
                return None;
            };
            let rest = rest.trim_start_matches('，');
            let ok = [format!("攻击力+{}", pct(s - 1.0)), format!("攻击力提升至{}", pct(s)), format!("造成伤害提升{}", pct(s - 1.0))].iter().any(|w| rest == w.as_str());
            ok.then(|| vec![CondPart::AtkScaleVs { cond, scale: Fp::from_data(s) }])
        }
        (["damage_scale"], true) => {
            let s = bb["damage_scale"];
            let ok = text == format!("对未被自身阻挡的敌人造成的伤害提升{}", pct(s - 1.0)) || text == format!("攻击未被自身阻挡的敌人时，自身造成的伤害+{}", pct(s - 1.0));
            ok.then(|| vec![CondPart::DamageScaleVs { cond: Cond::TargetNotBlockedBySelf, scale: Fp::from_data(s) }])
        }
        (["damage_scale", "hp_ratio"], true) => {
            let (s, r) = (bb["damage_scale"], bb["hp_ratio"]);
            let inc = pct(s - 1.0);
            let below = text == format!("攻击生命值低于{}的敌人伤害提高{inc}", pct(r)) || text == format!("攻击生命值低于{}的敌人时造成的伤害提高{inc}", pct(r));
            let above = text == format!("攻击生命值高于{}的敌人伤害提高{inc}", pct(r)) || text == format!("攻击生命值高于{}的敌人时造成的伤害提高{inc}", pct(r));
            let cond = match (below, above) {
                (true, false) => Cond::TargetHpBelow(Fp::from_data(r)),
                (false, true) => Cond::TargetHpAbove(Fp::from_data(r)),
                _ => return None,
            };
            Some(vec![CondPart::DamageScaleVs { cond, scale: Fp::from_data(s) }])
        }
        (["def_penetrate_fixed"], _) | (["magic_resist_penetrate_fixed"], _) => {
            let def = other[0] == "def_penetrate_fixed";
            let v = bb[other[0]];
            let n = num_text(v);
            let what = if def { "防御力" } else { "法术抗性" };
            let pen_ok = |c: &str| {
                [format!("攻击时无视目标{n}的{what}"), format!("攻击时无视目标{n}{what}"), format!("攻击无视目标{n}的{what}"), format!("攻击无视目标{n}{what}"), format!("无视攻击目标{n}{what}")]
                    .iter()
                    .any(|w| c == w.as_str())
            };
            let cls = clauses(text);
            let (pen, rest): (Vec<&String>, Vec<&String>) = cls.iter().partition(|c| pen_ok(c));
            if pen.len() != 1 {
                return None;
            }
            let v = Fp::from_data(v);
            let mut parts = vec![CondPart::Penetrate { def: if def { v } else { Fp::ZERO }, res: if def { Fp::ZERO } else { v } }];
            if !attrs.is_empty() {
                let rest: Vec<&str> = rest.iter().map(|c| c.trim_start_matches("自身")).collect();
                let mods = attr_part(&rest.join("，"), &attrs)?;
                parts.insert(0, CondPart::AttrWhile { cond: None, mods });
            } else if !rest.is_empty() {
                return None;
            }
            Some(parts)
        }
        _ => None,
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;

    fn bb(kv: &[(&str, f64)]) -> BTreeMap<String, f64> {
        kv.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn conditional_operator_shapes_follow_the_text() {
        let blackd = classify_operator("阻挡两个及以上的敌人时，防御力+19%", &bb(&[("cnt", 2.0), ("def", 0.19)])).unwrap();
        assert_eq!(blackd, vec![CondPart::AttrWhile { cond: Some(Cond::SelfBlockingAtLeast(2)), mods: vec![(Attr::Def, FormulaItem::Multiplier, Fp::from_data(0.19))] }]);
        let astesi = classify_operator("每在场上停留20秒，攻击速度+5，最多可以叠加5次", &bb(&[("interval", 20.0), ("max_stack_cnt", 5.0), ("attack_speed", 5.0)])).unwrap();
        assert!(matches!(&astesi[0], CondPart::StackEvery { max: 5, mods, .. } if mods[0].1 == FormulaItem::Addition));
        let crow = classify_operator("每击杀一个敌人+3攻速，最多叠加12次", &bb(&[("attack_speed", 3.0), ("max_stack_cnt", 12.0)])).unwrap();
        assert!(matches!(&crow[0], CondPart::StackOnKill { max: 12, .. }));
        let rang = classify_operator("攻击飞行目标时，攻击力+50%", &bb(&[("atk_scale", 1.5)])).unwrap();
        assert_eq!(rang, vec![CondPart::AtkScaleVs { cond: Cond::TargetFlying, scale: Fp::from_data(1.5) }]);
        let absin = classify_operator("攻击生命值低于40%的敌人伤害提高30%", &bb(&[("damage_scale", 1.3), ("hp_ratio", 0.4)])).unwrap();
        assert_eq!(absin, vec![CondPart::DamageScaleVs { cond: Cond::TargetHpBelow(Fp::from_data(0.4)), scale: Fp::from_data(1.3) }]);
        let rdoc = classify_operator("自身生命上限+12%，攻击无视目标140的防御力", &bb(&[("max_hp", 0.12), ("def_penetrate_fixed", 140.0)])).unwrap();
        assert_eq!(rdoc.len(), 2);
        // other targets / triggers stay out
        assert!(classify_operator("在战场停留30秒后，仅一次使场上与待部署区的所有重装和辅助干员攻击力+12%", &bb(&[("interval", 30.0), ("atk", 0.12)])).is_none());
        assert!(classify_operator("优先攻击晕眩的敌人且攻击晕眩敌人时攻击力提升至165%", &bb(&[("atk_scale", 1.65)])).is_none());
        assert!(classify_operator("攻击范围内存在2名及以上敌人时，攻击速度+12", &bb(&[("cnt", 2.0), ("attack_speed", 12.0)])).is_none());
    }
}
