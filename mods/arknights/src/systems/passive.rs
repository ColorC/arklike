//! [STUB AppearSkill/BasicSkill] Deployment, normal attack and damage callbacks.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    fp::Fp,
    passive::{Kind, Plan},
    world::Uid,
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone)]
struct State {
    plan: Arc<Plan>,
    start: Fp,
    end: Option<Fp>,
    held: Vec<(Uid, u32)>,
    next: Fp,
    marks: BTreeMap<Uid, Fp>,
    combo: (Option<Uid>, u32),
    range: crate::grid_range::GridRange,
    coins: u32,
    trait_next: Fp,
    shields: u32,
    substitute_until: Option<Fp>,
    stacks: u32,
    barrier: Fp,
    barrier_decay: Fp,
    stat_buff: Option<u32>,
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        data::GameData,
        event::{JsonlSink, Side},
        snapshot::Snapshot,
    };
    use serde_json::json;
    use std::sync::OnceLock;
    type B = Battle<JsonlSink<Vec<u8>>>;
    fn fixture(id: &str, index: usize) -> (B, Uid, Uid) {
        static D: OnceLock<GameData> = OnceLock::new();
        let data = D
            .get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap());
        let mut snap: Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        let phase = data.character_table[id]["phases"].as_array().unwrap().len() - 1;
        snap.squad=vec![serde_json::from_value(json!({"charId":id,"evolvePhase":phase,"level":1,"mainSkillLvl":10,"skillIndex":index,"potentialRank":0,"favorPoint":0})).unwrap()];
        let mut deploy = snap.deploy_script
            [usize::from(data.character_table[id]["position"] == "RANGED")]
        .clone();
        deploy.tick = 0;
        deploy.char_id = id.into();
        snap.deploy_script = vec![deploy];
        snap.skill_script.clear();
        let mut b = Battle::new(data, &snap, JsonlSink::new(vec![]), false).unwrap();
        b.cost = 9999;
        b.sched.done = true;
        b.tick();
        let owner = b.live_ops[0];
        let u = owner as usize;
        for id in b.buffs.by_owner[u].clone() {
            if b.buffs.spec_of(id).source_kind != SourceKind::Skill {
                b.remove_buff(id, "passive_test_isolate");
            }
        }
        b.world.comp[u] = None;
        let mut raw = b.world.attrs[u].raw;
        raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
        raw[Attr::Def.idx()] = Fp::ZERO;
        raw[Attr::MagicResistance.idx()] = Fp::ZERO;
        let e = b.world.spawn(
            Side::Enemy,
            0,
            b.world.pos[u],
            crate::attributes::AttrSet::new(raw),
        );
        b.buffs.ensure_owner(e);
        b.world.unit_meta[e as usize].native_kind = "Enemy";
        (b, owner, e)
    }
    #[test]
    fn evasion_uses_the_battle_rng_and_the_declared_damage_mask() {
        for (id, index, magic) in [
            ("char_137_brownb", 0, false),
            ("char_144_red", 0, true),
            ("char_250_phatom", 0, false),
        ] {
            let (mut b, owner, e) = fixture(id, index);
            let p = b.passive_plan(owner).unwrap();
            b.clear_healing_shield(owner);
            for dtype in [DamageType::Physical, DamageType::Magical, DamageType::True] {
                for _ in 0..20 {
                    b.world.hp[owner as usize] = Fp::from_int(10000);
                    let eligible =
                        dtype == DamageType::Physical || (magic && dtype == DamageType::Magical);
                    let mut expected = b.rng.clone();
                    let evade = eligible && expected.next_f64() < p.v("prob").to_f64();
                    b.deal_damage(e, owner, Fp::from_int(100), dtype, Fp::ZERO, Fp::ZERO);
                    assert_eq!(
                        b.world.hp[owner as usize] == Fp::from_int(10000),
                        evade,
                        "{id} {dtype:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn barriers_absorb_only_their_declared_damage_and_decay_without_refilling() {
        let (mut b, owner, e) = fixture("char_250_phatom", 0);
        let initial = b.healing_shield_amount(owner).unwrap();
        let hp = b.world.hp[owner as usize];
        b.deal_damage(
            e,
            owner,
            Fp::from_int(10),
            DamageType::Magical,
            Fp::ZERO,
            Fp::ZERO,
        );
        assert!(b.world.hp[owner as usize] < hp);
        assert_eq!(b.healing_shield_amount(owner), Some(initial));
        let (mut b, owner, e) = fixture("char_237_gravel", 1);
        let initial = b.healing_shield_amount(owner).unwrap();
        b.deal_damage(
            e,
            owner,
            Fp::from_int(10),
            DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
        );
        assert_eq!(
            b.healing_shield_amount(owner),
            Some(initial - Fp::from_int(10))
        );
        b.play_time += Fp::ONE;
        b.tick_passive();
        assert!(b.healing_shield_amount(owner).unwrap() < initial - Fp::from_int(10));
        b.withdraw_node(owner, false, true, true);
        assert!(b.healing_shield_amount(owner).is_none());
        assert!(!b.passive_runtime.states.contains_key(&owner));
    }
    #[test]
    fn shields_consume_exactly_one_layer_per_damage_packet() {
        let (mut b, owner, e) = fixture("char_1014_nearl2", 1);
        let layers = b.passive_runtime.states[&owner].shields;
        let hp = b.world.hp[owner as usize];
        for _ in 0..layers {
            b.deal_damage(
                e,
                owner,
                Fp::from_int(10),
                DamageType::True,
                Fp::ZERO,
                Fp::ZERO,
            );
            assert_eq!(b.world.hp[owner as usize], hp);
        }
        b.deal_damage(
            e,
            owner,
            Fp::from_int(10),
            DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
        );
        assert_eq!(b.world.hp[owner as usize], hp - Fp::from_int(10));
    }
    #[test]
    fn protection_uses_the_attacker_and_kazimierz_predecessor_removes_redeploy_penalty() {
        let (mut b, owner, e) = fixture("char_4011_lessng", 1);
        let p = b.passive_plan(owner).unwrap();
        let other = b.world.spawn(
            Side::Enemy,
            0,
            b.world.pos[owner as usize],
            b.world.attrs[e as usize],
        );
        b.world.blocked_by[e as usize] = Some(owner);
        assert_eq!(b.passive_taken_scale(Some(e), owner), Fp::ONE);
        assert_eq!(
            b.passive_taken_scale(Some(other), owner),
            Fp::ONE - p.talent["damage_resistance"].mul(p.v("talent_scale"))
        );
        let (mut b, owner, _) = fixture("char_1014_nearl2", 1);
        let op = b.world.op[owner as usize].as_ref().unwrap().clone();
        b.withdraw_node(owner, false, true, true);
        let skill = b.ops[0].skill.take();
        b.passive_runtime.factions.insert(0, true);
        let predecessor = b.deploy_squad_unit(0, op.tile, op.range_dir, 0);
        assert!(b.passive_runtime.last_faction);
        b.withdraw_node(predecessor, false, true, true);
        b.ops[0].skill = skill;
        b.passive_runtime.factions.insert(0, false);
        let next = b.deploy_squad_unit(0, op.tile, op.range_dir, 0);
        assert_eq!(b.passive_runtime.respawn[&0], Fp::ONE);
        b.withdraw_node(next, false, true, true);
        let base = b.ops[0].respawn_time_data.unwrap_or(b.ops[0].respawn_time);
        assert_eq!(
            b.cards[0].ready_frame,
            b.frame + super::super::deploy::respawn_ticks(base)
        );
    }
    #[test]
    fn device_bonus_requires_a_nonempty_barrier_and_returns_after_the_quiet_period() {
        let (mut b, owner, e) = fixture("char_4162_cathy", 0);
        let raw = b.world.attrs[owner as usize].raw;
        let pos = (
            b.world.pos[owner as usize].0 + Fp::ONE,
            b.world.pos[owner as usize].1,
        );
        let ally = b
            .world
            .spawn(Side::Ally, 0, pos, crate::attributes::AttrSet::new(raw));
        let a = ally as usize;
        let mut op = b.world.op[owner as usize].as_ref().unwrap().clone();
        op.skill = None;
        op.tile = crate::world::World::cell_of(pos);
        b.world.op[a] = Some(op);
        b.world.unit_meta[a].native_kind = "Character";
        b.world.unit_meta[a].actual_character = true;
        b.buffs.ensure_owner(ally);
        b.live_ops.push(ally);
        let device = b.passive_plan(owner).unwrap().device.clone().unwrap();
        let cell = crate::world::World::cell_of(pos);
        b.cost = 99;
        b.deploy_queue.push_back(crate::snapshot::DeployOrder {
            tick: b.frame,
            char_id: device.token,
            row: cell.row,
            col: cell.col,
            direction: crate::snapshot::Direction::Right,
        });
        b.passive_player_input();
        let initial = b.healing_shield_amount(ally).unwrap();
        assert!(b.world.stats[a].atk > raw[Attr::Atk.idx()]);
        b.deal_damage(
            e,
            ally,
            initial + Fp::ONE,
            DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
        );
        assert_eq!(b.world.stats[a].atk, raw[Attr::Atk.idx()]);
        b.play_time += Fp::from_int(4);
        b.passive_tick_special();
        assert_eq!(b.healing_shield_amount(ally), None);
        b.play_time += Fp::ONE;
        b.passive_tick_special();
        assert!(b.healing_shield_amount(ally).unwrap() > Fp::ZERO);
        assert!(b.world.stats[a].atk > raw[Attr::Atk.idx()]);
        b.withdraw_node(owner, false, true, true);
        assert_eq!(b.world.stats[a].atk, raw[Attr::Atk.idx()]);
        assert!(b.healing_shield_amount(ally).is_none());
    }
}
struct Dot {
    source: Uid,
    target: Uid,
    end: Fp,
    next: Fp,
    amount: Fp,
}
#[derive(Default)]
pub struct Runtime {
    states: BTreeMap<Uid, State>,
    recast: BTreeMap<Uid, State>,
    dots: BTreeMap<(Uid, Uid), Dot>,
    processing: bool,
    uses: BTreeMap<usize, u32>,
    respawn: BTreeMap<usize, Fp>,
    factions: BTreeMap<usize, bool>,
    last_faction: bool,
    sentinels: BTreeMap<usize, (Uid, (Fp, Fp))>,
    devices: Vec<Device>,
    device_stock: BTreeMap<usize, u32>,
    bombs: Vec<Bomb>,
    heal_boost: BTreeMap<Uid, (Uid, Fp, Fp, Fp)>,
    last_damage: BTreeMap<Uid, Fp>,
    boss_seen: bool,
}
struct Device {
    uid: Uid,
    host: Uid,
    target: Uid,
    end: Option<Fp>,
    next: Fp,
    cap: Fp,
    regen: Fp,
    quiet: Fp,
    buff: Option<u32>,
}
struct Bomb {
    source: Uid,
    pos: (Fp, Fp),
    created: Fp,
}

impl<S: Sink> Battle<S> {
    pub(crate) fn init_passive(
        &mut self,
        data: &crate::data::GameData,
        snap: &crate::snapshot::Snapshot,
    ) {
        for (ti, sc) in snap.squad.iter().enumerate() {
            let c = &data.character_table[&sc.char_id];
            let kazimierz = ["nationId", "groupId", "teamId"]
                .iter()
                .any(|k| c[*k].as_str() == Some("kazimierz"));
            self.passive_runtime.factions.insert(ti, kazimierz);
        }
    }
    pub(crate) fn passive_uses_slot(&self, ti: usize) -> bool {
        if self.ops[ti].level_token_card.as_ref().is_some_and(|p|p.occupied==Some(0))
            || (self.ops[ti].level_token_card.is_none() && crate::equipment_token_hosts::authored_character_occupied(&self.ops[ti].char_id)==Some(0))
            || self.remaining_slotless(ti) || self.ops[ti].summon_trait.as_ref().is_some_and(|p|p.slotless) || !self.small_a_uses_slot(ti){return false;}
        !self.ops[ti]
            .skill
            .as_ref()
            .and_then(|s| s.prefab.as_ref())
            .and_then(|p| p.passive.as_ref())
            .is_some_and(|p| p.kind == Kind::Slotless)
    }
    pub(crate) fn passive_is_free_special_build(&self,ti:usize)->bool{
        self.ops[ti].skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.passive.as_ref()).is_some_and(|p|p.kind==Kind::Sentinel)&&!self.passive_runtime.uses.contains_key(&ti)
    }
    pub(crate) fn passive_respawn_period(&self, ti: usize, ordinary: Fp) -> Fp {
        ordinary.mul(self.passive_runtime.respawn.get(&ti).copied().unwrap_or(Fp::ONE))
    }
    fn passive_special_deploy(&mut self, owner: Uid, p: &Plan, previous: bool) -> bool {
        let ti = self.world.op[owner as usize].as_ref().unwrap().template as usize;
        if let Some(d) = &p.device {
            // [STUB RechargeToken] Use the bound text's carry count; device
            // capacity and the blackboard cnt are independent of initial stock.
            let initial=self.passive_token_template(ti).map_or(d.count,|p|p.initial);
            self.passive_runtime
                .device_stock
                .entry(ti)
                .or_insert(initial);
        }
        if p.kind == Kind::Slotless {
            self.passive_runtime.respawn.insert(
                ti,
                if previous {
                    p.v("nearl2_s_2[withdraw][combo].respawn_time")
                } else {
                    p.v("respawn_time")
                },
            );
        }
        if p.kind == Kind::Sentinel {
            let uses = self.passive_runtime.uses.entry(ti).or_default();
            *uses += 1;
            let first = *uses == 1;
            if first {
                self.finish_unit_code(
                    owner,
                    None,
                    "passive_first_sentinel",
                    crate::world::finish::WITHDRAW,
                );
                self.finish_card_respawn(ti);
                self.cards[ti].mult_cnt = 0;
                return false;
            }
            if let Some((_, origin)) = self.passive_runtime.sentinels.remove(&ti) {
                let end = self.world.pos[owner as usize];
                let dx = end.0 - origin.0;
                let dy = end.1 - origin.1;
                let len = dx.mul(dx) + dy.mul(dy);
                let mut targets: Vec<_> = self.live_hostiles().iter()
                    .copied()
                    .filter(|&e| self.world.alive[e as usize])
                    .filter_map(|e| {
                        let pnt = self.world.pos[e as usize];
                        let t = if len > Fp::ZERO {
                            ((pnt.0 - origin.0).mul(dx) + (pnt.1 - origin.1).mul(dy))
                                .div(len)
                                .clamp(Fp::ZERO, Fp::ONE)
                        } else {
                            Fp::ZERO
                        };
                        let projection = (origin.0 + dx.mul(t), origin.1 + dy.mul(t));
                        (crate::route::distance(pnt, projection) <= p.v("projectile_range"))
                            .then_some((t, e))
                    })
                    .collect();
                targets.sort_by_key(|x| *x);
                for (_, target) in targets
                    .into_iter()
                    .take(p.v("max_target").floor_int().max(0) as usize)
                {
                    self.passive_damage(owner, target, p.v("atk_scale"), DamageType::Physical, 1);
                    self.passive_gain_cost(owner, p.v("cost"));
                }
            }
        }
        true
    }
    pub(crate) fn passive_absorb(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        amount: Fp,
        dtype: DamageType,
    ) -> Fp {
        let Some(s) = self.passive_runtime.states.get(&target).cloned() else {
            return Fp::ZERO;
        };
        if s.plan.kind == Kind::Slotless && s.shields > 0 && amount > Fp::ZERO {
            self.passive_runtime
                .states
                .get_mut(&target)
                .unwrap()
                .shields -= 1;
            return amount;
        }
        if s.plan.kind == Kind::Substitute
            && s.substitute_until.is_none()
            && source.is_some()
            && matches!(dtype, DamageType::Physical | DamageType::Magical)
        {
            let source = source.unwrap();
            let duration = s
                .plan
                .trait_board
                .get("duration")
                .copied()
                .unwrap_or(Fp::from_int(20));
            self.passive_runtime
                .states
                .get_mut(&target)
                .unwrap()
                .substitute_until = Some(self.play_time + duration);
            self.passive_hold_flags(
                target,
                0,
                vec![(Attr::BlockCnt, FormulaItem::FinalScaler, Fp::ZERO)],
            );
            // The skill's explosion is centred on the enemy that attacked the hologram.
            let centre = self.world.pos[source as usize];
            for e in self.live_hostiles() {
                if self.world.alive[e as usize]
                    && crate::route::distance(centre, self.world.pos[e as usize])
                        <= Fp::from_data(1.5)
                {
                    self.passive_damage(target, e, s.plan.v("atk_scale"), DamageType::Physical, 1);
                }
            }
            return amount;
        }
        Fp::ZERO
    }
    fn passive_tick_special(&mut self) {
        let boss = self.live_hostiles().iter().any(|&e| {
            self.world.enemy[e as usize]
                .is_some_and(|e| self.level.enemies[e.template as usize].level_type == 2)
        });
        let first_boss = boss && !self.passive_runtime.boss_seen;
        self.passive_runtime.boss_seen |= boss;
        for owner in self
            .passive_runtime
            .states
            .keys()
            .copied()
            .collect::<Vec<_>>()
        {
            let s = self.passive_runtime.states[&owner].clone();
            let p = &s.plan;
            let u = owner as usize;
            if p.kind == Kind::Peak {
                let eligible = self.world.hp[u]
                    > self.world.stats[u]
                        .max_hp
                        .mul(p.v("peak_performance.hp_ratio"));
                let active = s.stat_buff.is_some();
                if eligible != active {
                    self.passive_stat_refresh(owner, if eligible { Fp::ONE } else { Fp::ZERO });
                }
                if first_boss {
                    self.passive_buff(
                        owner,
                        owner,
                        "passive_boss_fear",
                        Some(Fp::from_int(15)),
                        vec![],
                        buff::ABN_DISARMED,
                    );
                }
            }
            if p.kind == Kind::Substitute
                && s.substitute_until.is_some_and(|end| self.play_time >= end)
            {
                let state = self.passive_runtime.states.get_mut(&owner).unwrap();
                state.substitute_until = None;
                let held = std::mem::take(&mut state.held);
                for (_, id) in held {
                    self.remove_buff(id, "passive_substitute_return");
                }
                self.world.hp[u] = self.world.stats[u].max_hp;
            }
            if matches!(p.kind, Kind::CoinHeal | Kind::CoinBomb)
                && !self.support_kind(owner, crate::trait_support::Kind::Merchant)
                && self.play_time >= s.trait_next {
                let cost = -p
                    .trait_board
                    .get("cost")
                    .copied()
                    .unwrap_or(-Fp::from_int(3));
                if self.cost < cost.floor_int() {
                    self.withdraw_node(owner, false, true, true);
                    continue;
                }
                self.passive_gain_cost(owner, -cost);
                let state = self.passive_runtime.states.get_mut(&owner).unwrap();
                state.trait_next += p
                    .trait_board
                    .get("interval")
                    .copied()
                    .unwrap_or(Fp::from_int(3));
                self.passive_merchant_paid(owner);
            }
        }
        let sources: Vec<_> = self
            .passive_runtime
            .sentinels
            .values()
            .map(|(source, _)| *source)
            .chain(
                self.passive_runtime
                    .states
                    .iter()
                    .filter(|(_, s)| s.plan.kind == Kind::Sentinel)
                    .map(|(&source, _)| source),
            )
            .collect();
        for source in sources {
            if let Some(p) = self.passive_plan(source) {
                if let Some(slow) = p.second_talent.get("move_speed").copied() {
                    for enemy in self.live_hostiles() {
                        // Shadow sentinels retain the departed owner's authored attack range.
                        if self.world.alive[enemy as usize]
                            && self.multi_target_in_range(source, enemy)
                        {
                            let mut spec = BuffSpec::simple(
                                "passive_sentinel_reveal",
                                SourceKind::Skill,
                                Some(self.dt + self.dt),
                                vec![(Attr::MoveSpeed, FormulaItem::Multiplier, slow)],
                            );
                            spec.abnormal_immune = buff::ABN_INVISIBLE;
                            spec.native_abnormal_immune = Ok(1i64 << 9); // [STUB Reveal] 侦查范围内隐匿失效。
                            spec.override_type = buff::OverrideType::Extend;
                            let spec = self.buffs.register(spec);
                            self.add_buff(spec, enemy, Some(source));
                        }
                    }
                }
            }
        }
        let devices = std::mem::take(&mut self.passive_runtime.devices);
        for mut d in devices {
            if !self.world.alive[d.host as usize]
                || !self.world.alive[d.target as usize]
                || d.end.is_some_and(|end| self.play_time >= end)
            {
                self.passive_remove_device(d);
                continue;
            }
            if d.cap > Fp::ZERO && self.play_time >= d.next {
                d.next += Fp::ONE;
                if self
                    .passive_runtime
                    .last_damage
                    .get(&d.target)
                    .is_none_or(|last| self.play_time - *last >= d.quiet)
                {
                    self.stack_healing_shield(
                        d.target,
                        d.regen,
                        d.cap,
                        Fp::from_int(1_000_000_000),
                    );
                }
            }
            self.passive_update_device_buff(&mut d);
            self.passive_runtime.devices.push(d);
        }
        let bombs = std::mem::take(&mut self.passive_runtime.bombs);
        for bomb in bombs {
            let target = self.live_hostiles().iter().copied().find(|&e| {
                self.world.alive[e as usize]
                    && self.world.motion[e as usize].mode != 1
                    && crate::route::distance(bomb.pos, self.world.pos[e as usize])
                        <= Fp::from_data(0.5)
            });
            if let Some(target) = target {
                if let Some(p) = self.passive_plan(bomb.source) {
                    self.passive_damage(
                        bomb.source,
                        target,
                        p.v("atk_scale"),
                        DamageType::Physical,
                        if self.play_time - bomb.created >= Fp::from_int(3) {
                            2
                        } else {
                            1
                        },
                    );
                    self.literal_cc_status(bomb.source, target, "sluggish", p.v("sluggish"));
                }
            } else {
                self.passive_runtime.bombs.push(bomb);
            }
        }
        for target in self
            .passive_runtime
            .heal_boost
            .keys()
            .copied()
            .collect::<Vec<_>>()
        {
            let (source, end, next, ratio) = self.passive_runtime.heal_boost[&target];
            if self.play_time >= next && next <= end && self.world.alive[target as usize] {
                let amount = self.world.stats[target as usize].max_hp.mul(ratio);
                // HP loss bypasses defence, evasion and barriers as the text states.
                self.world.hp[target as usize] =
                    (self.world.hp[target as usize] - amount).max(Fp::ZERO);
                if self.world.hp[target as usize] <= Fp::ZERO {
                    self.kill(target, Some(source));
                }
                self.passive_runtime.heal_boost.get_mut(&target).unwrap().2 += Fp::ONE;
            }
            if self.play_time > end || !self.world.alive[target as usize] {
                self.passive_runtime.heal_boost.remove(&target);
            }
        }
    }
    fn passive_special_attack(&mut self, owner: Uid, p: &Plan) -> bool {
        let s = self.passive_runtime.states[&owner].clone();
        if p.kind == Kind::Substitute {
            if s.substitute_until.is_none() {
                return true;
            }
            self.op_cooldown_tick(owner);
            if self.world.attack[owner as usize]
                .as_ref()
                .is_some_and(|a| a.timer.is_ready())
            {
                if let Some(target) = self.passive_enemies(owner, false).first().copied() {
                    self.world.attack[owner as usize]
                        .as_mut()
                        .unwrap()
                        .timer
                        .next();
                    self.passive_damage(owner, target, Fp::ONE, DamageType::Physical, 1);
                }
            }
            return true;
        }
        if !matches!(p.kind, Kind::CoinHeal | Kind::CoinBomb) || s.coins == 0 {
            return false;
        }
        if !self.world.attack[owner as usize]
            .as_ref()
            .is_some_and(|a| a.timer.is_ready())
        {
            self.op_cooldown_tick(owner);
            return true;
        }
        if p.kind == Kind::CoinHeal {
            let target = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    t != owner
                        && self.world.alive[t as usize]
                        && crate::route::distance(
                            self.world.pos[t as usize],
                            self.world.pos[owner as usize],
                        ) <= Fp::from_data(1.5)
                        && self.world.hp[t as usize]
                            < self.world.stats[t as usize].max_hp.mul(Fp::from_data(0.7))
                })
                .min_by_key(|&t| {
                    self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp)
                });
            let Some(target) = target else { return false };
            self.heal(
                owner,
                target,
                self.world.stats[owner as usize]
                    .atk
                    .mul(p.v("attack@heal_scale")),
            );
        } else {
            let Some(target) = self.passive_enemies(owner, true).first().copied() else {
                return false;
            };
            let cell = crate::world::World::cell_of(self.world.pos[target as usize]);
            if !self
                .level
                .tile(cell)
                .is_some_and(|t| t.walkable() && t.buildable & 1 != 0)
            {
                return false;
            }
            let pos = crate::route::centre(cell);
            if self.passive_runtime.bombs.iter().any(|b| b.pos == pos) {
                return false;
            }
            self.passive_runtime.bombs.push(Bomb {
                source: owner,
                pos,
                created: self.play_time,
            });
        }
        self.passive_runtime.states.get_mut(&owner).unwrap().coins -= 1;
        self.world.attack[owner as usize]
            .as_mut()
            .unwrap()
            .timer
            .next();
        true
    }
    pub(crate) fn passive_on_heal(&mut self, source: Uid, target: Uid) {
        let Some(p) = self
            .passive_runtime
            .states
            .get(&source)
            .filter(|s| s.plan.kind == Kind::HealBoost)
            .map(|s| s.plan.clone())
        else {
            return;
        };
        let life = p.v("attack@buff_duration");
        self.passive_buff(
            source,
            target,
            "passive_heal_boost",
            Some(life),
            vec![(Attr::Atk, FormulaItem::Multiplier, p.v("attack@atk"))],
            0,
        );
        let next = self
            .passive_runtime
            .heal_boost
            .get(&target)
            .map_or(self.play_time + Fp::ONE, |v| v.2);
        self.passive_runtime.heal_boost.insert(
            target,
            (source, self.play_time + life, next, p.v("attack@hp_ratio")),
        );
    }
    fn passive_update_device_buff(&mut self, d: &mut Device) {
        if d.cap <= Fp::ZERO || d.target == d.host {
            return;
        }
        let active = self
            .healing_shield_amount(d.target)
            .is_some_and(|amount| amount > Fp::ZERO);
        if !active {
            if let Some(id) = d.buff.take() {
                self.remove_buff(id, "passive_device_barrier_empty");
            }
        } else if d.buff.is_none() {
            if let Some(p) = self.passive_plan(d.host) {
                d.buff = self.passive_buff(
                    d.host,
                    d.target,
                    "passive_device",
                    None,
                    vec![
                        (Attr::Atk, FormulaItem::Multiplier, p.v("s1_atk")),
                        (Attr::Def, FormulaItem::Multiplier, p.v("s1_def")),
                    ],
                    0,
                );
            }
        }
    }
    fn passive_remove_device(&mut self, d: Device) {
        if let Some(id) = d.buff {
            self.remove_buff(id, "passive_device_end");
        }
        if d.cap > Fp::ZERO {
            self.clear_healing_shield(d.target);
        }
        self.finish_unit_code(
            d.uid,
            None,
            "passive_device_end",
            crate::world::finish::WITHDRAW,
        );
    }
    pub(crate) fn passive_player_input(&mut self) {
        let mut i = 0;
        while let Some(order) = self.deploy_queue.get(i).cloned() {
            if order.tick > self.frame {
                break;
            }
            let (owner,p,device,ti,pos,target)=match self.passive_device_deploy_check(&order){Ok(v)=>v,Err(_)=>{i+=1;continue;}};
            let attrs = self.world.attrs[owner as usize];
            let uid = self.world.spawn(crate::event::Side::Ally, 0, pos, attrs);
            self.world.unit_meta[uid as usize].native_kind = "Token";
            self.world.unit_meta[uid as usize].id = device.token;
            self.world.unit_meta[uid as usize].token_host = Some(owner);
            self.buffs.ensure_owner(uid);
            self.passive_gain_cost(owner, -Fp::from_int(device.cost));
            *self.passive_runtime.device_stock.get_mut(&ti).unwrap() -= 1;
            let (cap, regen, quiet, end, mods) = if p.kind == Kind::BarrierDevice {
                let cap = self.world.stats[owner as usize].max_hp.mul(
                    device
                        .board
                        .get("max_shield_ratio")
                        .copied()
                        .unwrap_or(Fp::ZERO),
                );
                (
                    cap,
                    self.world.stats[owner as usize].max_hp.mul(
                        device
                            .board
                            .get("shield_ratio_each_trigger")
                            .copied()
                            .unwrap_or(Fp::ZERO),
                    ),
                    device
                        .board
                        .get("interval")
                        .copied()
                        .unwrap_or(Fp::from_int(5)),
                    None,
                    vec![
                        (Attr::Atk, FormulaItem::Multiplier, p.v("s1_atk")),
                        (Attr::Def, FormulaItem::Multiplier, p.v("s1_def")),
                    ],
                )
            } else {
                (
                    Fp::ZERO,
                    Fp::ZERO,
                    Fp::ZERO,
                    Some(
                        self.play_time
                            + device
                                .board
                                .get("duration")
                                .copied()
                                .unwrap_or(Fp::from_int(30))
                            + p.v("extend_time"),
                    ),
                    vec![(
                        Attr::AttackSpeed,
                        FormulaItem::Addition,
                        p.v("attack_speed"),
                    )],
                )
            };
            if cap > Fp::ZERO {
                self.grant_healing_shield(
                    owner,
                    target,
                    cap,
                    cap,
                    Fp::from_int(1_000_000_000),
                    None,
                );
            }
            let mods = if target == owner && p.kind == Kind::BarrierDevice {
                vec![]
            } else {
                mods
            };
            let buff = if mods.is_empty() {
                None
            } else {
                self.passive_buff(owner, target, "passive_device", None, mods, 0)
            };
            self.passive_runtime.devices.push(Device {
                uid,
                host: owner,
                target,
                end,
                next: self.play_time + Fp::ONE,
                cap,
                regen,
                quiet,
                buff,
            });
            self.deploy_queue.remove(i);
        }
    }
    pub(crate) fn passive_device_deploy_check(&self,order:&crate::snapshot::DeployOrder)->Result<(Uid,Arc<Plan>,crate::passive::Device,usize,(Fp,Fp),Uid),String>{
            let found = self.passive_runtime.states.iter().find_map(|(&owner, s)| {
                s.plan
                    .device
                    .as_ref()
                    .filter(|d| d.token == order.char_id)
                    .map(|d| (owner, s.plan.clone(), d.clone()))
            });
            let Some((owner,p,device))=found else{return Err("not_passive_device".into());};
            let ti = self.world.op[owner as usize].as_ref().unwrap().template as usize;
            if self.cost < device.cost
                || self
                    .passive_runtime
                    .device_stock
                    .get(&ti)
                    .copied()
                    .unwrap_or(0)
                    == 0
                || self
                    .passive_runtime
                    .devices
                    .iter()
                    .filter(|d| d.host == owner)
                    .count()
                    >= device.cap as usize
            {
                return Err("device_condition_not_ready".into());
            }
            let pos = crate::route::centre(crate::data::Cell {
                row: order.row,
                col: order.col,
            });
            // Unspecified tie: nearest living operator, then UID; a device never stacks.
            let target = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && crate::route::distance(self.world.pos[t as usize], pos)
                            <= Fp::from_data(1.5)
                        && !self.passive_runtime.devices.iter().any(|d| d.target == t)
                })
                .min_by_key(|&t| (crate::route::distance(self.world.pos[t as usize], pos), t));
            let Some(target) = target else {
                return Err("device_condition_not_ready".into());
            };
        Ok((owner,p,device,ti,pos,target))
    }
    pub(crate) fn session_passive_cards(&self)->Vec<serde_json::Value>{
        self.passive_runtime.states.iter().filter_map(|(&owner,s)|{
            let d=s.plan.device.as_ref()?;
            Some(serde_json::json!({"card":d.token,"kind":"device","host":owner,"remaining":self.passive_device_stock(owner),"cost":d.cost,"cooldown":0}))
        }).collect()
    }
    pub(crate) fn passive_penetration(&self, source: Uid) -> Fp {
        self.passive_runtime
            .devices
            .iter()
            .filter(|d| d.target == source)
            .filter_map(|d| self.passive_plan(d.host))
            .filter(|p| p.kind == Kind::SpeedDevice)
            .filter_map(|p| p.talent.get("def_penetrate_fixed_bb").copied())
            .max()
            .unwrap_or(Fp::ZERO)
    }
    fn passive_gain_cost(&mut self, owner: Uid, amount: Fp) {
        let pre = self.cost;
        self.cost = (self.cost + amount.floor_int()).clamp(0, self.level.options.max_cost.max(pre));
        if pre != self.cost {
            self.emit_cost_change(Some(owner), "passive_attack", pre, self.cost);
        }
    }
    fn passive_enemies(&self, owner: Uid, ground: bool) -> Vec<Uid> {
        self.multi_target_enemies(owner, ground)
    }
    fn passive_damage(
        &mut self,
        owner: Uid,
        target: Uid,
        scale: Fp,
        dtype: DamageType,
        count: u32,
    ) {
        self.passive_runtime.processing = true;
        for _ in 0..count {
            if self.world.alive[target as usize] {
                self.deal_damage(
                    owner,
                    target,
                    self.world.stats[owner as usize].atk.mul(scale),
                    dtype,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        self.passive_runtime.processing = false;
    }
    fn passive_hold_flags(&mut self, owner: Uid, flags: u32, mods: Vec<(Attr, FormulaItem, Fp)>) {
        if let Some(id) = self.passive_buff(owner, owner, "passive_state", None, mods, flags) {
            self.passive_runtime
                .states
                .get_mut(&owner)
                .unwrap()
                .held
                .push((owner, id));
        }
    }
    fn passive_use_skill_range(&mut self, owner: Uid) {
        let op = self.world.op[owner as usize].as_ref().unwrap();
        let Some(range) = self.ops[op.template as usize].skill_range.clone() else {
            return;
        };
        let (tile, dir) = (op.tile, op.range_dir);
        let bits=crate::grid_range::GridRange::from_grid(self.level.width,self.level.height,tile,dir,&range);
        self.world.op[owner as usize].as_mut().unwrap().range_bits = bits;
    }
    pub(super) fn passive_appear(&mut self, owner: Uid, p: &Plan) {
        if p.kind == Kind::HealBoost {
            self.world.attack[owner as usize]
                .as_mut()
                .unwrap()
                .damage_type = DamageType::Heal;
        }
        match p.kind {
            Kind::Burst
            | Kind::PullBurst
            | Kind::RandomPush
            | Kind::MagicDouble
            | Kind::SwordRain => {
                let dtype = if matches!(p.kind, Kind::MagicDouble | Kind::SwordRain) {
                    DamageType::Magical
                } else {
                    DamageType::Physical
                };
                let scale = if p.kind == Kind::SwordRain {
                    p.v("appear.atk_scale")
                } else {
                    p.v("atk_scale")
                };
                let count = if p.kind == Kind::SwordRain { 2 } else { 1 };
                for target in self.passive_enemies(owner, false) {
                    self.passive_damage(owner, target, scale, dtype, count);
                    if p.kind == Kind::RandomPush {
                        self.literal_cc_shift(owner, target, p.v("force"), false);
                        let choice = self.roll_index(3);
                        let key = match choice {
                            0 => "sluggish",
                            1 => "root",
                            _ => "stun",
                        };
                        self.literal_cc_status(owner, target, key, p.v(key));
                    } else if p.kind == Kind::PullBurst {
                        if self.world.blocked_by[target as usize].is_none() {
                            self.literal_cc_shift(owner, target, p.v("force"), true);
                            self.literal_cc_status(owner, target, "sluggish", p.v("sluggish"));
                        }
                    } else if p.kind == Kind::MagicDouble {
                        self.passive_buff(
                            owner,
                            target,
                            "passive_res_debuff",
                            Some(p.v("debuff_duration")),
                            vec![(
                                Attr::MagicResistance,
                                FormulaItem::Multiplier,
                                p.v("magic_resistance"),
                            )],
                            0,
                        );
                    } else {
                        let stun = if p.kind == Kind::SwordRain {
                            p.v("appear.stun")
                        } else {
                            p.v("stun")
                        };
                        self.literal_cc_status(owner, target, "stun", stun);
                        self.literal_cc_status(owner, target, "silence", p.v("silence"));
                    }
                }
                if p.kind == Kind::SwordRain {
                    self.passive_hold_flags(owner, buff::ABN_DISARMED, vec![]);
                }
            }
            Kind::SleepBurst => {
                self.passive_hold_flags(owner, buff::ABN_DISARMED, vec![]);
                for target in self.passive_enemies(owner, true) {
                    self.literal_cc_status(owner, target, "sleep", p.v("duration"));
                }
            }
            Kind::SmokeBurst => self.passive_hold_flags(
                owner,
                buff::ABN_DISARMED,
                vec![(Attr::TauntLevel, FormulaItem::Addition, p.v("taunt_level"))],
            ),
            Kind::SmokeAmbush => {
                self.passive_use_skill_range(owner);
                self.passive_hold_flags(
                    owner,
                    buff::ABN_INVISIBLE | buff::ABN_DISARMED,
                    vec![(Attr::BlockCnt, FormulaItem::FinalScaler, Fp::ZERO)],
                );
                self.passive_runtime.states.get_mut(&owner).unwrap().next =
                    self.play_time + p.v("attack@times");
            }
            Kind::Flying | Kind::FlyingDouble => {
                self.passive_use_skill_range(owner);
                self.change_motion_mode(owner, 1, false);
                // [STUB SkywalkerTrait] Takeoff preserves the two flying
                // block slots declared by this trait.
                let block_scale=if self.trait_summon_fly_block(owner){Fp::ONE}else{Fp::ZERO};
                self.passive_hold_flags(
                    owner,
                    0,
                    vec![(Attr::BlockCnt, FormulaItem::FinalScaler, block_scale)],
                );
            }
            Kind::TileMagic => {
                self.passive_use_skill_range(owner);
                for target in self.passive_enemies(owner, true) {
                    self.passive_damage(owner, target, p.v("atk_scale"), DamageType::Magical, 1);
                }
            }
            Kind::Sixteen => {
                // 假设：文字未写斩击间隔，按每0.1秒一段结算；整个动作保留嘲讽。
                self.passive_hold_flags(
                    owner,
                    buff::ABN_DISARMED,
                    vec![(Attr::TauntLevel, FormulaItem::Addition, p.v("taunt_level"))],
                );
                let state = self.passive_runtime.states.get_mut(&owner).unwrap();
                state.stacks = 16;
                state.next = self.play_time;
            }
            Kind::Dash => {
                let op = self.world.op[owner as usize].as_ref().unwrap();
                let (dr, dc) = super::deploy::rotate(0, 1, op.range_dir);
                let origin = self.world.pos[owner as usize];
                let mut distance = Fp::ZERO;
                let mut end = p.v("min_dist");
                while distance <= end {
                    let point = (
                        origin.0 + distance.mul(Fp::from_int(dc as i64)),
                        origin.1 + distance.mul(Fp::from_int(dr as i64)),
                    );
                    // Prose leaves slash radius unstated: one tile around each path point.
                    let targets: Vec<_> = self.live_hostiles().iter()
                        .copied()
                        .filter(|&t| {
                            self.world.alive[t as usize]
                                && crate::route::distance(point, self.world.pos[t as usize])
                                    <= Fp::ONE
                        })
                        .collect();
                    for target in targets {
                        self.passive_damage(
                            owner,
                            target,
                            p.v("atk_scale"),
                            DamageType::Physical,
                            1,
                        );
                        end = (end + p.v("dist_interval")).min(p.v("max_dist"));
                    }
                    distance += p.v("dist_unit");
                }
                self.passive_cleanup(owner);
            }
            _ => {}
        }
    }
    fn passive_end_burst(&mut self, owner: Uid, p: &Plan) {
        for target in self.passive_enemies(owner, true) {
            let (scale, dtype) = if p.kind == Kind::SleepBurst {
                (p.v("atk_scale"), DamageType::Magical)
            } else {
                (p.v("attack@atk_scale_s2"), DamageType::Physical)
            };
            self.passive_damage(owner, target, scale, dtype, 1);
        }
    }
    fn passive_periodic(&mut self, owner: Uid, s: &State) {
        let p = &s.plan;
        if self.play_time < s.next {
            return;
        }
        if p.kind == Kind::Sixteen {
            let op = self.world.op[owner as usize].as_ref().unwrap();
            let (r, c) = super::deploy::rotate(0, 1, op.range_dir);
            let cell = crate::data::Cell {
                row: op.tile.row + r,
                col: op.tile.col + c,
            };
            let targets: Vec<_> = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && crate::world::World::cell_of(self.world.pos[t as usize]) == cell
                })
                .collect();
            for target in targets {
                self.passive_damage(owner, target, p.v("atk_scale"), DamageType::Physical, 1);
                if let Some(scale) = p.talent.get("attack@atk_scale_1") {
                    self.passive_damage(
                        owner,
                        target,
                        scale.mul(p.v("talent_scale_display")),
                        DamageType::Magical,
                        1,
                    );
                }
            }
            if let Some(state) = self.passive_runtime.states.get_mut(&owner) {
                state.stacks -= 1;
                state.next += Fp::from_data(0.1);
                if state.stacks == 0 {
                    self.passive_cleanup(owner);
                }
            }
            return;
        }
        if p.kind == Kind::SwordRain {
            self.passive_runtime.states.get_mut(&owner).unwrap().next +=
                p.v("texas2_s_3[sword].interval");
            for target in self
                .passive_enemies(owner, false)
                .into_iter()
                .take(p.v("max_target").floor_int().max(0) as usize)
            {
                self.passive_damage(owner, target, p.v("atk_scale"), DamageType::Magical, 1);
                self.literal_cc_status(owner, target, "stun", p.v("stun"));
            }
        }
        if p.kind == Kind::SmokeAmbush {
            self.passive_runtime.states.get_mut(&owner).unwrap().next += p.v("attack@times");
            let target = self
                .passive_enemies(owner, true)
                .into_iter()
                .find(|t| s.marks.get(t).is_none_or(|end| *end <= self.play_time));
            if let Some(target) = target {
                self.passive_runtime
                    .states
                    .get_mut(&owner)
                    .unwrap()
                    .marks
                    .insert(target, self.play_time + p.v("mark_duration"));
                self.passive_damage(
                    owner,
                    target,
                    p.v("attack@atk_scale_s3"),
                    DamageType::Physical,
                    2,
                );
                self.literal_cc_status(owner, target, "stun", p.v("attack@stun"));
            }
        }
    }
    pub(crate) fn passive_direct_attack(&mut self, owner: Uid) -> bool {
        let Some(p) = self.passive_plan(owner) else {
            return false;
        };
        if p.kind.attack_neutral() {
            return false;
        }
        if self.op_is_disarmed(owner) {
            self.op_cooldown_tick(owner);
            return true;
        }
        if self.passive_runtime.states.contains_key(&owner)
            && self.passive_special_attack(owner, &p)
        {
            return true;
        }
        self.op_cooldown_tick(owner);
        if !self.world.attack[owner as usize]
            .as_ref()
            .is_some_and(|a| a.timer.is_ready())
        {
            return true;
        }
        let u = owner as usize;
        let ti = self.world.op[u].as_ref().unwrap().template as usize;
        let healer = self.support_blessing_heal(owner) || self.world.attack[u].as_ref().unwrap().damage_type == DamageType::Heal;
        let mut targets = if healer {
            self.select_heal_target(owner)
                .map(|x| vec![x.0])
                .unwrap_or_default()
        } else {
            let mut targets = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && (!self.ops[ti].melee
                            || self.ops[ti].combat_split.is_some()
                            || self.world.motion[t as usize].mode != 1)
                        && self.world.abnormal[t as usize] & buff::ABN_TARGET_FREE_SET == 0
                        && {
                            let op = self.world.op[u].as_ref().unwrap();
                            let cell = crate::world::World::cell_of(self.world.pos[t as usize]);
                            cell.row >= 0
                                && cell.col >= 0
                                && cell.row < self.level.height
                                && cell.col < self.level.width
                                && {
                                    let bit = (cell.row * self.level.width + cell.col) as usize;
                                    op.range_bits
                                        .get(bit / 64)
                                        .is_some_and(|v| v & (1u64 << (bit % 64)) != 0)
                                }
                        }
                })
                .collect::<Vec<_>>();
            targets.sort_by_key(|&t| {
                (
                    self.world.blocked_by[t as usize] != Some(owner),
                    crate::route::distance(self.world.pos[u], self.world.pos[t as usize]),
                    t,
                )
            });
            let area = self.ops[ti].sub_profession == "stalker";
            if !area {
                targets.truncate(1);
            }
            targets
        };
        if p.kind == Kind::TileMagic && self.passive_runtime.states.contains_key(&owner) {
            targets = self
                .passive_enemies(owner, true)
                .into_iter()
                .take(1)
                .collect();
        }
        self.passive_attack_targets(owner, &mut targets);
        let Some(&target) = targets.first() else {
            return true;
        };
        self.world.attack[u].as_mut().unwrap().timer.next();
        self.run_owner_event(owner, crate::nodes::Ev::BeforeAttack, None);
        let dtype = if p.kind == Kind::TileMagic && self.passive_runtime.states.contains_key(&owner)
        {
            DamageType::Magical
        } else {
            self.world.attack[u].as_ref().unwrap().damage_type
        };
        let src = self.world.uref(owner);
        let dst = self.world.uref(target);
        let interval = self.world.attack[u].as_ref().unwrap().timer.period;
        let n = targets.len() as u32;
        self.emit(
            crate::event::Kind::AttackStart,
            Some(src),
            Some(dst),
            || crate::event::Payload::Attack {
                interval,
                sp_pre: Fp::ZERO,
                sp_post: Fp::ZERO,
                skill: false,
                scale: Fp::ONE,
                times: 1,
                targets: n,
                hint: None,
            },
        );
        let attack_scale = if healer && p.kind == Kind::HealBoost && !self.support_kind(owner,crate::trait_support::Kind::Blessing) {
            p.trait_board.get("heal_scale").copied().unwrap_or(Fp::ONE)
        } else {
            Fp::ONE
        };
        // [STUB AppearSkill/BasicSkill] Literal attacks use the ordinary
        // OpHit target, condition, heal/damage, SP and after-attack settlement.
        self.op_deliver(
            owner,
            crate::world::OpHit {
                recover_sp: true,
                selector: None,
                replacement_targets: None,
                input_target: target,
                targets,
                times: 1,
                scale: attack_scale,
                dtype,
                healer,
                cc: vec![],
                proj: None,
                reselect: None,
                area: None,
            },
        );
        self.operator_after_attack(owner, None, 1, 0);
        true
    }
    pub(crate) fn passive_can_hit(&mut self, source: Uid, dtype: DamageType) -> bool {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical)
            || self.world.motion[source as usize].mode == 1
        {
            return true;
        }
        let key = if dtype == DamageType::Physical {
            "damage_hitrate_physical"
        } else {
            "damage_hitrate_magical"
        };
        let miss = self
            .passive_runtime
            .states
            .iter()
            .filter(|(owner, _)| {
                !self.small_a_owns_hitrate(**owner)
                    && self.world.side[**owner as usize] != self.world.side[source as usize]
                    && self.multi_target_in_range(**owner, source)
            })
            .filter_map(|(_, s)| {
                s.plan.talent.get(key).map(|v| {
                    -v.mul(if s.plan.kind == Kind::SmokeBurst {
                        s.plan.v("talent_scale")
                    } else {
                        Fp::ONE
                    })
                })
            })
            .max()
            .unwrap_or(Fp::ZERO);
        miss <= Fp::ZERO || !self.roll(miss)
    }
    /// [STUB AppearSkill smoke] The one ordinary smoke owner keeps the
    /// selected passive skill's authored talent multiplier and range change.
    pub(crate) fn passive_smoke_terms(&self,owner:Uid)->Option<(Fp,bool)>{
        let s=self.passive_runtime.states.get(&owner)?;
        if s.end.is_some_and(|end|self.play_time>=end){return None;}
        match s.plan.kind {
            Kind::SmokeBurst=>Some((s.plan.v("talent_scale"),false)),
            Kind::SmokeAmbush=>Some((Fp::ONE,true)),
            _=>None,
        }
    }
    pub(crate) fn passive_taken_scale(&self, source: Option<Uid>, target: Uid) -> Fp {
        let protect = self
            .passive_runtime
            .states
            .iter()
            .filter(|(owner, s)| {
                s.plan.kind == Kind::HealBoost
                    && **owner != target
                    && self.multi_target_in_range(**owner, target)
                    && self.world.hp[target as usize].div(self.world.stats[target as usize].max_hp)
                        <= self.world.hp[**owner as usize]
                            .div(self.world.stats[**owner as usize].max_hp)
            })
            .map(|(_, s)| {
                s.plan
                    .talent
                    .get("damage_resistance")
                    .copied()
                    .unwrap_or(Fp::ZERO)
                    .mul(s.plan.v("talent_scale"))
            })
            .max()
            .unwrap_or(Fp::ZERO);
        let protection = Fp::ONE - protect;
        let Some(s) = self
            .passive_runtime
            .states
            .get(&target)
            .filter(|s| s.plan.kind == Kind::TalentDouble)
        else {
            return protection;
        };
        if self.world.blocked_by.iter().any(|&b| b == Some(target))
            && source.is_some_and(|src| self.world.blocked_by[src as usize] != Some(target))
        {
            protection.mul(
                Fp::ONE
                    - s.plan
                        .talent
                        .get("damage_resistance")
                        .copied()
                        .unwrap_or(Fp::ZERO)
                        .mul(s.plan.v("talent_scale")),
            )
        } else {
            Fp::ONE
        }
    }
    pub(super) fn passive_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let ti = self.world.op[owner as usize].as_ref()?.template as usize;
        self.ops[ti]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .passive
            .clone()
    }
    fn passive_buff(
        &mut self,
        source: Uid,
        target: Uid,
        key: &str,
        life: Option<Fp>,
        mods: Vec<(Attr, FormulaItem, Fp)>,
        flags: u32,
    ) -> Option<u32> {
        let mut spec = BuffSpec::simple(key, SourceKind::Skill, life, mods);
        spec.abnormal = flags;
        // [STUB PassiveAbility] Callers author attack-stop or hide-and-stop clauses.
        spec.native_abnormal_flags = match flags {
            0 => Ok(0),
            buff::ABN_DISARMED => Ok(1i64 << 11),
            f if f == buff::ABN_INVISIBLE | buff::ABN_DISARMED => Ok((1i64 << 9) | (1i64 << 11)),
            _ => Err(format!("passive {key}: unauthored native abnormal input {flags:#x}")),
        };
        if life.is_some() {
            spec.override_type = buff::OverrideType::Extend;
        }
        spec.independent_source = true;
        let spec = self.buffs.register(spec);
        self.add_buff(spec, target, Some(source))
    }
    fn passive_mods(&self, plan: &Plan, factor: Fp) -> Vec<(Attr, FormulaItem, Fp)> {
        let mut mods = vec![];
        // D18: the decaying DEF is the prefab Buff's own graph
        // (passive_native_buffs), not a rebuilt literal stat Buff.
        if matches!(plan.kind, Kind::SpeedDevice | Kind::DecayDefense) {
            return mods;
        }
        if matches!(plan.kind, Kind::CoinHeal | Kind::CoinBomb) {
            if let Some(atk) = plan.talent.get("atk") {
                mods.push((Attr::Atk, FormulaItem::Multiplier, atk.mul(factor)));
            }
        }
        if plan.kind == Kind::Peak {
            mods.push((
                Attr::Atk,
                FormulaItem::Multiplier,
                plan.v("peak_performance.atk").mul(factor),
            ));
        }
        if plan.kind == Kind::BarrierDevice {
            mods.push((Attr::Atk, FormulaItem::Multiplier, plan.v("s1_atk")));
            mods.push((Attr::Def, FormulaItem::Multiplier, plan.v("s1_def")));
        }
        for (key, attr, item) in [
            ("atk", Attr::Atk, FormulaItem::Multiplier),
            ("def", Attr::Def, FormulaItem::Multiplier),
            ("max_hp", Attr::MaxHp, FormulaItem::Multiplier),
            (
                "magic_resistance",
                Attr::MagicResistance,
                FormulaItem::Addition,
            ),
            ("attack_speed", Attr::AttackSpeed, FormulaItem::Addition),
            ("block_cnt", Attr::BlockCnt, FormulaItem::Addition),
            ("waaifu_s_1[self].atk", Attr::Atk, FormulaItem::Multiplier),
        ] {
            if key == "magic_resistance" && plan.kind != Kind::Stats {
                continue;
            }
            if let Some(v) = plan.values.get(key).filter(|v| **v != Fp::ZERO) {
                mods.push((attr, item, v.mul(factor)));
            }
        }
        mods
    }
    fn passive_stat_refresh(&mut self, owner: Uid, factor: Fp) {
        let Some(s) = self.passive_runtime.states.get(&owner).cloned() else {
            return;
        };
        if let Some(id) = s.stat_buff {
            self.remove_buff(id, "passive_stat_refresh");
        }
        let mut mods = self.passive_mods(&s.plan, factor);
        mods.retain(|m| m.2 != Fp::ZERO);
        let id = if mods.is_empty() {
            None
        } else {
            self.passive_buff(owner, owner, "passive_stats", None, mods, 0)
        };
        if let Some(state) = self.passive_runtime.states.get_mut(&owner) {
            state.stat_buff = id;
        }
    }
    /// D18 〔补机制〕: the passive skill's prefab ActiveBuffAbility `_buffs`,
    /// bound like any prefab Buff (component::bind_buff over the skill
    /// blackboard) and added to the owner. skchr_gravel_1: `gravel_s_1`
    /// (lifeTimeType 1, duration 6, triggerInterval 1, triggerLifeType 2)
    /// -> template def_atten: ON_BUFF_TRIGGER ->
    /// RemainingRatioToAttributeModifier (DEF, MULTIPLIER), i.e. once per
    /// second DEF x (1 + def * remaining / life). PC rule-spec c1-gravel
    /// (20261116-185711): buff_start gravel_s_1 lifeTime 6 at 61, DEF 582
    /// at 90, 519.49 at 120, 260.82 at 240, skill_end 241.
    fn passive_native_buffs(&mut self, owner: Uid) -> Result<Vec<u32>, String> {
        let state = self.skill_state(owner).ok_or("skill state missing")?;
        let def = self.ops[state.def as usize].skill.as_ref().ok_or("skill def missing")?;
        let prefab = def.prefab_id.clone().ok_or("skill prefab id missing")?;
        let pairs = crate::active_buff_lifetime::board(def.native_blackboard.as_ref().map_err(|e| e.clone())?)?;
        let input = crate::opskill::active_buff_cast_asset(&prefab)?.ok_or("skill prefab is not an ActiveBuffAbility")?;
        let list = input.buffs.as_array().ok_or("ActiveBuffAbility _buffs is not a list")?.clone();
        let bb = |k: &str| pairs.iter().find(|p| p.key.eq_ignore_ascii_case(k)).map(|p| p.value as f64);
        let mut bound = Vec::new();
        for raw in &list {
            if let Some(cb) = crate::component::bind_buff(&crate::prefab::buff_of(raw), &bb, false, true)? {
                bound.push(cb);
            }
        }
        let mut ids = Vec::new();
        for cb in &bound {
            let spec = crate::systems::components::spec_of(cb, SourceKind::Skill, &mut self.programs);
            if let Some(g) = &spec.graph {
                self.graph_ev_mask |= g.ev_mask();
            }
            let spec = self.buffs.register(spec);
            self.has_programs = !self.programs.is_empty();
            if let Some(id) = self.add_buff(spec, owner, Some(owner)) {
                ids.push(id);
            }
        }
        Ok(ids)
    }
    pub(crate) fn passive_on_deploy(&mut self, owner: Uid) {
        self.small_a_deploy(owner);
        self.small_b_deploy(owner);
        self.passive_talent_deploy(owner);
        self.misc_talent_deploy(owner);
        self.small_c_deploy(owner);
        self.global_talent_deploy(owner);
        // The predecessor may carry an active skill; track every squad deployment.
        let ti = self.world.op[owner as usize].as_ref().unwrap().template as usize;
        let previous = self.passive_runtime.last_faction;
        self.passive_runtime.last_faction = self
            .passive_runtime
            .factions
            .get(&ti)
            .copied()
            .unwrap_or(false);
        let Some(plan) = self.passive_plan(owner) else {
            return;
        };
        let u = owner as usize;
        let start = self.play_time;
        let end = plan.duration.map(|d| start + d);
        let stacks = if plan.kind == Kind::AttackStacks {
            plan.v("times").floor_int().max(0) as u32
        } else if matches!(plan.kind, Kind::CoinHeal | Kind::CoinBomb) {
            0
        } else {
            1
        };
        self.passive_runtime.states.insert(
            owner,
            State {
                plan: plan.clone(),
                start,
                end,
                held: vec![],
                stacks,
                coins: plan
                    .talent
                    .get("sp")
                    .copied()
                    .unwrap_or(Fp::ZERO)
                    .floor_int()
                    .max(0) as u32,
                trait_next: start
                    + plan
                        .trait_board
                        .get("interval")
                        .copied()
                        .unwrap_or(Fp::from_int(3)),
                shields: plan.v("times").floor_int().max(0) as u32,
                substitute_until: None,
                next: start + Fp::ONE,
                marks: BTreeMap::new(),
                combo: (None, 0),
                range: self.world.op[u].as_ref().unwrap().range_bits.clone(),
                barrier: Fp::ZERO,
                barrier_decay: Fp::ZERO,
                stat_buff: None,
            },
        );
        // [STUB AppearSkill talent window] Deployment skills use the same
        // start/end talent lifecycle as ordinary SP-driven skills.
        self.passive_talent_start(owner);
        self.equipment_attack_skill_start(owner);
        self.passive_stat_refresh(owner, Fp::from_int(stacks as i64));
        if plan.kind == Kind::DecayDefense {
            match self.passive_native_buffs(owner) {
                Ok(ids) => {
                    let s = self.passive_runtime.states.get_mut(&owner).unwrap();
                    s.held.extend(ids.into_iter().map(|id| (owner, id)));
                }
                Err(why) => self.refuse(crate::backend::Mech::Component, format!("passive ActiveBuffAbility buffs: {why}")),
            }
        }
        if !self.passive_special_deploy(owner, &plan, previous) {
            return;
        }
        if plan.kind == Kind::LoseCurrentHp {
            self.world.hp[u] = self.world.hp[u].mul(Fp::ONE - plan.v("hp_ratio"));
        }
        if plan.kind == Kind::LoseMaxHp {
            self.world.hp[u] = (self.world.hp[u]
                - self.world.stats[u]
                    .max_hp
                    .mul(plan.v("morgan_s_2.hp_ratio")))
            .max(Fp::ZERO);
            if self.world.hp[u] <= Fp::ZERO {
                self.kill(owner, None);
                return;
            }
        }
        if matches!(
            plan.kind,
            Kind::DecayBarrier | Kind::PhysicalBarrier | Kind::LoseMaxHp
        ) {
            let amount = self.world.stats[u].max_hp.mul(plan.v("hp_ratio"));
            let life = if plan.kind == Kind::LoseMaxHp {
                plan.v("shield_duration")
            } else {
                plan.duration.unwrap()
            };
            let dtype = (plan.kind == Kind::PhysicalBarrier).then_some(DamageType::Physical);
            self.grant_healing_shield(owner, owner, amount, amount, life, dtype);
            let s = self.passive_runtime.states.get_mut(&owner).unwrap();
            s.barrier = amount;
            if plan.kind != Kind::PhysicalBarrier {
                s.barrier_decay = amount.div(life);
            }
        }
        self.passive_appear(owner, &plan);
        if plan.kind == Kind::Camouflage {
            if let Some(id) = self.passive_buff(owner, owner, "healing_camouflage", None, vec![], 0)
            {
                self.passive_runtime
                    .states
                    .get_mut(&owner)
                    .unwrap()
                    .held
                    .push((owner, id));
            }
        }
    }
    pub(crate) fn passive_cleanup(&mut self, owner: Uid) {
        if let Some(state) = self.passive_runtime.states.remove(&owner) {
            if self.world.alive[owner as usize] && !self.finishing_units.contains(&owner) {
                self.passive_talent_finish(owner, "duration_end");
            }
            self.equipment_attack_skill_finish(owner);
            if self.world.alive[owner as usize] && !self.small_b_departed(owner) {self.passive_runtime.recast.insert(owner,state.clone());}
            if state.plan.kind == Kind::Sentinel {
                let ti = self.world.op[owner as usize].as_ref().unwrap().template as usize;
                self.passive_runtime
                    .sentinels
                    .insert(ti, (owner, self.world.pos[owner as usize]));
            }
            if let Some(op) = self.world.op[owner as usize].as_mut() {
                op.range_bits = state.range;
            }
            if state.plan.kind == Kind::HealBoost {
                let ti = self.world.op[owner as usize].as_ref().unwrap().template as usize;
                self.world.attack[owner as usize]
                    .as_mut()
                    .unwrap()
                    .damage_type = self.ops[ti].damage_type;
            }
            if matches!(state.plan.kind, Kind::Flying | Kind::FlyingDouble) {
                self.change_motion_mode(owner, 0, true);
            }
            if let Some(id) = state.stat_buff {
                self.remove_buff(id, "passive_end");
            }
            for (_, id) in state.held {
                self.remove_buff(id, "passive_end");
            }
            if state.barrier > Fp::ZERO {
                self.clear_healing_shield(owner);
            }
        }
        let devices = std::mem::take(&mut self.passive_runtime.devices);
        for device in devices {
            if device.host == owner || device.target == owner {
                self.passive_remove_device(device);
            } else {
                self.passive_runtime.devices.push(device);
            }
        }
        // Applied DoTs retain their stated lifetime when their source leaves.
    }
    pub(crate) fn tick_passive(&mut self) {
        self.passive_tick_special();
        for owner in self
            .passive_runtime
            .states
            .keys()
            .copied()
            .collect::<Vec<_>>()
        {
            let s = self.passive_runtime.states[&owner].clone();
            if !self.world.alive[owner as usize] {
                self.passive_cleanup(owner);
                continue;
            }
            if s.end.is_some_and(|end| self.play_time >= end) {
                if matches!(s.plan.kind, Kind::SleepBurst | Kind::SmokeBurst) {
                    self.passive_end_burst(owner, &s.plan);
                }
                if s.plan.kind == Kind::Slotless {
                    self.withdraw_node(owner, false, true, true);
                } else {
                    self.passive_cleanup(owner);
                }
                continue;
            }
            self.passive_periodic(owner, &s);
            if s.barrier_decay > Fp::ZERO && self.play_time > s.start {
                let amount = (self.healing_shield_amount(owner).unwrap_or(Fp::ZERO)
                    - s.barrier_decay.mul(self.dt))
                .max(Fp::ZERO);
                self.clear_healing_shield(owner);
                if amount > Fp::ZERO {
                    self.grant_healing_shield(
                        owner,
                        owner,
                        amount,
                        amount,
                        self.dt + Fp::ONE,
                        None,
                    );
                }
            }
        }
        self.passive_runtime.processing = true;
        for key in self
            .passive_runtime
            .dots
            .keys()
            .copied()
            .collect::<Vec<_>>()
        {
            let dot = self.passive_runtime.dots.get_mut(&key).unwrap();
            if self.play_time >= dot.next && dot.next <= dot.end {
                let (source, target, amount) = (dot.source, dot.target, dot.amount);
                dot.next += Fp::ONE;
                if self.world.alive[target as usize] {
                    self.deal_damage(
                        source,
                        target,
                        amount,
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
            if self
                .passive_runtime
                .dots
                .get(&key)
                .is_some_and(|d| d.next > d.end || !self.world.alive[d.target as usize])
            {
                self.passive_runtime.dots.remove(&key);
            }
        }
        self.passive_runtime.processing = false;
    }
    pub(crate) fn passive_evade(&mut self, target: Uid, dtype: DamageType) -> bool {
        let Some(s) = self.passive_runtime.states.get(&target) else {
            return false;
        };
        let eligible = matches!(
            s.plan.kind,
            Kind::Evade | Kind::PhysicalBarrier | Kind::CritEvade | Kind::Flying
        );
        let magic = s.plan.kind == Kind::Evade && s.plan.values.contains_key("atk");
        if !eligible || !(dtype == DamageType::Physical || (magic && dtype == DamageType::Magical))
        {
            return false;
        }
        let prob = s.plan.v("prob");
        self.roll(prob)
    }
    /// "第一天赋触发概率提升至X": while this passive skill runs, its own
    /// attack@prob roll replaces the first talent's roll (one roll per attack).
    pub(crate) fn passive_overrides_first_talent_prob(&self, owner: Uid) -> bool {
        self.passive_runtime.states.get(&owner).is_some_and(|s| s.plan.kind == Kind::CritEvade)
    }
    pub(crate) fn passive_attack_values(
        &mut self,
        owner: Uid,
        target: Uid,
        scale: Fp,
        dtype: DamageType,
    ) -> (Fp, DamageType, u32) {
        let Some(s) = self.passive_runtime.states.get(&owner).cloned() else {
            return (scale, dtype, 1);
        };
        let p = &s.plan;
        match p.kind {
            Kind::LoseCurrentHp => (scale, DamageType::Magical, 1),
            Kind::MagicDouble => (scale, DamageType::Magical, 2),
            Kind::TalentDouble => (scale, dtype, 2),
            Kind::CritEvade if self.equipment_wave48_a_owns_double(owner) => (scale,dtype,1),
            Kind::CritEvade => (
                scale,
                dtype,
                if self.roll(p.v("attack@prob")) { 2 } else { 1 },
            ),
            Kind::TripleAttack => {
                let st = self.passive_runtime.states.get_mut(&owner).unwrap();
                if st.combo.0 == Some(target) {
                    st.combo.1 += 1;
                } else {
                    st.combo = (Some(target), 1);
                }
                (scale, dtype, if st.combo.1 % 3 == 0 { 6 } else { 2 })
            }
            Kind::LoseMaxHp => (scale.mul(p.v("attack@atk_scale")), dtype, 1),
            Kind::MissingHp => {
                let missing = Fp::ONE
                    - self.world.hp[target as usize].div(self.world.stats[target as usize].max_hp);
                let count = (missing + Fp::from_data(0.0000001))
                    .div(p.v("hp_ratio_drop"))
                    .floor_int();
                (
                    scale.mul(Fp::ONE + p.v("atk_scale_up").mul(Fp::from_int(count))),
                    dtype,
                    1,
                )
            }
            _ => (scale, dtype, 1),
        }
    }
    pub(crate) fn passive_attack_targets(&self, owner: Uid, targets: &mut Vec<Uid>) {
        if self
            .passive_runtime
            .states
            .get(&owner)
            .is_some_and(|s| s.plan.kind == Kind::FlyingDouble)
        {
            *targets = self
                .multi_target_enemies(owner, false)
                .into_iter()
                .take(2)
                .collect();
        }
        if self
            .passive_runtime
            .states
            .get(&owner)
            .is_some_and(|s| s.plan.kind == Kind::AllBlocked)
        {
            *targets = self.live_hostiles().iter()
                .copied()
                .filter(|&e| {
                    self.world.alive[e as usize] && self.world.blocked_by[e as usize] == Some(owner)
                })
                .collect();
        }
    }
    pub(crate) fn passive_after_spell(&mut self, owner: Uid) {
        self.shadow54_after_spell(owner);
        self.passive_talent_spell(owner);
        self.global_talent_spell(owner);
        let Some(s) = self.passive_runtime.states.get_mut(&owner) else {
            return;
        };
        if s.plan.kind == Kind::CostAttack {
            let amount = s.plan.v("cost");
            self.passive_gain_cost(owner, amount);
            return;
        }
        if s.plan.kind == Kind::AttackStacks && s.stacks > 0 {
            s.stacks -= 1;
            let stacks = s.stacks;
            self.passive_stat_refresh(owner, Fp::from_int(stacks as i64));
        }
    }
    pub(crate) fn passive_after_damage(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        dtype: DamageType,
    ) {
        self.passive_runtime
            .last_damage
            .insert(target, self.play_time);
        let mut devices = std::mem::take(&mut self.passive_runtime.devices);
        for d in &mut devices {
            if d.target == target {
                self.passive_update_device_buff(d);
            }
        }
        self.passive_runtime.devices = devices;
        if self.passive_runtime.processing {
            return;
        }
        self.passive_runtime.processing = true;
        if let Some(source) = source {
            if let Some(s) = self.passive_runtime.states.get(&source).cloned() {
                if s.plan.kind == Kind::Sentinel {
                    self.passive_gain_cost(source, s.plan.v("cost"));
                }
                let p = &s.plan;
                match p.kind {
                    Kind::Poison | Kind::SilenceDot => {
                        let (amount, duration) = if p.kind == Kind::Poison {
                            (p.v("attack@poison_damage"), p.v("attack@duration"))
                        } else {
                            (
                                p.v("attack@texas2_s_1[dot].dot_damage"),
                                p.v("attack@texas2_s_1[dot].duration"),
                            )
                        };
                        let key = (source, target);
                        let next = self
                            .passive_runtime
                            .dots
                            .get(&key)
                            .map_or(self.play_time + Fp::ONE, |d| d.next);
                        self.passive_runtime.dots.insert(
                            key,
                            Dot {
                                source,
                                target,
                                end: self.play_time + duration,
                                next,
                                amount,
                            },
                        );
                        if p.kind == Kind::SilenceDot {
                            self.literal_cc_status(
                                source,
                                target,
                                "silence",
                                p.v("attack@silence"),
                            );
                        }
                    }
                    Kind::Slow => {
                        self.passive_buff(
                            source,
                            target,
                            "passive_slow",
                            Some(p.v("duration")),
                            vec![(Attr::MoveSpeed, FormulaItem::Multiplier, p.v("move_speed"))],
                            0,
                        );
                    }
                    Kind::AttackDebuff => {
                        self.passive_buff(
                            source,
                            target,
                            "passive_attack_debuff",
                            Some(p.v("attack@waaifu_s_1[debuff].duration")),
                            vec![(
                                Attr::Atk,
                                FormulaItem::Multiplier,
                                p.v("attack@waaifu_s_1[debuff].atk"),
                            )],
                            0,
                        );
                    }
                    _ => {}
                }
            }
            if let Some(s) = self
                .passive_runtime
                .states
                .get(&target)
                .cloned()
                .filter(|s| s.plan.kind == Kind::Reflect)
            {
                if self.world.alive[source as usize]
                    && matches!(dtype, DamageType::Physical | DamageType::Magical)
                {
                    self.deal_damage(
                        target,
                        source,
                        self.world.stats[target as usize]
                            .atk
                            .mul(s.plan.v("atk_scale")),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
        }
        self.passive_runtime.processing = false;
    }
}

impl<S:crate::event::Sink> Battle<S>{
    pub(crate) fn passive_token_appear(&mut self,t:crate::world::Uid){
        let previous=self.passive_runtime.last_faction;self.passive_on_deploy(t);self.passive_runtime.last_faction=previous;
    }
}

impl<S:Sink> Battle<S>{
 pub(crate) fn passive_device_stock(&self,o:Uid)->Option<u32>{let ti=self.world.op.get(o as usize)?.as_ref()?.template as usize;self.passive_runtime.device_stock.get(&ti).copied()}
 /// [STUB RechargeToken] Refill the same inventory consumed by the passive
 /// device producer; the ordinary card supplies its independent capacity.
 pub(crate) fn passive_gain_device(&mut self,o:Uid,n:u32)->Result<u32,String>{
  let ti=self.world.op.get(o as usize).and_then(Option::as_ref).ok_or("passive device owner missing")?.template as usize;
  let max=self.ops[ti].skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.passive.as_ref()).and_then(|p|p.talent.get("device_stock_cap")).copied().ok_or("passive device card capacity source missing")?.floor_int();
  let max=u32::try_from(max).map_err(|_|"passive device card capacity invalid")?;
  let stock=self.passive_runtime.device_stock.get_mut(&ti).ok_or("passive device inventory missing")?;
  let gained=n.min(max.saturating_sub(*stock));*stock+=gained;Ok(gained)
 }
}

// [STUB PassiveBuffAbility] Recast the already-bound passive ability, including
// its appear action and fresh lifetime, without replaying unit-deployment effects.
impl<S:Sink> Battle<S>{
 pub(crate) fn literal_passive_attack_stacks(&self,o:Uid)->u32 {self.passive_runtime.states.get(&o).filter(|s|s.plan.kind==Kind::AttackStacks).map_or(0,|s|s.stacks)}
 pub(crate) fn literal_passive_window(&self,o:Uid)->bool{self.passive_runtime.states.get(&o).is_some_and(|s|s.end.is_none_or(|end|self.play_time<end))}
 // [STUB PassiveBuffAbility] Shared Merchant payment reaction; the trait owns the sole payment clock.
 pub(crate) fn passive_merchant_paid(&mut self,o:Uid){
     let Some(p)=self.passive_runtime.states.get(&o).map(|s|s.plan.clone())else{return;};
     if !matches!(p.kind,Kind::CoinHeal|Kind::CoinBomb){return;}
     let cap=self.equipment_mode_coin_capacity(o,p.v("sp").floor_int() as u32);
     let base_cap=p.talent.get("max_stack_cnt").copied().unwrap_or(Fp::ZERO).floor_int() as u32;
     let (inc,stack_cap,extra)=match self.equipment_mode_coin_terms(o,1,base_cap){Ok(v)=>v,Err(e)=>{self.refuse(crate::backend::Mech::OperatorTalent,e);return;}};
     let coins=p.talent.get("trait_sp").copied().unwrap_or(Fp::ONE).floor_int() as u32;
     let state=self.passive_runtime.states.get_mut(&o).unwrap();
     state.coins=state.coins.saturating_add(coins).saturating_add(extra).min(cap);
     state.stacks=state.stacks.saturating_add(inc).min(stack_cap);
     let stacks=state.stacks;
     self.passive_stat_refresh(o,Fp::from_int(stacks as i64));
 }
 pub(crate) fn literal_passive_coins(&self,o:Uid)->Option<u32>{self.passive_runtime.states.get(&o).filter(|s|matches!(s.plan.kind,Kind::CoinHeal|Kind::CoinBomb)).map(|s|s.coins)}
 pub(crate) fn literal_passive_recast(&mut self,o:Uid)->bool{
  let Some(mut st)=self.passive_runtime.states.get(&o).cloned().or_else(||self.passive_runtime.recast.remove(&o))else{return false;};
  self.passive_cleanup(o);st.start=self.play_time;st.end=st.plan.duration.map(|d|self.play_time+d);st.next=self.play_time+Fp::ONE;st.held.clear();st.stat_buff=None;let plan=st.plan.clone();self.passive_runtime.states.insert(o,st);self.passive_talent_start(o);self.passive_stat_refresh(o,Fp::ZERO);self.passive_appear(o,&plan);true
 }
}

#[cfg(all(test, feature = "repo-tests"))]
mod native_input_tests {
    #[test]
    fn authored_flags_and_unknown_input_follow_ordinary_buff_queries() {
        let (mut b, o) = crate::c21_tests::battle_with_enemy().unwrap();
        for (flags, mask) in [(0, 0),
            (crate::buff::ABN_DISARMED, 1i64<<11),
            (crate::buff::ABN_INVISIBLE | crate::buff::ABN_DISARMED, (1i64<<9)|(1i64<<11))] {
            let id = b.passive_buff(o, o, "native_input", None, vec![], flags).unwrap();
            assert_eq!(b.buffs.spec_of(id).native_abnormal_flags, Ok(mask));
            for bit in 0..46 {
                if mask & (1i64 << bit) != 0 {
                    assert!(b.native_buff_any_flag(o, &[bit]).unwrap());
                }
            }
            b.remove_buff(id, "native_input_end");
        }
        let flags = u32::MAX;
        let id = b.passive_buff(o, o, "native_input", None, vec![], flags).unwrap();
        assert!(b.buffs.spec_of(id).native_abnormal_flags.is_err());
        assert!(b.native_buff_any_flag(o, &[0]).unwrap_err().contains("unauthored native abnormal input"));
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod robot_occupancy_tests {
    use crate::{battle::Battle, event::NullSink, snapshot::{Direction, Snapshot}};
    use serde_json::json;

    // TEXT char_285_medic2 「恢复友方单位生命，且不受部署数量限制，但再部署时间极长」:
    // Character._occupiedRemainingCharacterCnt=0 (getter ab1590)
    // keeps the deploy count unchanged; respawnTime 200 is data.
    #[test]
    fn robot_medic_heals_and_does_not_take_a_deploy_slot() {
        let data = crate::c10e_tests::data().expect("pinned gamedata");
        let mut snap: Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        snap.squad = vec![
            serde_json::from_value(json!({"charId":"char_285_medic2","evolvePhase":0,"level":30,"mainSkillLvl":1,"skillIndex":0})).unwrap(),
            serde_json::from_value(json!({"charId":"char_123_fang","evolvePhase":0,"level":30,"mainSkillLvl":1,"skillIndex":0})).unwrap(),
        ];
        snap.deploy_script.clear(); snap.skill_script.clear(); snap.max_ticks = 2000;
        let mut b = Battle::new(data, &snap, NullSink, true).unwrap();
        assert!(!b.refused.iter().any(|(m,_)|*m==crate::backend::Mech::MedicHealOther), "{:?}", b.refused);
        assert!(b.ops[0].refusals.is_empty(), "{:?}", b.ops[0].refusals);
        assert!(!b.passive_uses_slot(0), "robot authored _occupiedRemainingCharacterCnt=0");
        assert!(b.passive_uses_slot(1), "ordinary operator authored 1");
        b.level.options.character_limit = 1;
        let fang = b.deploy_squad_unit(1, crate::data::Cell{row:1,col:4}, Direction::Left, 0);
        assert_eq!(b.deployed, 1);
        let medic = b.deploy_squad_unit(0, crate::data::Cell{row:1,col:6}, Direction::Left, 0);
        assert_eq!(b.deployed, 1, "the robot is not charged against the limit");
        let max = b.world.stats[fang as usize].max_hp;
        let atk = b.world.stats[medic as usize].atk;
        b.world.hp[fang as usize] = max - atk.mul(crate::fp::Fp::from_data(3.0));
        let before = b.world.hp[fang as usize];
        let mut healed = None;
        for _ in 0..600 {
            b.tick();
            if b.world.hp[fang as usize] > before { healed = Some(b.world.hp[fang as usize] - before); break; }
        }
        assert_eq!(healed, Some(atk), "first heal restores the medic's ATK to the injured ally");
    }
}
