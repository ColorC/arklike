//! [STUB ] Literal attack traits, selected by complete description.
//! Blackboard operands come from the active elite/potential candidate; no character IDs.
use crate::{fp::Fp, skill::blackboard};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fortress,
    LowestDef,
    Heaviest,
    Instructor,
    Lord,
    Blocked,
    Push,
    Ambusher,
    Pull,
    Boomerang,
    SplashHalf,
    Aftershock,
    Magazine,
    Scatter,
    Chain,
    Elemental,
    ElementInjury,
    Charge,
    Slow,
    ArtsArea,
    PhysicalArea,
    LineArea,
    Double,
    Close,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub reload_extra:u32,
    pub kind: Kind,
    pub scale: Fp,
    pub radius: Fp,
    pub delay: Fp,
    pub projectile_speed: Fp,
    pub slow: Fp,
    pub count: u32,
    /// Charge: the trait blackboard "merge_cnt" (veen's
    /// MergeableChargeRangeAttack, mystic_charge.rs), 0 without it.
    pub merge: u32,
}

pub fn compile(ch: &Value, phase: i64, level: i64, potential: i64) -> Option<Plan> {
    use Kind::*;
    // Compound summon traits reuse these same attack primitives, with their
    // deployment/lifecycle clauses owned by trait_summon.

    let full = crate::optalent::trait_text(ch);
    let bb = crate::optalent::active_candidate(&ch["trait"], phase, level, potential)
        .map(|c| blackboard(&c["blackboard"])).unwrap_or_default();
    let num=|n:f64|format!("{n:.4}").trim_end_matches('0').trim_end_matches('.').to_string();
    // [STUB UpdateAtkScaleByTraitData/ChainAttack/Aftershock] A complete
    // upgraded sentence selects the same ordinary attack host with new operands.
    let kind = if bb.get("atk_scale").is_some_and(|s|full==format!("攻击范围内的所有敌人，对自己前方一横排的敌人攻击力提升至{}%",num(*s*100.0))) { Scatter }
    else if bb.get("atk_scale").is_some_and(|v|full==format!("可以攻击到较远敌人，攻击自身未阻挡的敌人时攻击力提升至{}%",num(v*100.0))){ Instructor }
    else if bb.get("times").is_some_and(|v|*v>=1.0&&v.fract()==0.0&&full==format!("攻击造成法术伤害，在找不到攻击目标时可以将攻击能量储存起来之后一齐发射（最多{}个）",num(*v))){ Charge }
    // veen: the text counts merged balls (times / merge_cnt); the group's
    // max is still "times" (AbilityChargeableGroup.DoSetData f70060).
    else if bb.get("times").zip(bb.get("merge_cnt")).is_some_and(|(v,m)|*v>=1.0&&v.fract()==0.0&&*m>=1.0&&m.fract()==0.0&&(v/m).fract()==0.0&&full==format!("攻击造成法术伤害，在找不到攻击目标时可以将攻击能量储存起来之后一齐发射（最多{}个）",num(v/m))){ Charge }
    else if bb.get("attack@max_target").or_else(||bb.get("attack@chain.max_target")).is_some_and(|v|{
        bb.get("attack@chain.atk_scale").is_some_and(|scale| *v>=1.0&&v.fract()==0.0&&*scale>=0.0&&*scale<=1.0&&
            (full==format!("攻击造成法术伤害，且会在{}个敌人间跳跃，每次跳跃伤害不再降低并造成短暂的停顿",num(*v))&&*scale==1.0
            ||full==format!("攻击造成法术伤害，且会在{}个敌人间跳跃，每次跳跃伤害降低{}%并造成一定时间停顿",num(*v),num((1.0-scale)*100.0))))
    }){ Chain }
    else if bb.get("attack@chain.max_target").is_some_and(|n|full==format!("攻击造成法术伤害，且会在{}个敌人间跳跃，每次跳跃伤害不再降低并造成短暂的停顿",num(*n)))
        && bb.get("attack@chain.atk_scale")==Some(&1.0) { Chain }
    // [STUB UpdateAtkScaleByTraitData] Magazine traits retain their authored
    // capacity and reload lifecycle when equipment changes the attack scale.
    else if bb.get("atk_scale").zip(bb.get("value")).is_some_and(|(scale,count)|
        *scale>0. && *count>=1. && count.fract()==0. && full==format!("攻击时需要消耗子弹且攻击力提升至{}%，不攻击时会缓慢地装填子弹（最多{}发）",num(scale*100.),num(*count))){Magazine}
    else if bb.get("prob").is_some_and(|p|(0.0..=1.0).contains(p)&&full==format!("对攻击范围内所有敌人造成伤害\n拥有{}%的物理和法术闪避且不容易成为敌人的攻击目标",num(p*100.0))){Ambusher}
    else if full=="攻击对小范围的地面敌人造成三次物理伤害（后两次为余震，伤害降低至攻击力的50％）"
        && (bb.get("attack@enable_third_attack")==Some(&1.0)||bb.get("attack@times")==Some(&3.0))
        && bb.get("attack@append_atk_scale")==Some(&0.5) { Aftershock }
    else { match full.as_str() {
        "不阻挡敌人时优先远程群体物理攻击" => Fortress,
        "优先攻击攻击范围内防御力最低的敌方单位" => LowestDef,
        "优先攻击重量最重的敌人" => Heaviest,
        "可以攻击到较远敌人，攻击自身未阻挡的敌人时攻击力提升至120%" => {
            Instructor
        }
        "可以进行远程攻击，但此时攻击力降低至80%" => Lord,
        "同时攻击阻挡的所有敌人" => Blocked,
        "同时攻击阻挡的所有敌人\n可以放置于远程位" => Push,
        "对攻击范围内所有敌人造成伤害\n拥有50%的物理和法术闪避且不容易成为敌人的攻击目标" => {
            Ambusher
        }
        "技能可以使敌人产生位移\n可以放置于远程位" => Pull,
        "持有回旋投射物时才能够攻击（投射物需要时间回收）" => Boomerang,
        "攻击使目标周围的其他敌人受到相当于攻击力50%的群体物理伤害" => {
            SplashHalf
        }
        "攻击对小范围的地面敌人造成两次物理伤害（第二次为余震，伤害降低至攻击力的一半）"
        | "攻击对小范围的地面敌人造成两次物理伤害（第二次为余震，伤害降低至攻击力的一半），且不受部署数量限制，但再部署时间极长" =>
        {
            Aftershock
        }
        "攻击时需要消耗子弹且攻击力提升至120%，不攻击时会缓慢地装填子弹（最多8发）" => Magazine,
        "攻击范围内的所有敌人，对自己前方一横排的敌人攻击力提升至150%" => {
            Scatter
        }
        "攻击造成法术伤害，且会在3个敌人间跳跃，每次跳跃伤害降低15%并造成短暂停顿" => Chain,
        "攻击造成法术伤害，可以造成元素伤害" => Elemental,
        "攻击造成法术伤害，可以造成元素损伤" | "攻击造成法术伤害，可以造成元素损伤，且不受部署数量限制，但再部署时间极长" => ElementInjury,
        "攻击造成法术伤害，在找不到攻击目标时可以将攻击能量储存起来之后一齐发射（最多3个）" => {
            Charge
        }
        // [STUB UpdateSluggishByTraitData] The upgraded adjective keeps
        // the same hit host; its duration is the selected trait blackboard.
        "攻击造成法术伤害，并对敌人造成短暂的停顿"
        | "攻击造成法术伤害，并对敌人造成较长的停顿" => Slow,
        "攻击造成群体法术伤害" => ArtsArea,
        "攻击造成群体物理伤害" => PhysicalArea,
        "攻击造成超远距离的群体法术伤害" => LineArea,
        "普通攻击连续造成两次伤害" => Double,
        "高精度的近距离射击" => Close,
        _ => {
            return None;
        }
    }};
    let v = |k: &str, fallback: f64| Fp::from_data(bb.get(k).copied().unwrap_or(fallback));
    // Unspecified splash radius uses one tile; short slow uses the game's
    // sluggish duration board. Loading cadence uses base attack time at runtime.
    Some(Plan {
        reload_extra:if kind==Magazine{bb.get("extra_add").copied().unwrap_or(0.0)as u32}else{0},
        kind,
        scale: match kind {
            Ambusher => v("prob",0.5),
            Instructor | Magazine => v("atk_scale", 1.2),
            Lord => v("atk_scale", 0.8),
            Scatter => v("atk_scale", 1.5),
            Chain => v("attack@chain.atk_scale",0.85),
            SplashHalf => v("attack@atk_scale_2", 0.5),
            Aftershock => v("attack@append_atk_scale", 0.5),
            _ => Fp::ONE,
        },
        radius: v("attack@ability_range_radius", 1.0),
        delay: Fp::from_data(0.5),
        projectile_speed: Fp::from_int(5),
        slow: match kind {
            Chain => v("attack@sluggish", 0.5),
            Slow => v("sluggish", 0.8),
            _ => Fp::ZERO,
        },
        count: match kind {
            Chain => v("attack@max_target", bb.get("attack@chain.max_target").copied().unwrap_or(3.0)).floor_int() as u32,
            Aftershock => if (bb.get("attack@enable_third_attack")==Some(&1.0)||bb.get("attack@times")==Some(&3.0)) {3}else{2},
            Magazine => v("value", 8.0).floor_int() as u32,
            Charge => v("times", 3.0).floor_int() as u32,
            _ => 1,
        },
        merge: if kind == Charge { bb.get("merge_cnt").map_or(0, |m| *m as u32) } else { 0 },
    })
}

pub fn covered(ch: &Value) -> bool {
    // Coverage is whole-sentence only. Compound summon clauses remain owned
    // by that module even though their attack primitive compiles here.
    let t = crate::optalent::trait_text(ch);
    compile(ch, 2, 90, 5).is_some() && !t.contains("不受部署数量限制")
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn whole_sentence_and_active_blackboard_are_required() {
        let ch = serde_json::json!({"description":"攻击时需要消耗子弹且攻击力提升至120%，不攻击时会缓慢地装填子弹（最多8发）","trait":{"candidates":[
            {"unlockCondition":{"phase":0,"level":1},"requiredPotentialRank":0,"blackboard":[{"key":"value","value":4},{"key":"atk_scale","value":1.2}]},
            {"unlockCondition":{"phase":2,"level":1},"requiredPotentialRank":0,"blackboard":[{"key":"value","value":8},{"key":"atk_scale","value":1.2}]}]}});
        assert_eq!(compile(&ch, 0, 1, 0).unwrap().count, 4);
        assert_eq!(compile(&ch, 2, 1, 0).unwrap().count, 8);
        assert!(compile(
            &serde_json::json!({"description":"不认识的攻击效果"}),
            2,
            1,
            0
        )
        .is_none());
    }
}
