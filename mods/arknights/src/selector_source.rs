//! Generic weighted target ordering, capped global candidate scanning,
//! tag/buff condition filtering, secondary preference swaps, and selector-driven
//! buff application.

use crate::fp::Fp;
use std::cmp::Ordering;

/// Target paired with primary priority tier, sortable weight, and deterministic tie-breaker id.
#[derive(Clone, Copy, Debug)]
pub struct WeightedTarget {
    pub weight: Fp,
    pub prior_weight: Fp,
    pub target: u32,
}

/// Quantization bucket width for a given priority filter index.
pub fn weight_gap(filter: i64) -> Fp {
    let f = filter as u32;
    let special = if f < 22 {
        ((0x2000d0u32 | 0xc02u32) >> f) & 1 != 0
    } else if (57..=77).contains(&f) {
        ((0x41001u32 | 0x182000u32) >> (f - 57)) & 1 != 0
    } else {
        false
    };
    if special {
        Fp::from_f32(f32::from_bits(0x3dcccccd))
    } else {
        Fp::ONE.div(Fp::from_int(1000))
    }
}

/// Compare two [`WeightedTarget`] entries by `prior_weight`, quantized `weight`, then `target` id.
pub fn weighted_compare(a: &WeightedTarget, b: &WeightedTarget, gap: Fp, big: i64) -> Ordering {
    let prior = a.prior_weight.cmp(&b.prior_weight);
    if prior != Ordering::Equal {
        return prior;
    }
    let (mut x, mut y) = (a.weight, b.weight);
    let bound = Fp::from_int(big);
    if x.abs() < bound && y.abs() < bound {
        x = Fp::from_int(x.div(gap).floor_int());
        y = Fp::from_int(y.div(gap).floor_int());
    } else if x.abs() > bound && y.abs() > bound {
        let (ix, iy) = (Fp::from_int(x.floor_int()), Fp::from_int(y.floor_int()));
        if ix != iy {
            x = ix;
            y = iy;
        } else {
            x = Fp::from_int((x - ix).div(gap).floor_int());
            y = Fp::from_int((y - iy).div(gap).floor_int());
        }
    }
    if x.approx_eq(y) {
        a.target.cmp(&b.target)
    } else {
        x.cmp(&y)
    }
}

/// Host callbacks for scanning battlefield entities with a 128-candidate cap.
pub trait GlobalHost {
    type Entity: Copy;
    type Error;
    fn unit_count(&mut self) -> Result<usize, Self::Error>;
    fn unit_at(&mut self, index: usize) -> Result<Option<Self::Entity>, Self::Error>;
    fn valid(&mut self, entity: Self::Entity) -> Result<bool, Self::Error>;
    fn alive(&mut self, entity: Self::Entity) -> Result<bool, Self::Error>;
    fn verify_options(&mut self, entity: Self::Entity) -> Result<bool, Self::Error>;
    fn validate(&mut self, entity: Self::Entity) -> Result<bool, Self::Error>;
}

/// Scan up to 128 valid, living candidates in registration order.
pub fn global_candidates<H: GlobalHost>(h: &mut H) -> Result<Vec<H::Entity>, H::Error> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < h.unit_count()? {
        if let Some(e) = h.unit_at(i)? {
            if h.valid(e)? && h.alive(e)? && h.verify_options(e)? && h.validate(e)? {
                out.push(e);
                if out.len() > 127 {
                    break;
                }
            }
        }
        i += 1;
    }
    Ok(out)
}

/// Host callbacks for tag and active-buff target filtering.
pub trait ConditionHost<E: Copy> {
    type Error;
    fn check_tag(&mut self, e: E, tag: &str) -> Result<bool, Self::Error>;
    fn same_character_token_host(&mut self, e: E, owner: E) -> Result<bool, Self::Error>;
    fn contains_buff(&mut self, e: E, key: &str, source: Option<E>) -> Result<bool, Self::Error>;
    fn one_of_buffs(&mut self, e: E, keys: &[String], source: Option<E>) -> Result<bool, Self::Error>;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TagBuffFilter {
    pub tag: String,
    pub tags: Vec<String>,
    pub tag_excluded: bool,
    pub buff: String,
    pub buffs: Vec<String>,
    pub buff_excluded: bool,
    pub buffs_or: bool,
    pub filter_buff_source: bool,
    pub filter_token_host: bool,
}

fn reverse_remove<E: Copy, X>(
    v: &mut Vec<E>,
    mut keep: impl FnMut(E) -> Result<bool, X>,
) -> Result<(), X> {
    for i in (0..v.len()).rev() {
        if !keep(v[i])? {
            v.remove(i);
        }
    }
    Ok(())
}

fn check_buff<H: ConditionHost<E>, E: Copy>(
    h: &mut H,
    v: &mut Vec<E>,
    owner: E,
    p: &TagBuffFilter,
    key: &str,
) -> Result<(), H::Error> {
    if key.is_empty() {
        return Ok(());
    }
    let source = p.filter_buff_source.then_some(owner);
    reverse_remove(v, |e| {
        if p.filter_token_host && !h.same_character_token_host(e, owner)? {
            return Ok(false);
        }
        Ok(h.contains_buff(e, key, source)? != p.buff_excluded)
    })
}

/// Apply sequential tag and buff filters in reverse removal order.
pub fn condition_filter<H: ConditionHost<E>, E: Copy>(
    h: &mut H,
    v: &mut Vec<E>,
    owner: E,
    p: &TagBuffFilter,
) -> Result<(), H::Error> {
    if !p.tag.is_empty() {
        reverse_remove(v, |e| Ok(h.check_tag(e, &p.tag)? != p.tag_excluded))?;
    }
    for tag in &p.tags {
        reverse_remove(v, |e| Ok(h.check_tag(e, tag)? != p.tag_excluded))?;
    }
    check_buff(h, v, owner, p, &p.buff)?;
    if !p.buffs.is_empty() {
        if p.buffs_or {
            let source = p.filter_buff_source.then_some(owner);
            reverse_remove(v, |e| {
                Ok(h.one_of_buffs(e, &p.buffs, source)? != p.buff_excluded)
            })?;
        } else {
            for key in &p.buffs {
                check_buff(h, v, owner, p, key)?;
            }
        }
    }
    Ok(())
}

/// Promote preferred targets to the front (keeping fallback when none match) and truncate to `max`.
pub fn secondary_without_prior<E: Copy, X>(
    v: &mut Vec<E>,
    max: usize,
    mut preferred: impl FnMut(E) -> Result<bool, X>,
) -> Result<(), X> {
    if max < 2 {
        let mut found = false;
        for &e in v.iter() {
            if preferred(e)? {
                found = true;
                break;
            }
        }
        if found {
            reverse_remove(v, &mut preferred)?;
        }
    } else {
        let mut dst = 0;
        for src in 0..v.len() {
            if preferred(v[src])? {
                v.swap(dst, src);
                dst += 1;
            }
        }
    }
    v.truncate(max);
    Ok(())
}

/// Resolution result for looking up a selector attached to an ability.
pub enum AttachedSelector<S> {
    MissingAbility,
    NoLiveSelector,
    Selector(S),
}

pub struct BuffViaSelector<T> {
    pub source: T,
    pub centre: T,
    pub ability_from: Option<T>,
    pub ability_name: String,
    pub override_buff_source: bool,
    pub buff_source: T,
    pub exclude: Option<T>,
    pub derived: bool,
    pub finish_with_parent: bool,
    pub fail_if_empty: bool,
    pub assign_target_count: bool,
}

/// Host callbacks for applying buffs to targets produced by an attached selector.
pub trait BuffSelectorHost {
    type Target: Copy;
    type Unit: Copy;
    type Entity: Copy;
    type Selector: Clone;
    type Blackboard;
    type Buff;
    type Error;
    fn unit(&mut self, target: Self::Target) -> Result<Option<Self::Unit>, Self::Error>;
    fn entity(&mut self, target: Self::Target) -> Result<Option<Self::Entity>, Self::Error>;
    fn native_ability_name(&mut self, default: &str) -> Result<String, Self::Error>;
    fn attached_selector(
        &mut self,
        owner: Self::Unit,
        name: &str,
    ) -> Result<AttachedSelector<Self::Selector>, Self::Error>;
    fn supports_exclusion(&mut self, selector: &Self::Selector) -> Result<bool, Self::Error>;
    fn add_exclusion(
        &mut self,
        selector: &Self::Selector,
        entity: Self::Entity,
    ) -> Result<(), Self::Error>;
    fn find_targets(
        &mut self,
        selector: &Self::Selector,
        centre: Self::Entity,
    ) -> Result<Vec<Self::Entity>, Self::Error>;
    fn clone_blackboard(
        &mut self,
        target_count: Option<usize>,
    ) -> Result<Self::Blackboard, Self::Error>;
    fn add_buff(
        &mut self,
        target: Self::Entity,
        source: Self::Unit,
        blackboard: &Self::Blackboard,
    ) -> Result<Option<Self::Buff>, Self::Error>;
    fn add_derived(
        &mut self,
        buff: Option<Self::Buff>,
        finish_with_parent: bool,
    ) -> Result<(), Self::Error>;
    fn dispose_targets(&mut self, targets: Vec<Self::Entity>) -> Result<(), Self::Error>;
    fn clear_exclusion(&mut self, selector: &Self::Selector) -> Result<(), Self::Error>;
}

/// Query an attached selector and apply a buff to each selected target.
pub fn create_buff_via_selector<H: BuffSelectorHost>(
    h: &mut H,
    p: &BuffViaSelector<H::Target>,
) -> Result<bool, H::Error> {
    let owner = h.unit(p.source)?;
    let centre = h.entity(p.centre)?;
    let (Some(mut owner), Some(centre)) = (owner, centre) else {
        return Ok(false);
    };
    let override_source = h.unit(p.buff_source)?;
    let source = if p.override_buff_source {
        override_source.unwrap_or(owner)
    } else {
        owner
    };
    let name = h.native_ability_name(&p.ability_name)?;
    if name.is_empty() {
        return Ok(false);
    }
    if let Some(at) = p.ability_from {
        let Some(other) = h.unit(at)? else {
            return Ok(false);
        };
        owner = other;
    }
    let selector = match h.attached_selector(owner, &name)? {
        AttachedSelector::MissingAbility => return Ok(false),
        AttachedSelector::NoLiveSelector => return Ok(true),
        AttachedSelector::Selector(s) => s,
    };
    if let Some(at) = p.exclude {
        if !h.supports_exclusion(&selector)? {
            return Ok(false);
        }
        if let Some(e) = h.entity(at)? {
            h.add_exclusion(&selector, e)?;
        }
    }
    let targets = h.find_targets(&selector, centre)?;
    let bb = h.clone_blackboard(p.assign_target_count.then_some(targets.len()))?;
    let empty = targets.is_empty();
    for &target in &targets {
        let buff = h.add_buff(target, source, &bb)?;
        if p.derived {
            h.add_derived(buff, p.finish_with_parent)?;
        }
    }
    h.dispose_targets(targets)?;
    if p.fail_if_empty && empty {
        return Ok(false);
    }
    if p.exclude.is_some() {
        h.clear_exclusion(&selector)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct H {
        log: Vec<String>,
        fail: Option<u32>,
    }

    impl GlobalHost for H {
        type Entity = u32;
        type Error = &'static str;
        fn unit_count(&mut self) -> Result<usize, Self::Error> {
            Ok(140)
        }
        fn unit_at(&mut self, i: usize) -> Result<Option<u32>, Self::Error> {
            Ok(Some(i as u32))
        }
        fn valid(&mut self, e: u32) -> Result<bool, Self::Error> {
            self.log.push(format!("valid:{e}"));
            Ok(true)
        }
        fn alive(&mut self, e: u32) -> Result<bool, Self::Error> {
            self.log.push(format!("alive:{e}"));
            Ok(e != 0)
        }
        fn verify_options(&mut self, e: u32) -> Result<bool, Self::Error> {
            self.log.push(format!("options:{e}"));
            Ok(e != 1)
        }
        fn validate(&mut self, e: u32) -> Result<bool, Self::Error> {
            self.log.push(format!("validate:{e}"));
            if self.fail == Some(e) {
                Err("validator failed")
            } else {
                Ok(true)
            }
        }
    }

    impl ConditionHost<u32> for H {
        type Error = &'static str;
        fn check_tag(&mut self, e: u32, t: &str) -> Result<bool, Self::Error> {
            self.log.push(format!("tag:{e}:{t}"));
            if self.fail == Some(e) {
                Err("tag failed")
            } else {
                Ok(match t {
                    "a" => e != 2,
                    "b" => e != 1,
                    _ => false,
                })
            }
        }
        fn same_character_token_host(&mut self, e: u32, o: u32) -> Result<bool, Self::Error> {
            self.log.push(format!("host:{e}:{o}"));
            Ok(e == o)
        }
        fn contains_buff(&mut self, e: u32, k: &str, s: Option<u32>) -> Result<bool, Self::Error> {
            self.log.push(format!("buff:{e}:{k}:{s:?}"));
            Ok(e == 3)
        }
        fn one_of_buffs(&mut self, e: u32, _: &[String], s: Option<u32>) -> Result<bool, Self::Error> {
            self.log.push(format!("one:{e}:{s:?}"));
            Ok(e == 1)
        }
    }

    #[test]
    fn global_cap_precedes_derived_filter_and_does_not_refill() {
        let mut h = H::default();
        let mut v = global_candidates(&mut h).unwrap();
        assert_eq!(v.len(), 128);
        assert_eq!(v[0], 2);
        assert_eq!(v[127], 129);
        assert!(!h
            .log
            .iter()
            .any(|s| s == "options:0" || s == "validate:1" || s == "valid:130"));
        condition_filter(
            &mut h,
            &mut v,
            3,
            &TagBuffFilter {
                buff: "x".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(v, [3]);
    }

    #[test]
    fn tags_intersect_in_reverse_list_order_and_errors_keep_the_prefix() {
        let mut h = H::default();
        let mut v = vec![1, 2, 3];
        condition_filter(
            &mut h,
            &mut v,
            9,
            &TagBuffFilter {
                tags: vec!["a".into(), "b".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(v, [3]);
        assert_eq!(&h.log[..3], ["tag:3:a", "tag:2:a", "tag:1:a"]);
        let mut h = H {
            fail: Some(1),
            ..Default::default()
        };
        let mut v = vec![1, 2, 3];
        assert_eq!(
            condition_filter(
                &mut h,
                &mut v,
                9,
                &TagBuffFilter {
                    tag: "a".into(),
                    ..Default::default()
                }
            ),
            Err("tag failed")
        );
        assert_eq!(v, [1, 3]);
    }

    #[test]
    fn buff_or_skips_token_host_filter() {
        let mut h = H::default();
        let mut v = vec![1, 2, 3];
        condition_filter(
            &mut h,
            &mut v,
            3,
            &TagBuffFilter {
                buffs: vec!["x".into()],
                buffs_or: true,
                filter_token_host: true,
                filter_buff_source: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(v, [1]);
        assert!(!h.log.iter().any(|s| s.starts_with("host:")));
        let mut v = vec![1, 2, 3];
        h.log.clear();
        condition_filter(
            &mut h,
            &mut v,
            3,
            &TagBuffFilter {
                buff: "x".into(),
                filter_token_host: true,
                filter_buff_source: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(v, [3]);
        assert_eq!(h.log.iter().filter(|s| s.starts_with("buff:")).count(), 1);
    }

    #[test]
    fn secondary_keeps_fallback_and_uses_swaps_for_multiple_targets() {
        let mut v = vec![1, 2, 3, 4];
        secondary_without_prior(&mut v, 4, |x| Ok::<_, ()>(x % 2 == 0)).unwrap();
        assert_eq!(v, [2, 4, 3, 1]);
        let mut v = vec![1, 2, 3];
        secondary_without_prior(&mut v, 1, |_| Ok::<_, ()>(false)).unwrap();
        assert_eq!(v, [1]);
        let mut v = vec![1, 2, 3];
        secondary_without_prior(&mut v, 1, |x| Ok::<_, ()>(x == 3)).unwrap();
        assert_eq!(v, [3]);
        let mut h = H {
            fail: Some(3),
            ..Default::default()
        };
        assert_eq!(global_candidates(&mut h), Err("validator failed"));
    }

    #[derive(Default)]
    struct SelectorHostMock {
        log: Vec<String>,
        empty: bool,
        fail_add: bool,
        no_selector: bool,
        missing_ability: bool,
    }

    impl BuffSelectorHost for SelectorHostMock {
        type Target = u8;
        type Unit = u8;
        type Entity = u8;
        type Selector = u8;
        type Blackboard = Option<usize>;
        type Buff = u8;
        type Error = &'static str;

        fn unit(&mut self, t: u8) -> Result<Option<u8>, Self::Error> {
            self.log.push(format!("unit:{t}"));
            Ok((t != 0).then_some(t))
        }
        fn entity(&mut self, t: u8) -> Result<Option<u8>, Self::Error> {
            self.log.push(format!("entity:{t}"));
            Ok((t != 0).then_some(t))
        }
        fn native_ability_name(&mut self, d: &str) -> Result<String, Self::Error> {
            self.log.push(format!("name:{d}"));
            Ok(d.into())
        }
        fn attached_selector(
            &mut self,
            o: u8,
            n: &str,
        ) -> Result<AttachedSelector<u8>, Self::Error> {
            self.log.push(format!("attached:{o}:{n}"));
            Ok(if self.missing_ability {
                AttachedSelector::MissingAbility
            } else if self.no_selector {
                AttachedSelector::NoLiveSelector
            } else {
                AttachedSelector::Selector(9)
            })
        }
        fn supports_exclusion(&mut self, _: &u8) -> Result<bool, Self::Error> {
            self.log.push("excludable".into());
            Ok(true)
        }
        fn add_exclusion(&mut self, _: &u8, e: u8) -> Result<(), Self::Error> {
            self.log.push(format!("exclude:{e}"));
            Ok(())
        }
        fn find_targets(&mut self, _: &u8, c: u8) -> Result<Vec<u8>, Self::Error> {
            self.log.push(format!("find:{c}"));
            Ok(if self.empty { vec![] } else { vec![4, 5] })
        }
        fn clone_blackboard(&mut self, n: Option<usize>) -> Result<Self::Blackboard, Self::Error> {
            self.log.push(format!("bb:{n:?}"));
            Ok(n)
        }
        fn add_buff(
            &mut self,
            t: u8,
            s: u8,
            _: &Self::Blackboard,
        ) -> Result<Option<u8>, Self::Error> {
            self.log.push(format!("add:{t}:{s}"));
            if self.fail_add {
                Err("add_buff host unavailable")
            } else {
                Ok(Some(t))
            }
        }
        fn add_derived(&mut self, b: Option<u8>, f: bool) -> Result<(), Self::Error> {
            self.log.push(format!("derived:{b:?}:{f}"));
            Ok(())
        }
        fn dispose_targets(&mut self, _: Vec<u8>) -> Result<(), Self::Error> {
            self.log.push("dispose".into());
            Ok(())
        }
        fn clear_exclusion(&mut self, _: &u8) -> Result<(), Self::Error> {
            self.log.push("clear".into());
            Ok(())
        }
    }

    fn sample_params() -> BuffViaSelector<u8> {
        BuffViaSelector {
            source: 1,
            centre: 2,
            ability_from: Some(3),
            ability_name: "A".into(),
            override_buff_source: true,
            buff_source: 6,
            exclude: Some(7),
            derived: true,
            finish_with_parent: true,
            fail_if_empty: true,
            assign_target_count: true,
        }
    }

    #[test]
    fn selector_roles_and_child_context_remain_distinct() {
        let mut h = SelectorHostMock::default();
        assert_eq!(create_buff_via_selector(&mut h, &sample_params()), Ok(true));
        assert_eq!(
            h.log,
            [
                "unit:1",
                "entity:2",
                "unit:6",
                "name:A",
                "unit:3",
                "attached:3:A",
                "excludable",
                "entity:7",
                "exclude:7",
                "find:2",
                "bb:Some(2)",
                "add:4:6",
                "derived:Some(4):true",
                "add:5:6",
                "derived:Some(5):true",
                "dispose",
                "clear"
            ]
        );
    }

    #[test]
    fn empty_failure_disposes_without_clearing_exclusion() {
        let mut h = SelectorHostMock {
            empty: true,
            ..Default::default()
        };
        assert_eq!(create_buff_via_selector(&mut h, &sample_params()), Ok(false));
        assert_eq!(h.log.last().unwrap(), "dispose");
        assert!(!h.log.iter().any(|s| s == "clear"));
        let mut h = SelectorHostMock {
            fail_add: true,
            ..Default::default()
        };
        assert_eq!(
            create_buff_via_selector(&mut h, &sample_params()),
            Err("add_buff host unavailable")
        );
        assert_eq!(h.log.last().unwrap(), "add:4:6");
    }

    #[test]
    fn no_selector_success_is_distinct_from_missing_ability() {
        let mut h = SelectorHostMock {
            no_selector: true,
            ..Default::default()
        };
        assert_eq!(create_buff_via_selector(&mut h, &sample_params()), Ok(true));
        assert_eq!(h.log.last().unwrap(), "attached:3:A");
        let mut h = SelectorHostMock {
            missing_ability: true,
            ..Default::default()
        };
        assert_eq!(create_buff_via_selector(&mut h, &sample_params()), Ok(false));
        let mut h = SelectorHostMock::default();
        let mut p = sample_params();
        p.source = 0;
        assert_eq!(create_buff_via_selector(&mut h, &p), Ok(false));
        assert_eq!(h.log, ["unit:0", "entity:2"]);
    }
}
