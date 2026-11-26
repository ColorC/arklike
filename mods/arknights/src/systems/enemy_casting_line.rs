//! [STUB Act45SideLineAbility] [STUB Act45SideLineAbility2] Each unblocked connection owns its returned
//! target BuffUIDs. The original template supplies source ATK stacks, magic
//! damage, and stack removal on finish; ordinary BuffStore ticking is reused.
use crate::{
    battle::Battle,
    buff::SourceKind,
    enemy_casting_line::{Cast, Line, Plan},
    event::Sink,
    fp::Fp,
    world::Uid,
};
use std::sync::Arc;

impl<S: Sink> Battle<S> {
    fn casting_line_blocked(&self, owner: Uid, target: Uid, radius: Fp) -> bool {
        let start = self.world.pos[owner as usize];
        let end = self.world.pos[target as usize];
        let length = crate::route::distance(start, end);
        if length <= Fp::ZERO {
            return false;
        }
        let direction = ((end.0 - start.0).div(length), (end.1 - start.1).div(length));
        // Literal "blocked thread": an alive opposing
        // unit with a free blocking slot can intercept the open segment.
        // The selected endpoint itself does not obstruct its own connection.
        self.world.registered_units.iter().copied().any(|unit| {
            if unit == owner
                || unit == target
                || !self.world.alive[unit as usize]
                || self.world.side[unit as usize] == self.world.side[owner as usize]
                || self.world.abnormal[unit as usize]
                    & (crate::buff::ABN_STUNNED | crate::buff::ABN_FROZEN)
                    != 0
                || self.world.blocker[unit as usize].is_none_or(|b| b.capacity <= b.used)
            {
                return false;
            }
            super::projectile::segment_hit(
                start,
                direction,
                length,
                self.world.pos[unit as usize],
                radius,
            )
            .is_some_and(|along| along > Fp::ZERO && along < length)
        })
    }

    fn casting_line_specs(&mut self, owner: Uid, plan: &Plan) -> Vec<crate::buff::SpecId> {
        let key = (owner, plan.path.clone());
        if let Some(specs) = self.enemy_casting_lines.specs.get(&key) {
            return specs.clone();
        }
        let mut specs = Vec::new();
        for buff in std::iter::once(&plan.buff).chain(plan.marker.iter()) {
            let mut spec = crate::systems::components::spec_of(
                buff,
                SourceKind::EnemyTalent,
                &mut self.programs,
            );
            // One payload instance represents one physical connection. Two
            // casters connecting the same target must retain separate UIDs.
            spec.override_key.clear();
            let id = self.buffs.register(spec);
            if !buff.peek.is_empty() {
                self.spec_peek.insert(id, buff.peek.clone());
            }
            specs.push(id);
        }
        self.has_programs = !self.programs.is_empty();
        self.enemy_casting_lines.specs.insert(key, specs.clone());
        specs
    }

    fn casting_line_clear_ids(&mut self, ids: &mut Vec<u32>) -> Result<(), String> {
        let epoch = self.node_refusal_epoch;
        for id in std::mem::take(ids) {
            if self
                .buffs
                .insts
                .get(id as usize)
                .is_some_and(|b| !b.finished)
            {
                self.remove_buff(id, "casting_line_clear");
            }
        }
        if self.node_refusal_epoch != epoch {
            Err("Act45SideLineAbility finish payload refused".into())
        } else {
            Ok(())
        }
    }

    fn casting_line_clear_cast(&mut self, cast: &mut Cast) -> Result<(), String> {
        let mut first_error = None;
        for line in &mut cast.lines {
            if let Err(error) = self.casting_line_clear_ids(&mut line.held) {
                first_error.get_or_insert(error);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    pub(crate) fn enemy_casting_line_start(
        &mut self,
        owner: Uid,
        plan: Arc<Plan>,
        targets: &[Uid],
    ) -> Result<bool, String> {
        self.enemy_casting_line_end(owner, Some(&plan.path), true)?;
        if !self
            .world
            .alive
            .get(owner as usize)
            .copied()
            .unwrap_or(false)
        {
            return Ok(false);
        }
        self.enemy_casting_lines.next += 1;
        let id = self.enemy_casting_lines.next;
        let key = (owner, plan.path.clone());
        // An ordinary Talent has no ESkillData target list. Its authored
        // selector is the same one used by the generic cast producer; an
        // explicit input list already selected by that producer is retained.
        let selected = if targets.is_empty() {
            if let Some(selector) = &plan.selector {
                self.find_selector_targets_rng(owner, owner, selector, &[])?
            } else {
                vec![]
            }
        } else {
            targets.to_vec()
        };
        let mut seen = std::collections::BTreeSet::new();
        let lines = selected
            .iter()
            .copied()
            .filter(|&target| {
                seen.insert(target)
                    && self
                        .world
                        .alive
                        .get(target as usize)
                        .copied()
                        .unwrap_or(false)
            })
            .map(|target| Line {
                target,
                held: vec![],
            })
            .collect::<Vec<_>>();
        if lines.is_empty() {
            return Ok(false);
        }
        self.enemy_casting_lines.generations.insert(key.clone(), id);
        self.enemy_casting_lines.casts.insert(
            key,
            Cast {
                id,
                end_at: plan.lifetime.map(|duration| self.play_time + duration),
                plan,
                lines,
            },
        );
        self.enemy_casting_line_tick(owner)?;
        Ok(true)
    }

    pub(crate) fn enemy_casting_line_tick(&mut self, owner: Uid) -> Result<(), String> {
        let keys = self
            .enemy_casting_lines
            .casts
            .keys()
            .filter(|(source, _)| *source == owner)
            .cloned()
            .collect::<Vec<_>>();
        for key in keys {
            let Some(mut cast) = self.enemy_casting_lines.casts.remove(&key) else {
                continue;
            };
            if !self
                .world
                .alive
                .get(owner as usize)
                .copied()
                .unwrap_or(false)
                || cast.end_at.is_some_and(|end| self.play_time >= end)
            {
                self.enemy_casting_lines.generations.remove(&key);
                if !self
                    .world
                    .alive
                    .get(owner as usize)
                    .copied()
                    .unwrap_or(false)
                    || cast.plan.clear_on_end
                {
                    self.casting_line_clear_cast(&mut cast)?;
                    continue;
                }
                cast.end_at = None;
                self.enemy_casting_lines
                    .generations
                    .insert(key.clone(), cast.id);
            }
            let specs = self.casting_line_specs(owner, &cast.plan);
            let mut first_error = None;
            for line in &mut cast.lines {
                let live = self
                    .world
                    .alive
                    .get(line.target as usize)
                    .copied()
                    .unwrap_or(false);
                let blocked =
                    live && self.casting_line_blocked(owner, line.target, cast.plan.blocker_radius);
                if !live || blocked {
                    if let Err(error) = self.casting_line_clear_ids(&mut line.held) {
                        first_error.get_or_insert(error);
                    }
                    continue;
                }
                line.held.retain(|&id| {
                    self.buffs
                        .insts
                        .get(id as usize)
                        .is_some_and(|b| !b.finished)
                });
                if !line.held.is_empty() {
                    continue;
                }
                for &spec in &specs {
                    let epoch = self.node_refusal_epoch;
                    if let Some(id) = self.add_buff(spec, line.target, Some(owner)) {
                        line.held.push(id);
                    }
                    if self.node_refusal_epoch != epoch {
                        first_error.get_or_insert(
                            "Act45SideLineAbility start payload refused".to_string(),
                        );
                        break;
                    }
                    if !self.world.alive[owner as usize]
                        || self.enemy_casting_lines.generations.get(&key) != Some(&cast.id)
                    {
                        break;
                    }
                }
            }
            cast.lines.retain(|line| {
                self.world
                    .alive
                    .get(line.target as usize)
                    .copied()
                    .unwrap_or(false)
            });
            if first_error.is_some()
                || !self.world.alive[owner as usize]
                || self.enemy_casting_lines.generations.get(&key) != Some(&cast.id)
                || cast.lines.is_empty()
            {
                self.casting_line_clear_cast(&mut cast)?;
                if self.enemy_casting_lines.generations.get(&key) == Some(&cast.id) {
                    self.enemy_casting_lines.generations.remove(&key);
                }
            } else {
                self.enemy_casting_lines.casts.insert(key, cast);
            }
            if let Some(error) = first_error {
                return Err(error);
            }
        }
        Ok(())
    }

    pub(crate) fn enemy_casting_line_end(
        &mut self,
        owner: Uid,
        path: Option<&str>,
        force: bool,
    ) -> Result<(), String> {
        let keys = self
            .enemy_casting_lines
            .generations
            .keys()
            .filter(|(source, p)| *source == owner && path.is_none_or(|wanted| wanted == p))
            .cloned()
            .collect::<Vec<_>>();
        let mut first_error = None;
        for key in keys {
            self.enemy_casting_lines.generations.remove(&key);
            let Some(mut cast) = self.enemy_casting_lines.casts.remove(&key) else {
                continue;
            };
            if force || cast.plan.clear_on_end {
                if let Err(error) = self.casting_line_clear_cast(&mut cast) {
                    first_error.get_or_insert(error);
                }
            } else {
                cast.end_at = None;
                self.enemy_casting_lines
                    .generations
                    .insert(key.clone(), cast.id);
                self.enemy_casting_lines.casts.insert(key, cast);
            }
        }
        first_error.map_or(Ok(()), Err)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        event::{NullSink, Side},
        world::Blocker,
    };
    fn plan() -> Arc<Plan> {
        Arc::new(
            crate::enemy_casting_line::compile(
                "enemy_1569_ldevil",
                "enemy_1569_ldevil/Modes/Default/Body/Skills/AllyLine",
                &|key| match key {
                    "duration" => Some(10.),
                    "interval" => Some(0.4),
                    "first_trigger_interval" => Some(0.5),
                    "atk" => Some(0.1),
                    "atk_scale" => Some(0.5),
                    "range_radius" => Some(2.45),
                    _ => None,
                },
            )
            .unwrap(),
        )
    }
    fn attrs(atk: i64) -> AttrSet {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
        raw[Attr::Atk.idx()] = Fp::from_int(atk);
        raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        AttrSet::new(raw)
    }
    fn field() -> (Battle<NullSink>, Uid, Uid, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let owner = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ZERO, Fp::ZERO), attrs(100));
        let a = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(4), Fp::ZERO), attrs(0));
        let c = b
            .world
            .spawn(Side::Ally, 1, (Fp::ZERO, Fp::from_int(4)), attrs(0));
        b.buffs.ensure_owner(c);
        (b, owner, a, c)
    }
    fn near(actual: Fp, wanted: f64) {
        assert!(
            (actual.to_f64() - wanted).abs() < 0.001,
            "{actual:?} != {wanted}"
        );
    }
    fn frames(b: &mut Battle<NullSink>, owner: Uid, targets: &[Uid], n: usize) {
        for _ in 0..n {
            b.frame += 1;
            b.play_time += b.dt;
            b.enemy_casting_line_tick(owner).unwrap();
            for &target in targets {
                b.tick_buffs(target);
            }
        }
    }
    fn finish_target_receipts(b: &mut Battle<NullSink>, targets: &[Uid]) {
        // Native MarkFinish disables now; target-container cleanup later runs
        // ON_BUFF_FINISH, which decrements the source ATK stack.
        for &target in targets {
            b.flush_finished_buffs_native(target);
        }
    }
    #[test]
    // TEXT enemy_1569_ldevil AllyLine "持续造成法术伤害" (first=.5, interval=.4, atk_scale=.5)
    fn ordinary_buff_ticks_apply_half_atk_after_the_full_first_delay() {
        use crate::{
            buff::BuffSpec,
            damage_context::SourceAttackType,
            nodes::{BbRef, Ev, Graph, Op, RtInit},
        };
        let (mut b, owner, a, _) = field();
        let mut spec = BuffSpec::simple("text_line_buff_packet", SourceKind::Talent, None, vec![]);
        spec.trigger_actions_known_empty = true;
        spec.native_ability_events_empty = true;
        spec.graph = Some(Arc::new(Graph {
            events: vec![(
                Ev::TakeDamage,
                vec![
                    Op::FilterDamageContext {
                        exclude_cancelled: false,
                        attack: Some(SourceAttackType::BUFF),
                        damage: None,
                        shared: None,
                    },
                    Op::BbAdd {
                        key: BbRef::Rt(0),
                        add: None,
                        addition: 1,
                        max: None,
                        out: 0,
                        float: false,
                    },
                ],
            )],
            rt_keys: vec!["count".into()],
            rt: vec![RtInit {
                init: Some(0.),
                own: true,
            }],
            ..Default::default()
        }));
        let spec = b.buffs.register(spec);
        let counter = b.add_buff(spec, a, Some(a)).unwrap();
        b.enemy_casting_line_start(owner, plan(), &[a]).unwrap();
        near(b.world.stats[owner as usize].atk, 110.);
        let hp = b.world.hp[a as usize];
        frames(&mut b, owner, &[a], 14);
        assert_eq!(b.world.hp[a as usize], hp);
        frames(&mut b, owner, &[a], 1);
        near(hp - b.world.hp[a as usize], 55.);
        assert_eq!(
            b.bb_get(counter, BbRef::Rt(0)),
            Some(1.),
            "the authored packet retains attackType BUFF through the target event"
        );
        // Twelve FP frame deltas can be just short of the f32.4s period.
        // Check after the next ordinary frame crosses that boundary.
        frames(&mut b, owner, &[a], 13);
        near(hp - b.world.hp[a as usize], 110.);
        b.play_time = Fp::from_int(10);
        b.enemy_casting_line_tick(owner).unwrap();
        finish_target_receipts(&mut b, &[a]);
        near(b.world.stats[owner as usize].atk, 100.);
        let hp = b.world.hp[a as usize];
        frames(&mut b, owner, &[a], 20);
        assert_eq!(b.world.hp[a as usize], hp);
    }
    #[test]
    // TEXT enemy_1569_ldevil AllyLine "每根未被阻挡的丝线都会使莫菲丝攻击力提升"
    fn blocker_only_removes_its_connection_and_end_keeps_another_casters_uid() {
        let (mut b, owner, a, c) = field();
        let p = plan();
        b.enemy_casting_line_start(owner, p.clone(), &[a, c])
            .unwrap();
        near(b.world.stats[owner as usize].atk, 120.);
        let key = (owner, p.path.clone());
        let untouched = b.enemy_casting_lines.casts[&key].lines[1].held[0];
        let blocker = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(2), Fp::ZERO), attrs(0));
        b.world.blocker[blocker as usize] = Some(Blocker {
            capacity: 1,
            used: 0,
        });
        b.enemy_casting_line_tick(owner).unwrap();
        finish_target_receipts(&mut b, &[a, c]);
        near(b.world.stats[owner as usize].atk, 110.);
        assert!(!b.buffs.insts[untouched as usize].finished);
        b.world.pos[blocker as usize] = (Fp::from_int(2), Fp::from_int(2));
        b.enemy_casting_line_tick(owner).unwrap();
        near(b.world.stats[owner as usize].atk, 120.);
        let other = b.world.spawn(
            Side::Enemy,
            1,
            (Fp::from_int(4), Fp::from_int(4)),
            attrs(100),
        );
        b.enemy_casting_line_start(other, p.clone(), &[a]).unwrap();
        let foreign = b.enemy_casting_lines.casts[&(other, p.path.clone())].lines[0].held[0];
        b.enemy_casting_line_end(owner, Some(&p.path), true)
            .unwrap();
        finish_target_receipts(&mut b, &[a, c]);
        near(b.world.stats[owner as usize].atk, 100.);
        assert!(!b.buffs.insts[foreign as usize].finished);
        b.world.alive[other as usize] = false;
        b.enemy_casting_line_tick(other).unwrap();
        assert!(b.buffs.insts[foreign as usize].finished);
        assert!(b.enemy_casting_lines.casts.is_empty());
    }

    #[test]
    // TEXT enemy_1569_ldevil EnemyLineAdvanceAll "每根未被阻挡的丝线都会使莫菲丝攻击力提升"; Talent selector and each connection own their real BuffUIDs.
    fn ordinary_talent_selector_persists_past_cast_end_then_death_clears_exact_line() {
        let (mut b, owner, a, c) = field();
        b.world.side[a as usize] = Side::Enemy;
        b.world.side[c as usize] = Side::Enemy;
        let p = Arc::new(crate::enemy_casting_line::tests::talent_plan());
        assert!(b.enemy_casting_line_start(owner, p.clone(), &[]).unwrap());
        let key = (owner, p.path.clone());
        assert_eq!(b.enemy_casting_lines.casts[&key].lines.len(), 2);
        near(b.world.stats[owner as usize].atk, 120.);
        let held = b.enemy_casting_lines.casts[&key]
            .lines
            .iter()
            .flat_map(|l| l.held.iter().copied())
            .collect::<Vec<_>>();
        assert_eq!(held.len(), 4, "each selected UID owns payload+marker");
        assert!(held
            .iter()
            .all(|&id| b.buffs.insts[id as usize].source == Some(owner)));
        b.enemy_casting_line_end(owner, Some(&p.path), false)
            .unwrap();
        b.play_time = Fp::from_int(100);
        b.enemy_casting_line_tick(owner).unwrap();
        assert!(held.iter().all(|&id| !b.buffs.insts[id as usize].finished));
        assert_eq!(b.enemy_casting_lines.casts[&key].end_at, None);
        b.world.alive[a as usize] = false;
        b.enemy_casting_line_tick(owner).unwrap();
        finish_target_receipts(&mut b, &[a, c]);
        near(b.world.stats[owner as usize].atk, 110.);
        assert_eq!(b.enemy_casting_lines.casts[&key].lines.len(), 1);
        b.enemy_casting_line_end(owner, Some(&p.path), true)
            .unwrap();
        finish_target_receipts(&mut b, &[a, c]);
        near(b.world.stats[owner as usize].atk, 100.);
        assert!(held.iter().all(|&id| b.buffs.insts[id as usize].finished));
    }

    #[test]
    // TEXT Act45SideLineAbility "丝线" establishes one connection per selected UID, even if an input target is repeated.
    fn repeated_input_target_does_not_create_duplicate_host_stacks() {
        let (mut b, owner, a, _) = field();
        let p = plan();
        b.enemy_casting_line_start(owner, p.clone(), &[a, a])
            .unwrap();
        assert_eq!(
            b.enemy_casting_lines.casts[&(owner, p.path.clone())]
                .lines
                .len(),
            1
        );
        near(b.world.stats[owner as usize].atk, 110.);
    }

    #[test]
    // TEXT enemy_1569_ldevil EnemyLine -> EnemyLineT "丝线" preserves the wrapper's TARGET through the ordinary named component cast.
    fn named_talent_target_reaches_the_line_host_and_respawn_all_uses_its_selector() {
        let (mut b, owner, a, c) = field();
        b.world.side[a as usize] = Side::Enemy;
        b.world.side[c as usize] = Side::Enemy;
        let mut t = crate::data::Level::load(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
        )
        .unwrap()
        .enemies
        .remove(0);
        t.prefab = "enemy_1569_ldevil".into();
        t.skills.clear();
        t.skills_raw.clear();
        t.talent_bb = vec![
            ("EnemyLineT.atk".into(), 0.1, None),
            ("EnemyLineT.damage_share".into(), 0.5, None),
            ("EnemyLineAdvanceT.atk".into(), 0.1, None),
            ("EnemyLineAdvanceT.damage_share".into(), 0.5, None),
            ("EnemyLineAdvanceAll.atk".into(), 0.1, None),
            ("EnemyLineAdvanceAll.damage_share".into(), 0.5, None),
        ];
        t.comp = crate::component::compile(&t, &|_| false);
        assert!(
            t.comp.abilities.iter().any(|a| a.alias == "EnemyLineT"
                && matches!(a.kind, crate::component::CKind::CastingComponent { .. })),
            "ordinary Talent must prepare a named component"
        );
        b.level.enemies[0] = t;
        b.register_comp_specs();
        b.world.enemy[owner as usize] = Some(crate::world::EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.comp_on_spawn(owner);
        assert!(
            !b.enemy_casting_lines.casts.keys().any(|(u, _)| *u == owner),
            "these named lines do not auto-start at attach"
        );
        let mut parent = crate::enemy_casting_buff::compile_component(
            &b.level.enemies[0],
            "enemy_1569_ldevil/Modes/Default/Body/Skills/EnemyLine",
        )
        .unwrap();
        // Keep a real parent cast open while its named Talent is attached.
        // The longer test window isolates ownership from animation timing.
        parent.duration = Fp::from_int(5);
        parent.pre_delay = Fp::from_int(5);
        assert!(b.casting_start_plan(owner, 1000, Some(a), Arc::new(parent)));
        let parent_id = b.enemy_casting_held.casts[&(owner, 1000)].id;
        assert_eq!(
            b.enemy_component_cast_named_target(owner, "EnemyLineT", Some(a)),
            Some(true)
        );
        assert_eq!(
            b.enemy_casting_held.casts[&(owner, 1000)].id,
            parent_id,
            "starting the child must not interrupt its parent"
        );
        assert!(
            b.enemy_casting_held
                .casts
                .keys()
                .filter(|(u, _)| *u == owner)
                .count()
                >= 2
        );
        let path = "enemy_1569_ldevil/Talents/EnemyLineT".to_string();
        let key = (owner, path.clone());
        let cast = &b.enemy_casting_lines.casts[&key];
        assert_eq!(cast.lines.len(), 1);
        assert_eq!(cast.lines[0].target, a);
        assert!(cast.lines[0]
            .held
            .iter()
            .all(|&id| b.buffs.insts[id as usize].source == Some(owner)));
        near(b.world.stats[owner as usize].atk, 110.);
        // ON_BUFF_START enemy_ldevil_reborn passes the owner as input; the
        // All line's authored selector still excludes self and marked a.
        assert_eq!(
            b.enemy_component_cast_named_target(owner, "EnemyLineAdvanceAll", Some(owner)),
            Some(true)
        );
        let all = (
            owner,
            "enemy_1569_ldevil/Talents/EnemyLineAdvanceAll".to_string(),
        );
        assert_eq!(
            b.enemy_casting_lines.casts[&all]
                .lines
                .iter()
                .map(|l| l.target)
                .collect::<Vec<_>>(),
            vec![c]
        );
        near(b.world.stats[owner as usize].atk, 120.);
        // The original owner payload caches the removed damage, divides it
        // by its two live connection stacks and uses DamageShareSelect's real
        // targets. This proves the entire target-owned line -> source-owner
        // stack -> cached value -> selected child damage path.
        let selector = b.attached_selector(owner, "DamageShareSelect").expect("actual damage-share alias attached").unwrap_or_else(|| panic!("actual damage-share selector: entries={:?}; refused={:?}", b.level.enemies[0].comp.abilities.iter().filter(|a|a.alias=="DamageShareSelect").map(|a|(&a.path,&a.class,a.selector.is_some())).collect::<Vec<_>>(), b.level.enemies[0].comp.refused));
        assert_eq!(b.find_selector_targets(owner, owner, &selector, &[owner]).unwrap(), vec![a,c], "damage share selects the two actual connected targets");
        let hp = (
            b.world.hp[owner as usize],
            b.world.hp[a as usize],
            b.world.hp[c as usize],
        );
        assert!(b.node_damage_with_shared(
            crate::systems::damage::NodePacket {
                src: None,
                at: owner,
                dst: owner,
                atk: Fp::from_int(100),
                dtype: crate::data::DamageType::Physical,
                attack_type: None,
                calc: false,
                skip: false,
                unhurtable: true,
                ignore_for_sp: true,
            },
            0
        ));
        near(hp.0 - b.world.hp[owner as usize], 50.);
        near(hp.1 - b.world.hp[a as usize], 25.);
        near(hp.2 - b.world.hp[c as usize], 25.);
        b.enemy_casting_tick(owner);
        assert_eq!(
            b.enemy_casting_held.casts[&(owner, 1000)].id,
            parent_id,
            "instantaneous child completion leaves the parent live"
        );
        assert!(
            b.enemy_casting_lines.casts.contains_key(&key),
            "clear-on-end=false outlives instantaneous named casts"
        );
        b.enemy_casting_line_end(owner, None, true).unwrap();
        finish_target_receipts(&mut b, &[a, c]);
        near(b.world.stats[owner as usize].atk, 100.);
    }

    #[test]
    // TEXT enemy_ldevil_share[owner] INSTANT_KILL_LIKE_DAMAGE "分摊伤害" excludes the exact native flag, preserving its actual HP effect.
    fn instant_kill_like_flag_bypasses_the_share_gate_without_scaling_its_damage() {
        use crate::{
            buff::BuffSpec,
            data::DamageType,
            nodes::{BbRef, Ev, Op},
            systems::damage::NodePacket,
        };
        let (mut b, _, target, _) = field();
        let body = serde_json::json!({"eventToActions":{"ON_TAKE_DAMAGE":[{
            "$type":"Torappu.Battle.Action.Nodes+CheckIfDamageHasSharedFlags",
            "_sharedFlags":"INSTANT_KILL_LIKE_DAMAGE","_isUnset":true
        }]}});
        let mut graph = crate::nodes::with_owner_side(true, || {
            crate::nodes::compile("text_share_gate", &body, &|_| None, &|_| None)
        })
        .unwrap();
        graph
            .events
            .iter_mut()
            .find(|(ev, _)| *ev == Ev::TakeDamage)
            .unwrap()
            .1
            .push(Op::PacketDamageScale {
                mask: None,
                value: BbRef::Lit(Some(0.5)),
                one_minus: false,
            });
        let mut spec = BuffSpec::simple("text_share_gate", SourceKind::Talent, None, vec![]);
        spec.trigger_actions_known_empty = true;
        spec.native_ability_events_empty = true;
        spec.graph = Some(Arc::new(graph));
        let spec = b.buffs.register(spec);
        b.add_buff(spec, target, None).unwrap();
        let packet = NodePacket {
            src: None,
            at: target,
            dst: target,
            atk: Fp::from_int(100),
            dtype: DamageType::Physical,
            attack_type: None,
            calc: false,
            skip: false,
            unhurtable: true,
            ignore_for_sp: true,
        };
        let hp = b.world.hp[target as usize];
        assert!(b.node_damage_with_shared(packet, 0));
        near(hp - b.world.hp[target as usize], 50.);
        let hp = b.world.hp[target as usize];
        assert!(b.node_damage_with_shared(packet, 1 << 13));
        near(hp - b.world.hp[target as usize], 100.);
    }
}
