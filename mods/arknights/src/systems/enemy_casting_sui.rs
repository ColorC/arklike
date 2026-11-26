//! [STUB Sui part manager] Literal four-part/shared-HP and authored skill
//! blackboards, real holder traps, damage packets and scheduler branches.
use crate::{
    battle::Battle,
    buff::SourceKind,
    data::{Cell, DamageType, GameData, PredefinedInst},
    enemy_casting_sui::{self as sui, Flame, Flight, Head, Holder, Part, Plan},
    event::Sink,
    fp::Fp,
    nodes::{BbRef, Op, Role},
    systems::nodes::Ctx,
    world::{Uid, World},
};
impl<S: Sink> Battle<S> {
    pub(crate) fn init_casting_sui(&mut self, data: &GameData) {
        let result = (|| -> Result<Holder, String> {
            let key = sui::assets()["manager"]["_holderTrapId"]
                .as_str()
                .ok_or("Sui holder id missing")?;
            let raw = &sui::assets()["entities"][key];
            let inst = PredefinedInst {
                alias: "casting_sui_holder".into(),
                hidden: false,
                raw: serde_json::json!({}),
                key: key.into(),
                cell: Cell { row: 0, col: 0 },
                direction: 1,
                level: 1,
                phase: 0,
                potential_rank: 0,
                skill_index: 0,
                main_skill_lvl: 1,
                token: true,
                executed: false,
                creation_refusal: None,
            };
            let profile = crate::predefined::profile_of(raw, &self.level, &inst)?;
            let template = crate::predefined::source_template(
                data,
                &inst,
                raw,
                &self.level.character_runes,
                self.level.rune_map_data.as_ref(),
            )?;
            let index = self.ops.len();
            self.ops.push(template);
            Ok(Holder {
                template: index,
                profile,
                inst,
            })
        })();
        self.enemy_casting_sui.holder = Some(result);
    }
    fn sui_rune_board(&self) -> Vec<(String, f64)> {
        self.level
            .global_env_runes
            .iter()
            .filter(|r| {
                r["blackboard"].as_array().is_some_and(|b| {
                    b.iter().any(|e| {
                        e["key"] == "key" && e["valueStr"] == "env_040_act49side_boss_manager"
                    })
                })
            })
            .flat_map(|r| r["blackboard"].as_array().into_iter().flatten())
            .filter_map(|v| Some((v["key"].as_str()?.into(), v["value"].as_f64()?)))
            .collect()
    }
    fn sui_rune(&self, key: &str) -> Option<Fp> {
        self.sui_rune_board()
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| Fp::from_data(*v))
    }
    fn sui_targets(&self, owner: Uid) -> Vec<Uid> {
        let f = crate::component::TargetFilter {
            same_side: false,
            side_any: false,
            motion: 3,
            category: 1,
            tf: true,
            atf: false,
         selective: None, };
        self.world
            .registered_units
            .iter()
            .copied()
            .filter(|&u| self.world.alive[u as usize] && self.passes(owner, u, f))
            .collect()
    }
    fn sui_focus(&self, owner: Uid, part: &str) -> Option<Cell> {
        let mut ts = self.sui_targets(owner);
        ts.sort_by_key(|&u| {
            let p = self.world.pos[u as usize];
            match part {
                "head" => -p.1,
                "tail" => p.1,
                "left_hand" => -p.0,
                _ => p.0,
            }
        });
        ts.first()
            .map(|&u| World::cell_of(self.world.pos[u as usize]))
            .or_else(|| {
                self.enemy_casting_sui
                    .parts
                    .get(part)
                    .and_then(|p| p.default)
            })
    }
    fn sui_cells(&self, part: &str, at: Cell) -> Vec<Cell> {
        let sealed = self.enemy_casting_sui.sealed.contains(part);
        if sealed && matches!(part, "left_hand" | "right_hand") {
            return vec![];
        }
        // [STUB Act49sideBossApplySkillDamage] Text supplies direction and range
        // reduction, but no exact grid stencil. Assume a 3x3 target footprint;
        // sealed tail narrows to its centre, sealed breath to one column. Breath
        // expands south (decreasing native map Y) from its locked northern target.
        let radius = if sealed { 0 } else { 1 };
        let mut out = vec![];
        for dr in if part == "head" {
            -2..=0
        } else {
            -radius..=radius
        } {
            for dc in -radius..=radius {
                let c = Cell {
                    row: at.row + dr,
                    col: at.col + dc,
                };
                if self.level.tile(c).is_some() {
                    out.push(c);
                }
            }
        }
        out
    }
    fn sui_tile_targets(&self, owner: Uid, cells: &[Cell]) -> Vec<Uid> {
        self.sui_targets(owner)
            .into_iter()
            .filter(|&u| cells.contains(&World::cell_of(self.world.pos[u as usize])))
            .collect()
    }
    fn sui_add_raw(
        &mut self,
        owner: Uid,
        source: Uid,
        raw: &serde_json::Value,
        bb: &dyn Fn(&str) -> Option<f64>,
    ) -> Result<Option<u32>, String> {
        let raw = crate::prefab::buff_of(raw);
        let Some(bound) = crate::component::bind_buff(&raw, bb, true, true)? else {
            return Ok(None);
        };
        let spec = crate::systems::components::spec_of(
            &bound,
            SourceKind::EnemyTalent,
            &mut self.programs,
        );
        let spec = self.buffs.register(spec);
        if !bound.peek.is_empty() {
            self.spec_peek.insert(spec, bound.peek);
        }
        Ok(self.add_buff(spec, owner, Some(source)))
    }
    fn sui_full_buff(&mut self, owner: Uid) -> Result<Option<u32>, String> {
        if !self.enemy_casting_sui.sealed.is_empty() {
            return Ok(None);
        }
        let board = self.sui_rune_board();
        if board.is_empty() {
            return Ok(None);
        }
        let bb = |k: &str| {
            board
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(k))
                .map(|(_, v)| *v)
        };
        let raw = sui::assets()["manager"]["_buffFullyUnsealed"].clone();
        let ratio = self.world.hp[owner as usize].div(self.world.stats[owner as usize].max_hp);
        let id = self.sui_add_raw(owner, owner, &raw, &bb)?;
        self.world.hp[owner as usize] = self.world.stats[owner as usize].max_hp.mul(ratio);
        Ok(id)
    }
    fn sui_sealed(&mut self, part: &str) -> Result<bool, String> {
        if self.enemy_casting_sui.sealed.contains(part) {
            return Ok(true);
        }
        let key = sui::assets()["seal_trap"]
            .as_str()
            .ok_or("Sui seal trap source missing")?;
        // Literal pillar influence is read from an actual surviving pillar in the
        // authored part-room tile mark, never from the enemy prefab ID.
        let found = self.world.registered_units.iter().copied().any(|u| {
            self.world.alive[u as usize]
                && self.world.unit_meta[u as usize].id == key
                && self
                    .level
                    .tile(World::cell_of(self.world.pos[u as usize]))
                    .is_some_and(|t| {
                        t.blackboard.iter().any(|(k, _, s)| {
                            k == "act49side_boss_level_tile_mark" && s.as_deref() == Some(part)
                        })
                    })
        });
        if found {
            self.enemy_casting_sui.sealed.insert(part.into());
            let ids = self
                .enemy_casting_sui
                .parts
                .values_mut()
                .filter_map(|p| p.full_buff.take().zip(p.uid))
                .collect::<Vec<_>>();
            for (id, u) in ids {
                let ratio = self.world.hp[u as usize].div(self.world.stats[u as usize].max_hp);
                self.remove_buff(id, "sui_no_longer_fully_unsealed");
                self.world.hp[u as usize] = self.world.stats[u as usize].max_hp.mul(ratio);
            }
        }
        Ok(found)
    }
    fn sui_holder(&mut self, owner: Uid, part: &str, show: bool) -> Result<bool, String> {
        let old = self
            .enemy_casting_sui
            .parts
            .get(part)
            .and_then(|p| p.holder);
        if !show {
            if let Some(u) = old.filter(|&u| self.world.alive[u as usize]) {
                self.finish_unit(u, None, "sui_holder_lifted");
            }
            if let Some(p) = self.enemy_casting_sui.parts.get_mut(part) {
                p.holder = None;
            }
            return Ok(true);
        }
        if old.is_some_and(|u| self.world.alive[u as usize]) {
            return Ok(true);
        }
        let cell = self
            .enemy_casting_sui
            .parts
            .get(part)
            .and_then(|p| p.default)
            .unwrap_or_else(|| World::cell_of(self.world.pos[owner as usize]));
        if self.level.tile(cell).is_none() {
            return Err("Sui holder default grid outside current map".into());
        }
        let holder = self
            .enemy_casting_sui
            .holder
            .as_ref()
            .ok_or("Sui holder constructor not initialized")?
            .clone()?;
        let mut inst = holder.inst;
        inst.cell = cell;
        inst.alias = format!("sui_holder:{part}:{owner}");
        let before = self.world.len();
        self.spawn_predefined(vec![crate::predefined::Spawn {
            tile_before: None,
            profile: Some(holder.profile),
            template: holder.template,
            inst,
            abn: 0,
            immune: 0,
            combo: 0,
        }]);
        if self.world.len() != before + 1 {
            return Ok(false);
        }
        let uid = before as Uid;
        self.world.unit_meta[uid as usize].token_host = Some(owner);
        self.enemy_casting_sui
            .parts
            .entry(part.into())
            .or_default()
            .holder = Some(uid);
        Ok(true)
    }
    fn sui_impact(&mut self, owner: Uid, at: Cell) -> Result<(), String> {
        let head = self
            .enemy_casting_sui
            .parts
            .get("head")
            .and_then(|p| p.head.clone())
            .ok_or("Sui head configuration missing")?;
        let cells = self.sui_cells("head", at);
        let attack = self.world.stats[owner as usize].atk;
        for target in self.sui_tile_targets(owner, &cells) {
            self.deal_damage_typed(
                owner,
                target,
                attack.mul(head.main),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
                false,
                Some(crate::damage_context::SourceAttackType::SPLASH),
            );
            self.element_add(owner, target, 3, attack.mul(head.main_ep), Fp::ZERO);
        }
        self.enemy_casting_sui.flames.push(Flame {
            owner,
            cells,
            until: self.play_time + head.duration,
            next: self.play_time + head.interval,
            head,
        });
        Ok(())
    }
    fn sui_branch(&mut self, id: &str) -> bool {
        self.move_next_level_branch(&crate::branch_runtime::BranchOp {
            id: id.into(),
            is_loop: true,
            max_valid_enemy_count: -1,
        })
    }
    fn sui_trigger_raw(&mut self, owner: Uid, key: &str) -> Result<(), String> {
        let raw = sui::assets()["manager"][key].clone();
        if raw.is_null() {
            return Err(format!("Sui controller buff {key} missing"));
        }
        self.sui_add_raw(owner, owner, &raw, &|_| None)?;
        Ok(())
    }
    fn sui_sync(&mut self, owner: Uid) -> Result<(), String> {
        if self.enemy_casting_sui.syncing {
            return Ok(());
        }
        let Some(name) = self
            .enemy_casting_sui
            .parts
            .iter()
            .find_map(|(n, p)| (p.uid == Some(owner)).then(|| n.clone()))
        else {
            return Err("Sui HP report has no registered part".into());
        };
        let max = self.world.stats[owner as usize].max_hp;
        if max <= Fp::ZERO {
            return Err("Sui registered maximum HP is zero".into());
        }
        let ratio = self.world.hp[owner as usize]
            .div(max)
            .clamp(Fp::ZERO, Fp::ONE);
        let previous = self.enemy_casting_sui.ratio.unwrap_or(Fp::ONE);
        let lost = (previous - ratio).max(Fp::ZERO);
        self.enemy_casting_sui.ratio = Some(ratio);
        self.enemy_casting_sui.parts.get_mut(&name).unwrap().damage += lost;
        self.enemy_casting_sui.syncing = true;
        let others = self
            .enemy_casting_sui
            .parts
            .values()
            .filter_map(|p| p.uid)
            .filter(|&u| u != owner && self.world.alive[u as usize])
            .collect::<Vec<_>>();
        for u in others {
            let hp = self.world.stats[u as usize].max_hp.mul(ratio);
            let old = self.world.hp[u as usize];
            if hp < old {
                self.node_damage(crate::systems::damage::NodePacket {
                    src: None,
                    at: u,
                    dst: u,
                    atk: old - hp,
                    dtype: DamageType::True,
                    attack_type: None,
                    calc: false,
                    skip: true,
                    unhurtable: false,
                    ignore_for_sp: true,
                });
            } else if hp > old {
                self.heal_ex(None, u, hp - old, true);
            }
        }
        self.enemy_casting_sui.syncing = false;
        if let Some(limit) = self.sui_rune("break_hp_ratio") {
            if self.enemy_casting_sui.parts[&name].damage >= limit
                && self.world.alive[owner as usize]
            {
                self.enemy_casting_sui.parts.get_mut(&name).unwrap().damage = Fp::ZERO;
                self.sui_trigger_raw(owner, "_buffTriggerBossBreak")?;
            }
        }
        for (i, key) in ["sync_attack_hp_ratio_1", "sync_attack_hp_ratio_2"]
            .iter()
            .enumerate()
        {
            if self
                .sui_rune(key)
                .is_some_and(|limit| previous > limit && ratio <= limit)
                && self.enemy_casting_sui.triggers.insert(i)
            {
                let parts = self
                    .enemy_casting_sui
                    .parts
                    .iter()
                    .filter_map(|(n, p)| p.uid.map(|u| (n.clone(), u)))
                    .collect::<Vec<_>>();
                for (n, u) in parts {
                    if !self.world.alive[u as usize] {
                        continue;
                    }
                    let key = match n.as_str() {
                        "head" => "_buffTriggerHeadBossSkill",
                        "tail" => "_buffTriggerTailBossSkill",
                        "left_hand" => "_buffTriggerLeftHandBossSkill",
                        _ => "_buffTriggerRigthHandBossSkill",
                    };
                    self.sui_trigger_raw(u, key)?;
                }
                self.sui_branch(if i == 0 {
                    "hp_ratio_branch_1"
                } else {
                    "hp_ratio_branch_2"
                });
            }
        }
        Ok(())
    }
    pub(crate) fn casting_sui_owner_finished(&mut self, owner: Uid) {
        if self
            .enemy_casting_sui
            .parts
            .values()
            .any(|p| p.uid == Some(owner))
        {
            if let Err(e) = self.sui_sync(owner) {
                self.refuse(crate::backend::Mech::Component, e);
            }
        }
    }
    pub(crate) fn casting_sui_tick(&mut self) {
        let flights = std::mem::take(&mut self.enemy_casting_sui.flights);
        for f in flights {
            if self.play_time < f.at {
                self.enemy_casting_sui.flights.push(f);
            } else if let Err(e) = self.sui_impact(f.owner, f.cell) {
                self.refuse(crate::backend::Mech::Component, e);
            }
        }
        let flames = std::mem::take(&mut self.enemy_casting_sui.flames);
        for mut f in flames {
            while f.next <= self.play_time && f.next < f.until {
                let attack = self.world.stats[f.owner as usize].atk;
                for target in self.sui_tile_targets(f.owner, &f.cells) {
                    self.deal_damage_typed(
                        f.owner,
                        target,
                        attack.mul(f.head.dot),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                        true,
                        Some(crate::damage_context::SourceAttackType::BUFF),
                    );
                    self.element_add(f.owner, target, 3, attack.mul(f.head.dot_ep), Fp::ZERO);
                }
                f.next += f.head.interval;
            }
            if self.play_time < f.until {
                self.enemy_casting_sui.flames.push(f);
            }
        }
        let jobs = std::mem::take(&mut self.enemy_casting_sui.tail_jobs);
        for (at, owner) in jobs {
            if self.play_time < at {
                self.enemy_casting_sui.tail_jobs.push((at, owner));
            } else if self.world.alive[owner as usize] {
                self.sui_branch("tail_kill_unit");
            }
        }
        if self
            .enemy_casting_sui
            .kill_at
            .is_some_and(|t| self.play_time >= t)
        {
            self.enemy_casting_sui.kill_at = None;
            let white = sui::assets()["manager"]["_enemyWhiteList"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let targets = self
                .world
                .registered_units
                .iter()
                .copied()
                .filter(|&u| {
                    self.world.alive[u as usize]
                        && self.enemy_host(u)
                        && !white.iter().any(|s| {
                            s.as_str() == Some(self.world.unit_meta[u as usize].id.as_str())
                        })
                })
                .collect::<Vec<_>>();
            for u in targets {
                self.suicide(u, true, true);
            }
        }
    }
    pub(crate) fn run_casting_sui_op(&mut self, cx: &Ctx, p: &Plan) -> bool {
        let result = (|| -> Result<bool, String> {
            match p {
                Plan::Default { owner, part, cell } => {
                    let Some(_) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let state = self
                        .enemy_casting_sui
                        .parts
                        .entry(part.clone())
                        .or_default();
                    state.default = Some(*cell);
                    state.focus = Some(*cell);
                    Ok(true)
                }
                Plan::Register { owner, part, head } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    if head
                        .as_ref()
                        .is_some_and(|h| h.interval <= Fp::ZERO || h.duration < Fp::ZERO)
                    {
                        return Err("Sui head periodic timing invalid".into());
                    }
                    let full = self.sui_full_buff(u)?;
                    let state = self
                        .enemy_casting_sui
                        .parts
                        .entry(part.clone())
                        .or_default();
                    state.uid = Some(u);
                    state.head = head.clone();
                    state.full_buff = full;
                    Ok(true)
                }
                Plan::Sealed { part } => self.sui_sealed(part),
                Plan::Focus { owner, part } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let cell = self
                        .sui_focus(u, part)
                        .ok_or("Sui skill has neither real target nor authored default grid")?;
                    self.enemy_casting_sui
                        .parts
                        .entry(part.clone())
                        .or_default()
                        .focus = Some(cell);
                    Ok(true)
                }
                Plan::Warning { part, show } => {
                    self.enemy_casting_sui
                        .parts
                        .entry(part.clone())
                        .or_default()
                        .warning = *show;
                    Ok(true)
                }
                Plan::Holder { owner, part, show } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    self.sui_holder(u, part, *show)
                }
                Plan::Damage {
                    owner,
                    part,
                    dtype,
                    scale,
                } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let at = self
                        .enemy_casting_sui
                        .parts
                        .get(part)
                        .and_then(|p| p.focus)
                        .ok_or("Sui skill focus not locked")?;
                    let cells = self.sui_cells(part, at);
                    let scale = if part == "tail" && self.enemy_casting_sui.sealed.contains(part) {
                        // Text specifies reduced tail damage but gives no
                        // scalar; assume half while sealed, without fitting.
                        scale.mul(Fp::from_ratio(1, 2))
                    } else {
                        *scale
                    };
                    for target in self.sui_tile_targets(u, &cells) {
                        self.deal_damage_typed(
                            u,
                            target,
                            self.world.stats[u as usize].atk.mul(scale),
                            *dtype,
                            Fp::ZERO,
                            Fp::ZERO,
                            false,
                            Some(crate::damage_context::SourceAttackType::SPLASH),
                        );
                    }
                    Ok(true)
                }
                Plan::Breath { owner } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let state = self
                        .enemy_casting_sui
                        .parts
                        .get("head")
                        .ok_or("Sui head not registered")?;
                    let cell = state.focus.ok_or("Sui head focus not locked")?;
                    let source = state
                        .default
                        .map(crate::route::centre)
                        .unwrap_or(self.world.pos[u as usize]);
                    let move_fields = &sui::assets()["projectile"]
                        .as_array()
                        .ok_or("Sui projectile components absent")?
                        .iter()
                        .find(|c| c["class"] == "AdvancedMovement")
                        .ok_or("Sui projectile movement missing")?["fields"];
                    let speed = Fp::from_data(
                        move_fields["_speed"]
                            .as_f64()
                            .ok_or("Sui projectile speed missing")?,
                    );
                    if speed <= Fp::ZERO {
                        return Err("Sui projectile speed nonpositive".into());
                    }
                    let time = crate::route::distance(source, crate::route::centre(cell))
                        .div(speed)
                        + Fp::from_data(move_fields["_delayAfterReached"].as_f64().unwrap_or(0.));
                    self.enemy_casting_sui.flights.push(Flight {
                        owner: u,
                        cell,
                        at: self.play_time + time.min(Fp::from_int(10)),
                    });
                    Ok(true)
                }
                Plan::Impact { owner } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let at = self
                        .enemy_casting_sui
                        .parts
                        .get("head")
                        .and_then(|p| p.focus)
                        .ok_or("Sui head focus missing")?;
                    self.sui_impact(u, at)?;
                    Ok(true)
                }
                Plan::Sync { owner } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    self.sui_sync(u)?;
                    Ok(true)
                }
                Plan::TailInterval { value } => {
                    if *value <= Fp::ZERO {
                        return Err("Sui tail interval nonpositive".into());
                    }
                    self.enemy_casting_sui.tail_interval = Some(*value);
                    Ok(true)
                }
                Plan::TailCharge { owner, count } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let interval = self
                        .enemy_casting_sui
                        .tail_interval
                        .ok_or("Sui tail interval not configured")?;
                    let mut at = self
                        .enemy_casting_sui
                        .tail_jobs
                        .iter()
                        .filter(|(_, o)| *o == u)
                        .map(|(t, _)| *t)
                        .max()
                        .unwrap_or(self.play_time);
                    for _ in 0..*count {
                        at += interval;
                        self.enemy_casting_sui.tail_jobs.push((at, u));
                    }
                    Ok(true)
                }
                Plan::Finish { owner, kill, end } => {
                    let Some(_) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    self.enemy_casting_sui.kill_at = Some(self.play_time + *kill);
                    self.enemy_casting_sui.finish_at = Some(self.play_time + *end);
                    Ok(true)
                }
                Plan::Write { owner, value } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let cell = World::cell_of(self.world.pos[u as usize]);
                    let tile = self
                        .level
                        .tile(cell)
                        .ok_or("word write target tile missing")?;
                    if tile.key != "tile_character" {
                        return Ok(false);
                    }
                    let index = (cell.row * self.level.width + cell.col) as usize;
                    let bb = &mut self.level.tiles[index].blackboard;
                    bb.retain(|(k, _, _)| k != "zi_tile_type");
                    // Literal local WordTile representation: retain the
                    // serialized enum name and use Empty/Pure/Carp order for
                    // the numeric slot (assumption; no source enum body).
                    let numeric = match value.as_str() {
                        "Empty" => 0.,
                        "Pure" => 1.,
                        "Carp" => 2.,
                        _ => return Err("unsupported authored WordTile type".into()),
                    };
                    bb.push(("zi_tile_type".into(), numeric, Some(value.clone())));
                    Ok(true)
                }
                Plan::Ember { owner } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let at = World::cell_of(self.world.pos[u as usize]);
                    Ok(self
                        .enemy_casting_sui
                        .flames
                        .iter()
                        .any(|f| self.play_time < f.until && f.cells.contains(&at)))
                }
                Plan::Sacrifice { owner } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let ids = sui::assets()["sacrifice_ids"]
                        .as_array()
                        .ok_or("sacrifice source IDs missing")?;
                    let pos = self.world.pos[u as usize];
                    let target = self
                        .world
                        .registered_units
                        .iter()
                        .copied()
                        .filter(|&t| {
                            t != u
                                && self.world.alive[t as usize]
                                && self.enemy_host(t)
                                && self.world.side[t as usize] == self.world.side[u as usize]
                                && ids.iter().any(|id| {
                                    id.as_str()
                                        == Some(self.world.unit_meta[t as usize].id.as_str())
                                })
                        })
                        .min_by_key(|&t| crate::route::distance(pos, self.world.pos[t as usize]));
                    let Some(target) = target else {
                        return Ok(false);
                    };
                    self.suicide(target, true, true);
                    let key = sui::assets()["shield_controller_key"]
                        .as_str()
                        .ok_or("sacrifice controller key absent")?
                        .to_string();
                    Ok(self.run_list(
                        &Ctx {
                            target: Some(u),
                            ..*cx
                        },
                        &[Op::TriggerBuffsByKeys {
                            at: Role::Target,
                            keys: vec![key],
                            exclude: false,
                            exclude_all: false,
                            force: true,
                            all: false,
                        }],
                    ))
                }
                Plan::Shield { source, slot, mask } => {
                    if source.is_some_and(|r|self.node_role(cx,r).is_none()){return Ok(false);}
                    let Some(b) = cx.buff else {
                        return Ok(false);
                    };
                    let Some(m) = cx.modk else {
                        return Ok(false);
                    };
                    if !m.damage || m.cancelled || m.value<=Fp::ZERO || mask.is_some_and(|mask| !mask.contains(m.dtype)) {
                        return Ok(false);
                    }
                    let base = cx
                        .packet_base
                        .ok_or("BlockDamage ordinary packet missing")?;
                    let damage = self
                        .packet_value
                        .unwrap_or_else(|| base.mul(self.packet_scale));
                    let left = slot.map(|slot| self.bb_get(b, BbRef::Rt(slot))
                        .map(Fp::from_f32).ok_or("BlockDamage dynamic pool missing"))
                        .transpose()?;
                    let (remaining, pool) = crate::enemy_passive_templates::block_packet(damage,left);
                    self.node_blocked += damage - remaining;
                    self.packet_value=Some(remaining);
                    if let (Some(slot),Some(pool))=(slot,pool) { self.bb_set(b,*slot,pool.to_f64() as f32); }
                    Ok(true)
                }
                Plan::StrCheck {
                    owner,
                    left,
                    right,
                    equal,
                    ignore_case,
                } => {
                    let Some(_) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let same = match (left, right) {
                        (Some(a), Some(b)) => {
                            if *ignore_case {
                                a.eq_ignore_ascii_case(b)
                            } else {
                                a == b
                            }
                        }
                        (None, None) => true,
                        _ => false,
                    };
                    Ok(same == *equal)
                }
            }
        })();
        match result {
            Ok(v) => v,
            Err(e) => {
                self.refuse(crate::backend::Mech::Component, e);
                false
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        event::{NullSink, Side},
    };
    fn field() -> (Battle<NullSink>, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
        raw[Attr::Atk.idx()] = Fp::from_int(100);
        raw[Attr::Def.idx()] = Fp::ZERO;
        let u = b.world.spawn(
            Side::Enemy,
            1,
            crate::route::centre(Cell { row: 1, col: 1 }),
            AttrSet::new(raw),
        );
        b.buffs.ensure_owner(u);
        b.world.enemy[u as usize] = Some(crate::world::EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.live_enemies.push(u);
        b.sched.wave_live += 1;
        (b, u)
    }
    fn ally(b: &mut Battle<NullSink>, owner: Uid, cell: Cell) -> Uid {
        let u = b.world.spawn(
            Side::Ally,
            1,
            crate::route::centre(cell),
            b.world.attrs[owner as usize],
        );
        b.buffs.ensure_owner(u);
        b.world.unit_meta[u as usize].actual_character = true;
        u
    }
    fn cx(u: Uid) -> Ctx {
        Ctx {
            target: Some(u),
            source: Some(u),
            ..Default::default()
        }
    }
    fn bound(
        prefab: &str,
        template: &str,
        bb: &dyn Fn(&str) -> Option<f64>,
    ) -> crate::component::CBuff {
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy(prefab).unwrap(),
            prefab,
        )
        .unwrap();
        let pb = p
            .comps
            .iter()
            .flat_map(|c| c.buffs.values().flatten())
            .find(|b| b.template == template)
            .unwrap();
        crate::component::bind_buff(pb, bb, true, true)
            .unwrap()
            .unwrap()
    }
    fn add(b: &mut Battle<NullSink>, u: Uid, cb: &crate::component::CBuff) -> u32 {
        let sp = crate::systems::components::spec_of(cb, SourceKind::EnemyTalent, &mut b.programs);
        let sp = b.buffs.register(sp);
        b.add_buff(sp, u, Some(u)).unwrap()
    }
    fn near(a: Fp, n: f64) {
        assert!((a.to_f64() - n).abs() < 0.001, "{a:?} != {n}");
    }
    #[test] // TEXT enemy_1583_suizzh ComeTheClaws atk_scale "以最东的友方单位为目标，对范围内所有友方单位造成高额物理伤害": native directional target and 2.2 blackboard scale.
    fn claws_lock_real_eastern_target_hit_its_area_and_stop_when_sealed() {
        let (mut b, u) = field();
        let east = ally(&mut b, u, Cell { row: 2, col: 6 });
        let nearby = ally(&mut b, u, Cell { row: 2, col: 5 });
        let west = ally(&mut b, u, Cell { row: 2, col: 2 });
        assert!(b.run_casting_sui_op(
            &cx(u),
            &Plan::Register {
                owner: Role::Target,
                part: "left_hand".into(),
                head: None
            }
        ));
        assert!(b.run_casting_sui_op(
            &cx(u),
            &Plan::Focus {
                owner: Role::Target,
                part: "left_hand".into()
            }
        ));
        assert_eq!(
            b.enemy_casting_sui.parts["left_hand"].focus,
            Some(World::cell_of(b.world.pos[east as usize]))
        );
        let damage = Plan::Damage {
            owner: Role::Target,
            part: "left_hand".into(),
            dtype: DamageType::Physical,
            scale: Fp::from_data(2.2),
        };
        assert!(b.run_casting_sui_op(&cx(u), &damage));
        near(b.world.hp[east as usize], 9780.);
        near(b.world.hp[nearby as usize], 9780.);
        near(b.world.hp[west as usize], 10000.);
        let pillar = b.world.spawn(
            Side::Ally,
            1,
            crate::route::centre(Cell { row: 1, col: 1 }),
            b.world.attrs[u as usize],
        );
        b.buffs.ensure_owner(pillar);
        b.world.unit_meta[pillar as usize].id = sui::assets()["seal_trap"].as_str().unwrap().into();
        let idx = (b.level.width + 1) as usize;
        b.level.tiles[idx].blackboard.push((
            "act49side_boss_level_tile_mark".into(),
            0.,
            Some("left_hand".into()),
        ));
        assert!(b.run_casting_sui_op(
            &cx(u),
            &Plan::Sealed {
                part: "left_hand".into()
            }
        ));
        assert!(b.run_casting_sui_op(&cx(u), &damage));
        near(b.world.hp[east as usize], 9780.);
    }
    #[test] // TEXT enemy_1582_suisho FireBreath "喷吐火焰造成法术伤害和灼燃损伤，向南爆开持续25秒": actual speed10, main1.8/EP0.45 and 0.5s DoT0.2/EP0.1.
    fn head_flight_arrives_then_runs_the_full_authored_dot_window() {
        let (mut b, u) = field();
        let target = ally(&mut b, u, Cell { row: 4, col: 4 });
        let south = ally(&mut b, u, Cell { row: 3, col: 4 });
        let outside = ally(&mut b, u, Cell { row: 1, col: 7 });
        let head = Head {
            main: Fp::from_data(1.8),
            dot: Fp::from_data(0.2),
            main_ep: Fp::from_data(0.45),
            dot_ep: Fp::from_data(0.1),
            duration: Fp::from_int(25),
            interval: Fp::from_data(0.5),
        };
        assert!(b.run_casting_sui_op(
            &cx(u),
            &Plan::Default {
                owner: Role::Target,
                part: "head".into(),
                cell: Cell { row: 1, col: 1 }
            }
        ));
        assert!(b.run_casting_sui_op(
            &cx(u),
            &Plan::Register {
                owner: Role::Target,
                part: "head".into(),
                head: Some(head)
            }
        ));
        assert!(b.run_casting_sui_op(
            &cx(u),
            &Plan::Focus {
                owner: Role::Target,
                part: "head".into()
            }
        ));
        assert!(b.run_casting_sui_op(
            &cx(u),
            &Plan::Breath {
                owner: Role::Target
            }
        ));
        let at = b.enemy_casting_sui.flights[0].at;
        b.play_time = at - Fp::from_data(0.0001);
        b.casting_sui_tick();
        near(b.world.hp[target as usize], 10000.);
        b.play_time = at;
        b.casting_sui_tick();
        near(b.world.hp[target as usize], 9820.);
        near(b.world.hp[south as usize], 9820.);
        near(b.world.hp[outside as usize], 10000.);
        let ember = b.world.spawn(
            Side::Enemy,
            1,
            b.world.pos[target as usize],
            b.world.attrs[u as usize],
        );
        b.buffs.ensure_owner(ember);
        b.world.enemy[ember as usize] = b.world.enemy[u as usize];
        b.live_enemies.push(ember);
        b.sched.wave_live += 1;
        assert!(b.run_casting_sui_op(
            &cx(ember),
            &Plan::Ember {
                owner: Role::Target
            }
        ));
        b.play_time = at + Fp::from_int(25);
        b.casting_sui_tick();
        near(b.world.hp[target as usize], 8840.);
        near(b.world.element[target as usize].bar[3], 535.);
        assert!(!b.run_casting_sui_op(
            &cx(ember),
            &Plan::Ember {
                owner: Role::Target
            }
        ));
        assert!(b.enemy_casting_sui.flames.is_empty());
    }
    #[test] // TEXT enemy_sui_report_damage "四个部位共享生命值": the original ON_APPLIED_MODIFIER graph synchronizes actual settled HP through ordinary packets.
    fn original_hp_report_keeps_shared_ratio_without_recursive_damage_reports() {
        let (mut b, u) = field();
        let other = b.world.spawn(
            Side::Enemy,
            1,
            crate::route::centre(Cell { row: 1, col: 2 }),
            b.world.attrs[u as usize],
        );
        b.buffs.ensure_owner(other);
        b.world.enemy[other as usize] = b.world.enemy[u as usize];
        b.live_enemies.push(other);
        b.sched.wave_live += 1;
        for (name, owner) in [("head", u), ("tail", other)] {
            assert!(b.run_casting_sui_op(
                &cx(owner),
                &Plan::Register {
                    owner: Role::Target,
                    part: name.into(),
                    head: None
                }
            ));
            let report = bound("enemy_1582_suisho", "enemy_sui_report_damage", &|_| None);
            add(&mut b, owner, &report);
        }
        assert!(b.node_damage(crate::systems::damage::NodePacket {
            src: None,
            at: u,
            dst: u,
            atk: Fp::from_int(100),
            dtype: DamageType::True,
            attack_type: None,
            calc: false,
            skip: false,
            unhurtable: false,
            ignore_for_sp: true
        }));
        near(b.world.hp[u as usize], 9900.);
        near(b.world.hp[other as usize], 9900.);
        assert!(!b.enemy_casting_sui.syncing);
    }
    #[test] // TEXT enemy_suisho passive "部位抬起后不再使所在地块不可部署、不可通行": original holder trap has a real UID and only its own tile layer is restored.
    fn real_holder_locate_and_finish_restore_owned_options_preserving_foreign_fields() {
        let (mut b, u) = field();
        let cell = Cell { row: 1, col: 1 };
        let idx = (b.level.width + 1) as usize;
        let before = crate::tile_options::current(&b.level.tiles[idx]).unwrap();
        assert!(b.run_casting_sui_op(
            &cx(u),
            &Plan::Default {
                owner: Role::Target,
                part: "head".into(),
                cell
            }
        ));
        assert!(b.run_casting_sui_op(
            &cx(u),
            &Plan::Register {
                owner: Role::Target,
                part: "head".into(),
                head: None
            }
        ));
        assert!(
            b.run_casting_sui_op(
                &cx(u),
                &Plan::Holder {
                    owner: Role::Target,
                    part: "head".into(),
                    show: true
                }
            ),
            "{:?}",
            b.refused
        );
        let holder = b.enemy_casting_sui.parts["head"].holder.unwrap();
        assert!(b.world.alive[holder as usize]);
        assert_eq!(b.world.unit_meta[holder as usize].id, "trap_293_suishan");
        assert_eq!(b.op_at_cell[idx], Some(holder));
        assert_eq!(b.level.tiles[idx].buildable, 0);
        assert!(
            crate::tile_options::current(&b.level.tiles[idx])
                .unwrap()
                .obstacle_like
        );
        b.level.tiles[idx].advanced_buildable_mask = 16;
        assert!(b.run_casting_sui_op(
            &cx(u),
            &Plan::Holder {
                owner: Role::Target,
                part: "head".into(),
                show: false
            }
        ));
        assert!(!b.world.alive[holder as usize]);
        assert_eq!(b.op_at_cell[idx], None);
        let after = crate::tile_options::current(&b.level.tiles[idx]).unwrap();
        assert_eq!(after.buildable, before.buildable);
        assert_eq!(after.passable, before.passable);
        assert_eq!(after.obstacle_like, before.obstacle_like);
        assert_eq!(after.advanced, 16);
    }
    #[test] // TEXT enemy_10171_ssttz ShieldCtrl.scale "每次成功吸收后获得屏障": actual same-side food is consumed, the original shield-controller graph receives the trigger and its dynamic pool blocks real damage.
    fn sacrifice_feeds_the_original_dynamic_shield_and_does_not_consume_other_enemies() {
        let (mut b, u) = field();
        let control = bound(
            "enemy_10171_ssttz",
            "enemy_ssttz_shield_ctrl",
            &|k| match k {
                "scale" => Some(0.05),
                "max_scale" => Some(0.5),
                _ => None,
            },
        );
        add(&mut b, u, &control);
        let prey = b.world.spawn(
            Side::Enemy,
            1,
            crate::route::centre(Cell { row: 1, col: 2 }),
            b.world.attrs[u as usize],
        );
        b.buffs.ensure_owner(prey);
        b.world.enemy[prey as usize] = b.world.enemy[u as usize];
        b.live_enemies.push(prey);
        b.sched.wave_live += 1;
        b.world.unit_meta[prey as usize].id = "enemy_3013_tjglb".into();
        let unrelated = b.world.spawn(
            Side::Enemy,
            1,
            crate::route::centre(Cell { row: 1, col: 1 }),
            b.world.attrs[u as usize],
        );
        b.buffs.ensure_owner(unrelated);
        b.world.enemy[unrelated as usize] = b.world.enemy[u as usize];
        b.live_enemies.push(unrelated);
        b.sched.wave_live += 1;
        assert!(
            b.run_casting_sui_op(
                &cx(u),
                &Plan::Sacrifice {
                    owner: Role::Target
                }
            ),
            "{:?}",
            b.refused
        );
        assert!(!b.world.alive[prey as usize]);
        assert!(b.world.alive[unrelated as usize]);
        let shield = b.buffs.by_owner[u as usize]
            .iter()
            .copied()
            .find(|&id| {
                !b.buffs.insts[id as usize].finished
                    && b.buffs.spec_of(id).key == "enemy_ssttz[shield]"
            })
            .expect("original 5% max-HP shield");
        let slot = b
            .buffs
            .spec_of(shield)
            .graph
            .as_ref()
            .unwrap()
            .rt_keys
            .iter()
            .position(|k| k == "dynamic")
            .unwrap() as u8;
        near(
            Fp::from_f32(b.bb_get(shield, BbRef::Rt(slot)).unwrap()),
            500.,
        );
        assert!(b.node_damage(crate::systems::damage::NodePacket {
            src: None,
            at: u,
            dst: u,
            atk: Fp::from_int(600),
            dtype: DamageType::True,
            attack_type: None,
            calc: false,
            skip: false,
            unhurtable: false,
            ignore_for_sp: true
        }));
        near(b.world.hp[u as usize], 9900.);
        assert!(b.buffs.insts[shield as usize].finished);
    }
}
