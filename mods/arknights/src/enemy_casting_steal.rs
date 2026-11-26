//! [STUB StealAttributeAbility] Literal per-hit attribute transfers use the
//! authored attribute, formula, blackboard amount, cap and cleanup options.
use crate::{attributes::{Attr,FormulaItem},component::{CBuff,CAbility,CKind,CompPlan},data::EnemyTemplate,
    fp::Fp,prefab::{Comp,EnemyPrefab},world::Uid};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Debug)]
pub(crate) struct Plan {
    pub path:String,
    pub alias:String,
    pub attribute:Attr,
    pub formula:FormulaItem,
    pub once:Fp,
    pub max:Fp,
    pub finish_target:bool,
    pub finish_owner_on_target_invalid:bool,
    pub keep_one:bool,
    pub passive:Vec<CBuff>,
}
#[derive(Clone,Copy,Debug)]
pub(crate) struct Target {
    pub buff:u32,
    pub amount:Fp,
}
#[derive(Clone,Debug)]
pub(crate) struct Entry {
    pub plan:Plan,
    pub owner_buff:Option<u32>,
    pub total:Fp,
    pub targets:BTreeMap<Uid,Target>,
}
#[derive(Default,Debug)]
pub(crate) struct State {pub entries:BTreeMap<(Uid,String),Entry>}

pub(crate) fn compile_ability(t:&EnemyTemplate,p:&EnemyPrefab,a:&Comp)->Result<Plan,String>{
    if a.class!="StealAttributeAbility"{return Err("steal ability class mismatch".into());}
    let original=crate::enemy_casting_buff::with_fields(p,&t.prefab)?;
    let a=original.at(&a.path).find(|c|c.class=="StealAttributeAbility").ok_or("steal original ability missing")?;
    let board=crate::enemy_casting_buff::board(t,&a.path);
    let bb=|key:&str|board.iter().find(|(k,_)|k.eq_ignore_ascii_case(key)).map(|(_,v)|*v);
    let scalar=|key:&str|bb(key).filter(|n|n.is_finite()&&*n>=0.).map(Fp::from_data).ok_or_else(||format!("StealAttributeAbility blackboard {key} missing"));
    let field=|key:&str|a.opts.get(key).and_then(|v|v.as_i64()).ok_or_else(||format!("StealAttributeAbility {key} missing"));
    let attribute=Attr::from_native(field("_attributeType")?).ok_or("steal unsupported attribute")?;
    let formula=match field("_formulaType")?{0=>FormulaItem::Addition,1=>FormulaItem::Multiplier,2=>FormulaItem::FinalAddition,3=>FormulaItem::FinalScaler,_=>return Err("steal unsupported formula item".into())};
    // The source integer-attribute transfer is in native formula channels.
    // A multiplier/scaler needs its attribute-valued conversion, not a
    // fabricated fixed addition; those authored variants remain explicit.
    if !matches!(formula,FormulaItem::Addition|FormulaItem::FinalAddition){return Err("StealAttributeAbility non-additive transfer conversion unavailable".into());}
    let once=scalar(a.opt_str("_stealOnceBBKey"))?;
    let mut max=scalar(a.opt_str("_stealMaxBBKey"))?;
    let scale=a.opt_str("_stealMaxScaleBBKey");if !scale.is_empty(){max=max.mul(scalar(scale)?);}
    let _strings=crate::component::AbilityBbStr::set(crate::enemy_casting_buff::board_strings(t,&a.path));
    let mut passive=vec![];
    for raw in a.buffs.get("_passiveBuffs").into_iter().flatten(){
        if let Some(bound)=crate::component::bind_buff(raw,&bb,true,true)?{passive.push(bound);}
    }
    let alias=a.opts.get("_metadata").and_then(|m|m["namedAsAlias"].as_str()).filter(|s|!s.is_empty())
        .or(a.alias.as_deref().filter(|s|!s.is_empty())).ok_or("steal actual alias missing")?.into();
    Ok(Plan{path:a.path.clone(),alias,attribute,formula,once,max,
        finish_target:a.opt_i64("_finishTargetBuffWhenInvalid")!=0,
        finish_owner_on_target_invalid:a.opt_i64("_finishOwnerBuffWhenTargetInvalid")!=0,
        keep_one:a.opt_i64("_keepTargetAttributeAtLeastOneAfterSteal")!=0,passive})
}

/// Existing passive attachment registers the real ability alias and its
/// original cap-check graph; named casts use the shared transfer Host.
pub(crate) fn prepare(t:&EnemyTemplate,p:&EnemyPrefab,out:&mut CompPlan)->BTreeSet<String>{
    let mut paths=BTreeSet::new();
    for a in p.comps.iter().filter(|a|a.class=="StealAttributeAbility"){
        match compile_ability(t,p,a){
            Ok(plan)=>{
                out.abilities.push(CAbility { skill_inactive: false,toggle_group:None,alias:plan.alias.clone(),selector:None,path:a.path.clone(),class:a.class.clone(),
                    kind:CKind::Passive{buffs:plan.passive},talent:p.at(&a.path).any(|c|c.kind=="talent"),mode:None});
                let family=a.path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
                out.owned_families.insert(family.clone());let prefix=format!("{family}.");
                out.consumed_keys.extend(t.talent_bb.iter().filter(|(key,_,_)|key.to_ascii_lowercase().starts_with(&prefix)).map(|(key,_,_)|key.clone()));
                paths.insert(a.path.clone());
            },
            Err(why)=>out.refused.push(format!("{}:StealAttributeAbility ({why})",a.path)),
        }
    }
    paths
}
