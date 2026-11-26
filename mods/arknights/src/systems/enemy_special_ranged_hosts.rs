//! [STUB SpecialRangedAttack] Shared ordinary cast and projectile delivery.
use crate::{
    battle::Battle,
    enemy_casting_buff::Plan,
    event::Sink,
    fp::Fp,
    world::{Uid, World},
};
use std::{collections::BTreeMap, sync::Arc};
#[derive(Default)]
pub(crate) struct Runtime {
    pub charges: BTreeMap<(Uid, String), (u32, Fp, Option<crate::buff::BuffUid>)>,
    pub releasing: bool,
    pub lines: BTreeMap<u32, (i64, String)>,
    pub charge_indices: BTreeMap<usize, Vec<usize>>,
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        component::{CAbility, CKind, CompPlan},
        data::{DamageType, GameData},
        event::{NullSink, Side},
        snapshot::Snapshot,
        world::EnemyComp,
    };
    fn data() -> &'static GameData {
        static D: std::sync::OnceLock<GameData> = std::sync::OnceLock::new();
        D.get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap())
    }
    fn spawn(b: &mut Battle<NullSink>, side: Side, x: f64, y: f64) -> Uid {
        let mut attrs = [Fp::ZERO; N_ATTR];
        attrs[Attr::MaxHp.idx()] = Fp::from_int(10000);
        attrs[Attr::Atk.idx()] = Fp::from_int(100);
        attrs[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        attrs[Attr::BaseAttackTime.idx()] = Fp::ONE;
        let uid = b.world.spawn(
            side,
            1,
            (Fp::from_data(x), Fp::from_data(y)),
            AttrSet::new(attrs),
        );
        b.buffs.ensure_owner(uid);
        b.world.unit_meta[uid as usize].actual_character = side == Side::Ally;
        uid
    }
    fn field(id: &str, suffix: &str) -> (Battle<NullSink>, Uid, Uid, Arc<Plan>) {
        let scope: serde_json::Value = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/text_enemy_special_ranged_hosts_members.json"
        ))
        .unwrap();
        let row = scope["component_objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["enemy"] == id)
            .unwrap();
        let mut snap = Snapshot::from_json(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        snap.level_id = row["level"].as_str().unwrap().into();
        snap.deploy_script.clear();
        let mut b = Battle::new(data(), &snap, NullSink, false).unwrap();
        let mut t = b
            .level
            .enemies
            .iter()
            .find(|t| t.prefab == id)
            .unwrap()
            .clone();
        let path = format!("{id}/{suffix}");
        let plan = Arc::new(crate::enemy_casting_buff::compile_component(&t, &path).unwrap());
        t.skills.clear();
        t.comp = CompPlan::default();
        t.comp.abilities.push(CAbility {
            skill_inactive: false,
            toggle_group: None,
            alias: plan.prefab_key.clone(),
            selector: plan.selector.clone(),
            path: path.clone(),
            class: plan.class.clone(),
            kind: CKind::CastingComponent { plan: plan.clone() },
            talent: true,
            mode: plan.mode,
        });
        b.level.enemies[0] = t;
        b.register_comp_specs();
        let owner = spawn(&mut b, Side::Enemy, 3.5, 2.5);
        b.world.enemy[owner as usize] = Some(EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 2,
            range_radius: Fp::from_int(10),
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.world.comp[owner as usize] = Some(super::super::components::CompState {
            mode: plan.mode.unwrap_or(0),
            mode_present: true,
            mode_known: true,
            on: vec![true],
            cast_run: vec![false],
            ..Default::default()
        });
        b.live_enemies.push(owner);
        let target = spawn(&mut b, Side::Ally, 4.5, 2.5);
        b.live_ops.push(target);
        b.dt = Fp::from_data(0.1);
        (b, owner, target, plan)
    }
    fn spell(b: &mut Battle<NullSink>, owner: Uid, target: Uid, p: Arc<Plan>) {
        assert!(b.casting_start_plan(owner, usize::MAX - 20, Some(target), p.clone()));
        b.play_time += p.pre_delay;
        b.enemy_casting_tick(owner);
    }
    #[test]
    // TEXT enemy_10162_mnctpt attack "攻击为三连击，造成物理溅射伤害"
    fn three_splash_projectiles_hit_each_victim_once_and_preserve_source() {
        let (mut b, owner, target, p) =
            field("enemy_10162_mnctpt", "Modes/Default/Body/Attack/Normal");
        let near = spawn(&mut b, Side::Ally, 4.7, 2.5);
        let far = spawn(&mut b, Side::Ally, 9., 2.5);
        spell(&mut b, owner, target, p.clone());
        b.play_time += p.duration;
        b.enemy_casting_tick(owner);
        assert_eq!(b.projectiles.len(), 3);
        assert!(b.projectiles.iter().all(|p| p.source == Some(owner)));
        b.dt = Fp::from_int(2);
        b.projectiles_tick();
        let amount = Fp::from_int(100)
            .mul(p.damage.unwrap().1)
            .mul(Fp::from_int(3));
        assert!(
            (b.world.hp[target as usize] - (Fp::from_int(10000) - amount)).abs()
                < Fp::from_data(0.001)
        );
        assert_eq!(b.world.hp[target as usize], b.world.hp[near as usize]);
        assert_eq!(b.world.hp[far as usize], Fp::from_int(10000));
        assert!(b.projectiles.is_empty());
    }
    #[test]
    // TEXT enemy_1128_spmage ChargeAttack "若未被打断则造成法术伤害并使目标明晦属性变化"
    fn charge_interrupt_emits_nothing_and_success_flips_only_at_projectile_stop() {
        let (mut b, owner, target, p) = field("enemy_1128_spmage", "Skills/ChargeAttack");
        let cell = World::cell_of(b.world.pos[target as usize]);
        let index = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[index].key = "tile_yinyang_road".into();
        b.tile_plans[index] = Some(crate::tiles::TilePlan {
            dynamic: Some(crate::tiles_dynamic::DynamicPlan {
                mode: 0,
                initial_mode: 0,
                fixed: false,
                apply_enemy_on_switch: false,
                modes: vec![crate::tiles::TilePlan::default(); 2],
            }),
            ..Default::default()
        });
        assert!(b.casting_start_plan(owner, usize::MAX - 20, Some(target), p.clone()));
        b.enemy_casting_interrupt(owner, None);
        b.play_time = p.duration;
        b.enemy_casting_tick(owner);
        assert!(b.projectiles.is_empty());
        assert_eq!(b.world.hp[target as usize], Fp::from_int(10000));
        spell(&mut b, owner, target, p.clone());
        assert_eq!(b.projectiles.len(), 1);
        assert_eq!(
            b.tile_plans[index]
                .as_ref()
                .unwrap()
                .dynamic
                .as_ref()
                .unwrap()
                .mode,
            0
        );
        b.dt = Fp::ONE;
        b.projectiles_tick();
        assert!(b.world.hp[target as usize] < Fp::from_int(10000));
        assert_eq!(
            b.tile_plans[index]
                .as_ref()
                .unwrap()
                .dynamic
                .as_ref()
                .unwrap()
                .mode,
            1
        );
    }
    #[test]
    // TEXT enemy_2037_sygirl attack "若目标不足，可攻击同一目标多次"
    fn main_target_cast_emits_total_three_and_five_instead_of_cartesian_product() {
        for (mode, n) in [("Fly", 3), ("Fly2", 5)] {
            let (mut b, owner, target, p) =
                field("enemy_2037_sygirl", &format!("Modes/{mode}/Body/Attack"));
            let second = spawn(&mut b, Side::Ally, 4.8, 2.5);
            spell(&mut b, owner, target, p.clone());
            b.play_time += p.duration;
            b.enemy_casting_tick(owner);
            assert_eq!(b.projectiles.len(), n);
            let mut counts = BTreeMap::new();
            for p in &b.projectiles {
                *counts.entry(p.trace).or_insert(0) += 1;
            }
            assert!(counts.contains_key(&target) && counts.contains_key(&second));
            assert_eq!(counts.values().sum::<usize>(), n);
        }
    }
    #[test]
    // TEXT enemy_1331_cbsisy FourDirAttack "不停止移动的四向攻击，造成法术伤害"
    fn cross_cast_emits_four_distinct_cardinal_projectiles_and_keeps_owner_position() {
        let (mut b, owner, target, p) =
            field("enemy_1331_cbsisy", "CommonAbility/FourDirAttackMove");
        let pos = b.world.pos[owner as usize];
        spell(&mut b, owner, target, p);
        assert_eq!(b.line_projectiles.len(), 4);
        let directions = b
            .line_projectiles
            .iter()
            .map(|p| p.dir)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(directions.len(), 4);
        assert_eq!(b.world.pos[owner as usize], pos);
        b.dt = Fp::ONE;
        b.line_projectiles_tick();
        assert!(b.world.hp[target as usize] < Fp::from_int(10000));
        assert_eq!(b.world.hp[owner as usize], Fp::from_int(10000));
    }
    #[test]
    // TEXT enemy_2080_skzlwy Charge "最多储存3颗，下次攻击将所有攻击能量一起发射；每颗降低物理与法术伤害"
    fn charge_timer_caps_resistance_consumes_all_and_cleans_on_departure() {
        let (mut b, owner, target, _) = field(
            "enemy_2080_skzlwy",
            "Modes/Default/Body/Talents/M0ChargeAttack",
        );
        b.special_charge_tick(owner);
        b.play_time += Fp::from_int(6);
        b.special_charge_tick(owner);
        b.deal_buff_damage(target, owner, Fp::from_int(100), DamageType::Physical);
        assert!((b.world.hp[owner as usize] - Fp::from_int(9930)).abs() < Fp::from_data(0.001));
        b.play_time += Fp::from_int(24);
        b.special_charge_tick(owner);
        assert_eq!(
            b.enemy_special_ranged_runtime
                .charges
                .values()
                .next()
                .unwrap()
                .0,
            3
        );
        b.special_charge_release(owner, target);
        assert_eq!(b.projectiles.len(), 3);
        assert_eq!(
            b.enemy_special_ranged_runtime
                .charges
                .values()
                .next()
                .unwrap()
                .0,
            0
        );
        let hp = b.world.hp[owner as usize];
        b.deal_buff_damage(target, owner, Fp::from_int(100), DamageType::Magical);
        assert!(
            (b.world.hp[owner as usize] - (hp - Fp::from_int(100))).abs() < Fp::from_data(0.001)
        );
        b.world.alive[owner as usize] = false;
        b.special_charge_tick(owner);
        assert!(b.enemy_special_ranged_runtime.charges.is_empty());
    }
    #[test]
    // TEXT enemy_10099_crvln_2 inside "处于摄影区域内攻击变为二连击，攻击附带神经损伤"
    fn multi_projectiles_accumulate_element_only_on_the_actual_hit() {
        let (mut b, owner, target, p) = field("enemy_10099_crvln_2", "Modes/Shooting/Body/Attack");
        spell(&mut b, owner, target, p.clone());
        b.play_time += p.duration;
        b.enemy_casting_tick(owner);
        assert_eq!(b.projectiles.len(), 2);
        assert_eq!(b.world.element[target as usize].bar[1], Fp::ZERO);
        b.dt = Fp::from_int(2);
        b.projectiles_tick();
        assert!(b.world.element[target as usize].bar[1] > Fp::ZERO);
        assert!(b.world.hp[target as usize] < Fp::from_int(10000));
    }
    #[test]
    // TEXT enemy_1517_xi CrossAttack "对最近目标释放十字型法术；额外对最远目标释放"
    fn reborn_cross_selects_nearest_and_farthest_without_hitting_the_middle_twice() {
        let (mut b, owner, target, p) =
            field("enemy_1517_xi", "Modes/Reborn/Body/Skills/CrossAttack");
        let middle = spawn(&mut b, Side::Ally, 5.5, 2.5);
        let far = spawn(&mut b, Side::Ally, 7.5, 2.5);
        let selected = b
            .find_selector_targets_rng(owner, owner, p.selector.as_ref().unwrap(), &[])
            .unwrap();
        assert_eq!(
            selected
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>(),
            [target, far].into_iter().collect()
        );
        assert!(!selected.contains(&middle));
        spell(&mut b, owner, target, p.clone());
        assert_eq!(b.projectiles.len(), 2);
        b.projectiles_tick();
        let expected = Fp::from_int(100).mul(p.damage.unwrap().1);
        assert!(
            (b.world.hp[target as usize] - (Fp::from_int(10000) - expected)).abs()
                < Fp::from_data(0.001)
        );
    }
    #[test]
    // TEXT enemy_10162_mnctpt attack "入戏状态下攻击发生大幅随机偏移"
    fn scatter_uses_seeded_battle_randomness_and_persists_a_real_endpoint() {
        let (mut b, owner, target, p) =
            field("enemy_10162_mnctpt", "Modes/Default/Body/Attack/Special");
        let before = b.rng_rolls;
        spell(&mut b, owner, target, p);
        assert!(b.rng_rolls >= before + 2);
        let super::super::projectile::Payload::EnemySpecial(flight) = &b.projectiles[0].payload
        else {
            panic!("real scatter flight")
        };
        assert_ne!(flight.goal, b.world.pos[target as usize]);
        assert!(
            crate::route::distance(flight.goal, b.world.pos[target as usize]) <= Fp::from_data(3.0)
        );
    }
    #[test]
    // TEXT enemy_1331_cbsisy FourDirAttackForRistar "会不断尝试推动身边的行星碎屑"
    fn debris_beams_use_the_actual_friendly_buff_selector() {
        let (mut b, owner, target, p) =
            field("enemy_1331_cbsisy", "CommonAbility/FourDirAttackForRistar");
        let debris = spawn(&mut b, Side::Enemy, 4.3, 2.5);
        let mut marker = crate::buff::BuffSpec::simple(
            "enemy_ristar_hit_counter",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        marker.native_ability_events_empty = true;
        marker.trigger_actions_known_empty = true;
        let spec = b.buffs.register(marker);
        b.add_buff(spec, debris, Some(debris));
        assert!(!p.blocks_movement());
        spell(&mut b, owner, target, p);
        b.dt = Fp::ONE;
        b.line_projectiles_tick();
        assert!(b.world.hp[debris as usize] < Fp::from_int(10000));
        assert_eq!(b.world.hp[target as usize], Fp::from_int(10000));
    }
    #[test]
    // TEXT enemy_2080_skzlwy M2ChargeAttack "下次攻击会将所有攻击能量一起发射；攻击造成凋亡损伤"
    fn normal_attack_event_releases_second_form_energy_with_apoptosis() {
        let (mut b, owner, target, _) =
            field("enemy_2080_skzlwy", "Modes/M2/Body/Talents/M2ChargeAttack");
        b.special_charge_tick(owner);
        b.play_time += Fp::from_int(18);
        b.special_charge_tick(owner);
        b.ability_cast_target_event(owner, target, Some(target));
        assert_eq!(b.projectiles.len(), 3);
        b.dt = Fp::ONE;
        b.projectiles_tick();
        assert!(b.world.element[target as usize].bar[4] > Fp::ZERO);
    }
    #[test]
    // TEXT enemy_1545_shpkg Ray.Burst "从上至下喷火产生洋红蒸汽；从右至左依次引爆，造成法术及灼燃损伤"
    fn ordinary_steam_skill_objects_reach_the_existing_column_and_burst_payloads() {
        let (mut b, owner, target, ray) =
            field("enemy_1545_shpkg", "Modes/Default/Body/Skills/Ray");
        b.act27_test_init();
        b.range_grids
            .insert("x-5".into(), data().range_grids("x-5").unwrap());
        spell(&mut b, owner, target, ray.clone());
        b.play_time += ray.duration;
        b.enemy_casting_tick(owner);
        assert_eq!(b.act27_test_cells().len(), b.level.height as usize);
        let burst = Arc::new(
            crate::enemy_casting_buff::compile_component(
                &b.level.enemies[0],
                "enemy_1545_shpkg/Modes/Default/Body/Skills/Burst",
            )
            .unwrap(),
        );
        spell(&mut b, owner, target, burst.clone());
        b.play_time = b.enemy_casting_held.casts[&(owner, usize::MAX - 20)].end_at;
        b.enemy_casting_tick(owner);
        b.act27_test_refresh();
        assert!(b.act27_test_cells().is_empty());
        assert!(b.world.hp[target as usize] < Fp::from_int(10000));
        assert!(
            b.world.element[target as usize].bar[3] > Fp::ZERO
                || b.world.element[target as usize].until[3] > b.play_time
        );
    }
}
#[derive(Clone, Debug)]
pub struct Flight {
    pub expires:Option<Fp>,
    pub plan: Arc<Plan>,
    pub goal: (Fp, Fp),
    pub fixed: Option<Fp>,
    pub cached: Option<Fp>,
}
impl<S: Sink> Battle<S> {
    pub(crate) fn special_charge_clear(&mut self, owner: Uid, path: Option<&str>) {
        let keys = self
            .enemy_special_ranged_runtime
            .charges
            .keys()
            .filter(|(u, p)| *u == owner && path.is_none_or(|want| want == p))
            .cloned()
            .collect::<Vec<_>>();
        for key in keys {
            if let Some((_, _, Some(id))) = self.enemy_special_ranged_runtime.charges.remove(&key) {
                self.remove_buff(id, "charge_detached");
            }
        }
    }
    pub(crate) fn special_charge_tick(&mut self, owner: Uid) {
        let Some(t) = self.comp_tpl(owner) else {
            return;
        };
        if !self
            .enemy_special_ranged_runtime
            .charge_indices
            .contains_key(&t)
        {
            let indices=(0..self.comp_n(t)).filter(|&i|matches!(&self.comp_ability(t,i).kind,crate::component::CKind::CastingComponent{plan}if plan.special.as_ref().is_some_and(|d|d.charge.is_some()))).collect();
            self.enemy_special_ranged_runtime
                .charge_indices
                .insert(t, indices);
        }
        let indices = self.enemy_special_ranged_runtime.charge_indices[&t].clone();
        if indices.is_empty() {
            return;
        }
        let plans = indices
            .into_iter()
            .filter(|&i| self.comp_active(owner, t, i))
            .filter_map(|i| {
                if let crate::component::CKind::CastingComponent { plan } =
                    &self.comp_ability(t, i).kind
                {
                    if plan.special.as_ref().is_some_and(|d| d.charge.is_some()) {
                        return Some(plan.clone());
                    }
                }
                None
            })
            .collect::<Vec<_>>();
        let stale = self
            .enemy_special_ranged_runtime
            .charges
            .keys()
            .filter(|(u, path)| {
                *u == owner
                    && (!self.world.alive[owner as usize] || !plans.iter().any(|p| p.path == *path))
            })
            .cloned()
            .collect::<Vec<_>>();
        for key in stale {
            if let Some((_, _, Some(id))) = self.enemy_special_ranged_runtime.charges.remove(&key) {
                self.remove_buff(id, "charge_mode_detached");
            }
        }
        if !self.world.alive[owner as usize] {
            return;
        }
        for plan in plans {
            let delivery = plan.special.as_ref().unwrap();
            let (max, period) = delivery.charge.unwrap();
            let key = (owner, plan.path.clone());
            let (old, mut at, mut held) = self
                .enemy_special_ranged_runtime
                .charges
                .remove(&key)
                .unwrap_or((0, self.play_time + period, None));
            let mut count = old;
            while self.play_time >= at {
                count = (count + 1).min(max);
                at += period;
            }
            if count != old {
                if let Some(id) = held.take() {
                    self.remove_buff(id, "charge_changed");
                }
                if let Some(cb) = count
                    .checked_sub(1)
                    .and_then(|i| delivery.resistance.get(i as usize))
                {
                    let spec = self.buffs.register(super::components::spec_of(
                        cb,
                        crate::buff::SourceKind::EnemyTalent,
                        &mut self.programs,
                    ));
                    held = self.add_buff(spec, owner, Some(owner));
                }
            }
            self.enemy_special_ranged_runtime
                .charges
                .insert(key, (count, at, held));
        }
    }
    pub(crate) fn special_charge_release(&mut self, owner: Uid, target: Uid) {
        if self.enemy_special_ranged_runtime.releasing {
            return;
        }
        let Some(t) = self.comp_tpl(owner) else {
            return;
        };
        let Some(indices) = self.enemy_special_ranged_runtime.charge_indices.get(&t) else {
            return;
        };
        if indices.is_empty() {
            return;
        }
        let indices = indices.clone();
        let plans = indices
            .into_iter()
            .filter(|&i| self.comp_active(owner, t, i))
            .filter_map(|i| {
                if let crate::component::CKind::CastingComponent { plan } =
                    &self.comp_ability(t, i).kind
                {
                    if plan.special.as_ref().is_some_and(|d| d.charge.is_some()) {
                        return Some(plan.clone());
                    }
                }
                None
            })
            .collect::<Vec<_>>();
        self.enemy_special_ranged_runtime.releasing = true;
        for plan in plans {
            let key = (owner, plan.path.clone());
            if let Some((count, at, held)) = self.enemy_special_ranged_runtime.charges.remove(&key)
            {
                if let Some(id) = held {
                    self.remove_buff(id, "charge_released");
                }
                self.enemy_special_ranged_runtime
                    .charges
                    .insert(key, (0, at, None));
                for _ in 0..count {
                    if let Err(why) = self.special_ranged_launch(owner, target, &plan) {
                        self.refuse(crate::backend::Mech::Component, why);
                        break;
                    }
                }
            }
        }
        self.enemy_special_ranged_runtime.releasing = false;
    }
    pub(crate) fn special_ranged_launch(
        &mut self,
        owner: Uid,
        target: Uid,
        plan: &Plan,
    ) -> Result<(), String> {
        let delivery = plan
            .special
            .as_ref()
            .ok_or("special ranged delivery missing")?;
        let key = plan
            .projectile
            .as_ref()
            .ok_or("special ranged projectile key missing")?;
        if let Some(payload)=&delivery.payload {
            self.payload_launch(owner,target,payload.clone(),super::enemy_projectile_payload_hosts::Content::Ability(Arc::new(plan.clone())));
            return Ok(());
        }
        if delivery.cross {
            let mut directions = vec![(1., 0.), (-1., 0.), (0., 1.), (0., -1.)];
            if delivery.eight {
                let d = std::f64::consts::FRAC_1_SQRT_2;
                directions.extend([(d, d), (-d, d), (d, -d), (-d, -d)]);
            }
            let (dtype, scale) = plan.damage.ok_or("cross damage missing")?;
            for (x, y) in directions {
                let id = self.spawn_line_projectile(super::projectile::LineProjectile {
                    id: 0,
                    key: key.clone(),
                    source: owner,
                    pos: self.world.pos[owner as usize],
                    dir: (Fp::from_data(x), Fp::from_data(y)),
                    speed: delivery.speed,
                    radius: crate::prefab::get()
                        .projectiles
                        .get(key)
                        .and_then(|p| p.radius)
                        .map(Fp::from_data)
                        .ok_or("cross collider missing")?,
                    remaining: delivery.length,
                    atk: super::projectile::PacketAtk::Live { scale },
                    dtype,
                    side: 2,
                    category: 1,
                    motion: 3,
                });
                if let Some(filter) = &delivery.line_filter {
                    self.enemy_special_ranged_runtime
                        .lines
                        .insert(id, filter.clone());
                }
            }
            return Ok(());
        }
        let mut goal = self.world.pos[target as usize];
        if delivery.offset > Fp::ZERO {
            // Text specifies random scatter, not its distribution. Assumption:
            // uniform polar angle and area, using this battle's seeded stream.
            let angle = self.rng.next_f64() * std::f64::consts::TAU;
            let radius = self.rng.next_f64().sqrt() * delivery.offset.to_f64();
            self.rng_rolls += 2;
            goal.0 += Fp::from_data(angle.cos() * radius);
            goal.1 += Fp::from_data(angle.sin() * radius);
        }
        let spec = Arc::new(crate::nodes::ProjSpec {
            key: key.clone(),
            speed: delivery.speed,
            area: None,
            actions: vec![],
            reached_actions: vec![],
            hits: None,
        });
        let fixed = delivery.flight_time.map(|time| self.play_time + time);
        self.spawn_projectile(
            spec,
            Some(owner),
            target,
            if delivery.speed==Fp::ZERO && delivery.flight_time.is_some(){goal}else{self.world.pos[owner as usize]},
            super::projectile::Payload::EnemySpecial(Flight {
                expires:delivery.lifetime.map(|time|self.play_time+time),
                plan: Arc::new(plan.clone()),
                goal,
                fixed,
                cached: plan
                    .cached_atk
                    .then_some(self.world.stats[owner as usize].atk),
            }),
        );
        Ok(())
    }
    pub(super) fn special_ranged_line_step(&mut self, index: usize) -> Option<bool> {
        let p = &self.line_projectiles[index];
        let (side, buff) = self.enemy_special_ranged_runtime.lines.get(&p.id)?.clone();
        let mut p = p.clone();
        let step = p.speed.mul(self.dt).min(p.remaining);
        let target = self
            .world
            .registered_units
            .iter()
            .copied()
            .filter(|&t| {
                t != p.source
                    && self.world.alive[t as usize]
                    && self.target_side_matches(p.source, t, side)
                    && (buff.is_empty() || self.buffs.contains_enabled(t, &buff, None))
            })
            .filter_map(|t| {
                super::projectile::segment_hit(
                    p.pos,
                    p.dir,
                    step,
                    self.world.pos[t as usize],
                    p.radius,
                )
                .map(|d| (d, t))
            })
            .min();
        let travelled = target.map_or(step, |(d, _)| d);
        p.pos = (
            p.pos.0 + p.dir.0.mul(travelled),
            p.pos.1 + p.dir.1.mul(travelled),
        );
        p.remaining -= travelled;
        if let Some((_, target)) = target {
            self.deal_normal_damage_ex(
                p.source,
                target,
                p.atk.resolve(self.world.stats[p.source as usize].atk),
                p.dtype,
                Fp::ZERO,
                Fp::ZERO,
                false,
            );
            self.comp_on_attack_hit_attachments(p.source, target);
        }
        if target.is_some() || p.remaining <= Fp::ZERO {
            self.line_reach(&p, if target.is_some() { 1 } else { 0 }, "reached");
            self.line_projectiles.remove(index);
            self.enemy_special_ranged_runtime.lines.remove(&p.id);
            self.ability_group_projectile_finished(p.id);
            Some(true)
        } else {
            self.line_projectiles[index] = p;
            Some(false)
        }
    }
    pub(super) fn special_ranged_step(&mut self, index: usize) -> Option<bool> {
        let super::projectile::Payload::EnemySpecial(flight) = &self.projectiles[index].payload
        else {
            return None;
        };
        let mut p = self.projectiles[index].clone();
        let flight = flight.clone();
        let delivery = flight.plan.special.as_ref().expect("compiled delivery");
        if flight.expires.is_some_and(|at|self.play_time>=at){
            self.projectiles.remove(index);self.enemy_projectile_reach_event(&p,0);self.ability_group_projectile_finished(p.id);return Some(true);
        }
        let goal = if delivery.contact&&self.world.alive[p.trace as usize] || delivery.offset == Fp::ZERO
            && delivery.radius.is_none()
            && delivery.grid.is_none()
        {
            self.world.pos[p.trace as usize]
        } else {
            flight.goal
        };
        let distance = crate::route::distance(p.pos, goal);
        let step = p.spec.speed.mul(self.dt);
        let reached = flight
            .fixed
            .map_or(distance <= step, |at| self.play_time >= at);
        if delivery.contact {
            let ratio=if distance>Fp::ZERO{step.min(distance).div(distance)}else{Fp::ZERO};
            let end=(p.pos.0+(goal.0-p.pos.0).mul(ratio),p.pos.1+(goal.1-p.pos.1).mul(ratio));
            let owner=p.source.expect("ordinary contact source");
            if let Some(target)=self.target_range_first_contact(owner,p.pos,end,delivery.radius.expect("contact collider"),delivery.splash_filter.expect("contact filter")) {
                p.trace=target;p.pos=self.world.pos[target as usize];self.projectiles.remove(index);
                self.special_ranged_reach(&p,&flight);self.ability_group_projectile_finished(p.id);return Some(true);
            }
            if reached {self.projectiles.remove(index);self.enemy_projectile_reach_event(&p,0);self.ability_group_projectile_finished(p.id);return Some(true);}
        }
        if !reached {
            if distance > Fp::ZERO {
                let ratio = step.min(distance).div(distance);
                p.pos = (
                    p.pos.0 + (goal.0 - p.pos.0).mul(ratio),
                    p.pos.1 + (goal.1 - p.pos.1).mul(ratio),
                );
            }
            self.projectiles[index] = p;
            return Some(false);
        }
        p.pos = goal;
        self.projectiles.remove(index);
        self.special_ranged_reach(&p, &flight);
        self.ability_group_projectile_finished(p.id);
        Some(true)
    }
    fn special_ranged_reach(&mut self, p: &super::projectile::Projectile, flight: &Flight) {
        let Some(owner) = p.source else {
            return;
        };
        let plan = &flight.plan;
        let delivery = plan.special.as_ref().expect("compiled special delivery");
        let root = World::cell_of(p.pos);
        let mut targets =
            if delivery.splash && (delivery.radius.is_some() || delivery.grid.is_some()) {
                self.world
                    .registered_units
                    .iter()
                    .copied()
                    .filter(|&t| {
                        let u = t as usize;
                        let cell = World::cell_of(self.world.pos[u]);
                        self.world.alive[u]
                            && delivery.splash_filter.map_or_else(||self.target_side_matches(owner,t,2)
                                && self.world.unit_meta[u].category&1!=0 && self.world.abnormal[u]&crate::buff::ABN_TARGET_FREE_SET==0,
                                |filter|self.passes(owner,t,filter))
                            && delivery.radius.is_none_or(|r| {
                                crate::route::distance(p.pos, self.world.pos[u]) <= r
                            })
                            && delivery.grid.as_ref().is_none_or(|g| {
                                g.contains(&(cell.row - root.row, cell.col - root.col))
                                    || g.contains(&(cell.col - root.col, cell.row - root.row))
                            })
                    })
                    .collect::<Vec<_>>()
            } else {
                vec![p.trace]
            };
        targets.sort_unstable();
        targets.dedup();
        self.enemy_projectile_reach_event(p, targets.len() as u32);
        for target in targets {
            if !self.world.alive[target as usize] {
                continue;
            }
            for id in self.casting_specs(owner, &plan.path, 0, &plan.active) {
                self.add_buff(id, target, Some(owner));
            }
            if delivery.attachments {
                self.comp_on_attack_hit_attachments(owner, target);
            }
            if let Some((dtype, scale)) = plan.damage {
                let atk = flight
                    .cached
                    .unwrap_or(self.world.stats[owner as usize].atk);
                let applied = self.node_damage(super::damage::NodePacket {
                    src: Some(owner),
                    at: target,
                    dst: target,
                    atk: atk.mul(scale),
                    dtype,
                    attack_type: Some(delivery.attack_type),
                    calc: true,
                    skip: false,
                    unhurtable: true,
                    ignore_for_sp: false,
                });
                if applied {
                    if let Some((kind, ratio, _)) = plan.element {
                        self.element_add(owner, target, kind, atk.mul(ratio), ratio);
                    }
                }
            }
        }
        if !delivery.tile_actions.is_empty() {
            let cells = delivery.grid.as_ref().expect("tile action footprint");
            let mut tiles = std::collections::BTreeSet::new();
            for &(r, c) in cells {
                tiles.insert((root.row + r, root.col + c));
                if cells.len() > 1 {
                    tiles.insert((root.row + c, root.col + r));
                }
            }
            for (row, col) in tiles {
                let cell = crate::data::Cell { row, col };
                let Some(tile) = self.level.tile(cell) else {
                    continue;
                };
                if crate::tiles::asset(&tile.key)
                    .is_none_or(|a| a.class != "ReedTile" && !a.class.contains("DynamicBuff"))
                {
                    continue;
                }
                let cx = super::nodes::Ctx {
                    source: Some(owner),
                    target: Some(p.trace),
                    main_target: Some(p.trace),
                    tile: Some(cell),
                    projectile: Some((Some(owner), Some(p.trace))),
                    ..Default::default()
                };
                self.run_list(&cx, &delivery.tile_actions);
            }
        }
    }
}
