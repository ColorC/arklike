//! Native Buff.OnLateTick consumes m_lateEnabled (+0x1fe),
//! dispatching event32 once, only while unfinished and enabled.
use crate::{battle::Battle, event::Sink, nodes::Ev};
impl<S: Sink> Battle<S> {
    pub(crate) fn flush_buff_late_enable(&mut self) {
        // [STUB Buff.OnLateTick ] Use this frame's actual late-update
        // phase. A child enabled by this list enters the next late phase; assume
        // this queue snapshot follows the native container's late iterator order.
        for id in std::mem::take(&mut self.buff_late_enable) {
            if self
                .buffs
                .insts
                .get(id as usize)
                .is_some_and(|i| !i.finished && i.enabled)
            {
                self.run_buff_graph(id, Ev::BuffLateEnable);
            }
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        event::{NullSink, Side},
        nodes::{BbRef, Graph, Op, RtInit},
    };
    use std::sync::Arc;
    #[test] // TEXT enemy_suiclaws come_the_claws "一段时间后造成物理伤害": real late-enable runs once after enable and never for a disabled/finished receipt.
    fn actual_enable_queues_one_late_event_and_suppression_waits_until_reenabled() {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut r = [crate::fp::Fp::ZERO; N_ATTR];
        r[Attr::MaxHp.idx()] = crate::fp::Fp::from_int(1000);
        let u = b.world.spawn(
            Side::Enemy,
            1,
            (crate::fp::Fp::ONE, crate::fp::Fp::ONE),
            AttrSet::new(r),
        );
        b.buffs.ensure_owner(u);
        let mut spec = BuffSpec::simple("text_sui_late", SourceKind::EnemyTalent, None, vec![]);
        spec.override_key = "text_sui_late_group".into();
        spec.priority = 1;
        spec.graph = Some(Arc::new(Graph { disable_on_status:Vec::new(),before_fall:Vec::new(),before_exit_unbalanced:Vec::new(),before_dead:Vec::new(), ability_spell:Vec::new(), bound_strings:Vec::new(), before_disappear:Vec::new(),before_appear:Vec::new(),abnormal_dirty:Vec::new(),literal_anti:0, literal_durable:false,before_target_modifier:Vec::new(),
            ability_events_hosted: false,
            ability_finish: Vec::new(),
            events: vec![(
                Ev::BuffLateEnable,
                vec![Op::BbAdd {
                    key: BbRef::Rt(0),
                    add: None,
                    addition: 1,
                    max: None,
                    out: 0,
                    float: false,
                }],
            )],
            trigger: None,
            trigger_count: None,
            rt: vec![RtInit {
                init: Some(0.),
                own: true,
            }],
            rt_keys: vec!["late_count".into()],
        }));
        let low = b.buffs.register(spec.clone());
        let id = b.add_buff(low, u, Some(u)).unwrap();
        assert_eq!(b.bb_get(id, BbRef::Rt(0)), Some(0.));
        b.flush_buff_late_enable();
        assert_eq!(b.bb_get(id, BbRef::Rt(0)), Some(1.));
        b.flush_buff_late_enable();
        assert_eq!(b.bb_get(id, BbRef::Rt(0)), Some(1.));
        spec.key = "text_sui_late_high".into();
        spec.priority = 2;
        spec.graph = None;
        let high = b.buffs.register(spec);
        let top = b.add_buff(high, u, Some(u)).unwrap();
        assert!(!b.buffs.insts[id as usize].enabled);
        b.remove_buff(top, "text_unsuppress");
        assert!(b.buffs.insts[id as usize].enabled);
        assert_eq!(b.bb_get(id, BbRef::Rt(0)), Some(1.));
        b.flush_buff_late_enable();
        assert_eq!(b.bb_get(id, BbRef::Rt(0)), Some(2.));
        b.remove_buff(id, "text_finished_before_late");
        b.flush_buff_late_enable();
        assert_eq!(b.bb_get(id, BbRef::Rt(0)), Some(2.));
    }
}
