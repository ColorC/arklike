//! [STUB PassiveBuffAbility/GlobalAuraAbility/MapTagToggleChecker]
//! Literal module effects use selected text, blackboards and ordinary packets.
use crate::{
    equipment_talent_hosts::{Kind as Host, Plan},
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone, Debug)]
pub enum Kind {
    PassiveHide {
        attack: Fp,
    },
    DamageStacks {
        defense: Fp,
        speed: Fp,
        cap: u32,
        duration: Fp,
    },
    SkillRefund {
        sp: Fp,
    },
    EmptySkillRefund {
        sp: Fp,
    },
    ElementAttack {
        normal: Fp,
        elite: Fp,
    },
    AppendArts {
        scale: Fp,
    },
    SpeedFloor {
        mark: String,
    },
    StunHunter {
        scale: Fp,
    },
    Fist {
        chance: Fp,
        scale: Fp,
        attack: Fp,
        duration: Fp,
    },
    MapSummon {
        enabled: bool,
        extra: u32,
        respawn: Fp,
        chance: Fp,
        sp: Fp,
    },
    Redeploy {
        attack: Fp,
        duration: Fp,
        range: String,
        grids: Vec<(i32, i32)>,
    },
    Respawn {
        seconds: Fp,
    },
}
fn fields(c: &Value, class: &str) -> Option<&'static Value> {
    static B: OnceLock<BTreeMap<String, Vec<Value>>> = OnceLock::new();
    B.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("equipment_bindings.json"))
            .expect("module resources")
    })
    .get(c["$equipmentResource"].as_str()?)?
    .iter()
    .find(|v| v["class"] == class)
    .map(|v| &v["fields"])
}
pub fn talent(c: &Value) -> Option<Plan> {
    let b = blackboard(&c["blackboard"]);
    if b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let t = render(
        c["description"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| c["upgradeDescription"].as_str())
            .unwrap_or(""),
        &b,
    )
    .0;
    let phase = c["$equipmentPhaseText"].as_str().unwrap_or(&t);
    let v = |key: &str| b.get(key).copied().map(Fp::from_data);
    let mut tag = String::new();
    let kind = if t.contains("被动技能触发期间")
        && t.contains("阻挡数降至0")
        && t.contains("迷彩")
        && b.len() == 1
    {
        Kind::PassiveHide { attack: v("atk")? }
    } else if t.starts_with("每次造成伤害使自身")
        && t.contains("防御力+")
        && t.contains("攻击速度+")
        && b.len() == 4
    {
        let cap = *b.get("max_stack_cnt")?;
        if cap < 1.0 || cap.fract() != 0.0 || cap > u32::MAX as f64 || v("duration")? <= Fp::ZERO {
            return None;
        }
        Kind::DamageStacks {
            defense: v("def")?,
            speed: v("attack_speed")?,
            cap: cap as u32,
            duration: v("duration")?,
        }
    } else if t.contains("释放一次技能击倒不少于一个敌人") && b.len() == 1 {
        Kind::SkillRefund { sp: v("sp")? }
    } else if b.get("not_add_respawn_cost_cnt") == Some(&1.0)
        && t.contains("不提高部署费用")
        && t.contains("上次部署位置")
    {
        let range = c["blackboard"]
            .as_array()?
            .iter()
            .find(|v| v["key"] == "ignore_build_type_target_range")?["valueStr"]
            .as_str()?
            .to_owned();
        Kind::Redeploy {
            attack: v("atk")?,
            duration: v("atk_duration")?,
            range,
            grids: vec![],
        }
    } else if t.contains("攻击同时附带")
        && t.contains("神经损伤")
        && t.contains("灼燃损伤")
        && t.contains("凋亡损伤")
        && b.len() == 2
    {
        Kind::ElementAttack {
            normal: v("ep_damage_ratio")?,
            elite: v("ep_damage_ratio_boss")?,
        }
    } else if t.contains("攻击附带")
        && t.contains("攻击力的法术伤害")
        && b.len() == 1
        && b.contains_key("magic_atk_scale")
    {
        Kind::AppendArts {
            scale: v("magic_atk_scale")?,
        }
    } else if t.starts_with("攻击时有")
        && t.contains("目标攻击力降低")
        && t.contains("不可叠加")
        && b.len() == 4
    {
        Kind::Fist {
            chance: v("prob")?,
            scale: v("atk_scale")?,
            attack: v("atk")?,
            duration: v("duration")?,
        }
    } else if t.starts_with("优先攻击晕眩的敌人且攻击晕眩敌人时攻击力提升至") && b.len() == 1
    {
        Kind::StunHunter {
            scale: v("atk_scale")?,
        }
    } else if b.is_empty()
        && phase.contains("层数叠满时")
        && phase.contains("攻击速度不会低于战斗开始时的攻击速度")
    {
        let check = fields(c, "FilterBuffToggleChecker")?;
        if check["_excludeBuff"] != 0 {
            return None;
        }
        let tags = fields(c, "FilterGroupTagTargetValidator")?["_tags"].as_array()?;
        if tags.len() != 1 {
            return None;
        }
        tag = tags[0].as_str()?.into();
        Kind::SpeedFloor {
            mark: check["_buffKey"].as_str()?.into(),
        }
    } else if phase.contains("召唤物持有上限")
        && phase.contains("概率被回收")
        && b.contains_key("max_deck_stack_cnt")
    {
        let tags = fields(c, "MapTagToggleChecker")?["_oneOfTags"].as_array()?;
        if tags.is_empty() {
            return None;
        }
        let enabled = c["$equipmentMapData"]["tags"]
            .as_array()
            .is_some_and(|a| a.iter().any(|t| tags.contains(t)));
        let extra = *b.get("max_deck_stack_cnt")?;
        if extra < 0.0 || extra.fract() != 0.0 {
            return None;
        }
        // Level one states only capacity/recovery. Cooldown and SP are
        // additional level-two/three clauses, not missing level-one operands.
        let respawn = if phase.contains("召唤物再部署时间降低") {
            v("respawn_time")?
        } else {
            Fp::ZERO
        };
        let sp = if phase.contains("自身回复") {
            v("sp")?
        } else {
            Fp::ZERO
        };
        Kind::MapSummon {
            enabled,
            extra: extra as u32,
            respawn,
            chance: v("prob")?,
            sp,
        }
    } else {
        return None;
    };
    Some(Plan {
        kind: Host::RuntimeNext(kind),
        profession: String::new(),
        tag,
        members: Default::default(),
        skill_index: 0,
        heal_received: Fp::ONE,
        range_override: None,
    })
}

/// [STUB PassiveBuffAbility/RESPAWN_TIME] Card attributes use their own
/// field-21 consumer instead of dropping the selected hidden talent board.
pub fn from_objects(c: &Value, o: &crate::opcomp::TalentObjs) -> Option<Plan> {
    let b = blackboard(&c["blackboard"]);
    let phase = c["$equipmentPhaseText"].as_str().unwrap_or("");
    if b.len() == 1
        && b.contains_key("sp")
        && phase.contains("未击倒敌人时变为回复")
        && c["description"].as_str().is_none_or(str::is_empty)
        && o.comps
            .iter()
            .all(|c| matches!(c.class.as_str(), "Talent" | "PassiveBuffAbility"))
        && o.comps
            .iter()
            .flat_map(|c| c.buffs.values().flatten())
            .count()
            == 1
    {
        return Some(Plan {
            kind: Host::RuntimeNext(Kind::EmptySkillRefund {
                sp: Fp::from_data(b["sp"]),
            }),
            profession: String::new(),
            tag: String::new(),
            members: Default::default(),
            skill_index: 0,
            heal_received: Fp::ONE,
            range_override: None,
        });
    }
    if b.len() != 1 || !b.contains_key("respawn_time") || !o.mode_comps.is_empty() {
        return None;
    }
    if o.comps
        .iter()
        .any(|c| !matches!(c.class.as_str(), "Talent" | "PassiveBuffAbility"))
    {
        return None;
    }
    let buffs = o
        .comps
        .iter()
        .flat_map(|c| c.buffs.values().flatten())
        .collect::<Vec<_>>();
    if buffs.len() != 1 || buffs[0].template != "empty" || buffs[0].mods.len() != 1 {
        return None;
    }
    if buffs[0].mods[0] != (21, 0, 0.0, true) {
        return None;
    }
    Some(Plan {
        kind: Host::RuntimeNext(Kind::Respawn {
            seconds: Fp::from_data(b["respawn_time"]),
        }),
        profession: String::new(),
        tag: String::new(),
        members: Default::default(),
        skill_index: 0,
        heal_received: Fp::ONE,
        range_override: None,
    })
}
pub fn bind(k: &mut Kind, d: &crate::data::GameData) -> Result<(), String> {
    if let Kind::Redeploy { range, grids, .. } = k {
        *grids = d
            .range_grids(range)
            .ok_or("selected redeployment range missing")?;
    }
    Ok(())
}
pub fn has_redeploy(t: &crate::data::OperatorTemplate) -> bool {
    t.equipment_talent_hosts
        .iter()
        .any(|p| matches!(p.kind, Host::RuntimeNext(Kind::Redeploy { .. })))
}
pub fn redeploy_range(
    t: &crate::data::OperatorTemplate,
    old: crate::data::Cell,
    next: crate::data::Cell,
) -> bool {
    t.equipment_talent_hosts.iter().any(|p|matches!(&p.kind,Host::RuntimeNext(Kind::Redeploy{grids,..})if grids.contains(&(next.row-old.row,next.col-old.col))))
}

/// [STUB DeckMiscTalent] Hidden DATA_ONLY placement masks have no visible
/// talent slot. Preserve the table's mask as deployment data for both cards.
pub fn project_placement(
    raw: &Value,
    phase: &Value,
    sc: &crate::snapshot::SquadChar,
) -> Option<i64> {
    let b = blackboard(&raw["blackboard"]);
    if raw["prefabKey"] != "-1" || b.len() != 1 || b.get("buildable_type") != Some(&3.0) {
        return None;
    }
    let text = crate::equipment_token_hosts::phase_text(phase, sc);
    (text.contains("自身可以额外部署在近战位") && text.contains("陷阱可以额外部署在远程位"))
        .then_some(3)
}
pub fn placement(c: &Value) -> Option<Plan> {
    let mask = c["$equipmentBuildableMask"].as_i64()?;
    Some(Plan {
        kind: Host::DeckMisc(crate::equipment_native_deck_misc::Plan {
            buildable: mask,
            advanced: 0,
        }),
        profession: String::new(),
        tag: String::new(),
        members: Default::default(),
        skill_index: 0,
        heal_received: Fp::ONE,
        range_override: None,
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn damage_stacks_require_complete_finite_selected_operands() {
        let mut c = json!({"description":"每次造成伤害使自身防御力+{def}、攻击速度+{attack_speed}，最多叠加{max_stack_cnt}次，持续{duration}秒", "blackboard":[{"key":"def","value":50},{"key":"attack_speed","value":5},{"key":"max_stack_cnt","value":3},{"key":"duration","value":10}]});
        assert!(matches!(
            talent(&c).unwrap().kind,
            Host::RuntimeNext(Kind::DamageStacks { cap: 3, .. })
        ));
        c["blackboard"][2]["value"] = json!(2.5);
        assert!(talent(&c).is_none());
        c["blackboard"][2]["value"] = json!(3);
        c["blackboard"][3]["value"] = json!(0);
        assert!(talent(&c).is_none());
        c["blackboard"].as_array_mut().unwrap().pop();
        assert!(talent(&c).is_none());
    }
}
