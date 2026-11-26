//! Q14 source-bound ordinary attack readiness; no observed frame fit.
use crate::{c10o_tests::{data,events,field,top},c17_tests::start,fp::Fp};
use crate::systems::combat::OP_ATTACK;

#[test]
fn fsm_checks_strict_cooldown_epsilon_before_this_frames_decrement() {
    // Ability L41-53 -> timer L29-33 ->
    // MathUtil L40-48: abs(raw)<42950, strictly.
    for (raw,ready) in [(0,true),(1,true),(42_949,true),(42_950,false),(42_951,false),(-42_950,false)] {
        let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_123_fang",0),1);let e=b.live_enemies[0];
        // Exact native seconds contract; default M1 frame quantization is
        // A-9701 and is exercised by tests/text_attack_interval.rs.

        b.world.blocked_by[e as usize]=Some(u);b.world.block_seq[e as usize]=0;
        b.world.op_state[u as usize]=OP_ATTACK;b.world.op_cast[u as usize]=None;
        b.world.attack[u as usize].as_mut().unwrap().timer.remaining=Fp::from_raw(raw);
        assert_eq!(b.character_attack_ready(u).unwrap(),ready,"raw {raw}");
        b.sink.out.clear();b.operator_update(u);
        assert_eq!(events(&b).iter().any(|ev|ev["kind"]=="attack_start"),ready,"frame-head raw {raw}: {:?}",b.refused);
        if !ready {
            assert_eq!(b.world.attack[u as usize].unwrap().timer.remaining,Fp::ZERO,"the later ability loop clamps only now");
            b.frame+=1;b.play_time+=b.dt;b.sink.out.clear();b.operator_update(u);
            assert!(events(&b).iter().any(|ev|ev["kind"]=="attack_start"),"readiness is read again on the next frame");
        }
    }
}

#[test]
fn finish_callback_rereads_epsilon_after_the_same_frames_cooldown_tick() {
    // Entity L93-98 -> Ability -> timer;
    // Character L58-78 then re-reads the selected attack readiness.
    for (raw,chain) in [(42_949,true),(42_950,false)] {
        let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_123_fang",0),1);let e=b.live_enemies[0];
         // source-only epsilon
        start(&mut b,u,e);
        let mut cast=b.world.op_cast[u as usize].take().expect("actual ordinary cast");
        // Controlled live cast input: its real spell/end occur on this tick.
        // Not a per-asset duration replacement or an observed frame estimate.
        cast.cast_left=b.dt;cast.hit_left=b.dt;
        b.world.op_cast[u as usize]=Some(cast);
        b.world.attack[u as usize].as_mut().unwrap().timer.remaining=b.dt+Fp::from_raw(raw);
        assert!(!b.character_attack_ready(u).unwrap(),"an affecting ability is never ready");
        b.frame+=1;b.play_time+=b.dt;b.sink.out.clear();b.operator_update(u);
        assert_eq!(events(&b).iter().any(|ev|ev["kind"]=="attack_start"),chain,"finish raw {raw}: {:?}",b.refused);
    }
}

#[test]
fn accepted_cast_anchors_the_timer_and_skips_its_own_first_frame() {
    // AbilityStandard L107-114 -> L38-43;
    // Entity L93-98 skips only the cast ability's first frame.
    let d=data().unwrap();let(mut b,u)=field(d,top(d,"char_123_fang",0),1);let e=b.live_enemies[0];
     // source-only exact FP delta
    start(&mut b,u,e);assert!(b.world.op_cast[u as usize].is_some());
    let period=b.world.attack[u as usize].unwrap().timer.period;
    assert_eq!(b.world.attack[u as usize].unwrap().timer.remaining,period);
    b.frame+=1;b.play_time+=b.dt;b.operator_update(u);
    assert_eq!(b.world.attack[u as usize].unwrap().timer.remaining,period-b.dt);
    assert!(!b.character_attack_ready(u).unwrap(),"affecting gate stays independent of elapsed cooldown");
}
