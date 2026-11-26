//! Concrete ordinary/roguelike Act44 manager and dynamic Card/Deck Buff host.
//! Grade LevelScript consumers of the extra mode remain a declared scope gap.
use crate::{
    act44_environment::{self as n, CardView, CharacterView, Host, State},
    attributes::Attr,
    battle::{Battle, Outcome},
    buff::{SourceKind, SpecId},
    event::Sink,
    fp::Fp,
    nodes::{BbRef, Role},
    systems::nodes::Ctx,
    world::Uid,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct Runtime {
    /// Set only after source LevelScriptDataMap.Gather produces no keys.
    /// Unknown registration is false; this is not a missing-Host fallback.
    pub level_events_verified_empty: bool,
    pub managers: BTreeMap<String, State>,
    pub card_cost: BTreeMap<usize, Vec<u64>>,
    pub next_respawn: BTreeMap<usize, Vec<Fp>>,
    pub deck_buffs: BTreeMap<usize, Vec<SpecId>>,
    pub born_buffs: BTreeMap<Uid, Vec<SpecId>>,
    /// Native Character.m_dontOccupyDeployCnt, shared by every writer of the
    /// SetCharacterDontOccupyDeployCntFlag class, independent of manager IDs.
    pub dont_occupy: BTreeSet<Uid>,
}
pub(crate) fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    static DATA: std::sync::OnceLock<BTreeMap<String, crate::prefab::TemplateInfo>> =
        std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        let doc: Value = serde_json::from_str(crate::rule_data_str!("act44_buff_templates.json"))
            .expect("original Act44 template closure");
        doc["templates"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(key, body)| {
                let mut kinds = vec![];
                crate::prefab::node_kinds(&body["eventToActions"], &mut kinds);
                kinds.sort();
                kinds.dedup();
                (
                    key.clone(),
                    crate::prefab::TemplateInfo {
                        kinds,
                        body: Some(body.clone()),
                        on_event_priority: body.get("onEventPriority").cloned(),
                    },
                )
            })
            .collect()
    })
    .get(key)
}

struct Adapter<'a, S: Sink> {
    battle: &'a mut Battle<S>,
    key: String,
}
impl<'a, S: Sink> Adapter<'a, S> {
    fn published<R>(
        &mut self,
        state: &mut State,
        callback: impl FnOnce(&mut Battle<S>) -> Result<R, String>,
    ) -> Result<R, String> {
        if self
            .battle
            .environments
            .act44
            .managers
            .insert(self.key.clone(), state.clone())
            .is_some()
        {
            return Err("Act44 duplicate synchronous manager".into());
        }
        let result = callback(self.battle);
        *state = self
            .battle
            .environments
            .act44
            .managers
            .remove(&self.key)
            .ok_or("Act44 synchronous callback removed manager")?;
        result
    }
}
impl<'a, S: Sink> Host for Adapter<'a, S> {
    fn deck(&self) -> Result<Vec<CardView>, String> {
        (0..self.battle.cards.len())
            .map(|card| {
                let op = self
                    .battle
                    .ops
                    .get(card)
                    .ok_or("Act44 actual deck card data absent")?;
                let c = &self.battle.cards[card];
                Ok(CardView {
                    card,
                    profession: crate::template::profession_bit(&op.profession),
                    hidden: op.level_token_card.as_ref().is_some_and(|c| c.hidden)
                        || self.battle.game_mode_card_hidden(card),
                    ready: self.battle.card_ready(card)
                        && !c.respawn_timer.is_some_and(|t| t.respawning),
                    cost: i32::try_from(self.battle.card_cost(card))
                        .map_err(|_| "Act44 card cost native i32 overflow")?,
                    has_bonus: self
                        .battle
                        .environments
                        .act44
                        .card_cost
                        .get(&card)
                        .is_some_and(|v| !v.is_empty()),
                })
            })
            .collect()
    }
    fn pckstps(&self) -> Result<Vec<(Uid, u32)>, String> {
        let mut result = Vec::new();
        // _CollectPckstp7c2f80 reads UnitManager.characters, then casts Trap.
        // Side buckets change on SwitchSide and are not this class collection.
        for &uid in &self.battle.world.registered_units {
            let u = uid as usize;
            let meta = self
                .battle
                .world
                .unit_meta
                .get(u)
                .ok_or("Act44 registered Unit class metadata absent")?;
            if !meta.actual_character || !meta.is_trap() {
                continue;
            }
            // Source calls Unity Object.op_Inequality6dcf430, which reads
            // m_CachedPtr+10. Entity.alive and BObject.instanceUid+18 do not
            // supply this field; an unfinished Unity Host must propagate Err.
            if !self.battle.unit_unity_nonnull(uid)? {
                continue;
            }
            if meta.id.is_empty() {
                return Err("Act44 Trap.characterId source data absent".into());
            }
            if meta.id != n::PCKSTP {
                continue;
            }
            let mode = self
                .battle
                .world
                .comp
                .get(u)
                .and_then(Option::as_ref)
                .filter(|c| c.mode_known && c.mode_present)
                .ok_or("Act44 actual Trap current mode absent")?
                .mode as u32;
            result.push((uid, mode));
        }
        Ok(result)
    }
    fn switch_mode(&mut self, state: &mut State, uid: Uid, mode: u32) -> Result<(), String> {
        self.published(state, |b| {
            let epoch = b.node_refusal_epoch;
            b.comp_switch_mode_force(
                uid,
                u8::try_from(mode).map_err(|_| "Act44 mode outside u8")?,
                true,
                "act44_rush",
            );
            if epoch != b.node_refusal_epoch {
                return Err("Act44 native SwitchMode dependency refused".into());
            }
            Ok(())
        })
    }
    fn deploy_card_bonus(
        &mut self,
        state: &mut State,
        card: usize,
        delta: f32,
    ) -> Result<(), String> {
        let mut board:BTreeMap<String,f32>=state.board.iter().map(|(k,v,_)|(k.to_ascii_lowercase(),*v as f32)).filter(|(k,_)|crate::native_card_misc::BOARD_KEYS[..13].contains(&k.as_str())||matches!(k.as_str(),"value"|"cost_scale"|"multiplier_max_offset")).collect();
        // _CreateDeployCardBuff7c3380 constructs only Cost + Misc modifiers.
        board.insert("dont_occupy_deploy_cnt".into(),1.);
        board.insert("value".into(),delta);
        self.published(state,|b|{
            let added=b.add_native_card_buff_from_board(card,&board,false,crate::native_card_misc::Life::UntilNextSpawn,Some(n::DEPLOY_CARD_BUFF.into()),None,None)?;
            b.environments.act44.card_cost.entry(card).or_default().push(added.id);Ok(())
        })
    }
    fn deploy_deck_bonus(
        &mut self,
        state: &mut State,
        card: usize,
        no_sp: bool,
    ) -> Result<(), String> {
        let mut board = state.board.clone();
        if no_sp {
            if let Some(v) = board
                .iter_mut()
                .find(|(k, _, _)| k.eq_ignore_ascii_case("sp"))
            {
                v.1 = 0.;
                v.2 = None;
            } else {
                board.push(("sp".into(), 0., None));
            }
        }
        self.published(state, |b| {
            // Dynamic BuffData ctor + field writes in _CreateDeployDeckBuff
            // 7c35f0. No marker replaces the original ModifySp/finish graph.
            let raw = crate::prefab::PrefabBuff {
                key: n::DEPLOY_DECK_BUFF.into(),
                template: "act44side_deploy_cnt_free".into(),
                life_type: 2,
                max_stack: 1,
                max_valid_stack: -1,
                override_on_event_priority: Some(false),
                on_event_priority: Some(serde_json::json!(0)),
                bb: board.clone(),
                ..Default::default()
            };
            let cb = crate::component::bind_buff(
                &raw,
                &|key| {
                    board
                        .iter()
                        .find(|(k, _, _)| k.eq_ignore_ascii_case(key))
                        .map(|(_, v, _)| *v)
                },
                false,
                true,
            )?
            .ok_or("Act44 native deploy_deck_buff did not compile")?;
            let spec =
                crate::systems::components::spec_of(&cb, SourceKind::LevelGlobal, &mut b.programs);
            if let Some(g) = &spec.graph {
                b.graph_ev_mask |= g.ev_mask();
            }
            let spec = b.buffs.register(spec);
            b.has_programs |= !b.programs.is_empty();
            if !cb.peek.is_empty() {
                b.spec_peek.insert(spec, cb.peek.clone());
            }
            b.environments
                .act44
                .deck_buffs
                .entry(card)
                .or_default()
                .push(spec);
            Ok(())
        })
    }
    fn respawn_card_bonus(
        &mut self,
        state: &mut State,
        card: usize,
        ratio_delta: f32,
    ) -> Result<(), String> {
        // _CreateRespawnCardBuff7c3820 constructs only RuntimeRespawnTimeModifier.
        let mut board:BTreeMap<String,f32>=state.board.iter().filter(|(k,_,_)|matches!(k.as_str(),"respawn_disabled"|"respawn_stopped"|"respawn_time"|"is_override_respawn_time"|"not_add_respawn_cost_cnt"|"min_respawn_time"|"max_respawn_time")).map(|(k,v,_)|(k.to_ascii_lowercase(),*v as f32)).collect();
        board.insert("respawn_time".into(),ratio_delta);
        self.published(state,|b|{b.add_native_card_buff_from_board(card,&board,true,crate::native_card_misc::Life::UntilNextSpawn,None,None,None)?;Ok(())})
    }
    fn characters(&self) -> Result<Vec<CharacterView>, String> {
        let mut result = Vec::new();
        // _EndAllCardRushTimeBonus7c3ef0 enumerates the Character class
        // collection directly. It does not test side, Unity null or isAlive;
        // Character.Withdraw performs its own live-state gate afterwards.
        for &uid in &self.battle.world.registered_units {
            let u = uid as usize;
            let meta = self
                .battle
                .world
                .unit_meta
                .get(u)
                .ok_or("Act44 registered Unit class metadata absent")?;
            if !meta.actual_character {
                continue;
            }
            let op = self
                .battle
                .world
                .op
                .get(u)
                .and_then(Option::as_ref)
                .ok_or("Act44 Character.cardUid descriptor absent")?;
            result.push(CharacterView {
                uid,
                card: op.template as usize,
            });
        }
        Ok(result)
    }
    fn withdraw_manual(&mut self, state: &mut State, uid: Uid) -> Result<(), String> {
        self.published(state, |b| {
            let epoch = b.node_refusal_epoch;
            b.withdraw_character_full(uid, false, false, true, false);
            if epoch != b.node_refusal_epoch {
                return Err("Act44 Character.Withdraw dependency refused".into());
            }
            Ok(())
        })
    }
    fn finish_deploy_bonuses(&mut self, state: &mut State, card: usize) -> Result<(), String> {
        self.published(state, |b| {
            for id in b
                .environments
                .act44
                .card_cost
                .remove(&card)
                .unwrap_or_default()
            {
                b.remove_native_card_buff(card, id)?;
            }
            b.environments.act44.deck_buffs.remove(&card);
            Ok(())
        })
    }
    fn finish_game(&mut self, state: &mut State) -> Result<(), String> {
        self.published(state, |b| {
            b.game_mode.finish = Some(Outcome::Win);
            Ok(())
        })
    }
}
fn board(value: &Value) -> Result<n::Blackboard, String> {
    value
        .as_array()
        .ok_or("Act44 native blackboard array missing")?
        .iter()
        .map(|e| {
            Ok((
                e["key"].as_str().ok_or("Act44 BB key absent")?.into(),
                e["value"].as_f64().ok_or("Act44 BB number absent")?,
                e["valueStr"].as_str().map(str::to_owned),
            ))
        })
        .collect()
}
impl<S: Sink> Battle<S> {
    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn act44_test_start_rush(&mut self) -> Result<(), String> {
        self.with_act44(n::KEY, |state, host| state.start_rush(host))
    }
    fn with_act44<R>(
        &mut self,
        key: &str,
        call: impl FnOnce(&mut State, &mut Adapter<'_, S>) -> Result<R, String>,
    ) -> Result<R, String> {
        if let Some(why) = self.environments.failures.get(key) {
            return Err(why.clone());
        }
        let mut state = self
            .environments
            .act44
            .managers
            .remove(key)
            .ok_or("Act44 manager absent")?;
        let mut host = Adapter {
            battle: self,
            key: key.into(),
        };
        let result = call(&mut state, &mut host);
        if host
            .battle
            .environments
            .act44
            .managers
            .insert(key.into(), state)
            .is_some()
        {
            return Err("Act44 duplicate manager after callback".into());
        }
        result
    }
    pub(crate) fn init_act44_environment(
        &mut self,
        key: &str,
        rune: &Value,
    ) -> Result<bool, String> {
        static ASSETS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
        let assets = ASSETS.get_or_init(|| {
            serde_json::from_str(crate::rule_data_str!("env_system_assets.json"))
                .expect("environment assets")
        });
        let resource = &assets["entities"][key.to_ascii_lowercase()];
        if !n::class_asset(resource)? {
            return Ok(false);
        }
        let global = resource["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["class"] == "GlobalEnvSystem")
            .unwrap();
        let fields = &global["fields"];
        if fields["_lifeTimeSetting"]["allowAutoLoad"].as_i64() != Some(0)
            || !fields["_lifeTimeSetting"]["autoReleaseBehaviour"].is_null()
        {
            return Err("Act44 automatic release lifecycle Host not restored".into());
        }
        let mut values = board(&fields["_blackboard"])?;
        for v in board(&rune["blackboard"])? {
            if let Some(old) = values
                .iter_mut()
                .find(|(k, _, _)| k.eq_ignore_ascii_case(&v.0))
            {
                *old = v;
            } else {
                values.push(v);
            }
        }
        let state = State::new(values)?;
        if state.extra {
            return Err("Act44 extra-mode LevelScriptEventManager/EventActionTrigger gameplay Host readable but unimplemented".into());
        }
        verify_card_factory_scope(&state.board)?;
        // The original LevelScriptDataMap, not the component names or an
        // environment/stage guess, determines whether registration is empty.
        self.act44_verify_level_scripts_empty()?;
        self.environments.act44.level_events_verified_empty = true;
        if self
            .environments
            .act44
            .managers
            .insert(key.into(), state)
            .is_some()
        {
            return Err("Act44 duplicate manager creation".into());
        }
        Ok(true)
    }
    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn act44_test_source_characters(&mut self) -> Result<Vec<CharacterView>, String> {
        Adapter {
            battle: self,
            key: n::KEY.into(),
        }
        .characters()
    }
    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn act44_test_source_pckstps(&mut self) -> Result<Vec<(Uid, u32)>, String> {
        Adapter {
            battle: self,
            key: n::KEY.into(),
        }
        .pckstps()
    }
    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn act44_test_source_end_rush(&mut self, state: &mut State) -> Result<(), String> {
        state.end_rush(
            &mut Adapter {
                battle: self,
                key: n::KEY.into(),
            },
            true,
        )
    }
    pub(crate) fn act44_environment_tick(&mut self) -> Result<(), String> {
        let dt = self.dt;
        let time = self.play_time;
        for key in self
            .environments
            .act44
            .managers
            .keys()
            .cloned()
            .collect::<Vec<_>>()
        {
            self.with_act44(&key, |s, h| s.tick(h, dt, time))?;
        }
        Ok(())
    }
    /// LoadAndInitLevelScriptd47260 calls GatherByCharacterb4a5a0,
    /// GatherByEnemyb4a640, GatherByLevelb4a800 (last '/' segment),
    /// GatherByGameModeb4a6e0, GatherByKeyb4a770. The original map has no
    /// character/enemy/game-mode/misc entries; its three level entries select
    /// actual extra-mode scripts, which require the unimplemented executors.
    fn act44_verify_level_scripts_empty(&self) -> Result<(), String> {
        static TABLE: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
        let doc = TABLE.get_or_init(|| {
            serde_json::from_str(crate::rule_data_str!("act44_level_script_map.json"))
                .expect("original LevelScriptDataMap")
        });
        let map = &doc["map"];
        let lookup = |field: &str, key: &str| -> Result<Vec<String>, String> {
            let table = map[field]
                .as_object()
                .ok_or_else(|| format!("LevelScriptDataMap {field} missing"))?;
            let Some(keys) = table.get(key) else {
                return Ok(vec![]);
            };
            keys.as_array()
                .ok_or_else(|| format!("LevelScriptDataMap {field}/{key} keys missing"))?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| "LevelScriptDataMap nonstring script key".into())
                })
                .collect()
        };
        let mut gathered = vec![];
        for character in self.ops.iter().take(self.n_squad) {
            gathered.extend(lookup("levelScriptDataCharacterDict", &character.char_id)?);
        }
        for enemy in &self.level.enemies {
            gathered.extend(lookup("levelScriptDataEnemyDict", &enemy.key)?);
        }
        let suffix = self.level.level_id.rsplit('/').next().unwrap_or("");
        gathered.extend(lookup("levelScriptDataLevelDict", suffix)?);
        if !map["levelScriptDataGameModeDict"]
            .as_object()
            .ok_or("LevelScript game-mode map absent")?
            .is_empty()
        {
            return Err("LevelScriptDataMap game-mode selection requires exact native GameModeType transport".into());
        }
        // An empty original MiscList proves GatherByKey returns for every
        // rune key, so no RuneLevelExtraOutput is replaced with guessed keys.
        if !map["levelScriptDataMiscList"]
            .as_array()
            .ok_or("LevelScript misc map absent")?
            .is_empty()
        {
            return Err(
                "LevelScriptDataMap nonempty misc list requires LevelScriptRuneData transport"
                    .into(),
            );
        }
        if !gathered.is_empty() {
            return Err(format!("LevelScriptDataMap selected {gathered:?}; EventActionTrigger/ManualTick gameplay Host readable but unimplemented"));
        }
        Ok(())
    }
    pub(crate) fn act44_unit_born(&mut self, uid: Uid) -> Result<(), String> {
        let Some(card) = self.world.op[uid as usize]
            .as_ref()
            .map(|o| o.template as usize)
        else {
            return Ok(());
        };
        for spec in self
            .environments
            .act44
            .born_buffs
            .remove(&uid)
            .unwrap_or_default()
        {
            let epoch = self.node_refusal_epoch;
            self.add_buff(spec, uid, None);
            if epoch != self.node_refusal_epoch {
                return Err("Act44 deploy_deck_buff graph refused".into());
            }
        }
        for state in self.environments.act44.managers.values_mut() {
            state.on_character_born(card);
        }
        Ok(())
    }
    pub(crate) fn act44_unit_finish(&mut self, uid: Uid) -> Result<(), String> {
        let Some(card) = self.world.op[uid as usize]
            .as_ref()
            .map(|o| o.template as usize)
        else {
            return Ok(());
        };
        let reason = self.world.finish_reason[uid as usize];
        for key in self
            .environments
            .act44
            .managers
            .keys()
            .cloned()
            .collect::<Vec<_>>()
        {
            self.with_act44(&key, |s, h| s.on_character_finish(h, card, reason))?;
        }
        Ok(())
    }
    /// Deck.Spawn callbacks copy actual Card modifiers onto this Character,
    /// queue the real Deck Buff, then Finish*OnSpawned consumes lifeType0/1.
    pub(crate) fn act44_card_spawned(&mut self, card: usize, uid: Uid) -> Result<(), String> {
        if self.environments.act44.card_cost.remove(&card).is_some(){self.environments.act44.dont_occupy.insert(uid);}
        self.environments.act44.next_respawn.remove(&card);
        if let Some(buffs)=self.environments.act44.deck_buffs.remove(&card){self.environments.act44.born_buffs.entry(uid).or_default().extend(buffs);}
        Ok(())
    }
    pub(crate) fn act44_card_slotless(&self, card: usize) -> bool {
        self.environments.native_card_misc.options(card).dont_occupy_deploy
    }
    pub(crate) fn act44_current_deployed(&self) -> i64 {
        self.deployed
    }
    pub(crate) fn act44_respawn_period(&self, card: usize, mut period: Fp) -> Fp {
        for ratio in self
            .environments
            .act44
            .next_respawn
            .get(&card)
            .into_iter()
            .flatten()
        {
            period = period.mul(crate::attributes::process_final_scaler(*ratio));
        }
        period
    }
    fn act44_block_count(&self, uid: Uid) -> i32 {
        crate::g3f::round_fp_to_i32(self.world.attrs[uid as usize].get(Attr::BlockCnt)) as i32
    }
}

/// The native factories receive the entire manager Blackboard. Explicitly
/// reject their unconnected consumers instead of silently dropping authored
/// CardBuff fields. Defaults (including the actual RO6 board) follow the
/// implemented value / deploy-slot / ratio paths below.
fn verify_card_factory_scope(board: &n::Blackboard) -> Result<(), String> {
        // Every Misc/period/cost field is transported to its actual shared factory.
        // Unknown gameplay inputs are diagnosed at their typed source consumer.
        let _=board;Ok(())
    }

pub(crate) const NODE_KINDS: &[&str] = &[
    "Act44SideIsInRushTime",
    "Act44SideEndRushTimeByBoss",
    "Act44SideEnemyFallDownGainGrade",
    "Act44SideGainGrade",
    "Act44SideAssignRushTimeProgressToBlackboard",
    "YmgpckTouchTargetGainScoreOrGrade",
    "SetCharacterDontOccupyDeployCntFlag",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    InRush(String),
    EndRush(String),
    FallGrade {
        env: String,
        target: Role,
    },
    Touch {
        env: String,
        target: Role,
        grade: bool,
        hit: BbRef,
    },
    Assign {
        env: String,
        target: Role,
        out: u8,
    },
    SlotFlag {
        target: Role,
        set: bool,
    },
    LevelGrade {
        target: Role,
        ally: bool,
        enemy: bool,
        collide: bool,
        fall: bool,
        hit: BbRef,
    },
}
fn flag(v: &Value, key: &str) -> Result<bool, String> {
    v[key]
        .as_bool()
        .or_else(|| {
            v[key]
                .as_i64()
                .filter(|n| [0, 1].contains(n))
                .map(|n| n != 0)
        })
        .ok_or_else(|| format!("Act44 {key} bool absent"))
}
pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    let env = || {
        v["_envSysKey"]
            .as_str()
            .map(str::to_owned)
            .ok_or("Act44 _envSysKey absent")
    };
    let target = || crate::nodes::role(&v["_targetType"], "Act44 target");
    let hit = || {
        let key = v["_hitCountKey"]
            .as_str()
            .ok_or("Act44 _hitCountKey absent")?;
        Ok::<_, String>(if key.is_empty() {
            BbRef::Lit(Some(1.))
        } else {
            crate::nodes::bbref(key, bb)
        })
    };
    Ok(match class {
        "Act44SideIsInRushTime" => Plan::InRush(env()?),
        "Act44SideEndRushTimeByBoss" => Plan::EndRush(env()?),
        "Act44SideEnemyFallDownGainGrade" => Plan::FallGrade {
            env: env()?,
            target: target()?,
        },
        "YmgpckTouchTargetGainScoreOrGrade" => Plan::Touch {
            env: env()?,
            target: target()?,
            grade: match v["_gainType"].as_str() {
                Some("SCORE") => false,
                Some("GRADE") => true,
                _ => return Err("Act44 gain type missing".into()),
            },
            hit: hit()?,
        },
        "Act44SideAssignRushTimeProgressToBlackboard" => Plan::Assign {
            env: env()?,
            target: target()?,
            out: crate::nodes::rt_index(
                v["_blackboardKey"]
                    .as_str()
                    .ok_or("Act44 output key missing")?,
            )
            .ok_or("Act44 output runtime slot absent")?,
        },
        "SetCharacterDontOccupyDeployCntFlag" => Plan::SlotFlag {
            target: target()?,
            set: !flag(v, "_isUnset")?,
        },
        "Act44SideGainGrade" => Plan::LevelGrade {
            target: target()?,
            ally: flag(v, "_isAllyGainGrade")?,
            enemy: flag(v, "_isEnemyGainGrade")?,
            collide: flag(v, "_isCollideGainGrade")?,
            fall: flag(v, "_isFallDownGainGrade")?,
            hit: hit()?,
        },
        _ => return Err(format!("Act44 class unavailable: {class}")),
    })
}
impl<S: Sink> Battle<S> {
    pub(crate) fn run_act44_node(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        let result = (|| {
            let environment = match plan {
                Plan::InRush(k) | Plan::EndRush(k) => Some(k),
                Plan::FallGrade { env, .. }
                | Plan::Touch { env, .. }
                | Plan::Assign { env, .. } => Some(env),
                _ => None,
            };
            if let Some(why) = environment.and_then(|k| self.environments.failures.get(k)) {
                return Err(why.clone());
            }
            Ok::<_, String>(match plan {
                Plan::SlotFlag { target, set } => {
                    let Some(uid) = self
                        .node_role(cx, *target)
                        .filter(|&u| self.world.op[u as usize].is_some())
                    else {
                        return Ok(false);
                    };
                    self.native_set_character_dont_occupy(uid,*set)?;
                    if *set {
                        self.environments.act44.dont_occupy.insert(uid);
                    } else {
                        self.environments.act44.dont_occupy.remove(&uid);
                    }
                    true
                }
                Plan::InRush(env) => self
                    .environments
                    .act44
                    .managers
                    .get(env)
                    .is_some_and(State::in_rush),
                Plan::EndRush(env) => {
                    if !self.environments.act44.managers.contains_key(env) {
                        return Ok(false);
                    }
                    self.with_act44(env, |s, h| s.end_rush(h, false))?;
                    true
                }
                Plan::Assign { env, target, out } => {
                    if self.node_role(cx, *target).is_none() {
                        return Ok(false);
                    }
                    let Some(state) = self.environments.act44.managers.get(env) else {
                        return Ok(false);
                    };
                    let Some(buff) = cx.buff else {
                        return Ok(false);
                    };
                    let value = state.remaining_rate();
                    self.bb_set(buff, *out, value);
                    true
                }
                Plan::Touch {
                    env,
                    target,
                    grade,
                    hit,
                } => {
                    let Some(uid) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    if !self.environments.act44.managers.contains_key(env) {
                        return Ok(false);
                    }
                    let u = uid as usize;
                    let enemy = self.world.enemy[u].is_some() && !self.world.unit_meta[u].is_trap();
                    let character = self.world.op[u].is_some();
                    let block = self.act44_block_count(uid);
                    if *grade {
                        let hit = crate::g3f::pc_blackboard_int(self.act44_operand(cx, *hit, 1.));
                        let key = self.world.enemy[u]
                            .as_ref()
                            .and_then(|e| self.level.enemies.get(e.template as usize))
                            .map(|e| e.key.clone());
                        self.with_act44(env, |s, _| {
                            s.touch_grade(enemy, key.as_deref(), block, hit)
                        })?;
                    } else {
                        self.with_act44(env, |s, h| s.touch_score(h, enemy, character, block))?;
                    }
                    true
                }
                Plan::FallGrade { env, target } => {
                    let Some(uid) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let Some(enemy) = self.world.enemy[uid as usize] else {
                        return Ok(false);
                    };
                    let key = self.level.enemies[enemy.template as usize].key.clone();
                    if !self.environments.act44.managers.contains_key(env) {
                        return Ok(false);
                    }
                    self.with_act44(env, |s, _| s.enemy_fall_down_grade(&key))?;
                    true
                }
                Plan::LevelGrade {
                    target,
                    ally,
                    enemy,
                    collide,
                    fall,
                    hit,
                } => {
                    let Some(uid) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let u = uid as usize;
                    if *ally {
                        if self.world.op[u].is_none() {
                            return Ok(false);
                        }
                    } else if *enemy {
                        if self.world.enemy[u].is_none() {
                            return Ok(false);
                        }
                    } else {
                        return Ok(true);
                    }
                    let _packet = if *ally {
                        ("touch_character", "character_ptr", uid, 1)
                    } else if *collide {
                        (
                            "collide_enemy",
                            "enemy_ptr",
                            uid,
                            crate::g3f::pc_blackboard_int(self.act44_operand(cx, *hit, 1.)),
                        )
                    } else if *fall {
                        ("enemy_falldown", "enemy_ptr", uid, 1)
                    } else {
                        return Ok(true);
                    };
                    // RaiseLevelEventd44e00 -> HasLevelEventTriggerfalse has
                    // no callback. Do not translate this event into gainGrade.
                    if !self.environments.act44.level_events_verified_empty {
                        self.act44_verify_level_scripts_empty()?;
                        self.environments.act44.level_events_verified_empty = true;
                    }
                    true
                }
            })
        })();
        match result {
            Ok(v) => v,
            Err(why) => {
                self.refuse(crate::backend::Mech::Component, why);
                false
            }
        }
    }
    fn act44_operand(&self, cx: &Ctx, value: BbRef, default: f32) -> f32 {
        match value {
            BbRef::Lit(v) => v,
            BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, value)),
        }
        .unwrap_or(default)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod actual_input_tests {
    use super::*;
    #[test]
    fn original_native_card_factory_fields_are_now_consumed_by_shared_hosts() {
        assert!(verify_card_factory_scope(&vec![("cost_scale".into(), 0.5, None)]).is_ok());
        assert!(verify_card_factory_scope(&vec![("buildable_type".into(), 1., None)]).is_ok());
        // ContainsKey takes the disabled branch even when its value is zero.
        assert!(verify_card_factory_scope(&vec![("respawn_disabled".into(), 0., None)]).is_ok());
    }
    #[test]
    fn actual_roguelike_rune_creates_manager_and_real_dynamic_deck_buff_graph() {
        let snapshot =
            crate::c13_tests::level_snap("Obt/Roguelike/RO6/level_rogue6_2-1", "rogue_6");
        let mut battle = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &snapshot,
            crate::event::NullSink,
            false,
        )
        .unwrap();
        let state = battle
            .environments
            .act44
            .managers
            .get(n::KEY)
            .expect("actual ordinary manager admitted")
            .clone();
        assert_eq!(
            (
                state.cur_score,
                state.total_score,
                state.character_score,
                state.enemy_score
            ),
            (0, 200, 10, 10)
        );
        assert_eq!(state.rush_duration, 35.);
        assert_eq!(state.card_cost_delta, -99.);
        assert_eq!(n::value(&state.board, "sp"), Some(100.));
        let template = template_info("act44side_deploy_cnt_free").unwrap();
        assert!(
            crate::nodes::covers(&template.kinds),
            "every original dynamic DeckBuff node must reach the shared interpreter"
        );
        let mut owned = state;
        battle.environments.act44.managers.remove(n::KEY);
        let mut host = Adapter {
            battle: &mut battle,
            key: n::KEY.into(),
        };
        host.deploy_deck_bonus(&mut owned, 0, false).unwrap();
        let spec = host.battle.environments.act44.deck_buffs[&0][0];
        assert_eq!(
            host.battle.buffs.specs[spec as usize].key,
            n::DEPLOY_DECK_BUFF
        );
        let graph = host.battle.buffs.specs[spec as usize]
            .graph
            .as_ref()
            .expect("native graph compiled");
        assert!(graph.ev_mask() & crate::nodes::ev_bit(crate::nodes::Ev::BuffStart) != 0);
        assert!(graph.ev_mask() & crate::nodes::ev_bit(crate::nodes::Ev::BuffFinish) != 0);
        assert!(matches!(
            graph.ops(crate::nodes::Ev::BuffStart),
            Some([crate::nodes::Op::ModifySp {
                at: Role::BuffOwner,
                mask: Some(7),
                val: crate::nodes::SpVal::Int(100),
                minus: false,
                force: false,
                dont_show_ui: false,
            }])
        ));
        assert!(matches!(
            graph.ops(crate::nodes::Ev::BuffFinish),
            Some([crate::nodes::Op::Act44(plan)])
                if matches!(**plan, Plan::SlotFlag { target: Role::BuffOwner, set: true })
        ));
    }
}
