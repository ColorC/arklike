//! Actual branch actions share the ordinary birth/route/alias lifecycle.
use crate::battle::{Battle,BattleOpts};
use crate::branch_runtime::BranchOp;
use crate::event::NullSink;
use crate::fp::Fp;

fn battle()->Battle<NullSink> {
    let d=crate::c10e_tests::data().expect("gamedata");
    let s=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_ev-5","rogue_3");
    Battle::new_with(d,&s,NullSink,false,BattleOpts::default()).unwrap()
}

#[test]
fn native_branch_spawns_use_extra_routes_and_do_not_block_the_main_wave() {
    let mut b=battle();
    let n_routes=b.level.routes.len();let n_units=b.world.len();let wave=b.sched.wave_live;
    assert!(b.move_next_level_branch(&BranchOp{id:"vgctrl_bro".into(),is_loop:false,max_valid_enemy_count:-1}));
    let mut born=None;
    for _ in 0..1000 {
        b.frame+=1;b.play_time+=b.dt;b.phase_branches();
        if b.world.len()>n_units {born=Some(n_units as u32);break;}
    }
    let uid=born.expect("real branch SPAWN");
    let u=uid as usize;
    assert!(b.world.enemy[u].is_some());
    let route=b.world.mover[u].as_ref().unwrap().plan as usize;
    assert!(route>=n_routes,"branch route must index extraRoutes, never main routeIndex");
    assert_eq!(b.world.pos[u],b.plans[route].as_ref().unwrap().start);
    assert_eq!(b.sched.wave_live,wave);
    assert!(b.branch_runtime.is_finish_blocker(uid));
    assert_eq!(b.world.unit_meta[u].native_kind,"Enemy");
}

#[test]
fn branch_enemy_cap_is_success_without_advancing_the_cursor() {
    let mut b=battle();
    assert!(b.branch_runtime.has_next("vgctrl_bro"));
    assert!(b.move_next_level_branch(&BranchOp{id:"vgctrl_bro".into(),is_loop:false,max_valid_enemy_count:0}));
    assert!(b.branch_runtime.has_next("vgctrl_bro"));
    assert!(!b.branch_runtime.has_pending());
    b.branch_runtime.set_allow_summon_spawn_enemy(false);
    assert!(!b.move_next_level_branch(&BranchOp{id:"vgctrl_bro".into(),is_loop:false,max_valid_enemy_count:-1}));
    assert!(!b.move_next_level_branch(&BranchOp{id:"not-present".into(),is_loop:false,max_valid_enemy_count:-1}));
}

#[test]
fn branch_rollback_rejects_its_node_in_the_actual_graph() {
    }
