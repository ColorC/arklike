//! [STUB AnimatedActionToTargetAbility] Ordinary skill/target/Buff settlement.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    data::DamageType,
    event::Sink,
    fp::Fp,
    prefab_target_cast::{Kind, Plan},
    world::{Uid, World},
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default)]
pub(crate) struct Runtime {
    gifts: Vec<Gift>,
    curses: BTreeMap<Uid, Curse>,
}
struct Gift {
    owner: Uid,
    target: Uid,
    end: Fp,
    next: Fp,
    ratio: Fp,
    interval: Fp,
    buff: u32,
}
struct Curse {
    owner: Uid,
    end: Fp,
    next: Fp,
    interval: Fp,
    value: Fp,
    pos: (Fp, Fp),
    distance: Fp,
    buff: u32,
}
impl<S: Sink> Battle<S> {
    pub(super) fn prefab_target_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.skill_state(owner)?;
        let ti = self.world.op.get(owner as usize)?.as_ref()?.template as usize;
        self.ops[ti]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .target_text
            .clone()
    }
    pub(super) fn prefab_target_active(&self, owner: Uid) -> bool {
        self.world.alive[owner as usize]
            && self.skill_state(owner).is_some_and(|s| s.active.is_some())
    }
    pub(super) fn prefab_target_scope(&self, owner: Uid, target: Uid) -> bool {
        let Some(op) = self.world.op[owner as usize].as_ref() else {
            return false;
        };
        let cell = World::cell_of(self.world.pos[target as usize]);
        let tpl = &self.ops[op.template as usize];
        let grid = tpl.skill_range.as_ref().unwrap_or(&tpl.range);
        grid.iter().any(|&(r, c)| {
            let (r, c) = super::deploy::rotate(r, c, op.range_dir);
            cell.row == op.tile.row + r && cell.col == op.tile.col + c
        })
    }
    pub(super) fn prefab_target_enemies(&self, owner: Uid, ground: bool) -> Vec<Uid> {
        let mut targets: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(owner, t, 2)
                    && self.prefab_target_scope(owner, t)
                    && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                    && (!ground || self.world.motion[t as usize].mode != 1)
            })
            .collect();
        // Text leaves equal-priority targets unspecified; use the ordinary
        // remaining-route priority with stable UID ties.
        targets.sort_by_key(|&t| (self.remaining_distance(t), t));
        targets
    }
    fn prefab_target_allies(&self, owner: Uid, characters: bool) -> Vec<Uid> {
        self.live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.side[t as usize] == self.world.side[owner as usize]
                    && self.prefab_target_scope(owner, t)
                    && self.world.abnormal[t as usize] & crate::buff::ABN_ALLY_TARGET_FREE == 0
                    && (!characters
                        || self.world.unit_meta[t as usize].actual_character
                            && self.world.unit_meta[t as usize].token_host.is_none())
            })
            .collect()
    }
    pub(crate) fn prefab_target_ready(&self, owner: Uid) -> bool {
        let Some(p) = self.prefab_target_plan(owner) else {
            return true;
        };
        match p.kind {
            Kind::BlazeAura => !self.prefab_target_allies(owner, true).is_empty(),
            Kind::BlockedSlashes | Kind::MovementCurse => !self
                .prefab_target_enemies(owner, p.kind == Kind::BlockedSlashes)
                .is_empty(),
            _ => true,
        }
    }
    pub(crate) fn cast_prefab_target(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(p) = self.prefab_target_plan(owner) else {
            return false;
        };
        let b = self.add_buff(spec, owner, Some(owner));
        if let Some(mut s) = self.skill_state(owner) {
            s.active = b;
            self.set_skill_state(owner, s);
        }
        if let Some(b) = b {
            self.buffs.insts[b as usize].remaining = Some(if p.duration > Fp::ZERO {
                p.duration
            } else {
                self.dt
            });
        }
        self.attach_skill_buffs(owner);
        self.skill_active_since.insert(owner, self.frame);
        self.rebuild_range(owner);
        use Kind::*;
        let mods = match p.kind {
            TrembleBuff => vec![
                (Attr::Atk, FormulaItem::Multiplier, p.v("atk")),
                (Attr::Def, FormulaItem::Multiplier, p.v("def")),
            ],
            ExchangeHealth | NeuralField => vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
            BubbleRelay => vec![(
                Attr::AttackSpeed,
                FormulaItem::Addition,
                p.v("attack_speed"),
            )],
            _ => vec![],
        };
        if !mods.is_empty() {
            if let Some(b) =
                self.literal_cc_modifier(owner, owner, "literal_target_cast_attributes", None, mods)
            {
                self.world.op[owner as usize]
                    .as_mut()
                    .unwrap()
                    .skill_buffs
                    .push(b);
            }
        }
        match p.kind {
            BloodGift => {
                let mut targets = self.prefab_target_allies(owner, false);
                targets.retain(|&t| t != owner);
                let mut chosen = vec![owner];
                if !targets.is_empty() {
                    chosen.push(targets[self.roll_index(targets.len())]);
                }
                for target in chosen {
                    // The target buff survives the cast and uses its recipient's
                    // own maximum HP, including allied summons.
                    let life = p.v("duration");
                    if let Some(buff) = self.literal_cc_modifier(
                        owner,
                        target,
                        "literal_random_blood_gift",
                        Some(life),
                        vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                    ) {
                        self.target_text_runtime.gifts.push(Gift {
                            owner,
                            target,
                            end: self.play_time + life,
                            next: self.play_time + p.v("interval"),
                            ratio: p.v("hp_ratio"),
                            interval: p.v("interval"),
                            buff,
                        });
                    }
                }
            }
            FlashStun => {
                for t in self.prefab_target_enemies(owner, false) {
                    self.literal_cc_status(owner, t, "stun", p.v("stun"));
                    self.literal_cc_status(owner, t, "silence", p.v("silence"));
                }
            }
            BlockedSlashes => {
                let mut targets = self.prefab_target_enemies(owner, true);
                targets.sort_by_key(|&t| {
                    (
                        self.world.blocked_by[t as usize] != Some(owner),
                        self.remaining_distance(t),
                        t,
                    )
                });
                targets.truncate(p.v("max_target").floor_int() as usize);
                for t in targets {
                    let key = if self.world.blocked_by[t as usize].is_some() {
                        "blkkgt_s_2[blocked].trig_cnt"
                    } else {
                        "blkkgt_s_2[not_blocked].trig_cnt"
                    };
                    for _ in 0..p.v(key).floor_int() {
                        if !self.world.alive[t as usize] {
                            break;
                        }
                        self.deal_damage(
                            owner,
                            t,
                            self.world.stats[owner as usize].atk.mul(p.v("dot_scale")),
                            DamageType::Physical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
            TrembleBuff => {
                for t in self.prefab_target_enemies(owner, true) {
                    self.literal_cc_status(owner, t, "disarmed_combat", p.v("not_combat"));
                }
            }
            ExchangeHealth => {
                let mut allies = self.prefab_target_allies(owner, true);
                allies.retain(|&t| t != owner);
                allies.sort_by_key(|&t| {
                    (
                        self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                        t,
                    )
                });
                if let Some(t) = allies.first().copied() {
                    let a =
                        self.world.hp[owner as usize].div(self.world.stats[owner as usize].max_hp);
                    let z = self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp);
                    self.world.hp[owner as usize] =
                        self.world.stats[owner as usize].max_hp.mul(z).max(Fp::ONE);
                    self.world.hp[t as usize] =
                        self.world.stats[t as usize].max_hp.mul(a).max(Fp::ONE);
                }
            }
            DroneWave => {
                for t in self.prefab_target_enemies(owner, false) {
                    // Drone identity is the authored filter tag, independently of
                    // flying motion (a levitating ground enemy remains non-drone).
                    let drone = self.world.unit_meta[t as usize]
                        .filter_tags
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case("drone"));
                    let scale = p.v(if drone {
                        "atk_scale[drone]"
                    } else {
                        "atk_scale[normal]"
                    });
                    self.deal_damage(
                        owner,
                        t,
                        self.world.stats[owner as usize].atk.mul(scale),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.literal_cc_status(
                        owner,
                        t,
                        if drone { "stun" } else { "root" },
                        p.v(if drone { "stun" } else { "frozen" }),
                    );
                }
            }
            MovementCurse => {
                let mut targets = self.prefab_target_enemies(owner, false);
                targets.truncate(p.v("max_target").floor_int() as usize);
                for t in targets {
                    if let Some(old) = self.target_text_runtime.curses.remove(&t) {
                        self.remove_buff(old.buff, "literal_rupture_refresh");
                    }
                    if let Some(buff) = self.literal_cc_modifier(
                        owner,
                        t,
                        "literal_movement_curse",
                        Some(p.v("duration")),
                        vec![(Attr::MoveSpeed, FormulaItem::Multiplier, p.v("move_speed"))],
                    ) {
                        self.target_text_runtime.curses.insert(
                            t,
                            Curse {
                                owner,
                                end: self.play_time + p.v("duration"),
                                next: self.play_time + p.v("interval"),
                                interval: p.v("interval"),
                                value: p.v("value"),
                                pos: self.world.pos[t as usize],
                                distance: Fp::ZERO,
                                buff,
                            },
                        );
                    }
                }
            }
            _ => {}
        }
        self.target_element_cast(owner, &p);
        self.target_tokens_cast(owner, &p);
        true
    }
    pub(crate) fn tick_prefab_target(&mut self) {
        let gifts = std::mem::take(&mut self.target_text_runtime.gifts);
        for mut g in gifts {
            if !self.world.alive[g.target as usize]
                || self.buffs.insts[g.buff as usize].finished && self.play_time < g.end
            {
                continue;
            }
            if self.play_time >= g.next && g.next <= g.end {
                g.next += g.interval;
                let u = g.target as usize;
                let pre = self.world.hp[u];
                let (hp, z) = self.try_set_hp_zero(
                    g.target,
                    pre,
                    pre - self.world.stats[u].max_hp.mul(g.ratio),
                );
                self.world.hp[u] = hp;
                self.post_hp_zero(g.target, z);
                if hp <= Fp::ZERO {
                    self.kill(g.target, Some(g.owner));
                }
            }
            if self.play_time < g.end {
                self.target_text_runtime.gifts.push(g);
            }
        }
        let curses = std::mem::take(&mut self.target_text_runtime.curses);
        for (t, mut c) in curses {
            if !self.world.alive[t as usize]
                || self.buffs.insts[c.buff as usize].finished && self.play_time < c.end
            {
                continue;
            }
            c.distance += crate::route::distance(c.pos, self.world.pos[t as usize]);
            c.pos = self.world.pos[t as usize];
            if self.play_time >= c.next || self.play_time >= c.end {
                c.next += c.interval;
                let distance = c.distance;
                c.distance = Fp::ZERO;
                if distance > Fp::ZERO {
                    self.deal_damage(
                        c.owner,
                        t,
                        distance.mul(c.value),
                        DamageType::True,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
            if self.play_time < c.end {
                self.target_text_runtime.curses.insert(t, c);
            }
        }
    }
    pub(crate) fn prefab_target_all_blocked(&self, owner: Uid) -> bool {
        self.prefab_target_active(owner)
            && self
                .prefab_target_plan(owner)
                .is_some_and(|p| p.kind == Kind::TrembleBuff)
    }

}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn ordinary_enemy_strike_consumes_a_layer_but_buff_damage_does_not() {
        use crate::{
            event::{NullSink, Side},
            snapshot::Snapshot,
        };
        let d = crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let mut s: Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        s.squad=vec![serde_json::from_value(serde_json::json!({"charId":"char_4225_tanya","evolvePhase":2,"level":1,"mainSkillLvl":10,"skillIndex":1,"potentialRank":0,"favorPoint":0})).unwrap()];
        s.deploy_script.truncate(1);
        s.deploy_script[0].char_id = "char_4225_tanya".into();
        s.skill_script.clear();
        let mut b = Battle::new(&d, &s, NullSink, false).unwrap();
        b.sched.done = true;
        b.cost = 9999;
        b.ops[0].skill.as_mut().unwrap().skill_type = crate::skill::SkillType::Manual;
        for _ in 0..120 {
            b.tick();
            if !b.live_ops.is_empty() {
                break;
            }
        }
        let owner = b.live_ops[0];
        let u = owner as usize;
        let cost = b.ops[0].skill.as_ref().unwrap().sp_cost;
        b.world.op[u].as_mut().unwrap().skill.as_mut().unwrap().sp = cost;
        assert!(b.cast_skill(owner, "manual"));
        let defense = b.world.stats[u].def;
        let mut attrs = b.world.attrs[u];
        attrs.raw[Attr::Atk.idx()] = Fp::from_int(100);
        attrs.recompute(std::iter::empty());
        let e = b.world.spawn(Side::Enemy, 0, b.world.pos[u], attrs);
        let eu = e as usize;
        b.world.enemy[eu] = Some(crate::world::EnemyComp {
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
        b.world.attack[eu] = b.world.attack[u];
        b.buffs.ensure_owner(e);
        b.deal_damage(e, owner, Fp::ONE, DamageType::True, Fp::ZERO, Fp::ZERO);
        assert_eq!(b.world.stats[u].def, defense);
        b.enemy_strike(
            e,
            owner,
            0,
            false,
            DamageType::True,
            super::super::combat::EnemyProj::Key(None),
            true,
        );
        assert!(
            b.world.stats[u].def < defense,
            "ordinary strike carries NORMAL identity"
        );
    }
}
