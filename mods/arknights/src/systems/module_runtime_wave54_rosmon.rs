//! [STUB rosmon_e_003_summon/rosmon_e_003_token] Ordinary token entities,
//! attack events, seeded selection and nonstacking area attribute buffs.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    crowd_summons::{Kind as SK, Plan as SP},
    data::{Cell, DamageType, GameData},
    equipment_talent_hosts::Kind as H,
    equipment_token_hosts::Effect as E,
    event::Sink,
    fp::Fp,
    module_runtime_wave54_rosmon::{Kind as K, Token},
    snapshot::Snapshot,
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone)]
struct Profile {
    life: Fp,
    stun: Fp,
    def: Fp,
    cap: usize,
}
#[derive(Default)]
pub(super) struct Runtime {
    profiles: BTreeMap<usize, Profile>,
    tokens: BTreeMap<Uid, (Uid, Option<Token>)>,
    pairs: BTreeMap<Uid, (Uid, Fp)>,
    held: BTreeMap<(Uid, Uid, u8), u32>,
}
impl<S: Sink> Battle<S> {
    fn rosmon54_plans(&self, o: Uid) -> Vec<K> {
        self.world.op[o as usize]
            .as_ref()
            .map(|o| {
                self.ops[o.template as usize]
                    .equipment_talent_hosts
                    .iter()
                    .filter_map(|p| {
                        if let H::Wave54Rosmon(k) = &p.kind {
                            Some(k.clone())
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    pub(crate) fn init_rosmon54(&mut self, data: &GameData, snap: &Snapshot) {
        for (ti, sc) in snap.squad.iter().enumerate() {
            let token = self.ops[ti].equipment_talent_hosts.iter().find_map(|p| {
                if let H::Wave54Rosmon(K::Summon {
                    token,
                    enabled: true,
                    ..
                }) = &p.kind
                {
                    Some(token.clone())
                } else {
                    None
                }
            });
            let Some(token) = token else {
                continue;
            };
            let result = (|| -> Result<Profile, String> {
                let raw = data.equipment_token_in_map(
                    &token,
                    sc,
                    Some(&self.game_tag),
                    self.level.rune_map_data.as_ref(),
                )?;
                let mut board = BTreeMap::new();
                for t in raw["talents"].as_array().into_iter().flatten() {
                    if let Some(c) = crate::optalent::active_candidate(
                        t,
                        sc.evolve_phase as i64,
                        sc.level,
                        sc.potential_rank,
                    ) {
                        board.extend(crate::skill::blackboard(&c["blackboard"]));
                    }
                }
                let life = board
                    .get("duration")
                    .copied()
                    .filter(|v| v.is_finite() && *v > 0.)
                    .ok_or("equipment token duration missing")?;
                let def = board
                    .get("def")
                    .copied()
                    .filter(|v| v.is_finite())
                    .ok_or("equipment token blocked defense missing")?;
                let skills = raw["skills"]
                    .as_array()
                    .ok_or("equipment token skills missing")?;
                let id = skills
                    .get(sc.skill_index)
                    .and_then(|s| s["skillId"].as_str())
                    .or_else(|| skills.iter().find_map(|s| s["skillId"].as_str()))
                    .ok_or("equipment token birth skill missing")?;
                let levels = data.skill_table[id]["levels"]
                    .as_array()
                    .ok_or("equipment token birth skill levels missing")?;
                let lv = levels
                    .get(
                        sc.main_skill_lvl
                            .saturating_sub(1)
                            .min(levels.len().saturating_sub(1)),
                    )
                    .ok_or("equipment token birth skill level missing")?;
                let stun = crate::skill::blackboard(&lv["blackboard"])
                    .get("stun")
                    .copied()
                    .filter(|v| v.is_finite() && *v > 0.)
                    .ok_or("equipment token birth stun missing")?;
                let phase = &raw["phases"][sc.evolve_phase.min(
                    raw["phases"]
                        .as_array()
                        .ok_or("equipment token phases missing")?
                        .len()
                        - 1,
                )];
                let cap = phase["attributesKeyFrames"]
                    .as_array()
                    .and_then(|f| f.last())
                    .and_then(|f| f["data"]["maxDeployCount"].as_u64())
                    .ok_or("equipment token deploy cap missing")?
                    as usize;
                Ok(Profile {
                    life: Fp::from_data(life),
                    def: Fp::from_data(def),
                    stun: Fp::from_data(stun),
                    cap,
                })
            })();
            match result {
                Ok(p) => {
                    self.equipment_talent_hosts_runtime
                        .rosmon54
                        .profiles
                        .insert(ti, p);
                }
                Err(e) => self.refuse(crate::backend::Mech::OperatorTalent, e),
            }
        }
    }
    fn rosmon54_mod(
        &mut self,
        key: (Uid, Uid, u8),
        mods: Vec<(Attr, F, Fp)>,
        wanted: &mut BTreeSet<(Uid, Uid, u8)>,
    ) {
        wanted.insert(key);
        if let Some(&b) = self.equipment_talent_hosts_runtime.rosmon54.held.get(&key) {
            if !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).mods == mods {
                return;
            }
            self.remove_buff(b, "module_equipment_refresh");
        }
        let id = self.buffs.register(BuffSpec::simple(
            format!("module_equipment:{}", key.2),
            SourceKind::Talent,
            None,
            mods,
        ));
        if let Some(b) = self.add_buff(id, key.1, Some(key.0)) {
            self.equipment_talent_hosts_runtime
                .rosmon54
                .held
                .insert(key, b);
        }
    }
    pub(crate) fn rosmon54_deploy(&mut self, o: Uid) {
        let Some(op) = self.world.op[o as usize].as_ref() else {
            return;
        };
        let ti = op.template as usize;
        for k in self.rosmon54_plans(o) {
            if let K::Summon { atk, .. } = k {
                let casters = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter(|&a| {
                        a != o
                            && self.world.alive[a as usize]
                            && !self.world.disappeared[a as usize]
                            && self.world.op[a as usize].as_ref().is_some_and(|p| {
                                self.ops[p.template as usize].profession == "CASTER"
                            })
                    })
                    .collect::<Vec<_>>();
                if !casters.is_empty() {
                    let ally = casters[self.roll_index(casters.len())];
                    self.equipment_talent_hosts_runtime
                        .rosmon54
                        .pairs
                        .insert(o, (ally, atk));
                }
            }
        }
        if !matches!(self.ops[ti].profession.as_str(), "SNIPER" | "CASTER") {
            self.rosmon54_tick();
            return;
        }
        let sources = self
            .live_ops
            .iter()
            .copied()
            .filter(|&s| self.world.alive[s as usize] && !self.world.disappeared[s as usize])
            .filter_map(|s| {
                self.rosmon54_plans(s)
                    .iter()
                    .any(|k| matches!(k, K::Summon { enabled: true, .. }))
                    .then_some(s)
            })
            .collect::<Vec<_>>();
        for source in sources {
            let sti = self.world.op[source as usize].as_ref().unwrap().template as usize;
            let Some(profile) = self
                .equipment_talent_hosts_runtime
                .rosmon54
                .profiles
                .get(&sti)
                .cloned()
            else {
                self.refuse(
                    crate::backend::Mech::OperatorTalent,
                    "module equipment token profile was not initialized".into(),
                );
                continue;
            };
            if self
                .live_ops
                .iter()
                .filter(|&&t| {
                    self.world.alive[t as usize]
                        && self.world.unit_meta[t as usize].token_host == Some(source)
                })
                .count()
                >= profile.cap
            {
                continue;
            }
            let Some(tti) = self.small_a_token_card(sti) else {
                self.refuse(
                    crate::backend::Mech::OperatorTalent,
                    "module equipment token stock missing".into(),
                );
                continue;
            };
            let mut choices = Vec::new();
            for (i, tile) in self.level.tiles.iter().enumerate() {
                let cell = Cell {
                    row: i as i32 / self.level.width,
                    col: i as i32 % self.level.width,
                };
                if tile.buildable & 1 == 0 || !tile.walkable() || self.op_at_cell[i].is_some() {
                    continue;
                }
                let bits = &self.world.op[o as usize].as_ref().unwrap().range_bits;
                if !bits
                    .get(i / 64)
                    .is_some_and(|b| b & (1u64 << (i % 64)) != 0)
                {
                    continue;
                }
                match crate::equipment_native_deck_misc::advanced_allows(&self.ops[tti], tile) {
                    Ok(true) => choices.push(cell),
                    Ok(false) => {}
                    Err(e) => {
                        self.refuse(crate::backend::Mech::SpecialTiles, e);
                        break;
                    }
                }
            }
            let mut legal = Vec::new();
            for c in choices {
                if !self.small_b_token_cell_allowed(source, c) {
                    continue;
                }
                match self.casting_rope_tile_deployable(c) {
                    Ok(true) => legal.push(c),
                    Ok(false) => {}
                    Err(e) => {
                        self.refuse(crate::backend::Mech::SpecialTiles, e);
                        break;
                    }
                }
            }
            // Description does not specify a tie order; use the battle RNG.
            if legal.is_empty() {
                continue;
            }
            let c = legal[self.roll_index(legal.len())];
            let direction = self.world.op[o as usize].as_ref().unwrap().range_dir;
            self.spawn_crowd_token(
                source,
                c,
                direction,
                &SP {
                    kind: SK::Equipment,
                    ..Default::default()
                },
                Some(self.play_time + profile.life),
            );
        }
        self.rosmon54_tick();
    }
    pub(crate) fn rosmon54_spell(&mut self, o: Uid, targets: &[Uid]) {
        for k in self.rosmon54_plans(o) {
            if let K::Attack {
                scale,
                enabled: true,
            } = k
            {
                let atk = self.world.stats[o as usize].atk.mul(scale);
                // The real first blast expands its area recipients once.
                // Delayed aftershock packets never call this spell observer.
                let contacts = self
                    .trait_combat_packets(o, targets)
                    .into_iter()
                    .map(|(t, _)| t)
                    .collect::<BTreeSet<_>>();
                for t in contacts {
                    if self.world.alive[t as usize] && self.world.enemy[t as usize].is_some() {
                        self.deal_damage(o, t, atk, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                    }
                }
            }
        }
    }
    pub(crate) fn rosmon54_upgraded_token(&self, t: Uid) -> bool {
        self.module_token_effects(t)
            .iter()
            .any(|e| matches!(e, E::Wave54Rosmon(Token { enabled: true, .. })))
    }
    pub(crate) fn rosmon54_managed_token(&self, t: Uid) -> bool {
        self.equipment_talent_hosts_runtime
            .rosmon54
            .tokens
            .contains_key(&t)
    }
    pub(crate) fn rosmon54_token_created(&mut self, host: Uid, t: Uid) {
        let upgrade = self.module_token_effects(t).into_iter().find_map(|e| {
            if let E::Wave54Rosmon(p) = e {
                p.enabled.then_some(p)
            } else {
                None
            }
        });
        let ti = self.world.op[host as usize].as_ref().unwrap().template as usize;
        let profile = self
            .equipment_talent_hosts_runtime
            .rosmon54
            .profiles
            .get(&ti)
            .cloned();
        if profile.is_none() && upgrade.is_none() {
            return;
        }
        if let Some(p) = &profile {
            if !self.set_crowd_token_end(t, Some(self.play_time + p.life)) {
                self.refuse(
                    crate::backend::Mech::OperatorTalent,
                    "module equipment token has no ordinary lifetime controller".into(),
                );
                return;
            }
        }
        if let Some(p) = &upgrade {
            let id = self.buffs.register(BuffSpec::simple(
                "module_equipment_passive",
                SourceKind::Talent,
                None,
                vec![
                    (Attr::MaxHp, F::Addition, p.hp),
                    (Attr::Def, F::Addition, p.own_defense),
                    (Attr::MagicResistance, F::Addition, p.own_resistance),
                ],
            ));
            if self.add_buff(id, t, Some(t)).is_some() {
                self.world.hp[t as usize] =
                    (self.world.hp[t as usize] + p.hp).min(self.world.stats[t as usize].max_hp);
            }
        }
        let stun = upgrade
            .as_ref()
            .map(|p| p.stun)
            .or_else(|| profile.as_ref().map(|p| p.stun));
        if let Some(stun) = stun {
            let c = World::cell_of(self.world.pos[t as usize]);
            for e in self.live_hostiles() {
                let ec = World::cell_of(self.world.pos[e as usize]);
                if self.world.alive[e as usize]
                    && self.changeable_motion_mode(e) == 0
                    && (ec.row - c.row).abs() <= 1
                    && (ec.col - c.col).abs() <= 1
                {
                    self.literal_cc_status(t, e, "stun", stun);
                }
            }
        }
        self.equipment_talent_hosts_runtime
            .rosmon54
            .tokens
            .insert(t, (host, upgrade));
        self.rosmon54_tick();
    }
    pub(crate) fn rosmon54_tick(&mut self) {
        if self
            .equipment_talent_hosts_runtime
            .rosmon54
            .tokens
            .is_empty()
            && self
                .equipment_talent_hosts_runtime
                .rosmon54
                .pairs
                .is_empty()
        {
            return;
        }
        let mut wanted = BTreeSet::new();
        for (o, (a, atk)) in self.equipment_talent_hosts_runtime.rosmon54.pairs.clone() {
            if self.world.alive[o as usize] && !self.world.disappeared[o as usize] {
                for t in [o, a] {
                    if self.world.alive[t as usize] && !self.world.disappeared[t as usize] {
                        self.rosmon54_mod(
                            (o, t, 0),
                            vec![(Attr::Atk, F::Multiplier, atk)],
                            &mut wanted,
                        );
                    }
                }
            }
        }
        let mut debuffs: BTreeMap<Uid, (Uid, Fp, Fp)> = BTreeMap::new();
        for (t, (host, p)) in self.equipment_talent_hosts_runtime.rosmon54.tokens.clone() {
            if !self.world.alive[t as usize] || self.world.disappeared[t as usize] {
                continue;
            }
            for e in self.live_hostiles() {
                if !self.world.alive[e as usize]
                    || self.world.disappeared[e as usize]
                    || self.changeable_motion_mode(e) != 0
                {
                    continue;
                }
                if let Some(p) = &p {
                    let c = World::cell_of(self.world.pos[t as usize]);
                    let ec = World::cell_of(self.world.pos[e as usize]);
                    if (ec.row - c.row).abs() <= 1 && (ec.col - c.col).abs() <= 1 {
                        debuffs
                            .entry(e)
                            .and_modify(|v| {
                                v.1 = v.1.min(p.defense);
                                v.2 = v.2.min(p.resistance);
                            })
                            .or_insert((t, p.defense, p.resistance));
                    }
                } else if self.world.blocked_by[e as usize] == Some(t) {
                    if let Some(profile) = self.world.op[host as usize].as_ref().and_then(|p| {
                        self.equipment_talent_hosts_runtime
                            .rosmon54
                            .profiles
                            .get(&(p.template as usize))
                    }) {
                        debuffs.entry(e).or_insert((t, profile.def, Fp::ZERO));
                    }
                }
            }
        }
        for (e, (s, def, res)) in debuffs {
            self.rosmon54_mod(
                (s, e, 1),
                vec![
                    (Attr::Def, F::Addition, def),
                    (Attr::MagicResistance, F::Addition, res),
                ],
                &mut wanted,
            );
        }
        let stale = self
            .equipment_talent_hosts_runtime
            .rosmon54
            .held
            .keys()
            .filter(|k| !wanted.contains(k))
            .copied()
            .collect::<Vec<_>>();
        for k in stale {
            if let Some(b) = self.equipment_talent_hosts_runtime.rosmon54.held.remove(&k) {
                self.remove_buff(b, "module_equipment_range_end");
            }
        }
        let world = &self.world;
        self.equipment_talent_hosts_runtime
            .rosmon54
            .tokens
            .retain(|&t, _| world.alive[t as usize] && !world.disappeared[t as usize]);
        self.equipment_talent_hosts_runtime
            .rosmon54
            .pairs
            .retain(|&o, _| world.alive[o as usize] && !world.disappeared[o as usize]);
    }
}
