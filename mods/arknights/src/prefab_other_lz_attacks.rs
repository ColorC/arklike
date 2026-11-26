//! [STUB AdvancedSelector/FeverCommonBehaviour/MultiMeleeAttack]
//! O09 compound attacks selected by literal description and selected BB data.
use crate::{
    attributes::{Attr, FormulaItem as F},
    fp::Fp,
    opskill::SkillPlan,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Thunder,
    NeuralChain,
    PalsyField,
    Liberator,
    DollGuard,
    Parry,
    Notes,
    FlightVolley,
    HunterNext,
    IceTiles,
    Conveyor,
    TeamBurst,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub mods: Vec<(Attr, F, Fp)>,
    pub selected: BTreeMap<String, Fp>,
    pub members: BTreeSet<String>,
    pub kazimierz: BTreeSet<String>,
    pub duration: Fp,
    pub reload: Fp,
    pub landing_range: Vec<(i32, i32)>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values[k]
    }
    pub fn s(&self, k: &str) -> Fp {
        self.selected[k]
    }
}
pub fn compile(prefab_id: &str, lv: &Value) -> Option<Result<SkillPlan, String>> {
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let (text, _, missing) = crate::skill::render(lv["description"].as_str()?, &bb);
    let (kind, keys): (_, &[&str]) = if text.contains("每次落雷使攻击力") {
        (
            Kind::Thunder,
            &[
                "attack@atk_scale_s2",
                "attack@max_target_s2",
                "thunder_atk",
                "thunder_max_stack_cnt",
            ],
        )
    } else if text.contains("跳跃至其他") && text.contains("神经损伤爆发期间") {
        (
            Kind::NeuralChain,
            &[
                "base_attack_time",
                "attack@atk_scale",
                "attack@chain.atk_scale",
                "attack@ep_damage_ratio",
                "chain_times",
                "attack@element_atk_scale",
            ],
        )
    } else if text.contains("麻痹层数上限降为2") {
        (
            Kind::PalsyField,
            &[
                "atk",
                "attack@max_target",
                "atk_scale",
                "chain_times",
                "max_trigger_cnt",
                "interval_projectile_trigger",
                "per_active",
            ],
        )
    } else if text.contains("每击倒一名敌人时特性倍率") {
        (
            Kind::Liberator,
            &[
                "attack@atk_scale",
                "attack@max_target",
                "trait_up",
                "per_kill_reduce",
                "atk_scale",
            ],
        )
    } else if text.contains("技能期间被击倒后") && text.contains("也能阻挡敌人") {
        (Kind::DollGuard, &["def", "block_cnt", "taunt_level"])
    } else if text.contains("纳刀后停止攻击") {
        (
            Kind::Parry,
            &[
                "multi_times",
                "multi_atk_scale",
                "multi_hit_interval",
                "nadao_duration",
                "nadaodonghua_duration",
            ],
        )
    } else if text.contains("同时使用钢琴和风琴音色") {
        (Kind::Notes, &["attack@atk_scale"])
    } else if text.contains("分别射出3、4、5支") {
        (
            Kind::FlightVolley,
            &[
                "attack@atk_scale_loop",
                "attack@atk_scale_end",
                "attack@fly_height",
                "attack@fly_duration",
                "attack@fly_end_duration",
            ],
        )
    } else if text.starts_with("下次攻击的攻击力提高至")
        && bb.len() == 1
        && crate::skill::prefab_classes(prefab_id)
            .is_some_and(|c| c.iter().any(|c| c == "HunterBulletTrigger"))
    {
        (Kind::HunterNext, &["atk_scale"])
    } else if text.contains("随机地块召唤冰凌") {
        (
            Kind::IceTiles,
            &["base_attack_time", "attack@cold", "attack@atk_scale"],
        )
    } else if text.contains("便携传送带") {
        (
            Kind::Conveyor,
            &[
                "atk",
                "def",
                "atk_scale",
                "block_cnt",
                "interval",
                "conveyor_speed",
                "mass_level",
                "thumpy[ep_break_water].def",
            ],
        )
    } else if text.contains("其他Ave") && text.contains("额外释放一次") && text.contains("地面敌人")
    {
        (Kind::TeamBurst, &["atk_scale", "times"])
    } else {
        return None;
    };
    Some((|| {
        if !missing.is_empty()
            || keys
                .iter()
                .any(|k| bb.get(*k).is_none_or(|v| !v.is_finite()))
        {
            return Err("literal O09 attack operands missing".into());
        }
        let mut mods = vec![];
        for (k, a, f) in [
            ("atk", Attr::Atk, F::Multiplier),
            ("def", Attr::Def, F::Multiplier),
            ("block_cnt", Attr::BlockCnt, F::Addition),
            ("taunt_level", Attr::TauntLevel, F::Addition),
            ("base_attack_time", Attr::BaseAttackTime, F::Addition),
        ] {
            if let Some(v) = bb.get(k) {
                mods.push((a, f, Fp::from_data(*v)));
            }
        }
        let duration = Fp::from_data(
            lv["duration"]
                .as_f64()
                .ok_or("literal attack duration absent")?,
        );
        Ok(SkillPlan {
            other_lz_attacks: Some(Arc::new(Plan {
                kind,
                values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
                mods,
                selected: Default::default(),
                members: Default::default(),
                kazimierz: Default::default(),
                duration,
                reload: Fp::ZERO,
                landing_range: vec![],
            })),
            infinite: kind == Kind::HunterNext,
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        })
    })())
}
pub(crate) fn bind(
    skill: &mut crate::skill::SkillDef,
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
) {
    let Some(p) = skill
        .prefab
        .as_mut()
        .and_then(|p| Arc::make_mut(p).other_lz_attacks.as_mut())
        .map(Arc::make_mut)
    else {
        return;
    };
    if let Some(t) = crate::optalent::active_candidate(
        &c["trait"],
        sc.evolve_phase as i64,
        sc.level,
        sc.potential_rank,
    ) {
        for (k, v) in crate::skill::blackboard(&t["blackboard"]) {
            p.selected.insert(k, Fp::from_data(v));
        }
    }
    for (n, t) in c["talents"].as_array().into_iter().flatten().enumerate() {
        if let Some(t) = crate::optalent::active_candidate(
            t,
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        ) {
            for (k, v) in crate::skill::blackboard(&t["blackboard"]) {
                p.selected
                    .insert(format!("talent{n}@{k}"), Fp::from_data(v));
            }
        }
    }
    for (id, ch) in data.character_table.as_object().into_iter().flatten() {
        if ch["teamId"] == "mujica" {
            p.members.insert(id.clone());
        }
        if ch["nationId"] == "kazimierz" {
            p.kazimierz.insert(id.clone());
        }
    }
    if p.kind == Kind::HunterNext {
        p.reload = Fp::from_data(
            c["phases"][sc.evolve_phase]["attributesKeyFrames"][0]["data"]["baseAttackTime"]
                .as_f64()
                .expect("hunter reload interval"),
        );
    }
    if p.kind == Kind::FlightVolley {
        // "前方小范围" does not state geometry; use the immediately forward tile.
        p.landing_range = vec![(0, 1)];
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn unrelated_and_incomplete_shapes_do_not_succeed() {
        assert!(compile("", &serde_json::json!({"description":"无关文字"})).is_none());
        assert!(compile("",&serde_json::json!({"description":"技能期间每次落雷使攻击力+{thunder_atk:0%}","duration":10,"blackboard":[]})).unwrap().is_err());
    }
}
