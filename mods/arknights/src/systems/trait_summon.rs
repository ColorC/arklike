//! [STUB CharacterTrait/FunnelNormalAttack] Shared literal trait lifecycle.
use crate::{
    battle::Battle,
    data::DamageType,
    event::Sink,
    fp::Fp,
    trait_summon::{Kind, Plan},
    world::Uid,
};
use std::collections::BTreeMap;
#[derive(Default)]
pub(crate) struct Runtime {
    funnel: BTreeMap<Uid, (Uid, u32)>,
    tactical: BTreeMap<Uid, crate::data::Cell>,
}
impl<S: Sink> Battle<S> {
    pub(crate) fn summon_trait(&self, o: Uid) -> Option<&Plan> {
        self.ops
            .get(self.world.op.get(o as usize)?.as_ref()?.template as usize)?
            .summon_trait
            .as_ref()
    }
    pub(crate) fn trait_summon_fly_block(&self, o: Uid) -> bool {
        self.summon_trait(o)
            .is_some_and(|p| p.kind == Kind::Skywalker)
            && self.changeable_motion_mode(o) == 1
    }
    pub(crate) fn trait_summon_target(&self, o: Uid, t: Uid) -> bool {
        !self
            .summon_trait(o)
            .is_some_and(|p| p.kind == Kind::Skybreaker)
            || self.skill_state(o).is_some_and(|s| s.active.is_some())
            || self.changeable_motion_mode(t) == 1
    }
    /// [STUB SkybreakerTrait] The skill supplies its scale/ammo; this trait
    /// supplies physical splash. Prose gives no radius: use the existing
    /// ordinary splash convention of 1.1 tiles, unioned once per spell.
    pub(crate) fn trait_summon_splash(&self, o: Uid, inputs: &[Uid]) -> Option<Vec<Uid>> {
        if !self
            .summon_trait(o)
            .is_some_and(|p| p.kind == Kind::Skybreaker)
            || !self.skill_state(o).is_some_and(|s| s.active.is_some())
        {
            return None;
        }
        Some(
            self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.target_side_matches(o, t, 2)
                        && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                        && inputs.iter().any(|&i| {
                            crate::route::distance(
                                self.world.pos[i as usize],
                                self.world.pos[t as usize],
                            ) <= Fp::from_data(1.1)
                        })
                })
                .collect(),
        )
    }
    pub(crate) fn trait_summon_can_deploy(&self, o: Uid, cell: crate::data::Cell) -> bool {
        if !self
            .summon_trait(o)
            .is_some_and(|p| p.kind == Kind::Tactical)
        {
            return true;
        }
        if self.trait_summon_runtime.tactical.contains_key(&o) {
            return false;
        }
        if cell.row < 0
            || cell.col < 0
            || cell.row >= self.level.height
            || cell.col >= self.level.width
        {
            return false;
        }
        let bit = (cell.row * self.level.width + cell.col) as usize;
        self.world.op[o as usize].as_ref().is_some_and(|op| {
            op.range_bits
                .get(bit / 64)
                .is_some_and(|v| v & (1u64 << (bit % 64)) != 0)
        })
    }
    pub(crate) fn trait_summon_selected(&mut self, o: Uid, cell: crate::data::Cell) {
        if self
            .summon_trait(o)
            .is_some_and(|p| p.kind == Kind::Tactical)
        {
            self.trait_summon_runtime.tactical.insert(o, cell);
        }
    }
    pub(crate) fn trait_summon_extended_range(&self, o: Uid, t: Uid) -> bool {
        self.summon_trait(o).is_some_and(|p| p.kind == Kind::Soul)
            && self.world.blocked_by[t as usize].is_some_and(|b| {
                self.world.alive[b as usize]
                    && self.world.unit_meta[b as usize].token_host == Some(o)
            })
    }
    /// [STUB TacticianTrait/NecromancerTrait] ATK (before DEF), exclusively
    /// against a unit blocked by this owner's reinforcement or servant.
    /// Tactical ally extensions use the existing reinforcement list.
    pub(crate) fn trait_summon_atk(&self, o: Uid, t: Uid, atk: Fp, attack: bool) -> Fp {
        let Some(p) = self.summon_trait(o).filter(|p| matches!(p.kind,Kind::Tactical|Kind::Soul)) else {
            return atk;
        };
        if attack
            && self.world.blocked_by[t as usize].is_some_and(|b| {
                self.world.alive[b as usize]
                    && (self.world.unit_meta[b as usize].token_host == Some(o)
                        || p.kind==Kind::Tactical && self.passive_token_reinforcements(o).contains(&b))
            })
        {
            atk.mul(p.reinforcement_scale)
        } else {
            atk
        }
    }
    pub(crate) fn tick_trait_summon(&mut self) {
        self.trait_summon_runtime
            .funnel
            .retain(|o, _| self.world.alive[*o as usize]);
        self.trait_summon_runtime
            .tactical
            .retain(|o, _| self.world.alive[*o as usize]);
        let stale: Vec<_> = self
            .trait_summon_runtime
            .funnel
            .iter()
            .filter(|(o, (t, _))| {
                !self.world.alive[*t as usize]
                    || !self.multi_target_in_range(**o, *t)
                    || self.world.abnormal[*t as usize] & crate::buff::ABN_TARGET_FREE_SET != 0
            })
            .map(|(&o, _)| o)
            .collect();
        for o in stale {
            self.trait_summon_runtime.funnel.remove(&o);
        }
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] {
                continue;
            }
            let Some(p) = self.summon_trait(o).cloned() else {
                continue;
            };
            if self.area_floating_unit_count(o) > 0 || !self.active_floating_units(o).is_empty() {
                self.trait_summon_runtime.funnel.remove(&o);
            }
            if p.kind == Kind::Skybreaker {
                let mode = i32::from(!self.skill_state(o).is_some_and(|s| s.active.is_some()));
                if self.changeable_motion_mode(o) != mode {
                    self.change_motion_mode(o, mode, false);
                }
            }
        }
    }
    /// [STUB CharacterTrait] Intrinsic no-attack; compound attack and
    /// regeneration clauses use trait_combat and trait_support's ordinary paths.
    pub(crate) fn trait_summon_attack(&mut self, o: Uid) -> bool {
        self.summon_trait(o).is_some_and(|p|p.no_attack)
    }
    pub(crate) fn funnel_normal_attack(&mut self,o:Uid)->bool{
        let Some(p)=self.summon_trait(o) else{return false;};
        // [STUB FunnelNormalAttack] The literal trait owns the ordinary idle
        // spell; its floating packet is appended by the shared spell observer.
        // Active drone skills retain their existing attack controllers.
        if p.kind!=Kind::Funnel || self.cammou_hosted(o) || !self.active_floating_units(o).is_empty() || self.skill_state(o).is_some_and(|s|s.active.is_some()){return false;}
        if !self.entity_after_fsm(o){return true;}
        self.op_cooldown_tick(o);
        if self.normal_attack_ready(o,false,false){if let Some(t)=self.select_operator_targets(o,1).first().copied(){
            self.active_attack_deliver(o,t,1,Fp::ONE,DamageType::Magical,true);
            self.world.attack[o as usize].as_mut().unwrap().timer.next();
        }}
        true
    }
    /// [STUB FunnelNormalAttack] Keep the caster's own normal packet and add
    /// the floating unit unless an existing drone host owns this window.
    /// The selected trait blackboard supplies the ramp and damage cap.
    pub(crate) fn trait_summon_after_spell(&mut self, o: Uid, targets: &[Uid]) {
        let Some(p) = self
            .summon_trait(o)
            .filter(|p| p.kind == Kind::Funnel)
            .cloned()
        else {
            return;
        };
        if self.cammou_hosted(o) {
            return;
        }
        if self.area_floating_unit_count(o) > 0 || !self.active_floating_units(o).is_empty() {
            self.trait_summon_runtime.funnel.remove(&o);
            return;
        }
        let active = self.skill_state(o).is_some_and(|s| s.active.is_some());
        let hosted = self.world.op[o as usize]
            .as_ref()
            .and_then(|op| self.ops[op.template as usize].skill.as_ref())
            .and_then(|s| s.prefab.as_ref())
            .is_some_and(|h| {
                h.area_funnel.is_some()
                    || h.summons
                        .as_ref()
                        .is_some_and(|p| p.kind == crate::crowd_summons::Kind::Funnel)
            });
        if active && hosted {
            self.trait_summon_runtime.funnel.remove(&o);
            return;
        }
        let Some(t) = targets
            .first()
            .copied()
            .filter(|t| self.world.alive[*t as usize])
        else {
            self.trait_summon_runtime.funnel.remove(&o);
            return;
        };
        let hits = self
            .trait_summon_runtime
            .funnel
            .get(&o)
            .filter(|(old, _)| *old == t)
            .map_or(0, |(_, n)| *n);
        let (cap, silence, extra) = self.small_b_funnel_stage(o);
        let scale = (p.init + p.delta.mul(Fp::from_int(hits as i64))).min(p.max.mul(cap));
        for _ in 0..crate::trait_summon::BASE_FLOATING_UNIT_COUNT + extra {
            if self.misc_funnel_burst(o, t) {
                self.trait_summon_runtime.funnel.remove(&o);
                return;
            }
            self.deal_normal_damage_ex(
                o,
                t,
                self.world.stats[o as usize].atk.mul(scale),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
                false,
            );
            self.wave53_floating_hit(o,t);
        }
        if silence > Fp::ZERO {
            self.literal_cc_status(o, t, "silence", silence);
        }
        self.trait_summon_runtime
            .funnel
            .insert(o, (t, hits.saturating_add(1)));
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::Attr,
        data::GameData,
        event::{JsonlSink, Side},
        snapshot::{Snapshot, SquadChar},
    };
    use serde_json::json;
    type B = Battle<JsonlSink<Vec<u8>>>;
    fn battle(id: &str) -> (B, Uid) {
        let data = GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let mut s: Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        let sc:SquadChar=serde_json::from_value(json!({"charId":id,"evolvePhase":data.character_table[id]["phases"].as_array().unwrap().len()-1,"level":1,"potentialRank":5,"mainSkillLvl":1,"skillIndex":0})).unwrap();
        s.squad = vec![sc];
        s.deploy_script.truncate(1);
        s.deploy_script[0].char_id = id.into();
        s.deploy_script[0].tick = 0;
        if data.character_table[id]["position"] == "RANGED" {
            s.deploy_script[0].col = 6;
        }
        s.skill_script.clear();
        s.max_ticks = 20000;
        let mut b =
            Battle::new_with(&data, &s, JsonlSink::new(vec![]), false, Default::default()).unwrap();
        b.cost = 9999;
        b.sched.done = true;
        b.tick();
        let o = b.cards[0].on_field.unwrap();
        (b, o)
    }
    fn enemy(b: &mut B, o: Uid) -> Uid {
        let mut a = b.world.attrs[o as usize];
        a.raw[Attr::MaxHp.idx()] = Fp::from_int(1000000);
        a.raw[Attr::Def.idx()] = Fp::ZERO;
        a.raw[Attr::MagicResistance.idx()] = Fp::ZERO;
        a.recompute(std::iter::empty());
        let e = b.world.spawn(Side::Enemy, 0, b.world.pos[o as usize], a);
        b.buffs.ensure_owner(e);
        b.live_enemies.push(e);
        e
    }
    #[test]
    fn tactical_selection_is_in_range_once_and_resets_on_owner_departure() {
        let (mut b, o) = battle("char_452_bstalk");
        let index = b.world.op[o as usize]
            .as_ref()
            .unwrap()
            .range_bits
            .iter()
            .enumerate()
            .find_map(|(i, v)| (*v != 0).then(|| i * 64 + v.trailing_zeros() as usize))
            .unwrap();
        let c = crate::data::Cell {
            row: index as i32 / b.level.width,
            col: index as i32 % b.level.width,
        };
        assert!(!b.trait_summon_can_deploy(o, crate::data::Cell { row: -1, col: 0 }));
        assert!(b.trait_summon_can_deploy(o, c));
        b.trait_summon_selected(o, c);
        assert!(!b.trait_summon_can_deploy(o, c));
        let tile = b.world.op[o as usize].as_ref().unwrap().tile;
        let direction = b.world.op[o as usize].as_ref().unwrap().range_dir;
        b.finish_unit(o, None, "withdraw");
        b.tick_trait_summon();
        assert!(!b.trait_summon_runtime.tactical.contains_key(&o));
        let fresh = b.deploy_squad_unit(0, tile, direction, 0);
        assert!(b.trait_summon_can_deploy(fresh, c));
    }
    #[test]
    fn a_cammou_trait_owner_has_no_literal_floating_packet() {
        // A7: CammouTrait runs as its prefab (systems/cammou_funnel.rs; the
        // ramp is checked against the device in p3_case1_tests).
        let (mut b, o) = battle("char_328_cammou");
        let t = enemy(&mut b, o);
        let hp = b.world.hp[t as usize];
        b.trait_summon_after_spell(o, &[t]);
        assert_eq!(b.world.hp[t as usize], hp);
        assert!(!b.trait_summon_runtime.funnel.contains_key(&o));
    }
    #[test]
    fn multi_funnel_trait_owners_have_no_literal_floating_packet() {
        // A7: MultiFunnelTrait (kjera... tmslot) runs as CammouTrait does;
        // whitw2 (MultiFunnelsNormalAttack) keeps the literal host.
        for id in ["char_4013_kjera", "char_377_gdglow", "char_4040_rockr", "char_4054_malist", "char_4236_tmslot"] {
            let (mut b, o) = battle(id);
            assert!(b.cammou_hosted(o), "{id}");
            let t = enemy(&mut b, o);
            let hp = b.world.hp[t as usize];
            b.trait_summon_after_spell(o, &[t]);
            assert_eq!(b.world.hp[t as usize], hp, "{id}");
        }
        let (b, o) = battle("char_1038_whitw2");
        assert!(!b.cammou_hosted(o));
    }
    #[test]
    fn skywalker_blocks_two_flyers_only_after_takeoff() {
        for id in ["char_1015_aglna2", "char_4165_ctrail", "char_4191_tippi"] {
            let (mut b, o) = battle(id);
            for _ in 0..35 {
                b.tick();
            }
            let mut es = vec![];
            for flying in [false, true, true, true] {
                let t = enemy(&mut b, o);
                b.world.enemy[t as usize] = Some(crate::world::EnemyComp {
                    template: 0,
                    block_cost: 1,
                    apply_way: 0,
                    range_radius: Fp::ONE,
                    life_point_reduce: 1,
                    flying,
                    unblockable: false,
                    unharmful: false,
                    always_count_as_killed: false,
                });
                b.world.motion[t as usize].mode = i32::from(flying);
                es.push(t);
            }
            b.change_motion_mode(o, 1, false);
            b.world.block_ticker[o as usize] = 0;
            b.operator_block_tick(o);
            assert_eq!(
                b.world.blocked_by[es[0] as usize], None,
                "{id}: airborne cannot block ground"
            );
            assert_eq!(
                es[1..]
                    .iter()
                    .filter(|&&t| b.world.blocked_by[t as usize] == Some(o))
                    .count(),
                2,
                "{id}: two airborne blocks; blocker={:?} attr={:?} abn={} flying={} combat={} pos={:?}",b.world.blocker[o as usize],b.world.attrs[o as usize].get(Attr::BlockCnt),b.world.abnormal[o as usize],b.trait_summon_fly_block(o),b.enemy_has_combat(es[1]),b.world.pos[o as usize]
            );
            b.change_motion_mode(o, 0, false);
            b.world.block_ticker[o as usize] = 0;
            b.operator_block_tick(o);
            assert!(
                es[1..]
                    .iter()
                    .all(|&t| b.world.blocked_by[t as usize].is_none()),
                "{id}: no flying blocks on ground"
            );
        }
    }
}
