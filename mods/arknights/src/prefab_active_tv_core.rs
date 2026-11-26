//! [STUB ActiveBuffAbility] Charged targeting, stored-energy stacks and talent amplification.
use crate::{fp::Fp, skill::{blackboard, render}};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { ChargedTargets, StoredStacks, Fragile }
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub trait_: BTreeMap<String, Fp>,
    pub talents: Vec<BTreeMap<String, Fp>>,
    pub duration: Fp,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp { self.values[k] }
    pub fn tr(&self, k: &str) -> Fp { self.trait_[k] }
    pub fn ta(&self, i: usize, k: &str) -> Fp { self.talents[i][k] }
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let b = blackboard(&lv["blackboard"]);
    let (t, _, missing) = render(lv["description"].as_str()?, &b);
    if !missing.is_empty() || b.values().any(|v| !v.is_finite()) { return None; }
    if !t.replace("\\n", "\n").split(['，','；','。','\n']).all(|c| {
        let c=c.trim();
        c.is_empty() || c.starts_with("攻击力+") || c=="攻击范围扩大" || c.starts_with("同时攻击")
            || c.starts_with("每次攻击造成相当于攻击力") || c.starts_with("蓄力额外效果：改为同时攻击")
            || c.starts_with("持续时间延长为") || c=="可主动关闭技能（期间可随时停止技能）"
            || c=="攻击间隔小幅缩短" || c=="每次攻击或发射储存能量后"
            || c.starts_with("使自身后续攻击力+") || c.starts_with("攻击速度+")
            || c.starts_with("发射转置能量可叠加") || c=="持续至技能结束"
            || c.starts_with("天赋的伤害加成提升至") || c=="持续时间无限"
    }) { return None; }
    let (kind, keys): (Kind, &[&str]) =
        if t.contains("蓄力额外效果：改为同时攻击") && t.contains("可主动关闭技能") {
            (Kind::ChargedTargets, &["attack@atk_scale", "attack@plus_max_target", "attack@plus_atk_scale", "enhance_duration"])
        } else if t.contains("每次攻击或发射储存能量后") && t.contains("发射转置能量可叠加") {
            (Kind::StoredStacks, &["base_attack_time", "attack@veen_s_2_buff[stack].atk", "attack@veen_s_2_buff[stack].attack_speed", "attack@veen_s_2_buff[stack].max_stack_cnt"])
        } else if t.contains("天赋的伤害加成提升至") && t.contains("持续时间无限") {
            (Kind::Fragile, &["atk", "scale_delta_to_one"])
        } else { return None; };
    if keys.iter().any(|k| !b.contains_key(*k)) { return None; }
    Some(Plan { kind, values: b.into_iter().map(|(k,v)| (k,Fp::from_data(v))).collect(), trait_: BTreeMap::new(), talents: vec![], duration: Fp::from_data(lv["duration"].as_f64()?) })
}
pub(crate) fn owns_talent(skill: &crate::skill::SkillDef, index: usize) -> bool {
    skill.prefab.as_ref().and_then(|p| p.tv_core.as_ref())
        .is_some_and(|p| match p.kind { Kind::Fragile => index == 0, Kind::StoredStacks => index < p.talents.len(), _ => false })
}
pub(crate) fn bind(skill: &mut crate::skill::SkillDef, _data: &crate::data::GameData, c: &Value, sc: &crate::snapshot::SquadChar) {
    let Some(p) = skill.prefab.as_mut().map(std::sync::Arc::make_mut) else { return; };
    let Some(p) = p.tv_core.as_mut() else { return; };
    if matches!(p.kind, Kind::ChargedTargets | Kind::StoredStacks) {
        let candidate = crate::optalent::active_candidate(&c["trait"], sc.evolve_phase as i64, sc.level, sc.potential_rank).expect("skill refers to selected trait");
        p.trait_ = blackboard(&candidate["blackboard"]).into_iter().map(|(k,v)| (k,Fp::from_data(v))).collect();
    }
    if matches!(p.kind, Kind::Fragile | Kind::StoredStacks) {
        p.talents = c["talents"].as_array().into_iter().flatten().filter_map(|t|
            crate::optalent::active_candidate(t, sc.evolve_phase as i64, sc.level, sc.potential_rank))
            .map(|t| blackboard(&t["blackboard"]).into_iter().map(|(k,v)| (k,Fp::from_data(v))).collect()).collect();
    }
}
#[cfg(all(test, feature = "repo-tests"))] mod tests {
    #[test] fn missing_stack_operands_refuse() {
        assert!(super::compile(&serde_json::json!({"description":"每次攻击或发射储存能量后，发射转置能量可叠加3层","blackboard":[],"duration":20})).is_none());
    }
}
