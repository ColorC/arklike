//! [STUB ascln_e_003_t_1] Source-owned affliction death healing.
use crate::{battle::Battle, event::Sink, fp::Fp, world::Uid};
impl<S: Sink> Battle<S> {
    pub(super) fn mode_aura_owns_mode(&self, o: Uid) -> bool {
        self.world.op[o as usize].as_ref()
            .and_then(|p| self.ops[p.template as usize].skill.as_ref())
            .and_then(|p| p.prefab.as_ref())
            .is_some_and(|p| p.literal_general_modes.is_some())
    }
    /// [STUB UnitMode.OnActivate] These aura-only modes delegate their normal
    /// attack to an existing typed skill/token host. Publish the mode and its
    /// aura lifecycle while that host retains its attack clock; restarting a
    /// second clock would introduce extra attacks and premature hit stacks.
    /// Assumption for the unstated cooldown rule: the typed host owns resets.
    fn mode_aura_switch(&mut self, o: Uid, mode: u8, reason: &'static str) {
        let remaining = self.world.attack[o as usize].as_ref().map(|a| a.timer.remaining);
        self.comp_switch_mode(o, mode, reason);
        if let (Some(remaining), Some(attack)) = (remaining, self.world.attack[o as usize].as_mut()) {
            attack.timer.remaining = remaining;
        }
    }
    /// [STUB AuraAbility/wanqin_s_2] The selected prose says surrounding
    /// operators facing the same direction; membership is live, not a cast snapshot.
    pub(super) fn mode_aura_channel_sync(&mut self, o: Uid, speed: Fp, old: Vec<u32>) -> Vec<u32> {
        if speed <= Fp::ZERO {
            return old;
        }
        let Some(op) = self.world.op[o as usize].as_ref() else {
            return old;
        };
        let template = &self.ops[op.template as usize];
        let grid = template
            .skill
            .as_ref()
            .and_then(|p| p.prefab.as_ref())
            .and_then(|p| p.literal_general_modes)
            .and_then(|(m, _)| crate::operator_mode_aura::channel_grid(&template.char_id, m));
        let Some(grid) = grid else {
            self.refuse(
                crate::backend::Mech::ModeAttack,
                "channel speed aura fixed range source missing".into(),
            );
            return old;
        };
        let origin = crate::world::World::cell_of(self.world.pos[o as usize]);
        let direction = self.world.op[o as usize].as_ref().map(|p| p.range_dir);
        let wanted = self
            .live_ops
            .iter()
            .copied()
            .filter(|&t| {
                let cell = crate::world::World::cell_of(self.world.pos[t as usize]);
                self.world.alive[t as usize]
                    && self.world.side[t as usize] == self.world.side[o as usize]
                    && self.world.unit_meta[t as usize].actual_character
                    && self.world.unit_meta[t as usize].token_host.is_none()
                    && self.world.op[t as usize].as_ref().map(|p| p.range_dir) == direction
                    && grid.iter().any(|&(r, c)| {
                        let (r, c) = super::deploy::rotate(r, c, op.range_dir);
                        cell.row == origin.row + r && cell.col == origin.col + c
                    })
            })
            .collect::<Vec<_>>();
        let mut kept = vec![];
        for b in old {
            if !self.buffs.insts[b as usize].finished
                && wanted.contains(&self.buffs.insts[b as usize].owner)
            {
                kept.push(b);
            } else {
                self.remove_buff(b, "channel_aura_leave");
            }
        }
        for t in wanted {
            if !kept
                .iter()
                .any(|&b| self.buffs.insts[b as usize].owner == t)
            {
                if let Some(b) = self.literal_cc_modifier(
                    o,
                    t,
                    "channel_same_direction_speed",
                    None,
                    vec![(
                        crate::attributes::Attr::AttackSpeed,
                        crate::attributes::FormulaItem::Addition,
                        speed,
                    )],
                ) {
                    kept.push(b);
                }
            }
        }
        kept
    }
    pub(crate) fn mode_aura_token_mode_count(&self, t: Uid) -> Option<usize> {
        let o = self.world.unit_meta[t as usize].token_host?;
        let host = self.world.op[o as usize].as_ref()?;
        self.ops[host.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .literal_general_token_mode?;
        crate::operator_mode_aura::mode_count(&self.world.unit_meta[t as usize].id)
    }
    pub(crate) fn mode_aura_skill_changed(&mut self, o: Uid, active: bool) {
        let Some(t) = self.world.op[o as usize]
            .as_ref()
            .map(|p| p.template as usize)
        else {
            return;
        };
        let Some((regular, _)) = self.ops[t]
            .skill
            .as_ref()
            .and_then(|p| p.prefab.as_ref())
            .and_then(|p| p.literal_general_modes)
        else {
            return;
        };
        if let Some(mode) = if active {
            Some(regular)
        } else {
            self.ops[t].default_mode_index
        } {
            self.mode_aura_switch(o, mode, "literal_aura_skill");
        }
        self.mode_aura_sync_tokens(o, active);
    }
    fn mode_aura_sync_tokens(&mut self, o: Uid, active: bool) {
        let Some(t) = self.world.op[o as usize]
            .as_ref()
            .map(|p| p.template as usize)
        else {
            return;
        };
        if let Some(mode) = self.ops[t]
            .skill
            .as_ref()
            .and_then(|p| p.prefab.as_ref())
            .and_then(|p| p.literal_general_token_mode)
        {
            let tokens = self
                .live_ops
                .iter()
                .copied()
                .filter(|&u| {
                    self.world.alive[u as usize]
                        && self.world.unit_meta[u as usize].token_host == Some(o)
                })
                .collect::<Vec<_>>();
            for token in tokens {
                if let Some(mode) = if active {
                    Some(mode)
                } else {
                    self.world.comp[token as usize]
                        .as_ref()
                        .and_then(|s| s.default_mode)
                } {
                    self.mode_aura_switch(token, mode, "literal_token_aura");
                }
            }
        }
    }
    pub(crate) fn tick_mode_aura_tokens(&mut self) {
        for o in self.live_ops.clone() {
            if self.world.alive[o as usize]
                && self.skill_state(o).is_some_and(|s| s.active.is_some())
            {
                self.mode_aura_sync_tokens(o, true);
            }
        }
    }
    pub(crate) fn mode_aura_charged(&mut self, o: Uid) {
        let Some(mode) = self.world.op[o as usize]
            .as_ref()
            .and_then(|p| self.ops[p.template as usize].skill.as_ref())
            .and_then(|p| p.prefab.as_ref())
            .and_then(|p| p.literal_general_modes)
            .and_then(|p| p.1)
        else {
            return;
        };
        self.mode_aura_switch(o, mode, "literal_aura_charged");
    }
    pub(crate) fn mode_aura_dot_death(&mut self, owners: Vec<(Uid, Fp)>) {
        for (o, ratio) in owners {
            if self.world.alive[o as usize] {
                self.heal_from(Some(o), o, self.world.stats[o as usize].max_hp.mul(ratio));
            }
        }
    }
}
