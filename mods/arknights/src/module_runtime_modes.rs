//! [STUB FunnelNormalAttack/MultiFunnelNormalAttack] The literal floating-unit
//! trait and skill hosts own their damage, ramp, targeting and lifetimes.
use crate::{opcomp::GeneralPlan, prefab::Comp, snapshot::SquadChar};
use serde_json::Value;

pub(crate) fn funnel(c: &Value, sc: &SquadChar, comps: &[Comp]) -> Option<Result<GeneralPlan, String>> {
    if crate::cammou_funnel::owns(&sc.char_id) { return None; }
    crate::trait_summon::compile(c, sc.evolve_phase as i64, sc.level, sc.potential_rank)
        .filter(|p| p.kind == crate::trait_summon::Kind::Funnel)?;
    // Empty visual/trait-override carriers introduce no extra combat packet.
    // The selected trait board is consumed by trait_summon and by the skill's
    // existing floating-unit producer, rather than attaching both producers.
    let valid = comps.iter().all(|a| {
        a.nodes.is_empty() && match a.class.as_str() {
            "FunnelNormalAttack" | "MultiFunnelNormalAttack" => a.opt_i64("_damageType") == 2
                && a.buffs.is_empty(),
            "PassiveBuffAbility" => a.buffs.values().flatten().all(|b| b.template == "empty"
                && b.mods.is_empty() && b.abnormal_flags.is_empty()),
            "SelectorTrigger" | "AdvancedSelector" | "AutoLoadBoxRange" | "SelfSelector" => true,
            "EmptyAbility" => a.buffs.is_empty(),
            _ => false,
        }
    });
    valid.then(|| Ok(GeneralPlan { abilities: vec![], controlled_marks: vec![] }))
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_the_executable_floating_trait_can_own_its_mode() {
        let c=json!({"description":"操作浮游单元造成法术伤害", "trait":{"candidates":[{"unlockCondition":{"phase":0,"level":1},"requiredPotentialRank":0,"blackboard":[{"key":"init_atk_scale","value":0.2},{"key":"delta_atk_scale","value":0.15},{"key":"max_atk_scale","value":1.2},{"key":"max_stack_cnt","value":7}]}]}});
        let sc:SquadChar=serde_json::from_value(json!({"charId":"test","evolvePhase":2,"level":60})).unwrap();
        let mut a=Comp{class:"FunnelNormalAttack".into(),..Default::default()};
        a.opts.insert("_damageType".into(),json!(2));
        assert!(funnel(&c,&sc,&[a.clone()]).unwrap().is_ok());
        a.class="UnknownAbility".into();
        assert!(funnel(&c,&sc,&[a]).is_none());
        assert!(funnel(&json!({"description":"攻击造成法术伤害"}),&sc,&[]).is_none());
    }
}
