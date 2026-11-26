use crate::battle::{Battle,BattleOpts};
use crate::event::{NullSink,Side};
use crate::backend::Mech;

fn battle() -> Option<Battle<NullSink>> {
    let d=crate::c10e_tests::data()?;
    let s=crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_1-1","rogue_5");
    Some(Battle::new_with(d,&s,NullSink,false,BattleOpts::default()).unwrap())
}

#[test]
fn relic_hub_is_a_real_predefined_with_passive_flags_and_planned_enemy_log() {
    let Some(mut b)=battle() else {return};
    assert!(!b.refused.iter().any(|(m,k)| *m==Mech::PredefinedToken && k.starts_with("trap_251_buftrp")),"{:?}",b.refused);
    let uid=(0..b.world.len() as u32).find(|&u| b.world.unit_meta[u as usize].id=="trap_251_buftrp").expect("hub entity");
    let u=uid as usize;
    assert_eq!(b.world.side[u],Side::Ally);
    assert_eq!(b.world.unit_meta[u].category,2);
    assert!(b.world.unit_meta[u].predefined && b.world.unit_meta[u].actual_character);
    assert!(b.world.enemy[u].is_none() && b.world.op[u].is_some());
    assert!(b.world.attack[u].is_none());
    assert_ne!(b.world.abnormal[u]&crate::buff::ABN_INVINCIBLE,0);
    assert_ne!(b.world.abnormal[u]&crate::buff::ABN_HEAL_FREE,0);
    assert!(b.sched.total_enemies_count>0 && b.live_enemies.is_empty());
    let key=("trap_251_buftrp".into(),"sky_total_count".into());
    assert_eq!(b.extra_battle_info.get(&key),Some(&b.sched.total_enemies_count));
    b.sched.total_enemies_count=123;
    assert!(b.log_enemy_total(uid,"sky_total_count"));
    assert_eq!(b.extra_battle_info.get(&key),Some(&123));
    assert!(!b.log_enemy_total(u32::MAX,"sky_total_count"));
}

#[test]
fn scheduler_total_counts_enabled_spawn_plans_and_both_exclusion_fields() {
    let Some(b)=battle() else {return};
    let mut l=b.level.clone();
    let mut a=l.waves.iter().flat_map(|w| &w.fragments).flat_map(|f| &f.actions).find(|a| a.ty==0 && a.enemy.is_some()).unwrap().clone();
    a.count=7;a.hidden=None;a.group=None;a.pack=None;a.not_count_in_total=false;
    l.enemies[a.enemy.unwrap()].not_count_in_total=false;
    let mut by_action=a.clone();by_action.count=30;by_action.not_count_in_total=true;
    let mut e=l.enemies[a.enemy.unwrap()].clone();e.not_count_in_total=true;l.enemies.push(e);
    let mut by_enemy=a.clone();by_enemy.count=40;by_enemy.enemy=Some(l.enemies.len()-1);
    let mut disabled=a.clone();disabled.count=50;disabled.hidden=Some("disabled".into());
    let mut activation=a.clone();activation.ty=6;activation.count=60;
    let mut f=l.waves[0].fragments[0].clone();f.actions=vec![a,by_action,by_enemy,disabled,activation];
    let mut w=l.waves[0].clone();w.fragments=vec![f];l.waves=vec![w];
    let s=crate::systems::scheduler::Scheduler::new(&l,&[],&mut crate::rng::LegacyRandom::new(1));
    assert_eq!(s.total_enemies_count,7);
}

#[test]
fn hidden_alias_does_not_exist_until_activation_and_replacement_is_not_an_enemy_kill() {
    let Some(mut b)=battle() else {return};
    let mut s=b.predefined_spawns.iter().find(|s| s.inst.key=="trap_251_buftrp").unwrap().clone();
    s.inst.alias="test_hidden_hub".into();s.inst.hidden=true;s.inst.executed=false;
    b.level.predefined.push(s.inst.clone());b.predefined_spawns.push(s.clone());
    let len=b.world.len();let killed=b.killed;let wave=b.sched.wave_live;
    let idx=(s.inst.cell.row*b.level.width+s.inst.cell.col)as usize;
    let replaced=b.op_at_cell[idx].unwrap();
    assert!(!b.activate_predefined("trap_251_buftrp#wrong_alias"));
    assert_eq!(b.world.len(),len);
    assert!(b.activate_predefined("test_hidden_hub"));
    assert_eq!(b.world.len(),len+1);
    assert!(!b.world.alive[replaced as usize]);
    assert_ne!(b.op_at_cell[idx],Some(replaced));
    assert_eq!((b.killed,b.sched.wave_live),(killed,wave));
    assert!(b.live_enemies.is_empty());
}

#[test]
fn missing_predefined_dependency_preserves_the_hub_refusal() {
    let Some(d)=crate::c10e_tests::data() else {return};
    let s=crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_1-1","rogue_5");
    // Lifecycle switches were removed from production. Supply a genuinely
    // unhosted creation dependency rather than expecting the default working
    // lifecycle to behave as the former disabled implementation.
    let mut level=crate::data::Level::load(d,&s).unwrap();
    for p in level.predefined.iter_mut().filter(|p|p.key=="trap_251_buftrp") {
        p.raw["overrideTalents"]=serde_json::json!([{"prefabKey":"unhosted_override"}]);
    }
    let mut ops=Vec::new();let spawns=crate::predefined::plan(d,&mut level,&mut ops);
    assert!(level.load_refusals.iter().any(|(m,k)|*m==Mech::PredefinedToken&&k.starts_with("trap_251_buftrp")&&k.contains("talent override")));
    assert!(!spawns.iter().any(|p|p.inst.key=="trap_251_buftrp"));
}

#[test]
fn ordinary_predefined_birth_and_death_logs_accumulate_in_the_real_battle() {
    let Some(d)=crate::c10e_tests::data() else {return};
    let s=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-1","rogue_3");
    let mut b=Battle::new_with(d,&s,NullSink,false,BattleOpts::default()).unwrap();
    assert_eq!(b.extra_battle_info.get(&("trap_097_hstone".into(),"born".into())),Some(&2));
    let first=b.live_ops[0];b.kill(first,None);
    assert_eq!(b.extra_battle_info.get(&("trap_097_hstone".into(),"killed".into())),Some(&1));
    assert_eq!(b.killed,0);
}
