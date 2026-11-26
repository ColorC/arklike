//! [STUB ActiveBuffAbility] Literal token effects run through real summon
//! entities, ordinary cooldowns, attribute Buffs and damage settlement.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    crowd_summons,
    data::{Cell, DamageType},
    event::Sink,
    fp::Fp,
    prefab_active_tv_tokens::{Kind, Plan},
    world::{Uid, World},
};
use std::collections::BTreeMap;
#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    wolves: BTreeMap<Uid, Wolf>,
    extra_damage: bool,
}
struct State {
    start: Fp,
    given: i64,
    held: BTreeMap<Uid, u32>,
}
struct Wolf {
    count: u32,
    next: Fp,
    buff: Option<u32>,
}
impl<S: Sink> Battle<S> {
    fn tv_tokens_plan(&self, owner: Uid) -> Option<Plan> {
        self.active_tv_plan(owner).and_then(|p|p.tv_tokens.clone()).or_else(||self.passive_token_wolf_plan(owner))
    }
    fn tv_tokens_running(&self, owner: Uid) -> bool {
        self.skill_state(owner).is_some_and(|s| s.active.is_some())
    }
    pub(crate) fn tv_tokens_can_deploy(&self, owner: Uid, cell: Cell) -> bool {
        let Some(p) = self.tv_tokens_plan(owner) else {
            return true;
        };
        // Puppet talent spawns are automatic at an enemy's death position;
        // they do not expose a manually deployable card. The wolf's authored
        // token description restricts its tactical point to its host's range.
        if p.kind != Kind::WolfCooperation {
            return false;
        }
        if cell.row < 0
            || cell.col < 0
            || cell.row >= self.level.height
            || cell.col >= self.level.width
        {
            return false;
        }
        let i = (cell.row * self.level.width + cell.col) as usize;
        self.world.op[owner as usize].as_ref().is_some_and(|op| {
            op.range_bits
                .get(i / 64)
                .is_some_and(|bits| bits & (1u64 << (i % 64)) != 0)
        })
    }
    fn tv_owned_tokens(&self, owner: Uid) -> Vec<Uid> {
        self.live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.unit_meta[t as usize].token_host == Some(owner)
            })
            .collect()
    }
    pub(super) fn tv_tokens_cast(&mut self, owner: Uid, _p: &Plan) {
        self.tv_tokens_runtime.states.insert(
            owner,
            State {
                start: self.play_time,
                given: 0,
                held: BTreeMap::new(),
            },
        );
        self.tick_tv_tokens();
    }
    fn tv_tokens_gain(&mut self, owner: Uid, amount: i64) {
        if amount <= 0 {
            return;
        }
        let pre = self.cost;
        self.cost = (pre + amount).min(self.level.options.max_cost.max(pre));
        if pre != self.cost {
            self.emit_cost_change(Some(owner), "literal_wolf_cooperation", pre, self.cost);
        }
    }
    fn tv_tokens_cost_tick(&mut self, owner: Uid, p: &Plan, complete: bool) {
        let Some(s) = self.tv_tokens_runtime.states.get_mut(&owner) else {
            return;
        };
        let amount = if complete {
            p.v("value").floor_int()
        } else {
            (self.play_time - s.start)
                .max(Fp::ZERO)
                .div(p.v("interval"))
                .floor_int()
                * p.v("cost").floor_int()
        }
        .min(p.v("value").floor_int());
        let delta = amount - s.given;
        s.given = amount;
        self.tv_tokens_gain(owner, delta);
    }
    fn tv_tokens_buff(&mut self, owner: Uid, target: Uid, p: &Plan) {
        if self.tv_tokens_runtime.states[&owner]
            .held
            .get(&target)
            .is_some_and(|&b| !self.buffs.insts[b as usize].finished)
        {
            return;
        }
        let mods = if p.kind == Kind::PuppetGuard {
            vec![
                (Attr::BlockCnt, FormulaItem::Addition, p.v("block_cnt")),
                (Attr::MaxHp, FormulaItem::Multiplier, p.v("max_hp")),
                (Attr::Def, FormulaItem::Multiplier, p.v("def")),
            ]
        } else {
            vec![(
                Attr::AttackSpeed,
                FormulaItem::Addition,
                p.v("tecno_s_2[token][mode].attack_speed"),
            )]
        };
        let spec = self.buffs.register(BuffSpec::simple(
            "literal_puppet_skill",
            SourceKind::Skill,
            None,
            mods,
        ));
        if let Some(b) = self.add_buff(spec, target, Some(owner)) {
            self.tv_tokens_runtime
                .states
                .get_mut(&owner)
                .unwrap()
                .held
                .insert(target, b);
        }
    }
    fn tv_wolf_refresh(&mut self, token: Uid, count: u32) {
        let old = self
            .tv_tokens_runtime
            .wolves
            .get_mut(&token)
            .and_then(|s| s.buff.take());
        if let Some(b) = old {
            self.remove_buff(b, "literal_wolf_shadow_refresh");
        }
        let raw = self.world.attrs[token as usize].raw[Attr::BlockCnt.idx()];
        let spec = self.buffs.register(BuffSpec::simple(
            "literal_wolf_shadow_block",
            SourceKind::Talent,
            None,
            vec![(
                Attr::BlockCnt,
                FormulaItem::Addition,
                Fp::from_int(count as i64) - raw,
            )],
        ));
        let buff = self.add_buff(spec, token, self.world.unit_meta[token as usize].token_host);
        self.tv_tokens_runtime.wolves.get_mut(&token).unwrap().buff = buff;
        let used=self.world.blocker[token as usize].as_ref().map_or(0,|b|b.used);self.world.blocker[token as usize]=Some(crate::world::Blocker{capacity:count as i64,used});
    }
    pub(crate) fn tick_tv_tokens(&mut self) {
        let abandoned: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.unit_meta[t as usize]
                    .token_host
                    .is_some_and(|host| {
                        !self.world.alive[host as usize] && self.tv_tokens_plan(host).is_some()
                    })
            })
            .collect();
        for token in abandoned {
            self.tv_tokens_runtime.wolves.remove(&token);
            self.recycle_crowd_token(token);
        }
        for owner in self.live_ops.clone() {
            if !self.world.alive[owner as usize] {
                continue;
            }
            let Some(p) = self.tv_tokens_plan(owner) else {
                continue;
            };
            let tokens = self.tv_owned_tokens(owner);
            if p.kind == Kind::WolfCooperation {
                for &token in &tokens {
                    if !self.tv_tokens_runtime.wolves.contains_key(&token) {
                        // The ordinary passive producer reads the selected
                        // talent text. A standalone native skill plan starts
                        // with its authored two shadows.
                        let initial=self.passive_token_profile(owner).filter(|p|p.role==crate::talent_passive_tokens::Role::Wolf).map_or(2,|p|p.board["$initial_wolves"].floor_int()as u32);
                        self.tv_tokens_runtime.wolves.insert(
                            token,
                            Wolf {
                                count: initial,
                                next: self.play_time + p.wolf_interval,
                                buff: None,
                            },
                        );
                        self.tv_wolf_refresh(token, initial);
                    }
                    let state = self.tv_tokens_runtime.wolves.get_mut(&token).unwrap();
                    let mut changed = false;
                    while self.play_time >= state.next {
                        state.next += p.wolf_interval;
                        let next = (state.count + 1).min(3);
                        changed |= next != state.count;
                        state.count = next;
                    }
                    let count = state.count;
                    if changed {
                        self.tv_wolf_refresh(token, count);
                    }
                }
            }
            if !self.tv_tokens_running(owner) || !self.tv_tokens_runtime.states.contains_key(&owner)
            {
                continue;
            }
            if p.kind == Kind::WolfCooperation {
                self.tv_tokens_cost_tick(owner, &p, false);
            } else {
                for token in tokens {
                    self.tv_tokens_buff(owner, token, &p);
                }
            }
        }
    }
    pub(crate) fn tv_tokens_prevent_death(&mut self, unit: Uid, post: Fp) -> Option<Fp> {
        if post > Fp::ZERO {
            return None;
        }
        let host = self.world.unit_meta[unit as usize].token_host?;
        let p = self.tv_tokens_plan(host)?;
        if p.kind != Kind::WolfCooperation {
            return None;
        }
        let wolf = self.tv_tokens_runtime.wolves.get_mut(&unit)?;
        if wolf.count <= 1 {
            return None;
        }
        wolf.count -= 1;
        let count = wolf.count;
        self.tv_wolf_refresh(unit, count);
        self.equipment_wave47_wolf_loss(unit);
        Some(self.world.stats[unit as usize].max_hp)
    }
    pub(crate) fn tv_tokens_penetration(&self, source: Uid, target: Uid) -> Fp {
        let owner = self.world.unit_meta[source as usize]
            .token_host
            .unwrap_or(source);
        // [STUB WolfCooperation/WolfPen] Both descriptions refer to the
        // same talent operand. The ordinary selected owner talent supplies it
        // to owner and wolf; the skill controller must not add it a second time.
        if self.world.op[owner as usize].as_ref().is_some_and(|op|self.ops[op.template as usize].small_b_talents.iter().any(|p|p.kind==crate::talent_small_b::Kind::WolfPen)){return Fp::ZERO;}
        let Some(p) = self
            .tv_tokens_plan(owner)
            .filter(|p| p.kind == Kind::WolfCooperation)
        else {
            return Fp::ZERO;
        };
        if self.world.blocked_by[target as usize]
            .is_some_and(|t| self.world.unit_meta[t as usize].token_host == Some(owner))
        {
            p.penetration
        } else {
            Fp::ZERO
        }
    }
    pub(crate) fn tv_tokens_after_damage(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        _dtype: DamageType,
        amount: Fp,
        _attack_type: Option<crate::damage_context::SourceAttackType>,
    ) {
        if self.tv_tokens_runtime.extra_damage || amount <= Fp::ZERO {
            return;
        }
        let Some(source) = source else {
            return;
        };
        let owner = self.world.unit_meta[source as usize]
            .token_host
            .unwrap_or(source);
        let Some(p) = self
            .tv_tokens_plan(owner)
            .filter(|p| p.kind == Kind::WolfCooperation)
        else {
            return;
        };
        if !p.values.contains_key("attack@vigil_s_3.atk_scale"){return;}
        if !self.tv_tokens_running(owner)
            || !self.world.blocked_by[target as usize]
                .is_some_and(|t| self.world.unit_meta[t as usize].token_host == Some(owner))
        {
            return;
        }
        self.tv_tokens_runtime.extra_damage = true;
        self.deal_damage(
            source,
            target,
            self.world.stats[owner as usize]
                .atk
                .mul(p.v("attack@vigil_s_3.atk_scale")),
            DamageType::Magical,
            Fp::ZERO,
            Fp::ZERO,
        );
        self.tv_tokens_runtime.extra_damage = false;
    }
    pub(crate) fn tv_tokens_token_attack(&mut self, token: Uid) -> bool {
        let Some(host) = self.world.unit_meta[token as usize].token_host else {
            return false;
        };
        let Some(p) = self.tv_tokens_plan(host) else {
            return false;
        };
        if p.values.is_empty() && self.talent_probability_cost_wolf_override(host){return false;}
        self.op_cooldown_tick(token);
        if !self.world.attack[token as usize]
            .as_ref()
            .is_some_and(|a| a.timer.is_ready())
        {
            return true;
        }
        let ranged = p.kind == Kind::PuppetRanged && self.tv_tokens_running(host);
        let targets = self.select_operator_targets(if ranged { host } else { token }, 1);
        let Some(&target) = targets.first() else {
            return true;
        };
        self.world.attack[token as usize]
            .as_mut()
            .unwrap()
            .timer
            .next();
        let hits = if p.kind == Kind::WolfCooperation {
            self.tv_tokens_runtime
                .wolves
                .get(&token)
                .map_or(2, |s| s.count)
        } else {
            1
        };
        let dtype = if p.kind == Kind::WolfCooperation {
            DamageType::Physical
        } else {
            DamageType::Magical
        };
        for _ in 0..hits {
            if !self.world.alive[target as usize] {
                break;
            }
            self.deal_damage(
                token,
                target,
                self.world.stats[token as usize].atk,
                dtype,
                Fp::ZERO,
                Fp::ZERO,
            );
        }
        true
    }
    fn tv_nearest_cells(&self, owner: Uid, count: usize) -> Vec<Cell> {
        let origin = self.world.pos[owner as usize];
        let mut cells = vec![];
        for row in 0..self.level.height {
            for col in 0..self.level.width {
                let c = Cell { row, col };
                let i = (row * self.level.width + col) as usize;
                if self.level.tiles[i].buildable & 1 != 0 && self.op_at_cell[i].is_none() {
                    cells.push(c);
                }
            }
        }
        // Equal-distance deployable tiles use map order, since prose leaves ties unspecified.
        cells.sort_by_key(|c| {
            (
                crate::route::distance(origin, crate::route::centre(*c)),
                c.row,
                c.col,
            )
        });
        cells.truncate(count);
        cells
    }
    pub(crate) fn tv_tokens_enemy_death(&mut self, enemy: Uid) {
        if !self.world.enemy[enemy as usize].is_some_and(|e| !e.flying) {
            return;
        }
        let cell = World::cell_of(self.world.pos[enemy as usize]);
        for owner in self.live_ops.clone() {
            if self.aura_plans(owner).iter().any(|p|p.kind==crate::talent_aura::Kind::DeathSummon){continue;}
            if !self.world.alive[owner as usize] {
                continue;
            }
            let Some(p) = self
                .tv_tokens_plan(owner)
                .filter(|p| p.kind != Kind::WolfCooperation)
            else {
                continue;
            };
            if !self.active_extra_scope(owner, enemy)
                || self.tv_owned_tokens(owner).len() >= p.max_tokens
            {
                continue;
            }
            let direction = self.world.op[owner as usize].as_ref().unwrap().range_dir;
            // First talent explicitly creates the puppet at the defeated ground enemy's tile.
            // A corpse can share its rounded cell with the blocker. Puppet
            // generation is a talent spawn, so it does not spend a free deploy
            // slot; preserve that cell's existing ordinary deploy occupant.
            let index = (cell.row * self.level.width + cell.col) as usize;
            let occupant = self.op_at_cell.get_mut(index).and_then(Option::take);
            self.spawn_crowd_token(
                owner,
                cell,
                direction,
                &crowd_summons::Plan::default(),
                None,
            );
            if let Some(occupant) = occupant {
                self.op_at_cell[index] = Some(occupant);
            }
        }
    }
    pub(super) fn tv_tokens_finish(&mut self, owner: Uid, why: &str) {
        let Some(p) = self.tv_tokens_plan(owner) else {
            return;
        };
        if p.kind == Kind::WolfCooperation && why == "time_up" {
            self.tv_tokens_cost_tick(owner, &p, true);
        }
        if let Some(state) = self.tv_tokens_runtime.states.remove(&owner) {
            for (_, b) in state.held {
                self.remove_buff(b, "literal_puppet_skill_end");
            }
        }
        let tokens = self.tv_owned_tokens(owner);
        if matches!(why, "owner_dead" | "retreat" | "withdraw" | "fake_death") {
            for token in tokens {
                self.tv_tokens_runtime.wolves.remove(&token);
                self.recycle_crowd_token(token);
            }
            return;
        }
        if p.kind == Kind::PuppetRanged {
            let count = tokens.len();
            for token in tokens {
                self.recycle_crowd_token(token);
            }
            let direction = self.world.op[owner as usize].as_ref().unwrap().range_dir;
            for cell in self.tv_nearest_cells(owner, count) {
                self.spawn_crowd_token(
                    owner,
                    cell,
                    direction,
                    &crowd_summons::Plan::default(),
                    None,
                );
            }
        }
    }
}

impl<S:Sink> Battle<S>{
 pub(crate) fn tv_token_wolf_count(&self,token:Uid)->Option<u32>{self.tv_tokens_runtime.wolves.get(&token).map(|w|w.count)}
 pub(crate) fn tv_gain_wolf(&mut self,host:Uid)->u32{
  self.tick_tv_tokens();let tokens=self.tv_owned_tokens(host);let mut count=2;for t in tokens{if let Some(w)=self.tv_tokens_runtime.wolves.get_mut(&t){w.count=(w.count+1).min(3);count=w.count;self.tv_wolf_refresh(t,count);}}count
 }
}
