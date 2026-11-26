//! [STUB AmmoSkillCountModifier] Stealing ammunition changes the target's
//! current skill stock. It neither fires an attack nor grants spare-ammo rolls.
use crate::{
    battle::Battle, enemy_attack_payload_hosts::Node, event::Sink, nodes::BbRef,
    systems::nodes::Ctx,
};

impl<S: Sink> Battle<S> {
    pub(crate) fn attack_payload_carry_tick(&mut self) {
        let mut keep = Vec::new();
        for carry in std::mem::take(&mut self.attack_payloads.carried) {
            if self.world.alive[carry.host as usize] && self.play_time < carry.until {
                keep.push(carry);
                continue;
            }
            let root = crate::world::World::cell_of(self.world.pos[carry.host as usize]);
            let mask = if self.ops[carry.card].melee { 1 } else { 2 };
            // The template checks buildability before putting a Character
            // down. Assume nearest valid tile when the current tile is full.
            let cell = (0..self.level.height)
                .flat_map(|row| {
                    (0..self.level.width).map(move |col| crate::data::Cell { row, col })
                })
                .filter(|c| {
                    self.level.tile(*c).is_some_and(|t| t.buildable & mask != 0)
                        && self.op_at_cell[(c.row * self.level.width + c.col) as usize].is_none()
                })
                .min_by_key(|c| {
                    crate::route::distance(crate::route::centre(root), crate::route::centre(*c))
                });
            if cell.is_none() && self.world.alive[carry.host as usize] {
                keep.push(carry);
                continue;
            }
            if let Some(cell)=cell {
                if let Err(why)=self.squad_deploy_source_check(carry.card,cell) {
                    self.refuse(crate::backend::Mech::Component,why);keep.push(carry);continue;
                }
            }
            self.remove_buff(carry.modifier, "carried_character_released");
            if let Some(enemy) = self.world.enemy[carry.host as usize].as_mut() {
                enemy.block_cost -= carry.volume;
            }
            if let Some(locks) = self.enemy_casting_cards.locks.get_mut(&carry.card) {
                locks.retain(|l| l.key != "carried_character");
            }
            self.finish_card_respawn(carry.card);
            self.cards[carry.card].on_field = None;
            // The original release clears enemy_mjcdog_respawn. The same
            // real card can be carried again after the carrier's cooldown.
            self.attack_payloads.captured.remove(&carry.card);
            if self.world.alive[carry.host as usize] {
                let cooldown = self.buffs.register(crate::buff::BuffSpec::simple(
                    "enemy_mjcdog_enemy[cooldown]",
                    crate::buff::SourceKind::EnemyTalent,
                    Some(carry.cooldown),
                    vec![],
                ));
                self.add_buff(cooldown, carry.host, Some(carry.host));
            }
            // With no buildable tile after departure, return the released
            // card to hand instead of retaining a dead carrier's lock.
            if let Some(cell) = cell {
                if let Err(why)=self.try_deploy_squad_unit(carry.card, cell, carry.direction, 0) {
                    self.refuse(crate::backend::Mech::Component,why);
                }
            }
        }
        self.attack_payloads.carried = keep;
    }
    /// [STUB ON_OWNER_BEFORE_DEAD] Run attack-attached death payloads while
    /// their owner Buffs still exist. finish_unit_code owns the reentry guard.
    pub(crate) fn attack_payload_before_dead(&mut self, owner: u32, killer: Option<u32>) {
        let guard = self.buffs.owner_event_iter(owner);
        let buffs = guard.iter().collect::<Vec<_>>();
        for buff in buffs {
            let inst = self.buffs.insts[buff as usize];
            if inst.finished || !inst.enabled {
                continue;
            }
            let Some(graph) = self.buffs.spec_of(buff).graph.clone() else {
                continue;
            };
            if graph.before_dead.is_empty() {
                continue;
            }
            let mut cx = self.buff_ctx(buff);
            cx.source = killer;
            cx.target = Some(owner);
            self.run_list(&cx, &graph.before_dead);
        }
    }
    pub(crate) fn run_attack_payload_node(&mut self, cx: &Ctx, node: &Node) -> bool {
        match node {
            Node::CarryCharacter {
                time,
                cooldown,
                speed,
                kill_only,
            } => {
                let Some(buff) = cx.buff else {
                    return false;
                };
                let inst = self.buffs.insts[buff as usize];
                let Some(host) = inst.source.filter(|h| {
                    self.world.enemy[*h as usize].is_some() && self.world.alive[*h as usize]
                }) else {
                    return false;
                };
                if *kill_only && cx.source != Some(host) {
                    return false;
                }
                let Some(op) = self.world.op[inst.owner as usize].as_ref() else {
                    return false;
                };
                let (card, direction) = (op.template as usize, op.range_dir);
                if !self.world.unit_meta[inst.owner as usize].actual_character
                    || self.attack_payloads.captured.contains(&card)
                    || self.attack_payloads.carried.iter().any(|c| c.host == host)
                    || self
                        .buffs
                        .contains_enabled(host, "enemy_mjcdog_enemy[cooldown]", None)
                {
                    return false;
                }
                let read = |v: &BbRef, key: &str| {
                    (match v {
                        BbRef::Lit(v) => *v,
                        BbRef::Rt(_) => self.bb_get(buff, *v),
                    })
                    .or_else(|| {
                        self.world.enemy[host as usize]
                            .and_then(|e| {
                                self.level.enemies[e.template as usize]
                                    .skills_raw
                                    .iter()
                                    .find(|row| row["prefabKey"] == "GetChar")
                            })
                            .and_then(|row| row["blackboard"].as_array())
                            .and_then(|board| board.iter().find(|entry| entry["key"] == key))
                            .and_then(|entry| entry["value"].as_f64())
                            .map(|n| n as f32)
                    })
                };
                let (Some(time), Some(cooldown), Some(speed)) = (
                    read(time, "first_trigger_interval"),
                    read(cooldown, "cooldown"),
                    read(speed, "move_speed"),
                ) else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "carry runtime board missing".into(),
                    );
                    return false;
                };
                if !time.is_finite()
                    || time <= 0.
                    || !cooldown.is_finite()
                    || cooldown < 0.
                    || !speed.is_finite()
                {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "carry runtime values invalid".into(),
                    );
                    return false;
                }
                let volume = self.world.attrs[inst.owner as usize]
                    .get(crate::attributes::Attr::BlockCnt)
                    .floor_int();
                let modifier = self.buffs.register(crate::buff::BuffSpec::simple(
                    "carried_character",
                    crate::buff::SourceKind::EnemyTalent,
                    None,
                    vec![(
                        crate::attributes::Attr::MoveSpeed,
                        crate::attributes::FormulaItem::Addition,
                        crate::fp::Fp::from_f32(speed),
                    )],
                ));
                let Some(modifier) = self.add_buff(modifier, host, Some(host)) else {
                    return false;
                };
                self.world.enemy[host as usize].as_mut().unwrap().block_cost += volume;
                self.attack_payloads.captured.insert(card);
                self.attack_payloads
                    .carried
                    .push(crate::enemy_attack_payload_hosts::Carried {
                        host,
                        card,
                        until: self.play_time + crate::fp::Fp::from_f32(time),
                        direction,
                        modifier,
                        volume,
                        cooldown: crate::fp::Fp::from_f32(cooldown),
                    });
                // On an ordinary GetChar cast the target is alive. A lethal
                // attack has already entered finish_unit_code's reentry guard.
                if !self.finishing_units.contains(&inst.owner) {
                    self.suicide(inst.owner, false, true);
                }
                let lock = crate::enemy_casting_card::CardLock {
                    key: "carried_character".into(),
                    source: Some(host),
                    end: crate::fp::Fp::from_raw(i64::MAX),
                    frame: u32::MAX,
                };
                self.enemy_casting_cards
                    .clocks
                    .entry(card)
                    .or_insert_with(|| crate::enemy_casting_card::CardClock {
                        ordinary: self.cards[card].ready_frame,
                        written: self.cards[card].ready_frame,
                    });
                self.enemy_casting_cards
                    .locks
                    .entry(card)
                    .or_default()
                    .push(lock);
                true
            }
            Node::Equal {
                left,
                right,
                null_equal,
            } => {
                let a = self.node_role(cx, *left);
                let b = self.node_role(cx, *right);
                a == b && (a.is_some() || *null_equal)
            }
            Node::RouteToEnd { target } => {
                let Some(target) = self.node_role(cx, *target) else {
                    return false;
                };
                let Some(mut mover) = self.world.mover[target as usize] else {
                    return false;
                };
                let Some(old) = self
                    .level
                    .routes
                    .get(mover.plan as usize)
                    .and_then(Option::as_ref)
                else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "route endpoint missing".into(),
                    );
                    return false;
                };
                let route = crate::data::Route {
                    motion_mode: old.motion_mode,
                    start: crate::world::World::cell_of(self.world.pos[target as usize]),
                    end: old.end,
                    checkpoints: vec![],
                    allow_diagonal: true,
                    visit_every_tile_center: false,
                    visit_every_node_center: false,
                    visit_every_check_point: true,
                    spawn_offset: (crate::fp::Fp::ZERO, crate::fp::Fp::ZERO),
                    spawn_random_range: (crate::fp::Fp::ZERO, crate::fp::Fp::ZERO),
                };
                let opts = crate::route::CompileOpts {
                    teleport: true,
                    hole_route: true,
                    native_route: true,
                    native_flying: true,
                    native_no_grid: true,
                    native_checkpoint: true,
                    native_appear_turns: true,
                    native_final_distance: true,
                    native_tile_cost: true,
                    native_tile_obstacle: true,
                };
                let plan = match crate::route::compile_with(&self.level, &route, opts) {
                    Ok(p) => p,
                    Err(e) => {
                        self.refuse(
                            crate::backend::Mech::Component,
                            format!("route to end: {e}"),
                        );
                        return false;
                    }
                };
                let Ok(index) = u16::try_from(self.plans.len()) else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "route cursor capacity exceeded".into(),
                    );
                    return false;
                };
                self.level.routes.push(Some(route));
                self.plans.push(Some(plan));
                self.plan_refusals_done.push(false);
                mover.plan = index;
                mover.step = 0;
                mover.wait_until = None;
                self.world.mover[target as usize] = Some(mover);
                self.world.native_cursor[target as usize] = Some(crate::route::CursorState::new(
                    self.level.width,
                    self.level.height,
                    crate::steering::V2 {
                        x: self.world.pos[target as usize].0.as_f32(),
                        y: self.world.pos[target as usize].1.as_f32(),
                    },
                ));
                true
            }
            Node::AuraProjectile {
                position,
                plan,
                buffs,
            } => {
                let Some(at) = self.node_role(cx, *position) else {
                    return false;
                };
                let Some(source) = cx
                    .buff
                    .and_then(|b| self.buffs.insts[b as usize].source)
                    .or(cx.source)
                else {
                    return false;
                };
                let mut specs = Vec::new();
                for buff in buffs {
                    let spec = crate::systems::components::spec_of(
                        &buff.0,
                        crate::buff::SourceKind::EnemyTalent,
                        &mut self.programs,
                    );
                    let spec = self.buffs.register(spec);
                    if !buff.0.peek.is_empty() {
                        self.spec_peek.insert(spec, buff.0.peek.clone());
                    }
                    specs.push(spec);
                }
                let state = crate::systems::enemy_projectile_talents::State {
                    plan: plan.clone(),
                    cached_atk: self.world.stats[source as usize].atk,
                    buffs: specs,
                    buff: cx.buff,
                    left: plan.lifetime,
                    reached: false,
                    hit: vec![],
                    held: Default::default(),
                };
                let spec = std::sync::Arc::new(crate::nodes::ProjSpec {
                    key: plan.key.clone(),
                    speed: crate::fp::Fp::ONE,
                    area: None,
                    actions: vec![],
                    reached_actions: vec![],
                    hits: None,
                });
                self.spawn_projectile(
                    spec,
                    Some(source),
                    at,
                    self.world.pos[at as usize],
                    crate::systems::projectile::Payload::EnemyTalent(state),
                );
                true
            }
            Node::Empty => false,
            Node::AmmoCount { target, output } => {
                let Some(target) = self.node_role(cx, *target) else {
                    return false;
                };
                let Some(count) = self.ammo_remaining(target) else {
                    return false;
                };
                let Some(buff) = cx.buff else {
                    return false;
                };
                self.bb_set(buff, *output, count as f32);
                true
            }
            Node::ConsumeAmmo {
                target,
                count,
                fallback,
                events,
            } => {
                let Some(target) = self.node_role(cx, *target) else {
                    return false;
                };
                let count = match count {
                    BbRef::Lit(v) => *v,
                    BbRef::Rt(_) => cx.buff.and_then(|buff| self.bb_get(buff, *count)),
                }
                .map(|n| n.max(0.) as u32)
                .unwrap_or(*fallback);
                self.consume_external_ammo(target, count, *events)
            }
        }
    }
}
