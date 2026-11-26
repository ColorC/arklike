//! [STUB RechargeToken] Selected talent and token table data for ordinary cards.
use crate::{
    crowd_summons::{Kind, Plan as Summon},
    data::GameData,
    fp::Fp,
    opcomp::TalentObjs,
    skill::{blackboard, render},
    snapshot::SquadChar,
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Plain,
    Sea,
    Decoy,
    Copy,
    Shadow,
    Otter,
    Cannon,
    Scout,
    Wolf,
    Tactical,
    Device,
    Trap,
    Structure,
}
#[derive(Clone, Debug)]
pub struct Spec {
    pub candidate: Value,
    pub refresh: bool,
    pub bound: Option<Data>,
}
/// [STUB SkillInfluencedTalent] Passive token skill bodies share the host's
/// selected skill, with operands from their own authored token level.
#[derive(Clone,Debug)]pub enum SameSkill{
    Passive{atk:Fp,prob:f64,scale:Fp}, Burst,
    Synced{scale:Fp,interval:Fp,range:Vec<(i32,i32)>},
}
#[derive(Clone, Debug)]
pub struct Data {
    pub same_skill:Option<SameSkill>,
    pub id: String,
    pub refresh: bool,
    pub role: Role,
    pub initial: u32,
    pub max: u32,
    pub cap: u32,
    pub life: Option<Fp>,
    pub respawn: Fp,
    pub auto: Option<Fp>,
    pub no_attack: bool,
    pub untargetable: bool,
    pub text: String,
    pub board: BTreeMap<String, Fp>,
    pub host: BTreeMap<String, Fp>,
    pub taunt: Fp,
    pub shield_layers: u32,
    pub summon: Arc<Summon>,
    pub mirror: Option<crate::skill::SkillDef>,
}
pub fn compile(c: &Value, o: &TalentObjs) -> Option<Spec> {
    // A compound Aura/selector talent is outside this literal passive contract.
    if o.comps
        .iter()
        .any(|c| !matches!(c.class.as_str(), "Talent" | "PassiveBuffAbility"))
    {
        return None;
    }
    let buffs: Vec<_> = o
        .comps
        .iter()
        .filter(|c| c.class == "PassiveBuffAbility")
        .flat_map(|c| c.buffs.values().flatten())
        .collect();
    if buffs.iter().any(|b| {
        crate::prefab::template_info(&b.template)
            .is_some_and(|i| i.kinds.iter().any(|k| k == "CharacterHasValidToken"))
    }) {
        return None;
    }
    let recharge = buffs.iter().find(|b| {
        crate::prefab::template_info(&b.template).is_some_and(|i| i.kinds == ["RechargeToken"])
    })?;
    Some(Spec {
        candidate: c.clone(),
        refresh: recharge.template.contains("refresh"),
        bound: None,
    })
}
fn number(text: &str, markers: &[&str]) -> Option<u32> {
    markers.iter().find_map(|m| {
        let s = text.split_once(m)?.1;
        let digits: String = s
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    })
}
/// [STUB RechargeToken] Explicit prose carry count, separate from card capacity.
pub(crate) fn carry_count(text: &str) -> Option<u32> { number(text, &["携带"]) }

fn selected<'a>(c: &'a Value, sc: &SquadChar) -> Vec<&'a Value> {
    c["talents"]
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
        .collect()
}
pub fn bind(spec: &mut Spec, d: &GameData, c: &Value, sc: &SquadChar) -> Result<(), String> {
    let raw = &spec.candidate;
    let host = blackboard(&raw["blackboard"]);
    let text = render(raw["description"].as_str().unwrap_or(""), &host).0;
    let id = c["skills"][sc.skill_index]["overrideTokenKey"]
        .as_str()
        .or_else(|| raw["tokenKey"].as_str())
        .ok_or("RechargeToken tokenKey link missing")?
        .to_string();
    let token_data=d.equipment_token_in_map(&id,sc,c["$equipmentGameTag"].as_str().or_else(||raw["$equipmentGameTag"].as_str()),c.get("$equipmentMapData").filter(|m|!m.is_null()))?;
    let token = &token_data;
    let phase = sc.evolve_phase.min(
        token["phases"]
            .as_array()
            .ok_or("token phases missing")?
            .len()
            - 1,
    );
    let frames = token["phases"][phase]["attributesKeyFrames"]
        .as_array()
        .ok_or("token attributes missing")?;
    let attrs = &frames.last().ok_or("token attributes empty")?["data"];
    let mut board = BTreeMap::new();
    let mut token_text = String::new();
    for t in selected(token, sc) {
        token_text.push_str(t["description"].as_str().unwrap_or(""));
        board.extend(blackboard(&t["blackboard"]));
    }
    // [STUB RechargeToken] Explicit initial stock in prose is separate
    // from a module's increased card capacity (e.g. carry 3, hold 4).
    let initial = carry_count(&text).map(|n|n as f64).or_else(||host.get("cnt").copied())
        .or_else(||text.contains("部署后首次攻击敌人时").then_some(0.0))
        .or_else(|| {
            // Singular named summons and the hidden tactical-point talent name one card.
            (text.contains("一个")
                || text.contains("部署沙地兽")
                || raw["isHideTalent"] == true
                    && c["description"]
                        .as_str()
                        .is_some_and(|s| s.contains("选择一次")))
            .then_some(1.0)
        })
        .ok_or("RechargeToken initial count absent from text and board")? as u32;
    let max = number(&text, &["最多拥有", "最多可库存"])
        .unwrap_or(
            attrs["maxDeckStackCnt"]
                .as_u64()
                .ok_or("token deck cap missing")? as u32,
        )
        .max(initial);
    let mut cap = number(&text, &["最多同时部署", "最多可部署", "最多部署"])
        .or_else(|| {
            board
                .get("max_deploy_count")
                .filter(|v| **v > 0.0)
                .map(|v| *v as u32)
        })
        .unwrap_or(
            attrs["maxDeployCount"]
                .as_u64()
                .ok_or("token field cap missing")? as u32,
        );
    if text.contains("手动部署棋子") {
        cap = *host
            .get("attack@max_spawn_cnt")
            .ok_or("chess field cap missing")? as u32;
    }
    let desc = token["description"].as_str().unwrap_or("");
    let role = if text.contains("海嗣") {
        Role::Sea
    } else if text.contains("幻影无法攻击") {
        Role::Decoy
    } else if text.contains("流形") {
        Role::Copy
    } else if text.contains("虚影") {
        Role::Shadow
    } else if text.contains("机械水獭") {
        Role::Otter
    } else if text.contains("蓄水炮") {
        Role::Cannon
    } else if text.contains("沙地兽") {
        Role::Scout
    } else if text.contains("狼影") {
        Role::Wolf
    } else if text.contains("战术点") || raw["isHideTalent"] == true {
        Role::Tactical
    } else if text.contains("支援装置") || text.contains("造型仪") {
        Role::Device
    } else if text.contains("地雷")
        || text.contains("陷阱")
        || text.contains("踏垫")
        || text.contains("棋子")
        || text.contains("共振装置")
        || text.contains("矿石")
    {
        Role::Trap
    } else if text.contains("结构性原理") {
        Role::Structure
    } else {
        Role::Plain
    };
    if role==Role::Wolf{
        // [STUB WolfToken] The selected full description owns initial stock,
        // including module upgrades; it is distinct from the one token card.
        let count=crate::equipment_wave47::initial_wolves(&text).ok_or("wolf initial count absent from selected description")?;
        if !(1..=3).contains(&count){return Err("wolf initial count outside text cap".into());}
        board.insert("$initial_wolves".into(),count as f64);
    }
    let life = number(&text, &["持续"])
        .map(|v| Fp::from_int(v as i64))
        .or_else(|| {
            ["skill@duration", "duration"].iter().find_map(|k| {
                board
                    .get(*k)
                    .filter(|v| **v > 0.0)
                    .map(|v| Fp::from_data(*v))
            })
        });
    let auto = if text.contains("自动刷新")
        || token_text.contains("自动刷新")
        || token_text.contains("重新在战术点")
        || role == Role::Wolf
    {
        Some(Fp::from_data(
            *board
                .get("interval")
                .ok_or("token refresh interval absent")?,
        ))
    } else {
        None
    };
    let respawn = Fp::from_data(
        attrs["respawnTime"]
            .as_f64()
            .ok_or("token respawn missing")?
            + board.get("respawn_time").copied().unwrap_or(0.0),
    );
    let kind = if auto.is_some() {
        Kind::TacticalPoint
    } else if matches!(role, Role::Sea | Role::Decoy | Role::Scout | Role::Device) {
        Kind::Equipment
    } else {
        Kind::Literal
    };
    // [STUB SkillInfluencedTalent] Every same-skill token uses its own linked skill definition.
    let mirror = if role == Role::Shadow {
        let skill = token["skills"][sc.skill_index]["skillId"]
            .as_str()
            .ok_or("shadow skill link absent")?;
        let levels = d.skill_table[skill]["levels"]
            .as_array()
            .ok_or("shadow skill levels missing")?;
        let def = crate::skill::compile_for(
            &d.skill_table,
            skill,
            sc.main_skill_lvl.min(levels.len()),
            Some(&id),
        )
        .ok_or("shadow token skill compile missing")?;
        if !def.family.supported() {
            return Err(format!(
                "shadow token skill not executable: {:?}",
                def.refusal
            ));
        }
        Some(def)
    } else {
        None
    };
    let same_skill=if role!=Role::Shadow&&text.contains("拥有和自己一样的技能"){
        let key=token["skills"][sc.skill_index]["skillId"].as_str().ok_or("same-skill token link missing")?;
        let levels=d.skill_table[key]["levels"].as_array().ok_or("same-skill token levels missing")?;
        let lv=levels.get(sc.main_skill_lvl.saturating_sub(1).min(levels.len().saturating_sub(1))).ok_or("same-skill token level missing")?;
        let b=blackboard(&lv["blackboard"]);let f=|k:&str|b.get(k).copied().map(Fp::from_data);
        if b.len()==3&&b.contains_key("atk")&&b.contains_key("prob")&&b.contains_key("atk_scale"){Some(SameSkill::Passive{atk:f("atk").unwrap(),prob:b["prob"],scale:f("atk_scale").unwrap()})}
        else if b.len()==2&&b.contains_key("atk_scale")&&b.contains_key("respawn_time"){Some(SameSkill::Burst)}
        else if b.len()==2&&b.contains_key("attack@atk_scale")&&b.contains_key("base_attack_time"){Some(SameSkill::Synced{scale:f("attack@atk_scale").unwrap(),interval:f("base_attack_time").unwrap(),range:d.range_grids(lv["rangeId"].as_str().ok_or("same-skill token range missing")?).ok_or("same-skill token range absent")?})}
        else{return Err("same-skill passive token body unsupported".into());}
    }else{None};
    spec.bound = Some(Data {
        same_skill,
        id,
        refresh: spec.refresh,
        role,
        initial,
        max,
        cap,
        life,
        respawn,
        auto,
        no_attack: matches!(role, Role::Sea | Role::Decoy | Role::Scout | Role::Device)
            || desc.contains("不攻击") || text.contains("中继器"),
        untargetable: desc.contains("不会受到攻击"),
        text: text.clone(),
        board: board
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect(),
        host: host
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect(),
        shield_layers: if text.contains("造型仪") {
            number(&text, &["并获得"]).ok_or("styler shield layer count missing")?
        } else {
            0
        },
        taunt: Fp::from_data(attrs["tauntLevel"].as_f64().ok_or("token taunt missing")?),
        summon: Arc::new(Summon {
            kind,
            ..Default::default()
        }),
        mirror,
    });
    Ok(())
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn compound_aura_is_not_claimed_by_recharge() {
        let mut objects = crate::opcomp::data().ops["char_110_deepcl"]["1"].clone();
        assert!(compile(&serde_json::json!({"blackboard":[]}), &objects).is_some());
        objects.comps.push(crate::prefab::Comp {
            class: "AuraAbility".into(),
            ..Default::default()
        });
        assert!(compile(&serde_json::json!({"blackboard":[]}), &objects).is_none());
    }
}
