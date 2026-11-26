//! [STUB MeleeAttack / SelectorTrigger] Authored ordinary attacks of predefined units.
//! Text supplies ordinary attacks and the table supplies attack/interval; this
//! literal host uses attribute intervals or the authored ability cooldown, without fitting an
//! animation event or a recorded frame. Unsupported alternate payloads refuse.
use crate::{data::DamageType, fp::Fp, nodes::ChildBuff, prefab::EnemyPrefab,
    selector_runtime::SelectorSpec};
use std::{sync::Arc};

#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub mode: u8,
    pub path: String,
    pub selector: Arc<SelectorSpec>,
    pub dtype: DamageType,
    pub combat: bool,
    pub cooldown: Option<Fp>,
    pub scale: Fp,
    pub buffs: Vec<ChildBuff>,
    /// A6 g9j: `_activeBuffs` of the AnimatedActionToTargetAbility child of
    /// an AbilityParallelGroup normal attack, added to each target (source
    /// the owner) before the RangedAttack child's packet.
    pub pre_buffs: Vec<ChildBuff>,
    /// A6 g9j: the host publishes Character ATTACK / IDLE (op_state) for
    /// this slot (CheckUnitInAttackState consumers of the group shape).
    pub attack_state: bool,
}

pub(crate) fn compile(p: &EnemyPrefab, board: &[(String, f64, Option<String>)]) -> Result<Vec<Plan>, String> {
    compile_with_skill(p,board,&[],0)
}

pub(crate) fn compile_with_skill(p:&EnemyPrefab,board:&[(String,f64,Option<String>)],skill:&[(String,f64,Option<String>)],skill_mode:i64)->Result<Vec<Plan>,String>{
    // Directional device attacks live under an AbilityFirstSucceedGroup,
    // rather than a TrapMode normal-attack slot. Expose each authored child
    // through the shared predefined attack clock.
    if !p.comps.iter().any(|c| c.class == "MeleeAttack") {
        let lookup=|key:&str|board.iter().find(|(k,_,_)|k.eq_ignore_ascii_case(key)).map(|(_,v,_)|*v);
        let mut out=Vec::new();
        for group in p.comps.iter().filter(|c| c.class=="AbilityFirstSucceedGroup") {
            for r in group.opts.get("_abilities").and_then(|v|v.as_array()).into_iter().flatten() {
                let Some((path,class))=r["$ref"].as_str().and_then(|s|s.rsplit_once('#')) else {continue};
                if class!="RangedAttack" {continue}
                let Some(a)=p.at(path).find(|c|c.class=="RangedAttack") else {continue};
                let Some(selector_ref)=a.opts.get("_selector").and_then(|v|v["$ref"].as_str()) else {return Err(format!("{path}: directional selector missing"));};
                let Some((sp,sc))=selector_ref.rsplit_once('#') else {return Err(format!("{path}: directional selector reference"));};
                let mut holder=p.at(sp).find(|c|c.class==sc).ok_or("directional selector body missing")?.clone();
                holder.opts.insert("_selector".into(),serde_json::json!({"$ref":selector_ref}));
                let selector=Arc::new(crate::selector_runtime::compile_selector(p,&holder,&lookup)?);
                let dtype=match a.opt_i64("_damageType") {1=>DamageType::Physical,2=>DamageType::Magical,3=>DamageType::True,_=>return Err("directional damage type missing".into())};
                let key=a.opt_str("_atkScaleKey");
                let factor=if key.is_empty(){1.}else{lookup(key).unwrap_or(1.)};
                let cooldown=if a.opt_i64("_timeMode")==3 {Some(Fp::from_data(lookup(a.opt_str("_cooldownKey")).unwrap_or(a.opt_f64("_cooldown"))))}else{None};
                out.push(Plan{mode:0,path:path.into(),selector,dtype,combat:false,cooldown,scale:Fp::from_data(a.opt_f64("_atkScale")).mul(Fp::from_data(factor)),buffs:Vec::new(),pre_buffs:Vec::new(),attack_state:false});
            }
        }
        // TrapMode ranged slots (tower ally/enemy) use the trigger's
        // co-located selector and the same authored attack blackboard.
        if out.is_empty() {
            if let Some(root)=p.comps.iter().find(|c|c.kind=="unit") {
                for (mode,r) in root.opts.get("_modes").and_then(|v|v.as_array()).into_iter().flatten().enumerate() {
                    let Some(mp)=r["$ref"].as_str().and_then(|s|s.split('#').next()) else {continue};
                    let Some(m)=p.at(mp).find(|c|c.kind=="mode") else {continue};
                    let Some(ar)=m.opts.get("_attack").and_then(|v|v["$ref"].as_str()) else {continue};
                    let Some(ap)=ar.split('#').next() else {continue};
                    // A6 g9j: AbilityParallelGroup [AnimatedActionToTargetAbility,
                    // RangedAttack] slot. A shape it does not read stays unhosted
                    // (the source_template_with_attacks guard keeps its text).
                    if ar.ends_with("#AbilityParallelGroup") {
                        if let Ok(plan)=group_plan(p,m,mode,ap,board,skill,skill_mode) {out.push(plan);}
                        continue;
                    }
                    let Some(a)=p.at(ap).find(|c|c.class=="RangedAttack") else {continue};
                    let Some(tr)=m.opts.get("_attackTrigger").and_then(|v|v["$ref"].as_str()).and_then(|s|s.split('#').next()) else {return Err("predefined ranged trigger missing".into())};
                    let Some(trigger)=p.at(tr).find(|c|c.class=="SelectorTrigger") else {return Err("predefined ranged trigger body missing".into())};
                    let Some(sel)=p.at(tr).find(|c|c.kind=="selector") else {return Err("predefined ranged selector missing".into())};
                    let mut holder=trigger.clone();holder.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{}#{}",sel.path,sel.class)}));
                    let selector=Arc::new(crate::selector_runtime::compile_selector(p,&holder,&lookup)?);
                    let dtype=match a.opt_i64("_damageType") {1=>DamageType::Physical,2=>DamageType::Magical,3=>DamageType::True,_=>return Err("predefined ranged damage type missing".into())};
                    let cooldown=if a.opt_i64("_timeMode")==3 {Some(Fp::from_data(lookup(a.opt_str("_cooldownKey")).unwrap_or(a.opt_f64("_cooldown"))))}else{None};
                    out.push(Plan{mode:u8::try_from(mode).map_err(|_|"predefined ranged mode overflow")?,path:ap.into(),selector,dtype,combat:false,cooldown,scale:Fp::from_data(a.opt_f64("_atkScale")),buffs:Vec::new(),pre_buffs:Vec::new(),attack_state:false});
                }
            }
        }
        return Ok(out);
    }
    let root=p.comps.iter().find(|c|c.kind=="unit").ok_or("predefined attack unit root missing")?;
    let modes=root.opts.get("_modes").and_then(|v|v.as_array()).ok_or("predefined attack mode order missing")?;
    let lookup=|key:&str|board.iter().find(|(k,_,_)|k.eq_ignore_ascii_case(key)).map(|(_,v,_)|*v);
    let mut plans=Vec::new();
    for (mode, reference) in modes.iter().enumerate() {
        let path=reference["$ref"].as_str().and_then(|r|r.split('#').next()).ok_or("predefined attack mode reference missing")?;
        let m=p.at(path).find(|c|c.kind=="mode").ok_or("predefined attack mode body missing")?;
        let Some(attack_ref)=m.opts.get("_attack").and_then(|r|r["$ref"].as_str()) else {continue};
        let (attack_path,attack_class)=attack_ref.rsplit_once('#').ok_or("predefined attack class reference missing")?;
        if attack_class!="MeleeAttack" {continue;}
        let a=p.at(attack_path).find(|a|a.class==attack_class).ok_or("predefined MeleeAttack body missing")?;
        let trigger_ref=m.opts.get("_attackTrigger").and_then(|r|r["$ref"].as_str()).ok_or("predefined MeleeAttack trigger missing")?;
        let (trigger_path,trigger_class)=trigger_ref.rsplit_once('#').ok_or("predefined attack trigger class reference missing")?;
        if trigger_class=="NeverTrigger" {
            if !p.at(trigger_path).any(|c|c.class==trigger_class){return Err("predefined NeverTrigger body missing".into());}
            continue;
        }
        if trigger_class!="SelectorTrigger" {return Err("predefined MeleeAttack trigger Host missing".into());}
        let trigger=p.at(trigger_path).find(|c|c.class==trigger_class).ok_or("predefined MeleeAttack trigger body missing")?;
        if m.opts.get("_combat").and_then(|r|r["$ref"].as_str()).is_some_and(|r|r!=attack_ref) {
            return Err(format!("{path}: separate predefined combat attack Host missing"));
        }
        // Other native timing/selection/payload shapes remain unhosted.
        // source_template_with_attacks still rejects every such mode through
        // its existing guard; an empty set of hosted modes is never admission.
        let alternate=["_elementDamageType","_extraDamageType","_useDynamicAttackType","_deliveryParaWhenReplaceActionNode","_selectTargetTiming"]
            .iter().any(|key|a.opt_i64(key)!=0)
            || ["_epDamageRatio","_preDelay","_escapeTime","_cooldown"].iter().any(|key|a.opt_f64(key)!=0.)
            || a.opt_i64("_attackType")!=1 || ![1,2].contains(&a.opt_i64("_selectTargetSource"))
            || ![0,3].contains(&a.opt_i64("_timeMode")) || !a.nodes.is_empty()
            || (a.opt_i64("_selectTargetSource")==2 && a.opts.get("_selector").is_some_and(|r|!r.is_null()))
            || a.buffs.iter().any(|(k,v)|k!="_activeBuffs"&&!v.is_empty());
        if alternate {continue;}
        let prefix=a.opts.get("_metadata").and_then(|v|v["blackboardPrefix"].as_str()).unwrap_or("");
        let bb=|key:&str| {
            let key=if prefix.is_empty(){key.to_string()}else{format!("{prefix}.{key}")};
            if skill_mode<0||skill_mode==mode as i64 {
                if let Some((_,v,_))=skill.iter().find(|(k,_,_)|k.eq_ignore_ascii_case(&format!("attack@{key}"))){return Some(*v);}
            }
            lookup(&key)
        };
        let cooldown=if a.opt_i64("_timeMode")==3 {
            let key=a.opt_str("_cooldownKey");let value=bb(key).unwrap_or(a.opt_f64("_cooldown"));
            if !value.is_finite()||value<=0. {return Err("predefined MeleeAttack cooldown invalid".into());}
            Some(Fp::from_data(value))
        }else{None};
        let literal=a.opts.get("_atkScale").and_then(|v|v.as_f64()).filter(|v|v.is_finite()&&*v>=0.)
            .ok_or("predefined MeleeAttack literal scale missing")?;
        let key=a.opt_str("_atkScaleKey");
        // The serialized ordinary atk_scale slot has the literal initializer.
        // A custom missing board operand is never replaced by that initializer.
        let factor=if key.is_empty(){1.}else{match bb(key){Some(v)=>v,None if key=="atk_scale"=>1.,None=>return Err(format!("predefined MeleeAttack board {key} missing"))}};
        if !factor.is_finite()||factor<0. {return Err("predefined MeleeAttack scale operand invalid".into());}
        let mut trigger=trigger.clone();
        if trigger.opts.get("_selector").is_none_or(|r|r.is_null()) {
            let mut selectors=p.at(trigger_path).filter(|c|c.kind=="selector");
            let selector=selectors.next().ok_or("predefined MeleeAttack co-located selector missing")?;
            if selectors.next().is_some(){return Err("predefined MeleeAttack selector ambiguous".into());}
            trigger.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{}#{}",selector.path,selector.class)}));
        }
        if a.opt_i64("_selectTargetSource")==1 && a.opts.get("_selector")!=trigger.opts.get("_selector") {
            return Err("predefined MeleeAttack distinct trigger and payload selectors Host missing".into());
        }
        let selector=Arc::new(crate::selector_runtime::compile_selector(p,if a.opt_i64("_selectTargetSource")==1 {a}else{&trigger},&bb)?);
        let dtype=match a.opt_i64("_damageType") {1=>DamageType::Physical,2=>DamageType::Magical,3=>DamageType::True,_=>return Err("predefined MeleeAttack damage type missing".into())};
        let buffs=a.buffs.get("_activeBuffs").into_iter().flatten().map(|pb|
            crate::enemy_casting_buff::bind_literal(pb,&bb,true,true)?.map(|b|ChildBuff(Arc::new(b))).ok_or("predefined MeleeAttack hit Buff missing".into())
        ).collect::<Result<Vec<_>,String>>()?;
        plans.push(Plan{mode:u8::try_from(mode).map_err(|_|"predefined attack mode overflow")?,path:path.into(),selector,dtype,
            combat:m.opts.get("_combat").and_then(|r|r["$ref"].as_str()).is_some(),
            cooldown,scale:Fp::from_data(literal).mul(Fp::from_data(factor)),buffs,pre_buffs:Vec::new(),attack_state:false});
    }
    Ok(plans)
}

/// A6 g9j: a TrapMode/Token mode whose `_attack` is an AbilityParallelGroup
/// of one AnimatedActionToTargetAbility (`_selectTargetSource` 2: the
/// trigger's targets, payload `_activeBuffs` only) and one RangedAttack
/// (`_selectTargetSource` 2). AbilityParallelGroup.CastToTarget
/// casts every child on the same target. `path` is the mode path (the
/// hosted-mode key of source_template_with_attacks). 猜想: the children's own animation
/// / projectile timing is not modelled; both settle at the slot like the
/// ranged host above, the link Buff first.
pub(crate) fn group_plan(p:&EnemyPrefab,m:&crate::prefab::Comp,mode:usize,ap:&str,board:&[(String,f64,Option<String>)],skill:&[(String,f64,Option<String>)],skill_mode:i64)->Result<Plan,String>{
    let lookup=|key:&str|board.iter().find(|(k,_,_)|k.eq_ignore_ascii_case(key)).map(|(_,v,_)|*v);
    let g=p.at(ap).find(|c|c.class=="AbilityParallelGroup").ok_or("group body missing")?;
    for k in ["_selector","_mainAbility","_updateCooldownAfterSubAbilitiesAttached","_finishAllAbilitiesIfOneFinish","_alsoInterruptSubAbilities","_alsoCheckChildrenAffecting","_timeMode"] {
        if g.opts.get(k).is_some_and(|v|!v.is_null()&&v.as_i64()!=Some(0)&&v.as_bool()!=Some(false)) {return Err(format!("normal attack group {k}"));}
    }
    if !g.buffs.is_empty()||!g.nodes.is_empty() {return Err("normal attack group own payload".into());}
    if m.opts.get("_combat").and_then(|v|v["$ref"].as_str()).is_some() {return Err("normal attack group combat slot".into());}
    let children=g.opts.get("_abilities").and_then(|v|v.as_array()).ok_or("group children missing")?;
    let mut link=None;let mut ranged=None;
    for c in children {
        let (cp,cc)=c["$ref"].as_str().and_then(|r|r.rsplit_once('#')).ok_or("group child reference")?;
        if !cp.starts_with(&format!("{ap}/")) {return Err("group child outside the group".into());}
        let body=p.at(cp).find(|x|x.class==cc).ok_or("group child body missing")?;
        match cc {"AnimatedActionToTargetAbility" if link.is_none()=>link=Some(body),"RangedAttack" if ranged.is_none()=>ranged=Some(body),_=>return Err(format!("group child {cc}"))}
    }
    let (link,a)=(link.ok_or("group link child missing")?,ranged.ok_or("group ranged child missing")?);
    let actions_empty=match link.opts.get("_actions") {None|Some(serde_json::Value::Null)=>true,Some(v)=>v["SerializedState"].as_str().is_some_and(|s|s.trim()=="[]")};
    if !actions_empty||!link.nodes.is_empty()||link.buffs.iter().any(|(k,v)|k!="_activeBuffs"&&!v.is_empty())||link.opt_i64("_selectTargetSource")!=2 {
        return Err("group link child payload".into());
    }
    let alternate=["_elementDamageType","_extraDamageType","_useDynamicAttackType","_deliveryParaWhenReplaceActionNode","_selectTargetTiming"].iter().any(|key|a.opt_i64(key)!=0)
        || a.opt_f64("_epDamageRatio")!=0. || a.opt_i64("_attackType")!=1 || a.opt_i64("_selectTargetSource")!=2
        || ![0,3].contains(&a.opt_i64("_timeMode")) || !a.nodes.is_empty() || a.buffs.iter().any(|(k,v)|k!="_activeBuffs"&&!v.is_empty());
    if alternate {return Err("group ranged child payload".into());}
    let tr=m.opts.get("_attackTrigger").and_then(|v|v["$ref"].as_str()).and_then(|s|s.split('#').next()).ok_or("group trigger missing")?;
    let trigger=p.at(tr).find(|c|c.class=="SelectorTrigger").ok_or("group trigger body missing")?;
    let mut sels=p.at(tr).filter(|c|c.kind=="selector");
    let sel=sels.next().ok_or("group selector missing")?;
    if sels.next().is_some() {return Err("group selector ambiguous".into());}
    let bb=|key:&str| {
        if skill_mode<0||skill_mode==mode as i64 {
            if let Some((_,v,_))=skill.iter().find(|(k,_,_)|k.eq_ignore_ascii_case(&format!("attack@{key}"))){return Some(*v);}
        }
        lookup(key)
    };
    let mut holder=trigger.clone();holder.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{}#{}",sel.path,sel.class)}));
    let selector=Arc::new(crate::selector_runtime::compile_selector(p,&holder,&bb)?);
    let dtype=match a.opt_i64("_damageType") {1=>DamageType::Physical,2=>DamageType::Magical,3=>DamageType::True,_=>return Err("group damage type missing".into())};
    let literal=a.opts.get("_atkScale").and_then(|v|v.as_f64()).filter(|v|v.is_finite()&&*v>=0.).ok_or("group literal scale missing")?;
    let key=a.opt_str("_atkScaleKey");
    let factor=if key.is_empty(){1.}else{match bb(key){Some(v)=>v,None if key=="atk_scale"=>1.,None=>return Err(format!("group board {key} missing"))}};
    if !factor.is_finite()||factor<0. {return Err("group scale operand invalid".into());}
    let cooldown=if a.opt_i64("_timeMode")==3 {
        let v=bb(a.opt_str("_cooldownKey")).unwrap_or(a.opt_f64("_cooldown"));
        if !v.is_finite()||v<=0. {return Err("group cooldown invalid".into());}
        Some(Fp::from_data(v))
    }else{None};
    let bind=|list:Option<&Vec<crate::prefab::PrefabBuff>>|list.into_iter().flatten().map(|pb|
        crate::enemy_casting_buff::bind_literal(pb,&bb,true,true)?.map(|b|ChildBuff(Arc::new(b))).ok_or_else(||"group Buff missing".to_string())
    ).collect::<Result<Vec<_>,String>>();
    Ok(Plan{mode:u8::try_from(mode).map_err(|_|"group mode overflow")?,path:m.path.clone(),selector,dtype,combat:false,cooldown,
        scale:Fp::from_data(literal).mul(Fp::from_data(factor)),buffs:bind(a.buffs.get("_activeBuffs"))?,pre_buffs:bind(link.buffs.get("_activeBuffs"))?,attack_state:true})
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    // TEXT MeleeAttack "阻挡并攻击敌人": authored selector, physical packet,
    // one ordinary multiplier; an extra payload/missing selector cannot pass.
    #[test]
    fn authored_melee_contract_keeps_its_selector_and_rejects_unhosted_payloads() {
        let raw=&crate::predefined_assets::doc()["entities"]["trap_024_npcsld"];
        let p=crate::predefined_assets::prefab(raw);
        let plans=compile(&p,&[]).unwrap();assert_eq!(plans.len(),1);
        assert_eq!(plans[0].mode,0);assert_eq!(plans[0].dtype,DamageType::Physical);assert_eq!(plans[0].scale,Fp::ONE);
        assert!(plans[0].combat);
        let mut bad=p.clone();bad.comps.iter_mut().find(|c|c.class=="MeleeAttack").unwrap().opts.insert("_extraDamageType".into(),2.into());
        assert!(compile(&bad,&[]).unwrap().is_empty());
        let mut bad=p.clone();bad.comps.iter_mut().find(|c|c.class=="SelectorTrigger").unwrap().opts.insert("_selector".into(),serde_json::json!({"$ref":"missing#AdvancedSelector"}));
        assert!(compile(&bad,&[]).is_err());
        let mut bad=p;bad.comps.iter_mut().find(|c|c.class=="MeleeAttack").unwrap().opts.insert("_atkScaleKey".into(),"missing_attack_operand".into());
        assert!(compile(&bad,&[]).is_err());
    }
    // TEXT SelectorTrigger "普通攻击"; NeverTrigger never casts. The complete
    // predefined inventory's four ordinary callers share this same compiler.
    #[test]
    fn all_authored_ordinary_melee_callers_share_the_host() {
        for key in ["char_504_rguard","trap_024_npcsld","trap_079_allydonq","trap_764_skzshp"] {
            let p=crate::predefined_assets::prefab(&crate::predefined_assets::doc()["entities"][key]);
            let plans=compile(&p,&[]).unwrap();assert_eq!(plans.len(),1,"{key}");
            assert_eq!(plans[0].scale,Fp::ONE,"{key}");assert_eq!(plans[0].dtype,DamageType::Physical,"{key}");
        }
        for key in ["trap_043_dupilr","trap_238_dydfst","trap_762_skztxy"] {
            let p=crate::predefined_assets::prefab(&crate::predefined_assets::doc()["entities"][key]);
            assert!(compile(&p,&[]).unwrap().is_empty(),"{key}: never-trigger or non-mode ability");
        }
    }

    #[test]
    fn device_attack_contracts_cover_directional_tree_and_tower_slots() {
        let directional = crate::predefined_assets::prefab(&crate::predefined_assets::doc()["entities"]["trap_761_skzthx"]);
        let plans = compile(&directional, &[]).expect("directional plans");
        assert_eq!(plans.len(), 4, "one authored RangedAttack per direction");
        assert!(plans.iter().all(|p| p.dtype == DamageType::Physical && p.scale == Fp::ONE));

        let tree = crate::predefined_assets::prefab(&crate::predefined_assets::doc()["entities"]["trap_218_fttree"]);
        let mode = tree.comps.iter().find(|c| c.kind == "mode").expect("tree mode");
        let attack = mode.opts["_attack"]["$ref"].as_str().expect("tree attack ref");
        assert!(attack.ends_with("#AnimatedActionToTargetAbility"));
        assert!(tree.comps.iter().any(|c| c.class == "TileSelector" && c.opts.values().any(|v| v.to_string().contains("tree_target"))),
            "tree attack must retain the authored target-tile selector");

        let tower = crate::predefined_assets::prefab(&crate::predefined_assets::doc()["entities"]["trap_014_tower"]);
        let plans = compile(&tower, &[]).expect("tower plans");
        assert_eq!(plans.iter().map(|p| p.mode).collect::<Vec<_>>(), vec![1, 2], "Ally and Enemy modes only");
        assert!(plans.iter().all(|p| p.dtype == DamageType::Magical));
        assert!(tower.comps.iter().filter(|c| c.class == "Heal").any(|c| c.buffs.values().flatten().any(|b| b.key == "tower_heal[target]")),
            "tower authored heal buff must remain attached to the mode");
    }
    // TEXT An unhosted alternate attack cannot make predefined creation succeed.
    #[test]
    fn alternate_payload_keeps_the_creation_refusal() {
        let data=crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let mut snap=crate::snapshot::Snapshot::from_json(include_str!("../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        snap.level_id="Obt/Roguelike/RO3/level_rogue3_b-4".into();
        let level=crate::data::Level::load(&data,&snap).unwrap();
        let inst=level.predefined.iter().find(|p|p.key=="trap_024_npcsld").unwrap();
        let mut raw=crate::predefined_assets::doc()["entities"]["trap_024_npcsld"].clone();
        let a=raw["components"].as_array_mut().unwrap().iter_mut().find(|c|c["class"]=="MeleeAttack").unwrap();
        a["fields"]["_extraDamageType"]=2.into();
        assert!(crate::predefined::source_template(&data,inst,&raw,&[],None).is_err());
    }

    // TEXT 汲营枯枝 "生命降至一半后对周围造成凋亡损伤";
    // native mode payload uses a 1.1-cell circle and attack@duration, not attack speed.
    #[test]
    fn larva_text_half_hp_payload_and_passive_creation() {
        let data=crate::c10e_tests::data().expect("gamedata");
        let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_5-2","rogue_3");
        let mut b=crate::battle::Battle::new_with(data,&snap,crate::event::NullSink,false,crate::battle::BattleOpts::default()).unwrap();
        assert!(!b.refused.iter().any(|(m,k)|*m==crate::backend::Mech::PredefinedToken&&k.contains("larva")),"{:?}",b.refused);
        let t=b.ops.iter().find(|t|t.char_id=="trap_086_larva").expect("native device created");
        assert!(t.refusals.is_empty(),"{:?}",t.refusals);
        assert_eq!(t.predefined_attacks.len(),1);let a=&t.predefined_attacks[0];
        assert_eq!(a.mode,1);assert_eq!(a.cooldown,Some(Fp::from_int(4)));assert_eq!(a.scale,Fp::ZERO);
        assert_eq!(a.selector.range,crate::component::CRange::Circle(Fp::from_data(1.100000023841858)));
        let template=b.ops.iter().position(|t|t.char_id=="trap_086_larva").unwrap();
        let aura=t.comp_talents.iter().position(|a|matches!(a.kind,crate::component::CKind::Aura{..})).expect("polluted aura");
        let owner=b.live_ops.iter().copied().find(|&u|b.world.op[u as usize].as_ref().is_some_and(|o|o.template as usize==template)).unwrap();
        let target=near_target(&mut b,owner,1.);
        let combined=b.level.enemies.len()+template;
        let crate::component::CKind::Aura{range,filter,exclude_self,..}=b.ops[template].comp_talents[aura].kind else{panic!()};
        b.comp_aura(owner,combined,aura,range,filter,exclude_self,(0,0));
        let hp=b.world.hp[target as usize];for _ in 0..31{b.tick_buffs(target);}
        assert!(b.world.hp[target as usize]<hp,"pollution drains nearby allied HP: {:?}",b.refused);
        assert_eq!(b.world.element[target as usize].bar[4],Fp::ZERO);
        b.world.hp[owner as usize]=b.world.stats[owner as usize].max_hp.div(Fp::from_int(2))-Fp::ONE;
        b.comp_tick_native_hp_checkers(owner).unwrap();
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,1,"{:?}",b.refused);
        b.global_aura_token_attack(owner);
        assert_eq!(b.world.element[target as usize].bar[4],Fp::from_int(250),"{:?}",b.refused);
        b.global_aura_token_attack(owner);assert_eq!(b.world.element[target as usize].bar[4],Fp::from_int(250));
        let spawned=b.spawned;b.kill(owner,None);
        assert_eq!(b.spawned,spawned+1,"destroyed device summons its authored branch: {:?}",b.refused);
        // TEXT 食腐使徒 "击倒过的敌人越多，生命、攻击和防御会越强".
        let early=b.world.stats[b.world.len()-1];
        let next=b.live_ops.iter().copied().find(|&u|u!=owner&&b.world.alive[u as usize]&&b.world.unit_meta[u as usize].id=="trap_086_larva").unwrap();
        b.killed=(b.sched.total_enemies_count*3/4)as u32;b.kill(next,None);
        let late=b.world.stats[b.world.len()-1];
        assert!(late.max_hp>early.max_hp&&late.atk>early.atk&&late.def>early.def);
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
    fn near_target(b:&mut crate::battle::Battle<crate::event::NullSink>,owner:u32,distance:f64)->u32 {
        let mut attrs=[Fp::ZERO;crate::attributes::N_ATTR];attrs[crate::attributes::Attr::MaxHp.idx()]=Fp::from_int(10000);
        let pos=b.world.pos[owner as usize];
        let u=b.world.spawn(crate::event::Side::Ally,1,(pos.0+Fp::from_data(distance),pos.1),crate::attributes::AttrSet::new(attrs));
        b.buffs.ensure_owner(u);u
    }
    // TEXT 汲营枯枝 "生命降至一半后对周围造成凋亡损伤":
    // full HP must not attack, and its dark mode must not reach outside the native circle.
    #[test]
    fn larva_text_full_hp_and_outside_circle_do_not_take_dark_damage() {
        let data=crate::c10e_tests::data().expect("gamedata");
        let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_5-2","rogue_3");
        let mut b=crate::battle::Battle::new_with(data,&snap,crate::event::NullSink,false,crate::battle::BattleOpts::default()).unwrap();
        let owner=b.live_ops.iter().copied().find(|&u|b.world.unit_meta[u as usize].id=="trap_086_larva").expect("native device");
        let near=near_target(&mut b,owner,1.);let far=near_target(&mut b,owner,1.2);
        b.comp_tick_native_hp_checkers(owner).unwrap();b.global_aura_token_attack(owner);
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,0);
        assert_eq!(b.world.element[near as usize].bar[4],Fp::ZERO);
        b.world.hp[owner as usize]=b.world.stats[owner as usize].max_hp.div(Fp::from_int(2));
        b.comp_tick_native_hp_checkers(owner).unwrap();b.global_aura_token_attack(owner);
        assert_eq!(b.world.element[near as usize].bar[4],Fp::ZERO);
        b.world.hp[owner as usize]=Fp::ONE;b.comp_tick_native_hp_checkers(owner).unwrap();b.global_aura_token_attack(owner);
        assert_eq!(b.world.element[near as usize].bar[4],Fp::from_int(250));
        assert_eq!(b.world.element[far as usize].bar[4],Fp::ZERO);
    }

}
