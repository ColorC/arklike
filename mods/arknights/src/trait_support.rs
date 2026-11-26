//! [STUB /Heal] Literal support traits from character text
//! and the active (elite/level/potential) trait blackboard, independent of skills.
use crate::{fp::Fp, optalent, skill::blackboard};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Musha,
    Bard,
    Ring,
    Chain,
    Watchman,
    ElementHeal,
    Guardian,
    FarHeal,
    Blessing,
    Incantation,
    Unhealable,
    Reaper,
    Merchant,
    Duelist,
    Mercenary,
    Bearer,
    BearerCamouflage,
    RangedBlock,
    ElementBlock,
    Geek,
    Liberator,
    Phalanx,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub value: Fp,
    pub targets: usize,
    pub jump_grids: Vec<(i32, i32)>,
    pub interval: Fp,
    pub ramp_seconds:Fp,
    pub idle_resistance:Fp,
}

pub fn compile(ch: &Value, phase: i64, level: i64, potential: i64) -> Option<Plan> {
    let text = optalent::trait_text(ch);
    let cand = optalent::active_candidate(&ch["trait"], phase, level, potential);
    let bb = cand
        .map(|c| blackboard(&c["blackboard"]))
        .unwrap_or_default();
    let v = |k: &str| {
        bb.get(k)
            .filter(|v| v.is_finite())
            .copied()
            .map(Fp::from_data)
    };
    let num=|n:Fp|format!("{:.4}",n.to_f64()).trim_end_matches('0').trim_end_matches('.').to_string();
    use Kind::*;
    let (kind, value, targets) = if text == "不成为其他角色的治疗目标，每次攻击到敌人后回复自身70生命" {
        (Musha, v("value")?, 1)
    } else if text == "不攻击，持续恢复范围内所有友军生命（每秒恢复相当于自身攻击力10%的生命），自身不受鼓舞影响" {
        (Bard, v("attack@atk_to_hp_recovery_ratio").or_else(||v("atk_to_hp_recovery_ratio"))?, usize::MAX)
    } else if text == "同时恢复三个友方单位的生命" { (Ring, Fp::ONE, 3)
    } else if v("attack@chain.max_target").zip(v("attack@chain.atk_scale")).is_some_and(|(count,scale)|
        count>=Fp::ONE && count.raw()%Fp::ONE.raw()==0 && scale>=Fp::ZERO && scale<=Fp::ONE
        && text==format!("恢复友方单位生命，且会在{}个友方单位间跳跃，每次跳跃治疗量降低{}%",num(count),num((Fp::ONE-scale).mul(Fp::from_int(100))))) {
        // [STUB ChainHeal] The selected trait owns both count and per-jump
        // multiplier, including module upgrades from 25% to 15% decay.
        (Chain, v("attack@chain.atk_scale")?, v("attack@chain.max_target")?.floor_int() as usize)
    } else if text == "恢复友方单位生命，并且可以起飞" { (Watchman, Fp::ONE, 1)
    } else if v("ep_heal_ratio").is_some_and(|ratio|text==format!("恢复友方单位生命，并回复相当于攻击力{}%的元素损伤（可以回复未受伤友方单位的元素损伤）",num(ratio.mul(Fp::from_int(100))))) {
        (ElementHeal, v("ep_heal_ratio")?, 1)
    } else if text == "技能可以治疗友方单位" { (Guardian, Fp::ONE, 1)
    } else if text == "拥有较大治疗范围，治疗较远目标时治疗量不再降低" && v("heal_scale")==Some(Fp::ONE) { (FarHeal,Fp::ONE,1)
    } else if text == "拥有较大治疗范围，但在治疗较远目标时治疗量变为80%" { (FarHeal, v("heal_scale")?, 1)
    } else if v("attack@max_target").is_some_and(|count|count==Fp::from_int(2))
        && v("heal_scale")==Some(Fp::from_data(0.75))
        && text=="攻击对2个目标造成法术伤害，技能开启后改为治疗2个友方单位（治疗量相当于75%攻击力）" {
        // [STUB ModifyCharacterSkillAbilityBlackboard] Both halves of the
        // upgraded trait retain their authored count and ordinary selectors.
        (Blessing,v("heal_scale")?,2)
    } else if text == "攻击造成法术伤害，技能开启后改为治疗友方单位（治疗量相当于75%攻击力）" { (Blessing, v("heal_scale")?, 1)
    } else if text == "攻击造成法术伤害，技能开启后改为治疗友方单位（治疗量相当于76%攻击力）" {
        // Text explicitly says 76%; this asset's generic board still says.75.
        (Blessing, Fp::from_data(0.76), 1)
    } else if v("scale").is_some_and(|ratio|text==format!("攻击造成法术伤害，攻击敌人时为攻击范围内一名友方干员治疗相当于{}%伤害的生命值",num(ratio.mul(Fp::from_int(100))))) { (Incantation, v("scale")?, 1)
    } else if text == "无法被友方角色治疗" { (Unhealable, Fp::ZERO, 1)
    } else if v("value").is_some_and(|amount|text==format!("无法被友方角色治疗，攻击造成群体伤害，每攻击到一个敌人回复自身{}生命，最大生效数等于阻挡数",num(amount))) { (Reaper, v("value")?, usize::MAX)
    // [STUB PassiveBuffAbility/Merchant] Match the selected trait payment
    // prose to its interval/cost board, including DATA_ONLY cost upgrades.
    } else if v("interval").zip(v("cost")).is_some_and(|(interval,cost)|
        interval>Fp::ZERO && cost<Fp::ZERO
        && text==format!("再部署时间减少，撤退时不返还部署费用，在场时每{}秒消耗{}点部署费用（不足时自动撤退）",num(interval),num(-cost)))
    { (Merchant,v("cost")?,1)
    } else if text == "缓慢回复技力，只有阻挡敌人时恢复技力回复速度" && v("sp_recover_ratio")==Some(Fp::from_data(-0.8)) { (Duelist,Fp::from_data(0.2),1)
    } else if text == "只有阻挡敌人时才能够回复技力" { (Duelist,Fp::ZERO,1)
    } else if text == "可消耗部署费用来强化作战能力" { (Mercenary,Fp::ZERO,1)
    } else if text == "技能发动期间阻挡数变为0" { (Bearer,Fp::ZERO,1)
    // [STUB PassiveBuffAbility] The module adds camouflage for exactly the
    // same skill window as the Bearer's ordinary zero-block state.
    } else if text == "技能发动期间阻挡数变为0，但获得迷彩" { (BearerCamouflage,Fp::ZERO,1)
    } else if text == "能够阻挡三个敌人，可以进行远程攻击" { (RangedBlock,Fp::from_int(3),1)
    } else if text == "能够阻挡三个敌人，可以造成元素损伤" { (ElementBlock,Fp::from_int(3),1)
    } else if text == "能够阻挡两个敌人，可以造成元素伤害" { (ElementBlock,Fp::from_int(2),1)
    } else if text == "自身生命会不断流失" { (Geek,v("hp_ratio")?,1)
    } else if text == "通常不攻击且阻挡数为0，技能未开启时40秒内攻击力逐渐提升至+200%，技能结束时重置攻击力" { (Liberator,v("atk")?,1)
    } else if text == "通常时不攻击且防御力和法术抗性大幅度提升，技能开启时攻击造成群体法术伤害" { (Phalanx,v("def")?,usize::MAX)
    } else { return None; };
    Some(Plan {
        kind,
        value,
        targets,
        jump_grids: vec![],
        interval: if kind==Merchant {v("interval")?}else{Fp::ONE},
        ramp_seconds: if kind==Liberator {v("max_stack_cnt")?}else{Fp::ZERO},
        idle_resistance: if kind==Phalanx {v("magic_resistance")?}else{Fp::ZERO},
    })
}

pub fn covered(ch: &Value) -> bool {
    compile(ch, 2, i64::MAX, 5).is_some()
}
