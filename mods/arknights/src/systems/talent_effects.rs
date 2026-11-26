//! [STUB EffectScope] Ordinary talent hosts retain their selected source item.
use crate::{battle::Battle, evidence::EffectBinding, event::Sink, world::Uid};
use serde_json::Value;

impl<S: Sink> Battle<S> {
    pub(crate) fn talent_effect_binding(&self, owner: Uid, candidate: &Value, effect: &str) -> Option<EffectBinding> {
        self.evidence.as_ref()?;
        let op = self.world.op.get(owner as usize)?.as_ref()?;
        let t = &self.ops[op.template as usize];
        let mut matches = t.talent_effect_items.values().filter(|(row, _)| row == candidate);
        let (_, item) = matches.next()?;
        if matches.next().is_some() { return None; }
        Some(EffectBinding::new("talent", &t.char_id, item, effect))
    }

    pub(crate) fn equipment_effect_binding(&self, template: usize, plan: usize, effect: &str) -> Option<EffectBinding> {
        self.evidence.as_ref()?;
        let t = self.ops.get(template)?;
        let index = t.equipment_talent_origins.get(&plan)?;
        let (_, item) = t.talent_effect_items.get(index)?;
        Some(EffectBinding::new("talent", &t.char_id, item, effect))
    }
}
