//! Review round 4: an enemy RangedAttack's `_activeBuffs` go with its own
//! cast only. `enemy_2050_smsha` (level_rogue3_b-2) has two RangedAttack
//! normal-attack abilities in its Default mode, `_attack` (Body/Attack) and
//! `_combat` (Body/Combat), each with `_activeBuffs` [e2c_cold]. Its
//! projectile is made by RangedAttack.CreateProjectile with the
//! casting ability as the source ability, and the ability's list is the one
//! AbilityStandard.OnSpellStart captures, so one hit lays one
//! e2c_cold. The earlier pass laid both lists: the second e2c_cold found
//! the first and froze the target on the first hit (sim 171219-...-007
//! frame 902), while the device trace (battle-trace-007) shows the target
//! char_1045_svash2 with e2c_cold alone and no e2c_freeze.

use crate::battle::{Battle, BattleOpts};
use crate::event::Side;
use crate::fp::Fp;
use crate::systems::projectile::{PacketAtk, Payload};
use crate::world::Uid;

type B = Battle<crate::event::NullSink>;

const ATTACK: &str = "enemy_2050_smsha/Modes/Default/Body/Attack";
const COMBAT: &str = "enemy_2050_smsha/Modes/Default/Body/Combat";

fn setup() -> Option<(B, Uid, Uid)> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_b-2", "rogue_3");
    let mut b = Battle::new_with(d, &s, crate::event::NullSink, false, BattleOpts::default()).ok()?;
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_2050_smsha")?;
    let mut spawn = None;
    for _ in 0..600 {
        b.tick();
        if let Some(&u) = b.live_enemies.iter().find(|&&u| b.world.enemy[u as usize].is_some_and(|e| e.template as usize == t)) {
            spawn = Some(u);
            break;
        }
    }
    let u = spawn?;
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
    let pos = b.world.pos[u as usize];
    let p = b.world.spawn(Side::Ally, 0, (pos.0 + Fp::from_int(2), pos.1), AttrSet::new(raw));
    // Not in live_ops: the smsha's own range search reads operator
    // components, which the probe has none of.
    b.buffs.ensure_owner(p);
    Some((b, u, p))
}

fn count(b: &B, u: Uid, key: &str) -> usize {
    b.buffs.by_owner.get(u as usize).map_or(0, |l| l.iter().filter(|&&x| {
        let i = &b.buffs.insts[x as usize];
        !i.finished && b.buffs.specs[i.spec as usize].key == key
    }).count())
}

fn shoot(b: &mut B, u: Uid, p: Uid, own: Option<Vec<crate::buff::SpecId>>) {
    let spec = b.projectile_spec("projectile_enemy_smsha").expect("smsha projectile");
    let payload = Payload::Packet { element: None, atk: PacketAtk::Cached(Fp::from_int(10)), dtype: crate::data::DamageType::Magical, penetrate_ratio: Fp::ZERO, penetrate_fixed: Fp::ZERO, heal: false, enemy_callbacks: true, own_buffs: own, attachment: false };
    let pos = b.world.pos[u as usize];
    b.spawn_projectile(spec, Some(u), p, pos, payload);
    let full = b.world.hp[p as usize];
    for _ in 0..60 {
        b.tick();
        if b.world.hp[p as usize] < full {
            return;
        }
    }
    panic!("the projectile reached");
}

#[test]
fn each_ranged_normal_attack_owns_one_cold_list() {
    let Some((b, u, _)) = setup() else { return };
    let a = b.comp_normal_attack_buffs(u, ATTACK);
    let c = b.comp_normal_attack_buffs(u, COMBAT);
    assert_eq!(a.len(), 1);
    assert_eq!(c.len(), 1);
    assert_eq!(b.buffs.specs[a[0] as usize].key, "e2c_cold");
    assert_eq!(b.buffs.specs[c[0] as usize].key, "e2c_cold");
}

#[test]
fn one_hit_lays_one_cold_and_does_not_freeze() {
    let Some((mut b, u, p)) = setup() else { return };
    let own = b.comp_normal_attack_buffs(u, ATTACK);
    shoot(&mut b, u, p, Some(own));
    assert_eq!(count(&b, p, "e2c_cold"), 1);
    assert_eq!(count(&b, p, "e2c_freeze"), 0, "a single cold does not freeze");
}

#[test]
fn the_historical_pass_froze_on_the_first_hit() {
    // own_buffs None keeps the every-AttachOnHit pass (both lists).
    let Some((mut b, u, p)) = setup() else { return };
    shoot(&mut b, u, p, None);
    assert_eq!(count(&b, p, "e2c_freeze"), 1);
}
