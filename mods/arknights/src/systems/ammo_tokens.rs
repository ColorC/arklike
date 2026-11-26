//! [STUB Summon/Trap/CastSkillWithLimitTimes] Ammo-linked token and special states.
//! Ordinary token entities, attack delivery, damage, deployment and skill-end Buffs are the hosts.
use crate::{
    ammo::{Kind, Plan},
    ammo_token::TokenKind,
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::{Cell, DamageType},
    event::Sink,
    fp::Fp,
    world::{OpHit, Uid, World},
};
use std::{collections::{BTreeMap, BTreeSet}, sync::Arc};

#[derive(Default)]
pub(crate) struct Runtime {
    tokens: BTreeMap<Uid, (Uid, TokenKind)>,
    vulnerable: BTreeMap<Uid, (Fp, Fp)>,
    takeoffs: BTreeMap<Uid, Takeoff>,
    slows: BTreeMap<Uid, u32>,
    steals: BTreeMap<Uid, Steal>,
    deliveries: BTreeMap<Uid, u32>,
}

struct Takeoff {
    original_range: crate::grid_range::GridRange,
    original_block: i64,
}

struct Steal {
    target: Uid,
    held: Vec<u32>,
    start: Fp,
    life: Fp,
    barriers: Vec<(Uid, Fp)>,
}

impl<S: Sink> Battle<S> {
    fn special_token_plan(&self, owner: Uid) -> Option<crate::ammo_token::Plan> {
        self.ammo_plan(owner)?.token.clone()
    }

    pub fn ammo_token_ids(&self, owner: Uid) -> Vec<Uid> {
        self.ammo_token_runtime.tokens.iter()
            .filter(|(_, (host, _))| *host == owner)
            .map(|(&uid, _)| uid)
            .filter(|&uid| self.world.alive[uid as usize])
            .collect()
    }

    pub fn ammo_token_fragile(&self, target: Uid) -> Option<Fp> {
        self.ammo_token_runtime.vulnerable.get(&target).map(|(scale, _)| *scale)
    }

    pub fn ammo_takeoff_active(&self, owner: Uid) -> bool {
        self.ammo_token_runtime.takeoffs.contains_key(&owner)
    }

    pub fn ammo_steal_target(&self, owner: Uid) -> Option<Uid> {
        self.ammo_token_runtime.steals.get(&owner).map(|state| state.target)
    }

    pub(crate) fn register_ammo_token(&mut self, host: Uid, token: Uid, kind: TokenKind) {
        self.ammo_token_runtime.tokens.insert(token, (host, kind));
        if kind == TokenKind::Wisdel {
            self.world.state_abn[token as usize] &= !crate::buff::ABN_TARGET_FREE;
            self.world.abnormal[token as usize] &= !crate::buff::ABN_TARGET_FREE;
        }
    }

    fn spawn_ammo_token(&mut self, owner: Uid, cell: Cell, plan: &crate::ammo_token::Plan) -> Option<Uid> {
        let direction = self.world.op[owner as usize].as_ref()?.range_dir;
        self.spawn_crowd_token(owner, cell, direction, &plan.summon, None)
    }

    pub(crate) fn start_ammo_special(&mut self, owner: Uid, plan: Arc<Plan>) {
        if let Some(token) = &plan.token {
            match token.kind {
                TokenKind::Wisdel => {
                    let existing = self.ammo_token_ids(owner).len();
                    let count = (plan.values["max_cnt"].floor_int().max(0) as usize).min(3usize.saturating_sub(existing));
                    for cell in self.summon_free_cells(owner, count) {
                        self.spawn_ammo_token(owner, cell, token);
                    }
                }
                TokenKind::Ela => {}
                TokenKind::Wang => {
                    self.summon_reset_stock(owner, self.crowd_summon_stock(owner), 9);
                    let gain = plan.values["cnt"].floor_int().max(0) as u32;
                    let added = self.summon_gain(owner, gain);
                    let mut cells = vec![];
                    for enemy in self.live_hostiles().iter().copied().filter(|&enemy| {
                        self.world.alive[enemy as usize] && self.multi_target_in_range(owner, enemy)
                    }) {
                        let cell = World::cell_of(self.world.pos[enemy as usize]);
                        if !cells.contains(&cell) {
                            cells.push(cell);
                        }
                    }
                    for cell in cells.into_iter().take((gain - added) as usize) {
                        self.spawn_ammo_token(owner, cell, token);
                    }
                }
                TokenKind::Relay => {
                    let tokens = self.ammo_token_ids(owner);
                    for token_uid in tokens {
                        self.area_trap_finish(token_uid);
                        self.ammo_token_runtime.tokens.remove(&token_uid);
                    }
                    // The two additional relays plus the reset original make three available cards.
                    self.summon_reset_stock(owner, plan.values["token_recharge_cnt"].floor_int().max(0) as u32 + 1, 3);
                }
                TokenKind::Delivery => {
                    self.summon_gain(owner, 1);
                }
            }
        }
        match plan.kind {
            Kind::Takeoff => self.start_takeoff(owner, plan),
            Kind::Steal => self.start_steal(owner, plan),
            _ => {}
        }
    }

    fn start_takeoff(&mut self, owner: Uid, _plan: Arc<Plan>) {
        let original_block = self.world.blocker[owner as usize].as_ref().map_or(0, |block| block.capacity);
        let original_range = self.world.op[owner as usize].as_ref().unwrap().range_bits.clone();
        self.ammo_token_runtime.takeoffs.insert(owner, Takeoff { original_range, original_block });
        if let Some(block) = self.world.blocker[owner as usize].as_mut() {
            block.capacity = 2;
        }
    }

    fn start_steal(&mut self, owner: Uid, plan: Arc<Plan>) {
        let in_range = |battle: &Self, target: Uid| {
            let op = battle.world.op[owner as usize].as_ref().unwrap();
            let cell = World::cell_of(battle.world.pos[target as usize]);
            if cell.row < 0 || cell.col < 0 || cell.row >= battle.level.height || cell.col >= battle.level.width {
                return false;
            }
            let index = (cell.row * battle.level.width + cell.col) as usize;
            op.range_bits.get(index / 64).is_some_and(|bits| bits & (1u64 << (index % 64)) != 0)
        };
        // The text chooses no ally: use the first deployed non-token operator in range.
        let target = self.live_ops.iter().copied().find(|&target| {
            target != owner && self.world.alive[target as usize]
                && self.world.unit_meta[target as usize].token_host.is_none()
                && in_range(self, target)
        });
        let mut held = vec![];
        let mut barriers = vec![];
        if let Some(target) = target {
            for (unit, amount) in [(target, -plan.values["steal"]), (owner, plan.values["steal"])] {
                let spec = self.buffs.register(BuffSpec::simple(
                    "ammo_steal_attack_speed",
                    SourceKind::Skill,
                    None,
                    vec![(Attr::AttackSpeed, FormulaItem::Addition, amount)],
                ));
                if let Some(buff) = self.add_buff(spec, unit, Some(owner)) {
                    held.push(buff);
                }
            }
            self.bonus_ammo(owner, plan.values["addtional_ammo_each"].floor_int().max(0) as u32);
            for unit in [owner, target] {
                let amount = self.world.stats[unit as usize].max_hp.mul(plan.values["shield_max_hp_ratio"]);
                let life = plan.values["shield_max_duration"];
                self.grant_healing_shield(owner, unit, amount, amount, life, None);
                barriers.push((unit, amount));
            }
        }
        self.ammo_token_runtime.steals.insert(owner, Steal {
            target: target.unwrap_or(owner),
            held,
            start: self.play_time,
            life: plan.values["shield_max_duration"],
            barriers,
        });
    }

    pub(crate) fn ammo_after_range_change(&mut self, owner: Uid) {
        if !self.ammo_token_runtime.takeoffs.contains_key(&owner) {
            return;
        }
        let op = self.world.op[owner as usize].as_ref().unwrap();
        let mut bits = op.range_bits.clone();
        for row in op.tile.row - 1..=op.tile.row + 1 {
            for col in op.tile.col - 1..=op.tile.col + 1 {
                bits.insert(crate::data::Cell{row,col});
            }
        }
        self.world.op[owner as usize].as_mut().unwrap().range_bits = bits;
    }

    pub(crate) fn ammo_takeoff_can_block(&self, owner: Uid) -> bool {
        self.ammo_token_runtime.takeoffs.contains_key(&owner)
    }

    pub(crate) fn ammo_token_spawned(&mut self, owner: Uid, token: Uid) {
        let Some(plan) = self.special_token_plan(owner) else { return };
        self.register_ammo_token(owner, token, plan.kind);
    }

    pub(crate) fn ammo_token_passive(&self, token: Uid) -> bool {
        self.ammo_token_runtime.tokens.get(&token)
            .is_some_and(|(_, kind)| matches!(kind, TokenKind::Relay | TokenKind::Delivery))
    }

    pub(crate) fn ammo_token_can_deploy(&self, owner: Uid, cell: Cell) -> Option<bool> {
        let plan = self.special_token_plan(owner)?;
        if plan.kind != TokenKind::Wang || !self.ammo_active(owner) {
            return None;
        }
        let enemy = self.live_hostiles().iter().copied().any(|enemy| {
            self.world.alive[enemy as usize] && World::cell_of(self.world.pos[enemy as usize]) == cell
        });
        enemy.then_some(true)
    }

    pub(crate) fn ammo_token_deployed(&mut self, owner: Uid, token: Uid) {
        let Some(plan) = self.special_token_plan(owner) else { return };
        self.register_ammo_token(owner, token, plan.kind);
        if plan.kind != TokenKind::Wang || !self.ammo_active(owner) {
            return;
        }
        let origin = self.world.op[token as usize].as_ref().unwrap().tile;
        let mut cells: Vec<Cell> = self.live_hostiles().iter().copied().filter(|&enemy| {
            self.world.alive[enemy as usize] && self.multi_target_in_range(owner, enemy)
        }).map(|enemy| World::cell_of(self.world.pos[enemy as usize]))
            .filter(|cell| (cell.row - origin.row).abs() + (cell.col - origin.col).abs() == 1)
            .collect();
        let mut adjacent = vec![];
        for (dr, dc) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
            let cell = Cell { row: origin.row + dr, col: origin.col + dc };
            if cell.row < 0 || cell.col < 0 || cell.row >= self.level.height || cell.col >= self.level.width {
                continue;
            }
            let index = (cell.row * self.level.width + cell.col) as usize;
            if self.level.tiles[index].walkable() && self.op_at_cell[index].is_none() {
                adjacent.push(cell);
            }
        }
        cells.extend(adjacent);
        cells.dedup();
        for cell in cells.into_iter().take(3) {
            if self.ammo_remaining(owner) == Some(0) {
                break;
            }
            if self.spawn_ammo_token(owner, cell, &plan).is_some() {
                self.consume_ammo_direct(owner, 1);
            }
        }
        if self.crowd_summon_stock(owner) == 0 || self.ammo_remaining(owner) == Some(0) {
            self.ammo_after_attack(owner);
        }
    }

    pub(crate) fn ammo_token_explode(&mut self, token: Uid) -> bool {
        let Some((owner, kind)) = self.ammo_token_runtime.tokens.get(&token).copied() else { return false };
        if !matches!(kind, TokenKind::Ela | TokenKind::Wang) {
            return false;
        }
        let Some(plan) = self.special_token_plan(owner) else { return false };
        let centre = self.world.pos[token as usize];
        let targets = self.area_trap_targets(owner, centre, plan.summon.radius);
        for target in targets {
            match kind {
                TokenKind::Ela => {
                    self.literal_cc_status(owner, target, "sluggish", plan.summon.sluggish);
                    let scale = Fp::ONE + self.ammo_plan(owner).unwrap().values["fake_damage_scale"];
                    self.ammo_token_runtime.vulnerable.insert(target, (scale, self.play_time + plan.summon.sluggish));
                }
                TokenKind::Wang => {
                    let amount = self.world.stats[owner as usize].atk.mul(plan.summon.scale);
                    self.deal_damage(owner, target, amount, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                }
                _ => {}
            }
        }
        self.area_trap_finish(token);
        self.ammo_token_runtime.tokens.remove(&token);
        true
    }

    fn fire_special(&mut self, owner: Uid, targets: Vec<Uid>, scale: Fp, dtype: DamageType) {
        let Some(&input_target) = targets.first() else { return };
        if let Some(attack) = self.world.attack[owner as usize].as_mut() {
            attack.timer.next();
        }
        self.op_deliver(owner, OpHit {
            recover_sp: true,
            selector: None,
            replacement_targets: None,
            input_target,
            targets,
            times: 1,
            scale,
            dtype,
            healer: false,
            cc: vec![],
            proj: None,
            reselect: None,
            area: None,
        });
        self.operator_after_attack(owner, None, 1, 0);
    }

    pub(crate) fn ammo_special_attack(&mut self, owner: Uid, plan: Arc<Plan>) -> Option<bool> {
        if plan.kind == Kind::Takeoff {
            let targets = self.select_operator_targets(owner, usize::MAX);
            let ground: Vec<_> = targets.iter().copied().filter(|&target| {
                !self.world.enemy[target as usize].is_some_and(|enemy| enemy.flying)
            }).take(plan.values["attack@max_walk_target"].floor_int().max(0) as usize).collect();
            let flying = targets.iter().copied().find(|&target| {
                self.world.enemy[target as usize].is_some_and(|enemy| enemy.flying)
            });
            let mut selected = ground;
            selected.extend(flying);
            self.fire_special(owner, selected, plan.attack.scale, DamageType::Physical);
            return Some(true);
        }
        let token = plan.token.as_ref()?;
        match token.kind {
            TokenKind::Wisdel => {
                let (target, _, _, _) = self.select_operator_target(owner)?;
                // “大幅扩大” has no radius: use the existing 1.7-tile splash convention.
                let centre = self.world.pos[target as usize];
                let targets: Vec<_> = std::iter::once(target).chain(self.live_hostiles().iter().copied().filter(|&enemy| {
                    enemy != target && self.world.alive[enemy as usize]
                        && crate::route::distance(centre, self.world.pos[enemy as usize]) <= Fp::from_data(1.7)
                })).collect();
                self.fire_special(owner, targets, plan.attack.scale.mul(token.talent_main_scale), DamageType::Physical);
                Some(true)
            }
            TokenKind::Ela => {
                let affected = self.select_operator_targets(owner, usize::MAX).into_iter()
                    .find(|target| self.ammo_token_runtime.vulnerable.get(target).is_some_and(|(_, end)| *end > self.play_time));
                let target = affected.or_else(|| self.select_operator_target(owner).map(|selected| selected.0));
                if let Some(target) = target {
                    self.fire_special(owner, vec![target], Fp::ONE, DamageType::Physical);
                }
                Some(true)
            }
            TokenKind::Wang => Some(true),
            TokenKind::Relay => {
                if self.play_time < self.ammo_runtime_start(owner) + plan.values["charge_time"] {
                    return Some(true);
                }
                if let Some((target, _, _, _)) = self.select_operator_target(owner) {
                    self.fire_special(owner, vec![target], plan.attack.scale, DamageType::Magical);
                }
                Some(true)
            }
            TokenKind::Delivery => None,
        }
    }

    fn ammo_runtime_start(&self, owner: Uid) -> Fp {
        self.skill_active_since.get(&owner).map_or(self.play_time, |frame| {
            self.play_time - Fp::from_int(i64::from(self.frame.saturating_sub(*frame))).mul(self.dt)
        })
    }

    pub(crate) fn ammo_token_attack(&mut self, owner: Uid) -> bool {
        let Some((host, kind)) = self.ammo_token_runtime.tokens.get(&owner).copied() else { return false };
        self.op_cooldown_tick(owner);
        if kind != TokenKind::Wisdel || !self.world.alive[host as usize]
            || !self.world.attack[owner as usize].as_ref().is_some_and(|attack| attack.timer.is_ready()) {
            return true;
        }
        if let Some((target, _, _, _)) = self.select_operator_target(host) {
            self.world.attack[owner as usize].as_mut().unwrap().timer.next();
            let amount = self.world.stats[owner as usize].atk;
            self.deal_damage(owner, target, amount, DamageType::Physical, Fp::ZERO, Fp::ZERO);
            if let Some(plan) = self.ammo_plan(host) {
                let sp = plan.values.get("sp").copied().unwrap_or(Fp::ZERO);
                if sp > Fp::ZERO {
                    self.modify_entity_sp(host, sp, true, "ammo_shadow_attack");
                }
            }
        }
        true
    }

    pub(crate) fn ammo_special_on_hit(&mut self, owner: Uid, target: Uid) {
        let Some(state) = self.ammo_runtime_state(owner) else { return };
        let plan = state.0;
        let first = state.2;
        if plan.kind == Kind::Token && first {
            match plan.token.as_ref().unwrap().kind {
                TokenKind::Wisdel => {
                    let token = plan.token.as_ref().unwrap();
                    // The class trait's aftershock hits the same enlarged splash once more.
                    let centre = self.world.pos[target as usize];
                    let targets: Vec<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
                        self.world.alive[enemy as usize]
                            && crate::route::distance(centre, self.world.pos[enemy as usize]) <= Fp::from_data(1.7)
                    }).collect();
                    let scale = plan.attack.scale.mul(plan.values.get("trait@aftershock").copied().unwrap_or(Fp::ONE));
                    for enemy in targets {
                        let amount = self.world.stats[owner as usize].atk.mul(scale);
                        self.deal_damage(owner, enemy, amount, DamageType::Physical, Fp::ZERO, Fp::ZERO);
                    }
                    if self.roll(plan.values["attack@prob"]) {
                        let scale = token.talent_bomb_scale;
                        let radius = token.talent_bomb_radius;
                        let targets: Vec<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
                            self.world.alive[enemy as usize]
                                && crate::route::distance(centre, self.world.pos[enemy as usize]) <= radius
                        }).collect();
                        for enemy in targets {
                            let amount = self.world.stats[owner as usize].atk.mul(scale);
                            self.deal_damage(owner, enemy, amount, DamageType::Physical, Fp::ZERO, Fp::ZERO);
                            self.literal_cc_status(owner, enemy, "stun", token.talent_bomb_stun);
                        }
                    }
                }
                TokenKind::Relay => {
                    let relay = self.ammo_token_ids(owner).into_iter().any(|relay| {
                        // “经过中继器”没有给折线路径半径：按目标邻近中继器判定。
                        crate::route::distance(self.world.pos[target as usize], self.world.pos[relay as usize]) <= Fp::from_data(1.1)
                    });
                    let extra = if relay { plan.values["attack@extra_sluggish"] } else { Fp::ZERO };
                    self.literal_cc_status(owner, target, "sluggish", plan.values["attack@origin_sluggish"] + extra);
                    if relay {
                        let amount = self.world.stats[owner as usize].atk.mul(plan.values["attack@extra_atk_scale"]);
                        self.deal_damage(owner, target, amount, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                    }
                }
                _ => {}
            }
        }
    }

    fn ammo_runtime_state(&mut self, owner: Uid) -> Option<(Arc<Plan>, u64, bool)> {
        let plan = self.ammo_plan(owner)?;
        let spell = self.ammo_spell(owner)?;
        let first = self.ammo_mark_effect_spell(owner, spell);
        Some((plan, spell, first))
    }

    pub(crate) fn ammo_special_on_spell(&mut self, owner: Uid) {
        let Some(plan) = self.special_token_plan(owner).filter(|plan| plan.kind == TokenKind::Delivery) else { return };
        let Some((token, (_, _))) = self.ammo_token_runtime.tokens.iter()
            .find(|(_, (host, kind))| *host == owner && *kind == TokenKind::Delivery)
            .map(|(&uid, state)| (uid, *state)) else { return };
        let cell = self.world.op[token as usize].as_ref().unwrap().tile;
        let centre = self.world.pos[token as usize];
        let skill = self.ammo_plan(owner).unwrap();
        let targets: Vec<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
            self.world.alive[enemy as usize] && crate::route::distance(centre, self.world.pos[enemy as usize]) <= Fp::from_data(1.1)
        }).collect();
        for enemy in targets {
            let amount = self.world.stats[owner as usize].atk.mul(skill.values["attack@cannon_atk_scale"]);
            self.deal_damage(owner, enemy, amount, DamageType::Physical, Fp::ZERO, Fp::ZERO);
        }
        let delivered = self.ammo_token_runtime.deliveries.get(&owner).copied().unwrap_or(0);
        if delivered >= skill.values["max_deploy_character"].floor_int().max(0) as u32 || self.act44_current_deployed() >= self.level.options.character_limit {
            return;
        }
        let index = (cell.row * self.level.width + cell.col) as usize;
        if self.op_at_cell[index].is_some_and(|uid| uid != token) || !self.level.tiles[index].walkable() {
            return;
        }
        let candidate = (0..self.n_squad).filter(|&ti| {
            self.ops[ti].melee && self.cards[ti].on_field.is_none()
        }).max_by_key(|&ti| (self.cards[ti].ready_frame, std::cmp::Reverse(ti)));
        let Some(ti) = candidate else { return };
        let direction = self.world.op[token as usize].as_ref().unwrap().range_dir;
        if let Err(why)=self.squad_deploy_source_check(ti,cell) {self.refuse(crate::backend::Mech::Component,why);return;}
        self.area_trap_finish(token);
        self.ammo_token_runtime.tokens.remove(&token);
        let deployed = match self.try_deploy_squad_unit(ti, cell, direction, 0) {
            Ok(uid)=>uid,Err(why)=>{self.refuse(crate::backend::Mech::Component,why);return;},
        };
        self.ammo_token_runtime.deliveries.insert(owner, delivered + 1);
        self.modify_entity_sp(deployed, skill.values["attack@sp"], true, "ammo_delivery");
    }

    fn tick_takeoff(&mut self) {
        let owners: Vec<_> = self.ammo_token_runtime.takeoffs.keys().copied().collect();
        for owner in owners {
            let Some(plan) = self.ammo_plan(owner) else { continue };
            let no_block = self.world.blocker[owner as usize].as_ref().is_none_or(|block| block.used == 0);
            if no_block {
                let target = self.live_hostiles().iter().copied().find(|&enemy| {
                    if !self.world.alive[enemy as usize] || self.world.blocked_by[enemy as usize].is_some()
                        || !self.world.enemy[enemy as usize].is_some_and(|enemy| enemy.flying && !enemy.unblockable) {
                        return false;
                    }
                    let cell = World::cell_of(self.world.pos[enemy as usize]);
                    if cell.row < 0 || cell.col < 0 || cell.row >= self.level.height || cell.col >= self.level.width {
                        return false;
                    }
                    let index = (cell.row * self.level.width + cell.col) as usize;
                    self.ammo_token_runtime.takeoffs[&owner].original_range.get(index / 64)
                        .is_some_and(|bits| bits & (1u64 << (index % 64)) != 0)
                });
                if let Some(enemy) = target {
                    let cell = World::cell_of(self.world.pos[enemy as usize]);
                    let index = (cell.row * self.level.width + cell.col) as usize;
                    if self.op_at_cell[index].is_none() {
                        let old = self.world.op[owner as usize].as_ref().unwrap().tile;
                        let old_index = (old.row * self.level.width + old.col) as usize;
                        self.op_at_cell[old_index] = None;
                        self.op_at_cell[index] = Some(owner);
                        self.world.op[owner as usize].as_mut().unwrap().tile = cell;
                        self.world.pos[owner as usize] = crate::route::centre(cell);
                        self.tile_sync_unit(owner);
                        self.rebuild_range(owner);
                        self.ammo_after_range_change(owner);
                    }
                }
            }
            let wanted: BTreeSet<_> = self.live_hostiles().iter().copied().filter(|&enemy| {
                self.world.alive[enemy as usize] && self.world.enemy[enemy as usize].is_some_and(|enemy| enemy.flying)
                    && self.multi_target_in_range(owner, enemy)
            }).collect();
            let stale: Vec<_> = self.ammo_token_runtime.slows.keys().copied().filter(|target| !wanted.contains(target)).collect();
            for target in stale {
                if let Some(buff) = self.ammo_token_runtime.slows.remove(&target) {
                    self.remove_buff(buff, "ammo_takeoff_slow_end");
                }
            }
            for target in wanted {
                if let Some(&buff) = self.ammo_token_runtime.slows.get(&target) {
                    if !self.buffs.insts[buff as usize].finished {
                        self.buffs.insts[buff as usize].remaining = Some(self.dt + self.dt);
                        continue;
                    }
                }
                let spec = self.buffs.register(BuffSpec::simple(
                    "ammo_takeoff_slow",
                    SourceKind::Skill,
                    Some(self.dt + self.dt),
                    vec![(Attr::MoveSpeed, FormulaItem::Multiplier, plan.values["move_speed"])],
                ));
                if let Some(buff) = self.add_buff(spec, target, Some(owner)) {
                    self.ammo_token_runtime.slows.insert(target, buff);
                }
            }
        }
    }

    fn tick_steal(&mut self) {
        let states: Vec<_> = self.ammo_token_runtime.steals.values()
            .map(|state| (state.start, state.life, state.barriers.clone()))
            .collect();
        for (start, life, barriers) in states {
            let elapsed = (self.play_time - start).max(Fp::ZERO);
            let remaining = (life - elapsed).max(Fp::ZERO);
            for (target, initial) in barriers {
                let cap = initial.mul(remaining.div(life));
                let current = self.healing_shield_amount(target).unwrap_or(Fp::ZERO).min(cap);
                if current > Fp::ZERO && remaining > Fp::ZERO {
                    self.grant_healing_shield(target, target, current, initial, remaining, None);
                } else {
                    self.clear_healing_shield(target);
                }
            }
        }
        self.ammo_token_runtime.vulnerable.retain(|_, (_, end)| *end > self.play_time);
    }

    pub(crate) fn tick_ammo_special(&mut self) {
        self.tick_takeoff();
        self.tick_steal();
    }

    pub(crate) fn ammo_special_damage_scale(&self, source: Option<Uid>, target: Uid, dtype: DamageType) -> Fp {
        let vulnerable = self.ammo_token_runtime.vulnerable.get(&target)
            .filter(|(_, end)| *end > self.play_time).map_or(Fp::ONE, |(scale, _)| *scale);
        let air = if dtype != DamageType::True && source.is_some_and(|source| self.world.enemy[source as usize].is_some_and(|enemy| enemy.flying)) {
            self.ammo_plan(target).filter(|plan| plan.kind == Kind::Takeoff)
                .filter(|_| self.ammo_takeoff_active(target))
                .map_or(Fp::ONE, |plan| Fp::ONE - plan.values["damage_resistance"])
        } else {
            Fp::ONE
        };
        vulnerable.mul(air)
    }

    pub(crate) fn finish_ammo_special(&mut self, owner: Uid, plan: &Plan) {
        if let Some(token) = &plan.token {
            match token.kind {
                TokenKind::Wisdel | TokenKind::Delivery => {}
                TokenKind::Ela => {
                    if self.world.alive[owner as usize] {
                        self.summon_gain(owner, plan.values["cnt"].floor_int().max(0) as u32);
                    }
                }
                TokenKind::Wang => {
                    if self.world.alive[owner as usize] {
                        self.summon_gain(owner, self.ammo_remaining(owner).unwrap_or(0));
                    }
                }
                TokenKind::Relay => {
                    for token_uid in self.ammo_token_ids(owner) {
                        if self.ammo_token_runtime.tokens.get(&token_uid).is_some_and(|(_, kind)| *kind == TokenKind::Relay) {
                            self.area_trap_finish(token_uid);
                            self.ammo_token_runtime.tokens.remove(&token_uid);
                        }
                    }
                }
            }
        }
        if plan.kind == Kind::Steal {
            if let Some(mut state) = self.ammo_token_runtime.steals.remove(&owner) {
                for buff in state.held.drain(..) {
                    if !self.buffs.insts[buff as usize].finished {
                        self.remove_buff(buff, "ammo_steal_end");
                    }
                }
                state.held.clear();
                self.ammo_token_runtime.steals.insert(owner, state);
            }
        }
        if plan.kind == Kind::Takeoff {
            if let Some(state) = self.ammo_token_runtime.takeoffs.remove(&owner) {
                if self.world.alive[owner as usize] {
                    self.world.op[owner as usize].as_mut().unwrap().range_bits = state.original_range;
                    if let Some(block) = self.world.blocker[owner as usize].as_mut() {
                        block.capacity = state.original_block;
                    }
                }
            }
            let slows = std::mem::take(&mut self.ammo_token_runtime.slows);
            for (_, buff) in slows {
                self.remove_buff(buff, "ammo_takeoff_end");
            }
        }
    }
}
