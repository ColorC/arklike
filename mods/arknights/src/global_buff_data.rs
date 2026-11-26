//! GlobalBuff uses the same literal BuffData and durability as other producers.
use serde_json::Value;

fn flag(raw: &Value, key: &str) -> Result<bool, String> {
    match raw.get(key) {
        Some(Value::Bool(value)) => Ok(*value),
        Some(v) if v.as_i64() == Some(0) => Ok(false),
        Some(v) if v.as_i64() == Some(1) => Ok(true),
        _ => Err(format!("GlobalBuff BuffData {key}: boolean source missing/invalid")),
    }
}

pub(crate) fn load(raw: &Value) -> Result<crate::prefab::PrefabBuff, String> {
    let durable = flag(raw, "isDurableBuff")?;
    for key in ["isDamageMissable", "isStunnable", "isFreezable", "isLevitatable",
                "isGroundBoundable", "takeSnapshotWhenExtend", "enableInitDirectionFromSource"] {
        if flag(raw,key)? { return Err(format!("GlobalBuff BuffData {key} Host not installed")); }
    }
    let mut data = crate::prefab::buff_of(raw);
    data.durable = durable;
    Ok(data)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    fn raw() -> Value {
        let assets: Value = serde_json::from_str(crate::rule_data_str!("level_global_assets.json")).unwrap();
        assets["prefabs"]["act27sisde_enemy_global_buff"]["_buffs"][0].clone()
    }
    /// Unit.DoFakeDeath L48-49: ClearWithWhiteList(buffsRetainedWhenReborn, false) keeps every
    /// durable instance's key ( L135, L185) even with an empty whitelist (neon a/REVIEW-B B2.1).
    #[test]
    fn fake_death_keeps_durable_buffs() {
        use crate::{attributes::{Attr,AttrSet,N_ATTR},event::{NullSink,Side},fp::Fp};
        let data=crate::c10e_tests::data().expect("gamedata required");
        let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-1","rogue_1");
        let mut battle=crate::battle::Battle::new(data,&snap,NullSink,false).unwrap();
        let mut attrs=[Fp::ZERO;N_ATTR];attrs[Attr::MaxHp.idx()]=Fp::from_int(100);
        let owner=battle.world.spawn(Side::Enemy,1,(Fp::ZERO,Fp::ZERO),AttrSet::new(attrs));
        battle.world.unit_meta[owner as usize].native_kind="Enemy";
        battle.buffs.ensure_owner(owner);
        let mut add=|key:&str,durable:bool|{
            let mut source=raw();
            source["templateKey"]="empty".into();
            source["buffKey"]=key.into();
            if !durable {source["isDurableBuff"]=0.into();}
            let literal=load(&source).unwrap();
            let bound=crate::component::bind_buff(&literal,&|_|None,true,true).unwrap().unwrap();
            assert_eq!(bound.graph.as_ref().is_some_and(|g|g.literal_durable),durable);
            let spec=crate::systems::components::spec_of(&bound,crate::buff::SourceKind::LevelGlobal,&mut battle.programs);
            let spec=battle.buffs.register(spec);
            battle.add_buff(spec,owner,None).unwrap()
        };
        let durable=add("text_reborn_durable",true);
        let temporary=add("text_reborn_temporary",false);
        battle.enemy_reborn_clear(owner,None);
        assert!(!battle.buffs.insts[durable as usize].finished);
        assert!(battle.buffs.insts[temporary as usize].finished);
    }

    #[test]
    fn durable_flag_reaches_the_shared_spec_and_clear_all_consumer() {
        use crate::{attributes::{Attr,AttrSet,N_ATTR},event::{NullSink,Side},fp::Fp};
        let data=crate::c10e_tests::data().expect("gamedata required");
        let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-1","rogue_1");
        let mut battle=crate::battle::Battle::new(data,&snap,NullSink,false).unwrap();
        let mut attrs=[Fp::ZERO;N_ATTR];attrs[Attr::MaxHp.idx()]=Fp::from_int(100);
        let owner=battle.world.spawn(Side::Enemy,1,(Fp::ZERO,Fp::ZERO),AttrSet::new(attrs));
        battle.world.unit_meta[owner as usize].native_kind="Enemy";
        battle.buffs.ensure_owner(owner);
        let mut source=raw();
        // Isolate BuffData's durability from the actual prefab's independent
        // tile-paint actions; the input flags remain the original asset values.
        source["templateKey"]="empty".into();
        source["buffKey"]="text_global_durable".into();
        let bind=|raw:&Value| {
            let literal=load(raw).unwrap();
            crate::component::bind_buff(&literal,&|_|None,true,true).unwrap().unwrap()
        };
        let durable=bind(&source);
        assert!(durable.graph.as_ref().unwrap().literal_durable);
        let spec=crate::systems::components::spec_of(&durable,crate::buff::SourceKind::LevelGlobal,&mut battle.programs);
        let spec=battle.buffs.register(spec);
        let durable_id=battle.add_buff(spec,owner,None).unwrap();
        source["isDurableBuff"]=0.into();source["buffKey"]="text_global_temporary".into();
        let temporary=bind(&source);
        let spec=crate::systems::components::spec_of(&temporary,crate::buff::SourceKind::LevelGlobal,&mut battle.programs);
        let spec=battle.buffs.register(spec);
        let temporary_id=battle.add_buff(spec,owner,None).unwrap();
        source["buffKey"]="text_global_keep".into();
        let kept=bind(&source);
        let spec=crate::systems::components::spec_of(&kept,crate::buff::SourceKind::LevelGlobal,&mut battle.programs);
        let spec=battle.buffs.register(spec);
        let kept_id=battle.add_buff(spec,owner,None).unwrap();
        source["buffKey"]="text_global_durable".into();
        let same_key=bind(&source);
        let spec=crate::systems::components::spec_of(&same_key,crate::buff::SourceKind::LevelGlobal,&mut battle.programs);
        let spec=battle.buffs.register(spec);
        let same_key_id=battle.add_buff(spec,owner,None).unwrap();
        let cx=crate::systems::nodes::Ctx{target:Some(owner),..Default::default()};
        let clear=|durable,retained|crate::enemy_buff_lifecycle_hosts::Plan::Clear{at:crate::nodes::Role::Target,durable,retained};
        assert!(battle.run_buff_lifecycle_host(&cx,&clear(false,vec![Some("text_global_keep".into())])));
        assert!(!battle.buffs.insts[durable_id as usize].finished);
        assert!(!battle.buffs.insts[same_key_id as usize].finished);
        assert!(!battle.buffs.insts[kept_id as usize].finished);
        assert!(battle.buffs.insts[temporary_id as usize].finished);
        assert!(battle.run_buff_lifecycle_host(&cx,&clear(true,vec![Some("text_global_keep".into())])));
        assert!(battle.buffs.insts[durable_id as usize].finished);
        assert!(battle.buffs.insts[same_key_id as usize].finished);
        assert!(!battle.buffs.insts[kept_id as usize].finished);
        // PC91 ClearAllBuffs routes null/empty whitelist to Clear(false),
        // where the boolean is immediatelyFinishEffect, NOT durability.
        let mut source=raw();source["templateKey"]="empty".into();
        let durable=bind(&source);
        let spec=crate::systems::components::spec_of(&durable,crate::buff::SourceKind::LevelGlobal,&mut battle.programs);
        let spec=battle.buffs.register(spec);
        let id=battle.add_buff(spec,owner,None).unwrap();
        assert!(battle.run_buff_lifecycle_host(&cx,&clear(false,vec![])));
        assert!(battle.buffs.insts[id as usize].finished);
        assert!(battle.buffs.insts[kept_id as usize].finished);
        assert!(battle.refused.is_empty(),"{:?}",battle.refused);
    }
    #[test]
    fn invalid_or_missing_durability_and_unhosted_flags_still_refuse() {
        let mut source=raw();
        source.as_object_mut().unwrap().remove("isDurableBuff");
        assert!(load(&source).unwrap_err().contains("isDurableBuff"));
        source["isDurableBuff"]="unknown".into();
        assert!(load(&source).is_err());
        source["isDurableBuff"]=1.into();source["isDamageMissable"]=1.into();
        assert!(load(&source).unwrap_err().contains("isDamageMissable"));
    }
    #[test]
    fn clear_node_retains_the_authored_nullable_key_list() {
        use crate::{enemy_buff_lifecycle_hosts::Plan,nodes::Op};
        for (raw, expected) in [(Value::Null,vec![]),
            (serde_json::json!([]),vec![]),
            (serde_json::json!([null,"keep","keep"]),vec![None,Some("keep".into()),Some("keep".into())])] {
            let node=serde_json::json!({"_targetType":"TARGET","_alsoRemoveDurableBuff":false,"_retainedBuffsWhenClear":raw});
            let op=crate::enemy_buff_lifecycle_hosts::compile("ClearAllBuffs",&node,&|_|None).unwrap().unwrap();
            let Op::BuffLifecycle(plan)=op else {panic!("wrong node")};
            let Plan::Clear{retained,..}=*plan else {panic!("wrong plan")};
            assert_eq!(retained,expected);
        }
        let missing=serde_json::json!({"_targetType":"TARGET","_alsoRemoveDurableBuff":false});
        assert!(crate::enemy_buff_lifecycle_hosts::compile("ClearAllBuffs",&missing,&|_|None).unwrap().is_err());
    }
}
