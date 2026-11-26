//! [STUB MagicCircuitManager] Ordinary event producer and node consumers.
use crate::{
    battle::Battle,
    enemy_passive_event_hosts::{route, Plan},
    event::Sink,
    nodes::Ev,
    systems::nodes::Ctx,
};
impl<S: Sink> Battle<S> {
    pub(crate) fn passive_circuit_scale(
        &self,
        p: &crate::systems::projectile::Projectile,
    ) -> Option<crate::fp::Fp> {
        let u = p.source?;
        let e = self.world.enemy[u as usize]?;
        let mode = self.world.comp[u as usize]
            .as_ref()
            .map_or(0, |s| s.mode as usize);
        crate::component::mode_attack_bb(
            &self.level.enemies[e.template as usize],
            mode,
            "atk_scale_2",
        )
        .map(crate::fp::Fp::from_data)
    }
    /// [STUB ScatteredProjectileHitBehaviour/NextTargetsInSameMagicCircuitSelector]
    /// "所有相连的单位": visit actual connected beams once per target.
    pub(crate) fn passive_circuit_targets(
        &mut self,
        p: &crate::systems::projectile::Projectile,
    ) -> Option<Vec<u32>> {
        if !crate::enemy_passive_event_hosts::circuit_projectile(&p.spec.key)
            || !matches!(
                p.payload,
                crate::systems::projectile::Payload::Packet {
                    enemy_callbacks: true,
                    ..
                }
            )
        {
            return None;
        }
        let Some(source) = p.source else {
            return Some(vec![]);
        };
        if self.passive_circuit_scale(p).is_none() {
            self.refuse(
                crate::backend::Mech::Component,
                "magic circuit atk_scale_2 missing".into(),
            );
            return Some(vec![]);
        }
        self.passive_event_tick();
        let a = self.native_grid(p.trace);
        let mut targets = vec![p.trace];
        for &u in &self.world.registered_units {
            if u != p.trace
                && self.world.alive[u as usize]
                && !self.world.disappeared[u as usize]
                && self.target_side_matches(source, u, 2)
                && self.world.unit_meta[u as usize].category & 1 != 0
                && crate::enemy_passive_event_hosts::connected(
                    &self.enemy_passive_events.routes,
                    a,
                    self.native_grid(u),
                )
            {
                targets.push(u);
            }
        }
        Some(targets)
    }
    /// [STUB RangedAttack] Limited multi-target attacks use their ordinary
    /// native selector, including its range, order and attack-board count.
    pub(crate) fn passive_event_extra_projectiles(
        &mut self,
        owner: u32,
        primary: u32,
        spec: &std::sync::Arc<crate::nodes::ProjSpec>,
        payload: &crate::systems::projectile::Payload,
    ) {
        let Some(e) = self.world.enemy[owner as usize] else {
            return;
        };
        let t = &self.level.enemies[e.template as usize];
        let mode = self.world.comp[owner as usize]
            .as_ref()
            .map_or(0, |s| s.mode as usize);
        let key = (e.template as usize, mode);
        if let Some(result) = self
            .enemy_passive_events
            .attack_selectors
            .get(&key)
            .cloned()
        {
            self.emit_extra_selected_projectiles(owner, primary, spec, payload, result);
            return;
        }
        let Some(p) = crate::prefab::get().enemy(&t.prefab) else {
            return;
        };
        let result = (|| {
            let p = crate::enemy_casting_buff::with_fields(p, &t.prefab)?;
            let Some(unit) = p.comps.iter().find(|c| c.kind == "unit") else {
                return Ok(None);
            };
            let Some(reference) = unit.opts["_modes"][mode]["$ref"].as_str() else {
                return Ok(None);
            };
            let (path, _) = reference
                .rsplit_once('#')
                .ok_or("circuit mode reference invalid")?;
            let m = p
                .at(path)
                .find(|c| c.class == "UnitMode")
                .ok_or("circuit mode missing")?;
            if !m.opts["_attack"]["$ref"]
                .as_str()
                .is_some_and(|r| r.ends_with("#RangedAttack"))
            {
                return Ok(None);
            }
            let Some(reference) = m.opts["_attackTrigger"]["$ref"].as_str() else {
                return Ok(None);
            };
            let (path, _) = reference
                .rsplit_once('#')
                .ok_or("circuit attack trigger invalid")?;
            let selector = p
                .at(path)
                .find(|c| c.kind == "selector")
                .ok_or("ranged attack selector missing")?;
            if selector.opt_i64("_limitTargetNum") == 0 {
                return Ok(None);
            }
            let board_key = selector.opt_str("_maxTargetKey");
            let board_max = crate::component::mode_attack_bb(t, mode, board_key);
            if selector.opt_i64("_maxNum") <= 1 && board_max.is_none_or(|n| n <= 1.) {
                return Ok(None);
            }
            let max = if board_key.is_empty() {
                selector.opt_i64("_maxNum") as f64
            } else if let Some(max) = board_max {
                max
            } else if !crate::enemy_passive_event_hosts::circuit_projectile(&spec.key) {
                // AdvancedSelector's serialized _maxNum is the ordinary
                // default when no override entry exists (the mage has 2).
                selector.opt_i64("_maxNum") as f64
            } else {
                return Err(format!("ranged attack blackboard {board_key} missing"));
            };
            if !max.is_finite() || max < 0. {
                return Err("ranged attack invalid max target".into());
            }
            if max <= 1. {
                return Ok(None);
            }
            let mut holder = selector.clone();
            holder.opts.insert(
                "_selector".into(),
                serde_json::json!({"$ref":format!("{}#{}",path,selector.class)}),
            );
            let mut selected = crate::selector_runtime::compile_selector(&p, &holder, &|key| {
                crate::component::mode_attack_bb(t, mode, key)
            })?;
            selected.max = max.max(0.) as usize;
            Ok::<_, String>(Some(std::sync::Arc::new(selected)))
        })();
        self.enemy_passive_events
            .attack_selectors
            .insert(key, result.clone());
        self.emit_extra_selected_projectiles(owner, primary, spec, payload, result);
    }
    fn emit_extra_selected_projectiles(
        &mut self,
        owner: u32,
        primary: u32,
        spec: &std::sync::Arc<crate::nodes::ProjSpec>,
        payload: &crate::systems::projectile::Payload,
        result: Result<Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>, String>,
    ) {
        let selected = match result {
            Ok(Some(s)) => s,
            Ok(None) => return,
            Err(why) => {
                self.refuse(crate::backend::Mech::Component, why);
                return;
            }
        };
        match self.find_selector_targets_rng(owner, owner, &selected, &[]) {
            Ok(targets) => {
                for target in targets
                    .into_iter()
                    .filter(|&u| u != primary)
                    .take(selected.max.saturating_sub(1))
                {
                    self.spawn_projectile(
                        spec.clone(),
                        Some(owner),
                        target,
                        self.world.pos[owner as usize],
                        payload.clone(),
                    );
                }
            }
            Err(why) => self.refuse(crate::backend::Mech::Component, why),
        }
    }
    pub(crate) fn run_passive_event(&mut self, cx: &Ctx, p: &Plan) -> bool {
        match p {
            Plan::Scream { ratio } => {
                let Some(owner) = cx.target else {
                    return false;
                };
                let Some(e) = self.world.enemy[owner as usize] else {
                    return false;
                };
                let t = &self.level.enemies[e.template as usize];
                let result = (|| {
                    let p = crate::prefab::get()
                        .enemy(&t.prefab)
                        .ok_or("scream prefab missing")?;
                    let p = crate::enemy_casting_buff::with_fields(p, &t.prefab)?;
                    let a = p
                        .comps
                        .iter()
                        .find(|a| {
                            a.opts
                                .get("_metadata")
                                .is_some_and(|v| v["namedAsAlias"] == "ScreamAttack")
                        })
                        .ok_or("scream named attack missing")?;
                    let board = crate::enemy_casting_buff::board(t, &a.path);
                    let selector = crate::selector_runtime::compile_selector(&p, a, &|k| {
                        board
                            .iter()
                            .find(|(key, _)| key.eq_ignore_ascii_case(k))
                            .map(|(_, v)| *v)
                    })?;
                    Ok::<_, String>((selector, a.opt_i64("_elementDamageType") as u8))
                })();
                let (selector, kind) = match result {
                    Ok(v) => v,
                    Err(why) => {
                        self.refuse(crate::backend::Mech::Component, why);
                        return false;
                    }
                };
                let targets = match self.find_selector_targets_rng(owner, owner, &selector, &[]) {
                    Ok(v) => v,
                    Err(why) => {
                        self.refuse(crate::backend::Mech::Component, why);
                        return false;
                    }
                };
                let ratio = crate::fp::Fp::from_f32(*ratio);
                for target in targets {
                    self.element_add(
                        owner,
                        target,
                        kind,
                        self.world.stats[owner as usize].atk.mul(ratio),
                        ratio,
                    );
                }
                true
            }
            Plan::DirectionHack => {
                let Some(owner) = cx.target else { return false; };
                let Some(op) = self.world.op[owner as usize].as_ref() else { return false; };
                let key = match op.range_dir {
                    crate::snapshot::Direction::Up => "enemy_skztxs_hack[up]",
                    crate::snapshot::Direction::Right => "enemy_skztxs_hack[right]",
                    crate::snapshot::Direction::Down => "enemy_skztxs_hack[down]",
                    crate::snapshot::Direction::Left => "enemy_skztxs_hack[left]",
                };
                let spec = self.buffs.register(crate::buff::BuffSpec::simple(key, crate::buff::SourceKind::EnemyTalent, None, vec![]));
                self.add_buff(spec, owner, Some(owner)).is_some()
            }
            Plan::Devour { deck_key } => {
                let (Some(owner), Some(target)) = (cx.source, cx.target) else {
                    return false;
                };
                if !self.world.alive[owner as usize]
                    || !self.world.alive[target as usize]
                    || self.world.blocked_by[owner as usize] != Some(target)
                    || self.world.unit_meta[target as usize]
                        .filter_tags
                        .iter()
                        .any(|t| t == "DEVOUR_IMMU")
                    || self.enemy_passive_events.devoured.contains(&owner)
                {
                    return false;
                }
                let Some(op) = self.world.op[target as usize].as_ref() else {
                    return false;
                };
                let card = ((op.template as usize) < self.n_squad).then_some(op.template as usize);
                self.enemy_passive_events.devoured.insert(owner);
                self.finish_unit_code(
                    target,
                    Some(owner),
                    "devoured",
                    crate::world::finish::HP_ZERO,
                );
                if let Some(card) = card {
                    let ordinary = self.cards[card].ready_frame;
                    self.enemy_casting_cards.clocks.entry(card).or_insert(crate::enemy_casting_card::CardClock { ordinary, written: ordinary });
                    self.enemy_casting_cards.locks.entry(card).or_default().push(crate::enemy_casting_card::CardLock {
                        key: deck_key.clone(), source: Some(owner), end: crate::fp::Fp::from_raw(i64::MAX), frame: u32::MAX,
                    });
                    self.casting_card_tick();
                    self.enemy_passive_events.cards.insert(owner, card);
                }
                self.comp_switch_mode(owner, 1, "devour");
                true
            }
            Plan::ReleaseDevour => {
                let Some(owner) = cx.target else {
                    return false;
                };
                if let Some(card) = self.enemy_passive_events.cards.remove(&owner) {
                    if let Some(locks) = self.enemy_casting_cards.locks.get_mut(&card) {
                        locks.retain(|l| l.source != Some(owner));
                    }
                    self.casting_card_tick();
                }
                self.enemy_passive_events.devoured.remove(&owner);
                true
            }
            Plan::Source { at, add } | Plan::Turn { at, add } => {
                let Some(u) = self.node_role(cx, *at) else {
                    return false;
                };
                let set = if matches!(p, Plan::Source { .. }) {
                    &mut self.enemy_passive_events.sources
                } else {
                    &mut self.enemy_passive_events.turns
                };
                if *add {
                    set.insert(u);
                } else {
                    set.remove(&u);
                }
                self.passive_event_tick();
                true
            }
            Plan::Contains { at } => self
                .node_role(cx, *at)
                .is_some_and(|u| self.enemy_passive_events.inside.contains(&u)),
        }
    }
    pub(crate) fn passive_event_tick(&mut self) {
        if self.enemy_passive_events.sources.is_empty()
            && self.enemy_passive_events.inside.is_empty()
        {
            return;
        }
        let mut turns = std::collections::BTreeMap::new();
        for &u in &self.enemy_passive_events.turns {
            if self.world.alive[u as usize] {
                turns.insert(
                    (self.native_grid(u).row, self.native_grid(u).col),
                    self.passive_beam_direction(u),
                );
            }
        }
        let routes = self
            .enemy_passive_events
            .sources
            .iter()
            .copied()
            .filter(|&u| self.world.alive[u as usize])
            .map(|u| {
                route(
                    self.native_grid(u),
                    self.passive_beam_direction(u),
                    &turns,
                    // [STUB MagicCircuitRoute] The description emits a beam
                    // in the deployment direction. Map height/walkability is
                    // not a declared beam blocker; stop at the map boundary.
                    |c| self.level.tile(c).is_some(),
                )
            })
            .collect::<Vec<_>>();
        let inside = (0..self.world.len())
            .filter(|&u| self.world.alive[u] && !self.world.disappeared[u])
            .map(|u| u as u32)
            .filter(|&u| routes.iter().any(|r| r.contains(&self.native_grid(u))))
            .collect::<std::collections::BTreeSet<_>>();
        let old = std::mem::replace(&mut self.enemy_passive_events.inside, inside.clone());
        self.enemy_passive_events.routes = routes;
        for &u in old.difference(&inside) {
            self.run_owner_event(u, Ev::LeaveMagicCircuit, None);
        }
        for &u in inside.difference(&old) {
            self.run_owner_event(u, Ev::EnterMagicCircuit, None);
        }
    }
    fn passive_beam_direction(&self, uid: u32) -> u8 {
        // OperatorComp holds the logical four-way direction even for traps
        // without a graphical animator; SetBodyDirection updates it too.
        self.world.op[uid as usize].as_ref().map_or(
            self.world.native_facing[uid as usize].body_direction as u8,
            |op| match op.range_dir {
                crate::snapshot::Direction::Up => 0,
                crate::snapshot::Direction::Right => 1,
                crate::snapshot::Direction::Down => 2,
                crate::snapshot::Direction::Left => 3,
            },
        )
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        data::{Cell, DamageType},
        event::{NullSink, Side},
        fp::Fp,
        snapshot::{Direction, Snapshot},
        world::Uid,
    };
    fn field(stage: &str) -> Battle<NullSink> {
        let mut snap = Snapshot::from_json(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        snap.level_id = format!("Obt/Roguelike/RO3/level_rogue3_{stage}");
        snap.deploy_script.clear();
        Battle::new(crate::c10e_tests::data().unwrap(), &snap, NullSink, false).unwrap()
    }
    fn enemy(b: &mut Battle<NullSink>, key: &str) -> Uid {
        let t = b.level.enemies.iter().position(|t| t.key == key).unwrap();
        let n = b.world.len();
        b.spawn_at(
            t,
            0,
            (Fp::from_data(0.5), Fp::from_data(1.5)),
            0,
            Fp::ZERO,
            Fp::ZERO,
            (0, 0, 0),
            None,
        );
        assert_eq!(b.world.len(), n + 1, "{:?}", b.refused);
        n as Uid
    }
    fn probe(b: &mut Battle<NullSink>, x: f64, y: f64) -> Uid {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
        let u = b.world.spawn(
            Side::Ally,
            1,
            (Fp::from_data(x), Fp::from_data(y)),
            AttrSet::new(raw),
        );
        b.buffs.ensure_owner(u);
        b.world.unit_meta[u as usize].actual_character = true;
        b.live_ops.push(u);
        u
    }
    fn beam(b: &mut Battle<NullSink>) -> Uid {
        // A controlled beam test starts without the stage's own redirectors.
        b.enemy_passive_events.sources.clear();
        b.enemy_passive_events.turns.clear();
        b.enemy_passive_events.inside.clear();
        let u = probe(b, 0.5, 1.5);
        b.world.native_facing[u as usize].body_direction = crate::facing::Direction::Right;
        let cx = Ctx {
            target: Some(u),
            ..Default::default()
        };
        assert!(b.run_passive_event(
            &cx,
            &Plan::Source {
                at: crate::nodes::Role::Target,
                add: true
            }
        ));
        u
    }
    #[test]
    // TEXT character_in_magiccircuit_env "束流外技力自然回复降低70%，束流内正常回复": the real global and its derived +0.7 cancel only on the beam.
    fn circuit_global_sp_bonus_enters_and_leaves() {
        let mut b = field("5-1");
        assert!(!b.refused.iter().any(|r|format!("{r:?}").contains("character_in_magiccircuit_env")),"{:?}",b.refused);
        let source = beam(&mut b);
        let owner = b.deploy_squad_unit(0, Cell { row: 2, col: 3 }, Direction::Right, 0);
        b.passive_event_tick();
        let boosted = b.world.attrs[owner as usize].get(Attr::SpRecoverRatio);
        let derived = |b:&Battle<NullSink>| b.buffs.by_owner[owner as usize].iter().any(|&id|!b.buffs.insts[id as usize].finished && b.buffs.spec_of(id).key=="character_in_magiccircuit[normal]");
        assert!(derived(&b),"{:?}",b.refused);
        assert!((boosted.to_f64()-1.).abs()<0.00001);
        b.enemy_passive_events.sources.remove(&source);
        b.passive_event_tick();
        assert!(!derived(&b));
        assert!((b.world.attrs[owner as usize].get(Attr::SpRecoverRatio).to_f64()-0.3).abs()<0.00001);
    }
    #[test]
    // TEXT character_in_magiccircuit_env "重整束流随朝向改变": changing direction re-registers an in-beam redirector; an unchanged direction and a unit outside the beam do not register one.
    fn circuit_direction_events_use_new_port_and_guard_outside() {
        let mut b = field("5-1");
        beam(&mut b);
        let owner = b.deploy_squad_unit(0, Cell { row: 2, col: 3 }, Direction::Right, 0);
        let outside = b.deploy_squad_unit(1, Cell { row: 3, col: 1 }, Direction::Right, 0);
        b.passive_event_tick();
        assert!(!b.native_set_body(owner,(1.,0.),false));
        assert!(!b.enemy_passive_events.turns.contains(&owner));
        assert!(b.native_set_body(owner,(0.,1.),false));
        assert!(b.enemy_passive_events.turns.contains(&owner),"{:?}",b.refused);
        assert!(b.enemy_passive_events.routes.iter().any(|r|r.contains(&Cell{row:3,col:3})));
        assert!(!b.enemy_passive_events.routes.iter().any(|r|r.contains(&Cell{row:2,col:4})));
        assert!(b.native_set_body(outside,(0.,1.),false));
        assert!(!b.enemy_passive_events.turns.contains(&outside));
    }
    #[test]
    // TEXT enemy_1240_ltgint_2 Weak.def "处于重整束流上时，防御和法术抗性大幅下降": the real stage beam crosses high ground before reaching a later ground cell; entering and leaving apply/restore the same ordinary Buff.
    fn real_stage_beam_crosses_high_ground_and_weakens_a_later_ground_cell() {
        let mut b = field("5-1");
        let owner = enemy(&mut b, "enemy_1240_ltgint_2");
        b.passive_event_tick();
        let mut target = None;
        for route in &b.enemy_passive_events.routes {
            let mut high = false;
            for cell in route.iter().skip(1) {
                if let Some(tile) = b.level.tile(*cell) {
                    if tile.height_type != 0 {
                        high = true;
                    } else if high && tile.walkable() {
                        target = Some(*cell);
                        break;
                    }
                }
            }
            if target.is_some() {
                break;
            }
        }
        let target = target.expect("authored beam must continue beyond high ground");
        let outside = (0..b.level.height)
            .flat_map(|row| (0..b.level.width).map(move |col| Cell { row, col }))
            .find(|c| {
                b.level.tile(*c).is_some_and(|t| t.walkable())
                    && !b.enemy_passive_events.routes.iter().any(|r| r.contains(c))
            })
            .unwrap();
        b.world.pos[owner as usize] = (
            Fp::from_int(outside.col as i64),
            Fp::from_int(outside.row as i64),
        );
        b.passive_event_tick();
        let before = b.world.attrs[owner as usize].get(Attr::Def);
        b.world.pos[owner as usize] = (
            Fp::from_int(target.col as i64),
            Fp::from_int(target.row as i64),
        );
        b.passive_event_tick();
        assert_eq!(
            b.world.attrs[owner as usize].get(Attr::Def),
            (before - Fp::from_int(1200)).max(Fp::ZERO)
        );
        b.world.pos[owner as usize] = (
            Fp::from_int(outside.col as i64),
            Fp::from_int(outside.row as i64),
        );
        b.passive_event_tick();
        assert_eq!(b.world.attrs[owner as usize].get(Attr::Def), before);
    }
    #[test]
    // TEXT enemy_1271_nhkodo Devour "首次被阻挡时吞噬阻挡者，防御力大幅提升但移动速度下降，被击倒时干员返回"
    fn devour_waits_for_first_block_holds_real_card_and_returns_on_death() {
        let mut b = field("4-5");
        let owner = enemy(&mut b, "enemy_1271_nhkodo");
        let op = b.deploy_squad_unit(0, Cell { row: 1, col: 1 }, Direction::Right, 0);
        let before = b.world.attrs[owner as usize].get(Attr::Def);
        let speed = b.world.attrs[owner as usize].get(Attr::MoveSpeed);
        b.enemy_casting_tick(owner);
        assert!(b.world.alive[op as usize]);
        assert!(b.enemy_passive_events.devoured.is_empty());
        b.world.blocked_by[owner as usize] = Some(op);
        b.enemy_casting_tick(owner);
        for _ in 0..90 {
            b.play_time += b.dt;
            b.enemy_casting_tick(owner);
        }
        assert!(!b.world.alive[op as usize], "{:?}", b.refused);
        assert_eq!(b.cards[0].on_field, None);
        assert_eq!(b.cards[0].ready_frame, u32::MAX);
        assert_eq!(
            b.world.attrs[owner as usize].get(Attr::Def),
            before + Fp::from_int(700)
        );
        assert!(
            (b.world.attrs[owner as usize].get(Attr::MoveSpeed).to_f64() - speed.to_f64() * 0.7)
                .abs()
                < 0.001
        );
        let other = b.deploy_squad_unit(1, Cell { row: 1, col: 2 }, Direction::Right, 0);
        b.world.blocked_by[owner as usize] = Some(other);
        for _ in 0..90 {
            b.play_time += b.dt;
            b.enemy_casting_tick(owner);
        }
        assert!(b.world.alive[other as usize]);
        assert_eq!(b.enemy_passive_events.cards.len(), 1);
        b.kill(owner, Some(other));
        assert!(b.cards[0].ready_frame <= b.frame, "{:?}", b.refused);
        assert!(b.enemy_passive_events.cards.is_empty());
    }
    #[test]
    // TEXT enemy_1242_ltsmag_2 EmitProjectile.attack@atk_scale_2 "攻击能够沿着重整束流传导，对所有相连的单位造成伤害"
    fn conduction_hits_connected_units_once_with_the_authored_half_scale() {
        let mut b = field("5-1");
        let source = enemy(&mut b, "enemy_1242_ltsmag_2");
        for tile in &mut b.level.tiles {
            tile.height_type = 0;
        }
        let primary = probe(&mut b, 1.5, 1.5);
        let next = probe(&mut b, 2.5, 1.5);
        let outside = probe(&mut b, 1.5, 2.5);
        beam(&mut b);
        b.world.stats[source as usize].atk = Fp::from_int(1000);
        let spec = b.projectile_spec("projectile_enemy_ltsmag").unwrap();
        let payload = crate::systems::projectile::Payload::Packet { element: None,
            atk: crate::systems::projectile::PacketAtk::Live { scale: Fp::ONE },
            dtype: DamageType::Magical,
            penetrate_ratio: Fp::ZERO,
            penetrate_fixed: Fp::ZERO,
            heal: false,
            enemy_callbacks: true,
            own_buffs: None,
            attachment: false,
        };
        b.spawn_projectile(
            spec,
            Some(source),
            primary,
            b.world.pos[source as usize],
            payload,
        );
        for _ in 0..12 {
            b.projectiles_tick();
        }
        assert!((b.world.hp[primary as usize].to_f64() - 9000.).abs() < 0.001);
        assert!((b.world.hp[next as usize].to_f64() - 9500.).abs() < 0.001,"next={} routes={:?} source-side={:?} targets-side={:?} circuit={} scale={:?} refusals={:?}",b.world.hp[next as usize].to_f64(),b.enemy_passive_events.routes,b.world.side[source as usize],b.world.side[next as usize],crate::enemy_passive_event_hosts::circuit_projectile("projectile_enemy_ltsmag"),crate::component::mode_attack_bb(&b.level.enemies[b.world.enemy[source as usize].unwrap().template as usize],0,"atk_scale_2"),b.refused);
        assert_eq!(b.world.hp[outside as usize], Fp::from_int(10000));
        b.enemy_strike_hit(
            source,
            primary,
            0,
            false,
            DamageType::Magical,
            crate::systems::combat::EnemyProj::Prefab,
            false,
        );
        assert_eq!(
            b.projectiles.len(),
            2,
            "max_target must select two primary projectiles: {:?}",
            b.refused
        );
    }
    #[test]
    // TEXT enemy_1241_ltmage_2 max_target "同时攻击2个目标": the ordinary attack emits two primary projectiles through the asset selector, also on its cached next attack.
    fn mage_ordinary_attack_emits_two_selected_projectiles() {
        let mut b = field("5-1");
        let source = enemy(&mut b, "enemy_1241_ltmage_2");
        b.world.pos[source as usize] = (Fp::from_int(1), Fp::from_int(1));
        let primary = probe(&mut b, 1.5, 1.5);
        let next = probe(&mut b, 2.5, 1.5);
        for n in 1..=2 {
            b.enemy_strike_hit(
                source,
                primary,
                0,
                false,
                DamageType::Magical,
                crate::systems::combat::EnemyProj::Prefab,
                false,
            );
            assert_eq!(b.projectiles.len(), n * 2, "{:?}", b.refused);
            assert_eq!(b.projectiles.iter().filter(|p| p.trace == next).count(), n);
        }
    }
    #[test]
    // TEXT enemy_1241_ltmage_2 AOEDamage.atk_scale "攻击重整束流之外的目标时，造成溅射伤害"
    fn mage_splash_uses_source_side_authored_range_and_excludes_beam_targets() {
        let mut b = field("5-1");
        let source = enemy(&mut b, "enemy_1241_ltmage_2");
        for tile in &mut b.level.tiles {
            tile.height_type = 0;
        }
        b.world.stats[source as usize].atk = Fp::from_int(500);
        let primary = probe(&mut b, 1.5, 1.5);
        let near = probe(&mut b, 2.5, 1.5);
        let diagonal = probe(&mut b, 2.5, 2.5);
        let outside = probe(&mut b, 3.5, 3.5);
        let t = b.world.enemy[source as usize].unwrap().template as usize;
        let cb = b.level.enemies[t]
            .comp
            .abilities
            .iter()
            .find(|a| a.path.ends_with("/AOEDamage"))
            .unwrap()
            .kind
            .buffs()[0]
            .clone();
        let spec = b.buffs.register(crate::systems::components::spec_of(
            &cb,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        ));
        b.add_buff(spec, primary, Some(source));
        assert!(
            (b.world.hp[near as usize].to_f64() - 9500.).abs() < 0.001,
            "{:?}",
            b.refused
        );
        assert_eq!(b.world.hp[primary as usize], Fp::from_int(10000));
        assert!((b.world.hp[diagonal as usize].to_f64() - 9500.).abs() < 0.001);
        assert_eq!(b.world.hp[outside as usize], Fp::from_int(10000));
        for _ in 0..4 {
            b.tick_buffs(near);
        }
        beam(&mut b);
        b.add_buff(spec, primary, Some(source));
        assert!((b.world.hp[near as usize].to_f64() - 9500.).abs() < 0.001);
    }
    #[test]
    // TEXT enemy_2046_smwar UberAnimationEffectEmitter "普通攻击": source Attack_A/B clips both hit at 0.46666667s; the ordinary FSM must wait for that event.
    fn uber_emitter_uses_asset_hit_schedule_in_the_normal_combat_slot() {
        let mut b = field("4-5");
        let source = enemy(&mut b, "enemy_2046_smwar");
        let target = probe(&mut b, 0.5, 1.5);
        b.world.blocked_by[source as usize] = Some(target);
        b.world.stats[source as usize].atk = Fp::from_int(1000);
        b.world.attack[source as usize]
            .as_mut()
            .unwrap()
            .timer
            .remaining = Fp::ZERO;
        let timing = b
            .sm_cast_slot(source, true)
            .unwrap()
            .timing
            .clone()
            .expect("asset-backed emitter timing");
        assert!((timing.hit.unwrap().to_f64() - 0.46666666865348816).abs() < 0.00001);
        let expected = timing
            .times(b.world.attack[source as usize].unwrap().timer.period)
            .1;
        let hp = b.world.hp[target as usize];
        let mut elapsed = Fp::ZERO;
        for _ in 0..30 {
            b.frame += 1;
            b.play_time += b.dt;
            elapsed += b.dt;
            b.enemy_fsm_update(source); b.phase_native_coroutines();
            if elapsed + b.dt < expected {
                assert_eq!(b.world.hp[target as usize], hp);
            }
            if b.world.hp[target as usize] < hp {
                break;
            }
        }
        assert!(
            ((hp - b.world.hp[target as usize]).to_f64() - 1000.).abs() < 0.001,
            "ep={} {:?}",
            b.world.element[target as usize].bar[1].to_f64(),
            b.refused
        );
        assert!(elapsed >= expected && elapsed <= expected + b.dt.mul(Fp::from_int(2)));
    }
    #[test]
    // TEXT enemy_1151_dslntc_2 revive.hp_ratio "逐渐损失生命并对周围我方单位持续造成神经损伤"
    // TEXT enemy_1151_dslntc_2 scream.interval "持续造成神经损伤": real mode attach supplies the 1s timer and 20% ATK neural packet; mode detach stops both effects.
    fn awake_mode_ticks_self_loss_and_neural_scream_then_stops_on_detach() {
        let mut snap = crate::c13_tests::basic();
        snap.level_id = "Obt/Roguelike/RO2/level_rogue2_4-5".into();
        snap.deploy_script.clear();
        let mut b =
            Battle::new(crate::c10e_tests::data().unwrap(), &snap, NullSink, false).unwrap();
        let owner = enemy(&mut b, "enemy_1151_dslntc_2");
        let target = probe(&mut b, 1., 1.5);
        let far = probe(&mut b, 7., 1.5);
        b.world.stats[owner as usize].atk = Fp::from_int(100);
        let speed = b.world.attrs[owner as usize].get(Attr::MoveSpeed);
        b.comp_switch_mode(owner, 1, "text_awake");
        assert!(
            (b.world.attrs[owner as usize].get(Attr::MoveSpeed).to_f64() - speed.to_f64() * 6.)
                .abs()
                < 0.001
        );
        b.world.attrs[owner as usize].raw[Attr::Atk.idx()] = Fp::from_int(100);
        b.world.attrs[owner as usize].fin[Attr::Atk.idx()] = Fp::from_int(100);
        b.world.stats[owner as usize].atk = Fp::from_int(100);
        let hp = b.world.hp[owner as usize];
        let max = b.world.attrs[owner as usize].get(Attr::MaxHp);
        for _ in 0..31 {
            b.play_time += b.dt;
            b.tick_buffs(owner);
        }
        assert!(
            ((hp - b.world.hp[owner as usize]).to_f64() - max.to_f64() * 0.04).abs() < 0.1,
            "{:?}",
            b.refused
        );
        // waitFirstTriggerInterval=false means immediate pulse, then 1s.
        assert!(
            (b.world.element[target as usize].bar[1].to_f64() - 40.).abs() < 0.1,
            "ep={} {:?}",
            b.world.element[target as usize].bar[1].to_f64(),
            b.refused
        );
        assert_eq!(b.world.element[far as usize].bar[1], Fp::ZERO);
        b.comp_switch_mode(owner, 0, "text_detach");
        let hp = b.world.hp[owner as usize];
        let ep = b.world.element[target as usize].bar[1];
        for _ in 0..40 {
            b.play_time += b.dt;
            b.tick_buffs(owner);
        }
        assert_eq!(b.world.hp[owner as usize], hp);
        assert_eq!(b.world.element[target as usize].bar[1], ep);
    }
    #[test]
    // TEXT enemy_2110_dyyrzf 1.damage_scale "被阻挡时使自身和阻挡者受到的伤害增加"
    // TEXT enemy_2110_dyyrzf 1.lb_damage_scale "伤害增加": 1.5 normally, 2.0 with the authored leader mark; releasing the blocker removes both ordinary held Buffs.
    fn blocked_damage_scales_follow_the_leader_mark_and_release() {
        let mut snap = crate::c13_tests::basic();
        snap.level_id = "Obt/Roguelike/RO5/DLC1/level_rogue5_sv-10_dlc1".into();
        snap.deploy_script.clear();
        let mut b =
            Battle::new(crate::c10e_tests::data().unwrap(), &snap, NullSink, false).unwrap();
        let owner = enemy(&mut b, "enemy_2110_dyyrzf");
        let blocker = probe(&mut b, 1., 1.5);
        b.world.stats[owner as usize].res = Fp::ZERO;
        b.comp_switch_mode(owner, 1, "text_ready");
        b.world.attrs[owner as usize].raw[Attr::MagicResistance.idx()] = Fp::ZERO;
        b.world.attrs[owner as usize].fin[Attr::MagicResistance.idx()] = Fp::ZERO;
        b.world.stats[owner as usize].res = Fp::ZERO;
        b.world.blocked_by[owner as usize] = Some(blocker);
        b.comp_on_blockee_changed(owner);
        b.comp_update(owner);
        let hp = b.world.hp[blocker as usize];
        b.deal_buff_damage(owner, blocker, Fp::from_int(100), DamageType::Magical);
        assert!(
            ((hp - b.world.hp[blocker as usize]).to_f64() - 150.).abs() < 0.01,
            "{:?}",
            b.refused
        );
        let mut leader = crate::buff::BuffSpec::simple(
            "enemy_dylbgg_buff",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        leader.native_ability_events_empty = true;
        leader.trigger_actions_known_empty = true;
        let sid = b.buffs.register(leader);
        b.add_buff(sid, owner, Some(owner));
        let hp = b.world.hp[blocker as usize];
        b.deal_buff_damage(owner, blocker, Fp::from_int(100), DamageType::Magical);
        assert!(
            ((hp - b.world.hp[blocker as usize]).to_f64() - 200.).abs() < 0.01,
            "{:?}",
            b.refused
        );
        let hp = b.world.hp[owner as usize];
        b.deal_buff_damage(blocker, owner, Fp::from_int(100), DamageType::Magical);
        assert!(
            ((hp - b.world.hp[owner as usize]).to_f64() - 150.).abs() < 0.01,
            "{:?}",
            b.refused
        );
        b.world.blocked_by[owner as usize] = None;
        b.comp_on_blockee_changed(owner);
        b.comp_update(owner);
        let hp = b.world.hp[blocker as usize];
        b.deal_buff_damage(owner, blocker, Fp::from_int(100), DamageType::Magical);
        assert!(((hp - b.world.hp[blocker as usize]).to_f64() - 100.).abs() < 0.01);
    }
}
