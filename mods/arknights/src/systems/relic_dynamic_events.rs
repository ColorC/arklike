//! [STUB CDynamicAbilityNew] Dynamic abilities use ordinary damage, heal,
//! SP, status buffs and birth/death events; no parallel combat algorithm.
use super::relic_dynamic_abilities::Host;
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::{Cell, DamageType},
    event::{Side, Sink},
    fp::Fp,
    world::{Uid, World},
};
impl<S: Sink> Battle<S> {
    pub(crate) fn dynamic_packet(&mut self, src: Uid, t: Uid, amount: Fp, ty: DamageType) {
        // Ability packets are not ordinary attacks: use the existing untyped
        // damage entry so they do not trigger normal-attack-only procs.
        self.deal_damage_ex(src, t, amount, ty, Fp::ZERO, Fp::ZERO, true);
    }
    pub(crate) fn dynamic_periodic(
        &mut self,
        h: &mut Host,
        src: Uid,
        allies: &[Uid],
        enemies: &[Uid],
    ) {
        let k = h.plan.key.clone();
        let bb = h.plan.bb.clone();
        let n = |s: &str| bb.num(s).unwrap();
        if matches!(
            k.as_str(),
            "rogue_6_special_book_magic" | "rogue_6_special_book_physics"
        ) {
            for &t in enemies {
                let pair = (src, t);
                let inside = self.multi_target_in_range(src, t);
                if inside && h.inside.insert(pair) {
                    let ty = if k.ends_with("magic") {
                        DamageType::Magical
                    } else {
                        DamageType::Physical
                    };
                    self.dynamic_packet(
                        src,
                        t,
                        self.world.stats[src as usize]
                            .atk
                            .mul(Fp::from_data(n("atk_scale"))),
                        ty,
                    );
                    let mut spec = BuffSpec::simple(
                        format!("dynamic:entry:{k}"),
                        SourceKind::Relic,
                        Some(Fp::from_data(n(if ty == DamageType::Magical {
                            "weak[magic][limit]"
                        } else {
                            "weak[phy][limit]"
                        }))),
                        vec![],
                    );
                    self.programs.push(vec![(
                        crate::template::Trigger::TakeDamage,
                        crate::template::Node::DamageScale {
                            mask: crate::template::DamageMask(if ty == DamageType::Magical {
                                2
                            } else {
                                1
                            }),
                            scale: Fp::from_data(n("damage_scale")),
                        },
                    )]);
                    spec.effect = crate::buff::Effect::Template((self.programs.len() - 1) as u32);
                    self.has_programs = true;
                    let id = self.buffs.register(spec);
                    self.add_buff(id, t, Some(src));
                } else if !inside {
                    h.inside.remove(&pair);
                }
            }
            return;
        }
        let periodic = matches!(
            k.as_str(),
            "periodicdamageviadeftoblockees[magic]"
                | "periodicdamageviaatktoblockees[magic]"
                | "rogue_2_damage_in_attack_range"
                | "rogue_3_unmovableanddmgaura"
                | "rogue_4_bleed[has_char_in_range]"
        );
        if !periodic {
            return;
        }
        let period = Fp::from_data(bb.num("interval").unwrap_or(1.));
        let next = h.next.entry(src).or_insert(self.play_time + period);
        if self.play_time < *next {
            return;
        }
        *next += period;
        if k == "rogue_4_bleed[has_char_in_range]" {
            if allies
                .iter()
                .any(|&a| a != src && self.dynamic_is_char(a) && self.dynamic_eight(src, a))
            {
                self.dynamic_packet(src, src, Fp::from_data(n("damage")), DamageType::True);
            }
            return;
        }
        let amount = if k == "periodicdamageviadeftoblockees[magic]" {
            self.world.stats[src as usize].def
        } else {
            self.world.stats[src as usize].atk
        }
        .mul(Fp::from_data(n("atk_scale")));
        for &t in enemies {
            let inside = match k.as_str() {
                "periodicdamageviadeftoblockees[magic]"
                | "periodicdamageviaatktoblockees[magic]" => {
                    self.world.blocked_by[t as usize] == Some(src)
                }
                "rogue_3_unmovableanddmgaura" => {
                    distance_squared(self.world.pos[src as usize], self.world.pos[t as usize])
                        <= Fp::from_data(n("range_radius")).mul(Fp::from_data(n("range_radius")))
                }
                _ => self.multi_target_in_range(src, t),
            };
            if !inside {
                continue;
            }
            if k == "rogue_3_unmovableanddmgaura" {
                self.literal_cc_status(src, t, "root", Fp::from_data(n("unmovable_duration")));
            }
            self.dynamic_packet(
                src,
                t,
                amount,
                if k == "rogue_3_unmovableanddmgaura" {
                    DamageType::True
                } else {
                    DamageType::Magical
                },
            );
        }
    }
    pub(crate) fn dynamic_attack_scale(&self, src: Uid, t: Uid) -> Fp {
        self.dynamic_hosts()
            .iter()
            .filter(|h| h.plan.key == "rogue_6_sniper_book_2" && self.dynamic_matches(&h.plan, src))
            .fold(Fp::ONE, |scale, h| {
                let op = self.world.op[src as usize].as_ref().unwrap();
                let a = World::cell_of(self.world.pos[src as usize]);
                let b = World::cell_of(self.world.pos[t as usize]);
                let straight = match op.range_dir {
                    crate::snapshot::Direction::Right => a.row == b.row && b.col >= a.col,
                    crate::snapshot::Direction::Left => a.row == b.row && b.col <= a.col,
                    crate::snapshot::Direction::Up => a.col == b.col && b.row <= a.row,
                    crate::snapshot::Direction::Down => a.col == b.col && b.row >= a.row,
                };
                if straight {
                    scale.mul(Fp::from_data(h.plan.bb.num("atk_scale").unwrap()))
                } else {
                    scale
                }
            })
    }
    pub(crate) fn dynamic_damage_scale(&self, src: Option<Uid>, t: Uid) -> Fp {
        let Some(src) = src else { return Fp::ONE };
        self.dynamic_hosts()
            .iter()
            .filter(|h| {
                h.plan.key == "rogue_6_damage_scale_in_range"
                    && self.dynamic_matches(&h.plan, src)
                    && self.dynamic_four(src, t)
            })
            .fold(Fp::ONE, |s, h| {
                s.mul(Fp::from_data(h.plan.bb.num("damage_scale").unwrap()))
            })
    }
    pub fn dynamic_evade(&mut self, src: Uid, t: Uid, ty: DamageType) -> bool {
        if !matches!(ty, DamageType::Physical | DamageType::Magical) {
            return false;
        }
        let mut probs = vec![];
        for h in self.dynamic_hosts() {
            if h.plan.key == "attribute_down_to_blockees"
                && self.dynamic_matches(&h.plan, t)
                && self.world.blocked_by[src as usize] == Some(t)
            {
                probs.push(
                    -h.plan
                        .bb
                        .num(if ty == DamageType::Physical {
                            "damage_hitrate_physical"
                        } else {
                            "damage_hitrate_magical"
                        })
                        .unwrap(),
                );
            }
            if !self.dynamic_matches(&h.plan, t) {
                continue;
            }
            if h.plan.key=="get_evade_when_blocked[stack]" {
                let blocked=self.live_hostiles().iter().filter(|&&e|self.world.alive[e as usize]&&self.world.blocked_by[e as usize]==Some(t)).count();
                probs.push((blocked as f64*h.plan.bb.num("prob_add").unwrap()).min(h.plan.bb.num("prob_max").unwrap()));
            }
            if h.plan.key == "rogue_6_warrior_book_2" && !self.multi_target_in_range(t, src)
                || h.plan.key == "atkspeedupandevade[blockthreeormore]"
                    && h.ends.get(&t).is_some_and(|end| *end > self.play_time)
            {
                probs.push(h.plan.bb.num("prob").unwrap());
            }
        }
        probs.into_iter().any(|p| self.rng.next_f64() < p)
    }
    pub(crate) fn dynamic_auto_skill(&self, u: Uid) -> bool {
        self.dynamic_hosts()
            .iter()
            .any(|h| h.plan.key == "autoskilltrigger" && self.dynamic_matches_data(&h.plan, u))
    }
    /// Shared occupancy seam; never changes equipment's modifiers or formulas.
    pub fn dynamic_occupied(&self, token: &str, n: i64) -> i64 {
        if self.remaining_token_slotless(token) || self.dynamic_hosts().iter().any(|h| {
            h.plan.key == "rogue_2_occupy_zero[token]"
                && h.plan.sel.char_ok(token, "TOKEN", "", true)
        }) {
            0
        } else {
            n
        }
    }
    pub(crate) fn dynamic_respawn(&self, u: Uid, seconds: Fp) -> Fp {
        let mut v = seconds;
        for h in self.dynamic_hosts() {
            if h.plan.key == "rogue_6_damage_scale_in_range"
                && self.dynamic_matches_data(&h.plan, u)
                && self
                    .relic_dynamic
                    .next_redeploy
                    .contains(&(self.world.op[u as usize].as_ref().unwrap().template as usize))
            {
                v = v.mul(Fp::from_data(h.plan.bb.num("respawn_time").unwrap()));
            }
        }
        v
    }
    pub(crate) fn dynamic_card_cost_scale(&self,ti:usize)->Fp{
        if !self.relic_dynamic.next_redeploy.contains(&ti){return Fp::ONE;}
        self.dynamic_hosts().iter().filter(|h|h.plan.key=="rogue_6_damage_scale_in_range").fold(Fp::ONE,|s,h|s.mul(Fp::from_f32(h.plan.bb.num("cost_scale").unwrap() as f32)))
    }
    pub(crate) fn dynamic_lethal_save(&mut self, t: Uid) -> bool {
        if !self.dynamic_is_char(t) {
            return false;
        }
        let ti = self.world.op[t as usize].as_ref().unwrap().template as usize;
        if self.relic_dynamic.revived.contains(&ti) {
            return false;
        }
        let source = self
            .dynamic_hosts()
            .iter()
            .filter(|h| h.plan.key == "rogue_3_relic_hand_5")
            .find_map(|h| {
                self.live_ops.iter().copied().find(|&src| {
                    self.dynamic_matches(&h.plan, src) && self.multi_target_in_range(src, t)
                })
            });
        if let Some(src) = source {
            self.relic_dynamic.revived.insert(ti);
            // The ordinary damage path retains lethal overkill as negative HP.
            // Recover the whole missing amount, including that overkill;
            // self recovery also applies to normally unhealable operators.
            let missing = self.world.stats[t as usize].max_hp - self.world.hp[t as usize];
            self.heal_ex(Some(t), t, missing, true);
            return self.world.hp[t as usize] > Fp::ZERO;
        }
        false
    }
    pub(crate) fn dynamic_overheal(&mut self, t: Uid, excess: Fp) {
        if excess <= Fp::ZERO
            || !self.dynamic_is_char(t)
            || !self.relic_dynamic.relics.contains("rogue_6_relic_book_6")
        {
            return;
        }
        let source = self
            .dynamic_hosts()
            .iter()
            .filter(|h| h.plan.key == "rogue_6_medic_book")
            .find_map(|h| {
                self.live_ops.iter().copied().find(|&src| {
                    self.dynamic_matches(&h.plan, src) && self.multi_target_in_range(src, t)
                })
            });
        if let Some(src) = source {
            let cap = self.world.stats[t as usize].max_hp;
            let amount = (self.healing_shield_amount(t).unwrap_or(Fp::ZERO) + excess).min(cap);
            self.grant_permanent_healing_shield(src, t, amount);
        }
    }
    pub fn relic_dynamic_on_born(&mut self, u: Uid) {
        if !self.world.alive[u as usize] || !self.relic_dynamic.born.insert(u) {
            return;
        }
        self.refresh_relic_dynamic_abilities();
        let plans: Vec<_> = self
            .dynamic_hosts()
            .iter()
            .filter(|h| self.dynamic_matches(&h.plan, u))
            .map(|h| h.plan.clone())
            .collect();
        if let Some(o) = self.world.op[u as usize].as_ref() {
            self.relic_dynamic
                .next_redeploy
                .remove(&(o.template as usize));
        }
        for p in plans {
            match p.key.as_str() {
                "rogue_2_frozen[limited]" => {
                    self.literal_cc_status(
                        u,
                        u,
                        "frozen",
                        Fp::from_data(p.bb.num("freeze").unwrap()),
                    );
                }
                "rogue_1_random_damage_on_born" | "rogue_6_random_damage_on_born" => {
                    let enemies: Vec<_> = self.live_hostiles().iter()
                        .copied()
                        .filter(|&t| self.world.alive[t as usize])
                        .collect();
                    if enemies.is_empty() {
                        continue;
                    }
                    let t = enemies[(self.rng.next_f64() * enemies.len() as f64) as usize];
                    let amount = p.bb.num("damage").map(Fp::from_data).unwrap_or_else(|| {
                        self.world.stats[u as usize]
                            .atk
                            .mul(Fp::from_data(p.bb.num("atk_scale").unwrap()))
                    });
                    let radius = Fp::from_data(p.bb.num("range_radius").unwrap_or(1.5));
                    for enemy in enemies {
                        if if p.key == "rogue_6_random_damage_on_born" {
                            self.dynamic_eight(enemy, t)
                        } else {
                            distance_squared(
                                self.world.pos[enemy as usize],
                                self.world.pos[t as usize],
                            ) <= radius.mul(radius)
                        } {
                            self.dynamic_packet(
                                u,
                                enemy,
                                amount,
                                if p.key.starts_with("rogue_1") {
                                    DamageType::Magical
                                } else {
                                    DamageType::Physical
                                },
                            );
                        }
                    }
                }
                "rogue_3_duplicate_self" if !self.relic_dynamic.copying => {
                    self.dynamic_duplicate_prop(u)
                }
                _ => {}
            }
        }
    }
    pub(crate) fn dynamic_finish(&mut self, u: Uid, by: Option<Uid>, code: u8) {
        self.remaining_layer_kill(u,by,code);
        if crate::world::finish::is_death(code) {
            if let Some(src) = by {
                if self.world.side[u as usize] == Side::Enemy
                    && self.relic_dynamic.relics.contains("rogue_6_relic_book_2")
                    && self.dynamic_hosts().iter().any(|h| {
                        h.plan.key == "rogue_6_damage_scale_in_range"
                            && self.dynamic_matches(&h.plan, src)
                    })
                {
                    if let Some(o) = self.world.op[src as usize].as_ref() {
                        self.relic_dynamic.next_redeploy.insert(o.template as usize);
                    }
                }
            }
            let plans: Vec<_> = self
                .dynamic_hosts()
                .iter()
                .filter(|h| {
                    h.plan.key == "rogue_2_projectile_on_killed[stun]"
                        && self.dynamic_matches_data(&h.plan, u)
                })
                .map(|h| h.plan.clone())
                .collect();
            for p in plans {
                for t in self.live_hostiles() {
                    if self.world.alive[t as usize] && self.dynamic_four(u, t) {
                        self.literal_cc_status(
                            u,
                            t,
                            "stun",
                            Fp::from_data(p.bb.num("stun").unwrap()),
                        );
                    }
                }
            }
        }
    }
    fn dynamic_duplicate_prop(&mut self, u: Uid) {
        let Some(op) = self.world.op[u as usize].clone() else {
            return;
        };
        let meta = self.world.unit_meta[u as usize].clone();
        // Duplicate the existing compiled prop template through ordinary
        // predefined construction. Copies cannot recursively duplicate.
        let template = op.template as usize;
        let prototype = self
            .predefined_spawns
            .iter()
            .find(|s| s.template == template)
            .cloned();
        self.relic_dynamic.copying = true;
        for (dr, dc) in [(-1, 0), (0, -1), (0, 1), (1, 0)] {
            let cell = Cell {
                row: op.tile.row + dr,
                col: op.tile.col + dc,
            };
            let Some(tile) = self.level.tile(cell) else {
                continue;
            };
            let idx = (cell.row * self.level.width + cell.col) as usize;
            if tile.buildable == 0 || self.op_at_cell[idx].is_some() {
                continue;
            }
            let mut spawn = prototype
                .clone()
                .unwrap_or_else(|| crate::predefined::Spawn {
                    tile_before: None,
                    profile: Some(crate::predefined::Profile {
                        native_kind: meta.native_kind,
                        side: Side::Ally,
                        category: meta.category,
                        filter_tags: meta.filter_tags.clone(),
                        tile_options: None,
                        init_hp_ratio: None,
                    }),
                    template,
                    inst: crate::data::PredefinedInst {
                        alias: "dynamic_copy".into(),
                        hidden: false,
                        raw: serde_json::Value::Null,
                        key: self.ops[template].char_id.clone(),
                        cell,
                        direction: 1,
                        level: 1,
                        phase: 0,
                        potential_rank: 0,
                        skill_index: 0,
                        main_skill_lvl: 1,
                        token: true,
                        executed: true,
                        creation_refusal: None,
                    },
                    abn: self.world.state_abn[u as usize],
                    immune: self.world.state_immune[u as usize],
                    combo: self.world.combo_immune_base[u as usize],
                });
            spawn.inst.cell = cell;
            spawn.inst.hidden = false;
            let before = self.world.len();
            self.spawn_predefined(vec![spawn]);
            if self.world.len() > before {
                let copy = before as Uid;
                self.relic_dynamic.born.insert(copy);
            }
        }
        self.relic_dynamic.copying = false;
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn dynamic_generated_token(&self, ti: usize) -> bool {
        ti >= self.n_squad
            && self.ops[ti].profession == "TOKEN"
            && !self.predefined_spawns.iter().any(|s| s.template == ti)
    }
    pub(crate) fn prepare_dynamic_token_relics(&mut self, prep: &crate::systems::relics::Prep) {
        for ti in 0..self.ops.len() {
            if !self.dynamic_generated_token(ti) {
                continue;
            }
            let t = &self.ops[ti];
            let (mut add, mut mul, mut scale) = (Fp::ZERO, Fp::ZERO, Fp::ONE);
            for e in &prep.entries {
                if let Some(crate::relic::Effect::CharAttr { sel, cost, .. }) = &e.effect {
                    if sel.char_ok_template(t) {
                        for &(item, v) in cost {
                            match item {
                                FormulaItem::BaseAddition => add += v,
                                FormulaItem::BaseMultiplier => mul += v,
                                _ => scale = scale.mul(v),
                            }
                        }
                    }
                }
            }
            self.ops[ti].cost = (Fp::from_int(t.cost) + add)
                .mul(Fp::ONE + mul)
                .mul(scale)
                .floor_int()
                .max(0);
        }
    }
}

fn distance_squared(a: (Fp, Fp), b: (Fp, Fp)) -> Fp {
    let x = a.0 - b.0;
    let y = a.1 - b.1;
    x.mul(x) + y.mul(y)
}

impl<S: Sink> Battle<S> {
    pub(crate) fn dynamic_reconcile_occupancy(&mut self) {
        for u in self.live_ops.clone() {
            if !self.world.alive[u as usize] {
                continue;
            }
            let Some(host) = self.world.unit_meta[u as usize].token_host else {
                continue;
            };
            if !self.equipment_token_host_runtime.occupied.contains_key(&u) {
                continue;
            }
            match self.equipment_token_host_occupied_for(host, &self.world.unit_meta[u as usize].id)
            {
                Ok(n) => {
                    let old = self
                        .equipment_token_host_runtime
                        .occupied
                        .insert(u, n)
                        .unwrap();
                    self.deployed += n - old;
                }
                Err(why) => self.refuse(crate::backend::Mech::RelicRowRefused, why),
            }
        }
    }
}
