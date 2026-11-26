//! [STUB GloballUniqueBuffAbility] A running ability owns one selected
//! recipient and the exact BuffUID it created, across ordinary cast endings.
use crate::{battle::Battle, component::CBuff, event::Sink, prefab::{Comp, EnemyPrefab}, world::Uid};
use std::{collections::BTreeMap, sync::Arc};

pub(crate) fn merge_fields(fields: &mut crate::enemy_casting_buff::FieldFile) {
    let incoming: crate::enemy_casting_buff::FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_global_unique_environment_hosts_fields.json")).expect("global unique environment fields");
    for (key, components) in incoming.enemies {
        let current = fields.enemies.entry(key).or_default();
        for component in components {
            current.retain(|old| old.component_index != component.component_index);
            current.push(component);
        }
    }
    fields.templates.extend(incoming.templates);
    for (key, clips) in incoming.animations { fields.animations.entry(key).or_default().extend(clips); }
}

#[derive(Clone, Debug)]
pub(crate) struct Unique {
    buff: CBuff,
    selector: Arc<crate::selector_runtime::SelectorSpec>,
    tile: Option<Comp>,
    remove_empty: bool,
}
pub(crate) fn compile(p: &EnemyPrefab, a: &Comp, bb: &dyn Fn(&str)->Option<f64>) -> Result<Option<Unique>,String> {
    if a.class != "GloballUniqueBuffAbility" { return Ok(None); }
    if a.opt_i64("_interruptible")!=0 {return Err("unique interruptible spell branch is not hosted".into());}
    let selector = Arc::new(crate::selector_runtime::compile_selector(p,a,bb)?);
    let tile = if a.opt_i64("_useTileSelectorForSearchCharacter") != 0 {
        if selector.class != "MostCharacterSurroundTileSelector" { return Err("unique tile selector class unsupported".into()); }
        Some(p.at(&selector.range_path).find(|c| c.class==selector.class).ok_or("unique tile selector missing")?.clone())
    } else {
        if selector.tile_only { return Err("unique tile selector requires character search".into()); }
        None
    };
    let raw = a.buffs.get("_uniqueBuff").filter(|b| b.len()==1).and_then(|b| b.first()).ok_or("unique Buff must be one authored BuffData")?;
    let buff = crate::enemy_casting_buff::bind_literal(raw,bb,true,true)?.ok_or("unique Buff data missing")?;
    Ok(Some(Unique { buff, selector, tile, remove_empty:a.opt_i64("_removeBuffsIfNoValidTarget")!=0 }))
}
#[derive(Clone, Debug)]
struct Running { plan: Unique, target: Option<Uid>, buff: Option<u32>, spec:u32 }
#[derive(Clone, Debug, Default)]
pub(crate) struct State { running:BTreeMap<(Uid,String),Running> }

impl<S:Sink> Battle<S> {
    pub(crate) fn unique_spell(&mut self,owner:Uid,path:&str,plan:&Unique)->Result<(),String> {
        let key=(owner,path.to_string());
        if !self.enemy_casting_held.unique_state.running.contains_key(&key) {
            let spec=self.buffs.register(crate::systems::components::spec_of(&plan.buff,crate::buff::SourceKind::EnemyTalent,&mut self.programs));
            self.enemy_casting_held.unique_state.running.insert(key.clone(),Running{plan:plan.clone(),target:None,buff:None,spec});
        }
        self.unique_update_one(owner,path)
    }
    fn unique_update_one(&mut self,owner:Uid,path:&str)->Result<(),String> {
        let key=(owner,path.to_string());
        let Some(mut state)=self.enemy_casting_held.unique_state.running.get(&key).cloned() else {return Ok(());};
        let target=if let Some(raw)=&state.plan.tile {
            let cells=self.skill_object_surround_tiles(raw)?;
            cells.first().and_then(|cell|self.world.registered_units.iter().copied().find(|&u|{
                self.world.alive[u as usize] && !self.world.disappeared[u as usize]
                    && self.world.side[u as usize]==crate::event::Side::Ally
                    && (self.world.unit_meta[u as usize].actual_character || self.world.op[u as usize].is_some())
                    && crate::world::World::cell_of(self.world.pos[u as usize])==*cell
            }))
        } else {self.find_selector_targets_rng(owner,owner,&state.plan.selector,&[])?.first().copied()};
        // : unchanged recipient keeps its instance. No-target only
        // clears when the authored flag requests it. Replacement removes
        // this ability's returned UID, never another source's same-key Buff.
        if target!=state.target && (target.is_some() || state.plan.remove_empty) {
            if let Some(id)=state.buff.take(){self.remove_buff(id,"unique_target_changed");}
            state.target=target;
            if let Some(target)=target {
                let epoch=self.node_refusal_epoch;
                state.buff=self.add_buff(state.spec,target,Some(owner));
                if epoch!=self.node_refusal_epoch {return Err("unique target Buff attachment refused".into());}
            }
        }
        self.enemy_casting_held.unique_state.running.insert(key,state);
        Ok(())
    }
    pub(crate) fn unique_update(&mut self,owner:Uid) {
        let paths=self.enemy_casting_held.unique_state.running.keys().filter(|(u,_)|*u==owner).map(|(_,p)|p.clone()).collect::<Vec<_>>();
        for path in paths {
            if let Err(why)=self.unique_update_one(owner,&path){self.refuse(crate::backend::Mech::Component,why);}
        }
    }
    pub(crate) fn unique_detach(&mut self,owner:Uid,path:Option<&str>) {
        let keys=self.enemy_casting_held.unique_state.running.keys().filter(|(u,p)|*u==owner&&path.is_none_or(|root|p==root||p.starts_with(&format!("{root}/")))).cloned().collect::<Vec<_>>();
        for key in keys {
            if let Some(state)=self.enemy_casting_held.unique_state.running.remove(&key){
                if let Some(id)=state.buff {self.remove_buff(id,"unique_ability_detached");}
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path="../../ak_game/tests/support/text_enemy_global_unique_runtime.rs"]
mod tests;
