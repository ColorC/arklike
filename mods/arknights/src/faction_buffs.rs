//! Act27SideBattleManager.RefreshEntityBuffs 79e000 gameplay Buff lists.
//! Buffs are compiled and run by the ordinary BuffStore, including toggle actions.
use std::collections::BTreeMap;
use crate::{battle::Battle, buff::{BuffUid, SpecId, SourceKind}, event::{Side, Sink},
    faction_tiles::TileSide, world::Uid};
use serde_json::Value;

/// Exact source bodies, shared by all Buff consumers of these templates.
pub(crate) fn template_info(key:&str)->Option<&'static crate::prefab::TemplateInfo> {
    static TABLE:std::sync::OnceLock<BTreeMap<String,crate::prefab::TemplateInfo>>=std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let raw:Value=serde_json::from_str(crate::rule_data_str!("environment_buff_templates.json")).expect("extracted environment template closure");
        raw["templates"].as_object().expect("template map").iter().map(|(key,body)| {
            let mut kinds=Vec::new();crate::prefab::node_kinds(&body["eventToActions"],&mut kinds);
            kinds.sort();kinds.dedup();
            (key.clone(),crate::prefab::TemplateInfo {kinds,body:Some(body.clone()),
                on_event_priority:body.get("onEventPriority").cloned()})
        }).collect()
    }).get(key)
}

#[derive(Clone, Debug, Default)]
pub struct SideBuffLists {
    pub toggle_ally: Vec<SpecId>, pub toggle_enemy: Vec<SpecId>,
    pub ally: Vec<SpecId>, pub enemy: Vec<SpecId>,
    pub city_ally: Vec<SpecId>, pub city_enemy: Vec<SpecId>,
}
#[derive(Clone, Debug)]
pub struct OwnedTileBuffs {
    /// Tile which actually attached these persistent buffs (same-side movement
    /// does not remove/reapply native Buffs, 79e000 cachedType early return).
    pub tile: usize,
    pub tile_side: TileSide,
    pub unit_side: Side,
    pub ids: Vec<BuffUid>,
}
#[derive(Clone, Debug, Default)]
pub struct FactionBuffHost {
    pub configs: Vec<SideBuffLists>,
    pub owned: BTreeMap<Uid, OwnedTileBuffs>,
    pub game_city: bool,
}

impl<S: Sink> Battle<S> {
    /// No manager admission here. Managers supply the authored configs and the
    /// actual GlobalEnvSystem blackboard, not a fixed per-level parameter table.
    pub(crate) fn compile_faction_buff_host(&mut self, configs: &[Value], board: &[(String, f64, Option<String>)], game_city: bool)
        -> Result<FactionBuffHost, String> {
        if configs.len() != 2 { return Err("Act27SideMechanismConfig requires ALLY/ENEMY entries".into()); }
        let _strings = crate::component::AbilityBbStr::set(board.iter().filter_map(|(k,_,s)|s.as_ref().map(|s|(k.clone(),s.clone()))).collect());
        let lookup = |key: &str| board.iter().find(|(k,_,_)| k.eq_ignore_ascii_case(key)).map(|(_,v,_)| *v);
        let mut result = FactionBuffHost::default();
        result.game_city = game_city;
        for config in configs {
            let mut lists = SideBuffLists::default();
            for (key, enemy, output) in [
                ("buffToAllyOnToggle", false, &mut lists.toggle_ally),
                ("buffToEnemyOnToggle", true, &mut lists.toggle_enemy),
                ("buffsToAlly", false, &mut lists.ally),
                ("buffsToEnemy", true, &mut lists.enemy),
                ("buffsToAllyGameCity", false, &mut lists.city_ally),
                ("buffsToEnemyGameCity", true, &mut lists.city_enemy),
            ] {
                // Get_isGameCityMode gates these original lists; absent host
                // support in an unexecuted mode does not reject an ordinary run.
                if !game_city && matches!(key, "buffsToAllyGameCity"|"buffsToEnemyGameCity") { continue; }
                for raw in config[key].as_array().ok_or_else(||format!("Act27 BuffData list {key} missing"))? {
                    let literal = crate::global_buff_data::load(raw)?;
                    let bound = crate::component::bind_buff(&literal, &lookup, enemy, true)?
                        .ok_or_else(||format!("Act27 BuffData {} was not compiled", literal.key))?;
                    let spec = crate::systems::components::spec_of(&bound, SourceKind::Tile, &mut self.programs);
                    if let Some(graph) = &spec.graph { self.graph_ev_mask |= graph.ev_mask(); }
                    let id = self.buffs.register(spec);
                    if !bound.peek.is_empty() { self.spec_peek.insert(id, bound.peek.clone()); }
                    output.push(id);
                }
            }
            result.configs.push(lists);
        }
        self.has_programs |= !self.programs.is_empty();
        Ok(result)
    }

    /// Remove exactly this producer's retained IDs. Same-key buffs from other
    /// tiles/managers/sources are never removed by key.
    pub(crate) fn faction_buffs_leave(&mut self, manager: &str, uid: Uid) -> Result<(),String> {
        let old = self.environments.faction_buffs.get_mut(manager).and_then(|host|host.owned.remove(&uid));
        if let Some(old) = old { for id in old.ids {
            let epoch=self.node_refusal_epoch;
            self.remove_buff(id, "env_faction_leave");
            if epoch!=self.node_refusal_epoch {return Err("native faction Buff leave callback refused".into());}
        } }
        Ok(())
    }

    pub(crate) fn faction_buffs_finish(&mut self, uid: Uid) -> Result<(),String> {
        for manager in self.environments.faction_buffs.keys().cloned().collect::<Vec<_>>() {
            self.faction_buffs_leave(&manager,uid)?;
        }
        Ok(())
    }

    pub(crate) fn faction_buffs_refresh(&mut self, manager: &str, uid: Uid, tile: usize,
        mut tile_side: TileSide, on_toggle: bool) -> Result<(), String> {
        let u = uid as usize;
        if !self.world.alive.get(u).copied().unwrap_or(false) { return Ok(()); }
        // Enemy.changeableMotionMode == FLY cannot receive steam bonuses.
        if self.world.enemy[u].is_some() && self.changeable_motion_mode(uid) == 1 {
            tile_side = TileSide::None;
        }
        let side = self.world.side[u];
        let host = self.environments.faction_buffs.get(manager).ok_or("faction Buff host absent")?;
        let game_city = host.game_city;
        if host.owned.get(&uid).is_some_and(|old|old.tile_side == tile_side && old.unit_side == side) { return Ok(()); }
        let lists = if tile_side == TileSide::None { None }
            else { Some(host.configs.get(tile_side as usize).ok_or("faction Buff config absent")?.clone()) };
        self.faction_buffs_leave(manager, uid)?;
        let Some(lists) = lists else { return Ok(()); };
        let (toggles, mut persistent, city) = match side {
            Side::Ally => (lists.toggle_ally, lists.ally, lists.city_ally),
            Side::Enemy => (lists.toggle_enemy, lists.enemy, lists.city_enemy),
            Side::Neutral => (vec![], vec![], vec![]),
        };
        if game_city { persistent.extend(city); }
        if on_toggle { for spec in toggles {
            let epoch=self.node_refusal_epoch;
            self.add_buff(spec, uid, None);
            if epoch!=self.node_refusal_epoch {return Err("native faction toggle Buff callback refused".into());}
        } }
        // Toggle graphs may finish the entity. Native _IsEntityValid is
        // rechecked before AddBuffsToIdList and before caching the side.
        if !self.world.alive[u] { return Ok(()); }
        let mut ids = Vec::new();
        for spec in persistent {
            let epoch=self.node_refusal_epoch;
            if let Some(id) = self.add_buff(spec, uid, None) { ids.push(id); }
            if epoch!=self.node_refusal_epoch {return Err("native faction persistent Buff callback refused".into());}
            if !self.world.alive[u] { return Ok(()); }
        }
        self.environments.faction_buffs.get_mut(manager).ok_or("faction Buff host removed during callback")?
            .owned.insert(uid, OwnedTileBuffs { tile, tile_side, unit_side: side, ids });
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::event::NullSink;
    const MANAGER:&str="source_act27_fixture";

    fn fixture()->(Battle<NullSink>,Uid) {
        let data=crate::c10e_tests::data().expect("actual Buff host fixture requires gamedata");
        let mut battle=Battle::new(data,&crate::c13_tests::basic(),NullSink,false).unwrap();
        let uid=loop {
            battle.tick();
            if let Some(&uid)=battle.live_ops.first(){break uid;}
            assert!(battle.frame<100,"actual deploy must execute");
        };
        let asset:Value=serde_json::from_str(crate::rule_data_str!("env_system_assets.json")).unwrap();
        let components=asset["entities"]["env_007_act27side"]["components"].as_array().unwrap();
        let config=components.iter().find(|c|c["class"]=="Act27SideBattleManager").unwrap()["fields"]["_configs"].as_array().unwrap();
        // Actual ro6_c_2 manager operands, read from the unchanged source file.
        let root=crate::default_gamedata(&crate::repo_root());
        let raw:Value=serde_json::from_str(&std::fs::read_to_string(root.join("levels/obt/roguelike/ro6/level_rogue6_c-2.json")).unwrap()).unwrap();
        let rune=raw["runes"].as_array().unwrap().iter().find(|r|r["key"]=="env_system_new").unwrap();
        let board=rune["blackboard"].as_array().unwrap().iter().map(|r|(
            r["key"].as_str().unwrap().to_owned(),r["value"].as_f64().unwrap(),r["valueStr"].as_str().map(str::to_owned))).collect::<Vec<_>>();
        let host=battle.compile_faction_buff_host(config,&board,false).expect("all original ordinary-mode Buff lists must compile");
        battle.environments.faction_buffs.insert(MANAGER.into(),host);
        (battle,uid)
    }

    #[test]
    fn synchronous_toggle_persistent_and_disable_refusals_propagate_without_owned_cache() {
        use crate::nodes::{Ev,Graph,Op,Role};
        for (event,toggle) in [(Ev::BuffStart,true),(Ev::BuffStart,false),(Ev::BuffDisable,false)] {
            let(mut b,uid)=fixture();let tile=b.faction_root_tile_index(uid).unwrap();
            b.world.unit_meta[uid as usize].player_side=1;
            let graph=Graph{events:vec![(event,vec![Op::FilterPlayerSide{at:Role::BuffOwner,src:None,map_layer:true,target_side:false,source_side:false}])],..Default::default()};
            b.graph_ev_mask|=graph.ev_mask();
            let mut spec=crate::buff::BuffSpec::simple("callback_refusal_probe",SourceKind::Tile,None,vec![]);
            spec.trigger_actions_known_empty=true;spec.native_ability_events_empty=true;
            spec.graph=Some(std::sync::Arc::new(graph));
            let spec=b.buffs.register(spec);
            let host=b.environments.faction_buffs.get_mut(MANAGER).unwrap();
            host.configs=vec![SideBuffLists::default();2];
            if toggle {host.configs[TileSide::Ally as usize].toggle_ally.push(spec);}
            else {host.configs[TileSide::Ally as usize].ally.push(spec);}
            let epoch=b.node_refusal_epoch;
            if event==Ev::BuffDisable {
                b.faction_buffs_refresh(MANAGER,uid,tile,TileSide::Ally,false).unwrap();
                assert!(b.faction_buffs_leave(MANAGER,uid).is_err());
            } else {
                assert!(b.faction_buffs_refresh(MANAGER,uid,tile,TileSide::Ally,toggle).is_err());
            }
            assert_ne!(b.node_refusal_epoch,epoch);
            assert!(!b.environments.faction_buffs[MANAGER].owned.contains_key(&uid));
        }
    }

    #[test]
    fn deferred_finish_reports_host_refusal_at_native_container_cleanup() {
        use crate::nodes::{Ev,Graph,Op,Role};
        let(mut b,uid)=fixture();let tile=b.faction_root_tile_index(uid).unwrap();
        b.world.unit_meta[uid as usize].player_side=1;
        let graph=Graph{events:vec![(Ev::BuffFinish,vec![Op::FilterPlayerSide{at:Role::BuffOwner,src:None,map_layer:true,target_side:false,source_side:false}])],..Default::default()};
        let mut spec=crate::buff::BuffSpec::simple("deferred_finish_refusal_probe",SourceKind::Tile,None,vec![]);
        spec.trigger_actions_known_empty=true;spec.native_ability_events_empty=true;
        spec.graph=Some(std::sync::Arc::new(graph));
        let spec=b.buffs.register(spec);
        let host=b.environments.faction_buffs.get_mut(MANAGER).unwrap();
        host.configs=vec![SideBuffLists::default();2];
        host.configs[TileSide::Ally as usize].ally.push(spec);
        b.faction_buffs_refresh(MANAGER,uid,tile,TileSide::Ally,false).unwrap();
        let ids=b.environments.faction_buffs[MANAGER].owned[&uid].ids.clone();
        assert_eq!(ids.len(),1);
        let epoch=b.node_refusal_epoch;
        // RemoveBuff6c8ad0 calls MarkFinish6cfa80, which disables immediately.
        // OnFinish belongs to later BuffContainer cleanup, not this call.
        b.faction_buffs_leave(MANAGER,uid).unwrap();
        assert_eq!(b.node_refusal_epoch,epoch);
        assert!(b.buffs.insts[ids[0] as usize].finished);
        assert!(b.buffs.pending_finishes.contains_key(&ids[0]));
        assert!(!b.environments.faction_buffs[MANAGER].owned.contains_key(&uid));
        b.flush_finished_buffs_native(uid);
        assert_ne!(b.node_refusal_epoch,epoch);
        assert!(!b.buffs.pending_finishes.contains_key(&ids[0]));
        let after=b.node_refusal_epoch;
        b.flush_finished_buffs_native(uid);
        assert_eq!(b.node_refusal_epoch,after,"native OnFinish executes only once");
    }

    #[test]
    fn original_buff_lists_attach_and_leave_removes_only_owned_uids() {
        let(mut b,uid)=fixture();
        let tile=b.faction_root_tile_index(uid).unwrap();
        b.faction_buffs_refresh(MANAGER,uid,tile,TileSide::Ally,false).unwrap();
        assert!(b.buffs.contains_enabled(uid,"act27side_ally_buff[ally]",None));
        let owned=b.environments.faction_buffs[MANAGER].owned[&uid].clone();
        assert_eq!(owned.tile,tile);
        assert_eq!(owned.ids.len(),1);
        assert!(b.buffs.spec_of(owned.ids[0]).graph.as_ref().unwrap().literal_durable);
        let mut outside=crate::buff::BuffSpec::simple("act27side_ally_buff[ally]",SourceKind::Talent,None,vec![]);
        outside.trigger_actions_known_empty=true;outside.native_ability_events_empty=true;
        let spec=b.buffs.register(outside);
        let unrelated=b.add_buff(spec,uid,None).unwrap();
        b.faction_buffs_leave(MANAGER,uid).unwrap();
        assert!(b.buffs.insts[owned.ids[0]as usize].finished);
        assert!(!b.buffs.insts[unrelated as usize].finished);
        assert!(!b.environments.faction_buffs[MANAGER].owned.contains_key(&uid));
    }

    #[test]
    fn tile_and_unit_side_changes_replace_lists_and_finish_cleans_the_owner() {
        let(mut b,uid)=fixture();let tile=b.faction_root_tile_index(uid).unwrap();
        b.faction_buffs_refresh(MANAGER,uid,tile,TileSide::Ally,false).unwrap();
        let old=b.environments.faction_buffs[MANAGER].owned[&uid].ids[0];
        b.faction_buffs_refresh(MANAGER,uid,tile,TileSide::Enemy,false).unwrap();
        assert!(b.buffs.insts[old as usize].finished);
        assert!(b.buffs.contains_enabled(uid,"act27side_enemy_buff[ally]",None));
        b.switch_unit_side(uid,Side::Enemy).unwrap();
        b.faction_buffs_refresh(MANAGER,uid,tile,TileSide::Enemy,false).unwrap();
        assert!(b.buffs.contains_enabled(uid,"act27side_enemy_buff[enemy]",None));
        let ids=b.environments.faction_buffs[MANAGER].owned[&uid].ids.clone();
        b.finish_unit(uid,None,"withdraw");
        assert!(!b.environments.faction_buffs[MANAGER].owned.contains_key(&uid));
        assert!(ids.iter().all(|&id|b.buffs.insts[id as usize].finished));
    }

    #[test]
    fn same_side_movement_retains_native_buff_identity_and_none_clears_it() {
        let(mut b,uid)=fixture();let tile=b.faction_root_tile_index(uid).unwrap();
        b.faction_buffs_refresh(MANAGER,uid,tile,TileSide::Ally,false).unwrap();
        let ids=b.environments.faction_buffs[MANAGER].owned[&uid].ids.clone();
        b.faction_buffs_refresh(MANAGER,uid,tile+1,TileSide::Ally,false).unwrap();
        assert_eq!(b.environments.faction_buffs[MANAGER].owned[&uid].ids,ids);
        assert_eq!(b.environments.faction_buffs[MANAGER].owned[&uid].tile,tile);
        b.faction_buffs_refresh(MANAGER,uid,tile+1,TileSide::None,false).unwrap();
        assert!(ids.iter().all(|&id|b.buffs.insts[id as usize].finished));
    }

    #[test]
    fn authored_toggle_executes_source_free_fire_damage_before_persistent_buff() {
        let(mut b,uid)=fixture();let tile=b.faction_root_tile_index(uid).unwrap();
        let hp=b.world.hp[uid as usize];
        b.faction_buffs_refresh(MANAGER,uid,tile,TileSide::Enemy,true).unwrap();
        assert!(b.world.hp[uid as usize]<hp,"original ally_damage=250 must reach damage settlement");
        assert_eq!(b.world.element[uid as usize].bar[3],crate::fp::Fp::from_int(350),"original ep_damage=350 FIRE uses no source and no environment shared flag");
        assert!(b.buffs.contains_enabled(uid,"act27side_enemy_buff[ally]",None));
    }
}
