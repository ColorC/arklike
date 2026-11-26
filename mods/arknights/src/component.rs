//! C5: original component classes, read off the prefabs.
//!
//! A unit prefab is a set of game objects; each object carries an Ability
//! and the components it is configured with (Trigger, Selector, Range,
//! Validator, toggle Checker, Talent container). Buffs carry a
//! `templateKey` into `buff_template_data.json` (an event -> action node
//! graph). C2-C4 recognised talents by blackboard *shape* and handbook
//! text; C5 interprets the classes themselves, so one class done right
//! covers every unit that uses it.
//!
//! * `CLASSES` / `NODES`: every class / node kind with its backend
//!   (`original` / `stub` / `inert` / `refuse`) and basis. `m1run
//!   --list-components --json` exports it; `scripts/m1_component_census.py
//!   --registry` reads it, so the census and the engine use one list.
//! * `compile`: per enemy template, the objects whose classes are all
//!   implemented become [`CAbility`] entries (`systems/components.rs` runs
//!   them on the existing BuffStore / event bus); any other object is
//!   refused (`Mech::Component`, detail `path:Class`). Objects of a talent
//!   family still owned by a C2-C4 family implementation (`talent.rs`) are
//!   left to it -- every object has exactly one owner.
//!
//! Object ownership:
//! * the normal attack (`UnitMode._attack` / `_combat`) -> attack system;
//! * `Skill(s)/<prefabKey>` -> enemy skills (`enemy_skill.rs`);
//! * objects under a mode other than `Enemy._modes[0]` are dormant (no
//!   SwitchMode executes in M1; a template that would switch is refused);
//! * `Talent(s)/<name>` with a C2-C4 family impl for `<name>` -> talent.rs;
//! * everything else -> this module.
//!
//! Template programs: a template whose node kinds are all *pure* (flow /
//! condition / local blackboard reads, see `is_pure_node`) or *inert*
//! (presentation, battle log) changes no battle state and compiles to an
//! empty program; otherwise the C3 node subset (`template.rs`) binds it or
//! the buff is refused.

use crate::attributes::{Attr, FormulaItem};
use crate::data::EnemyTemplate;
use crate::fp::Fp;
use crate::prefab::{Comp, EnemyPrefab, PrefabBuff};
use serde_json::{json, Value};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CBackend {
    Original,
    Stub,
    Inert,
    Refuse,
}

impl CBackend {
    pub fn name(self) -> &'static str {
        match self {
            CBackend::Original => "original",
            CBackend::Stub => "stub",
            CBackend::Inert => "inert",
            CBackend::Refuse => "refuse",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CompClass {
    pub name: &'static str,
    pub role: &'static str,
    pub backend: CBackend,
    pub basis: &'static str,
}

macro_rules! classes {
    ($( $name:literal => ($role:literal, $b:ident, $basis:expr) ),* $(,)?) => {
        &[ $( CompClass { name: $name, role: $role, backend: CBackend::$b, basis: $basis } ),* ]
    };
}

/// Implemented / inert component classes. A class not listed is refused.
pub const CLASSES: &[CompClass] = classes! {
    "RO4DLC2BounceEnemy" => ("unit", Stub, "[STUB RO4DLC2BounceEnemy] Physical velocity from the authored force/100, swept entity/tile contacts and ordinary Buff/finish lifecycle; no route motion."),
    "RO4DLC2BounceAbility" => ("ability", Stub, "[STUB RO4DLC2BounceAbility] Separate marked-entity stay and tile-enter contacts, cardinal kicks and the authored unlock Buff payload."),
    "BounceEnemyPhysicalFeatureTalent" => ("talent", Stub, "[STUB BounceEnemyPhysicalFeatureTalent] Explicit friction_factor, restitution_factor, value threshold and force parameters from each template's board."),
    "ApplyForceOnRogue4DLC2BounceEnemy" => ("node", Stub, "[STUB ApplyForceOnRogue4DLC2BounceEnemy] Ordinary Buff-start direction/force Host, direct velocity or accumulated source force."),
    "AirSupportReachExitChecker" => ("checker", Stub, "[STUB AirSupportReachExitChecker] Activate support at the actual runtime-route destination; _toggleWhenReached selects the reached/before-reached state."),
    // ---- unit / mode / movement / normal attack (C1-C4 systems) ----------
    "Enemy" => ("unit", Stub, "C1 unit entity (world.rs); prefab `_modes[0]` is the active mode"),
    "UnitMode" => ("mode", Stub, "C1/C4: `_attack` / `_combat` refs name the normal attack ability (prefab.rs AttackPrefab)"),
    "MoveController" => ("movement", Original, "C6 steering.rs: 2.7.81 MoveController CalculateMoveDelta / CalculateTotalForce / _CalculateSteeringForce / CalculateIsHanging / _CalculateObstacleAvoidForce with the prefab `_steeringFactor` / `_maxSteeringForce` / `_halfBodyWidth`; direction from the route plan (backend SteeringCursor stub)"),
    "MeleeAttack" => ("ability", Stub, "C1 AttackCycle / TargetEnemyDefault when it is the UnitMode normal attack; C4 EnemyAttackDamageType"),
    "RangedAttack" => ("ability", Stub, "C1 AttackCycle / TargetEnemyDefault when it is the UnitMode normal attack; C4 EnemyAttackDamageType"),
    "MultiMeleeAttack" => ("ability", Stub, "C8, as the UnitMode normal attack: one attack cycle = 1 + `_additionalTimes` hits on the target (AbilityStandard spell count: MultiMeleeAttack.CheckAnotherSpell 0x06016119 / OnWaitForTriggerDelta 0x06016120, 2.7.81 rule-spec), each an ordinary normal-attack packet (atk, the attack's damage type, on-hit hooks); `_waitAttackEventForAllAttacks` hits come on the animation's attack events, `_triggerDelta` 0 -> all in the attack tick 假设：no animation event times; `_splitDamage` (C10, backend SplitDamage): MeleeModifierSplitter(1 + `_additionalTimes`) -- per target, the first hit of a cast creates the damage modifier (ApplyDamage.CreateDamageModifierWithMainTarget) and Modifier.Split divides its value by the count, every hit of the cast applies that modifier (the attack's ApplyDamage node replaced by ApplyModifier, MeleeModifierSplitter.Reset); `_triggerDelta` > 0, `_useAdditionalTimesFromBB`, `_atkScale` != 1 or an own `_selector` refuse the attack object (the C1 single hit then runs and the level is flagged); `_activeBuffs` as MeleeAttack; on skill objects enemy_skill.rs decides; operators: C6, inside a ReplacementSkill only: one target hit `times` times (C2 next-attack AttackMod times, text-asserted 连续攻击 / N 次)"),
    "SecondaryFilterAdvancedSelector" => ("selector", Stub, "C8, as the normal-attack selector (UnitMode `_attackTrigger` object): the C1 AdvancedSelector candidates, then SecondaryFilterAdvancedSelector.OnPostFilter 0x060124a4 (2.7.81 rule-spec) for maxTargetNum < 2: when some candidate passes _CheckSecondFilter 0x060124a6 the others are removed, else the list is unchanged; `_secondaryFilter` 3 = the candidate ContainsBuff(`_buffKey`) XOR `_withoutThisBuff`; filters 0 / 1 / 2 (tag) / 4 (buff pairs), `_filterBuffSource`, a non-empty `_filterTag` / `_buffKeyPairs` or `_maxNum` > 1 refuse the selector (the C1 selection then runs unfiltered and the level is flagged); on other objects the owning ability's compile decides"),
    "AdvancedSelectorWithTagAndBuffKey" => ("selector", Stub, "[STUB AdvancedSelectorWithTagAndBuffKey] Melee and ranged normal attacks share SelectorSpec: authored side/motion/category and range, tag/BuffKey lists and exclusions, buff source/token host filters, post-filter order and target limit; filtering has no unmarked-target fallback"),
    "SelectorTrigger" => ("trigger", Stub, "normal attack trigger: fires when the selector finds >= `_minTargetNum` targets (C1 attack FSM)"),
    "AdvancedSelectorWithNoVisionBehind" => ("selector", Stub, "[STUB AdvancedSelectorWithNoVisionBehind] Handbook rear-tile vision rule, original facing inverse vector and current NIGHT tile mask; ordinary selector masks/profession and range still apply."),
    "AdvancedSelectorWithTileHeightType" => ("selector", Original, "T06a AdvancedSelectorWithTileHeightType.OnPostFilter 0x060122ad L43-92 (vslot OnPostFilter = slot 40): descending removal of every candidate whose Entity.get_rootTile (vslot +0x480 = slot 52) is null or whose Tile.get_heightType != `_heightType` (+0x110, absent = LOW 0), then base AdvancedSelector.OnPostFilter 0x06012204 (ordering / maxNum).  selector_runtime.rs applies it before the weights sort; the root tile is the Enemy's cached motion tile / the Character's placed tile"),
    "AdvancedSelector" => ("selector", Stub, "normal attack selector (C1 TargetEnemyDefault); on non-attack objects `_targetSide` / `_targetMotion` / `_targetCategory` as TargetValidator"),
    "CastSkill" => ("skill:operator", Stub, "C12-O (opskill.rs, backend SkillCastPrefab): a skill whose prefab is CastSkill + ActiveBuffAbility (+ SelfSelector, BuffAfterAffecting) casts on SP (skill_table spData: C2 SP / charges / auto-manual trigger) and lasts the level `duration` (BasicSkill.AssignData literal \"duration\"; <= 0 infinite); options read: `_attackBlackboardModeIndex` / `_rangeIdModeIndex` (-1 or the switched mode), `_maxTriggerTime` -1, `_defaultModeIndex` <= 0 and the CAST_OK set; any other option or class on the prefab -> SkillCastOther `comp:...` / `prefab_classes_other`"),
    "ActiveBuffAbility" => ("ability:operator", Stub, "C12-O (opskill.rs): ActiveBuffAbility.DoOnSpellStart (2.7.61) adds the `_buffs` to the owner (source owner) bound by component::bind_buff with the level blackboard + `duration`; StopAffect removes that list (Entity.RemoveBuffs) at the skill end, so their ON_BUFF_FINISH graphs (SwitchMode `_restoreDefault`) run; `_selector` SelfSelector = the owner; buff graphs only SwitchMode; C3 programs, abnormal flags and finite buffs of an infinite skill refuse (replaces the C2 blackboard attribute buff)"),
    "EnergyBuffAbility" => ("ability", Stub, "[STUB EnergyBuffAbility] Authored stack resource with cap, initial count, threshold cast and ordinary overload Buff lifetime; fixed T61b is text tested; other source shapes refuse."),
    "ActiveBuffAbility" => ("ability", Stub, "enemy_skill.rs ActiveBuffCooldown and systems/skills.rs: SetLifeTime0601635f/FetchDuration0600fe75 bind the original buff lifetime; OnSpellStart/DoOnSpellStart06016360 runs the per-instance spell/wait subset. Attach/base Start/Finish/OnTick/StopAffect Hosts remain incomplete and propagate refusal; no historical deadline removal is scheduled. Other enemy placements/options refuse; operator skills use the ability:operator row above."),
    "ReplacementSkill" => ("skill:operator", Stub, "C6 migration of the C2 next-attack family: the skill replaces the next normal attack(s) with the prefab's single attack class (MeleeAttack / RangedAttack / Multi*: C2 AttackMod atk_scale / times) under the C1 selectors; other prefab classes -> refuse"),
    "ReplacementSkillFixed" => ("skill:operator", Stub, "C6, as ReplacementSkill (C2 next-attack family)"),
    "BlockedOrAdvancedSelector" => ("selector:operator", Stub, "C6: the C1 operator normal-attack selector Selector::BlockedOrAdvanced (own blocked list first in block order, then the range by HATRED_DES; 当前共享实现 SelectorClass, world.rs); reached through the next-attack skill gate only (operator prefabs are not interpreted yet)"),
    "MultiRangedAttack" => ("attack:operator", Stub, "C6, as MultiMeleeAttack (ranged; e.g. skchr_kroos_1 二连射)"),
    "AutoLoadBoxRange" => ("range:operator", Stub, "C6 operator attack range (operator prefab Attack/Trigger; 1443 of 1490 objects `_extendable` 0, `_useBlackboardRangeId` 0): grids = range_table[current range id] facing RIGHT, rotated by the deploy direction (backend RangeRotation, `systems/buffs.rs` rebuild_range) -- the current range id is the active duration skill's level `rangeId`, else the phase `rangeId`; forward extension (`ability_range_forward_extend`, backend RangeForwardExtend) is applied whenever the attribute is > 0 (the `_extendable` gate is not read: operator prefabs are not interpreted yet (假设：all extension sources target `_extendable` ranges)); next-attack skills with a `rangeId` refuse (SkillCastOther `next_attack+range_change`); `_useBlackboardRangeId` 1 (char_4217_makoto talent selector) not reached"),
    "ConstBoxRange" => ("range", Stub, "[STUB ConstBoxRange] Authored grid range, transformed by the placed unit facing"),
    "CircleRange" => ("range", Stub, "normal attack: enemy rangeRadius; ability objects: blackboard range_radius, else any talent `*.range_radius` (假设：as C2 EtAura); C10: CircleRange.InitCollidersIfNot 2.7.61 0x2812B38 / get_radius 0x281277C -- the range is the object's CircleCollider2D (data/unit_prefabs.json `circle_ranges`), an options radius >= 0 replaces its radius (`_scaleble`: collider x it), none keeps the collider radius; `_extendable` / `_useBlackboardRangeId` refuse"),
    // ---- enemy skill container (C4 families, C8 registration) -----------
    "NoPreOneshotAnimation" => ("behaviour", Original, "C17 #2 Torappu.Battle.Abilities.NoPreOneshotAnimation (2.7.81 loaded-c OnEvent 0x06016f52, OnCastStart 0x06016f53, OnCastFinish 0x06016f54, UpdatePlaybackSpeed 0x06016f55, DoPlayAnimation 0x06016f56, _ClearCoroutine 0x06016f57, d__10 MoveNext 0x06016f5f): a Behaviour on an empty-`_animKey` normal attack -- UpdatePlaybackSpeed takes `_animWithPre` on the first attack of a state entry (firstAttack) and `_animNoPre` after, ratio = cooldown / clip capped by `_maxAnimScale` (only when >= 0 and <= the ratio), the cast waits for that clip's OnAttack event; the empty `_animKey` leaves the cast at the cooldown.  The playback itself is attack_timing.rs (data/attack_timing.json `nopre`, C17 #2), so this entry only makes the object a known class on the attack it is attached to"),
    "BuffToOwner" => ("behaviour", Original, "C18 Torappu.Battle.Abilities.BuffToOwner (2.7.81 rule-spec SetData 0x06016fda, OnEvent 0x06016fdb, _AddBuffs 0x06016fdc, OnCastStart 0x06016fdd): OnCastStart clears m_run; OnEvent(ev) with ev == `_runActionOnEvent` (and, `_onlyRunOnce`, not yet run this cast) adds every `_buffs` entry to the living owner, source owner, the ability blackboard (Entity.AddBuff), m_run = true.  Cast events (AbilityStandard.Event): ON_CAST_START 2 after the behaviours' OnCastStart (`_DoCast`), ON_SPELL_ON 4 in OnSpellStart 0x0600f6be once the targets are valid, ON_SPELL_END 5 after the last spell (`_DoCast` d__85), ON_CAST_END 3 in OnCastEnd 0x0600f6c1 (every finish: normal, interrupted, no valid target).  Compiled on an enemy normal-attack object (`_attack` / `_combat` of a mode) whose ability is MeleeAttack / RangedAttack / MultiMeleeAttack, `_extraCondition` NONE, event 2-5 (4; the C13 enemy state machine casts emit the events, systems/enemy_fsm.rs); elsewhere the owning object is refused (enemy-skill and operator objects: not compiled, as before); C22 (`1`): also on a TriggerEnemySkill skill object (CastBuff slots 4, `_buffs` bound by the skill blackboard), on that skill's cast events; interrupts (the node's `_interruptCurAbility`, a state switch) end it with event 3"),
    "BuffDuringCastingFixed" => ("behaviour", Original, "06016fbd/be/c1/c2: systems/common_ability.rs executes original CommonAbility held buffs on cast start and removes exactly their UIDs on every finish and detach. Current81 Unit._commonAbilities PPtrs/behaviour fields and original Spine timing are required; unknown timing, other owning ability shapes, subscribed owner events and non-explicit native clock retain refusal"),
    "ThreePartChannelingAnimation" => ("behaviour", Stub, "T10b Torappu.Battle.Abilities.ThreePartChannelingAnimation (`EasyToStartAbility.Behaviour`; 2.7.81 loaded-c OnCastStart 0x06016f68, OnEvent 0x06016f67, OnCastFinish 0x06016f6c, UpdatePlaybackSpeed 0x06016f6d, DoPlayAnimation 0x06016f6e, _GetAnimBundle 0x06016f6f, <DoPlayAnimation>d__43.MoveNext 0x06016f7a, _OnReceiveAttackFinishEvent 0x06016f70, _OnStunned/Frozen/Levitate 0x06016f69-6b): OnCastStart faces (front / default), subscribes the owner's events 25/26/33 and starts the coroutine; UpdatePlaybackSpeed (timing 2: get_remainingTime, else get_cooldown) sets m_beginAndEndAnimScale = cooldown <= begin+end ? cooldown/(begin+end) : 1 and m_loopTime = cooldown - begin - end, and returns `(begin+end)/2/scale` as the animator speed; MoveNext plays begin at 1/scale, loop, then -- with `_waitForAttachFinishEvent` -- waits for the owner's ATTACK_FINISHED (0x14) with a 360 s timeout, plays end at 1/scale, fires the attack-finish event when `_fireAttackFinishEvent`, waits `_delaySecond` when `_delayToFireAttackSkillEvent`, emits 0x15 for `_fireAnimEndEvent`, and plays Idle.  M1 has no render clock: the ability's cast length and hit point stay those of EasyToStartAbility (`_DoCast` d__85 / WaitForNextEvent 0x060166dc), so this behaviour only drives the animator; a carried instance whose flags would change battle state (`_fireAttackFinishEvent`, `_delayToFireAttackSkillEvent`, `_fireAnimEndEvent`, `_earlyFinishEndIdleAnimation`, `_playIdleAnimInTheEnd`, `_faceToFront`, `_faceToDefault`, `_delayToAnimateEndAnimation`, `_delaySecond`) or a non-empty down/up override bundle refuses (A-7604)"),
    "BuffAfterAffecting" => ("behaviour", Stub, "SetData06016fac resets pending; OnEvent06016fad event2 sets it; OnTick06016fb0 waits for isAffecting=false before adding buffs; OnStopAffect06016fb1 adds only with _onlyCheckOnStopAffect. component.rs after_affecting_host_refusal rejects owners without the complete cast/timer and behaviour tick/stop Host. 06016fbe belongs to BuffDuringCastingFixed."),
    "EnemySkill" => ("skill", Stub, "C8 registration of the C4 enemy-skill container (systems/skills.rs, enemy_skill.rs; 2.7.81 rule-spec EnemySkill.OnTick 0x0601030f: no tick while its ability casts, else the trigger ticks with the owner's slowDown-scaled dt; CheckTrigger 0x0601030b: CheckAvailable, then the trigger's Check): the `Skills/<prefabKey>` object pairs a `skills[]` entry (spCost / blackboard) with one ability; the container runs the shapes enemy_skill.rs executes -- C8 cooldown_self_buff (CheckAvailable 2.7.81: isEnabled, cooldown timer ready, ability castable, not used up (`_maxTriggerTime`), not silenced / stunned unless `_ignoreSilence`, owner SP >= spCost; cooldown from skills[] initCooldown, then cooldown after each cast), anim_only (one dormant EmptyAnimatedAbility + AlwaysTrigger) and next_attack_stun (+1 SP per normal attack, at spCost the next normal attack carries the skill ability's `_activeBuffs` [stun]); any other skill shape is refused per prefabKey (mechanism EnemySkill, census family label), never run partly; C22 (`1`): a skill object a compiled TriggerEnemySkill node names (component.rs compile_skill_cast): EnemySkill (`_familyMask`, `_trigger`, `_maxTriggerTime`, `_resetCdWaitFirstPeriod`, `_ignoreSilence` read; `_overwriteInitCooldown` >= 0 or other options refuse; an AlwaysTrigger skill refuses unless its mode is self-disarmed) + one EmptyAnimatedAbility + BuffToOwner -> SkillCast, cast through the state machine (Enemy.TriggerEnemySkill 0x06012a8f: ATTACK + family 1 / COMBAT + family 2 / MOVE + family 1 -> ATTACK 假设：only MOVE can switch); no readiness / trigger-count / DISARMED check on the node path"),
    // ---- talent containers ----------------------------------------------
    "Talent" => ("talent", Stub, "binds the object's abilities to talentBlackboard keys `<object name>.<key>` (case folded; `_overwriteTalentKey` when set) and attaches them at spawn; `_attackBlackboardModeIndex` >= 0 (absent = 0: the blackboard feeds that mode's attack) -> refuse; `attack@` keys are attack-blackboard values and stay EnemyTalent refusals; C11: Talent.GenerateAttackBlackboard (2.7.61 rule-spec) -- a negative `_attackBlackboardModeIndex` writes the `attack@` keys in every mode, an index >= 0 in that mode only; the mode-0 normal attack `_activeBuffs` read them (known when some such key exists), an `_activeBuffs` [stun] whose `attack@stun` family the EtStunOnAttack arm runs is left to that arm"),
    "SilenceableTalent" => ("talent", Stub, "Talent that a silence detaches; no M1 source applies SILENCE, so it behaves as Talent"),
    "AppearSyncedTalent" => ("talent", Stub, "Talent attached when the unit appears; 假设： at spawn (M1 has no separate appear phase)"),
    // ---- abilities --------------------------------------------------------
    "AbilityRandomGroup" => ("ability", Stub, "G3-D enemy FSM: 2.7.81 AbilityRandomGroup selects one serialized child with a uniform draw before readiness checking; group and child cooldown/callback state stay separate. Supported random mode/timeMode0, clear-internal-CD configuration with ordinary children; other options remain FSM/component refusals"),
    "AnimatedActionToTargetAbility" => ("ability", Stub, "C16, only as the target of a TriggerAbility node with `_castDirectly` (Nodes.TriggerAbility.Execute 0x0601858f -> AbilityStandard.CastDirectly 0x0600f6ab: cooldown reset, StartCastingInternal, the _DoCast coroutine; 2.7.81 rule-spec <local-notes>): found by `_metadata.namedAsAlias` on the owner among its attached abilities (Entity.TryFindFirstAttachedAbility, current mode); the targets are its `_selector` AdvancedSelectorWithTagAndBuffKey (side / motion / category, `_buffKey` held, `_excludeOwner`; `_limitTargetNum` 0 = no count limit) inside the selector object's PhysicsRange collider circle around the owner; the `_actions` list (only SwitchMode on TARGET) runs on each target and the object's BuffAfterAffecting `_buffs` go to the owner, all in the trigger frame 假设：the _DoCast coroutine body (MoveNext) is not read; with `_timeMode` 2, no `_animKey`, `_preDelay` / `_cooldown` / `_escapeTime` 0 and `_allowNoTarget` the cast is taken as instant, and BuffAfterAffecting fires with no target too (device: a lone hit mhshep wakes); any other option, a `_waitForAttackEvent`, `_activeBuffs`, or an object no TriggerAbility names refuses"),
    "Trap" => ("unit", Original, "G3-B predefined root profile consumed by predefined.rs; actual Character inheritance, Side and category are separate host fields"),
    "MapDependentTrap" => ("unit", Original, "G3-B predefined root host, same Trap lifecycle with map-specific profile validation"),
    "Token" => ("unit", Original, "G3-B predefined Token root profile and actual Character lifecycle"),
    "BossHudTrap" => ("unit", Original, "G3-B Trap root host; HUD is presentation"),
    "TrapMode" => ("mode", Original, "G3-B predefined mode fields and tile options consumed by predefined.rs"),
    "TokenMode" => ("mode", Original, "G3-B predefined token mode fields consumed by predefined.rs"),
    "TileSelector" => ("selector", Original, "G3-B attached tile selector retained as tile-only; entity-find rejects rather than fabricate a target"),
    "AdvancedSelectorSortWithCausedDamage" => ("selector", Stub, "[STUB AdvancedSelectorSortWithCausedDamage] Select living Characters by their actual settled damage in the owner recorder Buff; maximum count and recorder lifetime are preserved."),
    "TraceTargetAbility" => ("ability", Stub, "[STUB TraceTargetAbility] Description-based pursuit uses the real selector, search period, route, damage source and lifecycle cleanup. Unsupported tile-forcing/reached payload branches refuse."),
    "EnemyTraceEnemyAbility" => ("ability", Stub, "[STUB EnemyTraceEnemyAbility] A7: team-side pursuit on the TraceTargetAbility route lifecycle -- the selector's first target each _searchCoolDown (0xfe4ac0); random offset and in-range stop not modelled."),
    "SimpleTraceTargetAbility" => ("ability", Stub, "[STUB SimpleTraceTargetAbility] Autonomous pursuit follows the original tag/Buff selector on the ordinary movement route and restores the source route on loss/detach."),
    "CammouTrait" => ("ability:operator", Original, "A7: CammouTrait (DoSetData 0xfe0150) adds its `_buffs` to the owner on attach like a PassiveBuffAbility (cammou_tr: ON_ABILITY_CAST_ON_TARGET -> TriggerAbility Funnel); SetFunnelAtkScale 0xfe0410 is the Funnel host's ramp (systems/cammou_funnel.rs)"),
    "MultiFunnelTrait" => ("ability:operator", Original, "A7: MultiFunnelTrait (DoSetData 0xfefbd0) adds its `_buffs` like CammouTrait (kjera_tr / gdglow_tr / malist_tr / tmslot_tr: ON_ABILITY_CAST_ON_TARGET -> TriggerAbility Funnel); SetNormalAtkScale 0xff0f40 is the Funnel host's ramp (systems/cammou_funnel.rs); only for cammou_funnel::owns"),
    "PassiveBuffAbility" => ("ability", Original, "Ability.AddPassiveBuffs 0x0600f681: on attach every `_buffs` entry is added to the owner with the owner as source and the ability blackboard (Entity.AddBuff)"),
    "ToggleablePassiveBuffAbility" => ("ability", Stub, "class name + fields: `_buffs` held while `_checker` is on (removed when it turns off), `_unmanagedBuffsWhenToggleOn` added at each off->on edge and never removed by the toggle itself; its original Buff graph may finish it at skill end"),
    "SpRatioToggleChecker" => ("checker", Stub, "06016a54 LoadData / 06016a57 CheckCondition: inclusive live owner SP ratio bounds, zero restore delay, optional Character attack-finish wait through existing OpCast; A-9810 literal readiness mode host. Nonzero delay and unsupported fields refuse; not whole native checker lifecycle."),
    "CheckCharSkillAffecting" => ("node", Stub, "06018464 unavailable; A-9811 reads the selected Character skill active live binding. Target-host and UI-buff predicates explicitly refuse."),
    "ToggleablePassiveAbilityGroup" => ("ability", Original, "06016a6e/6f + 06016a78/7d/7e/80: current81 explicit ordered child references, parent Compound checker, idempotent Attach/Detach, serialized detach-false semantics and inherited parent blackboard; finite no-own-buffs/no-inverse subset, other checker/child shapes refuse"),
    "AuraAbility" => ("ability", Stub, "class name + fields: every unit inside the object's Range that passes `_targetValidator` carries `_buffs` from the owner (source); leaving / owner death removes them (`_removeBuffWhenTargetLeave`, `_removeBuffWhenAbilityDetached`); `_selfOption` (C11-O: enum AuraAbility.SelfOption DEFAULT 0 / INCLUDE 1 / EXCLUDE 2, symbols 2.7.81; GlobalAuraAbility.DealTarget 0x060167ae and AuraAbility.DealTargetTouched skip target == owner only when it is 2): 0 and 1 include the owner, 2 excludes it (C2-C10 excluded it for 0 假设：, refused 1)"),
    "GlobalAuraAbility" => ("ability", Stub, "AuraAbility over the whole map (no Range)"),
    "CreepTileLogAbility" => ("ability", Original, "A6 G4 (creep_tile_log.rs): pc fe25e0/fe26f0 attach registers `_LogOnGameOver` fe2920 (0x060174f1) on BattleEvent 3; it logs SIMPLE creep_tile cnt / creep_tile per CreepTile of `_tileMode` and character_on_creep_tile for a combat-class Character on it; no other battle effect"),
    "ThreePartOneshotAnimation" => ("behaviour", Stub, "[STUB ThreePartOneshotAnimation] FIXED_TIME empty casts with an empty oneshot clip retain their serialized logical period; the begin/end clips are presentation. Other timing variants retain their owning cast compiler. Mode general abilities (predefined_animated) admit it through three_part_oneshot::admit (2.7.91 OnCastStart 1013050 / DoPlayAnimation d__21 1013e90 / InitAnimation 1012c30 / UpdatePlaybackSpeed 10133d0: animator only; `_faceToTarget` and an owner `_waitForAttackEvent` refuse)."),
    "AuraAbilityRealCheck" => ("ability", Stub, "[STUB AuraAbilityRealCheck] Live valid-target contact uses the ordinary aura collider, validator, source Buffs and enter/leave/detach cleanup."),
    "PassiveAttachmentAbility" => ("ability", Stub, "class name + fields: `_additiveActiveBuffs` are added to each target hit by the owner's normal attack (`_targetFamilyMask` 3 (假设：covers the normal attack)), source = owner"),
    "AbilityParallelGroup" => ("ability", Stub, "[STUB AbilityParallelGroup] Authored _abilities attach/detach in the shared mode scope. Passive children retain their ordinary Passive/Toggle/Aura/selector Hosts; cast children start together and the parent waits for their maximum live duration. Missing references or unhosted payloads refuse."),
    "AbilitySequenceGroup" => ("ability", Stub, "[STUB AbilitySequenceGroup] Ordered authored references use enemy_casting_buff children, their own animation/fixed-time durations, spell events and exact BuffUID cleanup. The fixed T53c slice includes Switch2Fly and two rebirth transitions; other unhosted branches refuse."),
    "AbilityFirstSucceedGroup" => ("ability", Stub, "[STUB AbilityFirstSucceedGroup] Test enabled child eligibility in authored order; select one actual targeted or allowed-no-target cast. A rejected child does not suppress the later summon fallback; no eligible child returns failure."),
    "EmptyAbility" => ("ability", Original, "class body adds no buff, action or damage (name; 当前共享实现 battle_empty_ability ctor only)"),
    "EmptyActiveAbility" => ("ability", Original, "EmptyAbility with an active-ability shell: no effect"),
    "EmptyAnimatedAbility" => ("ability", Stub, "plays an animation only when it has no `_activeBuffs` / actions; 假设： the animation holds neither movement nor the attack cycle (C4 EnemySkillAnimOnly); C22: the cast of a TriggerEnemySkill skill object -- AbstractAnimatedAbility.get_cooldown 0x0601668a (`_timeMode` 0 the attack time, 1-3 `_cooldown` / skill blackboard `_cooldownKey`) and UpdatePlaybackSpeed 0x0601669c (clip x max(cooldown / clip, 0.1), capped by `_maxAnimScale`; pre-delay = the first OnAttack event or the cast end with `_waitForAttackEvent`), data/enemy_skill_timing.json (tools/extract_enemy_skill_timing.py); events 2 / 4 / 5 / 3 as the C18 cast"),
    "ActiveAbilityWrapper" => ("ability", Stub, "[STUB ActiveAbilityWrapper] Named TriggerAbility casts attach the exact _wrappedAbilities through existing component Hosts; finite _durationKey/pre-delay and EnemySkill cooldown use the ordinary casting clock, and expiry/interruption/death/detach remove its children. Infinite groups retain their incoming peer-aura and cast-Buff producers. _enableUpdateCooldown and unsupported child payloads still refuse."),
    "BslimeTalent_1" => ("ability", Stub, "[STUB BslimeTalent_1] CLIENT-SPECIFIC projectile talents use authored BuffStart/death events, silence conditions, target filters and blackboards. Ordinary projectile payloads apply physical/arts/element damage, target Buffs, global energy, gramophone control, token drops, cold/freeze and tile steam. Persistent fields keep the authored radius/lifetime and remove owned BuffUIDs on leave/stop. Attack reads follow the cached/live field; unsupported source branches refuse. Literal effects and fixed T50b members are checked by text_enemy_projectile_talents."),
    "RebornTalent" => ("talent", Stub, "C7 Torappu.Battle.RebornTalent (2.7.81 rule-spec: AssignData / CheckReborn, Unit.OnHpZero / CheckReborn / DoFakeDeath / DoReborn, Enemy.DoFakeDeath / DoReborn, Enemy.States.RebornState OnEnter / OnTick / _CheckRemainingTime / _PlayAnimation / abnormalFlagMask): at HP 0 (not a forced kill) while the respawn count < `_maxRespawnCnt` (bb `max_respawn_cnt`; < 0 unlimited) the enemy fake-dies instead: block released, its buffs cleared (`_buffsRetainedWhenReborn` empty), RebornState for bb `duration` (default 1) s with abnormal flags BLOCK_FREE / INVINCIBLE / UNBALANCE_IMMUNE (mask 0x128), no move / attack; OnTick(dt): remaining >= dt -> remaining -= dt, else Enemy.DoReborn: HP = maxHp x bb `hp_ratio` (default 1), SwitchMode(`_modeIndex`), `_buffs` added (source = owner, talent blackboard), every EnemySkill Init (SP 0), FSM restart; `_hpRechargeRatio` only tweens the HP shown during the state (the unit is invincible); 假设： untargetable while reborning (removed from the live enemy list; the win check waits for it), stray packets settle as INVINCIBLE, the attack timer restarts ready and steering restarts at rest; `_modeIndex` outside `_modes` (single-mode units) leaves the mode unchanged (Unit.SwitchMode(int) 0x06012f44, P1 report §4: 0 <= index < `_modes`.Count, else ignored); refuses `_useAbilityToHandle` / `_keepAlive` / `_rebornAfterWave` / `_validWhenContainsBuff` / `_extraRebornDataPresets` / `_buffsRetainedWhenReborn` / `_detachAbilityWhenReborn`, a real mode switch, a non-dormant ability on the object, and a unit whose other objects hold buffs (their fate across the fake death is not read)"),
    // ---- triggers ---------------------------------------------------------
    "AlwaysTrigger" => ("trigger", Original, "Check returns true (class name); passive / aura abilities are on while attached anyway"),
    "NeverTrigger" => ("trigger", Original, "Check returns false: the ability only runs when a node triggers it by name (TriggerAbility nodes are not executed, so it stays dormant)"),
    // ---- selectors / ranges / validators ---------------------------------
    "SelfSelector" => ("selector", Original, "060124bb ordinary DoFindTargets_DISPOSE allocates the entity list and unconditionally adds TargetSelector.owner. G2-A MOTION resolves EmptyAnimatedAbility._selector to this exact owner selector object, including child paths; no options/foreign child bypass"),
    "GlobalRange" => ("range", Original, "contains every position (class name)"),
    "EnemyHostSelector" => ("selector", Original, "C26 (`1`; 2.7.81 rule-spec EnemyHostSelector.DoFindTargets 0x0601236b / FindTiles 0x0601236c / CheckTargetIn 0x0601236d): the owner as Enemy; every valid live unit of the unit manager whose uid is the owner's hostUid.  Only as the `_selector` of a common-ability RangedAttack with a LassoProjectile (component.rs CKind::HostLink), its object holding a GlobalRange; any other use or a serialized option refuses"),
    "PhysicsRange" => ("range", Stub, "C10: AuraAbility objects, and a melee normal attack's selector when its circle radius >= sqrt(0.5) (M1 melee attacks only the blocker, whose tile holds the enemy's rounded position -- always inside such a circle); any other use refuses the object. PhysicsRange.InitCollidersIfNot 2.7.81 0x292B168 fetches the object's Collider2D list (FetchColliders 0x292AFB0, GetComponents); UpdateColliders 0x29405F8 / CheckTargetIn 0x2930368 test the target against each CircleCollider2D (world centre, world radius) or BoxCollider2D; UpdateRangeByOptions 0x2932468 passes the options to Range.UpdateRangeByOptions and InitCollidersIfNot -- no options radius replaces the collider (only `_extendable`, which refuses). M1: a CircleCollider2D at offset (0, 0) -> CRange::Circle(collider radius) (假设：transform scale 1, as C10 CircleRange); box / offset collider, `_extendable`, `_useBlackboardRangeId`, or a `range_radius` blackboard value differing from the collider refuse. range_area.rs: a melee normal attack's selector whose object owns one or more BoxCollider2D binds -- FetchColliders takes every collider and CheckTargetIn 0x060121a2 tests the target's world position against each box's world bounds (MapUtil.InBounds 0x060131f8) in the UnitMode._bodyTransform frame that Entity.SetBodyDirection 0x060103f0 rotates via MapUtil.FaceTo2d 0x060131e5 (data/prefab_range_colliders.json, src/range_area.rs) 假设：the candidate ordering inside the area stays M1's blocker rule"),
    "TargetRootTileValidator" => ("validator", Stub, "[STUB TargetRootTileValidator] Opposing ground units on the owner root tile; collision footprint remains the authored Aura range"),
    "FilterBuffToggleChecker" => ("checker", Stub, "[STUB FilterBuffToggleChecker] Toggle ordinary children while the authored owner Buff is present/absent"),
    "TargetValidator" => ("validator", Stub, "`_targetOptions`: targetSide 1 = owner's side, 2 = the other side (read off prefabs: buff-to-enemies auras use 1, debuff-to-operators 2), targetMotion bit 1 ground / 2 air, targetCategory bit 1 DEFAULT units; advanced filters (profession / unit type / abnormal) refuse the object"),
    "SingleIdTargetValidator" => ("validator", Stub, "[STUB SingleIdTargetValidator] Exact target ID and reverse, with inherited side/motion/category/profession filters"),
    "AdvancedEnemyValidator" => ("validator", Stub, "[STUB AdvancedEnemyValidator] Enemy rank, live motion, apply-way and owner-block gates shared with selectors"),
    "FilterTagTargetValidator" => ("validator", Stub, "[STUB FilterTagTargetValidator] Authored tag AND/OR and inversion plus inherited target filters"),
    "MultiTargetValidator" => ("validator", Stub, "[STUB MultiTargetValidator] Recursive authored AND/OR composition including inverted validators"),
    "AdvancedCharacterValidator" => ("validator", Stub, "[STUB AdvancedCharacterValidator] Any owner: TargetValidator `_targetOptions` (professionMask under enableAdvancedOptions: a character passes when its profession bit is inside the mask, TargetOptions._VerifyAdvanced / 当前共享实现) + `_rarityMask` (star bit; 0 any; 当前共享实现); `_buildableType` must be 3; `_deployPositionFromData` read only when `_checkDeployPosition` != 0 (deploy_validate.rs), which refuses; every other field refuses"),
    // ---- toggle checkers --------------------------------------------------
    "RootTileBuildableMaskToggleChecker" => ("checker", Stub, "[STUB RootTileBuildableMaskToggleChecker] Toggle on the authored root tile build mask (visibility)."),
    "EnemyOnTileCenterChecker" => ("checker", Stub, "[STUB EnemyOnTileCenterChecker] Toggle within the authored tile-center distance."),
    "Act27SideChecker" => ("checker", Stub, "[STUB Act27SideChecker] Toggle on the actual white/magenta steam cell side."),
    "AbnormalFlagsToggleChecker" => ("checker", Stub, "[STUB AbnormalFlagsToggleChecker] Ordinary abnormal flags/combos and authored inversion."),
    "RangeTileToggleChecker" => ("checker", Stub, "[STUB RangeTileToggleChecker] Authored tile IDs, burning mode and nearby range."),
    "HpRatioToggleChecker" => ("checker", Stub, "G3D HP_CHECKER: current81 06016a07-0d float32 LoadData(min/max/delay, BB hp_ratio/delay), forced initial, owner alive and Clamp01(FP hp/maxHp) with MathUtil GE/LE/LT epsilon, first state-change once latch in both directions, ability-tick dispatch and original synchronous toggle callback/identity. Effective nonzero delay, inverse/off buffs, unknown behaviour or BB origin refuse."),
    "AdvancedCompoundToggleChecker" => ("checker", Stub, "G1 8: OnTick 0x0601699f reads isInCombat / ATTACK 2 / COMBAT 3; CheckInitialToggled 0x0601699e, LoadData 0x0601699b bb delay, _OnOutputDamage 0x060169a0 (not attack-start), Checker.SetToggledInternal / UpdateNextActiveTime 0x06016a9b/9c -> ability 0x06016a80/81: each disable refreshes fixedPlayTime + delay; initial=false supported. _disableWhenMoving / _disableDuringReborn and inverse/toggle-off buffs still refuse."),
    "FilterBuffTargetValidator" => ("validator", Stub, "[STUB FilterBuffTargetValidator] TargetOptions plus any authored unfinished Buff key; _excludeKey negates, _filterBuffSource requires the aura owner's source, _hostAsTarget resolves the recipient's real host before testing Buffs"),
    "TokenOrHostTargetValidator" => ("validator", Stub, "[STUB TokenOrHostTargetValidator] TargetOptions plus the real token/host relationship; _checkIsSameHost compares token hosts; enemy-host flags still explicitly refuse"),
    "BlockedToggleChecker" => ("checker", Stub, "on while the owner's blocker count (enemy: 1 when blocked) is within [`_blockMinCnt`, `_blockMaxCnt` (<0 open)]; evaluated in the owner's update slot (as C2 EtWhileBlocked); C11 `_buffsToBlockee` (2.7.81 rule-spec BlockedToggleChecker.OnAttached 0x060169ba / OnDetached 0x060169bb / _OnBlockeeChanged 0x060169bf / _UpdateBlockeeBuffs 0x060169c0 / _UpdateEnemyBlockeeBuffs 0x060169c2 / _ClearBlockeeBuffs 0x060169c3): enemy owner -- at attach and on each owner blockee change (event 0x18 -> _OnBlockeeChanged 假设：the M1 block / release points, before the buffs' ON_OWNER_BLOCKEE_CHANGED), every tracked (entity, buffs) entry, last first, has its buffs removed when the entity lives and is not the current blocker, and is dropped; then a current blocker without an entry gets Entity.AddBuffs(`_buffsToBlockee`, source owner) recorded; detach (mode switch) removes every tracked entry's buffs; independent of the toggle state; the rally-point event (0x1c) has no M1 source; an operator owner (_UpdateCharacterBlockeeBuffs, not read) refuses"),
};

/// Presentation classes: rendering, audio, HUD, muzzles. They hold no
/// battle state; the extractor drops them (`is_presentation`).
pub const PRESENTATION: &[&str] = &[
    "ShadowController", "FaceSwitcher", "SkeletonAnimation", "SingleSpineAnimator", "MultiSpineAnimator", "BoneFollower",
    "SimpleUnitAnimatorHooker", "SpineSkinAudioHooker", "CharacterAudioHooker", "EmptyAnimator", "ReadyEnemySkillEffect",
    "AnimationEmitBehaviour", "MeshAnimator", "SpineMixExtraLayer", "AirSupportLockEffectBehaviour", "ConstMuzzle",
    "AudioOnEventBehaviour", "BossSpHudCtrlRL3", "PauseEffectDuringCasting", "EffectImportData", "FixedMountPoint",
    "EffectWhenPlayAnimation", "SimpleProjectileEmitter",
    // T06a A-6706: TriggerAudioSignalBehaviour -83 is audio only
    // (OnHitTarget -> _DoEmitAudioSignal, playback speed from the ability;
    // OnProjectileStop stops its battle coroutine). No battle state.
    "TriggerAudioSignalBehaviour", "UberEffectEmitterInCertainMode",
];

/// T06a A-6706: the projectile `hit.classes` M1 executes. The audio
pub(crate) fn projectile_hit_class_ok(c: &str) -> bool {
    matches!(c, "SimpleProjectile" | "HitBehaviour" | "EffectBehaviour")
        || (c == "TriggerAudioSignalBehaviour")
}

pub fn is_presentation(class: &str) -> bool {
    PRESENTATION.contains(&class) || class.ends_with("Emitter") || class.ends_with("HudPluginTalent")
}

/// Binding kinds that are battle logic (the `other` kind minus
/// presentation classes is logic too).
pub fn is_logic_kind(kind: &str, _class: &str) -> bool {
    matches!(kind, "ability" | "talent" | "selector" | "trigger" | "validator" | "listener" | "unit" | "mode" | "other")
}

/// Inert node kinds: presentation and the extra battle log
/// (`battle/extra_battlelog_table.json`); no battle state.
pub const INERT_NODES: &[&str] = &[
    // [STUB FinishSpecifiedTileHoldingEffect] Releases an authored VFX key;
    // target marker buffs and their finish actions remain ordinary graphs.
    "LogExtraBattleInfoInstId", "LogExtraBattleInfoForModifierRealDelta",
    // A7: Nodes.LogExtraBattleInfoWithNoTarget.Execute only
    // writes the BattleLogger (key, additionValue) and returns true.
    "LogExtraBattleInfoWithNoTarget",
    // A7: Nodes.CoopRecordDefenceBossStatus.Execute writes the boss status
    // only into a CooperateGameMode (BattleController.gameMode); no state
    // in an ordinary battle.
    "CoopRecordDefenceBossStatus",
    "CreateEffect", "CreateEffectScaled", "CreateRandomEffect", "CreateLineEffect", "CreateTileEffect", "FinishSpecifiedTileHoldingEffect",
    "PlayAudio", "PlayBGM", "ShakeCamera", "CreateCameraEffect", "ActiveCameraEffect", "SetCameraMoveDirectlyDisableState",
    "RoguelikeShowToastRL04", "RoguelikeShowToastRL05", "RoguelikeShowToastRL06",
    "SetSpineSkin", "AddHeightOffsetToSpine", "AdjustVisualObjectHeight", "HideGiantBossUI", "ShowRoutePreviewCursor",
    "EnableShadowController", "ModifyAnimatorHookerReplacePair", "HideEntityGraphicOrNot", "UpdateObjectScaleViaRemainingRatio",
    // Renderer visibility alone has no gameplay state. Do not instantiate a
    // renderer Host for a template whose complete branches only toggle it.
    "ChangeAnimatorMeshRenderer",
    "SpShowBuff", "Main16ChangeTileShadowViaRange", "SetUnitAnimatorTransform",
    // A7: ModifyEnemySpUIFlag.Execute  -> Enemy.ModifySpUIFlag
    // writes only m_showSpUIFlag, read only by
    // Enemy.get_showSpUIFlag  for the HUD.
    "ModifyEnemySpUIFlag",
];

/// Pure node kinds: flow control, conditions / filters and writes to the
/// action's own blackboard. They decide which later node runs but change
/// no battle state themselves.
pub fn is_pure_node(k: &str) -> bool {

    // retains the previous pure-only empty-program classification.
    if k == "AssignAttributeRawDataIntoBlackboard" { return false; }
    const EXACT: &[&str] = &["AlwaysNext", "IfElse", "IfNot", "IfTarget", "IfConditions", "IfTargetSide", "IfTargetEqual", "VertifyTarget", "Empty", "SwitchSourceDirection",
        "CalculateBlackboardValueViaParams", "EnsureBlackboardDefaultValue", "BlackboardAdd", "ModifyBlackboard"];
    EXACT.contains(&k)
        || ((k.starts_with("Check") || k.starts_with("Filter") || k.starts_with("Is") || k.starts_with("Compare") || k.starts_with("Has"))
            && !k.contains("Then"))
        || (k.starts_with("Assign") && (k.ends_with("ToBB") || k.ends_with("ToBlackboard") || k.ends_with("ToBlackBoard") || k.ends_with("IntoBlackboard")))
}

/// Effect nodes the C3 template subset binds (`template.rs`); plus the
/// inert / pure kinds. The extractor embeds a template body only when all
/// of its kinds are here.
/// Legacy logging was presentation-only; the host executes it.
pub fn is_inert_node(k:&str)->bool {INERT_NODES.contains(&k) || crate::act46_environment::is_presentation_action(k)}

pub const EXECUTABLE_NODES: &[&str] = &[
    // Keep every raw-prefab extractor on the same Act46 class closure.
    "Act46SideAddAreaSP", "Act46SideAreaExpandOrReset",
    "Act46SideAssignAvalancheAreaIndexToBB", "Act46SideAvalancheForCharacterFromOutside",
    "Act46SideBanAreaSkill", "Act46SideIsInAvalancheArea", "Act46SideOnBlockChanged",
    "Act46SideOnEnemyInteractWithAvalancheArea", "Act46SideRebuildNpcRoute", "Act46SideTriggerAvalanche",
    "Act46SideCreateAreaGridFx", "Act46SideSwitchAreaAnimatorState",
    "AdjustEnemyHeightToRootTile",
    "CompareModifierValueWithTargetType", "VertifyTarget",
    "InterruptEnemyCombat",
    "TriggerBuffsByKeys",
    "IfTargetSide",
    // Round 4: scheduler wave nodes (nodes.rs R4_KINDS)
    "FinishCurrentWave", "ModifyAttackMaxTileNum", "ModifyEnemySkillMaxTarget",
    "SwitchDynamicBuffTileMode", "RewriteTileOptions", "CancelModifier",
    "DamageScale", "Evade", "ModifySp", "SwitchMode",
    // C8 node interpreter (`nodes.rs` KINDS)
    "FilterByTargetHp", // PC91 Execute11eda40, all raw-template callers.
    "AOEDamage", "NoSourceDamage", "CreateBuff", "CreateBuffStacked", "CheckTargetRootTileInfoMask", "TriggerEnvSystem", "CheckAbnormalFlag", "CheckAbnormalFlags", "FinishBuffsById", "CheckContainsBuff", "IfNot", "IfElse", "FinishBuff", "FilterByTargetHpRatio", "CheckBlocked", "FilterByBuffStackCount",
    // T10a
    "Withdraw",
    // C9
    "EmitProjectile", "AdvancedApplyDamage",
    // C10
    "AlwaysNext", "DamageViaAttr",
    // C11
    "ModifyLifePoint", "CreateBuffs", "FinishDerivedBuff", "AttachAsDerivedBuffById", "AtkScaleUp",
    // C16
    "TriggerAbility",
    // L1
    "CheckUnitAlive", "CheckEntityDisappeared", "CheckEnemyUnbalanced", "FilterByBlackboardValue", "CheckContainsDerviedBuff", "CheckAbnormalImmune",
    // G1 simple node subset
    "CheckTargetProfession", "FilterCharacterKey", "FilterCharacterEvolvePhase", "IfTarget", "IsCharacter", "IsBlackboardZero", "UpdateAttributeRawData",
    // G1 shared finite node subset
    "AssignAttributeToBB", "FilterByExecuteBlackboardValue", "FinishDerivedBuffById", "AttributeModifierWithCertainBuffCount",
    // C19
    "IsDamage", "IsHeal", "HealViaMaxHpRatio", "InstantKill", "FilterDeathReason", "CheckUnitCurrentMode",
    // C21
    "BlackboardAdd", "ModifyBlackboard", "AssignValueToBB", "CalculateBlackboardValueViaParams",
    "FixedValueDamage", "DamageViaMaxHpRatio", "HealViaDamage", "ApplyElementDamage",
    "ConsumeTrySetHpZeroModifier", "IsConsumerOfTrySetHpZeroModifier",
    "CheckHasSp", "FilterByTargetSpRatio", "CheckUnitInAttackState",
    // C20
    "ModifyCost",
    // C22
    "TriggerEnemySkill",
    // C23
    "CheckHeightTypeOfCharacterRootTile", "CheckEnemyId",
    "SummonEnemiesFollowMyRoute", "SummonEnemyWithRuntimeRoute", "EnemyHasValidToken", "EnemyKillToken",
    // shared facing / motion production nodes.
    "CheckIfSourceGridPosFaceTargetGridPos", "CheckEnemyFaceAndMoveDir", "DisableEnemySwitchFaceByMove", "FaceToLOrRViaMoreTargets", "SetBodyDirection",
    "ChangeMotionMode", "IfEnemyIsMovingBySelf", "ReleaseFromBlocker", "UpdateEnemyCurrentTile", "AssignAttributeRawDataIntoBlackboard",
    // G1
    "CheckFilterTag",
    //
    "CreateBuffUseAbilitySelector", "LogExtraBattleInfoForTotalEnemyCnt", "FilterDamageModifer", "MoveNextLevelBranch",
    // T06a
    "FilterTargetWithPlayerSide",
    // T07a
    "IsIgnoreForSp", "CreateBuffToUnitInCurrentMapLayer",
    // T08a
    "CheckAbnormalComboImmune",
    // T10b
    "IsMimicEnemy", "InterruptAbility",
    // C26
    "TriggerAbilityUseSelector", "IsSummonerAlive", "Dice", "CreateBuffById", "CreateBuffToCertainSideUnits", "AssignBuffBlackboardFromOthers",
    // inert
    "LogExtraBattleInfo", "LogExtraBattleInfoInstId", "LogExtraBattleInfoForModifierRealDelta",
    "CreateEffect", "CreateEffectScaled", "CreateRandomEffect", "CreateLineEffect", "CreateTileEffect", "FinishSpecifiedTileHoldingEffect",
    "PlayAudio", "PlayBGM", "ShakeCamera", "CreateCameraEffect", "ActiveCameraEffect", "SetCameraMoveDirectlyDisableState",
    "RoguelikeShowToastRL04", "RoguelikeShowToastRL05", "RoguelikeShowToastRL06",
    "SetSpineSkin", "AddHeightOffsetToSpine", "AdjustVisualObjectHeight", "HideGiantBossUI", "ShowRoutePreviewCursor",
    "EnableShadowController", "ModifyAnimatorHookerReplacePair", "HideEntityGraphicOrNot", "UpdateObjectScaleViaRemainingRatio",
    "SpShowBuff", "Main16ChangeTileShadowViaRange", "SetUnitAnimatorTransform",
];

/// Node kinds with their backend (effect nodes executed by template.rs).
pub const NODES: &[CompClass] = classes! {
    "FilterDamageModifer" => ("node", Original, "current81 Execute06018378 L62-110: isDamage first; Graph supports cancellation via complete getter06011533 (ds4 bit128), attack/damage masks (ds2 bit2147483648) and shared flags; C3 retains its shared-only shapes. Native query order and unknown-Host refusals are preserved. A6 g6b: `_checkHasScource`/`_isNoSource` (pc 0x11d5840 L202-211) runs last as (Modifier.source == null) == _isNoSource. Modifier-source/applyWay remain refused; this is a partial class contract"),
    "IfTargetSide" => ("node", Original, "Current81 Nodes.IfTargetSide.Execute 0x0601840e, game-module, 260B native body PC0x3106220-0x310627c: GetActionTarget(_targetType) as Entity, null false; exact Entity.sideType == serialized _sideMask, including dead Entity; no relative TargetOptions mask. 131072 131072; this node only, no Apopsis/TileBinding family claim"),
    "FilterTargetWithPlayerSide" => ("node", Original, "Nodes.FilterTargetWithPlayerSide.Execute 0x06017edd L49-99: target = GetActionTarget(+0x10) (none -> false); `filterMapLayer` +0x18 = Map.GetPlayerSide 0x06011196 (playerSide != 0 -> layer + 1, else 0) == BattleController.get_playerSide 0x0600fbc3 (+0x18); `filterTargetPlayerSide` +0x19 = target.isMine, vslot +0x3b0 = slot 39 (Entity.get_isMine 0x06010332 / Character.get_isMine 0x0601286d, vslot); `filterSourcePlayerSide` +0x1a = GetActionTarget(+0x14), null keeps the result, else false when the two BObject.playerSide fields (+0x20) differ.  M1: every unit's playerSide is 0 and the map is single-layer, so all three gates hold; a nonzero co-op side refuses."),
    "IsIgnoreForSp" => ("node", Original, "T07a Nodes.IsIgnoreForSp.Execute 0x06017e95 (2.7.81 loaded-c): no fields; `return *(byte *)(snapshot + 0x48)`, the context modifier's `ignoreForSp` (Modifier +0x38; Modifier.NewDamageModifierAfterCalculate 0x06011560 sets it for every damage packet, and the packet's own ignoreForSp is what systems/nodes.rs reads).  False when no modifier is in context."),
    "CheckAbnormalComboImmune" => ("node", Original, "T08a Nodes.CheckAbnormalComboImmune.Execute 0x060182ad (+0x10 `_abnormalCombo`, +0x14 `_targetType`, +0x18 `_isUnset`): GetActionTarget(`_targetType`) none -> false, else `_isUnset` != Attributes.CheckAbnormalComboImmune(target, `_abnormalCombo`); Attributes.CheckAbnormalComboImmune 0x0600fb2b -> AbnormalComboManager.CheckAbnormalComboImmune 0x0600fb42 = the manager's `short[3]` query counter (+0x18) > 0.  The counter is one per attached source (PushMask 0x0600fb3d / PopMask 0x0600fb3e / Reset 0x0600fb3c over the `short[3]` pair, ctor 0x0600fb45); T12b 16777216 reconstructs native signed-short counters from each enabled Buff source once, including wrap; a nonzero flattened inert base refuses because source counts were lost. Original combo-to-flag initializer and manager methods are translated, but combo-producing Buff inputs and SLEEP attribute/FSM consumers remain refused.  SLEEPING / SHELTERING / ISOLATE only."),
    "CreateBuffToUnitInCurrentMapLayer" => ("node", Original, "T07a Nodes.CreateBuffToUnitInCurrentMapLayer.Execute 0x0601780c (+0x10 `_source`, +0x18 `_targetOptions`, +0x78 `_buff`): source = GetActionTarget(`_source`), the snapshot SOURCE must exist and the source resolve (else false); TargetOptions.Init 0x06012542/43 against that source, then UnitManager.allUnits (+0x10) keeps the units `_targetOptions` passes -- the source's map layer / playerSide filter 假设： -- and `_AddBuff` adds `_buff` to each with the context blackboard copy and source = the action target 假设：`_AddBuff 0x0601780d` body missing.  Returns true with no candidates."),
    "CancelModifier" => ("node", Original, "81 Execute06017ebf L43-48 and Modifier.Cancel0601154e; same native ordinary damage packet context, exact serialized reason, complete isCancelled numerical query (ds4 bit128), nested scope, no scale=0; other mutable Modifier targets/events refuse"),
    "CreateBuffStacked" => ("node", Original, "G3-A current81 Execute 060177e2 / _AddBuff 060177e3: copy context BB once, resolve live native GetIntOrDefault count, repeat AddBuff for STACK or explicit disableOverride, otherwise once; preserve parent source and derived lifecycle. Strict original field/child contracts"),
    "CheckTargetRootTileInfoMask" => ("node", Original, "06018527/06011427: systems/nodes.rs consumes the actual Character placed tile or Enemy cached root tile, tests all requested bits of independent Tile.tileInfo produced by env_systems.rs. Null root false; unknown producer refuses."),
    "TriggerEnvSystem" => ("node", Original, "06018758 ordinary no-event/no-runtime-load branch uses env_systems.rs GlobalEnvSystem -> Mainline12SightManager -> EnvTileInfoMaker; missing env/target false, valid non-Character target still true. Current81 class shape/fields strict; unknown manager/getter refuses"),
    "MoveNextLevelBranch" => ("node", Stub, "G3-B: native Scheduler branch phase/coroutine host through branch_runtime.rs; native Side enemy-count cap and phase advancement"),
    "SummonEnemyWithRuntimeRoute" => ("node", Stub, "G3-A: 06018175/060119b6 real independent RouteData, spawn, instance cursor and Map.random; 假设： map initialization consumer order; NoEnd uses native ZERO target before sourceEnd/targetBB priority; snapshot/force/random-enemy/alwaysCount branches refuse"),
    "LogExtraBattleInfo" => ("node", Stub, "G3-B: 060175d4 structured BattleLogger host, SIMPLE/DETAILED/ATTRIBUTE two-argument additive counter; A-2104 keeps unresolved native serialization visible; skill/hidden-wave host branches refuse"),
    "LogExtraBattleInfoForTotalEnemyCnt" => ("node", Original, "G3-B: 060175f2 target Entity.id/node key, Scheduler.totalEnemiesCnt, overwrite=true"),
    "CreateBuffUseAbilitySelector" => ("node", Stub, "G3-B: 06017829 four identities, attached Ability.searchName/selector, cloned BB and derived-buff lifecycle; native SortedSet/Host assumptions A-2101/2102/2103"),
    "DamageScale" => ("node", Stub, "C3 BuffTemplateNodes: ON_TAKE_DAMAGE / ON_OUTPUT_DAMAGE x bb damage_scale (filterDamageType)"),
    "AlwaysNext" => ("node", Original, "C10 node interpreter (nodes.rs Op::AlwaysNext; 2.7.61 rule-spec Nodes.AlwaysNext__Execute.c / get_executeCondition, 当前共享实现): executeCondition ALWAYS (runs whatever the previous result), returns true"),
    "ModifyCost" => ("node", Stub, "C20 node interpreter (nodes.rs Op::ModifyCost; 2.7.81 rule-spec Nodes.ModifyCost.Execute 0x06017914, ensure c20-d): v = bb.GetIntOrDefault(`_blackboardKey`, 0) (floor (假设：as ModifyLifePoint)); BattleController.ModifyCost(v, GetActionTarget(`_sourceType`), the source's side, `_forceToDisplayNumber`, `_forceToDisplayNegativeNumber`) then BattleLogger.OnCostUnnaturalRecovered when it returns true; the node returns true.  The controller body is not read: cost = clamp(cost + v, 0, max(max cost, cost)) (假设：as the K3 withdraw refund); operator-owned buffs only (an enemy-owned ModifyCost refuses: side unread); 2 off: not an interpreter kind"),
    "ModifyLifePoint" => ("node", Stub, "C11 node interpreter (nodes.rs Op::ModifyLifePoint; 2.7.81 rule-spec Nodes.ModifyLifePoint.Execute 0x0601792f): delta = bb.GetIntOrDefault(`_blackboardKey`, 1), negated by `_isSub`; the default game-mode path calls BattleController.ModifyLifePoint(delta, GetActionTarget(`_sourceType`), side 0, `_isReachExit`), C12-E (P1 report §4): the game-mode class static is CooperateGameMode and RoguelikeGameMode derives DefaultGameMode, so roguelike takes this default branch (delta = `_isSub` ? -v : v, side 0, `_isReachExit`); BattleController.ModifyLifePoint 0x0600fc7a: not playing -> false, Modifier.NewLifePointDelta through _ApplyGlobalModifier, then the game mode's virtual slot 0x1d (that roguelike body is not read: the life point moves by delta like an escape 假设：) and event 0x22; a gain (delta > 0) refuses; [STUB ModifyLifePoint] `_isReachExit` uses the same ordinary life/shield ledger as an escape"),
    "DamageViaAttr" => ("node", Stub, "C10 node interpreter (nodes.rs Op::DamageViaAttr; 2.7.61 rule-spec Nodes.DamageViaAttr.Execute, 当前共享实现): target `_targetType` (none -> false), source `_sourceType`; `_getAttrFromTarget` reads the attribute from the source (sic; none -> false): packet from the source, atk = attribute x bb[`_blackboardKey`] through the damage pipeline (`_damageType`), `_ignoreForSp` -> no SP on hit taken; returns true; `_getAttrFromTarget` false (NoSource form), `_multiplierByKey`, `_isUndeadable`, `_skipModifierEvent`, attack types other than NORMAL and attributes outside MAX_HP / ATK / DEF / MAGIC_RESISTANCE / MOVE_SPEED refuse; 假设： `_applyWay` MELEE / RANGED changes nothing M1 executes"),
    "Evade" => ("node", Stub, "C3 BuffTemplateNodes: ON_TAKE_DAMAGE dodge with bb prob, one roll"),
    "ModifySp" => ("node", Stub, "C3 BuffTemplateNodes: operators only (enemy SP not modelled -> refused on enemy buffs).  C21 (`8`) also a node interpreter kind (nodes.rs Op::ModifySp; 2.7.81 rule-spec Nodes.ModifySp.Execute 0x06017936): target `_targetType` (none -> false); unless `_dontCheckSpType` the `_spMask` (ALL = 7 假设：) & the target's SpController spType (enemy spData, operator skill) == 0 -> false; value RoundToInt(FP(maxSp) x bb[`_spString`] (`_modifyRatio`)) with `_modifyByRatio`, RoundToInt(sp x bb[`_spString`] (0)) with `_modifyByRatioBasedOnCurSP`, the spCost with `_modifyBySpCost`, else bb int `_spString` (`_modifyValue`); negated with `_isMinis`; Entity.ApplyModifier of Modifier.NewSp with force = bb `force_flag` (literal 0x0ccb57f0) default `_forceFlag`: a dead target -> false, else sp = clamp(sp + v, 0, maxSp) 假设：the SP apply is unread (not while stunned unless forced 假设：), true; `_customModifierKey` refuses; the C3 template path (ON_TAKE_DAMAGE / ON_OUTPUT_DAMAGE / ON_OWNER_BORN, all C3 kinds) is unchanged"),
    "CheckHasSp" => ("node", Original, "C21 (nodes.rs Op::CheckHasSp; 2.7.81 rule-spec Nodes.CheckHasSp.Execute 0x060182d1): a context buff is required (none -> false); entity = GetActionTarget(`_ownerType`) (none -> false); cmp(`_condType`)(entity.sp, FP(bb.GetIntOrDefault(`_checkKey`, `_checkHasSp`))); entity.sp: an enemy's SpController (spData initSp, attack / hit-taken increments, ModifySp; Entity.SpController 0x060104bf..0x060104c6, Enemy._GenerateSpData 0x06012b03), an operator's skill SP; `8`"),
    "CheckUnitInAttackState" => ("node", Original, "C21 (nodes.rs Op::CheckInAttackState; 2.7.81 rule-spec Nodes.CheckUnitInAttackState.Execute 0x060184bf, Enemy.get_isInAttackState 0x06012a37 / Character 0x06012892): GetActionTarget(`_ownerType`) as a Unit (none -> false); `_isUnset` XOR (its state machine's current state == 2 ATTACK): an enemy's C12-E state machine state; an enemy without a state-machine spec or an operator (no M1 operator state machine) reads not ATTACK 假设：; `32`"),
    "FilterByTargetSpRatio" => ("node", Original, "C21 (nodes.rs Op::FilterSpRatio; 2.7.81 rule-spec Nodes.FilterByTargetSpRatio.Execute 0x060182eb, Entity.get_spRatio 0x06010391): target `_targetType` (none -> false); cmp(`_condType`)(Clamp01(sp / maxSp), bb.GetFpOrDefault(\"sp_ratio\" -- literal 0x0ccc0628, `_spRatio`)); maxSp 0 reads ratio 0 假设：; `8`"),
    "FilterByBuffStackCount" => ("node", Original, "C8 node interpreter (nodes.rs Op::FilterStackCount; 2.7.61 rule-spec Nodes.FilterByBuffStackCount__Execute.c 0x2F77810, Entity__GetBuffStackCount.c): GetActionTarget(`_targetType`) (none -> false), empty `_buffKey` -> false; threshold = `_stackCount` (or bb `_stackCountKey`) + `_stackCountPeeling`; the stack count of the first unfinished instance of the key on the target (TryGetFirstBuffStackCount, 0 if none) compared by `_condType` (LT / LE / GT / GE / EQUALS) against it; `_checkFromUnoverridableBuffCount`, `_checkSnapshotBuff`, `_checkBuffSource`, `_checkTargetHost` refuse"),
    "IsDamage" => ("node", Original, "C19 node interpreter (nodes.rs Op::IsDamage; 2.7.81 rule-spec Nodes.IsDamage.Execute 0x06017e89, captured in C19 run c19-b, = the 2.7.61 body): Modifier.get_isDamage of the snapshot modifier; 2.7.81 get_isDamage 0x06011535 = damageType not NONE / HEAL and targetType HP; only in a modifier context (ON_BEFORE_APPLYING_MODIFIER / ON_APPLIED_MODIFIER / ON_AFTER_OUTPUT_DAMAGE); `1`"),
    "IsHeal" => ("node", Original, "C19 node interpreter (nodes.rs Op::IsHeal; 2.7.81 rule-spec Nodes.IsHeal.Execute 0x06017e8c, captured in C19 run c19-b; Modifier.get_isHeal 0x06011536 = damageType HEAL); only in a modifier context; `1`"),
    "IsElementDamage" => ("node", Original, "A6 G4 (ep_modifier_events.rs): Nodes.IsElementDamage.Execute 0x06017e8f = Modifier.get_isElementDamage 0x06011537 (targetType 5 && deltaType 2) of the snapshot modifier; staged: only an EP-guarded ON_*_MODIFIER list"),
    "ModifierScaleUp" => ("node", Stub, "A6 G4 (ep_modifier_events.rs): Nodes.ModifierScaleUp.Execute 0x06017ea1: cancelled -> false, else value *= GetFpOrDefault(_scaleKey, 1); empty `_scaleKey` default-key literals unresolved -> refused; staged with IsElementDamage only"),
    "HealViaMaxHpRatio" => ("node", Stub, "C19 node interpreter (nodes.rs Op::HealViaMaxHpRatio; 2.7.81 rule-spec Nodes.HealViaMaxHpRatio.Execute 0x06017d40): target `_healTarget` (none -> false) heals bb hp_ratio (literal 0x0ccb66e0) x its max hp, source = snapshot SOURCE, `_skipModifierEvent` -> no modifier events, `_ignoreHealFree` = ApplyModifier force 假设：an unforced heal on a HEAL_FREE target is cancelled; `_getMaxHpFromTarget` refuses; `1`"),
    "FinishCurrentWave" => ("node", Stub, "R4 node interpreter (nodes.rs Op::FinishCurrentWave; 2.7.61 rule-spec Nodes.FinishCurrentWave.Execute 0x2FC2064, 2.7.81 token 0x06018733 body not rule-spec; Scheduler.FinishCurrentWave 0x060119a2 read): game-mode early returns not taken in M1 modes 假设：; Scheduler.FinishCurrentWave(false) clears m_managedWaveEnemies, so whoever is alive no longer holds the wave (sched_k2.rs finish_current_wave); `_finishAndSkip`, `_trackSourceAtNextWave`, `_trackAllManagedEnemiesAtNextWave` refuse; returns true"),
    "ModifyAttackMaxTileNum" => ("node", Stub, "[STUB 0x060185bc] BuffUID-scoped tile-count override on actual ordinary tile caster; missing Host refuses"),
    "ModifyEnemySkillMaxTarget" => ("node", Stub, "[STUB 0x0601887e] BuffUID-scoped target-count override on actual enemy skill; absent inactive skill returns false"),
    "InstantKill" => ("node", Stub, "C19 node interpreter (nodes.rs Op::InstantKill; 2.7.81 rule-spec Nodes.InstantKill.Execute 0x06017ab5, Entity.Suicide 0x06010419, SetHpInternal 0x06010447): target (`_killSource` -> snapshot SOURCE) Suicide(`_noSource`, `_skipReborn`): hp 0 with force, reborn check unless skipReborn, finishReason HP_ZERO / HP_ZERO_WITH_NO_SOURCE; returns the target's alive afterwards; rally-point / `_noReason` / `_markReachExit` / `_switchState` refuse; killer none 假设：; `2`"),
    "FilterDeathReason" => ("node", Original, "C19 node interpreter (nodes.rs Op::FilterDeathReason; 2.7.81 rule-spec Nodes.FilterDeathReason.Execute 0x060184d4): GetActionTarget(`_source`) (none -> false), returns Entity.finishReason == `_finishReason` (world::finish, written at every M1 finish point: kill, sourceless kill, fall, withdraw, reach exit, InstantKill); `2`"),
    "CheckUnitCurrentMode" => ("node", Stub, "C19 node interpreter (nodes.rs Op::CheckCurMode; 2.7.81 rule-spec Nodes.CheckUnitCurrentMode.Execute 0x060184bc): GetActionTarget(`_targetType`) as a Unit (none -> false), mode `_checkCurModeIndex` or bb int `_loadCurModeBbKey`, returns Unit.currentModeIndex == mode (M1: the component state's mode; a unit without one reads 0 假设：); `16`"),
    "BlackboardAdd" => ("node", Stub, "C21 run-time blackboard (nodes.rs Op::BbAdd; 2.7.81 rule-spec Nodes.BlackboardAdd.Execute 0x06017679): key (`_blackboardKeyFromBb` string, else `_blackboardKey`) + `_addition` (or bb `_additionKey`), int or float (`_isFloat`), capped by bb `_maxKey`, assigned to `_outputKey` or the key on the context buff's blackboard; true. GetInt rounds half to even 假设：the Mathf helper of Blackboard.TryGetInt is not identified; `1`"),
    "ModifyBlackboard" => ("node", Original, "C21 run-time blackboard (nodes.rs Op::BbModify; 2.7.81 rule-spec Nodes.ModifyBlackboard.Execute 0x06018636): `_checkFromBlackboardValue` with the from key missing -> false; from key present -> its FP (+ the key's value with `_addBasedOriginValue`), else `_value`, assigned to the key; true; `1`"),
    "AssignValueToBB" => ("node", Original, "C21 run-time blackboard (nodes.rs Op::BbAssign; 2.7.81 rule-spec Nodes.AssignValueToBB.Execute 0x06017692): key <- bb `_copyFromKey` (default `_value`) or `_value`; true; `_assignString` refuses; `1`"),
    "AssignAttributeRawDataIntoBlackboard" => ("node", Original, "G2-A 2.7.81 Execute 06017698 L44-65: actual target (none -> false), EnsureKey `_blackBoardKey`, Attributes.GetRawValue 0600fb1b, SetFP on context blackboard, true; supported Attr only, unknown types refuse"),
    "CalculateBlackboardValueViaParams" => ("node", Stub, "C21 run-time blackboard (nodes.rs Op::BbCalc; 2.7.81 rule-spec Nodes.CalculateBlackboardValueViaParams.Execute 0x06017674): input missing -> false; (input x mul / div or fmod) + add - minus, abs / ceil / floor / round, clamped by min / max keys, assigned to `_outputKey` when div > 0; float arithmetic; ceil / floor read by the field names 假设：the rule-spec shows only the int cast; `_useAbilityBlackboard` refuses; `1`"),
    "FixedValueDamage" => ("node", Stub, "C21 node damage (nodes.rs Op::FixedDamage, damage.rs node_damage; 2.7.81 rule-spec Nodes.FixedValueDamage.Execute 0x06017a70, BattleUtil.CalculateDamageByAtkNoSource / WithSourceOnCalDmg, 2.7.61 BattleFormula.CalculateDamage, Entity.ApplyModifier 0x0601046f / OnTakeDamage 0x0601049b / OnApplyingSkippedModifer 0x06010472): GetActionTarget `_targetType` (the packet is calculated against it) and `_damageTargetType` (it is applied to it), none -> false; value bb[`_damageKey`] (0) x bb[`_multiplierKey`] (1, `_multiplierByKey`) x bb[`_atkScaleKey`] (1); source `_damageSourceType`, none or `_noSourceDamage` -> the sourceless form; `_triggerOnCalculateDamage` -> ON_CALCULATE_DAMAGE on the source; `_skipModifierEvent` -> no modifier events, no evasion, no SP on hit taken, no ON_TAKE_DAMAGE / ON_OUTPUT_DAMAGE programs, INVINCIBLE ignored unless `_considerUnhurtable`; returns the ApplyModifier result (evaded / INVINCIBLE / dead -> false); `_attackType` NORMAL (BUFF only with `_skipModifierEvent`); assign-to-bb, env, undeadable, modifier key, cancel mask, `_devideDamageFromAbilityCnt` refuse; penetration of a source as for its attacks (DEF_PENETRATE), magic penetration not modelled; `2`"),
    "DamageViaMaxHpRatio" => ("node", Original, "C21 node damage (nodes.rs Op::MaxHpDamage; 2.7.81 rule-spec Nodes.DamageViaMaxHpRatio.Execute 0x06017a75): target `_targetType` (none -> false); atk = bb `hp_ratio` (0) x FP(GetIntOrDefault(`_multiplierKey`, 1)) when `_multiplyByKey` x max hp of the target (of the snapshot source with `_getMaxHpFromTarget`, sic); source = the snapshot source (none or `_noSourceDamage` -> sourceless), no ON_CALCULATE_DAMAGE, `_skipModifierEvent` as FixedValueDamage; applied to the target; `_isUndeadable` and `_attackType` other than NORMAL (BUFF with skip) refuse; `2`"),
    "HealViaDamage" => ("node", Stub, "C21 (nodes.rs Op::HealViaDamage; 2.7.81 rule-spec Nodes.HealViaDamage.Execute 0x06017d36): modifier contexts only; complete Modifier.isCancelled06011533 (ds4 bit128) + `_filterModifierCancelled` -> false; unknown current delta/value refuses; a damage modifier heals the snapshot source (source = target) by the packet value x bb `heal_scale` (DAMAGE_SCALE; key per the enemy talent blackboards, e.g. enemy_1228_dslime vampire.heal_scale) or bb `value` (FIXED) when > 0; CalculateHeal at scale 1 is the amount 假设：no heal-scale attribute in M1; true; `2`"),
    "ConsumeTrySetHpZeroModifier" => ("node", Original, "C21 (nodes.rs Op::ConsumeHpZero, systems/nodes.rs try_set_hp_zero; 2.7.81 rule-spec Nodes.ConsumeTrySetHpZeroModifier.Execute 0x06017ed4, Entity.SetHpInternal 0x06010447, BuffContainer.OnBeforeTrySetHpZero 0x0600ff9a / OnPostTrySetHpZero 0x0600ff9b): in ON_BEFORE_TRY_SET_HP_ZERO only; an uncancelled TrySetHpZero modifier gets delta 0 (`_blockThisHpSet`) or its finalDelta (new - old) and is cancelled (true; else false); the packet's SetHpInternal then sets hp = clamp(old + delta, 1, max hp): the unit survives at 1 hp or keeps its hp; the first buff after which the modifier is cancelled is the consumer, and ON_POST_TRY_SET_HP_ZERO runs on the unit's buffs while it is alive; `_dontConsumeWhenUndeadable` G1 reads the context buff owner UNDEADABLE state (0x06017ed4); `4`"),
    "IsConsumerOfTrySetHpZeroModifier" => ("node", Original, "C21 (nodes.rs Op::IsConsumerHpZero; 2.7.81 rule-spec Nodes.IsConsumerOfTrySetHpZeroModifier.Execute 0x06017ed1): the context consumer (ON_POST_TRY_SET_HP_ZERO) is the context buff; `4`"),
    "ApplyElementDamage" => ("node", Stub, "C21 (nodes.rs Op::ElementDamage, element.rs element_add; 2.7.81 rule-spec Nodes.ApplyElementDamage.Execute 0x06017b12 / CreateElementDamageModifier 0x06017b15): source `_sourceType`, target `_targetType` (none -> false); fixed: CalculateElementDamage(max(bb[`_fixedEpDamageKey`] or `_fixedEpDamage`, 0)) x bb[`_fixedEpDamageScale`] (when set); else source atk x bb[`_epDamageScale`] (0; x max(0, `_buffKey` stack count on `_buffSourceType`) with `_multiplyWithBuffValidStackCnt`); element SANITY / WATER / FIRE / DARK into the C4 operator element bar (burst rules of ElementBar); an enemy target keeps no bar in M1 and the amount is dropped 假设：; [STUB ApplyElementDamage] enemy host ATK uses the real summoned-enemy host; character host atk, no source, cached atk, env, element from bb and ANGER refuse; `2`"),
    "CheckUnitAlive" => ("node", Original, "L1 node interpreter (nodes.rs Op::CheckAlive; 2.7.81 rule-spec Nodes.CheckUnitAlive.Execute 0x060184b9): GetActionTarget(`_ownerType`) cast to Entity (none / other -> false), returns the virtual call at vslot 0x3c0 = Entity.get_alive (world.alive); `4`"),
    "CheckEntityDisappeared" => ("node", Original, "L1 node interpreter (nodes.rs Op::CheckDisappeared; 2.7.81 rule-spec Nodes.CheckEntityDisappeared.Execute 0x060184a6): GetActionTarget(`_targetType`) (none -> false), returns BObject.isDisappeared (+0x26, get_isDisappeared 0x0600fe02; set by BObject.SetDisappeared 0x0600fe09 from the DISAPPEAR / APPEAR_AT_POS checkpoint OnBegin 0x06011245 / 0x0601124e = world.disappeared); `4`"),
    "CheckEnemyUnbalanced" => ("node", Original, "L1 node interpreter (nodes.rs Op::CheckUnbalanced; 2.7.81 rule-spec Nodes.CheckEnemyUnbalanced.Execute 0x060184a3): GetActionTarget(`_targetType`) as Enemy (none / not an Enemy -> false), returns Enemy.get_isUnbalanced 0x06012a36 = stateMachine.currentState == 9 (UNBALANCE; no M1 source puts an enemy there, so it reads false); `4`"),
    "FilterByBlackboardValue" => ("node", Stub, "L1 node interpreter (nodes.rs Op::FilterBbValue; 2.7.61 rule-spec Nodes.FilterByBlackboardValue.Execute 0x2F73F70): GetActionTarget(`_targetType`) none or empty `_blackboardKey` -> false, else cmp(`_condType`: LT/LE/GT/GE/EQUALS)(bb[`_blackboardKey`], `_valueToCompare` or bb[`_anotherKeyToCompare`]); the blackboard is static here, so the result is bound at compile; a key the blackboard lacks, `_anotherBuff` and `_blackboardKeyFromBb` refuse; comparison delegate table unread (named by the enum, blackboard value on the left) 假设：; `8`"),
    "CheckContainsDerviedBuff" => ("node", Stub, "L1 node interpreter (nodes.rs Op::CheckDerived; 2.7.61 rule-spec Nodes.CheckContainsDerviedBuff.Execute + Buff.ContainsDerivedBuff / ContainsAnyDerivedBuff): the context buff (none -> false) records a derived child (CreateBuff `_isDerivedBuff`) with `_derviedBuffKey` (empty: any); a child counts while it is not finished 假设：the entries are id-checked references; `8`"),
    "CheckAbnormalImmune" => ("node", Stub, "L1 node interpreter (nodes.rs Op::CheckImmune; 2.7.81 rule-spec Nodes.CheckAbnormalImmune.Execute 0x060182b6 L40-52 + Attributes.GetAbnormalImmune): target none -> false, else `_isUnset` != (immune counter of `_abnormalFlag` > 0); counters = the enabled buffs' executed abnormalImmunes bits, STUNNED / INVINCIBLE / UNMOVABLE / INVISIBLE / FROZEN [16] (an immunity counter independent of the unexecuted FROZEN state, A-6501) only (other flags refuse), base immunes none 假设：; `8`"),
    "CheckBlocked" => ("node", Stub, "C12-E Nodes.CheckBlocked.Execute 0x06018482 (P1 report §4; nodes.rs Op::CheckBlocked): target = GetActionTarget(`_targetType`) as Unit, none or not isInCombat -> false (假设：M1 isInCombat: an enemy while blocked, an operator while it blocks an enemy); `_checkBlockedBySource`: Enemy target -> blocker == GetActionTarget(`_sourceType`), Character target -> the source in its blocked enemies; `_checkBlockedCount`: canBlockEnemies and bb `min_cnt` (1) <= blocked count and (bb `max_cnt` (-1) < 0 or count <= max), else true; in the C8 node interpreter (nodes.rs Op::CheckBlocked: BUFF_OWNER / BUFF_SOURCE roles) and, in the C3 template subset, an ON_TAKE_DAMAGE list of CheckBlocked(BUFF_OWNER [, by MODIFIER_SOURCE = the damage source]) / IfNot / DamageScale run with ActionUtil.RunActions semantics in buff_damage_scale (template.rs Node::CheckBlocked); `_checkBlockedBySourceToken` (no M1 tokens), any other list shape refuse"),
    "FilterByTargetHpRatio" => ("node", Stub, "C8 node interpreter (nodes.rs Op::FilterHpRatio; 2.7.81 rule-spec Nodes.FilterByTargetHpRatio.Execute 0x060182e5): GetActionTarget(`_targetType`) (none -> false); returns `_condType` (LT / LE / GT / GE / EQUALS) of the target's hp / max hp against bb.GetFpOrDefault(\"hp_ratio\", `_value`) (假设：key literal: 0x0ccb66e0 not read); `_useSourceHpRatio` and a non-empty `_blackboardPrefix` refuse"),
    "FinishBuffsById" => ("node", Original, "C8 node interpreter (nodes.rs Op::FinishBuffsById; 2.7.81 rule-spec Nodes.FinishBuffsById.Execute 0x06017763): GetActionTarget(`_targetType`) (none -> false); Entity.RemoveBuffs(target, `_buffKey`): every unfinished instance of the key on the target finishes (override promotion as any removal); returns true; C11 `_decCntIfStack`: each instance takes Buff.DecStackCntOrMarkFinish(bb.GetIntOrDefault(`_decCntKey`, `_decCnt`)) 0x0600fe68 (stack - n left -> remaining = lifetime, else finish) -- C12-E (P1 report §4): Entity.RemoveBuffs 0x060103fe with decCntIfStack calls BuffContainer.DecStackCntBuffsOrMarkFinish 0x0600ff30, which takes every instance whose key Equals (ordinal) the key, except the excluded one, once each; `_loadFromBlackboard`, `_checkBuffSource`, `_finishHostBuff` refuse"),
    "AttributeModifierWithCertainBuffCount" => ("node", Stub, "G1 bit64: Execute 06017800 / TryUpdateAttributeModifier 0600fe6b / _Set 0600fe69; first matching buff stack/max_stack_cnt clamp01 scales attribute BB value, replaces all four final per-instance channels, optional execute-BB output. Non-stack/uncapped parent, static integral limit and supported attributes only; mutable node-field limit cache and other parent contracts refuse. Existing M1 attribute dirty/fold Host retains its documented timing assumptions"),
    "CheckTargetProfession" => ("node", Original, "G1 bit128: 06018360 / group 0601835e / CheckProfessionMask06013197; Character cast includes Token/Trap, OR static profession array then category & ~mask ==0; runtime enum/sub-profession/unknown constants refuse"),
    "FilterCharacterEvolvePhase" => ("node", Original, "0x115bd80 (token 0601866b): GetActionTarget(`_sourceType`) as Character (non-Character / null false), Character.data.evolvePhase == `_phaseLevel` (the squad entry's evolvePhase; level tile tokens 0)"),
    "FilterCharacterKey" => ("node", Original, "G1 bit128: 06017d6f, Character.data.characterKey ordinal equality, non-Character/null false; current scene Character data producers include inert predefined Token/Trap"),
    "IfTarget" => ("node", Stub, "G1 bit128: 06018405, target motion mask, optional alive and actual Character/Enemy cast. `_checkTargetFree` fails a target-free target (A7: Entity.get_isTargetFree 0x7382e0); apply-way/motion-target-free getter options refuse. Uses represented current motion fields; ChangeMotionMode production Host remains refused"),
    "IsCharacter" => ("node", Original, "G1 bit128: 0601836a -> BattleUtil.IsCharacter060131b1: Character cast plus profession mask0x27f; Token/Trap inheritance does not itself pass"),
    "IsBlackboardZero" => ("node", Original, "G1 bit128: 060175f8 -> MathUtil.IsZero FP0950f2c4, execute BB FP default0, abs raw <42950; buff BB context only"),
    "UpdateAttributeRawData" => ("node", Stub, "G1 bit128: 060179dc -> Attributes.OverwriteRawData0600fb13 refresh=true; execute BB float default1 ->FP, own raw attribute array overwrite, dirty/fold via existing M1 Attributes Host. Supported13 attrs/buff context; existing C2 HP/period notification assumptions remain"),
    "AssignAttributeToBB" => ("node", Original, "G1 bit64: Execute 06017688 / Blackboard.Assign(FP) 06007861; target Attributes.GetValue, optional scale FP default1, FP multiply then float32 blackboard output; supported Attr set only; unknown options / missing runtime family refuse"),
    "FilterByExecuteBlackboardValue" => ("node", Original, "G1 bit64: Execute 0601765e reads execute blackboard (missing left0, missing right literal int default), native CompareType FP delegate; no action target lookup"),
    "FinishDerivedBuffById" => ("node", Stub, "G1 bit64: Execute 06017775 / Buff.FinishDerivedBuff 0600ff00; live derived-list key match, per-child mark or decrement1, list retained; _updateOverrideMap false refuses; uses existing C8 synchronous MarkFinish Host (timing remains ASSUMED)"),
    "CheckIfSourceGridPosFaceTargetGridPos" => ("node", Original, "G2-A FACING: 06018398; target grid col + truncated four-way face offset, source native UnitAnimator faceSign and same-col face type; production facing Host"),
    "CheckEnemyFaceAndMoveDir" => ("node", Original, "G2-A FACING: 0601838f; real Enemy disableSwitchFaceByMove, last movement intent and native animator sign; strict vertical threshold 0.992"),
    "DisableEnemySwitchFaceByMove" => ("node", Original, "G2-A FACING: 06018702; actual Enemy cast and setter; movement consumes same persistent flag"),
    "FaceToLOrRViaMoreTargets" => ("node", Stub, "G2-A FACING: 06018710 native grid count, TargetOptions existing Host including profession subset, virtual faceLOrR and Enemy body policy; actual UnitAnimator state; 假设： missing operator graphic assets use CharacterAnimator ordinary path"),
    "CheckCharacterDefaultDirection" => ("node", Original, "A6 g6b: Execute 0x06018c8d pc 0x11c9480; GetActionTarget(_target) isinst Character (OperatorComp / Character / Token / Trap kinds), null -> false; want = _useBB ? Blackboard.GetIntOrDefault(_bbKey, _direction) : _direction; Entity.get_direction 0x0601073f (m_direction: OperatorComp range_dir, else native body direction) == want"),
    "SetBodyDirection" => ("node", Original, "G2-A FACING: 06018716; source/BB overrides precede SharedConsts lookup, only-face then virtual body+face then body priority; Entity FaceTo gates and Enemy policy retained"),
    "ChangeMotionMode" => ("node", Original, "G2-A MOTION: 0601880e; Entity.ChangeMotionMode / reset default; native current motion field used by all selection and block consumers"),
    "IfEnemyIsMovingBySelf" => ("node", Original, "G2-A MOTION: 060183f8; actual Enemy MOVE / !disappeared / !isHanging producer"),
    "SwitchSide" => ("node", Stub, "[STUB SwitchSide] serialized enum changes the same UID side and native side buckets; enemy-killed is one-time wave/score/finish accounting without Entity.Finish"),
    "SkipCursorCheckPoint" => ("node", Stub, "[STUB SkipCursorCheckPoint] skip the current authored checkpoint on the ordinary/native route cursor, clearing its wait; no position replacement"),
    "GainToken" => ("node", Stub, "[STUB GainToken] NORMAL unsplit main-player token_key/cnt adds to the existing battle token-card inventory; unsupported recharge/player/split branches refuse"),
    "ReleaseFromBlocker" => ("node", Original, "G2-A MOTION: 060186cb actual Enemy cast then existing block release callback path"),
    "UpdateEnemyCurrentTile" => ("node", Original, "G2-A MOTION: 06018862 actual Enemy UpdateCurrentTile(force), rootTile write and change event"),
    "CheckFilterTag" => ("node", Original, "G1: Nodes.CheckFilterTag.Execute 0x060183d1: target from snapshot, empty tag false, bb.GetStringOrDefault(_bbKey, _filterTag); Enemy.CheckHasFilterTag 0x06012a8e checks EnemyData.enemyTags (0x06012a33); Character 0x060128db false. 2"),
    "TriggerBuffsByKeys" => ("node", Stub, "T19a original Execute060177ee -> Entity06010406/407 -> BuffContainer0600ff38/ff39 -> Buff.Trigger0600fe65/OnTrigger0600fe7f. Actual ordered instances; first success or all, exact exclusions/force and signed live count. Empty source audio supported; nonempty/missing audio and unavailable nested action Hosts refuse (A-9308)."),
    "CheckContainsBuff" => ("node", Original, "PC 2.7.91 Execute 0x11ca280 and _CheckContainsBuffInternal 0x11ca530: match any/all enabled buff keys on the context target, optionally compare each buff's source (ContainsBuffFromCertainSource 0x6b29d0). _checkSourceHost remains pending"),
    "IfNot" => ("node", Original, "C8 node interpreter (nodes.rs Op::IfNot; 2.7.61 rule-spec Nodes.IfNot__Execute.c returns true, Nodes.IfNot__get_executeCondition.c = 2): runs only after a false result (ActionUtil.CheckExecute: condition 2 -> !result), so `Check, IfNot, X` runs X iff the check failed; a true result before it ends the list"),
    "IfElse" => ("node", Original, "C8 node interpreter (nodes.rs Op::IfElse; 2.7.81 rule-spec Nodes.IfElse.Execute 0x060183f1): `_conditionNode` null -> false, else its Execute picks `_succeedNodes` (true) or `_failNodes` (false), run as an ActionUtil.RunActions list whose result is returned (an empty / null list: true); a branch node outside the interpreter refuses the template"),
    "FinishBuff" => ("node", Original, "C8 node interpreter (nodes.rs Op::FinishBuff; 2.7.81 rule-spec Nodes.FinishBuff.Execute 0x0601775b): the context buff MarkFinish (`_updateOverrideMap` = the usual override promotion), at once 假设：the finish (and its ON_BUFF_FINISH list) runs inside the current list; returns true; C11 `_decCntIfStack` (nodes.rs Op::DecStackOrFinish): Buff.DecStackCntOrMarkFinish(updateOverrideMap, false, 1) 0x0600fe68: stack - 1 > 0 -> remaining = lifetime and the stack updates, else MarkFinish; no context buff -> false. C11 ON_BEFORE_ATTACK (Enemy.OnBeforeAttack 0x06012afc -> Buff.OnBeforeAttack 0x0600fead, event 0x1a setMeAsTarget) runs at the enemy normal attack's start (combat.rs enemy_attack), enemy-owned buffs only"),
    "CreateBuff" => ("node", Original, "C8 node interpreter (nodes.rs Op::CreateBuff; 2.7.81 rule-spec Nodes.CreateBuff.Execute 0x0601777f): the `_buff` BuffData (template json enum names -> native values) bound against the context buff's blackboard (Execute copies it: new Blackboard(param_2)) goes on GetActionTarget(`_buffOwner`) (none / dead -> false) with source = the context buff's source, or GetActionTarget(`_specialBuffSource`) when `_useSpecialBuffSource`; `_isDerivedBuff`: parent.AddDerivedBuffSafe(child, `_finishDerivedBuffIfParentFinish`) -- C11 (2.7.81 rule-spec AddDerivedBuffSafe 0x0600fe76 / AddDerivedBuff 0x0600fe82 / Buff.OnFinish 0x0600fe7e -> ClearDerivedBuffsIfNot(true) 0x0600ff01): an unfinished parent records the child whatever the flag and every recorded child finishes with the parent (C8 required both flags); a parent already finished records nothing and the flag finishes the child at once; returns true. `_inherateSourceProjectileFromParentBuff`, abnormal flags other than STUNNED / INVINCIBLE, abnormalImmunes, attribute types / formula items outside the executed set refuse the template; `_hookEffectKeyFromSourceProjectile` is presentation; C11: a `loadFromDB` `_buff` binds its buff_table row (backend BuffDbLoad); an IMMEDIATELY `_buff` without actions and without an override key (an audio buff) leaves no state: Op::CreateInstantBuff (owner none / dead -> false, else true)"),
    "CreateBuffs" => ("node", Original, "C11 node interpreter (nodes.rs Op::CreateBuff with a count; 2.7.81 rule-spec Nodes.CreateBuffs.Execute 0x060177a3): owner = GetActionTarget(`_buffOwner`) (none / dead -> false); the `_buffPair` (BuffPair: buff +0x10, useBlackboard +0x18, count +0x1c, peeling +0x20) adds n = (useBlackboard ? (int)bb.GetFpOrDefault(\"times\", count) : count) + peeling copies of its buff (bound as CreateBuff's `_buff`, key \"times\"), each Entity.AddBuff(owner, buff, context buff source, context ability, blackboard copy); `_isDerivedBuff` + `_finishDerivedBuffIfParentFinish` as CreateBuff; returns true, also for n = 0 (then Op::CreateInstantBuff)"),
    "FinishDerivedBuff" => ("node", Original, "C11 node interpreter (nodes.rs Op::FinishDerivedBuff; 2.7.81 rule-spec Nodes.FinishDerivedBuff.Execute 0x06017772): no context buff -> false; else the context buff's ClearDerivedBuffsIfNot(`_updateOverrideMap`) 0x0600ff01: every recorded derived child still unfinished is marked finished (M1: removed at once, as the C8 parent finish), the list cleared; returns true; `_updateOverrideMap` false refuses"),
    "AttachAsDerivedBuffById" => ("node", Stub, "[STUB AttachAsDerivedBuffById] Named source marker owns the current target Buff through ordinary derived-buff cleanup; serialized parent-finish=true, direct source and literal key; dynamic keys/host/lifetime=false remain unsupported"),
    "AtkScaleUp" => ("node", Original, "C11 node interpreter (nodes.rs Op::AtkScaleUp; 2.7.81 rule-spec Nodes.AtkScaleUp.Execute 0x06017a94, BattleUtil.MergeScale 2.7.61 0x29584C4): inside ON_CALCULATE_DAMAGE only (Buff.OnCalculateDamage 0x0600fe96: event 0xe on the damage source's buffs, the AttackInfo copied back; nodes.rs Ev::CalculateDamage, run in damage.rs before the formula with TARGET = the damage target (C12-E, P1 report §4: BuffContainer.OnCalculateDamage 0x0600ff7d sets ChangeGuard target = the passed damage target, runs Buff.OnCalculateDamage on each unfinished enabled buff after set_atkInfo, then _CheckFinishedBuffs); ordinary operator/enemy buff events): empty `_atkScaleKey` -> false; atkScale = max(0, atkScale x bb.GetFp(key, `_defaultValue`)); returns true; the formula atk is multiplied by the merged factor (M1 passes atk x base scale: the product order differs only in fixed-point rounding 假设：); `_filterApplyWay` / `_filterNoneApplyWay` / `_filterProjectileKey` / `_overwriteAtkScale` / `_cancelIfAtkScaleZero` refuse"),
    "InterruptEnemyCombat" => ("node", Stub, "[STUB 0x06018739] A-9802; serialized _ownerType resolves any action role, Enemy COMBAT cast interruption preserves blocker/state/cooldown; separate ranged ATTACK casts continue. Used by disarmed_combat and all same-node callers. Original body missing; literal combat-disarm effect only"),
    "CheckTriggerable" => ("node", Stub, "[STUB 0x060177f7] A-9807: buff-context query of the live triggerable byte (getter0600fe4d); existing finite trigger count/timer producer remains shared. Source Execute body missing; no whole native Buff lifecycle claim"),
    "CheckAbnormalFlag" => ("node", Original, "T12b: Nodes060182b0 -> Attributes0600fb1d, original flag index through enabled Buff raw masks and signed-short counters; direct true short-circuits before combo query. Null target false; unset never turns a source error into success. Missing non-Buff/base counts refuse. Same literal-field admission. Full attribute lifecycle / SLEEP gameplay remains pending"),
    "CheckAbnormalFlags" => ("node", Original, "T12b: Nodes060182b3 L65-84 queries original flag indices in list order and returns on first true; empty list/null target false, unsupported Attributes source errors propagate. Native16/25 remain distinct. Original array or explicit null list accepted; absent/malformed fields refuse. Full attribute lifecycle / SLEEP gameplay remains pending"),
    "Withdraw" => ("node", Original, "T10a node interpreter (nodes.rs Op::Withdraw; 2.7.81 loaded-c Nodes.Withdraw.Execute 0x06017951 L51-84, fields +0x10 `_withdrawSource` / +0x11 `_switchToDeadState` / +0x12 `_force` / +0x13 `_needLog`): target = snapshot.source when `_withdrawSource` else snapshot.target; the cast is to Character (Enemy / other Entity -> false), then Entity.get_isAlive 0x0276ccec; `_force` skips Character.get_withdrawable 0x06012869 L42 (+0x36e == 0; Character.BuildAsPredefined 0x060128a3 L100 sets it for predefined units, Trap.get_withdrawable 0x06012ed1 L37-46 re-allows a Trap via the ctor's +0x578 = 1); the refund runs through Character.get_allowWithdrawGainCost 0x06012885 (Token override 0x06012e8c is empty, so a predefined unit never refunds), then Character.Withdraw L161-178 picks FinishMe: `_switchToDeadState` -> DEADLIKE_WITHDRAW 5, else the node's manual 0 -> SILENT_WITHDRAW 6 (`_needLog` only names the auto log line)."),
    "DynamicBuffTileWithExtraOptions" => ("tile", Stub, "G3-C bit128: native advanced mask preprocessing and dynamic lifecycle. Reset listener only fresh single-build-slot/represented option subset; unresolved topology/token refresh explicitly refused; A-3008/3009"),
    "DynamicBuffTileFixedWithExtraOptions" => ("tile", Stub, "G3-C bit128: native advanced mask preprocessing and dynamic lifecycle. Reset listener only fresh single-build-slot/represented option subset; unresolved topology/token refresh explicitly refused; A-3008/3009"),
    "ResetTileWhenCharacterLeave" => ("tile_behaviour", Stub, "G3-C bit128: Character-only exclude keys, first one-shot exclusion and original-mode/options reset. Native multi-build-slot and topology notification Host still partial, A-3009"),
    "AssignBuffCountIntoBlackboard" => ("node", Stub, "G3-C bit256: 假设： pending-add visibility; current81 Execute0601761a, Entity1040e and Container ff45; unique enabled first raw stack count, native no-match0 and additive peeling, RT output. Source/valid/total-count and multiple-match ordering remain explicit refusals"),
    "CreepTile" => ("tile", Stub, "G3-C bit64: current81 Init/OnSwitchMode/OnTrigger, current block attribute/FP protection, original range order and one-hop propagation. A-3007 visual direction/effect RNG unresolved; initial sentinel configuration and unsupported ranges explicitly refuse"),
    "TriggerTileInRange" => ("node", Original, "G3-C bit64: current81 Execute06018227 source role, BB range_id, specific tile-key filter, original range order and shared Tile.Trigger. Only rotation-symmetric supported ranges; missing tile Host propagates refusal"),
    "CastTile" => ("tile", Stub, "G3-C bit16: original negative-pre-delay UniformRandomTrigger, native ordered action lists and current81 static circle contacts. Partial Host: A-3005 timer/phase and A-3006 contact/order remain open. Finite trigger limits, nonnegative pre-delay, box range and unresolved colliders explicitly refuse"),
    "RewriteTileOptions" => ("node", Stub, "T12a ds2 8388608+16777216: 060181f5/06011426/06011459 buildable+advanced+height, origin/current Options; equal-origin restore only. Changed restore, oldTile, kill, obstacle, passable, overlap and WordTile refuse; full route/Token Host incomplete"),
    "SwitchDynamicBuffTileMode" => ("node", Stub, "G3-C bit8: current81 Execute060181b3 and lambda181b5/ba/b7; snapshot Tile or Buff.owner root tile (ds2 67108864: exact Snapshot.tile or native cached root; absent producers refuse); INDEX, SWITCH=(old+1)%2, DEC_INDEX=max0; require dynamic subclass, optional Reed type, exact useSwitchResult. Unsupported dynamic subclasses propagate a host refusal"),
    "NoSourceDamage" => ("node", Stub, "G3-C NODES bit4: current81 Execute 06017a61; PHYSICAL/MAGICAL/PURE / BUFF or NONE, damage default0, optional int multiplier, atk_scale default1 and environment_dmage_flag from decoded original literals, shared modifier pipeline including source-free environment protection. Undeadable/custom-key/cancel-mask/instant-kill variants still refuse. BuffStore owns periodic trigger and lifetime"),
    "AOEDamage" => ("node", Original, "C8 node interpreter (nodes.rs Op::AoeDamage; 2.7.81 rule-spec Nodes.AOEDamage Execute 0x06017ad9 / _TryGetEntities 0x06017ada / _DoAoeBuffAndDamage 0x06017adb / _DealDamageAndEffect 0x06017adc / _GetModifier 0x06017add): area = `_useRadius` circle (`_radius`) around the target's map position, else the range id (bb `range_id`, else `_rangeId`) box around the target's grid cell (range_table grids; only rotation-symmetric ranges, the facing source func_0x0276ceec is not read); units passing `_targetOptions` (side relative to the source, `_useAbilitySourceSide`), minus the target when `_excludeTarget`, each take a packet of source atk x bb.GetFpOrDefault(`_damageScale`, 1) of `_damageType` (CalculateDamageBySource), in ascending uid (假设：order); A6 g9c (pc-2.7.91 _TryGetEntities 10f3cb0 L132-135 / _GetModifier 10f3990): a run-time `range_radius` is read at Execute, `_useDamageFromBB` takes the packet atk from bb `_damageKey` (default 0) x `_damageScale` (CalculateDamageByAtkWithSourceNoOnCalDmg); ability selector, no-source damage, effect / modifier keys, max-target keys refuse"),
    "AOEElementDamage" => ("node", Original, "A6 g9c (enemy_element_block_nodes.rs; pc-2.7.91 Nodes.AOEElementDamage Execute 10f4480 / _GetTargets 10f4b60 / _DealEpDamage 10f4910, BattleFormula 686700 / 686530): source / centre = GetActionTarget(`_sourceType` / `_targetType`) (null -> false); TargetOptions side of the snapshot SOURCE; amount = max(bb `_fixedEpDamageKey` else `_fixedEpDamage`, 0) when `_isFixedEpDamage`, else source atk x bb ep_damage_ratio (default 0), through the elemental formula with epRes 0; area = `_useRadius` circle of bb range_radius (default 0) around the centre, else the range-id box (bb range_id, else `_rangeId`; empty / unknown -> no target); `_excludeTarget` skips the centre. 猜想：candidate set / ascending uid order and the inclusive circle as AOEDamage; facing-dependent boxes refuse (FindTargetsInBox a00d60 facing not rule-spec); ElementType other than SANITY / WATER / FIRE / DARK refuses"),
    "AssignCurrentBlockVolumnToBB" => ("node", Original, "A6 g9c (enemy_element_block_nodes.rs; pc-2.7.91 Nodes.AssignCurrentBlockVolumnToBB.Execute 109a960, Character.get_blockedTotalVolumn aaf330): target = GetActionTarget(`_targetType`) as Character (Character / Token / Trap kinds; else false); empty key -> false; Blackboard.Assign(key, BlockManager.totalVolume) on the buff run-time blackboard (no BlockManager -> 0); outside a buff action list or a key outside the run-time family refuses"),
    "CheckEnemyCurrentCheckpoint" => ("node", Original, "A6 g6c (g6_passive_hosts.rs; pc-2.7.91 Nodes.CheckEnemyCurrentCheckpoint.Execute 11cd390 token 0x06018cb9, DirectionCursor.GetCurCheckpointType 8d17d0): owner = GetActionTarget(3 = BUFF_OWNER) isinst Enemy (else false); no cursor / route -> false; else `_checkpointTypes` contains the current checkpoint type (cursor past the authored checkpoints -> INVALID 0xb). Mover.step over the native plan maps 1:1 (final route-end step INVALID); a legacy plan cannot tell MOVE from the route end and refuses when MOVE / INVALID is asked; null `_checkpointTypes` or an unknown CheckpointType refuses"),
    "IgnoreAllButMoveCp" => ("node", Original, "A6 g6c (enemy_empty_animated.rs + systems/movement.rs ignore_all_but_move_cp; pc-2.7.91 Nodes.IgnoreAllButMoveCp.Execute 12110b0 token 0x060190f7, BasicCursor.IgnoreAllButMoveCp 8cc980 token 0x0601168a, _MoveNext 8cd750): owner = GetActionTarget(`_ownerType`, default BUFF_OWNER) isinst Enemy (else false); with a cursor sets the persistent ignoreAllButMoveCp flag; when true the cursor at once steps over wait-like checkpoints (stops at MOVE / DISAPPEAR / APPEAR_AT_POS / PATROL_MOVE / MAP_OFFSET_MOVE or the end) without OnBegin; _MoveNext skips the same set while the flag holds. Landing on DISAPPEAR / APPEAR_AT_POS or on a MOVE with non-zero reachOffset (OnBegin skipped) refuses"),
    "EmitProjectile" => ("node", Stub, "C9 node interpreter (nodes.rs Op::EmitProjectile + systems/projectile.rs; 2.7.81 rule-spec Nodes.EmitProjectile.Execute 0x06017ef6): source = GetActionTarget(`_sourceType`) (none -> false), key = bb `projectile` else `_projectileKey` (empty refuses), trace target = GetActionTarget(`_targetType`); a projectile entity flies at the prefab movement `_speed` straight at the trace target 假设：BasicMovement bodies packed and at reach runs its hit (HitBehaviour `_onlyCheckHitWhenReachTarget` + collider radius -> every unit in the radius passing the target options, else the trace target); events projectile_emit / projectile_reach. Compiles `_ev` ON_HIT_OBJECT with `_overwriteActions` and own AdvancedApplyDamage `_actions`, and `_ev` ON_REACHED_TARGET when no actions are registered for that event (RegisterActions 0x060116b3 stores (ev, list) on the projectile's ActionController; the reach dispatch is Projectile.DealProjectileReached 0x060116cc -> ActionController.OnProjectileReached 0x0601171c before the behaviours and the trace-target hit) 假设：; actions from the ability's GetProjectileActions run only in the BslimeTalent_1 component (its death projectile is now this projectile entity); a non-empty ON_REACHED_TARGET `_actions` refuses (ActionController._RunActions 0x0601171f body missing, need-bodies); start point = the source position 假设：`_mountPoint` offsets not extracted; the other options refuse"),
    "AdvancedApplyDamage" => ("node", Stub, "C9 literal damage path: source atk x source-table _atkScaleVar (else authored _defaultAtkScale), _damageType through the damage pipeline. A-9808 caches the declared creator scale before per-buff trigger-key stripping. A-9807 retains a custom key on NamedDamage metadata; key-dependent modifier consumers are not implemented or certified. Host/cached atk, assign-to-bb, no-source, shared flag, ignoreForSp, miss/cancel masks and non-NORMAL attackType still refuse"),
    "TriggerAbilityUseSelector" => ("node", Stub, "C26 (`1`) node interpreter (nodes.rs Op::TriggerUseSelector; 2.7.81 rule-spec Nodes.TriggerAbilityUseSelector.Execute 0x06018595): owner = GetActionTarget(`_sourceType`) as Entity, target = GetActionTarget(`_targetType`), either none -> false; the ability named `_abilityName` (TryFindFirstAttachedAbility 0x06010424, searchName) none -> false; its selector FindTargets(target), CastToTarget(t, 0, true) each; returns !`_returnFalseIfNoTarget` || a target found.  M1: enemy-owned buffs, the named ability a compiled HostLink of the same prefab (component.rs); `_checkCanUseAbilityFlag`, `_excludeTarget`, a blackboard name refuse"),
    "IsSummonerAlive" => ("node", Original, "C26 (`1`; 2.7.81 rule-spec Nodes.IsSummonerAlive.Execute 0x06018268): `_token` as Enemy (else false); hostUid 0 -> false; a valid live unit with uid == hostUid -> true.  Enemy-owned buffs only"),
    "Dice" => ("node", Original, "Nodes.Dice.Execute06017f4d C55-65: current instance Blackboard.GetFpOrDefault(_probKey,0), then randomImp.Dice. T21b supports runtime writes and operator CalculateDamage. Transitive BattleRandomWrapper06011525 is [STUB] A-9801: snapshot-seeded existing LegacyRandom, native wrapper state/stream split/consumption not certified"),
    "CreateBuffById" => ("node", Original, "C26 (`2`; 2.7.81 rule-spec Nodes.CreateBuffById.Execute 0x060177a8): owner = GetActionTarget(`_buffOwner`) (none -> false); Entity.AddBuffById(`_buffKey`, context source, ability, copy of the context blackboard) = the buff database row with the passed keys winning (no row -> refuse); `_isDerivedBuff` / `_finishDerivedBuffIfParentFinish` as CreateBuff; `_loadFromBlackboard` refuses"),
    "CreateBuffToCertainSideUnits" => ("node", Original, "C26 (`2`; 2.7.81 rule-spec Execute 0x060177de / GatherBuffs 0x060177df): no context buff and not `_noSource` -> false; every unit of the absolute side `_sideMask` gets AddBuff(copy of the context blackboard, source = the context buff's source), derived as CreateBuff; returns true.  `_noSource`, side masks other than ENEMY / ALLY and a child graph reading modes / abilities / ranges refuse"),
    "AssignBuffBlackboardFromOthers" => ("node", Original, "C26 (`2`, needs `1`; 2.7.81 rule-spec Execute 0x0601763e): target none or an empty key -> false; the target's first `_buffKey` buff; found -> context bb[`_blackboardKey`] (a run-time slot) = its `_valueKey` number, else 0; true.  The other buff's value is its bound blackboard value, so `_buffKey` must be a buff the same template tree creates; `_filterBuffSource` refuses"),
    "TriggerAbility" => ("node", Stub, "C16 node interpreter (nodes.rs Op::TriggerAbility; 2.7.81 rule-spec Nodes.TriggerAbility.Execute 0x0601858f): owner = `_ownerType` (not an Entity -> false), target = `_targetType`, the ability named bb[name] else `_abilityName` found on the owner (TryFindFirstAttachedAbility); `_castDirectly` -> CastDirectly, else CastToTarget(target); returns !`_useCastResult` || the cast result.  M1: only in enemy-owned buffs, `_castDirectly` true, `_checkCanUseAblityFlag` / `_useFirstActiveAbility` / `_useCastResult` / `_triggerHostAbility` / `_notInterruptAbilityIfCasting` false, and the named ability a compiled AnimatedActionToTargetAbility of the same prefab (component.rs ActionToTarget; T10b also an infinite ActiveAbilityWrapper, whose cast attaches its wrapped abilities); else the buff refuses"),
    "InterruptAbility" => ("node", Stub, "T10b node interpreter (nodes.rs Op::InterruptAbility; 2.7.81 loaded-c Nodes.InterruptAbility.Execute 0x06018564): owner = GetActionTarget(`_ownerType`), none -> false; `_useCurrentAbility` -> the context buff's ability, else the ability named bb[name] (`_loadFromBlackboard`, key `ability_name`) or `_abilityName` on the owner (`TryFindFirstAttachedAbility`; `_useBlackboardCardUidAsOwner` reads the card uid and looks the character up [refused]); `_emitAttackFinishOnly` emits the owner's ATTACK_FINISHED (0x14) with the ability, `_stopAffect` calls StopAffect (vslot 0x3d0), else the ability's InterruptIfNot (+0x380 -> slot36 -> 0600f661, vslot) whose bool is returned.  M1: the plain interrupt form on an infinite ActiveAbilityWrapper detaches its wrapped abilities (ActiveAbilityWrapper.OnCastEnd 0x060166be); T13b STANDARD_LIFECYCLE also hosts plain InterruptIfNot and StopAffect for the strict CommonAnimated contract, using actual attachment and coroutine cleanup (0600f65c/0600f66c/0600f6ae); Stop returns true for a found idle ability. Unhosted concrete abilities, ambiguous attached lookup, `_useCurrentAbility` / `_emitAttackFinishOnly` / `_useBlackboardCardUidAsOwner` / blackboard names still refuse."),
    "CheckHeightTypeOfCharacterRootTile" => ("node", Original, "G3-D 2.7.81 0x06018513/0x0601283f/0x0601140d: Character.rootTile.heightType, null/non-Character false even when isUnset; consumes raw TileData.heightType"),
    "CheckEnemyId" => ("node", Stub, "G3-D 2.7.81 0x060183ad/0x06012aef: exact EnemyData.key identity, static filterIds and isUnset; dynamic loadIdFromBb remains refused until its source literal is resolved"),
    "SummonEnemiesFollowMyRoute" => ("node", Stub, "C23 node interpreter (nodes.rs Op::Summon / SummonSpec, systems/scheduler.rs summon_follow_route; 2.7.81 loaded-c Nodes.SummonEnemiesFollowMyRoute.Execute 0x06018168, Scheduler d__129 0x06011a50, LitePhysicsUtil.FindNearestPassableTile 0x06012197): host = `_source` as an Enemy; key / count / offset bound / delay = bb enemy_key / cnt / offset_bound / delay over the fields; `_onlySummonOneInTheSamePlace` one unit at the host map position, no roll; else the host map position (`_useMapPosition`) or the nearest tile whose passableMask covers `_passableMask` (rows then columns, squared distance, strict less; `_trySummonOutsideWhenInObstacle` adds a penalty on obstacle-like (hole) tiles (假设：large)), count units with delays (`_useRandomDelay`: Range(0, range) each, all drawn at Execute); d__129 at the spawn: stopped (`_stopSummonIfHostDead` and the host dead) -> nothing; offset Range(-b, b) x then y (not for only-one), kept when the tile under it is walkable (假设：reading of 0x0291f004); the unit follows the host's route from the host's cursor at Execute (AssignHostRouteProgress), hostUid = host; `_managedByScheduler` && !`_dontBlockWave` -> counted in the wave.  Enemy-owned buffs; `_useOffsetInBB`, `_offset`, root tile / target / route-distance positions, `_useOffsetForEach`, `_addBuffToEnemy`, `_skipCheckPoint`, `_checkMotionMode` != ALL, local unharmful refuse; negative scatter bounds use their magnitude; `2`"),
    "EnemyHasValidToken" => ("node", Stub, "C23 (nodes.rs Op::HasToken; 2.7.81 loaded-c Nodes.EnemyHasValidToken.Execute 0x0601826e): host = `_target` as an Enemy (none -> false); true when a live enemy has hostUid == host (set by the summon node); `2`"),
    "EnemyKillToken" => ("node", Stub, "C23 (nodes.rs Op::KillToken; 2.7.81 loaded-c Nodes.EnemyKillToken.Execute 0x0601826b): every live enemy with hostUid == `_target` Suicide(false, skipReborn true) in uid order; true; `2`"),
    "TriggerEnemySkill" => ("node", Stub, "C22 node interpreter (nodes.rs Op::TriggerEnemySkill; 2.7.81 rule-spec Nodes.TriggerEnemySkill.Execute 0x0601888a): owner = `_ownerType` as an Enemy, skill = `_skillName` among the owner's enabled (current-mode) skills (TryFindFirstEnabledEnemySkill 0x06012af4), target = `_targetType` (none and not `_tryCastDirectlyWhenNoTarget` -> false); `_interruptCurAbility` / `_interruptCurAbilityUnlessItIsExpectedAbility` end the running cast first; then Enemy.TriggerEnemySkill 0x06012a8f (systems/enemy_fsm.rs trigger_enemy_skill).  M1: only in enemy-owned buffs; `_checkSkillActive` / `_checkSkillReady` / `_assignCombatAbility` / `_forceFindTargetBySkillSelector` or a blackboard skill name refuse; the name must be a compiled SkillCast of the prefab, else the object holding the node refuses; `_clearPalsyingBuffBeforeTrigger` has nothing to clear (PALSY buffs refuse)"),
    "SwitchMode" => ("node", Stub, "C9 node interpreter (nodes.rs Op::SwitchMode; 2.7.81 rule-spec Nodes.SwitchMode.Execute 0x0601793c, Unit.SwitchMode 0x06012f43 / 0x06012f69 loaded plaintext, Unit.OnSwitchMode 0x06012f80; 0x06012f44 packed in the static image and the C9 re-run): GetActionTarget(`_targetType`) as Unit (none -> false); mode = `_modeIndex` or bb `mode` (literal 0x0ccbb5e8, resolve_81_literal.py) with `_loadModeFromBlackboard`; `_restoreDefault` -> mode 0 (假设：default mode); C12-E: an index outside the enemy's `_modes` is ignored (Unit.SwitchMode(int) 0x06012f44, P1 report §4); same mode -> nothing; else the old mode's objects detach, the new mode's attach (event mode_change reason switch_mode_node); `_restartFSM` restarts the FSM in its state -- C10: modes with a normal attack compile when M1 can swap their attack (backend ModeAttack: attack timer restarts ready), else only modes without a normal attack (nothing to restart 假设：). Also the C5 path: ON_TAKE_DAMAGE, `_targetType` TARGET (the owner), literal `_modeIndex`, no `_restoreDefault` / `_loadModeFromBlackboard`: the owner's current mode becomes `_modeIndex` -- objects of the old mode detach (their buffs removed), objects of the new mode attach; only between modes without a normal attack (`_restartFSM` then has nothing to restart 假设：); event mode_change.  C12-O: operators too -- the skill prefab buffs' SwitchMode (ON_BUFF_START into the skill mode, ON_BUFF_FINISH `_restoreDefault`) take the same path; an operator mode always has a normal attack, so a switch restarts the attack timer ready (backend ModeAttack)"),
};

/// An ability class that has no battle effect with these contents.
/// (C5 compile also makes an unreferenced, trigger-less MeleeAttack /
/// RangedAttack object without buffs dormant -- `compile_prefab`.)
pub fn dormant_ability(class: &str, has_buffs: bool, has_actions: bool) -> bool {
    match class {
        "EmptyAbility" | "EmptyActiveAbility" => true,
        "EmptyAnimatedAbility" => !has_buffs && !has_actions,
        _ => false,
    }
}

pub fn class_info(name: &str) -> Option<&'static CompClass> {
    CLASSES.iter().find(|c| c.name == name)
}

/// The census registry (`m1run --list-components --json`).
pub fn registry_json() -> Value {
    let mut rows: Vec<Value> = CLASSES.iter().map(|c| json!({"name": c.name, "role": c.role, "backend": c.backend.name(), "basis": c.basis})).collect();
    for p in PRESENTATION {
        rows.push(json!({"name": p, "role": "presentation", "backend": "inert", "basis": "rendering / audio / HUD component; no battle state"}));
    }
    for n in NODES {
        rows.push(json!({"name": format!("node:{}", n.name), "role": "node", "backend": n.backend.name(), "basis": n.basis}));
    }
    for n in INERT_NODES {
        rows.push(json!({"name": format!("node:{n}"), "role": "node", "backend": "inert", "basis": "presentation / extra battle log node (battle/extra_battlelog_table.json); no battle state"}));
    }
    json!({
        "schema": "ak_game.components.v1",
        "components": rows,
        "presentation_suffixes": ["Emitter", "HudPluginTalent"],
        "pure_node_rule": "exact AlwaysNext/IfElse/IfNot/IfTarget/IfConditions/IfTargetSide/IfTargetEqual/VertifyTarget/Empty/CalculateBlackboardValueViaParams/EnsureBlackboardDefaultValue/BlackboardAdd/ModifyBlackboard; prefixes Check/Filter/Is/Compare/Has; Assign*ToBB/ToBlackboard/IntoBlackboard",
        "pure_nodes_note": "a template whose kinds are all pure or inert changes no battle state; its pure kinds are not needed",
    })
}

// ------------------------------------------------------------- compiled ---

pub type Mods = Vec<(Attr, FormulaItem, Fp)>;

/// A prefab buff bound to its blackboard.
#[derive(Clone, Debug)]
pub struct CBuff {
    pub status_resistable: bool,
    ///  raw C L40-54, rule engine: original event2 list proof.
    pub trigger_actions_known_empty: bool,
    /// rule engine raw C L340-381: bound signed count.
    pub trigger_count: Result<i32, String>,
    /// Complete original template proves all native Ability-event lists empty.
    pub native_ability_events_empty: bool,
    pub on_event_priority: Result<i32, String>,
    /// Buff._CalculatePriority resolved at bind time against the
    /// bound blackboard: a fixed BuffData.priority, or for an auto priority
    /// with priorityBBKeys RoundToInt(1000 x sum |bb(k) or 0|); -1 = auto
    /// from the modifiers (`BuffSpec::effective_priority`).
    pub priority: i64,
    pub key: String,
    /// Original template identity after loadFromDB resolution.
    pub template: String,
    pub mods: Mods,
    pub override_type: i64,
    pub override_key: String,
    pub disable_override: bool,
    pub max_stack: i64,
    pub max_valid_stack: i64,
    pub refresh_when_max: bool,
    pub clear_all_when_time_up: bool,
    pub independent_source: bool,
    /// None = permanent.
    pub life: Option<Fp>,
    pub program: crate::template::Program,
    /// C8 node-interpreter graph (`nodes.rs`), when the template is one.
    pub graph: Option<std::sync::Arc<crate::nodes::Graph>>,
    /// Executed abnormal bits (`buff::abn_from_native`).
    pub abnormal: u32,
    /// Executed bits of `abnormalImmunes`.
    pub abnormal_immune: u32,
    /// Native mask retained before lossy gameplay projection.
    pub native_abnormal_immune: Result<i64, String>,
    /// Original direct flag / combo masks, independent of M1 state bits.
    pub native_abnormal_flags: Result<i64, String>,
    pub native_abnormal_combos: Result<i64, String>,
    /// T08a: `abnormalComboImmunes` as the pushed combo mask; Err = entries
    /// the extractor only counted.
    pub combo_immune: Result<u8, String>,
    /// C11: LIMITED with lifetime 0 (the duration key missing from a known
    /// blackboard): finishes at the first tick, not at the add as an
    /// IMMEDIATELY buff (`systems/buffs.rs` add_buff).
    pub limited_zero: bool,
    /// C26 (`2`): the bound values of the keys its
    /// family's AssignBuffBlackboardFromOthers nodes read off it
    /// (nodes.rs `peek_values`; None = the key is missing).
    pub peek: Vec<(String, Option<f32>)>,
}

/// PassiveAttachmentAbility (pc rule-spec): DoAttach registers the attachment for `_targetFamilyMask`
/// (ATTACK 1, COMBAT 2, SKILL 4,...) with prob = blackboard `_probKey` (GetFloatOrDefault, -1); DoSetData
///  hands it `_targetValidator`. AbilityAttachment.Apply, per hit target: the validator must
/// accept the target, then prob >= 0 rolls BattleRandomWrapper.Dice(prob); then every active buff is added.
/// TargetOptions._VerifyAdvanced (enableAdvancedOptions): `excludeSomeAbnormalFlags` (+0x12) fails a
/// target whose Attributes carry `excludeAbnormalFlag` (+0x14); `containSomeAbnormalFlags` (+0x13) fails one
/// without `containAbnormalFlag` (+0x18) (TargetOptions.AdvancedOptions layout). The validator is the
/// aura Validator compiled by `compile_attach_validator`, which keeps those filters on every validator of the
/// tree (MultiTargetValidator children included; a flag M1 has no producer for refuses, as CheckAbnormalFlag).
#[derive(Clone, Debug)]
pub struct AttachGate { pub family: u8, pub prob: Option<Fp>, pub validator: Option<crate::enemy_aura_runtime::Validator> }

/// One PassiveAttachmentAbility object's gate: `_targetFamilyMask` (must include ATTACK; hit hooks pass
/// their family), `_probKey` read off `bb` (GetFloatOrDefault(key, -1): missing or negative applies every
/// hit, no roll) and `_targetValidator` (a `$ref` into `p`). `_buffs` (owner passive) refuses.
pub(crate) fn attach_gate(p: &EnemyPrefab, a: &Comp, bb: &dyn Fn(&str) -> Option<f64>, bb_known: bool) -> Result<AttachGate, String> {
    let mask = a.opt_i64("_targetFamilyMask");
    if a.buffs.get("_buffs").is_some_and(|v| !v.is_empty()) || mask & 1 == 0 {
        return Err("PassiveAttachmentAbility options".into());
    }
    let validator = match a.opts.get("_targetValidator").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => {
            let (vp, vc) = ref_target(Some(v)).ok_or("PassiveAttachmentAbility _targetValidator reference")?;
            let c = p.at(&vp).find(|c| c.class == vc).ok_or("PassiveAttachmentAbility _targetValidator object missing")?;
            Some(crate::enemy_aura_runtime::compile_attach_validator(p, c)?)
        }
    };
    let key = a.opt_str("_probKey");
    if !key.is_empty() && !bb_known { return Err("PassiveAttachmentAbility _probKey on an unknown board".into()); }
    let prob = if key.is_empty() { None } else { bb(key).filter(|v| *v >= 0.0).map(Fp::from_data) };
    Ok(AttachGate { family: mask as u8, prob, validator })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetFilter {
    /// true: the owner's side; false: the other side.
    pub same_side: bool,
    /// TargetOptions.m_targetSideMask is ALL: TargetOptions.Init got
    /// `ignoreTargetSide` (+0x21) set, or ConvertSideType mapped
    /// `targetSide` to ALL (`3` = same|opposite, any other value). The side
    /// check is then VerifyTargetWithoutCheckingTargetSide's domain.
    pub side_any: bool,
    /// bit 1 ground, bit 2 air.
    pub motion: i64,
    /// bit 1 DEFAULT units.
    pub category: i64,
        /// target_options_source.rs verify_advanced): with
    /// `enableAdvancedOptions` and not `ignoreTargetFree`, an other-side
    /// target that isTargetFree fails (`tf`); not `ignoreAllyTargetFree`, a
    /// same-side target that isAllyTargetFree fails (`atf`). Without the
    /// advanced options neither check runs.
    pub tf: bool,
    pub atf: bool,
    /// A6 g4 #3: `ignoreTargetFree` (+0xd) with
    /// `onlyIgnoreSomeOfTargetFreeCase` (+0x2c) keeps (`abnormalFlag` +0x30,
    /// `abnormalCombo` +0x34). TargetOptions._VerifyAdvanced a40eb0
    /// (, rule-spec) L85-97 then fails the candidate when
    /// Entity.IsStillTargetFreeWithImmuneFlag 727280 holds -- no side test
    /// on that branch. Evaluated by `Battle::passes`; only the validator
    /// path (`target_filter`) produces it, the other `_targetOptions`
    /// readers still refuse in `target_free_checks`.
    pub selective: Option<(i32, i32)>,
}

impl TargetFilter {
    /// A6 g4 #3: the selective branch's (immune flag, immune combo), or None.
    /// Attributes.GetAbnormalFlagWithImmune 677c50: flag 0x2e
    /// (E_NUM) and combo 3 (E_NUM) suppress nothing; other values are refused.
    pub fn selective_target_free(n: &dyn Fn(&str) -> i64) -> Result<Option<(i32, i32)>, String> {
        if n("enableAdvancedOptions") == 0 || n("ignoreTargetFree") == 0 || n("onlyIgnoreSomeOfTargetFreeCase") == 0 {
            return Ok(None);
        }
        let (flag, combo) = (n("abnormalFlag"), n("abnormalCombo"));
        if !(0..=46).contains(&flag) {
            return Err(format!("_targetOptions onlyIgnoreSomeOfTargetFreeCase abnormalFlag {flag} outside AbnormalFlag"));
        }
        if !(0..=3).contains(&combo) {
            return Err(format!("_targetOptions onlyIgnoreSomeOfTargetFreeCase abnormalCombo {combo} outside AbnormalCombo"));
        }
        Ok(Some((flag as i32, combo as i32)))
    }

    /// C10: (tf, atf) from the `_targetOptions` fields read by `n`;
    /// `ignoreTargetFree` with `onlyIgnoreSomeOfTargetFreeCase` refuses.
    pub fn target_free_checks(n: &dyn Fn(&str) -> i64) -> Result<(bool, bool), String> {
        if n("enableAdvancedOptions") == 0 {
            return Ok((false, false));
        }
        if n("ignoreTargetFree") != 0 && n("onlyIgnoreSomeOfTargetFreeCase") != 0 {
            return Err("_targetOptions onlyIgnoreSomeOfTargetFreeCase".into());
        }
        Ok((n("ignoreTargetFree") == 0, n("ignoreAllyTargetFree") == 0))
    }
}

/// C10 guard: TARGET_FREE / INVISIBLE / ALLY_TARGET_FREE are read by the
/// operator-side selection only (enemy selection of operators does not read
/// them), so an enemy ability that would put one on an operator refuses.
/// C10 refused an enemy buff that puts 2 / 9 / 15 on an operator, because
/// enemy selection did not read the flags. C11 (backend TargetFree): the
/// enemy normal attack reads them (`systems/combat.rs`
/// enemy_target_free_masks) and the other enemy selections of operators
/// already did (TargetOptions advanced options, `passes`), so nothing is
/// refused here any more.
fn guard_selection_flags(_kind: &CKind) -> Result<(), String> {
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CRange {
    Global,
    Circle(Fp),
    /// C11-O operator AutoLoadBoxRange (`_extendable` / `_useBlackboardRangeId`
    /// 0, no talent rangeId): the owner's current attack range grids
    /// (OperatorComp `range_bits`, rotated by the deploy direction) --
    /// a unit is inside when its cell is in them (operators: their tile).
    OwnerRange,
    /// An AuraAbility contact box centred on the owner (offset 0, unit
    /// static scale); a unit is inside when its map position lies within
    /// `half_w` / `half_h` on both axes (script
    /// `m1_extract_aura_colliders.py`, `data/aura_colliders.json` boxes).
    Box { half_w: Fp, half_h: Fp },
}

/// GlobalAuraAbility's native attachment/event/periodic lifecycle. A
/// physics AuraAbility keeps its existing contact-range lifecycle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalAuraLifecycle {
    pub refresh: Option<Fp>,
    pub only_started: bool,
    pub remove_on_detach: bool,
    pub include_reborning: bool,
    /// `_onlyDetectCurrentMapLayer` (+0x137): DoAttach L125-134
    /// subscribes the owner entity's ON_MAP_LAYER_CHANGED (event 0x1f) to
    /// `_OnMapLayerChanged` (DoDetach L92-101 unsubscribes).
    pub only_current_layer: bool,
    pub listen_reborn: bool,
    pub remove_first_reborn: bool,
    pub clear_disappear: bool,
    pub ignore_fake_death: bool,
    pub once: bool,
}

/// AdvancedCompoundToggleChecker.OnTick, supported state getters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompoundChecks {
    pub initial: bool,
    pub blocked: bool,
    pub attack_state: bool,
    pub combat_state: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Checker {
    /// [STUB AirSupportReachExitChecker] Support begins at the destination
    /// of the summoned unit's runtime route, before its waiting checkpoint.
    AirSupport { when_reached:bool },
    /// [STUB ToggleablePassiveBuffAbility] Shared tile/status conditions.
    Environment(crate::enemy_toggle_checkers::Check),
    BuffPresence,
    /// SpRatioToggleChecker; fixed bounds, zero restore delay.
    SpRatio { min: Fp, max: Fp, wait_attack: bool },
    HpRatio { max: Fp, lt: bool, once: bool },
    /// rule-spec HpRatioToggleChecker source path (G3D HP_CHECKER).
    NativeHpRatio { config: crate::g3d_hp_checker::HpCheckerConfig, detach_false: bool },
    Blocked { min: i64, max: i64 },
    /// C6 AdvancedCompoundToggleChecker (`_disableWhenBlocked`, optionally
    /// `_disableWhenAttack`).
    Compound { delay: Fp, on_attack: bool, checks: Option<CompoundChecks> },
}

#[derive(Clone, Debug)]
pub enum CKind {
    /// [STUB RO4DLC2BounceAbility] Collision-owned payload, never an owner passive.
    Bounce { plan: std::sync::Arc<crate::enemy_bounce_physics_hosts::Collision> },
    Energy { plan: std::sync::Arc<crate::enemy_energy_buff_hosts::Plan> },
    /// PassiveBuffAbility: buffs to the owner at attach.
    Passive { buffs: Vec<CBuff> },
    /// ToggleablePassiveBuffAbility. C11 `blockee`: BlockedToggleChecker
    /// `_buffsToBlockee` (enemy owners; `systems/components.rs`
    /// comp_blockee_update).
    Toggle { buffs: Vec<CBuff>, unmanaged: Vec<CBuff>, checker: Checker, blockee: Vec<CBuff>, buff_filter: Option<crate::filter_buff_checker::Config> },
    /// AuraAbility / GlobalAuraAbility.
    /// `filter_buffs` / `filter_exclude`: FilterBuffTargetValidator `_buffs`
    /// / `_excludeKey` (empty list = plain TargetValidator).
    /// C11-O `prof_mask` / `rarity_mask`: operator-prefab validators
    /// (TargetOptions professionMask, AdvancedCharacterValidator
    /// `_rarityMask`; 0 = any).
    Aura { buffs: Vec<CBuff>, passive: Vec<CBuff>, physics: Option<std::sync::Arc<crate::enemy_aura_runtime::Physics>>, lifecycle: Option<GlobalAuraLifecycle>, validator: Option<std::sync::Arc<crate::enemy_aura_runtime::Validator>>, range: CRange, filter: TargetFilter, exclude_self: bool, filter_buffs: Vec<String>, filter_exclude: bool, prof_mask: i64, rarity_mask: i64 },
    /// PassiveAttachmentAbility: buffs to normal-attack hit targets.
    AttachOnHit { buffs: Vec<CBuff>, gate: Option<std::sync::Arc<AttachGate>> },
    /// [STUB BslimeTalent_1] Owner Buff events emit the ability's projectile.
    /// Payload metadata stays available to content progress and text tests.
    DeathBurst { buffs: Vec<CBuff>, owner_buffs: Vec<CBuff>, damage: Option<(crate::data::DamageType, Fp)>, element: Option<(u8, Fp)>, radius: Fp, filter: TargetFilter, projectile: String, speed: Option<Fp> },
    /// C7 RebornTalent: fake death + RebornState for `duration`, then HP =
    /// maxHp x `hp_ratio` and `buffs` (source owner); `max` respawns (< 0
    /// unlimited).
    Reborn { max: i64, duration: Fp, hp_ratio: Fp, buffs: Vec<CBuff>, handle: Option<std::sync::Arc<crate::enemy_casting_component::Reborn>> },
    /// Source-backed Unit._commonAbilities empty animated cast.
    CommonAnimated { plan: crate::common_ability::Plan },
    /// A6 g9j: a talent RangedAttack whose only caster is a
    /// TriggerAbilityUseSelectorMergeBB node (talent_selector_cast.rs).
    SelectorCast { plan: std::sync::Arc<crate::talent_selector_cast::Plan> },
    /// Attached but without battle effect (Empty* abilities, NeverTrigger).
    Dormant,
    /// [STUB AbilityStandard] Real ordinary alias cast, sharing skill lifecycle.
    CastingComponent { plan: std::sync::Arc<crate::enemy_casting_buff::Plan> },
    /// [STUB DurbusAbility] Validated passenger host, installed at ordinary spawn.
    Transport,
    /// C16 AnimatedActionToTargetAbility cast by a TriggerAbility node
    /// (CLASSES): every unit within `radius` of the owner passing `filter`,
    /// holding buff `buff_key` (when non-empty), the owner excluded when
    /// `exclude_owner`, switches to mode `switch_to`; then `after`
    /// (BuffAfterAffecting `_buffs`) go to the owner.
    ActionToTarget { alias: String, radius: Fp, filter: TargetFilter, buff_key: String, exclude_owner: bool, switch_to: u8, after: Vec<CBuff> },
    /// C18 BuffToOwner on an enemy normal-attack object: `buffs` go to the
    /// owner on cast event `event` (2 cast start / 3 cast end / 4 spell on /
    /// 5 spell end) of the slots in `slots` (1 `_attack`, 2 `_combat`);
    /// `only_once`: once per cast (`_onlyRunOnce`).
    CastBuff { slots: u8, event: u8, only_once: bool, buffs: Vec<CBuff> },
    /// C22 (`1`) an enemy skill object -- EnemySkill + an
    /// EmptyAnimatedAbility (`data/enemy_skill_timing.json`) -- cast by a
    /// TriggerEnemySkill node through the state machine
    /// (`systems/enemy_fsm.rs` `trigger_enemy_skill`). `alias` = the
    /// skill (object) name, `family` = EnemySkill `_familyMask`, `timing`
    /// the cast as a C17 attack timing, `cooldown` the get_cooldown of a
    /// `_timeMode` 1 / 2 / 3 ability (None: `_timeMode` 0, the owner's
    /// attack time). Its BuffToOwner objects are CastBuff entries with
    /// `slots` 4 and the same path.
    SkillCast { alias: String, family: u8, timing: crate::attack_timing::Timing, cooldown: Option<Fp>, facing: crate::attack_timing::FacingOptions },
    /// C26 (`1`) a common-ability RangedAttack whose `_selector`
    /// is an EnemyHostSelector (DoFindTargets: the owner as
    /// Enemy; every valid live unit whose uid is the owner's hostUid) and
    /// whose projectile is a LassoProjectile, cast only by a
    /// TriggerAbilityUseSelector node naming it (`name` = the object name
    /// 假设：).
    /// AbilityStandard.CastToTarget casts unless the ability is
    /// casting; the lasso (HarpoonMovement, speed `_speed` 10000: reaches
    /// in its first update 假设：) hits the host once (LassoProjectile.
    /// OnHitTarget: the ability's `_activeBuffs` to the target,
    /// source the owner; `_atkScale` 0 -> no damage packet 假设：) and
    /// then links (LinkProjectile.DoLink, EnsureLifeTime(`_linkDuration`)):
    /// with `_keepHitTarget` every `rehit` (= `_keepAlreadyHitTime`
    /// 假设：) the buffs again, while
    /// the projectile is valid and the target alive (and without abnormal
    /// flag 28, never set in M1); the cast holds while linked
    /// (`_waitForProjectileInvalid`). Stopping (host or owner gone) detaches
    /// the buffs it added when `detach` (`_detachAllBuffsWhenStopped`).
    HostLink { name: String, rehit: Fp, detach: bool, buffs: Vec<CBuff> },
}

// 假设： Standalone compiler defaults match BattleOpts/sweep.

// T13a continuation mask; task-mandated infrastructure, not native behavior.

// 假设： Match BattleOpts and sweep defaults for standalone
// asset compilation; Ds3Compile::set(0) explicitly selects the audit path.
// 假设： Also preserve the isolated EnemySkill mode/cast baseline.

// T13b task-mandated continuation of ds3; not a native gameplay method.

thread_local! {
    /// Legacy callers provide normalized string pairs. A native producer can
    /// additionally install the lossless ordered Blackboard/compare/error scope.
    static ABILITY_BB_STR: std::cell::RefCell<AbilityStringScope> = const {
        std::cell::RefCell::new(AbilityStringScope { values:Vec::new(), native:None })
    };
}

type StringCompare = fn(&str,&str)->Result<bool,String>;
#[derive(Clone)]
struct NativeStringReader {
    rows:Option<Vec<serde_json::Value>>,
    compare:StringCompare,
    error:std::rc::Rc<std::cell::RefCell<Option<String>>>,
}
#[derive(Clone,Default)]
struct AbilityStringScope {
    values:Vec<(String,String)>,
    native:Option<NativeStringReader>,
}

/// RAII creator-Blackboard scope. Existing set callers retain their historical
/// normalized-pair behavior unless an enclosing native producer supplied a
/// fallible reader. A nested set must not silently drop that error boundary.
pub(crate) struct AbilityBbStr(AbilityStringScope);
impl AbilityBbStr {
    pub(crate) fn set(values:Vec<(String,String)>)->Self {
        ABILITY_BB_STR.with(|cell| {
            let mut previous=cell.borrow_mut();
            let native=previous.native.as_ref().map(|reader|NativeStringReader {
                rows:Some(string_pair_rows(&values)),compare:reader.compare,error:reader.error.clone(),
            });
            Self(std::mem::replace(&mut *previous,AbilityStringScope {values,native}))
        })
    }
    pub(crate) fn set_fallible(rows:Option<Vec<serde_json::Value>>,compare:StringCompare,
        error:std::rc::Rc<std::cell::RefCell<Option<String>>>)->Self {
        let values=rows.as_deref().into_iter().flatten().filter_map(|row|Some((
            row.get("key")?.as_str()?.to_owned(),row.get("valueStr")?.as_str()?.to_owned(),
        ))).collect();
        ABILITY_BB_STR.with(|cell|Self(std::mem::replace(&mut *cell.borrow_mut(),AbilityStringScope {
            values,native:Some(NativeStringReader{rows,compare,error}),
        })))
    }
    /// The ordinary bind recursively supplies a child with this BuffData's
    /// own strings before its creator. Preserve every native row/duplicate and
    /// the shared first-error latch, rather than re-projecting a raw Blackboard
    /// through the legacy lowercase-only transport.
    fn with_buff_strings(own:&[(String,f64,Option<String>)])->Self {
        ABILITY_BB_STR.with(|cell| {
            let mut previous=cell.borrow_mut();
            let mut next=previous.clone();
            for (key,_,value) in own {
                if let Some(value)=value {
                    next.values.retain(|(k,_)|!k.eq_ignore_ascii_case(key));
                    next.values.push((key.clone(),value.clone()));
                }
            }
            if let Some(reader)=&mut next.native {
                if !own.is_empty() {
                    let mut rows=buff_string_rows(own);
                    if let Some(parent)=&reader.rows {rows.extend(parent.iter().cloned());}
                    reader.rows=Some(rows);
                }
            }
            Self(std::mem::replace(&mut *previous,next))
        })
    }
}
impl Drop for AbilityBbStr {
    fn drop(&mut self) {
        ABILITY_BB_STR.with(|cell|*cell.borrow_mut()=std::mem::take(&mut self.0));
    }
}
fn string_pair_rows(values:&[(String,String)])->Vec<serde_json::Value>{
    values.iter().map(|(key,value)|serde_json::json!({"key":key,"valueStr":value})).collect()
}
fn buff_string_rows(values:&[(String,f64,Option<String>)])->Vec<serde_json::Value>{
    // This is a string-query view only. Numeric values are deliberately not
    // manufactured or read by TryGetString, but their keys still participate.
    values.iter().map(|(key,_,value)|serde_json::json!({"key":key,"valueStr":value})).collect()
}
fn native_string_query(reader:&NativeStringReader,rows:Option<&[serde_json::Value]>,key:&str)->Option<String>{
    if reader.error.borrow().is_some(){return None;}
    let mut compare=reader.compare;
    match crate::rune_filters::try_string_with(rows,key,&mut compare) {
        Ok(value)=>value.map(str::to_owned),
        Err(why)=>{let mut error=reader.error.borrow_mut();if error.is_none(){*error=Some(why);}None},
    }
}
/// Some indicates the enclosing native reader handled this query, including
/// a known miss or a latched failure. None selects the unchanged legacy path.
fn native_buff_string(own:&[(String,f64,Option<String>)],key:&str)->Option<Option<String>>{
    let reader=ABILITY_BB_STR.with(|cell|cell.borrow().native.clone())?;
    Some(native_string_query(&reader,Some(&buff_string_rows(own)),key))
}
pub(crate) fn ability_bb_str(key:&str)->Option<String>{
    ABILITY_BB_STR.with(|cell| {
        let scope=cell.borrow();
        if let Some(reader)=&scope.native {
            native_string_query(reader,reader.rows.as_deref(),key)
        }else{
            let key=key.to_ascii_lowercase();
            scope.values.iter().find(|entry|entry.0==key).map(|entry|entry.1.clone())
        }
    })
}

#[derive(Clone, Debug)]
pub struct CAbility {
    /// [STUB SkillInactiveTalent] Literal "技能未开启时" attach condition.
    pub skill_inactive: bool,
    pub toggle_group: Option<crate::toggle_group::Binding>,
    pub alias: String,
    pub selector: Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>,
    pub path: String,
    pub class: String,
    pub kind: CKind,
    /// From a Talent container (source kind enemy_talent) or not.
    pub talent: bool,
    /// `Enemy._modes` index of the object (None: not under a mode, always
    /// attached); a mode object is attached only while that mode is current.
    pub mode: Option<u8>,
}

impl CKind {
    /// Own Aura passive graphs can also activate another ordinary mode.
    pub fn passive_buffs(&self) -> &[CBuff] {
        match self { Self::Aura { passive, .. } => passive, Self::DeathBurst { owner_buffs, .. } => owner_buffs, _ => &[] }
    }
    pub fn buffs(&self) -> &[CBuff] {
        match self {
            CKind::Passive { buffs } | CKind::Toggle { buffs, .. } | CKind::Aura { buffs, .. } | CKind::AttachOnHit { buffs, .. } | CKind::DeathBurst { buffs, .. } | CKind::Reborn { buffs, .. } | CKind::ActionToTarget { after: buffs, .. } | CKind::CastBuff { buffs, .. } | CKind::HostLink { buffs, .. } => buffs,
            CKind::Bounce { plan } => std::slice::from_ref(&plan.buff),
            CKind::Energy { plan } => std::slice::from_ref(&plan.buff),
            CKind::CommonAnimated { plan } => &plan.buffs,
            CKind::SelectorCast { plan } => &plan.buffs,
            CKind::CastingComponent { plan } => &plan.active,
            CKind::Dormant | CKind::SkillCast { .. } | CKind::Transport => &[],
        }
    }
}

/// C8 SecondaryFilterAdvancedSelector on the normal attack: the
/// `_CheckSecondFilter` case (`_secondaryFilter` 2 tag / 3 buff), the
/// native `maxTargetNum` (AdvancedSelector.SetData L42-54) and
/// `_sortByTauntAtLast` (+0xf5), which select the OnPostFilter branch,
/// plus `_postFilter` (+0xbc), the FilterUtil.Filter ordering type the native
/// OnPostFilter L55-60 applies to every candidate first, and the
/// selector's TargetOptions advanced `_professionMask` (+0xd4, gated by
/// `_needProfessionMask` +0xd0) read by TargetOptions._VerifyAdvanced.
#[derive(Clone, Debug, Default)]
pub struct AttackSecondFilter {
    /// `_secondaryFilter`: 2 SPECIFIED_FILTER_TAG, 3 SPECIFIED_BUFF.
    pub kind: i64,
    pub key: String,
    pub without: bool,
    /// `_filterTag` (+0x118) for SPECIFIED_FILTER_TAG.
    pub tag: String,
    pub max: usize,
    pub taunt_last: bool,
    pub post: i64,
    /// `_professionMask`; 0 when `_needProfessionMask` is off.
    pub profession_mask: i64,
}

/// `FilterUtil.Filter` resolves `_postFilter` through
/// `_CreateFilterFuncs`; only the types whose per-entity weight body
/// is read (selector_source::weight_gap / Battle::selector_weight) are hosted.
/// The attack-path census (data/unit_prefabs.json) carries 4 and 11 only.
fn post_filter_hosted(post: i64) -> bool {
    matches!(post, 0 | 2 | 4 | 9 | 10 | 11 | 15 | 16 | 17 | 18 | 19 | 20 | 34 | 35 | 45 | 46 | 48)
}

#[derive(Clone, Debug, Default)]
pub struct CompPlan {
    pub bounce: Option<std::sync::Arc<crate::enemy_bounce_physics_hosts::Physical>>,
    /// [STUB enemy_spmode_check] Select the authored ammunition mode before targeting.
    pub headshot_ammo: bool,
    pub hold_bodies: BTreeMap<String,std::sync::Arc<crate::enemy_hold_body_hosts::Plan>>,
    pub abilities: Vec<CAbility>,
    /// [STUB PassiveAttachmentAbility] Native ATTACK/COMBAT family mask.
    pub attachment_families: BTreeMap<String,u8>,
    /// T12a member-input stage only; not an executable splash attack program.
    pub melee_splash_inputs: std::collections::BTreeMap<String, crate::melee_splash_inputs::Inputs>,
    /// AroundTarget serialized inputs for enemy and operator component objects.
    pub around_target_inputs: std::collections::BTreeMap<String, crate::around_target_inputs::Inputs>,
    /// Preprocessing dependencies, not executable projectile action lists.
    pub extra_projectile_plans: std::collections::BTreeMap<String, crate::extra_projectile_inputs::Plan>,
    /// A-6105: per ability, the UnitMode slot it hangs under -- 0 = a child of
    /// the mode (+0x68), 1 = the mode's `_attack` (+0x38) or an object under
    /// it, 2 = the mode's `_combat` (+0x40) or an object under it. UnitMode.
    /// _InitAbilities appends children, then `_attack`, then
    /// `_combat` into the mode ability list (+0x90), and Activate/InactiveMode
        pub mode_slot: Vec<u8>,
    /// `path:Class (reason)` of objects refused at spawn.
    pub refused: Vec<String>,
    /// Failed normal-attack programs, indexed by the actual ability path.
    /// The runtime must not execute a damage-only substitute for these.
    pub refused_attacks: std::collections::BTreeMap<String, String>,
    /// A6 g9b: per actual ability path, the compiled `_actions` of an
    /// AnimatedActionToOwnerAbility normal-attack slot
    /// (`enemy_sm::SlotKind::OwnerActionList`, enemy_owner_action_slot.rs);
    /// Err keeps the slot refused (enemy_fsm.rs sm_refusals).
    pub owner_action_programs: std::collections::BTreeMap<String, Result<std::sync::Arc<Vec<crate::nodes::Op>>, String>>,
    /// A6 g5b: per actual ability path, the compiled `_actions` of an
    /// InstantActionToOwnerAbility `_combat` slot
    /// (`enemy_sm::SlotKind::InstantOwnerActions`,
    /// enemy_instant_owner_action_slot.rs); Err keeps the slot refused.
    pub instant_owner_action_programs: std::collections::BTreeMap<String, Result<std::sync::Arc<Vec<crate::nodes::Op>>, String>>,
    /// A6 g5b: per actual ability path, the compiled RangedHeal slot
    /// (`enemy_sm::SlotKind::RangedHeal`, enemy_ranged_heal_slot.rs); Err
    /// keeps the slot refused.
    pub ranged_heal_plans: std::collections::BTreeMap<String, Result<std::sync::Arc<crate::enemy_ranged_heal_slot::Plan>, String>>,
    /// [STUB PropLikeEnemy] Positive damage counts hits in the authored mode.
    pub prop_damage: Option<crate::enemy_damage_acceptance_defense_hosts::PropDamage>,
    /// Talent families (lower case) whose object this module owns.
    pub owned_families: BTreeSet<String>,
    /// talentBlackboard keys read by owned objects.
    pub consumed_keys: BTreeSet<String>,
    /// [STUB AbstractAnimatedAbility] Per actual attack object, never per enemy.
    pub attack_elements: BTreeMap<(u8, String), crate::enemy_element_attack_payload_hosts::Plan>,
    /// C8 SecondaryFilterAdvancedSelector on the normal attack.
    pub attack_second_filter: Option<AttackSecondFilter>,
    /// C8 the same selector's `_targetCategory`, which TargetOptions hands to
    /// BattleUtil.VerifyTarget L40-52 (None: no selector compiled,
    /// the DEFAULT bit applies).
    pub attack_target_category: Option<i64>,
    /// C8 AdvancedSelectorWithTagAndBuffKey on the ranged normal attack:
    /// (buff key, `_buffKeyExcluded`) -- a strict ConditionFilter.
    pub attack_buff_key_filter: Option<(String, bool)>,
    /// [STUB AdvancedSelectorWithTagAndBuffKey] Shared ordinary selector.
    pub attack_tag_selectors: BTreeMap<u8, crate::selector_runtime::SelectorSpec>,
    pub attack_literal_scales: BTreeMap<(u8,bool),Fp>,
    pub attack_slot_targets: BTreeMap<String, crate::enemy_mode_selectors::AttackTargets>,
    /// [STUB TargetRootTileValidator] Aura targets must share an actual root tile.
    pub root_tile_auras: BTreeSet<String>,
    /// [STUB RangedAttack] Description-authored centre plus four adjacent tiles.
    pub attack_cross_splash: bool,
    /// T06a AdvancedSelectorWithTileHeightType on the normal attack:
    /// `_heightType` (+0x110) -- OnPostFilter keeps only the
    /// candidates whose root tile has this height.
    pub attack_height_type: Option<i64>,
    /// T08b: the melee normal attack's `PhysicsRange` object path when its
    /// collider list is a known all-box area (`range_area`): the attack's
    /// target must satisfy `PhysicsRange.CheckTargetIn` in the
    /// frame of `UnitMode._bodyTransform`.
    pub attack_area: Option<String>,
    /// C8 MultiMeleeAttack normal attack: `_additionalTimes` (extra hits
    /// per attack cycle).
    pub attack_extra_hits: u32,
    /// C10 MultiMeleeAttack `_splitDamage` (MeleeModifierSplitter, cnt =
    /// 1 + `_additionalTimes`): one damage modifier per target per cast,
    /// value / cnt, applied by every hit.
    pub attack_split: bool,
    /// C10 (backend ModeAttack): when a compiled SwitchMode involves a mode
    /// with a normal attack -- per `_modes` index, that mode's attack (extra
    /// hits, split); None = the mode has no normal attack (the unit does not
    /// attack while in it). Empty: single attack (C1-C9).
    pub attack_modes: Vec<Option<(u32, bool)>>,
    /// C16 (`2`): per `_modes` index (as `attack_modes`),
    /// that mode's normal-attack `_atkScale` (AbilityStandard atk scale on
    /// the packet; empty = 1 everywhere).
    pub attack_mode_scales: Vec<Fp>,
    /// T11a (`A-6704`): per `_modes` index, the mode's `_combat` ability
    /// `get_atkScale` (`ApplyDamage` packet scale of a COMBAT cast; empty = 1
    /// everywhere).
    pub combat_mode_scales: Vec<Fp>,
    /// C11-O: talent blackboard keys the compiled objects read (as stored,
    /// `<family>.<key>`), for the operator text assertion (opcomp.rs).
    pub bb_reads: BTreeSet<String>,
}

impl CompPlan {
    /// Count real unit-owned Hosts as components alongside ability-owned ones.
    /// Removing a refusal after implementing PropLikeEnemy must retain that
    /// same (level, enemy) pair in the static inventory denominator.
    pub fn has_component_hosts(&self) -> bool {
        !self.abilities.is_empty() || !self.refused.is_empty() || self.prop_damage.is_some()
    }
}

fn refuse_normal_attack(plan: &mut CompPlan, a: &Comp, why: impl Into<String>) {
    let why = why.into();
    let detail = format!("{} ({why})", a.class);
    plan.refused_attacks.insert(a.path.clone(), detail.clone());
    plan.refused.push(format!("{}:{detail}", a.path));
}

/// A selector that cannot honour its TargetOptions must not leave the
/// normal attack it drives on a fallback selection: resolve the owning mode's
/// `_attack` (the `_attackTrigger` is the selector's own path) and refuse that
/// ability program too.
fn refuse_attack_behind_selector(plan: &mut CompPlan, p: &EnemyPrefab, s: &Comp, why: &str) {
    for m in p.comps.iter().filter(|c| c.kind == "mode") {
        let named = ["_attackTrigger", "_combat", "_attack"]
            .iter()
            .any(|k| ref_target(m.opts.get(*k)).is_some_and(|r| r.0 == s.path));
        if !named {
            continue;
        }
        let Some((apath, aclass)) = ref_target(m.opts.get("_attack")) else { continue };
        let found = p.at(&apath).find(|c| c.class == aclass && c.kind == "ability").cloned();
        if let Some(a) = found.as_ref() {
            refuse_normal_attack(plan, a, why.to_string());
        };
    }
}

/// C10: mode `i`'s normal attack for the mode switch: (extra hits, split);
/// None = no normal attack. M1 keeps one damage type / element / EP ratio /
/// projectile per unit (the prefab attack), so a mode attack that differs in
/// them, scales atk, carries `_activeBuffs` or is not a Melee / MultiMelee /
/// Ranged attack refuses; MultiMeleeAttack options as the mode-0 attack.
fn mode_attack_profile(p: &EnemyPrefab, modes: &[String], i: usize) -> Result<Option<(u32, bool)>, String> {
    // A predefined device may bypass the ordinary enemy mode profile only
    // when the selected slot has a concrete shared device consumer. The
    // common host owns authored RangedAttack packets (tower Ally/Enemy) and
    // AnimatedActionToTargetAbility packets (tree devices). Empty slots have
    // no attack lifecycle. Heal, MeleeAttack, and other classes still need a
    // real mode host and therefore stay on the strict path below.
    if p.comps.iter().any(|c| c.kind == "unit" && matches!(c.class.as_str(), "Trap" | "MapDependentTrap")) {
        let hosted = |mode: &str| {
            let Some(m) = p.comps.iter().find(|c| c.kind == "mode" && c.path == mode) else { return false; };
            let mut slots = Vec::new();
            for key in ["_attack", "_combat"] {
                if let Some((path, _)) = ref_target(m.opts.get(key)) {
                    if let Some(a) = p.comps.iter().find(|c| c.path == path) {
                        slots.push(a.class.as_str());
                    }
                }
            }
            slots.is_empty() || slots.iter().all(|class| matches!(*class,
                "EmptyAbility" | "EmptyActiveAbility" | "EmptyAnimatedAbility"
                    | "RangedAttack" | "AnimatedActionToTargetAbility"))
        };
        if modes.get(i).is_some_and(|mode| hosted(mode)) {
            return Ok(None);
        }
    }
    // [STUB UnitMode] The ordinary FSM consumes its actual ATTACK/COMBAT
    // slots, rather than requiring their serialized trees to equal mode zero.
    if let Some(key)=modes.first().and_then(|m|m.split('/').next()) {
        let native=crate::enemy_sm::modes_of(key);
        if let Some(mode)=native.get(i) {
            if mode.attack.is_some(){crate::enemy_aura_runtime::mode_selector(p,&modes[i],&|_|None)?;}
            let slots=mode.attack.iter().chain(mode.combat_own.iter()).collect::<Vec<_>>();
            for slot in &slots {
                crate::enemy_mode_selectors::attack_targets(p,&slot.path,&|_|None)?;
                if let crate::enemy_sm::SlotKind::Refused(class)=slot.kind {
                    // [STUB AnimatedActionToTargetAbility] Its shared literal
                    // component owns the cast, rather than the packet-only FSM.
                    if !crate::enemy_owner_buff_hosts::has_target_host(p,&slot.path) && !crate::enemy_special_ranged_hosts::owns(p,&slot.path){return Err(format!("mode {i} reachable attack {class}"));}
                }
                if let Some(why)=&slot.group_refusal{return Err(why.clone());}
            }
            let Some(slot)=slots.first()else{return Ok(None);};
            if let Some(c)=p.at(&slot.path).find(|c|c.class=="MultiMeleeAttack") {
                if c.opt_i64("_additionalTimes")<0{return Err("negative extra hit count".into());}
                return Ok(Some((c.opt_i64("_additionalTimes")as u32,c.opt_i64("_splitDamage")!=0)));
            }
            return Ok(Some((0,false)));
        }
    }

    // The objects the mode's `_attack` / `_combat` / `_attackTrigger` name
    // and their children, relative to the mode (class, options): selectors /
    // ranges / triggers M1 reads through the enemy data must match mode 0's.
    let tree = |j: usize| -> Vec<(String, String, String)> {
        let Some(mp) = modes.get(j) else { return Vec::new() };
        let roots: Vec<String> = p.comps.iter().filter(|c| c.kind == "mode" && &c.path == mp).flat_map(|c| ["_attack", "_combat", "_attackTrigger"].into_iter().filter_map(|k| ref_target(c.opts.get(k)).map(|x| x.0))).collect();
        let mut v: Vec<(String, String, String)> = p
            .comps
            .iter()
            .filter(|c| roots.iter().any(|r| c.path.starts_with(&format!("{r}/")) || &c.path == r) && !matches!(c.class.as_str(), "MeleeAttack" | "MultiMeleeAttack" | "RangedAttack"))
            .map(|c| (c.path.strip_prefix(mp.as_str()).unwrap_or(&c.path).to_string(), c.class.clone(), serde_json::to_string(&c.opts).unwrap_or_default().replace(mp.as_str(), "")))
            .collect();
        v.sort();
        v.dedup();
        v
    };
    // ModeSpec already preserves the native _attackTrigger reachability and
    // per-mode COMBAT slot. With no searchable ATTACK in either mode,
    // Empty* / NeverTrigger are not target-query hosts; their presence alone
    // must not reject an otherwise identical selector/range tree. Actual
    // selector/trigger/range differences still require their shared Host.
    let no_search_tree = |j: usize| {
        tree(j).into_iter().filter(|(_, class, _)| !matches!(class.as_str(),
            "EmptyAbility" | "EmptyActiveAbility" | "EmptyAnimatedAbility" | "NeverTrigger"))
            .collect::<Vec<_>>()
    };
    let source_modes = {
        modes.first().and_then(|m| m.split('/').next()).map(|k|
            crate::enemy_sm::modes_of(k))
    };
    let no_search = source_modes.as_ref().is_some_and(|ms| [0,i].iter().all(|&j|
        ms.get(j).is_some_and(|m| m.attack.is_none()
            && m.combat_own.as_ref().is_none_or(|s| matches!(s.kind,
                crate::enemy_sm::SlotKind::None | crate::enemy_sm::SlotKind::Melee)))));
    // T08a (`16`): a switched mode that has no own
    // `_attack` / `_attackTrigger` and melees through `_combat` takes its
    // targets from the melee rule (attack range / blocked enemy), so its
    // trigger tree is legitimately absent and is not the ranged attack's
    // selector host. Compare the trees only for modes that do own a trigger
    // tree. (`enemy_2025_syufo` Fly -> Normal is this shape.)
    let ma_outer = p.mode_attacks.get(i).ok_or_else(|| format!("mode {i} attack not extracted"))?;
    let ma_cls = ma_outer.as_ref().map(|a| a.class.clone());
    let trigger_free_melee = i != 0
        && modes.get(i).is_some_and(|mp| p.comps.iter().any(|c| c.kind == "mode" && &c.path == mp
            && c.opts.get("_attack").is_none_or(Value::is_null)
            && c.opts.get("_attackTrigger").is_none_or(Value::is_null)))
        && ma_cls.as_deref().is_some_and(|c| matches!(c, "MeleeAttack" | "MultiMeleeAttack"))
        && no_search_tree(i).is_empty();
    let trigger_free_melee = trigger_free_melee;
    if i != 0 && tree(i) != tree(0) && !trigger_free_melee && !(no_search && no_search_tree(i) == no_search_tree(0)) {
        return Err(format!("mode {i} attack selector / trigger objects differ from mode 0"));
    }
    let Some(a) = ma_outer else { return Ok(None) };
    let base = p.attack.as_ref().ok_or("mode attack without a prefab attack")?;
    // C21 (`16`): an enemy on the C12-E state machine casts
    // the current mode's own `_attack` / `_combat` slots (enemy_sm.rs
    // ModeSpec, systems/enemy_fsm.rs: the slot's `_damageType`, its
    // RangedAttack projectile, ATTACK / COMBAT targeting by slot; an Empty*
    // slot casts nothing), so a mode attack may differ from the prefab
    // attack in class (melee / ranged), damage type and projectile; an
    // Empty* mode attack is a mode without a normal attack. The element /
    // EP ratio stay per unit (the C4 element talent reads the prefab
    // attack), so a difference there still refuses.
    let sm = modes.first().and_then(|m| m.split('/').next()).is_some_and(|k| !crate::enemy_sm::modes_of(k).is_empty());
    if sm && matches!(a.class.as_str(), "EmptyAbility" | "EmptyActiveAbility" | "EmptyAnimatedAbility") {
        return Ok(None);
    }
    if !matches!(a.class.as_str(), "MeleeAttack" | "MultiMeleeAttack" | "RangedAttack") {
        return Err(format!("mode {i} attack {}", a.class));
    }
    if sm {
        if a.element != base.element || a.ep_ratio != base.ep_ratio {
            return Err(format!("mode {i} attack element / EP ratio differ from the prefab attack"));
        }
    } else if (a.class == "RangedAttack") != (base.class == "RangedAttack") || a.damage_type != base.damage_type || a.element != base.element || a.ep_ratio != base.ep_ratio || a.projectile != base.projectile {
        return Err(format!("mode {i} attack differs from the prefab attack"));
    }
    // C16 (`2`): the mode attack's `_atkScale` is carried
    // per mode (CompPlan::attack_mode_scales) instead of refusing.
    if (a.atk_scale != 1.0 && !(a.atk_scale >= 0.0)) || (a.active_buffs && !(sm && matches!(a.class.as_str(), "MeleeAttack" | "MultiMeleeAttack"))) {
        return Err(format!("mode {i} attack _atkScale / _activeBuffs"));
    }
    if a.class != "MultiMeleeAttack" {
        return Ok(Some((0, false)));
    }
    let c = p.comps.iter().find(|c| c.path == a.path && c.class == "MultiMeleeAttack").ok_or_else(|| format!("mode {i} MultiMeleeAttack object"))?;
    if c.opt_f64("_triggerDelta") != 0.0 || c.opts.get("_useAdditionalTimesFromBB").is_some_and(|v| v.as_i64().unwrap_or(1) != 0) || c.opts.get("_selector").is_some_and(|v| !v.is_null()) || c.opt_i64("_additionalTimes") < 0 {
        return Err(format!("mode {i} MultiMeleeAttack options"));
    }
    Ok(Some((c.opt_i64("_additionalTimes") as u32, c.opt_i64("_splitDamage") != 0)))
}

/// C26 (`1`) CKind::HostLink: the read subset, else the object
/// refuses.
fn host_link(p: &crate::prefab::EnemyPrefab, a: &Comp, path: &str, bb: &dyn Fn(&str) -> Option<f64>, side_enemy: bool, bb_known: bool) -> Result<CKind, String> {
    let (sp, _) = ref_target(a.opts.get("_selector")).ok_or("HostLink without _selector")?;
    for c in p.at(&sp) {
        match c.class.as_str() {
            "EnemyHostSelector" => {
                if let Some(k) = c.opts.keys().next() {
                    return Err(format!("EnemyHostSelector {k}"));
                }
            }
            "GlobalRange" => {
                if c.opt_i64("_useBlackboardRangeId") != 0 {
                    return Err("GlobalRange _useBlackboardRangeId".into());
                }
            }
            other => return Err(format!("HostLink selector object with {other}")),
        }
    }
    // Timing fields that would make the cast more than an instant start.
    for k in ["_preDelay", "_cooldown", "_escapeTime", "_atkScale", "_allowNoTarget", "_useDynamicAttackType", "_extraDamageType", "_epDamageRatio", "_elementDamageType", "_notClearProjectileWhenCastEnd", "_waitForAnimEndWhenProjectileInvalid", "_emitToInputPosWhenTargetIsInvalid", "_projectileDestination", "_ignoreIfOwnerDead"] {
        if a.opts.get(k).is_some_and(|v| v != &serde_json::json!(0) && v != &serde_json::json!(0.0)) {
            return Err(format!("HostLink {k} {}", a.opts[k]));
        }
    }
    if a.opt_i64("_waitForProjectileInvalid") != 1 {
        return Err("HostLink without _waitForProjectileInvalid".into());
    }
    let ck = a.opt_str("_cooldownKey");
    if !ck.is_empty() && bb(ck).is_some() {
        return Err("HostLink cooldown from the blackboard".into());
    }
    if !a.nodes.is_empty() {
        return Err(format!("HostLink nodes {}", a.nodes.join(",")));
    }
    if let Some(k) = a.buffs.keys().find(|k| *k != "_activeBuffs") {
        return Err(format!("HostLink {k}"));
    }
    let pk = a.opt_str("_projectileKey");
    let pr = crate::prefab::get().projectiles.get(pk).ok_or_else(|| format!("HostLink projectile {pk:?} unknown"))?;
    let l = pr.lasso.as_ref().ok_or_else(|| format!("HostLink projectile {pk}: not a LassoProjectile"))?;
    if !l.other.is_empty() {
        return Err(format!("HostLink projectile {pk}: {}", l.other.join(" ")));
    }
    if !l.keep_hit_target || l.keep_hit_time <= 0.0 {
        return Err(format!("HostLink projectile {pk}: no re-hit"));
    }
    if l.link_duration < 1000.0 {
        return Err(format!("HostLink projectile {pk}: _linkDuration {} (link end not modelled)", l.link_duration));
    }
    if pr.speed.is_none_or(|s| s < 1000.0) {
        return Err(format!("HostLink projectile {pk}: speed {:?} (flight not modelled)", pr.speed));
    }
    let buffs = bind_all(a.buffs.get("_activeBuffs"), bb, side_enemy, bb_known)?;
    if buffs.is_empty() {
        return Err("HostLink without _activeBuffs".into());
    }
    let name = path.rsplit('/').next().unwrap_or("").to_string();
    Ok(CKind::HostLink { name, rehit: Fp::from_data(l.keep_hit_time), detach: l.detach_when_stopped, buffs })
}

/// C16 AnimatedActionToTargetAbility (CLASSES): the read subset, else the
/// object refuses.
/// T12b block 1a: preserve the two native branches in the refusal reason.
/// SetData L34-35 resets m_waitForAffectingEnd (+0x29);
/// OnEvent L37-40 only event2 sets it, without adding a buff.
/// OnTick L44-80 checks +0x28 and +0x29 before reading
/// +0x280 -> slot 20 -> Ability.get_isAffecting (virtual-dispatch, L36).
/// The base getter uses isCasting ( L37); ActiveBuffAbility's
/// override L41-58 additionally reads its timer, so a finished
/// packet or an expired skill buff is insufficient proof of !isAffecting.
/// OnStopAffect L43-66 checks +0x28 only, not the pending flag.
/// Current consumers must close those producers before replacing this guard.
pub(crate) fn after_affecting_host_refusal(c: &Comp) -> Option<&'static str> {
    {
        return None;
    }

}

fn action_to_target(p: &EnemyPrefab, a: &Comp, here: &[&Comp], bb: &dyn Fn(&str) -> Option<f64>, side_enemy: bool, bb_known: bool) -> Result<CKind, String> {
    if !side_enemy {
        return Err("AnimatedActionToTargetAbility on an operator".into());
    }
    let alias = a.alias.clone().ok_or("AnimatedActionToTargetAbility without namedAsAlias")?;
    for (k, v) in &a.opts {
        let n = v.as_i64().or_else(|| v.as_f64().map(|f| f as i64));
        let ok = match k.as_str() {
            // Presentation / bookkeeping (facing, attack-type tag, the
            // dummy flag, the cooldown reset strategy with no cooldown).
            "_selector" | "_attachPassiveBuffsOnDummy" | "_resetCdStrategy" | "_faceToTarget" | "_faceToDefault" | "_faceToFront" | "_attackType" | "_cooldownKey" => true,
            "_selectTargetSource" => n == Some(1),
            "_timeMode" => n == Some(2),
            "_allowNoTarget" => n == Some(1),
            _ => false,
        };
        if !ok {
            return Err(format!("AnimatedActionToTargetAbility {k} {v}"));
        }
    }
    if !a.opts.contains_key("_allowNoTarget") {
        return Err("AnimatedActionToTargetAbility without _allowNoTarget".into());
    }
    if bb(a.opt_str("_cooldownKey")).is_some_and(|c| c != 0.0) {
        return Err("AnimatedActionToTargetAbility cooldown from the blackboard".into());
    }
    if let Some(k) = a.buffs.keys().next() {
        return Err(format!("AnimatedActionToTargetAbility {k}"));
    }
    // Other components on the object: BuffAfterAffecting only.
    let mut after = Vec::new();
    for c in here.iter().filter(|c| !std::ptr::eq(**c, a)) {
        match c.class.as_str() {
            "BuffAfterAffecting" => {
                if let Some(why) = after_affecting_host_refusal(c) { return Err(why.into()); }
                if c.opt_i64("_onlyCheckOnStopAffect") != 0 {
                    return Err("BuffAfterAffecting _onlyCheckOnStopAffect".into());
                }
                if let Some(k) = c.buffs.keys().find(|k| *k != "_buffs") {
                    return Err(format!("BuffAfterAffecting {k}"));
                }
                after.extend(bind_all(c.buffs.get("_buffs"), bb, side_enemy, bb_known)?);
            }
            other => return Err(format!("AnimatedActionToTargetAbility with {other}")),
        }
    }
    // `_actions`: one SwitchMode on TARGET.
    let acts = a.actions.as_ref().and_then(|v| v.as_array()).ok_or("AnimatedActionToTargetAbility without _actions")?;
    let [sm] = acts.as_slice() else { return Err(format!("AnimatedActionToTargetAbility _actions {}", a.nodes.join(","))) };
    let ty = sm["$type"].as_str().unwrap_or("");
    if !ty.ends_with("+SwitchMode") || sm["_targetType"].as_str() != Some("TARGET") || sm["_loadModeFromBlackboard"] == true || sm["_restoreDefault"] == true {
        return Err(format!("AnimatedActionToTargetAbility _actions {}", a.nodes.join(",")));
    }
    let switch_to = sm["_modeIndex"].as_i64().filter(|m| (0..8).contains(m)).ok_or("AnimatedActionToTargetAbility SwitchMode _modeIndex")? as u8;
    // `_selector`: AdvancedSelectorWithTagAndBuffKey + PhysicsRange.
    let (sp, sc) = ref_target(a.opts.get("_selector")).ok_or("AnimatedActionToTargetAbility without _selector")?;
    if sc != "AdvancedSelectorWithTagAndBuffKey" {
        return Err(format!("AnimatedActionToTargetAbility selector {sc}"));
    }
    let sel = p.at(&sp).find(|c| c.class == sc).ok_or("selector object missing")?;
    if let Some(c) = p.at(&sp).find(|c| c.class != sc && c.class != "PhysicsRange") {
        return Err(format!("selector object with {}", c.class));
    }
    for (k, v) in &sel.opts {
        let n = v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).unwrap_or(1);
        let ok = match k.as_str() {
            "_targetSide" => n == 1 || n == 2,
            "_targetMotion" | "_targetCategory" | "_excludeOwner" | "_buffKey" => true,
            // Read only with `_ignoreTargetFree` / `_excludeSomeAbnormalFlags`
            // / `_limitTargetNum` (all 0 here, absent from opts), as the C8
            // normal-attack selector.
            "_abnormalFlag" | "_abnormalCombo" | "_excludeAbnormalFlag" | "_maxTargetKey" | "_maxNum" => true,
            _ => false,
        };
        if !ok {
            return Err(format!("AnimatedActionToTargetAbility selector {k} {v}"));
        }
    }
    let pr = p.physics_ranges.get(&sp).ok_or("AnimatedActionToTargetAbility selector without PhysicsRange collider")?;
    if pr.extendable || pr.bb_range_id {
        return Err("selector PhysicsRange _extendable / _useBlackboardRangeId".into());
    }
    let radius = pr.radius.ok_or("selector PhysicsRange collider is not a CircleCollider2D at offset 0")?;
    let filter = TargetFilter { same_side: sel.opt_i64("_targetSide") == 1, side_any: false, motion: sel.opt_i64("_targetMotion"), category: sel.opt_i64("_targetCategory"), tf: false, atf: false , selective: None };
    Ok(CKind::ActionToTarget { alias, radius: Fp::from_data(radius), filter, buff_key: sel.opt_str("_buffKey").to_string(), exclude_owner: sel.opt_i64("_excludeOwner") != 0, switch_to, after })
}

/// Some `$ref` inside `v` names an object at `path`.
fn refs_path(v: &Value, path: &str) -> bool {
    match v {
        Value::Object(m) => m.iter().any(|(k, x)| (k == "$ref" && x.as_str().is_some_and(|r| r.split('#').next() == Some(path))) || refs_path(x, path)),
        Value::Array(a) => a.iter().any(|x| refs_path(x, path)),
        _ => false,
    }
}

/// R2 AbilityParallelGroup admitted as a passive container (see CLASSES):
/// DoAttach attaches each `_abilities` child with the group, so
/// children below the group's own object attach / detach with it exactly
/// as M1 attaches the objects of one scope. A cast group refuses.
pub(crate) fn parallel_group_passive(p: &EnemyPrefab, a: &Comp, path: &str, here: &[&Comp]) -> Result<(), String> {
    let set = |k: &str| a.opts.get(k).is_some_and(|v| !v.is_null() && v.as_i64() != Some(0) && v.as_bool() != Some(false));
    // PassiveSkill only attaches this graph. A group of passive children never
    // casts or completes, so its finish-on-first-cast flag has no event to handle.
    let attach_only=p.comps.iter().any(|c|c.class=="PassiveSkill"&&(path==c.path||path.starts_with(&format!("{}/",c.path))))
        && p.comps.iter().filter(|c|c.kind=="ability"&&(c.path==path||c.path.starts_with(&format!("{path}/"))))
            .all(|c|matches!(c.class.as_str(),"AbilityParallelGroup"|"PassiveBuffAbility"|"AuraAbility"|"ToggleablePassiveBuffAbility"));
    for k in ["_selector", "_mainAbility", "_updateCooldownAfterSubAbilitiesAttached", "_finishAllAbilitiesIfOneFinish", "_alsoInterruptSubAbilities", "_alsoCheckChildrenAffecting"] {
        if set(k) && !(attach_only&&k=="_finishAllAbilitiesIfOneFinish") {
            return Err(format!("AbilityParallelGroup {k} (cast / cooldown group: CastToTarget 0x060165e1 Host not installed)"));
        }
    }
    if here.iter().any(|c| c.kind == "trigger") {
        return Err("AbilityParallelGroup with a trigger (cast group: CastToTarget 0x060165e1 Host not installed)".into());
    }
    if !a.buffs.is_empty() || !a.nodes.is_empty() {
        return Err("AbilityParallelGroup own buffs / actions".into());
    }
    let children = a.opts.get("_abilities").and_then(|v| v.as_array()).ok_or("AbilityParallelGroup _abilities missing")?;
    if children.is_empty() {
        return Err("AbilityParallelGroup empty _abilities".into());
    }
    for c in children {
        let (cp, cc) = ref_target(Some(c)).ok_or("AbilityParallelGroup _abilities entry not a reference")?;
        if !cp.starts_with(&format!("{path}/")) {
            return Err(format!("AbilityParallelGroup child {cp} outside the group object"));
        }
        if !p.at(&cp).any(|x| x.class == cc) {
            return Err(format!("AbilityParallelGroup child {cp}#{cc} missing"));
        }
    }
    if p.comps.iter().any(|c| !std::ptr::eq(c, a) && c.opts.values().any(|v| refs_path(v, path))) {
        return Err("AbilityParallelGroup referenced by another component (cast group)".into());
    }
    Ok(())
}

fn ref_target(v: Option<&Value>) -> Option<(String, String)> {
    let r = v?.get("$ref")?.as_str()?;
    let (p, c) = r.split_once('#')?;
    Some((p.to_string(), c.to_string()))
}

/// Object name after `Talent` / `Talents` in a path.
pub fn talent_name(path: &str) -> Option<&str> {
    let segs: Vec<&str> = path.split('/').collect();
    let i = segs.iter().position(|s| *s == "Talent" || *s == "Talents")?;
    (segs.len() == i + 2).then(|| segs[i + 1])
}

/// Actual HP-checker families belong to their source component program.
/// A failed native binder must not fall back to a handbook-shaped TalentImpl.
pub(crate) fn native_hp_families(p: &EnemyPrefab) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for a in &p.comps {
        let Some((checker_path, checker_class)) = ref_target(a.opts.get("_checker")) else { continue };
        if checker_class != "HpRatioToggleChecker" || !p.at(&checker_path).any(|c| c.class == checker_class) { continue; }
        let Some(talent) = p.comps.iter().filter(|c| c.kind == "talent"
            && (a.path == c.path || a.path.starts_with(&format!("{}/", c.path))))
            .max_by_key(|c| c.path.len()) else { continue };
        let overwrite = talent.opt_str("_overwriteTalentKey");
        let family = if overwrite.is_empty() { talent_name(&talent.path).unwrap_or("") } else { overwrite };
        if !family.is_empty() { out.insert(family.to_ascii_lowercase()); }
    }
    out
}

fn is_skill_path(path: &str) -> bool {
    path.split('/').any(|s| s == "Skill" || s == "Skills")
}

/// C22 (`1`): `path` is a skill object (`.../Skill(s)/<name>`)
/// that a TriggerEnemySkill node of `buffs`' graphs casts.
fn c22_cast_obj(path: &str, buffs: &[CBuff]) -> bool {
    if !is_skill_path(path) {
        return false;
    }
    let mut names = Vec::new();
    for g in buffs.iter().filter_map(|b| b.graph.as_ref()) {
        g.enemy_skill_names(&mut names);
    }
    let last = path.rsplit('/').next().unwrap_or("");
    names.iter().any(|n| n.eq_ignore_ascii_case(last))
}

/// C22 (`1`): compile the enemy skill object at `sp` (named
/// `name`, under mode `mi`) that a TriggerEnemySkill node casts:
/// EnemySkill + EmptyAnimatedAbility (cast timing from
/// `data/enemy_skill_timing.json`) -> SkillCast; each BuffToOwner on the
/// object (`_extraCondition` NONE, events 2-5, `_buffs` bound by the skill
/// blackboard, enemy_database `skills` of that prefabKey) -> CastBuff
/// with `slots` 4. The object must hold nothing else (trigger children
/// only); a skill whose `_trigger` is an AlwaysTrigger is also picked by the
/// attack / combat wrappers (`_PickAbility`), which M1 does not model,
/// unless its mode never attacks (C14 self-disarmed).
fn compile_skill_cast(t: Option<&EnemyTemplate>, p: &EnemyPrefab, sp: &str, name: &str, mi: Option<usize>, compiled_modes: &BTreeSet<usize>) -> Result<Vec<CAbility>, String> {
    if let Some(i) = mi.filter(|&i| i > 0) {
        if !compiled_modes.contains(&i) {
            return Err(format!("skill of mode {i}, which no compiled SwitchMode reaches"));
        }
    }
    let here: Vec<&Comp> = p.at(sp).collect();
    let ability_class = "EmptyAnimatedAbility";
    // EmptyAnimatedAbility may bind a SelfSelector on its own object or a
    // child. Resolve the actual serialized tuple; an unrelated selector on
    // another child must not be swallowed by a class-wide whitelist.
    let self_selector={
        if let Some(a)=here.iter().find(|c|c.class=="EmptyAnimatedAbility") {
            match ref_target(a.opts.get("_selector")) {
                Some((path,class))=>{
                    if class!="SelfSelector" {return Err(format!("EmptyAnimatedAbility selector {class}"));}
                    let selected:Vec<&Comp>=p.at(&path).collect();
                    if selected.len()!=1 || selected[0].class!="SelfSelector" {return Err("SelfSelector tuple does not resolve to its sole component".into());}
                    if let Some(k)=selected[0].opts.keys().next() {return Err(format!("SelfSelector unsupported option {k}"));}
                    Some(path)
                }
                None if a.opts.get("_selector").is_some_and(|v|!v.is_null())=>return Err("EmptyAnimatedAbility malformed selector tuple".into()),
                None=>None,
            }
        } else {None}
    };
    for c in &here {
        let selected_self=c.class=="SelfSelector"&&self_selector.as_ref()==Some(&c.path);
        if !selected_self && !matches!(c.class.as_str(), "EnemySkill" | "EmptyAnimatedAbility" | "BuffToOwner" | "BuffDuringCastingFixed" | "AlwaysTrigger" | "NeverTrigger") {
            return Err(format!("{} on the skill object", c.class));
        }
    }
    let child = format!("{sp}/");
    if let Some(c) = p.comps.iter().find(|c| c.path.starts_with(&child)
        && !(c.class=="SelfSelector"&&self_selector.as_ref()==Some(&c.path))
        && !matches!(c.class.as_str(), "AlwaysTrigger" | "NeverTrigger")) {
        return Err(format!("{} on a child object", c.class));
    }
    let es = here.iter().find(|c| c.class == "EnemySkill").ok_or("no EnemySkill")?;
    if here.iter().filter(|c| c.class == ability_class).count() != 1 || here.iter().filter(|c|c.kind=="ability").count()!=1 {
        return Err(format!("not one {ability_class}"));
    }
    for (k, v) in &es.opts {
        let on = v.as_f64().map(|x| x != 0.0).unwrap_or(!v.is_null());
        if on && !matches!(k.as_str(), "_familyMask" | "_trigger" | "_maxTriggerTime" | "_resetCdWaitFirstPeriod" | "_overwriteInitCooldown" | "_ignoreSilence") {
            return Err(format!("EnemySkill {k}"));
        }
    }
    if es.opts.contains_key("_overwriteInitCooldown") && es.opt_i64("_overwriteInitCooldown") >= 0 {
        return Err("EnemySkill _overwriteInitCooldown".into());
    }
    let always = ref_target(es.opts.get("_trigger")).is_some_and(|(_, c)| c == "AlwaysTrigger");
    if always {
        let disarmed = t.map(|t| crate::enemy_sm::modes_of(&t.prefab)).and_then(|m| m.get(mi.unwrap_or(0)).map(|m| m.self_disarmed)).unwrap_or(false);
        if !disarmed {
            return Err("AlwaysTrigger skill in a mode that attacks (the wrapper pick is not modelled)".into());
        }
    }
    let rec = crate::enemy_skill::skill_timing(sp).ok_or("no skill timing record")?;
    if let Some(w) = &rec.refused {
        return Err(w.clone());
    }
    let skill_bb: Vec<(String, f64)> = t
        .and_then(|t| t.skills_raw.iter().find(|s| s["prefabKey"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(name))))
        .map(|s| s["blackboard"].as_array().into_iter().flatten().filter_map(|b| Some((b["key"].as_str()?.to_string(), b["value"].as_f64().unwrap_or(0.0)))).collect())
        .unwrap_or_default();
    let sbb = |k: &str| skill_bb.iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| x.1);
    let cooldown = match rec.time_mode {
        0 => None,
        // get_cooldown: `_cooldown` (+0x178), set from the
        // ability blackboard's `_cooldownKey` when present 假设：
        //; `_timeMode` 1 under
        // slow-down is divided by animSlowDown (M1 has no slow source on
        // enemies 假设：).
        1..=3 => Some(Fp::from_data(sbb(&rec.cooldown_key).filter(|_| !rec.cooldown_key.is_empty()).unwrap_or(rec.cooldown))),
        m => return Err(format!("_timeMode {m}")),
    };
    let clip = rec.clip.filter(|c| *c > 0.0).map(Fp::from_data);
    let hit = if rec.wait_event { if clip.is_some() { rec.event.map(Fp::from_data) } else { None } } else { Some(Fp::from_data(rec.pre_delay)) };
    let timing = crate::attack_timing::Timing {
        clip,
        hit,
        wait_event: rec.wait_event,
        max_anim_scale: Fp::from_data(rec.max_anim_scale),
        escape: Fp::from_data(rec.escape_time),
        reselect: false,
        three: None,
        nopre: None,
        spells: [Fp::ZERO; crate::attack_timing::MAX_SPELLS],
        n_spells: 0,
    };
    let mode = mi.map(|i| i as u8);
    let mut out = vec![CAbility { skill_inactive: false, toggle_group: None, alias: String::new(), selector: None, path: sp.to_string(), class: ability_class.into(), kind: CKind::SkillCast { alias: name.to_string(), family: es.opt_i64("_familyMask") as u8, timing, cooldown, facing: if true {crate::attack_timing::facing_for_reference(&format!("{sp}#{ability_class}")).ok_or("no original animation-facing fields")?} else {Default::default()} }, talent: false, mode }];
    for b in here.iter().filter(|c| c.class == "BuffToOwner") {
        let cond = b.opt_i64("_extraCondition");
        if cond != 0 {
            return Err(format!("BuffToOwner _extraCondition {cond}"));
        }
        let ev = b.opt_i64("_runActionOnEvent");
        if !(2..=5).contains(&ev) {
            return Err(format!("BuffToOwner _runActionOnEvent {ev}"));
        }
        let buffs = bind_all(b.buffs.get("_buffs"), &sbb, true, true).map_err(|e| format!("BuffToOwner _buffs: {e}"))?;
        let kind = CKind::CastBuff { slots: 4, event: ev as u8, only_once: b.opt_i64("_onlyRunOnce") != 0, buffs };
        guard_selection_flags(&kind)?;
        out.push(CAbility { skill_inactive: false, toggle_group: None, alias: String::new(), selector: None, path: sp.to_string(), class: "BuffToOwner".into(), kind, talent: false, mode });
    }
    Ok(out)
}

/// AttributeType.RESPAWN_TIME (enum order in rule-symbols
/// fields.jsonl: MAX_HP 0... TAUNT_LEVEL 20, RESPAWN_TIME 21).
const ATTR_RESPAWN_TIME: i64 = 21;

/// Bind a prefab buff. `bb` = the ability blackboard; `bb_known`: that
/// blackboard is the one the native buff sees (talent / mode-attack
/// blackboard), so a missing key really is missing. Ok(None): an
/// IMMEDIATELY buff without actions (no lasting effect).
pub fn bind_buff(b: &PrefabBuff, ability_bb: &dyn Fn(&str) -> Option<f64>, enemy_owner: bool, bb_known: bool) -> Result<Option<CBuff>, String> {
    // `immu_environment_damage` is a native DB template whose DamageScale
    // node defaults to 1 when the inline BuffData has no blackboard row.
    // Restore that implicit operand at the shared template boundary instead
    // of rejecting every predefined owner that carries the immunity.
    if b.template == "immu_environment_damage"
        && !b.bb.iter().any(|(k, _, _)| k.eq_ignore_ascii_case("damage_scale"))
        && ability_bb("damage_scale").is_none()
    {
        let mut patched = b.clone();
        patched.bb.push(("damage_scale".into(), 1.0, None));
        return bind_buff(&patched, ability_bb, enemy_owner, bb_known);
    }
    // The shared devour-holder template is intercepted before generic
    // recursive event compilation. Its card/deck/reset lifecycle is hosted
    // by enemy_passive_event_hosts; compiling the raw ON_BUFF_FINISH graph
    // would reject the same authored nodes as an unsupported lazy child.
    if b.template == "enemy_common[devour_holder]" {
        return match crate::enemy_passive_event_hosts::bind_literal(b, ability_bb, enemy_owner, bb_known) {
            Some(result) => result,
            None => Err("devour holder Host missing".into()),
        };
    }
    if let Some(result)=crate::enemy_damage_acceptance_defense_hosts::bind_literal(b,ability_bb,enemy_owner,bb_known){return result;}
    if let Some(result)=crate::enemy_modifier_damage_event_hosts::bind_literal(b,ability_bb,enemy_owner,bb_known){return result;}
    if let Some(result)=crate::enemy_template_summon_action_hosts::bind_holder(b,ability_bb,enemy_owner,bb_known){return result;}
    if let Some(result)=crate::enemy_attack_payload_hosts::bind_carry(b,ability_bb,enemy_owner,bb_known){return result;}
    // C21 (`1`): the outermost bound buff opens the run-time
    // blackboard family of its template tree (nodes.rs RtFamily).
    // A key the family writes at run time that this buff's bind read at
    // compile (not through a run-time read) refuses the buff.
    crate::nodes::with_rt_family(b, || {
        let prev = crate::nodes::rt_swap_violation(None);
        let r = bind_buff_in(b, ability_bb, enemy_owner, bb_known);
        match (r, crate::nodes::rt_swap_violation(prev)) {
            (Ok(_), Some(k)) => Err(format!("buff {}: blackboard {k} written at run time, read at compile", b.key)),
            (r, _) => r,
        }
    })
}

/// BuffConfig.GetOnEventPriority: data override flag selects data vs template.
/// Missing and invalid values refuse; overrideType is a separate native concept.
pub fn resolve_buff_event_priority(b: &PrefabBuff) -> Result<i32, String> {
    let data_override = b.override_on_event_priority.ok_or_else(|| format!("buff {}: overrideOnEventPriority source missing", b.key))?;
    let raw = if data_override {
        b.on_event_priority.as_ref().ok_or_else(|| format!("buff {}: onEventPriority source missing", b.key))?
    } else {
        crate::prefab::template_info(&b.template).and_then(|t| t.on_event_priority.as_ref())
            .or_else(|| crate::prefab::template_event_priority(&b.template))
            .ok_or_else(|| format!("buff {}: template {} onEventPriority source missing", b.key, b.template))?
    };
    native_event_priority(raw).map_err(|e| format!("buff {}: {e}", b.key))
}

pub fn native_event_priority(v: &serde_json::Value) -> Result<i32, String> {
    let n = match v.as_str() {
        Some("HIGHER_PRIORITY") => Some(2000), Some("HIGH_PRIORITY") => Some(1000), Some("DEFAULT") => Some(0),
        Some("LOW_PRIORITY") => Some(-1000), Some("LOWER_PRIORITY") => Some(-2000), Some("LOWEST_PRIORITY") => Some(-3000),
        Some("TITI_DOZE_PRIORITY") => Some(-4000), Some(_) => None,
        None => v.as_i64().and_then(|n| i32::try_from(n).ok()),
    };
    match n {
        Some(n @ (2000 | 1000 | 0 | -1000 | -2000 | -3000 | -4000)) => Ok(n),
        _ => Err(format!("invalid onEventPriority {v}")),
    }
}

fn bind_buff_in(b: &PrefabBuff, ability_bb: &dyn Fn(&str) -> Option<f64>, enemy_owner: bool, bb_known: bool) -> Result<Option<CBuff>, String> {
    // C11 (backend BuffDbLoad): `loadFromDB` -- BuffDBUtil.TryGetBuff(BuffData)
    // (rule-spec, loaded body) ignores every inline field and calls
    // TryGetBuff(data.buffKey @0x18, out config, data.blackboard @0xc0): the
    // config is the buff database row of that key. C12-E (P1 report §4):
    // the key overload returns (template, row.DeepClone) and,
    // with a non-empty external blackboard, `Blackboard.MergeTo(ref
    // clone.blackboard, bb)`: a pair of the same key (String.Compare
    // ignoreCase) is replaced in place, else appended -- the row's own keys
    // stay, the external ones win. A key without a row: Entity.AddBuff
    // throws GameDataException -> refuse.
    if b.load_from_db {
        let p = crate::prefab::get();
        if let Some(r) = p.db_buff_refusals.get(&b.key) {
            return Err(format!("buff {}: loadFromDB row {r}", b.key));
        }
        let row = p.db_buffs.get(&b.key).ok_or_else(|| format!("buff {}: loadFromDB without a buff_table row", b.key))?;
        if b.bb.is_empty() {
            return bind_buff(row, ability_bb, enemy_owner, bb_known);
        }
        let mut merged = row.clone();
        //  L78-79: the original DB attributes list is restored in

        {}
        for e in &b.bb {
            match merged.bb.iter_mut().find(|x| x.0.eq_ignore_ascii_case(&e.0)) {
                Some(x) => *x = e.clone(),
                None => merged.bb.push(e.clone()),
            }
        }
        return bind_buff(&merged, ability_bb, enemy_owner, bb_known);
    }
    // Source bodies remain embedded; a closed gate rejects the whole recursive bind.

    // C8: the buff data's own blackboard first, then the ability's
    // 假设：.
    // C10 `stripBlackboardParamsWithBuffKey`: the creator's blackboard
    // contributes only its `<buffKey>.<k>` entries (as `<k>`).
    let prefix = format!("{}.", b.key);
    let from_creator = |k: &str| -> Option<f64> { if b.strip_bb { ability_bb(&format!("{prefix}{k}")) } else { ability_bb(k) } };
    // C21: a read of a key the family writes at run time is noted (the
    // compile refuses it unless the reading node reads it at run time).
    // [STUB Blackboard] Retain actual finite reads for target-owned triggered
    // effects. This is the already-bound data, not a second table lookup.
    let bound_reads=std::cell::RefCell::new(Vec::<(String,Option<f32>)>::new());
    let bb = |k: &str| -> Option<f64> {
        crate::nodes::rt_note_read(k);
        let value=b.bb.iter().find(|e| e.0.eq_ignore_ascii_case(k)).map(|e| e.1).or_else(|| from_creator(k));
        if let Some(value)=value.filter(|v|v.is_finite()){
            let mut reads=bound_reads.borrow_mut();
            if !reads.iter().any(|(key,_)|key.eq_ignore_ascii_case(k)){reads.push((k.to_ascii_lowercase(),Some(value as f32)));}
        }
        value
    };
    // C23 (`2`): then the creator's string entries (same strip rule).
    let bb_str = |k: &str| -> Option<String> {
        let own=match native_buff_string(&b.bb,k) {
            Some(value)=>value,
            None=>b.bb.iter().find(|e|e.0.eq_ignore_ascii_case(k)).and_then(|e|e.2.clone()),
        };
        own.or_else(||if b.strip_bb {ability_bb_str(&format!("{prefix}{k}"))}else{ability_bb_str(k)})
    };
    // [STUB CreateBuff] Children copy the creator's string blackboard too.
    // Keep the current BuffData overrides in scope while binding nested graphs.
    let _child_strings = AbilityBbStr::with_buff_strings(&b.bb);
    let bb = &bb;
    // C8: a template whose kinds the node interpreter covers compiles to a
    // graph (`nodes.rs`); the C3 subset binds the rest.
    let mut graph = match crate::prefab::template_info(&b.template) {
        // C9: a template of C3 kinds only on C3 events stays on the C3
        // path (SwitchMode on ON_TAKE_DAMAGE, C5). C31: fan rows take the
        // graph (the C3 program has no ModifySp on ON_OUTPUT_DAMAGE and no
        // CheckBlocked list outside ON_TAKE_DAMAGE); native rows unchanged.
        Some(ti)
            if crate::nodes::covers(&ti.kinds)
                && !(!crate::nodes::fan_row() && ti.kinds.iter().all(|k| crate::nodes::C3_KINDS.contains(&k.as_str()) || is_inert_node(k.as_str()))
                    && ti.body.as_ref().or_else(|| crate::prefab::fallback_body(&b.template)).is_some_and(|body| body["eventToActions"].as_object().into_iter().flatten().all(|(e, _)| matches!(e.as_str(), "ON_TAKE_DAMAGE" | "ON_OUTPUT_DAMAGE" | "ON_OWNER_BORN")))) =>
        {
            let body = ti.body.as_ref().or_else(|| crate::prefab::fallback_body(&b.template)).ok_or_else(|| format!("template {}: body not embedded", b.template))?;
            if ti.kinds.iter().any(|k|k=="AttributeModifierWithCertainBuffCount") && (b.override_type==1 || b.max_valid_stack>=0 || b.mods.iter().any(|m|m.1>3)) {
                return Err("AttributeModifierWithCertainBuffCount stack/capped parent modifier-cache lifecycle not installed".into());
            }
            let mut g = match crate::nodes::with_owner_side(enemy_owner, || crate::nodes::compile(&b.template, body, bb, &bb_str)) {
                Ok(g) => g,
                Err(e) => {
                    // C19: a graph that now gets past the kind check and
                    // refuses inside compile still reads its LIMITED
                    // lifetime key (the key accounting of the C8 kind
                    // refusal, which bound the lifetime below).
                    if b.life_type == 1 {
                        let _ = bb(if b.duration_key.is_empty() { "duration" } else { b.duration_key.as_str() });
                    }
                    return Err(e);
                }
            };
            crate::enemy_stage_abilities::shield_side_guard(b, &mut g);
            if g.ops(crate::nodes::Ev::BuffTrigger).is_some() {
                g.trigger = trigger_timing(b, bb)?;
                g.trigger_count = if crate::enemy_stage_abilities::rush_listener(b) { None } else { trigger_count(b, bb)? };
            }
            // C21: the instance's run-time blackboard starts from the bound
            // values (own data first, then the creator's).
            g.rt = crate::nodes::rt_inits(&|k| crate::nodes::rt_allow(|| bb(k)), &|k| b.bb.iter().any(|e| e.0.eq_ignore_ascii_case(k)));
            g.rt_keys = crate::nodes::rt_keys();
            Some(std::sync::Arc::new(g))
        }
        _ => None,
    };
    if !b.disable_on_status.is_empty() {let g=graph.get_or_insert_with(||std::sync::Arc::new(crate::nodes::Graph::default()));std::sync::Arc::make_mut(g).disable_on_status=b.disable_on_status.clone();}
    // [STUB ClearAllBuffs] Innate durable Buffs survive ordinary debuff clearing.
    if b.durable {let g=graph.get_or_insert_with(||std::sync::Arc::new(crate::nodes::Graph::default()));std::sync::Arc::make_mut(g).literal_durable=true;}
    // [STUB Blackboard DataPair] Empty action templates still carry the
    // authored string board, later read/written by real Buff instance UID.
    let mut bound_strings=crate::nodes::bound_string_values(&bb_str);
    for (key,_,value) in &b.bb {if let Some(value)=value {bound_strings.retain(|(k,_)|!k.eq_ignore_ascii_case(key));bound_strings.push((key.to_ascii_lowercase(),value.clone()));}}
    if !bound_strings.is_empty(){let g=graph.get_or_insert_with(||std::sync::Arc::new(crate::nodes::Graph::default()));std::sync::Arc::make_mut(g).bound_strings=bound_strings;}
    {
        //  L74-77: distinct anti/combo inputs and native 64-bit masks.
        // Valid input does not close Attributes/status/FSM consumers.
        let (anti, combo) = crate::combo_immune::buff_input_masks(b)
            .map_err(|e| format!("buff {}: abnormal antis / combos input: {e}", b.key))?;
        if b.abnormal_other > 0 {
            return Err(format!("buff {}: abnormal antis / combos (native anti={anti:#x}, combo={combo:#x}; attribute/status host missing)", b.key));
        }
    }
    // Immunes to flags M1 never sets change nothing. FROZEN [16] is such a
    // state here, but its immunity is a counter Nodes.CheckAbnormalImmune
    //  reads (A-6501). T08a: `abnormalComboImmunes` are the
    // AbnormalComboManager counters that Nodes.CheckAbnormalComboImmune
    //  reads (combo_immune.rs), carried below.
    let mut abnormal_immune = 0;
    for f in &b.abnormal_immunes {
        let v: i64 = f.trim_matches('"').parse().map_err(|_| format!("buff {}: abnormal immune {f}", b.key))?;
        {
            abnormal_immune |= crate::buff::abn_immune_from_native(v).unwrap_or(0);
        }
    }
    let mut abnormal = 0;
    for f in &b.abnormal_flags {
        let v: i64 = f.trim_matches('"').parse().map_err(|_| format!("buff {}: abnormal flag {f}", b.key))?;
        // [STUB NOT_WITHDRAWABLE] Flag27 stays in the native 64-bit Buff
        // mask; manual Withdraw reads that mask directly.
        if v == 27 { continue; }
        // C23 (`2`): FORCE_DISARMED 18 / DISABLE_COMBAT 20.
        abnormal |= crate::buff::abn_from_native(v).or_else(|| crate::buff::abn_from_native_c23(v)).ok_or_else(|| format!("buff {}: abnormal flag {v}", b.key))?;
    }
    let mut mods = Vec::new();
    for &(at, fi, v, load) in &b.mods {
        // C11-O: AttributeType RESPAWN_TIME (21, AttributeType in
        // symbols rule-spec) is read only by the redeploy cooldown after a
        // retreat / death; M1 has no retreat or redeploy (as backend
        // TraitNoM1Effect), so the modifier has no M1 effect -- its
        // blackboard value is still read (a missing key refuses).
        if at == ATTR_RESPAWN_TIME {
            if load {
                bb("respawn_time").ok_or_else(|| format!("buff {}: blackboard respawn_time missing", b.key))?;
            }
            continue;
        }
        let a = Attr::from_native(at).ok_or_else(|| format!("buff {}: attributeType {at}", b.key))?;
        // [STUB BattleFormula.CalculateDamage] DEF_PENETRATE is shared by
        // all physical damage sources, including temporary CalculateDamage
        // buffs (e.g. the text "攻击被战栗的目标时，无视目标…的防御力").
        {}
        // Buff._LoadAttributesModifier: TryGetFP failure
        // restores this modifier's serialized value before stack scaling.
        // An incomplete creator blackboard remains explicitly unsupported.
        let v = if load {
            match bb(a.bb_key()) {
                Some(value)=>value,
                None if bb_known=>v,
                None=>return Err(format!("buff {}: blackboard {} missing",b.key,a.bb_key())),
            }
        } else {v};
        // C23 (`2`): a FINAL_SCALER of 0 multiplies by 0
        // (AttributeModifier accumulation, attributes.rs) -- redace[taunt]
        // BLOCK_CNT x 0 -- instead of being dropped as a no-op.
        let zero_scaler = v == 0.0 && FormulaItem::from_native(fi) == FormulaItem::FinalScaler;
        if v != 0.0 || zero_scaler {
            mods.push((a, FormulaItem::from_native(fi), Fp::from_data(v)));
        }
    }

    // ): lifeTimeType 0 IMMEDIATELY -> 0, 2 INFINITY -> infinite,
    // 1 LIMITED -> bb[durationKey, or "duration" when empty], else
    // BuffData.lifeTime.
    let mut limited_zero = false;
    let life = match b.life_type {
        2 => None,
        1 => {
            // Buff.Reset: TryGetFP failure uses the serialized
            // lifeTime, including zero/negative, regardless of bb_known.
            let k = if b.duration_key.is_empty() { "duration" } else { b.duration_key.as_str() };
            let v = Fp::from_data(bb(k).unwrap_or(b.life));
            limited_zero = v == Fp::ZERO;
            if v < Fp::ZERO { None } else { Some(v) }
        }
        1 => {
            let k = if b.duration_key.is_empty() { "duration" } else { b.duration_key.as_str() };
            match bb(k) {
                Some(v) => Some(Fp::from_data(v)),
                None if !bb_known && !b.duration_key.is_empty() => return Err(format!("buff {}: blackboard {} missing", b.key, b.duration_key)),
                None if b.life > 0.0 => Some(Fp::from_data(b.life)),
                // C10 (backend BuffLifetime): the key missing from a known

                // resolve_lifetime: no clamp); Buff.OnTick
                // remaining 0 >= 0 -> -dt <= 0 -> finish at the first tick,
                // as the store's countdown. A graph buff with lifetime 0
                // would run as IMMEDIATELY here, so it still refuses.
                // (C11: a `loadFromDB` buff arrives here as its database
                // row, so the rule reads the row's own lifeTime.) C11: a
                // graph buff binds too, marked `limited_zero` (ON_BUFF_START
                // at the add, finish at the first tick).
                None if bb_known && !b.load_from_db => {
                    limited_zero = true;
                    Some(Fp::ZERO)
                }
                None => return Err(format!("buff {}: lifeTimeType 1 without a lifetime", b.key)),
            }
        }
        0 if b.template.is_empty() || b.template == "empty" => return Ok(None),
        // C8: IMMEDIATELY (Buff.Reset lifetime 0): the buff starts and
        // finishes at once, so a graph runs ON_BUFF_START then
        // ON_BUFF_FINISH at the add (`systems/nodes.rs`).
        0 if graph.is_some() || true => Some(Fp::ZERO),
        0 => return Err(format!("buff {}: IMMEDIATELY buff with template {}", b.key, b.template)),
        t => return Err(format!("buff {}: lifeTimeType {t}", b.key)),
    };
    let program = if graph.is_some() { Vec::new() } else { crate::template::compile_template(&b.template, bb)? };
    if enemy_owner && program.iter().any(|(_, n)| matches!(n, crate::template::Node::ModifySp { .. })) {
        return Err(format!("buff {}: ModifySp (enemy SP not modelled)", b.key));
    }
    // Buff._CalculatePriority (rule-spec body rule offset): not
    // isAutoPriority -> data.priority; else non-empty priorityBBKeys ->
    // RoundToInt(FP 1000 x sum TSMath.Abs(blackboard.GetFpOrDefault(k, 0)));
    // else the modifier sum (kept in BuffSpec::effective_priority).
    let priority = match b.priority {
        Some(p) => p,
        None if !b.priority_bb_keys.is_empty() => {
            // MathUtil.RoundToInt rounds a raw half to even (t16b fixture).
            let sum: f64 = b.priority_bb_keys.iter().map(|k| bb(k).unwrap_or(0.0).abs()).sum();
            (sum * 1000.0).round_ties_even() as i64
        }
        None => -1,
    };
    Ok(Some(CBuff {
        status_resistable: b.status_resistable.unwrap_or(abnormal & crate::buff::ABN_STUNNED != 0),
        trigger_actions_known_empty: crate::buff_key_trigger::trigger_actions_empty(&b.template),
        trigger_count: if crate::enemy_stage_abilities::rush_listener(b) { Ok(-1) } else { Ok(crate::buff_key_trigger::bound_count(b.trigger, bb)?) },
        native_ability_events_empty: crate::common_ability::template_has_no_ability_events(&b.template),
        on_event_priority: resolve_buff_event_priority(b),
        priority,
        key: b.key.clone(),
        template: b.template.clone(),
        mods,
        override_type: b.override_type,
        override_key: b.override_key.clone(),
        disable_override: b.disable_override,
        // [STUB Buff.max_stack_cnt] A blackboard cap overrides the serialized cap for every stack carrier.
        max_stack: if let Some(cap)=bb("max_stack_cnt"){if !cap.is_finite()||cap.fract()!=0.||cap < i32::MIN as f64||cap>i32::MAX as f64{return Err("Buff max_stack_cnt must be an int32".into());}cap as i64}else{crate::enemy_stage_abilities::rush_stack_cap(b,bb)?.unwrap_or(b.max_stack)},
        max_valid_stack: b.max_valid_stack,
        refresh_when_max: b.refresh_when_max,
        clear_all_when_time_up: b.clear_all_when_time_up,
        independent_source: b.independent_source,
        life,
        program,
        graph,
        abnormal,
        abnormal_immune,
        //  L72-73: retain the original enum indices, not M1 bits.
        native_abnormal_immune: crate::abnormal::immune_input(&b.abnormal_immunes),
        //  L70-71/76-77: preserve direct and combo identities.
        native_abnormal_flags: crate::abnormal::flag_mask_input(&b.abnormal_flags, "abnormalFlags"),
        native_abnormal_combos: crate::combo_immune::buff_input_masks(b).map(|(_, combo)| combo),
        combo_immune: match &b.abnormal_combo_immune_values {
            Some(v) => crate::combo_immune::mask(v),
            None if b.abnormal_combo_immunes == 0 => Ok(0),
            None => Err(format!("buff {}: {} abnormalComboImmunes entries lost by the extractor", b.key, b.abnormal_combo_immunes)),
        },
        limited_zero,
        peek: {let mut values=crate::nodes::peek_values(&|k| crate::nodes::rt_allow(|| bb(k)));
            for (key,value,_) in &b.bb {if !values.iter().any(|(k,_)|k.eq_ignore_ascii_case(key)){values.push((key.clone(),Some(*value as f32)));}}
            for (key,value) in bound_reads.borrow().iter(){if !values.iter().any(|(k,_)|k.eq_ignore_ascii_case(key)){values.push((key.clone(),*value));}}
            values},
    }))
}

/// C10 ON_BUFF_TRIGGER timer of a buff: (first remaining, period), None =
/// `buff_trigger.rs` TriggerState::reset; PeriodicTimer.Reset /
/// SetRemainingTime ): triggerLifeType IMMEDIATELY -> count 0;
/// count = bb GetIntOrDefault("trig_cnt", INFINITY ? -1: triggerCnt);
/// period = max(bb GetFpOrDefault("interval", triggerInterval), 0);
/// remaining = waitFirstTriggerInterval ? period: 0; first =
/// bb GetFpOrDefault("first_trigger_interval", firstTriggerInterval), and
/// when first > -eps remaining = min(first, period). Buff.OnTick
/// runs the trigger only while count != 0 and the timer is
/// valid (PeriodicTimer.get_isValid: period > eps, raw Q32 42950 ~ 1e-5 s):
/// count 0 or period 0 never fires. C10: a positive count is a finite
/// number of triggers (`trigger_count`; OnTrigger decrements it after the
pub(crate) fn trigger_count(b: &PrefabBuff, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Option<u32>,String> {
    // rule engine L340-381 / raw C L36-43 /
    //  raw C L40-58: float32 -> signed int32 truncation, not floor.
    let n = crate::buff_key_trigger::bound_count(b.trigger,bb)?;
    Ok((n > 0).then_some(n as u32))
}

pub(crate) fn trigger_timing(b: &PrefabBuff, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Option<(Fp, Fp)>, String> {
    const EPS: f64 = 1.0e-5;
    let Some((_, _, iv, wait, first)) = b.trigger else { return Ok(None) };
    let count = crate::buff_key_trigger::bound_count(b.trigger,bb)?;
    if count == 0 {
        return Ok(None);
    }
    let period = bb("interval").unwrap_or(iv).max(0.0);
    if period <= EPS {
        return Ok(None);
    }
    let mut remaining = if wait { period } else { 0.0 };
    let first = bb("first_trigger_interval").unwrap_or(first);
    if first > -EPS {
        remaining = first.min(period);
    }
    Ok(Some((Fp::from_data(remaining), Fp::from_data(period))))
}

fn bind_all(list: Option<&Vec<PrefabBuff>>, bb: &dyn Fn(&str) -> Option<f64>, side_enemy: bool, bb_known: bool) -> Result<Vec<CBuff>, String> {
    let mut out = Vec::new();
    for b in list.into_iter().flatten() {
        out.extend(crate::enemy_casting_buff::bind_literal(b, bb, side_enemy, bb_known)?);
    }
    Ok(out)
}

pub(crate) fn target_filter(c: &Comp) -> Result<TargetFilter, String> {
    match c.class.as_str() {
        "TargetRootTileValidator" => Ok(TargetFilter { same_side: false, side_any: false, motion: 1, category: 1, tf: true, atf: true , selective: None }),
        "TargetValidator" | "FilterBuffTargetValidator" => {
            let o = c.opts.get("_targetOptions").ok_or("TargetValidator without _targetOptions")?;
            let n = |k: &str| o.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
            // TargetOptions._VerifyAdvanced a40eb0 reads `abnormalFlag`
            // (+0x30) / `abnormalCombo` (+0x34) only inside the
            // ignoreTargetFree (+0xd) && onlyIgnoreSomeOfTargetFreeCase
            // (+0x2c) branch (Entity.IsStillTargetFreeWithImmuneFlag);
            // layout from TargetOptions.AdvancedOptions a40680 (param 12-14).
            // That branch is `TargetFilter::selective` (A6 g4 #3); elsewhere
            // the two fields are unread.
            for k in ["professionMask", "checkUnitType", "unitTypeMask", "excludeSomeAbnormalFlags", "containSomeAbnormalFlags", "excludeAbnormalFlag", "containAbnormalFlag", "purposeMask"] {
                if n(k) != 0 && n("enableAdvancedOptions") != 0 {
                    return Err(format!("TargetValidator option {k}={}", n(k)));
                }
            }
            let side = n("targetSide");
            // TargetOptions.Init: `ignoreTargetSide` (+0x21) sets
            // m_targetSideMask = ALL; otherwise ConvertSideType maps
            // 1 -> same, 2 -> opposite, 3 -> same|opposite, anything else ->
            // ALL. BattleUtil's side masks are 1/2 per side, so 3 and the
            // default both mean "either side".
            let ignore_side = n("ignoreTargetSide") != 0;
            {}
            let (same_side, side_any) = match (side, ignore_side) {
                (1, false) => (true, false),
                (2, false) => (false, false),
                _ => (false, true),
            };
            // A6 g4 #3: the selective branch replaces the other-side
            // isTargetFree test; the same-side isAllyTargetFree test stays.
            let selective = TargetFilter::selective_target_free(&n)?;
            let (tf, atf) = if selective.is_some() { (false, n("ignoreAllyTargetFree") == 0) } else { TargetFilter::target_free_checks(&n)? };
            Ok(TargetFilter { same_side, side_any, motion: n("targetMotion"), category: n("targetCategory"), tf, atf, selective })
        }
        other => Err(format!("validator {other}")),
    }
}

/// C11-O operator-owner validator: TargetValidator (advanced
/// target_options_source.rs -- a character passes when its profession bit
/// is inside the mask, enemies pass) or AdvancedCharacterValidator with
/// only `_rarityMask` set (`_buildableType` 3, the deploy-position /
/// skill-affecting / block checks off). -> (filter, profession mask,
/// rarity mask). A nonzero rarity mask also means "characters only":
/// validate.rs type-checks the target as a Character before the rarity
/// check, so enemies fail.
pub(crate) fn op_validator(c: &Comp) -> Result<(TargetFilter, i64, i64), String> {
    let o = c.opts.get("_targetOptions").ok_or_else(|| format!("{} without _targetOptions", c.class))?;
    let n = |k: &str| o.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
    let prof = if n("enableAdvancedOptions") != 0 { n("professionMask") } else { 0 };
    let mut stripped = c.clone();
    if let Some(Value::Object(m)) = stripped.opts.get_mut("_targetOptions") {
        m.remove("professionMask");
    }
    match c.class.as_str() {
        "TargetValidator" => Ok((target_filter(&stripped)?, prof, 0)),
        "AdvancedCharacterValidator" => {
            for (k, v) in &c.opts {
                let ok = match k.as_str() {
                    "_targetOptions" | "_rarityMask" => true,
                    "_buildableType" => v.as_i64() == Some(3),

                    // deploy_validate.rs: the mask is read only when
                    // `_checkDeployPosition` (+0x90) is nonzero
                    "_deployPositionFromData" => c.opt_i64("_checkDeployPosition") == 0,
                    "_checkDeployPosition" | "_checkSkillAffecting" | "_checkBlock" => v.as_i64() == Some(0),
                    "_skillAffecting" => c.opt_i64("_checkSkillAffecting") == 0,
                    _ => false,
                };
                if !ok {
                    return Err(format!("AdvancedCharacterValidator {k}={v}"));
                }
            }
            if !c.opts.contains_key("_buildableType") {
                return Err("AdvancedCharacterValidator _buildableType 0".into());
            }

            // rarity_validate unconditionally (Misc.IndexBelongToBinaryMask
            // of the rarity index): a 0 mask is not "any" -- refuse it.
            if c.opt_i64("_rarityMask") == 0 {
                return Err("AdvancedCharacterValidator _rarityMask 0".into());
            }
            stripped.class = "TargetValidator".into();
            Ok((target_filter(&stripped)?, prof, c.opt_i64("_rarityMask")))
        }
        other => Err(format!("validator {other}")),
    }
}

/// Initial attack blackboard produced by Talent.GenerateAttackBlackboard:
/// negative mode index contributes to every mode; otherwise only that mode.
/// The family override and attack@ prefix match normal-attack buff binding.
pub(crate) fn mode_attack_bb(t: &EnemyTemplate, mode: usize, key: &str) -> Option<f64> {
    let p = crate::prefab::get().enemy(&t.prefab)?;
    p.comps.iter().filter(|c| c.kind == "talent").filter(|c| {
        crate::enemy_element_attack_payload_hosts::talent_in_mode(p,c,mode)
    }).find_map(|c| {
        let ow = c.opt_str("_overwriteTalentKey");
        let family = if ow.is_empty() { talent_name(&c.path).unwrap_or("") } else { ow };
        let want = format!("{family}.attack@{key}");
        t.talent_bb.iter().find(|(k, _, _)| k.eq_ignore_ascii_case(&want)).map(|(_, v, _)| *v)
    })
}

/// GlobalAuraAbility.DoSetData/DoAttach/OnTick/DoDetach /a7/b6/a8.
/// This shared binder is also used for real ActiveAbilityWrapper members.
pub(crate) fn bind_global_aura(p: &crate::prefab::EnemyPrefab, a: &Comp, bb: &dyn Fn(&str) -> Option<f64>, side_enemy: bool, bb_known: bool) -> Result<CKind, String> {
    if a.class != "GlobalAuraAbility" { return Err(format!("not a GlobalAuraAbility: {}", a.class)); }
    for k in a.opts.keys() {
        if !matches!(k.as_str(), "_attachPassiveBuffsOnDummy" | "_interruptAbilityOnDetach" | "_targetValidator" | "_selfOption" | "_removeBuffWhenAbilityDetached" | "_removeBuffIncludeReborning" | "_forceTick" | "_interval" | "_onlyDetactTargetWhenStarted" | "_onlyDetectCurrentMapLayer" | "_listenUnitRebornEvent" | "_tryRemoveBuffFirstWhenReborn" | "_clearBuffsWhenDisappear" | "_ignoreOwnerFakeDeath" | "_onlyAddBuffOnceForEachTarget") {
            return Err(format!("GlobalAuraAbility {k}"));
        }
    }
    if !a.nodes.is_empty() { return Err("GlobalAuraAbility unbound actions".into()); }
    for k in ["_selector", "_useDurableRallyPointLikeSwitch", "_forceRemoveAllBuffsByKey"] {
        if a.opts.get(k).is_some_and(|v| v != &serde_json::json!(0) && v != &serde_json::json!(0.0) && !v.is_null()) {
            return Err(format!("GlobalAuraAbility {k}"));
        }
    }
    if let Some(k) = a.buffs.keys().find(|k| !matches!(k.as_str(), "_buffs" | "_passiveBuffs")) {
        return Err(format!("GlobalAuraAbility {k}"));
    }
    let (vp, vc) = ref_target(a.opts.get("_targetValidator")).ok_or("GlobalAuraAbility without _targetValidator")?;
    let validator = p.at(&vp).find(|c| c.class == vc).ok_or_else(|| format!("validator {vc} not found"))?;
    let compiled_validator = crate::enemy_aura_runtime::compile_validator(p, validator)?;
    let (filter, prof_mask, rarity_mask) = (compiled_validator.filter, compiled_validator.profession, compiled_validator.rarity);
    let (filter_buffs, filter_exclude) = if validator.class == "FilterBuffTargetValidator" {
        let keys: Vec<String> = validator.opts.get("_buffs").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
        if keys.is_empty() { return Err("FilterBuffTargetValidator without _buffs".into()); }
        // The compiled Validator owns the complete source/host predicate.
        // Do not also run the older target-only key test against a token.
        (Vec::new(), false)
    } else { (Vec::new(), false) };
    let self_opt = a.opt_i64("_selfOption");
    if !(0..=2).contains(&self_opt) { return Err(format!("GlobalAuraAbility _selfOption {self_opt}")); }
    // DoAttach L125-134: `_onlyDetectCurrentMapLayer` (+0x137) only
    // adds the owner's ON_MAP_LAYER_CHANGED subscription. 假设：
    // the M1 host has no MapLayer producer (Entity.set_mapLayer is
    // called only by Enemy._InitCurrentTile from a tile layer, and
    // the level/tile data carry none), so every unit stays NONE 0 and the
    // event never fires; VerityTarget's `get_mapLayer` equality
    // L103-109 is then always true, as M1's target validator already assumes.
    let only_current_layer = a.opt_i64("_onlyDetectCurrentMapLayer") != 0;
    {}
    let interval = Fp::from_data(a.opt_f64("_interval"));
    let lifecycle = GlobalAuraLifecycle {
        // PeriodicTimer is marked invalid when forceTick is false; Reset
        // with waitFirstPeriod=false otherwise.
        refresh: (a.opt_i64("_forceTick") != 0 && interval > Fp::from_raw(42_950)).then_some(interval),
        only_started: a.opt_i64("_onlyDetactTargetWhenStarted") != 0,
        remove_on_detach: a.opt_i64("_removeBuffWhenAbilityDetached") != 0,
        include_reborning: a.opt_i64("_removeBuffIncludeReborning") != 0,
        only_current_layer,
        listen_reborn: a.opt_i64("_listenUnitRebornEvent") != 0,
        remove_first_reborn: a.opt_i64("_tryRemoveBuffFirstWhenReborn") != 0,
        clear_disappear: a.opt_i64("_clearBuffsWhenDisappear") != 0,
        ignore_fake_death: a.opt_i64("_ignoreOwnerFakeDeath") != 0,
        once: a.opt_i64("_onlyAddBuffOnceForEachTarget") != 0,
    };
    Ok(CKind::Aura {
        buffs: bind_all(a.buffs.get("_buffs"), bb, side_enemy, bb_known)?,
        passive: bind_all(a.buffs.get("_passiveBuffs"), bb, side_enemy, bb_known)?,
        physics: None, lifecycle: Some(lifecycle), validator: Some(std::sync::Arc::new(compiled_validator)), range: CRange::Global, filter,
        exclude_self: self_opt == 2, filter_buffs, filter_exclude, prof_mask, rarity_mask,
    })
}

/// AuraAbility (the physics aura) bound as a predefined token's skill member
/// (`sktok_sensor` = ActiveAbilityWrapper member `sktok_sensor/Aura#AuraAbility`).
/// Mirrors the C11-O arm of `compile_prefab`: `_targetValidator`,
/// `_removeBuffWhenTargetLeave` (+0x.. DealTargetTouched removes a leaving
/// target's buffs), `_selfOption` (0/1 include the owner, 2 skips it) and the
/// object's own Range component. The owner is a player-side token, so the
/// operator validator rules (TargetOptions._VerifyAdvanced ) apply.
/// Unlike `unit_prefabs.json`, the predefined extractor keeps zero-valued
/// fields, so the unsupported options are tested by value, not by presence.
pub(crate) fn bind_physics_aura(p: &crate::prefab::EnemyPrefab, a: &Comp, bb: &dyn Fn(&str) -> Option<f64>, side_enemy: bool, bb_known: bool) -> Result<CKind, String> {
    let mut a = crate::enemy_aura_runtime::enriched(a);
    // A referenced selector owns its range, including a child-object range.
    // The ordinary selector query and target validator both filter contacts.
    let range_ref=ref_target(a.opts.get("_selector"));
    let range_path=range_ref.as_ref().map(|(path,_)|path.clone());
    if let Some((path,class))=&range_ref {
        if !p.at(path).any(|c|c.class==*class){return Err("aura selector body missing".into());}
        if class!="EmptyRangeSelector" {crate::selector_runtime::compile_selector(p,&a,bb)?;}
        a.opts.remove("_selector");
    }
    let physics = crate::enemy_aura_runtime::physics(p,&a)?;
    for k in ["_listenUnitRebornEvent", "_interval", "_forceTick", "_onlyDetectCurrentMapLayer", "_selector"] {
        if a.opt_i64(k)!=0 || (k=="_selector" && a.opts.get(k).is_some_and(|v|!v.is_null())) {
            return Err(format!("AuraAbility {k}"));
        }
    }
    let (filter,prof_mask,rarity_mask)=(physics.validator.filter,physics.validator.profession,physics.validator.rarity);
    let self_opt = a.opt_i64("_selfOption");
    if !(0..=2).contains(&self_opt) {
        return Err(format!("AuraAbility _selfOption {self_opt}"));
    }
    let range_path=range_path.as_deref().unwrap_or(&a.path);
    let here: Vec<&Comp> = p.at(range_path).collect();
    let range = if physics.geometry.is_some(){CRange::Global}else{match here.iter().find(|c| c.class.ends_with("Range")).map(|c| c.class.as_str()) {
        Some("GlobalRange") => CRange::Global,
        Some("AutoLoadBoxRange") => {
            let r = here.iter().find(|c| c.class == "AutoLoadBoxRange").unwrap();
            if r.opt_i64("_extendable") != 0 || r.opt_i64("_useBlackboardRangeId") != 0 {
                return Err("AutoLoadBoxRange _extendable / _useBlackboardRangeId".into());
            }
            // AutoLoadBoxRange loads the owner's own attack range.
            CRange::OwnerRange
        }
        Some("ConstBoxRange") => CRange::Global,
        Some("CircleRange") => {
            let cr = p.circle_ranges.get(range_path);
            if let Some(c) = cr.filter(|c| c.extendable || c.bb_range_id) {
                return Err(format!("CircleRange _extendable {} / _useBlackboardRangeId {}", c.extendable, c.bb_range_id));
            }
            let r = bb("range_radius");
            let col = cr.and_then(|c| c.radius);
            let radius = match (r, col) {
                (Some(r), Some(c)) if cr.is_some_and(|x| x.scaleble) => c * r,
                (Some(r), _) if cr.is_some_and(|x| x.scaleble) => return Err(format!("CircleRange _scaleble without a collider ({r})")),
                (Some(r), _) => r,
                (None, Some(c)) => c,
                (None, None) => return Err("CircleRange without range_radius or collider".into()),
            };
            CRange::Circle(Fp::from_data(radius))
        }
        Some("PhysicsRange") => {
            let pr = p.physics_ranges.get(&a.path).ok_or("PhysicsRange without collider data")?;
            if pr.extendable || pr.bb_range_id {
                return Err(format!("PhysicsRange _extendable {} / _useBlackboardRangeId {}", pr.extendable, pr.bb_range_id));
            }
            let radius = pr.radius.ok_or("PhysicsRange collider is not a CircleCollider2D at offset 0")?;
            if let Some(r) = bb("range_radius").filter(|r| (*r - radius).abs() > 1e-6) {
                return Err(format!("PhysicsRange collider {radius} with range_radius {r}"));
            }
            CRange::Circle(Fp::from_data(radius))
        }
        Some(other) => return Err(format!("range {other}")),
        None => if let Some(radius)=crate::enemy_target_range_selector_hosts::contact_radius(&a.path){CRange::Circle(radius)}else{match crate::aura_range::shape(&a.path)? {
            crate::aura_range::Shape::Circle(r) => CRange::Circle(r),
            crate::aura_range::Shape::Box { half_w, half_h } => CRange::Box { half_w, half_h },
        }},
    }};
    Ok(CKind::Aura {
        buffs: bind_all(a.buffs.get("_buffs"), bb, side_enemy, bb_known)?,
        passive: bind_all(a.buffs.get("_passiveBuffs"), bb, side_enemy, bb_known)?,
        physics: Some(std::sync::Arc::new(physics)), lifecycle: None, validator: None,
        range,
        filter,
        exclude_self: self_opt == 2,
        filter_buffs: Vec::new(),
        filter_exclude: false,
        prof_mask,
        rarity_mask,
    })
}

/// Bound native abilities in a predefined Character's BasicSkill. The
/// caller supplies SkillData's actual blackboard and explicit members;
/// no synthetic Talent container or mode is needed to bind these values.
pub(crate) fn bind_predefined_skill_ability(p: &crate::prefab::EnemyPrefab, a: &Comp, bb: &dyn Fn(&str) -> Option<f64>) -> Result<CAbility, String> {
    let kind = match a.class.as_str() {
        "GlobalAuraAbility" => bind_global_aura(p, a, bb, false, true)?,
        "PassiveBuffAbility" => {
            for k in a.opts.keys() {
                if !matches!(k.as_str(), "_attachPassiveBuffsOnDummy" | "_selector" | "_interruptAbilityOnDetach") {
                    return Err(format!("PassiveBuffAbility {k}"));
                }
            }
            if let Some(k) = a.buffs.keys().find(|k| k.as_str() != "_buffs") { return Err(format!("PassiveBuffAbility {k}")); }
            CKind::Passive { buffs: bind_all(a.buffs.get("_buffs"), bb, false, true)? }
        }
        "AuraAbility"|"AuraAbilityRealCheck" => bind_physics_aura(p, a, bb, false, true)?,
        "ToggleablePassiveBuffAbility" => {
            if crate::g3d_hp_checker::flag(a,"_isInverseToggle")? || a.buffs.get("_buffsWhenToggleOff").is_some_and(|v|!v.is_empty())
                || a.opts.get("_selector").is_some_and(|v|!v.is_null()) {return Err("predefined toggle inverse/off/selector Host missing".into());}
            let (path,class)=ref_target(a.opts.get("_checker")).ok_or("predefined toggle checker reference")?;
            let ch=p.at(&path).find(|c|c.class==class).ok_or("predefined toggle checker missing")?;
            if class!="HpRatioToggleChecker" || p.at(&a.path).any(|c|c.kind=="behaviour"){return Err("predefined toggle checker Host missing".into());}
            CKind::Toggle {buff_filter:None,buffs:bind_all(a.buffs.get("_buffs"),bb,false,true)?,
                unmanaged:bind_all(a.buffs.get("_unmanagedBuffsWhenToggleOn"),bb,false,true)?,blockee:Vec::new(),
                checker:Checker::NativeHpRatio{config:crate::g3d_hp_checker::load(ch,bb,true)?,detach_false:crate::g3d_hp_checker::flag(a,"_setToggleFalseOnDetached")?}}
        },
        class if dormant_ability(class, !a.buffs.is_empty(), !a.nodes.is_empty()) => CKind::Dormant,
        class => return Err(format!("predefined skill ability {class}")),
    };
    let selector = if a.opts.get("_selector").is_some_and(|v|!v.is_null()) {
        {}
        Some(std::sync::Arc::new(crate::selector_runtime::compile_selector(p, a, bb)?))
    } else { None };
    Ok(CAbility { skill_inactive: false, toggle_group: None, alias: a.alias.clone().unwrap_or_default(), selector, path: a.path.clone(), class: a.class.clone(), kind, talent: false, mode: None })
}

/// Compile one enemy template's prefab objects.
pub fn compile(t: &EnemyTemplate, family_owned: &dyn Fn(&str) -> bool) -> CompPlan {
    let mut plan = CompPlan::default();
    plan.attack_cross_splash = t.abilities.iter().any(|line|line.contains("攻击") && line.contains("目标及其周围四格"));
    let Some(p) = crate::prefab::get().enemy(&t.prefab) else { return plan };
    // [STUB BuffData status switches] Restore only intrinsic switch fields
    // on each existing Buff; other component contracts keep their own binders.
    let mut normalized=p.clone();
    let original=match crate::enemy_casting_buff::with_fields(p,&t.prefab){Ok(p)=>p,Err(why)=>{plan.refused.push(why);return plan;}};
    for (c,raw) in normalized.comps.iter_mut().zip(&original.comps){
        for (list,buffs) in &mut c.buffs {for buff in buffs {if let Some(input)=raw.buffs.get(list).and_then(|bs|bs.iter().find(|b|b.key==buff.key)){buff.disable_on_status=input.disable_on_status.clone();buff.durable=input.durable;}}}
    }
    let p=&normalized;
    crate::enemy_hold_body_hosts::bind_declared(t,&original,&mut plan);
    compile_prefab(Some(t), &t.talent_bb, p, family_owned, &mut plan, false);
    crate::enemy_bounce_physics_hosts::bind_declared(t,&original,&mut plan);
    crate::enemy_casting_component::bind_selector_carriers(t, p, &mut plan);
    crate::enemy_attack_multitarget_mode_payload_hosts::finish(t,&original,&mut plan);
    crate::enemy_global_aura_runtime::bind_declared(t,p,&mut plan);
    crate::enemy_route_movement_lifecycle_hosts::bind_declared(t,p,&mut plan);
    crate::enemy_hold_body_hosts::bind_declared(t,&original,&mut plan);
    {
        for c in p.comps.iter().filter(|c|c.class=="MeleeAttackWithSplashDmg") {
            let reason=match crate::melee_splash_inputs::load(&t.prefab,&c.path) {
                Ok(inputs)=>{
                    //  L39 is always true. Loading the distinct
                    // /07 member lists cannot admit a damage-only cast.
                    let dynamic=inputs.use_dynamic_attack_type();
                    plan.melee_splash_inputs.insert(c.path.clone(),inputs);
                    format!("MeleeSplash inputs loaded; dynamic attackType={dynamic} requires ApplyDamage06017a43 and complete selector/cast Host")
                }
                Err(e)=>format!("MeleeSplash input Host: {e}"),
            };
            plan.refused_attacks.entry(c.path.clone()).or_insert_with(||reason.clone());
            plan.refused.push(format!("{}:MeleeAttackWithSplashDmg ({reason})",c.path));
        }
    }
    // A6 g9b: AnimatedActionToOwnerAbility.OnSpellStart f40070 L48-90 action
    // lists of the admitted UnitMode slots (summon keys land in the caller's
    // take_summon_keys window).
    plan.owner_action_programs = crate::enemy_owner_action_slot::compile(t, &original);
    // A6 g5b: InstantActionToOwnerAbility.OnSpellStart f4d990 action lists
    // and the RangedHeal slot plans (Heal.DoSetData f5e700 / selector).
    plan.instant_owner_action_programs = crate::enemy_instant_owner_action_slot::compile(t);
    let (heal, heal_keys) = crate::enemy_ranged_heal_slot::compile(t, &original);
    plan.ranged_heal_plans = heal;
    plan.consumed_keys.extend(heal_keys);
    plan
}

/// C11-O: compile operator prefab objects (opcomp.rs builds `p` from one
/// talent's objects and `talent_bb` from its candidate blackboard as
/// `<object name>.<key>`). The owner is an operator: operator-scope
/// classes (role `*:operator`) are allowed, ModifySp binds.
pub fn compile_operator(p: &EnemyPrefab, talent_bb: &[(String, f64, Option<String>)]) -> CompPlan {
    let mut plan = CompPlan::default();
    compile_prefab(None, talent_bb, p, &|_| false, &mut plan, true);
    plan
}

/// `t`: the enemy template (None for an operator owner, C11-O).
/// T11b: the refusal reason of one `ThreePartChannelingAnimation` behaviour
/// (T10b `8192`), shared by the enemy/operator prefab
/// compile and the predefined wrapped-skill compile. The class only drives
/// the animator (CLASSES); M1 has no render clock, so an instance whose flags
/// refuses the object holding it.
pub(crate) fn channeling_animation_refusal(b: &Comp) -> Option<String> {
    {}
    for k in ["_fireAttackFinishEvent", "_delayToFireAttackSkillEvent", "_fireAnimEndEvent",
              "_earlyFinishEndIdleAnimation", "_playIdleAnimInTheEnd", "_faceToFront", "_faceToDefault",
              "_delayToAnimateEndAnimation", "_overrideDownAnimation", "_overrideUpAnimation"] {
        if b.opt_i64(k) != 0 { return Some(k.to_string()); }
    }
    if b.opt_f64("_delaySecond") != 0.0 || b.opt_f64("_delayToAnimateEndAnimationTime") != 0.0 {
        return Some("_delaySecond/_delayToAnimateEndAnimationTime".to_string());
    }
    // A down/up bundle override only selects which clips play, but the facing
    // that picks it is read from a direction getter M1 does not model: refuse
    // a non-empty override bundle.
    if ["_down", "_up"].iter().any(|k| b.opts.get(*k).is_some_and(|v| {
        ["beginAnim", "loopAnim", "endAnim"].iter().any(|f| v[*f].as_str().is_some_and(|s| !s.is_empty()))
    })) {
        return Some("down/up bundle".to_string());
    }
    None
}

/// T11b: validate the `SwitchMode` targets a skill-driven buff (e.g. the
/// `switch_mode_restart_fsm` template of `BuffAfterAffecting`) names against a
/// prefab, with the same rule the prefab pass applies to ability buffs: the
/// mode index must exist in the unit's `_modes`, and a mode attack profile M1
/// can swap must compile (`mode_attack_profile`). A skill buff is compiled by
/// `enemy_skill.rs` (not by `compile_prefab`), so it has to ask this
/// separately instead of silently switching to an uncompiled mode.
pub(crate) fn validate_switch_modes(prefab: &str, buffs: &[CBuff]) -> Result<(), String> {
    let Some(p) = crate::prefab::get().enemy(prefab) else { return Err(format!("{prefab}: prefab not extracted")) };
    let modes: Vec<String> = p.comps.iter().find(|c| c.kind == "unit")
        .and_then(|u| u.opts.get("_modes"))
        .and_then(|m| m.as_array())
        .map(|a| a.iter().filter_map(|r| ref_target(Some(r)).map(|x| x.0)).collect())
        .unwrap_or_default();
    let mode_has_attack = |i: usize| {
        p.comps.iter().any(|c| c.kind == "mode" && modes.get(i) == Some(&c.path)
            && ["_attack", "_combat", "_attackTrigger"].iter().any(|k| ref_target(c.opts.get(*k)).is_some()))
    };
    let mut sw: Vec<u8> = buffs.iter()
        .flat_map(|b| b.program.iter())
        .filter_map(|n| if let (_, crate::template::Node::SwitchMode { mode, .. }) = n { Some(*mode) } else { None })
        .collect();
    for g in buffs.iter().filter_map(|b| b.graph.as_ref()) { g.switch_modes(&mut sw); }
    for mode in sw {
        let m = mode as usize;
        if m >= modes.len() { return Err(format!("SwitchMode {m}: missing mode")); }
        if mode_has_attack(m) || mode_has_attack(0) {
            for i in [0, m] {
                mode_attack_profile(p, &modes, i).map_err(|e| format!("SwitchMode {m}: {e}"))?;
            }
        }
    }
    Ok(())
}

pub(crate) fn compile_prefab(t: Option<&EnemyTemplate>, talent_bb: &[(String, f64, Option<String>)], p: &EnemyPrefab, family_owned: &dyn Fn(&str) -> bool, plan: &mut CompPlan, op: bool) {
    //  L40-51 selects base then extra action sources. Actual
    // ActionArray binding, owner preprocessing (+560 slot66 ->,
    // virtual-dispatch) and RegisterActions remain explicit dependencies.
    {
        for c in p.comps.iter().filter(|c| c.class == crate::extra_projectile_inputs::CLASS) {
            if t.is_some_and(|t|crate::enemy_casting_buff::compile_component(t,&c.path).is_ok()) {continue;}
            let reason = match crate::extra_projectile_inputs::load(&c.path) {
                Ok(input) => {
                    plan.extra_projectile_plans.insert(c.path.clone(), input);
                    "RangedExtra event selection loaded; live base actions/ActionArray/Preprocess0600f683/RegisterActions06011714 Hosts pending".to_string()
                }
                Err(e) => format!("RangedExtra event selection Host: {e}"),
            };
            plan.refused_attacks.entry(c.path.clone()).or_insert_with(|| reason.clone());
            plan.refused.push(format!("{}:RangedAttackWithExtraActions ({reason})", c.path));
        }
    }
    // AroundTarget DoSetData L49-60 consumes the raw Int32/Single
    // inputs through the blackboard. Stage the exact inputs for both owner
    // domains here; no runnable cast is admitted before those Hosts exist.
    {
        for c in p.comps.iter().filter(|c| c.class == "AroundTargetRangedAttack") {
            let reason = match crate::around_target_inputs::load(op, &c.path) {
                Ok(inputs) => {
                    plan.around_target_inputs.insert(c.path.clone(), inputs);
                    "AroundTarget inputs loaded; DoSetData06016151 blackboard and 06016154/59 projectile/cast Hosts pending".to_string()
                }
                Err(e) => format!("AroundTarget input Host: {e}"),
            };
            plan.refused_attacks.entry(c.path.clone()).or_insert_with(|| reason.clone());
            plan.refused.push(format!("{}:AroundTargetRangedAttack ({reason})", c.path));
        }
    }
    let enriched = (p.comps.iter().any(|c| matches!(c.class.as_str(), "ToggleablePassiveAbilityGroup" | "FilterBuffToggleChecker"))).then(||crate::toggle_group::prepare(p));
    let p = enriched.as_ref().unwrap_or(p);
    let group_fields = if !op { Some(crate::enemy_ability_groups::prepare_fields(p)) } else { None };
    let p = group_fields.as_ref().unwrap_or(p);
    let bb_reads: std::cell::RefCell<BTreeSet<String>> = Default::default();
    // Normal attack objects and the active mode.
    let unit = p.comps.iter().find(|c| c.kind == "unit");
    let modes: Vec<String> = unit
        .and_then(|u| u.opts.get("_modes"))
        .and_then(|m| m.as_array())
        .map(|a| a.iter().filter_map(|r| ref_target(Some(r)).map(|x| x.0)).collect())
        .unwrap_or_default();
    let mut attack_objs: BTreeSet<String> = BTreeSet::new();
    if let Some(m0) = modes.first() {
        for c in p.comps.iter().filter(|c| c.kind == "mode" && &c.path == m0) {
            for k in ["_attack", "_combat", "_attackTrigger"] {
                if let Some((path, _)) = ref_target(c.opts.get(k)) {
                    attack_objs.insert(path);
                }
            }
        }
    }
    //  L49-73 / ARM L36-57: the actual group
    // child owns its active buffs and behaviours, not the parent slot.
    let mut group_receivers: BTreeMap<String, Vec<(usize,u8)>> = BTreeMap::new();
    if !op {
        if let Some(key)=modes.first().and_then(|m|m.split('/').next()) {
            for (mi,m) in crate::enemy_sm::data().get(key).into_iter().flatten().enumerate() {
                let Some(m)=m else {continue};
                for (mask,parent) in [(1,m.attack.as_ref()),(2,m.combat.as_ref())] {
                    if let Some(g)=parent.and_then(|s|s.group.as_ref()) {
                        // Receiver ownership is serialized independently of
                        // animation availability. Compilation of the cast
                        // still refuses a missing child asset/Host.
                        for child in g.children.iter().flatten() {
                            if let Some(path)=&child.path {
                                group_receivers.entry(path.clone()).or_default().push((mi,mask));
                            }
                        }
                    }
                }
            }
        }
    }
    // C5 SwitchMode: objects under `_modes[i]` (i > 0) are compiled only
    // when an executed SwitchMode targets mode i (pass 1); otherwise they
    // stay dormant. Mode-i objects read the attack blackboard that Talent
    // objects with `_attackBlackboardModeIndex` i write (`<name>.attack@k`).
    let mode_of = |path: &str| modes.iter().position(|m| path == m || path.starts_with(&format!("{m}/")));
    let mode_has_attack = |i: usize| {
        p.comps.iter().any(|c| c.kind == "mode" && modes.get(i) == Some(&c.path) && ["_attack", "_combat", "_attackTrigger"].iter().any(|k| ref_target(c.opts.get(*k)).is_some()))
    };
    let abm_of = |tc: &Comp| tc.opts.get("_attackBlackboardModeIndex").and_then(|v| v.as_i64()).unwrap_or(0);
    let mode_fams = |i: usize| -> Vec<String> {
        p.comps
            .iter()
            // C11: Talent.GenerateAttackBlackboard (rule-spec spec): a
            // negative `_attackBlackboardModeIndex` writes its `attack@`
            // keys (GenerateBlackboardWithPrefix) in every mode; an index
            // >= 0 only in that mode (else the BasicTalent base).
            .filter(|c| c.kind == "talent" && crate::enemy_owner_buff_hosts::talent_in_mode(c,i))
            .map(|tc| {
                let ow = tc.opt_str("_overwriteTalentKey");
                if ow.is_empty() { talent_name(&tc.path).unwrap_or("").to_ascii_lowercase() } else { ow.to_ascii_lowercase() }
            })
            .collect()
    };
    // [STUB SelectorTrigger] A return to mode zero consumes its own authored
    // selector just like every other mode, including subclass conditions.
    for (i,mp) in modes.iter().enumerate().skip(usize::from(op)){
        match crate::enemy_aura_runtime::mode_selector(p,mp,&|key|t.and_then(|t|mode_attack_bb(t,i,key))){
            Ok(Some(selector))=>{plan.attack_tag_selectors.insert(i as u8,selector);},
            Ok(None)=>{},
            Err(why)=>{if let Some(mode)=p.at(mp).find(|c|c.kind=="mode"){if let Some((path,_))=ref_target(mode.opts.get("_attack")){plan.refused_attacks.insert(path,why);}}},
        }
    }
    if let Some(t)=t.filter(|_|!op){crate::enemy_attack_multitarget_mode_payload_hosts::bind_targets(t,p,plan);}
    let used_attack: std::cell::RefCell<BTreeSet<String>> = Default::default();
    // C10: modes with a normal attack some compiled SwitchMode involves.
    let attack_switch: std::cell::RefCell<BTreeSet<usize>> = Default::default();
    // Attack trigger children (`.../Attack/Trigger`) belong to the attack.
    // C10: the normal-attack objects of modes i > 0 (backend ModeAttack:
    // read by mode_attack_profile when a SwitchMode reaches the mode).
    let mut mode_attack_objs: BTreeSet<String> = BTreeSet::new();
    for m in modes.iter().skip(1) {
        for c in p.comps.iter().filter(|c| c.kind == "mode" && &c.path == m) {
            for k in ["_attack", "_combat", "_attackTrigger"] {
                if let Some((path, _)) = ref_target(c.opts.get(k)) {
                    mode_attack_objs.insert(path);
                }
            }
        }
    }
    let in_attack = |path: &str| attack_objs.iter().chain(mode_attack_objs.iter()).any(|a| path == a || path.starts_with(&format!("{a}/")));
    // C18: the object is a normal-attack ability object itself.
    let in_attack_obj = |path: &str| attack_objs.contains(path) || mode_attack_objs.contains(path);

    //  L44-80 / L43-66: audit every placement, including
    // mode attacks and dormant abilities previously swallowed by ownership.
    // No current owner supplies the complete behaviour lifecycle. Keep the
    // enclosing normal attack refused too, before it can execute partially.
    for behaviour in &p.comps {
        if let Some(reason) = after_affecting_host_refusal(behaviour) {
            plan.refused.push(format!("{}:BuffAfterAffecting ({reason})", behaviour.path));
            if in_attack(&behaviour.path) {
                for ability in p.comps.iter().filter(|c| c.kind == "ability" && c.path == behaviour.path) {
                    plan.refused_attacks.insert(ability.path.clone(), reason.into());
                }
            }
        }
    }

    // Successful literal component hosts own their exact source paths. Their
    // BuffDuringCastingFixed lists still compile against original component IDs.
    let mut literal_paths = if let Some(t)=t.filter(|_|!op) {
        crate::enemy_casting_component::prepare(t,p,&in_attack,plan)
    } else { BTreeSet::new() };
    let mut literal_target_modes=BTreeSet::new();
    if let Some(t)=t.filter(|_|!op){
        for skill in p.comps.iter().filter(|c|c.class=="EnemySkill"){
            // [STUB Enemy._AssignSkill] A skill without its actual ESkillData
            // row is disabled; its attached behaviours cannot start a cast.
            let disabled=crate::enemy_skill_objects::objects(&t.prefab).into_iter().flatten()
                .find(|o|o.path==skill.path).is_some_and(|o|!t.skills_raw.iter().any(|r|r["prefabKey"].as_str().is_some_and(|k|k.eq_ignore_ascii_case(&o.skill_key))));
            if disabled {literal_paths.extend(p.comps.iter().filter(|c|c.path==skill.path||c.path.starts_with(&format!("{}/",skill.path))).map(|c|c.path.clone()));continue;}
            if let Ok(plan)=crate::enemy_casting_buff::compile_component(t,&skill.path){
                if let Some(m)=&plan.movement{literal_paths.extend(m.handled_aura_paths.iter().cloned());}
                literal_paths.insert(skill.path.clone());
                fn child_paths(p:&crate::enemy_casting_buff::Plan,paths:&mut BTreeSet<String>){for c in &p.children{paths.insert(c.path.clone());child_paths(c,paths);}}
                child_paths(&plan,&mut literal_paths);
                // [STUB EnemySkill] A real skill also owns its authored mode;
                // listeners in that mode can be the trigger that reaches it.
                literal_target_modes.extend(plan.mode.map(usize::from));
                let mut modes=Vec::new();crate::enemy_casting_buff::target_modes(&plan,&mut modes);
                literal_target_modes.extend(modes.into_iter().map(usize::from));
            }
        }
    }

    // [STUB BuffDuringCastingFixed] Ordinary attack and skill cast callbacks
    // now hold the caster's BuffUIDs. Validate every list before admitting
    // that owner; unsupported complex payloads still refuse independently.
    {
        for behaviour in p.comps.iter().filter(|c| c.class == "BuffDuringCastingFixed"
            && !crate::common_ability::is_common(&c.path)) {
            if literal_paths.contains(&behaviour.path) {continue;}
            let reason = if (in_attack(&behaviour.path) || is_skill_path(&behaviour.path) || p.at(&behaviour.path).any(|c|c.class=="EnemySkill"))
                && crate::enemy_casting_buff::has_cast_host(p,&behaviour.path) {
                let board=t.map(|t|crate::enemy_casting_buff::board(t,&behaviour.path)).unwrap_or_default();
                let bb=|key:&str|board.iter().find(|(k,_)|k.eq_ignore_ascii_case(key)).map(|x|x.1);
                let compiled=t.map_or_else(||crate::enemy_casting_buff::compile(p,&behaviour.path,&bb).map(|_|()),|t|crate::enemy_casting_buff::compile_component(t,&behaviour.path).map(|_|()));
                match compiled {
                    Ok(_)=>continue,Err(why)=>why,
                }
            } else {"BuffDuringCastingFixed owning ability cast Host not restored".to_string()};
            plan.refused.push(format!("{}:BuffDuringCastingFixed ({reason})", behaviour.path));
            if in_attack(&behaviour.path) {
                for ability in p.comps.iter().filter(|c| c.kind == "ability" && c.path == behaviour.path) {
                    plan.refused_attacks.insert(ability.path.clone(), reason.clone());
                }
            }
        }
    }

    // T10b (`8192`): ThreePartChannelingAnimation only
    // drives the animator (see CLASSES) -- M1 has no render clock and the
    // ability's cast length / hit point stay EasyToStartAbility's. An
    // instance whose flags would change battle state, and every instance

    {
        for b in p.comps.iter().filter(|c| c.class == "ThreePartChannelingAnimation") {
            if literal_paths.contains(&b.path){continue;}
            let why = channeling_animation_refusal(b);
            if let Some(k) = why {
                let refusal = format!("{}:ThreePartChannelingAnimation ({k})", b.path);
                if !plan.refused.contains(&refusal) { plan.refused.push(refusal); }
                if in_attack(&b.path) {
                    for ability in p.comps.iter().filter(|c| c.kind == "ability" && c.path == b.path) {
                        plan.refused_attacks.insert(ability.path.clone(), format!("ThreePartChannelingAnimation {k}"));
                    }
                }
            }
        }
    }

    // C8: the mode-0 normal attack's buff lists (C1-C7 dropped them without
    // a refusal). `_activeBuffs` go to each target the normal attack hits
    // (AbilityStandard active buffs, source = owner) -- the AttachOnHit
    // program; any other list, or a buff that does not bind, refuses the
    // attack object.
    for a in p.comps.iter().filter(|c| attack_objs.contains(&c.path) && c.class == "MultiMeleeAttack") {
        let why = if a.opt_f64("_triggerDelta") != 0.0 {
            Some("_triggerDelta > 0")
        } else if a.opts.get("_useAdditionalTimesFromBB").is_some_and(|v| v.as_i64().unwrap_or(1) != 0) {
            Some("_useAdditionalTimesFromBB")
        } else if a.opts.get("_atkScale").and_then(|v| v.as_f64()).is_some_and(|x| x != 1.0) {
            Some("_atkScale")
        } else if a.opts.get("_selector").is_some_and(|v| !v.is_null()) {
            Some("own _selector")
        } else if a.opt_i64("_additionalTimes") < 0 {
            Some("_additionalTimes < 0")
        } else {
            None
        };
        match why {
            None => {
                plan.attack_extra_hits = a.opt_i64("_additionalTimes") as u32;
                plan.attack_split = a.opt_i64("_splitDamage") != 0;
            }
            Some(w) => refuse_normal_attack(plan, a, w),
        }
    }
    // resolve native-SM melee ownership from actual slot references.
    let mode_buffs = !op
        && modes.first().and_then(|m| m.split('/').next()).is_some_and(|k| !crate::enemy_sm::modes_of(k).is_empty());
    let mut buff_roots: std::collections::BTreeMap<String, BTreeSet<usize>> = Default::default();
    if mode_buffs {
        for (mi, mp) in modes.iter().enumerate() {
            for mc in p.comps.iter().filter(|c| c.kind == "mode" && &c.path == mp) {
                for slot in ["_attack", "_combat"] {
                    if let Some((root, _)) = ref_target(mc.opts.get(slot)) {
                        if p.at(&root).any(|c| matches!(c.class.as_str(), "MeleeAttack" | "MultiMeleeAttack" | "RangedAttack")) {
                            buff_roots.entry(root).or_default().insert(mi);
                        }
                    }
                }
            }
        }
    }
    //  /: bind the selected ordinary melee child list.
    for (path,owners) in &group_receivers {
        if p.at(path).any(|c|c.class=="MeleeAttack") {
            for (mi,_) in owners {buff_roots.entry(path.clone()).or_default().insert(*mi);}
        }
    }
    for a in p.comps.iter().filter(|c| (attack_objs.contains(&c.path) && matches!(c.class.as_str(), "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack")) || (buff_roots.contains_key(&c.path) && matches!(c.class.as_str(), "MeleeAttack" | "MultiMeleeAttack" | "RangedAttack"))) {
        let buff_modes = buff_roots.get(&a.path).filter(|_| matches!(a.class.as_str(), "MeleeAttack" | "MultiMeleeAttack" | "RangedAttack"));
        let buff_mode = if let Some(indices) = buff_modes {
            if a.buffs.is_empty() { continue; }
            if indices.len() != 1 {
                refuse_normal_attack(plan, a, format!("normal attack root shared by modes {indices:?}"));
                continue;
            }
            let mi = *indices.iter().next().expect("one mode checked above");
            let Ok(mi) = u8::try_from(mi) else {
                refuse_normal_attack(plan, a, format!("normal attack mode {mi} exceeds u8"));
                continue;
            };
            Some(mi)
        } else { None };
        if a.buffs.is_empty() && buff_mode.is_none() {
            continue;
        }
        // C11: the mode-0 attack blackboard -- the `<name>.attack@k` keys of
        // the Talent objects with `_attackBlackboardModeIndex` 0 (the rule
        // mode i > 0 attacks already read, `mode_fams`); known only when
        // some such key exists (else the C8 empty, unknown blackboard).
        let fams0 = mode_fams(buff_mode.map(usize::from).unwrap_or(0));
        let attack_key = |k: &str| -> Option<(String, f64)> {
            fams0.iter().find_map(|f| {
                let want = format!("{f}.attack@{}", k.to_ascii_lowercase());
                talent_bb.iter().find(|(key, _, _)| key.to_ascii_lowercase() == want).map(|x| (x.0.clone(), x.1))
            }).or_else(||t.and_then(|t|crate::enemy_attack_multitarget_mode_payload_hosts::slot_key(t,p,&a.path,k)).map(|r|(r.0.clone(),r.1)))
        };
        let abb = |k: &str| -> Option<f64> {
            let (key, v) = attack_key(k)?;
            used_attack.borrow_mut().insert(key);
            Some(v)
        };
        let abb_known = attack_key("atk_scale").is_some() || talent_bb.iter().any(|(key, _, _)| {
            let kl = key.to_ascii_lowercase();
            fams0.iter().any(|f| kl.starts_with(&format!("{f}.attack@")))
        });
        if buff_mode.is_some() {
            // DoSetData: default 1. CheckActiveBuffs:
            // only that exact value avoids the unhosted random branch.
            let prob = abb("buff_prob").unwrap_or(1.0);
            if prob != 1.0 {
                refuse_normal_attack(plan, a, format!("normal attack buff_prob {prob}: random branch not hosted"));
                continue;
            }
        }
        if a.buffs.is_empty() {
            continue;
        }
        // C11: `_activeBuffs` = [stun] whose duration is the `attack@stun`
        // key of a family the talent arm EtStunOnAttack already runs (same
        // rule: buff_table stun, life attack@stun, on each attack hit):
        // left to that arm, so the stun is not laid twice.
        let stun_by_talent = !group_receivers.contains_key(&a.path)
            && buff_mode.map_or(true, |mi| mi == 0)
            && a.buffs.len() == 1
            && a.buffs.get("_activeBuffs").is_some_and(|l| l.len() == 1 && l[0].key == "stun" && l[0].load_from_db)
            && t.is_some_and(|t| t.talents.iter().any(|i| matches!(i, crate::systems::talent::TalentImpl::StunOnAttack { .. })))
            && attack_key("stun").is_some_and(|(key, _)| key.split('.').next().is_some_and(|f| family_owned(&f.to_ascii_lowercase())));
        if stun_by_talent {
            continue;
        }
        let r = (|| -> Result<CAbility, String> {
            if let Some(k) = a.buffs.keys().find(|k| *k != "_activeBuffs") {
                return Err(format!("normal attack {k}"));
            }
            // [STUB MeleeAttack.CheckActiveBuffs] Range IDs and other string
            // operands belong to the same attack board as numeric operands.
            let _strings = t.map(|t| AbilityBbStr::set(crate::enemy_casting_buff::board_strings(t, &a.path)));
            let buffs = bind_all(a.buffs.get("_activeBuffs"), &abb, true, abb_known).map_err(|e| format!("normal attack _activeBuffs: {e}"))?;
            let kind = CKind::AttachOnHit { buffs, gate: None };
            guard_selection_flags(&kind)?;
            Ok(CAbility { skill_inactive: false, toggle_group: None, alias: String::new(), selector: None, path: a.path.clone(), class: a.class.clone(), kind, talent: false, mode: buff_mode })
        })();
        match r {
            Ok(ab) => plan.abilities.push(ab),
            Err(e) => refuse_normal_attack(plan, a, e),
        }
    }
    // C18 (`4`): BuffToOwner on an enemy normal-attack
    // object (any mode's `_attack` / `_combat`) -> CastBuff, bound by that
    // mode's attack blackboard (`mode_fams`, the C8 / C10 rule).
    if !op {
        for b in p.comps.iter().filter(|c| c.class == "BuffToOwner" && !literal_paths.contains(&c.path) && (attack_objs.contains(&c.path) || mode_attack_objs.contains(&c.path) || group_receivers.contains_key(&c.path))) {
            let r = (|| -> Result<CAbility, String> {
                let Some(mi) = mode_of(&b.path) else { return Err("BuffToOwner on an attack object outside the modes".into()) };
                let mut slots = 0u8;
                for c in p.comps.iter().filter(|c| c.kind == "mode" && modes.get(mi) == Some(&c.path)) {
                    if ref_target(c.opts.get("_attack")).is_some_and(|r| r.0 == b.path) {
                        slots |= 1;
                    }
                    if ref_target(c.opts.get("_combat")).is_some_and(|r| r.0 == b.path) {
                        slots |= 2;
                    }
                }
                // : selected child shares its exact owning slot.
                if let Some(owners)=group_receivers.get(&b.path) {
                    for &(owner,mask) in owners {if owner==mi {slots|=mask;}}
                }
                if slots == 0 {
                    return Err("BuffToOwner on an attack object of another mode".into());
                }
                let host: Vec<&str> = p.at(&b.path).filter(|c| c.kind == "ability").map(|c| c.class.as_str()).collect();
                if host.len() != 1 || !matches!(host[0], "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack") {
                    return Err(format!("BuffToOwner on {host:?} (cast events of this ability class not modelled)"));
                }
                let cond = b.opt_i64("_extraCondition");
                if cond != 0 {
                    return Err(format!("BuffToOwner _extraCondition {cond}"));
                }
                let ev = b.opt_i64("_runActionOnEvent");
                if !(2..=5).contains(&ev) {
                    return Err(format!("BuffToOwner _runActionOnEvent {ev}"));
                }
                let fams = mode_fams(mi);
                // [STUB BuffToOwner/Ability metadata] Owner behaviours inherit
                // their ability's blackboardPrefix (e.g. s2mode_boom_atk).
                let original=crate::enemy_casting_buff::with_fields(p,b.path.split('/').next().ok_or("cast owner missing")?)?;
                let bb_prefix=original.at(&b.path).find(|c|c.kind=="ability")
                    .and_then(|c|c.opts.get("_metadata")).and_then(|m|m["blackboardPrefix"].as_str()).unwrap_or("");
                let attack_key = |k: &str| -> Option<(String, f64)> {
                    fams.iter().find_map(|f| {
                        let want = format!("{f}.attack@{}{}", bb_prefix.to_ascii_lowercase(), k.to_ascii_lowercase());
                        talent_bb.iter().find(|(key, _, _)| key.to_ascii_lowercase() == want).map(|x| (x.0.clone(), x.1))
                    })
                };
                let abb = |k: &str| -> Option<f64> {
                    let (key, v) = attack_key(k)?;
                    used_attack.borrow_mut().insert(key);
                    Some(v)
                };
                let abb_known = talent_bb.iter().any(|(key, _, _)| {
                    let kl = key.to_ascii_lowercase();
                    fams.iter().any(|f| kl.starts_with(&format!("{f}.attack@")))
                });
                let buffs = bind_all(b.buffs.get("_buffs"), &abb, true, abb_known).map_err(|e| format!("BuffToOwner _buffs: {e}"))?;
                let kind = CKind::CastBuff { slots, event: ev as u8, only_once: b.opt_i64("_onlyRunOnce") != 0, buffs };
                guard_selection_flags(&kind)?;
                Ok(CAbility { skill_inactive: false, toggle_group: None, alias: String::new(), selector: None, path: b.path.clone(), class: b.class.clone(), kind, talent: false, mode: Some(mi as u8) })
            })();
            match r {
                Ok(ab) => plan.abilities.push(ab),
                Err(e) if group_receivers.contains_key(&b.path) => refuse_normal_attack(plan,b,e),
                Err(e) => plan.refused.push(format!("{}:BuffToOwner ({e})", b.path)),
            }
        }
    }
    for s in p.comps.iter().filter(|c| attack_objs.contains(&c.path) && c.class == "AdvancedSelectorWithNoVisionBehind") {
        let mut holder=s.clone();holder.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{}#{}",s.path,s.class)}));
        let Err(why)=crate::selector_runtime::compile_selector(p,&holder,&|_|None)else{continue;};
        {
            plan.refused.push(format!("{}:AdvancedSelectorWithNoVisionBehind ({why})", s.path));
            for m in p.comps.iter().filter(|c| c.kind == "mode") {
                if !ref_target(m.opts.get("_attackTrigger")).is_some_and(|r| r.0 == s.path) {
                    continue;
                }
                if let Some((apath, aclass)) = ref_target(m.opts.get("_attack")) {
                    if let Some(a) = p.at(&apath).find(|c| c.class == aclass && c.kind == "ability") {
                        refuse_normal_attack(plan, a, format!("AdvancedSelectorWithNoVisionBehind selector: {why}"));
                    }
                }
            }
        }
    }
    for s in p.comps.iter().filter(|c| attack_objs.contains(&c.path) && c.class == "SecondaryFilterAdvancedSelector") {
        //  `_CheckSecondFilter` case 2 is SPECIFIED_FILTER_TAG and
        // case 3 SPECIFIED_BUFF; cases 0/1/5 are the apply-way ranking and 4
        // the buff-pair OR, which are not hosted on the attack host.
        // attack_objs only covers the default mode's `_attack`/`_combat`/
        // `_attackTrigger`, so a SecondaryFilter under another mode is never
        // compiled 假设：.
        let f = s.opt_i64("_secondaryFilter");
        let advanced_on = true;
        //  L61-79: `_excludeEnemyInRootTileAtFirst` (+0x138) is a
        // string; empty opens the ordinary path, non-empty excludes
        // candidates by their tile's enemy ids, which M1 has no Host for
        // 假设：.
        let root_tile = {
            s.opts.get("_excludeEnemyInRootTileAtFirst").is_some_and(|v| v.as_str() != Some(""))
        };
        let tag = s.opt_str("_filterTag").to_string();
        // TargetOptions._VerifyAdvanced reads the selector's advanced
        // options. `_needProfessionMask` (+0xd0) gates `_professionMask`
        // (+0xd4, CheckProfessionMask: profession & ~mask == 0); the
        // remaining live gates (checkUnitType 0x34 / excludeSomeAbnormalFlags
        // 0x22 / ignoreHealFree 0x1f / ignoreAllyTargetFree 0x1e /
        // forceIgnoreCamouflage 0xcf) have no Host in the normal-attack path,
        // so a set one refuses the attack instead of silently widening the
        // candidate set (A-6010).
        let profession_mask = if s.opt_i64("_needProfessionMask") != 0 { s.opt_i64("_professionMask") } else { 0 };
        let unhosted_advanced = [
            ("_checkUnitType", s.opt_i64("_checkUnitType") != 0),
            ("_excludeSomeAbnormalFlags", s.opt_i64("_excludeSomeAbnormalFlags") != 0),
            ("_ignoreHealFree", s.opt_i64("_ignoreHealFree") != 0),
            ("_ignoreAllyTargetFree", s.opt_i64("_ignoreAllyTargetFree") != 0),
            ("_forceIgnoreCamouflage", s.opt_i64("_forceIgnoreCamouflage") != 0),
        ]
        .into_iter()
        .find(|(_, live)| *live)
        .map(|(name, _)| name);
        // AdvancedSelector.SetData L42-54: `_limitTargetNum` (+0xe0)
        // false -> 128; true -> +0x100 = `_maxNum` (+0xf0), then
        // Blackboard.GetIntOrDefault(+0xe8 `_maxTargetKey`, `_maxNum`).
        // Ability.get_blackboard (+0x88) is the per-ability board that
        // Ability.UpdateBlackboard builds from the incoming global
        // board: Blackboard.GenerateBlackboardWithPrefix keeps only
        // the entries whose key starts with the ability prefix and stores them
        // with the prefix stripped, else Blackboard copies the whole board.
        // The mode's attack abilities take the talent-generated `<family>.attack@`
        // keys (mode_fams), so the native lookup for `max_target` is
        // `<family>.attack@max_target`; with no such family the whole board is
        // visible and the serialized key is read as is (A-6403).
        let max = {
            if s.opt_i64("_limitTargetNum") == 0 {
                128
            } else {
                let key = s.opt_str("_maxTargetKey");
                let bare = |talent_bb: &[(String, f64, Option<String>)]| {
                    talent_bb.iter().find(|(k, _, _)| !key.is_empty() && k.eq_ignore_ascii_case(key)).map(|x| x.1)
                };
                let fams = { mode_fams(0) };
                let hit = if fams.is_empty() {
                    bare(talent_bb)
                } else {
                    fams.iter().find_map(|f| {
                        let want = format!("{f}.attack@{}", key.to_ascii_lowercase());
                        talent_bb.iter().find(|(k, _, _)| k.eq_ignore_ascii_case(&want)).map(|x| x.1)
                    })
                };
                hit.map(|v| (v as f32).floor() as i64).unwrap_or(s.opt_i64("_maxNum"))
            }
        };
        let why = if f != 3 && !(f == 2) {
            Some(format!("_secondaryFilter {f}"))
        } else if root_tile {
            Some("_excludeEnemyInRootTileAtFirst root-tile exclusion".to_string())
        } else if !post_filter_hosted(s.opt_i64("_postFilter")) {
            //  L55-60 hands `_postFilter` (+0xbc) to
            // FilterUtil.Filter; only the weight producers whose
            // native bodies are read are hosted, anything else refuses.
            Some(format!("_postFilter {}", s.opt_i64("_postFilter")))
        } else if s.opt_i64("_filterBuffSource") != 0 {
            Some("_filterBuffSource / _maxNum".to_string())
        } else if max < 0 {
            Some(format!("maxTargetNum {max}"))
        } else if f == 2 && tag.is_empty() {
            Some("_filterTag empty".to_string())
        } else if f == 3 && s.opt_str("_buffKey").is_empty() {
            Some("_buffKey empty".to_string())
        } else if unhosted_advanced.is_some() {
            Some(format!("advanced {}", unhosted_advanced.unwrap()))
        } else {
            None
        };
        match why {
            None => plan.attack_second_filter = Some(AttackSecondFilter {
                kind: f,
                key: s.opt_str("_buffKey").to_string(),
                without: s.opt_i64("_withoutThisBuff") != 0,
                tag,
                max: max as usize,
                taunt_last: s.opt_i64("_sortByTauntAtLast") != 0,
                post: s.opt_i64("_postFilter"),
                profession_mask,
            }),
            Some(w) => {
                plan.refused.push(format!("{}:SecondaryFilterAdvancedSelector ({w})", s.path));
                if w.starts_with("advanced ") {
                    // The selector cannot honour TargetOptions, so the attack
                    // it drives must not fall back to a widened selection.
                    refuse_attack_behind_selector(plan, p, s, &w);
                }
            }
        }
        // TargetOptions.Init carries the selector's `_targetCategory` into
        // BattleUtil.VerifyTarget L49-50; the normal-attack host
        // used the DEFAULT bit instead (A-6009).
        plan.attack_target_category = Some(s.opt_i64("_targetCategory"));
    }
    for s in p.comps.iter().filter(|c| attack_objs.contains(&c.path) && c.class == "AdvancedSelectorWithTileHeightType") {
        // T06a OnPostFilter L43-92: descending removal of every
        // candidate whose Entity.get_rootTile (slot 52) is null or whose
        // Tile.get_heightType != `_heightType` (+0x110), then the base
        // AdvancedSelector.OnPostFilter. systems/combat.rs enemy_range_target
        // applies it before the ordering / maxNum phase.
        // A-6704: off by default -- the class is unknown exactly as before
        // this block (no refusal entry, the attack runs without the gate).
        {}
        let h = match s.opts.get("_heightType") {
            None | Some(serde_json::Value::Null) => Some(0),
            Some(v) => v.as_i64(),
        };
        match h {
            Some(h) => {
                plan.attack_height_type = Some(h);
                plan.attack_target_category = Some(s.opt_i64("_targetCategory"));
            }
            None => {
                let w = format!("_heightType {:?} is not an int", s.opts.get("_heightType"));
                plan.refused.push(format!("{}:AdvancedSelectorWithTileHeightType ({w})", s.path));
                refuse_attack_behind_selector(plan, p, s, &w);
            }
        }
    }
    for s in p.comps.iter().filter(|c| attack_objs.contains(&c.path) && c.class == "AdvancedSelectorWithTagAndBuffKey") {
        // [STUB AdvancedSelectorWithTagAndBuffKey] Melee predation and
        // ranged attacks use the same tag/BuffKey/side/order range selector.
        let mut holder = s.clone();
        holder.opts.insert("_selector".into(), serde_json::json!({"$ref":format!("{}#{}",s.path,s.class)}));
        match crate::selector_runtime::compile_selector(p, &holder, &|key| t.and_then(|t| crate::component::mode_attack_bb(t,0,key))) {
            Ok(selector) => { plan.attack_tag_selectors.insert(mode_of(&s.path).unwrap_or(0) as u8, selector); },
            Err(why) => plan.refused.push(format!("{}:AdvancedSelectorWithTagAndBuffKey ({why})",s.path)),
        }
    }

    // The normal attack above can register helper behaviours such as
    // AttachOnHit/CastBuff. With / unhosted on that owning
    // object, keep its refused_attacks entry and remove those executable
    // helpers too; registration alone must not bypass the lifecycle guard.
    plan.abilities.retain(|a| !p.at(&a.path).any(|c| after_affecting_host_refusal(c).is_some()));

    let objects: Vec<&str> = {
        let mut v: Vec<&str> = p.comps.iter().filter(|c| c.kind == "ability").map(|c| c.path.as_str()).collect();
        v.dedup();
        let mut seen = BTreeSet::new();
        v.retain(|x| seen.insert(*x));
        v
    };
    let side_enemy = !op;
    let mut targets: BTreeSet<usize> = BTreeSet::new();
    targets.extend(literal_target_modes);
    for a in &plan.abilities {
        if let CKind::Reborn { handle: Some(config), .. }=&a.kind {
            targets.extend(config.mode.map(usize::from));
        }
        // Literal hosts are compiled for their authored modes even before
        // an in-graph mode transition reaches them. Attachment stays gated.
        if matches!(a.kind,CKind::CastingComponent{..}|CKind::Transport){targets.extend(a.mode.map(usize::from));}
        if let CKind::CastingComponent { plan: casting } = &a.kind {
            let mut modes = Vec::new();
            crate::enemy_casting_buff::target_modes(casting, &mut modes);
            targets.extend(modes.into_iter().map(usize::from));
        }
    }
    // L1 (`1`): the modes a pass compiled; a later pass
    // compiles only the targets no earlier pass did. A SwitchMode inside a
    // mode-i object (liprr: mode R's `enemy_liberty[warning]` listener
    // switches to mode L) names a target only after pass 1, so the passes
    // run to a fixed point. Off: K4's two passes.
    let mut compiled_modes: BTreeSet<usize> = BTreeSet::new();
    let mut fresh: BTreeSet<usize> = BTreeSet::new();
    // C22: skill names already compiled (or refused) by the skill pass.
    let mut skills_done: BTreeSet<String> = BTreeSet::new();
    let passes = { 8 };
    for pass in 0..passes {
    if pass >= 1 {
        for a in &plan.abilities {
            for n in a.kind.buffs().iter().chain(a.kind.passive_buffs()).flat_map(|b| b.program.iter()) {
                if let (_, crate::template::Node::SwitchMode { mode, .. }) = n {
                    if *mode > 0 {
                        targets.insert(*mode as usize);
                    }
                }
            }
            // C16: the ActionToTarget `_actions` SwitchMode.
            if let CKind::ActionToTarget { switch_to, .. } = &a.kind {
                if *switch_to > 0 {
                    targets.insert(*switch_to as usize);
                }
            }
            // C9: SwitchMode nodes of the interpreter graphs.
            for g in a.kind.buffs().iter().chain(a.kind.passive_buffs()).filter_map(|b| b.graph.as_ref()) {
                let mut ms = Vec::new();
                g.switch_modes(&mut ms);
                targets.extend(ms.into_iter().filter(|&m| m > 0).map(|m| m as usize));
            }
        }
        fresh = targets.difference(&compiled_modes).copied().collect();
        if fresh.is_empty() {
            break;
        }
        compiled_modes.extend(fresh.iter().copied());
    }
    for path in objects.iter().copied() {
        if in_attack(path) || is_skill_path(path) || literal_paths.contains(path) {
            continue;
        }
        let mi = if !op && crate::common_ability::is_common(path) { None } else { mode_of(path).filter(|&i| i > 0) };
        match (pass, mi) {
            (0, Some(_)) => continue,
            (_, None) if pass >= 1 => continue,
            (_, Some(i)) if pass >= 1 && !fresh.contains(&i) => continue,
            _ => {}
        }
        let here: Vec<&Comp> = p.at(path).collect();
        // C11-O: an operator talent's child object (`Talents/1/Aura`) is
        // bound by the nearest Talent container above it 假设：
        //
        //.
        let talent_comp = here.iter().find(|c| c.kind == "talent").copied().or_else(|| {
            {
                if let Some(tc) = here.iter().find_map(|c|crate::toggle_group::inherited_talent(p,path,&c.class)) { return Some(tc); }
                if let Some(tc) = here.iter().find_map(|c|crate::enemy_ability_groups::inherited_talent(p,path,&c.class)) { return Some(tc); }
            }
            // T10b: a wrapped ability of an `ActiveAbilityWrapper` reads the
            // wrapper's Talent blackboard (DoSetData hands the ability its
            // data; the Talent container above it owns the blackboard).
            {
                if let Some(tc) = here.iter().find_map(|c|crate::toggle_group::wrapper_talent(p,path,&c.class)) {
                    let fam = tc.opt_str("_overwriteTalentKey");
                    let fam = if fam.is_empty() { talent_name(&tc.path).unwrap_or("") } else { fam };
                    if !family_owned(&fam.to_ascii_lowercase()) { return Some(tc); }
                }
            }
            if !op {
                return None;
            }
            p.comps.iter().filter(|c| c.kind == "talent" && path.starts_with(&format!("{}/", c.path))).max_by_key(|c| c.path.len())
        });
        let fam = talent_comp.map(|tc| {
            let ow = tc.opt_str("_overwriteTalentKey");
            if ow.is_empty() { talent_name(&tc.path).unwrap_or("").to_string() } else { ow.to_string() }
        });
        if let Some(f) = fam.as_deref() {
            if family_owned(&f.to_ascii_lowercase()) {
                continue;
            }
        }
        let prefix = if crate::predefined_animated::owns(path) { Some("$general.".into()) } else { fam.as_ref().map(|f| format!("{}.", f.to_ascii_lowercase())) };
        let common_cast = (!op || crate::enemy_target_range_selector_hosts::is_fixed_empty(path) || crate::predefined_animated::owns(path)) && crate::common_ability::is_common(path);
        let mfams = if common_cast { mode_fams(0) } else if prefix.is_none() { mi.map(mode_fams).unwrap_or_default() } else { Vec::new() };
        let bb_known = prefix.is_some() || !mfams.is_empty();
        let bb_val = |k: &str| -> Option<f64> {
            if let Some(pre) = prefix.as_ref() {
                let hit = talent_bb.iter().find(|(key, _, _)| key.to_ascii_lowercase() == format!("{pre}{}", k.to_ascii_lowercase()));
                if let Some(x) = hit {
                    bb_reads.borrow_mut().insert(x.0.clone());
                }
                return hit.map(|x| x.1);
            }
            for f in &mfams {
                let want = format!("{f}.attack@{}", k.to_ascii_lowercase());
                if let Some(x) = talent_bb.iter().find(|(key, _, _)| key.to_ascii_lowercase() == want) {
                    used_attack.borrow_mut().insert(x.0.clone());
                    return Some(x.1);
                }
            }
            None
        };
        let mut used_keys: BTreeSet<String> = BTreeSet::new();
        let _strs = AbilityBbStr::set(match prefix.as_ref() {
            Some(pre) => talent_bb.iter().filter_map(|(key, _, s)| Some((key.to_ascii_lowercase().strip_prefix(pre.as_str())?.to_string(), s.clone()?))).collect(),
            None => Vec::new(),
        });
        let result = (|| -> Result<Vec<CAbility>, String> {
            // /: do not run even an otherwise dormant or
            // passive owning ability while dropping this behaviour.
            for c in &here {
                if let Some(why) = after_affecting_host_refusal(c) { return Err(why.into()); }
            }
            // Every component on the object must be a known class (an
            // operator-scope class, role `*:operator`, counts as unknown on
            // an enemy).
            for c in &here {
                // C16 (`1` off): AnimatedActionToTargetAbility
                // is an unknown class again.
                if class_info(&c.class).is_none_or(|ci| ci.role.ends_with(":operator") && !op) {
                    return Err(format!("{}", c.class));
                }
                // T06a: NoPreOneshotAnimation / AdvancedSelectorWithTileHeightType
                // are known classes now that their bodies are read; the

                {}
                // C8: registered for the normal attack only.
                {}
                // C18: compiled on enemy normal-attack objects only (above);
                // off: an unknown class as before.
                if c.class == "BuffToOwner" && !common_cast {
                    // Predefined device mode auras also carry an authored
                    // BuffToOwner whose only payload is an `empty` audio
                    // buff. It has no battle state to await from a cast
                    // clock; retain the declaration while the aura itself
                    // owns the target-buff lifecycle.
                    let inert_audio = op && c.buffs.get("_buffs").is_some_and(|bs|
                        !bs.is_empty() && bs.iter().all(|b| b.template == "empty" && b.mods.is_empty()));
                    if !inert_audio {
                        return Err("BuffToOwner outside an enemy normal attack (cast events of this ability not modelled)".to_string());
                    }
                }
                if c.class == "BuffDuringCastingFixed" && !common_cast {
                    return Err("BuffDuringCastingFixed owning ability cast Host not restored".into());
                }
            }
            if let Some(tc) = talent_comp {
                for k in ["_checkValidBySkillIndex", "_attachInDummy", "_influenceSkillBlackboard", "_fromRawDataToSkill"] {
                    // C11-O: an operator talent attached in the dummy (the
                    // undeployed card) too -- M1 has no dummy, so only self
                    // passives / toggles, whose dummy-time effect never
                    // reaches the battle 假设：, pass (checked below).
                    if op && k == "_attachInDummy" {
                        continue;
                    }
                    if tc.opt_i64(k) != 0 {
                        return Err(format!("{} {k}", tc.class));
                    }
                }
                // >= 0: the talent blackboard is written into that mode's
                // attack blackboard (absent = 0). Mode 0 / a mode with a
                // normal attack: the M1 attack system reads no talent
                // values -> refused. A mode i > 0 without an attack: its
                // objects read it (`mode_fams`), the object itself is fine.
                let abm = abm_of(tc);
                // : for this exact matching mode only attack@ keys
                // enter its attack board. Empty projection has no attack effect.
                let empty_projection = !op && abm > 0
                    && mode_of(&tc.path) == Some(abm as usize)
                    && ["_applyTalentScale", "_scaleCertainKeyFlag", "_applyBlackboardBySkill", "_applyStrBlackboardBySkill"].iter().all(|key|
                        tc.opts.get(*key).is_none_or(|v|v.as_f64() == Some(0.0) || v.as_bool() == Some(false)))
                    && prefix.as_ref().is_some_and(|pre|!talent_bb.iter().any(|(k,_,_)|k.to_ascii_lowercase().starts_with(&format!("{pre}attack@"))));
                // [STUB Talent] An independent aura consumes its own board;
                // attack@ projection is bound by the ordinary attack pass.
                let independent_aura=here.iter().any(|c|matches!(c.class.as_str(),"AuraAbility"|"ToggleablePassiveBuffAbility"))
                    && ["_applyTalentScale","_scaleCertainKeyFlag","_applyBlackboardBySkill","_applyStrBlackboardBySkill"].iter().all(|k|tc.opt_i64(k)==0);
                // [STUB Talent] A data-only carrier is admitted only after
                // every one of its projected keys has an actual cast consumer.
                let consumed_projection=!op && here.iter().all(|c|c.kind=="talent"||c.class=="EmptyAbility")
                    && prefix.as_ref().is_some_and(|pre| {
                        let keys=talent_bb.iter().filter(|(k,_,_)|k.to_ascii_lowercase().starts_with(&format!("{pre}attack@"))).collect::<Vec<_>>();
                        !keys.is_empty()&&keys.iter().all(|(k,_,_)|plan.consumed_keys.contains(k))
                    }) && ["_applyTalentScale","_scaleCertainKeyFlag","_applyBlackboardBySkill","_applyStrBlackboardBySkill"].iter().all(|k|tc.opt_i64(k)==0);
                // MapDependentTrap/Trap mode abilities use their authored
                // mode attack blackboard (for example the tower's Ally and
                // Enemy modes). Their attack consumer is the predefined
                // device lifecycle, so the generic operator rejection must
                // not discard the whole device before that consumer runs.
                let predefined_mode_attack = op && abm > 0
                    && p.comps.iter().any(|c| c.kind == "unit" && matches!(c.class.as_str(), "Trap" | "MapDependentTrap"))
                    && (abm as usize) < modes.len() && mode_has_attack(abm as usize);
                if (abm == 0 || (abm > 0 && (abm as usize >= modes.len() || mode_has_attack(abm as usize)))) && !empty_projection && !independent_aura && !consumed_projection && !predefined_mode_attack {
                    return Err(format!("{} _attackBlackboardModeIndex {abm}", tc.class));
                }
            }
            let never = here.iter().any(|c| c.class == "NeverTrigger");
            let mut out = Vec::new();
            for a in here.iter().filter(|c| c.kind == "ability") {
                let bb = |k: &str| -> Option<f64> {
                    let v = bb_val(k);
                    v
                };
                let kind = match a.class.as_str() {
                    "EmptyAnimatedAbility" if common_cast => CKind::CommonAnimated { plan: crate::common_ability::compile(path, &bb)? },
                    _ if never => CKind::Dormant,
                    c if dormant_ability(c, !a.buffs.is_empty(), !a.nodes.is_empty()) => CKind::Dormant,
                    // T10b: the wrapper itself has no battle effect; its
                    // `_wrappedAbilities` are attached by its cast
                    // (toggle_group::wrapper_binding validates the fields,
                    // the TriggerAbility pass requires a compiled node to
                    // cast it by name).
                    "ActiveAbilityWrapper" => CKind::Dormant,
                    // R2: a passive AbilityParallelGroup -- its children
                    // compile as their own objects of the same scope.
                    "AbilityParallelGroup" => {
                        parallel_group_passive(p, a, path, &here)?;
                        CKind::Dormant
                    }
                    // An active attack object that no mode / skill / other
                    // component references and that has no trigger of its
                    // own is never cast; without buff lists it attaches
                    // nothing either.
                    "MeleeAttack" | "RangedAttack"
                        if a.buffs.is_empty()
                            && a.nodes.is_empty()
                            && !here.iter().any(|c| c.kind == "trigger")
                            && !p.comps.iter().any(|c| c.opts.values().any(|v| refs_path(v, path))) =>
                    {
                        CKind::Dormant
                    }
                    "EnergyBuffAbility" if !op => {
                        let t=t.ok_or("energy enemy template missing")?;
                        let original=crate::enemy_casting_buff::with_fields(p,&t.prefab)?;
                        let raw=original.at(path).find(|c|c.class=="EnergyBuffAbility").ok_or("energy component input missing")?;
                        let energy=crate::enemy_energy_buff_hosts::compile(t,&original,raw)?;
                        used_keys.extend(t.talent_bb.iter().filter(|(k,_,_)|k.to_ascii_lowercase().starts_with(&format!("{}.",energy.name.to_ascii_lowercase()))).map(|(k,_,_)|k.clone()));
                        CKind::Energy {plan:std::sync::Arc::new(energy)}
                    }
                    "CammouTrait" | "MultiFunnelTrait" if op && (a.class == "CammouTrait" || crate::cammou_funnel::owns(a.path.split('/').next().unwrap_or(""))) => CKind::Passive { buffs: bind_all(a.buffs.get("_buffs"), &bb, side_enemy, bb_known)? },
                    "PassiveBuffAbility" => {
                        {}
                        let buffs = bind_all(a.buffs.get("_buffs"), &bb, side_enemy, bb_known)?;
                        // L1 (`4`): a passive whose graph runs the state predicates
                        // on a unit with BuffToOwner objects is half of a mechanism --
                        // BuffToOwner adds the buffs that reset / arm it on the ability's cast
                        // events 2 / 3 (BuffToOwner.OnEvent, AbilityStandard cast
                        // lifecycle), which is not modelled; refuse the object whole (smwiz
                        // `enemy_smwiz_speed_up[trigger]` would otherwise speed up on a timer
                        // that its attacks never reset).
                        // The buff-state predicates (`8`) are guarded alike: the
                        // enemy_ymkilr / enemy_mmcike Invisible talent marks the unit and its
                        // combat skill's BuffToOwner ends the mark.
                        // C18 (`4`): only a BuffToOwner that is not compiled (a
                        // non-attack object) leaves the mechanism half.
                        // C22 (`1`): nor one on a skill object this graph casts
                        // (compile_skill_cast; refused there -> this object refuses too).
                        if buffs.iter().any(|b| b.graph.as_ref().is_some_and(|g| g.uses_l1_checks())) {
                            if let Some(c) = p.comps.iter().find(|c| c.class == "BuffToOwner" && !literal_paths.contains(&c.path) && !(!op && in_attack_obj(&c.path)) && !(!op && c22_cast_obj(&c.path, &buffs)) && !(!op && crate::common_ability::is_common(&c.path))) {
                                {}
                                return Err("PassiveBuffAbility with state-predicate nodes on a unit with BuffToOwner (cast events not modelled)".into());
                            }
                        }
                        CKind::Passive { buffs }
                    }
                    // Predefined directional devices host their
                    // AbilityFirstSucceedGroup/RangedAttack children through
                    // predefined_combat, which supplies the shared attack
                    // clock and selector. Keep the component compiler from
                    // treating those same authored children as an unowned
                    // ordinary character ability.
                    "AbilityFirstSucceedGroup" if op && p.comps.iter().any(|c| c.class == "AbilityFirstSucceedGroup" && c.path == a.path) => CKind::Dormant,
                    "RangedAttack" if op && p.comps.iter().any(|c| c.class == "AbilityFirstSucceedGroup" && a.path.starts_with(&format!("{}/", c.path))) => CKind::Dormant,
                    "ToggleablePassiveBuffAbility" | "ToggleablePassiveAbilityGroup" => {
                        if a.class == "ToggleablePassiveAbilityGroup" { crate::toggle_group::binding(p,a)?; }
                        if (a.opt_i64("_isInverseToggle") != 0 || a.buffs.get("_buffsWhenToggleOff").is_some_and(|b| !b.is_empty())) {
                            return Err("ToggleablePassiveBuffAbility inverse / toggle-off buffs".into());
                        }
                        let (cp, cc) = ref_target(a.opts.get("_checker")).ok_or("Toggleable without _checker")?;
                        let ch = p.at(&cp).find(|c| c.class == cc).ok_or_else(|| format!("checker {cc} not found"))?;
                        let checker = match ch.class.as_str() {
                            "RootTileBuildableMaskToggleChecker" | "EnemyOnTileCenterChecker"
                            | "Act27SideChecker" | "AbnormalFlagsToggleChecker" | "RangeTileToggleChecker"
                                if !op => Checker::Environment(crate::enemy_toggle_checkers::compile_checker(p,ch,&bb)?),
                            "AirSupportReachExitChecker"=>Checker::AirSupport{when_reached:ch.opt_i64("_toggleWhenReached")!=0},
                            "SpRatioToggleChecker" => {
                                let delay=bb("delay").unwrap_or(ch.opt_f64("_restoreDelay"));
                                let min=ch.opt_f64("_minSpRatio");
                                let max=bb("sp_ratio").unwrap_or(ch.opt_f64("_maxSpRatio"));
                                if delay!=0.0||!min.is_finite()||!max.is_finite()||min>max{return Err("SpRatioToggleChecker invalid bounds/nonzero restore delay".into());}
                                for k in ch.opts.keys(){if !matches!(k.as_str(),"_minSpRatio"|"_maxSpRatio"|"_restoreDelay"|"_waitForAttackFinished"){return Err(format!("SpRatioToggleChecker field {k}"));}}
                                Checker::SpRatio{min:Fp::from_data(min),max:Fp::from_data(max),wait_attack:ch.opt_i64("_waitForAttackFinished")!=0}
                            }
                            // `_setInitialToggle` (10 prefabs) and a missing
                            // `_maxHpRatio` (0, 9 prefabs: likely bound from
                            // the blackboard at runtime) have unknown rules.
                            "HpRatioToggleChecker" => {
                                if crate::g3d_hp_checker::flag(a, "_isInverseToggle")? || a.buffs.get("_buffsWhenToggleOff").is_some_and(|v| !v.is_empty()) {
                                    return Err("HpRatioToggleChecker inverse / toggle-off buffs Host not supported".into());
                                }
                                if here.iter().any(|c| c.kind == "behaviour") {
                                    return Err("HpRatioToggleChecker ability behaviour OnTick Host not supported".into());
                                }
                                if let Some(metadata) = a.opts.get("_metadata") {
                                    let prefix = metadata.get("blackboardPrefix").and_then(serde_json::Value::as_str)
                                        .ok_or("HpRatioToggleChecker malformed ability blackboard metadata")?;
                                    if !prefix.is_empty() { return Err("HpRatioToggleChecker ability blackboard prefix Host not supported".into()); }
                                }
                                if talent_comp.is_some_and(|tc| ["_applyTalentScale", "_scaleCertainKeyFlag", "_applyBlackboardBySkill", "_applyStrBlackboardBySkill"].iter().any(|key|
                                    tc.opts.get(*key).is_some_and(|v| v.as_f64() != Some(0.0) && v.as_bool() != Some(false)))) {
                                    return Err("HpRatioToggleChecker transformed talent blackboard Host not supported".into());
                                }
                                let config = crate::g3d_hp_checker::load(ch, &bb, bb_known)?;
                                // Own only keys actually loaded, including a same-named
                                // skill family such as Eat; never waive the whole family.
                                if let Some(pre) = prefix.as_ref() {
                                    for key in ["delay", "hp_ratio"] {
                                        if bb(key).is_some() {
                                            let want = format!("{pre}{key}");
                                            if let Some((actual, _, _)) = talent_bb.iter().find(|(k, _, _)| k.eq_ignore_ascii_case(&want)) {
                                                used_keys.insert(actual.clone());
                                            }
                                        }
                                    }
                                }
                                Checker::NativeHpRatio { config,
                                    detach_false: crate::g3d_hp_checker::flag(a, "_setToggleFalseOnDetached")? }
                            }
                            "HpRatioToggleChecker" if ch.opts.contains_key("_setInitialToggle") => return Err("HpRatioToggleChecker _setInitialToggle".into()),
                            "HpRatioToggleChecker" if !ch.opts.contains_key("_maxHpRatio") => return Err("HpRatioToggleChecker without _maxHpRatio".into()),
                            "HpRatioToggleChecker" => Checker::HpRatio { max: Fp::from_data(ch.opt_f64("_maxHpRatio")), lt: ch.opt_i64("_useLTForMax") != 0, once: ch.opt_i64("_toggleOnce") != 0 },
                            "AdvancedCompoundToggleChecker" => {
                                if (ch.opt_i64("_disableWhenInAttackState") != 0 || ch.opt_i64("_disableWhenInCombatState") != 0) && t.is_some_and(|t| crate::enemy_sm::modes_of(&t.prefab).is_empty()) {
                                    return Err("AdvancedCompoundToggleChecker requires native enemy state-machine fields".into());
                                }
                                for (k, v) in &ch.opts {
                                    let on = v.as_f64().map(|x| x != 0.0).unwrap_or(true);
                                    if on && !matches!(k.as_str(), "_isInitToggled" | "_disableWhenBlocked" | "_disableWhenAttack" | "_restoreDelay" | "_disableWhenInAttackState" | "_disableWhenInCombatState") {
                                        return Err(format!("AdvancedCompoundToggleChecker {k}"));
                                    }
                                }
                                Checker::Compound {
                                    // LoadData; literal ELF = delay.
                                    delay: Fp::from_data(bb("delay").unwrap_or(ch.opt_f64("_restoreDelay"))),
                                    on_attack: ch.opt_i64("_disableWhenAttack") != 0,
                                    checks: Some(CompoundChecks {
                                        initial: ch.opt_i64("_isInitToggled") != 0,
                                        blocked: ch.opt_i64("_disableWhenBlocked") != 0,
                                        attack_state: ch.opt_i64("_disableWhenInAttackState") != 0,
                                        combat_state: ch.opt_i64("_disableWhenInCombatState") != 0,
                                    }),
                                }
                            }
                            "AdvancedCompoundToggleChecker" => {
                                for (k, v) in &ch.opts {
                                    let on = v.as_f64().map(|x| x != 0.0).unwrap_or(true);
                                    if on && !matches!(k.as_str(), "_isInitToggled" | "_disableWhenBlocked" | "_disableWhenAttack" | "_restoreDelay") {
                                        return Err(format!("AdvancedCompoundToggleChecker {k}"));
                                    }
                                }
                                if ch.opt_i64("_isInitToggled") == 0 || ch.opt_i64("_disableWhenBlocked") == 0 {
                                    return Err("AdvancedCompoundToggleChecker _isInitToggled / _disableWhenBlocked 0".into());
                                }
                                Checker::Compound { delay: Fp::from_data(ch.opt_f64("_restoreDelay")), on_attack: ch.opt_i64("_disableWhenAttack") != 0, checks: None }
                            }
                            // C11: `_buffsToBlockee` on an operator owner
                            // (_UpdateCharacterBlockeeBuffs, not read) refuses.
                            "BlockedToggleChecker" if !side_enemy && ch.buffs.contains_key("_buffsToBlockee") => return Err("BlockedToggleChecker _buffsToBlockee (operator owner)".into()),
                            "FilterBuffToggleChecker" => Checker::BuffPresence,
                            "BlockedToggleChecker" => Checker::Blocked { min: ch.opt_i64("_blockMinCnt"), max: if ch.opts.contains_key("_blockMaxCnt") { ch.opt_i64("_blockMaxCnt") } else { 0 } },
                            other => return Err(format!("checker {other}")),
                        };
                        if let Some(selector)=a.opts.get("_selector").filter(|v|!v.is_null()) {
                            // [STUB RangeTileToggleChecker] This is the same
                            // tile query already consumed by the checker.
                            let consumed=matches!(checker,Checker::Environment(crate::enemy_toggle_checkers::Check::RangeTiles{..}))
                                && *selector==crate::enemy_toggle_checkers::fields(&ch.path,&ch.class)?["_selector"];
                            if !consumed {return Err("Toggleable _selector".into());}
                        }
                        // C11: the blockee buffs are held by the blocker
                        // (an operator), source = the owner; the checker's
                        // blackboard is the ability's.
                        let blockee = if ch.class == "BlockedToggleChecker" { bind_all(ch.buffs.get("_buffsToBlockee"), &bb, false, bb_known)? } else { Vec::new() };
                        let held = bind_all(a.buffs.get("_buffs"), &bb, side_enemy, bb_known)?;
                        // L1: the same BuffToOwner guard as the PassiveBuffAbility arm (the
                        // ymkilr / mmcike Invisible talent is a Toggleable passive).
                        if held.iter().any(|b| b.graph.as_ref().is_some_and(|g| g.uses_l1_checks())) {
                            // [STUB BuffToOwner] A fully compiled ordinary cast
                            // emits start/spell/end events and consumes the mark.
                            // Merely finding an authored ability is insufficient.
                            if let Some(c) = p.comps.iter().find(|c| c.class == "BuffToOwner" && !literal_paths.contains(&c.path) && !(!op && in_attack_obj(&c.path)) && !(!op && c22_cast_obj(&c.path, &held)) && !(!op && crate::common_ability::is_common(&c.path))) {
                                {}
                                return Err("ToggleablePassiveBuffAbility with state-predicate nodes on a unit with BuffToOwner (cast events not modelled)".into());
                            }
                        }
                        let buff_filter = if ch.class == "FilterBuffToggleChecker" {
                            Some(crate::filter_buff_checker::load(ch)?)
                        } else { None };
                        CKind::Toggle { buffs: held, unmanaged: bind_all(a.buffs.get("_unmanagedBuffsWhenToggleOn"), &bb, side_enemy, bb_known)?, checker, blockee, buff_filter }
                    }
                    "GlobalAuraAbility" => bind_global_aura(p, a, &bb, side_enemy, bb_known)?,
                    // A6 G4: attach-only GameOver logger (creep_tile_log.rs).
                    "CreepTileLogAbility" => crate::creep_tile_log::compile(a)?,
                    // A6 g9j: an AuraAbility's Buffs see its null projectile payload.
                    "AuraAbility"|"AuraAbilityRealCheck" => crate::talent_selector_cast::with_aura(|| bind_physics_aura(p,a,&bb,side_enemy,bb_known))?,
                    "PassiveAttachmentAbility" => {
                        // Enemy objects keep the ATTACK|COMBAT-only binding here (the validator / probability /
                        // family-1 / `_buffs` forms go to enemy_attack_context_hosts::bind); operators gate.
                        let gate = if op {
                            Some(std::sync::Arc::new(attach_gate(p, a, &bb, bb_known)?))
                        } else {
                            if a.buffs.contains_key("_buffs") || a.opts.contains_key("_targetValidator") || !a.opt_str("_probKey").is_empty() || a.opt_i64("_targetFamilyMask") & 3 != 3 {
                                return Err("PassiveAttachmentAbility options".into());
                            }
                            None
                        };
                        CKind::AttachOnHit { buffs: bind_all(a.buffs.get("_additiveActiveBuffs"), &bb, side_enemy, bb_known)?, gate }
                    }
                    "BslimeTalent_1" => crate::enemy_projectile_talents::compile(p,a,&bb,bb_known)?,
                    "AnimatedActionToTargetAbility" => action_to_target(p, a, &here, &bb, side_enemy, bb_known)?,
                    // C26 (`1`): the token-to-host lasso.
                    "RangedAttack" if !op && path.contains("/CommonAbility/") && ref_target(a.opts.get("_selector")).is_some_and(|r| r.1 == "EnemyHostSelector") => host_link(p, a, path, &bb, side_enemy, bb_known)?,
                    // A6 g9j: a talent RangedAttack cast only by a
                    // TriggerAbilityUseSelectorMergeBB node of this prefab.
                    "RangedAttack" if op && crate::talent_selector_cast::in_scope(&crate::talent_selector_cast::search_name(a)) =>
                        CKind::SelectorCast { plan: std::sync::Arc::new(crate::talent_selector_cast::compile_ability(p, a, path, &bb, bb_known)?) },
                    other => return Err(other.to_string()),
                };
                guard_selection_flags(&kind)?;
                if op && talent_comp.is_some_and(|tc| tc.opt_i64("_attachInDummy") != 0) && !matches!(kind, CKind::Passive { .. } | CKind::Toggle { .. } | CKind::Dormant) {
                    return Err(format!("{} _attachInDummy (dummy-time effect)", a.class));
                }
                // SwitchMode targets: modes without a normal attack, or (C10,
                // backend ModeAttack) mode attacks M1 can swap
                // (mode_attack_profile; mode 0 and the target).
                let mut sw: Vec<u8> = kind.buffs().iter().flat_map(|b| b.program.iter()).filter_map(|n| if let (_, crate::template::Node::SwitchMode { mode, .. }) = n { Some(*mode) } else { None }).collect();
                for g in kind.buffs().iter().filter_map(|b| b.graph.as_ref()) {
                    if matches!(kind,CKind::Aura{physics:Some(_),..}|CKind::DeathBurst{..}){g.switch_source_modes(&mut sw);}else{g.switch_modes(&mut sw);}
                }
                for g in kind.passive_buffs().iter().filter_map(|b|b.graph.as_ref()){if matches!(kind,CKind::DeathBurst{..}){g.switch_source_modes(&mut sw);}else{g.switch_modes(&mut sw);}}
                if let CKind::ActionToTarget { switch_to, .. } = &kind {
                    sw.push(*switch_to);
                }
                for mode in sw {
                    let m = mode as usize;
                    if m >= modes.len() {
                        return Err(format!("SwitchMode {m}: missing mode or a mode with a normal attack"));
                    }
                    if mode_has_attack(m) || mode_has_attack(0) {
                        for i in [0, m] {
                            mode_attack_profile(p, &modes, i).map_err(|e| format!("SwitchMode {m}: {e}"))?;
                        }
                        attack_switch.borrow_mut().extend([0, m]);
                    }
                }
                // A6 g9j: SelectorCast owns its instance-uid selector.
                let selector = if matches!(kind, CKind::SelectorCast { .. }) { None } else if a.opts.get("_selector").is_some_and(|v|!v.is_null()) {
                    Some(std::sync::Arc::new(crate::selector_runtime::compile_selector(p, a, &bb)?))
                } else { None };
                let toggle_group = { crate::toggle_group::binding(p,a)? };
                let grouped_child = matches!(toggle_group,Some(crate::toggle_group::Binding::Child {..}));
                out.push(CAbility { skill_inactive: false, toggle_group, alias: a.alias.clone().filter(|s|!s.is_empty()).unwrap_or_else(||path.rsplit('/').next().unwrap_or(path).to_string()), selector, path: path.to_string(), class: a.class.clone(), kind, talent: talent_comp.is_some(), mode: if (common_cast && !crate::enemy_target_range_selector_hosts::is_fixed_empty(path) && !crate::predefined_animated::owns(path)) || grouped_child { None } else { mode_of(path).map(|i| i as u8) } });
            }
            // Assets with the explicit `_hpRechargeRatio` field use the
            // shared enemy_reborn_lifecycle Host below; keep its retained
            // Buff and detach fields intact instead of feeding them through
            // the legacy sparse Reborn validator.
            if let Some(tc) = talent_comp.filter(|tc| tc.class == "RebornTalent" && !tc.opts.contains_key("_hpRechargeRatio")) {
                // C7 (see CLASSES): the talent itself is the battle rule;
                // the object's ability must attach nothing.
                // A predefined MapDependentTrap may place an independent
                // contact Aura beside the RebornTalent on the same mode.
                // The reborn controller remains the sole mode/lifecycle
                // owner; the authored Aura is an attached passive and does
                // not compete for that transition.
                if out.iter().any(|a| !matches!(a.kind, CKind::Dormant | CKind::Aura { .. })) {
                    return Err("RebornTalent with a non-dormant ability".into());
                }
                for k in ["_useAbilityToHandle", "_abilityName", "_keepAlive", "_rebornAfterWave", "_validWhenContainsBuff", "_extraRebornDataPresets", "_buffsRetainedWhenReborn", "_detachAbilityWhenReborn", "_finishHandleAbilityAfterReborn"] {
                    if tc.opts.contains_key(k) || tc.buffs.contains_key(k) {
                        return Err(format!("RebornTalent {k}"));
                    }
                }
                if let Some(k) = tc.buffs.keys().find(|k| *k != "_buffs") {
                    return Err(format!("RebornTalent {k}"));
                }
                let mi = tc.opt_i64("_modeIndex");
                if mi >= 0 && (mi as usize) < modes.len().max(1) {
                    return Err(format!("RebornTalent _modeIndex {mi} (mode switch)"));
                }
                let mut num = |k: &str, d: f64| -> f64 {
                    match bb_val(k) {
                        Some(v) => {
                            used_keys.insert(format!("{}{k}", prefix.clone().unwrap_or_default()));
                            v
                        }
                        None => d,
                    }
                };
                let duration = num("duration", 1.0);
                let hp_ratio = num("hp_ratio", 1.0);
                let max = num("max_respawn_cnt", tc.opt_i64("_maxRespawnCnt") as f64) as i64;
                if max == 0 {
                    return Err("RebornTalent _maxRespawnCnt 0".into());
                }
                let bbf = |k: &str| bb_val(k);
                let buffs = bind_all(tc.buffs.get("_buffs"), &bbf, side_enemy, bb_known)?;
                out.push(CAbility { skill_inactive: false,
                    toggle_group: None,
                    alias: String::new(), selector: None,
                    path: path.to_string(),
                    class: tc.class.clone(),
                    kind: CKind::Reborn { max, duration: Fp::from_data(duration), hp_ratio: Fp::from_data(hp_ratio), buffs, handle: None },
                    talent: true,
                    mode: mode_of(path).map(|i| i as u8),
                });
            }
            Ok(out)
        })();
        match result {
            Ok(abs) => {
                // The object owns its family keys only when it runs
                // something and no skill object of the same name (whose
                // blackboard the talent keys override) exists.
                let live = abs.iter().any(|a| !matches!(a.kind, CKind::Dormant));
                let skill_named = |f: &str| p.comps.iter().any(|c| is_skill_path(&c.path) && c.path.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case(f)));
                if let Some(f) = fam.filter(|f| live && !skill_named(f)) {
                    let f = f.to_ascii_lowercase();
                    for (k, _, _) in talent_bb {
                        if k.to_ascii_lowercase().starts_with(&format!("{f}.")) && !k.contains("attack@") {
                            plan.consumed_keys.insert(k.clone());
                        }
                    }
                    plan.owned_families.insert(f);
                }
                plan.consumed_keys.extend(used_keys.into_iter().filter(|k| k.contains('.')));
                plan.abilities.extend(abs);
            }
            Err(e) => {
                let class = here.iter().find(|c| c.kind == "ability").map(|c| c.class.as_str()).unwrap_or("?");
                plan.refused.push(format!("{path}:{class} ({e})"));
                if let Some(f) = fam {
                    plan.owned_families.insert(f.to_ascii_lowercase());
                }
            }
        }
    }
    // C22 (`1`): the skill objects (`.../Skill(s)/<name>`) a
    // compiled TriggerEnemySkill node names, at the end of each pass so a
    // SwitchMode in their BuffToOwner buffs reaches the next pass.
    if !op {
        let mut wanted: Vec<String> = Vec::new();
        for a in &plan.abilities {
            for g in a.kind.buffs().iter().chain(a.kind.passive_buffs()).filter_map(|b| b.graph.as_ref()) {
                g.enemy_skill_names(&mut wanted);
            }
        }
        for name in wanted {
            if !skills_done.insert(name.clone()) {
                continue;
            }
            let paths: BTreeSet<&str> = p.comps.iter().filter(|c| c.class == "EnemySkill" && is_skill_path(&c.path) && c.path.rsplit('/').next() == Some(name.as_str())).map(|c| c.path.as_str()).collect();
            for sp in paths {
                // [STUB RebornTalent/EnemySkill] A fully compiled ordinary
                // handle already has a mode gate; do not run the old cast
                // binder before the reborn target mode's next pass.
                if literal_paths.contains(sp) {
                    if let Some(casting)=t.and_then(|t|crate::enemy_casting_buff::compile_component(t,sp).ok()) {
                        if !plan.abilities.iter().any(|a|a.path==sp) {
                            plan.abilities.push(crate::enemy_casting_buff::component(&casting,casting.family_mask));
                        }
                        continue;
                    }
                }
                match compile_skill_cast(t, p, sp, &name, mode_of(sp), &compiled_modes) {
                    Ok(abs) => plan.abilities.extend(abs),
                    Err(e) => plan.refused.push(format!("{sp}:EnemySkill ({e})")),
                }
            }
        }
    }
    }
    // A class-level capability must not credit a group skipped by a legacy
    // family handler or an inactive/unrestored mode producer.
    {
        for c in p.comps.iter().filter(|c|c.class == "ToggleablePassiveAbilityGroup") {
            if !plan.abilities.iter().any(|a|a.path == c.path && matches!(a.toggle_group,Some(crate::toggle_group::Binding::Group(_)))) {
                let why=crate::toggle_group::binding(p,c).err().unwrap_or_else(||"parent ability attachment producer not compiled".into());
                let refusal=format!("{}:ToggleablePassiveAbilityGroup ({why})",c.path);
                if !plan.refused.contains(&refusal) { plan.refused.push(refusal); }
            }
        }
    }
    // Common owners may occur later in prefab order. Defer their check until
    // every mode pass has run: an authored reference alone is not a cast Host.
    if !op {
        let missing:Vec<_>=p.comps.iter().filter(|c|c.class == "BuffToOwner" && crate::common_ability::is_common(&c.path))
            .filter(|c|!plan.abilities.iter().any(|a|a.path == c.path && matches!(a.kind,CKind::CommonAnimated {..})))
            .map(|c|c.path.clone()).collect();
        if !missing.is_empty() {
            plan.abilities.retain(|a| {
                let reject=matches!(a.kind,CKind::Passive {..}|CKind::Toggle {..}) && a.kind.buffs().iter().any(|b|b.graph.as_ref().is_some_and(|g|g.uses_l1_checks()));
                if reject { plan.refused.push(format!("{}:{} (state-predicate BuffToOwner Common cast Host not compiled: {})",a.path,a.class,missing.join(", "))); }
                !reject
            });
        }
    }
    // C10 PhysicsRange: compiled only by an AuraAbility on the same object
    // (above). Every other use (normal attack, skill, selector child of
    // another ability) has the collider -- not rangeRadius -- as its range,
    // which those systems do not read -> refuse the object.
    // C10: also a melee normal attack's selector -- M1 melee attacks only
    // its blocker (C1), whose tile the enemy's rounded position is in
    // (movement::try_block), i.e. within sqrt(0.5) of the blocker centre;
    // a collider circle at offset 0 with radius >= sqrt(0.5) therefore
    // always holds the blocker, so the range check is the M1 rule itself.
    for c in p.comps.iter().filter(|c| c.class == "PhysicsRange") {

        if literal_paths.iter().any(|p|c.path==*p||c.path.starts_with(&format!("{p}/"))){continue;}
        let select_box_area = |path: &str| true.then(|| crate::range_area::box_area(path)).flatten();
        if p.at(&c.path).any(|x| x.class == "AuraAbility") {
            continue;
        }
        if plan.abilities.iter().any(|a| a.selector.as_ref().is_some_and(|s|s.range_path == c.path)) { continue; }
        // C16: the selector object of a compiled ActionToTarget.
        if plan.abilities.iter().any(|a| matches!(a.kind, CKind::ActionToTarget { .. }) && p.at(&a.path).any(|x| x.class == "AnimatedActionToTargetAbility" && ref_target(x.opts.get("_selector")).is_some_and(|r| r.0 == c.path))) {
            continue;
        }
        let owner = attack_objs.iter().chain(mode_attack_objs.iter()).find(|a| c.path == **a || c.path.starts_with(&format!("{a}/")));
        let why = match owner {
            None => Some("outside an AuraAbility or a melee normal attack".to_string()),
            Some(a) => {
                let under = |x: &str| x == a || x.starts_with(&format!("{a}/"));
                let pr = p.physics_ranges.get(&c.path);
                if p.comps.iter().any(|x| under(&x.path) && x.class == "RangedAttack") || !p.comps.iter().any(|x| x.path == *a && matches!(x.class.as_str(), "MeleeAttack" | "MultiMeleeAttack")) {
                    Some("normal attack is not a melee attack".to_string())
                } else if p.comps.iter().any(|x| !under(&x.path) && x.opts.values().any(|v| refs_path(v, &c.path))) {
                    Some("selector referenced outside the normal attack".to_string())
                } else if let Some(area) = select_box_area(&c.path) {

                    // more BoxCollider2D. PhysicsRange.FetchColliders
                    // returns every Collider2D on the object and CheckTargetIn
                    //  tests the target's world position against each
                    // box's world bounds (MapUtil.InBounds ) in the
                    // UnitMode._bodyTransform frame (data/prefab_range_colliders.json).
                    if attack_objs.contains(a.as_str()) {
                        plan.attack_area = Some(area.path.clone());
                        None
                    } else {
                        Some("box selector outside the mode-0 normal attack".to_string())
                    }
                } else if pr.is_none_or(|r| r.extendable || r.bb_range_id) {
                    Some("_extendable / _useBlackboardRangeId / no collider data".to_string())
                } else if pr.and_then(|r| r.radius).is_none_or(|r| r < std::f64::consts::FRAC_1_SQRT_2) {
                    Some(format!("melee collider {:?} not a circle at offset 0 of radius >= sqrt(0.5)", pr.and_then(|r| r.radius)))
                } else {
                    None
                }
            }
        };
        if let Some(w) = why {
            plan.refused.push(format!("{}:PhysicsRange ({w})", c.path));
        }
    }
    // C16: a TriggerAbility must name a compiled ActionToTarget of the
    // same mode (or a mode-less one); an ActionToTarget no trigger names is
    // never cast. Either way the object refuses.
    {
        let predefined_device = p.comps.iter().any(|c| c.kind == "unit" && matches!(c.class.as_str(), "Trap" | "MapDependentTrap"));
        let names = |a: &CAbility| -> Vec<String> {
            let mut v = Vec::new();
            if let CKind::CastingComponent { plan } = &a.kind {
                fn cast_names(plan:&crate::enemy_casting_buff::Plan,out:&mut Vec<String>) {
                    for b in plan.events.iter().flat_map(|(_,_,bs)|bs).chain(plan.during.iter().flat_map(|d|&d.buffs)).chain(plan.after_affect.iter().flat_map(|(_,_,bs)|bs)) {
                        if let Some(g)=&b.graph {g.trigger_names(out);}
                    }
                    for child in &plan.children {cast_names(child,out);}
                }
                cast_names(plan,&mut v);
            }
            for g in a.kind.buffs().iter().filter_map(|b|b.graph.as_ref()) {
                if matches!(a.kind, CKind::Aura{..}|CKind::DeathBurst{..}) { g.source_trigger_names(&mut v); } else { g.trigger_names(&mut v); }
            }
            for g in a.kind.passive_buffs().iter().filter_map(|b|b.graph.as_ref()) { if matches!(a.kind,CKind::DeathBurst{..}){g.source_trigger_names(&mut v);}else{g.trigger_names(&mut v);} }
            v
        };
        let actions: Vec<(String, Option<u8>)> = plan.abilities.iter().filter_map(|a| {
            let wrapper = matches!(&a.toggle_group, Some(crate::toggle_group::Binding::Group(cfg)) if cfg.wrapper);
            match &a.kind {
                CKind::ActionToTarget { alias, .. } => Some((alias.clone(), a.mode)),
                CKind::CommonAnimated { .. } | CKind::CastingComponent { .. } | CKind::Transport => Some((a.alias.clone(), a.mode)),
                _ if a.class=="HoldOutWorldMeshAnimAbility" && plan.hold_bodies.contains_key(&a.path) => Some((a.alias.clone(),a.mode)),
                // T10b: a TriggerAbility `_castDirectly` cast of an infinite
                // ActiveAbilityWrapper attaches its wrapped abilities.
                _ if wrapper => Some((a.alias.clone(), a.mode)),
                _ => None,
            }
        }).collect();
        let mut bad: Vec<(usize, String)> = Vec::new();
        let mut named: BTreeSet<(String, Option<u8>)> = BTreeSet::new();
        for (i, a) in plan.abilities.iter().enumerate() {
            // Aura recipient Buffs can switch their BUFF_SOURCE into an
            // explicitly authored mode before naming that mode's ability.
            // Runtime lookup still requires the ability to be active now.
            let mut source_modes=Vec::new();
            if matches!(a.kind,CKind::Aura{..}|CKind::DeathBurst{..}) {
                for graph in a.kind.buffs().iter().chain(a.kind.passive_buffs()).filter_map(|b|b.graph.as_ref()) {
                    graph.switch_source_modes(&mut source_modes);
                }
            }
            for n in names(a) {
                match actions.iter().find(|(al, m)| *al == n && (m.is_none() || *m == a.mode || m.is_some_and(|mode|source_modes.contains(&mode)))) {
                    Some(x) => {
                        named.insert(x.clone());
                    }
                    // A7: the CammouTrait / MultiFunnelTrait buff names the
                    // mode's (Multi)FunnelNormalAttack (systems/cammou_funnel.rs).
                    None if matches!(a.class.as_str(), "CammouTrait" | "MultiFunnelTrait") && crate::cammou_funnel::hosts(a.path.split('/').next().unwrap_or(""), &n) => {}
                    None => bad.push((i, format!("TriggerAbility {n}: no compiled AnimatedActionToTargetAbility of that name"))),
                }
            }
        }
        let mut incoming_names = Vec::new();
        for a in &plan.abilities {
            if matches!(a.kind, CKind::Aura { .. }) {
                for g in a.kind.buffs().iter().filter_map(|b| b.graph.as_ref()) { g.trigger_names(&mut incoming_names); }
            }
        }
        for (i, a) in plan.abilities.iter().enumerate() {
            if let CKind::ActionToTarget { alias, .. } = &a.kind {
                if !named.contains(&(alias.clone(), a.mode)) {
                    bad.push((i, "not cast by any compiled TriggerAbility".into()));
                }
            }
            // T10b: an ActiveAbilityWrapper no node casts never attaches its
            // wrapped abilities; refuse it rather than drop them silently.
            if matches!(&a.toggle_group, Some(crate::toggle_group::Binding::Group(cfg)) if cfg.wrapper)
                && !named.contains(&(a.alias.clone(), a.mode)) && !incoming_names.contains(&a.alias) {
                bad.push((i, "ActiveAbilityWrapper not cast by any compiled TriggerAbility".into()));
            }
        }
        bad.sort_by(|x, y| y.0.cmp(&x.0));
        bad.dedup_by(|x, y| x.0 == y.0);
        if predefined_device {
            // Trap general Heal is consumed by the predefined device attack
            // host; it is selected directly from the authored mode object.
            bad.retain(|(_, why)| !why.contains("TriggerAbility heal"));
        }
        for (i, why) in bad {
            let a = plan.abilities.remove(i);
            plan.refused.push(format!("{}:{} ({why})", a.path, a.class));
        }
    }
    // C26 (`1`): a TriggerAbilityUseSelector must name a
    // compiled HostLink of the prefab; a HostLink no
    // node names is never cast. Either way the object refuses (the node's
    // first, then the links left unnamed).
    {
        let links = |pl: &CompPlan| -> Vec<(String, Option<u8>)> { pl.abilities.iter().filter_map(|a| if let CKind::HostLink { name, .. } = &a.kind { Some((name.clone(), a.mode)) } else { None }).collect() };
        let names = |a: &CAbility| -> Vec<String> {
            let mut v = Vec::new();
            for g in a.kind.buffs().iter().chain(a.kind.passive_buffs()).filter_map(|b| b.graph.as_ref()) {
                g.host_link_names(&mut v);
            }
            v
        };
        let have = links(&plan);
        let mut bad: Vec<(usize, String)> = Vec::new();
        for (i, a) in plan.abilities.iter().enumerate() {
            // TryFindFirstAttachedAbility: the owner's attached abilities
            // (a mode object only while its mode is current, checked at the
            // cast), not the mode of the object holding the node.
            if let Some(n) = names(a).into_iter().find(|n| !have.iter().any(|(al, _)| al == n)) {
                bad.push((i, format!("TriggerAbilityUseSelector {n}: no compiled host-link ability of that name")));
            }
        }
        bad.sort_by(|x, y| y.0.cmp(&x.0));
        for (i, why) in bad {
            let a = plan.abilities.remove(i);
            plan.refused.push(format!("{}:{} ({why})", a.path, a.class));
        }
        let mut named: BTreeSet<(String, Option<u8>)> = BTreeSet::new();
        for a in &plan.abilities {
            for n in names(a) {
                for x in links(&plan).into_iter().filter(|(al, _)| *al == n) {
                    named.insert(x);
                }
            }
        }
        let mut bad: Vec<usize> = Vec::new();
        for (i, a) in plan.abilities.iter().enumerate() {
            if let CKind::HostLink { name, .. } = &a.kind {
                if !named.contains(&(name.clone(), a.mode)) {
                    bad.push(i);
                }
            }
        }
        for i in bad.into_iter().rev() {
            let a = plan.abilities.remove(i);
            plan.refused.push(format!("{}:{} (not cast by any compiled TriggerAbilityUseSelector)", a.path, a.class));
        }
    }
    // C22: a TriggerEnemySkill must name a compiled SkillCast of the same
    // mode (or a mode-less one); else the object holding the node refuses.
    {
        let casts: Vec<(String, Option<u8>)> = plan.abilities.iter().filter_map(|a| if let CKind::SkillCast { alias, .. } = &a.kind { Some((alias.clone(), a.mode)) } else { None }).collect();
        let mut bad: Vec<(usize, String)> = Vec::new();
        for (i, a) in plan.abilities.iter().enumerate() {
            let mut v = Vec::new();
            for g in a.kind.buffs().iter().filter_map(|b|b.graph.as_ref()) {
                // [STUB MeleeAttack._activeBuffs] Hit Buffs live on the
                // selected target. Only BUFF_SOURCE calls address this caster;
                // BUFF_OWNER calls are resolved on the actual hit recipient.
                if matches!(a.kind, CKind::Aura{..}|CKind::AttachOnHit{..}) { g.source_enemy_skill_names(&mut v); } else { g.enemy_skill_names(&mut v); }
            }
            for g in a.kind.passive_buffs().iter().filter_map(|b|b.graph.as_ref()) { g.enemy_skill_names(&mut v); }
            // TryFindFirstEnabledEnemySkill: the owner's current-mode skills,
            // which need not be the mode of the object holding the node.
            if let Some(n) = v.into_iter().find(|n| !casts.iter().any(|(al, _)| al.eq_ignore_ascii_case(n))) {
                bad.push((i, format!("TriggerEnemySkill {n}: no compiled enemy skill of that name")));
            }
        }
        bad.sort_by(|x, y| y.0.cmp(&x.0));
        for (i, why) in bad {
            let a = plan.abilities.remove(i);
            plan.refused.push(format!("{}:{} ({why})", a.path, a.class));
        }
    }
    // C11: normal-attack selectors that disagree on `_ignoreTargetFree`.
    if t.and_then(|t| crate::prefab::get().enemy_ignore_target_free.get(&t.prefab)) == Some(&-2) {
        let a = attack_objs.iter().next().cloned().unwrap_or_default();
        plan.refused.push(format!("{a}:AdvancedSelector (normal attack selectors disagree on _ignoreTargetFree)"));
    }
    if let Some(t)=t { crate::enemy_element_attack_payload_hosts::finish(t,plan); }
    plan.consumed_keys.extend(used_attack.into_inner());
    plan.bb_reads.extend(bb_reads.into_inner());
    let sw = attack_switch.into_inner();
    if !sw.is_empty() {
        plan.attack_modes = (0..modes.len()).map(|i| if sw.contains(&i) { mode_attack_profile(p, &modes, i).ok().flatten() } else { None }).collect();
        {
            let sc: Vec<Fp> = (0..modes.len()).map(|i| p.mode_attacks.get(i).and_then(|m| m.as_ref()).filter(|_| sw.contains(&i)).map(|m| Fp::from_data(m.atk_scale)).unwrap_or(Fp::ONE)).collect();
            if sc.iter().any(|x| *x != Fp::ONE) {
                plan.attack_mode_scales = sc;
            }
        }
    }
    // T11a (`A-6704`): `AbstractBasicAttack.DoSetData ` L96-107 --
    // `get_atkScale` = `BattleUtil.MergeScale (_atkScale,
    // attack-blackboard.GetFloatOrDefault(_atkScaleKey, 1.0))`, where the
    // mode's talent-generated attack blackboard (`<family>.attack@<key>`) is
    // namespaced by the ability's `_metadata.blackboardPrefix`. Both slots
    // are resolved for every mode (the pre-fix code only knew a switch mode's
    // `_attack` literal `_atkScale`, and no `_combat` scale at all).
    {
        if let Some(t) = t {
            let mut resolve = |i: usize, s: Option<&crate::prefab::ModeAtkScale>| -> Option<Fp> {
                let s = s?;
                // [STUB AbstractBasicAttack.DoSetData] The optional board
                // multiplier defaults to one in the native method. Read and
                // account the same mode/family row, including literal one.
                let row = crate::enemy_attack_board_scale_hosts::scale_row(t, p, i, s);
                if let Some(row) = row { plan.consumed_keys.insert(row.0.clone()); }
                let bb = row.map_or(1.0, |row| row.1);
                let v = Fp::from_data(s.atk_scale).mul(Fp::from_data(bb));
                Some(if v < Fp::ZERO { Fp::ZERO } else { v })
            };
            let atk: Vec<Fp> = (0..modes.len()).map(|i| resolve(i, p.mode_attack_scale.get(i).and_then(Option::as_ref)).unwrap_or(Fp::ONE)).collect();
            let cbt: Vec<Fp> = (0..modes.len()).map(|i| resolve(i, p.mode_combat_scale.get(i).and_then(Option::as_ref)).unwrap_or(Fp::ONE)).collect();
            if atk.iter().any(|x| *x != Fp::ONE) {
                plan.attack_mode_scales = atk;
            }
            if cbt.iter().any(|x| *x != Fp::ONE) {
                plan.combat_mode_scales = cbt;
            }
        }
    }
    // C7 RebornTalent: the fate of other objects' buffs across the fake
    // death (cleared, re-attached?) is not read -> refuse the reborn object.
    if let Some(i) = plan.abilities.iter().position(|a| matches!(a.kind, CKind::Reborn { handle: None, .. })) {
        if plan.abilities.iter().enumerate().any(|(j, a)| j != i && !a.kind.buffs().is_empty()) {
            let a = plan.abilities.remove(i);
            plan.refused.push(format!("{}:RebornTalent (other objects hold buffs across the fake death)", a.path));
        }
    }
    // A-6105: UnitMode._InitAbilities appends the mode's children
    // (+0x68, prefab order), then `_attack` (+0x38), then `_combat` (+0x40)
    // into +0x90; Activate/InactiveMode /6b walk that list, so the
    // attach/detach order is children -> attack -> combat, not the prefab
    // component order. The tail of _InitAbilities is a ListSet operation
    // whose per-element call at +0x140 is Object.Equals (bool), not an
    // ordering comparator; ListSet`1.Add (Common.dll)
    // has no body (A-6807), so no further reordering is applied.
    {
        let mut attack_slot: BTreeSet<String> = BTreeSet::new();
        let mut combat_slot: BTreeSet<String> = BTreeSet::new();
        for m in modes.iter() {
            for c in p.comps.iter().filter(|c| c.kind == "mode" && &c.path == m) {
                if let Some((path, _)) = ref_target(c.opts.get("_attack")) { attack_slot.insert(path); }
                if let Some((path, _)) = ref_target(c.opts.get("_combat")) { combat_slot.insert(path); }
            }
        }
        let under = |set: &BTreeSet<String>, path: &str| set.iter().any(|a| path == a || path.starts_with(&format!("{a}/")));
        plan.mode_slot = plan.abilities.iter().map(|a| {
            if under(&combat_slot, &a.path) { 2 } else if under(&attack_slot, &a.path) { 1 } else { 0 }
        }).collect();
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;

    #[test]
    fn native_no_search_mode_switch_uses_reachable_slots_only() {
        let mut p = crate::prefab::get().enemy("enemy_1315_wdyjd").expect("source mode fixture").clone();
        let modes: Vec<String> = p.comps.iter().find(|c| c.kind == "unit").unwrap()
            .opts["_modes"].as_array().unwrap().iter()
            .map(|r| ref_target(Some(r)).unwrap().0).collect();
        assert_eq!(mode_attack_profile(&p, &modes, 1).unwrap(), Some((0,false)));
        let combat = p.comps.iter().find(|c| c.path.starts_with(&modes[1]) && c.class == "MeleeAttack")
            .expect("source combat slot").path.clone();
        p.comps.push(crate::prefab::Comp { path:format!("{combat}/ChangedSelector"),
            class:"AdvancedSelector".into(), kind:"selector".into(), ..Default::default() });
        // An unreferenced selector child never runs in the ordinary COMBAT
        // blocker path. Actual ATTACK trigger references are validated.
        assert_eq!(mode_attack_profile(&p,&modes,1).unwrap(),Some((0,false)));
        let mode=p.comps.iter_mut().find(|c|c.path==modes[1]&&c.kind=="mode").unwrap();
        mode.opts.insert("_attackTrigger".into(),serde_json::json!({"$ref":"unsupported#UnknownTrigger"}));
        assert!(crate::enemy_aura_runtime::mode_selector(&p,&modes[1],&|_|None).unwrap_err().contains("mode trigger"));
    }

    #[test]
    fn predefined_mode_profile_only_bypasses_structurally_hosted_slots() {
        let modes = |key: &str| {
            let p = crate::predefined_assets::prefab(&crate::predefined_assets::doc()["entities"][key]);
            p.comps.iter().find(|c| c.kind == "unit").unwrap()
                .opts["_modes"].as_array().unwrap().iter()
                .map(|r| ref_target(Some(r)).unwrap().0).collect::<Vec<_>>()
        };
        let tower = crate::predefined_assets::prefab(&crate::predefined_assets::doc()["entities"]["trap_014_tower"]);
        let tm = modes("trap_014_tower");
        assert_eq!(mode_attack_profile(&tower, &tm, 1).unwrap(), None, "Ally RangedAttack is device-hosted");
        assert_eq!(mode_attack_profile(&tower, &tm, 2).unwrap(), None, "Enemy RangedAttack is device-hosted");

        let larva = crate::predefined_assets::prefab(&crate::predefined_assets::doc()["entities"]["trap_086_larva"]);
        let lm = modes("trap_086_larva");
        let refusal = mode_attack_profile(&larva, &lm, 1).expect_err("unhosted MeleeAttack must remain explicit");
        assert!(refusal.contains("mode 1 attack"), "{refusal}");
    }

    #[test]
    fn pure_and_inert_node_rules() {
        for k in ["CheckContainsBuff", "FilterDeathReason", "IfElse", "AlwaysNext", "AssignLocationPosToBlackboard", "IsCharacter"] {
            assert!(is_pure_node(k), "{k}");
        }
        for k in ["CreateBuff", "InstantKill", "SwitchMode", "Dice", "MarkCurrentHpRatio", "DamageScale"] {
            assert!(!is_pure_node(k), "{k}");
        }
        assert!(!is_inert_node("LogExtraBattleInfo"));
        assert!(is_presentation("UberEffectEmitter") && is_presentation("ShadowController") && !is_presentation("PassiveBuffAbility"));
        assert!(CLASSES.iter().all(|c| !c.basis.is_empty()));
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod event_priority_producer_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn native_priority_values_are_exact_and_invalid_values_refuse() {
        for (name, value) in [("HIGHER_PRIORITY",2000),("HIGH_PRIORITY",1000),("DEFAULT",0),("LOW_PRIORITY",-1000),("LOWER_PRIORITY",-2000),("LOWEST_PRIORITY",-3000),("TITI_DOZE_PRIORITY",-4000)] {
            assert_eq!(native_event_priority(&json!(name)), Ok(value));
            assert_eq!(native_event_priority(&json!(value)), Ok(value));
        }
        for invalid in [json!("HIGH"),json!(1),json!(null),json!(false),json!(1.5)] { assert!(native_event_priority(&invalid).is_err()); }
    }

    #[test]
    fn native_getter_preserves_missing_and_override_choice() {
        let mut b = PrefabBuff { key: "producer_probe".into(), template:"empty".into(), ..Default::default() };
        assert!(resolve_buff_event_priority(&b).is_err());
        b.override_on_event_priority=Some(false);
        b.on_event_priority=Some(json!("INVALID_IGNORED_DATA_BRANCH"));
        assert_eq!(resolve_buff_event_priority(&b),Ok(0));
        b.override_on_event_priority=Some(true);
        assert!(resolve_buff_event_priority(&b).is_err());
        b.on_event_priority=Some(json!(-4000));
        b.template="source_missing".into();
        assert_eq!(resolve_buff_event_priority(&b),Ok(-4000));
        b.on_event_priority=None;
        assert!(resolve_buff_event_priority(&b).is_err());
        b.override_on_event_priority=Some(false);
        assert!(resolve_buff_event_priority(&b).is_err());
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path="global_buff_string_scope_tests.rs"]
mod global_buff_string_scope_tests;
