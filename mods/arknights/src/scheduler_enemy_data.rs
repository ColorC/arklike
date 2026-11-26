//! Scheduler.Init97e950 -> _DoSpawnEnemyInternal986290/986030 data lookup.
//! The native map contains resolved declared EnemyData, not every enemy key
//! encountered while compiling an action. A template/cache key cannot create
//! a DB level-zero row or inherit its summoner's level.
//!
//! `sources` preserves the original loaded-entry order/keyInLevel and indexes.
//! Native inline/runtime extraLoadEnemies producers still need their actual
//! inputs/Hosts; an unproduced source stays unresolved, never a guessed row.
//! This is the shared lookup contract, not complete Scheduler.Init/creation.
use crate::data::EnemyTemplate;
use crate::systems::talent::TalentImpl;
use std::collections::BTreeSet;
use serde_json::Value;

pub(crate) fn ref_key(row:&Value)->Result<String,String> {
    let key=row.get("id").and_then(Value::as_str).filter(|s|!s.is_empty())
        .ok_or("native Scheduler original reference id missing")?;
    // get_keyInLevel24679d0 prefers a nonempty resolved alias. The current
    // source adapter has no resolved alias transport; do not silently use id.
    for alias in [row.get("alias"),row.get("overwrittenData").and_then(|v|v.get("alias"))].into_iter().flatten() {
        if !alias.is_null() && alias.as_str()!=Some("") {
            return Err(format!("native Scheduler alias/keyInLevel source for {key} not restored"));
        }
    }
    Ok(key.into())
}

pub(crate) fn validate_inline(raw:&Value)->Result<(),String> {
    match raw.get("enemies") {
        None|Some(Value::Null)=>Ok(()),
        Some(Value::Array(rows)) if rows.is_empty()=>Ok(()),
        _=>Err("native Scheduler inline EnemyData transport not restored".into()),
    }
}

pub(crate) fn lookup(sources:&[(String,usize)],key:&str)->Option<usize> {
    sources.iter().find(|(candidate,_)|candidate==key).map(|(_,index)|*index)
}

/// LEnemyKeyReplace changes the requested key even when that source is
/// unavailable. Never keep the old enemy as a replacement fallback.
pub(crate) fn replace_enemy_keys(level:&mut crate::data::Level) {
    let pairs=level.enemy_replace.clone();
    if pairs.is_empty(){return;}
    let complete=pairs.iter().all(|(_,to)|lookup(&level.summon_index,to).is_some());
    for wave in &mut level.waves {
        for fragment in &mut wave.fragments {
            for action in fragment.actions.iter_mut().filter(|a|a.ty==0||a.ty==5) {
                if let Some((_,to))=pairs.iter().find(|(from,_)|*from==action.key) {
                    action.key=to.clone();
                    if action.ty==0 {action.enemy=lookup(&level.summon_index,to);}
                }
            }
        }
    }
    if complete {
        level.load_refusals.retain(|(m,key)|!(*m==crate::backend::Mech::RuneOther&&key=="level_enemy_replace"));
    } else if !level.load_refusals.iter().any(|(m,key)|*m==crate::backend::Mech::RuneOther&&key=="level_enemy_replace") {
        level.load_refusals.push((crate::backend::Mech::RuneOther,"level_enemy_replace".into()));
    }
}

pub(crate) fn bind(enemies: &mut [EnemyTemplate], sources: &[(String, usize)])
    -> Result<Vec<(String, usize)>, String>
{
    let mut seen=BTreeSet::new();
    for (key,index) in sources {
        if *index>=enemies.len() {
            return Err(format!("native Scheduler EnemyData source {key}: index unavailable"));
        }
        if !seen.insert(key.as_str()) {
            return Err(format!("native Scheduler EnemyData duplicate keyInLevel {key}"));
        }
    }
    for owner in enemies.iter_mut() {
        for talent in &mut owner.talents {
            if let TalentImpl::DeadSpawn {enemy_key,enemy,..}=talent {
                if let Some((_,index))=sources.iter().find(|(key,_)|key==enemy_key) {
                    *enemy=*index;
                } else {
                    *enemy=usize::MAX;
                    let reason=format!("DeadSpawn.enemy_key({enemy_key}): original Scheduler EnemyData source unavailable");
                    if !owner.talent_refused.contains(&reason) {owner.talent_refused.push(reason);}
                }
            }
        }
    }
    // TryGetValue is exact and has no candidate/dependency-list restriction.
    // Runtime callers retain their explicit missing-source refusal on a miss.
    Ok(sources.to_vec())
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;
    fn level()->crate::data::Level {
        let snap=crate::c10e_tests::snap("rogue_5","ro5_sv_1_b_dlc1",
            &json!("Obt/Roguelike/RO5/DLC1/level_rogue5_sv-1-b_dlc1"));
        crate::data::Level::load(crate::c10e_tests::data().unwrap(),&snap).unwrap()
    }

    #[test]
    fn all_original_refs_are_indexed_and_keep_the_actual_level_two_stats() {
        let level=level();
        let data=crate::c10e_tests::data().unwrap();
        let raw:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(
            data.level_path(&level.level_id)).unwrap()).unwrap();
        for row in raw["enemyDbRefs"].as_array().unwrap() {
            let key=row["id"].as_str().unwrap();
            let (_,index)=level.summon_index.iter().find(|(k,_)|k==key)
                .unwrap_or_else(||panic!("original Scheduler source not indexed: {key}"));
            assert_eq!(level.enemies[*index].key,key);
        }
        let (_,index)=level.summon_index.iter().find(|(k,_)|k=="enemy_2106_dyremy").unwrap();
        let enemy=&level.enemies[*index];
        assert_eq!(enemy.max_hp,crate::fp::Fp::from_int(23_400));
        assert_eq!(enemy.atk,crate::fp::Fp::from_int(1_320));
        assert_eq!(enemy.def,crate::fp::Fp::from_int(1_080));
        assert_eq!(level.enemies.iter().filter(|e|e.key==enemy.key).count(),1);
    }

    #[test]
    fn a_cached_asset_or_parent_level_cannot_forge_a_scheduler_data_entry() {
        let level=level();
        let mut parent=level.enemies[0].clone();
        let mut cache=parent.clone();cache.key="cached_without_native_source".into();
        parent.talents=vec![TalentImpl::DeadSpawn {
            enemy_key:cache.key.clone(),enemy:1,cnt:1}];
        parent.summon_keys=vec![cache.key.clone()];
        let mut enemies=vec![parent,cache];
        let sources=vec![(enemies[0].key.clone(),0)];
        let index=bind(&mut enemies,&sources).unwrap();
        assert_eq!(index,sources);
        assert!(!index.iter().any(|(key,_)|key=="cached_without_native_source"));
        assert!(matches!(enemies[0].talents[0],TalentImpl::DeadSpawn {enemy:usize::MAX,..}));
        assert!(enemies[0].talent_refused.iter().any(|r|r.contains("original Scheduler EnemyData source unavailable")));
    }

    #[test]
    fn key_in_level_is_preserved_and_invalid_native_map_entries_reject() {
        let level=level();let mut enemies=vec![level.enemies[0].clone()];
        let sources=vec![("actual_key_in_level".into(),0)];
        assert_eq!(bind(&mut enemies,&sources).unwrap(),sources);
        assert!(bind(&mut enemies,&[("duplicate".into(),0),("duplicate".into(),0)]).is_err());
        assert!(bind(&mut enemies,&[("unproduced".into(),1)]).is_err());
    }

    #[test]
    fn unproduced_alias_and_inline_sources_cannot_be_read_as_ordinary_ids() {
        assert_eq!(ref_key(&json!({"id":"source"})).unwrap(),"source");
        assert!(ref_key(&json!({"id":"source","alias":"other"})).is_err());
        assert!(ref_key(&json!({"id":"source","overwrittenData":{"alias":"other"}})).is_err());
        assert!(validate_inline(&json!({"enemies":[]})).is_ok());
        assert!(validate_inline(&json!({"enemies":[{"key":"inline_source"}]})).is_err());
        let sources=vec![("actual_declared".into(),0)];
        assert_eq!(lookup(&sources,"actual_declared"),Some(0));
        assert_eq!(lookup(&sources,"asset_cache_only"),None);
    }

    #[test]
    fn key_replacement_cannot_publish_a_cache_entry_or_keep_the_old_enemy() {
        let mut level=level();
        let from=level.waves.iter().flat_map(|w|&w.fragments).flat_map(|f|&f.actions)
            .find(|a|a.ty==0).unwrap().key.clone();
        let mut cached=level.enemies[0].clone();cached.key="unbacked_replacement".into();
        level.enemies.push(cached);
        level.enemy_replace=vec![(from,"unbacked_replacement".into())];
        replace_enemy_keys(&mut level);
        let action=level.waves.iter().flat_map(|w|&w.fragments).flat_map(|f|&f.actions)
            .find(|a|a.key=="unbacked_replacement").unwrap();
        assert_eq!(action.enemy,None,"an unavailable replacement must not spawn the old enemy or cache entry");
        assert!(level.load_refusals.iter().any(|(m,key)|*m==crate::backend::Mech::RuneOther&&key=="level_enemy_replace"));
    }

    #[test]
    fn a_buff_key_without_the_native_extra_data_producer_does_not_load_db_level_zero() {
        let mut snap=crate::c10e_tests::snap("rogue_5","ro5_sv_1_b_dlc1",
            &json!("Obt/Roguelike/RO5/DLC1/level_rogue5_sv-1-b_dlc1"));
        // This is an original global Buff key recognized by the old asset
        // scan. There is deliberately no LAddEnemyData producer/reference.
        snap.roguelike_input.outer_buffs=vec![json!({"key":"global_buff_normal","blackboard":[
            {"key":"key","value":0,"valueStr":"rogue_4_relic_encounter_5"},
            {"key":"enemy_key","value":0,"valueStr":"enemy_1004_mslime"}
        ]})];
        let level=crate::data::Level::load(crate::c10e_tests::data().unwrap(),&snap).unwrap();
        assert!(!level.enemies.iter().any(|e|e.key=="enemy_1004_mslime"));
        assert!(!level.summon_index.iter().any(|(key,_)|key=="enemy_1004_mslime"));
    }
}
