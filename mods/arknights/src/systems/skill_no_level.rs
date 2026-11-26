//! [STUB BasicSkill/AuraAbility] Ordinary skill lifetime, cost events and seeded evade.
use crate::{
    battle::Battle,
    data::DamageType,
    event::Sink,
    fp::Fp,
    skill_no_level::Plan,
    world::{Uid, World},
};
use std::sync::Arc;

impl<S: Sink> Battle<S> {
    fn no_level_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(owner as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .no_level
            .clone()
    }
    pub(crate) fn no_level_evade(&mut self, target: Uid, dtype: DamageType) -> bool {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical)
            || !self.world.alive[target as usize]
        {
            return false;
        }
        let mut chance = Fp::ZERO;
        for &token in &self.live_ops {
            if !self.world.alive[token as usize] {
                continue;
            }
            let Some(host) = self.world.unit_meta[token as usize].token_host else {
                continue;
            };
            if !self.world.alive[host as usize]
                || self.world.side[token as usize] != self.world.side[target as usize]
            {
                continue;
            }
            let Some(p) = self.no_level_plan(host) else {
                continue;
            };
            let Plan::TokenEvade {
                probability,
                adjacent,
            } = *p;
            let a = World::cell_of(self.world.pos[token as usize]);
            let b = World::cell_of(self.world.pos[target as usize]);
            if token == target || adjacent && (a.row - b.row).abs() + (a.col - b.col).abs() == 1 {
                // Assumption: overlapping copies grant the same effect once.
                chance = chance.max(probability);
            }
        }
        chance > Fp::ZERO && self.roll(chance)
    }
}

