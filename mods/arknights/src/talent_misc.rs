//! [STUB EmptyAbility] Literal deck, map, attachment and no-blackboard talents.
use crate::{
    attributes::{Attr, FormulaItem},
    fp::Fp,
    opcomp::TalentObjs,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentKind {
    HealEvade,
    HealResistance,
    Root,
    Slow,
    Poison,
    RangedPoison,
    MagicFragile,
    ExtraHeal,
    ResistDown,
    DefenseMagic,
    AirSilence,
    HighHpDamage,
    IsolatedMagic,
    ColdFragile,
    NeuralSplash,
    HealingOverTime,
}
#[derive(Clone, Debug)]
pub struct Attachment {
    pub kind: AttachmentKind,
    pub bb: BTreeMap<String, Fp>,
}
impl Attachment {
    pub fn v(&self, key: &str) -> Fp {
        self.bb[key]
    }
}

#[derive(Clone, Debug)]
pub struct Deck {
    pub tag: String,
    pub mask: i64,
    pub minimum: usize,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub born_sp: Fp,
    pub mana: Fp,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapKind {
    Attributes,
    Lifesteal,
    StoredSarkaz,
    Element,
    ResourceDeposit,
}
#[derive(Clone, Debug, PartialEq)]
pub enum TokenEffect {
    Conceal(Fp),
    RespawnDelta(Fp),
    Cannon { force: Fp, interval: Fp, sp: Fp },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyKind {
    Mine,
    ExtraHealTarget,
    SkillResistance,
    AttackRamp,
    ProcSlow,
    MultiTarget,
    AttackDefinition,
    DroneExplosion,
    EliteEnergy,
    DoubleAttack,
    Chess,
}
#[derive(Clone, Debug)]
pub struct EmptyTalent {
    pub kind: EmptyKind,
    pub bb: BTreeMap<String, Fp>,
    pub charge_cap: u32,
    pub explosion: Option<(Fp, Fp)>,
    pub resistance_support: bool,
}
impl EmptyTalent {
    pub fn v(&self, key: &str) -> Fp {
        self.bb[key]
    }
}
#[derive(Clone, Debug)]
pub struct Recruitment {
    pub topic: String,
    pub hope_delta: i64,
    pub load_bonus: i64,
}
impl Recruitment {
    /// [STUB BasicTalent] Recruitment is outside a battle. Quoting a card
    /// applies its declared hope reduction and its conditional load benefit.
    pub fn quote(&self, topic: &str, hope: i64, load: i64, as_load: bool) -> (i64, i64) {
        if topic != self.topic {
            return (hope, load);
        }
        (
            (hope + self.hope_delta).max(0),
            load + if as_load { self.load_bonus } else { 0 },
        )
    }
}
#[derive(Clone, Debug)]
pub struct MapTalent {
    pub kind: MapKind,
    pub tags: Vec<String>,
    pub bb: BTreeMap<String, Fp>,
    pub charge_cap: u32,
}
impl MapTalent {
    pub fn v(&self, key: &str) -> Fp {
        self.bb[key]
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resources {
    pub carried: BTreeMap<String, i64>,
    pub backpack: BTreeMap<String, i64>,
}
impl Resources {
    pub fn deposit(&mut self) {
        for (k, v) in std::mem::take(&mut self.carried) {
            *self.backpack.entry(k).or_default() += v;
        }
    }
}
#[derive(Clone, Debug)]
pub enum Plan {
    Deck(Deck),
    Attachment(Attachment),
    Map(MapTalent),
    Token(TokenEffect),
    /// Explicitly absent/dash descriptions reserve UI definition slots. They
    /// add no declared combat effect; named combat descriptions never enter here.
    Definition,
    Allegiance {
        mode: String,
        group: String,
    },
    Empty(EmptyTalent),
    Recruitment(Recruitment),
    BlockSleep {
        cost: i64,
        duration: Fp,
    },
}

pub fn compile(cand: &Value, objects: Option<&TalentObjs>) -> Option<Plan> {
    let bb = blackboard(&cand["blackboard"]);
    let text = render(cand["description"].as_str().unwrap_or(""), &bb).0;
    // [STUB BasicTalent] Missing blackboards do not remove textual effects.
    if bb.is_empty() && objects.is_none_or(|o| o.comps.is_empty()) {
        if text.contains("无人机") && text.contains("部署后的") && text.contains("隐匿") {
            return Some(Plan::Token(TokenEffect::Conceal(Fp::from_data(
                number_after(&text, "部署后的")?,
            ))));
        }
        if text.contains("虚影") && text.contains("再部署时间-") {
            return Some(Plan::Token(TokenEffect::RespawnDelta(Fp::from_data(
                number_after(&text, "再部署时间")?,
            ))));
        }
        if text.contains("蓄水炮")
            && text.contains("推力增加一级")
            && text.contains("每3秒获得1点技力")
        {
            return Some(Plan::Token(TokenEffect::Cannon {
                force: Fp::ONE,
                interval: Fp::from_int(3),
                sp: Fp::ONE,
            }));
        }
        if text.is_empty() || text == "-" {
            return Some(Plan::Definition);
        }
        if let Some(rest) = text.strip_prefix("在【") {
            if let Some((mode, rest)) = rest.split_once("】中，隶属于盟约【") {
                if let Some(group) = rest.strip_suffix('】') {
                    return Some(Plan::Allegiance {
                        mode: mode.into(),
                        group: group.into(),
                    });
                }
            }
        }
    }
    let objects = objects?;
    if objects.comps.iter().any(|c| c.class == "EmptyAbility")
        && objects
            .comps
            .iter()
            .all(|c| matches!(c.class.as_str(), "Talent" | "EmptyAbility"))
    {
        if text.contains("被招募时希望消耗") {
            let topic = text.strip_prefix("在【")?.split_once("】中")?.0.to_string();
            return Some(Plan::Recruitment(Recruitment {
                topic,
                hope_delta: number_after(&text, "希望消耗")? as i64,
                load_bonus: if text.contains("作为负荷干员") {
                    number_after(&text, "负荷临界点额外+")? as i64
                } else {
                    0
                },
            }));
        }
        use EmptyKind as E;
        let (kind, keys): (E, &[&str]) = if text.contains("猫式起爆龙弹") {
            (
                E::Mine,
                &[
                    "max_cnt",
                    "attack@atk_scale_boom",
                    "attack@stun_duration",
                    "attack@cost",
                    "attack@boom_duration",
                ],
            )
        } else if text.contains("几率额外治疗一名友方单位") {
            (E::ExtraHealTarget, &["attack@prob"])
        } else if text.contains("技能开启时") && text.contains("所有【医疗】") {
            (E::SkillResistance, &["one_minus_status_resistance"])
        } else if text.contains("距离上次攻击的间隔越长") {
            (
                E::AttackRamp,
                &[
                    "attack@min_delta",
                    "attack@max_delta",
                    "attack@min_atk_scale",
                    "attack@max_atk_scale",
                ],
            )
        } else if text.contains("几率对攻击目标造成") && text.contains("停顿") {
            (E::ProcSlow, &["attack@prob", "attack@sluggish"])
        } else if text.contains("攻击时同时攻击两个目标") {
            (E::MultiTarget, &["attack@max_target"])
        } else if text.contains("浮游单元攻击时") && text.contains("自爆") {
            (
                E::DroneExplosion,
                &["attack@prob", "attack@atk_scale_2", "attack@max_stack_cnt"],
            )
        } else if text.contains("储存的攻击能量造成的伤害") {
            (E::EliteEnergy, &["atk_scale", "times_2"])
        } else if text.contains("概率造成二连击") {
            (E::DoubleAttack, &["attack@prob", "attack@normal_prob"])
        } else if text.contains("棋子激活时") && text.contains("连续直线") {
            (
                E::Chess,
                &[
                    "attack@per_atk_scale",
                    "attack@per_magic_resist_penetrate_fixed",
                    "attack@max_trigger_cnt",
                ],
            )
        } else if text.is_empty()
            && !bb.is_empty()
            && bb.keys().all(|k| {
                matches!(
                    k.as_str(),
                    "attack@atk_scale" | "attack@damage_scale" | "attack@cnt"
                )
            })
        {
            (E::AttackDefinition, &[])
        } else {
            return None;
        };
        if keys.iter().any(|k| !bb.contains_key(*k)) {
            return None;
        }
        if kind == E::DoubleAttack
            && (bb["attack@prob"] + bb["attack@normal_prob"] - 1.).abs() > 1e-6
        {
            return None;
        }
        let explosion = if kind == E::DroneExplosion {
            // [STUB GdglowHitBehaviour] The prose states 10%; the board's
            // 0.015 is the unmodelled native accumulation step. Literal M1
            // uses the stated probability and the authored explosion radius.
            let prob = Fp::from_data(number_after(&text, "有")? / 100.);
            let radius = crate::prefab::get()
                .projectiles
                .get("projectile_chr_gdglow_funnel_s12_3")?
                .radius?;
            Some((prob, Fp::from_data(radius)))
        } else {
            None
        };
        return Some(Plan::Empty(EmptyTalent {
            kind,
            bb: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            charge_cap: 0,
            explosion,
            resistance_support: text.contains("【辅助】"),
        }));
    }
    if objects.comps.iter().all(|c| {
        matches!(
            c.class.as_str(),
            "Talent" | "ToggleablePassiveBuffAbility" | "MapTagToggleChecker"
        )
    }) {
        if let Some(checker) = objects
            .comps
            .iter()
            .find(|c| c.class == "MapTagToggleChecker")
        {
            let (kind, keys): (MapKind, &[&str]) = if text.contains("携带的资源送至背包") {
                (MapKind::ResourceDeposit, &[])
            } else if text.contains("每次攻击治疗自身") {
                (MapKind::Lifesteal, &["max_hp", "heal_scale"])
            } else if text.contains("额外储存") {
                (MapKind::StoredSarkaz, &["atk_scale", "times_2"])
            } else if text.contains("凋亡损伤") {
                (MapKind::Element, &["ep_damage_ratio"])
            } else if text.contains("攻击速度") {
                (
                    MapKind::Attributes,
                    if bb.contains_key("block_cnt") {
                        &["attack_speed", "block_cnt"]
                    } else {
                        &["atk", "attack_speed"]
                    },
                )
            } else {
                return None;
            };
            if keys.iter().any(|k| !bb.contains_key(*k)) {
                return None;
            }
            let tags = checker
                .opts
                .get("_oneOfTags")?
                .as_array()?
                .iter()
                .map(|t| t.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()?;
            return Some(Plan::Map(MapTalent {
                kind,
                tags,
                bb: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
                charge_cap: 0,
            }));
        }
    }
    if objects
        .comps
        .iter()
        .any(|c| c.class == "PassiveAttachmentAbility")
    {
        use AttachmentKind as A;
        let (kind, keys): (A, &[&str]) = if text.contains("治疗友方单位后")
            && text.contains("物理闪避")
        {
            (A::HealEvade, &["prob", "duration"])
        } else if text.contains("在治疗目标后") && text.contains("抵抗") {
            (
                A::HealResistance,
                &["status_resistance[limit]", "one_minus_status_resistance"],
            )
        } else if text.contains("束缚") && bb.contains_key("frozen_duration") {
            (A::Root, &["prob", "frozen_duration"])
        } else if text.contains("停顿") && bb.contains_key("sluggish") {
            (A::Slow, &["sluggish"])
        } else if text.contains("中毒") && bb.contains_key("poison_damage") {
            (A::Poison, &["poison_damage", "duration"])
        } else if text.contains("中毒") && text.contains("远程攻击") {
            (
                A::RangedPoison,
                &["damage[normal]", "damage[ranged]", "duration"],
            )
        } else if text.contains("法术脆弱") {
            (A::MagicFragile, &["damage_scale", "weak[magic][limit]"])
        } else if text.contains("治疗时") && text.contains("额外恢复") {
            (A::ExtraHeal, &["hp_ratio", "value"])
        } else if text.contains("法术抗性") && text.contains("几率") {
            (A::ResistDown, &["prob", "magic_resistance", "duration"])
        } else if text.contains("其防御力") && text.contains("法术伤害") {
            (A::DefenseMagic, &["atk_scale"])
        } else if text.contains("攻击空中目标时") && text.contains("特殊能力失效") {
            (A::AirSilence, &["atk_scale", "silence"])
        } else if text.contains("生命值在") && text.contains("对其造成的伤害提升") {
            (
                A::HighHpDamage,
                &[
                    "hp_ratio",
                    "pasngr_t_1[enhance].damage_scale",
                    "pasngr_t_1[enhance].duration",
                ],
            )
        } else if text.contains("周围没有其他敌人") {
            (A::IsolatedMagic, &["atk_scale", "range_radius"])
        } else if text.contains("攻击造成") && text.contains("寒冷") {
            (
                A::ColdFragile,
                &["cold", "damage_scale_cold", "damage_scale_freeze"],
            )
        } else if text.contains("神经损伤") && text.contains("周围其他敌人") {
            (
                A::NeuralSplash,
                &["attack@ep_damage_ratio", "ep_damage_ratio", "range_radius"],
            )
        } else if text.contains("普通治疗") && text.contains("最多叠加") {
            (
                A::HealingOverTime,
                &["heal_scale", "duration", "max_stack_cnt"],
            )
        } else {
            return None;
        };
        if keys.iter().any(|k| !bb.contains_key(*k)) {
            return None;
        }
        if matches!(kind,A::Poison|A::RangedPoison){
            if let Some(&cap)=bb.get("max_cnt"){if cap<1.0||cap.fract()!=0.0{return None;}}
            else if text.contains("可叠加"){return None;}
        }
        return Some(Plan::Attachment(Attachment {
            kind,
            bb: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
        }));
    }
    // [STUB DeckBuffTalent/BlockedToggleChecker] First block grants DP and
    // sleeps precisely that enemy. The deck object carries no extra prose.
    if objects.comps.iter().any(|c| c.class == "DeckBuffTalent")
        && text.contains("首次阻挡敌人时")
        && text.contains("沉睡")
    {
        return Some(Plan::BlockSleep {
            cost: bb.get("cost")?.round() as i64,
            duration: Fp::from_data(*bb.get("sleep")?),
        });
    }
    // This path owns the deck-only objects, not mixed deployment/aura talents.
    if !objects
        .comps
        .iter()
        .all(|c| matches!(c.class.as_str(), "DeckBuffTalent" | "EmptyAbility"))
    {
        return None;
    }
    let t = objects.comps.iter().find(|c| c.class == "DeckBuffTalent")?;
    if !(text.contains("编入队伍时") || text.contains("编队中有4名")) {
        return None;
    }
    let opts = &t.opts["_options"];
    let sel = &opts["selector"];
    let mut mods = Vec::new();
    for b in t.buffs.get("_deckBuffs").into_iter().flatten() {
        for &(a, f, v, load) in &b.mods {
            let a = Attr::from_native(a)?;
            let key = match a {
                Attr::Atk => "atk",
                Attr::Def => "def",
                Attr::MaxHp => "max_hp",
                Attr::AttackSpeed => "attack_speed",
                _ => return None,
            };
            let value = if load { *bb.get(key)? } else { v };
            let f = match f {
                0 => FormulaItem::Addition,
                1 => FormulaItem::Multiplier,
                2 => FormulaItem::FinalAddition,
                3 => FormulaItem::FinalScaler,
                _ => return None,
            };
            mods.push((a, f, Fp::from_data(value)));
        }
    }
    Some(Plan::Deck(Deck {
        tag: sel["filterTag"].as_str().unwrap_or("").into(),
        mask: sel["categoryMask"].as_i64()?,
        minimum: opts["minCntToTrig"].as_u64().unwrap_or(0) as usize,
        mods,
        born_sp: Fp::from_data(bb.get("sp").copied().unwrap_or(0.)),
        mana: Fp::from_data(bb.get("mana_init").copied().unwrap_or(0.)),
    }))
}

fn number_after(text: &str, marker: &str) -> Option<f64> {
    text.split_once(marker)?
        .1
        .chars()
        .take_while(|c| c.is_ascii_digit() || matches!(c, '-' | '.'))
        .collect::<String>()
        .parse()
        .ok()
}
impl Plan {
    pub fn belongs_to(&self, mode: &str, group: &str) -> bool {
        matches!(self,Self::Allegiance{mode:m,group:g}if m==mode&&g==group)
    }
}

pub fn bind(plan: &mut Plan, c: &Value, sc: &crate::snapshot::SquadChar) -> Result<(), String> {
    if let Plan::Empty(p) = plan {
        if p.kind == EmptyKind::EliteEnergy {
            let tr = crate::optalent::active_candidate(
                &c["trait"],
                sc.evolve_phase as i64,
                sc.level,
                sc.potential_rank,
            )
            .ok_or("stored energy trait candidate missing")?;
            p.charge_cap = *blackboard(&tr["blackboard"])
                .get("times")
                .ok_or("stored energy trait times missing")? as u32;
        }
    }
    if let Plan::Map(p) = plan {
        if p.kind == MapKind::StoredSarkaz {
            let tr = crate::optalent::active_candidate(
                &c["trait"],
                sc.evolve_phase as i64,
                sc.level,
                sc.potential_rank,
            )
            .ok_or("stored energy trait candidate missing")?;
            let board = blackboard(&tr["blackboard"]);
            p.charge_cap = *board
                .get("times")
                .ok_or("stored energy trait times missing")? as u32;
        }
    }
    Ok(())
}

/// [STUB DeckBuffTalent] The selector counts the whole selected squad, including
/// cards still in hand. Attribute values are folded once into the card template;
/// the usual deployment producer uses those same values without a second buff.
pub fn apply_deck(ops: &mut [crate::data::OperatorTemplate], chars: &Value) {
    let source = ops.to_vec();
    for o in &source {
        for plan in &o.misc_talents {
            let Plan::Deck(p) = plan else { continue };
            // mana_init is already consumed by skill_other_modes::bind and
            // its ordinary mana deployment/persistence path. Do not add SP.
            let selected: Vec<usize> = source
                .iter()
                .enumerate()
                .filter(|(_, q)| {
                    let c = &chars[&q.char_id];
                    let category = match q.profession.as_str() {
                        "PIONEER" => 512,
                        "WARRIOR" => 1,
                        "TANK" => 4,
                        "SNIPER" => 2,
                        "CASTER" => 8,
                        "MEDIC" => 16,
                        "SUPPORT" => 32,
                        "SPECIAL" => 64,
                        _ => 0,
                    };
                    category & p.mask != 0
                        && (p.tag.is_empty()
                            || c["teamId"].as_str() == Some(&p.tag)
                            || c["groupId"].as_str() == Some(&p.tag)
                            || c["nationId"].as_str() == Some(&p.tag))
                })
                .map(|(i, _)| i)
                .collect();
            if selected.len() < p.minimum {
                continue;
            }
            for i in selected {
                let q = &mut ops[i];
                for &(a, f, v) in &p.mods {
                    let field = match a {
                        Attr::MaxHp => &mut q.max_hp,
                        Attr::Atk => &mut q.atk,
                        Attr::Def => &mut q.def,
                        Attr::AttackSpeed => &mut q.attack_speed,
                        _ => unreachable!(),
                    };
                    *field = match f {
                        FormulaItem::Addition | FormulaItem::FinalAddition => *field + v,
                        FormulaItem::Multiplier => {
                            *field
                                + match a {
                                    Attr::MaxHp => source[i].max_hp,
                                    Attr::Atk => source[i].atk,
                                    Attr::Def => source[i].def,
                                    Attr::AttackSpeed => source[i].attack_speed,
                                    _ => unreachable!(),
                                }
                                .mul(v)
                        }
                        FormulaItem::FinalScaler => field.mul(v),
                        _ => unreachable!("deck modifier item"),
                    };
                }
                q.talent_born_sp += p.born_sp;
            }
        }
    }
}

/// thorns_t_1 / thorns_e_002_t / thorns_e_003_t pick `damage[ranged]` behind
/// IfTarget(BUFF_OWNER, `_checkApplyWay`, `_applyWay` RANGED):
/// IfTarget.Execute passes when `(_applyWay & entity.applyWay) ==
/// _applyWay`. ApplyWay: NONE 0, MELEE 1 (MeleeAttack.get_applyWay
///  returns 1), RANGED 2, ALL 3.
pub(crate) fn checks_ranged_apply_way(apply_way: i64) -> bool {
    apply_way & 2 == 2
}
