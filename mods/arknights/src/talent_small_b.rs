//! [STUB PassiveBuffAbility] T39b literal clauses from description + blackboard.
use crate::{
    fp::Fp,
    opcomp::TalentObjs,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    BlockStats,
    FirstFear,
    HealReceived,
    BehindHeal,
    HpDrain,
    MagicHitSp,
    HurtAttack,
    GroundAttack,
    DecayEvade,
    HealResistance,
    SleepPen,
    Critical,
    CrowdAttack,
    PeakAttack,
    BlockAll,
    BlockRanged,
    DamageCount,
    HeightSpeed,
    MagicMark,
    KillPen,
    AbnormalHeal,
    Overcharge,
    TimedProtect,
    Isolated,
    SingleEnemy,
    CrowdSpeed,
    HealSp,
    Minimum,
    MagicPen,
    AirPen,
    HeavyPen,
    PenRamp,
    FrontCritical,
    EvadeCharge,
    TargetAmp,
    HpDamage,
    ExtraRoot,
    RangedAttack,
    RemoteProtect,
    ShieldLayers,
    BeforeKill,
    CostRevive,
    ColdRevive,
    Immortal,
    Dying,
    SkillKillSp,
    DelayedResist,
    SpendAttack,
    FirstMark,
    SplashCount,
    ElementHitHeal,
    EliteShield,
    MineCritical,
    HealSpeed,
    IdleBarrier,
    DeckRally,
    KillSpecies,
    WholeBarrier,
    SleepAttack,
    WolfPen,
    AttackHeal,
    Overheal,
    GuardCost,
    DeployStun,
    MonstrToken,
    Reconstructor,
    FirstSummon,
    FirstKillReset,
    Coins,
    CounterStun,
    FunnelGrowth,
    GraphicHeight,
    CardIcon,
    FlyingStats,
    FlyingDefinition,
    HpSync,
    FeverDefinition,
    Substitute,
    FullTraitExtra,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub bb: BTreeMap<String, Fp>,
    pub members: Vec<String>,
    pub definition: Value,
    pub candidate: Value,
    pub token: Option<crate::talent_passive_tokens::Spec>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.bb[k]
    }
}
pub fn compile(c: &Value, o: &TalentObjs) -> Option<Plan> {
    if !o.comps.iter().any(|x| x.class == "PassiveBuffAbility") {
        return None;
    }
    let mut bb = blackboard(&c["blackboard"]);
    let definition = serde_json::to_value(o).ok()?;
    if c["description"].as_str().is_none() {
        let templates: Vec<_> = o
            .comps
            .iter()
            .flat_map(|c| c.buffs.values().flatten())
            .map(|b| b.template.as_str())
            .collect();
        let kind = if o
            .comps
            .iter()
            .any(|c| c.class == "Svash2Skchr3CardIconPluginTalent")
        {
            Kind::CardIcon
        } else if templates.contains(&"leizi2_t_0") {
            Kind::GraphicHeight
        } else if templates.contains(&"skybx_t_0") {
            Kind::FlyingDefinition
        } else if templates.contains(&"kalts2_s3_restore_sync_hp") {
            Kind::HpSync
        } else if templates.contains(&"fever_ensure") {
            Kind::FeverDefinition
        } else {
            return None;
        };
        for b in o.comps.iter().flat_map(|c| c.buffs.values().flatten()) {
            for (k, v, _) in &b.bb {
                bb.insert(k.clone(), *v);
            }
        }
        return Some(Plan {
            kind,
            bb: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            members: vec![],
            definition,
            candidate: c.clone(),
            token: None,
        });
    }
    let (t, _, missing) = render(c["description"].as_str()?, &bb);
    if !missing.is_empty() || bb.values().any(|v| !v.is_finite()) {
        return None;
    }
    use Kind::*;
    let (kind, keys): (Kind, &[&str]) = if t.contains("可以使用并治疗Mon3tr") {
        (MonstrToken, &["cnt"])
    } else if t.contains("可以在攻击范围内的地面使用一个") && t.contains("重构体")
    {
        (Reconstructor, &["cnt", "atk"])
    } else if t.contains("部署后首次攻击敌人时") && t.contains("召唤") {
        // [STUB SpawnToken] Module text can supply a numeric count and
        // adjacent placement. The unqualified base sentence still means one.
        let count=if t.contains("召唤一个") || t.contains("召唤“") {Some(1)}else{t.split_once("召唤").and_then(|(_,s)|s.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().ok())}?;
        bb.insert("$first_summon_count".into(),count as f64);
        bb.insert("$first_summon_adjacent".into(),f64::from(t.contains("周围4格")));
        (FirstSummon, &["attack@tokenduration"])
    } else if t.contains("首次击倒敌人时回复所有生命并重新释放被动技能") {
        (FirstKillReset, &["atk", "hp_ratio"])
    } else if t.contains("金币")
        && (t.contains("开启技能时获得") || t.contains("每次特性消耗费用时获得"))
    {
        (Coins, &["sp", "trait_sp", "atk", "max_stack_cnt"])
    } else if t.contains("特性消耗费用时") && t.contains("抵消自身受到的下一次") {
        (CounterStun, &["extra_cost", "stun"])
    } else if t.contains("浮游单元依次获得以下一个效果") {
        (
            FunnelGrowth,
            &["interval", "scale", "attack@silence_duration"],
        )
    } else if t.contains("部署后生命修复单元升空") {
        (
            FlyingStats,
            &["max_hp", "def", "block_cnt", "block_radius_scale"],
        )
    } else if t.contains("转化为一半的") && t.contains("凋亡损伤") {
        (
            Substitute,
            &[
                "damage_resistance",
                "dark_damage_mul_factor",
                "def",
                "prob",
                "delta_time",
            ],
        )
    } else if t.contains("特性攻击力提升至最高时") && t.contains("额外追加一次") {
        (FullTraitExtra, &["atk_scale"])
    } else if t.contains("攻击使用远程武器的敌人") {
        (RangedAttack, &["atk_scale"])
    } else if t.contains("阻挡时，受到来自非自身阻挡敌人") {
        (RemoteProtect, &["damage_resistance"])
    } else if t.contains("部署后立即获得") && t.contains("护盾") {
        if bb.contains_key("interval") {
            (
                ShieldLayers,
                &["interval", "times", "max_times", "hp_ratio"],
            )
        } else if t.contains("破裂后获得") {
            (ShieldLayers, &["sp"])
        } else {
            (ShieldLayers, &["times"])
        }
    } else if t.contains("每次部署后击倒一名敌人之前") {
        (BeforeKill, &["attack_speed", "damage_resistance"])
    } else if t.contains("每次触发该天赋时消耗的费用翻倍") {
        (CostRevive, &["cost", "cost_multi", "hp_ratio"])
    } else if t.contains("受到伤害时使敌人") && t.contains("仅一次立刻回复所有生命值")
    {
        (ColdRevive, &["cold", "freeze", "c2e_freeze", "hp_ratio"])
    } else if t.contains("受到致命伤害时持续使生命值不低于1") {
        (Immortal, &["surtr_t_2[withdraw].interval"])
    } else if t.contains("造成致命伤害时使敌人保留1点生命") {
        (Dying, &["move_speed", "sp", "interval"])
    } else if t.contains("释放一次技能击倒不少于一个敌人") {
        (SkillKillSp, &["sp"])
    } else if t.contains("所有【谢拉格】干员获得") {
        (DelayedResist, &["interval", "one_minus_status_resistance"])
    } else if t.contains("装备应变") && t.contains("消耗费用后，攻击力") {
        (SpendAttack, &["atk", "max_stack_cnt", "stun"])
    } else if t.contains("对每个敌人造成首次伤害后") {
        (FirstMark, &["atk_scale", "interval"])
    } else if t.contains("攻击溅射范围内有大于或等于") {
        (SplashCount, &["damage_scale", "min_target_cnt"])
    } else if t.contains("每攻击到一个敌人回复自身") && t.contains("元素损伤") {
        (ElementHitHeal, &["value"])
    } else if t.contains("仅抵挡近战攻击的") {
        (EliteShield, &["prob"])
    } else if t.contains("雷鸣地雷效果影响的目标必定触发") {
        (MineCritical, &["atk_scale", "prob"])
    } else if t.contains("造成治疗时，使目标及自身的攻击速度") {
        (HealSpeed, &["buff_duration", "attack_speed"])
    } else if t.contains("失去屏障后重新计时") {
        (IdleBarrier, &["interval", "shield"])
    } else if t.contains("仅一次使场上与待部署区的所有重装和辅助") {
        (DeckRally, &["interval", "atk"])
    } else if t.contains("每击倒过一种敌人") {
        (KillSpecies, &["damage_scale", "max_stack_cnt"])
    } else if t.contains("屏障可以抵挡超额的伤害") {
        (WholeBarrier, &["hp_ratio"])
    } else if t.contains("自身可以攻击并优先攻击") && t.contains("沉睡") {
        (SleepAttack, &["atk_scale"])
    } else if t.contains("敌人被狼群阻挡时") {
        (WolfPen, &["def_penetrate_fixed"])
    } else if t.contains("每攻击一名敌人时为自身与身前一格") {
        (AttackHeal, &["value"])
    } else if t.contains("超出自身生命上限的生命值可转化") {
        (Overheal, &["max_hp_ratio"])
    } else if t.contains("所有未部署的【近卫】干员的部署费用") {
        (GuardCost, &["value", "max_stack_cnt"])
    } else if t.contains("部署费用-") && t.contains("但部署后晕眩") {
        (DeployStun, &["cost", "respawn_time", "stun"])
    } else if t.contains("每再阻挡一个敌人") {
        (BlockStats, &["atk", "def", "atk_add", "def_add"])
    } else if t.contains("首次造成伤害时") && t.contains("战栗") {
        (FirstFear, &["not_combat"])
    } else if t.contains("自身受到的治疗量+") {
        (HealReceived, &["heal_scale"])
    } else if (t.contains("自身身后一格内") && t.contains("治疗效果"))
        || (t.starts_with("防御力+")
            && bb.contains_key("heal_scale")
            && bb
                .keys()
                .all(|k| matches!(k.as_str(), "def" | "heal_scale")))
    {
        (BehindHeal, &["def", "heal_scale"])
    } else if t.contains("自身生命会不断流失") && t.contains("精力充沛") {
        (
            HpDrain,
            &[
                "interval",
                "hp_ratio",
                "phenxi_t_1[peak_1].peak_performance.atk",
                "phenxi_t_1[peak_2].peak_performance.atk",
                "phenxi_t_1[peak_1].peak_performance.hp_ratio",
                "phenxi_t_1[peak_2].peak_performance.hp_ratio",
            ],
        )
    } else if t.contains("法术普通攻击时获得") {
        (MagicHitSp, &["magic_resistance", "sp"])
    } else if t.contains("受到伤害后，攻击力+") {
        (HurtAttack, &["atk", "add_atk_duration"])
    } else if t.contains("地面地形时，改为攻击力") {
        (GroundAttack, &["atk", "cnt", "kjera_t_1[high].atk"])
    } else if t.contains("物理和法术闪避") && t.contains("逐渐衰减") {
        (DecayEvade, &["trig_cnt", "init_prob", "dec_prob"])
    } else if t.contains("治疗的目标获得") && t.contains("抵抗") {
        (
            HealResistance,
            &[
                "status_resistance[limit]",
                "lumen_t_1[special].status_resistance[limit]",
                "hp_ratio",
                "one_minus_status_resistance",
            ],
        )
    } else if t.contains("攻击") && t.contains("沉睡") && t.contains("自身可以攻击") {
        (SleepPen, &["def_penetrate"])
    } else if t.contains("几率当次攻击的攻击力提升至") && !t.contains("正前方") {
        (Critical, &["prob", "atk_scale"])
    } else if t.contains("攻击敌人时攻击力提升至") && t.contains("受到的伤害减少")
    {
        (
            CrowdAttack,
            &["atk_scale_base", "cnt", "atk_scale_up", "damage_resistance"],
        )
    } else if t.contains("生命上限+") && t.contains("精力充沛") {
        (PeakAttack, &["max_hp", "atk"])
    } else if t.contains("伤害抵挡") {
        (BlockAll, &["prob"])
    } else if t.contains("远程物理抵挡") {
        (BlockRanged, &["prob"])
    } else if t.contains("累计造成") && t.contains("次物理伤害后") {
        (DamageCount, &["count", "atk"])
    } else if t.contains("周围四格有高台") {
        (HeightSpeed, &["attack_speed", "attack_speed_add", "cnt"])
    } else if t.contains("法术抗性-") && t.contains("法术伤害提高") {
        (MagicMark, &["duration", "magic_resistance", "atk_addition"])
    } else if t.contains("击倒敌人后") && t.contains("所有同名敌人") {
        (KillPen, &["def_penetrate"])
    } else if t.contains("治疗处于异常状态") {
        (AbnormalHeal, &["heal_scale_up"])
    } else if t.contains("技力超过上限时") {
        (Overcharge, &["sp_recovery_per_sec"])
    } else if t.contains("物理减伤") && t.contains("效果翻倍") {
        (
            TimedProtect,
            &["damage_resistance", "interval", "damage_resistance_addtion"],
        )
    } else if t.contains("周围4格没有敌人时") {
        (Isolated, &["atk"])
    } else if t.contains("周围四格内仅存在一名敌人") {
        (SingleEnemy, &["atk", "cnt"])
    } else if t.contains("攻击范围内存在") && t.contains("攻击速度+") {
        (CrowdSpeed, &["cnt", "attack_speed"])
    } else if t.contains("治疗目标时使其获得") || t.contains("每次回复友方单位生命值时额外回复")
    {
        (HealSp, &["sp"])
    } else if t.contains("每次攻击至少造成") {
        (Minimum, &["atk_scale"])
    } else if t.contains("无视敌人") && t.contains("点法术抗性") {
        (MagicPen, &["magic_resist_penetrate_fixed"])
    } else if t.contains("概率无视其") && t.contains("对空中单位") {
        (AirPen, &["prob", "def_penetrate"])
    } else if t.contains("重量等级大于等于") {
        (HeavyPen, &["value", "def_penetrate"])
    } else if t.contains("连续攻击时逐渐无视") {
        (PenRamp, &["max_stack_cnt", "def_penetrate", "duration"])
    } else if t.contains("当敌人在正前方一格时") {
        (FrontCritical, &["prob", "prob2", "atk_scale"])
    } else if t.contains("成功闪避后") && t.contains("下一次攻击攻击力") {
        (
            EvadeCharge,
            &["tiger_t_1[evade].prob", "charge_on_evade.atk"],
        )
    } else if t.contains("普通攻击时") && t.contains("秒内对其造成的伤害提升") {
        (TargetAmp, &["prob", "damage_scale", "up_duration"])
    } else if t.contains("目标剩余生命值比例越低") {
        (
            HpDamage,
            &[
                "attack@def",
                "attack@limited_stack_cnt",
                "attack@def_dec_duration",
                "min_hp_ratio",
                "max_hp_ratio",
                "min_add_on_scale",
                "max_add_on_scale",
            ],
        )
    } else if t.contains("攻击处于") && t.contains("束缚") && t.contains("额外造成") {
        (ExtraRoot, &["atk_scale"])
    } else {
        return None;
    };
    if keys.iter().any(|k| !bb.contains_key(*k)) {
        return None;
    }
    if kind==HpDrain&&bb.contains_key("min_hp_ratio"){
        let tail=t.split_once("不会使生命降至")?.1;
        let floor=tail.chars().take_while(|c|c.is_ascii_digit()||*c=='.').collect::<String>().parse::<f64>().ok()?*0.01;
        if !(0.0..=1.0).contains(&floor){return None;}
        bb.insert("$drain_floor".into(),floor);
    }
    if kind == ShieldLayers && !bb.contains_key("times") && !t.contains("一层") {
        return None;
    }
    Some(Plan {
        kind,
        members: vec![],
        definition,
        candidate: c.clone(),
        token: matches!(kind, MonstrToken | Reconstructor | FirstSummon).then(|| {
            crate::talent_passive_tokens::Spec {
                candidate: c.clone(),
                refresh: false,
                bound: None,
            }
        }),
        bb: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn missing_board_does_not_silently_become_zero() {
        let o:TalentObjs=serde_json::from_value(serde_json::json!({"comps":[{"class":"PassiveBuffAbility","kind":"ability","path":"test/Talent"}]})).unwrap();
        let mut c = serde_json::json!({"description":"自身受到的治疗量+25%","blackboard":[]});
        assert!(compile(&c, &o).is_none());
        c["blackboard"] = serde_json::json!([{"key":"heal_scale","value":1.25}]);
        assert_eq!(compile(&c, &o).unwrap().kind, Kind::HealReceived);
    }
    #[test]
    fn unrelated_description_and_empty_object_are_not_accepted() {
        let c = serde_json::json!({"description":"自身受到的治疗量+25%","blackboard":[{"key":"heal_scale","value":1.25}]});
        assert!(compile(&c, &TalentObjs::default()).is_none());
    }
}

/// [STUB PassiveBuffAbility] Bind selected skill and faction through ordinary data.
pub fn bind(
    p: &mut Plan,
    d: &crate::data::GameData,
    sc: &crate::snapshot::SquadChar,
) -> Result<(), String> {
    if p.kind == Kind::HpDamage && sc.skill_index == 1 {
        if let Some(&v) = p.bb.get("attack@s2_limited_stack_cnt") {
            p.bb.insert("attack@limited_stack_cnt".into(), v);
        }
    }
    if p.kind == Kind::DelayedResist {
        p.members = d
            .character_table
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, c)| {
                ["nationId", "groupId", "teamId"]
                    .iter()
                    .any(|k| c[*k] == "kjerag")
            })
            .map(|(id, _)| id.clone())
            .collect();
    }

    let ch = &d.character_table[&sc.char_id];
    if let Some(spec) = p.token.as_mut() {
        crate::talent_passive_tokens::bind(spec, d, ch, sc)?;
        finish_token_binding(spec)?;
    }
    if matches!(
        p.kind,
        Kind::CounterStun | Kind::Coins | Kind::Substitute | Kind::FullTraitExtra
    ) || ch["subProfessionId"] == "librator"
    {
        let tr = crate::optalent::active_candidate(
            &ch["trait"],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        )
        .ok_or("literal talent trait candidate missing")?;
        for (k, v) in blackboard(&tr["blackboard"]) {
            p.bb.insert(format!("trait:{k}"), Fp::from_data(v));
        }
    }
    if ch["subProfessionId"] == "librator" {
        p.bb.insert("liberator".into(), Fp::ONE);
    }
    if p.kind == Kind::CardIcon {
        let enabled = p.definition["comps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["class"] == "Svash2Skchr3CardIconPluginTalent")
            .unwrap()["opts"]["_checkValidBySkillIndex"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_u64() == Some(sc.skill_index as u64));
        p.bb.insert("icon_enabled".into(), Fp::from_int(i64::from(enabled)));
    }
    if matches!(p.kind, Kind::FeverDefinition | Kind::Substitute) {
        let raw=d.read_table("excel/gamedata_const.json")?;
        for k in ["feverNeed", "feverDuration"] {
            p.bb.insert(
                k.into(),
                Fp::from_data(
                    raw["feverGameData"][k]
                        .as_f64()
                        .ok_or("Fever data missing")?,
                ),
            );
        }
        p.members = d
            .character_table
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, c)| {
                ["nationId", "groupId", "teamId"]
                    .iter()
                    .any(|k| c[*k] == "mujica")
            })
            .map(|(id, _)| id.clone())
            .collect();
    }
    let required: &[&str] = if ch["subProfessionId"] == "librator" {
        &["trait:atk", "trait:max_stack_cnt"]
    } else if matches!(p.kind, Kind::Coins | Kind::CounterStun) {
        &["trait:cost", "trait:interval"]
    } else if p.kind == Kind::Substitute {
        &["trait:duration"]
    } else if matches!(p.kind, Kind::GraphicHeight | Kind::FlyingDefinition) {
        &["height_offset", "height_duration"]
    } else {
        &[]
    };
    if let Some(key) = required.iter().find(|&&key| !p.bb.contains_key(key)) {
        return Err(format!("literal talent dependency {key} missing"));
    }
    Ok(())
}
pub fn apply_templates(ops: &mut [crate::data::OperatorTemplate]) {
    for o in ops {
        for p in &o.small_b_talents {
            if p.kind == Kind::DeployStun {
                o.card_cost_delta += p.v("cost").floor_int();
                o.respawn_time = (o.respawn_time + p.v("respawn_time").floor_int()).max(0);
            }
        }
    }
}

/// The existing ordinary summon-card loader consumes these compound talents too.
pub fn token_spec(
    c: &Value,
    o: &crate::opcomp::TalentObjs,
) -> Option<crate::talent_passive_tokens::Spec> {
    compile(c, o)?.token
}
pub fn finish_token_binding(spec: &mut crate::talent_passive_tokens::Spec) -> Result<(), String> {
    let text = spec.candidate["description"].as_str().unwrap_or("");
    let bound = spec.bound.as_mut().ok_or("token binding absent")?;
    if text.contains("可以使用并治疗Mon3tr") {
        let rendered = render(text, &blackboard(&spec.candidate["blackboard"])).0;
        let number: String = rendered
            .split_once("拥有")
            .ok_or("Mon3tr redeploy clause missing")?
            .1
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        bound.respawn = Fp::from_int(
            number
                .parse::<i64>()
                .map_err(|_| "Mon3tr redeploy number missing")?,
        );
        bound.max = 1;
        bound.initial = 1;
        bound.cap = 1;
    }
    if text.contains("部署后首次攻击敌人时") {
        bound.initial = 0;
        bound.max = 0;
        bound.life = Some(Fp::from_data(
            blackboard(&spec.candidate["blackboard"])["attack@tokenduration"],
        ));
    }
    Ok(())
}
