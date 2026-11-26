//! [STUB PassiveBuffAbility/OnAttack] Source-owned ordinary module effects.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    data::DamageType,
    equipment_talent_hosts::Kind as H,
    equipment_wave48_a::Kind as K,
    event::Sink,
    fp::Fp,
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(super) struct Runtime {
    counts: BTreeMap<Uid, u32>,
}
impl<S: Sink> Battle<S> {
    pub(crate) fn equipment_wave48_a_fragile(&self, dst: Uid, ty: DamageType) -> Fp {
        if ty != DamageType::Magical {
            return Fp::ONE;
        }
        self.world.blocked_by[dst as usize]
            .filter(|&o| self.world.alive[o as usize] && !self.world.disappeared[o as usize])
            .map(|o| {
                self.equipment_trait_effects(o)
                    .iter()
                    .filter_map(|e| match e {
                        crate::equipment_trait_hosts::Effect::BlockedMagicFragile { scale } => {
                            Some(*scale)
                        }
                        _ => None,
                    })
                    .max()
                    .unwrap_or(Fp::ONE)
            })
            .unwrap_or(Fp::ONE)
    }
    pub(super) fn equipment_wave48_a_tick(
        &mut self,
        ti: usize,
        i: usize,
        o: Option<Uid>,
        k: &K,
        wanted: &mut BTreeSet<(usize, usize, Uid, u8)>,
    ) {
        let Some(o) = o else {
            return;
        };
        let mods = match *k {
            K::EnemyRangeSp { value }
                if self.live_hostiles().iter().any(|&e| {
                    self.world.alive[e as usize]
                        && !self.world.disappeared[e as usize]
                        && self.equipment_host_contains(o, e, false)
                }) =>
            {
                vec![(Attr::SpRecoveryPerSec, F::Addition, value)]
            }
            K::DoubleAttack { attack, .. } => vec![(Attr::Atk, F::Multiplier, attack)],
            K::CountDodge { count, attack, .. }
                if self
                    .equipment_talent_hosts_runtime
                    .wave48_a
                    .counts
                    .get(&o)
                    .copied()
                    .unwrap_or(0)
                    >= count =>
            {
                vec![(Attr::Atk, F::Multiplier, attack)]
            }
            K::SkillDefense { value }
                if self.skill_state(o).is_some_and(|s| s.active.is_some()) =>
            {
                vec![(Attr::Def, F::Multiplier, value)]
            }
            _ => vec![],
        };
        self.equipment_host_mod((ti, i, o, 0), Some(o), mods, wanted);
    }
    pub(crate) fn equipment_wave48_a_atk_scale(&self, src: Uid, dst: Uid) -> Fp {
        let a = World::cell_of(self.world.pos[src as usize]);
        let b = World::cell_of(self.world.pos[dst as usize]);
        if a == b || (a.row - b.row).abs() > 1 || (a.col - b.col).abs() > 1 {
            return Fp::ONE;
        }
        self.equipment_host_sources()
            .into_iter()
            .filter_map(|(_, _, o, p)| match p.kind {
                H::Wave48A(K::NearScale { scale }) if o == Some(src) => Some(scale),
                _ => None,
            })
            .fold(Fp::ONE, |a, b| a.mul(b))
    }
    pub(crate) fn equipment_wave48_a_attack_times(&mut self, src: Uid, normal: bool) -> u32 {
        if !normal {
            return 1;
        }
        let chance = self
            .equipment_host_sources()
            .into_iter()
            .filter_map(|(_, _, o, p)| match p.kind {
                H::Wave48A(K::DoubleAttack { chance, .. }) if o == Some(src) => Some(chance),
                _ => None,
            })
            .reduce(f64::max);
        let Some(mut chance) = chance else {
            return 1;
        };
        if let Some(p) = self.world.op[src as usize]
            .as_ref()
            .and_then(|o| self.ops[o.template as usize].skill.as_ref())
            .filter(|s| s.text.contains("第一天赋触发概率提升至"))
            .and_then(|s| s.prefab.as_ref())
            .and_then(|p| p.passive.as_ref())
            .filter(|p| p.kind == crate::passive::Kind::CritEvade)
        {
            // [STUB OverrideTalentBlackboardIfExist] This passive explicitly
            // replaces the talent probability. Roll once for the stated
            // double hit, not once here and again in the passive consumer.
            if let Some(value) = p.values.get("attack@prob") {
                chance = value.to_f64();
            }
        }
        if chance <= 0. {
            return 1;
        }
        self.rng_rolls += 1;
        if self.rng.next_f64() < chance {
            2
        } else {
            1
        }
    }
    pub(crate) fn equipment_wave48_a_owns_double(&self, src: Uid) -> bool {
        self.equipment_host_sources().iter().any(|(_, _, o, p)| {
            *o == Some(src) && matches!(p.kind, H::Wave48A(K::DoubleAttack { .. }))
        })
    }
    pub(crate) fn equipment_wave48_a_evade(&self, dst: Uid, ty: DamageType) -> f64 {
        if ty != DamageType::Physical {
            return 0.;
        }
        self.equipment_host_sources()
            .into_iter()
            .filter_map(|(_, _, o, p)| match p.kind {
                H::Wave48A(K::CountDodge { count, chance, .. })
                    if o == Some(dst)
                        && self
                            .equipment_talent_hosts_runtime
                            .wave48_a
                            .counts
                            .get(&dst)
                            .copied()
                            .unwrap_or(0)
                            >= count =>
                {
                    Some(chance)
                }
                _ => None,
            })
            .fold(0., f64::max)
    }
    pub(crate) fn equipment_wave48_a_hit(
        &mut self,
        src: Option<Uid>,
        dst: Uid,
        _normal: bool,
        amount: Fp,
    ) {
        let Some(src) = src else {
            return;
        };
        if amount <= Fp::ZERO || self.world.side[src as usize] == self.world.side[dst as usize] {
            return;
        }
        let plans = self.equipment_host_sources();
        for (_, _, o, p) in plans {
            if o != Some(src) {
                continue;
            }
            match p.kind {
                H::Wave48A(K::CountDodge { count, .. }) => {
                    let n = self
                        .equipment_talent_hosts_runtime
                        .wave48_a
                        .counts
                        .entry(src)
                        .or_default();
                    *n = (*n + 1).min(count);
                }
                _ => {}
            }
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use crate::{
        battle::{Battle, BattleOpts},
        data::GameData,
        event::NullSink,
        snapshot::Snapshot,
    };
    // TEXT uniequip_002_alanna cnt/max_deck_stack_cnt "携带3个支援装置；支援装置的持有上限+1"
    // TEXT uniequip_002_cathy cnt/max_deck_stack_cnt "携带3个支援装置；支援装置的持有上限+1"
    #[test]
    fn selected_device_initial_stock_and_capacity_have_separate_consumers() {
        let d = GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        for (id, module) in [
            ("char_4178_alanna", "uniequip_002_alanna"),
            ("char_4162_cathy", "uniequip_002_cathy"),
        ] {
            let mut snap: Snapshot = serde_json::from_str(include_str!(
                "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
            ))
            .unwrap();
            snap.squad=vec![serde_json::from_value(serde_json::json!({"charId":id,"evolvePhase":2,"level":80,"skillIndex":0,"mainSkillLvl":1,"currentEquip":serde_json::json!({"key":module,"level":3}).to_string()})).unwrap()];
            let mut order = snap.deploy_script[0].clone();
            order.char_id = id.into();
            order.tick = 0;
            snap.deploy_script = vec![order];
            snap.skill_script.clear();
            let mut b =
                Battle::new_with(&d, &snap, NullSink, false, BattleOpts::default()).unwrap();
            b.sched.done = true;
            b.cost = 9999;
            for _ in 0..90 {
                b.tick();
                if b.cards[0].on_field.is_some() {
                    break;
                }
            }
            let o = b.cards[0].on_field.expect("normal device owner deploy");
            assert_eq!(b.crowd_summon_stock(o), 3, "{:?}", b.refused);
            assert_eq!(b.summon_gain(o, 100), 1, "{id}: {:?}; recharge_max={:?}; small_a_caps={:?}", b.refused, b.passive_token_template(0).map(|p|p.max), b.ops[0].small_a_talents.iter().map(|p|(&p.kind,p.bb.get("device_stock_cap"))).collect::<Vec<_>>());
            assert_eq!(
                b.crowd_summon_stock(o),
                4,
                "{id}: recharge must update the consumed inventory"
            );
            assert_eq!(b.summon_gain(o, 1), 0);
            if id == "char_4178_alanna" {
                // The timed S1 device uses the passive producer. After each
                // actual placement, expire it through the ordinary clock/tick
                // path; the fifth request must not spend the parallel generic
                // card store after the real inventory reaches zero.
                let cell = crate::world::World::cell_of(b.world.pos[o as usize]);
                for remaining in (0..4).rev() {
                    b.deploy_queue.push_back(crate::snapshot::DeployOrder {
                        tick: b.frame,
                        char_id: "token_10045_alanna_crane".into(),
                        row: cell.row,
                        col: cell.col,
                        direction: crate::snapshot::Direction::Right,
                    });
                    b.tick();
                    assert_eq!(b.crowd_summon_stock(o), remaining);
                    b.play_time += crate::fp::Fp::from_int(60);
                    b.tick();
                }
                let cost = b.cost;
                b.deploy_queue.push_back(crate::snapshot::DeployOrder {
                    tick: b.frame,
                    char_id: "token_10045_alanna_crane".into(),
                    row: cell.row,
                    col: cell.col,
                    direction: crate::snapshot::Direction::Right,
                });
                b.tick();
                assert_eq!(b.crowd_summon_stock(o), 0);
                assert_eq!(
                    b.cost, cost,
                    "empty passive card must not fall through to a second producer"
                );
            }
        }
    }
}
