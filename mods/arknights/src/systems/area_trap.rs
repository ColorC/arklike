//! [STUB TrapAttack] Executes area-trap text through ordinary damage and buffs.
use crate::{
    area_trap::Plan,
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, OverrideType, SourceKind},
    data::DamageType,
    event::Sink,
    fp::Fp,
    world::{Uid, World},
};
use std::sync::Arc;

impl<S: Sink> Battle<S> {
    fn area_trap_plan(&self, host: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(host as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .area_trap
            .clone()
    }

    fn area_trap_cross(&self, centre: (Fp, Fp)) -> Vec<Uid> {
        let cell = World::cell_of(centre);
        self.live_hostiles().iter()
            .copied()
            .filter(|&target| {
                if !self.world.alive[target as usize]
                    || self.world.abnormal[target as usize] & crate::buff::ABN_TARGET_FREE_SET != 0
                {
                    return false;
                }
                let target = World::cell_of(self.world.pos[target as usize]);
                self.range_grids.get("x-5").is_some_and(|grids| {
                    grids.iter().any(|&(row, col)| {
                        target.row == cell.row + row && target.col == cell.col + col
                    })
                })
            })
            .collect()
    }

    fn area_trap_wang_targets(&self, host: Uid, token: Uid) -> Vec<Uid> {
        let origin = World::cell_of(self.world.pos[token as usize]);
        let cells: Vec<_> = self
            .area_trap_ready_tokens(host, token)
            .into_iter()
            .map(|token| World::cell_of(self.world.pos[token as usize]))
            .collect();
        let horizontal = cells
            .iter()
            .any(|cell| cell.row == origin.row && cell.col != origin.col);
        let vertical = cells
            .iter()
            .any(|cell| cell.col == origin.col && cell.row != origin.row);
        if !horizontal && !vertical {
            return vec![];
        }
        let min_col = cells
            .iter()
            .map(|cell| cell.col)
            .min()
            .unwrap_or(origin.col);
        let max_col = cells
            .iter()
            .map(|cell| cell.col)
            .max()
            .unwrap_or(origin.col);
        let min_row = cells
            .iter()
            .map(|cell| cell.row)
            .min()
            .unwrap_or(origin.row);
        let max_row = cells
            .iter()
            .map(|cell| cell.row)
            .max()
            .unwrap_or(origin.row);
        // Assumption for “两侧3格”: the connected line segment and three
        // perpendicular cells on either side; intersections hit only once.
        self.live_hostiles().iter()
            .copied()
            .filter(|&target| {
                if !self.world.alive[target as usize]
                    || self.world.abnormal[target as usize] & crate::buff::ABN_TARGET_FREE_SET != 0
                {
                    return false;
                }
                let cell = World::cell_of(self.world.pos[target as usize]);
                let in_row = horizontal
                    && (cell.row - origin.row).abs() <= 3
                    && cell.col >= min_col
                    && cell.col <= max_col;
                let in_col = vertical
                    && (cell.col - origin.col).abs() <= 3
                    && cell.row >= min_row
                    && cell.row <= max_row;
                in_row || in_col
            })
            .collect()
    }

    pub(crate) fn area_trap_explode(&mut self, token: Uid) -> bool {
        let Some((host, centre)) = self.area_trap_token(token) else {
            return false;
        };
        let Some(plan) = self.area_trap_plan(host) else {
            return false;
        };
        self.passive_talent_trap(host);
        match plan.as_ref() {
            Plan::Root {
                scale,
                area,
                duration,
                single,
            } => {
                let mut targets = self.area_trap_targets(host, centre, Fp::from_data(1.7));
                if !area {
                    targets.sort_by_key(|&target| {
                        let pos = self.world.pos[target as usize];
                        let dx = pos.0 - centre.0;
                        let dy = pos.1 - centre.1;
                        (dx.mul(dx) + dy.mul(dy), target)
                    });
                    targets.truncate(1);
                }
                let duration = single
                    .filter(|(count, _)| targets.len() == *count)
                    .map_or(*duration, |(_, duration)| duration);
                self.equipment_wave46_explosion_begin(token,targets.len());
                for target in targets {
                    self.deal_damage(
                        host,
                        target,
                        self.world.stats[host as usize].atk.mul(*scale),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.literal_cc_status(host, target, "root", duration);
                }
            }
            Plan::Frost {
                trap_scale,
                root,
                attack_scale,
                times,
            } => {
                let mut targets = self.area_trap_targets(host, centre, Fp::from_data(0.4));
                targets.sort_unstable();
                targets.truncate(1);
                self.equipment_wave46_explosion_begin(token,targets.len());
                if let Some(target) = targets.first().copied() {
                    self.deal_damage(
                        host,
                        target,
                        self.world.stats[host as usize].atk.mul(*trap_scale),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.literal_cc_status(host, target, "root", *root);
                    // [STUB trapper_e_trait] The host's follow-up shots are not trap damage.
                    self.equipment_wave46_explosion_end(host);
                    if self.multi_target_in_range(host, target) {
                        for _ in 0..*times {
                            self.deal_damage(
                                host,
                                target,
                                self.world.stats[host as usize].atk.mul(*attack_scale),
                                DamageType::Physical,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                        }
                    }
                }
            }
            Plan::Wulfen {
                scale,
                ratio,
                duration,
            } => {
                let tokens = self.area_trap_ready_tokens(host, token);
                for token in &tokens {
                    let Some((_, centre)) = self.area_trap_token(*token) else {
                        continue;
                    };
                    let targets=self.area_trap_cross(centre);
                    self.equipment_wave46_explosion_begin(*token,targets.len());
                    for target in targets {
                        self.deal_damage(
                            host,
                            target,
                            self.world.stats[host as usize].atk.mul(*scale),
                            DamageType::Physical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                        // The first hit attaches the non-stacking defense debuff;
                        // the second hit and later ready traps see that same buff.
                        let mut spec = BuffSpec::simple(
                            "wulfen_token[def]",
                            SourceKind::Skill,
                            Some(*duration),
                            vec![(Attr::Def, FormulaItem::Multiplier, *ratio)],
                        );
                        spec.override_type = OverrideType::Extend;
                        spec.independent_source = true;
                        let spec = self.buffs.register(spec);
                        self.add_buff(spec, target, Some(host));
                        self.deal_damage(
                            host,
                            target,
                            self.world.stats[host as usize].atk.mul(*scale),
                            DamageType::Physical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
                for token in tokens {
                    self.equipment_wave46_explosion_end(host);
        self.area_trap_finish(token);
                }
                return true;
            }
            Plan::Wang {
                scale,
                slow,
                duration,
            } => {
                for target in self.area_trap_wang_targets(host, token) {
                    self.deal_damage(
                        host,
                        target,
                        self.world.stats[host as usize].atk.mul(*scale),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    let spec = self.buffs.register(BuffSpec::simple(
                        "wang_s_2[move_speed]",
                        SourceKind::Skill,
                        Some(*duration),
                        vec![(Attr::MoveSpeed, FormulaItem::Multiplier, *slow)],
                    ));
                    self.add_buff(spec, target, Some(host));
                }
            }
            Plan::Defense {
                scale,
                ratio,
                duration,
            } => {
                let mut targets = self.area_trap_targets(host, centre, Fp::from_data(0.4));
                targets.sort_unstable();
                targets.truncate(1);
                self.equipment_wave46_explosion_begin(token,targets.len());
                if let Some(target) = targets.first().copied() {
                    self.deal_damage(
                        host,
                        target,
                        self.world.stats[host as usize].atk.mul(*scale),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    // The native doroth_s_1[def_down] modifier is FINAL_SCALER.
                    let spec = self.buffs.register(BuffSpec::simple(
                        "doroth_s_1[def_down]",
                        SourceKind::Skill,
                        Some(*duration),
                        vec![(Attr::Def, FormulaItem::FinalScaler, *ratio)],
                    ));
                    self.add_buff(spec, target, Some(host));
                }
            }
        }
        self.equipment_wave46_explosion_end(host);
        self.area_trap_finish(token);
        true
    }
}
