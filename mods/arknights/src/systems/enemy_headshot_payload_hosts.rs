//! [STUB enemy_spmode_check] Ammunition-dependent ordinary attack mode.
//! Hit effects stay on the existing Buff and projectile hosts.
use crate::{battle::Battle, event::Sink, fp::Fp, world::Uid};

impl<S: Sink> Battle<S> {
    /// [STUB enemy_spmode_check] Text: carrying ammunition enables enhanced
    /// attacks; depleted stock restores ordinary attacks. Select before target
    /// search. An already started cast retains its own plan through its shot.
    pub(crate) fn headshot_prepare_mode(&mut self, owner: Uid) {
        let Some(e) = self.world.enemy[owner as usize] else {
            return;
        };
        if !self.level.enemies[e.template as usize].comp.headshot_ammo
            || self.world.esm[owner as usize].casting != 0
        {
            return;
        }
        let desired = u8::from(self.world.enemy_sp[owner as usize] >= Fp::ONE);
        if self.world.comp[owner as usize]
            .as_ref()
            .is_some_and(|s| s.mode_known && s.mode_present && s.mode != desired)
        {
            self.comp_switch_mode(owner, desired, "headshot_ammunition");
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        event::{NullSink, Side},
    };
    #[test]
    // TEXT ShotBuff headshot_sp "携带弹药时强化攻击": the ordinary spawn and update select the loaded mode before the first shot and spend real SP.
    fn real_spawn_selects_ammunition_mode_before_the_first_projectile() {
        let data = crate::c10e_tests::data().unwrap();
        let mut s = crate::c13_tests::basic();
        s.level_id = "Obt/Roguelike/RO4/level_rogue4_6-2".into();
        s.deploy_script.clear();
        s.skill_script.clear();
        let mut b = Battle::new(data, &s, NullSink, false).unwrap();
        b.sched.done = true;
        b.refused.clear();
        let ti = b
            .level
            .enemies
            .iter()
            .position(|t| t.prefab == "enemy_1216_cansld")
            .unwrap();
        let route = b.level.routes.iter().position(Option::is_some).unwrap();
        b.spawn_at(
            ti,
            route,
            (Fp::from_int(2), Fp::from_int(2)),
            0,
            Fp::ZERO,
            Fp::ZERO,
            (0, 0, 0),
            None,
        );
        let owner = *b.live_enemies.last().unwrap();
        b.world.mover[owner as usize] = None;
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
        let target = b.world.spawn(
            Side::Ally,
            1,
            (Fp::from_int(4), Fp::from_int(2)),
            AttrSet::new(raw),
        );
        b.buffs.ensure_owner(target);
        b.world.blocked_by[owner as usize] = Some(target);
        assert_eq!(b.world.enemy_sp[owner as usize], Fp::from_int(2));
        for _ in 0..100 {
            b.tick();
            if !b.projectiles.is_empty() {
                break;
            }
        }
        assert!(!b.projectiles.is_empty(), "{:?}", b.refused);
        assert_eq!(b.world.enemy_sp[owner as usize], Fp::ONE);
        assert_eq!(b.world.hp[target as usize], Fp::from_int(10000));
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
}
