//! [STUB AppearTalent/DecklikeRuntimeCostTalent] Literal T39a clauses.
//! Values come from candidate boards; terrain, recipients and windows come from text.
use crate::{
    attributes::{Attr, FormulaItem},
    fp::Fp,
    opcomp::TalentObjs,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    UiCard,
    FunnelCount,
    DeliveryCard,
    RelocateHp,
    BirthSync,
    AnchorCards,
    ExtraEnemy,
    WaterSpeed,
    WaterAttack,
    FirstCost,
    FirstAttack,
    FirstSp,
    RetreatCost,
    DeckCost,
    DeckRespawn,
    CostDefense,
    CostHeal,
    MinCost,
    DeployHeal,
    DeployMelee,
    DeployBomb,
    DeployCost,
    DeployTrue,
    DeployFlash,
    SkillRegen,
    SkillUntargetable,
    GroundAttack,
    IsolatedRegen,
    BlockStats,
    MapSlot,
    HighestHeal,
    ProcIgnore,
    ProcBoost,
    ProcDouble,
    ProcRandom,
    AttackStacks,
    DeathSp,
    ExtraRandom,
    ExtraLowest,
    ExtraLight,
    OutsideStun,
    DotBleed,
    DotFlat,
    DotElement,
    HealShield,
    HealSeed,
    SkillHeal,
    SkillCold,
    TraitSlow,
    EnergyDamage,
    RoadSpeed,
    Lightning,
    SnowEye,
    Kjerag,
    DelayedAmmo,
    DelayedAllyAmmo,
    Bubble,
    SpawnPalsy,
    WindowRes,
    MagicPen,
    DollAura,
    DollReturnSp,
    DollGuard,
    DollBurst,
    Smoke,
    PullBonus,
    PhysicalMode,
    Mana,
    DotAmp,
    DeviceAttack,
    DeviceShield,
    Dust,
}
#[derive(Clone, Debug)]
pub struct DeviceSpec {
    pub id: String,
    pub attrs: crate::attributes::AttrSet,
    pub cost: i64,
    pub board: BTreeMap<String, Fp>,
    pub cap: u32,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub definition: Option<Value>,
    pub kind: Kind,
    pub device: Option<DeviceSpec>,
    pub candidate: Value,
    pub grids: Option<Vec<(i32, i32)>>,
    pub bb: BTreeMap<String, Fp>,
    pub text: String,
    pub tags: Vec<String>,
    pub mask: i64,
    pub self_only: bool,
    pub skill_indices: Vec<usize>,
    pub enabled: bool,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.bb[k]
    }
}
pub fn compile(c: &Value, o: Option<&TalentObjs>) -> Option<Plan> {
    if let Some(plan)=o.and_then(|o|crate::equipment_native_stats_remaining::deck_cost(c,o)){return Some(plan);}
    if c["description"].is_null() {
        return definition(c, o?);
    }
    let raw = blackboard(&c["blackboard"]);
    let text = render(c["description"].as_str()?, &raw).0;
    let empty = TalentObjs::default();
    let o = o.unwrap_or(&empty);
    let kind = if raw.len()==1 && raw.contains_key("sp") && o.comps.iter().any(|c|c.class=="ActiveBuffAbility"&&c.alias.as_deref()==Some("switch_recover_sp")) {
        // [STUB ghost2_e_t_10] The separate named helper carries its own SP
        // operand; its full talent prose does not make it a second Doll aura.
        Kind::DollReturnSp
    } else if text.contains("携带") && text.contains("可靠电池") {
        Kind::DeviceAttack
    } else if text.contains("携带") && text.contains("支援装置") && text.contains("屏障") {
        Kind::DeviceShield
    } else if text.contains("持续围绕") && text.contains("微尘") {
        Kind::Dust
    } else if c["description"]
        .as_str()
        .is_some_and(|t| t.starts_with("<替身>"))
    {
        if text.contains("移动速度") {
            // The module may reuse the full prose for a separate named
            // ActiveBuffAbility carrying only SP. Keep that helper in the
            // ordinary component compiler, not this aura's operand reader.
            if !raw.contains_key("move_speed") || !raw.contains_key("atk_scale") {return None;}
            Kind::DollAura
        } else if text.contains("受到的物理与法术伤害") || text.contains("攻击造成法术伤害")
        {
            Kind::DollGuard
        } else if text.contains("出现时") {
            Kind::DollBurst
        } else {
            return None;
        }
    } else if text.contains("产生烟雾") {
        Kind::Smoke
    } else if text.contains("在拖拽【感染生物】时") {
        Kind::PullBonus
    } else if text.contains("攻击变为物理伤害") && (text.contains("攻击范围缩小")||text.contains("攻击范围小幅缩小")) {
        Kind::PhysicalMode
    } else if text.contains("不在场时每秒回复") && text.contains("魔力") {
        Kind::Mana
    } else if text.contains("炼金单元影响范围内") && text.contains("持续伤害") {
        Kind::DotAmp
    } else if text.contains("连续6格或以上直线道路") {
        Kind::RoadSpeed
    } else if text.contains("地块每秒") && text.contains("概率落雷") {
        Kind::Lightning
    } else if text.contains("位于“风雪之眼”左侧") {
        Kind::SnowEye
    } else if text.contains("【谢拉格】干员免疫") {
        Kind::Kjerag
    } else if (text.contains("在场停留") && text.contains("自身弹药类技能弹药上限"))
    {
        Kind::DelayedAllyAmmo
    } else if text.contains("在场20秒后") && text.contains("弹药上限") {
        Kind::DelayedAmmo
    } else if text.contains("庇护") && text.contains("浮泡") {
        Kind::Bubble
    } else if text.contains("最近的一个侵入点") {
        Kind::SpawnPalsy
    } else if text.contains("优先攻击未获得此效果") {
        Kind::WindowRes
    } else if text.contains("友方干员攻击时无视") && text.contains("法术抗性") {
        Kind::MagicPen
    } else if text.contains("攻击时有") && text.contains("无视目标的防御") {
        Kind::ProcIgnore
    } else if (text.contains("当次攻击的攻击力+") || text.contains("攻击力提升至"))
        && o.comps.iter().any(|c| {
            matches!(
                c.class.as_str(),
                "ProbAdditionNextAtkTalent" | "ProbReplaceNextAtkTalent"
            )
        })
    {
        Kind::ProcBoost
    } else if text.contains("几率连续攻击两次") || text.contains("几率额外攻击一次")
    {
        Kind::ProcDouble
    } else if text.contains("触发下列效果之一") {
        Kind::ProcRandom
    } else if text.contains("攻击相同目标时") {
        Kind::AttackStacks
    } else if text.contains("有敌人倒下时") && raw.contains_key("bldsk_t_1[self].sp") && raw.contains_key("bldsk_t_1[rand].sp") {
        Kind::DeathSp
    } else if text.contains("一个随机目标") && text.contains("额外") {
        Kind::ExtraRandom
    } else if (text.contains("生命值最少的敌人额外")||text.contains("攻击目标中生命值最少的")&&raw.contains_key("attack@max_target")) {
        Kind::ExtraLowest
    } else if text.contains("攻击额外造成相当于攻击力") && text.contains("重量较轻")
    {
        Kind::ExtraLight
    } else if text.contains("攻击原本攻击范围以外") {
        Kind::OutsideStun
    } else if text.contains("流血") && text.contains("未被阻挡") {
        Kind::DotBleed
    } else if text.contains("对【海怪】敌人伤害加倍") {
        Kind::DotFlat
    } else if text.contains("对每个敌人首次攻击时") {
        Kind::DotElement
    } else if text.contains("治疗会为目标干员附加") {
        Kind::HealShield
    } else if text.contains("进行播种") {
        Kind::HealSeed
    } else if text.contains("开启技能时立即恢复") && text.contains("蓄力") {
        Kind::SkillHeal
    } else if text.contains("派出裂云兽") {
        Kind::SkillCold
    } else if text.contains("延长特性") && raw.contains_key("sluggish") {
        Kind::TraitSlow
    } else if text.contains("储存的攻击能量造成的伤害提升至") {
        Kind::EnergyDamage
    } else if text.contains("场地中存在水地形") {
        if text.contains("攻击速度") {
            Kind::WaterSpeed
        } else {
            Kind::WaterAttack
        }
    } else if text.contains("撤退后使下一名干员") {
        Kind::RetreatCost
    } else if text.contains("首次部署时，攻击力") {
        Kind::FirstAttack
    } else if text.contains("首次部署时部署费用") {
        Kind::FirstSp
    } else if text.contains("首名【莱茵生命】") {
        Kind::FirstCost
    } else if text.contains("编入队伍时所有【先锋】") && text.contains("部署费用") && raw.contains_key("runtime_cost") {
        Kind::DeckCost
    } else if text.contains("所有我方单位的再部署时间") {
        Kind::DeckRespawn
    } else if (text.contains("自身再部署时间") || text.starts_with("部署费用") && text.contains("再部署时间") && text.contains("部署后")) && raw.contains_key("cost") {
        Kind::DeckCost
    } else if text.contains("初始部署费用不超过") && text.contains("防御力") {
        Kind::CostDefense
    } else if text.contains("初始费用不超过") && text.contains("治疗效果") {
        Kind::CostHeal
    } else if text.contains("部署费用下限") {
        Kind::MinCost
    } else if text.contains("部署后") && text.contains("恢复") && text.contains("友方单位")
    {
        Kind::DeployHeal
    } else if text.contains("所有友方【近战位】单位的攻击力和防御力") {
        Kind::DeployMelee
    } else if text.contains("之后自身强制退出战场") {
        Kind::DeployBomb
    } else if text.contains("部署时，若周围4格") {
        Kind::DeployCost
    } else if text.contains("部署时对周围四格敌人") || text.contains("部署时及首次被击倒时对周围四格敌人") {
        Kind::DeployTrue
    } else if text.contains("投掷闪光弹") {
        Kind::DeployFlash
    } else if text.contains("技能开启时，每秒恢复最大生命值") {
        Kind::SkillRegen
    } else if text.contains("技能开启时不容易成为敌人的目标") {
        Kind::SkillUntargetable
    } else if text.contains("周身四格为地面") {
        Kind::GroundAttack
    } else if raw.contains_key("kirara_t_2.hp_recovery_per_sec_by_max_hp_ratio") {
        Kind::IsolatedRegen
    } else if text.contains("未阻挡敌人时攻击速度") {
        Kind::BlockStats
    } else if text.contains("部署不消耗部署位") {
        Kind::MapSlot
    } else if text.contains("生命上限最高的友方角色") {
        Kind::HighestHeal
    } else {
        return None;
    };
    let sel = o.comps.iter().find_map(|c| {
        c.opts
            .get("_selector")
            .or_else(|| c.opts.get("_options").and_then(|v| v.get("selector")))
    });
    let mut tags = Vec::new();
    if let Some(s) = sel {
        if let Some(t) = s["filterTag"].as_str().filter(|t| !t.is_empty()) {
            tags.push(t.into());
        }
        for t in s["mapTags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            tags.push(t.into());
        }
    }
    let skill_indices = o
        .comps
        .iter()
        .flat_map(|c| {
            c.opts
                .get("_checkValidBySkillIndex")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .filter_map(Value::as_u64)
        .map(|x| x as usize)
        .collect();
    let self_only=sel.is_some_and(|s| s["onlySelectMe"] == 1) || (text.starts_with("部署费用") && raw.contains_key("respawn_time") && raw.contains_key("stun"));
    Some(Plan {
        definition: None,
        kind,
        device: None,
        candidate: c.clone(),
        grids: None,
        bb: raw
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect(),
        text,
        tags,
        mask: sel.and_then(|s| s["categoryMask"].as_i64()).unwrap_or(0),
        self_only,
        skill_indices,
        enabled: true,
    })
}
pub fn bind(
    p: &mut Plan,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    d: &crate::data::GameData,
) -> Result<(), String> {
    if p.kind == Kind::Dust {
        let tr = crate::optalent::active_candidate(
            &c["trait"],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        )
        .ok_or("bard trait candidate missing")?;
        for (k, v) in blackboard(&tr["blackboard"]) {
            p.bb.insert(format!("trait@{k}"), Fp::from_data(v));
        }
        if !p.bb.contains_key("trait@attack@atk_to_hp_recovery_ratio") {
            return Err("bard healing ratio missing".into());
        }
    }
    if matches!(p.kind, Kind::DeviceAttack | Kind::DeviceShield) {
        let id = p.candidate["tokenKey"]
            .as_str()
            .ok_or("device token link missing")?;
        let token_data=d.equipment_token_in_map(id,sc,c["$equipmentGameTag"].as_str(),c.get("$equipmentMapData").filter(|m|!m.is_null()))?;
        let tc=&token_data;
        if tc.is_null() {
            return Err(format!("device token {id} missing"));
        }
        let mut entry = sc.clone();
        entry.char_id = id.into();
        entry.evolve_phase = sc.evolve_phase.min(
            tc["phases"]
                .as_array()
                .ok_or("device phases missing")?
                .len()
                - 1,
        );
        entry.skill_index = 0;
        entry.current_equip=None;
        let t = d.operator(&entry)?;
        let attrs=&tc["phases"][entry.evolve_phase]["attributesKeyFrames"][0]["data"];
        let token_cost=attrs["cost"].as_f64().ok_or("device cost missing")?as i64;
        p.bb.insert("device_stock_cap".into(),Fp::from_int(attrs["maxDeckStackCnt"].as_i64().ok_or("device stock cap missing")?));
        let cand = crate::optalent::active_candidate(
            &tc["talents"][0],
            entry.evolve_phase as i64,
            entry.level,
            entry.potential_rank,
        )
        .ok_or("device talent candidate missing")?;
        let board = blackboard(&cand["blackboard"])
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect::<BTreeMap<_, _>>();
        let required: &[&str] = if p.kind == Kind::DeviceAttack {
            &["atk", "duration"]
        } else {
            &["max_shield_ratio", "shield_ratio_each_trigger", "interval"]
        };
        if required.iter().any(|k| !board.contains_key(*k)) {
            return Err("device board operands missing".into());
        }
        let mut raw = [Fp::ZERO; crate::attributes::N_ATTR];
        for (a, v) in [
            (Attr::MaxHp, t.max_hp),
            (Attr::Atk, t.atk),
            (Attr::Def, t.def),
            (Attr::MagicResistance, t.res),
            (Attr::AttackSpeed, t.attack_speed),
            (Attr::BaseAttackTime, t.base_attack_time),
            (Attr::Cost, Fp::from_int(token_cost)),
        ] {
            raw[a.idx()] = v;
        }
        p.device = Some(DeviceSpec {
            id: id.into(),
            attrs: crate::attributes::AttrSet::new(raw),
            cost: token_cost,
            board,
            cap: attrs["maxDeployCount"].as_u64().ok_or("device deploy cap missing")?as u32,
        });
    }
    if p.kind == Kind::Mana {
        let initial = c["talents"]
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
            .map(|t| {
                blackboard(&t["blackboard"])
                    .get("mana_init")
                    .copied()
                    .unwrap_or(0.)
            })
            .sum::<f64>();
        p.bb.insert("mana_initial_bonus".into(), Fp::from_data(initial));
    }
    p.grids = p.candidate["rangeId"]
        .as_str()
        .and_then(|id| d.range_grids(id));
    if let Some(sid) = c["skills"][sc.skill_index]["skillId"].as_str() {
        for (k, v) in blackboard(
            &d.skill_table[sid]["levels"][sc.main_skill_lvl.saturating_sub(1) as usize]
                ["blackboard"],
        ) {
            p.bb.insert(format!("skill@{k}"), Fp::from_data(v));
        }
    }
    if matches!(
        p.kind,
        Kind::TraitSlow
            | Kind::EnergyDamage
            | Kind::DollAura
            | Kind::DollGuard
            | Kind::DollBurst
            | Kind::Dust
    ) {
        if let Some(tr) = crate::optalent::active_candidate(
            &c["trait"],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        ) {
            for (k, v) in blackboard(&tr["blackboard"]) {
                p.bb.insert(format!("trait@{k}"), Fp::from_data(v));
            }
        }
    }
    p.enabled = p.skill_indices.is_empty() || p.skill_indices.contains(&sc.skill_index);
    Ok(())
}
pub fn category(p: &str) -> i64 {
    match p {
        "PIONEER" => 512,
        "WARRIOR" => 1,
        "SNIPER" => 2,
        "TANK" => 4,
        "CASTER" => 8,
        "MEDIC" => 16,
        "SUPPORT" => 32,
        "SPECIAL" => 64,
        _ => 0,
    }
}
pub fn tagged(c: &Value, tags: &[String]) -> bool {
    tags.is_empty()
        || ["nationId", "groupId", "teamId"]
            .iter()
            .any(|k| c[*k].as_str().is_some_and(|t| tags.iter().any(|x| x == t)))
}
/// [STUB DeckTalentToAddCardCost/DeckBuffTalent] Carry effects apply once to cards.
pub fn apply_deck(ops: &mut [crate::data::OperatorTemplate], chars: &Value) {
    let source = ops.to_vec();
    for (si, s) in source.iter().enumerate() {
        for p in s.small_a_talents.iter().filter(|p| p.enabled) {
            for (i, t) in ops.iter_mut().enumerate() {
                let selected = (!p.self_only || i == si)
                    && (p.mask == 0 || category(&t.profession) & p.mask != 0)
                    && tagged(&chars[&t.char_id], &p.tags);
                if p.kind==Kind::DeckCost && t.profession=="PIONEER" {if let Some(base)=p.bb.get("native_deck_base_cost"){t.card_cost_delta+=base.floor_int();}}
                let selected=selected&&(!p.bb.contains_key("native_deck_pioneer_only")||chars[&t.char_id]["subProfessionId"]=="pioneer");
                match p.kind {
                    Kind::DeckCost if selected => {
                        t.card_cost_delta += p.v("cost").floor_int();
                        if i == si {
                            if let Some(v) = p.bb.get("respawn_time") {
                                t.respawn_time += v.floor_int();
                                if let Some(r) = t.respawn_time_data.as_mut() {
                                    *r += v.floor_int();
                                }
                            }
                        }
                    }
                    Kind::FirstCost if selected => t.card_cost_delta += p.v("cost").floor_int(),
                    Kind::CostDefense if i == si => t.card_cost_delta += p.v("cost").floor_int(),
                    Kind::DeckRespawn => {
                        let ratio = Fp::ONE + p.v("respawn_time");
                        t.respawn_time = Fp::from_int(t.respawn_time).mul(ratio).floor_int();
                        if let Some(r) = t.respawn_time_data.as_mut() {
                            *r = Fp::from_int(*r).mul(ratio).floor_int();
                        }
                    }
                    Kind::MinCost if tagged(&chars[&t.char_id], &["rhodes".into()]) => {
                        t.atk += source[i].atk.mul(p.v("atk"))
                    }
                    _ => {}
                }
            }
        }
    }
}
pub fn mods(p: &Plan) -> Vec<(Attr, FormulaItem, Fp)> {
    let mut m = vec![];
    for (k, a, f) in [
        ("atk", Attr::Atk, FormulaItem::Multiplier),
        ("def", Attr::Def, FormulaItem::Multiplier),
        ("attack_speed", Attr::AttackSpeed, FormulaItem::Addition),
    ] {
        if let Some(&v) = p.bb.get(k) {
            m.push((a, f, v));
        }
    }
    m
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn unknown_description_keeps_its_refusal() {
        let c = serde_json::json!({"description":"尚未实现的效果","blackboard":[]});
        assert!(compile(&c, Some(&TalentObjs::default())).is_none());
    }
}

// [STUB CardIconWithNumPluginTalent/CommonUICardPluginTalent] Definition-only
// talents preserve their authored selectors and expose live card hints. Linked
// action definitions require the selected ordinary skill host below.
fn definition(c: &Value, o: &TalentObjs) -> Option<Plan> {
    if !c["description"].is_null() {
        return None;
    }
    let has = |name: &str| o.comps.iter().any(|x| x.class == name);
    let template = |name: &str| {
        o.comps
            .iter()
            .flat_map(|x| x.buffs.values().flatten())
            .any(|b| b.template == name)
    };
    let (kind, opts) = if let Some(ui) = o.comps.iter().find(|x| {
        matches!(
            x.class.as_str(),
            "CardIconWithNumPluginTalent" | "CommonUICardPluginTalent"
        )
    }) {
        if o.comps.iter().any(|x| {
            !matches!(
                x.class.as_str(),
                "CardIconWithNumPluginTalent" | "CommonUICardPluginTalent" | "EmptyAbility"
            ) || !x.nodes.is_empty()
                || !x.buffs.is_empty()
        }) {
            return None;
        }
        let opts = serde_json::to_value(&ui.opts).ok()?;
        let name = opts["_pluginName"].as_str()?;
        if !matches!(
            name,
            "plugin_common_icon_num_effect"
                | "plugin_svash2_skill_2_hint"
                | "plugin_svash2_skill_3_hint"
                | "plugin_svash2_token_hint"
        ) {
            return None;
        }
        (Kind::UiCard, opts)
    } else if has("MultiFunnelExtraActiveCntAbility") && template("empty") {
        (Kind::FunnelCount, Value::Null)
    } else if has("Angel2CharacterMenuRelativeAbility") {
        (Kind::DeliveryCard, Value::Null)
    } else if template("chen3_s2_t[hp_ratio_sync]") {
        (Kind::RelocateHp, Value::Null)
    } else if template("demetr_s3_t[born_sync]") {
        (Kind::BirthSync, Value::Null)
    } else if has("ProjectileToTileWithExtraActionsAbility")
        && o.comps
            .iter()
            .any(|x| x.nodes.iter().any(|n| n == "Kalts2S3CheckAbleToLand"))
    {
        (Kind::AnchorCards, Value::Null)
    } else if has("DeckTakeExtraEnemyTalent") {
        (Kind::ExtraEnemy, Value::Null)
    } else {
        return None;
    };
    let mut skill_indices = o
        .comps
        .iter()
        .flat_map(|x| {
            x.opts
                .get("_checkValidBySkillIndex")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .filter_map(Value::as_u64)
        .map(|n| n as usize)
        .collect::<Vec<_>>();
    // The action graph explicitly checks the S3 affecting state.
    if kind == Kind::AnchorCards {
        skill_indices = vec![2];
    }
    Some(Plan {
        kind,
        definition: Some(opts),
        device: None,
        candidate: c.clone(),
        grids: None,
        bb: blackboard(&c["blackboard"])
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect(),
        text: format!("[definition {kind:?}]"),
        tags: vec![],
        mask: 0,
        self_only: false,
        skill_indices,
        enabled: true,
    })
}
/// [STUB MultiFunnelExtraActiveCntAbility/Angel2CharacterMenuRelativeAbility/
/// AppearTalent/DeckTakeExtraEnemyTalent] Reuse the real skill execution host,
/// including HP, SP, duration and relocation state; never emulate a second actor.
pub fn bind_definition(p: &Plan, skill: Option<&crate::skill::SkillDef>) -> Result<(), String> {
    if p.definition.is_none() || !p.enabled {
        return Ok(());
    }
    let s = skill.ok_or("definition requires a selected skill")?;
    let host = s.prefab.as_ref().ok_or("definition skill host missing")?;
    let moves = host
        .other_ak
        .as_ref()
        .and_then(|x| x.moves.as_ref())
        .map(|x| x.kind);
    let active = host.active_buff_text.as_ref();
    let good = match p.kind {
        Kind::FunnelCount => {
            host.area_funnel
                .as_ref()
                .is_some_and(|x| x.kind == crate::area_funnel::Kind::Whitw2)
                || active.and_then(|x| x.wz.as_ref()).is_some_and(|x| {
                    matches!(
                        x.kind,
                        crate::prefab_active_wz::Kind::RandomDrones
                            | crate::prefab_active_wz::Kind::ChaseDrones
                    )
                })
        }
        Kind::DeliveryCard => host
            .ammo
            .as_ref()
            .and_then(|x| x.token.as_ref())
            .is_some_and(|x| x.kind == crate::ammo_token::TokenKind::Delivery),
        Kind::RelocateHp => moves == Some(crate::prefab_other_ak_moves::Kind::Slash),
        Kind::BirthSync => moves == Some(crate::prefab_other_ak_moves::Kind::Duel),
        Kind::AnchorCards => moves == Some(crate::prefab_other_ak_moves::Kind::Anchor),
        Kind::ExtraEnemy => active.and_then(|x| x.field.as_ref()).is_some_and(|x| {
            x.kind == crate::prefab_active_field::Kind::Candle
                && p.candidate["blackboard"].as_array().is_some_and(|bb| {
                    bb.iter().any(|v| {
                        v["key"] == "take_extra_enemy_key"
                            && v["valueStr"].as_str() == Some(x.extra_enemy.as_str())
                    })
                })
        }),
        Kind::UiCard => {
            let opts = p.definition.as_ref().unwrap();
            if opts["_useTokenCardAsSourceCard"] == 1
                || opts["_pluginName"]
                    .as_str()
                    .is_some_and(|n| n.starts_with("plugin_svash2_"))
            {
                host.summons.as_ref().is_some_and(|x| {
                    matches!(
                        x.kind,
                        crate::crowd_summons::Kind::SvashS2 | crate::crowd_summons::Kind::SvashS3
                    )
                }) || host.talent_probability_cost.as_ref().is_some_and(|x| {
                    x.kind == crate::talent_probability_cost::Kind::DeckDiscountShield
                })
            } else {
                active.and_then(|x| x.lp_support.as_ref()).is_some_and(|x| {
                    matches!(
                        x.kind,
                        crate::prefab_active_lp_support::Kind::DeckRightmost
                            | crate::prefab_active_lp_support::Kind::DeckVigor
                    )
                })
            }
        }
        _ => false,
    };
    if good {
        Ok(())
    } else {
        Err(format!("{:#?} requires its ordinary skill host", p.kind))
    }
}
