
use crate::buff::{BuffSpec, SourceKind};
use crate::combo_immune::{native_mapping, NativeComboManager};

fn manager() -> NativeComboManager { NativeComboManager::new(native_mapping().unwrap()) }

#[test]
fn original_initializer_and_union_keep_sleep_and_isolate_independent() {
    assert_eq!(native_mapping().unwrap(), [0x80028, 0x40028, 0x80028]);
    let m = manager();
    for (combo, flags) in [0, 0x80028, 0x40028, 0xc0028, 0x80028, 0x80028, 0xc0028, 0xc0028].into_iter().enumerate() {
        assert_eq!(m.generate_flags(combo as i64), flags);
    }
    assert_eq!(m.generate_flags(1 << 40), 0);
    let mut m = m;
    m.push_mask(0b101, 0);
    m.pop_mask(1, 0);
    assert!(!m.get_combo_flag(0).unwrap());
    assert!(m.get_combo_flag(2).unwrap());
    assert!(m.get_abnormal_flag(19), "isolate still contributes the shared flag");
}

#[test]
fn multiple_sources_and_immune_suppression_reactivate_the_retained_combo() {
    let mut m = manager();
    m.push_mask(1, 0);
    m.push_mask(1, 0);
    assert!(m.get_combo_flag(0).unwrap());
    m.push_mask(0, 1);
    assert!(m.check_immune(0).unwrap());
    assert!(!m.get_combo_flag(0).unwrap());
    assert!(!m.get_abnormal_flag(19));
    m.pop_mask(1, 0);
    m.pop_mask(0, 1);
    assert!(m.get_combo_flag(0).unwrap(), "immunity did not erase the remaining source");
    assert!(m.get_abnormal_flag(3) && m.get_abnormal_flag(5) && m.get_abnormal_flag(19));
    assert!(!m.get_abnormal_flag(0), "native map uses flag19, not flag0");
    m.pop_mask(1, 0);
    assert!(!m.get_combo_flag(0).unwrap());
    m.push_mask(-1, -1);
    for i in 0..3 { assert!(m.check_immune(i).unwrap()); }
    m.reset();
    assert_eq!(m, manager());
}

#[test]
fn signed_short_presence_and_immunity_overflow_and_underflow_do_not_saturate() {
    let mut m = manager();
    for _ in 0..32767 { m.push_mask(1, 0); }
    assert!(m.get_combo_flag(0).unwrap());
    m.push_mask(1, 0);
    assert!(!m.get_combo_flag(0).unwrap());
    assert!(!m.get_abnormal_flag(19));
    m.pop_mask(1, 0);
    assert!(m.get_combo_flag(0).unwrap());
    m.reset();
    m.pop_mask(1, 0); // 0 -> -1, not a clamp at zero
    m.push_mask(1, 0);
    assert!(!m.get_combo_flag(0).unwrap());
    m.push_mask(1, 0);
    for _ in 0..32767 { m.push_mask(0, 1); }
    assert!(!m.get_combo_flag(0).unwrap());
    assert!(m.check_immune(0).unwrap());
    m.push_mask(0, 1);
    assert!(!m.check_immune(0).unwrap());
    assert!(m.get_combo_flag(0).unwrap());
    m.pop_mask(0, 1);
    assert!(m.check_immune(0).unwrap());
    assert!(!m.get_combo_flag(0).unwrap());
}

#[test]
fn temporary_combo_immunity_restores_all_state_and_obeys_native_index_rules() {
    let mut m = manager();
    m.push_mask(1, 0);
    let before = m.clone();
    assert!(!m.get_flag_ignoring_combo(19, 0));
    assert_eq!(m, before);
    assert!(m.get_flag_ignoring_combo(19, 3), "E_NUM bypass");
    assert!(m.get_flag_ignoring_combo(19, 4), "high mask bit is not an array index");
    assert_eq!(m, before);
    assert!(m.get_abnormal_flag(83)); // native shift index &63
    assert!(m.get_abnormal_flag(-45));
    assert!(!m.get_abnormal_flag(63));
    for index in [-1, 3, i32::MAX] {
        assert!(m.check_immune(index).is_err());
        assert!(m.get_combo_flag(index).is_err());
    }
    m.push_mask(4, 0);
    assert!(m.get_flag_ignoring_combo(19, 0), "another combo can supply the same flag");
    // Temporary push itself can wrap an already full immune counter.
    m.reset(); m.push_mask(1, 0);
    for _ in 0..32767 { m.push_mask(0, 1); }
    let before = m.clone();
    assert!(m.get_flag_ignoring_combo(19, 0));
    assert_eq!(m, before);
}

#[test]
fn actual_buff_sources_are_counted_once_and_removed_or_disabled_sources_do_not_count() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().expect("production battle");
    let mut spec = BuffSpec::simple("native_combo_immune", SourceKind::EnemyTalent, None, vec![]);
    spec.combo_immune = Ok(1);
    let id = b.buffs.register(spec);
    let uid = b.add_buff(id, owner, Some(owner)).unwrap();
    assert_eq!(b.combo_immune_mask(owner), Ok(1));
    b.buffs.insts[uid as usize].stack = 32768;
    assert_eq!(b.combo_immune_mask(owner), Ok(1), "stack count is not an extra modifier source");
    b.buffs.insts[uid as usize].enabled = false;
    assert_eq!(b.combo_immune_mask(owner), Ok(0));
    b.buffs.insts[uid as usize].enabled = true;
    b.remove_buff(uid, "combo_test");
    assert_eq!(b.combo_immune_mask(owner), Ok(0));
}

#[test]
fn actual_query_preserves_short_wrap_and_expiring_one_source_restores_immunity() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().expect("production battle");
    let mut spec = BuffSpec::simple("native_combo_many_sources", SourceKind::EnemyTalent, None, vec![]);
    spec.combo_immune = Ok(1);
    let id = b.buffs.register(spec);
    let uid = b.add_buff(id, owner, Some(owner)).unwrap();
    // Construct distinct enabled modifier-source records, avoiding unrelated
    // buff-add side effects in this counter boundary test.
    let original = b.buffs.insts[uid as usize];
    for _ in 1..32768 {
        let mut source = original;
        source.uid = b.buffs.insts.len() as u32;
        b.buffs.by_owner[owner as usize].push(source.uid);
        b.buffs.insts.push(source);
    }
    assert_eq!(b.combo_immune_mask(owner), Ok(0));
    assert_eq!(b.combo_immune_mask(owner), Ok(0), "query does not mutate counters");
    b.buffs.insts.last_mut().unwrap().finished = true;
    assert_eq!(b.combo_immune_mask(owner), Ok(1));

}

#[test]
fn lost_base_counts_and_unknown_source_masks_are_errors_not_zero_or_single_sources() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().expect("production battle");
    b.world.combo_immune_base[owner as usize] = 1;
    assert!(b.combo_immune_mask(owner).unwrap_err().contains("base source counts missing"));

    assert!(b.combo_immune_mask(owner).unwrap_err().contains("base source counts missing"));
    b.world.combo_immune_base[owner as usize] = 0;
    assert_eq!(b.combo_immune_mask(owner), Ok(0));
    let mut spec = BuffSpec::simple("native_combo_unknown", SourceKind::EnemyTalent, None, vec![]);
    spec.combo_immune = Err("original input unavailable".into());
    let id = b.buffs.register(spec);
    b.add_buff(id, owner, Some(owner)).unwrap();
    assert!(b.combo_immune_mask(owner).unwrap_err().contains("original input unavailable"));
}
