//! [STUB AttachOrDetachSkill/ManaSkill/FeverCommonBehaviour] Literal modes.
use crate::{
    fp::Fp,
    opskill::SkillPlan,
    skill::{blackboard, render},
    snapshot::SquadChar,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mana,
    Timbre,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub initial: Fp,
    pub members: BTreeSet<String>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values[k]
    }
}
pub fn compile(lv: &Value) -> Option<Result<SkillPlan, String>> {
    let bb = blackboard(&lv["blackboard"]);
    let (t, _, missing) = render(lv["description"].as_str()?, &bb);
    let (kind, keys): (Kind, &[&str]) = if t.contains("每次攻击消耗")
        && t.contains("在找不到攻击目标时改为治疗友方干员")
    {
        (
            Kind::Mana,
            &[
                "atk",
                "sp_cost",
                "mana_init",
                "mana_max",
                "skill_cost_min_sp",
                "chant_duration",
            ],
        )
    } else if t.contains("可以切换钢琴（初始）或风琴音色演奏")
        && t.contains("Fever期间变为当前音色的二连击")
    {
        (
            Kind::Timbre,
            &["attack@atk", "attack@attack_speed", "attack@passby_delay"],
        )
    } else {
        return None;
    };
    Some((|| {
        if !missing.is_empty() || keys.iter().any(|k| !bb.contains_key(*k)) {
            return Err("literal mode operands missing".into());
        }
        Ok(SkillPlan {
            other_modes_remaining: Some(Arc::new(Plan {
                kind,
                initial: Fp::ZERO,
                members: BTreeSet::new(),
                values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            })),
            discard: (kind == Kind::Mana).then_some(vec![]),
            infinite: true,
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        })
    })())
}
pub(crate) fn bind(
    s: &mut crate::skill::SkillDef,
    data: &crate::data::GameData,
    c: &Value,
    sc: &SquadChar,
) {
    let Some(p) = s
        .prefab
        .as_mut()
        .and_then(|p| Arc::make_mut(p).other_modes_remaining.as_mut())
        .map(Arc::make_mut)
    else {
        return;
    };
    if p.kind == Kind::Mana {
        p.initial = p.v("mana_init");
        for t in c["talents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                crate::optalent::active_candidate(
                    t,
                    sc.evolve_phase as i64,
                    sc.level,
                    sc.potential_rank,
                )
            })
        {
            if let Some(v) = blackboard(&t["blackboard"]).get("mana_init") {
                p.initial += Fp::from_data(*v);
            }
        }
    } else {
        p.members = data
            .character_table
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, v)| v["teamId"] == "mujica")
            .map(|(id, _)| id.clone())
            .collect();
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn incomplete_modes_refuse() {
        assert!(super::compile(&serde_json::json!({"description":"每次攻击消耗2点魔力，在找不到攻击目标时改为治疗友方干员","blackboard":[]})).unwrap().is_err());
    }
}
