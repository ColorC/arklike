//! [STUB RechargeToken] Real token cards/entities and table-driven supplementary clauses.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    data::{DamageType, GameData},
    event::Sink,
    fp::Fp,
    snapshot::{Direction, Snapshot},
    talent_passive_tokens::{Data, Role},
    world::{Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[derive(Default)]
pub(crate) struct Runtime {
    profiles: BTreeMap<usize, Data>,
    born: BTreeSet<usize>,
    remnants: BTreeSet<Uid>,
    units: BTreeMap<Uid, Token>,
    held: BTreeMap<(Uid, Uid, &'static str), u32>,
    pub(super) cards: Vec<(Uid, Fp)>,
}
struct Token {
    host: Uid,
    profile: Data,
    next: Fp,
}
impl<S: Sink> Battle<S> {
    pub(crate) fn init_passive_tokens(&mut self, data: &GameData, snap: &Snapshot) {
        for (i, sc) in snap.squad.iter().enumerate() {
            let owner_data=match data.equipment_character_in_map(sc,Some(&self.game_tag),self.level.rune_map_data.as_ref()) {
                Ok(c)=>c,Err(e)=>{self.refuse(crate::backend::Mech::CharPotentialTrustModule,e);continue;}
            };
            let c=&owner_data;
            for (ti, t) in c["talents"].as_array().into_iter().flatten().enumerate() {
                let Some(cand) = crate::optalent::active_candidate(
                    t,
                    sc.evolve_phase as i64,
                    sc.level,
                    sc.potential_rank,
                ) else {
                    continue;
                };
                let key = cand["prefabKey"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| (ti + 1).to_string());
                let Some(mut spec) = crate::opcomp::talent_objects(cand,&sc.char_id,&key)
                    .and_then(|o| crate::talent_passive_tokens::compile(cand, o).or_else(||crate::equipment_talent_hosts::decoy_token(cand,o)).or_else(||crate::talent_global_aura::token_spec(cand,o)).or_else(||crate::talent_small_b::token_spec(cand,o)).or_else(||crate::talent_small_c::token_spec(cand,o)))
                else {
                    continue;
                };
                match crate::talent_passive_tokens::bind(&mut spec, data, c, sc).and_then(|()|crate::talent_small_b::finish_token_binding(&mut spec)) {
                    Ok(()) => {
                        let p = spec.bound.expect("bound token");
                        self.passive_token_runtime.profiles.insert(i, p);
                    }
                    Err(e) => self.refuse(
                        crate::backend::Mech::OperatorTalent,
                        format!("{}: {e}", sc.char_id),
                    ),
                }
            }
        }
    }
    pub(crate) fn passive_token_profile(&self, owner: Uid) -> Option<&Data> {
        self.world.op.get(owner as usize)?.as_ref().and_then(|o| {
            self.passive_token_runtime
                .profiles
                .get(&(o.template as usize))
        })
    }
    pub(crate) fn passive_token_template(&self, i: usize) -> Option<&Data> {
        self.passive_token_runtime.profiles.get(&i)
    }
    pub(crate) fn passive_token_plan(&self, owner: Uid) -> Option<Arc<crate::crowd_summons::Plan>> {
        Some(self.passive_token_profile(owner)?.summon.clone())
    }
    pub(crate) fn passive_token_created(&mut self, host: Uid, t: Uid) {
        self.misc_token_created(host,t);
        self.small_b_deploy(t);
        let Some(p) = self.passive_token_profile(host).cloned() else {
            return;
        };
        let u = t as usize;
        // [STUB TacticalToken/PassiveBuffAbility] These tokens author their
        // initial blocking in the selected talent board, with raw blockCnt=0.
        // Apply the same ADDITION as the original token ability, including
        // refreshed tactical entities; wolf stock has its own count host.
        if matches!(p.role,Role::Tactical|Role::Copy){if let Some(&count)=p.board.get("block_cnt"){
            self.passive_token_mod(t,t,"passive_tactical_block",vec![(Attr::BlockCnt,FormulaItem::Addition,count)]);
            let capacity=self.world.attrs[u].get(Attr::BlockCnt).floor_int();
            self.world.blocker[u]=Some(crate::world::Blocker{capacity,used:0});
        }}
        if p.untargetable {
            self.world.state_abn[u] |= buff::ABN_TARGET_FREE;
            self.world.abnormal[u] |= buff::ABN_TARGET_FREE;
        }
        if p.role == Role::Decoy {
            self.passive_token_mod(
                t,
                t,
                "passive_token_taunt",
                vec![(Attr::TauntLevel, FormulaItem::Addition, p.taunt)],
            );
        }
        self.passive_token_runtime.units.insert(
            t,
            Token {
                host,
                profile: p,
                next: self.play_time + Fp::ONE,
            },
        );
        if self.passive_token_runtime.units[&t].profile.role == Role::Shadow {
            self.passive_token_appear(t);
        }
        self.shadow54_token_born(host,t);
    }
    fn passive_token_mod(
        &mut self,
        s: Uid,
        t: Uid,
        key: &'static str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) {
        if let Some(&b) = self.passive_token_runtime.held.get(&(s, t, key)) {
            if !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).mods == mods {
                return;
            }
            self.remove_buff(b, "passive_token_refresh");
        }
        let spec = self
            .buffs
            .register(BuffSpec::simple(key, SourceKind::Talent, None, mods));
        if let Some(b) = self.add_buff(spec, t, Some(s)) {
            self.passive_token_runtime.held.insert((s, t, key), b);
        }
    }
    pub(crate) fn passive_token_owner_born(&mut self, o: Uid) {
        let Some(p) = self.passive_token_profile(o).cloned() else {
            return;
        };
        // The initial stock is initialized once with the battle's cards. Refresh
        // variants replace remaining stock on subsequent real deployments.
        let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
        if !self.passive_token_runtime.born.insert(ti) {
            if p.refresh {
                self.literal_summon_stock_config(o, p.initial, p.max, p.cap);
            } else {
                self.summon_gain(o, p.initial);
            }
        }
        if let Some(count) = p.host.get("attack@max_cnt") {
            let count = count.floor_int().max(0) as usize;
            let plan = self.passive_token_plan(o).unwrap();
            let actual = self.ops[self.world.op[o as usize].as_ref().unwrap().template as usize]
                .skill
                .as_ref()
                .and_then(|s| s.prefab.as_ref())
                .and_then(|p| p.summons.clone())
                .unwrap_or(plan);
            let dir = self.world.op[o as usize].as_ref().unwrap().range_dir;
            for cell in self.summon_free_cells(o, count) {
                self.spawn_crowd_token(o, cell, dir, &actual, None);
            }
        }
    }
    pub(crate) fn passive_token_no_attack(&self, t: Uid) -> bool {
        self.passive_token_runtime
            .units
            .get(&t)
            .is_some_and(|s| s.profile.no_attack)
    }
    pub(crate) fn passive_token_evade(&mut self, t: Uid, dtype: DamageType) -> bool {
        let Some(p) = self
            .passive_token_runtime
            .units
            .get(&t)
            .filter(|s| s.profile.role == Role::Decoy && dtype == DamageType::Physical)
            .map(|s| s.profile.clone())
        else {
            return false;
        };
        self.roll(p.board["prob"])
    }
    pub(crate) fn passive_token_range(&self, owner: Uid, target: Uid) -> bool {
        let cell = World::cell_of(self.world.pos[target as usize]);
        if cell.row < 0
            || cell.col < 0
            || cell.row >= self.level.height
            || cell.col >= self.level.width
        {
            return false;
        }
        let bit = (cell.row * self.level.width + cell.col) as usize;
        self.passive_token_runtime.units.iter().any(|(&t, s)| {
            s.host == owner
                && matches!(s.profile.role, Role::Sea | Role::Scout)
                && self.world.alive[t as usize]
                && self.world.op[t as usize].as_ref().is_some_and(|o| {
                    o.range_bits
                        .get(bit / 64)
                        .is_some_and(|w| w & (1u64 << (bit % 64)) != 0)
                })
        })
    }
    pub(crate) fn passive_token_damage_scale(
        &self,
        source: Option<Uid>,
        target: Uid,
        dtype: DamageType,
    ) -> Fp {
        let Some(owner) = source else {
            return Fp::ONE;
        };
        let Some(p) = self
            .passive_token_profile(owner)
            .filter(|p| p.role == Role::Scout && dtype == DamageType::Physical)
        else {
            return Fp::ONE;
        };
        if self.passive_token_range(owner, target) {
            Fp::ONE + p.host["damage_scale"]
        } else {
            Fp::ONE
        }
    }
    pub(crate) fn passive_token_after_hit(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        normal: bool,
    ) {
        let Some(t) = source else {
            return;
        };
        let Some(p) = self
            .passive_token_runtime
            .units
            .get(&t)
            .map(|s| s.profile.clone())
        else {
            return;
        };
        if normal && p.role == Role::Cannon {
            self.literal_cc_shift(t, target, Fp::ONE, false);
        }
    }
    pub(crate) fn passive_token_respawn(&self, host: Uid) -> Option<Fp> {
        self.passive_token_profile(host)?.auto
    }
    pub(crate) fn passive_token_wolf_plan(
        &self,
        host: Uid,
    ) -> Option<crate::prefab_active_tv_tokens::Plan> {
        let p = self
            .passive_token_profile(host)
            .filter(|p| p.role == Role::Wolf)?;
        Some(crate::prefab_active_tv_tokens::Plan {
            kind: crate::prefab_active_tv_tokens::Kind::WolfCooperation,
            values: BTreeMap::new(),
            duration: Fp::ZERO,
            max_tokens: 1,
            wolf_interval: p.board["interval"],
            penetration: p
                .board
                .get("def_penetrate_fixed")
                .copied()
                .unwrap_or(Fp::ZERO),
        })
    }
    /// Player selection of a ready card; no attributes or card choice are invented.
    pub fn copy_token_from_card(&mut self, token: Uid, char_id: &str) -> Result<(), String> {
        let p = self
            .passive_token_runtime
            .units
            .get(&token)
            .filter(|s| s.profile.role == Role::Copy)
            .ok_or("not a copy token")?
            .profile
            .clone();
        let i = (0..self.n_squad)
            .find(|&i| self.ops[i].char_id == char_id && self.cards[i].on_field.is_none())
            .ok_or("copy target is not an undeployed card")?;
        let source = self.ops[i].clone();
        let ratio = p.board["scale"];
        let u = token as usize;
        if let Some(buff)=self.passive_token_runtime.held.remove(&(token,token,"passive_tactical_block")){self.remove_buff(buff,"copy_replaces_initial_blocking");}
        let pre = self.world.attrs[u];
        for (a, v, scaled) in [
            (Attr::MaxHp, source.max_hp, true),
            (Attr::Atk, source.atk, true),
            (Attr::Def, source.def, true),
            (Attr::MagicResistance, source.res, true),
            (Attr::BaseAttackTime, source.base_attack_time, false),
            (Attr::AttackSpeed, source.attack_speed, false),
            (Attr::BlockCnt, Fp::from_int(source.block_cnt), false),
        ] {
            self.world.attrs[u].raw[a.idx()] = if scaled { v.mul(ratio) } else { v };
        }
        self.recompute_attrs(token, &pre);
        self.world.hp[u] = self.world.stats[u].max_hp;
        self.world.attack[u].as_mut().unwrap().damage_type =
            if source.damage_type == DamageType::Heal {
                DamageType::Magical
            } else {
                source.damage_type
            };
        let index = self.world.op[u].as_ref().unwrap().template as usize;
        self.ops[index].range = source.range.clone();
        self.ops[index].damage_type = self.world.attack[u].unwrap().damage_type;
        self.ops[index].melee = source.melee;
        self.world.op[u].as_mut().unwrap().melee = source.melee;
        self.rebuild_range(token);
        self.world.blocker[u] = Some(crate::world::Blocker {
            capacity: source.block_cnt,
            used: self.world.blocker[u].as_ref().map_or(0, |b| b.used),
        });
        self.wave54_copied(token,char_id);
        Ok(())
    }
    pub(crate) fn tick_passive_tokens(&mut self) {
        let cards = std::mem::take(&mut self.passive_token_runtime.cards);
        for (o, at) in cards {
            if self.play_time >= at && self.world.alive[o as usize] {
                self.summon_gain(o, 1);
            } else if self.world.alive[o as usize] {
                self.passive_token_runtime.cards.push((o, at));
            }
        }
        let keys: Vec<_> = self.passive_token_runtime.units.keys().copied().collect();
        for t in keys {
            let state = &self.passive_token_runtime.units[&t];
            let host = state.host;
            let p = state.profile.clone();
            if !self.world.alive[t as usize] {
                if !self.passive_token_runtime.remnants.contains(&t)
                    && p.text.contains("周围四格生成")&&p.text.contains("残骸")
                    && crate::world::finish::is_death(self.world.finish_reason[t as usize])
                    && self.world.alive[host as usize]
                {
                    let c = World::cell_of(self.world.pos[t as usize]);
                    let dir = self.world.op[t as usize].as_ref().unwrap().range_dir;
                    for (dr, dc) in [(-1, 0), (0, -1), (0, 1), (1, 0)] {
                        let cell = crate::data::Cell {
                            row: c.row + dr,
                            col: c.col + dc,
                        };
                        if self.level.tile(cell).is_none_or(|t| !t.walkable()) {
                            continue;
                        }
                        if let Some(r) = self.spawn_crowd_token(
                            host,
                            cell,
                            dir,
                            &crate::crowd_summons::Plan {
                                kind: crate::crowd_summons::Kind::Literal,
                                ..Default::default()
                            },
                            None,
                        ) {
                            self.passive_token_runtime.remnants.insert(r);
                            self.passive_token_runtime
                                .units
                                .get_mut(&r)
                                .unwrap()
                                .profile
                                .no_attack = true;
                            self.passive_token_mod(
                                r,
                                r,
                                "passive_tactical_remnant",
                                vec![
                                    (
                                        Attr::MaxHp,
                                        FormulaItem::Multiplier,
                                        p.board["trshrb_t_1[trash_born].max_hp"],
                                    ),
                                    (
                                        Attr::Atk,
                                        FormulaItem::Multiplier,
                                        p.board["trshrb_t_1[trash_born].atk"],
                                    ),
                                    (
                                        Attr::Def,
                                        FormulaItem::Multiplier,
                                        p.board["trshrb_t_1[trash_born].def"],
                                    ),
                                ],
                            );
                            self.world.hp[r as usize] = self.world.stats[r as usize].max_hp;
                            self.world.blocker[r as usize] = Some(crate::world::Blocker {
                                capacity: 1,
                                used: 0,
                            });
                        }
                    }
                }
                self.passive_token_runtime.units.remove(&t);
                if p.auto.is_none()
                    && p.max == 1
                    && self.world.alive[host as usize]
                    && self.ops[self.world.op[host as usize].as_ref().unwrap().template as usize]
                        .skill
                        .as_ref()
                        .and_then(|s| s.prefab.as_ref())
                        .and_then(|s| s.ranged_extra.as_ref())
                        .is_none()
                {
                    let respawn=self.equipment_native_token_respawn(host,&p.id,p.respawn);
                    let respawn=self.shadow54_token_respawn(host,respawn);
                    self.passive_token_runtime
                        .cards
                        .push((host, self.play_time + respawn));
                }
                let held: Vec<_> = self
                    .passive_token_runtime
                    .held
                    .keys()
                    .copied()
                    .filter(|(s, d, _)| *s == t || *d == t)
                    .collect();
                for k in held {
                    let b = self.passive_token_runtime.held.remove(&k).unwrap();
                    self.remove_buff(b, "passive_token_departed");
                }
                continue;
            }
            if p.role == Role::Device
                && p.text.contains("造型仪")
                && self.ops[self.world.op[host as usize].as_ref().unwrap().template as usize]
                    .skill
                    .as_ref()
                    .and_then(|s| s.prefab.as_ref())
                    .and_then(|p| p.other_lz_tokens.as_ref())
                    .is_none()
            {
                let op = self.world.op[t as usize].as_ref().unwrap();
                let (dr, dc) = crate::systems::deploy::rotate(0, 1, op.range_dir);
                let row = op.tile.row + dr;
                let col = op.tile.col + dc;
                if row >= 0 && col >= 0 && row < self.level.height && col < self.level.width {
                    if let Some(a) = self.op_at_cell[(row * self.level.width + col) as usize]
                        .filter(|&a| self.world.op[a as usize].as_ref().is_some_and(|o| o.melee))
                    {
                        self.literal_styler_apply(
                            host,
                            a,
                            p.board["def"],
                            p.board["duration"],
                            p.shield_layers,
                        );
                        self.recycle_crowd_token(t);
                        continue;
                    }
                }
            }
            if p.role == Role::Otter {
                for e in self.live_hostiles() {
                    if self.world.alive[e as usize] && self.world.blocked_by[e as usize] == Some(t)
                    {
                        self.passive_token_mod(
                            t,
                            e,
                            "passive_otter_block_speed",
                            vec![(
                                Attr::AttackSpeed,
                                FormulaItem::Addition,
                                p.board["attack_speed"],
                            )],
                        );
                    } else if let Some(b) =
                        self.passive_token_runtime
                            .held
                            .remove(&(t, e, "passive_otter_block_speed"))
                    {
                        self.remove_buff(b, "passive_otter_unblocked");
                    }
                }
            }
            if self.play_time >= self.passive_token_runtime.units[&t].next {
                self.passive_token_runtime.units.get_mut(&t).unwrap().next =
                    self.play_time + Fp::ONE;
                if p.role == Role::Decoy {
                    self.active_attack_hp_loss(
                        t,
                        self.world.stats[t as usize].max_hp.mul(p.board["hp_ratio"]),
                    );
                }
            }
        }
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn passive_token_manual_deploy(
        &mut self,
        host: Uid,
        token: Uid,
        p: &crate::crowd_summons::Plan,
    ) {
        self.wave53_manual_token(host,token,p);
        let Some(profile) = self
            .passive_token_profile(host)
            .filter(|p| p.text.contains("手动部署棋子"))
            .cloned()
        else {
            return;
        };
        let count = self
            .live_ops
            .iter()
            .filter(|&&t| {
                self.world.alive[t as usize]
                    && self.world.unit_meta[t as usize].token_host == Some(host)
            })
            .count();
        if count >= profile.host["attack@max_spawn_cnt"].floor_int() as usize {
            return;
        }
        let c = World::cell_of(self.world.pos[token as usize]);
        let mut cells: Vec<_> = [(-1, 0), (0, -1), (0, 1), (1, 0)]
            .into_iter()
            .map(|(r, x)| crate::data::Cell {
                row: c.row + r,
                col: c.col + x,
            })
            .filter(|v| {
                v.row >= 0
                    && v.col >= 0
                    && v.row < self.level.height
                    && v.col < self.level.width
                    && self.op_at_cell[(v.row * self.level.width + v.col) as usize].is_none()
            })
            .collect();
        // The prose prefers occupied enemy tiles; remaining equal choices use grid order.
        cells.sort_by_key(|v| {
            (
                !self.live_hostiles().iter().any(|&e| {
                    self.world.alive[e as usize] && World::cell_of(self.world.pos[e as usize]) == *v
                }),
                v.row,
                v.col,
            )
        });
        if let Some(c) = cells.first() {
            let dir = self.world.op[token as usize].as_ref().unwrap().range_dir;
            self.spawn_crowd_token(host, *c, dir, p, None);
        }
    }
    pub(crate) fn passive_token_owner_finish(&mut self, host: Uid, code: u8) {
        if code == crate::world::finish::WITHDRAW
            && self
                .passive_token_profile(host)
                .is_some_and(|p| p.text.contains("撤退时以自身为中心"))
        {
            self.summon_trap_departure(host);
        }
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn passive_token_respawnable(&self, t: Uid) -> bool {
        !self.passive_token_runtime.remnants.contains(&t)
    }
    pub(crate) fn passive_token_target_preference(&self, o: Uid, t: Uid) -> bool {
        self.passive_token_profile(o)
            .is_some_and(|p| p.role == Role::Scout)
            && !self.passive_token_range(o, t)
    }
    pub(crate) fn passive_token_reinforcements(&self, o: Uid) -> Vec<Uid> {
        if self
            .passive_token_profile(o)
            .is_none_or(|p| !p.text.contains("视为自身的援军"))
        {
            return vec![];
        }
        self.live_ops
            .iter()
            .copied()
            .filter(|&a| {
                self.world.alive[a as usize]
                    && self.world.unit_meta[a as usize].token_host.is_none()
                    && self.passive_token_runtime.units.iter().any(|(&t, s)| {
                        s.host == o && self.world.alive[t as usize] && {
                            let c = World::cell_of(self.world.pos[a as usize]);
                            let bit = (c.row * self.level.width + c.col) as usize;
                            self.world.op[t as usize].as_ref().is_some_and(|o| {
                                o.range_bits
                                    .get(bit / 64)
                                    .is_some_and(|v| v & (1u64 << (bit % 64)) != 0)
                            })
                        }
                    })
            })
            .collect()
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn recharge_clamps_inventory_and_rejects_copy_from_missing_card() {
        let data = GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let mut snap: Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        snap.squad=vec![serde_json::from_value(serde_json::json!({"charId":"char_110_deepcl","evolvePhase":1,"level":1,"mainSkillLvl":1,"skillIndex":0,"potentialRank":0,"favorPoint":0})).unwrap()];
        let mut deploy = snap.deploy_script[1].clone();
        deploy.char_id = "char_110_deepcl".into();
        deploy.tick = 0;
        snap.deploy_script = vec![deploy];
        snap.skill_script.clear();
        let mut b = Battle::new(&data, &snap, crate::event::NullSink, false).unwrap();
        b.cost = 9999;
        b.sched.done = true;
        b.tick();
        let o = b.live_ops[0];
        let p = b.passive_token_profile(o).unwrap().clone();
        b.literal_summon_stock_config(o, 0, p.max, p.cap);
        assert_eq!(b.summon_gain(o, p.initial), p.initial);
        assert_eq!(b.summon_gain(o, u32::MAX), p.max - p.initial);
        assert_eq!(b.summon_gain(o, 1), 0);
        assert_eq!(b.crowd_summon_stock(o), p.max);
        assert!(b.copy_token_from_card(o, "missing").is_err());
        assert_eq!(b.crowd_summon_stock(o), p.max);
    }
}
