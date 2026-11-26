use super::*;

#[derive(Default)]
struct Host {
    entities: BTreeMap<Uid, PaintEntity>,
    enemies: BTreeMap<usize, Vec<Uid>>,
    characters: BTreeMap<usize, Uid>,
    refresh: Vec<(Uid, usize, TileSide, bool, TileSide, i32)>,
    leaves: Vec<Uid>,
    events: Vec<CityEvent>,
    scores: Vec<i32>,
    cards: Vec<usize>,
    wins: usize,
    repaint_on_event: Option<(usize, TileSide)>,
    refuse_refresh: bool,
}
impl Act27Host for Host {
    fn entity(&self, uid: Uid) -> Result<Option<PaintEntity>, String> {
        Ok(self.entities.get(&uid).cloned())
    }
    fn tile_enemies(&self, tile: usize) -> Vec<Uid> {
        self.enemies.get(&tile).cloned().unwrap_or_default()
    }
    fn tile_character(&self, tile: usize) -> Option<Uid> {
        self.characters.get(&tile).copied()
    }
    fn refresh_buffs(
        &mut self,
        s: &mut Act27State,
        uid: Uid,
        tile: usize,
        side: TileSide,
        toggle: bool,
        _affected: bool,
    ) -> Result<(), String> {
        if self.refuse_refresh {
            return Err("native Buff dependency absent".into());
        }
        self.refresh.push((
            uid,
            tile,
            side,
            toggle,
            s.tiles[&tile].side,
            s.tiles[&tile].duration.remaining,
        ));
        Ok(())
    }
    fn leave_buffs(&mut self, _: &mut Act27State, uid: Uid) -> Result<(), String> {
        self.leaves.push(uid);
        Ok(())
    }
    fn stmbot_card_buff(&mut self, _: &mut Act27State, card: usize) -> Result<(), String> {
        self.cards.push(card);
        Ok(())
    }
    fn city_event(&mut self, s: &mut Act27State, event: CityEvent) -> Result<(), String> {
        self.events.push(event);
        if let Some((tile, side)) = self.repaint_on_event.take() {
            s.do_toggle(self, tile, side, false)?;
        }
        Ok(())
    }
    fn city_tile_score(&mut self, _: &mut Act27State, amount: i32) -> Result<(), String> {
        self.scores.push(amount);
        Ok(())
    }
    fn act27_finish_game(&mut self, _: &mut Act27State) -> Result<(), String> {
        self.wins += 1;
        Ok(())
    }
}
fn config() -> Act27Config {
    let data: Value = serde_json::from_str(crate::rule_data_str!("env_system_assets.json")).unwrap();
    from_asset(&data["entities"][KEY]).unwrap().unwrap()
}
fn tile(index: usize, row: i32, col: i32, key: &str) -> PaintTile {
    PaintTile {
        index,
        cell: Cell { row, col },
        key: key.into(),
        height_type: 0,
        buildable_type: 3,
    }
}
fn state(mode: Mode, board: Blackboard) -> Act27State {
    Act27State::new(
        config(),
        board,
        mode,
        vec![
            tile(0, 0, 0, "tile_road"),
            tile(1, 0, 1, "tile_road"),
            tile(2, 1, 0, "tile_road"),
        ],
    )
    .unwrap()
}
fn entity(uid: Uid, tile: usize, class: EntityClass) -> PaintEntity {
    PaintEntity {
        uid,
        root: Some(tile),
        side: if class == EntityClass::Enemy {
            Side::Enemy
        } else {
            Side::Ally
        },
        class,
        category: 1,
        profession: 1,
        char_id: (class == EntityClass::Character).then(|| format!("char_{uid}")),
    }
}
#[test]
fn real_asset_and_blackboard_predefined_paint_share_native_pending_clock() {
    let mut s = state(
        Mode::Ordinary,
        vec![
            ("duration".into(), 1., None),
            (
                "init_ally_tiles".into(),
                0.,
                Some("(0,0)|garbage|(0,1)|(9,9)".into()),
            ),
            ("init_enemy_tiles".into(), 0., Some("(0,0)".into())),
        ],
    );
    let mut h = Host::default();
    s.on_game_start(&mut h, &[]).unwrap();
    assert_eq!(s.try_get_tile_side(0), Some(TileSide::Ally));
    assert_eq!(s.tiles[&0].pending_side, TileSide::Enemy);
    for _ in 0..5 {
        s.on_tick(&mut h).unwrap();
    }
    assert_eq!(s.try_get_tile_side(0), Some(TileSide::Ally));
    s.on_tick(&mut h).unwrap();
    assert_eq!(s.try_get_tile_side(0), Some(TileSide::Enemy));
    for _ in 0..30 {
        s.on_tick(&mut h).unwrap();
    }
    assert_eq!(s.try_get_tile_side(0), Some(TileSide::None));
}
#[test]
fn callbacks_see_old_side_and_expired_duration_before_publication_and_reset() {
    let mut s = state(Mode::Ordinary, vec![("duration".into(), 1., None)]);
    let mut h = Host::default();
    h.entities.insert(8, entity(8, 0, EntityClass::Enemy));
    h.enemies.insert(0, vec![8]);
    s.on_unit_born(&mut h, 8).unwrap();
    h.refresh.clear();
    s.toggle(&mut h, 0, TileSide::Ally).unwrap();
    assert_eq!(
        h.refresh[0],
        (8, 0, TileSide::Ally, true, TileSide::None, 30)
    );
    h.refresh.clear();
    for _ in 0..30 {
        s.on_tick(&mut h).unwrap();
    }
    assert_eq!(
        h.refresh[0],
        (8, 0, TileSide::None, true, TileSide::Ally, 0)
    );
    assert_eq!(s.tiles[&0].duration.remaining, 30);
}
#[test]
fn dynamic_blacklist_blocks_paint_but_retains_query_and_trigger_refresh() {
    let mut s = state(Mode::Ordinary, vec![]);
    let mut h = Host::default();
    h.entities.insert(4, entity(4, 0, EntityClass::Enemy));
    s.on_unit_born(&mut h, 4).unwrap();
    s.toggle(&mut h, 0, TileSide::Ally).unwrap();
    s.add_tile_blacklist(0).unwrap();
    s.do_toggle(&mut h, 0, TileSide::Enemy, false).unwrap();
    assert_eq!(s.try_get_tile_side(0), Some(TileSide::Ally));
    assert!(!s.check_entity_root_side(&h, 4, TileSide::Ally).unwrap());
    h.refresh.clear();
    s.on_trigger_entity(&mut h, 4).unwrap();
    assert_eq!(h.refresh[0].2, TileSide::Ally);
}
#[test]
fn finish_cleanup_is_immediate_and_same_identity_reborn_requires_deferred_flush() {
    let mut s = state(Mode::Ordinary, vec![]);
    let mut h = Host::default();
    h.entities.insert(4, entity(4, 0, EntityClass::Enemy));
    s.on_unit_born(&mut h, 4).unwrap();
    s.on_unit_finish(&mut h, 4).unwrap();
    assert_eq!(h.leaves, vec![4]);
    assert!(!s.valid(4));
    assert!(s.on_unit_born(&mut h, 4).is_err());
    s.on_tick(&mut h).unwrap();
    s.on_unit_born(&mut h, 4).unwrap();
    assert!(s.valid(4));
}
#[test]
fn city_full_board_event_recounts_after_synchronous_tile_callback() {
    let mut s = state(Mode::GameCity { draw: true }, vec![]);
    let mut h = Host::default();
    s.do_toggle(&mut h, 0, TileSide::Ally, false).unwrap();
    s.do_toggle(&mut h, 1, TileSide::Ally, false).unwrap();
    h.repaint_on_event = Some((0, TileSide::Enemy));
    s.do_toggle(&mut h, 2, TileSide::Ally, false).unwrap();
    assert_eq!(s.count_ally(), 2);
    assert!(!h
        .events
        .iter()
        .any(|e| e.name == "gamecity_v2_paintable_board_filled"));
    assert_eq!(s.try_get_tile_side(0), Some(TileSide::Enemy));
}
#[test]
fn city_profession_cross_exclusion_retention_and_loop_reset_use_real_char_ids() {
    let board = vec![
        ("paint_cross_on_unit_born".into(), 1., None),
        ("retain_tile_side_under_char".into(), 1., None),
        (
            "paint_reset_retain_char_ids".into(),
            0.,
            Some("char_7".into()),
        ),
        (
            "paint_cross_exclude_char_ids".into(),
            0.,
            Some("char_7".into()),
        ),
        ("paint_profession_mask".into(), 1., None),
    ];
    let mut s = state(Mode::GameCity { draw: true }, board);
    let mut h = Host::default();
    h.entities.insert(7, entity(7, 0, EntityClass::Character));
    h.characters.insert(0, 7);
    s.on_unit_born(&mut h, 7).unwrap();
    assert_eq!(s.count_ally(), 1);
    s.do_toggle(&mut h, 0, TileSide::Enemy, false).unwrap();
    assert_eq!(s.try_get_tile_side(0), Some(TileSide::Ally));
    s.do_toggle(&mut h, 1, TileSide::Enemy, false).unwrap();
    let event_count = h.events.len();
    s.reset_paint_loop(&mut h).unwrap();
    assert_eq!(s.try_get_tile_side(0), Some(TileSide::Ally));
    assert_eq!(s.try_get_tile_side(1), Some(TileSide::None));
    assert_eq!(h.events.len(), event_count);
    h.entities.get_mut(&7).unwrap().profession = 2;
    s.on_unit_switch_side(&mut h, 7).unwrap();
    assert_eq!(s.paint_affected[&7], false);
}
#[test]
fn actual_target_tile_counts_and_card_callback_are_gameplay() {
    let mut s = Act27State::new(
        config(),
        vec![],
        Mode::Act27 {
            total_target_tiles: 1,
            finished_tiles: 0,
        },
        vec![tile(0, 0, 0, "tile_act27side")],
    )
    .unwrap();
    let mut h = Host::default();
    s.on_game_start(&mut h, &["trap_123_stmbot".into()])
        .unwrap();
    s.do_toggle(&mut h, 0, TileSide::Ally, false).unwrap();
    assert_eq!(h.wins, 1);
    assert_eq!(h.cards, vec![0]);
    let mut s = state(Mode::GameCity { draw: false }, vec![]);
    for tile in [0, 1] {
        s.do_toggle(&mut h, tile, TileSide::Ally, false).unwrap();
    }
    assert_eq!(s.calculate_score(&mut h, 10, 4).unwrap(), 24);
    assert_eq!(h.scores, vec![10, 14]);
}
#[test]
fn grid_parser_and_missing_dependency_do_not_fabricate_success() {
    assert_eq!(
        parse_grid_position("prefix(2,3)suffix").unwrap(),
        Some(Cell { row: 2, col: 3 })
    );
    assert_eq!(parse_grid_position("(-1,2)").unwrap(), None);
    assert!(parse_grid_position("(999999999999,2)").is_err());
    let mut s = state(Mode::Ordinary, vec![]);
    let mut h = Host::default();
    h.entities.insert(1, entity(1, 0, EntityClass::Enemy));
    s.on_unit_born(&mut h, 1).unwrap();
    h.enemies.insert(0, vec![1]);
    h.refuse_refresh = true;
    assert!(s.toggle(&mut h, 0, TileSide::Ally).is_err());
    assert_eq!(s.try_get_tile_side(0), Some(TileSide::None));
}
