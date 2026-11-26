//! [STUB BuffTemplateNodes] Relic events which read roguelike run context.
//! The run input is explicit: absence of an inventory, membership list, lamp
//! value or inherited boss health is a source error, not an empty collection.
use crate::{
    attributes::{Attr, FormulaItem},
    backend::Mech,
    battle::Battle,
    buff::{BuffSpec, BuffUid, OverrideType, SourceKind, ABN_LEVITATE, ABN_SILENCED},
    data::{Cell, DamageType, GameData},
    event::Sink,
    fp::Fp,
    nodes::{BbRef, Ev, Role, RuntimeSummonSpec, SummonSpec},
    relic::Bb,
    snapshot::Snapshot,
    systems::nodes::Ctx,
    template::{DamageMask, Node, Trigger},
    world::{finish, Uid, World},
};
use serde_json::Value;
use std::collections::BTreeSet;

/// Selected relic summon assets join Level::load's existing enemy-template,
/// rune and recursive summon preload path before class indices are fixed.
pub(crate) fn summon_keys(snap: &Snapshot) -> BTreeSet<String> {
    let ri = &snap.roguelike_input;
    let (rows, _) = crate::relic::rows(&ri.relic_buffs, &ri.outer_buffs, &ri.extra_buffs);
    rows.iter()
        .filter(|row| {
            row.key=="level_add_enemy_data" || row.bb.text("key").is_some_and(|key| {
                [
                    "rogue_4_relic_encounter_5",
                    "rogue_6_char_first_summon_enemy",
                ]
                .iter()
                .any(|name| key.eq_ignore_ascii_case(name))
            })
        })
        .filter_map(|row| row.bb.text("enemy_key").map(str::to_string))
        .collect()
}

impl<S: Sink> Battle<S> {
    /// Freeze the battle-start condition independently of temp-life changes.
    pub(crate) fn init_relic_context(&mut self, _data: &GameData, snap: &Snapshot) {
        self.relic_buff_event_runtime.input_shield = snap.roguelike_input.shield;
    }

    fn relic_context_failed(&mut self, b: BuffUid) -> Option<bool> {
        // A context-dependent modifier must not remain enabled after its
        // source was refused; native OnStart can finish its own new buff.
        self.remove_buff(b, "relic_context_unavailable");
        Some(false)
    }

    fn relic_context_num(&mut self, name: &str) -> Option<Fp> {
        let value = self
            .relic_buff_event_runtime
            .meta
            .get(name)
            .and_then(Value::as_f64);
        match value.filter(|v| v.is_finite()) {
            Some(n) => Some(Fp::from_data(n)),
            None => {
                self.refuse(
                    Mech::RelicRowRefused,
                    format!(
                        "[STUB BuffTemplateNodes] roguelike meta.{name}: numeric input required"
                    ),
                );
                None
            }
        }
    }

    fn relic_context_chars(&mut self, name: &str) -> Option<Vec<String>> {
        let parsed = self
            .relic_buff_event_runtime
            .meta
            .get(name)
            .and_then(Value::as_array)
            .map(|rows| {
                rows.iter()
                    .map(|v| {
                        v.as_str()
                            .or_else(|| v["charId"].as_str())
                            .or_else(|| v["characterKey"].as_str())
                            .map(str::to_string)
                    })
                    .collect::<Option<Vec<_>>>()
            })
            .flatten();
        if parsed.is_none() {
            self.refuse(Mech::RelicRowRefused, format!("[STUB BuffTemplateNodes] roguelike meta.{name}: character/string list required"));
        }
        parsed
    }

    fn relic_context_char_id(&self, owner: Uid) -> Option<&str> {
        self.world.op[owner as usize]
            .as_ref()
            .map(|op| self.ops[op.template as usize].char_id.as_str())
    }

    /// The shared force path supplies mass_loss. Unconditional relic weight
    /// modifiers and conditional weight-loss relics use the same consumer.
    pub(crate) fn relic_mass_delta(&self, target: Uid, mass_loss: bool) -> i64 {
        self.relic_buff_event_runtime
            .states
            .iter()
            .filter_map(|(&b, state)| {
                let inst = &self.buffs.insts[b as usize];
                (inst.owner == target
                    && inst.enabled
                    && !inst.finished
                    && (state.template == "enemy_lighter" || (mass_loss && state.template == "rogue_3_enemy_lighter_while_mass_loss")))
                    .then_some(state.mark.floor_int())
            })
            .sum()
    }

    fn relic_context_debuff(&mut self, owner: Uid, silence: bool, amount: Fp, duration: Fp) {
        let mut spec = BuffSpec::simple(
            if silence {
                "silence"
            } else {
                "rogue_3_weak[core]"
            },
            SourceKind::Relic,
            Some(duration),
            vec![],
        );
        spec.override_type = OverrideType::Extend;
        spec.override_key = spec.key.clone();
        if silence {
            spec.abnormal = ABN_SILENCED;
            spec.native_abnormal_flags = crate::relic_buff_events::native_status_mask(ABN_SILENCED);
        } else {
            self.programs.push(vec![(
                Trigger::TakeDamage,
                Node::DamageScale {
                    mask: DamageMask::ALL,
                    scale: amount,
                },
            )]);
            spec.effect = crate::buff::Effect::Template((self.programs.len() - 1) as u32);
            self.has_programs = true;
        }
        let id = self.buffs.register(spec);
        self.add_buff(id, owner, Some(owner));
    }

    pub(crate) fn run_relic_context(
        &mut self,
        b: BuffUid,
        key: &str,
        bb: &Bb,
        ev: Ev,
        cx: &Ctx,
    ) -> Option<bool> {
        let owner = self.buffs.insts[b as usize].owner;
        let u = owner as usize;
        let start = ev == Ev::BuffStart;
        let tick = ev == Ev::BuffTrigger;
        let number = |name: &str| bb.num(name).map(Fp::from_data);
        match key {
            "rogue4_modify_fragment_carry_char_attrib[atk]" => {
                // TEXT rogue_4_relic_curse_5 atk "负荷干员的攻击力-30%"
                if start {
                    let Some(chars) = self.relic_context_chars("fragmentCarryCharList") else {
                        return self.relic_context_failed(b);
                    };
                    if !self
                        .relic_context_char_id(owner)
                        .is_some_and(|id| chars.iter().any(|x| x == id))
                    {
                        self.remove_buff(b, "not_fragment_carrier");
                    }
                }
            }
            "rogue_2_relic_fight_150" => {
                // TEXT rogue_2_relic_fight_150 damage_resistance "灯火低于50时改为获得35%的庇护"
                if start {
                    let Some(sanity) = self.relic_context_num("sanity") else {
                        return self.relic_context_failed(b);
                    };
                    let Some(threshold) = number("value") else {
                        return self.relic_context_failed(b);
                    };
                    let value = number(if sanity < threshold {
                        "damage_resistance[sanity_low].damage_resistance"
                    } else {
                        "damage_resistance[sanity_high].damage_resistance"
                    });
                    let Some(value) = value else {
                        return self.relic_context_failed(b);
                    };
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .mark = value;
                }
                if ev == Ev::TakeDamage
                    && cx.modk.is_some_and(|p| {
                        p.damage && matches!(p.dtype, DamageType::Physical | DamageType::Magical)
                    })
                {
                    let scale = Fp::ONE - self.relic_buff_event_runtime.states[&b].mark;
                    if let Some(packet) = self.packet_value.as_mut() {
                        *packet = packet.mul(scale);
                    }
                }
            }
            "rogue_3_enemy_lighter_while_mass_loss" => {
                // TEXT rogue_3_relic_fight_26 mass_level "失重时重量额外下降2个等级"
                if start || tick {
                    let Some(delta) = number("mass_level") else {
                        return self.relic_context_failed(b);
                    };
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .mark = delta;
                }
            }
            "rogue_3_enemy_silence[MassLoss]"
            | "rogue_3_enemy_silence[levitate]"
            | "rogue_3_enemy_weak[MassLoss]"
            | "rogue_3_enemy_weak[levitate]" => {
                // TEXT rogue_3_relic_fight_23 silence "进入和解除浮空、失重状态时……10秒内失去特殊能力"
                // TEXT rogue_3_relic_fight_24 damage_scale "10秒内受到的伤害+30%"
                // The separate enemy_get_damage[LevitateAndMassLoss] row owns
                // the 1000/2000 damage. Repeating it here would double damage.
                if start {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .mark = Fp::ZERO;
                }
                if tick {
                    let on = if key.ends_with("[levitate]") {
                        self.world.abnormal[u] & ABN_LEVITATE != 0
                    } else {
                        self.enemy_mass_loss(owner)
                    };
                    let previous = self.relic_buff_event_runtime.states[&b].mark > Fp::ZERO;
                    if on != previous {
                        self.relic_buff_event_runtime
                            .states
                            .get_mut(&b)
                            .unwrap()
                            .mark = if on { Fp::ONE } else { Fp::ZERO };
                        let silence = key.contains("silence");
                        let Some(duration) =
                            number(if silence { "silence" } else { "weak[limit]" })
                        else {
                            return self.relic_context_failed(b);
                        };
                        let amount = if silence {
                            Fp::ZERO
                        } else {
                            let Some(v) = number("damage_scale") else {
                                return self.relic_context_failed(b);
                            };
                            v
                        };
                        self.relic_context_debuff(owner, silence, amount, duration);
                    }
                }
            }
            "rogue_3_increaseMaxHP[shield]" => {
                // TEXT rogue_3_relic_fight_21 max_hp "战斗开始时如果拥有护盾值……最大生命+60%"
                if start {
                    match self.relic_buff_event_runtime.input_shield {
                        Some(n) if n > 0 => {}
                        Some(_) => self.remove_buff(b, "without_input_shield"),
                        None => {
                            self.refuse(
                                Mech::RelicRowRefused,
                                "HaveShieldRoguelike requires inputShield".into(),
                            );
                            return self.relic_context_failed(b);
                        }
                    }
                }
            }
            "rogue_4_inherit_skzams_hp" => {
                // [STUB RoguelikeInheritEnemyHp] This native node is specific
                // to skzams. Other enemies carry its global watcher unchanged.
                // TEXT rogue_4_relic_final_7 key "终曲合声会在作战中出现"
                // The companion level_hidden_group_enable("shadow") row
                // selects the appearance; this row retains its saved HP.
                if start && self.world.unit_meta[u].id == "enemy_2093_skzams" {
                    let Some(ratio) = self.relic_context_num("skzamsHpRatio") else {
                        return self.relic_context_failed(b);
                    };
                    if ratio < Fp::ZERO || ratio > Fp::ONE {
                        self.refuse(
                            Mech::RelicRowRefused,
                            "skzamsHpRatio must lie in [0,1]".into(),
                        );
                        return self.relic_context_failed(b);
                    }
                    self.world.hp[u] = self.world.stats[u].max_hp.mul(ratio);
                }
            }
            "rogue_4_relic_encounter_5" => {
                // TEXT rogue_4_relic_encounter_5 enemy_key "战斗时出现额外敌人，仅在诡谲断章中生效"
                if start {
                    let mode = self
                        .relic_buff_event_runtime
                        .meta
                        .get("rogue4FragmentMode")
                        .and_then(Value::as_bool);
                    let Some(mode) = mode else {
                        self.refuse(
                            Mech::RelicRowRefused,
                            "rogue_4_relic_encounter_5 requires rogue4FragmentMode".into(),
                        );
                        return self.relic_context_failed(b);
                    };
                    let excluded = self.world.unit_meta[u].id == "enemy_2065_skzjs"
                        || self.world.enemy[u].is_some_and(|e| {
                            self.level.enemies[e.template as usize]
                                .talent_bb
                                .iter()
                                .any(|(k, _, _)| k == "parasitic" || k.starts_with("parasitic."))
                        });
                    let chosen = mode
                        && !excluded
                        && self.world.motion[u].mode == 0
                        && number("prob").is_some_and(|p| self.roll(p));
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .done = chosen;
                }
                if ev == Ev::OwnerKilled
                    && self.relic_buff_event_runtime.states[&b].done
                    && self.world.finish_reason[u] != finish::FALLDOWN
                {
                    let Some(enemy) = bb.text("enemy_key") else {
                        return self.relic_context_failed(b);
                    };
                    let spec = SummonSpec {
                        skip_checkpoint:false,
                        host: Role::BuffOwner,
                        key: enemy.into(),
                        count: 1,
                        delay: Fp::from_data(0.95),
                        random_delay: None,
                        bound: Fp::ZERO,
                        managed: true,
                        dont_block: true,
                        only_one: true,
                        map_pos: true,
                        mask: 0,
                        outside: false,
                        stop_if_host_dead: false,
                    };
                    return Some(self.summon_follow_route(owner, &spec));
                }
            }
            "rogue_5_candle_holder_common_buff[stack]" => {
                // TEXT rogue_5_relic_explore_6 attack_speed "编队中每有一名【伺烛客】……+5（最大叠加10层）"
                // TEXT rogue_5_relic_custog_11 atk "每有一名【伺烛客】……生命值，攻击力，防御力+10%"
                if start {
                    let Some(chars) = self.relic_context_chars("candleHolderCharList") else {
                        return self.relic_context_failed(b);
                    };
                    if self
                        .relic_context_char_id(owner)
                        .is_some_and(|id| chars.iter().any(|x| x == id))
                    {
                        let Some(cap) = number("max_stack_cnt") else {
                            return self.relic_context_failed(b);
                        };
                        let count = self.ops[..self.n_squad]
                            .iter()
                            .filter(|op| chars.contains(&op.char_id))
                            .count()
                            .min(cap.floor_int().max(0) as usize);
                        let mods = Self::relic_literal_mods(bb)
                            .into_iter()
                            .map(|(a, f, v)| (a, f, v.mul(Fp::from_int(count as i64))))
                            .collect();
                        self.relic_literal_child(b, owner, "candle_holder_stack", mods, 0, None);
                    }
                }
            }
            "rogue_5_relic_fight_14" => {
                // TEXT rogue_5_relic_fight_14 atk "部署在化境地块上的召唤物……物理法术伤害-50%，攻击力+50%"
                if start {
                    let tile = self.level.tile(World::cell_of(self.world.pos[u]));
                    let on = tile.is_some_and(|tile| {
                        matches!(
                            tile.key.as_str(),
                            "tile_dygmny_1" | "tile_dygmny_2" | "tile_dygmny_3"
                        )
                    });
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .done = on;
                    if on {
                        self.relic_literal_child(
                            b,
                            owner,
                            "dygmny_token",
                            Self::relic_literal_mods(bb),
                            0,
                            None,
                        );
                    }
                }
                if ev == Ev::TakeDamage
                    && self.relic_buff_event_runtime.states[&b].done
                    && cx.modk.is_some_and(|p| {
                        p.damage && matches!(p.dtype, DamageType::Physical | DamageType::Magical)
                    })
                {
                    let Some(resistance) = number("damage_resistance") else {
                        return self.relic_context_failed(b);
                    };
                    if let Some(packet) = self.packet_value.as_mut() {
                        *packet = packet.mul(Fp::ONE - resistance);
                    }
                }
            }
            "rogue_6_from_other_layer" => {
                // TEXT rogue_6_relic_cargo_12 magic_resistance_layer "每拥有1层【探测先锋】，我方法术抗性+10"
                if start {
                    let layers = self
                        .relic_buff_event_runtime
                        .boards
                        .get("rogue_6_enemy_layer_multi")
                        .and_then(|bb| bb.num("stack_layer"));
                    let Some(layers) = layers else {
                        self.refuse(Mech::RelicRowRefused, "AssignGlobalBuffBlackboardToBB requires rogue_6_enemy_layer_multi.stack_layer".into());
                        return self.relic_context_failed(b);
                    };
                    let Some(value) = number("magic_resistance_layer") else {
                        return self.relic_context_failed(b);
                    };
                    self.relic_literal_attr(
                        b,
                        Attr::MagicResistance,
                        false,
                        value.mul(Fp::from_data(layers)),
                    );
                }
            }
            "rogue_6_relic_11" => {
                // TEXT rogue_6_relic_cargo_11 max_hp "与“居民”作战时，敌人生命-40%"
                if start {
                    let Some(tags) = self.relic_context_chars("mapTags") else {
                        return self.relic_context_failed(b);
                    };
                    if tags.iter().any(|tag| tag == "savage") {
                        let Some(value) = number("max_hp") else {
                            return self.relic_context_failed(b);
                        };
                        self.relic_literal_child(
                            b,
                            owner,
                            "savage_enemy_hp",
                            vec![(Attr::MaxHp, FormulaItem::FinalScaler, value)],
                            0,
                            None,
                        );
                    }
                }
            }
            "rogue_6_relic_employ" => {
                // TEXT rogue_6_relic_cargo_10 atk "应急干员的生命值、攻击力和防御力+40%"
                if start {
                    let Some(chars) = self.relic_context_chars("tmpCharList") else {
                        return self.relic_context_failed(b);
                    };
                    if self
                        .relic_context_char_id(owner)
                        .is_some_and(|id| chars.iter().any(|x| x == id))
                    {
                        self.relic_literal_child(
                            b,
                            owner,
                            "temporary_recruit",
                            Self::relic_literal_mods(bb),
                            0,
                            None,
                        );
                    }
                }
            }
            "rogue_6_relic_inventory" => {
                // TEXT rogue_6_relic_cargo_2 atk "零件箱中每有1个零件……生命和攻击力+8%"
                if start {
                    let Some(count) = self.relic_context_num("scrapInventoryCount") else {
                        return self.relic_context_failed(b);
                    };
                    if count < Fp::ZERO {
                        self.refuse(
                            Mech::RelicRowRefused,
                            "scrapInventoryCount must be nonnegative".into(),
                        );
                        return self.relic_context_failed(b);
                    }
                    for (at, field) in [(Attr::Atk, "atk"), (Attr::MaxHp, "max_hp")] {
                        let Some(value) = number(field) else {
                            return self.relic_context_failed(b);
                        };
                        self.relic_literal_attr(b, at, true, value.mul(count));
                    }
                }
            }
            "rogue_6_char_first_summon_enemy" => {
                // TEXT rogue_6_relic_fight_20 enemy_key "首次部署炎国干员时，在其位置召唤一只【炎佑】"
                if start
                    && self.world.unit_meta[u].actual_character
                    && self
                        .relic_buff_event_runtime
                        .counters
                        .get(key)
                        .copied()
                        .unwrap_or(0)
                        == 0
                {
                    if self
                        .relic_buff_event_runtime
                        .meta
                        .get("rogue6DuelStage")
                        .and_then(Value::as_str)
                        .is_some_and(|s| matches!(s, "STAGE_CHOSEN" | "STAGE_READY"))
                    {
                        return Some(true);
                    }
                    let eligible = self
                        .relic_context_char_id(owner)
                        .and_then(|id| self.relic_buff_event_runtime.tags.get(id))
                        .is_some_and(|tags| {
                            tags.iter()
                                .any(|tag| matches!(tag.as_str(), "yan" | "lungmen"))
                        });
                    if eligible {
                        let Some(enemy) = bb.text("enemy_key") else {
                            return self.relic_context_failed(b);
                        };
                        let start_cell = World::cell_of(self.world.pos[u]);
                        let spec = RuntimeSummonSpec {snapshot_tile:false,
                            source: Role::BuffOwner,
                            target: Role::BuffOwner,
                            host: Some(Role::BuffOwner),
                            key: enemy.into(),
                            motion: 1,
                            unharmful: true,
                            always_count_as_killed: false,
                            wait: Fp::ZERO,
                            bound: BbRef::Lit(Some(0.0)),
                            bound_default: 0.0,
                            source_grid: None,
                            target_grid: None,
                            source_end: false,
                            no_end: true,
                            certain_offset: (0, 0),
                            avoid_highland: false,
                            buffs: vec![],
                            buffs_source: Role::BuffOwner,
                        };
                        if self
                            .summon_runtime_route(
                                owner,
                                start_cell,
                                Cell { row: 0, col: 0 },
                                &spec,
                                (Fp::ZERO, Fp::ZERO),
                            )
                            .is_none()
                        {
                            return self.relic_context_failed(b);
                        }
                        self.relic_buff_event_runtime.counters.insert(key.into(), 1);
                    }
                }
            }
            _ => return None,
        }
        Some(true)
    }
}
