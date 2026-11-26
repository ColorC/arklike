//! [STUB spatial GlobalBuff] Tile auras attach normal Buff instances and
//! release them on leaving the selected region or removing the global Host.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind, ABN_CAMOUFLAGE},
    data::Cell,
    event::Sink,
    fp::Fp,
    nodes::{Ev, Graph, Op},
    relic::Bb,
    relic_global_remaining_spatial::{self as spatial, Plan},
    world::{Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[derive(Default)]
pub(crate) struct Runtime {
    pub hosts: Vec<Host>,
    pub earned_candle_holders: BTreeSet<String>,
    pub lightning_claimed: bool,
}
pub(crate) struct Host {
    pub plan: Plan,
    pub cells: Vec<Cell>,
    pub spec: u32,
    pub held: BTreeMap<Uid, u32>,
    pub deployed: BTreeSet<Uid>,
    pub active: bool,
    pub chosen: Option<Uid>,
}
fn modifiers(bb: &Bb) -> Vec<(Attr, FormulaItem, Fp)> {
    [
        Attr::Atk,
        Attr::Def,
        Attr::MaxHp,
        Attr::BlockCnt,
        Attr::AttackSpeed,
        Attr::MagicResistance,
        Attr::HpRecoveryPerSecByMaxHpRatio,
    ]
    .into_iter()
    .filter_map(|a| {
        bb.num(a.bb_key()).map(|v| {
            (
                a,
                if matches!(a, Attr::Atk | Attr::Def | Attr::MaxHp) {
                    FormulaItem::Multiplier
                } else {
                    FormulaItem::Addition
                },
                Fp::from_data(v),
            )
        })
    })
    .collect()
}
impl<S: Sink> Battle<S> {
    // [STUB SharedRandomTileGlobalBuff] Per-battle union of real producers;
    // independently selected classes and RemovableSharedRandomTile do not
    // participate in this class's static binding list.
    pub(crate) fn shared_global_cells(&self) -> Vec<Cell> {
        let mut cells = Vec::new();
        for cell in self.relic_spatial.hosts.iter()
            .filter(|h| h.active && h.plan.class == "SharedRandomTileGlobalBuff")
            .flat_map(|h| h.cells.iter().copied())
            .chain(self.enemy_environment_tiles.globals.values()
                .filter(|h| h.shared.is_some())
                .flat_map(|h| h.cells.keys().map(|&(row,col)| Cell {row,col}))) {
            if !cells.contains(&cell) { cells.push(cell); }
        }
        cells
    }

    pub(crate) fn shared_environment_spec(&mut self, prefab: &str, speed: Fp) -> Result<(u32,i64), String> {
        let mut plan = if let Some(h) = self.relic_spatial.hosts.iter()
            .find(|h| h.active && h.plan.key == prefab && h.plan.class == "SharedRandomTileGlobalBuff") {
            h.plan.clone()
        } else {
            // [STUB CreateTileBindingGlobalBuff] This producer's description
            // and blackboard supply only the allied penalty. Without an
            // installed global row, do not invent an enemy blackboard value.
            let native = crate::template::prefabs().globals.get(prefab)
                .and_then(|p|p.parts.first()).and_then(|p|p.buffs.first())
                .ok_or("shared tile prefab payload missing")?;
            let mut spec = BuffSpec::simple(&native.buff_key, SourceKind::EnemyTalent, None,
                vec![(Attr::AttackSpeed,FormulaItem::Addition,speed)]);
            spec.trigger_actions_known_empty = true;
            spec.native_ability_events_empty = true;
            return Ok((self.buffs.register(spec),crate::event::Side::Ally.mask()));
        };
        if let Some(item) = plan.bb.items.iter_mut().find(|i| i.0 == "attack_speed") { item.1 = speed.to_f64(); }
        let spec = spatial::shared_spec(&plan, SourceKind::EnemyTalent)?;
        let side = crate::template::prefabs().globals[prefab].parts[0].target_side;
        Ok((self.buffs.register(spec),side))
    }

    pub fn install_relic_spatial(&mut self, plan: &Plan) {
        self.install_relic_spatial_with_source(plan, SourceKind::Relic);
    }
    pub(crate) fn install_relic_spatial_with_source(&mut self, plan: &Plan, source: SourceKind) {
        let cells = if plan.class == "SharedRandomTileGlobalBuff" {
            let result = spatial::shared_input(self.relic_buff_event_runtime.meta.get("sharedRandomTiles"))
                .and_then(|input| match input {
                    Some(cells) if cells.iter().all(|&c| spatial::shared_legal(plan, &self.level, c)) => Ok(cells),
                    Some(_) => Err("shared random tile is not a legal map candidate".into()),
                    None => spatial::select_shared(plan, &self.level, &self.shared_global_cells(), &mut self.rng),
                });
            match result {
                Ok(cells) => cells,
                Err(why) => { self.refuse(crate::backend::Mech::RelicRowRefused, why); return; }
            }
        } else {
            match spatial::select(plan, &self.level, &mut self.rng) {
                Ok(c) => c,
                Err(e) => {
                    self.refuse(crate::backend::Mech::RelicRowRefused, e);
                    return;
                }
            }
        };
        if cells.iter().any(|&c| self.level.tile(c).is_none()) {
            self.refuse(
                crate::backend::Mech::RelicRowRefused,
                "shared random tile outside the real map".into(),
            );
            return;
        }
        let mut spec = if plan.class == "SharedRandomTileGlobalBuff" {
            match spatial::shared_spec(plan, source) {
                Ok(spec) => spec,
                Err(why) => { self.refuse(crate::backend::Mech::RelicRowRefused, why); return; }
            }
        } else { BuffSpec::simple(
            format!("spatial:{}", plan.key),
            source,
            None,
            modifiers(&plan.bb),
        ) };
        let native = &crate::template::prefabs().globals[&plan.key].parts[0].buffs[0];
        spec.override_type = crate::buff::OverrideType::from_native(native.override_type);
        spec.override_key = if native.disable_override {
            String::new()
        } else if native.override_key.is_empty() {
            native.buff_key.clone()
        } else {
            native.override_key.clone()
        };
        spec.max_stack = native.max_stack as i32;
        if plan.key == "rogue_3_camouflagrange" {
            spec.abnormal = ABN_CAMOUFLAGE;
            spec.native_abnormal_flags =
                crate::relic_buff_events::native_status_mask(ABN_CAMOUFLAGE);
        }
        let mut g = Graph::default();
        for ev in [
            Ev::BuffStart,
            Ev::BuffFinish,
            Ev::BuffTrigger,
            Ev::SkillStart,
            Ev::TakeDamage,
            Ev::OutputAtkOrHeal,
        ] {
            g.events.push((
                ev,
                vec![Op::RelicEvent {
                    key: format!("spatial:{}", plan.key),
                    bb: plan.bb.clone(),
                    event: ev,
                }],
            ));
        }
        let period = if plan.key == "rogue_5_relic_legacy_140[camouflage]" {
            Fp::from_data(0.1)
        } else {
            Fp::ONE
        };
        g.trigger = Some((period, period));
        if plan.class != "SharedRandomTileGlobalBuff" { spec.graph = Some(Arc::new(g)); }
        let id = self.buffs.register(spec);
        self.relic_spatial.hosts.push(Host {
            plan: plan.clone(),
            cells,
            spec: id,
            held: BTreeMap::new(),
            deployed: BTreeSet::new(),
            active: true,
            chosen: None,
        });
    }
    pub fn relic_earned_candle_holders(&self) -> Vec<String> {
        self.relic_spatial
            .earned_candle_holders
            .iter()
            .cloned()
            .collect()
    }
    pub fn relic_selected_tiles(&self, key: &str) -> Vec<Cell> {
        if self.relic_spatial.hosts.iter().any(|h| h.active && h.plan.key.eq_ignore_ascii_case(key) && h.plan.class == "SharedRandomTileGlobalBuff") {
            return self.shared_global_cells();
        }
        self.relic_spatial
            .hosts
            .iter()
            .filter(|h| h.active && h.plan.key.eq_ignore_ascii_case(key))
            .flat_map(|h| h.cells.clone())
            .collect()
    }
    pub fn remove_relic_tile_host(&mut self, key: &str) {
        for h in &mut self.relic_spatial.hosts {
            if h.plan.key.eq_ignore_ascii_case(key) {
                h.active = false
            }
        }
        self.tick_relic_spatial();
        // A node-produced global can have inherited this row's blackboard.
        // Rebind its ordinary payload when that row is removed, so a relic
        // enemy penalty cannot survive in an independent tile producer.
        let keys: Vec<_> = self.enemy_environment_tiles.globals.iter()
            .filter(|(_,host)| host.shared.as_ref().is_some_and(|(prefab,_)|prefab.eq_ignore_ascii_case(key)))
            .map(|(key,_)|key.clone()).collect();
        for key in keys {
            let mut host = self.enemy_environment_tiles.globals.remove(&key).unwrap();
            for (_,buff) in std::mem::take(&mut host.held) { self.remove_buff(buff,"global_source_removed"); }
            let (prefab,speed) = host.shared.as_ref().unwrap();
            match self.shared_environment_spec(prefab,*speed) {
                Ok((spec,side)) => { host.spec=spec; host.target_side=side; }
                Err(why) => { self.refuse(crate::backend::Mech::RelicRowRefused,why); continue; }
            }
            self.enemy_environment_tiles.globals.insert(key,host);
        }
        self.sync_environment_tile_globals();
    }
    pub(crate) fn tick_relic_spatial(&mut self) {
        let shared = self.shared_global_cells();
        let mut hosts = std::mem::take(&mut self.relic_spatial.hosts);
        for h in &mut hosts {
            let mut wanted = BTreeSet::new();
            if h.active {
                for u in 0..self.world.alive.len() {
                    if !self.world.alive[u] {
                        continue;
                    }
                    let part = &crate::template::prefabs().globals[&h.plan.key].parts[0];
                    if self.world.side[u].mask() & part.target_side == 0 {
                        continue;
                    }
                    if let Some(enemy) = self.world.enemy[u].as_ref() {
                        let t = &self.level.enemies[enemy.template as usize];
                        if !h.plan.sel.enemy_ok_tagged(&t.key, t.level_type, &t.filter_tags) { continue; }
                    }
                    if let Some(op) = self.world.op[u].as_ref() {
                        let t = &self.ops[op.template as usize];
                        let mask = crate::template::prefabs().globals[&h.plan.key].parts[0]
                            .profession_mask;
                        if mask.is_some_and(|m| {
                            m & t.relic_profession_mask() == 0
                        }) {
                            continue;
                        }
                        if !h.plan.sel.char_ok_template(t) {
                            continue;
                        }
                    }
                    let cell = World::cell_of(self.world.pos[u]);
                    let cells = if h.plan.class == "SharedRandomTileGlobalBuff" { &shared } else { &h.cells };
                    if spatial::contains(&h.plan, cells, cell) {
                        wanted.insert(u as Uid);
                    }
                }
            }
            if h.plan.key == "rogue_5_copper_s_6[god_damage]" {
                if h.chosen.is_none() {
                    if self.relic_spatial.lightning_claimed {
                        wanted.clear();
                    } else if let Some(u) = wanted.iter().copied().min() {
                        h.chosen = Some(u);
                        self.relic_spatial.lightning_claimed = true;
                    }
                }
                wanted.retain(|u| Some(*u) == h.chosen);
            }
            let gone: Vec<_> = h
                .held
                .keys()
                .copied()
                .filter(|u| !wanted.contains(u))
                .collect();
            for u in gone {
                if let Some(b) = h.held.remove(&u) {
                    self.remove_buff(b, "global_tile_leave")
                }
            }
            h.held.retain(|_, id| !self.buffs.insts[*id as usize].finished);
            for u in wanted {
                if h.held.contains_key(&u) {
                    continue;
                }
                if h.plan.key == "rogue_5_relic_farmer_1[cost]" && !h.deployed.insert(u) {
                    continue;
                }
                if let Some(b) = self.add_buff(h.spec, u, None) {
                    h.held.insert(u, b);
                }
            }
        }
        self.relic_spatial.hosts = hosts;
    }
    pub(crate) fn run_relic_spatial_event(
        &mut self,
        b: u32,
        key: &str,
        bb: &Bb,
        ev: Ev,
        cx: &crate::systems::nodes::Ctx,
    ) -> Option<bool> {
        let key = key.strip_prefix("spatial:")?;
        let u = self.buffs.insts[b as usize].owner;
        if key == "rogue_5_relic_farmer_1[cost]" && ev == Ev::BuffStart {
            self.relic_remaining_modify_cost(u, bb.num("cost").unwrap() as i64);
        }
        if ev == Ev::BuffTrigger
            && matches!(
                key,
                "rogue_2_attribute_up[random_tile]"
                    | "rogue_2_attribute_up_2[random_tile]"
                    | "rogue_5_relic_legacy_142[recovery]"
            )
        {
            if let Some(sp) = bb.num("sp") {
                self.modify_entity_sp(u, Fp::from_data(sp), false, "relic_tile_sp");
            }
            if let Some(hp) = bb.num("hp_ratio") {
                self.heal_ex(
                    Some(u),
                    u,
                    self.world.stats[u as usize].max_hp.mul(Fp::from_data(hp)),
                    true,
                );
            }
        }
        if key == "rogue_5_relic_legacy_140[camouflage]" && ev == Ev::BuffTrigger {
            self.relic_literal_clear(b);
            for target in self.live_ops.clone() {
                let a = World::cell_of(self.world.pos[u as usize]);
                let t = World::cell_of(self.world.pos[target as usize]);
                if self.world.alive[target as usize]
                    && a != t
                    && (a.row - t.row).abs() <= 1
                    && (a.col - t.col).abs() <= 1
                {
                    self.relic_literal_child(
                        b,
                        target,
                        "selected_tile_camouflage",
                        vec![],
                        ABN_CAMOUFLAGE,
                        None,
                    );
                }
            }
        }
        if key == "rogue_5_relic_legacy_141[modify_sp]"
            && ev == Ev::SkillStart
            && self.entity_sp(u).2 & 6 != 0
        {
            for target in self.live_ops.clone() {
                let c = World::cell_of(self.world.pos[target as usize]);
                if self
                    .level
                    .tile(c)
                    .is_some_and(|t| t.key.starts_with("tile_dygmny_"))
                {
                    self.modify_entity_sp(
                        target,
                        Fp::from_data(bb.num("sp").unwrap()),
                        false,
                        "tile_skill_sp",
                    );
                }
            }
        }
        if key == "rogue_3_spchain"
            && ((ev == Ev::OutputAtkOrHeal && self.entity_sp(u).2 & 2 != 0)
                || (ev == Ev::TakeDamage
                    && !cx.ignore_for_sp
                    && cx.modk.is_some_and(|m| m.damage && !m.cancelled)
                    && self.entity_sp(u).2 & 4 != 0))
        {
            let (sp, max, _, _) = self.entity_sp(u);
            if sp < Fp::from_int(max)
                && self.skill_state(u).is_some_and(|s| s.active.is_none())
                && self.world.abnormal[u as usize] & crate::buff::ABN_SP_RECOVER_STOPPED == 0
            {
                let list: Vec<_> = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter(|&t| {
                        t != u
                            && self.world.alive[t as usize]
                            && self.buffs.by_owner[t as usize].iter().any(|&b| {
                                let i = &self.buffs.insts[b as usize];
                                i.enabled
                                    && !i.finished
                                    && self.buffs.specs[i.spec as usize].key
                                        == "spatial:rogue_3_spchain"
                            })
                    })
                    .collect();
                if !list.is_empty() {
                    let target = list[(self.rng.next_f64() * list.len() as f64) as usize];
                    self.modify_entity_sp(target, Fp::ONE, false, "relic_sp_chain");
                }
            }
        }
        if key == "rogue_5_copper_s_6[god_damage]" && ev == Ev::BuffTrigger {
            let count = self.relic_buff_event_runtime.states[&b].count;
            if count < bb.num("trig_cnt").unwrap() as i64 {
                self.relic_buff_event_runtime
                    .states
                    .get_mut(&b)
                    .unwrap()
                    .count += 1;
                // The text does not name a damage type/radius. Literal choice:
                // true damage on the chosen operator and the surrounding 8 tiles.
                let centre = World::cell_of(self.world.pos[u as usize]);
                self.deal_periodic_damage(
                    u,
                    u,
                    Fp::from_data(bb.num("damage_value1").unwrap()),
                    crate::data::DamageType::True,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                for target in self.live_hostiles() {
                    let c = World::cell_of(self.world.pos[target as usize]);
                    if self.world.alive[target as usize]
                        && (c.row - centre.row).abs() <= 1
                        && (c.col - centre.col).abs() <= 1
                    {
                        self.deal_periodic_damage(
                            u,
                            target,
                            Fp::from_data(bb.num("damage_value2").unwrap()),
                            crate::data::DamageType::True,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
                if count + 1 == bb.num("trig_cnt").unwrap() as i64 && self.world.alive[u as usize] {
                    if let Some(op) = self.world.op[u as usize].as_ref() {
                        self.relic_spatial
                            .earned_candle_holders
                            .insert(self.ops[op.template as usize].char_id.clone());
                    }
                }
            }
        }
        Some(true)
    }
}
