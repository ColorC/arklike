//! [STUB CreateBuff/CreateBuffs] Deferred binding preserves the actual parent
//! instance's blackboard, source and returned derived BuffUIDs.
use crate::{battle::Battle, enemy_casting_lazy::Plan, event::Sink, systems::nodes::Ctx};

impl<S: Sink> Battle<S> {
    pub(crate) fn run_casting_lazy_buff(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        let Some(owner) = self
            .node_role(cx, plan.owner)
            .filter(|&u| self.world.alive[u as usize])
        else {
            return false;
        };
        let Some(parent) = cx.buff else { return false };
        let source = plan
            .source
            .map(|r| self.node_role(cx, r))
            .unwrap_or(self.buffs.insts[parent as usize].source);
        let count = if let Some(read) = plan.count_from {
            let base = self
                .bb_get(parent, read)
                .map(|v| (v as f32).trunc() as i64)
                .unwrap_or(plan.count_default);
            (base + plan.peeling).max(0) as u32
        } else {
            plan.count
        };
        if count == 0 {
            return true;
        }
        let parent_spec = self.buffs.insts[parent as usize].spec;
        let parent_graph = self.buffs.specs[parent_spec as usize].graph.clone();
        let parent_values = self.rt_bb.get(&parent).cloned();
        let mut numeric = plan.numeric.clone();
        if let (Some(g), Some(values)) = (&parent_graph, &parent_values) {
            for (key, value) in g.rt_keys.iter().zip(values.iter()) {
                let value = value.map(f64::from);
                if let Some(pair) = numeric
                    .iter_mut()
                    .find(|(k, _)| k.eq_ignore_ascii_case(key))
                {
                    pair.1 = value;
                } else {
                    numeric.push((key.clone(), value));
                }
            }
        }
        let bb = |key: &str| {
            numeric
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .and_then(|(_, v)| *v)
        };
        let _strings = crate::component::AbilityBbStr::set(plan.strings.clone());
        // A marked Character may create a return buff on its Enemy source.
        // Bind that actual target's class rather than inheriting the marker's.
        let parent_owner=self.buffs.insts[parent as usize].owner;
        let enemy_owner=if owner==parent_owner {plan.enemy_owner}else{self.world.enemy[owner as usize].is_some()};
        // A child of a fan row (fan_buff.rs fan_row_spec) binds through the same fan door and stays
        // a fan row, so its fan-only nodes / event lanes run; native parents keep their route.
        let fan = self.buffs.specs[parent_spec as usize].fan_row;
        let bind = || crate::nodes::with_bound_owner_side(enemy_owner,||crate::nodes::with_rt_family(&plan.buff, || {
            crate::nodes::rt_allow(|| {
                crate::component::bind_buff(&plan.buff, &bb, enemy_owner, true)
            })
        }));
        let bound = match if fan { crate::nodes::with_fan_row(bind) } else { bind() } {
            Ok(Some(buff)) => buff,
            Ok(None) => return true,
            Err(why) => {
                self.refuse(
                    crate::backend::Mech::Component,
                    format!("lazy CreateBuff {}: {why}", plan.buff.key),
                );
                return false;
            }
        };
        // A fresh root may enumerate the same native keys in another order.
        // Copy by names before the ordinary AddBuff slot-based inheritance.
        let inherited = bound.graph.as_ref().map(|g| {
            g.rt_keys
                .iter()
                .map(|key| {
                    parent_graph
                        .as_ref()
                        .and_then(|p| p.rt_keys.iter().position(|k| k.eq_ignore_ascii_case(key)))
                        .and_then(|i| {
                            parent_values
                                .as_ref()
                                .and_then(|v| v.get(i).copied().flatten())
                        })
                        .or_else(|| bb(key).map(|v| v as f32))
                })
                .collect::<Vec<_>>()
                .into_boxed_slice()
        });
        let kind = self.buffs.specs[parent_spec as usize].source_kind;
        let mut spec = crate::systems::components::spec_of(&bound, kind, &mut self.programs);
        spec.fan_row = fan;
        let spec = self.buffs.register(spec);
        self.has_programs = !self.programs.is_empty();
        if !bound.peek.is_empty() {
            self.spec_peek.insert(spec, bound.peek);
        }
        self.buffs.ensure_owner(owner);
        for _ in 0..count {
            let previous = self.rt_parent.take();
            self.rt_parent = inherited.clone();
            let child = self.add_buff(spec, owner, source);
            self.rt_parent = previous;
            if let Some(child) = child.filter(|_| plan.derived) {
                if !self.buffs.insts[parent as usize].finished {
                    self.derived_buffs.entry(parent).or_default().push(child);
                } else if plan.finish_if_parent_done && !self.buffs.insts[child as usize].finished {
                    self.remove_buff(child, "parent_finished");
                }
            }
        }
        true
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::SourceKind,
        data::DamageType,
        event::{NullSink, Side},
        fp::Fp,
        nodes::Ev,
    };
    fn active(b: &Battle<NullSink>, owner: u32, key: &str) -> Vec<u32> {
        b.buffs.by_owner[owner as usize]
            .iter()
            .copied()
            .filter(|&id| {
                let x = &b.buffs.insts[id as usize];
                !x.finished && b.buffs.specs[x.spec as usize].key == key
            })
            .collect()
    }
    #[test]
    // TEXT enemy_1562_cjtaot damage_resistance "周期性获得物理与法术减伤"
    fn real_finish_listener_trigger_cycle_renews_the_damage_reduction() {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let owner = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(owner);
        let shield = crate::enemy_casting_lazy::tests::shield();
        let bound = crate::component::bind_buff(
            &shield,
            &|k| match k {
                "damage_resistance" => Some(0.4),
                "interval" => Some(1.),
                _ => None,
            },
            true,
            true,
        )
        .unwrap()
        .unwrap();
        let spec =
            crate::systems::components::spec_of(&bound, SourceKind::EnemyTalent, &mut b.programs);
        let spec = b.buffs.register(spec);
        let first = b.add_buff(spec, owner, Some(owner)).unwrap();
        for expected in [first, u32::MAX] {
            let current = active(&b, owner, &shield.key);
            assert_eq!(current.len(), 1);
            if expected != u32::MAX {
                assert_eq!(current[0], expected);
            }
            let pre = b.world.hp[owner as usize];
            b.deal_damage(
                owner,
                owner,
                Fp::from_int(100),
                DamageType::Physical,
                Fp::ZERO,
                Fp::ZERO,
            );
            assert!(((pre - b.world.hp[owner as usize]).to_f64() - 60.).abs() < 0.001);
            b.remove_buff(current[0], "text_cycle");
            // Native RemoveBuff marks the instance; the ordinary container
            // cleanup runs its deferred ON_BUFF_FINISH callback.
            b.flush_finished_buff_native(current[0]);
            let listeners = active(&b, owner, "enemy_cjtaot[damage_resistance_listener]");
            assert_eq!(listeners.len(), 1);
            b.run_buff_graph(listeners[0], Ev::BuffTrigger);
            assert!(b.buffs.insts[listeners[0] as usize].finished);
            let renewed = active(&b, owner, &shield.key);
            assert_eq!(renewed.len(), 1);
            assert_ne!(renewed[0], current[0]);
            assert_eq!(b.buffs.insts[renewed[0] as usize].source, Some(owner));
        }
        // Native blackboard arithmetic rounds 0.4 to float32 before FP.
        assert!((b.world.hp[owner as usize] - Fp::from_int(880)).abs() < Fp::from_data(0.0001));
    }
}
