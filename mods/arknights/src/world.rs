//! Entities are integer ids (`Uid`, index into every component vector);
//! components are parallel vectors, `Option` where a component is not
//! universal. Ids are never reused within a battle, so id order is
//! registration order.

use crate::attributes::AttrSet;
use crate::data::{Cell, DamageType};
use crate::event::{Side, UnitRef};
use crate::fp::Fp;

pub use td_core::world::{
    Attack, Blocker, Mover, PeriodicTimer, SkillState, SpRecoveryTimer, Stats, Uid,
};

/// Rule-pack target priority selector modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selector {
    BlockedOrAdvanced,
    Advanced,
    SecondaryFilterAdvancedFlyFirst,
}

impl Selector {
    pub fn name(self) -> &'static str {
        match self {
            Selector::BlockedOrAdvanced => "BlockedOrAdvanced/HATRED_DES",
            Selector::Advanced => "Advanced/HATRED_DES",
            Selector::SecondaryFilterAdvancedFlyFirst => {
                "SecondaryFilterAdvanced/HATRED_DES+FLY_FIRST"
            }
        }
    }
}

/// Per-unit passive talent runtime timers and flags.
#[derive(Clone, Debug, Default)]
pub struct TalentState {
    pub low_hp_done: bool,
    pub periodic: Fp,
    pub ready_at: Fp,
    pub evade_until: Fp,
    pub blocker_buff: Option<u32>,
}

/// Rule-pack entity termination reason codes.
pub mod finish {
    pub const NONE: u8 = 0;
    pub const REACH_EXIT: u8 = 1;
    pub const HP_ZERO: u8 = 2;
    pub const FALLDOWN: u8 = 3;
    pub const WITHDRAW: u8 = 4;
    pub const DEADLIKE_WITHDRAW: u8 = 5;
    pub const SILENT_WITHDRAW: u8 = 6;
    pub const OTHER: u8 = 7;
    pub const HP_ZERO_WITH_NO_SOURCE: u8 = 8;
    pub const NAMES: [&str; 13] = [
        "NONE",
        "REACH_EXIT",
        "HP_ZERO",
        "FALLDOWN",
        "WITHDRAW",
        "DEADLIKE_WITHDRAW",
        "SILENT_WITHDRAW",
        "OTHER",
        "HP_ZERO_WITH_NO_SOURCE",
        "REPLACED",
        "RESPAWN_SELF",
        "MOVE_LIKE_RESPAWN_SELF",
        "MOVE_LIKE_RESPAWN_EXTERNAL",
    ];

    pub fn is_death(r: u8) -> bool {
        matches!(
            r,
            HP_ZERO | DEADLIKE_WITHDRAW | FALLDOWN | HP_ZERO_WITH_NO_SOURCE
        )
    }
}

/// C17 (`1`): an operator normal-attack cast in flight
/// (`attack_timing.rs`): the spell waits for the pre-delay, the cast ends
/// m_attackTime after its start.
#[derive(Clone, Debug)]
pub struct OpCast {
    pub cached_duration: Fp,
    pub reset_cd_strategy: Option<u8>,
    pub cast_mode: Option<u8>,
    ///  L55-83: exact casting state/slot survive callbacks.
    pub state: u8,
    pub slot: u8,
    /// Internal handle for the native registered ReplacementSkill binding.
    /// Held until the ability finish callback, never consumed at cast start.
    pub replacement: Option<(crate::buff::BuffUid, bool)>,
    pub spells_done: u32,
    /// get_allowNoTarget of the casting Ability (ability_cooldown.rs): a
    /// spell without a target runs empty instead of FinishIfNot(3).
    pub allow_no_target: bool,
    pub finish_reason: u8,
    pub cast_left: Fp,
    pub hit_left: Fp,
    /// The slot's `_escapeTime` (AttackState finish callback ).
    pub escape: Fp,
    /// The spell still to come (None once it ran).
    pub hit: Option<OpHit>,
    /// C18 MultiMeleeAttack: the delays from each spell to the next one
    /// still to come (last first), and the spell they repeat.
    pub more: Vec<Fp>,
    pub again: Option<OpHit>,
    /// P3 D14: the cast's pre-delay coroutine (StartCoroutine order) and
    /// whether its due spell waits for the coroutine phase of this frame.
    pub strike_co: Option<u64>,
    pub strike_due: bool,
    /// The post-delay wait (EasyToStartAbility.OnWaitForPostDelay f9bf30, a
    /// coroutine) ended this frame: the cast end and the chained next
    /// attack resume in the coroutine phase.
    pub end_due: bool,
    /// P3 mystic: a MultiChargeRangedAttack charge action (CastToTarget
    /// f5f330); its spell charges the group (OnCastOnTarget f5fbb0).
    pub charge: bool,
}

/// C17: the spell of an operator attack cast, fixed at the cast start
/// (targets, attack modifier, damage type, hit crowd control, projectile).
#[derive(Clone, Debug)]
pub struct OpHit {
    /// AbilityStandard.OnOutputAttackOrHeal: once after the first successful
    /// spell, never at cast start or again for later MultiMeleeAttack spells.
    pub recover_sp: bool,
    pub selector: Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>,
    pub replacement_targets: Option<crate::replacement::TargetSpec>,
    pub input_target: Uid,
    pub targets: Vec<Uid>,
    pub times: u32,
    pub scale: Fp,
    pub dtype: DamageType,
    pub healer: bool,
    pub cc: Vec<crate::buff::SpecId>,
    pub proj: Option<std::sync::Arc<crate::nodes::ProjSpec>>,
    /// `_selectTargetTiming` 1: the targets are searched again at the
    /// spell (this many; 0 = the single-target selector).
    pub reselect: Option<usize>,
    /// Review round 4: the Default MeleeAttack's input-point area
    /// (area_melee.rs); the spell hits what it finds around the input
    /// target instead of the input target alone.
    pub area: Option<std::sync::Arc<crate::area_melee::AreaMelee>>,
}



#[derive(Clone, Debug)]
pub struct OperatorComp {
    pub template: u16,
    pub tile: Cell,
    pub melee: bool,
    pub deploy_seq: u32,
    /// Bitset over map cells (row * width + col) covered by the range.
    pub range_bits: crate::grid_range::GridRange,
    /// Range grid facing RIGHT before rotation (for forward extension).
    pub range_dir: crate::snapshot::Direction,
    pub range_extend: i64,
    pub skill: Option<SkillState>,
    pub fly_first: bool,
    pub selector: Selector,
    /// C4 play time of the deploy (conditional talents).
    pub deployed_at: Fp,
    /// C4 conditional talent part state (`systems/cond.rs`).
    pub cond: Vec<crate::systems::cond::CondRt>,
    /// C12-O: the ActiveBuffAbility buffs of the running skill (removed
    /// when the skill stops affecting).
    pub skill_buffs: Vec<u32>,
}



#[derive(Clone, Copy, Debug)]
pub struct EnemyComp {
    pub template: u16,
    pub block_cost: i64,
    pub apply_way: i64,
    pub range_radius: Fp,
    pub life_point_reduce: i64,
    pub flying: bool,
    pub unblockable: bool,
    pub unharmful: bool,
    pub always_count_as_killed: bool,
}



/// Native identity and targeting facts; side and runtime inheritance are separate.
#[derive(Clone, Debug)]
pub struct UnitMeta {
    /// Native inheritance classification, independent of SideType.
    pub native_kind: &'static str,
    pub player_side: i64,
    pub category: i64,
    pub filter_tags: Vec<String>,
    pub id: String,
    pub created_time: Fp,
    pub token_host: Option<Uid>,
    pub actual_character: bool,
    pub predefined: bool,
}
impl UnitMeta {
    /// CLR inheritance: MapDependentTrap, BossHudTrap and RallyPoint (ctor
    ///  -> Trap.ctor) derive from Trap.
    pub(crate) fn is_trap(&self)->bool {
        matches!(self.native_kind,"Trap"|"MapDependentTrap"|"BossHudTrap"|"RallyPoint")
    }
}
impl Default for UnitMeta {
    fn default() -> Self { Self { native_kind: "Entity", player_side: 0, category: 1, filter_tags: Vec::new(), id: String::new(), created_time: Fp::ZERO, token_host: None, actual_character: false, predefined: false } }
}

/// [STUB Unit.OnBorn ] Per-instance birth, never a deploy callback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BornPhase {
    #[default]
    Allocated,
    EntityBorn,
    Attaching,
    PostBorn,
}

#[derive(Default)]
pub struct World {
    /// Source instanceUid zero/nonzero state; independent of alive/registration.
    pub(crate) bobjects:Vec<crate::bobject_lifecycle::Allocation>,
    /// Entity.HitRangeManager ctor750eb0 creates its empty dictionary before Born.
    pub(crate) hit_ranges:crate::act41_environment::ProviderRegistry,
    pub(crate) born_phase: Vec<BornPhase>,
    /// BObject.inited: false while virtual OnInit attaches talents; true
    /// before Born attaches common abilities (PC BuffContainer.NewBuff 6b6940).
    pub(crate) inited: Vec<bool>,
    /// Character.lastDeathReason survives the card's withdrawal/redeployment.
    pub(crate) last_death_reason: Vec<u8>,
    pub unit_meta: Vec<UnitMeta>,
    /// UnitManager.allUnits is an UnorderedArray, independent of Side and
    /// actual Enemy type. Removal fills the hole with its last member.
    pub registered_units: Vec<Uid>,
    /// Native UnitManager.characters/enemies are side buckets, not CLR
    /// Character/Enemy collections. Each has its own UnorderedArray order.
    pub ally_units: Vec<Uid>,
    pub enemy_units: Vec<Uid>,
    /// UnitManager.Register: side-mask4 bucket, independent of
    /// CLR Enemy/Character type. Unregister swaps the last member.
    pub neutral_units: Vec<Uid>,
    pub side: Vec<Side>,
    /// [STUB SwitchSide] Presentation state, independent of allegiance.
    pub always_show_enemy_hp: Vec<bool>,
    /// One-time score/wave/finish accounting; the actual Enemy remains alive.
    pub enemy_marked_killed: Vec<bool>,
    pub class: Vec<u16>,
    pub alive: Vec<bool>,
    pub pos: Vec<(Fp, Fp)>,
    pub hp: Vec<Fp>,
    pub attrs: Vec<AttrSet>,
    /// Character._BuildAtInternal stores BuildParam.cost before Entity.Init.
    pub deploy_cost_this_time:Vec<Option<i32>>,
    pub stats: Vec<Stats>,
    /// Abnormal flag mask from enabled buffs (`buff::ABN_*`).
    pub abnormal: Vec<u32>,
    /// Entity.get_isDialogTarget L38-42: managed zero-init field.
    pub dialog_target: Vec<bool>,
    /// T08a: the unit's own `abnormalComboImmunes` mask (the
    /// AbnormalComboManager push from `Attributes.Reset`; empty
    /// in every extracted unit's own data, filled from the inert predefined
    /// passive entries the legacy path flattens into state).
    pub combo_immune_base: Vec<u8>,
    /// Legacy render flip (+1 right/-1 left); not native Unit.faceSign or body direction.
    pub facing: Vec<i8>,
    pub native_facing: Vec<crate::facing::NativeFacing>,
    pub motion: Vec<crate::systems::motion::MotionState>,
    pub native_cursor: Vec<Option<crate::route::CursorState>>,
    pub talent: Vec<Option<TalentState>>,
    /// C5 component runtime state (`systems/components.rs`).
    pub comp: Vec<Option<crate::systems::components::CompState>>,
    /// C4 element bars (`systems/element.rs`).
    pub element: Vec<crate::systems::element::ElementState>,
    /// C4 enemy skill SP (`EnemySkillNextAttackStun`).
    pub enemy_sp: Vec<Fp>,
    /// Native natural-SP timer, shared by operator/enemy controllers.
    pub sp_recovery_timer: Vec<Option<SpRecoveryTimer>>,
    /// C8 per enemy skill (template order): cooldown remaining and casts so
    /// far (`EnemySkillCooldownSelfBuff`); empty until the first tick.
    pub enemy_skill_cd: Vec<Vec<(Fp, u32)>>,
    /// T11a `SelectorTrigger` search ticker per enemy skill (template order):
    /// frames until the next `Search` (`CompoundPeriodicTicker(3, false)`,
    /// ctor; `Next` in `Search ` L68 re-arms it).
    /// 0 = ready; empty until the first tick.
    pub enemy_skill_search: Vec<Vec<u8>>,
    pub attack: Vec<Option<Attack>>,
    pub mover: Vec<Option<Mover>>,
    /// C6 MoveController state of a ground enemy (`steering.rs`).
    pub steer: Vec<Option<crate::steering::MoveState>>,
    pub blocker: Vec<Option<Blocker>>,
    pub blocked_by: Vec<Option<Uid>>,
    /// Order in which an enemy entered its blocker's list (block order).
    pub block_seq: Vec<u32>,
    /// C13 the blocker's `BlockManager` PeriodicTicker(3, waitFirstPeriod
    /// false) count (/71/72: 0 = ready; Next sets 3).
    pub block_ticker: Vec<u8>,
    /// C13 operator `Character.States` (P2 4.1: 1 IDLE, 2 ATTACK, 3 COMBAT,
    /// 5 STUN; 0 before the first tick). Only the operator update reads it.
    pub op_state: Vec<u8>,
    /// C15 (`1`): BornState+0x18, the remaining BORN time
    /// (`Character.States.BornState.OnTick` counts it down).
    pub op_born_left: Vec<Fp>,
    /// C17 (`1`): the running normal-attack cast.
    pub op_cast: Vec<Option<OpCast>>,
    /// Character+3b8 source field. Allocation of a World slot does not prove
    /// the Character constructor/registration writers; default is UNKNOWN.
    pub(crate) character_replacement: Vec<crate::character_attack::ReplacementField>,
    /// C17: AttackState+0x18 -- fixedPlayTime + `_escapeTime` written at
    /// each cast end; ATTACK / COMBAT without a target go back to IDLE only
    /// once fixedPlayTime >= it.
    pub op_exit_at: Vec<Fp>,
    /// C20 (`1`): the skill cast of SKILL 4 -- (stage, frame
    /// of the last step, chant time left): 0 = the begin animation
    /// (`BasicSkill.PlayBeginAnimation` d__241 ), 1 = the
    /// pre-delay yield (spell next), 2 = the post-delay yield (finish next);
    /// None outside a skill cast.
    pub op_skill_cast: Vec<Option<(u8, u32, Fp)>>,
    pub op: Vec<Option<OperatorComp>>,
    pub enemy: Vec<Option<EnemyComp>>,
    /// C12-E enemy state machine (`enemy_sm.rs`; unused by operators).
    pub esm: Vec<crate::enemy_sm::EnemySm>,
    /// C14 (`1`): hidden by a DISAPPEAR checkpoint (`BObject`
    /// +0x26, written by `BObject.SetDisappeared` ).
    pub disappeared: Vec<bool>,
    /// C14: abnormal flags a state adds on top of the buffs (the
    /// `Enemy.States.DisappearState` modifier, `get_abnormalFlagMask`
    ///  = 0x128: BLOCK_FREE 3, INVINCIBLE 5, UNBALANCE_IMMUNE 8).
    pub state_abn: Vec<u32>,
    /// C14: abnormal immunities that are not a buff's (a predefined token's
    /// INFINITY prefab passive, `predefined.rs`): masked out of the buff
    /// flags.
    pub state_immune: Vec<u32>,
    /// C19 `Entity.finishReason` (set by `Entity.FinishMe` before
    /// OnFinish): `Entity.FinishReason` values (NONE 0, REACH_EXIT 1,
    /// HP_ZERO 2, FALLDOWN 3, WITHDRAW 4,..., HP_ZERO_WITH_NO_SOURCE 8);
    /// NONE while the unit is on the field.
    pub finish_reason: Vec<u8>,
    /// C23 (`2`): `Enemy.hostUid` of a summoned enemy (d__129
    /// set_hostUid), read by EnemyHasValidToken / EnemyKillToken.
    pub host: Vec<Option<Uid>>,
}



impl World {
    pub fn len(&self) -> usize {
        self.side.len()
    }

    pub fn is_empty(&self) -> bool {
        self.side.is_empty()
    }

    pub fn spawn(&mut self, side: Side, class: u16, pos: (Fp, Fp), attrs: AttrSet) -> Uid {
        let uid = self.side.len() as Uid;
        self.bobjects.push(crate::bobject_lifecycle::Allocation::on_allocate());
        self.hit_ranges.construct_entity(uid).expect("fresh Entity UID has one HitRangeManager ctor");
        let stats = Stats::from_attrs(&attrs);
        self.side.push(side);
        self.always_show_enemy_hp.push(false);
        self.enemy_marked_killed.push(false);
        self.unit_meta.push(UnitMeta::default());
        self.born_phase.push(BornPhase::Allocated);
        self.inited.push(true); // raw World fixtures are already initialized
        self.last_death_reason.push(finish::NONE);
        self.class.push(class);
        self.alive.push(true);
        self.pos.push(pos);
        self.hp.push(stats.max_hp);
        self.attrs.push(attrs);
        self.deploy_cost_this_time.push(None);
        self.stats.push(stats);
        self.abnormal.push(0);
        self.dialog_target.push(false);
        self.combo_immune_base.push(0);
        self.facing.push(1);
        self.native_facing.push(Default::default());
        self.motion.push(crate::systems::motion::MotionState::at(pos));
        self.native_cursor.push(None);
        self.talent.push(None);
        self.comp.push(None);
        self.element.push(Default::default());
        self.enemy_sp.push(Fp::ZERO);
        self.sp_recovery_timer.push(None);
        self.enemy_skill_cd.push(Vec::new());
        self.enemy_skill_search.push(Vec::new());
        self.attack.push(None);
        self.mover.push(None);
        self.steer.push(None);
        self.blocker.push(None);
        self.blocked_by.push(None);
        self.block_seq.push(0);
        self.block_ticker.push(0);
        self.op_state.push(0);
        self.op_born_left.push(Fp::ZERO);
        self.op_cast.push(None);
        //  L81-94 / managed initial field: an ordinary fresh M1
        // Character has no registered provider. This does not construct a
        // native Character/Ability or certify its separate pending Host.
        // 假设： Rust-native constructor domain.
        let replacement=crate::character_attack::ReplacementField::default();
        replacement.publish(None);
        self.character_replacement.push(replacement);
        self.op_exit_at.push(Fp::ZERO);
        self.op_skill_cast.push(None);
        self.op.push(None);
        self.enemy.push(None);
        self.esm.push(Default::default());
        self.disappeared.push(false);
        self.state_abn.push(0);
        self.state_immune.push(0);
        self.finish_reason.push(finish::NONE);
        self.host.push(None);
        self.registered_units.push(uid);
        match side {
            Side::Ally => self.ally_units.push(uid),
            Side::Enemy => self.enemy_units.push(uid),
            Side::Neutral => self.neutral_units.push(uid),
        }
        uid
    }

    /// Ordinary Unit allocation: registration belongs to Unit.OnBorn after
    /// Entity.OnBorn. Raw World::spawn remains useful for non-lifecycle fixtures.
    pub(crate) fn spawn_unborn(&mut self, side: Side, class: u16, pos: (Fp, Fp), attrs: AttrSet) -> Uid {
        let uid = self.spawn(side, class, pos, attrs);
        self.bobject_on_reset(uid).expect("fresh BObject allocation must have Reset fields");
        self.unregister_unit(uid);
        uid
    }

    pub(crate) fn register_unit(&mut self, uid: Uid) {
        if self.registered_units.contains(&uid) { return; }
        self.registered_units.push(uid);
        match self.side[uid as usize] {
            Side::Ally => self.ally_units.push(uid),
            Side::Enemy => self.enemy_units.push(uid),
            Side::Neutral => self.neutral_units.push(uid),
        }
    }

    /// [STUB SwitchSide] SideUnits are native side buckets, independent of
    /// the unit's actual host class. Keep allUnits order and every UID array.
    pub(crate) fn switch_side(&mut self, uid: Uid, next: Side) -> Result<(),String> {
        let u=uid as usize;
        let previous=*self.side.get(u).ok_or("SwitchSide invalid UID")?;
        if previous==next {return Ok(());}
        if self.registered_units.contains(&uid) {
            let old=match previous {Side::Ally=>&mut self.ally_units,Side::Enemy=>&mut self.enemy_units,Side::Neutral=>&mut self.neutral_units};
            let index=old.iter().position(|&x|x==uid).ok_or("SwitchSide registered UID missing from old side bucket")?;
            old.swap_remove(index);
            let new=match next {Side::Ally=>&mut self.ally_units,Side::Enemy=>&mut self.enemy_units,Side::Neutral=>&mut self.neutral_units};
            new.push(uid);
        }
        self.side[u]=next;
        Ok(())
    }

    pub fn unregister_unit(&mut self, uid: Uid) {
        if let Some(index) = self.registered_units.iter().position(|&u| u == uid) {
            self.registered_units.swap_remove(index);
        }
        let bucket = match self.side.get(uid as usize) {
            Some(Side::Ally) => &mut self.ally_units,
            Some(Side::Enemy) => &mut self.enemy_units,
            Some(Side::Neutral) => &mut self.neutral_units,
            None => return,
        };
        if let Some(index) = bucket.iter().position(|&u| u == uid) {
            bucket.swap_remove(index);
        }
    }

    /// GetUnitsBySingleSide L59-67: the three single-bit branches
    /// return the original bucket directly. Composite-mask fallback is not
    /// exposed by this typed API.
    pub(crate) fn side_units(&self, side: Side) -> &[Uid] {
        match side {
            Side::Ally => &self.ally_units,
            Side::Enemy => &self.enemy_units,
            Side::Neutral => &self.neutral_units,
        }
    }

    #[inline]
    pub fn uref(&self, uid: Uid) -> UnitRef {
        UnitRef { uid, class: self.class[uid as usize], side: self.side[uid as usize] }
    }

    /// Rounded tile of a position (round half up).
    #[inline]
    pub fn cell_of(pos: (Fp, Fp)) -> Cell {
        td_core::world::cell_of(pos)
    }
}
