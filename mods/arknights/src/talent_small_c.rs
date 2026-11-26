//! [STUB PassiveBuffAbility / ToggleablePassiveAbilityGroup / RandomAuraAbility]
//! Literal talent clauses from character descriptions and their blackboards.
use crate::{
    attributes::{Attr, FormulaItem},
    data::GameData,
    fp::Fp,
    opcomp::TalentObjs,
    skill::{blackboard, render},
    snapshot::SquadChar,
};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Berserk,
    Isolated,
    Highland,
    NearbyResistance,
    ProfessionAura,
    RandomStats,
    RandomProtect,
    RandomOne,
    SkillChoice,
    SkillGroup,
    Unharmed,
    LoseSpeed,
    HeavyPen,
    LightAttack,
    HealReceived,
    HealOutput,
    HealRest,
    HealShare,
    HitHeal,
    HitSp,
    Reflect,
    AttackerDebuff,
    ElementGuard,
    ErosionStrike,
    GroundElementHeal,
    RandomSp,
    FirstSkillSp,
    ProcAttack,
    FirstPower,
    WeakAttack,
    QuietCure,
    BlockBurn,
    CountHeal,
    SkillHide,
    IdleHide,
    BlockSpeed,
    Elysium,
    CostRegen,
    MapSp,
    BlockKillHeal,
    DamageSlow,
    NeuralKillAttack,
    QuietDodge,
    BlockElement,
    DroneSlow,
    TerrainGuard,
    NextCost,
    OnceFloor,
    OnceEvade,
    Down,
    MinusHp,
    Snow,
    Redeploy,
    Shu,
    HpSteal,
    FirstSteal,
    DollHeal,
    Hologram,
    Overheal,
    Glass,
    Energy,
    ShieldToken,
    ShadowToken,
    AnchorDefinition,
}
#[derive(Clone, Debug)]
pub struct Plan {
    /// Original selected talent slot, retained by the ordinary data compiler.
    pub source_talent: Option<usize>,
    pub kind: Kind,
    pub bb: BTreeMap<String, Fp>,
    pub text: String,
    pub skill: usize,
    pub profession: String,
    pub tag: String,
    pub groups: BTreeMap<String, Vec<String>>,
    pub map_tags: Vec<String>,
    pub original: Value,
    pub trait_bb: BTreeMap<String, Fp>,
    pub range_id: String,
    pub skill_grids: Option<Vec<(i32, i32)>>,
    /// P3 (11-19) ProcAttack: the talent's buff template rolls on
    /// ON_CALCULATE_DAMAGE (bpipe_t_1 / waaifu_t_1 / critical_stun: IsBlackboardZero
    /// avoid_dup_trigger_lock -> Dice prob -> AtkScaleUp...), i.e. on every
    /// damage the owner calculates, the later MultiMeleeAttack spells too.
    pub per_damage_calc: bool,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.bb[k]
    }
    pub fn mods(&self) -> Vec<(Attr, FormulaItem, Fp)> {
        [
            ("atk", Attr::Atk, FormulaItem::Multiplier),
            ("def", Attr::Def, FormulaItem::Multiplier),
            ("max_hp", Attr::MaxHp, FormulaItem::Multiplier),
            ("attack_speed", Attr::AttackSpeed, FormulaItem::Addition),
            (
                "magic_resistance",
                Attr::MagicResistance,
                FormulaItem::Addition,
            ),
        ]
        .iter()
        .filter_map(|(k, a, f)| self.bb.get(*k).map(|v| (*a, *f, *v)))
        .collect()
    }
}
pub fn compile(c: &Value, _o: Option<&TalentObjs>) -> Option<Plan> {
    let raw = blackboard(&c["blackboard"]);
    let hidden = _o.is_some_and(|o| o.comps.iter().any(|c| c.class == "UlpiaS3Ability"));
    let (text, _, missing) = render(
        c["description"]
            .as_str()
            .or(hidden.then_some("UlpiaS3Ability definition"))?,
        &raw,
    );
    if !missing.is_empty() {
        return None;
    }
    let (kind, keys): (Kind, &[&str]) = if text.contains("坚忍") && raw.contains_key("min_hp_ratio")
    {
        (Kind::Berserk, &["min_hp_ratio"])
    } else if text.contains("周围四格内没有其他友方单位") {
        (Kind::Isolated, &["atk"])
    } else if text.contains("周围四格中有两格") {
        (Kind::Highland, &["cnt", "atk", "def"])
    } else if text.contains("周围8格有友方干员") {
        (
            Kind::NearbyResistance,
            &[
                "baslin_t[self].magic_resistance",
                "baslin_t[ally].magic_resistance",
            ],
        )
    } else if text.contains("场上存在") && text.contains("另外至少一名") {
        (Kind::ProfessionAura, &["atk"])
    } else if text.contains("部署后随机永久获得下列一项增益") {
        (Kind::RandomOne, &["atk", "attack_speed", "max_hp"])
    } else if text.contains("装备技能1时获得") && text.contains("物理和法术闪避") {
        (Kind::SkillChoice, &["prob", "atk"])
    } else if text.contains("随机")
        && (text.contains("同样赋予") || text.contains("自身和其的攻击力"))
    {
        (Kind::RandomStats, &[])
    } else if text.contains("除自己外2名友军") && text.contains("庇护") {
        (Kind::RandomProtect, &["damage_resistance"])
    } else if text.contains("持续至技能结束") && text.contains("乌萨斯学生自治团")
        || text.contains("技能期间所有场上干员攻击力和防御力")
    {
        (Kind::SkillGroup, &[])
    } else if text.contains("最近10秒内未受伤害") {
        (Kind::Unharmed, &["atk", "delay"])
    } else if text.contains("自身受到伤害后失去该效果") {
        (Kind::LoseSpeed, &["attack_speed"])
    } else if raw.contains_key("value")
        && (raw.contains_key("def_penetrate") || raw.contains_key("def_penetrate_fixed"))
    {
        (Kind::HeavyPen, &["value"])
    } else if text.contains("重量小于等于") {
        (Kind::LightAttack, &["value", "atk_scale"])
    } else if text.contains("受到的治疗效果提升") {
        (
            Kind::HealReceived,
            &["heal_scale_1", "heal_scale_2", "hp_ratio"],
        )
    } else if text.contains("自身治疗量提升") {
        (Kind::HealOutput, &["def", "heal_scale"])
    } else if text.contains("未进行治疗后") {
        (Kind::HealRest, &["delay", "heal_scale_2"])
    } else if text.contains("同时享受") && text.contains("治疗量") {
        (Kind::HealShare, &["scale"])
    } else if text.contains("每次受到伤害时") && text.contains("治疗自身") {
        (Kind::HitHeal, &["hp_ratio", "value1", "value2"])
    } else if text.contains("回复自己和周围一格内随机") {
        (Kind::HitSp, &["sp"])
    } else if text.contains("每次受到") && text.contains("对目标造成") && text.contains("法术伤害") && !text.contains("倒地并获得")
    {
        (Kind::Reflect, &["atk_scale"])
    } else if text.contains("敌人攻击") && text.contains("攻击力下降") {
        (Kind::AttackerDebuff, &["atk", "duration"])
    } else if text.contains("受到的元素损伤-")
        || text.contains("受到的<$ba.dt.element>元素损伤</>-")
        || text.contains("受到的元素损伤") && raw.contains_key("ep_damage_resistance[other]")
    {
        (Kind::ElementGuard, &[])
    } else if raw.contains_key("duration_dec") && raw.contains_key("ep_damage_scale") {
        (
            Kind::ErosionStrike,
            &[
                "duration_dec",
                "ep_damage_scale",
                "ep_damage_ratio[trigger]",
            ],
        )
    } else if text.contains("治疗地面单位") {
        (Kind::GroundElementHeal, &["ep_heal_scale"])
    } else if text.contains("部署后立即随机获得") {
        (Kind::RandomSp, &["sp_min", "sp_max"])
    } else if text.contains("首次释放技能结束后") {
        (Kind::FirstSkillSp, &["sp"])
    } else if raw.contains_key("power_attack_count") {
        (
            Kind::FirstPower,
            &["power_attack_count", "power_attack_scale"],
        )
    } else if text.contains("弱点伤害") {
        (Kind::WeakAttack, &["atk", "attack_speed"])
    } else if raw.contains_key("heal_atk_scale_min") {
        (
            Kind::QuietCure,
            &["stack_time", "heal_atk_scale_min", "heal_atk_scale_max"],
        )
    } else if text.contains("阻挡敌人时自身获得") && raw.contains_key("yu_t_1[enemy].atk_scale")
    {
        (
            Kind::BlockBurn,
            &[
                "damage_resistance",
                "yu_t_1[enemy].atk_scale",
                "yu_t_1[enemy].ep_damage_ratio",
            ],
        )
    } else if text.contains("场上干员数量不低于") {
        (
            Kind::CountHeal,
            &[
                "cnt",
                "ep_heal_ratio",
                "hp_recovery_per_sec_by_max_hp_ratio",
                "interval",
            ],
        )
    } else if text.contains("被动技能触发期间") {
        (Kind::SkillHide, &["atk"])
    } else if text.contains("停止攻击") && text.contains("重新进入") {
        (Kind::IdleHide, &["delay", "atk"])
    } else if text.contains("每次攻击有") && text.contains("额外攻击一个目标")
        || raw.contains_key("atk_scale")
            && raw.contains_key("prob")
            && (raw.contains_key("force") || raw.contains_key("stun"))
    {
        (Kind::ProcAttack, &["atk_scale", "prob"])
    } else if text.contains("阻挡目标时") && text.contains("攻击速度")
        || text.contains("自身阻挡的敌人攻击速度")
    {
        (Kind::BlockSpeed, &[])
    } else if text.contains("所有【狙击】干员的部署费用") {
        (Kind::Elysium, &["value", "attack_speed"])
    } else if raw.contains_key("delta_cost_increase_time") {
        (
            Kind::CostRegen,
            &[
                "delta_cost_increase_time",
                "interval",
                "vulpis_t_2[heal][interval].hp_recovery_per_sec_by_max_hp_ratio",
            ],
        )
    } else if text.contains("破碎日冕") && raw.contains_key("sp_recovery_per_sec") {
        (Kind::MapSp, &["sp_recovery_per_sec"])
    } else if text.contains("自身阻挡的敌方单位被击杀时") {
        (Kind::BlockKillHeal, &["hp_ratio"])
    } else if text.contains("伤害的敌人") && raw.contains_key("mark") {
        (Kind::DamageSlow, &["prob", "sluggish"])
    } else if text.contains("击倒过处于") && raw.contains_key("atk_bonus") {
        (Kind::NeuralKillAttack, &["atk", "atk_bonus"])
    } else if text.contains("若最近") && text.contains("未受攻击") && (text.contains("闪避下一次"))
    {
        (Kind::QuietDodge, &["stack_time", "prob"])
    } else if text.contains("对自身阻挡的敌人每秒") && raw.contains_key("ep_damage_ratio")
    {
        (Kind::BlockElement, &["ep_damage_ratio"])
    } else if text.contains("浮游单元攻击时有") && raw.contains_key("sluggish") {
        (Kind::DroneSlow, &["atk", "prob", "sluggish"])
    } else if text.contains("身侧或身后存在高台") {
        (Kind::TerrainGuard, &["prob"])
    } else if text.contains("下一名部署的干员费用") {
        (Kind::NextCost, &["value"])
    } else if hidden {
        (Kind::AnchorDefinition, &[])
    } else if raw.contains_key("huang_t_1[lock].min_hp_ratio") {
        (
            Kind::OnceFloor,
            &[
                "hp_ratio",
                "huang_t_1[heal].hp_ratio",
                "huang_t_1[lock].min_hp_ratio",
                "huang_t_1[lock].duration",
            ],
        )
    } else if text.contains("仅一次获得") && raw.contains_key("prob") {
        (
            Kind::OnceEvade,
            &[
                "hp_ratio",
                "prob",
                "duration",
                "hp_recovery_per_sec_by_max_hp_ratio",
            ],
        )
    } else if text.contains("倒地并获得") {
        (
            Kind::Down,
            &["dynamic", "stun", "hp_recovery_per_sec_by_max_hp_ratio"],
        )
    } else if raw.contains_key("max_minus_hp_ratio") {
        (
            Kind::MinusHp,
            &[
                "max_minus_hp_ratio",
                "hsgma2_t_1[heal].interval",
                "hsgma2_t_1[heal].hp_recovery_per_sec_by_max_hp_ratio",
            ],
        )
    } else if text.contains("产生一层积雪") {
        (
            Kind::Snow,
            &[
                "interval",
                "max_cast_cnt",
                "move_speed",
                "talent_magic_scale",
            ],
        )
    } else if raw.contains_key("not_add_respawn_cost_cnt") {
        (Kind::Redeploy, &["atk", "atk_duration"])
    } else if text.contains("三名不同职业") {
        (
            Kind::Shu,
            &["atk", "max_hp", "attack_speed", "interval", "sp"],
        )
    } else if raw.contains_key("attack@steal_hp") {
        (
            Kind::HpSteal,
            &[
                "attack@steal_hp",
                "attack@steal_hp_max",
                "dot_duration",
                "magic_value",
                "interval",
            ],
        )
    } else if text.contains("首次造成伤害后") && raw.contains_key("steal_atk") {
        (
            Kind::FirstSteal,
            &["steal_atk", "steal_atk_max", "duration"],
        )
    } else if c["description"]
        .as_str()
        .is_some_and(|t| t.contains("替身"))
        && raw.contains_key("hp_recovery_per_sec_by_max_hp_ratio")
    {
        (Kind::DollHeal, &["hp_recovery_per_sec_by_max_hp_ratio"])
    } else if text.contains("全息幻影") {
        (Kind::Hologram, &["duration", "damage_scale"])
    } else if raw.contains_key("dec_rate") && text.contains("衰减") {
        (Kind::Overheal, &["dec_rate"])
    } else if text.contains("琉璃璧") {
        (Kind::Glass, &["value", "atk_scale", "stun", "interval"])
    } else if text.contains("转置能量") {
        (Kind::Energy, &["atk", "attack_speed"])
    } else if text.contains("机动盾牌只能放置") {
        (Kind::ShieldToken, &["cnt", "def"])
    } else if text.contains("部署后立刻") && text.contains("魂灵之影") {
        (Kind::ShadowToken, &[])
    } else {
        return None;
    };
    if keys.iter().any(|k| !raw.contains_key(*k)) {
        return None;
    }
    // A new table variant must not turn a written branch into an empty success.
    if matches!(kind, Kind::RandomStats | Kind::SkillGroup) {
        let names = [
            ("攻击力", "atk"),
            ("防御力", "def"),
            ("生命上限", "max_hp"),
            ("攻击速度", "attack_speed"),
        ];
        if !names.iter().any(|(_, k)| raw.contains_key(*k))
            || names
                .iter()
                .any(|(word, k)| text.contains(word) && !raw.contains_key(*k))
        {
            return None;
        }
    }
    if kind == Kind::BlockSpeed
        && !raw.contains_key("attack_speed")
        && !(raw
            .keys()
            .any(|k| k.contains("[self]") && k.ends_with("attack_speed"))
            && raw
                .keys()
                .any(|k| k.contains("[enemy]") && k.ends_with("attack_speed")))
    {
        return None;
    }
    if kind == Kind::ElementGuard {
        let complete = if raw.contains_key("damage_resistance") {
            raw.contains_key("sp")
        } else {
            raw.contains_key("ep_damage_resistance[other]")
                && raw.contains_key("ep_damage_resistance[water]")
        };
        if !complete {
            return None;
        }
    }
    if kind == Kind::ProcAttack
        && ((text.contains("晕眩") && !raw.contains_key("stun"))
            || (text.contains("击退") && !raw.contains_key("force")))
    {
        return None;
    }

    let profession = if text.contains("【狙击】") {
        "SNIPER"
    } else if text.contains("【医疗】") {
        "MEDIC"
    } else if text.contains("【术师】") {
        "CASTER"
    } else {
        ""
    }
    .into();
    let tag = if text.contains("卡西米尔") {
        "kazimierz"
    } else if text.contains("乌萨斯学生自治团") {
        "student"
    } else {
        ""
    }
    .into();
    Some(Plan {
        source_talent: None,
        kind,
        bb: raw
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect(),
        text,
        skill: 0,
        profession,
        tag,
        groups: BTreeMap::new(),
        original: c.clone(),
        trait_bb: BTreeMap::new(),
        range_id: c["rangeId"].as_str().unwrap_or("").into(),
        skill_grids: None,
        per_damage_calc: kind == Kind::ProcAttack
            && _o.is_some_and(|o| {
                o.comps.iter().flat_map(|c| c.buffs.values().flatten()).any(|b| {
                    crate::prefab::template_body(&b.template)
                        .is_some_and(|t| t["eventToActions"].get("ON_CALCULATE_DAMAGE").is_some())
                })
            }),
        map_tags: _o
            .into_iter()
            .flat_map(|o| o.comps.iter())
            .filter(|c| c.class == "MapTagToggleChecker")
            .flat_map(|c| {
                c.opts
                    .get("_oneOfTags")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
            })
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
    })
}
pub fn bind(p: &mut Plan, d: &GameData, s: &SquadChar) -> Result<(), String> {
    p.skill = s.skill_index;
    if matches!(p.kind, Kind::BlockSpeed | Kind::CountHeal) {
        let id = d.character_table[&s.char_id]["skills"][s.skill_index]["skillId"]
            .as_str()
            .ok_or("selected skill missing")?;
        let lv = &d.skill_table[id]["levels"][s.main_skill_lvl - 1];
        let bb = blackboard(&lv["blackboard"]);
        if let Some(scale) = bb.get("talent_mult") {
            p.bb.insert("skill_block_scale".into(), Fp::from_data(*scale));
        }
        if p.kind == Kind::CountHeal
            && lv["description"]
                .as_str()
                .ok_or("selected skill description missing")?
                .contains("将第二天赋效果赋予全场所有干员")
        {
            p.bb.insert("count_heal_in_skill".into(), Fp::ONE);
        }
    }

    if p.kind == Kind::HitHeal {
        let id = d.character_table[&s.char_id]["skills"][s.skill_index]["skillId"]
            .as_str()
            .ok_or("selected skill missing")?;
        let bb = blackboard(&d.skill_table[id]["levels"][s.main_skill_lvl - 1]["blackboard"]);
        if let Some(scale) = bb.get("talent_scale") {
            p.bb.insert("skill_heal_scale".into(), Fp::from_data(*scale));
        }
    }

    if p.kind == Kind::Energy {
        let ch = &d.character_table[&s.char_id];
        let t = ch["trait"]["candidates"]
            .as_array()
            .and_then(|a| a.last())
            .ok_or("energy trait definition missing")?;
        p.trait_bb = blackboard(&t["blackboard"])
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect();
        if !p.trait_bb.contains_key("times") || !p.trait_bb.contains_key("merge_cnt") {
            return Err("energy capacity/compression missing".into());
        }
    }
    if p.kind == Kind::AnchorDefinition && s.skill_index == 2 {
        let id = d.character_table[&s.char_id]["skills"][2]["skillId"]
            .as_str()
            .ok_or("anchor skill missing")?;
        if !crate::crowd_special::compile(&d.skill_table[id]["levels"][s.main_skill_lvl - 1])
            .is_some_and(|p| p.kind == crate::crowd_special::Kind::Anchor)
        {
            return Err("anchor movement/return host missing".into());
        }
    }
    if matches!(p.kind, Kind::ShieldToken | Kind::ShadowToken) {
        let mut spec = crate::talent_passive_tokens::Spec {
            candidate: p.original.clone(),
            refresh: false,
            bound: None,
        };
        crate::talent_passive_tokens::bind(&mut spec, d, &d.character_table[&s.char_id], s)?;
    }

    if p.kind == Kind::DamageSlow {
        if p.text.contains("范围扩大") {
            p.skill_grids = Some(
                d.range_grids(&p.range_id)
                    .ok_or("talent skill range missing")?,
            );
        }
        let skill = d.character_table[&s.char_id]["skills"][s.skill_index]["skillId"]
            .as_str()
            .ok_or("selected skill missing")?;
        let bb = blackboard(&d.skill_table[skill]["levels"][s.main_skill_lvl - 1]["blackboard"]);
        if let Some(v) = bb.get("talent_scale") {
            p.bb.insert("skill_prob_scale".into(), Fp::from_data(*v));
        }
    }
    if p.kind == Kind::MapSp && p.map_tags.is_empty() {
        return Err("map tag definition missing".into());
    }

    for (id, c) in d.character_table.as_object().ok_or("character table")? {
        p.groups.insert(
            id.clone(),
            ["nationId", "groupId", "teamId"]
                .iter()
                .filter_map(|k| c[*k].as_str().map(str::to_owned))
                .collect(),
        );
    }
    Ok(())
}

/// [STUB SpawnTokenOnTileByIDAbility] Use the ordinary token/card host with the declared token link.
pub fn token_spec(c: &Value, o: &TalentObjs) -> Option<crate::talent_passive_tokens::Spec> {
    let p = compile(c, Some(o))?;
    matches!(p.kind, Kind::ShieldToken | Kind::ShadowToken).then(|| {
        crate::talent_passive_tokens::Spec {
            candidate: c.clone(),
            refresh: false,
            bound: None,
        }
    })
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn a_written_effect_needs_its_operands() {
        assert!(compile(
            &json!({"description":"治疗其他友方单位时，同时享受55%的治疗量","blackboard":[]}),
            None
        )
        .is_none());
        assert!(compile(
            &json!({"description":"攻击重量小于等于3的敌人时攻击力提升至136%","blackboard":[]}),
            None
        )
        .is_none());
    }
    #[test]
    fn unknown_effects_do_not_become_empty_success() {
        assert!(compile(
            &json!({"description":"尚未实现的其他效果","blackboard":[{"key":"atk","value":0.2}]}),
            None
        )
        .is_none());
    }
    #[test]
    fn the_hidden_anchor_definition_requires_its_real_class() {
        let c = json!({"description":null,"blackboard":[]});
        let empty = TalentObjs::default();
        assert!(compile(&c, Some(&empty)).is_none());
        let original: TalentObjs = serde_json::from_value(
            json!({"comps":[{"class":"UlpiaS3Ability","kind":"ability","path":"Talents/-1"}]}),
        )
        .unwrap();
        assert_eq!(
            compile(&c, Some(&original)).unwrap().kind,
            Kind::AnchorDefinition
        );
    }
}
