//! [STUB StackableDefense] Layers are ordinary stack Buffs, removed after settlement.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, OverrideType, SourceKind},
    event::Sink,
    fp::Fp,
    world::Uid,
};
impl<S: Sink> Battle<S> {
    pub(crate) fn cast_area_defense(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(s) = self.skill_state(owner) else {
            return false;
        };
        let Some(p) = self.ops[s.def as usize]
            .skill
            .as_ref()
            .and_then(|s| s.prefab.as_ref())
            .and_then(|p| p.area_defense.clone())
        else {
            return false;
        };
        let active = self.add_buff(spec, owner, Some(owner));
        if let Some(s) = self.world.op[owner as usize]
            .as_mut()
            .and_then(|o| o.skill.as_mut())
        {
            s.active = active;
        }
        self.skill_active_since.insert(owner, self.frame);
        let mut b = BuffSpec::simple(
            "literal_defense_layers",
            SourceKind::Skill,
            None,
            vec![(Attr::Def, FormulaItem::Multiplier, p.defense)],
        );
        b.override_type = OverrideType::Stack;
        b.max_stack = p.count as i32;
        let id = self.buffs.register(b);
        let mut held = None;
        for _ in 0..p.count {
            held = self.add_buff(id, owner, Some(owner));
        }
        if let Some(id) = held {
            self.world.op[owner as usize]
                .as_mut()
                .unwrap()
                .skill_buffs
                .push(id);
        }
        true
    }
    pub(crate) fn area_defense_after_damage(&mut self, target: Uid, damage: Fp) {
        if damage <= Fp::ZERO {
            return;
        }
        let ids: Vec<_> = self
            .buffs
            .by_owner
            .get(target as usize)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&id| {
                !self.buffs.insts[id as usize].finished
                    && self.buffs.insts[id as usize].enabled
                    && self.buffs.spec_of(id).key == "literal_defense_layers"
            })
            .collect();
        for id in ids {
            self.dec_stack_or_finish(id, 1, "literal_defense_hit");
        }
    }
}
