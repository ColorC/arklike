//! [STUB Talent/DeckBuffTalent/GlobalAuraAbility/SkillSyncedTalent]
//! Selected equipment text feeds shared attribute, aura and event hosts.
use crate::{attributes::{Attr,FormulaItem}, data::GameData, fp::Fp, opcomp::TalentObjs, skill::{blackboard,render}, snapshot::SquadChar};
use serde_json::Value;
use std::collections::{BTreeMap,BTreeSet};
pub type Mods=Vec<(Attr,FormulaItem,Fp)>;

#[derive(Clone,Debug)]
pub enum Kind {
    Wave54Sandbox(crate::module_runtime_wave54_sandbox::Kind),
    Wave54Remaining(crate::module_runtime_wave54_remaining::Kind),
    Wave54Rosmon(crate::module_runtime_wave54_rosmon::Kind),
    Wave54Phoenix(crate::module_runtime_wave54_phoenix::Kind),
    Wave54Shadow(crate::module_runtime_wave54_shadow::Kind),
    Wave54Irene(crate::module_runtime_wave54_irene::Kind),
    Wave54Goal(crate::module_runtime_wave54_goal::Kind),
    Wave54Modes(crate::module_runtime_wave54_modes::Kind),
    Wave54(crate::module_runtime_wave54::Kind),
    Wave53(crate::module_runtime_wave53_talents::Kind),
    RuntimeNext(crate::module_runtime_effects::Kind),
    Wave48C(crate::equipment_wave48_c::Kind),
    Wave48B(crate::equipment_wave48_b::Kind),
    Wave48A(crate::equipment_wave48_a::Kind),
    Wave47(crate::equipment_wave47::Kind),
    Next(crate::equipment_next::Kind),
    Wave46(crate::equipment_wave46::Kind),
    StageRemaining(crate::equipment_stage_remaining::Plan),
    NativeConditions(crate::equipment_native_conditions_remaining::Kind),
    DeckMisc(crate::equipment_native_deck_misc::Plan),
    RankSp { mask:u8, value:Fp },
    Stats { mods:Mods, own_extra:Mods, squad:bool, range:bool, double_skill:bool, skill_regen:Fp, source_regen:Fp, delay:Fp, resist:bool },
    SelfStats { permanent:Mods, active:Mods },
    SpAura { base:Fp, inside:Fp, own:Fp },
    HealSp { normal:Fp, group:Fp },
    SkillRecovery { regen:Fp, start:Fp, melee_evade:f64 },
    ConditionalRegen { value:Fp, below:Fp, unblocked:bool },
    RandomSelf { choices:Vec<Mods> },
    SkillChoice { speed:Fp, attack:Fp, sp:Fp, evade:f64 },
    NearbyDeathHp { value:Fp, max:u32 },
    AllyCountSpeed { speed:Fp, stars:u8 },
    KillSpRegen { value:Fp, duration:Fp },
    TimedSp { value:Fp, interval:Fp, chance:f64, extra:Fp },
    EnemySlow { inside:Fp, outside:Fp },
    BornSp { deck:Fp, own:Fp, first:Fp, owner_born_all:Fp, other_born:Fp },
    KillStats { mods:Mods, max:u32, include_tokens:bool },
    ProfessionDefense { aura:Fp, own:Fp },
    SpareAmmo { own:Fp, sniper:Fp, ranged:Fp },
    DeckStats { mods:Mods, sp:Fp },
    DeckFirstSkill { sp:Fp, speed:Fp },
    Extension(crate::equipment_talent_extensions::Kind),
    Damage(crate::equipment_talent_damage::Kind),
    Lifecycle(crate::equipment_talent_lifecycle::Kind),
    Native(crate::equipment_native_helpers::Kind),
}
#[derive(Clone,Debug)]
pub struct Plan {
    pub kind:Kind,
    pub profession:String,
    pub tag:String,
    pub members:BTreeSet<String>,
    pub skill_index:usize,
    pub heal_received:Fp,
    pub range_override:Option<String>,
}
fn f(v:f64)->Fp{Fp::from_data(v)}
fn mul(a:Attr,v:f64)->(Attr,FormulaItem,Fp){(a,FormulaItem::Multiplier,f(v))}
fn add(a:Attr,v:f64)->(Attr,FormulaItem,Fp){(a,FormulaItem::Addition,f(v))}
fn after(text:&str,marker:&str)->Option<f64>{
    text.split_once(marker)?.1.chars().skip_while(|c|*c=='+'||*c==' ').take_while(|c|c.is_ascii_digit()||*c=='.'||*c=='-').collect::<String>().parse().ok()
}
fn suffix(bb:&BTreeMap<String,f64>,end:&str)->Option<f64>{bb.iter().find_map(|(k,v)|k.ends_with(end).then_some(*v))}
fn group(text:&str)->Option<&'static str>{[("深海猎人","abyssal"),("莱茵生命","rhine"),("乌萨斯学生自治团","student"),("谢拉格","kjerag"),("叙拉古","siracusa")].into_iter().find_map(|(cn,key)|text.contains(cn).then_some(key))}
fn profession(text:&str)->Option<&'static str>{[("术师","CASTER"),("重装","TANK"),("先锋","PIONEER"),("近卫","WARRIOR"),("狙击","SNIPER")].into_iter().find_map(|(cn,key)|text.contains(&format!("【{cn}】")).then_some(key))}
fn skill_start_heal(o:&TalentObjs)->bool {
    static RAW:std::sync::OnceLock<BTreeMap<String,Value>>=std::sync::OnceLock::new();
    let raw=RAW.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_templates.json")).expect("equipment templates"));
    o.comps.iter().flat_map(|c|c.buffs.values().flatten()).any(|b|{
        let Some(events)=raw.get(&b.template).and_then(|v|v["eventToActions"].as_object())else{return false;};
        events.len()==1&&events.get("ON_SKILL_START").and_then(Value::as_array).is_some_and(|a|a.len()==1&&a[0]["$type"].as_str().is_some_and(|s|s.split(',').next().unwrap_or("").ends_with("+HealViaMaxHpRatio")))
    })
}
fn skill_choice_object(o:&TalentObjs)->bool{
    o.comps.iter().any(|c|{
        if c.class!="PassiveOneOfBuffAbility"||c.opt_i64("_selectMethod")!=1{return false;}
        let Some(bs)=c.buffs.get("_buffs")else{return false;};
        bs.len()==3&&bs[0].mods.is_empty()&&!bs[1].mods.is_empty()&&!bs[2].mods.is_empty()
            &&bs[1].mods.iter().all(|m|m.0==Attr::Atk.native())
            &&bs[2].mods.iter().all(|m|m.0==Attr::SpRecoveryPerSec.native())
    })
}
fn native_sp_aura(text:&str,bb:&BTreeMap<String,f64>,o:&TalentObjs)->Option<String>{
    if bb.len()!=1||!bb.contains_key("sp_recovery_per_sec")||!o.comps.iter().any(|c|c.class=="GlobalAuraAbility"){return None;}
    let number=format!("{:.4}",bb["sp_recovery_per_sec"]).trim_end_matches('0').trim_end_matches('.').to_string();
    if text==format!("在场时所有友方单位的技力自然回复速度+{number}/秒（同类效果取最高）"){return Some(String::new());}
    for (cn,id)in [("术师","CASTER"),("重装","TANK"),("先锋","PIONEER"),("近卫","WARRIOR"),("狙击","SNIPER"),("医疗","MEDIC"),("辅助","SUPPORT"),("特种","SPECIAL")] {
        if text==format!("在场时所有【{cn}】干员的技力自然回复速度+{number}/秒（同类效果取最高）"){return Some(id.into());}
    }
    None
}
pub fn compile(c:&Value,o:&TalentObjs)->Option<Plan>{
    if let Some(p)=crate::equipment_wave46::talent(c,o){return Some(p);}
    if let Some(p)=crate::equipment_next::compile(c,o){return Some(p);}
    if let Some(p)=crate::equipment_stage_remaining::compile(c,o){return Some(p);}
    if let Some(plan)=crate::equipment_native_conditions_remaining::compile(c,o){return Some(plan);}
    if let Some(p)=crate::equipment_native_deck_misc::compile(c,o){return Some(p);}
    let bb=blackboard(&c["blackboard"]);
    let (text,_,missing)=render(c["description"].as_str().or_else(||c["upgradeDescription"].as_str()).unwrap_or(""),&bb);
    if !missing.is_empty()||bb.values().any(|x|!x.is_finite()){return None;}
    let text=text.replace('％',"%");
    if let Some((mask,value))=crate::equipment_native_rank_sp::compile(c,o){return Some(Plan{kind:Kind::RankSp{mask,value},profession:String::new(),tag:String::new(),members:BTreeSet::new(),skill_index:0,heal_received:Fp::ONE,range_override:None});}
    // [STUB GlobalAuraAbility/spRecover] Base and equipped versions of this
    // exact native aura family share the same maximum-selection consumer.
    // Every other unmarked talent still belongs to its existing compiler.
    if let Some(profession)=native_sp_aura(&text,&bb,o){return Some(Plan{kind:Kind::SpAura{base:f(bb["sp_recovery_per_sec"]),inside:Fp::ZERO,own:Fp::ZERO},profession,tag:String::new(),members:BTreeSet::new(),skill_index:0,heal_received:Fp::ONE,range_override:None});}
    // [STUB DeckBuffTalent] Carry HP and born/first-skill buffs belong to
    // the selected card group, including when their carrier is not on field.
    if text.starts_with("编入队伍时")&&o.comps.iter().any(|part|part.class=="DeckBuffTalent") {
        if let Some(tag)=group(&text) {
            let kind=if text.contains("生命值+")&&bb.contains_key("max_hp")&&bb.keys().all(|k|matches!(k.as_str(),"max_hp"|"sp_recovery_per_sec")) {
                let sp=if text.contains("技力"){f(*bb.get("sp_recovery_per_sec")?)}else{Fp::ZERO};
                Some(Kind::DeckStats{mods:vec![mul(Attr::MaxHp,bb["max_hp"])],sp})
            }else if text.contains("初始技力+")&&bb.len()==2&&bb.contains_key("sp")&&bb.contains_key("attack_speed")
                &&(text.contains("首次触发技能后攻击速度+")||bb["attack_speed"]==0.0) {
                Some(Kind::DeckFirstSkill{sp:f(bb["sp"]),speed:f(bb["attack_speed"])})
            }else{None};
            if let Some(kind)=kind{return Some(Plan{kind,profession:String::new(),tag:tag.into(),members:BTreeSet::new(),skill_index:0,heal_received:Fp::ONE,range_override:None});}
        }
    }
    // [STUB DeckBuffTalent/modify_sp[born]] A deck-selected initial-SP
    // effect remains active when its source is still in hand or withdrawn.
    if bb.len()==1&&bb.contains_key("sp")&&o.comps.iter().any(|part|{
        let opts=part.opts.get("_options");
        part.class=="DeckBuffTalent"&&opts.is_some_and(|v|v["minCntToTrig"]==0&&v["useOtherSelectorWhenGetBuff"]==0
            &&v["selector"]["categoryMask"]==512&&v["selector"]["excludeMe"]==0&&v["selector"]["onlySelectMe"]==0)
            &&part.buffs.values().flatten().any(|b|b.template=="modify_sp[born]")
    }) {
        let mut plain=text.clone();
        if let Some(i)=plain.find("（+"){if plain.ends_with('）'){plain.truncate(i);}}
        let amount=format!("{:.4}",bb["sp"]).trim_end_matches('0').trim_end_matches('.').to_string();
        if plain==format!("编入队伍时所有【先锋】干员的初始技力+{amount}"){
            return Some(Plan{kind:Kind::BornSp{deck:f(bb["sp"]),own:Fp::ZERO,first:Fp::ZERO,owner_born_all:Fp::ZERO,other_born:Fp::ZERO},profession:"PIONEER".into(),tag:String::new(),members:BTreeSet::new(),skill_index:0,heal_received:Fp::ONE,range_override:None});
        }
    }
    if let Some(plan)=crate::equipment_native_stats_remaining::compile(c,o){return Some(plan);}
    if !c["$equipmentResource"].is_string()&&c["$equipmentDataOnly"]!=true{return None;}
    let mut prof=String::new();let mut tag=String::new();
    let mut stats=|mods:Mods,squad:bool,range:bool|Kind::Stats{mods,own_extra:vec![],squad,range,double_skill:false,skill_regen:Fp::ZERO,source_regen:Fp::ZERO,delay:Fp::ZERO,resist:false};
    let kind=if text.starts_with("在场时自身弹药类技能攻击时")&&text.ends_with("（同类效果取最高）")&&text.split('，').count()==3
        &&text.contains("概率不消耗对应弹药，其他【狙击】干员的弹药类技能改为")&&text.contains("概率不消耗，其他远程干员的弹药类技能改为")
        &&bb.len()==3&&o.comps.iter().any(|c|c.class=="GlobalAuraAbility") {
        // [STUB GlobalAuraAbility/CheckBuildableType] The authored branches
        // distinguish owner, other snipers, and other ranged-buildable allies.
        Kind::SpareAmmo{own:f(suffix(&bb,"spareshot_chen.prob")?),sniper:f(suffix(&bb,"[sniper].prob")?),ranged:f(suffix(&bb,"[other].prob")?)}
    }else if text.contains("编入队伍时所有【先锋】干员的初始技力+")&&text.contains("自身部署时额外获得") {
        prof="PIONEER".into();Kind::BornSp{deck:f(*bb.get("sp")?),own:f(suffix(&bb,"[locate].sp")?),first:Fp::ZERO,owner_born_all:Fp::ZERO,other_born:Fp::ZERO}
    }else if text.contains("首次部署后立即获得")&&text.contains("每次部署时使在场术师干员技力+")&&text.contains("其余友方术师干员初始技力+") {
        prof="CASTER".into();let value=f(suffix(&bb,"[ally].sp")?);Kind::BornSp{deck:Fp::ZERO,own:Fp::ZERO,first:f(suffix(&bb,"[self].sp")?),owner_born_all:value,other_born:value}
    }else if text.contains("自身的技力自然回复速度+")&&bb.len()==1&&bb.contains_key("sp_recovery_per_sec") {
        Kind::SelfStats{permanent:vec![add(Attr::SpRecoveryPerSec,bb["sp_recovery_per_sec"])],active:vec![]}
    }else if text.contains("在场时所有友方单位的攻击力和防御力+")&&text.contains("技能开启期间效果加倍") {
        Kind::Stats{mods:vec![mul(Attr::Atk,*bb.get("atk")?),mul(Attr::Def,*bb.get("def")?)],own_extra:vec![],squad:false,range:false,double_skill:true,skill_regen:Fp::ZERO,source_regen:Fp::ZERO,delay:Fp::ZERO,resist:false}
    }else if text.contains("在场时所有友方单位最大生命+")&&text.contains("技能期间所有友方单位每秒恢复") {
        Kind::Stats{mods:vec![mul(Attr::MaxHp,*bb.get("max_hp")?)],own_extra:vec![],squad:false,range:false,double_skill:false,skill_regen:f(*bb.get("hp_recovery_per_sec_by_max_hp_ratio")?),source_regen:Fp::ZERO,delay:Fp::ZERO,resist:false}
    }else if (text.starts_with("携带时，所有友方")||text.starts_with("编入队伍时，所有"))&&text.contains("攻击力+")&&!text.contains("每有") {
        prof=profession(&text).unwrap_or("").into();tag=group(&text).unwrap_or("").into();if prof.is_empty()&&tag.is_empty(){return None;}
        let mut mods=vec![mul(Attr::Atk,*bb.get("atk")?)];
        if text.contains("生命值+"){mods.push(mul(Attr::MaxHp,*bb.get("max_hp")?));}
        stats(mods,true,false)
    }else if text.starts_with("编入队伍时，所有")&&text.contains("攻击速度+") {
        tag=group(&text)?.into();stats(vec![add(Attr::AttackSpeed,*bb.get("attack_speed")?)],true,false)
    }else if text.contains("攻击范围内的友方单位法术抗性+")&&text.contains("受到的治疗效果提升") {
        stats(vec![add(Attr::MagicResistance,*bb.get("magic_resistance")?)],false,true)
    }else if text.contains("在场时所有友方【重装】职业干员的防御力提升")&&text.contains("自身防御力额外提升") {
        prof="TANK".into();let aura=after(&text,"职业干员的防御力提升")?/100.0;let own=after(&text,"自身防御力额外提升")?/100.0;
        Kind::ProfessionDefense{aura:f(aura),own:f(own)}
    }else if text.starts_with("在场时所有友方【重装】职业干员的防御力提升")&&!text.contains(['，','；','\n'])&&bb.len()==1&&bb.contains_key("def") {
        // DATA_ONLY may retain the base localization while its actual aura
        // blackboard is upgraded. The module's parallel resource supplies the
        // complete new display text; both enter this same owner aura family.
        prof="TANK".into();Kind::ProfessionDefense{aura:f(bb["def"]),own:Fp::ZERO}
    }else if text.contains("在战场时全体友方单位每秒恢复相当于调香师攻击力") {
        Kind::Stats{mods:vec![],own_extra:vec![],squad:false,range:false,double_skill:false,skill_regen:Fp::ZERO,source_regen:f(*bb.get("atk_to_hp_recovery_ratio")?),delay:Fp::ZERO,resist:false}
    }else if text.contains("每次回复友方单位生命值时额外回复该单位")&&text.contains("点技力") {
        tag=group(&text).unwrap_or("").into();Kind::HealSp{normal:f(bb.get("sp").copied().or_else(||suffix(&bb,"e_sp.sp"))?),group:f(suffix(&bb,"[rhine].sp")?)}
    }else if text.contains("技能开启时，立即恢复")&&text.contains("近战物理闪避") {
        Kind::SkillRecovery{regen:f(*bb.get("hp_recovery_per_sec_by_max_hp_ratio")?),start:f(after(&text,"立即恢复")?/100.0),melee_evade:*bb.get("prob")?}
    }else if bb.len()==1&&bb.contains_key("hp_ratio")&&skill_start_heal(o) {
        Kind::SkillRecovery{regen:Fp::ZERO,start:f(bb["hp_ratio"]),melee_evade:0.0}
    }else if text.contains("未阻挡敌人或生命值低于")&&text.contains("时每秒回复") {
        Kind::ConditionalRegen{value:f(*bb.get("hp_recovery_per_sec")?),below:f(after(&text,"生命值低于")?/100.0),unblocked:true}
    }else if text.is_empty()&&bb.len()==2&&bb.contains_key("hp_ratio")&&bb.contains_key("hp_recovery_per_sec")
        &&o.comps.iter().any(|c|c.class=="HpRatioToggleChecker")&&o.comps.iter().any(|c|c.class=="ToggleablePassiveBuffAbility"&&c.buffs.values().flatten().any(|b|!b.mods.is_empty())&&c.buffs.values().flatten().all(|b|b.template=="empty"&&b.mods.iter().all(|m|m.0==Attr::HpRecoveryPerSec.native()))) {
        Kind::ConditionalRegen{value:f(bb["hp_recovery_per_sec"]),below:f(bb["hp_ratio"]),unblocked:false}
    }else if text.contains("防御力-")&&text.contains("但攻击速度+")&&text.contains("技能期间攻速加成额外提升") {
        Kind::SelfStats{permanent:vec![mul(Attr::Def,*bb.get("def")?),add(Attr::AttackSpeed,*bb.get("attack_speed")?)],active:vec![add(Attr::AttackSpeed,suffix(&bb,"[skill].attack_speed")?)]}
    }else if text.contains("部署后随机永久获得下列一项增益") {
        Kind::RandomSelf{choices:vec![vec![add(Attr::AttackSpeed,*bb.get("attack_speed")?)],vec![mul(Attr::Atk,*bb.get("atk")?)],vec![mul(Attr::MaxHp,*bb.get("max_hp")?)]]} // TALENT_DATA_ONLY keeps char_109_fmout/Talents/1 PassiveOneOfBuffAbility._buffs order [ASPD, ATK, MAX_HP]
    }else if text.contains("装备技能1时获得")&&text.contains("物理和法术闪避")&&text.contains("装备技能2时获得") {
        Kind::SkillChoice{speed:Fp::ZERO,attack:f(*bb.get("atk")?),sp:Fp::ZERO,evade:*bb.get("prob")?}
    }else if text.is_empty()&&bb.len()==2&&bb.contains_key("atk")&&bb.contains_key("sp_recovery_per_sec")&&skill_choice_object(o) {
        Kind::SkillChoice{speed:Fp::ZERO,attack:f(bb["atk"]),sp:f(bb["sp_recovery_per_sec"]),evade:0.0}
    }else if text.contains("攻击速度+")&&text.contains("装备技能2时获得")&&text.contains("装备技能3时技力自然回复速度+") {
        Kind::SkillChoice{speed:f(*bb.get("attack_speed")?),attack:f(after(&text,"装备技能2时获得+")?/100.0),sp:f(after(&text,"装备技能3时技力自然回复速度+")?),evade:0.0}
    }else if text.contains("击杀一名敌人时")&&text.contains("最多可叠加")&&bb.len()==2&&bb.contains_key("atk")&&bb.contains_key("max_stack_cnt") {
        Kind::KillStats{mods:vec![mul(Attr::Atk,bb["atk"])],max:bb["max_stack_cnt"] as u32,include_tokens:text.contains('与')}
    }else if text.contains("周围四格每有一名敌人被击倒时自身的生命上限提高") {
        Kind::NearbyDeathHp{value:f(*bb.get("max_hp")?),max:*bb.get("max_stack_cnt")? as u32}
    }else if text.contains("场上有三星干员时，自身攻击速度+") {
        Kind::AllyCountSpeed{speed:f(*bb.get("attack_speed")?),stars:3}
    }else if text.contains("击倒敌人后")&&text.contains("秒内技力回复速度+") {
        Kind::KillSpRegen{value:f(*bb.get("sp_recovery_per_sec")?),duration:f(*bb.get("duration")?)}
    }else if text.contains("每6秒额外回复")&&text.contains("概率额外回复") {
        Kind::TimedSp{value:f(*bb.get("sp")?),interval:f(*bb.get("interval")?),chance:suffix(&bb,"[dice_sp].prob")?,extra:f(suffix(&bb,"[dice_sp].sp")?)}
    }else if (text.is_empty()||text=="攻击范围扩大"&&o.comps.iter().any(|c|c.kind=="talent"&&c.opt_i64("_overrideDefaultRangeId")==1))&&bb.len()==1&&bb.contains_key("sp_recovery_per_sec")&&o.comps.iter().any(|c|c.class=="GlobalAuraAbility"&&c.buffs.values().flatten().any(|b|!b.mods.is_empty())&&c.buffs.values().flatten().all(|b|b.template=="empty"&&b.mods.iter().all(|m|m.0==Attr::SpRecoveryPerSec.native()))) {
        Kind::SpAura{base:f(bb["sp_recovery_per_sec"]),inside:Fp::ZERO,own:Fp::ZERO}
    }else if text.contains("在场时所有友方单位的技力自然回复速度+")&&text.contains("攻击范围内的友方单位改为+") {
        Kind::SpAura{base:f(after(&text,"技力自然回复速度+")?),inside:f(*bb.get("sp_recovery_per_sec")?),own:Fp::ZERO}
    }else if text.contains("在场时所有【术师】干员的技力自然回复速度+")&&text.contains("自身提高至+") {
        prof="CASTER".into();Kind::SpAura{base:f(*bb.get("sp_recovery_per_sec")?),inside:Fp::ZERO,own:f(suffix(&bb,"[self].sp_recovery_per_sec")?)}
    }else if text.contains("攻击范围内的敌人移动速度-")&&text.contains("攻击范围外的敌人移动速度-") {
        Kind::EnemySlow{inside:f(*bb.get("move_speed")?),outside:f(suffix(&bb,"[global].move_speed")?)}
    }else if text.contains("灵知在场且部署后经过")&&text.contains("使所有【谢拉格】干员获得抵抗")&&text.contains("攻击力+") {
        tag="kjerag".into();Kind::Stats{mods:vec![mul(Attr::Atk,*bb.get("atk")?)],own_extra:vec![],squad:false,range:false,double_skill:false,skill_regen:Fp::ZERO,source_regen:Fp::ZERO,delay:f(*bb.get("interval")?),resist:true}
    }else if bb.len()==1&&bb.contains_key("damage_scale")&&text.starts_with("在场时，所有【")&&text.contains("干员造成的伤害提升")&&text.ends_with('%') {
        let group=group(&text)?;
        let value=bb["damage_scale"];
        if !o.comps.iter().any(|p|p.class=="GlobalAuraAbility")||!o.comps.iter().any(|p|p.class=="FilterGroupTagTargetValidator"&&p.opts.get("_tags").and_then(Value::as_array).is_some_and(|a|a.len()==1&&a[0]==group))
            ||!text.ends_with(&format!("干员造成的伤害提升{}%",format!("{:.4}",(value-1.0)*100.0).trim_end_matches('0').trim_end_matches('.'))){return None;}
        tag=group.into();Kind::Damage(crate::equipment_talent_damage::Kind::GroupOutput{scale:f(value)})
    }else if let Some(kind)=crate::equipment_talent_extensions::compile(&text,&bb,o){Kind::Extension(kind)}else if let Some(kind)=crate::equipment_talent_damage::compile(&text,&bb,o){Kind::Damage(kind)}else if let Some(kind)=crate::equipment_talent_lifecycle::compile(&text,&bb,o){Kind::Lifecycle(kind)}else{return None;};
    let heal_received=if matches!(&kind,Kind::Stats{..})&&text.contains("受到的治疗效果提升"){f(*bb.get("heal_scale")?)}else{Fp::ONE};
    let range_override=if o.comps.iter().any(|c|c.kind=="talent"&&c.opt_i64("_overrideDefaultRangeId")==1){Some(c["rangeId"].as_str()?.to_string())}else{None};
    Some(Plan{kind,profession:prof,tag,members:BTreeSet::new(),skill_index:0,heal_received,range_override})
}
pub fn bind(p:&mut Plan,d:&GameData,sc:&SquadChar)->Result<(),String>{
    if let Kind::StageRemaining(s)=&mut p.kind{crate::equipment_stage_remaining::bind(s,d)?;}
    if let Kind::RuntimeNext(k)=&mut p.kind{crate::module_runtime_effects::bind(k,d)?;}
    p.skill_index=sc.skill_index;
    if let Some(id)=&p.range_override{d.range_grids(id).ok_or_else(||format!("module talent range {id} missing"))?;}
    if !p.tag.is_empty(){for (id,c) in d.character_table.as_object().ok_or("character table invalid")?{
        if ["nationId","groupId","teamId"].iter().any(|key|c[*key].as_str()==Some(p.tag.as_str())){p.members.insert(id.clone());}
    }}
    Ok(())
}

/// [STUB SkillInfluencedTalent] This native token producer carries its
/// complete behavior in the ordinary passive-token host, including table RES,
/// physical evade, taunt, HP drain, initial stock and simultaneous count.
pub fn decoy_token(c:&Value,o:&TalentObjs)->Option<crate::talent_passive_tokens::Spec>{
    let text=render(c["description"].as_str().unwrap_or(""),&blackboard(&c["blackboard"])).0;
    // [STUB SkillInfluencedTalent/RechargeToken] A DATA_ONLY upgrade keeps the linked
    // real token card, lifetime and mirrored skill through the ordinary producer.
    if c["tokenKey"].is_string()&&text.starts_with("可使用一个持续")&&text.contains("拥有和自己一样的技能") {return Some(crate::talent_passive_tokens::Spec{candidate:c.clone(),refresh:false,bound:None});}
    if text.starts_with("可以使用5个发条羽兽")&&c["tokenKey"].is_string()&&o.comps.iter().any(|x|x.class=="GlobalAuraAbility"){
        return Some(crate::talent_passive_tokens::Spec{candidate:c.clone(),refresh:false,bound:None});
    }
    if !o.comps.iter().any(|x|x.class=="SkillInfluencedTalent")&&!crate::equipment_native_stats_remaining::native_decoy(o){return None;}
    let bb=blackboard(&c["blackboard"]);let (text,_,missing)=render(c["description"].as_str()?,&bb);
    if !missing.is_empty()||c["tokenKey"].as_str().is_none()||bb.get("cnt").is_none(){return None;}
    if !["可以使用幻影","幻影无法攻击和阻挡敌人","法术抗性","物理闪避","更容易吸引敌人的攻击","每秒流失","最大生命"].iter().all(|s|text.contains(s)){return None;}
    Some(crate::talent_passive_tokens::Spec{candidate:c.clone(),refresh:false,bound:None})
}
