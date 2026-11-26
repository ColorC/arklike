//! [STUB Rogue4DLC2AmiyManager] Column work is an ordinary scheduled
//! environment effect. Ending the source Buff stops future columns; erased
//! terrain stays erased and a dead unit cannot consume life twice.
use crate::{
    battle::Battle,
    enemy_casting_seal::{self as seal, Cast, Plan},
    event::Sink,
    fp::Fp,
    systems::nodes::Ctx,
    world::{Uid, World},
};
impl<S: Sink> Battle<S> {
    pub(crate) fn init_casting_seal_environment(&mut self, key: &str) -> Result<bool, String> {
        let Some(config) = seal::config(key)? else {
            return Ok(false);
        };
        if self.enemy_casting_seals.systems.contains_key(key) {
            return Err(format!("seal environment {key} duplicate lifecycle"));
        }
        let spec = crate::systems::components::spec_of(
            &config.kill,
            crate::buff::SourceKind::Rune,
            &mut self.programs,
        );
        let id = self.buffs.register(spec);
        self.enemy_casting_seals.specs.insert(key.into(), id);
        self.enemy_casting_seals.systems.insert(key.into(), config);
        Ok(true)
    }
    pub(crate) fn run_casting_seal_op(&mut self, cx: &Ctx, p: &Plan) -> bool {
        let result = (|| -> Result<bool, String> {
            match p {
                Plan::Start {
                    key,
                    owner,
                    start,
                    end,
                    interval,
                } => {
                    let Some(source) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let config = self.enemy_casting_seals.systems.get(key).ok_or_else(|| {
                        format!("seal environment {key} was not constructed by its rune")
                    })?;
                    let mut columns = Vec::new();
                    // [STUB Rogue4DLC2AmiyManager] Text says gradually erase the
                    // field. Assumption: include both authored endpoint columns;
                    // wait one interval before each nonempty eligible column.
                    // Empty separator columns do not consume a field interval.
                    if *start < 0
                        || *end < 0
                        || *start >= self.level.width
                        || *end >= self.level.width
                    {
                        return Err("seal source column is outside the actual map".into());
                    }
                    let step = if end >= start { 1 } else { -1 };
                    let mut col = *start;
                    loop {
                        if (0..self.level.height).any(|row| {
                            let cell = crate::data::Cell { row, col };
                            !self.enemy_casting_seals.sealed.contains(&(row, col))
                                && self.level.tile(cell).is_some_and(|t| config.matches(t))
                        }) {
                            columns.push(col);
                        }
                        if col == *end {
                            break;
                        }
                        col += step;
                    }
                    let generation = self
                        .enemy_casting_seals
                        .generations
                        .entry(key.clone())
                        .or_default();
                    *generation = generation.wrapping_add(1);
                    let generation = *generation;
                    self.enemy_casting_seals.casts.insert(
                        key.clone(),
                        Cast {
                            source,
                            columns,
                            current: 0,
                            next: self.play_time + *interval,
                            interval: *interval,
                            generation,
                        },
                    );
                    Ok(true)
                }
                Plan::End { key } => {
                    if !self.enemy_casting_seals.systems.contains_key(key) {
                        return Err(format!("seal environment {key} missing"));
                    }
                    self.enemy_casting_seals.casts.remove(key);
                    let generation = self
                        .enemy_casting_seals
                        .generations
                        .entry(key.clone())
                        .or_default();
                    *generation = generation.wrapping_add(1);
                    Ok(true)
                }
                Plan::CharacterLike { target } => {
                    let Some(uid) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let meta = &self.world.unit_meta[uid as usize];
                    Ok(meta.actual_character
                        || self.world.op[uid as usize].is_some()
                        || matches!(
                            meta.native_kind,
                            "Character" | "Token" | "Trap" | "GiantTrap"
                        ))
                }
                // A6 g9e: Nodes.IsRallyPoint.Execute 11ef3b0, plain class
                // test. The serialized root class (token_native_roots) is the
                // RallyPoint identity, as act27_environment_battle uses it.
                Plan::RallyPoint { target } => {
                    let Some(uid) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    Ok(self.world.unit_meta[uid as usize].native_kind == "RallyPoint")
                }
                // A6 g9e: Nodes.CheckEnemyLevelType.Execute 11ce5f0. The cast
                // to Enemy follows act27_environment_battle's class order: an
                // actual Character, a RallyPoint or a Trap is not an Enemy.
                Plan::EnemyLevel { target, level } => {
                    let Some(uid) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let meta = &self.world.unit_meta[uid as usize];
                    if meta.actual_character || meta.native_kind == "RallyPoint" || meta.is_trap() {
                        return Ok(false);
                    }
                    let Some(enemy) = self.world.enemy[uid as usize] else {
                        return Ok(false);
                    };
                    let data = self
                        .level
                        .enemies
                        .get(enemy.template as usize)
                        .ok_or("CheckEnemyLevelType Enemy.data missing")?;
                    Ok(data.level_type == *level)
                }
            }
        })();
        match result {
            Ok(v) => v,
            Err(e) => {
                self.refuse(crate::backend::Mech::Component, format!("[STUB seal] {e}"));
                false
            }
        }
    }
    fn casting_seal_column(&mut self, key: &str, source: Uid, col: i32) -> Result<(), String> {
        let config = self
            .enemy_casting_seals
            .systems
            .get(key)
            .cloned()
            .ok_or("seal manager configuration missing")?;
        let spec = *self
            .enemy_casting_seals
            .specs
            .get(key)
            .ok_or("seal manager actual kill Buff spec missing")?;
        let cells = (0..self.level.height)
            .filter_map(|row| {
                let cell = crate::data::Cell { row, col };
                (!self.enemy_casting_seals.sealed.contains(&(row, col))
                    && self.level.tile(cell).is_some_and(|t| config.matches(t)))
                .then_some(cell)
            })
            .collect::<Vec<_>>();
        for cell in cells {
            let index = (cell.row * self.level.width + cell.col) as usize;
            // The native manager only authors buildableType0. Keep its real
            // passability and route map: no invented wall or route shortcut.
            self.level.tiles[index].buildable = config.buildable;
            self.enemy_casting_seals.sealed.insert((cell.row, cell.col));
            let units = self
                .world
                .registered_units
                .iter()
                .copied()
                .filter(|&uid| {
                    let u = uid as usize;
                    if !self.world.alive[u] || self.world.disappeared[u] {
                        return false;
                    }
                    let root = self.world.op[u]
                        .as_ref()
                        .map(|o| o.tile)
                        .or(self.world.motion[u].current_tile)
                        .unwrap_or_else(|| World::cell_of(self.world.pos[u]));
                    root == cell
                })
                .collect::<Vec<_>>();
            for uid in units {
                let epoch = self.node_refusal_epoch;
                // Actual serialized Buff branches protect the creator, charge
                // -5/-1 for its marked targets, exclude listed enemy IDs and
                // kill Characters/Tokens/Traps without a life-point charge.
                self.add_buff(spec, uid, Some(source));
                if self.node_refusal_epoch != epoch {
                    return Err("seal original kill Buff execution refused".into());
                }
            }
        }
        Ok(())
    }
    pub(crate) fn casting_seal_tick(&mut self) -> Result<(), String> {
        let keys = self
            .enemy_casting_seals
            .casts
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        for key in keys {
            let Some(mut cast) = self.enemy_casting_seals.casts.remove(&key) else {
                continue;
            };
            while cast.current < cast.columns.len() && cast.next <= self.play_time {
                let col = cast.columns[cast.current];
                self.casting_seal_column(&key, cast.source, col)?;
                cast.current += 1;
                cast.next += cast.interval;
                if self.enemy_casting_seals.generations.get(&key) != Some(&cast.generation) {
                    break;
                }
            }
            if cast.current < cast.columns.len()
                && self.enemy_casting_seals.generations.get(&key) == Some(&cast.generation)
            {
                self.enemy_casting_seals.casts.insert(key, cast);
            }
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        data::Cell,
        event::{NullSink, Side},
        world::EnemyComp,
    };
    const ENV: &str = "env_020_ro4dlc2_boss5";
    fn attrs() -> AttrSet {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        AttrSet::new(raw)
    }
    fn enemy(b: &mut Battle<NullSink>, key: &str, cell: Cell) -> Uid {
        let mut t = b.level.enemies[0].clone();
        t.key = key.into();
        t.prefab = key.into();
        t.comp = Default::default();
        t.talents.clear();
        t.skills.clear();
        let template = b.level.enemies.len();
        b.level.enemies.push(t);
        let uid = b
            .world
            .spawn(Side::Enemy, 1, crate::route::centre(cell), attrs());
        b.world.enemy[uid as usize] = Some(EnemyComp {
            template: template as u16,
            block_cost: 1,
            apply_way: 1,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.world.unit_meta[uid as usize].native_kind = "Enemy";
        b.world.unit_meta[uid as usize].id = key.into();
        b.buffs.ensure_owner(uid);
        b.sched.wave_live += 1;
        uid
    }
    fn mark(b: &mut Battle<NullSink>, uid: Uid, key: &str) {
        let id = b
            .buffs
            .register(BuffSpec::simple(key, SourceKind::EnemyTalent, None, vec![]));
        b.add_buff(id, uid, Some(uid));
    }
    fn field() -> (Battle<NullSink>, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        b.life = 20;
        b.relic_buff_event_runtime.shield = 0;
        for tile in &mut b.level.tiles {
            tile.buildable = 3;
            tile.passable_mask = 3;
            tile.advanced_buildable_mask = 1;
        }
        let owner = enemy(&mut b, "enemy_2092_skzamy", Cell { row: 0, col: 0 });
        mark(&mut b, owner, "enemy_amiy_passive");
        b.level.global_env_runes = vec![
            serde_json::json!({"key":"env_system_new","blackboard":[{"key":"key","value":0.,"valueStr":ENV}]}),
        ];
        b.init_environment_systems(crate::c10e_tests::data().unwrap());
        assert!(b.environments.failures.is_empty());
        assert!(b.enemy_casting_seals.systems.contains_key(ENV));
        (b, owner)
    }
    fn informer(b: &mut Battle<NullSink>, owner: Uid, start: f64, end: f64, interval: f64) -> u32 {
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy("enemy_2092_skzamy").unwrap(),
            "enemy_2092_skzamy",
        )
        .unwrap();
        let path = "enemy_2092_skzamy/Modes/s1/Body/Skills/DeepBreathS1";
        let raw = p
            .at(path)
            .filter(|c| c.class == "BuffDuringCastingFixed")
            .flat_map(|c| c.buffs.get("_buffs").into_iter().flatten())
            .find(|b| b.template == "enemy_amiy[inform_env_sys]")
            .unwrap();
        let cb = crate::component::bind_buff(
            raw,
            &|key| match key {
                "startCol" | "startcol" => Some(start),
                "endCol" | "endcol" => Some(end),
                "interval" => Some(interval),
                _ => None,
            },
            true,
            true,
        )
        .unwrap()
        .unwrap();
        let id = b.buffs.register(crate::systems::components::spec_of(
            &cb,
            SourceKind::Skill,
            &mut b.programs,
        ));
        b.add_buff(id, owner, Some(owner)).unwrap()
    }

    #[test]
    // TEXT enemy_2092_skzamy DeepBreathS2/S3/S4 "存续先兆：逐渐消灭所有场地及其上单位": actual mode skill rows own distinct timing; each casts through ordinary During Buff start/end and the real environment manager.
    fn later_mode_casts_use_their_real_intervals_and_stop_the_environment_on_end() {
        for (mode,start,interval,duration) in [(2,13,3.5,35),(3,24,6.,60),(4,24,6.,60)] {
            let (mut b,owner)=field();
            let mut snap=crate::c13_tests::basic();
            snap.level_id="Obt/Roguelike/RO4/level_rogue4_b-9".into();
            let level=crate::data::Level::load(crate::c10e_tests::data().unwrap(),&snap).unwrap();
            let mut template=level.enemies.into_iter().find(|t|t.prefab=="enemy_2092_skzamy").unwrap();
            let path=format!("enemy_2092_skzamy/Modes/s{mode}/Body/Skills/DeepBreathS{mode}");
            let plan=crate::enemy_casting_buff::compile_component(&template,&path).unwrap();
            assert_eq!(plan.duration,Fp::from_int(duration));
            // Isolate the active skill and its real named next-mode caller;
            // no unrelated skill or passive is ticked by this small field.
            template.skills.clear();
            let reborn_path=format!("enemy_2092_skzamy/Modes/s{mode}/Body/Talents/RebornS{mode}");
            template.comp.abilities.retain(|a|a.path=="enemy_2092_skzamy/Talents/Blink2"||a.path==reborn_path);
            template.comp.mode_slot.clear();
            let ti=b.world.enemy[owner as usize].unwrap().template as usize;
            b.level.enemies[ti]=template;
            b.register_comp_specs();
            b.comp_on_spawn(owner);
            b.world.comp[owner as usize].as_mut().unwrap().mode=(mode-1) as u8;
            b.level.width=36;
            let mut tile=b.level.tiles[0].clone();
            tile.buildable=0;tile.passable_mask=0;tile.advanced_buildable_mask=0;
            b.level.tiles=vec![tile.clone();(b.level.width*b.level.height) as usize];
            for col in [start,start+1] {
                let index=(b.level.width+col) as usize;
                b.level.tiles[index].buildable=3;
                b.level.tiles[index].passable_mask=3;
                b.level.tiles[index].advanced_buildable_mask=1;
            }
            let first=enemy(&mut b,"text-later-mode-first",Cell{row:1,col:start});
            let later=enemy(&mut b,"text-later-mode-next",Cell{row:1,col:start+1});
            let epoch=b.node_refusal_epoch;
            assert!(b.casting_start_plan(owner,1000,None,std::sync::Arc::new(plan)),"{:?}",b.refused);
            let cast=&b.enemy_casting_seals.casts[ENV];
            assert_eq!(cast.interval,Fp::from_data(interval));
            assert_eq!(cast.columns,vec![start,start+1]);
            assert!(b.buffs.contains_enabled(owner,"enemy_amiy[sp_recover_stop]",None));
            b.play_time=Fp::from_data(interval-0.001);
            b.casting_seal_tick().unwrap();
            assert!(b.world.alive[first as usize]);
            b.play_time=Fp::from_data(interval);
            b.casting_seal_tick().unwrap();
            assert!(!b.world.alive[first as usize]);
            assert!(b.world.alive[later as usize]);
            assert_eq!(b.life,19);
            assert_eq!(b.level.tile(Cell{row:1,col:start}).unwrap().buildable,0);
            b.play_time=Fp::from_data(interval*2.);
            b.casting_seal_tick().unwrap();
            assert!(!b.world.alive[later as usize]);
            assert_eq!(b.life,18);
            b.play_time=Fp::from_int(duration);
            b.enemy_casting_tick(owner);
            b.flush_finished_buffs_native(owner);
            assert!(!b.buffs.contains_enabled(owner,"enemy_amiy[sp_recover_stop]",None));
            assert!(!b.buffs.contains_enabled(owner,"enemy_amiy[inform_env_sys]",None));
            assert!(!b.enemy_casting_seals.casts.contains_key(ENV));
            if mode==2 {
                assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,2,
                    "the original trigger_blink_2 event switches to the next mode");
            } else {
                assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,(mode-1) as u8,
                    "these modes switch on their authored rebirth, not a fabricated cast-end callback");
                // TEXT enemy_2092_skzamy RebornS3/RebornS4 "生命值归零后进入下一阶段": the real rebirth handle owns the transition and its 10/2.5-second wait; the ended seal must not restart.
                b.world.hp[owner as usize]=Fp::ZERO;
                assert!(b.comp_try_fake_death(owner,None),"{:?}",b.refused);
                assert!(b.reborning(owner));
                assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,mode as u8);
                let wait=Fp::from_data(if mode==3 {10.}else{2.5});
                assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().reborn_left,Some(wait));
                b.play_time+=wait+Fp::from_data(0.001);
                b.dt=wait+Fp::from_data(0.001);
                b.comp_reborn_tick(owner);
                assert!(!b.reborning(owner),"{:?}",b.refused);
                assert_eq!(b.world.hp[owner as usize],b.world.stats[owner as usize].max_hp);
                assert!(!b.enemy_casting_seals.casts.contains_key(ENV));
            }
            assert_eq!(b.node_refusal_epoch,epoch,"{:?}",b.refused);
        }
    }
    #[test]
    // TEXT enemy_2092_skzamy DeepBreath "逐渐消灭所有场地及其上单位，每消灭昔日道标或敌人扣对应目标生命值": actual Env rune, original During Buff start/end and complete kill template share the normal AddBuff/InstantKill/life paths.
    fn actual_informer_seals_columns_kills_original_target_classes_and_stops_on_finish() {
        let (mut b, owner) = field();
        let cell = Cell { row: 1, col: 1 };
        let normal = enemy(&mut b, "seal-ordinary-enemy", cell);
        let boss = enemy(&mut b, "seal-marked-boss", cell);
        mark(&mut b, boss, "enemy_rogue4_dlc2_passive_boss");
        let except = enemy(&mut b, "enemy_3001_upeopl", cell);
        let protected = enemy(&mut b, "seal-protected", cell);
        mark(&mut b, protected, "enemy_amiy_passive");
        let ally = b
            .world
            .spawn(Side::Ally, 1, crate::route::centre(cell), attrs());
        b.world.unit_meta[ally as usize].native_kind = "Character";
        b.world.unit_meta[ally as usize].actual_character = true;
        b.buffs.ensure_owner(ally);
        let later = enemy(&mut b, "seal-later-enemy", Cell { row: 1, col: 2 });
        let excluded_cell = Cell { row: 0, col: 1 };
        let excluded = enemy(&mut b, "seal-on-unverified-tile", excluded_cell);
        let i = (excluded_cell.row * b.level.width + excluded_cell.col) as usize;
        b.level.tiles[i].buildable = 0;
        b.level.tiles[i].passable_mask = 0;
        b.level.tiles[i].advanced_buildable_mask = 0;
        let live = informer(&mut b, owner, 1., 2., 1.);
        b.play_time = Fp::from_data(0.999);
        b.casting_seal_tick().unwrap();
        assert!(b.world.alive[normal as usize]);
        assert_eq!(b.life, 20);
        assert_eq!(b.level.tile(cell).unwrap().buildable, 3);
        b.play_time = Fp::ONE;
        b.casting_seal_tick().unwrap();
        for uid in [normal, boss, except, ally] {
            assert!(
                !b.world.alive[uid as usize],
                "original target UID {uid} must finish"
            );
        }
        for uid in [owner, protected, later, excluded] {
            assert!(b.world.alive[uid as usize]);
        }
        assert_eq!(
            b.life, 14,
            "normal -1 plus marked boss -5; exempt ID and Character cost no life"
        );
        assert_eq!(b.level.tile(cell).unwrap().buildable, 0);
        assert_eq!(b.level.tile(cell).unwrap().passable_mask, 3);
        b.remove_buff(live, "text_interrupt");
        b.flush_finished_buffs_native(owner);
        assert!(b.enemy_casting_seals.casts.is_empty());
        b.play_time = Fp::from_int(2);
        b.casting_seal_tick().unwrap();
        assert!(b.world.alive[later as usize]);
        assert_eq!(b.level.tile(Cell { row: 1, col: 2 }).unwrap().buildable, 3);
        assert_eq!(b.life, 14);
        assert_eq!(
            b.level.tile(cell).unwrap().buildable,
            0,
            "interruption does not recreate erased terrain"
        );
        let next = informer(&mut b, owner, 1., 2., 1.);
        b.play_time = Fp::from_int(3);
        b.casting_seal_tick().unwrap();
        assert!(!b.world.alive[later as usize]);
        assert_eq!(b.life, 13);
        b.play_time = Fp::from_int(4);
        b.casting_seal_tick().unwrap();
        assert_eq!(b.life, 13, "a finished cell/target cannot charge twice");
        b.remove_buff(next, "text_finish");
        b.flush_finished_buffs_native(owner);
    }
    #[test]
    // TEXT RO4DLC2TriggerBossSealTileSkill interval "逐渐消灭": malformed columns/zero interval reject; an uncreated environment is not reported as a successful cast.
    fn required_environment_and_authored_interval_are_real_conditions() {
        let node = serde_json::json!({"_evnSysKey":ENV,"_target":"TARGET","_startColKey":"startCol","_endColKey":"endCol","_intervalKey":"interval"});
        assert!(
            seal::compile("RO4DLC2TriggerBossSealTileSkill", &node, &|key| match key {
                "startCol" => Some(1.5),
                "endCol" => Some(2.),
                "interval" => Some(1.),
                _ => None,
            })
            .is_err()
        );
        assert!(
            seal::compile("RO4DLC2TriggerBossSealTileSkill", &node, &|key| match key {
                "startCol" => Some(1.),
                "endCol" => Some(2.),
                "interval" => Some(0.),
                _ => None,
            })
            .is_err()
        );
        let (mut b, owner) = field();
        b.enemy_casting_seals.systems.clear();
        let p = seal::compile("RO4DLC2TriggerBossSealTileSkill", &node, &|key| match key {
            "startCol" => Some(1.),
            "endCol" => Some(2.),
            "interval" => Some(1.),
            _ => None,
        })
        .unwrap();
        assert!(!b.run_list(
            &Ctx {
                target: Some(owner),
                ..Default::default()
            },
            &[crate::nodes::Op::CastingSeal(Box::new(p))]
        ));
        assert!(b.enemy_casting_seals.casts.is_empty());
    }
}
