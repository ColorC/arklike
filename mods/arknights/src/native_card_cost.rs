//! PC2.7.91 RuntimeCostModifier719120, Card.rawCost6f3420/Token71e470,
//! Card.cost6f2310 -> BattleFormula.CalculateRuntimeCardCost6872b0.
//! Character.BuildAta9d3a0 snapshots this price before consuming CardBuffs.
use crate::{battle::Battle, event::Sink, fp::Fp};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct CostPlan {
    pub delta: crate::nodes::BbRef,
    pub scale: crate::nodes::BbRef,
    pub max_offset: crate::nodes::BbRef,
}
pub fn compile_cost(bb: &dyn Fn(&str) -> Option<f64>) -> CostPlan {
    CostPlan {
        delta: crate::nodes::bbref("value", bb),
        scale: crate::nodes::bbref("cost_scale", bb),
        max_offset: crate::nodes::bbref("multiplier_max_offset", bb),
    }
}
#[derive(Clone, Debug)]
pub struct OwnedCost {
    pub key: String,
    pub source: Option<crate::world::Uid>,
    pub handle: u64,
    pub until_spawn: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimeCostModifier {
    pub delta: i32,
    pub raw_scale: Fp,
    pub multiplier_max_offset: Fp,
}
impl Default for RuntimeCostModifier {
    fn default() -> Self {
        Self {
            delta: 0,
            raw_scale: Fp::ONE,
            multiplier_max_offset: Fp::ZERO,
        }
    }
}
impl RuntimeCostModifier {
    pub fn accumulate(&mut self, other: Self) {
        self.delta = self.delta.wrapping_add(other.delta);
        self.raw_scale = self.raw_scale.mul(other.raw_scale);
        self.multiplier_max_offset = self.multiplier_max_offset + other.multiplier_max_offset;
    }
}
#[derive(Clone, Debug, Default)]
pub struct Runtime {
    next: u64,
    /// Native CardBuff insertion order, shared by every dynamic producer.
    cards: BTreeMap<usize, Vec<(u64, RuntimeCostModifier)>>,
}
impl Runtime {
    fn add(&mut self, card: usize, value: RuntimeCostModifier) -> Result<u64, String> {
        self.next = self
            .next
            .checked_add(1)
            .ok_or("native Card cost modifier identity overflow")?;
        self.cards.entry(card).or_default().push((self.next, value));
        Ok(self.next)
    }
    fn remove(&mut self, card: usize, id: u64) -> Result<(), String> {
        let list = self
            .cards
            .get_mut(&card)
            .ok_or("native Card cost modifier owner absent")?;
        let index = list
            .iter()
            .position(|(key, _)| *key == id)
            .ok_or("native Card cost modifier identity absent")?;
        list.remove(index);
        if list.is_empty() {
            self.cards.remove(&card);
        }
        Ok(())
    }
    fn append_to(&self, card: usize, out: &mut RuntimeCostModifier) {
        for (_, value) in self.cards.get(&card).into_iter().flatten() {
            out.accumulate(*value);
        }
    }
}
/// BattleOptions.cctor607f20 stores max card cost99 at static+0x44.
pub fn calculate(
    raw_data: i32,
    redeploy_count: i32,
    token: bool,
    options: RuntimeCostModifier,
) -> i32 {
    let raw = if token {
        raw_data
    } else {
        let max = (Fp::from_int(2) + options.multiplier_max_offset).max(Fp::ONE);
        let multiplier =
            (Fp::ONE + Fp::from_ratio(1, 2).mul(Fp::from_int(i64::from(redeploy_count)))).min(max);
        Fp::from_int(i64::from(raw_data))
            .mul(multiplier)
            .floor_int() as i32
    };
    let scaled = Fp::from_int(i64::from(raw))
        .mul(options.raw_scale)
        .floor_int() as i32;
    scaled.wrapping_add(options.delta).clamp(0, 99)
}
impl<S: Sink> Battle<S> {
    pub(crate) fn native_card_is_in_hand(&self, ti: usize) -> Result<bool, String> {
        let state = self.native_card_state(ti)?;
        let data = self.ops.get(ti).ok_or("Card.isInHand data absent")?;
        Ok(matches!(state, 1 | 3 | 4)
            && !data.level_token_card.as_ref().is_some_and(|p| p.hidden)
            && !self.game_mode_card_hidden(ti))
    }
    pub(crate) fn read_native_card_cost_modifier(
        &self,
        cx: &crate::systems::nodes::Ctx,
        plan: &CostPlan,
    ) -> Option<RuntimeCostModifier> {
        let get = |v| match v {
            crate::nodes::BbRef::Lit(v) => v,
            crate::nodes::BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, v)),
        };
        let (delta, scale, offset) = (get(plan.delta), get(plan.scale), get(plan.max_offset));
        if delta.is_none() && scale.is_none() && offset.is_none() {
            return None;
        }
        Some(RuntimeCostModifier {
            delta: delta.map_or(0, crate::g3f::pc_blackboard_int),
            raw_scale: scale.map_or(Fp::ONE, Fp::from_f32),
            multiplier_max_offset: offset.map_or(Fp::ZERO, Fp::from_f32),
        })
    }
    pub(crate) fn add_native_card_cost_modifier(
        &mut self,
        ti: usize,
        value: RuntimeCostModifier,
    ) -> Result<u64, String> {
        self.cards.get(ti).ok_or("native Card cost slot absent")?;
        self.environments.native_card_cost.add(ti, value)
    }
    pub(crate) fn remove_native_card_cost_modifier(
        &mut self,
        ti: usize,
        id: u64,
    ) -> Result<(), String> {
        self.environments.native_card_cost.remove(ti, id)
    }
    pub(crate) fn native_card_cost(&self, ti: usize) -> i64 {
        // These producers are RuntimeCostModifier/DeckModifier value fields;
        // their activation/lifetime remains owned by their actual hosts.
        let mut options = RuntimeCostModifier::default();
        for delta in [
            self.ops[ti].card_cost_delta,
            self.small_a_card_cost_delta(ti),
            self.small_c_card_cost_delta(ti),
            self.lifecycle_next_cost_delta(ti),
            self.equipment_attack_first_cost_delta(ti),
            self.relic_remaining_card_cost_delta(ti),
            self.equipment_guard_card_cost_delta(ti),
            self.remaining54_card_cost_delta(ti),
        ] {
            options.delta = options.delta.wrapping_add(delta as i32);
        }
        for scale in [
            self.equipment_mode_card_cost_scale(ti),
            self.phoenix54_card_cost_scale(ti),
        ] {
            options.raw_scale = options.raw_scale.mul(scale);
        }
        options.accumulate(self.remaining_card_cost_options(ti));
        options.raw_scale = options.raw_scale.mul(self.dynamic_card_cost_scale(ti));
        self.environments
            .native_card_cost
            .append_to(ti, &mut options);
        let raw_data = self.ops[ti].cost as i32;
        let price = calculate(
            raw_data,
            self.cards[ti].mult_cnt as i32,
            self.ops[ti].level_token_card.is_some(),
            options,
        );
        self.game_mode_card_cost(i64::from(price))
    }
    pub(crate) fn native_spawn_token_cost(
        &self,
        owner: Option<crate::world::Uid>,
        ti: usize,
        raw: i64,
    ) -> i64 {
        let mut options = self.remaining_card_cost_options(ti);
        if let Some(owner) = owner {
            options.delta = options
                .delta
                .wrapping_add(self.equipment_wave48_c_token_cost_delta(owner) as i32);
        }
        self.environments
            .native_card_cost
            .append_to(ti, &mut options);
        i64::from(calculate(raw as i32, 0, true, options))
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn generic_create_card_buff_uses_same_cost_fields_and_spawn_consumes_after_snapshot() {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            crate::event::NullSink,
            false,
        )
        .unwrap();
        b.deploy_queue.clear();
        b.ops[0].cost = 20;
        b.ops[0].card_cost_delta = 0;
        let cell = crate::data::Cell { row: 0, col: 0 };
        let uid = b.deploy_squad_unit(0, cell, crate::snapshot::Direction::Right, 0);
        let mut spec = crate::buff::BuffSpec::simple(
            "ordinary_cost_source",
            crate::buff::SourceKind::Talent,
            None,
            vec![],
        );
        spec.trigger_actions_known_empty = true;
        spec.native_ability_events_empty = true;
        let spec = b.buffs.register(spec);
        let buff = b.add_buff(spec, uid, Some(uid)).unwrap();
        let plan=crate::enemy_casting_card::compile("CreateCardBuff",&serde_json::json!({"_target":"TARGET","_donotInheritBlackboard":false,"_lifeType":"UNTIL_NEXT_SPAWN","_isRatio":false,"_enableMaxStackCount":false,"_filterIsInHand":false,"_useCardBuffKey":false}),&|key|match key{"value"=>Some(-4.),"cost_scale"=>Some(0.5),_=>None},&|_|None).unwrap();
        assert!(b.run_casting_card_op(
            &crate::systems::nodes::Ctx {
                buff: Some(buff),
                target: Some(uid),
                ..Default::default()
            },
            &plan
        ));
        assert_eq!(b.card_cost(0), 6);
        b.finish_unit(uid, None, "withdraw");
        b.finish_card_respawn(0);
        let before = b.card_cost(0);
        let next = b.deploy_squad_unit(0, cell, crate::snapshot::Direction::Right, 0);
        assert_eq!(b.entity_cost(next), before);
        assert_eq!(
            b.world.deploy_cost_this_time[next as usize],
            Some(before as i32)
        );
        assert_eq!(
            b.card_cost(0),
            30,
            "redeploy raw cost persists while next-spawn modifier is consumed"
        );
    }
    #[test]
    fn all_deltas_are_added_after_raw_scale_and_before_the_single_clamp() {
        let mut value = RuntimeCostModifier {
            delta: -99,
            ..Default::default()
        };
        value.accumulate(RuntimeCostModifier {
            delta: 5,
            raw_scale: Fp::from_int(2),
            ..Default::default()
        });
        assert_eq!(calculate(20, 0, false, value), 0);
        assert_eq!(calculate(60, 0, false, value), 26);
        assert_eq!(calculate(60, 1, false, value), 86);
        assert_eq!(calculate(60, 3, false, value), 99);
    }
    #[test]
    fn shared_dynamic_producers_preserve_identity_and_do_not_scale_delta() {
        let mut runtime = Runtime::default();
        let a = runtime
            .add(
                0,
                RuntimeCostModifier {
                    delta: -4,
                    ..Default::default()
                },
            )
            .unwrap();
        let b = runtime
            .add(
                0,
                RuntimeCostModifier {
                    delta: 2,
                    raw_scale: Fp::from_ratio(1, 2),
                    ..Default::default()
                },
            )
            .unwrap();
        let mut options = RuntimeCostModifier::default();
        runtime.append_to(0, &mut options);
        assert_eq!(calculate(20, 0, false, options), 8);
        runtime.remove(0, a).unwrap();
        let mut options = RuntimeCostModifier::default();
        runtime.append_to(0, &mut options);
        assert_eq!(calculate(20, 0, false, options), 12);
        runtime.remove(0, b).unwrap();
        assert!(runtime.cards.is_empty());
    }
    #[test]
    fn native_multiplier_offset_affects_redeploy_before_scale_and_token_override_skips_it() {
        let options = RuntimeCostModifier {
            multiplier_max_offset: Fp::ONE,
            ..Default::default()
        };
        assert_eq!(calculate(20, 4, false, options), 60);
        assert_eq!(calculate(20, 4, true, options), 20);
    }
}
