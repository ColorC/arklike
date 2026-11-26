//! [STUB CacheOrAssignLatestDeployedAllyCharacter/RebuildCharacterOnTileInRange]
//! Reuse the actual skill/attack emitters
//! with the latest other operator's spatial context and the owner's formulas.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    data::Cell,
    equipment_talent_hosts::Kind as H,
    event::Sink,
    fp::Fp,
    module_runtime_wave54_phoenix::Kind as K,
    prefab_active_lp_attack::Plan,
    snapshot::Direction,
    world::{OpHit, Uid},
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(super) struct Runtime {
    born: BTreeSet<usize>,
    revived: BTreeSet<usize>,
    drain: BTreeMap<Uid, Fp>,
    echoing: bool,
}
struct Space {
    pos: (Fp, Fp),
    tile: Cell,
    dir: Direction,
    bits: crate::grid_range::GridRange,
    extend: i64,
    range: Vec<(i32, i32)>,
}
impl<S: Sink> Battle<S> {
    fn phoenix54_plans(&self, o: Uid) -> Vec<K> {
        self.world.op[o as usize]
            .as_ref()
            .map_or_else(Vec::new, |op| {
                self.ops[op.template as usize]
                    .equipment_talent_hosts
                    .iter()
                    .filter_map(|p| {
                        if let H::Wave54Phoenix(k) = &p.kind {
                            Some(k.clone())
                        } else {
                            None
                        }
                    })
                    .collect()
            })
    }
    fn phoenix54_echo(&self, o: Uid) -> bool {
        self.phoenix54_plans(o)
            .iter()
            .any(|p| matches!(p, K::Echo { .. }))
            && self.phoenix54_peak(o)
    }
    fn phoenix54_peak(&self, o: Uid) -> bool {
        self.phoenix54_plans(o).iter().any(|p| matches!(p,K::Peak{low,..} if self.world.hp[o as usize]>self.world.stats[o as usize].max_hp.mul(*low)))
    }
    fn phoenix54_partner(&self, o: Uid) -> Option<Uid> {
        // The text supplies deployment order, not distance. Native squad
        // characters count; summons and the owner cannot become the partner.
        self.live_ops
            .iter()
            .copied()
            .filter(|&t| {
                t != o
                    && self.world.alive[t as usize]
                    && !self.world.disappeared[t as usize]
                    && self.world.side[t as usize] == self.world.side[o as usize]
                    && self.world.unit_meta[t as usize].actual_character
                    && self.world.op[t as usize].is_some()
            })
            .max_by_key(|&t| (self.world.op[t as usize].as_ref().unwrap().deploy_seq, t))
    }
    pub(crate) fn phoenix54_card_cost_scale(&self,ti:usize)->Fp{
        if self.equipment_talent_hosts_runtime.phoenix54.born.contains(&ti){return Fp::ONE;}
        self.ops[ti].equipment_talent_hosts.iter().filter_map(|p|if let H::Wave54Phoenix(K::CostRevive{scale})=p.kind{Some(scale)}else{None}).fold(Fp::ONE,|s,v|s.mul(v))
    }
    pub(crate) fn phoenix54_born(&mut self, o: Uid) {
        if let Some(op) = self.world.op[o as usize].as_ref() {
            self.equipment_talent_hosts_runtime
                .phoenix54
                .born
                .insert(op.template as usize);
        }
    }
    pub(crate) fn phoenix54_tick(
        &mut self,
        ti: usize,
        i: usize,
        source: Option<Uid>,
        kind: &K,
        wanted: &mut BTreeSet<(usize, usize, Uid, u8)>,
    ) {
        let Some(o) = source else {
            return;
        };
        match *kind {
            K::Peak {
                interval,
                drain,
                stop,
                low,
                high,
                low_atk,
                high_atk,
            } => {
                // The text does not specify the first pulse; use one authored
                // interval after deployment, then keep that periodic phase.
                let due = self
                    .equipment_talent_hosts_runtime
                    .phoenix54
                    .drain
                    .entry(o)
                    .or_insert(self.play_time + interval);
                let now = self.play_time;
                let mut count = 0i64;
                while *due <= now {
                    *due += interval;
                    count += 1;
                }
                let max = self.world.stats[o as usize].max_hp;
                for _ in 0..count {
                    if self.world.hp[o as usize] > max.mul(stop) {
                        self.world.hp[o as usize] =
                            (self.world.hp[o as usize] - max.mul(drain)).max(Fp::ONE);
                    }
                }
                let hp = self.world.hp[o as usize];
                let value = if hp > max.mul(high) {
                    high_atk
                } else if hp > max.mul(low) {
                    low_atk
                } else {
                    Fp::ZERO
                };
                self.equipment_host_mod(
                    (ti, i, o, 0),
                    Some(o),
                    vec![(Attr::Atk, F::Multiplier, value)],
                    wanted,
                );
            }
            // phenxi_echo_buff and phenxi_echo_buff[modify] both check the
            // owner's peak_performance[effect], matching the opening condition
            // “精力充沛时” of this complete upgraded sentence.
            K::Echo { speed } if speed > Fp::ZERO && self.phoenix54_peak(o) => {
                let mut recipients = vec![o];
                if let Some(other) = self.phoenix54_partner(o) {
                    recipients.push(other);
                }
                for target in recipients {
                    self.equipment_host_mod(
                        (ti, i, target, 0),
                        Some(o),
                        vec![(Attr::AttackSpeed, F::Addition, speed)],
                        wanted,
                    );
                }
            }
            _ => {}
        }
    }
    pub(crate) fn phoenix54_revive(&mut self, o: Uid) -> bool {
        if !self.world.alive[o as usize] || self.world.hp[o as usize] > Fp::ZERO {
            return false;
        }
        let Some(op) = self.world.op[o as usize].clone() else {
            return false;
        };
        let ti = op.template as usize;
        if !self
            .phoenix54_plans(o)
            .iter()
            .any(|p| matches!(p, K::CostRevive { .. }))
            || self
                .equipment_talent_hosts_runtime
                .phoenix54
                .revived
                .contains(&ti)
        {
            return false;
        }
        if let Err(why)=self.squad_deploy_source_check(ti,op.tile) {self.refuse(crate::backend::Mech::Component,why);return false;}
        self.equipment_talent_hosts_runtime.phoenix54.revived.insert(ti);
        // One real departure and a free deployment create a fresh UID, HP,
        // skill initial SP and cooldowns, rather than healing the old caster.
        // The immediate redeploy preserves the departed operator's tile/facing.
        self.finish_unit(o, None, "hp_zero");
        self.finish_card_respawn(ti);
        if let Err(why)=self.try_deploy_squad_unit(ti, op.tile, op.range_dir, 0) {
            self.refuse(crate::backend::Mech::Component,why);return false;
        }
        true
    }
    fn phoenix54_borrow(&mut self, o: Uid) -> Option<Space> {
        if self.equipment_talent_hosts_runtime.phoenix54.echoing || !self.phoenix54_echo(o) {
            return None;
        }
        let other = self.phoenix54_partner(o)?;
        let partner = self.world.op[other as usize].as_ref()?.clone();
        let ti = self.world.op[o as usize].as_ref()?.template as usize;
        let op = self.world.op[o as usize].as_ref().unwrap();
        let saved = Space {
            pos: self.world.pos[o as usize],
            tile: op.tile,
            dir: op.range_dir,
            bits: op.range_bits.clone(),
            extend: op.range_extend,
            range: self.ops[ti].range.clone(),
        };
        // Preserve the partner's current range, including their active skill.
        // Inverse rotation expresses those exact cells in the emitter's base
        // grid; directional skills still use the partner's actual facing.
        let inverse = match partner.range_dir {
            Direction::Up => Direction::Down,
            Direction::Down => Direction::Up,
            d => d,
        };
        let mut range = vec![];
        for bit in 0..(self.level.width * self.level.height) as usize {
            if partner
                .range_bits
                .get(bit / 64)
                .is_some_and(|w| w & (1u64 << (bit % 64)) != 0)
            {
                let r = bit as i32 / self.level.width - partner.tile.row;
                let c = bit as i32 % self.level.width - partner.tile.col;
                range.push(super::deploy::rotate(r, c, inverse));
            }
        }
        self.ops[ti].range = range;
        self.world.pos[o as usize] = self.world.pos[other as usize];
        let op = self.world.op[o as usize].as_mut().unwrap();
        op.tile = partner.tile;
        op.range_dir = partner.range_dir;
        op.range_bits = partner.range_bits;
        op.range_extend = partner.range_extend;
        self.equipment_talent_hosts_runtime.phoenix54.echoing = true;
        Some(saved)
    }
    fn phoenix54_restore(&mut self, o: Uid, saved: Space) {
        let op = self.world.op[o as usize].as_mut().unwrap();
        let ti = op.template as usize;
        op.tile = saved.tile;
        op.range_dir = saved.dir;
        op.range_bits = saved.bits;
        op.range_extend = saved.extend;
        self.world.pos[o as usize] = saved.pos;
        self.ops[ti].range = saved.range;
        self.equipment_talent_hosts_runtime.phoenix54.echoing = false;
    }
    pub(crate) fn phoenix54_skill_replay(&mut self, o: Uid) {
        let instant = self
            .skill_state(o)
            .and_then(|s| self.ops[s.def as usize].skill.as_ref())
            .and_then(|s| s.prefab.as_ref())
            .is_some_and(|p| p.instant_damage.is_some());
        if !instant {
            return;
        }
        let Some(saved) = self.phoenix54_borrow(o) else {
            return;
        };
        self.cast_instant_damage(o);
        self.phoenix54_restore(o, saved);
    }
    pub(crate) fn phoenix54_normal_replay(&mut self, o: Uid, mut hit: OpHit) {
        if !hit.recover_sp || hit.healer || self.skill_state(o).is_none_or(|s| s.active.is_none()) {
            return;
        }
        let Some(saved) = self.phoenix54_borrow(o) else {
            return;
        };
        let splash = self.active_buff_text_plan(o).is_some_and(|p| p.splash);
        let count = if splash { 1 } else { hit.targets.len().max(1) };
        let mut targets = self.select_operator_targets(o, count);
        if splash {
            if let Some(&first) = targets.first() {
                let center = self.world.pos[first as usize];
                targets = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && crate::route::distance(center, self.world.pos[t as usize]) <= Fp::ONE
                    })
                    .collect();
            }
        }
        if let Some(&first) = targets.first() {
            hit.input_target = first;
            hit.targets = targets;
            hit.reselect = None;
            hit.recover_sp = false;
            self.op_deliver(o, hit);
        }
        self.phoenix54_restore(o, saved);
    }
    pub(crate) fn phoenix54_active_lp_replay(&mut self, o: Uid, plan: &Plan) {
        if self.skill_state(o).is_none_or(|s| s.active.is_none()) {
            return;
        }
        let Some(saved) = self.phoenix54_borrow(o) else {
            return;
        };
        let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
        if !self.ops[ti].range.iter().any(|&(r, _)| r == 0) {
            self.refuse(
                crate::backend::Mech::Component,
                "range-echo fixed-position skill has no forward cell".into(),
            );
            self.phoenix54_restore(o, saved);
            return;
        }
        let skill = self.skill_state(o);
        let attack = self.world.attack[o as usize];
        self.active_lp_attack_run(o, plan);
        if let Some(s) = skill {
            self.set_skill_state(o, s);
        }
        self.world.attack[o as usize] = attack;
        self.phoenix54_restore(o, saved);
    }
}
