//! [STUB ActiveBuffAbility] Literal elemental recovery, airborne healing,
//! dodge/reveal auras and additional healing-chain recipients.
use crate::{attributes::{Attr, FormulaItem}, fp::Fp, skill::{blackboard, render}};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { ElementRecovery, RandomAirHeal, SplashAirHeal, DodgeReveal, ChainHeal }
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub duration: Fp,
    pub trait_: BTreeMap<String, Fp>,
    pub talent: BTreeMap<String, Fp>,
    pub jump_grids: Vec<(i32, i32)>,
}
impl Plan {
    pub fn v(&self, key: &str) -> Fp { self.values[key] }
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || bb.values().any(|v| !v.is_finite()) { return None; }
    let (kind, keys): (Kind, &[&str]) =
        if text.contains("自身每秒回复") && text.contains("点元素损伤") {
            (Kind::ElementRecovery, &["max_hp", "ep_heal"])
        } else if text.contains("立刻起飞") && text.contains("每次随机回复攻击范围内已受伤的一名单位") {
            (Kind::RandomAirHeal, &["attack@base_attack_time", "attack@heal_scale"])
        } else if text.contains("立刻起飞") && text.contains("可以额外治疗一名起飞的干员") && text.contains("治疗目标时对目标周围") {
            (Kind::SplashAirHeal, &["attack@atk", "attack@splash_num", "attack@heal_scale", "attack@heal_scale_2"])
        } else if text.contains("物理闪避与法术闪避") && text.contains("并使敌人的隐匿效果失效") {
            (Kind::DodgeReveal, &["attack@prob"])
        } else if text.contains("每次治疗的跳跃次数") && !text.contains("天赋的触发条件") {
            (Kind::ChainHeal, &["attack_speed", "attack@chain.extra_value"])
        } else { return None; };
    if keys.iter().any(|k| !bb.contains_key(*k)) { return None; }
    let clauses: Vec<_> = text.split(['，', '；', '。', '\n']).map(str::trim).filter(|s| !s.is_empty()).collect();
    let complete = match kind {
        Kind::ElementRecovery => clauses.len() == 2 && clauses[0].starts_with("生命上限+")
            && clauses[1].starts_with("自身每秒回复") && clauses[1].ends_with("点元素损伤"),
        Kind::RandomAirHeal => clauses.len() == 3 && clauses[0] == "立刻起飞"
            && clauses[1] == "攻击间隔大幅度缩短" && clauses[2].starts_with("每次随机回复攻击范围内已受伤的一名单位相当于攻击力") && clauses[2].ends_with("的生命"),
        Kind::SplashAirHeal => clauses.len() == 4 && clauses[0] == "立刻起飞"
            && clauses[1].starts_with("攻击力+") && clauses[2] == "可以额外治疗一名起飞的干员"
            && clauses[3].starts_with("治疗目标时对目标周围的至多") && clauses[3].ends_with("的治疗效果"),
        Kind::DodgeReveal => clauses.len() == 2 && clauses[0].starts_with("攻击范围内的友军获得")
            && clauses[0].ends_with("的物理闪避与法术闪避") && clauses[1] == "并使敌人的隐匿效果失效",
        Kind::ChainHeal => clauses.len() == 2 && clauses[0].starts_with("攻击速度+")
            && clauses[1].starts_with("每次治疗的跳跃次数+"),
    };
    if !complete { return None; }
    Some(Plan { kind, values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
        duration: Fp::from_data(lv["duration"].as_f64()?), trait_: BTreeMap::new(),
        talent: BTreeMap::new(), jump_grids: vec![] })
}
pub(crate) fn bind(skill: &mut crate::skill::SkillDef, data: &crate::data::GameData, c: &Value, sc: &crate::snapshot::SquadChar) {
    let Some(prefab) = skill.prefab.as_mut().map(std::sync::Arc::make_mut) else { return; };
    let Some(p) = prefab.tv_support.as_mut() else { return; };
    let Some(base) = prefab.active_buff_text.as_mut().map(std::sync::Arc::make_mut) else { return; };
    if p.kind == Kind::RandomAirHeal {
        // The mode's attack@base_attack_time is its attack interval, in seconds.
        base.mods.push((Attr::BaseAttackTime, FormulaItem::FinalAddition,
            p.v("attack@base_attack_time") - c["phases"][sc.evolve_phase as usize]["attributesKeyFrames"][0]["data"]["baseAttackTime"].as_f64().map(Fp::from_data).expect("medic base attack interval")));
    }
    if p.kind == Kind::SplashAirHeal { base.mods.push((Attr::Atk, FormulaItem::Multiplier, p.v("attack@atk"))); }
    if matches!(p.kind, Kind::DodgeReveal | Kind::ChainHeal) {
        let tr = crate::optalent::active_candidate(&c["trait"], sc.evolve_phase as i64, sc.level, sc.potential_rank).expect("healing trait operands");
        p.trait_ = blackboard(&tr["blackboard"]).into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect();
    }
    if p.kind == Kind::ChainHeal {
        // bindings/projectiles.json: ChainLightningHitBehaviour's ConstBoxRange
        // is x-4, shared with the existing healing-chain projectile family.
        p.jump_grids = data.range_grids("x-4").expect("healing chain x-4 range");
        if let Some(t) = crate::optalent::active_candidate(&c["talents"][0], sc.evolve_phase as i64, sc.level, sc.potential_rank) {
            p.talent = blackboard(&t["blackboard"]).into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect();
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))] mod tests {
    #[test] fn operands_and_shape_are_required() {
        assert!(super::compile(&serde_json::json!({"description":"生命上限+50%，自身每秒回复100点元素损伤", "blackboard":[], "duration":20})).is_none());
        assert!(super::compile(&serde_json::json!({"description":"每秒造成伤害", "blackboard":[], "duration":20})).is_none());
    }
}
