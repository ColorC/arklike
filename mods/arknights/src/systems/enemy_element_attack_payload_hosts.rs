//! [STUB AbstractAnimatedAbility.NewElementDamageNode] The ordinary attack
//! carries one injury packet per real hit, including splash recipients.
use crate::{
    battle::Battle, enemy_element_attack_payload_hosts::Hit, event::Sink, fp::Fp, world::Uid,
};

impl<S: Sink> Battle<S> {
    pub(crate) fn casting_element_payload(
        &self,
        owner: Uid,
        plan: &crate::enemy_casting_buff::Plan,
    ) -> Option<(u8, Fp, crate::damage_context::SourceAttackType)> {
        plan.element.map(|(kind, ratio, attack)| {
            (
                kind,
                self.casting_element_ratio(owner, &plan.prefab_key, ratio),
                attack,
            )
        })
    }
    pub(crate) fn enemy_element_attack_payload(&self, owner: Uid, combat: bool) -> Option<Hit> {
        let enemy = self.world.enemy[owner as usize]?;
        let template = &self.level.enemies[enemy.template as usize];
        let slot = self
            .enemy_cast_receiver(owner, self.world.esm[owner as usize].cast_mode, combat)
            .or_else(|| self.sm_cast_slot(owner, combat))?;
        let plan = template
            .comp
            .attack_elements
            .get(&(self.world.esm[owner as usize].cast_mode, slot.path.clone()))?;
        let ratio = if plan.silenceable
            && self.world.abnormal[owner as usize] & crate::buff::ABN_SILENCED != 0
        {
            plan.default_ratio
        } else {
            self.casting_element_ratio(owner, &plan.alias, plan.ratio)
        };
        (ratio > Fp::ZERO).then(|| Hit {
            element: plan.element,
            ratio,
            cached_atk: plan.cached.then_some(self.world.stats[owner as usize].atk),
        })
    }

    pub(crate) fn enemy_element_attack_hit(&mut self, source: Uid, target: Uid, hit: Hit) {
        if !self.world.alive[target as usize] || !self.target_side_matches(source, target, 2) {
            return;
        }
        let atk = hit
            .cached_atk
            .unwrap_or(self.world.stats[source as usize].atk);
        let amount = crate::systems::element::element_formula(atk.mul(hit.ratio), Fp::ZERO);
        self.element_add(source, target, hit.element, amount, hit.ratio);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        data::DamageType,
        data::GameData,
        event::{NullSink, Side},
        snapshot::Snapshot,
        systems::combat::EnemyProj,
        world::EnemyComp,
    };
    type B = Battle<NullSink>;
    fn data() -> &'static GameData {
        static D: std::sync::OnceLock<GameData> = std::sync::OnceLock::new();
        D.get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap())
    }
    fn spawn(b: &mut B, side: Side, x: f64, y: f64) -> Uid {
        let mut a = [Fp::ZERO; N_ATTR];
        for (key, value) in [
            (Attr::MaxHp, 10000),
            (Attr::Atk, 100),
            (Attr::AttackSpeed, 100),
            (Attr::BaseAttackTime, 1),
        ] {
            a[key.idx()] = Fp::from_int(value);
        }
        let uid = b.world.spawn(
            side,
            1,
            (Fp::from_data(x), Fp::from_data(y)),
            AttrSet::new(a),
        );
        b.buffs.ensure_owner(uid);
        uid
    }
    fn scene(enemy: &str) -> (B, Uid) {
        let scope: serde_json::Value = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/text_enemy_element_attack_payload_hosts_members.json"
        ))
        .unwrap();
        let level = scope["candidate_consumers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["enemy"] == enemy)
            .unwrap()["level"]
            .as_str()
            .unwrap();
        scene_in(level, enemy)
    }
    fn scene_in(level: &str, enemy: &str) -> (B, Uid) {
        let mut snap = Snapshot::from_json(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        snap.level_id = level.into();
        snap.deploy_script.clear();
        snap.skill_script.clear();
        let mut b = Battle::new(data(), &snap, NullSink, false).unwrap();
        b.sched.done = true;
        b.refused.clear();
        let ti = b
            .level
            .enemies
            .iter()
            .position(|t| t.prefab == enemy)
            .unwrap();
        let owner = spawn(&mut b, Side::Enemy, 2., 2.);
        b.world.enemy[owner as usize] = Some(EnemyComp {
            template: ti as u16,
            block_cost: 1,
            apply_way: 1,
            range_radius: Fp::from_int(3),
            life_point_reduce: 0,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        let n = b.level.enemies[ti].comp.abilities.len();
        b.world.comp[owner as usize] = Some(crate::systems::components::CompState {
            mode_known: true,
            mode_present: true,
            on: vec![true; n],
            latched: vec![false; n],
            native_hp: (0..n).map(|_| Some(Default::default())).collect(),
            physics_attached: vec![false; n],
            aura_timers: vec![None; n],
            restore_at: vec![None; n],
            cast_run: vec![false; n],
            toggle_attached: vec![true; n],
            ..Default::default()
        });
        b.world.attack[owner as usize] = Some(crate::world::Attack {
            timer: crate::world::PeriodicTimer {
                period: Fp::ONE,
                remaining: Fp::from_int(10000),
            },
            damage_type: DamageType::Physical,
            penetrate_ratio: Fp::ZERO,
            penetrate_fixed: Fp::ZERO,
        });
        b.live_enemies.push(owner);
        (b, owner)
    }
    fn set_mode(b: &mut B, owner: Uid, mode: u8) {
        b.world.comp[owner as usize].as_mut().unwrap().mode = mode;
        b.world.esm[owner as usize].cast_mode = mode;
    }
    fn close(a: Fp, b: Fp) {
        assert!((a - b).abs() < Fp::from_data(0.001), "{a:?} != {b:?}");
    }
    #[test]
    fn ordinary_element_inputs_cover_the_native_mode_class_census() {
        let inputs: serde_json::Value = serde_json::from_str(crate::rule_data_str!("enemy_element_mode_inputs.json")).unwrap();
        assert_eq!(inputs["enemies"].as_object().unwrap().len(), 104);
        assert_eq!(inputs["census"].as_array().unwrap().len(), 140);
        for row in inputs["census"].as_array().unwrap() {
            let key = row["enemy"].as_str().unwrap();
            let prefab = crate::enemy_casting_buff::with_fields(
                crate::prefab::get().enemy(key).unwrap(), key).unwrap();
            let attack = prefab.comps.iter().find(|c|
                c.path == row["path"].as_str().unwrap()
                    && c.class == row["class"].as_str().unwrap()).unwrap();
            assert_eq!(attack.opts["_elementDamageType"], row["element"], "{key}");
            assert!(attack.opts["_epDamageRatio"].as_f64().is_some(), "{key}");
            assert!(attack.opts["_metadata"]["blackboardPrefix"].is_string(), "{key}");
        }
    }
    #[test]
    // TEXT ElementAttack EpDamage.attack@ep_damage_ratio "持续损失生命":
    // the passive description does not disable the native melee injury.
    fn passive_wording_does_not_drop_the_ordinary_melee_element_packet() {
        let (mut b, owner) = scene_in("Obt/Roguelike/RO2/level_rogue2_2-4", "enemy_2024_synut");
        let ti = b.world.enemy[owner as usize].unwrap().template as usize;
        let template = &b.level.enemies[ti];
        assert!(!template.talent_refused.iter().any(|k| k.contains("ep_damage_ratio")), "{:?}", template.talent_refused);
        let ratio = Fp::from_data(template.talent_bb.iter().find(|(k, _, _)|
            k.eq_ignore_ascii_case("EpDamage.attack@ep_damage_ratio")).unwrap().1);
        assert!(!template.talents.iter().any(|t| matches!(t, crate::systems::talent::TalentImpl::ElementOnAttack { .. })));
        let target = spawn(&mut b, Side::Ally, 2.1, 2.);
        let hit = b.enemy_element_attack_payload(owner, true).unwrap();
        assert_eq!((hit.element, hit.ratio), (2, ratio));
        b.enemy_strike(owner, target, 0, false, DamageType::Physical, EnemyProj::Key(None), true);
        close(b.world.element[target as usize].bar[2], Fp::from_int(100).mul(ratio));
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
    #[test]
    // TEXT ElementAttack attack@ep_damage_ratio "攻击额外造成元素损伤"
    fn ordinary_melee_per_object_injury_is_once_and_uses_live_atk() {
        for (enemy, element, mode) in [
            ("enemy_1148_dssbr", 1, 0),
            ("enemy_1229_darmy", 4, 0),
            ("enemy_2009_csaudc", 1, 0),
            ("enemy_10043_sailor", 2, 1),
            ("enemy_10033_cnvbsk", 3, 1),
            ("enemy_2137_shsdgo", 5, 0),
        ] {
            let (mut b, o) = scene(enemy);
            set_mode(&mut b, o, mode);
            let t = spawn(&mut b, Side::Ally, 2.1, 2.);
            let hit = b.enemy_element_attack_payload(o, true).unwrap();
            assert_eq!(hit.element, element);
            b.enemy_strike(
                o,
                t,
                0,
                false,
                DamageType::Physical,
                EnemyProj::Key(None),
                true,
            );
            close(
                b.world.element[t as usize].bar[element as usize],
                Fp::from_int(100).mul(hit.ratio),
            );
            assert!(b.world.hp[t as usize] < Fp::from_int(10000));
            b.world.stats[o as usize].atk = Fp::from_int(200);
            b.enemy_strike(
                o,
                t,
                0,
                false,
                DamageType::Physical,
                EnemyProj::Key(None),
                true,
            );
            close(
                b.world.element[t as usize].bar[element as usize],
                Fp::from_int(300).mul(hit.ratio),
            );
            assert!(b.refused.is_empty(), "{enemy}: {:?}", b.refused);
        }
    }
    #[test]
    // TEXT Talent attack@ep_damage_ratio "模式生效时攻击额外造成元素损伤"
    fn mode_projection_silence_immunity_wrong_side_and_dead_target() {
        let (mut b, o) = scene("enemy_10043_sailor");
        assert!(b.enemy_element_attack_payload(o, true).is_none());
        set_mode(&mut b, o, 1);
        let hit = b.enemy_element_attack_payload(o, true).unwrap();
        let a = spawn(&mut b, Side::Ally, 2.1, 2.);
        let wrong = spawn(&mut b, Side::Enemy, 2.2, 2.);
        b.enemy_element_attack_hit(o, wrong, hit);
        assert_eq!(b.world.element[wrong as usize].bar[2], Fp::ZERO);
        b.world.abnormal[a as usize] |= crate::buff::ABN_ELEMENT_FREE_ALL;
        b.enemy_strike(
            o,
            a,
            0,
            false,
            DamageType::Physical,
            EnemyProj::Key(None),
            true,
        );
        assert_eq!(b.world.element[a as usize].bar[2], Fp::ZERO);
        b.world.abnormal[a as usize] = crate::buff::ABN_INVINCIBLE;
        b.enemy_strike(
            o,
            a,
            0,
            false,
            DamageType::Physical,
            EnemyProj::Key(None),
            true,
        );
        assert_eq!(b.world.element[a as usize].bar[2], Fp::ZERO);
        b.world.abnormal[a as usize] = 0;
        b.world.alive[a as usize] = false;
        b.enemy_element_attack_hit(o, a, hit);
        assert_eq!(b.world.element[a as usize].bar[2], Fp::ZERO);
        let ti = b.world.enemy[o as usize].unwrap().template as usize;
        b.level.enemies[ti]
            .comp
            .attack_elements
            .values_mut()
            .for_each(|p| {
                p.silenceable = true;
                p.default_ratio = Fp::ZERO;
            });
        b.world.abnormal[o as usize] |= crate::buff::ABN_SILENCED;
        assert!(b.enemy_element_attack_payload(o, true).is_none());
        b.world.abnormal[o as usize] = 0;
        assert!(b.enemy_element_attack_payload(o, true).is_some());
        set_mode(&mut b, o, 0);
        assert!(b.enemy_element_attack_payload(o, true).is_none());
    }
    #[test]
    // TEXT RangedAttack attack@ep_damage_ratio "攻击附带神经损伤"
    fn projectile_keeps_launch_ratio_and_loses_departed_target() {
        let (mut b, o) = scene("enemy_10098_crhro_2");
        let t = spawn(&mut b, Side::Ally, 2.2, 2.);
        let hit = b.enemy_element_attack_payload(o, false).unwrap();
        b.enemy_strike(
            o,
            t,
            0,
            false,
            DamageType::Physical,
            EnemyProj::Key(Some("projectile_enemy_crhro")),
            false,
        );
        assert_eq!(b.world.element[t as usize].bar[1], Fp::ZERO);
        b.enemy_casting_held
            .attack_element
            .insert((o, "attack".into()), Fp::ONE);
        set_mode(&mut b, o, 1);
        for _ in 0..60 {
            b.projectiles_tick();
        }
        close(
            b.world.element[t as usize].bar[1],
            Fp::from_int(100).mul(hit.ratio),
        );
        let gone = spawn(&mut b, Side::Ally, 2.2, 2.);
        b.enemy_strike(
            o,
            gone,
            0,
            false,
            DamageType::Physical,
            EnemyProj::Key(Some("projectile_enemy_crhro")),
            false,
        );
        b.world.alive[gone as usize] = false;
        for _ in 0..60 {
            b.projectiles_tick();
        }
        assert_eq!(b.world.element[gone as usize].bar[1], Fp::ZERO);
        assert!(b.projectiles.is_empty());
    }
    #[test]
    // TEXT RangedAttack epdamage.attack@ep_damage_ratio "攻击额外造成神经损伤"
    fn ordinary_projectile_area_payload_delivers_to_each_valid_recipient() {
        let (mut b, o) = scene("enemy_1150_dsjely");
        let a = spawn(&mut b, Side::Ally, 2.1, 2.);
        let c = spawn(&mut b, Side::Ally, 2.2, 2.);
        let far = spawn(&mut b, Side::Ally, 8., 2.);
        let wrong = spawn(&mut b, Side::Enemy, 2.2, 2.);
        b.live_ops.extend([a, c, far]);
        b.live_enemies.push(wrong);
        let hit = b.enemy_element_attack_payload(o, false).unwrap();
        // A controlled ordinary area projectile tests the shared contact path;
        // the actual jelly projectile is a trace projectile, not splash.
        b.proj_specs.insert(
            "text_element_area".into(),
            Some(std::sync::Arc::new(crate::nodes::ProjSpec {
                key: "text_element_area".into(),
                speed: Fp::from_int(10),
                area: Some((
                    Fp::ONE,
                    crate::component::TargetFilter {
                        same_side: false,
                        side_any: false,
                        motion: 3,
                        category: 1,
                        tf: true,
                        atf: true,
                     selective: None, },
                )),
                actions: vec![],
                reached_actions: vec![],
                hits: None,
            })),
        );
        b.enemy_strike(
            o,
            a,
            0,
            false,
            DamageType::Physical,
            EnemyProj::Key(Some("text_element_area")),
            false,
        );
        for _ in 0..90 {
            b.projectiles_tick();
        }
        close(
            b.world.element[a as usize].bar[1],
            Fp::from_int(100).mul(hit.ratio),
        );
        close(
            b.world.element[c as usize].bar[1],
            Fp::from_int(100).mul(hit.ratio),
        );
        assert_eq!(b.world.element[far as usize].bar[1], Fp::ZERO);
        assert_eq!(b.world.element[wrong as usize].bar[1], Fp::ZERO);
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
    #[test]
    // TEXT AuraAbility aura2.atk_scale "持续对周围造成法术伤害"
    // TEXT AuraAbility aura2.ep_damage_ratio "持续对周围造成灼燃损伤"
    // TEXT AuraAbility aura2.range_radius "失去隐匿时攻击范围扩大"
    fn aura_contacts_tick_at_asset_interval_expand_on_invisibility_loss_and_cleanup() {
        use crate::buff::{BuffSpec, SourceKind};
        use crate::component::{CKind, CRange};
        let (mut b, o) = scene("enemy_10035_cnvdnc_2");
        let ti = b.world.enemy[o as usize].unwrap().template as usize;
        b.dt = Fp::from_data(0.25);
        let aura = |b: &B, suffix: &str| {
            b.level.enemies[ti]
                .comp
                .abilities
                .iter()
                .position(|a| a.path.ends_with(suffix) && matches!(a.kind, CKind::Aura { .. }))
                .unwrap()
        };
        let small = aura(&b, "/aura");
        let large = aura(&b, "/aura2");
        let radius = |b: &B, i: usize| match b.level.enemies[ti].comp.abilities[i].kind {
            CKind::Aura {
                range: CRange::Circle(r),
                ..
            } => r,
            _ => panic!("literal circle range missing"),
        };
        let r0 = radius(&b, small);
        let r1 = radius(&b, large);
        assert!(r1 > r0);
        let near = spawn(&mut b, Side::Ally, 2.1, 2.);
        let edge = spawn(&mut b, Side::Ally, 2. + r1.to_f64(), 2.);
        let outside = spawn(&mut b, Side::Ally, 2. + r1.to_f64() + 0.01, 2.);
        let wrong = spawn(&mut b, Side::Enemy, 2.1, 2.);
        b.live_ops.extend([near, edge, outside]);
        b.live_enemies.push(wrong);
        let mode = b.level.enemies[ti]
            .comp
            .abilities
            .iter()
            .position(|a| a.path.ends_with("/mode") && matches!(a.kind, CKind::Passive { .. }))
            .unwrap();
        let mut invisible =
            BuffSpec::simple("text_invisible", SourceKind::EnemyTalent, None, vec![]);
        invisible.abnormal = crate::buff::ABN_INVISIBLE;
        let spec = b.buffs.register(invisible);
        let invis = b.add_buff(spec, o, Some(o)).unwrap();
        b.comp_attach(o, ti, mode);
        b.comp_attach(o, ti, small);
        fn contact(b: &mut B, o: Uid, ti: usize, i: usize) {
            let CKind::Aura {
                range,
                filter,
                exclude_self,
                prof_mask,
                rarity_mask,
                ..
            } = b.level.enemies[ti].comp.abilities[i].kind
            else {
                panic!()
            };
            b.comp_aura(
                o,
                ti,
                i,
                range,
                filter,
                exclude_self,
                (prof_mask, rarity_mask),
            );
        }
        contact(&mut b, o, ti, small);
        assert!(!b.buffs.contains_enabled(edge, "enemy_cnvdnc[ep]", Some(o)));
        b.remove_buff(invis, "text_lost_invisible");
        assert_eq!(b.world.comp[o as usize].as_ref().unwrap().mode, 1);
        contact(&mut b, o, ti, large);
        let vals = &b.level.enemies[ti].talent_bb;
        let value = |key: &str| Fp::from_data(vals.iter().find(|(k, _, _)| k == key).unwrap().1);
        let damage = Fp::from_int(100).mul(value("aura2.atk_scale"));
        let injury = Fp::from_int(100).mul(value("aura2.ep_damage_ratio"));
        for _ in 0..3 {
            b.play_time += b.dt;
            for t in [near, edge, outside, wrong] {
                b.tick_buffs(t);
            }
        }
        assert_eq!(b.world.hp[edge as usize], Fp::from_int(10000));
        b.play_time += b.dt;
        for t in [near, edge, outside, wrong] {
            b.tick_buffs(t);
        }
        close(b.world.hp[edge as usize], Fp::from_int(10000) - damage);
        close(b.world.element[edge as usize].bar[3], injury);
        close(b.world.element[near as usize].bar[3], injury);
        assert_eq!(b.world.hp[outside as usize], Fp::from_int(10000));
        assert_eq!(b.world.element[wrong as usize].bar[3], Fp::ZERO);
        b.world.pos[edge as usize] = (Fp::from_int(20), Fp::from_int(20));
        contact(&mut b, o, ti, large);
        let before = b.world.hp[edge as usize];
        for _ in 0..4 {
            b.play_time += b.dt;
            b.tick_buffs(edge);
        }
        assert_eq!(b.world.hp[edge as usize], before);
        b.comp_detach(o, large);
        assert!(!b.buffs.contains_enabled(near, "enemy_cnvdnc[ep]", Some(o)));
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
    #[test]
    // TEXT UpdateAttackElementDamageScale pow.attack@ep_damage_ratio_normal "首次攻击对目标和周围造成法术伤害和灼燃损伤"
    fn empowered_first_attack_really_transitions_to_normal_injury() {
        use crate::component::CKind;
        let (mut b, o) = scene("enemy_10067_ftsjc_2");
        let ti = b.world.enemy[o as usize].unwrap().template as usize;
        let passive = b.level.enemies[ti]
            .comp
            .abilities
            .iter()
            .position(|a| a.path.ends_with("/pow") && matches!(a.kind, CKind::Passive { .. }))
            .unwrap();
        b.comp_attach(o, ti, passive);
        let target = spawn(&mut b, Side::Ally, 2.1, 2.);
        let neighbor = spawn(&mut b, Side::Ally, 2.2, 2.);
        b.live_ops.extend([target, neighbor]);
        let path = "enemy_10067_ftsjc_2/Modes/Default/Body/Combat";
        let plan = std::sync::Arc::new(
            crate::enemy_casting_buff::compile_component(&b.level.enemies[ti], path).unwrap(),
        );
        let initial = plan.element.unwrap().1;
        assert!(b.casting_start_plan(o, usize::MAX, Some(target), plan.clone()));
        let mut settled = false;
        for _ in 0..180 {
            let before = b.world.stats[o as usize].atk;
            b.frame += 1;
            b.play_time += b.dt;
            b.enemy_casting_tick(o);
            if !settled && b.world.element[target as usize].bar[3] > Fp::ZERO {
                close(b.world.element[target as usize].bar[3], before.mul(initial));
                close(
                    b.world.element[neighbor as usize].bar[3],
                    before.mul(initial),
                );
                assert!(b.world.hp[neighbor as usize] < Fp::from_int(10000));
                settled = true;
            }
            b.tick_buffs(o);
            b.tick_buffs(target);
        }
        assert!(settled, "first attack never settled");
        let normal = Fp::from_data(
            b.level.enemies[ti]
                .talent_bb
                .iter()
                .find(|(k, _, _)| k == "pow.attack@ep_damage_ratio_normal")
                .unwrap()
                .1,
        );
        let actual = b.enemy_element_attack_payload(o, true).unwrap();
        assert_eq!(actual.ratio, normal);
        assert_ne!(initial, normal);
        assert!(!b
            .buffs
            .contains_enabled(o, "enemy_ftsjc[first_attack]", None));
        let second = spawn(&mut b, Side::Ally, 2.1, 2.);
        b.enemy_strike(
            o,
            second,
            0,
            false,
            DamageType::Magical,
            EnemyProj::Key(None),
            true,
        );
        close(
            b.world.element[second as usize].bar[3],
            b.world.stats[o as usize].atk.mul(normal),
        );
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
    #[test]
    // TEXT AbstractAnimatedAbility epdamage.attack@ep_damage_ratio "攻击额外造成神经损伤"
    fn invalid_element_or_ratio_refuses_the_attack_and_retains_its_operand() {
        let (b, o) = scene("enemy_1148_dssbr");
        let ti = b.world.enemy[o as usize].unwrap().template as usize;
        let mut template = b.level.enemies[ti].clone();
        let mut prefab = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy(&template.prefab).unwrap(),
            &template.prefab,
        )
        .unwrap();
        let attack = prefab
            .comps
            .iter_mut()
            .find(|c| c.class == "MeleeAttack")
            .unwrap();
        attack.opts.insert("_elementDamageType".into(), 99.into());
        let mut plan = crate::component::CompPlan::default();
        crate::enemy_element_attack_payload_hosts::prepare(&template, &prefab, &mut plan);
        assert!(!plan.refused_attacks.is_empty());
        assert!(plan.attack_elements.is_empty());
        assert!(plan.consumed_keys.is_empty());
        prefab
            .comps
            .iter_mut()
            .find(|c| c.class == "MeleeAttack")
            .unwrap()
            .opts
            .insert("_elementDamageType".into(), 1.into());
        template
            .talent_bb
            .iter_mut()
            .find(|(k, _, _)| k.eq_ignore_ascii_case("epdamage.attack@ep_damage_ratio"))
            .unwrap()
            .1 = -1.;
        let mut plan = crate::component::CompPlan::default();
        crate::enemy_element_attack_payload_hosts::prepare(&template, &prefab, &mut plan);
        assert!(!plan.refused_attacks.is_empty());
        assert!(plan.attack_elements.is_empty());
        assert!(plan.consumed_keys.is_empty());
        close(
            crate::systems::element::element_formula(Fp::from_int(100), Fp::from_int(50)),
            Fp::from_int(50),
        );
    }
}
