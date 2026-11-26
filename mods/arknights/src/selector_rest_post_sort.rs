//! C34: `BlockedAndAdvancedSelectorWithRestPostSort` as an operator mode's
//! normal-attack selector (PC rule-spec; data `selector_rest_post_sort.json`,
//! tools/extract_selector_rest_post_sort.py).
//!
//! * `DoFindTargets`: every valid entry of the owner's blocked list
//!   (block order, no maxNum early stop, unlike BlockedOrAdvancedSelector
//!   ); with more than one, the selector's `OnPostFilter` runs on
//!   that list; then, while the list is short of maxNum, the base range
//!   result (`DoBaseFindTargets`, itself post-filtered) is appended in order.
//! * `OnPostFilter`: `FilterUtil.Filter(_postFilter)` (HATRED_DES
//!   for the hosted rows), the `_postSortTag` sort and `_excludeBuffKey`
//!   removal (both skipped when the string is empty), then with
//!   `_hasPriorAbnormalFlag` a `List.Sort(Comparison)` by `<OnPostFilter>
//!   b__6_1`, then `_sortByTauntAtLast`, then the cut to maxNum.
//! * `b__6_1`: -1 when `a` has the flag; else 1 when `b` has it; else -1.
//!   It is not a consistent order (two unflagged targets compare -1 both
//!   ways), so the result is whatever.NET IntrospectiveSort does with it
//!   (`sched_k2::introsort`, the List.Sort path the other native sorts here
//!   use): for 2-3 targets the order is kept unless a later one has the
//!   flag; from 4 the insertion sort moves each unflagged target ahead of
//!   the unflagged ones before it. 假设：List.Sort(Comparison) here is
//!   ArraySortHelper.IntrospectiveSort (the corlib body is not in the
//!   spec; Act46's native sorts take the same path).
//!
//! Hosted only where this is the whole difference from the Default mode:
//! the Default selector is BlockedOrAdvancedSelector, every field they share
//! is equal, the tag / exclude-key / taunt / block-count-limit options are
//! off, a prior flag is set and maps to an M1 abnormal bit, and the mode's
//! attack is otherwise the Default attack.
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

fn rows() -> &'static BTreeMap<String, BTreeMap<String, BTreeMap<String, Value>>> {
    static D: OnceLock<BTreeMap<String, BTreeMap<String, BTreeMap<String, Value>>>> = OnceLock::new();
    D.get_or_init(|| {
        let v: Value = serde_json::from_str(crate::rule_data_str!("selector_rest_post_sort.json")).expect("selector_rest_post_sort.json");
        serde_json::from_value(v["rows"].clone()).expect("selector_rest_post_sort rows")
    })
}

const OWN: [&str; 6] = ["_postSortTag", "_excludeBuffKey", "_hasPriorAbnormalFlag", "_priorAbnormalFlag", "m_Enabled", "_sortByTauntAtLast"];

/// The M1 abnormal mask of the prior flag of mode `index` of `char_id`,
/// when that mode's attack is hosted as described above.
pub(crate) fn prior(char_id: &str, index: Option<u8>) -> Option<u32> {
    let name = crate::opcomp::data().modes.get(char_id)?.get(index? as usize)?;
    let modes = crate::opprefab::modes(char_id)?;
    let (mode, default) = (modes.get(name)?, crate::opprefab::default_mode(char_id)?);
    if mode.selector != "BlockedAndAdvancedSelectorWithRestPostSort" || default.selector != "BlockedOrAdvancedSelector" {
        return None;
    }
    let mut same = mode.clone();
    same.selector = default.selector.clone();
    if &same != default {
        return None;
    }
    let row = rows().get(char_id)?;
    let sel = row.get(name)?.get("Attack/Trigger")?;
    let base = row.get("Default")?.get("Attack/Trigger")?;
    if sel["class"] != mode.selector.as_str() || base["class"] != default.selector.as_str() {
        return None;
    }
    let (f, b) = (sel["fields"].as_object()?, base["fields"].as_object()?);
    for (k, v) in f {
        match b.get(k) {
            Some(w) if w == v => {}
            Some(_) => return None,
            None if OWN.contains(&k.as_str()) => {}
            None => return None,
        }
    }
    if b.keys().any(|k| !f.contains_key(k)) {
        return None;
    }
    let off = |k: &str, v: Value| f.get(k) == Some(&v);
    if !(off("_postSortTag", Value::from("")) && off("_excludeBuffKey", Value::from("")) && off("_sortByTauntAtLast", Value::from(0))
        && off("_limitedMaxTargetNumToBlockedCnt", Value::from(0)) && off("_hasPriorAbnormalFlag", Value::from(1)))
    {
        return None;
    }
    crate::buff::abn_from_native(f.get("_priorAbnormalFlag")?.as_i64()?)
}

/// `<OnPostFilter>b__6_1` over a list already in the filter order.
pub(crate) fn prior_sort(list: &mut [crate::world::Uid], flagged: &dyn Fn(crate::world::Uid) -> bool) {
    crate::systems::sched_k2::introsort(list, &|a, b| if flagged(*a) { -1 } else if flagged(*b) { 1 } else { -1 });
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::prior_sort;

    #[test]
    fn prior_sort_follows_introsort_with_the_native_comparator() {
        let f = |set: &'static [u32]| move |u: u32| set.contains(&u);
        // 2 and 3 targets: kept unless a later target has the flag.
        let mut v = [1, 2];
        prior_sort(&mut v, &f(&[]));
        assert_eq!(v, [1, 2]);
        let mut v = [1, 2, 3];
        prior_sort(&mut v, &f(&[3]));
        assert_eq!(v, [3, 2, 1]);
        let mut v = [1, 2, 3];
        prior_sort(&mut v, &f(&[]));
        assert_eq!(v, [1, 2, 3]);
        // 4 and more: insertion sort; unflagged targets reverse.
        let mut v = [1, 2, 3, 4];
        prior_sort(&mut v, &f(&[]));
        assert_eq!(v, [4, 3, 2, 1]);
        let mut v = [1, 2, 3, 4];
        prior_sort(&mut v, &f(&[2]));
        assert_eq!(v[0], 2);
    }
}

impl<S: crate::event::Sink> crate::battle::Battle<S> {
    /// `OnPostFilter` on a blocked list: HATRED_DES (the WeightedTarget
    /// order of select_operator_targets), then the prior flag sort.
    pub(crate) fn rest_post_sort(&self, list: &mut Vec<crate::world::Uid>, flag: u32) {
        let gap = crate::selector_source::weight_gap(4);
        let mut w: Vec<_> = list.iter().map(|&e| crate::selector_source::WeightedTarget { weight: -self.native_hatred(e), prior_weight: crate::fp::Fp::ZERO, target: e }).collect();
        w.sort_by(|a, b| crate::selector_source::weighted_compare(a, b, gap, 1_000_000));
        *list = w.into_iter().map(|x| x.target).collect();
        prior_sort(list, &|u| self.world.abnormal[u as usize] & flag != 0);
    }
}
