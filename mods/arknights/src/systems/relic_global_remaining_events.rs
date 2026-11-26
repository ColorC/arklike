//! [STUB BuffTemplateNodes] Remaining event consumers use common HP, SP,
//! damage, displacement and Buff APIs. No relic-specific attribute formula.
use crate::{
    attributes::Attr,
    battle::Battle,
    buff::{BuffUid, ABN_FEARED, ABN_FROZEN},
    data::DamageType,
    event::Sink,
    fp::Fp,
    nodes::Ev,
    relic::Bb,
    systems::nodes::Ctx,
    world::{Uid, World},
};
impl<S: Sink> Battle<S> {
    pub(crate) fn run_relic_remaining_events(
        &mut self,
        b: BuffUid,
        key: &str,
        bb: &Bb,
        ev: Ev,
        cx: &Ctx,
    ) -> Option<bool> {
        if !crate::relic_global_remaining_events::supports(key) {
            return None;
        }
        let u = self.buffs.insts[b as usize].owner;
        let start = ev == Ev::BuffStart;
        let tick = ev == Ev::BuffTrigger;
        let n = |k: &str| bb.num(k).map(Fp::from_data);
        match key {
            "take_damage_via_max_hp_blocked[magic]" if tick=>{
                if self.world.enemy[u as usize].is_some()&&self.world.blocked_by[u as usize].is_some(){
                    let amount=self.world.hp[u as usize].mul(n("hp_ratio").unwrap());
                    self.deal_buff_damage(u,u,amount,DamageType::Magical);
                }
            },
            "rogue_4_special_hand[pair]" if start => {
                self.relic_remaining
                    .stack_caps
                    .insert(u, n("max_stack_cnt_override").unwrap().floor_int());
            }
            "rogue_5_character_respawn_time_scale[in_dygmny]" if ev == Ev::OwnerFinish => {
                if self
                    .level
                    .tile(World::cell_of(self.world.pos[u as usize]))
                    .is_some_and(|t| t.key.starts_with("tile_dygmny_"))
                {
                    self.relic_remaining
                        .respawn_scale
                        .insert(u, n("respawn_time").unwrap());
                }
            }
            "rogue_5_last_character_get_buff" if start => {
                if let Some(old) = self.relic_remaining.last_deploy_buff.replace(b) {
                    if old != b {
                        self.remove_buff(old, "new_last_deployed")
                    }
                }
                self.modify_entity_sp(u, n("sp").unwrap(), true, "last_deployed_initial_sp");
            }
            "character_take_cost_back" if start => {
                if let Some(o) = self.world.op[u as usize].as_ref() {
                    let paid = self
                        .cards
                        .get(o.template as usize)
                        .map(|c| c.paid)
                        .unwrap_or(0);
                    self.relic_remaining_modify_cost(u, paid);
                }
            }
            "character_trigger_heal_limit_time" if tick => {
                self.heal_ex(
                    Some(u),
                    u,
                    self.world.stats[u as usize]
                        .max_hp
                        .mul(n("hp_ratio").unwrap()),
                    false,
                );
            }
            "rogue_5_lose_hp_limit_time" if tick => {
                self.deal_periodic_damage(
                    u,
                    u,
                    self.world.stats[u as usize]
                        .max_hp
                        .mul(n("hp_ratio").unwrap()),
                    DamageType::True,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
            "enemy_damage_resistance[inf]"
                if ev == Ev::TakeDamage
                    && cx.modk.is_some_and(|m| {
                        m.damage && matches!(m.dtype, DamageType::Physical | DamageType::Magical)
                    }) =>
            {
                if let Some(p) = self.packet_value.as_mut() {
                    *p = p.mul(Fp::ONE - n("damage_resistance").unwrap());
                }
            }
            "rogue_3_relic_fight_31" | "enemy_feared_after_first_damage" => {
                let hit = if key == "rogue_3_relic_fight_31" {
                    ev == Ev::BeforeAttack
                } else {
                    ev == Ev::AfterOutputDamage
                        && cx.modk.is_some_and(|m| m.damage && m.value > Fp::ZERO)
                };
                if hit && !self.relic_buff_event_runtime.states[&b].done {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .done = true;
                    self.relic_literal_child(
                        b,
                        u,
                        "first_attack_status",
                        vec![],
                        if key == "rogue_3_relic_fight_31" {
                            ABN_FROZEN
                        } else {
                            ABN_FEARED
                        },
                        Some(
                            n(if key == "rogue_3_relic_fight_31" {
                                "cold"
                            } else {
                                "fear"
                            })
                            .unwrap(),
                        ),
                    );
                }
            }
            "rogue_5_enemy_killed_recover_cost" if ev == Ev::OwnerKilled => {
                self.relic_remaining_modify_cost(u, n("cost").unwrap().floor_int());
            }
            "enemy_def_up[down_when_take_dmg]"
                if ev == Ev::TakeDamage
                    && cx
                        .modk
                        .is_some_and(|m| m.damage && !m.cancelled && m.value > Fp::ZERO) =>
            {
                let state = self.relic_buff_event_runtime.states.get_mut(&b).unwrap();
                state.count = (state.count + 1).min(n("max_stack_count").unwrap().floor_int());
                let count = state.count;
                self.relic_literal_attr(
                    b,
                    Attr::Def,
                    false,
                    n("def").unwrap() + n("def_down[stack].def").unwrap().mul(Fp::from_int(count)),
                );
            }
            "rogue_5_enemy_minus_magic_resistance[take_damage]"
                if ev == Ev::TakeDamage
                    && cx
                        .modk
                        .is_some_and(|m| m.damage && !m.cancelled && m.value > Fp::ZERO) =>
            {
                let s = self.relic_buff_event_runtime.states.get_mut(&b).unwrap();
                s.count = (s.count + 1).min(n("max_stack_cnt").unwrap().floor_int());
                let count = s.count;
                self.relic_literal_attr(
                    b,
                    Attr::MagicResistance,
                    false,
                    n("magic_resistance").unwrap().mul(Fp::from_int(count)),
                );
            }
            "rogue_5_deploy_direction_buff" if start => {
                let wanted = bb.num("direction").unwrap() as i64;
                let direction = self.world.op[u as usize].as_ref().map(|o| o.range_dir);
                let actual = direction.map(|d| match d {
                    crate::snapshot::Direction::Up => 0,
                    crate::snapshot::Direction::Right => 1,
                    crate::snapshot::Direction::Down => 2,
                    crate::snapshot::Direction::Left => 3,
                });
                if actual == Some(wanted) {
                    self.relic_literal_attr(
                        b,
                        Attr::AttackSpeed,
                        false,
                        n("attack_speed").unwrap(),
                    );
                }
            }
            "rogue_5_skill_finish_push_enemy" | "rogue_5_skill_start_drag_enemy" => {
                if (key == "rogue_5_skill_finish_push_enemy" && ev == Ev::SkillFinish)
                    || (key == "rogue_5_skill_start_drag_enemy" && ev == Ev::SkillStart)
                {
                    for t in self.live_hostiles() {
                        if self.world.alive[t as usize] && self.multi_target_in_range(u, t) {
                            self.literal_cc_shift(u, t, n("force").unwrap(), key.contains("drag"));
                        }
                    }
                }
            }
            "rogue_5_character_sp_zone_attri_up" if start => {
                let zone = self.relic_buff_event_runtime.meta.get("zoneType");
                match zone
                    .and_then(serde_json::Value::as_str)
                    .map(|s| s == "SP")
                    .or_else(|| zone.and_then(serde_json::Value::as_i64).map(|n| n == 1))
                {
                    Some(true) => {}
                    Some(false) => {
                        self.remove_buff(b, "normal_zone");
                    }
                    None => {
                        self.refuse(
                            crate::backend::Mech::RelicRowRefused,
                            "meta.zoneType required".into(),
                        );
                        self.remove_buff(b, "zone_input_missing");
                    }
                }
            }
            "rogue_5_trigger_damage[exclude_dygmny_tile]" if tick => {
                let tile = self.level.tile(World::cell_of(self.world.pos[u as usize]));
                let excluded = self.world.op[u as usize].is_some()
                    && tile.is_some_and(|t| t.key.starts_with("tile_dygmny_"));
                if !excluded {
                    self.deal_periodic_damage(
                        u,
                        u,
                        n("value").unwrap(),
                        DamageType::True,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
            "rogue_5_trap_rgdysm_dead_log" if ev == Ev::OwnerFinish => {
                *self
                    .relic_buff_event_runtime
                    .counters
                    .entry("be_killed".into())
                    .or_default() += 1;
            }
            _ => {}
        }
        Some(true)
    }
}
