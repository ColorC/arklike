//! Production Battle fixtures for attached selectors.
use crate::battle::Battle;
use crate::buff::{BuffSpec,SourceKind};
use crate::component::{CAbility,CKind,CRange};
use crate::event::{NullSink,Side};
use crate::fp::Fp;
use crate::nodes::{ChildBuff,Op,Role};
use crate::selector_runtime::SelectorSpec;
use crate::selector_source::TagBuffFilter;
use crate::systems::nodes::Ctx;
use std::sync::Arc;
fn battle()->(Battle<NullSink>,u32) {crate::c21_tests::battle_with_enemy().expect("gamedata+enemy required")}
fn probe(b:&mut Battle<NullSink>,x:i64,side:Side,category:i64,tag:&str)->u32 {
    let mut raw=[Fp::ZERO;crate::attributes::N_ATTR];raw[crate::attributes::Attr::MaxHp.idx()]=Fp::from_int(1000);
    let u=b.world.spawn(side,0,(Fp::from_int(x),Fp::ZERO),crate::attributes::AttrSet::new(raw));b.buffs.ensure_owner(u);
    b.world.unit_meta[u as usize].category=category;b.world.unit_meta[u as usize].filter_tags=vec![tag.into()];u
}
fn spec()->SelectorSpec {SelectorSpec {
    fixed_grid:None, class:"AdvancedSelectorWithTagAndBuffKey".into(),range:CRange::Circle(Fp::from_int(2)),range_path:"fixture".into(),self_only:false,host_only:false,tile_only:false,
    side:3,motion:3,category:2,ignore_target_free:false,force_ignore_camouflage:false,target_free_exempt:0,ignore_ally_target_free:false,ignore_heal_free:false,ignore_motion:false,exclude_owner:false,
    filter:TagBuffFilter{tag:"vgctrl".into(),..Default::default()},post:0,max:1,secondary:None,height:None,block_cnt_limit:None,post_class:None,
}}
fn attach(b:&mut Battle<NullSink>,e:u32,s:SelectorSpec) {
    let t=b.world.enemy[e as usize].unwrap().template as usize;
    b.level.enemies[t].comp.abilities.push(CAbility { skill_inactive: false,toggle_group:None,alias:"Select".into(),selector:Some(Arc::new(s)),path:"fixture".into(),class:"EmptyAbility".into(),kind:CKind::Dormant,talent:false,mode:None});
}
#[test]
fn non_range_selectors_do_not_require_an_unused_fixed_grid_but_range_consumers_do() {
    use crate::prefab::{Comp,EnemyPrefab};
    use serde_json::json;
    let path="fixture/selector";
    for class in ["SelfSelector","TileSelector","EnemyHostSelector","AdvancedSelector"] {
        let selector=Comp{path:path.into(),class:class.into(),kind:"selector".into(),opts:json!({"_targetSide":2,"_targetMotion":1,"_targetCategory":1}).as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect(),..Default::default()};
        let range=Comp{path:path.into(),class:"ConstBoxRange".into(),kind:"other".into(),opts:json!({"_rangeId":"unextracted_selector_fixture_range"}).as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect(),..Default::default()};
        let p=EnemyPrefab{comps:vec![selector,range],..Default::default()};
        let ability=Comp{opts:json!({"_selector":{"$ref":format!("{path}#{class}")}}).as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect(),..Default::default()};
        let result=crate::selector_runtime::compile_selector(&p,&ability,&|_|None);
        if class=="AdvancedSelector" {
            assert!(result.unwrap_err().contains("source grid not extracted"),"a consumed missing range must still refuse");
        }else{
            let s=result.expect("non-range selector must not read a fixed grid");
            assert!(s.fixed_grid.is_none());assert_eq!(s.range,CRange::Global);
            assert_eq!((s.self_only,s.tile_only,s.host_only),(class=="SelfSelector",class=="TileSelector",class=="EnemyHostSelector"));
        }
    }
}
#[test]
fn selector_buff_uses_four_distinct_roles_and_nonhealing_target_options() {
    let (mut b,owner)=battle();
    let source=probe(&mut b,0,Side::Ally,1,"");let centre=probe(&mut b,100,Side::Ally,1,"");
    let buff_source=probe(&mut b,0,Side::Ally,1,"");let target=probe(&mut b,101,Side::Enemy,2,"vgctrl");
    let farther=probe(&mut b,0,Side::Enemy,2,"vgctrl");
    b.world.abnormal[target as usize]=crate::buff::ABN_HEAL_FREE;
    attach(&mut b,owner,spec());
    let parent=b.buffs.register(BuffSpec::simple("parent",SourceKind::EnemyTalent,None,vec![]));
    let parent=b.add_buff(parent,source,Some(source)).unwrap();
    let child=crate::component::bind_buff(&crate::prefab::PrefabBuff{ override_on_event_priority: Some(true), on_event_priority: Some(serde_json::json!(0)),key:"selected".into(),life_type:2,max_stack:1,max_valid_stack:-1,..Default::default()},&|_|None,true,true).unwrap().unwrap();
    let cx=Ctx {buff:Some(parent),source:Some(source),target:Some(centre),modifier:Some((Some(owner),buff_source)),..Default::default()};
    assert!(b.run_list(&cx,&[Op::BuffViaSelector {source:Role::Source,centre:Role::Target,ability_from:Some(Role::ModifierSource),name:"Select".into(),override_source:true,buff_source:Role::ModifierTarget,exclude:None,buff:Some(ChildBuff(Arc::new(child))),derived:true,finish_if_parent_done:false,fail_if_empty:true,target_count:None}]));
    let added=*b.buffs.by_owner[target as usize].last().unwrap();assert_eq!(b.buffs.insts[added as usize].source,Some(buff_source));
    assert!(b.derived_buffs[&parent].contains(&added));assert!(b.buffs.by_owner[farther as usize].is_empty());
}
#[test]
fn global_cap_applies_to_real_world_before_tag_postfilter() {
    let (mut b,owner)=battle();let mut s=spec();s.range=CRange::Global;s.max=128;
    let first=probe(&mut b,0,Side::Ally,2,"other");
    for _ in 1..128 {probe(&mut b,0,Side::Ally,2,"other");}
    let last=probe(&mut b,0,Side::Ally,2,"vgctrl");
    assert!(b.find_selector_targets(owner,owner,&s,&[]).unwrap().is_empty());
    b.world.unregister_unit(first);
    assert_eq!(b.find_selector_targets(owner,owner,&s,&[]).unwrap(),[last],"native UnorderedArray removal puts last unit in first hole before global128 cap");
}
#[test]
fn native_enemy_host_selector_keeps_existing_hostlink_contract() {
    let (mut b,e)=battle();let host=probe(&mut b,0,Side::Ally,1,"");b.world.host[e as usize]=Some(host);
    let mut s=spec();s.host_only=true;
    assert_eq!(b.find_selector_targets(e,e,&s,&[]).unwrap(),[host]);
    b.world.alive[host as usize]=false;assert!(b.find_selector_targets(e,e,&s,&[]).unwrap().is_empty());
}
#[test]
fn ordinary_log_node_is_an_additive_graph_and_uses_native_token_host_identity() {
    let (mut b,e)=battle();let host=probe(&mut b,0,Side::Ally,2,"vgctrl");
    b.world.unit_meta[host as usize].id="host_fixture".into();b.world.unit_meta[host as usize].actual_character=true;
    b.world.unit_meta[e as usize].token_host=Some(host);
    let body=serde_json::json!({"eventToActions":{"ON_BUFF_START":[{"$type":"Torappu.Battle.Action.Nodes+LogExtraBattleInfo, Assembly-CSharp","_target":"TARGET","_logType":"SIMPLE","_key":"seen","_loadKeyFromBlackBoard":false,"_countInHostIfToken":true,"_additionValue":7,"_additionValueKey":"","_attributeType":"NONE"}]}});
    let g=crate::nodes::compile("log_fixture",&body,&|_|None,&|_|None).unwrap();
    assert_eq!(g.events[0].1.len(),1,"a log is actual graph work");
    let cx=Ctx{target:Some(e),..Default::default()};
    assert!(b.run_list(&cx,&g.events[0].1));assert!(b.run_list(&cx,&g.events[0].1));
    assert_eq!(b.extra_battle_info.get(&("host_fixture".into(),"seen".into())),Some(&14));
    assert!(!b.run_list(&Ctx::default(),&g.events[0].1));
}
#[test]
fn ordinary_log_override_reads_native_key_and_preserves_serialized_default() {
    let body=serde_json::json!({"eventToActions":{"ON_BUFF_START":[{"$type":"Torappu.Battle.Action.Nodes+LogExtraBattleInfo, Assembly-CSharp","_target":"TARGET","_logType":"SIMPLE","_key":"serialized","_loadKeyFromBlackBoard":true,"_additionValue":1}]}});
    for supplied in [false,true] {
        let graph=crate::nodes::compile("log_key",&body,&|_|None,&|k|match k {"key" if supplied=>Some("native_override".into()),"log_key"=>Some("wrong_old_key".into()),_=>None}).unwrap();
        assert!(matches!(&graph.events[0].1[0],Op::LogExtra{key,..} if key==if supplied {"native_override"}else{"serialized"}));
    }
}
#[test]
fn weighted_native_buckets_precede_uid_and_all_ignores_max_num() {
    let (mut b,owner)=battle();let older=probe(&mut b,0,Side::Enemy,2,"vgctrl");let newer=probe(&mut b,0,Side::Enemy,2,"vgctrl");
    b.world.unit_meta[older as usize].actual_character=true;b.world.unit_meta[newer as usize].actual_character=true;
    b.world.unit_meta[older as usize].created_time=Fp::from_data(0.000012);
    b.world.unit_meta[newer as usize].created_time=Fp::from_data(0.000019);
    let mut s=spec();s.range=CRange::Global;s.post=4;s.max=1;
    assert_eq!(b.find_selector_targets(owner,owner,&s,&[]).unwrap(),[older],"equal native hatred bucket uses Entity.uid; raw weight would choose newer");
    s.post=0;
    assert_eq!(b.find_selector_targets(owner,owner,&s,&[]).unwrap(),[older,newer],"native Filter ALL overrides the supplied maxNum");
}
#[test]
fn all_side_selector_excludes_its_owner_when_is_ally_mask_bit_is_set() {
    let (mut b,owner)=battle();b.world.unit_meta[owner as usize].filter_tags=vec!["vgctrl".into()];
    let target=probe(&mut b,0,Side::Enemy,2,"vgctrl");let mut s=spec();s.range=CRange::Global;s.category=3;s.exclude_owner=true;s.max=128;
    assert_eq!(b.find_selector_targets(owner,owner,&s,&[]).unwrap(),[target]);
}
#[test]
fn real_ev5_deathrattle_finds_the_actual_vgctrl_by_empty_alias_fallback() {
    let d=crate::c10e_tests::data().expect("gamedata required");
    let s=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_ev-5","rogue_3");
    let mut b=Battle::new(d,&s,NullSink,false).unwrap();
    let vg=(0..b.world.len() as u32).find(|&u|b.world.unit_meta[u as usize].id=="trap_092_vgctrl").expect("real predefined vgctrl must build");
    assert_eq!(b.world.side[vg as usize],Side::Enemy);assert_eq!(b.world.unit_meta[vg as usize].category,2);
    assert_ne!(b.world.abnormal[vg as usize]&crate::buff::ABN_INVINCIBLE,0);
    assert_ne!(b.world.abnormal[vg as usize]&crate::buff::ABN_HEAL_FREE,0);
    // ev-5's real branch spawns sgkill, while the main wave contains sgbdg.
    // Select an actual native caller by its attached ability, not a fabricated
    // sgman declaration or a different level's enemy database entry.
    let enemy=loop {
        if let Some(e)=b.live_enemies.iter().copied().find(|&e|b.attached_selector(e,"SelectVg").is_some() && b.level.enemies[b.world.enemy[e as usize].unwrap().template as usize].talent_bb.iter().any(|(key,_,_)|key.eq_ignore_ascii_case("DeathRattle.sp"))) {break e;}
        assert!(b.frame<30_000 && b.outcome.is_none(),"actual wave must supply a SelectVg caller: {:?}",b.refused);
        b.tick();
    };
    let selector=b.attached_selector(enemy,"SelectVg").unwrap().expect("real selector");
    assert_eq!(b.find_selector_targets(enemy,enemy,&selector,&[]).unwrap(),[vg]);
    let ti=b.world.enemy[enemy as usize].unwrap().template as usize;
    let delta=b.level.enemies[ti].talent_bb.iter().find(|(k,_,_)|k.eq_ignore_ascii_case("DeathRattle.sp")).expect("real source blackboard").1 as i64;
    let child_key=b.level.enemies[ti].comp.abilities.iter().flat_map(|a|a.kind.buffs()).filter_map(|b|b.graph.as_ref()).flat_map(|g|&g.events).flat_map(|(_,ops)|ops).find_map(|op|match op { Op::BuffViaSelector{buff:Some(buff),..}=>Some(buff.0.key.clone()),_=>None }).expect("actual compiled child buff");
    let (pre,max,_,_)=b.entity_sp(vg);assert!(max>0,"vgctrl has an actual SP controller");
    let before=b.buffs.insts.len();b.kill(enemy,None);
    assert!(b.buffs.insts[before..].iter().any(|i|i.owner==vg&&i.source==Some(enemy)&&b.buffs.specs[i.spec as usize].key==child_key),"death event must attach its actual native child to vgctrl");
    assert_eq!(b.entity_sp(vg).0,(pre+Fp::from_int(delta)).clamp(Fp::ZERO,Fp::from_int(max)),"SP change uses this source's blackboard");
}
