//! [STUB BattleCharacterData/_ApplyFinalAttributes] Read-only reconstruction
//! of imported attribute composition. A complete known sum must equal the
//! actual imported field. No residual is assigned to a convenient source.
use crate::{attributes::{Attr, FormulaItem, Modifiers}, battle::Battle, data::GameData,
    event::Sink, fp::Fp, relic::{self, Effect}, snapshot::Snapshot, systems::relics::Prep};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

pub(super) fn build<S:Sink>(b:&Battle<S>,data:&GameData,snap:&Snapshot,prep:&Prep)->HashMap<usize,Vec<Value>> {
    let ri=&snap.roguelike_input;
    let (rows,missing)=relic::rows(&ri.relic_buffs,&ri.outer_buffs,&ri.extra_buffs);
    let mut counters=HashMap::new();
    let mut source_rows=Vec::new();
    for (i,row) in rows.iter().enumerate() {
        let counter=counters.entry((row.source.name(),row.owner.clone())).or_insert(0usize);
        let item=format!("{}#{}",row.owner,*counter);*counter+=1;
        let entry=prep.entries.get(missing.len()+i).filter(|e|e.source==row.source&&e.owner==row.owner&&e.key==row.key);
        source_rows.push((row,item,entry));
    }
    let mut out=HashMap::new();
    for (ti,sc) in snap.squad.iter().enumerate().filter(|(_,s)|s.battle_attributes.is_some()) {
        let t=&b.ops[ti];
        let base=data.evidence_base_attributes(sc);
        let mut all=BTreeMap::<Attr,Vec<Value>>::new();
        let mut gaps=Vec::<String>::new();
        if !missing.is_empty(){gaps.push("input contains unread relic rows; composition incomplete".into());}
        if !b.level.character_runes.is_empty(){gaps.push("character-rune preprocessing operands not yet recorded".into());}
        if b.ops[..b.n_squad].iter().any(|t|!t.relic_extra_professions.is_empty()) {
            gaps.push("equipment extra-profession selection operands not yet recorded".into());
        }
        for (row,item,entry) in &source_rows {
            let Some(entry)=entry else {gaps.push("compiled/input row association incomplete".into());continue;};
            let (sel,mods,count)=match &entry.effect {
                Some(Effect::CharAttr{sel,mods,cost,..}) => {
                    let mods:Vec<_>=mods.iter().copied().chain(cost.iter().map(|&(f,v)|(Attr::Cost,f,v))).collect();
                    (sel,mods,1)
                }
                Some(Effect::SquadAttr{sel,mods}) => {
                    let count=crate::systems::relics::predefined_profession_mask(sel)
                        .and_then(|mask|crate::systems::relics::predefined_squad_count(&b.ops[..b.n_squad],mask));
                    let Ok(count)=count else {gaps.push("squad attribute count unavailable".into());continue;};
                    (sel,mods.clone(),count)
                }
                Some(Effect::Remaining(_)) if row.key.starts_with("char_")||row.key.starts_with("layer_char_")||row.key.starts_with("misc_shuffle_") => {
                    gaps.push(format!("{}:{} preprocessing composition not yet recorded",row.owner,row.key));continue;
                }
                None if row.key.starts_with("char_attribute")||row.key.starts_with("char_squad_attribute")||row.key.starts_with("layer_char_") => {
                    if entry.result!="not_triggered" {gaps.push(format!("{}:{} has no compiled preprocessing operands",row.owner,row.key));}
                    continue;
                }
                _=>continue,
            };
            if !sel.char_ok_template(t){continue;}
            for (attr,formula,unit_value) in mods {
                let value=Fp::from_f32(unit_value.as_f32()*count as f32);
                all.entry(attr).or_default().push(json!({"source":row.source.name(),"owner":row.owner,
                    "item":item,"row":row.key,"attribute":attr.bb_key(),"formula":formula.name(),
                    "unit_value_raw":unit_value.raw(),"count":count,"value_raw":value.raw()}));
            }
        }
        let proofs=all.into_iter().map(|(attr,components)| {
            let base=base.as_ref().map_err(Clone::clone).and_then(|m|m.get(attr.bb_key()).cloned().ok_or("base field unavailable".into()));
            let imported=crate::character_runes::read_attribute(t,attr);
            let mut why=gaps.clone();
            if let Err(e)=&base {why.push(e.clone());}
            if let Err(e)=&imported {why.push(e.clone());}
            let mut modifiers=Modifiers::default();
            for c in &components {
                let formula=match c["formula"].as_str() {
                    Some("BASE_ADDITION")=>FormulaItem::BaseAddition,
                    Some("BASE_MULTIPLIER")=>FormulaItem::BaseMultiplier,
                    Some("BASE_FINAL_SCALER")=>FormulaItem::BaseFinalScaler,
                    _=>{why.push("non-base formula in imported composition".into());continue;}
                };
                modifiers.push(formula,Fp::from_raw(c["value_raw"].as_i64().unwrap()));
            }
            let expected=base.as_ref().ok().and_then(|v|v["progressed_raw"].as_i64()).map(|v| {
                let value=modifiers.evaluate(Fp::from_raw(v),attr);
                if matches!(attr,Attr::MaxHp|Attr::Atk|Attr::Def|Attr::Cost|Attr::BlockCnt) {
                    Fp::from_int(crate::systems::relics::write_integer_attribute(value))
                }else{Fp::from_f32(value.as_f32())}
            });
            if expected.is_none(){why.push("progressed base operand unavailable".into());}
            if expected.zip(imported.as_ref().ok().copied()).is_some_and(|(a,b)|a!=b) {
                why.push("known composition does not equal actual imported attribute".into());
            }
            json!({"schema":1,"attribute":attr.bb_key(),"base":base.ok(),"components":components,
                "expected_raw":expected.map(|v|v.raw()),"imported_raw":imported.ok().map(|v|v.raw()),
                "complete":why.is_empty(),"gaps":why})
        }).collect();
        out.insert(ti,proofs);
    }
    out
}
