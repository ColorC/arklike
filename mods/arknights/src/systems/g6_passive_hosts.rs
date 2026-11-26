//! A6 / A5 list group 6 runtime (`g6_passive_hosts.rs` for the native
//! method notes).
use crate::{battle::Battle, event::Sink, fp::Fp, g6_passive_hosts::Plan};
use super::{movement::CursorCheckpoint, nodes::Ctx};

impl<S: Sink> Battle<S> {
    pub(crate) fn run_g6_passive(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        match plan {
            Plan::FetchEnemyHpToHost { dtype } => {
                //  L148-153: snapshot TARGET as Enemy, else false.
                let Some(owner) = cx.target.filter(|&t| self.world.enemy[t as usize].is_some()) else { return false };
                // L160-212: UnitManager.enemies scan; only the unit whose
                // instanceUid is owner.hostUid (Enemy.get_hostUid) and that
                // is valid and alive writes the operand. No host -> FP 0.
                let mut atk = Fp::ZERO;
                if let Some(host) = self.world.host[owner as usize] {
                    let h = host as usize;
                    if self.world.alive[h] && self.world.enemy[h].is_some() && self.world.enemy_units.contains(&host) {
                        let max = self.world.stats[h].max_hp;
                        if max <= Fp::ZERO {
                            self.refuse(crate::backend::Mech::Component, "FetchEnemyHpToHost: host hpRatio with non-positive maxHp unavailable".into());
                            return false;
                        }
                        // Entity.get_hpRatio = hp / maxHp; FastSub(1, ratio);
                        // FastMul(owner.maxHp, that).
                        let ratio = self.world.hp[h].div(max);
                        atk = self.world.stats[owner as usize].max_hp.mul(Fp::ONE - ratio);
                    }
                }
                // L219-241: SOURCE present -> WithSourceNoOnCalDmg, else
                // NoSource; attackType 1 (NORMAL), atkScale 1, no
                // ON_CALCULATE_DAMAGE. L262: SKIP_MODIFIER_EVENT (7) only,
                // so SKIP_MODIFIER_CONSIDER_UNHURTABLE (15) is not set.
                let p = crate::systems::damage::NodePacket {
                    attack_type: Some(crate::damage_context::SourceAttackType::NORMAL),
                    src: cx.source,
                    at: owner,
                    dst: owner,
                    atk,
                    dtype: *dtype,
                    calc: false,
                    skip: true,
                    unhurtable: false,
                    ignore_for_sp: false,
                };
                self.node_damage_with_producer(p, 0, cx.buff)
            }
            Plan::CheckEnemyCurrentCheckpoint { types } => {
                //  L57-85: hard-coded GetActionTarget(3 = BUFF_OWNER)
                // isinst Enemy; null / not an Enemy -> false.
                let Some(owner) = self.node_role(cx, crate::nodes::Role::BuffOwner).filter(|&u| self.world.enemy[u as usize].is_some()) else { return false };
                match self.cursor_checkpoint_type(owner) {
                    // L86-104: no cursor / no route -> false.
                    CursorCheckpoint::NoCursor => false,
                    // L105-111: `_checkpointTypes.Contains(GetCurCheckpointType)`.
                    CursorCheckpoint::Type(ty) => types.contains(&ty),
                    // A legacy (non-native) plan splits a MOVE checkpoint into
                    // cell steps and appends the route-end path without a
                    // boundary: MOVE (0) and INVALID (0xb) are indistinguishable
                    // there. Any other requested type is still decided exactly.
                    CursorCheckpoint::MoveOrEnd => {
                        if types.iter().any(|&t| t == 0 || t == crate::g6_passive_hosts::CHECKPOINT_INVALID) {
                            self.refuse(crate::backend::Mech::Component, "CheckEnemyCurrentCheckpoint: legacy route plan cannot tell a MOVE checkpoint from the route end (GetCurCheckpointType 0x8d17d0)".into());
                        }
                        false
                    }
                }
            }
        }
    }
}
