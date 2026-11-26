use super::*;
#[derive(Default)]
struct H {
    cards: Vec<CardView>,
    pck: Vec<(Uid, u32)>,
    characters: Vec<CharacterView>,
    modes: Vec<(Uid, u32)>,
    chosen: Vec<usize>,
    deck: Vec<(usize, bool)>,
    respawn: Vec<(usize, f32)>,
    withdrawn: Vec<Uid>,
    finished: Vec<usize>,
    wins: usize,
}
impl Host for H {
    fn deck(&self) -> Result<Vec<CardView>, String> {
        Ok(self.cards.clone())
    }
    fn pckstps(&self) -> Result<Vec<(Uid, u32)>, String> {
        Ok(self.pck.clone())
    }
    fn switch_mode(&mut self, _: &mut State, u: Uid, m: u32) -> Result<(), String> {
        self.modes.push((u, m));
        if let Some(v) = self.pck.iter_mut().find(|v| v.0 == u) {
            v.1 = m;
        }
        Ok(())
    }
    fn deploy_card_bonus(&mut self, _: &mut State, c: usize, _: f32) -> Result<(), String> {
        self.chosen.push(c);
        if let Some(v) = self.cards.iter_mut().find(|v| v.card == c) {
            v.has_bonus = true;
        }
        Ok(())
    }
    fn deploy_deck_bonus(&mut self, _: &mut State, c: usize, no_sp: bool) -> Result<(), String> {
        self.deck.push((c, no_sp));
        Ok(())
    }
    fn respawn_card_bonus(&mut self, _: &mut State, c: usize, r: f32) -> Result<(), String> {
        self.respawn.push((c, r));
        Ok(())
    }
    fn characters(&self) -> Result<Vec<CharacterView>, String> {
        Ok(self.characters.clone())
    }
    fn withdraw_manual(&mut self, s: &mut State, u: Uid) -> Result<(), String> {
        self.withdrawn.push(u);
        let c = self.characters.iter().find(|v| v.uid == u).unwrap().card;
        s.on_character_finish(self, c, 4)
    }
    fn finish_deploy_bonuses(&mut self, _: &mut State, c: usize) -> Result<(), String> {
        self.finished.push(c);
        Ok(())
    }
    fn finish_game(&mut self, _: &mut State) -> Result<(), String> {
        self.wins += 1;
        Ok(())
    }
}
fn card(i: usize, cost: i32) -> CardView {
    CardView {
        card: i,
        profession: 1,
        hidden: false,
        ready: true,
        cost,
        has_bonus: false,
    }
}
fn base() -> State {
    State::new(vec![
        ("init_score".into(), 0., None),
        ("total_score".into(), 200., None),
        ("total_score_add_each_time".into(), 200., None),
        ("character_score".into(), 10., None),
        ("cost".into(), -99., None),
        ("respawn_dec_racio".into(), -0.9, None),
        ("duration".into(), 35., None),
    ])
    .unwrap()
}
#[test]
fn real_ro6_operands_keep_single_threshold_branch_and_latest_cost_tie() {
    let mut s = base();
    let mut h = H {
        cards: vec![card(0, 15), card(1, 15)],
        ..Default::default()
    };
    s.gain_score(&mut h, 1000).unwrap();
    assert_eq!(s.cur_score, 800);
    assert_eq!(s.total_score, 400);
    assert_eq!(s.progress_multi, 2);
    assert_eq!(h.chosen, vec![1]);
    s.rush_timer = 9.;
    s.gain_score(&mut h, 0).unwrap();
    assert_eq!(s.cur_score, 400);
    assert_eq!(s.total_score, 600);
    assert_eq!(s.rush_timer, 0.);
    assert_eq!(h.chosen, vec![1, 0]);
}
#[test]
fn score_reads_block_count_and_enemy_fixed_factor() {
    let mut s = base();
    let mut h = H::default();
    s.touch_score(&mut h, false, true, 3).unwrap();
    assert_eq!(s.cur_score, 30);
    s.touch_score(&mut h, true, false, 99).unwrap();
    assert_eq!(s.cur_score, 40);
}
#[test]
fn rush_ends_strictly_after_equal_float_deadline_and_retains_original_active_stop() {
    let mut s = base();
    s.rush_duration = 1.;
    let mut h = H {
        pck: vec![(7, 0), (8, 1)],
        ..Default::default()
    };
    s.start_rush(&mut h).unwrap();
    s.tick(&mut h, Fp::ONE, Fp::ONE).unwrap();
    assert!(s.in_rush());
    s.tick(&mut h, Fp::from_f32(0.01), Fp::from_f32(1.01))
        .unwrap();
    assert!(!s.in_rush());
    assert!(h.modes.contains(&(7, 0)));
    assert!(!h.modes.contains(&(8, 0)));
    assert_eq!(s.cur_score, 0);
}
#[test]
fn rush_end_withdraws_reverse_native_character_order_and_shortens_next_respawn() {
    let mut s = base();
    let mut h = H {
        cards: vec![card(0, 10), card(1, 9)],
        characters: vec![
            CharacterView { uid: 20, card: 0 },
            CharacterView { uid: 21, card: 1 },
        ],
        ..Default::default()
    };
    s.start_rush(&mut h).unwrap();
    s.on_character_born(0);
    s.gain_score(&mut h, 200).unwrap();
    s.on_character_born(1);
    s.end_rush(&mut h, true).unwrap();
    assert_eq!(h.withdrawn, vec![21, 20]);
    assert_eq!(
        h.respawn.iter().map(|v| v.0).collect::<Vec<_>>(),
        vec![1, 0]
    );
    assert!(s.respawn_needed.is_empty());
}
#[test]
fn move_like_respawn_self_reissues_bonus_without_adding_initial_sp() {
    let mut s = base();
    let mut h = H {
        cards: vec![card(0, 10)],
        ..Default::default()
    };
    s.start_rush(&mut h).unwrap();
    s.on_character_born(0);
    s.on_character_finish(&mut h, 0, 11).unwrap();
    assert_eq!(s.respawn_needed, vec![0]);
    assert_eq!(h.deck, vec![(0, false), (0, true)]);
    assert!(h.respawn.is_empty());
}
#[test]
fn excluded_card_professions_hidden_cooling_and_existing_bonus_are_not_selected() {
    let mut cards = (0..5).map(|i| card(i, 100)).collect::<Vec<_>>();
    cards[0].profession = 0x100;
    cards[1].profession = 0x80;
    cards[2].hidden = true;
    cards[3].ready = false;
    cards[4].has_bonus = true;
    let mut h = H {
        cards,
        ..Default::default()
    };
    base().start_rush(&mut h).unwrap();
    assert!(h.chosen.is_empty());
}
#[test]
fn pc_integer_floor_and_native_float_zero_duration_are_not_replaced() {
    let s = State::new(vec![("cost".into(), -0.1, None)]).unwrap();
    assert_eq!(s.card_cost_delta, -1.);
    let mut s = base();
    s.rush_duration = 0.;
    assert!(s.remaining_rate().is_nan());
    s.rush_timer = 1.;
    assert_eq!(s.remaining_rate(), 0.);
}
#[test]
fn grade_is_independent_from_normal_score_and_uses_native_upper_clamp_only() {
    let mut s = base();
    s.gain_grade(-10.);
    assert_eq!(s.grade, -10.);
    s.gain_grade(200000.);
    assert_eq!(s.grade, 99999.);
    assert!(s.enemy_fall_down_grade("missing").is_err());
    assert_eq!(s.character_grade, 0);
    assert!(s.enemy_push_grade.is_none());
}

fn actual_character_battle() -> (
    crate::battle::Battle<crate::event::NullSink>,
    crate::world::Uid,
) {
    let mut b = crate::battle::Battle::new(
        crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::basic(),
        crate::event::NullSink,
        false,
    )
    .unwrap();
    while b.live_ops.is_empty() {
        b.tick();
        assert!(b.frame < 100, "actual source Character must deploy");
    }
    let uid = b.live_ops[0];
    assert!(b.world.unit_meta[uid as usize].actual_character);
    (b, uid)
}

#[test]
fn character_class_collection_keeps_enemy_side_and_side_switch_registration_order() {
    let (mut b, uid) = actual_character_battle();
    let u = uid as usize;
    // A controlled Character-derived allocation on Enemy side, supplied with
    // the same real cardUid descriptor; class and side are independent facts.
    let enemy = b.world.spawn(
        crate::event::Side::Enemy,
        b.world.class[u],
        b.world.pos[u],
        b.world.attrs[u],
    );
    b.world.unit_meta[enemy as usize] = b.world.unit_meta[u].clone();
    b.world.op[enemy as usize] = b.world.op[u].clone();
    let before = b
        .act44_test_source_characters()
        .unwrap()
        .into_iter()
        .map(|c| c.uid)
        .collect::<Vec<_>>();
    assert!(before.contains(&enemy));
    assert!(
        before.iter().position(|&x| x == uid).unwrap()
            < before.iter().position(|&x| x == enemy).unwrap()
    );
    b.world.switch_side(uid, crate::event::Side::Enemy).unwrap();
    assert!(!b.world.ally_units.contains(&uid));
    assert_eq!(
        b.act44_test_source_characters()
            .unwrap()
            .into_iter()
            .map(|c| c.uid)
            .collect::<Vec<_>>(),
        before
    );
    // EndAllCardRushTimeBonus does not move Withdraw's alive gate into its
    // class enumeration. Finished-but-not-recycled objects remain visible.
    b.world.alive[u] = false;
    assert!(b.world.bobject_is_valid(uid).unwrap());
    assert!(b
        .act44_test_source_characters()
        .unwrap()
        .iter()
        .any(|c| c.uid == uid));
}

#[test]
fn source_end_rush_withdraws_character_after_switch_to_enemy_side() {
    let (mut b, uid) = actual_character_battle();
    let card = b.world.op[uid as usize].as_ref().unwrap().template as usize;
    b.world.switch_side(uid, crate::event::Side::Enemy).unwrap();
    let mut state = base();
    state.stage = Stage::Rush;
    state.respawn_needed.push(card);
    let epoch = b.node_refusal_epoch;
    b.act44_test_source_end_rush(&mut state).unwrap();
    assert!(!b.world.alive[uid as usize]);
    assert_eq!(
        b.world.finish_reason[uid as usize],
        crate::world::finish::WITHDRAW
    );
    assert!(state.respawn_needed.is_empty());
    assert_eq!(b.node_refusal_epoch, epoch);
}

#[test]
fn character_collection_rejects_missing_card_identity_instead_of_dropping_character() {
    let (mut b, uid) = actual_character_battle();
    b.world.op[uid as usize] = None;
    assert!(b
        .act44_test_source_characters()
        .unwrap_err()
        .contains("cardUid"));
}

fn controlled_source_stop(
    b: &mut crate::battle::Battle<crate::event::NullSink>,
    prototype: crate::world::Uid,
) -> crate::world::Uid {
    let u = prototype as usize;
    let uid = b.world.spawn(
        crate::event::Side::Enemy,
        b.world.class[u],
        b.world.pos[u],
        b.world.attrs[u],
    );
    b.world.unit_meta[uid as usize] = b.world.unit_meta[u].clone();
    b.world.unit_meta[uid as usize].native_kind = "Trap";
    b.world.unit_meta[uid as usize].actual_character = true;
    b.world.unit_meta[uid as usize].id = PCKSTP.into();
    b.world.op[uid as usize] = b.world.op[u].clone();
    b.world.comp[uid as usize] = Some(crate::systems::components::CompState {
        mode: 1,
        mode_known: true,
        mode_present: true,
        ..Default::default()
    });
    uid
}

#[test]
fn stop_collection_preserves_enemy_side_and_uses_unity_native_existence_not_alive() {
    let (mut b, prototype) = actual_character_battle();
    // Controlled native class/ID/currentMode fields isolate the collection
    // contract. No gameplay effect or alternative trap implementation is used.
    let stop = controlled_source_stop(&mut b, prototype);
    b.publish_unit_unity_created(stop).unwrap();
    assert_eq!(b.act44_test_source_pckstps().unwrap(), [(stop, 1)]);
    b.world.alive[stop as usize] = false;
    assert!(b.world.bobject_is_valid(stop).unwrap());
    assert_eq!(b.act44_test_source_pckstps().unwrap(), [(stop, 1)]);
    b.world.switch_side(stop, crate::event::Side::Ally).unwrap();
    assert_eq!(b.act44_test_source_pckstps().unwrap(), [(stop, 1)]);
    let object = b
        .controller_life
        .unity
        .resolve(crate::unity_object::Key::Reference(
            crate::ability_context::Reference::Entity { owner: stop },
        ))
        .unwrap();
    b.controller_life
        .unity
        .fields(object)
        .cached_ptr_nonzero
        .write(false);
    assert!(b.act44_test_source_pckstps().unwrap().is_empty());
}

#[test]
fn stop_collection_propagates_missing_unity_native_field_instead_of_using_uid() {
    let (mut b, prototype) = actual_character_battle();
    let stop = controlled_source_stop(&mut b, prototype);
    assert!(b.world.bobject_is_valid(stop).unwrap());
    assert!(b.world.alive[stop as usize]);
    assert!(b.act44_test_source_pckstps().is_err());
}
