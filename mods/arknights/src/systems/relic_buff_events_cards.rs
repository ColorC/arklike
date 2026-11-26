//! [STUB CreateDeckBuffByCnt / SpawnTokenUseAbilitySelector / TriggerAbility]
//! Literal relic card and battlefield controllers. They live in the battle,
//! rather than depending on the hidden trap_251_buftrp being in a deploy script.
use crate::{
    attributes::{Attr, FormulaItem},
    backend::Mech,
    battle::Battle,
    buff::{BuffSpec, SourceKind, ABN_HEAL_FREE, ABN_INVINCIBLE, ABN_INVISIBLE},
    data::{Cell, DamageType, GameData},
    event::Sink,
    fp::Fp,
    relic::{self, Bb},
    snapshot::{Direction, Snapshot},
    world::{Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Clone, Debug)]
pub(crate) struct Controller {
    pub key: String,
    pub bb: Bb,
    pub selected: Option<usize>,
    pub next: Option<Fp>,
    pub done: bool,
}
#[derive(Default)]
pub(crate) struct Runtime {
    pub controllers: Vec<Controller>,
    pub links: BTreeMap<Uid, Uid>,
    pub fog_template: Option<usize>,
    pub fog_units: BTreeMap<Uid, bool>,
    pub fog_range: Vec<(i32, i32)>,
    pub fog_slow: Fp,
    fog_held: BTreeMap<(Uid, Uid), u32>,
    defence_held: BTreeMap<Uid, (u32, u32)>,
}

pub(crate) fn is_controller(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "rogue_5_deck_buff_attri_up[global]"
            | "rogue_5_deck_buff_attri_up_right[global]"
            | "rogue_5_deck_buff_left_add[global]"
            | "rogue_5_deck_buff_right_add[global]"
            | "rogue_5_modify_cost[trap]"
            | "rogue_5_spawn_trap_to_tile_dygmny"
            | "rogue_5_damage_after_max_cost[global]"
            | "rogue_5_finaldefense[end_tile]"
            | "rogue_6_character_connect_trigger"
    )
}
fn value(bb: &Bb, key: &str) -> Fp {
    Fp::from_data(bb.num(key).unwrap_or(0.0))
}
fn attr_mods(bb: &Bb) -> Vec<(Attr, FormulaItem, Fp)> {
    [
        ("atk", Attr::Atk, true),
        ("attack_speed", Attr::AttackSpeed, false),
        ("max_hp", Attr::MaxHp, true),
        ("def", Attr::Def, true),
        ("block_cnt", Attr::BlockCnt, false),
    ]
    .into_iter()
    .filter_map(|(key, attr, mul)| {
        bb.num(key).map(|v| {
            (
                attr,
                if mul {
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
    /// Call before register_skill_specs, after init_crowd_summons has loaded
    /// the ordinary token cards. Snapshot order is the available hand order:
    /// the current Deck model has no independent UI reorder operation.
    pub(crate) fn init_relic_card_events(&mut self, data: &GameData, snap: &Snapshot) {
        let ri = &snap.roguelike_input;
        let (rows, _) = relic::rows(&ri.relic_buffs, &ri.outer_buffs, &ri.extra_buffs);
        let mut fog_needed = false;
        for row in rows {
            if !crate::relic_global_remaining_conditions::matches(&row,ri).unwrap_or(false){continue;}
            if !matches!(
                row.key.to_ascii_lowercase().as_str(),
                "global_buff_normal" | "global_buff_stack" | "global_buff_stack_base_one"
            ) {
                continue;
            }
            let Some(key) = row.bb.text("key").map(|s| s.to_ascii_lowercase()) else {
                continue;
            };
            if !is_controller(&key) {
                continue;
            }
            let eligible: Vec<_> = (0..self.n_squad)
                .filter(|&i| !matches!(self.ops[i].profession.as_str(), "TOKEN" | "TRAP"))
                .collect();
            let selected = match key.as_str() {
                "rogue_5_deck_buff_attri_up[global]" => eligible.first().copied(),
                "rogue_5_deck_buff_attri_up_right[global]" => eligible.last().copied(),
                _ => None,
            };
            // TEXT rogue_5_relic_fight_10 value "战术道具，召唤物，装置的部署费用减10"
            if key == "rogue_5_modify_cost[trap]" {
                let Some(add) = row.bb.num("value") else {
                    self.refuse(Mech::RelicRowRefused, "trap card cost value missing".into());
                    continue;
                };
                for op in &mut self.ops {
                    if matches!(op.profession.as_str(), "TOKEN" | "TRAP") {
                        op.cost = (op.cost + add as i64).max(0);
                    }
                }
            }
            fog_needed |= key == "rogue_5_spawn_trap_to_tile_dygmny";
            self.relic_card_event_runtime.controllers.push(Controller {
                key,
                bb: row.bb,
                selected,
                next: None,
                done: false,
            });
        }
        if fog_needed {
            self.load_relic_fog_template(data);
        }
    }

    fn load_relic_fog_template(&mut self, data: &GameData) {
        // The node's original token inst is trap_052_slowfd, phase0 level1.
        // Its source Trap has no normal attack, occupies no deploy slot,
        // and has a PassiveBuffAbility with INVINCIBLE and HEAL_FREE.
        let sc = crate::snapshot::SquadChar {
            char_id: "trap_052_slowfd".into(),
            evolve_phase: 0,
            level: 1,
            main_skill_lvl: 1,
            skill_index: 0,
            potential_rank: 0,
            favor_point: 0,
            current_equip: None,
            battle_attributes: None,
        };
        let mut op = match data.operator(&sc) {
            Ok(op) => op,
            Err(e) => {
                self.refuse(Mech::RelicRowRefused, format!("fog machine template: {e}"));
                return;
            }
        };
        let Some(sk) = op.skill.as_mut() else {
            self.refuse(
                Mech::RelicRowRefused,
                "fog machine main skill missing".into(),
            );
            return;
        };
        if sk.skill_id != "sktok_slowfd" {
            self.refuse(
                Mech::RelicRowRefused,
                "fog machine source skill changed".into(),
            );
            return;
        }
        let lv = &data.skill_table["sktok_slowfd"]["levels"][0];
        let Some(range) = lv["rangeId"].as_str().and_then(|id| data.range_grids(id)) else {
            self.refuse(
                Mech::RelicRowRefused,
                "fog machine skill range missing".into(),
            );
            return;
        };
        let Some(slow) = lv["blackboard"]
            .as_array()
            .and_then(|rows| rows.iter().find(|r| r["key"] == "move_speed"))
            .and_then(|r| r["value"].as_f64())
        else {
            self.refuse(
                Mech::RelicRowRefused,
                "fog machine move_speed missing".into(),
            );
            return;
        };
        // [STUB ActiveAbilityWrapper/AuraAbility] The existing skill engine
        // owns SP/manual activation and the 60s duration; this module owns
        // the wrapper's range aura and deadlike withdrawal on completion.
        sk.family = crate::skill::Family::Prefab { switch: false };
        sk.refusal = None;
        sk.prefab = Some(Arc::new(crate::opskill::SkillPlan {
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        }));
        op.skill_switch = None;
        op.default_mode_index = Some(0);
        op.skill_range = Some(range.clone());
        op.summon_trait = Some(crate::trait_summon::Plan {
            kind: crate::trait_summon::Kind::Deploy,
            slotless: true,
            no_attack: true,
            regen: Fp::ZERO,
            duration: Fp::ZERO,
            doll_atk: Fp::ZERO,
            doll_max_hp: Fp::ZERO,
            init: Fp::ZERO,
            delta: Fp::ZERO,
            max: Fp::ZERO,
            stacks: 0,
            reinforcement_scale: Fp::ONE,
            aftershock_scale: Fp::ZERO,
        });
        for c in &self.relic_card_event_runtime.controllers {
            if c.key == "rogue_5_modify_cost[trap]" {
                op.cost = (op.cost + value(&c.bb, "value").floor_int()).max(0);
            }
        }
        op.refusals.retain(|(m, _)| {
            !matches!(
                m,
                Mech::SkillCastOther | Mech::ModeAttack | Mech::OperatorHitTiming
            )
        });
        let ti = self.ops.len();
        self.classes.push(op.char_id.clone());
        self.ops.push(op);
        self.cards.resize(self.ops.len(), Default::default());
        self.relic_card_event_runtime.fog_template = Some(ti);
        self.relic_card_event_runtime.fog_range = range;
        self.relic_card_event_runtime.fog_slow = Fp::from_data(slow);
    }

    fn relic_hand_extreme(&self, include: usize, right: bool) -> Option<usize> {
        let eligible = (0..self.n_squad).filter(|&i| {
            !matches!(self.ops[i].profession.as_str(), "TOKEN" | "TRAP")
                && (i == include
                    || self.cards[i].on_field.is_none() && self.cards[i].ready_frame <= self.frame)
        });
        if right {
            eligible.last()
        } else {
            eligible.into_iter().next()
        }
    }

    /// Call once at the end of deploy_squad_unit, with its real paid cost.
    pub fn relic_card_events_on_deploy(&mut self, uid: Uid, ti: usize, paid: i64) {
        if ti >= self.n_squad {
            return;
        }
        let controllers = self.relic_card_event_runtime.controllers.clone();
        for c in controllers {
            match c.key.as_str() {
                // TEXT rogue_5_relic_cardg_5 key "最左侧的干员初始技力+10，攻击速度+30，攻击力+30%"
                "rogue_5_deck_buff_attri_up[global]" if c.selected == Some(ti) => {
                    let id = self.buffs.register(BuffSpec::simple(
                        "relic_initial_left_card",
                        SourceKind::Relic,
                        None,
                        attr_mods(&c.bb),
                    ));
                    self.add_buff(id, uid, None);
                    self.modify_entity_sp(uid, value(&c.bb, "sp"), true, "relic_initial_left_card");
                }
                // TEXT rogue_5_relic_cardg_6 scale "最右侧的干员阻挡数+2，防御力+50%，最大生命值+50%，部署后返回50%的部署费用"
                "rogue_5_deck_buff_attri_up_right[global]" if c.selected == Some(ti) => {
                    let id = self.buffs.register(BuffSpec::simple(
                        "relic_initial_right_card",
                        SourceKind::Relic,
                        None,
                        attr_mods(&c.bb),
                    ));
                    self.add_buff(id, uid, None);
                    let pre = self.cost;
                    self.cost = (self.cost
                        + Fp::from_int(paid).mul(value(&c.bb, "scale")).floor_int())
                    .min(self.max_cost_ceil);
                    self.emit_cost_change(Some(uid), "relic_initial_right_refund", pre, self.cost);
                }
                // TEXT rogue_5_relic_cardg_4 sp_value "每次部署待部署区最左侧的干员时，使全场干员获得消耗费用100%的技力"
                "rogue_5_deck_buff_left_add[global]"
                    if self.relic_hand_extreme(ti, false) == Some(ti) =>
                {
                    let amount = Fp::from_int(paid).mul(value(&c.bb, "sp_value"));
                    for target in self.live_ops.clone() {
                        if self.world.alive[target as usize]
                            && self.world.op[target as usize]
                                .as_ref()
                                .is_some_and(|o| (o.template as usize) < self.n_squad)
                        {
                            self.modify_entity_sp(target, amount, true, "relic_left_card_sp");
                        }
                    }
                }
                // TEXT rogue_5_relic_cardg_3 shield_value "每次部署待部署区最右侧的干员时，使全场干员获得消耗费用一定比例的屏障"
                "rogue_5_deck_buff_right_add[global]"
                    if self.relic_hand_extreme(ti, true) == Some(ti) =>
                {
                    // Original blackboard shield_value=100 is shield HP per
                    // DP spent; it is not a percentage of the operator HP.
                    let amount = Fp::from_int(paid).mul(value(&c.bb, "shield_value"));
                    for target in self.live_ops.clone() {
                        if self.world.alive[target as usize]
                            && self.world.op[target as usize]
                                .as_ref()
                                .is_some_and(|o| (o.template as usize) < self.n_squad)
                        {
                            self.stack_healing_shield_from(
                                uid,
                                target,
                                amount,
                                Fp::from_raw(i64::MAX),
                                Fp::from_raw(i64::MAX) - self.play_time,
                            );
                        }
                    }
                }
                // TEXT rogue_6_relic_artifact_2 interval "干员部署后与攻击范围内一名干员用高级物联终端连接"
                "rogue_6_character_connect_trigger" => {
                    // Text does not choose among several candidates: stable
                    // UID order selects one, without adding a random draw.
                    if let Some(target) = self.live_ops.iter().copied().find(|&t| {
                        t != uid
                            && self.world.alive[t as usize]
                            && self.world.op[t as usize]
                                .as_ref()
                                .is_some_and(|o| (o.template as usize) < self.n_squad)
                            && self.multi_target_in_range(uid, t)
                    }) {
                        self.relic_card_event_runtime.links.insert(uid, target);
                    }
                }
                _ => {}
            }
        }
    }

    fn relic_at_end(&self, target: Uid) -> bool {
        let c = World::cell_of(self.world.pos[target as usize]);
        self.level
            .tiles
            .iter()
            .enumerate()
            .filter(|(_, t)| t.key == "tile_end")
            .any(|(i, _)| {
                let row = i as i32 / self.level.width;
                let col = i as i32 % self.level.width;
                (row - c.row).abs() + (col - c.col).abs() <= 2
            })
    }
    /// Alongside the ordinary passive/talent hit-rate predicates.
    pub(crate) fn relic_card_events_can_hit(&mut self, source: Uid, dtype: DamageType) -> bool {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical)
            || self.world.enemy[source as usize].is_none()
            || !self.relic_at_end(source)
        {
            return true;
        }
        let key = if dtype == DamageType::Physical {
            "damage_hitrate_physical"
        } else {
            "damage_hitrate_magical"
        };
        let scales = self
            .relic_card_event_runtime
            .controllers
            .iter()
            .filter(|c| {
                c.key == "rogue_5_finaldefense[end_tile]"
                    && self.cost >= value(&c.bb, "cost").floor_int()
            })
            .map(|c| Fp::ONE + value(&c.bb, key))
            .collect::<Vec<_>>();
        scales
            .into_iter()
            .all(|scale| scale >= Fp::ONE || self.roll(scale.max(Fp::ZERO)))
    }

    pub fn relic_connection_targets(&self,u:Uid)->Vec<Uid>{self.live_ops.iter().copied().filter(|&t|t!=u&&self.world.alive[t as usize]&&self.world.op[t as usize].as_ref().is_some_and(|o|(o.template as usize)<self.n_squad)&&self.multi_target_in_range(u,t)).collect()}
    pub fn relic_connections(&self)->Vec<(Uid,Uid)>{self.relic_card_event_runtime.links.iter().map(|(&a,&b)|(a,b)).collect()}
    pub fn tick_relic_card_events(&mut self) {
        self.lifecycle_observe_mass();
        let count = self.relic_card_event_runtime.controllers.len();
        for i in 0..count {
            let c = self.relic_card_event_runtime.controllers[i].clone();
            match c.key.as_str() {
                // TEXT rogue_5_relic_farmer_5 cnt "随机选择3个可部署的地面化境地块，部署失修舞台雾机"
                "rogue_5_spawn_trap_to_tile_dygmny" if !c.done => {
                    self.relic_card_event_runtime.controllers[i].done = true;
                    let Some(ti) = self.relic_card_event_runtime.fog_template else {
                        self.refuse(
                            Mech::RelicRowRefused,
                            "fog controller has no executable token template".into(),
                        );
                        continue;
                    };
                    let mut cells = self
                        .level
                        .tiles
                        .iter()
                        .enumerate()
                        .filter(|(idx, t)| {
                            t.key.starts_with("tile_dygmny_")
                                && t.height_type == 0
                                && t.buildable & 1 != 0
                                && self.op_at_cell[*idx].is_none()
                        })
                        .map(|(idx, _)| Cell {
                            row: idx as i32 / self.level.width,
                            col: idx as i32 % self.level.width,
                        })
                        .collect::<Vec<_>>();
                    let n = value(&c.bb, "cnt").floor_int().max(0) as usize;
                    for _ in 0..n.min(cells.len()) {
                        let at = (self.rng.next_f64() * cells.len() as f64) as usize;
                        let cell = cells.remove(at.min(cells.len() - 1));
                        let deployed = self.deployed;
                        let uid = match self.try_deploy_squad_unit(ti, cell, Direction::Right, 0) {
                            Ok(uid)=>uid,Err(why)=>{self.refuse(Mech::RelicRowRefused,why);break;},
                        };
                        self.deployed = deployed;
                        self.world.unit_meta[uid as usize].native_kind = "Trap";
                        self.world.unit_meta[uid as usize].predefined = true;
                        self.world.unit_meta[uid as usize].category = 2;
                        self.world.attack[uid as usize] = None;
                        let mut spec =
                            BuffSpec::simple("slowfd[invincible]", SourceKind::Relic, None, vec![]);
                        spec.abnormal = ABN_INVINCIBLE | ABN_HEAL_FREE;
                        spec.native_abnormal_flags = Ok((1 << 5) | (1 << 7));
                        let id = self.buffs.register(spec);
                        self.add_buff(id, uid, None);
                        self.relic_card_event_runtime.fog_units.insert(uid, false);
                    }
                }
                // TEXT rogue_5_relic_richg_7 cost "部署费用为99及以上时，每隔10秒对全场敌人造成3000法术伤害和2秒晕眩"
                "rogue_5_damage_after_max_cost[global]" => {
                    if self.cost < value(&c.bb, "cost").floor_int() {
                        self.relic_card_event_runtime.controllers[i].next = None;
                        continue;
                    }
                    let period = value(&c.bb, "rogue_5_damage_after_max_cost[damage].interval");
                    if period <= Fp::ZERO {
                        self.refuse(
                            Mech::RelicRowRefused,
                            "global relic damage interval must be positive".into(),
                        );
                        continue;
                    }
                    let next = *self.relic_card_event_runtime.controllers[i]
                        .next
                        .get_or_insert(self.play_time + period);
                    if self.play_time < next {
                        continue;
                    }
                    self.relic_card_event_runtime.controllers[i].next = Some(next + period);
                    for t in self.live_hostiles() {
                        if !self.world.alive[t as usize] {
                            continue;
                        }
                        self.node_damage(crate::systems::damage::NodePacket {
                            src: None,
                            at: t,
                            dst: t,
                            atk: value(&c.bb, "rogue_5_damage_after_max_cost[damage].damage_value"),
                            dtype: DamageType::Magical,
                            attack_type: Some(crate::damage_context::SourceAttackType::BUFF),
                            calc: false,
                            skip: false,
                            unhurtable: true,
                            ignore_for_sp: true,
                        });
                        if self.world.alive[t as usize] {
                            self.literal_cc_status(
                                t,
                                t,
                                "stun",
                                value(&c.bb, "rogue_5_damage_after_max_cost[damage].stun"),
                            );
                        }
                    }
                }
                // TEXT rogue_6_relic_artifact_2 interval "每0.5秒受到所有相连的干员攻击力之和50%的法术伤害"
                "rogue_6_character_connect_trigger" => {
                    let period = value(&c.bb, "interval");
                    if period <= Fp::ZERO {
                        self.refuse(
                            Mech::RelicRowRefused,
                            "link interval must be positive".into(),
                        );
                        continue;
                    }
                    let next = *self.relic_card_event_runtime.controllers[i]
                        .next
                        .get_or_insert(self.play_time + period);
                    if self.play_time < next {
                        continue;
                    }
                    self.relic_card_event_runtime.controllers[i].next = Some(next + period);
                    self.tick_relic_links();
                }
                _ => {}
            }
        }
        self.tick_relic_defence();
        self.tick_relic_fog();
    }

    fn tick_relic_defence(&mut self) {
        let on = self.relic_card_event_runtime.controllers.iter().any(|c| {
            c.key == "rogue_5_finaldefense[end_tile]"
                && self.cost >= value(&c.bb, "cost").floor_int()
        });
        let desired = self.live_hostiles().iter()
            .copied()
            .filter(|&t| on && self.world.alive[t as usize] && self.relic_at_end(t))
            .collect::<BTreeSet<_>>();
        let old = self
            .relic_card_event_runtime
            .defence_held
            .keys()
            .copied()
            .collect::<Vec<_>>();
        for t in old {
            if !desired.contains(&t) {
                if let Some((buff, original)) =
                    self.relic_card_event_runtime.defence_held.remove(&t)
                {
                    self.remove_buff(buff, "relic_end_zone_leave");
                    if self.world.alive[t as usize] {
                        self.world.state_abn[t as usize] |= original;
                        let pre = self.world.attrs[t as usize];
                        self.recompute_attrs(t, &pre);
                    }
                }
            }
        }
        for t in desired {
            if self.relic_card_event_runtime.defence_held.contains_key(&t) {
                continue;
            }
            let original = self.world.state_abn[t as usize] & ABN_INVISIBLE;
            self.world.state_abn[t as usize] &= !ABN_INVISIBLE;
            let mut spec =
                BuffSpec::simple("relic_end_zone_reveal", SourceKind::Relic, None, vec![]);
            spec.abnormal_immune = ABN_INVISIBLE;
            spec.native_abnormal_immune = Ok(1 << 9);
            let id = self.buffs.register(spec);
            if let Some(buff) = self.add_buff(id, t, None) {
                self.relic_card_event_runtime
                    .defence_held
                    .insert(t, (buff, original));
            }
        }
    }

    fn tick_relic_fog(&mut self) {
        let fog = self.relic_card_event_runtime.fog_units.clone();
        let mut desired = BTreeSet::new();
        for (uid, was_active) in fog {
            if !self.world.alive[uid as usize] {
                self.relic_card_event_runtime.fog_units.remove(&uid);
                continue;
            }
            let active = self.skill_state(uid).is_some_and(|s| s.active.is_some());
            if was_active && !active {
                self.finish_unit_code(
                    uid,
                    None,
                    "fog_skill_end",
                    crate::world::finish::DEADLIKE_WITHDRAW,
                );
                self.relic_card_event_runtime.fog_units.remove(&uid);
                continue;
            }
            if !active {
                continue;
            }
            self.relic_card_event_runtime.fog_units.insert(uid, true);
            let centre = World::cell_of(self.world.pos[uid as usize]);
            for target in self.live_hostiles() {
                if !self.world.alive[target as usize] {
                    continue;
                }
                let cell = World::cell_of(self.world.pos[target as usize]);
                if self
                    .relic_card_event_runtime
                    .fog_range
                    .contains(&(cell.row - centre.row, cell.col - centre.col))
                {
                    desired.insert((uid, target));
                }
            }
        }
        let old = self
            .relic_card_event_runtime
            .fog_held
            .keys()
            .copied()
            .collect::<Vec<_>>();
        for pair in old {
            if !desired.contains(&pair) {
                if let Some(buff) = self.relic_card_event_runtime.fog_held.remove(&pair) {
                    self.remove_buff(buff, "relic_fog_aura_leave");
                }
            }
        }
        for (source, target) in desired {
            if self
                .relic_card_event_runtime
                .fog_held
                .contains_key(&(source, target))
            {
                continue;
            }
            let spec = BuffSpec::simple(
                "slowfd[slow]",
                SourceKind::Relic,
                None,
                vec![(
                    Attr::MoveSpeed,
                    FormulaItem::FinalScaler,
                    self.relic_card_event_runtime.fog_slow,
                )],
            );
            let id = self.buffs.register(spec);
            if let Some(buff) = self.add_buff(id, target, Some(source)) {
                self.relic_card_event_runtime
                    .fog_held
                    .insert((source, target), buff);
            }
        }
    }

    fn tick_relic_links(&mut self) {
        let root=self.dynamic_hosts().iter().find(|h|h.plan.key=="rogue_6_character_connect").map(|h|h.plan.bb.clone());
        let scale=root.as_ref().and_then(|b|b.num("atk_scale")).unwrap_or(0.5);
        let sluggish=root.as_ref().and_then(|b|b.num("sluggish")).unwrap_or(0.5);
        self.relic_card_event_runtime
            .links
            .retain(|a, b| self.world.alive[*a as usize] && self.world.alive[*b as usize]);
        let edges = self
            .relic_card_event_runtime
            .links
            .iter()
            .map(|(&a, &b)| (a, b))
            .collect::<Vec<_>>();
        let mut visited = BTreeSet::new();
        for &(a, _) in &edges {
            if visited.contains(&a) {
                continue;
            }
            let mut component = BTreeSet::from([a]);
            loop {
                let old = component.len();
                for &(l, r) in &edges {
                    if component.contains(&l) || component.contains(&r) {
                        component.insert(l);
                        component.insert(r);
                    }
                }
                if old == component.len() {
                    break;
                }
            }
            visited.extend(component.iter().copied());
            let atk = component
                .iter()
                .fold(Fp::ZERO, |sum, &u| sum + self.world.stats[u as usize].atk)
                .mul(Fp::from_data(scale));
            for target in self.live_hostiles() {
                if !self.world.alive[target as usize] {
                    continue;
                }
                if edges.iter().any(|&(l, r)| {
                    component.contains(&l)
                        && touches_segment(
                            self.world.pos[target as usize],
                            self.world.pos[l as usize],
                            self.world.pos[r as usize],
                        )
                }) {
                    self.literal_cc_status(a, target, "sluggish", Fp::from_data(sluggish));
                    self.deal_buff_damage(a, target, atk, DamageType::Magical);
                }
            }
        }
    }
}

/// Text leaves the line's collision width unspecified. Use a 0.2-tile radius
/// around the actual finite segment, including its endpoint circles.
fn touches_segment(p: (Fp, Fp), a: (Fp, Fp), b: (Fp, Fp)) -> bool {
    let vx = (b.0 - a.0).to_f64();
    let vy = (b.1 - a.1).to_f64();
    let px = (p.0 - a.0).to_f64();
    let py = (p.1 - a.1).to_f64();
    let len = vx * vx + vy * vy;
    let t = if len == 0.0 {
        0.0
    } else {
        ((px * vx + py * vy) / len).clamp(0.0, 1.0)
    };
    (px - t * vx).powi(2) + (py - t * vy).powi(2) <= 0.04
}
