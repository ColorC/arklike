//! PC91 MiscSettingModifier711900/711810 and CardBuff lifecycle.
//! These are actual Card property values, independent of the producing manager.
use crate::{battle::Battle, buff::BuffUid, event::Sink, fp::Fp, nodes::BbRef, world::Uid};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExtraBuildParameters {
    pub buildable_type: i32,
    pub advanced_mask: i32,
    pub exclude_no_target: bool,
    pub exclude_walk_enemy: bool,
    pub allow_walk_enemy_in_host_range: bool,
    pub check_manually: bool,
    pub manually_type: i32,
    pub dynamic_mask: i32,
    pub ignore_tile_types: i32,
}
impl ExtraBuildParameters {
    pub fn combine(&mut self, b: Self) {
        self.buildable_type |= b.buildable_type;
        self.advanced_mask |= b.advanced_mask;
        self.exclude_no_target |= b.exclude_no_target;
        self.exclude_walk_enemy |= b.exclude_walk_enemy;
        self.allow_walk_enemy_in_host_range |= b.allow_walk_enemy_in_host_range;
        self.check_manually |= b.check_manually;
        self.manually_type |= b.manually_type;
        self.dynamic_mask |= b.dynamic_mask;
        self.ignore_tile_types |= b.ignore_tile_types;
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub extra_build: ExtraBuildParameters,
    pub dont_occupy_deploy: bool,
    pub dont_occupy_max_deploy: bool,
    pub ignore_respawning: bool,
    pub not_valid_to_build: bool,
    pub advanced_card_build_state: i32,
}
impl Options {
    pub fn combine(&mut self, b: Self) {
        self.extra_build.combine(b.extra_build);
        self.dont_occupy_deploy |= b.dont_occupy_deploy;
        self.dont_occupy_max_deploy |= b.dont_occupy_max_deploy;
        self.ignore_respawning |= b.ignore_respawning;
        self.not_valid_to_build |= b.not_valid_to_build;
        self.advanced_card_build_state |= b.advanced_card_build_state;
    }
    pub fn from_blackboard(bb: &BTreeMap<String, f32>) -> Self {
        let i = |k: &str| bb.get(k).map_or(0, |v| crate::g3f::pc_blackboard_int(*v));
        let b = |k: &str| bb.get(k).is_some_and(|v| v.abs() > 1e-5_f32 || v.is_nan());
        Self {
            extra_build: ExtraBuildParameters {
                buildable_type: i("buildable_type"),
                advanced_mask: i("advanced_buildable_mask"),
                exclude_no_target: b("exclude_no_target_tile"),
                exclude_walk_enemy: b("exclude_occupied_by_walk_enemy"),
                allow_walk_enemy_in_host_range: b("allow_walk_enemy_in_host_range"),
                check_manually: b("check_manually_buildable_type"),
                manually_type: i("manually_buildable_type"),
                dynamic_mask: i("dynamic_build_condition_mask"),
                ignore_tile_types: i("ignore_buildable_type_tile_types"),
            },
            dont_occupy_deploy: b("dont_occupy_deploy_cnt"),
            dont_occupy_max_deploy: b("dont_occupy_max_deploy_cnt"),
            ignore_respawning: b("ignore_respawning_state"),
            not_valid_to_build: b("not_valid_to_build"),
            advanced_card_build_state: 0,
        }
    }
    pub fn permits_state(self, state: u8) -> bool {
        !self.not_valid_to_build && (matches!(state, 1 | 4) || self.ignore_respawning && state == 3)
    }
}

pub const BOARD_KEYS: &[&str] = &[
    "buildable_type",
    "advanced_buildable_mask",
    "exclude_no_target_tile",
    "exclude_occupied_by_walk_enemy",
    "allow_walk_enemy_in_host_range",
    "check_manually_buildable_type",
    "manually_buildable_type",
    "dynamic_build_condition_mask",
    "ignore_buildable_type_tile_types",
    "dont_occupy_deploy_cnt",
    "dont_occupy_max_deploy_cnt",
    "ignore_respawning_state",
    "not_valid_to_build",
    "respawn_time",
    "min_respawn_time",
    "max_respawn_time",
    "respawn_disabled",
    "respawn_stopped",
    "not_add_respawn_cost_cnt",
    "is_override_respawn_time",
    "remaining_respawn_time",
    "respawn_time_max_mult",
    "value",
    "cost_scale",
    "multiplier_max_offset",
];
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub fields: Vec<(String, BbRef)>,
}
pub fn compile(bb: &dyn Fn(&str) -> Option<f64>) -> Plan {
    Plan {
        fields: BOARD_KEYS
            .iter()
            .map(|k| (k.to_string(), crate::nodes::bbref(k, bb)))
            .collect(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Life {
    UntilNextSpawn = 0,
    HoldByBuff = 1,
    AllTheTime = 2,
    UntilNextSpawnSyncWithBuff = 3,
    Immediately = 4,
    UntilNextSpawnDeckTriggerOnce = 5,
    Limited = 6,
}
impl Life {
    pub fn from_name(name: &str) -> Result<Self, String> {
        Ok(match name {
            "UNTIL_NEXT_SPAWN" => Self::UntilNextSpawn,
            "HOLD_BY_BUFF" => Self::HoldByBuff,
            "ALL_THE_TIME" => Self::AllTheTime,
            "UNTIL_NEXT_SPAWN_SYNC_WITH_BUFF" => Self::UntilNextSpawnSyncWithBuff,
            "IMMEDIATELY" => Self::Immediately,
            "UNTIL_NEXT_SPAWN_DECK_TRIGGER_ONCE" => Self::UntilNextSpawnDeckTriggerOnce,
            "LIMITED" => Self::Limited,
            _ => return Err(format!("native CardBuff LifeType source invalid: {name}")),
        })
    }
}
#[derive(Clone, Debug)]
pub struct PeriodModifier {
    pub value: Fp,
    pub ratio: bool,
    pub disabled: bool,
    pub stopped: bool,
    pub add_cost_count: bool,
    pub min: Fp,
    pub max: Fp,
    pub override_value: bool,
}
impl PeriodModifier {
    fn from_board(bb: &BTreeMap<String, f32>, ratio: bool) -> Option<Self> {
        let mut m = Self {
            value: Fp::ZERO,
            ratio,
            disabled: false,
            stopped: false,
            add_cost_count: true,
            min: bb
                .get("min_respawn_time")
                .map_or(Fp::ZERO, |v| Fp::from_f32(*v)),
            max: bb
                .get("max_respawn_time")
                .map_or(-Fp::ONE, |v| Fp::from_f32(*v)),
            override_value: false,
        };
        if bb.contains_key("respawn_disabled") {
            m.disabled = true;
            m.ratio = false;
        } else if bb.contains_key("respawn_stopped") {
            m.stopped = true;
            m.ratio = false;
        } else if let Some(&v) = bb.get("respawn_time") {
            m.value = Fp::from_f32(v);
            m.add_cost_count = !bb.contains_key("not_add_respawn_cost_cnt");
            m.override_value = bb
                .get("is_override_respawn_time")
                .is_some_and(|v| v.abs() > 1e-5 || v.is_nan());
        } else if bb.contains_key("not_add_respawn_cost_cnt") {
            m.ratio = false;
            m.add_cost_count = !bb
                .get("not_add_respawn_cost_cnt")
                .is_some_and(|v| v.abs() > 1e-5 || v.is_nan());
        } else {
            return None;
        }
        Some(m)
    }
}
#[derive(Clone, Copy, Debug)]
struct RemainingModifier {
    value: Fp,
    ratio: bool,
    max_mult: Fp,
}
impl RemainingModifier {
    fn from_board(bb: &BTreeMap<String, f32>, ratio: bool) -> Option<Self> {
        if let Some(v) = bb.get("remaining_respawn_time") {
            Some(Self {
                value: Fp::from_f32(*v),
                ratio,
                max_mult: Fp::ZERO,
            })
        } else {
            bb.get("respawn_time_max_mult").map(|v| Self {
                value: Fp::ZERO,
                ratio: false,
                max_mult: Fp::from_f32(*v),
            })
        }
    }
}
#[derive(Clone, Debug)]
struct Entry {
    id: u64,
    key: Option<String>,
    stack_key: Option<String>,
    source: Option<Uid>,
    owner: Option<BuffUid>,
    life: Life,
    remaining: Option<Fp>,
    misc: Options,
    period: Option<PeriodModifier>,
    cost_id: Option<u64>,
    remaining_modifier: Option<RemainingModifier>,
    source_card: Option<usize>,
}
#[derive(Clone, Copy, Debug)]
pub struct Added {
    pub id: u64,
    pub cost_id: Option<u64>,
}
#[derive(Clone, Debug, Default)]
pub struct Runtime {
    next: u64,
    cards: BTreeMap<usize, Vec<Entry>>,
    cached: BTreeMap<usize, Options>,
    pub units: BTreeMap<Uid, Options>,
    unit_flags: BTreeMap<Uid, bool>,
    cached_periods: BTreeMap<usize, Vec<PeriodModifier>>,
    deferred_cost: Vec<(usize, u64)>,
}
impl Runtime {
    /// Card ctor/_UpdateCardBuff starts every Misc option at its known zero.
    pub fn options(&self, ti: usize) -> Options {
        self.cached.get(&ti).copied().unwrap_or_default()
    }
    fn recompute(&mut self, ti: usize) {
        let mut options = Options::default();
        for e in self.cards.get(&ti).into_iter().flatten() {
            options.combine(e.misc);
        }
        self.cached.insert(ti, options);
        self.cached_periods.insert(
            ti,
            self.cards
                .get(&ti)
                .into_iter()
                .flatten()
                .filter_map(|e| e.period.clone())
                .collect(),
        );
    }
    fn remove_entry(&mut self, ti: usize, id: u64) -> Result<Entry, String> {
        let entries = self
            .cards
            .get_mut(&ti)
            .ok_or("native CardBuff owner slot absent")?;
        let at = entries
            .iter()
            .position(|e| e.id == id)
            .ok_or("native CardBuff identity absent")?;
        Ok(entries.remove(at))
    }
}
impl<S: Sink> Battle<S> {
    pub(crate) fn native_card_misc_ready(&self, ti: usize) -> Result<bool, String> {
        let c = self.cards.get(ti).ok_or("Card.isAvailable slot absent")?;
        let t = self.ops.get(ti).ok_or("Card.isAvailable data absent")?;
        let native = c.native.ok_or("Card.isAvailable ctor absent")?;
        let misc = self.native_card_misc(ti)?;
        Ok(misc.permits_state(native.state)
            && c.remaining.is_none_or(|count| {
                count > 0
                    || t.level_token_card
                        .as_ref()
                        .is_some_and(|p| p.infinity == Some(true))
            })
            && t.level_token_card.as_ref().is_none_or(|p| {
                !p.hidden
                    && p.refusal.is_none()
                    && (misc.dont_occupy_max_deploy
                        || native
                            .max_deploy
                            .is_some_and(|max| c.spawned < i64::from(max)))
            })
            && !self.game_mode_card_hidden(ti))
    }
    pub(crate) fn read_native_card_buff_plan(
        &self,
        cx: &crate::systems::nodes::Ctx,
        p: &Plan,
    ) -> BTreeMap<String, f32> {
        p.fields
            .iter()
            .filter_map(|(key, v)| {
                match v {
                    BbRef::Lit(v) => *v,
                    BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, *v)),
                }
                .map(|v| (key.clone(), v))
            })
            .collect()
    }
    pub(crate) fn native_card_misc(&self, ti: usize) -> Result<Options, String> {
        self.cards.get(ti).ok_or("native Card Misc slot absent")?;
        Ok(self
            .environments
            .native_card_misc
            .cached
            .get(&ti)
            .copied()
            .unwrap_or_default())
    }
    pub(crate) fn native_card_misc_live_ids(&self, ti: usize) -> Result<Vec<u64>, String> {
        self.cards.get(ti).ok_or("native Card Misc slot absent")?;
        Ok(self
            .environments
            .native_card_misc
            .cards
            .get(&ti)
            .into_iter()
            .flatten()
            .map(|e| e.id)
            .collect())
    }
    pub(crate) fn native_character_card_misc(&self, uid: Uid) -> Result<Options, String> {
        let mut options = self
            .environments
            .native_card_misc
            .units
            .get(&uid)
            .copied()
            .ok_or("Character BuildAt Misc snapshot absent".to_owned())?;
        if let Some(&on) = self.environments.native_card_misc.unit_flags.get(&uid) {
            options.dont_occupy_deploy = on;
        }
        Ok(options)
    }
    pub(crate) fn native_character_uses_deploy_slot(&self, uid: Uid) -> Result<bool, String> {
        let op = self
            .world
            .op
            .get(uid as usize)
            .and_then(Option::as_ref)
            .ok_or("Character deploy slot descriptor absent")?;
        if op.template as usize >= self.n_squad {
            return Ok(false);
        }
        let base = self.passive_uses_slot(op.template as usize);
        // Predefined units have no Deck.BuildAt receipt and are not charged.
        Ok(base && !self.native_character_card_misc(uid)?.dont_occupy_deploy)
    }
    pub(crate) fn native_card_misc_snapshot(
        &mut self,
        ti: usize,
        uid: Uid,
        options: Options,
    ) -> Result<(), String> {
        self.cards.get(ti).ok_or("BuildAt Card absent")?;
        self.world
            .op
            .get(uid as usize)
            .and_then(Option::as_ref)
            .ok_or("BuildAt Character absent")?;
        if self
            .environments
            .native_card_misc
            .units
            .insert(uid, options)
            .is_some()
        {
            return Err("duplicate Character BuildAt Misc receipt".into());
        }
        Ok(())
    }
    pub(crate) fn native_set_character_dont_occupy(
        &mut self,
        uid: Uid,
        on: bool,
    ) -> Result<(), String> {
        let op = self
            .world
            .op
            .get(uid as usize)
            .and_then(Option::as_ref)
            .ok_or("Character.SetDontOccupyDeployCntFlag descriptor absent")?;
        let ti = op.template as usize;
        if !self.world.unit_meta[uid as usize].actual_character {
            return Err("Character.SetDontOccupyDeployCntFlag native inheritance absent".into());
        }
        // Character field starts false independently of Deck.BuildAt; a
        // predefined Character can receive this setter without a Deck card.
        let before = self
            .environments
            .native_card_misc
            .unit_flags
            .get(&uid)
            .copied()
            .or_else(|| {
                self.environments
                    .native_card_misc
                    .units
                    .get(&uid)
                    .map(|o| o.dont_occupy_deploy)
            })
            .unwrap_or(false);
        if before != on
            && self.world.alive[uid as usize]
            && ti < self.n_squad
            && self.passive_uses_slot(ti)
        {
            self.deployed += if on { -1 } else { 1 };
        }
        self.environments
            .native_card_misc
            .unit_flags
            .insert(uid, on);
        Ok(())
    }
    fn flush_native_card_immediate_cost(&mut self, ti: Option<usize>) -> Result<(), String> {
        let mut gone = Vec::new();
        self.environments
            .native_card_misc
            .deferred_cost
            .retain(|&(card, id)| {
                if ti.is_none_or(|ti| ti == card) {
                    gone.push((card, id));
                    false
                } else {
                    true
                }
            });
        for (card, id) in gone {
            self.remove_native_card_cost_modifier(card, id)?;
        }
        Ok(())
    }
    pub(crate) fn add_native_card_buff_from_board(
        &mut self,
        ti: usize,
        board: &BTreeMap<String, f32>,
        ratio: bool,
        life: Life,
        key: Option<String>,
        source: Option<Uid>,
        owner: Option<BuffUid>,
    ) -> Result<Added, String> {
        self.cards
            .get(ti)
            .and_then(|c| c.native)
            .ok_or("native CardBuff Card ctor absent")?;
        if let Some(b) = owner {
            self.buffs
                .insts
                .get(b as usize)
                .ok_or("native CardBuff source Buff identity absent")?;
        }
        // Every original ctor706ad0/706d30/706fd0 initializes -1, including
        // LifeType.LIMITED. Only SetRemainingTime706a60 starts that timer.
        let remaining = Some(-Fp::ONE);
        let key = key
            .filter(|k| !k.is_empty())
            .or_else(|| owner.map(|b| self.buffs.spec_of(b).key.clone()));
        let stack_key = owner
            .map(|b| self.buffs.spec_of(b).override_key.clone())
            .or_else(|| key.clone());
        let cost = board
            .keys()
            .any(|k| matches!(k.as_str(), "value" | "cost_scale" | "multiplier_max_offset"))
            .then(|| crate::native_card_cost::RuntimeCostModifier {
                delta: board
                    .get("value")
                    .map_or(0, |v| crate::g3f::pc_blackboard_int(*v)),
                raw_scale: board
                    .get("cost_scale")
                    .map_or(Fp::ONE, |v| Fp::from_f32(*v)),
                multiplier_max_offset: board
                    .get("multiplier_max_offset")
                    .map_or(Fp::ZERO, |v| Fp::from_f32(*v)),
            });
        let id = self
            .environments
            .native_card_misc
            .next
            .checked_add(1)
            .ok_or("native CardBuff identity overflow")?;
        let cost_id = cost
            .map(|c| self.add_native_card_cost_modifier(ti, c))
            .transpose()?;
        let rt = &mut self.environments.native_card_misc;
        rt.next = id;
        rt.cards.entry(ti).or_default().push(Entry {
            id,
            key,
            stack_key,
            source,
            owner,
            life,
            remaining,
            misc: Options::from_blackboard(board),
            period: PeriodModifier::from_board(board, ratio),
            cost_id,
            remaining_modifier: RemainingModifier::from_board(board, ratio),
            source_card: None,
        });
        rt.recompute(ti);
        self.native_card_refresh_runtime_options(ti)?;
        Ok(Added { id, cost_id })
    }
    fn raw_remove_native_card_buff(&mut self, ti: usize, id: u64) -> Result<(), String> {
        let e = self.environments.native_card_misc.remove_entry(ti, id)?;
        if let Some(c) = e.cost_id {
            self.environments
                .native_card_misc
                .deferred_cost
                .push((ti, c));
        }
        Ok(())
    }
    pub(crate) fn add_native_card_buff_by_card(
        &mut self,
        ti: usize,
        board: &BTreeMap<String, f32>,
        ratio: bool,
        life: Life,
        key: Option<String>,
        source_card: usize,
    ) -> Result<Added, String> {
        let source_key = self
            .ops
            .get(source_card)
            .ok_or("native source Card data absent")?
            .char_id
            .clone();
        self.cards
            .get(source_card)
            .ok_or("native source Card identity absent")?;
        let key = key.filter(|k| !k.is_empty()).or(Some(source_key.clone()));
        let added =
            self.add_native_card_buff_from_board(ti, board, ratio, life, key, None, None)?;
        if let Some(e) = self
            .environments
            .native_card_misc
            .cards
            .get_mut(&ti)
            .and_then(|es| es.iter_mut().find(|e| e.id == added.id))
        {
            e.source_card = Some(source_card);
            e.stack_key = Some(source_key);
        }
        Ok(added)
    }
    pub(crate) fn remove_native_card_buff(&mut self, ti: usize, id: u64) -> Result<(), String> {
        self.raw_remove_native_card_buff(ti, id)?;
        self.native_card_refresh_runtime_options(ti)
    }
    pub(crate) fn set_native_card_buff_remaining_time(
        &mut self,
        ti: usize,
        id: u64,
        time: Fp,
    ) -> Result<(), String> {
        let entry = self
            .environments
            .native_card_misc
            .cards
            .get_mut(&ti)
            .and_then(|es| es.iter_mut().find(|e| e.id == id))
            .ok_or("native CardBuff SetRemainingTime identity absent")?;
        entry.remaining = Some(time);
        Ok(())
    }
    pub(crate) fn native_card_buff_stack_count(&self, ti: usize, key: &str) -> usize {
        self.environments
            .native_card_misc
            .cards
            .get(&ti)
            .into_iter()
            .flatten()
            .filter(|e| e.stack_key.as_deref() == Some(key))
            .count()
    }
    pub(crate) fn finish_native_card_buffs_by_key(
        &mut self,
        key: &str,
        only_card: Option<usize>,
    ) -> Result<(), String> {
        self.finish_native_card_buffs_by_optional_key(Some(key), only_card)
    }
    fn finish_native_card_buffs_by_optional_key(
        &mut self,
        key: Option<&str>,
        only_card: Option<usize>,
    ) -> Result<(), String> {
        // 6ebd30 updates each selected nonempty Card even if no key matched.
        // String equality also accepts null, used by a direct life5 ctor.
        let touched = self
            .environments
            .native_card_misc
            .cards
            .iter()
            .filter(|(ti, es)| !es.is_empty() && only_card.is_none_or(|wanted| **ti == wanted))
            .map(|(&ti, _)| ti)
            .collect::<Vec<_>>();
        let ids = self
            .environments
            .native_card_misc
            .cards
            .iter()
            .flat_map(|(&ti, es)| {
                es.iter()
                    .filter(move |e| {
                        e.key.as_deref() == key && only_card.is_none_or(|wanted| ti == wanted)
                    })
                    .map(move |e| (ti, e.id))
            })
            .collect::<Vec<_>>();
        for (ti, id) in ids {
            self.raw_remove_native_card_buff(ti, id)?;
        }
        for ti in touched {
            self.native_card_refresh_runtime_options(ti)?;
        }
        Ok(())
    }
    pub(crate) fn native_card_runtime_period(
        &self,
        ti: usize,
        mut period: Fp,
    ) -> Result<Fp, String> {
        self.cards.get(ti).ok_or("native Card period slot absent")?;
        let mods = self
            .environments
            .native_card_misc
            .cached_periods
            .get(&ti)
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        for m in &mods {
            if !m.disabled && !m.ratio {
                period = if m.override_value {
                    m.value
                } else {
                    period + m.value
                };
            }
        }
        for m in &mods {
            if m.ratio {
                period = period.mul(crate::attributes::process_final_scaler(m.value));
            }
        }
        for m in &mods {
            if m.max >= Fp::ZERO {
                let p = period.as_f32();
                let min = m.min.as_f32();
                let max = m.max.as_f32();
                period = Fp::from_f32(if p < min {
                    min
                } else if p > max {
                    max
                } else {
                    p
                });
            }
        }
        Ok(period)
    }
    pub(crate) fn native_card_refresh_runtime_options(&mut self, ti: usize) -> Result<(), String> {
        // _UpdateCardBuff6f0c30: purge invalid owner pointers first; a MarkFinish
        // Buff stays a valid ObjectPtr until native container cleanup removes it.
        self.flush_native_card_immediate_cost(Some(ti))?;
        let stale = self
            .environments
            .native_card_misc
            .cards
            .get(&ti)
            .into_iter()
            .flatten()
            .filter(|e| {
                matches!(e.life, Life::HoldByBuff | Life::UntilNextSpawnSyncWithBuff)
                    && e.owner.is_none_or(|b| {
                        self.buffs.insts.get(b as usize).is_none_or(|inst| {
                            !self
                                .buffs
                                .by_owner
                                .get(inst.owner as usize)
                                .is_some_and(|v| v.contains(&b))
                        })
                    })
            })
            .map(|e| e.id)
            .collect::<Vec<_>>();
        for id in stale {
            self.raw_remove_native_card_buff(ti, id)?;
        }
        self.flush_native_card_immediate_cost(Some(ti))?;
        self.environments.native_card_misc.recompute(ti);
        let opts = self.native_card_misc(ti)?;
        let mods = self
            .environments
            .native_card_misc
            .cached_periods
            .get(&ti)
            .into_iter()
            .flatten();
        let (mut disabled, mut stopped, mut add) = (false, false, true);
        for m in mods {
            disabled |= m.disabled;
            stopped |= m.stopped;
            add &= m.add_cost_count;
        }
        // PC6f0c30 reads Card.attributes.respawnTime, not any Entity's attrs.
        let attributes = self
            .ops
            .get(ti)
            .ok_or("native Card attribute snapshot absent")?;
        // data::operator builds respawn_time from the original respawnTime
        // attribute. respawn_time_data is an optional recorded-memory override,
        // not a presence bit for that table-derived property.
        let raw = attributes.respawn_time_data.unwrap_or(attributes.respawn_time);
        let base = Fp::from_int(raw);
        let period = self.native_card_runtime_period(ti, base)?.max(Fp::ZERO);
        {
            let card = self
                .cards
                .get_mut(ti)
                .ok_or("native Card runtime slot absent")?;
            card.respawn_disabled = disabled;
            card.respawn_timer_stopped = stopped;
            let native = card
                .native
                .as_mut()
                .ok_or("native Card runtime ctor absent")?;
            native.dont_occupy_max_deploy = opts.dont_occupy_max_deploy;
            native.add_cost_count = add;
            native.new_respawn_period = period;
        }
        if self.card_respawning(ti)? {
            let timer = self.cards[ti]
                .respawn_timer
                .as_ref()
                .ok_or("native remaining timer absent")?;
            let current = timer.remaining;
            let mut value = current;
            let mut mult = Fp::ZERO;
            // PeriodicTimer.isReady1e4b560 delegates to MathUtil.IsZero(FP),
            // distinct from PeriodicTimer.Update's raw-zero clamp.
            let apply = timer.is_valid() && timer.remaining.raw().unsigned_abs() >= 42_950;
            let mods = self
                .environments
                .native_card_misc
                .cards
                .get(&ti)
                .into_iter()
                .flatten()
                .filter_map(|e| e.remaining_modifier)
                .collect::<Vec<_>>();
            for m in &mods {
                if apply && !m.ratio {
                    value = value - m.value;
                }
                mult += m.max_mult;
            }
            for m in &mods {
                if apply && m.ratio {
                    value = value.mul(m.value);
                }
            }
            if (current - value).raw().unsigned_abs() >= 42_950 || mult != Fp::ZERO {
                // PC6f133e FP(long0x100000000) wraps to0; no conventional +1.
                value = value - period.mul(mult);
                self.cards[ti]
                    .respawn_timer
                    .as_mut()
                    .ok_or("native remaining timer absent")?
                    .set_remaining(value.max(Fp::ZERO));
                self.native_card_sync_deadline(ti)?;
            }
        }
        // Native raw-removes all life4 rows only after publishing these caches.
        let immediate = self
            .environments
            .native_card_misc
            .cards
            .get(&ti)
            .into_iter()
            .flatten()
            .filter(|e| e.life == Life::Immediately)
            .map(|e| e.id)
            .collect::<Vec<_>>();
        for id in immediate {
            self.raw_remove_native_card_buff(ti, id)?;
        }
        Ok(())
    }
    pub(crate) fn native_card_buffs_on_spawned(&mut self, ti: usize) -> Result<(), String> {
        let entries = self
            .environments
            .native_card_misc
            .cards
            .get(&ti)
            .cloned()
            .unwrap_or_default();
        for e in entries.into_iter().rev() {
            if !self
                .environments
                .native_card_misc
                .cards
                .get(&ti)
                .is_some_and(|es| es.iter().any(|live| live.id == e.id))
            {
                continue;
            }
            match e.life {
                Life::UntilNextSpawn => {
                    self.raw_remove_native_card_buff(ti, e.id)?;
                }
                Life::UntilNextSpawnSyncWithBuff => {
                    if let Some(b) = e.owner {
                        self.dec_stack_or_finish(b, 1, "card_spawned");
                    } else {
                        self.raw_remove_native_card_buff(ti, e.id)?;
                    }
                }
                Life::UntilNextSpawnDeckTriggerOnce => {
                    self.finish_native_card_buffs_by_optional_key(e.key.as_deref(), None)?;
                }
                _ => {}
            }
        }
        self.native_card_refresh_runtime_options(ti)
    }
    pub(crate) fn native_card_buffs_tick(&mut self) -> Result<(), String> {
        for ti in 0..self.cards.len() {
            self.native_card_buffs_tick_card(ti)?;
        }
        Ok(())
    }
    pub(crate) fn native_card_buffs_tick_card(&mut self, card: usize) -> Result<(), String> {
        // Card.OnTick6ed530 calls this after its timer, and ticks only life6.
        let mut expired = Vec::new();
        for (&ti, entries) in &mut self.environments.native_card_misc.cards {
            if ti != card {
                continue;
            }
            for e in entries.iter_mut().filter(|e| e.life == Life::Limited) {
                if let Some(left) = e.remaining.as_mut() {
                    if *left >= Fp::ZERO {
                        *left = *left - self.dt;
                        if *left <= Fp::ZERO {
                            expired.push((ti, e.id));
                        }
                    }
                }
            }
        }
        let mut touched = std::collections::BTreeSet::new();
        for (ti, id) in expired {
            self.raw_remove_native_card_buff(ti, id)?;
            touched.insert(ti);
        }
        for ti in touched {
            self.native_card_refresh_runtime_options(ti)?;
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    include!("native_card_misc_tests.rs");
}
