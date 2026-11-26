//! [STUB GlobalAuraAbility/SpawnTokenOnTileByIDAbility] Real authored token
//! cards/entities, ordinary attack/heal/SP hosts, and reversible tile overlays.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    data::{Cell, DamageType, Tile},
    event::Sink,
    fp::Fp,
    prefab_other_lz_tokens::{Kind, Plan},
    snapshot::Direction,
    world::{Blocker, Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    units: BTreeMap<Uid, Unit>,
    initialized: BTreeSet<usize>,
    shields: BTreeMap<Uid, Vec<Fp>>,
    targets: BTreeMap<Uid, Vec<Uid>>,
    pending_gain: Vec<(Uid, Fp)>,
}
#[derive(Default)]
struct State {
    next: Fp,
    held: BTreeMap<(Uid, &'static str), Held>,
    targets: Vec<Uid>,
    sleep: BTreeMap<Uid, u32>,
    self_buffs: Vec<u32>,
}
struct Held {
    buff: u32,
    mods: Vec<(Attr, F, Fp)>,
    abn: u32,
}
struct Unit {
    owner: Uid,
    kind: Kind,
    next: Fp,
    activated: bool,
    platform: bool,
    level: u32,
    sp: Fp,
    end: Option<Fp>,
    old_tile: Option<Tile>,
}
fn ordinary_summon() -> crate::crowd_summons::Plan {
    crate::crowd_summons::Plan {
        kind: crate::crowd_summons::Kind::EphemeralMelee,
        ..Default::default()
    }
}
impl<S: Sink> Battle<S> {
    fn lz_token_plan(&self, o: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        op.skill.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .other_lz_tokens
            .clone()
    }
    fn lz_token_active(&self, o: Uid) -> bool {
        self.world.alive[o as usize]
            && self
                .skill_state(o)
                .and_then(|s| s.active)
                .is_some_and(|b| !self.buffs.insts[b as usize].finished)
    }
    fn lz_token_buff(
        &mut self,
        o: Uid,
        t: Uid,
        key: &str,
        mods: Vec<(Attr, F, Fp)>,
        abn: u32,
        life: Option<Fp>,
    ) -> Option<u32> {
        let mut s = BuffSpec::simple(key, SourceKind::Skill, life, mods);
        s.abnormal = abn;
        // [STUB TokenSkill] Device immunity/untargetability, drone invisibility and owner attack-stop.
        s.native_abnormal_flags = match abn {
            0 => Ok(0), buff::ABN_DISARMED => Ok(1i64 << 11),
            buff::ABN_INVISIBLE => Ok(1i64 << 9),
            f if f == buff::ABN_TARGET_FREE | buff::ABN_INVINCIBLE | buff::ABN_HEAL_FREE =>
                Ok((1i64 << 2) | (1i64 << 5) | (1i64 << 7)),
            _ => Err(format!("token skill {key}: unauthored native abnormal input {abn:#x}")),
        };
        s.independent_source = true;
        let s = self.buffs.register(s);
        self.add_buff(s, t, Some(o))
    }
    fn lz_token_units(&self, o: Uid) -> Vec<Uid> {
        self.live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.unit_meta[t as usize].token_host == Some(o)
            })
            .collect()
    }
    fn lz_token_scope(&self, o: Uid, t: Uid) -> bool {
        self.multi_target_in_range(o, t)
    }
    fn lz_token_enemies(&self, o: Uid) -> Vec<Uid> {
        self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(o, t, 2)
                    && self.lz_token_scope(o, t)
                    && self.world.abnormal[t as usize] & buff::ABN_TARGET_FREE_SET == 0
            })
            .collect()
    }
    fn lz_token_front(&self, t: Uid) -> Option<Cell> {
        let op = self.world.op[t as usize].as_ref()?;
        let (r, c) = super::deploy::rotate(0, 1, op.range_dir);
        Some(Cell {
            row: op.tile.row + r,
            col: op.tile.col + c,
        })
    }
    fn lz_token_front_ally(&self, t: Uid) -> Option<Uid> {
        if let Some(a)=self.equipment_wave48_c_network_recipient(t){return Some(a);}
        let c = self.lz_token_front(t)?;
        self.live_ops.iter().copied().find(|&a| {
            a != t
                && self.world.alive[a as usize]
                && self.world.unit_meta[a as usize].actual_character
                && self.world.unit_meta[a as usize].token_host.is_none()
                && self.target_side_matches(t, a, 1)
                && {
                    let x = World::cell_of(self.world.pos[a as usize]);
                    x.row == c.row && x.col == c.col
                }
        })
    }
    pub(crate) fn other_lz_tokens_deploy(&mut self, o: Uid) {
        let Some(p) = self.lz_token_plan(o) else {
            return;
        };
        let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
        if self.other_lz_tokens_runtime.initialized.insert(o as usize) {
            // A fresh deployment instantiates a fresh operator-owned inventory.
            let inherited: Vec<_> = self
                .other_lz_tokens_runtime
                .units
                .iter()
                .filter(|(_, u)| {
                    u.platform
                        && u.level == 3
                        && self.world.op[u.owner as usize]
                            .as_ref()
                            .is_some_and(|op| op.template as usize == ti)
                })
                .map(|(&t, _)| t)
                .collect();
            for t in inherited {
                self.other_lz_tokens_runtime
                    .units
                    .get_mut(&t)
                    .unwrap()
                    .owner = o;
                self.world.unit_meta[t as usize].token_host = Some(o);
            }
            self.summon_reset_stock(o, p.stock, p.cap);
        }
        self.other_lz_tokens_runtime
            .states
            .entry(o)
            .or_insert_with(|| State {
                next: self.play_time + Fp::ONE,
                ..Default::default()
            });
    }
    fn lz_token_scan(&mut self) {
        let owners: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&o| self.lz_token_plan(o).is_some())
            .collect();
        for o in owners {
            self.other_lz_tokens_deploy(o);
            let p = self.lz_token_plan(o).unwrap();
            for t in self.lz_token_units(o) {
                if self.other_lz_tokens_runtime.units.contains_key(&t) {
                    continue;
                }
                self.other_lz_tokens_runtime.units.insert(
                    t,
                    Unit {
                        owner: o,
                        kind: p.kind,
                        next: self.play_time
                            + if p.kind == Kind::DeviceCharge {
                                p.token_sp
                            } else {
                                Fp::ONE
                            },
                        activated: false,
                        platform: false,
                        level: 0,
                        sp: Fp::ZERO,
                        end: p.token_life.map(|d| self.play_time + d),
                        old_tile: None,
                    },
                );
                if !p.token_range.is_empty() {
                    self.set_range_grid(t, &p.token_range);
                }
                if matches!(
                    p.kind,
                    Kind::DeviceGuard
                        | Kind::DeviceCharge
                        | Kind::DevicePlatform
                        | Kind::Styler
                        | Kind::Sea
                ) {
                    self.lz_token_buff(
                        o,
                        t,
                        "o09_device_untargetable",
                        vec![],
                        buff::ABN_TARGET_FREE | buff::ABN_INVINCIBLE | buff::ABN_HEAL_FREE,
                        None,
                    );
                }
                if let Some(d) = p.token_values.get("trait@hidden_duration") {
                    self.lz_token_buff(
                        o,
                        t,
                        "o09_drone_hidden",
                        vec![],
                        buff::ABN_INVISIBLE,
                        Some(*d),
                    );
                }
                if p.kind == Kind::DeviceCharge {
                    self.world.hp[t as usize] = p.t("trait@init_hp");
                }
                if p.kind == Kind::DevicePlatform {
                    self.lz_platform_build(o, t, &p);
                }
            }
        }
    }
    fn lz_platform_build(&mut self, o: Uid, t: Uid, p: &Plan) {
        if self
            .other_lz_tokens_runtime
            .units
            .values()
            .any(|u| u.owner == o && u.platform)
        {
            return;
        }
        let Some(cell) = self.lz_token_front(t) else {
            return;
        };
        if !self
            .level
            .tile(cell)
            .is_some_and(|v| v.walkable() && v.height_type == 0 && v.buildable & 1 != 0)
        {
            return;
        }
        let direction = self.world.op[t as usize].as_ref().unwrap().range_dir;
        let Some(platform) = self.spawn_crowd_token(o, cell, direction, &ordinary_summon(), None)
        else {
            return;
        };
        let idx = (cell.row * self.level.width + cell.col) as usize;
        let old = self.level.tiles[idx].clone();
        self.other_lz_tokens_runtime.units.insert(
            platform,
            Unit {
                owner: o,
                kind: Kind::DevicePlatform,
                next: self.play_time + Fp::ONE,
                activated: false,
                platform: true,
                level: 0,
                sp: Fp::ZERO,
                end: None,
                old_tile: Some(old),
            },
        );
        // Before its first upgrade the unfinished platform occupies the tile.
        let _ = idx;
        self.lz_token_buff(
            o,
            platform,
            "o09_platform_initial",
            vec![],
            buff::ABN_DISARMED,
            None,
        );
        let _ = p;
    }
    pub(crate) fn other_lz_tokens_deploy_counted(&self, t: Uid) -> bool {
        !self
            .other_lz_tokens_runtime
            .units
            .get(&t)
            .is_some_and(|u| u.platform)
    }
    pub(crate) fn cast_other_lz_tokens(&mut self, o: Uid, spec: u32) -> bool {
        let Some(p) = self.lz_token_plan(o) else {
            return false;
        };
        if p.kind == Kind::Sea {
            return false;
        }
        self.lz_token_scan();
        let active = self.add_buff(spec, o, Some(o));
        if let Some(mut s) = self.skill_state(o) {
            s.active = active;
            self.set_skill_state(o, s);
        }
        self.skill_active_since.insert(o, self.frame);
        self.rebuild_range(o);
        let mut state = self
            .other_lz_tokens_runtime
            .states
            .remove(&o)
            .unwrap_or_default();
        state.next = self.play_time
            + if p.kind == Kind::DeviceCharge {
                p.v("attack@nasti_s2[update_shield].interval")
            } else if p.kind == Kind::SleepMinions {
                p.v("interval")
            } else {
                Fp::ONE
            };
        let mut mods = p.mods.clone();
        if matches!(p.kind, Kind::ClockSpeed | Kind::LaserDrone) {
            mods.push((Attr::AttackSpeed, F::Addition, p.v("attack_speed")));
        }
        let abn = if matches!(
            p.kind,
            Kind::DeviceCharge | Kind::Styler | Kind::SleepMinions
        ) {
            buff::ABN_DISARMED
        } else {
            0
        };
        if let Some(b) = self.lz_token_buff(o, o, "o09_token_owner", mods, abn, None) {
            state.self_buffs.push(b);
        }
        if matches!(p.kind, Kind::DeviceGuard | Kind::DevicePlatform) {
            self.summon_gain(o, 1);
        }
        if p.kind == Kind::DeviceCharge {
            for u in self
                .other_lz_tokens_runtime
                .units
                .values_mut()
                .filter(|u| u.owner == o)
            {
                u.activated = true;
                u.next = self.play_time + Fp::from_data(0.5);
            }
        }
        if p.kind == Kind::SleepMinions {
            let mut targets = self.lz_token_enemies(o);
            targets.truncate(p.v("max_target").floor_int() as usize);
            for &t in &targets {
                if let Some(b) = self.literal_cc_status(o, t, "sleep", p.v("hit_duration")) {
                    state.sleep.insert(t, b);
                }
            }
            self.other_lz_tokens_runtime
                .targets
                .insert(o, targets.clone());
            state.targets = targets;
        }
        self.other_lz_tokens_runtime.states.insert(o, state);
        if matches!(p.kind, Kind::Sword | Kind::Lion) {
            self.lz_token_spawn_guard(o, &p);
        }
        self.tick_other_lz_tokens();
        true
    }
    fn lz_token_spawn_guard(&mut self, o: Uid, p: &Plan) {
        let op = self.world.op[o as usize].as_ref().unwrap();
        let cell = op.tile;
        let dir = op.range_dir;
        let radius = if p.kind == Kind::Sword { 1 } else { 1 };
        let mut cells = vec![];
        for r in -radius..=radius {
            for c in -radius..=radius {
                if r == 0 && c == 0 || p.kind == Kind::Sword && r != 0 && c != 0 {
                    continue;
                }
                let v = Cell {
                    row: cell.row + r,
                    col: cell.col + c,
                };
                if self
                    .level
                    .tile(v)
                    .is_some_and(|v| v.walkable() && v.height_type == 0 && v.buildable & 1 != 0)
                    && self.op_at_cell[(v.row * self.level.width + v.col) as usize].is_none()
                {
                    cells.push(v);
                }
            }
        }
        // Prose gives no tie break among free tiles; stable grid order is used.
        if let Some(&cell) = cells.first() {
            let end = self.ops[self.world.op[o as usize].as_ref().unwrap().template as usize]
                .skill
                .as_ref()
                .unwrap()
                .duration
                + self.play_time;
            if let Some(t) = self.spawn_crowd_token(o, cell, dir, &ordinary_summon(), Some(end)) {
                if p.kind == Kind::Sword {
                    let pos = self.world.pos[t as usize];
                    for e in self.live_hostiles() {
                        if self.world.alive[e as usize]
                            && self.target_side_matches(o, e, 2)
                            && crate::route::distance(pos, self.world.pos[e as usize])
                                <= Fp::from_data(1.5)
                        {
                            self.deal_damage(
                                o,
                                e,
                                self.world.stats[o as usize].atk.mul(p.v("value")),
                                DamageType::True,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                            self.literal_cc_status(o, e, "stun", p.v("value2"));
                        }
                    }
                }
            }
        }
    }
    fn lz_token_held(
        &mut self,
        o: Uid,
        s: &mut State,
        wanted: Vec<(Uid, &'static str, Vec<(Attr, F, Fp)>, u32)>,
    ) {
        let gone: Vec<_> = s
            .held
            .keys()
            .copied()
            .filter(|&(t, k)| !wanted.iter().any(|(u, n, _, _)| *u == t && *n == k))
            .collect();
        for key in gone {
            self.remove_buff(s.held.remove(&key).unwrap().buff, "o09_token_scope_left");
        }
        for (t, k, mods, abn) in wanted {
            if s.held.get(&(t, k)).is_some_and(|h| {
                h.mods == mods && h.abn == abn && !self.buffs.insts[h.buff as usize].finished
            }) {
                continue;
            }
            if let Some(old) = s.held.remove(&(t, k)) {
                self.remove_buff(old.buff, "o09_token_aura_changed");
            }
            if let Some(b) = self.lz_token_buff(o, t, k, mods.clone(), abn, None) {
                s.held.insert((t, k), Held { buff: b, mods, abn });
            }
        }
    }
    pub(crate) fn tick_other_lz_tokens(&mut self) {
        self.lz_token_scan();
        let gains = std::mem::take(&mut self.other_lz_tokens_runtime.pending_gain);
        for (o, time) in gains {
            if self.world.alive[o as usize] {
                if self.play_time >= time {
                    self.summon_gain(o, 1);
                } else {
                    self.other_lz_tokens_runtime.pending_gain.push((o, time));
                }
            }
        }
        let owners: Vec<_> = self
            .other_lz_tokens_runtime
            .states
            .keys()
            .copied()
            .collect();
        for o in owners {
            let Some(p) = self.lz_token_plan(o) else {
                continue;
            };
            let Some(mut s) = self.other_lz_tokens_runtime.states.remove(&o) else {
                continue;
            };
            let active = self.lz_token_active(o);
            let mut wanted = vec![];
            for t in self.lz_token_units(o) {
                if active && matches!(p.kind, Kind::ClockSpeed | Kind::LaserDrone) {
                    wanted.push((
                        t,
                        "o09_token_speed",
                        vec![(Attr::AttackSpeed, F::Addition, p.v("attack_speed"))],
                        0,
                    ));
                }
                if active && p.kind == Kind::BombDrone {
                    wanted.push((
                        t,
                        "o09_token_atk",
                        vec![(Attr::Atk, F::Multiplier, p.v("atk"))],
                        0,
                    ));
                }
                if p.kind == Kind::DeviceGuard {
                    if let Some(a) = self.lz_token_front_ally(t) {
                        let def = if active {
                            p.v("talent@def")
                        } else {
                            p.t("trait@def")
                        };
                        let mut mods = vec![(Attr::Def, F::Multiplier, def)];
                        if active {
                            mods.push((Attr::BlockCnt, F::Addition, Fp::ONE));
                        }
                        wanted.push((a, "o09_device_def", mods, 0));
                    }
                }
            }
            if active && p.kind == Kind::SleepMinions {
                while s.next <= self.play_time {
                    s.next += p.v("interval");
                    for &t in &s.targets {
                        if self.world.alive[t as usize] {
                            self.deal_damage(
                                o,
                                t,
                                self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                                DamageType::Magical,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                        }
                    }
                }
            }
            if active && p.kind == Kind::DeviceCharge {
                while s.next <= self.play_time {
                    s.next += p.v("attack@nasti_s2[update_shield].interval");
                    let hp = self.world.stats[o as usize].max_hp;
                    self.stack_healing_shield(
                        o,
                        hp.mul(p.v("attack@nasti_s2[update_shield].shield_each_hp_rate")),
                        hp.mul(p.v("talent@shield_max_hp_rate")),
                        Fp::from_int(1000000),
                    );
                }
            }
            let units: Vec<_> = self
                .other_lz_tokens_runtime
                .units
                .iter()
                .filter(|(_, u)| u.owner == o)
                .map(|(&t, _)| t)
                .collect();
            for t in units {
                self.lz_token_unit_tick(o, t, &p, active, &mut wanted);
            }
            if !self.world.alive[o as usize]
                && !self
                    .other_lz_tokens_runtime
                    .units
                    .values()
                    .any(|u| u.owner == o && u.platform && u.level == 3)
            {
                for (_, h) in s.held {
                    self.remove_buff(h.buff, "o09_owner_left");
                }
                for (_, b) in s.sleep {
                    self.remove_buff(b, "o09_owner_left");
                }
                for b in s.self_buffs {
                    self.remove_buff(b, "o09_owner_left");
                }
                self.other_lz_tokens_runtime.targets.remove(&o);
                continue;
            }
            self.lz_token_held(o, &mut s, wanted);
            self.other_lz_tokens_runtime.states.insert(o, s);
        }
        self.other_lz_tokens_runtime.shields.retain(|&t, charges| {
            charges.retain(|d| *d > self.play_time);
            self.world.alive[t as usize] && !charges.is_empty()
        });
    }
    fn lz_token_unit_tick(
        &mut self,
        o: Uid,
        t: Uid,
        p: &Plan,
        active: bool,
        wanted: &mut Vec<(Uid, &'static str, Vec<(Attr, F, Fp)>, u32)>,
    ) {
        let Some(mut unit) = self.other_lz_tokens_runtime.units.remove(&t) else {
            return;
        };
        if !self.world.alive[t as usize] {
            self.lz_token_restore_platform(t, &mut unit);
            return;
        }
        if unit.end.is_some_and(|e| self.play_time >= e) {
            if p.kind == Kind::Sea && self.world.alive[o as usize] {
                self.other_lz_tokens_runtime
                    .pending_gain
                    .push((o, self.play_time + p.t("respawn_time")));
            }
            self.recycle_crowd_token(t);
            return;
        }
        if p.kind == Kind::Styler {
            if let Some(a) = self.lz_token_front_ally(t) {
                let c = World::cell_of(self.world.pos[a as usize]);
                if self.level.tile(c).is_some_and(|v| v.height_type == 0) {
                    let Some(layers)=self.passive_token_profile(o).map(|p|p.shield_layers)else{self.refuse(crate::backend::Mech::OperatorTalent,"styler shield layer count missing".into());return;};self.literal_styler_apply(o,a,p.t("trait@def"),p.t("trait@duration"),layers);
                    self.recycle_crowd_token(t);
                    return;
                }
            }
        }
        while unit.next <= self.play_time {
            let interval = if p.kind == Kind::DeviceCharge {
                if unit.activated {
                    Fp::from_data(0.5)
                } else {
                    p.token_sp
                }
            } else {
                Fp::ONE
            };
            unit.next += interval.max(self.dt);
            match p.kind {
                Kind::DeviceGuard if active => self.active_attack_hp_loss(
                    t,
                    self.world.stats[t as usize].max_hp.mul(Fp::from_data(0.02)),
                ),
                Kind::DeviceCharge => {
                    if unit.activated {
                        self.active_attack_hp_loss(t, Fp::ONE);
                        if let Some(a) = self.lz_token_front_ally(t) {
                            self.modify_entity_sp(a, Fp::ONE, false, "device_charge");
                            let hp = self.world.stats[o as usize].max_hp;
                            self.stack_healing_shield(
                                a,
                                hp.mul(p.v("talent@shield_each_hp_rate")),
                                hp.mul(p.v("talent@shield_max_hp_rate")),
                                Fp::from_int(1000000),
                            );
                        }
                    } else {
                        self.heal(t, t, Fp::ONE);
                    }
                }
                Kind::DevicePlatform if !unit.platform => {
                    self.active_attack_hp_loss(
                        t,
                        self.world.stats[t as usize].max_hp.mul(Fp::from_data(0.02)),
                    );
                    if let Some(c) = self.lz_token_front(t) {
                        let platforms: Vec<_> = self
                            .other_lz_tokens_runtime
                            .units
                            .iter()
                            .filter(|(&q, u)| {
                                u.owner == o
                                    && u.platform
                                    && self.world.alive[q as usize]
                                    && self.world.op[q as usize]
                                        .as_ref()
                                        .is_some_and(|v| v.tile.row == c.row && v.tile.col == c.col)
                            })
                            .map(|(&q, _)| q)
                            .collect();
                        for q in platforms {
                            let mult = if active { Fp::from_int(2) } else { Fp::ONE };
                            self.heal(
                                t,
                                q,
                                self.world.stats[q as usize]
                                    .max_hp
                                    .mul(p.t("trait@nasti_nstbld_m1[heal_m456].hp_ratio"))
                                    .mul(mult),
                            );
                            let u = self.other_lz_tokens_runtime.units.get_mut(&q).unwrap();
                            u.sp += mult;
                        }
                    }
                }
                _ => {}
            }
            if !self.world.alive[t as usize] {
                break;
            }
        }
        if unit.platform {
            while unit.level < 3 && unit.sp >= p.token_sp {
                unit.sp -= p.token_sp;
                unit.level += 1;
                let c = self.world.op[t as usize].as_ref().unwrap().tile;
                let i = (c.row * self.level.width + c.col) as usize;
                self.level.tiles[i].height_type = 1;
                self.level.tiles[i].buildable = 2;
                self.op_at_cell[i] = self.op_at_cell[i].filter(|&u| u != t);
                self.world.blocker[t as usize] = Some(Blocker {
                    capacity: 1,
                    used: 0,
                });
            }
            if unit.level > 0 {
                let mut own = vec![(Attr::BlockCnt, F::Addition, Fp::ONE)];
                if unit.level >= 2 {
                    let stage = unit.level + 3;
                    for (k, a) in [
                        ("max_hp", Attr::MaxHp),
                        ("def", Attr::Def),
                        ("magic_resistance", Attr::MagicResistance),
                    ] {
                        own.push((
                            a,
                            F::Addition,
                            p.t(&format!("attack@nasti_nstbld_m{stage}[attribute_up].{k}")),
                        ));
                    }
                }
                wanted.push((t, "o09_platform_attributes", own, 0));
                let stage = unit.level + 3;
                let key = |attr: &str| format!("attack@nasti_nstbld[m{stage}_bonus].{attr}");
                let c = self.world.op[t as usize].as_ref().unwrap().tile;
                for a in self.live_ops.clone() {
                    if a == t
                        || !self.world.alive[a as usize]
                        || !self.world.unit_meta[a as usize].actual_character
                    {
                        continue;
                    }
                    let cell = World::cell_of(self.world.pos[a as usize]);
                    if cell.row == c.row && cell.col == c.col {
                        wanted.push((
                            a,
                            "o09_platform_bonus",
                            vec![
                                (Attr::Atk, F::Multiplier, p.t(&key("atk"))),
                                (Attr::MaxHp, F::Multiplier, p.t(&key("max_hp"))),
                            ],
                            0,
                        ));
                    }
                }
            }
        }
        if !self.world.alive[t as usize] {
            self.lz_token_restore_platform(t, &mut unit);
            return;
        }
        self.other_lz_tokens_runtime.units.insert(t, unit);
    }
    fn lz_token_restore_platform(&mut self, t: Uid, u: &mut Unit) {
        if let Some(tile) = u.old_tile.take() {
            let c = self.world.op[t as usize].as_ref().unwrap().tile;
            let i = (c.row * self.level.width + c.col) as usize;
            if let Some(a) = self.op_at_cell[i].filter(|&a| a != t) {
                self.finish_unit_code(a, None, "withdraw", crate::world::finish::WITHDRAW);
            }
            self.level.tiles[i] = tile;
        }
    }
    pub(crate) fn finish_other_lz_tokens(&mut self, o: Uid, why: &str) {
        let Some(p) = self.lz_token_plan(o) else {
            return;
        };
        if p.kind == Kind::Sea {
            return;
        }
        let Some(mut s) = self.other_lz_tokens_runtime.states.remove(&o) else {
            return;
        };
        if p.kind == Kind::SleepMinions && why == "time_up" {
            while s.next <= self.play_time {
                s.next += p.v("interval");
                for &t in &s.targets {
                    if self.world.alive[t as usize] {
                        self.deal_damage(
                            o,
                            t,
                            self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
        }
        if p.kind == Kind::DeviceCharge && why == "time_up" {
            while s.next <= self.play_time {
                s.next += p.v("attack@nasti_s2[update_shield].interval");
                let hp = self.world.stats[o as usize].max_hp;
                self.stack_healing_shield(
                    o,
                    hp.mul(p.v("attack@nasti_s2[update_shield].shield_each_hp_rate")),
                    hp.mul(p.v("talent@shield_max_hp_rate")),
                    Fp::from_int(1000000),
                );
            }
            let ts = self.lz_token_units(o);
            for t in ts {
                let mut ignored = vec![];
                self.lz_token_unit_tick(o, t, &p, true, &mut ignored);
            }
        }
        self.other_lz_tokens_runtime.targets.remove(&o);
        for (_, b) in s.sleep {
            self.remove_buff(b, "o09_sleep_end");
        }
        for b in s.self_buffs.drain(..) {
            self.remove_buff(b, "o09_token_skill_end");
        }
        for (_, h) in s.held {
            self.remove_buff(h.buff, "o09_token_skill_end");
        }
        if self.world.alive[o as usize] && !matches!(why, "owner_dead" | "retreat" | "fake_death") {
            if p.kind == Kind::Styler {
                self.summon_gain(o, p.v("robrta_s_2[recharge].cnt").floor_int() as u32);
            }
            if p.kind == Kind::DeviceCharge {
                self.summon_gain(o, 1);
            }
        }
        if matches!(
            p.kind,
            Kind::LaserDrone | Kind::BombDrone | Kind::Sword | Kind::Lion | Kind::DeviceCharge
        ) {
            for t in self.lz_token_units(o) {
                let recall = matches!(p.kind, Kind::LaserDrone | Kind::BombDrone);
                let remove = p.kind != Kind::DeviceCharge
                    || self
                        .other_lz_tokens_runtime
                        .units
                        .get(&t)
                        .is_some_and(|u| u.activated);
                if remove {
                    self.other_lz_tokens_runtime.units.remove(&t);
                    self.recycle_crowd_token(t);
                    if recall {
                        self.summon_gain(o, 1);
                    }
                }
            }
        }
        self.other_lz_tokens_runtime.states.insert(
            o,
            State {
                next: self.play_time + Fp::ONE,
                ..Default::default()
            },
        );
    }
    pub(crate) fn other_lz_tokens_unit_finish(&mut self, t: Uid) {
        if let Some(mut u) = self.other_lz_tokens_runtime.units.remove(&t) {
            if u.kind == Kind::Sea && self.world.alive[u.owner as usize] {
                if let Some(p) = self.lz_token_plan(u.owner) {
                    self.other_lz_tokens_runtime
                        .pending_gain
                        .push((u.owner, self.play_time + p.t("respawn_time")));
                }
            }
            self.lz_token_restore_platform(t, &mut u);
            return;
        }
        if self.lz_token_plan(t).is_none() {
            return;
        }
        let units: Vec<_> = self
            .other_lz_tokens_runtime
            .units
            .iter()
            .filter(|(_, u)| u.owner == t && !(u.platform && u.level == 3))
            .map(|(&q, _)| q)
            .collect();
        for q in units {
            if let Some(mut u) = self.other_lz_tokens_runtime.units.remove(&q) {
                self.lz_token_restore_platform(q, &mut u);
            }
            self.recycle_crowd_token(q);
        }
        if let Some(mut s) = self.other_lz_tokens_runtime.states.remove(&t) {
            for (_, h) in std::mem::take(&mut s.held) {
                self.remove_buff(h.buff, "o09_owner_left");
            }
            if self
                .other_lz_tokens_runtime
                .units
                .values()
                .any(|u| u.owner == t && u.platform && u.level == 3)
            {
                self.other_lz_tokens_runtime.states.insert(t, s);
            }
        }
        self.other_lz_tokens_runtime.targets.remove(&t);
    }
    pub(crate) fn other_lz_tokens_death(&mut self, victim: Uid) {
        let owners: Vec<_> = self
            .other_lz_tokens_runtime
            .targets
            .iter()
            .filter(|(o, ts)| self.lz_token_active(**o) && ts.contains(&victim))
            .map(|(&o, _)| o)
            .collect();
        for o in owners {
            let Some(p) = self
                .lz_token_plan(o)
                .filter(|p| p.kind == Kind::SleepMinions)
            else {
                continue;
            };
            self.other_lz_tokens_runtime
                .targets
                .get_mut(&o)
                .unwrap()
                .retain(|&t| t != victim);
            let n = 1 + p.v("additional_token_cnt").floor_int() as usize;
            let current = self.lz_token_units(o);
            let cap = p.cap as usize;
            let free = cap.saturating_sub(current.len());
            let dir = self.world.op[o as usize].as_ref().unwrap().range_dir;
            for c in self.summon_free_cells(o, n.min(free)) {
                self.spawn_crowd_token(o, c, dir, &ordinary_summon(), None);
            }
            if n > free {
                for _ in 0..n - free {
                    if let Some(&t) = current
                        .iter()
                        .min_by_key(|&&u| self.crowd_summon_upgrade_level(u))
                    {
                        let upgrade = crate::crowd_summons::NecrasUpgrade {
                            atk: p.t("owner@atk"),
                            def: p.t("owner@def"),
                            max_hp: p.t("owner@max_hp"),
                            res: Fp::ZERO,
                            block: p.t("owner@block_cnt"),
                            range: Fp::ZERO,
                            heal: Fp::ZERO,
                            max: 6,
                            repeat: 1,
                            max_tokens: p.cap,
                        };
                        self.summon_necras_upgrade(t, &upgrade);
                    }
                }
            }
        }
    }
    pub(crate) fn other_lz_tokens_sleep_hit(&self, src: Option<Uid>, dst: Uid) -> bool {
        src.is_some_and(|o| {
            self.lz_token_plan(o)
                .is_some_and(|p| p.kind == Kind::SleepMinions)
                && self.lz_token_active(o)
                && self
                    .other_lz_tokens_runtime
                    .targets
                    .get(&o)
                    .is_some_and(|s| s.contains(&dst))
        })
    }
    pub(crate) fn other_lz_tokens_absorb(&mut self, src: Option<Uid>, dst: Uid, amount: Fp) -> Fp {
        if amount <= Fp::ZERO || src == Some(dst) {
            return amount;
        }
        if let Some(v) = self.other_lz_tokens_runtime.shields.get_mut(&dst) {
            v.retain(|e| *e > self.play_time);
            if v.pop().is_some() {
                return Fp::ZERO;
            }
        }
        amount
    }
    pub(crate) fn tokens_extended_scope(&self, o: Uid, t: Uid) -> bool {
        self.lz_token_plan(o).is_some_and(|p| p.kind == Kind::Sea)
            && self
                .lz_token_units(o)
                .into_iter()
                .any(|q| self.multi_target_in_range(q, t))
    }
    pub(crate) fn other_lz_tokens_attack(&mut self, o: Uid) -> bool {
        if let Some(host) = self.world.unit_meta[o as usize].token_host {
            let Some(p) = self.lz_token_plan(host) else {
                return false;
            };
            self.op_cooldown_tick(o);
            if matches!(
                p.kind,
                Kind::DeviceGuard
                    | Kind::DeviceCharge
                    | Kind::DevicePlatform
                    | Kind::Styler
                    | Kind::Sea
                    | Kind::Sword
            ) {
                return true;
            }
            if !self.normal_attack_ready(o, false, false) {
                return true;
            }
            let mut ts = self.select_operator_targets(o, 1);
            let Some(first) = ts.first().copied() else {
                return true;
            };
            let active = self.lz_token_active(host);
            if p.kind == Kind::BombDrone || p.kind == Kind::LaserDrone && active {
                let radius = if p.kind == Kind::BombDrone && active {
                    Fp::from_data(1.5)
                } else {
                    Fp::ONE
                }; // Unstated splash radii use one tile; the expanded mode adds half a tile.
                let pos = self.world.pos[first as usize];
                ts = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.target_side_matches(o, t, 2)
                            && crate::route::distance(pos, self.world.pos[t as usize]) <= radius
                    })
                    .collect();
            }
            self.world.attack[o as usize].as_mut().unwrap().timer.next();
            for t in ts {
                self.active_attack_deliver(
                    o,
                    t,
                    1,
                    Fp::ONE,
                    if p.kind == Kind::Lion {
                        DamageType::True
                    } else if matches!(
                        p.kind,
                        Kind::ClockSpeed | Kind::LaserDrone | Kind::SleepMinions
                    ) {
                        DamageType::Magical
                    } else {
                        DamageType::Physical
                    },
                    true,
                );
            }
            return true;
        }
        let Some(p) = self.lz_token_plan(o).filter(|_| self.lz_token_active(o)) else {
            return false;
        };
        if matches!(
            p.kind,
            Kind::DeviceCharge | Kind::Styler | Kind::SleepMinions
        ) {
            return true;
        }
        if !matches!(p.kind, Kind::DeviceGuard | Kind::Sword | Kind::Lion) {
            return false;
        }
        if !self.normal_attack_ready(o, false, false) {
            return true;
        }
        let tokens = self.lz_token_units(o);
        let mut ts = self.lz_token_enemies(o);
        if p.kind == Kind::DeviceGuard {
            // "阻挡的所有敌人" includes side/back combat contacts; it is
            // independent of the forward normal-attack range.
            ts = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.world.blocked_by[t as usize] == Some(o)
                        && self.target_side_matches(o, t, 2)
                })
                .collect();
        }
        if p.kind == Kind::Lion {
            for &e in &self.live_hostiles() {
                if self.world.alive[e as usize]
                    && self.target_side_matches(o, e, 2)
                    && self.world.blocked_by[e as usize].is_some_and(|a| {
                        let c = World::cell_of(self.world.pos[o as usize]);
                        let b = World::cell_of(self.world.pos[a as usize]);
                        (c.row - b.row).abs() <= 1 && (c.col - b.col).abs() <= 1
                    })
                    && !ts.contains(&e)
                {
                    ts.push(e);
                }
            }
            ts.truncate(p.v("attack@max_target").floor_int() as usize);
        } else if p.kind == Kind::Sword {
            ts.truncate(1);
        }
        if ts.is_empty() {
            return true;
        }
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        for t in ts {
            let pure = p.kind == Kind::Lion
                || p.kind == Kind::Sword
                    && self.world.blocked_by[t as usize]
                        .is_some_and(|a| a == o || tokens.contains(&a));
            self.active_attack_deliver(
                o,
                t,
                1,
                Fp::ONE,
                if pure {
                    DamageType::True
                } else {
                    DamageType::Physical
                },
                true,
            );
        }
        true
    }
    pub fn other_lz_platform_sp(&self, t: Uid) -> Fp {
        self.other_lz_tokens_runtime
            .units
            .get(&t)
            .filter(|u| u.platform)
            .map_or(Fp::ZERO, |u| u.sp)
    }
    pub fn other_lz_platform_level(&self, t: Uid) -> u32 {
        self.other_lz_tokens_runtime
            .units
            .get(&t)
            .filter(|u| u.platform)
            .map_or(0, |u| u.level)
    }
}

impl<S:Sink> Battle<S>{
 pub(crate) fn literal_styler_apply(&mut self,owner:Uid,target:Uid,def:Fp,life:Fp,layers:u32){
  let mut spec=BuffSpec::simple("o09_styler_def",SourceKind::Talent,Some(life),vec![(Attr::Def,F::Multiplier,def)]);spec.priority=def.mul(Fp::from_int(10000)).floor_int();let spec=self.buffs.register(spec);self.add_buff(spec,target,Some(owner));self.other_lz_tokens_runtime.shields.entry(target).or_default().extend(vec![self.play_time+life;layers as usize]);
 }
}

#[cfg(all(test, feature = "repo-tests"))]
mod native_input_tests {
    #[test]
    fn authored_flags_and_unknown_input_follow_ordinary_buff_queries() {
        let (mut b, o) = crate::c21_tests::battle_with_enemy().unwrap();
        for (flags, mask) in [(0, 0),
            (crate::buff::ABN_DISARMED, 1i64<<11),
            (crate::buff::ABN_INVISIBLE, 1i64<<9),
            (crate::buff::ABN_TARGET_FREE | crate::buff::ABN_INVINCIBLE | crate::buff::ABN_HEAL_FREE, (1i64<<2)|(1i64<<5)|(1i64<<7))] {
            let id = b.lz_token_buff(o, o, "native_input", vec![], flags, None).unwrap();
            assert_eq!(b.buffs.spec_of(id).native_abnormal_flags, Ok(mask));
            for bit in 0..46 {
                if mask & (1i64 << bit) != 0 {
                    assert!(b.native_buff_any_flag(o, &[bit]).unwrap());
                }
            }
            b.remove_buff(id, "native_input_end");
        }
        let flags = u32::MAX;
        let id = b.lz_token_buff(o, o, "native_input", vec![], flags, None).unwrap();
        assert!(b.buffs.spec_of(id).native_abnormal_flags.is_err());
        assert!(b.native_buff_any_flag(o, &[0]).unwrap_err().contains("unauthored native abnormal input"));
    }
}
