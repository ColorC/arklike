//! Element damage and element bars (C4, backends `EtElementOnAttack`,
//! `ElementBar`, `ElementBurstRampage`).
//!
//! Element damage does not touch HP; it fills the target's bar for that
//! element. The bar bursts at 1000 (operator side, `ba.dt.*` terms):
//!
//! | element | burst |
//! |---|---|
//! | 1 神经 | 1000 TRUE damage, stun 10 s |
//! | 2 侵蚀 | DEF -100 permanently, then 800 PHYSICAL damage |
//! | 3 灼燃 | RES -20 for 10 s, then 1200 MAGICAL damage |
//! | 4 凋亡 | 15 s: no skill cast, -1 SP per second, 100 MAGICAL damage per second |
//! | 5 狂躁 | 15 s: AttackSpeed +50; 100 TRUE/s, +50 per attack, capped600 |
//!
//! 假设：: the bar resets to 0 at the burst; while a burst window lasts
//! (neural / burning 10 s, apoptosis 15 s) further element damage of that
//! element is not accumulated; bars do not decay; effects run in text order.

use crate::attributes::{Attr, FormulaItem};
use crate::battle::Battle;
use crate::buff::{BuffSpec, SourceKind, SpecId};
use crate::data::DamageType;
use crate::event::{Kind, Payload, Side, Sink};
use crate::fp::Fp;
use crate::world::Uid;
use serde_json::{json, Map, Value};

pub const ELEMENT_NAMES: [&str; 6] = [
    "none",
    "neural",
    "erosion",
    "burning",
    "apoptosis",
    "rampage",
];

/// Per-unit element state.
#[derive(Clone, Copy, Debug, Default)]
pub struct ElementState {
    pub bar: [Fp; 6],
    pub burst_active: [bool;6],
    /// Burst window end (play time) per element.
    pub until: [Fp; 6],
    /// Apoptosis per-second damage accumulator.
    pub apo_acc: Fp,
    pub palsy: u8,
    pub palsy_resist_acc: Fp,
    pub apo_buff: Option<u32>,
    /// The actual apoptosis burst producer, including a genuine NoSource.
    pub apo_source: Option<Uid>,
    pub apo_shared: u32,
    pub rampage_buff: Option<u32>,
    pub rampage_next: Fp,
    pub rampage_damage: Fp,
    pub rampage_source: Option<Uid>,
    pub rampage_shared: u32,
}

/// `BattleFormula.CalculateElementDamage(FP atk, Entity target)`
/// : max(atk x minRatio, atk x max(0, 1 - max(0, epRes) x 0.01f)).
/// minRatio is the class static at offset 0, 假设： FP(0.05f) like the
/// damage formula.
pub fn element_formula(atk: Fp, ep_resistance: Fp) -> Fp {
    let floor = atk.mul(Fp::from_f32(0.05));
    let r = ep_resistance.max(Fp::ZERO).mul(Fp::from_f32(0.01));
    floor.max(atk.mul((Fp::ONE - r).max(Fp::ZERO)))
}

/// [STUB ba.dt.*2] Enemy glossary: leaders have twice the bar, ordinary
/// and elite enemies share 1000. Allied curves above remain independent.
fn burst_threshold(enemy: bool, leader: bool) -> Fp {
    Fp::from_int(if enemy && leader { 2000 } else { 1000 })
}
fn burst_window(enemy: bool, e: usize) -> Fp {
    Fp::from_int(match e {
        1 | 3 => 10,
        2 if enemy => 8,
        4 | 5 => 15,
        _ => 0,
    })
}

impl<S: Sink> Battle<S> {
    /// Buff specs of the burst debuffs (erosion DEF -100 permanent,
    /// burning RES -20 for 10 s), registered once.
    pub(crate) fn register_element_specs(&mut self) {
        let mut ero = BuffSpec::simple(
            "ep_break_water_char",
            SourceKind::Abnormal,
            None,
            vec![(Attr::Def, FormulaItem::Addition, Fp::from_int(-100))],
        );
        ero.priority = 0;
        let mut fire = BuffSpec::simple(
            "ep_break_fire_char",
            SourceKind::Abnormal,
            Some(Fp::from_int(10)),
            vec![(
                Attr::MagicResistance,
                FormulaItem::Addition,
                Fp::from_int(-20),
            )],
        );
        fire.priority = 0;
        self.element_specs = [self.buffs.register(ero), self.buffs.register(fire)];
        let mut ero = BuffSpec::simple(
            "ep_break_water_enemy",
            SourceKind::Abnormal,
            None,
            vec![(Attr::Def, FormulaItem::Addition, Fp::from_int(-120))],
        );
        ero.override_type = crate::buff::OverrideType::Stack;
        ero.max_stack = -1;
        ero.max_valid_stack = -1;
        let fire = BuffSpec::simple(
            "ep_break_fire_enemy",
            SourceKind::Abnormal,
            Some(Fp::from_int(10)),
            vec![(
                Attr::MagicResistance,
                FormulaItem::Addition,
                Fp::from_int(-20),
            )],
        );
        self.enemy_element_specs = [self.buffs.register(ero), self.buffs.register(fire)];
    }

    fn element_spec(&self, element: usize) -> SpecId {
        if element == 2 {
            self.element_specs[0]
        } else {
            self.element_specs[1]
        }
    }

    /// One element damage of `element` from `src` to `dst` (atk x ratio).
    pub(crate) fn element_damage(&mut self, src: Uid, dst: Uid, element: u8, ratio: Fp) {
        let atk = self.world.stats[src as usize].atk.mul(ratio);
        let amount = element_formula(atk, Fp::ZERO);
        self.element_add(src, dst, element, amount, ratio);
    }

    /// One elemental-bar packet; dead or protected linked targets refuse.
    pub fn element_add(&mut self, src: Uid, dst: Uid, element: u8, amount: Fp, ratio: Fp) -> bool {
        self.element_add_optional_shared(Some(src), dst, element, amount, ratio, 0)
    }

    /// [STUB FixedValueElementDamage] NoSource keeps the absence of an actor;
    /// target-side elemental scaling and burst callbacks still apply.
    pub fn element_add_optional(
        &mut self,
        src: Option<Uid>,
        dst: Uid,
        element: u8,
        amount: Fp,
        ratio: Fp,
    ) -> bool {
        self.element_add_optional_shared(src, dst, element, amount, ratio, 0)
    }

    pub fn element_add_optional_shared(
        &mut self,
        src: Option<Uid>,
        dst: Uid,
        element: u8,
        amount: Fp,
        ratio: Fp,
        shared: u32,
    ) -> bool {
        let d = dst as usize;
        if !self.world.alive[d] || !self.active_field_can_affect(src, dst) {
            return false;
        }
        // [STUB ELEMENT_FREE_ALL] Immunity blocks injury, not elemental healing.
        if amount > Fp::ZERO && self.world.abnormal[d] & crate::buff::ABN_ELEMENT_FREE_ALL != 0 { return false; }
        // [STUB ElementDamage] Player skills also inflict elemental damage
        // on enemies; their own glossary selects thresholds and bursts.
        let e = element as usize;
        let amount=if amount>Fp::ZERO{amount.mul(self.equipment_element_scale(src,dst))}else{amount};
        let amount = if amount < Fp::ZERO {
            amount.mul(src.map_or(Fp::ONE, |src| self.small_c_element_heal_scale(src, dst)))
        } else {
            self.small_c_element(dst, element, amount)
        };
        let amount = amount.mul(self.aura_element_scale(dst, element)).mul(self.wave53_element_scale(dst,element));
        let amount = if e == 1 {
            amount.mul(self.instant_neural_damage_scale(dst))
        } else {
            amount
        };
        let amount = amount.mul(self.active_extra_element_scale(dst));
        let amount = self.social_element_amount(dst, element, amount);
        let amount = self.other_lz_element(dst, amount);
        let amount = self.dependency_element(dst, amount);
        let amount = if amount > Fp::ZERO {
            amount.mul(self.relic_element_scale(dst))
        } else {
            amount
        };
        let amount=amount.mul(self.equipment_wave48_b_element_scale(src,dst,element,amount,shared&(1<<14)!=0));
        // A6 G4: Entity.ApplyModifier runs the source
        // OnOutputModifier for the EP Modifier (ep_modifier_events.rs).
        // 【猜想】placed after the project literal EP scales, before the target
        // OnApplyingModifier lane (relic_element_modifier).
        let amount=match src {Some(s) if amount>Fp::ZERO=>self.ep_output_modifier(s,dst,amount,shared),_=>amount};
        let amount=self.relic_element_modifier(src,dst,amount,shared,false);
        // D1: the target's ON_TAKE_EP_DAMAGE right after its
        // ON_APPLYING_MODIFIER (Entity._OnApplyingModifier );
        // fan rows only, unchanged otherwise.
        let amount=self.fan_take_ep_damage(src,dst,element,amount,shared);
        let now = self.play_time;
        let st = self.world.element[d];
        let in_window = now < st.until[e];
        if let Some(src) = src {
            self.target_element_added(src, dst, element, amount, !in_window);
        }
        if !in_window && amount > Fp::ZERO {
            self.global_talent_element_taken(dst);
        }
        let pre = st.bar[e];
        let total = if in_window { pre } else { pre + amount };
        let enemy = self.world.enemy[d].is_some();
        let leader = self.world.enemy[d]
            .is_some_and(|e| self.level.enemies[e.template as usize].level_type == 2);
        let burst = !in_window
            && total
                >= if e == 5 {
                    Fp::from_int(1000)
                } else {
                    burst_threshold(enemy, leader)
                };
        let post = if burst { Fp::ZERO } else { total };
        // A6 G4: SetEpInternal value <= 0 (the burst) runs the owner
        // OnBeforeTrySetEpZero before the store and the break.
        if burst { self.ep_before_try_set_zero(dst); }
        self.world.element[d].bar[e] = post;
        if !in_window {self.relic_element_modifier(src,dst,amount,shared,true);}
        let (s, t) = (src.map(|src| self.world.uref(src)), self.world.uref(dst));
        self.emit(Kind::EpDamage, s, Some(t), || {
            let mut logic = Map::new();
            logic.insert("element".into(), json!(ELEMENT_NAMES[e]));
            logic.insert("shared_flags".into(), json!(shared));
            logic.insert("ratio".into(), f(ratio));
            logic.insert("amount".into(), f(amount));
            logic.insert("accumulated".into(), json!(!in_window));
            logic.insert("burst".into(), json!(burst));
            let mut p = Map::new();
            p.insert("ep".into(), f(pre));
            let mut q = Map::new();
            q.insert("ep".into(), f(post));
            Payload::Raw {
                logic,
                pre: p,
                post: q,
            }
        });
        if burst {
            self.element_burst(src, dst, e, shared);
            // D1: break recovery starts after the broken buff
            // (EPController.OnElementBreak -> _StartEPRecovery).
            self.fan_ep_break(dst, crate::nodes::Ev::EpBreakStart);
            if let Some(src) = src {
                self.lz_attacks_element_burst(src, dst, element);
            }
        }
        true
    }

    fn element_burst_damage(
        &mut self,
        src: Option<Uid>,
        dst: Uid,
        amount: Fp,
        dtype: DamageType,
        shared: u32,
    ) {
        if let Some(src) = src {
            self.deal_damage(src, dst, amount, dtype, Fp::ZERO, Fp::ZERO);
        } else {
            // EP's IS_ENVIRONMENT_DAMAGE is index 14; the HP Modifier uses
            // index 5. The burst retains NoSource through the normal pipeline.
            let hp_shared = if shared & (1 << 14) != 0 {
                crate::trap_runtime::ENVIRONMENT_DAMAGE
            } else {
                0
            };
            self.node_damage_with_shared(
                super::damage::NodePacket {
                    src: None,
                    at: dst,
                    dst,
                    atk: amount,
                    dtype,
                    attack_type: None,
                    calc: false,
                    skip: false,
                    unhurtable: true,
                    ignore_for_sp: false,
                },
                hp_shared,
            );
        }
    }

    fn element_burst(&mut self, src: Option<Uid>, dst: Uid, e: usize, shared: u32) {
        let now = self.play_time;
        let enemy = self.world.enemy[dst as usize].is_some();
        let window = burst_window(enemy, e);
        self.world.element[dst as usize].until[e] = now + window;
        self.world.element[dst as usize].burst_active[e]=true;
        self.world.element[dst as usize].apo_acc = Fp::ZERO;
        if e == 4 {
            self.world.element[dst as usize].apo_source = src;
            self.world.element[dst as usize].apo_shared = shared;
        }
        self.ammo_on_element_burst(e as u8);
        self.passive_talent_element_burst(dst, e);
        self.aura_element_burst(dst, e);
        self.equipment_native_burst(dst,e);
        self.global_talent_element_burst(dst, e);
        self.target_element_burst(dst, e);
        self.lifecycle_ep_start(dst,e,window);
        let (s, t) = (src.map(|src| self.world.uref(src)), self.world.uref(dst));
        if self.finish_rules.any { self.finish_rules.burst_element = Some(e); }
        if self.unit_rules_any() { self.unit_rule_burst(dst, e); }
        self.emit(Kind::EpBurst, s, Some(t), || {
            let mut logic = Map::new();
            logic.insert("element".into(), json!(ELEMENT_NAMES[e]));
            logic.insert("shared_flags".into(), json!(shared));
            logic.insert("window".into(), f(window));
            Payload::Raw {
                logic,
                pre: Map::new(),
                post: Map::new(),
            }
        });
        if e == 5 {
            // [STUB ba.dt.rampage] gamedata_const.termDescriptionDict:
            // 1000 triggers 15s of +50 AttackSpeed, 100 TRUE/s; every attack
            // adds50 to the next periodic packet, up to600. No distinct
            // enemy glossary overrides this element's stated threshold.
            use crate::nodes::{BbRef, Ev, Graph, Op, RtInit};
            let mut spec = BuffSpec::simple(
                "ep_break_rampage",
                SourceKind::Abnormal,
                Some(window),
                vec![(Attr::AttackSpeed, FormulaItem::Addition, Fp::from_int(50))],
            );
            spec.trigger_actions_known_empty = true;
            spec.native_ability_events_empty = true;
            spec.graph = Some(std::sync::Arc::new(Graph {
                events: vec![(
                    Ev::BeforeAttack,
                    vec![Op::BbAdd {
                        key: BbRef::Rt(0),
                        add: None,
                        addition: 50,
                        max: Some(BbRef::Lit(Some(600.))),
                        out: 0,
                        float: false,
                    }],
                )],
                rt_keys: vec!["rampage_damage_per_second".into()],
                rt: vec![RtInit {
                    init: Some(100.),
                    own: true,
                }],
                ..Default::default()
            }));
            let spec = self.buffs.register(spec);
            self.has_programs = true;
            self.world.element[dst as usize].rampage_buff = self.add_buff(spec, dst, src);
            self.world.element[dst as usize].rampage_next = now + Fp::ONE;
            self.world.element[dst as usize].rampage_damage = Fp::from_int(100);
            self.world.element[dst as usize].rampage_source = src;
            self.world.element[dst as usize].rampage_shared = shared;
            return;
        }
        if enemy {
            // [STUB ba.dt.neural2/erosion2/burning2/apoptosis2]
            // Exact literal enemy glossary values, not allied damage curves.
            match e {
                1 => {
                    self.world.element[dst as usize].palsy = 3;
                    self.world.element[dst as usize].palsy_resist_acc = Fp::ZERO;
                    self.element_burst_damage(
                        src,
                        dst,
                        self.lifecycle_ep_damage(dst,e,Fp::from_int(6000)),
                        DamageType::Elemental,
                        shared,
                    );
                }
                2 | 3 => {
                    let spec = self.enemy_element_specs[if e == 2 { 0 } else { 1 }];
                    self.add_buff(spec, dst, src);
                    self.element_burst_damage(
                        src,
                        dst,
                        self.lifecycle_ep_damage(dst,e,Fp::from_int(if e == 2 { 5000 } else { 7000 })),
                        DamageType::Elemental,
                        shared,
                    );
                }
                4 => {
                    let spec = self.buffs.register(BuffSpec::simple(
                        "ep_break_dark_enemy",
                        SourceKind::Abnormal,
                        Some(window),
                        vec![(Attr::Atk, FormulaItem::Multiplier, -self.lifecycle_dark_reduction(dst))],
                    ));
                    self.world.element[dst as usize].apo_buff = self.add_buff(spec, dst, src);
                }
                _ => {}
            }
            return;
        }
        match e {
            1 => {
                self.element_burst_damage(src, dst, Fp::from_int(1000), DamageType::True, shared);
                if self.world.alive[dst as usize] {
                    let spec = self.stun_spec(Fp::from_int(10));
                    self.add_buff(spec, dst, src);
                }
            }
            2 | 3 => {
                let spec = self.element_spec(e);
                self.add_buff(spec, dst, src);
                let (amt, ty) = if e == 2 {
                    (800, DamageType::Physical)
                } else {
                    (1200, DamageType::Magical)
                };
                self.element_burst_damage(src, dst, Fp::from_int(amt), ty, shared);
            }
            _ => {}
        }
    }

    /// Apoptosis window of an operator (its Units-phase slot): -1 SP/s and
    /// 100 MAGICAL per full second. Returns true while skills are locked.
    pub(crate) fn element_update(&mut self, uid: Uid) -> bool {
        for e in 1..6 {if self.world.element[uid as usize].burst_active[e] && self.play_time>=self.world.element[uid as usize].until[e]{self.world.element[uid as usize].burst_active[e]=false;self.lifecycle_ep_finish(uid,e);self.fan_ep_break(uid,crate::nodes::Ev::EpBreakFinish);}}
        let u = uid as usize;
        self.element_rampage_update(uid);
        if !self.world.alive[u] {
            return false;
        }
        if self.world.enemy[u].is_some() {
            if self.world.element[u].palsy > 0
                && self.world.attrs[u].get(Attr::OneMinusStatusResistance) < Fp::ONE
            {
                self.world.element[u].palsy_resist_acc += self.dt;
                if self.world.element[u].palsy_resist_acc >= Fp::from_int(5) {
                    self.world.element[u].palsy -= 1;
                    self.world.element[u].palsy_resist_acc -= Fp::from_int(5);
                }
            }
            if self.play_time >= self.world.element[u].until[4] {
                return false;
            }
            if let Some(b) = self.world.element[u]
                .apo_buff
                .filter(|&b| !self.buffs.insts[b as usize].finished)
            {
                let spec = self.buffs.insts[b as usize].spec;
                let left = self.world.element[u].until[4] - self.play_time;
                self.buffs.specs[spec as usize].mods = vec![(
                    Attr::Atk,
                    FormulaItem::Multiplier,
                    -self.lifecycle_dark_reduction(uid).mul(left.div(Fp::from_int(15))),
                )];
                let pre = self.world.attrs[u];
                self.recompute_attrs(uid, &pre);
            }
            self.world.element[u].apo_acc += self.dt;
            if self.world.element[u].apo_acc >= Fp::ONE {
                self.world.element[u].apo_acc -= Fp::ONE;
                self.element_burst_damage(
                    self.world.element[u].apo_source,
                    uid,
                    self.lifecycle_ep_damage(uid,4,Fp::from_int(800)),
                    DamageType::Elemental,
                    self.world.element[u].apo_shared,
                );
            }
            return false;
        }
        if self.play_time >= self.world.element[u].until[4] {
            return false;
        }
        if let Some(op) = self.world.op[u].as_mut() {
            if let Some(s) = op.skill.as_mut() {
                s.sp = (s.sp - self.dt).max(Fp::ZERO);
            }
        }
        let acc = self.world.element[u].apo_acc + self.dt;
        if acc >= Fp::ONE {
            self.world.element[u].apo_acc = acc - Fp::ONE;
            self.element_burst_damage(
                self.world.element[u].apo_source,
                uid,
                Fp::from_int(100),
                DamageType::Magical,
                self.world.element[u].apo_shared,
            );
        } else {
            self.world.element[u].apo_acc = acc;
        }
        true
    }

    fn element_rampage_update(&mut self, uid: Uid) {
        let u = uid as usize;
        let Some(buff) = self.world.element[u].rampage_buff else {
            return;
        };
        let end = self.world.element[u].until[5];
        if self
            .buffs
            .insts
            .get(buff as usize)
            .is_none_or(|b| b.finished)
            && self.play_time < end
        {
            self.world.element[u].rampage_buff = None;
            return;
        }
        if let Some(value) = self.bb_get(buff, crate::nodes::BbRef::Rt(0)) {
            self.world.element[u].rampage_damage = Fp::from_f32(value);
        }
        while self.world.alive[u]
            && self.world.element[u].rampage_next <= self.play_time
            && self.world.element[u].rampage_next <= end
        {
            let state = self.world.element[u];
            self.world.element[u].rampage_next += Fp::ONE;
            self.element_burst_damage(
                state.rampage_source,
                uid,
                self.lifecycle_ep_damage(uid,5,state.rampage_damage),
                DamageType::True,
                state.rampage_shared,
            );
        }
        if self.play_time >= end || !self.world.alive[u] {
            if self
                .buffs
                .insts
                .get(buff as usize)
                .is_some_and(|b| !b.finished)
            {
                self.remove_buff(buff, "rampage_burst_end");
            }
            self.world.element[u].rampage_buff = None;
        }
    }

    /// Skills cannot start during an apoptosis burst.
    pub(crate) fn skill_locked(&self, uid: Uid) -> bool {
        self.world.op[uid as usize].is_some()
            && self.play_time < self.world.element[uid as usize].until[4]
    }
    pub fn element_palsy_interrupt(&mut self, uid: Uid) -> bool {
        if self.world.element[uid as usize].palsy == 0 {
            return false;
        }
        let keep = self.global_talent_palsy(uid);
        if !keep {
            self.world.element[uid as usize].palsy -= 1;
        }
        true
    }
}

fn f(v: Fp) -> Value {
    json!((v.to_f64() * 1_000_000.0).round() / 1_000_000.0)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;

    #[test]
    // TEXT ba.dt.rampage "累计至1000…15秒…攻击速度+50…每秒100真实伤害（每次攻击提升50，最多600）"; source remains truly absent.
    fn rampage_burst_uses_attack_events_caps_damage_and_expires_after_fifteen_seconds() {
        let (mut b, dst) = environment_field();
        assert!(b.element_add_optional_shared(None, dst, 5, Fp::from_int(999), Fp::ONE, 1 << 14));
        assert_eq!(
            b.world.attrs[dst as usize].get(Attr::AttackSpeed),
            Fp::from_int(100)
        );
        assert!(b.element_add_optional_shared(None, dst, 5, Fp::ONE, Fp::ONE, 1 << 14));
        assert_eq!(
            b.world.attrs[dst as usize].get(Attr::AttackSpeed),
            Fp::from_int(150)
        );
        assert_eq!(b.world.element[dst as usize].until[5], Fp::from_int(15));
        let hp = b.world.hp[dst as usize];
        b.dt = Fp::ONE;
        b.play_time = Fp::ONE;
        b.element_update(dst);
        assert_eq!(hp - b.world.hp[dst as usize], Fp::from_int(100));
        for _ in 0..3 {
            b.run_owner_event(dst, crate::nodes::Ev::BeforeAttack, None);
        }
        b.play_time = Fp::from_int(2);
        b.element_update(dst);
        assert_eq!(hp - b.world.hp[dst as usize], Fp::from_int(350));
        for _ in 0..20 {
            b.run_owner_event(dst, crate::nodes::Ev::BeforeAttack, None);
        }
        for second in 3..=15 {
            b.play_time = Fp::from_int(second);
            b.element_update(dst);
        }
        assert_eq!(hp - b.world.hp[dst as usize], Fp::from_int(8150));
        assert_eq!(
            b.world.attrs[dst as usize].get(Attr::AttackSpeed),
            Fp::from_int(100)
        );
        let after = b.world.hp[dst as usize];
        b.play_time = Fp::from_int(16);
        b.element_update(dst);
        assert_eq!(b.world.hp[dst as usize], after);
        let events = String::from_utf8(b.sink.out)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>();
        let damage = events
            .iter()
            .filter(|e| e["kind"] == "damage_settle")
            .collect::<Vec<_>>();
        assert_eq!(damage.len(), 15);
        assert!(damage.iter().all(|e| e["src"].is_null()));
    }

    #[test]
    fn element_formula_is_atk_without_resistance() {
        assert_eq!(
            element_formula(Fp::from_int(300), Fp::ZERO),
            Fp::from_int(300)
        );
        let half = element_formula(Fp::from_int(300), Fp::from_int(50));
        assert!((half.to_f64() - 150.0).abs() < 1e-3);
        // floor at 5 %
        let lo = element_formula(Fp::from_int(300), Fp::from_int(200));
        assert!((lo.to_f64() - 15.0).abs() < 1e-3);
    }

    fn environment_field() -> (Battle<crate::event::JsonlSink<Vec<u8>>>, Uid) {
        use crate::attributes::{AttrSet, N_ATTR};
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            crate::event::JsonlSink::new(vec![]),
            false,
        )
        .unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
        raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        let dst = b
            .world
            .spawn(Side::Ally, 1, (Fp::ONE, Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(dst);
        (b, dst)
    }

    #[test]
    // TEXT FixedValueElementDamage "神经损伤爆发时，受到1000点真实伤害并晕眩10秒"; environmental NoSource remains absent.
    fn no_source_environment_burst_retains_target_modifier_events_and_environment_flag() {
        use crate::nodes::{BbRef, Ev, Graph, Op, RtInit};
        let (mut b, dst) = environment_field();
        let mut spec = BuffSpec::simple(
            "text_environment_element_target",
            SourceKind::Talent,
            None,
            vec![],
        );
        spec.trigger_actions_known_empty = true;
        spec.native_ability_events_empty = true;
        spec.graph = Some(std::sync::Arc::new(Graph {
            events: vec![(
                Ev::TakeDamage,
                vec![
                    Op::FilterSharedFlag {
                        mask: crate::trap_runtime::ENVIRONMENT_DAMAGE,
                    },
                    Op::BbAdd {
                        key: BbRef::Rt(0),
                        add: None,
                        addition: 1,
                        max: None,
                        out: 0,
                        float: false,
                    },
                ],
            )],
            rt_keys: vec!["count".into()],
            rt: vec![RtInit {
                init: Some(0.),
                own: true,
            }],
            ..Default::default()
        }));
        let spec = b.buffs.register(spec);
        let counter = b.add_buff(spec, dst, None).unwrap();
        let hp = b.world.hp[dst as usize];
        assert!(b.element_add_optional_shared(None, dst, 1, Fp::from_int(1000), Fp::ONE, 1 << 14));
        assert_eq!(hp - b.world.hp[dst as usize], Fp::from_int(1000));
        assert_eq!(b.bb_get(counter, BbRef::Rt(0)), Some(1.));
        assert_ne!(b.world.abnormal[dst as usize] & crate::buff::ABN_STUNNED, 0);
        assert!(b.buffs.by_owner[dst as usize].iter().any(|&id| {
            let buff = &b.buffs.insts[id as usize];
            b.buffs.specs[buff.spec as usize].abnormal & crate::buff::ABN_STUNNED != 0
                && buff.source.is_none()
        }));
        let events = String::from_utf8(b.sink.out)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>();
        for kind in ["ep_damage", "ep_burst", "damage_settle"] {
            let event = events.iter().find(|e| e["kind"] == kind).unwrap();
            assert!(event["src"].is_null(), "{kind}");
            if kind != "damage_settle" {
                assert_eq!(event["logic"]["shared_flags"], 1 << 14);
            }
        }
    }

    #[test]
    // TEXT FixedValueElementDamage "凋亡损伤爆发期间每秒受到法术伤害"; NoSource also survives delayed burst damage.
    fn optional_source_bar_recovery_and_periodic_burst_never_invent_a_source() {
        let (mut b, dst) = environment_field();
        assert!(b.element_add_optional(None, dst, 4, Fp::from_int(300), Fp::ONE));
        assert!(b.element_add_optional(None, dst, 4, Fp::from_int(-100), Fp::ONE));
        assert_eq!(b.world.element[dst as usize].bar[4], Fp::from_int(200));
        assert!(b.element_add_optional(None, dst, 4, Fp::from_int(800), Fp::ONE));
        let hp = b.world.hp[dst as usize];
        b.dt = Fp::ONE;
        assert!(b.element_update(dst));
        let expected = crate::systems::damage::calculate_damage_internal(
            Fp::from_int(100),
            DamageType::Magical,
            Fp::ZERO,
            Fp::ZERO,
            Fp::ZERO,
            Fp::ZERO,
        );
        assert_eq!(hp - b.world.hp[dst as usize], expected);
        let events = String::from_utf8(b.sink.out)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>();
        let damage = events
            .iter()
            .find(|e| e["kind"] == "damage_settle")
            .unwrap();
        assert!(damage["src"].is_null());
        assert!(events
            .iter()
            .filter(|e| e["kind"] == "ep_damage")
            .all(|e| e["src"].is_null()));
    }
}
