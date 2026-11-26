//! A6 G4: EP (element) Modifier callbacks used by `trap_061_creep`
//! (`trap_creep_ep_damage_scale`, `trap_creep_sanity_break[log]`).
//!
//! Native shape (rule-spec / current81):
//! * Modifier.NewElementDamageModifierAfterCalculate (pc 90a8e0)
//!   builds `Modifier(targetType 5 (EP), deltaType 2, value, source,
//!   target, damageType 0)` and Entity.ApplyModifier (pc 7211a0)
//!   then runs the target's OnBeforeApplyingModifier, the SOURCE's
//!   BuffContainer.OnOutputModifier (pc 6c26d0 -> Buff.OnOutputModifier
//!   , event 8, setMeAsTarget) and the target's _OnApplyingModifier,
//!   exactly as for HP modifiers. The project keeps the EP packet identity
//!   of `relic_element_modifier` (systems/relic_buff_damage.rs): ModInfo
//!   `damage=false, heal=false, dtype=Elemental` (EP has no HP damageType).
//!   `ep_output_modifier` adds only the source OnOutputModifier step; the
//!   target OnBeforeApplyingModifier for EP packets is still not dispatched
//!   (pre-existing gap, unchanged).
//! * Entity.SetEpInternal (pc 72e010): `value <= 0` calls
//!   BuffContainer.OnBeforeTrySetEpZero (pc 6bc380) before the
//!   clamp/store and before Entity.OnEpZero -> EPController.OnElementBreak;
//!   each unfinished, enabled Buff runs Buff.OnBeforeTrySetEpZero
//!   (rule-spec L41-43, pc 6d14f0): _IsActionValid(0x2e) then
//!   _RunActions(0x2e, setMeAsTarget = 1).
//! * Nodes.IsElementDamage.Execute (pc 1177970): returns
//!   Modifier.get_isElementDamage (pc 90d630) of the snapshot
//!   modifier (+0x20): `targetType == 5 && deltaType == 2`.
//! * Nodes.ModifierScaleUp.Execute (pc 117ff90, field
//!   `_scaleKey` +0x10): a cancelled snapshot modifier returns false;
//!   scale = FP(1.0); a non-empty `_scaleKey` reads
//!   Blackboard.GetFpOrDefault(_scaleKey, 1.0); value = FastMul(value,
//!   scale); returns true. The empty-key branch reads one of two literal
//!   default keys (isDamage / isHeal, pc globals 0x188b27538 / 0x188c25e98)
//!   that are not resolved here, so an empty `_scaleKey` is refused.
use crate::{
    battle::Battle,
    data::DamageType,
    event::Sink,
    fp::Fp,
    nodes::{BbRef, Ev},
    systems::nodes::{Ctx, ModInfo},
    world::Uid,
};
use serde_json::Value;

pub const NODE_KINDS: &[&str] = &["IsElementDamage", "ModifierScaleUp"];

/// `nodes::covers` staged contract: a template whose interpreter kinds are
/// only these two, with IsElementDamage present (the EP guard), plus inert
/// nodes. Other lists that mention them (heal ModifierScaleUp, operator
/// traits, EpDamageScale / BlockElementDamage / CancelModifier lists) keep
/// their previous route and refusal; widening is a separate step.
pub(crate) fn covers(kinds: &[String]) -> bool {
    kinds.iter().any(|k| k == "IsElementDamage")
        && kinds.iter().all(|k| NODE_KINDS.contains(&k.as_str()) || crate::component::is_inert_node(k.as_str()))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// Nodes.IsElementDamage (no serialized fields besides the base node).
    IsElementDamage,
    /// Nodes.ModifierScaleUp with a non-empty `_scaleKey`.
    ScaleUp { key: BbRef },
}

pub(crate) fn compile(class: &str, a: &Value, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Node, String> {
    // Both Execute bodies read Snapshot+0x20, the ChangeGuard modifier; the
    // project only produces that snapshot inside modifier events.
    if !crate::nodes::current_cx().modifier {
        return Err(format!("{class} outside a modifier context"));
    }
    match class {
        "IsElementDamage" => Ok(Node::IsElementDamage),
        "ModifierScaleUp" => {
            let key = a["_scaleKey"].as_str().filter(|k| !k.is_empty())
                .ok_or("ModifierScaleUp empty _scaleKey: native isDamage/isHeal default-key literals unresolved")?;
            Ok(Node::ScaleUp { key: crate::nodes::bbref(key, bb) })
        }
        _ => Err(format!("unsupported EP modifier node {class}")),
    }
}

impl<S: Sink> Battle<S> {
    /// `Op::EpModifier` runtime.
    pub(crate) fn run_ep_modifier_node(&mut self, cx: &Ctx, node: &Node) -> bool {
        match node {
            // Modifier.get_isElementDamage: EP target and damage delta. The
            // EP packet is the relic_element_modifier identity; an SP
            // modifier (cx.sp_modifier, dtype True) and every HP packet
            // (damage or heal set) are not EP.
            Node::IsElementDamage => !cx.sp_modifier
                && cx.modk.is_some_and(|m| !m.damage && !m.heal && m.dtype == DamageType::Elemental),
            Node::ScaleUp { key } => {
                let Some(m) = cx.modk else { return false; };
                let current = self.packet_value.unwrap_or(m.value);
                let cancelled = m.cancelled || cx.modifier.is_some_and(|(s, t)| self.live_modifier_cancelled(s, t));
                // Modifier.get_isCancelled (complete getter) -> false.
                if self.modifier_is_cancelled(cancelled, current) { return false; }
                let raw = match key {
                    BbRef::Lit(v) => *v,
                    BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, *key)),
                }
                .unwrap_or(1.0);
                if !raw.is_finite() {
                    self.refuse(crate::backend::Mech::Component, "ModifierScaleUp nonfinite BB".into());
                    return false;
                }
                let scale = Fp::from_f32(raw);
                // Same scoped value lane as DamageScale (systems/nodes.rs
                // Op::PacketDamageScale): the event host writes it back.
                if let Some(value) = self.packet_value.as_mut() {
                    *value = value.mul(scale);
                } else {
                    self.packet_scale = self.packet_scale.mul(scale);
                }
                true
            }
        }
    }

    /// Source-side Entity.OnOutputModifier for one positive EP damage packet
    /// (see module docs). Returns the packet value after the source's
    /// ON_OUTPUT_MODIFIER lists. The EP lane is independent of any outer HP
    /// packet: its cancellation lane is set aside like applying_modifier_event
    /// does for non-damage modifiers.
    pub(crate) fn ep_output_modifier(&mut self, src: Uid, dst: Uid, amount: Fp, shared: u32) -> Fp {
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::OutputModifier) == 0 {
            return amount;
        }
        let info = ModInfo {
            damage: false,
            heal: false,
            dtype: DamageType::Elemental,
            attack_type: None,
            value: amount,
            cancelled: false,
            shared,
            ignore_for_sp: false,
        };
        let outer = self.live_modifier.take();
        let out = self.damage_modifier_owner_event(src, Some(src), dst, info, Ev::OutputModifier, shared);
        self.live_modifier = outer;
        out.value
    }

    /// Entity.SetEpInternal value <= 0 -> BuffContainer.OnBeforeTrySetEpZero
    /// on the EP owner, before the bar is stored and before the break.
    pub(crate) fn ep_before_try_set_zero(&mut self, owner: Uid) {
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::BeforeTrySetEpZero) == 0 {
            return;
        }
        self.run_owner_event(owner, Ev::BeforeTrySetEpZero, None);
    }
}
