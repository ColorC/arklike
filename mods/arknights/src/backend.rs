//! Mechanism backend registry (m1-plan §3: original / stub / refuse).
//!
//! Every mechanism point the engine executes, or knowingly does not execute,
//! has exactly one row here. `m1run --list-backends` prints the table.
//!
//! * `Original` -- the arithmetic of an already-translated native method body
//!   without the Host layer. `source` names the token.
//! * `Stub` -- ak_game's own semantic implementation; `basis` says where the
//!   rule comes from (spec order, gamedata field, PRTS, description text,
//!   or `[ASSUMED]`). No constant is tuned against observations.
//! * `Refuse` -- not implemented. When a run meets it, the engine emits a
//!   `refuse` event and lists it in `battle_end.refused`; `--strict` turns
//!   that into a hard error. A refused point is never silently replaced.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    Original,
    Stub,
    Refuse,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Mechanism {
    pub id: Mech,
    pub token: &'static str,
    pub backend: Backend,
    pub source: &'static str,
    pub basis: &'static str,
}

macro_rules! mechanisms {
    ($( $id:ident => ($token:expr, $backend:ident, $source:expr, $basis:expr) ),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
        #[allow(non_camel_case_types)]
        pub enum Mech { $( $id ),* }

        pub const REGISTRY: &[Mechanism] = &[
            $( Mechanism { id: Mech::$id, token: $token, backend: Backend::$backend, source: $source, basis: $basis } ),*
        ];
    };
}

mechanisms! {
    // ---- numeric primitives -------------------------------------------------
    FpArithmetic => ("Torappu.FP op_Addition/op_Subtraction/op_Multiply/op_Division/op_Implicit(Single)",
        Original, "当前共享实现 (FP 0x9512260 mul, 0x9512320 div, 0x9511FE8 float)",
        "copied minimal Q32 implementation; same raw bits"),
    FpSqrt => ("Torappu.TSMath.Sqrt", Stub, "fp.rs: Q32.32 geometric distance helper",
        "假设： exact floor sqrt of Q32.32; used only for geometric distances"),
    LegacyRandomGenerator => ("Torappu.LegacyRandom..ctor(int) / Sample", Original,
        "当前共享实现 from_native_seed (MethodDef 06000361) + next_f64",
        "generator only; consumer order is separately registered"),
    AttributeChain => ("Torappu.Battle.Attributes._CalculateAttributeValue", Original,
        "当前共享实现 (2.7.61 VA 0x24C256C)",
        "four-layer fold (raw+add)*max(0,1+sum mul)+final_add)*prod final_scale, clamped to the AttributesData Meta range (当前共享实现); C1 folds empty modifier sets"),
    PeriodicTimer => ("Torappu.PeriodicTimer.Update / Next / Reset", Original,
        "当前共享实现 (2.7.61 0x3C11764 Update, 0x3C11960 Next)",
        "Update subtracts dt and clamps to 0 when ready; Next stores period"),

    // ---- tick structure ----------------------------------------------------
    TickRate => ("BattleController fixed delta", Stub, "assessment §1 (30 tick/s)",
        "30 ticks per second; dt = FP(1)/FP(30) with native division rounding"),
    PhaseOrder => ("Torappu.Battle.BattleController.OnTick 0x0600fd3f", Stub,
        "<local-notes>",
        "phase table follows OnTick call order: frame/time -> cost -> deck -> ObjectManager.OnFixedUpdate (units) -> Map -> player input -> coroutine simulate (Scheduler) -> late fixed update; subsystem bodies are ak_game's"),
    UnitUpdateOrder => ("ObjectManager.OnFixedUpdate unit iteration", Stub, "C13 read: ObjectManager.OnFixedUpdate iterates a snapshot of validAndBorned in BObject order (BObject.get_priority 0, CompareTo on the +0x18 int = registration sequence) and calls OnTick on each; units added during the frame tick from the next one; a unit that died earlier in the frame still gets its OnTick (Enemy.OnTick -> OnTickAfterDead)",
        "units update in ascending entity id (= registration order: M1 uids are allocated at spawn / deploy, the PHASES Units slot runs before input and the scheduler, so new units tick from the next frame); 假设： the +0x18 sequence equals the M1 uid order; M1 skips the OnTick of a unit dead earlier in the frame (OnTickAfterDead has no M1 effect)"),

    // ---- snapshot / input ----------------------------------------------------
    SnapshotContract => ("Torappu.Battle.Roguelike.RoguelikeInput / BattleRoguelikeMeta", Stub,
        "m1-plan §2 (ctor 0x06014df7)", "schema arknights.m1.battle-snapshot.v1; C1 consumes stageId/levelId, squad, hp/maxHp, seed"),
    RelicRows => ("RoguelikeInput.relicBuffs / outerBuffs / extraBuffs -> RoguelikeBuff rows", Stub,
        "relic.rs rows(); collected battle-input.jsonl shapes (_items/_size, items[], $bad_ptr)",
        "each {key, blackboard} row becomes one compiled effect with source relic / outer / extra; a row whose blackboard is $bad_ptr / $bad_list is input_missing (relic_apply event), never guessed"),
    RelicRegistryMiss => ("RoguelikeBattleManager._CreateInternal (key not registered)", Original,
        "<local-notes> RoguelikeBattleManager._CreateInternal; 当前共享实现 fixtures/roguelike_relic_registry81.json",
        "a key absent from the 2.7.81 registry creates no battle object (LogError, null): no battle effect, result no_battle_class"),
    RelicPreprocessAttributes => ("BasicCharacterRelic/BasicEnemyRelic.Preprocess -> _ApplyFinalAttributes", Stub,
        "2.7.81 RoguelikeBattleManager.PreProcessCharacter/PreprocessEnemy, _ClearAttributeCache, BasicRelic.ApplyAdditionsToAttribute",
        "CAttributeAdd/Mul/FinalScaler(+ByLayer x layer), CSquadAttributeAdd/Mul (x matching squad members), EAttributeAdd/Mul: Clamp((data+add)*(1+mul)*finalScaler) on the pre-battle data, carried as a permanent BASE_* layer buff folded before the battle layers; cost rewrites the deploy cost the same way"),
    RelicSelector => ("RelicSelector.Verify (selector.* blackboard)", Stub, "2.7.81 _CreateRelic / selector.Verify call sites",
        "profession / sub_profession / position / char / enemy / enemy_exclude / enemy_level_type filters; other selector keys refuse the row"),
    RelicRowRefused => ("relic row outside the executed classes / nodes", Refuse, "", "C3: the row's class, attribute, selector, prefab component or template node is not executed (relic_apply result refused, detail names it)"),
    RelicInputMissing => ("relic row unreadable in the input ($bad_ptr / $bad_list)", Refuse, "", "C3: collector hole; the row's effect is unknown, never guessed"),
    RelicTriggered => ("relic trig_type / validator.* / condition_*", Refuse, "2.7.81 _CreateRelic ValidateEventType / CheckExtraCondition",
        "C3: triggered or validated relic rows are not evaluated (refused row)"),
    RelicLevelEffects => ("LCharacterLimitAdd / LInitCostAdd / LMaxCostAdd / LMaxLifePointAdd / LCostIncreaseTimeMul / LHiddenGroupEnable/Disable", Stub,
        "relic class names (2.7.81 registry) + usage text",
        "level option += value (cost increase time x scale, hidden group list add / remove) before the scheduler is built; G3-B4 LMaxCostAdd06014f14 requires both max_cost/max_cost_ceil and updates level max plus separate global ceiling before LoadOptions0600f5e8; life point add raises the battle life point (假设：from usage 每场战斗开始时目标生命值+N)"),
    RelicSkillCostMul => ("CSkillCostMul", Stub, "relic class name + usage text", "skill SP cost x scale for matching operators (pre-battle data)"),
    GlobalBuffPrefab => ("GBuffNormal/GBuffStack/GBuffStackBaseOne.Preprocess -> GlobalBuff prefab", Stub,
        "GBuffNormal.Preprocess 0x06014f91; <local-notes> (2.7.71 prefabs) -> data/global_buffs.json",
        "prefab component GlobalBuff only, one part: targetSide 1 ally / 2 enemy, professionMask; each _buffs/_deckBuffs entry becomes a permanent battle-layer buff added on deploy / spawn; G3-B4 GBuffStack06014f95/BaseOne06014f99 merge existing GlobalBuffData by exact data key before prefab binding, using numeric existing-key-only Blackboard.AddStrictly06007883/84; GBuffNormal always appends"),
    BuffTemplateNodes => ("buff_template_data eventToActions (subset)", Stub,
        "references/ArknightsGameData-battle/.../buff_template_data.json; template.rs",
        "ON_TAKE_DAMAGE / ON_OUTPUT_DAMAGE DamageScale (bb damage_scale (假设：key)), ON_TAKE_DAMAGE Evade (bb prob, one roll), ON_OWNER_BORN / TAKE / OUTPUT ModifySp (bb[spString]); any other event or node refuses the row"),
    RoguelikeShield => ("RoguelikeInput.shield", Refuse, "m1-plan §2", "positive shield retains unresolved current-life initialization/resource/settlement Hosts; isolated ds4 bit256 restores only the maxLifePoint field producer"),
    CharPotentialTrustModule => ("BattlePlayerData potentialRank / favorPoint / currentEquip", Stub,
        "character_table potentialRanks/favorKeyFrames, favor_table, battle_equip_table", "[STUB BattleDataConverter/EquipmentData] table potential/trust/equipment attributes unless native battleAttributes are present; exact key/level DATA_ONLY and same-prefab talent candidates; literal skill-damage, fixed penetration and first-entry tremble parts; unsupported parts or missing level remain refused"),

    // ---- level --------------------------------------------------------------
    LevelLoad => ("LevelData (levels/*.json)", Stub, "gamedata levels", "map grid row 0 = bottom (map[H-1-row]); tiles; routes; waves"),
    LevelRunes => ("LevelData.runes difficultyMask", Stub, "level runes[].difficultyMask",
        "rune applies when mask & difficulty bit (NORMAL=1, FOUR_STAR=2, EASY=4, SIX_STAR=8) != 0"),
    RuneEnemyAttributeMul => ("rune enemy_attribute_mul", Stub, "level rune blackboard",
        "literal: multiply enemy atk/def/max_hp/... by blackboard values"),
    RuneOther => ("other rune keys", Refuse, "", "unimplemented rune keys refuse"),
    SpecialTiles => ("Tile subclasses (BuffTile, HoleTile, CastTile, telin/telout ...)", Stub,
        "当前共享实现 notes; C13 HoleTile: moveCost 1e6, isObstacleLike, Enemy.FallDown 0x06012a9f, Enemy._UpdateCurrentTile 0x06012ada / _InitCurrentTile 0x06012ad6", "C1 supports plain road/wall/floor/start/end/forbidden/fence only; C13 (8): tile_hole executes (RoutePathfinding cost; a ground enemy whose tile changes into a hole falls: FALL_DOWN state, finished without kill rewards; FallDown gate read: Entity.get_alive vslot 0x3c0 unless _allowFalldownWhenReborn, aliveOrReborn, motionMode == WALK, tile != m_currentTile; not on a fallback segment); a hole a route's only grid path crosses refuses (\"tile_hole on the only grid path\": the gate would drop the walker, what keeps the native route off it is not read) and is walked without falling, as before C13; C14 (4): read -- the passable map is Tile.IsPassable 0x06011437 (Map.UpdatePassableMap 0x06011184 / _InitRoutesAndPassableMaps 0x0601119e; a hole's passableMask 3 includes WALK), obstacle avoidance and the _MoveByCursor reflection use GetPassableMap 0x06011180 / CheckPassable 0x06011181, and HoleTile.OnEnemyEnter 0x060113bd falls any enemy: nothing keeps a WALK enemy off a hole its route crosses, so that route is no longer refused and the walker falls (FLY passes); C14 (1): tile_telin / tile_telout are plain Tile components (tiles.json bindings) and execute as plain tiles; G3-C asset catalog dispatches exact ordinary Tile components, BuffTile enter/leave and per-cell blackboard through shared BuffStore; unsupported subclasses/configurations keep explicit refusals"),
    WaveFragmentTiming => ("Scheduler._DealWave / fragment / action queue", Original,
        "Scheduler._DealWave 0x06011904 / _DealFragment 0x0601194c / _DealAction 0x060119b0; AsyncUtil.WaitForFixedSeconds 0x0600fa9b; WaitWhileFixed 0x0600fab3; WaitWhileForFixedSeconds 0x0600faa1",
        "sched_k2.rs preserves coroutine first-test/next-tick order, round-to-even frame waits, relative action queue waits, blockFragment, maxTimeWaitingForNextWave cap, postDelay and autoPreviewRoute/display companions. Spawn action flags dontBlockWave and isUnharmfulAndAlwaysCountAsKilled are applied to gameplay state; route construction failures refuse explicitly instead of panicking."),
    RandomSpawnGroup => ("Scheduler random spawn group (randomSpawnGroupKey, weight)", Stub, "PC 2.7.91 Roguelike2SchedulerPreprocessor.DoPreprocess 0x971190 / RoguelikeSchedulerPreprocessor.DoPreprocess 0x975600; M1e direct disassembly",
        "selection/weight/LegacyRandom/empty-key/delete and negative retain sentinel follow native branches. The alleged unread ranges are EH cleanup (0x51df60 is ret 0), not missing RNG logic. M1e seed-blind count audit replaces the old minimum-unmatched 3053/119 claim; raw identity conflicts and unread boxInfo remain explicit, as do resume-input producer gaps; see level-structure.md"),
    RandomSpawnGroupPack => ("randomSpawnGroupPackKey", Original, "PC 2.7.91 Roguelike2SchedulerPreprocessor.DoPreprocess 0x971190; M1e direct disassembly + k3_tests",
        "random_k3::delete_pass deletes losers and cascades their nonempty pack keys within the same fragment; rogue_1 skips the pack pass. EH continuations contain no additional pack decision. M1e count constraints include the cascade; counts alone do not identify every pack member"),
    HiddenGroup => ("action.hiddenGroup", Original, "RoguelikeSchedulerPreprocessor.DoPreprocess 0x060118a2 / CheckActionEnabled; LHiddenGroupEnable/Disable 0x06014ce5..e8",
        "scheduler filters hidden actions against the preprocessed enabled group set; default is empty and level_runes applies difficultyMask plus disabledHiddenGroups. M1e audit treats recording-inferred flags as unknown, not independent observations of these inputs"),
    ActionActivatePredefined => ("ActionType 6 ACTIVATE_PREDEFINED", Original, "Scheduler._DealAction 0x060119b0 / BattleController._LoadPredefinedData 0x0600fd19",
        "scheduler invokes predefined::try_activate_predefined by alias; hidden declarations remain off tile and non-selectable until this action"),
    PredefinedToken => ("level predefines.tokenInsts / characterInsts (hidden = false: on the field from the start)", Stub, "BattleController._LoadPredefinedData 0x0600fd19 / _CreatePredefinedCharacter 0x0600fd16 / Character.BuildAsPredefined 0x060128a3",
        "C7: predefined devices / units (duel walls and controllers, buff traps, ...) were silently absent before C7; now refused per characterKey (e.g. the five duel levels RO4 d-1 / RO5 d-1, d-1-b, d-3 / RO6 d-1 whose every route ends on tile_forbidden: trap_767_duelcdt decides them); C14 (2, predefined.rs): BattleController._LoadPredefinedData 0x0600fd19 / _CreatePredefinedCharacter 0x0600fd16 / Character.BuildAsPredefined 0x060128a3 read -- inert keys (data/predefined_inert.json: no skill / talent / trait, no _attack / _combat / _attackTrigger / _generalAbilities / _traitAbility, only a LogExtraBattleInfo-only PassiveBuffAbility; trap_097_hstone, 23 levels) are put on the field at load with character_table attributes, a block manager (blockCnt), their INFINITY buff flags (HEAL_FREE 7, ALLY_TARGET_FREE 15) and immunities as permanent state, no attack; RoguelikeBattleManager.PreprocessLevelPredefines 0x06014e1b relic rewrites (effect flag bit 5) not modelled (假设：none); every other key still refuses"),
    ActionOther => ("other ActionType values", Refuse, "", "only SPAWN (0) is executed"),
    EnemyBornDelay => ("Enemy.get_delayToBorn 0x06012a60 (EnemyItem.delayToBorn)", Stub, "Scheduler._DealAction 0x060119b0; prefab Enemy._delayToBorn / _onlyDelayToBornOnTileStart (data/enemy_delay_to_born.json); K3: get_delayToBorn instructions (tile_start / tile_flystart -> 0 when _onlyDelayToBornOnTileStart), Enemy.States.BornState.OnEnter 0x06012b69 / OnTick 0x06012b6b / OnExit 0x06012b6a",
        "当前默认实现，依据组件选项和黑板数据。"),
    EnemyDbMerge => ("enemy_database level variant + enemyDbRefs.overwrittenData", Original, "gamedata; C12-E (P1 report §2): EnemyDB.TryGet 0x06006c5b, EnemyDatabase.GetComputedEnemyData 0x06007a3d, ApplyDefinedData 0x06007a41, _ApplyBlackboardData 0x06007a44 + <_ApplyBlackboardData>b__0 0x06007a4e (2.7.81 loaded)",
        "data.rs enemy_template_from: every DB level record with level <= N in list order (level < 0: the first only), then overwrittenData, each through ApplyDefinedData -- scalars: the last m_defined value wins (none defined: `attributes.*` keep the `AttributesData..ctor` 0x0600784f default -- attackSpeed 100, moveSpeed / baseAttackTime / spRecoveryPerSec 1.0, maxHp 100, blockCnt / cost / maxDeployCount 1, respawnTime 60, others 0 (review round 1 EN-sgbow-1; the serialized undefined m_value is a placeholder); other fields: the level-0 value); talentBlackboard: upsert by key (a delta pair removes every pair of its key, ordinal / case-sensitive, and is appended; keys the delta does not name stay; an empty / null delta changes nothing; C1-C11 took the first non-empty list whole); skills: the first non-empty list (`_ApplySkillData` not translated); useDb=false -> overwrittenData onto an empty definition"),

    // ---- movement -----------------------------------------------------------
    RoutePathfinding => ("Map path finding between checkpoints", Stub, "C13 read: SPFA._GenerateNextMapImpl 0x060112c3 (from the target, 4-neighbour expansion adding the neighbour tile moveCost, FLY cost 1, FIFO strict relaxation); HoleTile moveCost 1e6 / isObstacleLike; G2-A re-read _PostprocessAndMakeNextMapSmoothly 0x060112cb L1-149 and connected it to live route/cursor production",
        "当前默认实现，依据组件选项和黑板数据。"),
    RouteNoGridPath => ("native Route.Node unreachable state", Stub, "DirectionCursor.GetNextDirection0601128b / Route.CheckReached060112e8-e9",
        "当前默认实现，依据组件选项和黑板数据。"),
    MoveSpeed => ("Enemy move speed", Stub, "level options.moveMultiplier",
        "tiles per second = moveSpeed * options.moveMultiplier"),
    Steering => ("MoveController steering / avoidance (options.steeringEnabled)", Original,
        "2.7.81 tokens 0x06011596-0x0601159a: 当前共享实现 当前共享实现 battle_move_controller (move delta, total force, obstacle avoid) + C6 rule-spec <local-notes>, MoveController__CalculateIsHanging__06011599.c; PeriodicTicker 0x06006571; GridPosition FromVectorPosition 0x06006d95 / cctor 0x06006da5",
        "C6 steering.rs, float32 in native order: F = moveForce + (dir*moveSpeed - v)*k, |F| <= cap (steeringEnabled: k = m_steeringFactor (= prefab _steeringFactor), cap = _maxSteeringForce; else k = cap = 100); v += F*dt, |v| <= moveSpeed; delta = v*dt; avoidance every 3rd tick (ticker period 3, perpendicular to dir, x max(|v|/moveSpeed, 0.5)), GRID_EIGHT_WAYS order; prefab without a root MoveController -> refused per enemy (C1 walk kept); S23: avoidance foot = mapPosition + m_footOffset (CalculateIsHanging pc-2.7.91 0x90f280, OnStart 0x90fbe0) per prefab from data/enemy_foot_offsets.json, a root MoveController without an entry -> refused per enemy (C1 walk kept, no 0 default); refusal-fallback segments skip the wall reflection"),
    SteeringCursor => ("DirectionCursor.GetNextDirection / PredictReached + Enemy._MoveByCursor", Stub, "Enemy___MoveByCursor__06012ad1.c (C6 rule-spec): reflection about the normal to the entered unpassable grid centre",
        "当前默认实现；相关原方法入口：0601159d, 0601159e"),
    CheckpointMove => ("checkpoint type 0 MOVE", Stub, "route.checkpoints", "walk to tile centre"),
    CheckpointWaitSeconds => ("checkpoint type 1 WAIT_FOR_SECONDS", Stub, "route.checkpoints", "stand for `time` seconds"),
    CheckpointWaitFragment => ("checkpoint type 3 WAIT_CURRENT_FRAGMENT_TIME", Stub, "route.checkpoints",
        "假设： stand until the spawning fragment's elapsed time >= `time`"),
    CheckpointOther => ("other checkpoint types", Refuse, "", "当前默认实现；相关原方法入口：0x0601121a, 0x06011245, 0x0601124e, 0x06012ac5"),
    FlyingMotion => ("motion FLY / route motionMode FLY", Stub, "Route._GenerateNextMap060112f3; SPFA._GenerateNextMapImpl060112c3",
        "当前默认实现，依据组件选项和黑板数据。"),
    ReachExit => ("enemy reaches end tile", Stub, "enemy lifePointReduce field",
        "life point -= lifePointReduce; enemy leaves the field (counted as finished)"),

    // ---- block --------------------------------------------------------------
    BlockDetect => ("BlockManager / blocker-side block search", Stub, "C13 read (4): Character.OnTick 0x060128fc tail (stunned or blockFree -> BlockManager.ClearAllBlockees; BlockManager.Tick + _SearchBlockee(false) 0x060128f6), BlockManager.SearchBlockee 0x06012d8c (PeriodicTicker(3, false) from the ctor 0x06012d9b; ready -> Next first; free volume blockCnt - totalVolume; TPhysicManager.QueryEnemy in the blockCircle, FilterUtil.FilterWithVolume 0x06012389 with _CheckBlockable 0x06012d90 sqr-distance keys, AddBlockee 0x06012d8d), PeriodicTicker 0x0600656d-72, Character.CheckInBlockRange 0x060128f5 (dx^2 + dy^2 <= blockRadiusSquare - shrink), blockRadius table ELF va 0x099e36c8 [0.7071 ground, 0.8944], Enemy.CheckBlockable 0x06012a92 / CheckBlockableWithoutCheckRange 0x06012a93 (alive, not blockFree, motion mode blockable, special condition), Enemy.OnTick 0x06012af9 (blockFree -> ReleaseFromBlocker)",
        "当前默认实现；相关原方法入口：0x060131c4, 0x06012918, 0x06012d8d, 0x0601287b"),
    EnemyBlockCost => ("enemy block slot consumption", Stub, "enemy attributes.blockCnt",
        "假设： consumes max(1, blockCnt) slots (blockCnt undefined -> 1)"),
    BlockRelease => ("unblock on blocker death", Stub, "PRTS 阻挡", "blocked enemies resume walking when blocker leaves"),

    // ---- deploy / cost ------------------------------------------------------
    CostRegen => ("BattleCostManager.UpdateCost", Stub, "level options initialCost/costIncreaseTime/maxCost",
        "+1 cost each costIncreaseTime seconds of play time, capped at maxCost (PRTS)"),
    DeployScript => ("player input (fixed script)", Stub, "C1 brief",
        "(tick, charId, row, col, direction) list; FIFO; waits until cost is enough; characterLimit enforced"),
    PlayerRetreat => ("player retreat order (K1 snapshot retreatScript)", Stub, "Character.Withdraw 0x060128ae, get_allowWithdrawGainCost 0x06012885, SetWithdrawCostRecoverRatio 0x06012939, FinishMe 0x060128c9 (K3); prefab _withdrawCostRecoverRatio / _maxWithdrawCostRatioOfRawCost (data/operator_withdraw.json)",
        "当前默认实现，依据组件选项和黑板数据。"),
    DeployTile => ("deploy tile validity", Stub, "tile buildableType, character position",
        "MELEE needs buildableType 1, RANGED needs 2; tile not occupied"),
    OperatorAttributes => ("character attributesKeyFrames", Stub, "character_table phases[].attributesKeyFrames",
        "attributes_data.rs: AttributesCalculator.TryGetFinalData (PC 2.7.91 0x1ac7970) -- level and trust frames via AttributesData.Lerp in float32, each write through WriteAttributesField (ObscuredInt fields round half to even), then potentials/module additions on the touched fields; which fields carry AttributeMeta.KeepLowerValue is unread (only some traps vary such fields across frames)"),
    RangeRotation => ("range_table grids by direction", Stub, "range_table",
        "grids are written facing RIGHT; rotated for UP/DOWN/LEFT; C6 (component AutoLoadBoxRange): while a duration skill with a level `rangeId` is active its grid replaces the phase grid (rebuilt at skill start / end)"),
    OperatorRespawn => ("redeploy / respawnTime", Stub, "Deck.Card.OnRecycle 0x06010155, OnTick 0x0601017d, ResetRespawnTime 0x06010153, PeriodicTimer.Update 0x06006582, get_rawCost 0x0601012d, get_cost 0x0601012f (K3)",
        "当前默认实现，依据组件选项和黑板数据。"),
    OperatorBorn => ("Character.States.BornState (BORN 7) after the deploy (C15)", Stub, "C15 read (1): Character.States.ConstructStateMachine 0x06012978 registers BORN 7; BornState.OnEnter 0x06012981 (m_isBuiltPredefined +0x36e and the battle not playing -> IDLE at once; else Character.PlayBornAnimationAndEffect 0x0601289e writes the BORN time to state+0x18), BornState.OnTick 0x06012982 (m_overrideBornTime +0x50c > 0 replaces it once; state+0x18 -= dt; <= 0 -> _OnLocate), _OnLocate 0x06012984 (Character.OnLocate 0x06012906 = Entity.OnLocate 0x0601045e m_isLocated +0x88 / abilities' OnLocate / event 3, skill OnLocate, BuffContainer.OnOwnerLocate, BattleController.OnCharacterLocate; then ShouldSwitchToAbnormalState, else IDLE or DIALOG), OnExit 0x06012983 (m_isLocated = 1); PlayBornAnimationAndEffect: GetAnimationTime(<born key>, out t) (Unit 0x06012f51 -> UnitAnimator 0x0600fa36) then PlayAnimation(<born key>, true, speed = `_useRealBornTimeFromAnim` (+0x2d3) ? 1 : t) (Unit 0x06012f4f -> UnitAnimator 0x0600fa34 -> the concrete animator, vslot 0x3f0)",
        "BORN for FP(1 s) counted down by the tick (the 30th tick after the deploy frame: 30 dt >= FP(1) with dt = FP(1) / FP(30)), 假设： the animator returns clip / speed so a speed of t plays the born clip in 1 s; during BORN no attack / combat (the state machine), the attack cooldown keeps counting (Entity.OnTick ability loop), SP recovers (SpController.OnTick 0x060104c5 has no state gate), the block search runs (Character.OnTick 0x060128fc tail has no state gate), the operator stays targetable 假设：no isLocated gate read on the selectors; the locate tick switches to IDLE (no attack that tick); talents / relics still attach at the deploy (假设：native ability OnLocate at the locate); `_useRealBornTimeFromAnim` operators refuse (OperatorBornAnimTime)"),
    OperatorBornAnimTime => ("Character `_useRealBornTimeFromAnim` (BORN time = the born clip length) (C15)", Refuse, "", "C15: data/operator_born.json (tools/extract_operator_born.py over the 2.7.71 operator bindings): 6 operators play the born clip at speed 1; M1 has no operator Spine clip lengths -- refused at the deploy (the operator is still born in 1 s)"),

    // ---- targeting ----------------------------------------------------------
    TargetSelectorClass => ("operator normal-attack selector class", Stub,
        "当前共享实现:883-905 (2.7.71 charpack prefabs, ev-005 §2)",
        "prefab _selector not loaded: MELEE -> BlockedOrAdvancedSelector, RANGED -> AdvancedSelector, fastshot -> SecondaryFilterAdvancedSelector(FLY_FIRST)"),
    TargetOperatorDefault => ("BlockedOrAdvancedSelector.DoFindTargets (2.7.61 va 0x2838744)", Stub,
        "当前共享实现 SelectorClass notes",
        "owner's own blocked list first in block order (validated alive), then range candidates by postFilter"),
    TargetHatredDes => ("FilterUtil._Filter_HatredDes + Enemy.get_hatred (va 0x28B6654)", Stub,
        "当前共享实现 hatred_order_key notes",
        "ascending (-tauntLevel, distToExit along the route, registration order); RemoteConfig.useLegacyTauntLevelHatred unread -> legacy shape (taunt primary) 假设："),
    TargetFlyFirst => ("SecondaryFilterAdvancedSelector _secondaryFilter 0 FLY_FIRST", Stub,
        "当前共享实现 SecondaryKind notes; fastshot description 优先攻击空中单位",
        "flying candidates move in front, stable, before the cut to maxTargetNum"),
    TargetEnemyDefault => ("enemy target selection", Stub, "PRTS (敌人优先攻击最后部署的干员)",
        "blocked enemy attacks its blocker; otherwise (ranged) operator in rangeRadius deployed last"),
    FilterTypeOther => ("FilterUtil other FilterType comparators (79 total)", Refuse,
        "2.7.81 FilterUtil___Filter_*.c", "todo list; only default orders above are implemented"),

    // ---- attack -------------------------------------------------------------
    AttackInterval => ("BattleFormula.CalculateAttackInterval 0x0600fda5", Original,
        "当前共享实现 当前共享实现",
        "baseAttackTime / (Clamp(aspd, min, max) / divisor)"),
    AttackIntervalStatics => ("BattleFormula statics +0x8/+0x10/+0x18", Stub, "cctor body unread; PRTS",
        "attack speed clamp [10, 600], divisor 100 (PRTS)"),
    // Q14 L41-53 / L29-33 / L56-98.
    AttackCycle => ("normal attack FSM", Stub, "PeriodicTimer semantics; C12-E enemies: Entity.OnTick 0x0601048f order (backend EnemyStateMachine)",
        "Q14: C13 operator FSM and finish-callback readiness use Ability.get_isCooledDown0600f641 -> PeriodicTimer.get_isReady06006574 -> strict MathUtil.IsZero06000282 (abs raw <42950). Entity0601048f runs FSM before ability decrement and skips the casting ability first frame0600f66a; no universal integer-frame +1/-1 correction. PeriodicTimer.Update remains raw <=0 clamp. Ordinary M1 cast/selected-mode/callback control is installed; full current clock producer, derived ability/animation scheduling and abnormal FSM Host remain pending (A-9209/A-9207), not whole-native cadence proof"),
    AttackHitTiming => ("animation hit frame / projectile flight", Stub, "C9: RangedAttack.CreateProjectile / NewDamageNode (2.7.61 rule-spec: the damage is a node registered on the projectile), Projectile.DealProjectileReached 0x060116cc -> _DealHitTraceTarget 0x060116d5 (2.7.81); prefab RangedAttack `_projectileKey` / projectile movement `_speed`; animation hit frame data not loaded",
        "当前默认实现，依据组件选项和黑板数据。"),
    AttackCastTiming => ("normal-attack cast: pre-delay spell, cast end, escapeTime (C17)", Stub, "AbstractAnimatedAbility.UpdatePlaybackSpeed 0x0601669c / get_cooldown 0x0601668a, AbilityStandard._DoCast d__85 0x0600f705 / OnSpellStart 0x0600f6be, EasyToStartAbility.OnWaitForPreDelay d__16 0x060166e2 / WaitForNextEvent d__15 0x060166dc / OnWaitForPostDelay d__17 0x060166e8 / get_postDelay 0x060166cb, Character.States.AttackState OnTick 0x060129a7 / _NextAttackOrExit 0x060129a9 / finish callback 0x060129ae, C17 #2 NoPreOneshotAnimation OnEvent / OnCastStart / OnCastFinish / UpdatePlaybackSpeed / DoPlayAnimation 0x06016f52-56, d__10 0x06016f5f (<local-notes>); data/attack_timing.json (tools/extract_attack_timing.py: bindings `_animKey` / `_waitForAttackEvent` / `_preDelay` / `_escapeTime` / `_maxAnimScale` / `_timeMode` / `_selectTargetTiming` + spine-clips.json clip length and OnAttack event)",
        "当前默认实现；相关原方法入口：0x06016139, 0x06016119"),
    OperatorHitTiming => ("operator attack slot whose hit point is not determined (C17)", Refuse, "data/attack_timing.json `refused`",
        "unit skeleton not in the mirror / a clip without length / animator speed != 1 / several OnAttack events (multi-spell) / `_interuptIfTargetDead` / `_timeMode` != 0 / `_selectTargetTiming` not 0 or 1 / no record for the mode slot: refused per char:mode/slot at its first attack; that attack settles at the cast start (C16 rule)"),
    CastEventBuff => ("BuffToOwner on an enemy normal attack: buffs to the owner on the cast events (C18)", Original, "BuffToOwner SetData 0x06016fda / OnEvent 0x06016fdb / _AddBuffs 0x06016fdc / OnCastStart 0x06016fdd, AbilityStandard.OnEvent 0x0600f6b2 / OnSpellStart 0x0600f6be (event 4) / OnCastEnd 0x0600f6c1 (event 3) / _DoCast d__85 0x0600f705 (events 2, 5) (<local-notes>); fields rule-spec fields.jsonl BuffToOwner +0x20..+0x48, AbilityStandard.Event ON_ATTACHED 0 .. ON_OVERLOAD 8",
        "4 with 1: the C13 enemy cast emits ON_CAST_START 2 at the cast (cooldown reset), ON_SPELL_ON 4 / ON_SPELL_END 5 around the strike when its target is valid, ON_CAST_END 3 at every finish (normal end, no valid target, interrupted by a state switch); component.rs CastBuff (`_extraCondition` NONE, events 2-5, MeleeAttack / RangedAttack / MultiMeleeAttack hosts) adds its `_buffs` to the living owner (source owner, the mode's attack blackboard), once per cast with `_onlyRunOnce`"),
    OperatorSkillState => ("operator SKILL 4 cast whose timing is not determined (C20)", Refuse, "",
        "1: a `_switchToState` skill whose ActiveBuffAbility `_waitForCasting` is set (EasyToStart pre / post delays), or whose begin animation length is not determined (skeleton not in the mirror, animator speed != 1; data/skill_begin_anim.json) -- that cast runs instantly without a state (C19 rule)"),
    CastEventPath => ("BuffToOwner on a unit outside the C13 enemy cast (C18)", Refuse, "", "a CastBuff unit whose attacks do not run through the C13 state machine (1 off / no UnitModes): its cast events are not emitted"),
    EnemyHitTiming => ("enemy attack slot whose hit point is not determined (C17)", Refuse, "data/attack_timing.json `refused`",
        "the same reasons per slot path at its first cast; that strike settles at the cast start (C16 rule)"),
    Projectile => ("projectile entity: emit / flight / hit (C9)", Stub, "Nodes.EmitProjectile.Execute 0x06017ef6, Projectile.DealProjectileReached 0x060116cc / _DealHitTraceTarget 0x060116d5 / DealHitTarget 0x060116b9 (<local-notes>); prefab movement `_speed`, HitBehaviour, CircleCollider2D radius",
        "systems/projectile.rs: straight homing at `_speed` toward the trace target's current position 假设：BasicMovement bodies packed; updated after the units of the Units phase in creation order 假设：; reach when the remaining distance <= speed x dt; hit = units in the collider radius (`_onlyCheckHitWhenReachTarget`) or the trace target; events projectile_emit / projectile_reach"),
    ActionContextRoles => ("Nodes.GetActionTarget roles TARGET / SOURCE / MODIFIER_* / PROJECTILE_* (C9)", Original, "Nodes.GetActionTarget 0x06017396 (当前共享实现 get_action_target, 2.7.81 translation; static body packed, C9 re-run incomplete), Buff._RunActions 0x0600fee9 (buff / source / setMeAsTarget target), BuffContainer.OnAfterOutputDamage 0x0600ff6d (ChangeGuard.set_modifier)",
        "nodes.rs Role + systems/nodes.rs Ctx: buff lists TARGET = owner, SOURCE = buff source; ON_AFTER_OUTPUT_DAMAGE MODIFIER_SOURCE / MODIFIER_TARGET = the packet's source / target; projectile hit lists SOURCE = projectile source, TARGET = hit unit, PROJECTILE_SOURCE / PROJECTILE_TRACETARGET; MAIN_TARGET / MAINBUFF_SOURCE / ABILITY_OWNER refuse at compile"),
    BuffTriggerTimer => ("Buff.Reset trigger timer / Buff.OnTick ON_BUFF_TRIGGER (C10)", Original, "Buff.Reset 2.7.61 0x2500D04, PeriodicTimer.Reset 0x3C11424 / SetRemainingTime 0x3C116F0, PeriodicTimer.get_isValid 0x3C110C4, Buff.OnTick 0x25057E0 (当前共享实现 TriggerState::reset / tick_buff)",
        "component.rs trigger_timing: count = bb trig_cnt or (INFINITY -1 / triggerCnt), IMMEDIATELY 0; period = max(bb interval or triggerInterval, 0); remaining = waitFirstTriggerInterval ? period : 0, then min(first, period) when bb first_trigger_interval / firstTriggerInterval > -eps; count 0 or period <= eps (1e-5 s) never fires; a positive count fires that many times (C10 trigger_count: OnTrigger decrements after the actions, 当前共享实现 on_trigger; OnTick skips at count 0); buff data `stripBlackboardParamsWithBuffKey` binds only the creator's `<buffKey>.<k>` entries (Buff.Reset AssignByPrefix, 当前共享实现 create_buff); runtime countdown in systems/nodes.rs node_trigger_tick (C8)"),
    ModeAttack => ("SwitchMode to / from a mode with a normal attack (C10)", Stub, "Enemy.OnSwitchMode / UnitMode.OnActivate / OnInactivate (2.7.61 rule-spec: the old mode's abilities Detach, the new mode's Attach), AbilityStandard.OnAttached (2.7.61: a cooldown virtual with (false, true)), Unit.OnSwitchMode 0x06012f80 (restartFSM restarts the FSM in its state); prefab `_modes` UnitMode `_attack` / `_combat` (data/unit_prefabs.json mode_attacks)",
        "component.rs mode_attack_profile: per mode its normal attack (MeleeAttack / MultiMeleeAttack hits + `_splitDamage` / RangedAttack) or none; the unit attacks with the current mode's (none -> no attack while in it); a switch into a mode with an attack restarts the attack timer ready (C13 read: UnitMode.OnActivate 0x06013012 -> Ability.Attach 0x0600f658 -> DoAttach 0x0600f65b -> Ability.Reset 0x0600f66b -> PeriodicTimer.Reset(cooldown, waitFirstPeriod false)); M1 keeps one damage type / element / EP ratio / projectile and the enemy-data range / interval per unit, so a mode attack that differs in them, has `_atkScale` != 1 or `_activeBuffs`, or is another class refuses the switching object; `_restartFSM` has nothing more to restart (attacks settle in their tick).  C21 (`16`): on the C12-E state machine the unit casts the current mode's own attack slots (slot `_damageType`, RangedAttack projectile, melee / ranged targeting, Empty* = no attack), so class / damage type / projectile differences and Empty* mode attacks compile; element / EP ratio differences, `_activeBuffs`, other classes and differing selector / trigger objects still refuse"),
    SplitDamage => ("MultiMeleeAttack `_splitDamage` (C10)", Original, "MultiMeleeAttack.DoAttach / OnCastStart / DoApplyActionsOnTarget (2.7.61 rule-spec), ModifierSplitter.BeforeApply 0x06011573 / AfterApply / OnStart, MeleeModifierSplitter .ctor / Reset / CreateModifierPair / OnBeforeApply / OnAfterApply 0x06011578-0x0601157c (2.7.81 rule-spec, <local-notes>), Modifier.Split 0x27359F0 (2.7.61)",
        "MeleeModifierSplitter(1 + `_additionalTimes`); OnStart clears the per-target pairs each cast; BeforeApply: a target without a pair gets ApplyDamage.CreateDamageModifierWithMainTarget, Modifier.Split(cnt) = value / FP(cnt), stored; every hit applies that modifier (Reset replaced the attack's ApplyDamage node by ApplyModifier), so each hit deals the calculated damage / cnt (CreateDamageModifier 0x10dc2c0 runs BattleUtil.CalculateDamageBySource before Modifier.Split 0x90c140: device 03-08 rogue_2 450 vs def 382 -> 68 -> 34 per hit); Melee OnBeforeApply / OnAfterApply are empty; 假设： the byte Modifier+0x28 BeforeApply sets on non-first hits (field name not read) changes nothing M1 executes"),
    TargetFree => ("AbnormalFlag TARGET_FREE / INVISIBLE / ALLY_TARGET_FREE in target selection (C10)", Original, "Entity.get_isTargetFree 0x060103cb / isTargetFreeWithImmuneFlag 0x060103d2 (flags 2 / 5 / 9 / 0x20) / get_isAllyTargetFree 0x060103db (flag 15) / GetAbnormalFlagWithImmuneFlag 0x0600fb26 (2.7.81 rule-spec); TargetOptions.VerifyTarget / _VerifyAdvanced (2.7.61, 当前共享实现 verify_advanced); TargetSelector.ValidateTarget, BlockedBaseSelector._ValidateWithTargetFree (2.7.61); operator prefab selector `_ignoreTargetFree` / `_onlyIgnoreSomeOfTargetFreeCase` / `_abnormalFlag`",
        "buff abnormal flags 2 / 9 / 15 execute (buff.rs ABN_TARGET_FREE / ABN_INVISIBLE / ABN_ALLY_TARGET_FREE); operator normal-attack selection (single and multi target): range candidates that are target-free (2 / 5 INVINCIBLE / 9) are skipped, own blocked entries only when INVINCIBLE; Default-mode selector `_ignoreTargetFree` skips both checks, with `_onlyIgnoreSomeOfTargetFreeCase` the `_abnormalFlag` is treated as unset (data/unit_prefabs.json op_ignore_target_free; skill-mode selectors not read); validator / node / projectile `_targetOptions` with enableAdvancedOptions: other side isTargetFree, same side isAllyTargetFree fail (systems/components.rs passes); C11: the enemy normal attack reads them too (combat.rs enemy_target_free_masks: the blocker skipped only when INVINCIBLE -- a blocked enemy then does not attack 假设： -- range candidates when target-free; normal-attack selectors' `_ignoreTargetFree` / `_onlyIgnoreSomeOfTargetFreeCase` from data/unit_prefabs.json enemy_ignore_target_free, selectors that disagree refuse; the enemy selector bodies are assumed to be the shared base rules 假设：), so enemy buffs that put 2 / 9 / 15 on an operator are no longer refused (C10 refused them); flag 0x20 TOWER_TARGET_FREE and the located / +0x26 state are not modelled (no M1 source)"),
    BuffDbLoad => ("BuffData `loadFromDB`: the buff database row (C11)", Original, "BuffDBUtil.TryGetBuff(BuffData, out BuffConfig) 2.7.81 0x060131c6 (loaded body, <local-notes>): data.loadFromDB (+0x20) false -> (data, TryGetTemplate(data.templateKey +0x30)); true -> TryGetBuff(data.buffKey +0x18, out, data.blackboard +0xc0) 0x060131c5 (C12-E, P1 report §4: TryGetBuffData -> TryGetTemplate, returns (template, data.DeepClone()), a non-empty external blackboard goes through Blackboard.MergeTo(ref clone.blackboard, bb): same key by String.Compare ignoreCase replaced in place, else appended); Entity.AddBuff 0x060103f7 throws GameDataException when TryGetBuff fails; gamedata buff_table.json",
        "data/unit_prefabs.json db_buffs (prefab.rs db_buff_of): every buff_table row as a PrefabBuff -- flags by name -> native value, the byte enums lifeTimeType / triggerLifeType / overrideType read by their low byte (the table carries garbage above it, e.g. -858993406 = 0xCCCCCC02; 当前共享实现 life_type_name reads the same); component::bind_buff binds the row of the key in place of the inline fields (prefab buffs and CreateBuff `_buff`); the row's templateKey joins the template closure; a key without a row refuses (the native throws); C12-E: the inline (external) blackboard merges into the row's (component::bind_buff, same rule); rows `db_buff_of` cannot express are listed in db_buff_refusals and refuse"),
    OperatorDamageType => ("normal attack damage type", Stub, "character description text",
        "PHYSICAL unless the description says 法术伤害 (MAGICAL)"),
    EnemyDamageType => ("enemy normal attack damage type", Stub, "enemy_database has no damage-type field",
        "假设： PHYSICAL for every enemy normal attack in C1"),
    MedicHeal => ("medic normal attack (heal), physician trait 恢复友方单位生命", Stub, "character_table subProfession physician + trait text; PRTS 医疗干员 (优先治疗生命比例最低的友方单位)",
        "attack slot: target = live operator whose tile is in range with hp < max_hp, lowest hp / max_hp first (假设：ties -> lower uid); no target -> the attack timer stays ready; amount = atk x skill attack scale, hp capped at max_hp; SP spType 2 per heal; event `heal` (logic.amount = hp gained, logic.raw, pre/post hp)"),
    MedicHealOther => ("medic traits other than 恢复友方单位生命", Refuse, "character_table description", "当前默认实现，依据组件选项和黑板数据。"),
    SplashOrMultiTarget => ("splash / multi-target normal attacks", Refuse, "", "C1: single target only"),
    OperatorAttackModes => ("operator prefab attack modes (Modes/Default, skill modes Modes/S<n>) (C10-O)", Stub, "<local-notes> UnitMode Body/Attack `_damageType` + Body/Attack/Trigger selector (data/operator_modes.json, m1run --extract-operator-modes); AdvancedSelector.SetData 0x06012202 (2.7.81: `_limitTargetNum` 0 -> maxTargetNum 0x80, else bb `_maxTargetKey` or `_maxNum`)",
        "Default mode `_damageType` is the operator's attack type (over the description words); a Default mode BlockedOrAdvancedSelector with `_limitTargetNum` 0 and `_limitedMaxTargetNumToBlockedCnt` 1 hits the blocked list then the range, cut at max(1, block count) (假设：by field name; `_allowZeroBlockCntLimit` 0 -> at least 1); C12-O: while the operator is in the mode its skill prefab buffs SwitchMode into (Character `_modes` index, backend SkillCastPrefab; mode_change events), that mode's attack type / all-blocked selector apply (C10-O read `S<skill index + 1>` by name 假设：, retired); switching into a mode restarts the operator's attack timer ready (backend ModeAttack, the shared OnAttached rule 假设：); lord split: a Default UnitMode `_combat` MeleeAttack next to a RangedAttack `_attack` (trait 可以进行远程攻击，但此时攻击力降低至N%, N = trait bb atk_scale, `UpdateAtkScaleByTraitData` present) attacks with `_combat` (its `_damageType`, atk scale 1) while the owner blocks an enemy (假设：switch = blocks at least one), else with `_attack` at the trait atk scale (none while a skill whose mode lacks UpdateAtkScaleByTraitData runs) and its projectile"),
    OperatorPrefabTalent => ("operator talents from the prefab talent objects through the component interpreter (C11-O)", Stub, "<local-notes> Talents/<prefabKey> objects (data/operator_prefabs.json, m1run --extract-operator-prefabs; the candidate's prefabKey names the object, mode copies compared); component.rs CLASSES / bind_buff / C8 nodes; 当前共享实现 battle_advanced_character_validator, target_options_source.rs; enum AuraAbility.SelfOption (symbols 2.7.81) + GlobalAuraAbility.DealTarget 0x060167ae",
        "a talent candidate runs as its prefab objects (PassiveBuffAbility, ToggleablePassiveBuffAbility, AuraAbility with AutoLoadBoxRange = owner range, GlobalAuraAbility, child objects bound to the nearest Talent container) with the candidate blackboard as `<object name>.<key>`; one refused object refuses the whole talent; an object that differs in a mode the selected skill enters refuses; text asserted (rendered keys read, attribute words / values shown) and differences recorded, the prefab still runs; replaces C3 TalentSelfAttribute, C10-O OperatorFieldAura / OperatorTalentEvade; conditional / initial cost / born SP rules stay only for talents the interpreter refuses or that have no object"),
    OperatorSkillHitCc => ("operator skill hit crowd control: next attack stun / sluggish, duration attack@stun / attack@sluggish (C10-O; the skill-end BuffAfterAffecting stun runs from the skill prefab since C12-O, backend SkillCastPrefab)", Stub, "skill prefab attack `_activeBuffs` (data/skill_hit_buffs.json, m1run --extract-skill-hit-buffs), operator prefab skill mode attack `_activeBuffs` (data/operator_modes.json active_buffs); buff_table stun / sluggish; text 停顿 / 晕眩 N秒 asserted",
        "each crowd-control key must match a prefab buff of that key (buff_table stun / sluggish with loadFromDB, or inline STUNNED-only stun; template empty), life = the blackboard value (假设：life by buffKey); the skill attack adds the buffs to each target its packet reaches (after the damage, target alive; on a projectile at the reach) 假设：; (C12-O: the BuffAfterAffecting `_buffs` are bound from the skill prefab and land on the living owner at the skill end, backend SkillCastPrefab); probability / force / silence / sleep / levitate keys, other prefab buffs or a missing clause keep the skill refused (crowd_control / crowd_control_unstated)"),
    TraitNoM1Effect => ("trait clauses with no M1 effect (C10-O)", Stub, "character_table description; PRTS 执行者 / 重射手",
        "再部署时间大幅度减少 (redeploy only; M1 has no retreat / redeploy, as 撤退时返还初始部署费用); 高精度的近距离射击 accepted only for a plain single-target RangedAttack Default mode (no mechanism beyond the range table)"),
    EnemyRangedStop => ("ranged enemy stops while attacking (C12-E)", Stub, "Enemy.States.MoveState.OnTick 0x06012b78 (blocker -> COMBAT 3, _SearchAttackTarget -> ATTACK 2, else walk), AttackState.OnEnter 0x06012b7b (AttackWrapper.Cast 0x06012c43 + OnStartAttack) / OnTick 0x06012b7c (cast over -> MOVE 1) / OnExit 0x06012b7d, AttackWrapper.SearchTarget 0x06012c42 (`_attack` isReady && `_attackTrigger` Search), Enemy._SearchAttackTarget 0x06012ad5 (canUseAtkOrCbt = canUseAbility && !disarmed, 2.7.61); cast length AbstractAnimatedAbility.UpdatePlaybackSpeed (2.7.61 va 0x2D5993C, 当前共享实现 AttackAnimationDefinition); prefab UnitMode `_attack` / `_attackTrigger` / `_maxAnimScale` / `_animKey` + Spine clip (data/enemy_attack_cast.json)", "systems/enemy_fsm.rs: an enemy whose current UnitMode has a cast-able `_attack` (MeleeAttack / MultiMeleeAttack / RangedAttack) with a SelectorTrigger stops walking when the attack is ready and a range target exists (MOVE -> ATTACK, the cast in OnEnter), stands while the cast runs (cast = clip x min(max(period / clip, 0.1), `_maxAnimScale` when >= 0)), returns to MOVE the frame the cast is over and walks again from the next frame; 假设： the cast ends when that length has counted down in the ability loop (EasyToStartAbility pre / post delay coroutines not translated); a `_attack` of another class, or without a Spine clip, refuses (EnemyStateMachine)"),
    EnemyStateMachine => ("enemy state machine MOVE / ATTACK / COMBAT / STUN (C12-E)", Stub, "Enemy.ConstructStateMachine 0x06012ac9 -> Enemy.States.ConstructStateMachine 0x06012b4d (RegisterState ids: MOVE 1 default, ATTACK 2, COMBAT 3, STUN 4, DEAD 5, BORN 6, REACH_EXIT 7, REBORN 8, UNBALANCE 9, FALL_DOWN 10, DISAPPEAR 11, BLINK 12, FREEZE 13, LEVITATE 14, DIALOG 15, PALSY 16), StateMachine.Tick 0x06008200 / _SwitchStateInternal 0x0600820a / _FinishSwitchState 0x0600820b, Entity.OnTick 0x0601048f (state machine, buffs, SP, then the ability loop skipping Ability.IsOnFirstCastFrame 0x0600f66a), Ability.ResetCooldown / UpdateCooldownWhenFinish / get_isReady (2.7.61), Enemy.GetCurrentAttackOrCombatAbility 0x06012a8b (isInCombat && `_combat` -> `_combat`, else `_attack`), MoveState.OnTick 0x06012b78, AttackState.OnEnter / OnTick / OnExit 0x06012b7b-7d; CombatState 0x06012ba0-a2, C13 read (P2 2-3): CombatState.OnEnter / OnTick / OnExit 0x06012ba0-a2, CombatWrapper._PickAbility 0x06012c5c, the CombatFinishCallback, Unit.get_combat 0x06012f02 (`_combat` only), AbstractAnimatedAbility.get_escapeTime 0x06016688, StunState 0x06012bb2-b5", "当前默认实现，依据组件选项和黑板数据。"),

    // ---- damage pipeline ----------------------------------------------------
    DamagePipelineOrder => ("per-packet damage pipeline", Stub, "C1 brief §4, assessment §6",
        "penetrate -> CalculateDamageInternal -> fragile/protect -> shield -> HP -> callbacks; one packet at a time, never merged"),
    DamageFormula => ("BattleFormula.CalculateDamageInternal 0x0600fd9e", Original,
        "当前共享实现 当前共享实现",
        "PHYS max(atk*min, atk-max(0,def-pFixed)*(1-pRatio)); MAGIC max(atk*min, atk*max(0,100-max(0,res-pFixed)*(1-pRatio))*0.01); TRUE/HEAL atk"),
    DamageFormulaStatics => ("BattleFormula static +0x0 (minimum ratio)", Stub, "cctor body unread; PRTS",
        "minimum damage ratio 0.05 (PRTS: 至少造成攻击力5%的伤害)"),
    FragileProtect => ("damage scale (fragile / protect)", Stub, "C1 brief §4", "identity in C1 (no sources); stage value logged"),
    ShieldAbsorb => ("shield absorb", Stub, "C1 brief §4", "no shield sources in C1; stage value logged"),
    DeathCallback => ("unit death", Stub, "C1 brief §3", "HP <= 0 after a packet -> death event; the unit stops acting and its blocks are released in the same packet callback"),

    // ---- skills / talents / relics -----------------------------------------
    SpRecovery => ("skill SP recovery", Stub, "skill_table levels[].spData; PRTS 技力",
        "spType 1 +increment per second; 2 +increment per normal attack; 4 +increment per hit taken; capped at spCost; no SP while the skill is active/armed or the operator is stunned; a skill attack (next-attack) recovers none 假设："),
    SkillCharge => ("skill charges (spData.maxChargeTime)", Stub, "skill_table spData.maxChargeTime",
        "a full bar becomes a stored charge while fewer than maxChargeTime-1 are stored; a cast spends a stored charge first, else empties the bar 假设："),
    SkillTrigger => ("skill trigger (skillType)", Stub, "skill_table skillType; C2 brief",
        "skillType 2 auto: a next-attack skill arms when ready, a duration skill casts when ready and a normal-attack target exists 假设：; skillType 1 manual: snapshot skillScript (tick, charId) in PlayerInput, FIFO, waits until ready; skillType 0 / spType 8 passive never cast"),
    SkillCastPrefab => ("operator skills through the skill prefab: CastSkill + ActiveBuffAbility (C12-O)", Stub, "<local-notes> skill prefabs (data/operator_prefabs.json skills, m1run --extract-operator-prefabs); ActiveBuffAbility.DoOnSpellStart / StopAffect (2.7.61 rule-spec: the `_buffs` are added to the owner, source owner; StopAffect -> Entity.RemoveBuffs of that list); BasicSkill.AssignData literals \"duration\" / \"attack@\" / \"ability_range_radius\" (2.7.81, resolve_81_literal.py --layout direct-tag); Character._GetDefaultModeIndex 0x0601292b (default mode 0); Character `_modes` order (data/operator_prefabs.json modes)",
        "a skill whose prefab logic is CastSkill + ActiveBuffAbility (+ SelfSelector, BuffAfterAffecting) compiles in opskill.rs, else SkillCastOther: CastSkill / ActiveBuffAbility options outside the read set refuse (`_extraAttackBlackboardModeIndices`, `_canUseInAbnormalState`, `_limitGlobalTriggerTime`, `_useEscapeTime`, `_maxTriggerTime` != -1, `_defaultModeIndex` > 0 ...); the ability `_buffs` bind through component::bind_buff with the level blackboard + `duration` (the level duration; (假设：data shape: the skill buffs are LIMITED with durationKey duration / empty and lifeTime 0)); level duration <= 0 is an infinite skill (no `duration` injected; a finite buff then refuses); the cast starts the skill buff `skill:<id>` (life = duration, the `attack@` atk_scale / times / max_target AttackModifier) and adds the ability buffs to the owner; the skill end removes them (reason skill_stop_affect, their ON_BUFF_FINISH runs) and adds the BuffAfterAffecting `_buffs` to the living owner; buff graphs may only SwitchMode (TARGET / SOURCE = the owner), into one `_modes` index whose mode has no other logic object and the Default attack class / combat / selector (backend OperatorAttackModes); `_attackBlackboardModeIndex` / `_rangeIdModeIndex` -1 or that mode; attack@stun / attack@sluggish need the mode attack `_activeBuffs` (backend OperatorSkillHitCc); a blackboard key no compiled object reads refuses; text asserted (opcomp::text_check), differences recorded, the prefab still runs.  Replaces the C2 blackboard / text attribute family (SkillCastAttribute, retired).  C20 (`2`): a level duration <= 0 whose ActiveBuffAbility buffs are all IMMEDIATELY graph buffs is an instant skill (ActiveBuffAbility.SetLifeTime 0x0601635f: ability lifetime = max of the buffs' FetchDuration, 0 (假设：for IMMEDIATELY); get_isAffecting 0x0601634f): the skill buff gets lifetime 0 and ends at its first tick; the buff graph may also ModifyCost"),
    SkillAttrFormula => ("skill attribute formula item", Stub, "description placeholder format",
        "{key:0%} percent -> MULTIPLIER, plain {key} -> ADDITION; no placeholder: atk/def/max_hp MULTIPLIER, others ADDITION 假设："),
    SkillCastNextAttack => ("next-attack skills (下次攻击)", Stub, "skill_table blackboard atk_scale/times + description text",
        "duration 0, keys within atk_scale/times, text says 下次攻击: the next normal attack deals `times` packets of atk x atk_scale, damage type from the text (法术/真实/物理) else the operator's; consumed by that attack"),
    SkillCastOther => ("other operator skills", Refuse, "skill census families",
        "families not executed in C2 (passive, ammo, heal, crowd control, multi-target/area, probability/cost/talent-scaled, text extras): SP fills, never cast"),
    MultiTargetSkill => ("skill attack@max_target / max_target", Stub, "skill_table blackboard; description 同时攻击N个目标",
        "up to N targets: own blocked list first (block order, BlockedOrAdvanced), then range candidates in selector order, no duplicates (假设：concatenation); each target gets `times` packets"),
    RangeForwardExtend => ("ability_range_forward_extend", Stub, "AttributeType 15 (AbilityRangeForwardExtend)",
        "假设： each range row's front-most tile is repeated n more columns forward"),
    BuffOverride => ("Buff override groups (DEFAULT/STACK/UNIQUE/EXTEND/EXTEND_TIME)", Stub,
        "当前共享实现 engine-m17/m18 (2.7.71 OverrideGroup._DoAddInternal 0x2556F70, _DoUpdateInternal 0x25572A4, Buff._AddStack 0x2555484, _FillRemainingTime* 0x2555570/0x255564C, _ExtendRemainingTime 0x2555838, Buff.CompareTo)",
        "group key overrideKey else buffKey, disableOverride -> none; DEFAULT priority queue (strictly higher priority takes over, ties keep incumbent, highest waiting promoted on finish); STACK +1 to cap, remaining=max; UNIQUE drops newcomer; EXTEND remaining=max; EXTEND_TIME remaining+=incoming"),
    BuffPriority => ("Buff._CalculatePriority", Stub, "当前共享实现 calculate_priority (2.7.61 va 0x250239C)",
        "priority >= 0 fixed; else RoundToInt(1000 x sum of static modifier values)"),
    BuffLifetime => ("Buff remaining time / DecStackCntOrMarkFinish", Stub, "buff_table lifeTime/clearAllStackCntWhenTimeUp",
        "remaining -= dt at the start of the owner's Units slot (waiting members too) 假设：; at 0 a STACK buff without clearAllStackCntWhenTimeUp loses one stack and re-arms 假设：, else finishes; C10: LIMITED with the duration key missing from a known blackboard and lifeTime 0 lives until the first tick (当前共享实现 resolve_lifetime, Buff.OnTick 0x25057E0); C11: a graph buff of that kind binds as well (CBuff limited_zero: ON_BUFF_START at the add, the finish at the first tick, not IMMEDIATELY); a `loadFromDB` buff is bound as its buff_table row (backend BuffDbLoad), so the rule reads the row's lifeTime; C13 (16, Buff._PreprocessDeltaTime 0x0600fefe, _GetAbnormalResistanceForThisBuff 0x0600feff): a statusResistable buff (buff_table statusResistable YES, or AUTOMATIC with STUNNED; prefab buffs AUTOMATIC) counts dt / max(0.001, ONE_MINUS_STATUS_RESISTANCE (AttributeType 26, base 1) x (1 - r)), r = 0 (no M1 source of a per-flag abnormal resistance)"),
    BuffModifierLayout => ("Buff._LoadAttributesModifier", Stub, "当前共享实现 laid_modifier_value / process_final_scaler (2.7.61 va 0x3EEE7EC)",
        "value x stackCnt, then ProcessFinalScaler (v>=0 ? v : 1+v) on FINAL_SCALER; folded by the attribute chain"),
    BuffTableData => ("BuffData (buff_table.json)", Stub, "gamedata buff_table.json",
        "overrideKey/overrideType/maxStackCnt/refreshRemainingTimeWhenStackMax/clearAllStackCntWhenTimeUp/independentCharacterSource/attributeModifiers/abnormalFlags read as written; only STUNNED among abnormal flags is executed (C10 component buffs: also 2 / 9 / 15, backend TargetFree)"),
    BuffEvents => ("buff_add / buff_remove / buff_stack / buff_refresh", Stub, "m1-plan §5",
        "every change emits an event with buff uid/key/source kind/override type/reason, stack pre/post, remaining, enabled and the owner's touched attributes pre/post"),
    BuffAttributeSync => ("attribute-derived components", Stub, "Attributes dirty -> Entity reads",
        "after every buff change: stats, attack period, move speed, block capacity, range are re-derived from the attribute chain"),
    MaxHpChange => ("max HP change while alive", Stub, "native body not read",
        "假设： HP keeps its ratio to max HP"),
    AttackPeriodChange => ("attack interval change mid-cycle", Stub, "native body not read",
        "假设： the new period applies from the next Next(); the running countdown is kept"),
    AbnormalStun => ("AbnormalFlag STUNNED", Stub, "buff_table stun (abnormalFlags STUNNED); PRTS 晕眩; C13: enemy StunState 0x06012bb2-b5 (P2 3), operator StunState 0x060129b7-ba + BasicState.ShouldSwitchToAbnormalState 0x0601297f (P2 4.2), Entity.OnTick 0x0601048f ability loop without a stun gate",
        "当前默认实现，依据组件选项和黑板数据。"),
    AbnormalPrefabFlags => ("AbnormalFlag BLOCK_FREE / INVINCIBLE / UNBALANCE_IMMUNE / DISARMED / UNMOVABLE(_PRIVATE) on prefab buffs", Stub, "C# AbnormalFlag values 3/5/8/11/13/22 (当前共享实现); flag names",
        "C5, enemy prefab buffs only: BLOCK_FREE never blocked (a held block is released at the owner's update); INVINCIBLE packets settle with 0 HP damage and no hit callbacks 假设：; UNMOVABLE no movement (block / attack unchanged); DISARMED no normal attack, timer stopped (假设：like stun); UNBALANCE_IMMUNE state only (no M1 unbalance source); `abnormalImmunes` remove those flags from the owner's set (immunes to flags M1 never sets and `abnormalComboImmunes` change nothing); any other flag or an anti / combo list refuses the object"),
    RngConsumption => ("runtime random draws", Stub, "C2 brief §4; LegacyRandom",
        "one battle stream: construction-time random spawn groups first (wave/fragment/group order), then runtime checks in phase order -> unit order (ascending uid) -> buff order (ascending buff uid) -> packet order; each reached check consumes exactly one Sample (also for p=0/1) and succeeds when Sample < p (假设：consumer); C2 runtime consumers: EtEvade (one draw per physical packet reaching an active dodge check, in deal_damage before the formula)"),
    EnemyFacing => ("enemy facing (left/right)", Stub, "native body not read",
        "假设： faces the x-direction of its last horizontal movement; initial facing toward the first move target (right if vertical); ShowTrigger overrides"),
    EnemyTalentFormula => ("enemy talent value -> formula item", Stub, "talentBlackboard values",
        "假设： magic_resistance/taunt_level ADDITION; attack_speed MULTIPLIER when |v|<1 else ADDITION; atk/def/max_hp/move_speed MULTIPLIER when |v|<10 else ADDITION"),
    EtUnblockable => ("handbook 无法被阻挡", Stub, "enemy_handbook_table abilityList text",
        "enemies whose handbook says 无法被阻挡 are never blocked"),
    EtStunOnAttack => ("talent Combat.attack@stun", Stub, "handbook 攻击会晕眩目标; buff_table stun",
        "each attack hit adds buff_table `stun` with life = attack@stun seconds to the target"),
    EtDirectionalDamage => ("talent Weakness.damage_resistance", Stub, "当前默认实现，依据组件选项和黑板数据。",
        "physical/magical packets from the protected side (relative to facing; equal x = front 假设：) are scaled by 1-damage_resistance in the fragile/protect stage"),
    EtFaceMostOperators => ("talent ShowTrigger", Stub, "handbook 始终面向我方干员数量较多的方向",
        "faces the side with more live operators, re-evaluated every update; ties keep facing"),
    EtUiOnly => ("talent WeaknessUI.value", Stub, "key name (weak-point UI)",
        "假设： display only; no battle effect"),
    EtStackOnEnemyDeath => ("talent enhance", Stub, "handbook 每有一个敌人死亡时攻击力与攻击速度提升，最多提升10次",
        "every other enemy death adds one STACK of the blackboard modifiers, cap max_stack_cnt"),
    EtPeriodicSelfDamage => ("talent periodic_damage.damage", Stub, "handbook 会逐渐损失生命",
        "假设： TRUE self damage of `damage` every 1 s"),
    EtTimedOnDamaged => ("talent SpeedUp {cooldown,duration,move_speed}", Stub, "handbook 受到伤害后奔跑，移动速度短暂大幅提升",
        "on a damaging hit, if off cooldown: move_speed buff for duration; 假设： cooldown from trigger, DEFAULT override"),
    EtTimedDebuffOnAttack => ("talent ReduceBlockCnt {block_cnt,duration}", Stub, "handbook 攻击后暂时减少我方单位阻挡数上限",
        "block_cnt ADDITION debuff on the hit operator for duration; 假设： DEFAULT override (refresh, no stack)"),
    EtEvade => ("talent Evade.prob (+duration/hp_ratio)", Stub, "handbook 未被阻挡时有几率闪避物理攻击 / 初始拥有100%物理闪避 / 生命值首次降至一半以下后100%物理闪避",
        "physical packet from another unit is dropped before the formula (no damage, no on-hit); 假设： one draw per packet reaching an active check (RngConsumption)"),
    // ---- C4 enemy talent subsystems ------------------------------------------
    UnitPrefabs => ("enemy / operator prefab facts (ability fields, talent buffs, projectile colliders, Spine clips)", Stub,
        "<local-notes> (2.7.71 APK prefabs) -> data/unit_prefabs.json (m1run --extract-unit-prefabs)",
        "embedded compact copy; read by talent shapes (element type, boom projectile, dead-spawn template, refracting buff) and render hints; no constant is taken from observation"),
    EnemyAttackDamageType => ("enemy normal attack _damageType", Stub, "prefab UnitMode._attack/_combat ability `_damageType` (1 PHYSICAL, 2 MAGICAL, 3 TRUE)",
        "C1-C3 settled every enemy attack as PHYSICAL; C4 reads the prefab attack ability (missing prefab -> PHYSICAL 假设：)"),
    EtElementOnAttack => ("talent <prefix>.{attack@ep_damage_ratio} (the attack reads the key `ep_damage_ratio`; any prefix: EpDamage / epAttack / epdamage / combat)", Stub,
        "prefab attack `_elementDamageType` (1 神经 2 侵蚀 3 灼燃 4 凋亡 5 狂躁) + handbook 攻击(额外)造成X损伤; BattleFormula.CalculateElementDamage 0x0600fda0/0x0600fda2",
        "each normal-attack packet that hits adds element damage = max(atk x ratio x 0.05 (假设：min static), atk x ratio x max(0, 1 - max(0, epResistance) x 0.01)) to the target's bar (epResistance 0: no source in M1); area / chain hits use the same per-target element callback"),
    ElementBar => ("element bar accumulation and burst (operator side)", Stub,
        "gamedata_const termDescriptionDict ba.dt.neural / erosion / burning / apoptosis (累计至1000时 ...); buff_table ep_break_*_char",
        "bar += damage; at >= 1000 the bar resets to 0 and bursts: 神经 1000 TRUE + stun 10 s; 侵蚀 DEF -100 (permanent) then 800 PHYSICAL; 灼燃 RES -20 for 10 s then 1200 MAGICAL; 凋亡 15 s: no skill cast, -1 SP/s, 100 MAGICAL per second; 假设： no accumulation during a burst window, no decay, effect order = text order"),
    ElementBurstRampage => ("狂躁损伤 burst", Refuse, "ba.dt.rampage", "C4: 每次攻击时提升50，最多600 not read; carriers whose element is 狂躁 stay refused"),
    EtDeadSpawn => ("talent DeadSpawn {cnt, enemy_key}", Stub,
        "buff template enemy_dead_spawn (ON_OWNER_KILLED -> SummonEnemiesFollowMyRoute: useMapPosition, randomOffsetBound 0.5, randomDelayRange 0.7, managedByScheduler) + handbook 被击倒后生成N个",
        "当前默认实现，依据组件选项和黑板数据。"),
    SummonRandom => ("SummonEnemiesFollowMyRoute random offset / delay", Stub, "template fields _randomOffsetBound / _useRandomDelay _randomDelayRange",
        "假设： per summoned unit three LegacyRandom draws in order delay, offset x, offset y; delay = draw x range, offset = (2 draw - 1) x bound; C23 (`2` on, Execute 0x06018168 / d__129 0x06011a50): all delays drawn at Execute (Range(0, range)), each unit's offset x then y drawn at its spawn (Range(-b, b)) and kept only when the tile under it is walkable (假设：0x0291f004); onlyOne: host position, no draw"),
    EtDamageResist => ("talent dmg_res {damage_resistance}", Stub, "handbook 受到的物理和法术伤害大幅降低",
        "physical / magical packets taken x (1 - damage_resistance) in the fragile / protect stage (假设：same form as Weakness)"),
    EtBuffToBlocker => ("talent buff_to_blocker {block_cnt, max_valid_stack_cnt}", Stub, "handbook 阻挡该敌人的单位阻挡数上限+N（最多+M）",
        "while blocked, the blocker carries one BLOCK_CNT +N buff per blocked carrier (source); only max_valid_stack_cnt instances of the key count (BuffMaxValidStack)"),
    BuffMaxValidStack => ("BuffData.maxValidStackCnt", Stub, "buff_table / prefab maxValidStackCnt field",
        "假设： the modifiers of at most maxValidStackCnt stacks summed over enabled instances of the same buff key count, oldest first"),
    EtAtkScaleVsTarget => ("talent atkup {atk_scale} vs frozen target", Stub, "handbook 攻击被冻结的目标时攻击力提升 / 攻击冻结的我方目标造成伤害提升; shared Cond (cond.rs)",
        "normal-attack atk x atk_scale when the target carries FROZEN; no executed buff sets FROZEN in M1, so the condition is honestly false until freeze sources exist"),
    // ---- C4 conditional trigger parts (operator talents, cond.rs) -----------
    CondSelfBlocking => ("talent ATTR + cnt: 阻挡N个(及)以上的敌人时", Stub, "character_table talents blackboard {cnt, attrs} + text",
        "attribute buff on the operator while Blocker.used >= cnt, re-checked in its update slot, removed when the count drops (假设：>= cnt for 以上)"),
    CondSelfDeployedWithin => ("talent ATTR + duration: 部署后N秒内", Stub, "character_table talents blackboard {duration, attrs} + text",
        "attribute buff while play_time - deploy time < duration"),
    CondStackOnField => ("talent ATTR + interval(+max_stack_cnt): 在战场停留N秒后 / 每在场上停留N秒", Stub, "character_table talents blackboard + text",
        "one STACK of the attribute buff each interval seconds on the field, at most max_stack_cnt (1 for 停留N秒后); checked in the update slot (first stack at deploy + interval)"),
    CondStackOnKill => ("talent ATTR + max_stack_cnt: 每击杀一名敌人", Stub, "character_table talents blackboard + text",
        "one STACK of the attribute buff per enemy killed by the operator's packet, at most max_stack_cnt; permanent"),
    CondAtkScaleVsTarget => ("talent atk_scale vs target condition (飞行/空中, 被阻挡, 未被阻挡)", Stub, "character_table talents blackboard {atk_scale} + text",
        "packet atk x atk_scale when the target condition holds at packet build (假设：multiplies after the skill scale)"),
    CondDamageScaleVsTarget => ("talent damage_scale vs target condition (未被自身阻挡, 生命值低于/高于X%)", Stub, "character_table talents blackboard {damage_scale[, hp_ratio]} + text",
        "damage after the formula and the protect stage x damage_scale when the target condition holds at settle (假设：strict < / > on hp ratio)"),
    CondPenetrateFixed => ("talent def_penetrate_fixed / magic_resist_penetrate_fixed", Stub, "character_table talents blackboard + 攻击无视目标N的防御力 / 法术抗性",
        "added to the packet's fixed penetration when its damage type matches (physical -> def, magical -> res)"),
    BlockCntChange => ("block capacity change while blocking", Stub, "",
        "假设： capacity below load releases the most recently blocked enemies first"),
    OperatorTalent => ("operator talents (non-executed families)", Refuse, "", "C3: talents outside the executed families (optalent.rs census) are refused per operator"),
    OperatorTrait => ("operator traits (non-executed clauses)", Refuse, "", "C3: a trait with any clause outside the executed families (block count, magic damage, fly first, cost on kill, retreat refund) is refused"),
    TalentInitialCost => ("talent candidate: initial deploy cost", Stub, "character_table talents (blackboard {cost} + 初始部署费用 text)",
        "squad member adds cost to the battle's initial cost"),
    TalentBornSp => ("talent candidate: SP on deploy", Stub, "character_table talents (blackboard {sp} + 部署后立即获得N点技力 text)",
        "+N SP when deployed (假设： clamp to [0, spCost], same as ModifySp)"),
    TraitCostOnKill => ("charger trait: cost on kill", Stub, "character_table description 击杀敌人后获得1点部署费用 + trait blackboard {cost: 1}",
        "the killer gains cost (capped at max cost 假设：) when its packet kills an enemy"),
    SpRecoveryAttribute => ("Attr SP_RECOVERY_PER_SEC on spType 1", Stub, "character_table spRecoveryPerSec (1.0) / talent texts 技力自然回复速度",
        "假设： per-second SP gain = increment x SP_RECOVERY_PER_SEC x dt (raw 1.0 keeps C2 numbers)"),
    EnemyTalent => ("enemy talentBlackboard (other families)", Refuse, "talent census", "families / key shapes not executed in C2 refuse per enemy:key"),
    EnemySkill => ("enemy skills (other families)", Refuse, "enemy_skill.rs census", "C4: skills[] entries outside the executed families refuse per enemy:prefabKey (label = census family)"),
    EnemySkillAnimOnly => ("enemy skill = EmptyAnimatedAbility + AlwaysTrigger", Stub, "prefab Skills/<prefabKey>: one EmptyAnimatedAbility, no buffs, no actions, empty blackboard",
        "presentation only: no battle effect; 假设： the cast animation does not hold movement or the attack cycle"),
    EnemySkillNextAttackStun => ("enemy skill Melee/RangedAttack + one loadFromDB active buff (stun or any row, e.g. e2c_cold)", Stub, "prefab Skills/<prefabKey> _activeBuffs [one row]; skills[].spCost and the duration key (stun / freeze); handbook 攻击N次后，下一次攻击会晕眩目标 / 能在数次攻击后晕眩我方单位 / ...对目标施加寒冷效果",
        "当前默认实现，依据组件选项和黑板数据。"),
    EnemySkillCooldownSelfBuff => ("enemy skill EnemySkill + dormant EmptyAnimatedAbility + BuffAfterAffecting + AlwaysTrigger (C8)", Stub,
        "EnemySkill.OnTick 0x0601030f / CheckTrigger 0x0601030b, BuffAfterAffecting.OnEvent 0x06016fad (<local-notes>); skills[].cooldown / initCooldown; prefab Skills/<prefabKey> _buffs",
        "cooldown counts down from initCooldown; at 0 (not stunned unless _ignoreSilence, under _maxTriggerTime) the skill casts: skill_start, the buffs go on the owner, cooldown restarts (假设：count down then check in one tick; the animation holds nothing)"),
    EnemySkillActiveBuff => ("enemy skill EnemySkill + ActiveBuffAbility + SelfSelector/SelectorTrigger (T07a)", Stub,
        "ActiveBuffAbility 2.7.81: DoSetData 0x0601635b, SetLifeTime 0x0601635f, OnSpellStart 0x0601635e, DoOnSpellStart 0x06016360, StopAffect 0x06016353, Reset 0x0601635c; EnemySkill.CheckTrigger 0x0601030b / OnTick 0x0601030f; skills[].cooldown / initCooldown / blackboard duration; prefab Skills/<prefabKey> _buffs",
        "cooldown counts down from initCooldown; at 0 (not stunned unless _ignoreSilence, under _maxTriggerTime) SelfSelector/SelectorTrigger is always satisfied: skill_start, every `_buffs` entry is added to the owner (source owner, ability blackboard), tracked; at the ability lifetime (bb duration) StopAffect removes exactly that list 假设：; other triggers / animated options refuse per prefabKey"),
    // ---- C5 component classes (component.rs, systems/components.rs) -------
    Component => ("prefab object with a component class / option / template node not implemented", Refuse, "component.rs CLASSES / NODES",
        "C5: the object (ability + its trigger / selector / range / validator / checker / talent container) is refused as a whole, detail enemy:path:Class (reason); never half-run"),
    CompPassiveBuffAbility => ("PassiveBuffAbility", Original, "Ability.AddPassiveBuffs 0x0600f681 (<local-notes>)",
        "on attach (spawn) each `_buffs` entry is added to the owner (source owner, ability blackboard = talentBlackboard `<object>.*`); migrated: C2 taunt / C4 refracting (EtStatic)"),
    CompToggleablePassiveBuffAbility => ("ToggleablePassiveBuffAbility + HpRatioToggleChecker / BlockedToggleChecker", Stub, "prefab fields `_checker`, `_buffs`, `_unmanagedBuffsWhenToggleOn`, checker `_maxHpRatio` / `_useLTForMax` / `_toggleOnce`, `_blockMinCnt` / `_blockMaxCnt`",
        "`_buffs` held while the checker is on, unmanaged buffs added on each off->on edge; HP checker on while hp/max <= max ratio (假设： <=; `_useLTForMax` <), evaluated at attach and after each packet; `_setInitialToggle` or a missing `_maxHpRatio` refuses the object; blocked checker in the owner's update slot; migrated: C2 atkup (EtAtkUpLowHp), Def (EtWhileBlocked)"),
    CompAuraAbility => ("AuraAbility / GlobalAuraAbility + TargetValidator + CircleRange / GlobalRange / PhysicsRange (C10: its CircleCollider2D at offset 0, see component CLASSES)", Stub, "prefab fields `_buffs`, `_targetValidator._targetOptions`, `_selfOption`, `_removeBuffWhenTargetLeave` / `_removeBuffWhenAbilityDetached`; range_radius blackboard",
        "in the owner's update slot the set of units inside the range passing the validator carries the buffs (source owner), others lose them; owner death removes all; 假设： `_selfOption` 0 excludes the owner like 2 (C2 EtAura rule kept); migrated: C2 defup / atkSpeedDown / strength (EtAura)"),
    CompDeathBurst => ("BslimeTalent_1 (client-specific class; xLua hotfix delegates in 2.7.81)", Stub, "prefab `_buffs` = one INFINITY buff, template projectile_on_killed (ON_OWNER_KILLED CheckAbnormalFlag SILENCED unset -> EmitProjectile BUFF_OWNER -> TARGET); bb `projectile` -> projectile HitBehaviour (`_onlyCheckHitWhenReachTarget`, targetSide / motion / category) + CircleCollider2D radius; `_projectileActions` AdvancedApplyDamage (`_damageType`, `_atkScaleVar` else `_defaultAtkScale`); `_projectileBuffs`. Replaces C4 EtBoomOnDeath",
        "on the owner's death: owner atk at death x scale, node damage type, then the projectile buffs (source owner), to every live unit passing the HitBehaviour options whose position is within the collider radius of the owner, ascending uid; 假设： the projectile reaches at once and hits by centre distance; no M1 silence source"),
    CompReborn => ("RebornTalent: fake death + RebornState + reborn", Stub, "2.7.81 rule-spec RebornTalent.AssignData / CheckReborn, Unit.OnHpZero / CheckReborn / DoFakeDeath / DoReborn, Enemy.DoFakeDeath / DoReborn, Enemy.States.RebornState (OnEnter / OnTick / _CheckRemainingTime / _PlayAnimation, abnormalFlagMask 0x128); talentBlackboard `<talent>.duration / hp_ratio / max_respawn_cnt`; prefab `_maxRespawnCnt`, `_modeIndex`, `_buffs`",
        "HP 0 with respawns left: block released, buffs cleared, RebornState (BLOCK_FREE / INVINCIBLE / UNBALANCE_IMMUNE, no move / attack) for `duration`; OnTick remaining >= dt -> -= dt else reborn: HP = maxHp x hp_ratio, `_buffs` (source owner), enemy SP 0; events fake_death / reborn; 假设： untargetable while reborning (out of the live enemy list, win waits), attack timer ready and steering at rest after the FSM restart; `_modeIndex` outside `_modes` = no switch; other options / mode switches / ability-handled reborns refuse (component.rs CLASSES RebornTalent)"),
    CompPassiveAttachmentAbility => ("PassiveAttachmentAbility", Stub, "prefab `_additiveActiveBuffs`, `_targetFamilyMask` 3",
        "each normal-attack hit adds the buffs to the target (source owner) (假设：mask 3 = normal attack); migrated: C2 defdown (EtDebuffOnAttack), now grouped by the prefab buffKey (C3 report §5)"),
    CompDormant => ("EmptyAbility / EmptyActiveAbility / EmptyAnimatedAbility (no buffs) / NeverTrigger-gated objects / non-default mode objects", Original,
        "class names; Enemy._modes[0]", "no battle effect: empty class bodies, a trigger that never fires, a mode no executed node switches to"),
    CompTalentContainer => ("Talent / SilenceableTalent / AppearSyncedTalent", Stub, "prefab Talent component; talentBlackboard `<name>.<key>`",
        "binds the blackboard and attaches at spawn; no M1 source silences; 假设： appear = spawn; `_attackBlackboardModeIndex` 0 (also when absent) or a mode with a normal attack refuses the object, its `attack@` keys stay EnemyTalent refusals"),
    CompTemplateNoEffect => ("buff template of pure / inert nodes only", Stub, "component.rs is_pure_node / INERT_NODES (log_killed: LogExtraBattleInfo; extra_battlelog_table.json)",
        "flow / condition / local-blackboard nodes gating only presentation or battle-log nodes change no battle state: empty program"),
    CompSwitchMode => ("buff template node SwitchMode + mode objects (`Enemy._modes[i]`, Talent `_attackBlackboardModeIndex` i)", Stub, "prefab `_modes`, UnitMode `_attack`; buff_template_data SwitchMode fields",
        "C5: on ON_TAKE_DAMAGE the owner switches to mode i: old-mode objects detach (buffs removed, reason mode_detach), new-mode objects attach with the attack blackboard `<talent>.attack@k`; only modes without a normal attack; emits mode_change (假设：the route and position are kept); migrated: C2 run (EtMoveSpeedOnFirstHit, enemy_duckmi_t / bearmi)"),
    CompPresentation => ("rendering / audio / HUD components (ShadowController, *EffectEmitter, Spine, *HudPluginTalent ...)", Original, "component.rs PRESENTATION",
        "no battle state; dropped by the extractor"),
    HpRecovery => ("hpRecoveryPerSec", Refuse, "", "non-zero regeneration not implemented"),

    // ---- end ----------------------------------------------------------------
    EndConditions => ("battle end", Stub, "roguelike hp; scheduler", "lose when life point <= 0; win when all actions executed and no enemy left; timeout at maxTicks"),
}

impl Mech {
    pub fn info(self) -> &'static Mechanism {
        &REGISTRY[self as usize]
    }
}

impl td_core::event::RefusalCode for Mech {
    fn code_name(&self) -> String {
        format!("{self:?}")
    }

    fn code_token(&self) -> &'static str {
        self.info().token
    }
}

pub fn counts() -> (usize, usize, usize) {
    let mut o = 0;
    let mut s = 0;
    let mut r = 0;
    for m in REGISTRY {
        match m.backend {
            Backend::Original => o += 1,
            Backend::Stub => s += 1,
            Backend::Refuse => r += 1,
        }
    }
    (o, s, r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_index_matches_enum() {
        for (i, m) in REGISTRY.iter().enumerate() {
            assert_eq!(m.id as usize, i);
            assert!(!m.basis.is_empty(), "{:?} needs a basis", m.id);
        }
    }

    #[test]
    fn every_stub_has_a_basis_and_source_or_inline_assumption() {
        for m in REGISTRY.iter().filter(|m| m.backend == Backend::Stub) {
            assert!(!m.source.is_empty() || m.basis.contains("[ASSUMED]") || m.basis.contains("假设："), "{:?}", m.id);
        }
    }
}
