//! [STUB ActiveBuffAbility] Literal shields, concealment and on-hit control.
use crate::{fp::Fp, skill::{blackboard, render}};
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub shield: bool,
    pub magical_dodge: Fp,
    pub invisible: bool,
    pub camouflage_start: Fp,
    pub camouflage_kill: Fp,
    pub stun: Fp,
    pub stun_probability: Fp,
    pub hp_ceiling: Option<Fp>,
    pub duration: Option<Fp>,
    /// Authored skill attack timing for prose that explicitly increases windup.
    pub longer_windup: bool,
    pub timing: Option<crate::attack_timing::Timing>,
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let b=blackboard(&lv["blackboard"]);
    let (t,_,missing)=render(lv["description"].as_str()?,&b);
    if !missing.is_empty(){return None;}
    // [STUB ActiveBuffAbility] Accept complete literal clauses only; a stun
    // fragment must never hide a separate explosion, summon or other effect.
    let t=t.replace("\\n","\n");
    if !t.split(['，','；','。','\n']).all(|c| {
        let c=c.trim();
        c.is_empty() || c.starts_with("攻击力+") || c.starts_with("防御力+")
            || c.starts_with("攻击速度+") || c.starts_with("攻击范围向前延伸")
            || c=="攻击间隔增大" || c=="攻击间隔略微增大" || c=="攻击前摇和攻击间隔增大"
            || c.starts_with("每次攻击对最多") && c.ends_with("个敌人造成法术伤害")
            || c.starts_with("每次攻击有") && c.contains("几率使目标晕眩")
            || c.starts_with("并有") && c.contains("概率使命中目标晕眩")
            || c.starts_with("击中目标时使其停顿") || c.starts_with("另外还有") && c.contains("几率使其晕眩")
            || c.starts_with("使命中目标晕眩") || c.starts_with("持续时间结束后") && c.contains("晕眩")
            || c.starts_with("并获得") && c.ends_with("的法术闪避")
            || c=="进入隐匿状态" || c.starts_with("获得") && c.ends_with("秒迷彩")
            || c.starts_with("技能期间击倒敌人后获得") && c.ends_with("秒迷彩")
            || c.starts_with("但普通攻击不再以生命值高于80%") && c.ends_with("敌人作为目标")
            || c=="抵挡下一次伤害" || c.starts_with('在') && c.contains("秒内防御力+")
            || c=="技能自动开启" || c=="持续时间无限"
    }) {return None;}
    let mut p=Plan::default();
    if t.starts_with("抵挡下一次伤害") {
        p.shield=true;
        p.duration=Some(Fp::from_data(*b.get("duration")?));
    } else if t.contains("并获得") && t.contains("的法术闪避") {
        p.magical_dodge=Fp::from_data(*b.get("prob")?);
    } else if t.ends_with("进入隐匿状态") {
        p.invisible=true;
    } else if t.contains("技能期间击倒敌人后获得") && t.contains("迷彩") {
        p.camouflage_start=Fp::from_data(*b.get("lunacu_s_2[start_cam].start_cam_duration")?);
        p.camouflage_kill=Fp::from_data(*b.get("lunacu_s_2[cam].cam_duration")?);
    } else if t.contains("晕眩") && (t.contains("几率使") || t.contains("概率使") || t.contains("使命中目标")) {
        p.stun=Fp::from_data(*b.get("attack@stun")?);
        p.stun_probability=Fp::from_data(b.get("attack@buff_prob").or_else(||b.get("attack@prob")).copied().unwrap_or(1.0));
    } else if t.contains("不再以生命值高于80%的敌人作为目标") {
        p.hp_ceiling=Some(Fp::from_data(0.8));
    } else {return None;}
    p.longer_windup=t.contains("攻击前摇") && (t.contains("增大")||t.contains("延长"));
    Some(p)
}
/// [STUB AbstractAnimatedAbility] The skill description asks for a longer
/// attack windup; the authored mode supplies its animation attack-event time.
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,_c:&Value,sc:&crate::snapshot::SquadChar){
    let Some(base)=skill.prefab.as_mut().and_then(|p|std::sync::Arc::make_mut(p).active_buff_text.as_mut())else{return;};
    let Some(p)=std::sync::Arc::make_mut(base).lp_core.as_mut().filter(|p|p.longer_windup)else{return;};
    let mode=format!("S{}",sc.skill_index+1);
    // These modes use the same front/back record; no fitted timing constant.
    p.timing=Some(crate::attack_timing::compile(crate::attack_timing::lookup(&sc.char_id,&mode,"Attack"),false)
        .expect("longer-windup skill requires its authored attack timing"));
}
#[cfg(all(test, feature = "repo-tests"))] mod tests {
    #[test] fn independent_compound_clause_is_not_dropped() {
        assert!(super::compile(&serde_json::json!({"description":"攻击力+20%，每次攻击有50%几率使目标晕眩1秒，生成一个未知装置","blackboard":[{"key":"attack@stun","value":1},{"key":"attack@buff_prob","value":0.5}]})).is_none());
    }

    #[test] fn longer_windup_uses_the_authored_skill_attack_event() {
        let lv=serde_json::json!({"description":"攻击前摇和攻击间隔增大，使命中目标晕眩1秒","blackboard":[{"key":"attack@stun","value":1.0}]});
        assert!(super::compile(&lv).unwrap().longer_windup);
        let baseline=crate::attack_timing::compile(crate::attack_timing::lookup("char_215_mantic","Default","Attack"),false).unwrap();
        let skill=crate::attack_timing::compile(crate::attack_timing::lookup("char_215_mantic","S2","Attack"),false).unwrap();
        assert!(skill.times(crate::fp::Fp::from_int(5)).1>baseline.times(crate::fp::Fp::from_int(5)).1);
    }
    #[test] fn shield_requires_its_literal_duration() {
        assert!(super::compile(&serde_json::json!({"description":"抵挡下一次伤害，在8秒内防御力+50%","blackboard":[]})).is_none());
    }
}
