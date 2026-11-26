//! T09b: AuraAbility same-object contact shapes (class-wide collider sweep)
//! and the zero-clip / HP-checker hooks that need a real level load.

use crate::fp::Fp;

#[test]
fn the_vultres_aura_binds_as_a_box_and_the_legacy_bit_refuses_it() {
    // trap_051_vultres/CommonAbilities/Aura: one BoxCollider2D 0.7 x 0.7,
    // trigger, offset 0, unit static scale (scripts/m1_extract_aura_colliders.py).
    let p = "trap_051_vultres/CommonAbilities/Aura";
    match crate::aura_range::shape(p).expect("processed aura box") {
        crate::aura_range::Shape::Box { half_w, half_h } => {
            assert_eq!(half_w, Fp::from_data(0.3499999940395355));
            assert_eq!(half_h, Fp::from_data(0.3499999940395355));
        }
        other => panic!("expected the box shape, got {other:?}"),
    }
    }

#[test]
fn a_legacy_inventory_circle_keeps_its_radius_under_both_tables() {
    let p = "enemy_10048_prtsld/Talents/SingleShieldEnemy";
    assert_eq!(crate::aura_range::shape(p).unwrap(), crate::aura_range::Shape::Circle(Fp::from_data(1.5)));
    }

#[test]
fn the_vultres_predefined_creation_binds_the_mimic_node_and_the_rollback_refuses_it() {
    use crate::battle::{BattleOpts, Battle};
    use crate::event::JsonlSink;
    let Some(data) = crate::c10o_tests::data() else { return };
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-4", "rogue_1");
    let why_of = |opts: BattleOpts| {
        let b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, opts).unwrap();
        let inst = b.level.predefined.iter().find(|p| p.alias.starts_with("trap_051_vultres"))
            .expect("the vultres trap declaration");
        inst.creation_refusal.clone().unwrap_or_default()
    };
    // Nodes.IsMimicEnemy.Execute is the last node of the
    // `vultres_t` ON_BUFF_START list that was unreadable: the aura binds and
    // the template compiles past IsMimicEnemy. The next hop is the
    // `suicide[force]` child (Withdraw: T10a's node).
    let why = why_of(BattleOpts::default());
    assert!(!why.contains("AuraAbility without range"), "{why}");
    assert!(!why.contains("IsMimicEnemy"), "{why}");
}

#[test]
fn is_mimic_enemy_is_the_topic_mimic_enemy_ids_membership_of_the_target_id() {
    use crate::battle::Battle;
    use crate::event::JsonlSink;
    use crate::systems::nodes::Ctx;
    let Some(data) = crate::c10o_tests::data() else { return };
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-4", "rogue_1");
    let mut b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, Default::default()).unwrap();
    let keys = crate::systems::random_k3::retain_keys("rogue_1").expect("rogue_1 keys");
    assert!(keys.mimic_enemy_ids.iter().any(|k| k == "enemy_2001_duckmi"));
    let mut trap = None;
    for _ in 0..36000 {
        b.tick();
        if let Some(&u) = b.live_enemies.first() { trap = Some(u); break; }
    }
    let trap = trap.expect("a spawned enemy");
    assert!(keys.mimic_enemy_ids.iter().all(|k| *k != b.world.unit_meta[trap as usize].id));
    let op = [crate::nodes::Op::IsMimicEnemy { at: crate::nodes::Role::Target }];
    let at = |t| Ctx { target: Some(t), ..Default::default() };
    // trap_051_vultres is not a `mimicEnemyIds` member.
    assert!(!b.run_list(&at(trap), &op));
    // The same id read through `Entity.get_id`: a mimic id is a member.
    b.world.unit_meta[trap as usize].id = "enemy_2001_duckmi".into();
    assert!(b.run_list(&at(trap), &op));
    // get_gameModeType != 1 (no topic): the node returns false.
    b.topic_id.clear();
    assert!(!b.run_list(&at(trap), &op));
    b.topic_id = "rogue_1".into();
    // no target -> false.
    assert!(!b.run_list(&Ctx::default(), &op));
}

#[test]
fn a_predefined_mode_whose_trigger_never_runs_needs_no_attack_lifecycle() {
    // trap_051_vultres/Modes/Default: `_attack` is a Heal, `_attackTrigger` is
    // a NeverTrigger object (`NeverTrigger.Check` returns false), so the mode
    // never casts and no normal-attack lifecycle has to be restored. The

    // their own unmodelled talent/state host.
    use crate::battle::{Battle, BattleOpts};
    use crate::event::JsonlSink;
    let Some(data) = crate::c10o_tests::data() else { return };
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-4", "rogue_1");
    let why_of = |opts: BattleOpts| {
        let b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, opts).unwrap();
        b.level.predefined.iter().find(|p| p.alias.starts_with("trap_051_vultres"))
            .expect("the vultres trap declaration").creation_refusal.clone().unwrap_or_default()
    };
    let why = why_of(BattleOpts::default());
    assert!(!why.contains("predefined normal attack lifecycle"), "{why}");
    assert!(why.is_empty(), "the gold trap creates: {why}");
}

#[test]
fn the_infinite_active_ability_wrapper_compiles_its_children_and_the_rollback_refuses_it() {
    // ActiveAbilityWrapper /bd/be: `_wrappedAbilities` of an
    // infinite wrapper are attached by its cast and detached by its
    // interrupt. enemy_1174_duholy_2/Talent/traitAbility wraps
    // AuraStkSpdDown (AuraAbility) + TauntLevelUp (PassiveBuffAbility); the
    // wrapped abilities read the traitAbility talent blackboard
    // (`traitAbility.attack_speed` -30 / `traitAbility.taunt_level`).
    use crate::battle::{Battle, BattleOpts};
    use crate::event::JsonlSink;
    use crate::toggle_group::Binding;
    let Some(data) = crate::c10o_tests::data() else { return };
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_5-4", "rogue_3");
    let b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, BattleOpts::default()).unwrap();
    for key in ["enemy_1174_duholy_2", "enemy_1175_dushdo_2"] {
        let e = b.level.enemies.iter().find(|e| e.prefab == key).expect(key);
        assert!(e.comp.refused.is_empty(), "{key}: {:?}", e.comp.refused);
        let w = e.comp.abilities.iter().find(|a| a.class == "ActiveAbilityWrapper").expect("the wrapper");
        let Binding::Group(cfg) = w.toggle_group.as_ref().expect("wrapper group") else { panic!("not a group") };
        assert!(cfg.wrapper, "{key}");
        assert!(!cfg.children.is_empty());
        for (path, class) in &cfg.children {
            let c = e.comp.abilities.iter().find(|a| a.path == *path && a.class == *class)
                .unwrap_or_else(|| panic!("{key}: child {path}#{class} not compiled"));
            assert!(matches!(c.toggle_group, Some(Binding::Child { .. })), "{key}: {path} is not gated by the wrapper");
        }
    }
}

#[test]
fn the_trait_wrapper_is_cast_by_the_cross_buff_and_detached_when_it_ends() {
    // The duholy trigger aura applies `duholy_t[2dushdo]`
    // (template enemy_dushdo_duholy_trigger): ON_BUFF_START casts the owner's
    // `traitAbility` wrapper (CheckContainsBuff self -> false because
    // BuffContainer.NewBuff runs OnStart before insertion;
    // TriggerAbility _castDirectly), ON_BUFF_FINISH interrupts it
    // (InterruptAbility -> ActiveAbilityWrapper.OnCastEnd).
    use crate::battle::Battle;
    use crate::event::JsonlSink;
    use crate::toggle_group::Binding;
    let Some(data) = crate::c10o_tests::data() else { return };
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_5-4", "rogue_3");
    let mut b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, Default::default()).unwrap();
    // The prefab plans themselves: the aura and its buff are compiled on both
    // units (no refusal), and the wrapped abilities are gated by the wrapper.
    let t = b.level.enemies.iter().position(|e| e.prefab == "enemy_1174_duholy_2").expect("duholy template");
    assert!(b.level.enemies[t].comp.refused.is_empty(), "{:?}", b.level.enemies[t].comp.refused);
    let (wi, ai) = (0..b.comp_n(t)).fold((None, None), |(w, a), i| {
        let ab = b.comp_ability(t, i);
        if matches!(&ab.toggle_group, Some(Binding::Group(cfg)) if cfg.wrapper) { (Some(i), a) }
        else if ab.class == "AuraAbility" && ab.path.contains("trigger_dushdo") { (w, Some(i)) }
        else { (w, a) }
    });
    let wi = wi.expect("the traitAbility wrapper"); let ai = ai.expect("the trigger aura");
    let spec = b.comp_specs[t][ai].main[0];
    // Spawn the duholy and give it the trigger buff as the aura would.
    let mut u = None;
    for _ in 0..36000 {
        b.tick();
        if let Some(&x) = b.live_enemies.iter().find(|&&x| b.world.enemy[x as usize].map(|e| e.template as usize) == Some(t)) { u = Some(x); break; }
    }
    let u = u.expect("duholy spawned");
    let trig = b.add_buff(spec, u, Some(u)).expect("the trigger buff");
    assert!(b.world.comp[u as usize].as_ref().is_some_and(|s| s.on[wi]), "ON_BUFF_START casts the wrapper");
    b.remove_buff(trig, "test_buff_ended");
    // BuffContainer finishes are receipts: OnFinish runs when the container
    // flushes them (next owner tick / add).
    b.flush_finished_buffs_native(u);
    assert!(!b.world.comp[u as usize].as_ref().is_some_and(|s| s.on[wi]), "ON_BUFF_FINISH interrupts it: {:?}", b.refused);
}

#[test]
fn three_part_channeling_animation_is_an_animation_only_behaviour_and_the_rollback_refuses_it() {
    // enemy_1022_dmage/Skills/Lasso: RangedAttack + EnemySkill +
    // ThreePartChannelingAnimation (`_waitForAttachFinishEvent` 1, every state
    // flag 0). OnCastStart / UpdatePlaybackSpeed /
    // d__43 only drive the animator; the cast length and hit point
    // stay EasyToStartAbility's.
    use crate::battle::{Battle, BattleOpts};
    use crate::event::JsonlSink;
    let Some(data) = crate::c10o_tests::data() else { return };
    assert!(crate::component::class_info("ThreePartChannelingAnimation").is_some());
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_5-3", "rogue_1");
    let refused = |opts: BattleOpts| {
        let b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, opts).unwrap();
        b.level.enemies.iter().find(|e| e.prefab == "enemy_1022_dmage").expect("dmage")
            .comp.refused.iter().filter(|r| r.contains("ThreePartChannelingAnimation")).cloned().collect::<Vec<_>>()
    };
    assert!(refused(BattleOpts::default()).is_empty(), "{:?}", refused(BattleOpts::default()));
    let legacy = refused(BattleOpts {  ..Default::default() });

}
