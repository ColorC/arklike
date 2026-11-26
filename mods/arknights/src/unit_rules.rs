//! Fan unit rules (fan content: enemy mechanics the original prefabs cannot
//! combine). The original binds every ability to an enemy prefab, so one
//! enemy can carry only one prefab's set; fan content combines passive
//! effects ("regenerates faster below half HP" + "defence aura", "heal-down
//! on hit" + "first time below half: heal"). These rules attach data triggers to an
//! enemy key, beside whatever its prefab does:
//!   hit -- its damage on an opposite-side unit puts `buff` on the target
//!                (`duration` s; optional per-target `cooldown` s); with
//!                `every` N only each Nth hit counts; `healRatio` heals the
//!                holder by that share of its max HP per counted hit
//!   hp_below -- first time its HP < `ratio` x max HP: heal `healRatio` x max
//!                HP and / or put `buff` on itself (`duration`, None = kept);
//!                with `life` N only in that life (N revivals so far, the
//!                native RebornTalent respawn count), and a `ratio` above 1
//!                fires as soon as that life starts
//!   blocked / unblocked -- holds `buff` on itself while (not) blocked
//!   aura -- holds `buff` on `who` units within `radius` tiles (not itself)
//!   interval -- every `interval` s (optionally only `whileBlocked`): damage
//!                `atkScale` x ATK + `damage` + `maxHpRatio` x the target's
//!                max HP of `damageType`, heal `healAtkScale` x ATK
//!                (only units below `ratio` x max HP when given) and / or
//!                `buff` (`duration`) on `who` units within `radius` tiles
//!   charge_full -- the set's `charge` reached its max: the same effects as
//!                interval (area) plus self `buff` / `healRatio`; then the
//!                charge resets to 0
//!   charge_empty -- the charge dropped to 0 from above: same effects
//!   reborn -- the holder came back from its native RebornTalent revival
//!                (with `life` N only on the Nth revival): same effects
//!   kill -- the holder killed an opposite-side unit: same effects
//!   ep_burst / controlled / device / count -- see `TRIGGERS` (the one
//!                table of every `when`, kept in step with the README rules
//!                section).
//! Event rules (charge_full and below) may also hurt the holder itself
//! (`selfMaxHpRatio`: that share of its max HP as true damage it deals
//! itself) and end its buffs by key (`endBuffs`). A set's `attackTypes`
//! gives each damage packet of the holder a damage type drawn from the
//! battle's seeded random source.
//! A set may carry a charge resource (`charge`): gains per second (with
//! `perSecondBelow` r only while HP < r x max HP), per hit dealt, per hit
//! taken and per point of HP lost (`perDamageTaken`); loses `lossOnControl`
//! when a control state (stun, freeze, sleep, levitate) starts;
//! `takenPerPoint` changes the holder's damage taken per point (-0.01 = 1%
//! less per point). A rule with `chargeAtLeast` fires only while the
//! charge is at least that, and `chargeCost` is taken from the charge when
//! it fires (hit, interval, reborn, kill). Self buffs with `untilHit` end
//! after the holder's next hit settles.
//! `who`: `opposite` (default) or `same` side as the holder; `keys` narrows
//! area rules to units with those enemy keys / charIds. Buffs are
//! buff_table rows or keys (fan row extensions included). Distances are
//! world distances between unit positions. Vanilla input has no rules.
use crate::battle::Battle;
use crate::buff::{BuffUid, SourceKind, SpecId};
use crate::event::{Kind, Sink, UnitRef};
use crate::fp::Fp;
use crate::world::Uid;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Control states (`lossOnControl`, `controlled`).
const CONTROL: u32 = crate::buff::ABN_STUNNED | crate::buff::ABN_FROZEN | crate::buff::ABN_SLEEP | crate::buff::ABN_LEVITATE;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum When {
    Hit,
    HpBelow,
    Blocked,
    Unblocked,
    Aura,
    Interval,
    ChargeFull,
    ChargeEmpty,
    Reborn,
    Kill,
    EpBurst,
    Controlled,
    Device,
    Count,
}

/// Every rule trigger: (`when` name, what fires it). One table; the
/// README rules section lists the same names.
/// Enemy rules can use `blinkTo` on any trigger except blocked, unblocked
/// and aura. Intervals can use buff gates and opt in to blink clock resets.
pub const TRIGGERS: &[(When, &str, &str)] = &[
    (When::Hit, "hit", "the holder's damage settles on an opposite-side unit (buff on that unit)"),
    (When::HpBelow, "hp_below", "first time the holder's HP < ratio x max HP (per life with `life`)"),
    (When::Blocked, "blocked", "held while the holder is blocked"),
    (When::Unblocked, "unblocked", "held while the holder is not blocked"),
    (When::Aura, "aura", "held on `who` units within `radius`"),
    (When::Interval, "interval", "every `interval` s while its buff gates pass"),
    (When::ChargeFull, "charge_full", "the set's charge reached its max"),
    (When::ChargeEmpty, "charge_empty", "the set's charge dropped to 0 from above"),
    (When::Reborn, "reborn", "the holder came back from a revival (`life` N: the Nth)"),
    (When::Kill, "kill", "the holder killed an opposite-side unit"),
    (When::EpBurst, "ep_burst", "an element burst started on the holder (`element` filters)"),
    (When::Controlled, "controlled", "a control state (stun, freeze, sleep, levitate) started on the holder"),
    (When::Device, "device", "a level device's counter went up / down or it released (`device`, `deviceEvent`)"),
    (When::Count, "count", "level counter `counter` (a finishRules index) reached `count` (once)"),
];

impl When {
    /// Its `TRIGGERS` row (every variant has one: `triggers_table_is_whole`).
    pub fn row(self) -> &'static (When, &'static str, &'static str) {
        TRIGGERS.iter().find(|t| t.0 == self).expect("TRIGGERS lists every When")
    }
}

/// `deviceEvent` of a `device` rule (none: any of them).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DeviceEvent {
    Up,
    Down,
    Release,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    #[default]
    Opposite,
    Same,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DamageKind {
    #[default]
    Physical,
    Magical,
    True,
}

impl DamageKind {
    pub fn damage_type(self) -> crate::data::DamageType {
        match self {
            DamageKind::Physical => crate::data::DamageType::Physical,
            DamageKind::Magical => crate::data::DamageType::Magical,
            DamageKind::True => crate::data::DamageType::True,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnitRule {
    pub when: When,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(default)]
    pub who: Who,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<f64>,
    /// Blink the enemy holder to the next [col, row]. Identical ordered
    /// lists share a cursor on the same holder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blink_to: Option<Vec<[i32; 2]>>,
    /// Interval clocks run only while this enabled buff is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_buff: Option<String>,
    /// Interval clocks run only while this enabled buff is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forbid_buff: Option<String>,
    /// A successful rule blink restarts this interval clock.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reset_on_blink: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub while_blocked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buff: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heal_ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atk_scale: Option<f64>,
    #[serde(default)]
    pub damage_type: DamageKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heal_atk_scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u32>,
    /// Self buffs (hp_below, charge_full) end after the holder's next hit.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub until_hit: bool,
    /// hp_below: only in this life (revivals so far).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<u32>,
    /// Rule damage: a fixed amount (as the attack value of the packet).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<f64>,
    /// Rule damage: this share of the target's max HP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_hp_ratio: Option<f64>,
    /// Fires only while the set's charge is at least this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charge_at_least: Option<f64>,
    /// Taken from the set's charge when the rule fires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charge_cost: Option<f64>,
    /// Event / hit rules: the holder deals itself this share of its max HP
    /// as true damage (a self packet: `damageTakenFrom: "others"` rows do
    /// not scale it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_max_hp_ratio: Option<f64>,
    /// Event rules: the holder's buffs with these keys end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub end_buffs: Vec<String>,
    /// ep_burst: only this element (`ELEMENT_NAMES`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<String>,
    /// device: only this device id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_event: Option<DeviceEvent>,
    /// count: the finishRules index whose counter is read, and the count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// Area rules (aura, interval, event rules with `radius`): only units
    /// with these keys (enemy key or operator charId); empty: any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
}

impl UnitRule {
    fn has_buff_gate(&self) -> bool {
        self.require_buff.is_some() || self.forbid_buff.is_some()
    }
}

/// A charge resource on a rule set.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Charge {
    pub max: f64,
    #[serde(default)]
    pub initial: f64,
    #[serde(default)]
    pub per_second: f64,
    #[serde(default)]
    pub per_hit: f64,
    #[serde(default)]
    pub per_hit_taken: f64,
    #[serde(default)]
    pub loss_on_control: f64,
    #[serde(default)]
    pub taken_per_point: f64,
    /// Gain per point of HP the holder loses.
    #[serde(default)]
    pub per_damage_taken: f64,
    /// `perSecond` only while HP < this x max HP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_second_below: Option<f64>,
}

/// Snapshot `unitRules`: the rules of one enemy key, or (`char`) of one
/// operator character: an operator holds `hit` rules only, through the same
/// hit path (its damage on an enemy puts `buff` on that enemy).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnitRuleSet {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub enemy: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char: Option<String>,
    pub rules: Vec<UnitRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charge: Option<Charge>,
    /// Each physical / magical / true damage packet of the holder takes one
    /// of these types, drawn from the battle's seeded random source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attack_types: Vec<DamageKind>,
}

#[derive(Clone, Debug)]
struct Compiled {
    rule: UnitRule,
    spec: Option<SpecId>,
}

#[derive(Clone, Debug, Default)]
struct HolderRt {
    hp_fired: Vec<bool>,
    /// State buffs (blocked / unblocked) per rule.
    state: Vec<Option<BuffUid>>,
    /// Aura buffs: (target, rule, buff).
    aura: Vec<(Uid, usize, BuffUid)>,
    /// Interval clocks per rule (seconds since the holder appeared).
    clock: Vec<Fp>,
    blink_cursor: BTreeMap<Vec<[i32; 2]>, usize>,
    blink_frame: Option<u32>,
    /// Hit cooldowns: (rule, target) -> play time when usable again.
    cooldown: BTreeMap<(usize, Uid), Fp>,
    /// Hit counts per rule (for `every`).
    hits: BTreeMap<usize, u32>,
    charge: Option<Fp>,
    /// The charge at the end of the last charge step (charge_empty).
    charge_seen: Option<Fp>,
    /// HP lost since the last charge step (perDamageTaken).
    lost: Fp,
    controlled: bool,
    until_hit: Vec<BuffUid>,
    /// Control state at the last frame (`controlled` rules).
    ctl_seen: bool,
}

#[derive(Clone, Debug, Default)]
pub struct UnitRules {
    any: bool,
    /// Per level enemy template: index into `sets`.
    by_template: Vec<Option<usize>>,
    /// Per operator template (`Battle::ops`): index into `sets`.
    by_char: Vec<Option<usize>>,
    sets: Vec<Vec<Compiled>>,
    charges: Vec<Option<Charge>>,
    rt: BTreeMap<Uid, HolderRt>,
    /// Hits seen by the observer this frame: (holder, target).
    hits: Vec<(Uid, Uid)>,
    /// Hits taken by holders this frame.
    taken: Vec<Uid>,
    /// Holders back from a revival / that killed this frame.
    reborn: Vec<Uid>,
    kills: Vec<Uid>,
    /// Element bursts on holders this frame: (holder, element).
    bursts: Vec<(Uid, usize)>,
    /// Device events this frame: (device id, event).
    devices: Vec<(String, DeviceEvent)>,
    /// Per set: `attackTypes`.
    attack_types: Vec<Vec<crate::data::DamageType>>,
    hits_seen: Vec<(Uid, Uid)>,
    /// Rule damage is being dealt: its settles are not hits (no hit rules,
    /// no `perHit` / `perHitTaken` charge, no `untilHit` consumption).
    in_rule_damage: bool,
    /// Some set carries a damage-taken factor per charge point.
    pub(crate) charge_taken: bool,
}

impl<S: Sink> Battle<S> {
    /// Battle construction (after the level enemies are known).
    pub(crate) fn init_unit_rules(&mut self, data: &crate::data::GameData, snap: &crate::snapshot::Snapshot) {
        if snap.unit_rules.is_empty() {
            return;
        }
        let mut by_template = vec![None; self.level.enemies.len()];
        let mut by_char = vec![None; self.ops.len()];
        let mut sets = Vec::new();
        let mut charges = Vec::new();
        let mut attack_types = Vec::new();
        for set in &snap.unit_rules {
            let name = set.char.clone().unwrap_or_else(|| set.enemy.clone());
            // Which table the set goes to: an enemy key, or every operator
            // template of a character (squad card and its tokens' host).
            let (slots, holder_enemy): (Vec<usize>, bool) = match &set.char {
                Some(c) => {
                    if !set.enemy.is_empty() {
                        self.refuse(crate::backend::Mech::Component, format!("unit rule {c}: both enemy and char"));
                        continue;
                    }
                    if set.charge.is_some() || !set.attack_types.is_empty() || set.rules.iter().any(|r| r.when != When::Hit) {
                        self.refuse(crate::backend::Mech::Component, format!("unit rule {c}: an operator holds hit rules only"));
                        continue;
                    }
                    (self.ops.iter().enumerate().filter(|(_, o)| &o.char_id == c).map(|(i, _)| i).collect(), false)
                }
                None => (self.level.enemies.iter().position(|e| e.key == set.enemy).into_iter().collect(), true),
            };
            if slots.is_empty() {
                continue;
            }
            let mut compiled = Vec::new();
            for (n, r) in set.rules.iter().enumerate() {
                let bad = match r.when {
                    When::EpBurst => r.element.as_ref().filter(|e| !crate::systems::element::ELEMENT_NAMES.contains(&e.as_str())).map(|e| format!("element {e}")),
                    When::Count => match (r.counter, r.count) {
                        (Some(c), Some(_)) if c < snap.finish_rules.len() => None,
                        (Some(c), Some(_)) => Some(format!("counter {c}: no such finishRules entry")),
                        _ => Some("count needs counter and count".into()),
                    },
                    _ => None,
                };
                if let Some(e) = bad.or_else(|| self.rule_blink_validation(r, holder_enemy)) {
                    self.refuse(crate::backend::Mech::Component, format!("unit rule {name}#{n}: {e}"));
                    continue;
                }
                let spec = match &r.buff {
                    None => None,
                    Some(b) => {
                        let row = match b {
                            Value::String(k) => data.buff_table.get(k).cloned(),
                            v @ Value::Object(_) => Some(v.clone()),
                            _ => None,
                        };
                        let life = r.duration.map(Fp::from_data);
                        // Holders of the buff: the rule holder (an enemy) or its side, else the opposite side.
                        let own = match r.when {
                            When::Hit => false,
                            When::Aura | When::Interval => r.who == Who::Same,
                            _ => r.radius.is_none() || r.who == Who::Same,
                        };
                        // An operator holder: the hit buff sits on an enemy.
                        let enemy_owner = if holder_enemy { own } else { !own };
                        let kind = if holder_enemy { SourceKind::EnemyTalent } else { SourceKind::Talent };
                        let made = match row {
                            Some(row) => self.fan_row_spec(&row, life, kind, enemy_owner),
                            None => Err(format!("buff {b}: key or buff_table row expected")),
                        };
                        match made {
                            Ok(s) => Some(self.buffs.register(s)),
                            Err(e) => {
                                self.refuse(crate::backend::Mech::Component, format!("unit rule {name}#{n}: {e}"));
                                continue;
                            }
                        }
                    }
                };
                compiled.push(Compiled { rule: r.clone(), spec });
            }
            for t in slots {
                if holder_enemy { by_template[t] = Some(sets.len()) } else { by_char[t] = Some(sets.len()) }
            }
            sets.push(compiled);
            charges.push(set.charge.clone());
            attack_types.push(set.attack_types.iter().map(|k| k.damage_type()).collect());
        }
        self.unit_rules.any = !sets.is_empty();
        self.unit_rules.by_template = by_template;
        self.unit_rules.by_char = by_char;
        self.unit_rules.sets = sets;
        self.unit_rules.charge_taken = charges.iter().flatten().any(|c| c.taken_per_point != 0.0);
        self.unit_rules.charges = charges;
        self.unit_rules.attack_types = attack_types;
    }

    fn rule_blink_validation(&self, rule: &UnitRule, holder_enemy: bool) -> Option<String> {
        if rule.has_buff_gate() || rule.reset_on_blink || (rule.when == When::Interval && rule.blink_to.is_some()) {
            if rule.when != When::Interval || !rule.interval.is_some_and(|v| Fp::from_data(v) > Fp::ZERO) {
                return Some("requireBuff, forbidBuff and resetOnBlink require a positive interval, as does interval blinkTo".into());
            }
            if rule.require_buff.as_deref() == Some("") || rule.forbid_buff.as_deref() == Some("") {
                return Some("interval buff gates require nonempty keys".into());
            }
        }
        let cells = rule.blink_to.as_ref()?;
        if !holder_enemy || matches!(rule.when, When::Blocked | When::Unblocked | When::Aura) {
            return Some("blinkTo requires an enemy with an event, hp_below, or interval trigger".into());
        }
        if cells.is_empty() {
            return Some("blinkTo requires at least one destination".into());
        }
        cells.iter().find_map(|&[col, row]| {
            self.level.tile(crate::data::Cell { col, row }).is_none()
                .then(|| format!("blinkTo destination [{col},{row}] is outside the map"))
        })
    }

    /// Damage type of a packet of `src` (`attackTypes`: one draw from the
    /// battle's seeded random source per physical / magical / true packet).
    pub(crate) fn unit_rule_attack_type(&mut self, src: Uid, ty: crate::data::DamageType) -> crate::data::DamageType {
        use crate::data::DamageType as T;
        // Rule damage (area, selfMaxHpRatio) keeps its authored type.
        if !matches!(ty, T::Physical | T::Magical | T::True) || self.unit_rules.in_rule_damage {
            return ty;
        }
        let Some(set) = self.rule_set(src) else { return ty };
        let n = self.unit_rules.attack_types[set].len();
        if n == 0 {
            return ty;
        }
        self.rng_rolls += 1;
        let i = ((self.rng.next_f64() * n as f64) as usize).min(n - 1);
        self.unit_rules.attack_types[set][i]
    }

    /// systems/element.rs: element `e` burst on `u`.
    pub(crate) fn unit_rule_burst(&mut self, u: Uid, e: usize) {
        if self.unit_rules.any && self.rule_set(u).is_some() {
            self.unit_rules.bursts.push((u, e));
        }
    }

    /// device_work.rs: a device counter moved or the device released.
    pub(crate) fn unit_rule_device(&mut self, id: &str, ev: DeviceEvent) {
        if self.unit_rules.any {
            self.unit_rules.devices.push((id.to_string(), ev));
        }
    }

    fn rule_set(&self, u: Uid) -> Option<usize> {
        if let Some(e) = self.world.enemy.get(u as usize)?.as_ref() {
            return *self.unit_rules.by_template.get(e.template as usize)?;
        }
        let o = self.world.op.get(u as usize)?.as_ref()?;
        *self.unit_rules.by_char.get(o.template as usize)?
    }

    /// `Battle::emit` observer: hits by rule holders.
    pub(crate) fn unit_rule_event(&mut self, kind: Kind, src: Option<UnitRef>, dst: Option<UnitRef>) {
        if !self.unit_rules.any {
            return;
        }
        match (kind, src, dst) {
            (Kind::Reborn, Some(s), _) if self.rule_set(s.uid).is_some() => self.unit_rules.reborn.push(s.uid),
            // Death: src = the unit that died, dst = its killer.
            (Kind::Death, Some(s), Some(d)) if s.side != d.side && self.rule_set(d.uid).is_some() => self.unit_rules.kills.push(d.uid),
            _ => {}
        }
        if kind != Kind::DamageSettle || self.unit_rules.in_rule_damage {
            return;
        }
        if let (Some(s), Some(d)) = (src, dst) {
            if s.uid != d.uid && s.side != d.side && self.rule_set(s.uid).is_some() {
                self.unit_rules.hits.push((s.uid, d.uid));
            }
            if s.uid != d.uid && s.side != d.side && self.rule_set(d.uid).is_some() {
                self.unit_rules.taken.push(d.uid);
            }
        }
    }

    /// Enemy key or operator charId of a unit (`keys`).
    fn rule_unit_key(&self, u: Uid) -> Option<&str> {
        if let Some(e) = self.world.enemy.get(u as usize).and_then(Option::as_ref) {
            return self.level.enemies.get(e.template as usize).map(|t| t.key.as_str());
        }
        let o = self.world.op.get(u as usize).and_then(Option::as_ref)?;
        self.ops.get(o.template as usize).map(|t| t.char_id.as_str())
    }

    fn rule_area(&self, holder: Uid, who: Who, radius: Fp, keys: &[String]) -> Vec<Uid> {
        let pos = self.world.pos[holder as usize];
        let side = self.world.side[holder as usize];
        let pool: Vec<Uid> = self.live_ops.iter().chain(self.live_enemies.iter()).copied().collect();
        pool.into_iter()
            .filter(|&u| {
                u != holder
                    && self.world.alive[u as usize]
                    && (self.world.side[u as usize] == side) == (who == Who::Same)
                    && crate::route::distance(pos, self.world.pos[u as usize]) <= radius
                    && (keys.is_empty() || self.rule_unit_key(u).is_some_and(|k| keys.iter().any(|x| x == k)))
            })
            .collect()
    }

    /// Area effects of an interval / charge_full rule.
    fn rule_area_effects(&mut self, u: Uid, rule: &UnitRule, spec: Option<SpecId>) {
        let Some(radius) = rule.radius.map(Fp::from_data) else { return };
        let atk = self.world.stats[u as usize].atk.mul(Fp::from_data(rule.atk_scale.unwrap_or(0.0))) + Fp::from_data(rule.damage.unwrap_or(0.0));
        let per_max = Fp::from_data(rule.max_hp_ratio.unwrap_or(0.0));
        let heal = self.world.stats[u as usize].atk.mul(Fp::from_data(rule.heal_atk_scale.unwrap_or(0.0)));
        let ty = rule.damage_type.damage_type();
        for t in self.rule_area(u, rule.who, radius, &rule.keys) {
            if !self.world.alive[u as usize] {
                break;
            }
            let atk = atk + self.world.stats[t as usize].max_hp.mul(per_max);
            if atk > Fp::ZERO && self.world.alive[t as usize] {
                self.unit_rules.in_rule_damage = true;
                self.deal_damage(u, t, atk, ty, Fp::ZERO, Fp::ZERO);
                self.unit_rules.in_rule_damage = false;
            }
            if heal > Fp::ZERO && self.world.alive[t as usize] {
                let st = self.world.stats[t as usize];
                let below = rule.ratio.is_none_or(|r| self.world.hp[t as usize] < st.max_hp.mul(Fp::from_data(r)));
                if below && self.world.hp[t as usize] < st.max_hp {
                    self.heal(u, t, heal);
                }
            }
            if let (Some(s), true) = (spec, self.world.alive[t as usize]) {
                self.add_buff(s, t, Some(u));
            }
        }
    }

    /// A self buff of a rule (untilHit ones are remembered).
    fn rule_self_buff(&mut self, u: Uid, rule: &UnitRule, spec: Option<SpecId>) {
        if let Some(b) = spec.and_then(|s| self.add_buff(s, u, Some(u))) {
            if rule.until_hit {
                self.unit_rules.rt.entry(u).or_default().until_hit.push(b);
            }
        }
    }

    /// Charge-based damage-taken factor of a holder (fan_buff.rs).
    pub(crate) fn unit_rule_taken_scale(&self, dst: Uid) -> Fp {
        let Some(set) = self.rule_set(dst) else { return Fp::ONE };
        let (Some(c), Some(rt)) = (self.unit_rules.charges[set].as_ref(), self.unit_rules.rt.get(&dst)) else { return Fp::ONE };
        let Some(points) = rt.charge else { return Fp::ONE };
        (Fp::ONE + points.mul(Fp::from_data(c.taken_per_point))).max(Fp::ZERO)
    }

    /// Current charge of a holder (None: no charge resource).
    pub fn unit_charge(&self, uid: Uid) -> Option<f64> {
        self.unit_rules.rt.get(&uid).and_then(|r| r.charge).map(|c| c.to_f64())
    }

    /// `state.units` rows: `charge` / `charge_max` on holders with a charge.
    pub(crate) fn unit_rule_rows_into(&self, sample: &mut Value) {
        if !self.unit_rules.any {
            return;
        }
        for row in sample["units"].as_array_mut().into_iter().flatten() {
            let Some(u) = row["uid"].as_u64().map(|u| u as Uid) else { continue };
            let (Some(set), Some(c)) = (self.rule_set(u), self.unit_charge(u)) else { continue };
            row["charge"] = serde_json::json!(c);
            row["charge_max"] = serde_json::json!(self.unit_rules.charges[set].as_ref().map(|c| c.max));
        }
    }

    /// End of frame: hp lines, state buffs, auras, intervals, queued hits.
    pub(crate) fn unit_rules_frame(&mut self) {
        if !self.unit_rules.any {
            return;
        }
        let dt = self.dt;
        // Holders that left: drop their auras and state buffs.
        let gone: Vec<Uid> = self.unit_rules.rt.keys().copied().filter(|&u| !self.world.alive[u as usize]).collect();
        for u in gone {
            let rt = self.unit_rules.rt.remove(&u).unwrap();
            for b in rt.aura.into_iter().map(|a| a.2).chain(rt.state.into_iter().flatten()) {
                if !self.buffs.insts[b as usize].finished {
                    self.remove_buff(b, "unit_rule_holder_left");
                }
            }
        }
        let holders: Vec<(Uid, usize)> = self.live_enemies.iter().copied().filter(|&u| self.world.alive[u as usize]).filter_map(|u| self.rule_set(u).map(|s| (u, s))).collect();
        let counts = self.finish_rule_counts();
        let mut controlled = Vec::new();
        let mut reset_intervals = Vec::new();
        for &(u, set) in &holders {
            let n = self.unit_rules.sets[set].len();
            let control = self.world.abnormal[u as usize] & CONTROL != 0;
            let rt = self.unit_rules.rt.entry(u).or_default();
            if rt.hp_fired.len() != n {
                rt.hp_fired = vec![false; n];
                rt.state = vec![None; n];
                rt.clock = vec![Fp::ZERO; n];
            }
            if control && !rt.ctl_seen {
                controlled.push(u);
            }
            rt.ctl_seen = control;
            let mut keep_aura = Vec::new();
            for r in 0..n {
                let Compiled { rule, spec } = self.unit_rules.sets[set][r].clone();
                match rule.when {
                    When::HpBelow => {
                        let comp = self.world.comp.get(u as usize).and_then(Option::as_ref);
                        let (lives, reviving) = comp.map_or((0, false), |c| (c.reborn_cnt, c.reborn_left.is_some()));
                        if reviving || rule.life.is_some_and(|l| l != lives) {
                            continue;
                        }
                        let st = self.world.stats[u as usize];
                        let line = st.max_hp.mul(Fp::from_data(rule.ratio.unwrap_or(0.5)));
                        if !self.unit_rules.rt[&u].hp_fired[r] && self.world.hp[u as usize] < line {
                            self.unit_rules.rt.get_mut(&u).unwrap().hp_fired[r] = true;
                            self.rule_blink(u, &rule);
                            if let Some(h) = rule.heal_ratio.filter(|h| *h > 0.0) {
                                self.heal_from(Some(u), u, st.max_hp.mul(Fp::from_data(h)));
                            }
                            self.rule_self_buff(u, &rule, spec);
                        }
                    }
                    When::Blocked | When::Unblocked => {
                        let blocked = self.world.blocked_by[u as usize].is_some();
                        let want = blocked == (rule.when == When::Blocked);
                        let have = self.unit_rules.rt[&u].state[r].filter(|&b| !self.buffs.insts[b as usize].finished);
                        match (want, have, spec) {
                            (true, None, Some(s)) => {
                                let b = self.add_buff(s, u, Some(u));
                                self.unit_rules.rt.get_mut(&u).unwrap().state[r] = b;
                            }
                            (false, Some(b), _) => {
                                self.remove_buff(b, "unit_rule_state_off");
                                self.unit_rules.rt.get_mut(&u).unwrap().state[r] = None;
                            }
                            _ => {}
                        }
                    }
                    When::Aura => {
                        let Some(s) = spec else { continue };
                        let radius = Fp::from_data(rule.radius.unwrap_or(1.0));
                        let targets = self.rule_area(u, rule.who, radius, &rule.keys);
                        let old = std::mem::take(&mut self.unit_rules.rt.get_mut(&u).unwrap().aura);
                        self.range_buffs_hold(&old, &mut keep_aura, r, s, u, targets);
                        self.unit_rules.rt.get_mut(&u).unwrap().aura = old;
                    }
                    When::Interval => {
                        if rule.reset_on_blink {
                            // A blink from any trigger this frame takes precedence
                            // over a resettable clock that would otherwise expire.
                            reset_intervals.push((u, set, r, rule, spec));
                        } else {
                            self.rule_interval(u, set, r, rule, spec);
                        }
                    }
                    When::Count => {
                        let (Some(c), Some(want)) = (rule.counter, rule.count) else { continue };
                        if self.unit_rules.rt[&u].hp_fired[r] || counts.get(c).is_none_or(|&have| have < want) {
                            continue;
                        }
                        self.unit_rules.rt.get_mut(&u).unwrap().hp_fired[r] = true;
                        if self.rule_charge_take(u, set, &rule) {
                            self.rule_effects(u, &rule, spec);
                        }
                    }
                    When::Hit | When::ChargeFull | When::ChargeEmpty | When::Reborn | When::Kill | When::EpBurst | When::Controlled | When::Device => {}
                }
            }
            if let Some(rt) = self.unit_rules.rt.get_mut(&u) {
                let old = std::mem::replace(&mut rt.aura, keep_aura);
                let keep = rt.aura.clone();
                self.range_buffs_release(old, &keep, "unit_rule_aura_leave");
            }
        }
        // Hits: buff the target, per-target cooldown.
        let hits = std::mem::take(&mut self.unit_rules.hits);
        self.unit_rules.hits_seen = hits.clone();
        for (u, t) in hits {
            let Some(set) = self.rule_set(u) else { continue };
            for r in 0..self.unit_rules.sets[set].len() {
                let Compiled { rule, spec } = self.unit_rules.sets[set][r].clone();
                if rule.when != When::Hit || !self.world.alive[t as usize] || !self.world.alive[u as usize] {
                    continue;
                }
                let now = self.play_time;
                let rt = self.unit_rules.rt.entry(u).or_default();
                if rt.cooldown.get(&(r, t)).is_some_and(|&until| now < until) {
                    continue;
                }
                if let Some(n) = rule.every.filter(|n| *n > 1) {
                    let c = rt.hits.entry(r).or_default();
                    *c += 1;
                    if *c % n != 0 {
                        continue;
                    }
                }
                if !self.rule_charge_take(u, set, &rule) {
                    continue;
                }
                let rt = self.unit_rules.rt.entry(u).or_default();
                if let Some(cd) = rule.cooldown.filter(|c| *c > 0.0) {
                    rt.cooldown.insert((r, t), now + Fp::from_data(cd));
                }
                self.rule_blink(u, &rule);
                if let Some(s) = spec {
                    self.add_buff(s, t, Some(u));
                }
                if let Some(h) = rule.heal_ratio.filter(|h| *h > 0.0) {
                    let max = self.world.stats[u as usize].max_hp;
                    self.heal_from(Some(u), u, max.mul(Fp::from_data(h)));
                }
                self.rule_self_damage(u, &rule);
            }
        }
        // Revivals and kills: the event rules of the holder.
        for u in std::mem::take(&mut self.unit_rules.reborn) {
            let life = self.world.comp.get(u as usize).and_then(Option::as_ref).map_or(0, |c| c.reborn_cnt);
            self.rule_event_fire(u, When::Reborn, &|r| r.life.is_none_or(|l| l == life));
        }
        for u in std::mem::take(&mut self.unit_rules.kills) {
            self.rule_event_fire(u, When::Kill, &|_| true);
        }
        for (u, e) in std::mem::take(&mut self.unit_rules.bursts) {
            let name = crate::systems::element::ELEMENT_NAMES[e];
            self.rule_event_fire(u, When::EpBurst, &|r| r.element.as_deref().is_none_or(|x| x == name));
        }
        for u in controlled {
            self.rule_event_fire(u, When::Controlled, &|_| true);
        }
        for (id, ev) in std::mem::take(&mut self.unit_rules.devices) {
            for &(u, _) in &holders {
                self.rule_event_fire(u, When::Device, &|r| r.device.as_deref().is_none_or(|d| d == id) && r.device_event.is_none_or(|x| x == ev));
            }
        }
        self.unit_rules_charge(dt);
        for (u, set, r, rule, spec) in reset_intervals {
            if self.world.alive[u as usize] {
                self.rule_interval(u, set, r, rule, spec);
            }
        }
    }

    #[inline]
    pub(crate) fn unit_rules_any(&self) -> bool {
        self.unit_rules.any
    }

    fn rule_interval(&mut self, u: Uid, set: usize, r: usize, rule: UnitRule, spec: Option<SpecId>) {
        let Some(iv) = rule.interval.filter(|v| *v > 0.0).map(Fp::from_data) else { return };
        let enabled = (!rule.while_blocked || self.world.blocked_by[u as usize].is_some())
            && rule.require_buff.as_deref().is_none_or(|key| self.buffs.contains_enabled(u, key, None))
            && rule.forbid_buff.as_deref().is_none_or(|key| !self.buffs.contains_enabled(u, key, None));
        let rt = self.unit_rules.rt.get_mut(&u).unwrap();
        if !enabled {
            rt.clock[r] = Fp::ZERO;
            return;
        }
        if rule.reset_on_blink && rt.blink_frame == Some(self.frame) {
            return;
        }
        rt.clock[r] = rt.clock[r] + self.dt;
        if rt.clock[r] < iv {
            return;
        }
        rt.clock[r] = rt.clock[r] - iv;
        if self.rule_charge_take(u, set, &rule) {
            self.rule_blink(u, &rule);
            let rule = UnitRule { radius: Some(rule.radius.unwrap_or(1.0)), ..rule };
            self.rule_area_effects(u, &rule, spec);
        }
    }

    fn rule_blink(&mut self, u: Uid, rule: &UnitRule) {
        let Some(cells) = rule.blink_to.as_ref() else { return };
        let i = u as usize;
        if !self.world.alive[i] || self.world.comp[i].as_ref().is_some_and(|c| c.reborn_left.is_some()) {
            return;
        }
        let Some(set) = self.rule_set(u) else { return };
        let next = self.unit_rules.rt.get(&u)
            .and_then(|rt| rt.blink_cursor.get(cells))
            .copied()
            .unwrap_or(0);
        let [col, row] = cells[next];
        if !self.blink_tile(u, crate::data::Cell { col, row }, true) {
            self.refuse(crate::backend::Mech::Component, format!("unit rule blinkTo destination [{col},{row}] is no longer valid"));
            return;
        }
        let rt = self.unit_rules.rt.entry(u).or_default();
        let cursor = rt.blink_cursor.entry(cells.clone()).or_default();
        *cursor = (next + 1) % cells.len();
        rt.blink_frame = Some(self.frame);
        for (clock, compiled) in rt.clock.iter_mut().zip(&self.unit_rules.sets[set]) {
            if compiled.rule.reset_on_blink {
                *clock = Fp::ZERO;
            }
        }
    }

    /// HP `u` lost to a settled damage packet (charge `perDamageTaken`).
    pub(crate) fn unit_rule_damage_taken(&mut self, u: Uid, lost: Fp) {
        if lost > Fp::ZERO && self.rule_set(u).is_some() {
            let rt = self.unit_rules.rt.entry(u).or_default();
            rt.lost = rt.lost + lost;
        }
    }

    /// `chargeAtLeast` / `chargeCost` of a firing rule; false = not now.
    fn rule_charge_take(&mut self, u: Uid, set: usize, rule: &UnitRule) -> bool {
        if rule.charge_at_least.is_none() && rule.charge_cost.is_none() {
            return true;
        }
        let Some(c) = self.unit_rules.charges[set].as_ref() else { return false };
        let initial = Fp::from_data(c.initial).min(Fp::from_data(c.max));
        let rt = self.unit_rules.rt.entry(u).or_default();
        let v = rt.charge.unwrap_or(initial);
        if rule.charge_at_least.is_some_and(|m| v < Fp::from_data(m)) {
            return false;
        }
        if let Some(cost) = rule.charge_cost {
            rt.charge = Some((v - Fp::from_data(cost)).max(Fp::ZERO));
        }
        true
    }

    /// Fire the `when` rules of holder `u` that `keep` accepts (event
    /// rules: `rule_effects`).
    fn rule_event_fire(&mut self, u: Uid, when: When, keep: &dyn Fn(&UnitRule) -> bool) {
        let Some(set) = self.rule_set(u) else { return };
        let rules: Vec<Compiled> = self.unit_rules.sets[set].iter().filter(|x| x.rule.when == when && keep(&x.rule)).cloned().collect();
        for Compiled { rule, spec } in rules {
            if !self.world.alive[u as usize] {
                break;
            }
            if !self.rule_charge_take(u, set, &rule) {
                continue;
            }
            self.rule_effects(u, &rule, spec);
        }
    }

    /// Effects of an event rule on holder `u`: `blinkTo`, `endBuffs`, `healRatio`, area
    /// effects (with `radius`) or the self buff, then `selfMaxHpRatio`.
    fn rule_effects(&mut self, u: Uid, rule: &UnitRule, spec: Option<SpecId>) {
        if !self.world.alive[u as usize] {
            return;
        }
        self.rule_blink(u, rule);
        if !rule.end_buffs.is_empty() {
            let held: Vec<BuffUid> = self.buffs.by_owner.get(u as usize).cloned().unwrap_or_default();
            for b in held {
                let i = &self.buffs.insts[b as usize];
                if !i.finished && rule.end_buffs.iter().any(|k| *k == self.buffs.specs[i.spec as usize].key) {
                    self.remove_buff(b, "unit_rule_end_buffs");
                }
            }
        }
        if let Some(h) = rule.heal_ratio.filter(|h| *h > 0.0) {
            let m = self.world.stats[u as usize].max_hp;
            self.heal_from(Some(u), u, m.mul(Fp::from_data(h)));
        }
        if rule.radius.is_some() {
            self.rule_area_effects(u, rule, spec);
        } else {
            self.rule_self_buff(u, rule, spec);
        }
        self.rule_self_damage(u, rule);
    }

    /// `selfMaxHpRatio`: a true-damage packet of the holder on itself.
    fn rule_self_damage(&mut self, u: Uid, rule: &UnitRule) {
        let Some(r) = rule.self_max_hp_ratio.filter(|r| *r > 0.0) else { return };
        if !self.world.alive[u as usize] {
            return;
        }
        let amount = self.world.stats[u as usize].max_hp.mul(Fp::from_data(r));
        self.unit_rules.in_rule_damage = true;
        self.deal_buff_damage(u, u, amount, crate::data::DamageType::True);
        self.unit_rules.in_rule_damage = false;
    }

    /// Charge: untilHit buffs end on the holder's hit, then gains, control
    /// loss and the full trigger.
    fn unit_rules_charge(&mut self, dt: Fp) {
        let mut dealt: BTreeMap<Uid, u32> = BTreeMap::new();
        for &(u, _) in &self.unit_rules.hits_seen {
            *dealt.entry(u).or_default() += 1;
        }
        self.unit_rules.hits_seen.clear();
        let mut taken: BTreeMap<Uid, u32> = BTreeMap::new();
        for u in std::mem::take(&mut self.unit_rules.taken) {
            *taken.entry(u).or_default() += 1;
        }
        for (&u, _) in &dealt {
            let ends = self.unit_rules.rt.get_mut(&u).map(|r| std::mem::take(&mut r.until_hit)).unwrap_or_default();
            for b in ends {
                if !self.buffs.insts[b as usize].finished {
                    self.remove_buff(b, "unit_rule_until_hit");
                }
            }
        }
        let holders: Vec<(Uid, usize)> = self.unit_rules.rt.keys().copied().filter(|&u| self.world.alive[u as usize]).filter_map(|u| self.rule_set(u).map(|s| (u, s))).collect();
        for (u, set) in holders {
            let Some(c) = self.unit_rules.charges[set].clone() else { continue };
            let control = self.world.abnormal[u as usize] & CONTROL != 0;
            let max = Fp::from_data(c.max);
            let rt = self.unit_rules.rt.get_mut(&u).unwrap();
            let mut v = rt.charge.unwrap_or(Fp::from_data(c.initial).min(max));
            // charge_empty: above 0 at the last step, and 0 now -- either
            // spent by chargeCost since then or lost in this step.
            let before = rt.charge_seen.unwrap_or(v);
            let spent = v <= Fp::ZERO;
            let below = c.per_second_below.is_none_or(|r| self.world.hp[u as usize] < self.world.stats[u as usize].max_hp.mul(Fp::from_data(r)));
            if below {
                v = v + Fp::from_data(c.per_second).mul(dt);
            }
            v = v + Fp::from_data(c.per_damage_taken).mul(std::mem::take(&mut rt.lost));
            v = v + Fp::from_data(c.per_hit).mul(Fp::from_int(*dealt.get(&u).unwrap_or(&0) as i64));
            v = v + Fp::from_data(c.per_hit_taken).mul(Fp::from_int(*taken.get(&u).unwrap_or(&0) as i64));
            if control && !rt.controlled {
                v = v - Fp::from_data(c.loss_on_control);
            }
            rt.controlled = control;
            v = v.max(Fp::ZERO).min(max);
            rt.charge = Some(v);
            rt.charge_seen = Some(v);
            if before > Fp::ZERO && (spent || v == Fp::ZERO) {
                self.rule_event_fire(u, When::ChargeEmpty, &|_| true);
            }
            if v < max || c.max <= 0.0 {
                continue;
            }
            let full: Vec<Compiled> = self.unit_rules.sets[set].iter().filter(|x| x.rule.when == When::ChargeFull).cloned().collect();
            if full.is_empty() {
                continue;
            }
            let rt = self.unit_rules.rt.get_mut(&u).unwrap();
            rt.charge = Some(Fp::ZERO);
            rt.charge_seen = Some(Fp::ZERO);
            for Compiled { rule, spec } in full {
                if !self.world.alive[u as usize] {
                    break;
                }
                self.rule_effects(u, &rule, spec);
            }
        }
    }
}
