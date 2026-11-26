//! [STUB CharacterTrait] Literal summon/deployment traits. Table attributes
//! retain redeploy durations, range, damage type and block count.
use crate::{fp::Fp, skill::blackboard};
use serde_json::Value;

/// [STUB FunnelTrait/MultiFunnelExtraActiveCntAbility] The trait operates
/// one floating unit. Parent child-action arrays are available slots; only
/// the explicit talent/skill increment activates additional units.
pub(crate) const BASE_FLOATING_UNIT_COUNT: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Deploy,
    Agent,
    Doll,
    Funnel,
    Skywalker,
    Skybreaker,
    Trigger,
    Trap,
    Tactical,
    Alchemy,
    Summoner,
    Soul,
    Device,
    Deck,
    Aftershock,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub slotless: bool,
    pub no_attack: bool,
    pub regen: Fp,
    pub duration: Fp,
    pub doll_atk: Fp,
    pub doll_max_hp: Fp,
    pub init: Fp,
    pub delta: Fp,
    pub max: Fp,
    pub stacks: u32,
    pub reinforcement_scale: Fp,
    pub aftershock_scale: Fp,
}
pub fn compile(c: &Value, phase: i64, level: i64, potential: i64) -> Option<Plan> {
    let text = crate::optalent::trait_text(c);
    let bb = crate::optalent::active_candidate(&c["trait"], phase, level, potential)
        .map(|t| blackboard(&t["blackboard"]))
        .unwrap_or_default();
    let slotless = text.contains("不受部署数量限制");
    let kind = if text.starts_with("受到致命伤时不撤退") { Kind::Doll }
        else if text.starts_with("操作浮游单元") { Kind::Funnel }
        else if text == "再部署时间减少，可使用远程攻击" { Kind::Agent }
        else if text == "起飞后能够阻挡2个飞行敌人" { Kind::Skywalker }
        else if text == "部署后起飞，起飞后只攻击空中敌人；技能开启时降落且攻击造成群体物理伤害" { Kind::Skybreaker }
        else if ["可以在攻击范围内选择一次战术点来召唤援军，自身攻击援军阻挡的敌人时攻击力提升至150%", "可以在攻击范围内选择一次战术点来召唤援军，自身攻击援军阻挡的敌人时攻击力提升至150%；不受部署数量限制，但再部署时间极长"].contains(&text.as_str()) || bb.get("atk_scale").is_some_and(|s|{
            // [STUB TacticalPointTrait] The upgraded text keeps the same
            // tactical-point producer and supplies its actual attack scale.
            let percent=format!("{:.4}",s*100.0).trim_end_matches('0').trim_end_matches('.').to_string();
            text==format!("可以在攻击范围内选择一次战术点来召唤援军，援军阻挡的敌人更容易受到我方的攻击，自身攻击援军阻挡的敌人时攻击力提升至{percent}%")
        }) { Kind::Tactical }
        else if text == "可以使用触发型效果协助作战" { Kind::Trigger }
        else if text == "可以使用陷阱来协助作战，但陷阱无法放置于敌人已在的格子中" { Kind::Trap }
        else if text == "可以投掷炼金单元协助作战" { Kind::Alchemy }
        else if text == "攻击造成法术伤害\n可以使用召唤物协助作战" { Kind::Summoner }
        else if text == "攻击造成法术伤害，可以通过击倒敌人生成召唤物，可攻击到自身召唤物阻挡的敌人"
            || bb.get("atk_scale").filter(|s|s.is_finite()&&**s>0.0).is_some_and(|s| {
                // [STUB NecromancerTrait] Preserve the real corpse producer
                // and blocker-range selector while upgrading their ATK input.
                let percent=format!("{:.4}",s*100.0).trim_end_matches('0').trim_end_matches('.').to_string();
                text==format!("攻击造成法术伤害，可以通过击倒敌人生成召唤物，可攻击到自身召唤物阻挡的敌人且攻击力提升至{percent}%")
            }) { Kind::Soul }
        else if text == "能够阻挡两个敌人，使用<支援装置>协助作战" { Kind::Device }
        else if text == "能够阻挡两个敌人，可以支援待部署区的我方单位" { Kind::Deck }
        else if text == "攻击对小范围的地面敌人造成两次物理伤害（第二次为余震，伤害降低至攻击力的一半），且不受部署数量限制，但再部署时间极长" {Kind::Aftershock}
        else if slotless && ["不攻击，持续恢复范围内所有友军生命（每秒恢复相当于自身攻击力10%的生命），自身不受鼓舞影响", "不进行攻击", "优先攻击空中单位", "恢复友方单位生命", "攻击造成法术伤害", "攻击造成法术伤害，可以造成元素损伤", "能够阻挡一个敌人", "能够阻挡三个敌人", "能够阻挡两个敌人"].iter().any(|base|text==format!("{base}，且不受部署数量限制，但再部署时间极长")) { Kind::Deploy }
        else { return None };
    if kind == Kind::Funnel
        && [
            "init_atk_scale",
            "delta_atk_scale",
            "max_atk_scale",
            "max_stack_cnt",
        ]
        .iter()
        .any(|k| !bb.contains_key(*k))
    {
        return None;
    }
    Some(Plan {
        kind,
        slotless,
        no_attack: text.starts_with("不攻击") || text.starts_with("不进行攻击"),
        regen: Fp::from_data(bb.get("atk_to_hp_recovery_ratio").copied().unwrap_or(0.0)),
        duration: Fp::from_data(bb.get("duration").copied().unwrap_or(20.0)),
        // [STUB Stand/PassiveBuffAbility] The selected trait retains the
        // native Stand ATK/MaxHp MULTIPLIER values, alongside its lifetime.
        doll_atk: Fp::from_data(bb.get("atk").copied().unwrap_or(0.0)),
        doll_max_hp: Fp::from_data(bb.get("max_hp").copied().unwrap_or(0.0)),
        init: Fp::from_data(bb.get("init_atk_scale").copied().unwrap_or(0.0)),
        delta: Fp::from_data(bb.get("delta_atk_scale").copied().unwrap_or(0.0)),
        max: Fp::from_data(bb.get("max_atk_scale").copied().unwrap_or(0.0)),
        stacks: bb.get("max_stack_cnt").copied().unwrap_or(0.0) as u32,
        reinforcement_scale: Fp::from_data(bb.get("atk_scale").copied().unwrap_or(if kind==Kind::Soul {1.0}else{1.5})),
        aftershock_scale: Fp::from_data(bb.get("attack@append_atk_scale").copied().unwrap_or(0.5)),
    })
}

/// The same compiler guards static classification and the ordinary template.
pub fn covered(c: &Value) -> bool {
    compile(c, 2, 90, 5).is_some()
}

/// Compound deployment clauses retain the same underlying attack/heal trait.
/// Only this module's complete descriptions may enter the shared base compiler.
pub(crate) fn deployment_base(c: &Value) -> Option<Value> {
    if !covered(c) {
        return None;
    }
    let text = crate::optalent::trait_text(c);
    let base = text
        .strip_suffix("，且不受部署数量限制，但再部署时间极长")
        .or_else(|| text.strip_suffix("；不受部署数量限制，但再部署时间极长"))?;
    let mut ch = c.clone();
    ch["description"] = Value::String(base.into());
    Some(ch)
}
