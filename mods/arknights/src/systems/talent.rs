//! Enemy talents (`enemy_database` talentBlackboard), C2.
//!
//! Keys are clustered by family (text before the first `.`) and executed by
//! family *shape* (which keys are present) plus the literal handbook ability
//! text -- never by enemy id. A family whose key set or text does not match
//! an implemented shape stays refused key by key (`EnemyTalent` refusal
//! names the enemy and key). Implemented in order of levels met in the
//! 453-level roguelike sweep (census in the C2 report):
//!
//! | family (levels) | shape | text | backend |
//! |---|---|---|---|
//! | run | C5: SwitchMode (template enemy_duckmi_t) + mode-1 PassiveBuffAbility (`component.rs`) | | migrated |
//! | Combat (175) | {Combat.attack@stun} | 攻击会晕眩目标 | `EtStunOnAttack` |
//! | Weakness (140) | {Weakness.damage_resistance} | 背面/正面所受伤害 | `EtDirectionalDamage` |
//! | ShowTrigger (134) | {ShowTrigger.interval} + Weakness | 始终面向我方干员数量较多的方向 | `EtFaceMostOperators` |
//! | defup / atkSpeedDown / strength | C5: AuraAbility / GlobalAuraAbility (`component.rs`) | | migrated |
//! | defdown | C5: PassiveAttachmentAbility | | migrated |
//! | atkup {atk[, hp_ratio]} | C5: ToggleablePassiveBuffAbility + HpRatioToggleChecker | | migrated |
//! | enhance (16) | {enhance.atk, enhance.attack_speed, enhance.max_stack_cnt} | 每有一个敌人死亡时 | `EtStackOnEnemyDeath` |
//! | taunt | C5: PassiveBuffAbility | | migrated |
//! | periodic_damage (13) | {periodic_damage.damage} | 会逐渐损失生命 | `EtPeriodicSelfDamage` |
//! | WeaknessUI | {WeaknessUI.value} | (weak-point icon) | `EtUiOnly` |
//! | SpeedUp (6) | {cooldown, duration, move_speed} | 受到伤害后...移动速度 | `EtTimedOnDamaged` |
//! | Def | C5: ToggleablePassiveBuffAbility + BlockedToggleChecker | | migrated |
//! | ReduceBlockCnt (4) | {block_cnt, duration} | 攻击后暂时减少我方单位阻挡数上限 | `EtTimedDebuffOnAttack` |
//! | Evade (11) | {prob[, duration[, hp_ratio]]} | 未被阻挡时有几率闪避物理攻击 / 初始拥有100%物理闪避 / 生命值首次降至一半以下后100%物理闪避 | `EtEvade` |
//! | C4: EpDamage / epAttack / epdamage | {attack@ep_damage_ratio} + prefab `_elementDamageType` | 攻击(额外)造成X损伤 | `EtElementOnAttack` |
//! | C4: DeadSpawn | {cnt, enemy_key} + prefab enemy_dead_spawn | 被击倒后生成N个 / 死亡后生成N个 | `EtDeadSpawn` |
//! | C4: boom | C7: BslimeTalent_1 component (`component.rs`, CKind::DeathBurst) | | migrated |
//! | C4: dmg_res | {damage_resistance} | 受到的物理和法术伤害大幅降低 | `EtDamageResist` |
//! | C4: buff_to_blocker | {block_cnt, max_valid_stack_cnt} | 阻挡该敌人的单位阻挡数上限+N（最多+M） | `EtBuffToBlocker` |
//! | C4: refracting | C5: PassiveBuffAbility | | migrated |
//! | C4: atkup | {*atk_scale} | 攻击被冻结的目标时攻击力提升 (shared `cond::Cond`) | `EtAtkScaleVsTarget` |
//!
//! C5: a family whose talent object the component classes interpret
//! (`component.rs`) has no shape arm here any more -- the object is the
//! only representation. `compile` records the families it handled in
//! `EnemyTemplate::talent_done` so the component pass leaves them alone.
//!
//! Formula item of a talent value (backend `EnemyTalentFormula`, 假设：):
//! magic_resistance / taunt_level ADDITION; attack_speed MULTIPLIER when
//! |v| < 1 else ADDITION; atk / def / max_hp / move_speed MULTIPLIER when
//! |v| < 10 else ADDITION (ratio-valued vs point-valued blackboards).

use crate::attributes::{Attr, FormulaItem};
use crate::backend::Mech;
use crate::battle::Battle;
use crate::buff::{BuffSpec, OverrideType, SourceKind, SpecId};
use crate::data::{DamageType, EnemyTemplate};
use crate::event::{Kind, Payload, Side, Sink};
use crate::fp::Fp;
use crate::world::{TalentState, Uid};
use std::collections::BTreeMap;

pub type Mods = Vec<(Attr, FormulaItem, Fp)>;

#[derive(Clone, Debug, PartialEq)]
pub enum TalentImpl {
    StunOnAttack { duration: Fp },
    Directional { dr: Fp, protect_front: bool, face_most_ops: bool },
    StackOnEnemyDeath { mods: Mods, max_stack: i32 },
    PeriodicSelfDamage { damage: Fp, interval: Fp },
    TimedOnDamaged { mods: Mods, life: Fp, cooldown: Fp },
    TimedDebuffOnAttack { mods: Mods, life: Fp },
    Evade { prob: Fp, window: EvadeWindow },
    /// C4 `EtElementOnAttack`: each normal-attack hit adds element damage
    /// atk x ratio to the target's element bar (`systems/element.rs`).
    ElementOnAttack { ratio: Fp, element: u8 },
    /// C4 `EtDeadSpawn`: on death, `cnt` units of `enemy` follow the
    /// carrier's route from its position (`enemy` resolved in Level::load).
    DeadSpawn { enemy_key: String, enemy: usize, cnt: u32 },
    /// C4 `EtDamageResist`: physical and magical packets taken x (1 - dr).
    DamageResist { dr: Fp },
    /// C4 `EtBuffToBlocker`: the blocker gets BLOCK_CNT + n per blocked
    /// carrier, at most `max_valid` instances counted.
    BuffToBlocker { mods: Mods, max_valid: i32 },
    /// C4 `EtAtkScaleVsTarget`: normal-attack atk x scale when the shared
    /// condition (`cond.rs`) holds for the target.
    AtkScaleVs { cond: crate::cond::Cond, scale: Fp },
}

/// When a physical-dodge talent is active.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EvadeWindow {
    /// 未被阻挡时
    Unblocked,
    /// 初始拥有...持续一段时间: from spawn for `duration`.
    Initial(Fp),
    /// 生命值首次降至一定比例以下后...持续一段时间.
    LowHp { ratio: Fp, duration: Fp },
}

pub fn formula_for(attr: Attr, v: f64) -> FormulaItem {
    match attr {
        Attr::MagicResistance | Attr::TauntLevel | Attr::BlockCnt => FormulaItem::Addition,
        Attr::AttackSpeed => {
            if v.abs() < 1.0 {
                FormulaItem::Multiplier
            } else {
                FormulaItem::Addition
            }
        }
        _ => {
            if v.abs() < 10.0 {
                FormulaItem::Multiplier
            } else {
                FormulaItem::Addition
            }
        }
    }
}

fn m(attr: Attr, v: f64) -> (Attr, FormulaItem, Fp) {
    (attr, formula_for(attr, v), Fp::from_data(v))
}

fn text_has(t: &EnemyTemplate, needles: &[&str]) -> bool {
    t.abilities.iter().any(|a| needles.iter().all(|n| a.contains(n)))
}

fn str_of(t: &EnemyTemplate, key: &str) -> Option<String> {
    t.talent_bb.iter().find(|(k, _, _)| k == key).and_then(|x| x.2.clone()).filter(|s| !s.is_empty())
}

/// Template keys of the buffs on the prefab talent object named `fam`.
fn prefab_templates(t: &EnemyTemplate, fam: &str) -> Vec<String> {
    let Some(p) = crate::prefab::get().enemy(&t.prefab) else { return vec![] };
    p.talent(fam).into_iter().flatten().flat_map(|a| a.buffs.iter().map(|b| b.template.clone())).collect()
}

/// Element words of the handbook text, by prefab `_elementDamageType`
/// (1 神经 / 2 侵蚀 / 3 灼燃 / 4 凋亡 / 5 狂躁, read off prefabs whose text
/// names the element; `ba.dt.*` terms).
pub const ELEMENT_WORDS: [&str; 6] = ["", "神经损伤", "侵蚀损伤", "灼燃损伤", "凋亡损伤", "狂躁损伤"];

/// `{attack@ep_damage_ratio}`: the prefab attack ability carries the element
/// type; one ability line says the plain attack adds that element. Area /
/// chain targets use the ordinary projectile hit list as well.
fn element_on_attack(t: &EnemyTemplate, ratio: f64) -> Option<TalentImpl> {
    let p = crate::prefab::get().enemy(&t.prefab)?;
    let el = p.attack.as_ref()?.element;
    if !(1..=5).contains(&el) {
        return None;
    }
    let word = ELEMENT_WORDS[el as usize];
    // [STUB RangedAttack] Element packets follow each ordinary projectile hit,
    // including authored splash targets (EpDamage.attack@ep_damage_ratio).
    let line_ok = |a: &String| a.contains(word) && a.contains("攻击") && ["持续", "液泡"].iter().all(|w| !a.contains(w));
    if !t.abilities.iter().any(line_ok) {
        return None;
    }
    Some(TalentImpl::ElementOnAttack { ratio: Fp::from_data(ratio), element: el as u8 })
}

/// Compile talents of one enemy template in place.
/// T10a: the prefab's talent objects (`Talents/<name>` with class Talent /
/// SilenceableTalent / AppearSyncedTalent), by object name or
/// `_overwriteTalentKey`. `Enemy._AssignTalent ` iterates exactly
/// these objects and binds the enemy_database blackboard by that name, so a
/// DB talent family with no object never gets an instance.
fn prefab_talent_families(prefab: &str) -> Option<std::collections::BTreeSet<String>> {
    let p = crate::prefab::get().enemy(prefab)?;
    let mut out = std::collections::BTreeSet::new();
    for c in p.comps.iter().filter(|c| matches!(c.class.as_str(), "Talent" | "SilenceableTalent" | "AppearSyncedTalent")) {
        let key = c.opt_str("_overwriteTalentKey");
        let name = if key.is_empty() { crate::component::talent_name(&c.path).unwrap_or("") } else { key };
        if !name.is_empty() {
            out.insert(name.to_ascii_lowercase());
        }
    }
    Some(out)
}

pub fn compile(t: &mut EnemyTemplate) {
    t.unblockable = text_has(t, &["无法被阻挡"]);
    let mut fams: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
    for (k, v, _) in &t.talent_bb {
        let (fam, rest) = k.split_once('.').unwrap_or((k.as_str(), ""));
        fams.entry(fam.to_string()).or_default().insert(rest.to_string(), *v);
    }
    let native_hp = {
        crate::prefab::get().enemy(&t.prefab).map(crate::component::native_hp_families).unwrap_or_default()
    };
    let has_weak = fams.contains_key("Weakness");
    let prefab_fams = prefab_talent_families(&t.prefab);
    let mut impls = Vec::new();
    let mut refused = Vec::new();
    let mut done = Vec::new();
    for (fam, kv) in &fams {
        // T10a: a family with no prefab talent object is inert in native
        // (Enemy._AssignTalent binds only the prefab's objects).
        if prefab_fams.as_ref().is_some_and(|set| !set.contains(&fam.to_ascii_lowercase()))
        {
            continue;
        }
        let ks: Vec<&str> = kv.keys().map(String::as_str).collect();
        let ok: Option<Option<TalentImpl>> = if native_hp.contains(&fam.to_ascii_lowercase()) {
            None
        } else { match (fam.as_str(), ks.as_slice()) {
            ("Combat", ["attack@stun"]) if text_has(t, &["攻击会", "晕眩"]) => {
                Some(Some(TalentImpl::StunOnAttack { duration: Fp::from_data(kv["attack@stun"]) }))
            }
            ("Weakness", ["damage_resistance"]) => {
                let back = text_has(t, &["背面所受伤害"]);
                let front = text_has(t, &["正面所受伤害"]) || text_has(t, &["来自正面", "降低"]);
                if back != front {
                    let face = fams.contains_key("ShowTrigger") && text_has(t, &["始终面向我方干员数量较多的方向"]);
                    Some(Some(TalentImpl::Directional { dr: Fp::from_data(kv["damage_resistance"]), protect_front: front, face_most_ops: face }))
                } else {
                    None
                }
            }
            // Facing rule only; executed through the Weakness impl.
            ("ShowTrigger", ["interval"]) if has_weak && text_has(t, &["始终面向我方干员数量较多的方向"]) => Some(None),
            ("WeaknessUI", ["value"]) => Some(None),
            ("enhance", ["atk", "attack_speed", "max_stack_cnt"]) if text_has(t, &["每有一个敌人死亡时"]) => {
                Some(Some(TalentImpl::StackOnEnemyDeath {
                    mods: vec![m(Attr::Atk, kv["atk"]), m(Attr::AttackSpeed, kv["attack_speed"])],
                    max_stack: kv["max_stack_cnt"] as i32,
                }))
            }
            ("SpeedUp", ["cooldown", "duration", "move_speed"]) if text_has(t, &["受到伤害后", "移动速度"]) => {
                Some(Some(TalentImpl::TimedOnDamaged {
                    mods: vec![m(Attr::MoveSpeed, kv["move_speed"])],
                    life: Fp::from_data(kv["duration"]),
                    cooldown: Fp::from_data(kv["cooldown"]),
                }))
            }
            ("ReduceBlockCnt", ["block_cnt", "duration"]) if text_has(t, &["攻击后暂时减少我方单位阻挡数上限"]) => {
                Some(Some(TalentImpl::TimedDebuffOnAttack {
                    mods: vec![(Attr::BlockCnt, FormulaItem::Addition, Fp::from_data(kv["block_cnt"]))],
                    life: Fp::from_data(kv["duration"]),
                }))
            }
            ("Evade", ["prob"]) if text_has(t, &["未被阻挡时", "闪避物理攻击"]) => {
                Some(Some(TalentImpl::Evade { prob: Fp::from_data(kv["prob"]), window: EvadeWindow::Unblocked }))
            }
            ("Evade", ["duration", "prob"]) if text_has(t, &["初始拥有", "物理闪避"]) => Some(Some(TalentImpl::Evade {
                prob: Fp::from_data(kv["prob"]),
                window: EvadeWindow::Initial(Fp::from_data(kv["duration"])),
            })),
            ("Evade", ["duration", "hp_ratio", "prob"]) if text_has(t, &["生命值首次", "物理闪避"]) => Some(Some(TalentImpl::Evade {
                prob: Fp::from_data(kv["prob"]),
                window: EvadeWindow::LowHp { ratio: Fp::from_data(kv["hp_ratio"]), duration: Fp::from_data(kv["duration"]) },
            })),
            ("periodic_damage", ["damage"]) if text_has(t, &["逐渐损失生命"]) => {
                Some(Some(TalentImpl::PeriodicSelfDamage { damage: Fp::from_data(kv["damage"]), interval: Fp::ONE }))
            }
            // ---- C4 subsystems (shape + text, prefab facts) ----
            // `{attack@ep_damage_ratio}`: the blackboard prefix is the prefab
            // talent object's name (EpDamage / epAttack / epdamage / combat --
            // every enemy_2009_csaudc talent object is named Combat), while the
            // attack ability reads the key `ep_damage_ratio`; the mechanism is
            // decided by the key, the prefab attack's `_elementDamageType` and
            // the handbook line, not by the prefix.
            (_, ["attack@ep_damage_ratio"]) => {
                // A-6502: the family name is the prefab talent object's name
                // (EpDamage / epAttack / epdamage / combat); the attack reads

                // three historical prefixes.
                let named = matches!(fam.as_str(), "EpDamage" | "epAttack" | "epdamage");
                {
                    element_on_attack(t, kv["attack@ep_damage_ratio"]).map(Some)
                }
            }
            ("DeadSpawn", ["cnt", "enemy_key"]) => {
                let cnt = kv["cnt"];
                let key = str_of(t, &format!("{fam}.enemy_key"));
                let n = format!("{}个", cnt as i64);
                // 被击倒后生成N个<name> / 死亡后生成N个<name>: nothing after the name.
                let text_ok = t.abilities.iter().any(|a| {
                    let rest = a.strip_prefix("被击倒后生成").or_else(|| a.strip_prefix("死亡后生成")).and_then(|r| r.strip_prefix(n.as_str()));
                    matches!(rest, Some(r) if r.is_empty() || (r.starts_with('<') && r.ends_with('>') && !r[1..].contains('<')))
                });
                let prefab_ok = prefab_templates(t, fam).iter().any(|k| k == "enemy_dead_spawn");
                // C23 (`2`): the object's own template
                // (enemy_dead_spawn: ON_OWNER_KILLED -> FilterDeathReason /
                // IfNot / SummonEnemiesFollowMyRoute) runs on the node
                // interpreter instead (component.rs), so the family is left
                // to it.
                let node_owned = true;
                match key {
                    Some(k) if text_ok && prefab_ok && cnt >= 1.0 && !node_owned => Some(Some(TalentImpl::DeadSpawn { enemy_key: k, enemy: usize::MAX, cnt: cnt as u32 })),
                    _ => None,
                }
            }
            ("dmg_res", ["damage_resistance"]) if text_has(t, &["受到的物理和法术伤害大幅降低"]) => {
                Some(Some(TalentImpl::DamageResist { dr: Fp::from_data(kv["damage_resistance"]) }))
            }
            ("buff_to_blocker", ["block_cnt", "max_valid_stack_cnt"]) => {
                let n = kv["block_cnt"];
                let mx = kv["max_valid_stack_cnt"];
                let want = format!("阻挡该敌人的单位阻挡数上限+{}（最多+{}）", n as i64, (n * mx) as i64);
                if t.abilities.iter().any(|a| *a == want) {
                    Some(Some(TalentImpl::BuffToBlocker { mods: vec![(Attr::BlockCnt, FormulaItem::Addition, Fp::from_data(n))], max_valid: mx as i32 }))
                } else {
                    None
                }
            }
            ("atkup", [k]) if k.ends_with("atk_scale") && (text_has(t, &["冻结", "的目标时攻击力"]) || text_has(t, &["冻结", "的我方目标造成伤害"])) => Some(Some(TalentImpl::AtkScaleVs {
                cond: crate::cond::Cond::TargetAbnormal(crate::buff::ABN_FROZEN),
                scale: Fp::from_data(kv[*k]),
            })),
            _ => None,
        }};
        // Source audit: Unit resolves these getters through UnitAnimator,
        // while the C4 replacement used handbook text and a position flip.
        // Do not let that substitute run after its native Host was found missing.
        let native_facing_gap = (matches!(ok, Some(Some(TalentImpl::Directional { .. })))
                || (fam == "ShowTrigger" && has_weak && ok.is_some()));
        let ok = if native_facing_gap { None } else { ok };
        if ok.is_some() {
            done.push(fam.to_ascii_lowercase());
        }
        match ok {
            Some(Some(i)) => impls.push(i),
            Some(None) => {}
            None => {
                for k in kv.keys() {
                    refused.push(if native_facing_gap { format!("{fam}.{k} (native UnitAnimator/DirectionCursor facing Host not installed)") } else if k.is_empty() { fam.clone() } else { format!("{fam}.{k}") });
                }
            }
        }
    }
    t.talents = impls;
    t.talent_refused = refused;
    t.talent_done = done;
}

/// Mechanism a talent impl is registered under.
pub fn mech_of(i: &TalentImpl) -> Mech {
    match i {
        TalentImpl::StunOnAttack { .. } => Mech::EtStunOnAttack,
        TalentImpl::Directional { .. } => Mech::EtDirectionalDamage,
        TalentImpl::StackOnEnemyDeath { .. } => Mech::EtStackOnEnemyDeath,
        TalentImpl::PeriodicSelfDamage { .. } => Mech::EtPeriodicSelfDamage,
        TalentImpl::TimedOnDamaged { .. } => Mech::EtTimedOnDamaged,
        TalentImpl::TimedDebuffOnAttack { .. } => Mech::EtTimedDebuffOnAttack,
        TalentImpl::Evade { .. } => Mech::EtEvade,
        TalentImpl::ElementOnAttack { .. } => Mech::EtElementOnAttack,
        TalentImpl::DeadSpawn { .. } => Mech::EtDeadSpawn,
        TalentImpl::DamageResist { .. } => Mech::EtDamageResist,
        TalentImpl::BuffToBlocker { .. } => Mech::EtBuffToBlocker,
        TalentImpl::AtkScaleVs { .. } => Mech::EtAtkScaleVsTarget,
    }
}

/// Buff specs a template's talents need, registered once per battle.
#[derive(Clone, Debug, Default)]
pub struct TalentSpecs {
    /// Parallel to `EnemyTemplate::talents`: main spec, and for auras the
    /// ally-side spec.
    pub main: Vec<Option<SpecId>>,
    pub ally: Vec<Option<SpecId>>,
}

impl<S: Sink> Battle<S> {
    pub(crate) fn register_talent_specs(&mut self) {
        let mut all = Vec::new();
        for t in &self.level.enemies {
            let mut ts = TalentSpecs::default();
            for (i, imp) in t.talents.iter().enumerate() {
                let key = format!("enemy_talent:{}:{i}", t.key);
                let spec = |mods: &Mods, life: Option<Fp>| BuffSpec::simple(key.clone(), SourceKind::EnemyTalent, life, mods.clone());
                let (main, ally) = match imp {
                    TalentImpl::StackOnEnemyDeath { mods, max_stack } => {
                        let mut s = spec(mods, None);
                        s.override_type = OverrideType::Stack;
                        s.max_stack = *max_stack;
                        (Some(s), None)
                    }
                    // 假设： timed talent buffs use DEFAULT override
                    // (a retrigger refreshes, no stacking).
                    TalentImpl::TimedOnDamaged { mods, life, .. } | TalentImpl::TimedDebuffOnAttack { mods, life } => (Some(spec(mods, Some(*life))), None),
                    TalentImpl::BuffToBlocker { mods, max_valid } => {
                        // One instance per blocked carrier (its source), no
                        // override group; the blackboard cap counts
                        // instances of the key (`maxValidStackCnt`).
                        let mut s = spec(mods, None);
                        s.key = "enemy_talent:buff_to_blocker".into();
                        s.override_key = String::new();
                        s.max_valid_stack = *max_valid;
                        (Some(s), None)
                    }
                    TalentImpl::StunOnAttack { .. }
                    | TalentImpl::Directional { .. }
                    | TalentImpl::PeriodicSelfDamage { .. }
                    | TalentImpl::Evade { .. }
                    | TalentImpl::ElementOnAttack { .. }
                    | TalentImpl::DeadSpawn { .. }
                    | TalentImpl::AtkScaleVs { .. }
                    | TalentImpl::DamageResist { .. } => (None, None),
                };
                ts.main.push(main.map(|s| self.buffs.register(s)));
                ts.ally.push(ally.map(|s| self.buffs.register(s)));
            }
            all.push(ts);
        }
        self.talent_specs = all;
    }

    fn talents_of(&self, uid: Uid) -> Option<u16> {
        self.world.enemy[uid as usize].map(|e| e.template)
    }

    /// On spawn: static buffs, talent state.
    pub(crate) fn talent_on_spawn(&mut self, uid: Uid) {
        let Some(t) = self.talents_of(uid) else { return };
        let t = t as usize;
        if self.level.enemies[t].talents.is_empty() {
            return;
        }
        self.world.talent[uid as usize] = Some(TalentState::default());
        for i in 0..self.level.enemies[t].talents.len() {
            match self.level.enemies[t].talents[i] {
                TalentImpl::Evade { window: EvadeWindow::Initial(d), .. } => {
                    let until = self.play_time + d;
                    self.world.talent[uid as usize].as_mut().unwrap().evade_until = until;
                }
                _ => {}
            }
        }
    }

    /// Owner-driven talent update in the enemy's Units-phase slot (auras,
    /// periodic damage, facing rule).
    pub(crate) fn talent_update(&mut self, uid: Uid) {
        let Some(t) = self.talents_of(uid) else { return };
        let t = t as usize;
        let n = self.level.enemies[t].talents.len();
        for i in 0..n {
            match self.level.enemies[t].talents[i].clone() {
                TalentImpl::PeriodicSelfDamage { damage, interval } => {
                    let st = self.world.talent[uid as usize].as_mut().expect("talent state");
                    st.periodic += self.dt;
                    if st.periodic >= interval {
                        st.periodic -= interval;
                        self.deal_damage(uid, uid, damage, DamageType::True, Fp::ZERO, Fp::ZERO);
                        if !self.world.alive[uid as usize] {
                            return;
                        }
                    }
                }
                TalentImpl::Directional { face_most_ops: true, .. } if false => {
                    // 始终面向我方干员数量较多的方向: compare live operators
                    // left / right of the unit; ties keep the facing.
                    let x = self.world.pos[uid as usize].0;
                    let (mut l, mut r) = (0, 0);
                    for &o in &self.live_ops {
                        let ox = self.world.pos[o as usize].0;
                        if ox < x {
                            l += 1;
                        } else if ox > x {
                            r += 1;
                        }
                    }
                    if l != r {
                        self.world.facing[uid as usize] = if r > l { 1 } else { -1 };
                    }
                }
                _ => {}
            }
        }
    }

    /// After a packet hit `dst` (HP already reduced, still alive).
    pub(crate) fn talent_on_damaged(&mut self, dst: Uid) {
        let Some(t) = self.talents_of(dst) else { return };
        let t = t as usize;
        if self.level.enemies[t].talents.is_empty() {
            return;
        }
        for i in 0..self.level.enemies[t].talents.len() {
            match self.level.enemies[t].talents[i] {
                TalentImpl::TimedOnDamaged { cooldown, .. } => {
                    // 假设： cooldown counts from the trigger.
                    let now = self.play_time;
                    let st = self.world.talent[dst as usize].as_mut().expect("talent state");
                    if now >= st.ready_at {
                        st.ready_at = now + cooldown;
                        if let Some(spec) = self.talent_specs[t].main[i] {
                            self.add_buff(spec, dst, Some(dst));
                        }
                    }
                }
                TalentImpl::Evade { window: EvadeWindow::LowHp { ratio, duration }, .. } => {
                    let u = dst as usize;
                    let st = self.world.talent[u].as_ref().expect("talent state");
                    if !st.low_hp_done && self.world.hp[u] < self.world.stats[u].max_hp.mul(ratio) {
                        let until = self.play_time + duration;
                        let st = self.world.talent[u].as_mut().unwrap();
                        st.low_hp_done = true;
                        st.evade_until = until;
                    }
                }
                _ => {}
            }
        }
    }

    /// Atk multiplier of an enemy normal attack on `target` (shared Cond).
    pub(crate) fn talent_attack_scale(&self, src: Uid, target: Uid) -> Option<Fp> {
        let t = self.talents_of(src)? as usize;
        let mut out = None;
        for imp in &self.level.enemies[t].talents {
            if let TalentImpl::AtkScaleVs { cond, scale } = *imp {
                if self.target_cond(src, target, cond) {
                    out = Some(out.unwrap_or(Fp::ONE).mul(scale));
                }
            }
        }
        out
    }

    /// After an enemy's attack packet hit `target`.
    pub(crate) fn talent_on_attack_hit(&mut self, src: Uid, target: Uid) {
        let Some(t) = self.talents_of(src) else { return };
        let t = t as usize;
        for i in 0..self.level.enemies[t].talents.len() {
            if !self.world.alive[target as usize] {
                return;
            }
            match self.level.enemies[t].talents[i] {
                TalentImpl::StunOnAttack { duration } => {
                    let spec = self.stun_spec(duration);
                    self.add_buff(spec, target, Some(src));
                }
                TalentImpl::TimedDebuffOnAttack { .. } => {
                    if let Some(spec) = self.talent_specs[t].main[i] {
                        self.add_buff(spec, target, Some(src));
                    }
                }
                TalentImpl::ElementOnAttack { ratio, element } => self.element_damage(src, target, element, self.casting_element_ratio(src,"Combat",ratio)),
                _ => {}
            }
        }
    }

    /// The carrier itself died (before its auras are dropped): dead spawn,
    /// in talent order (C7: the boom family moved to BslimeTalent_1,
    /// `comp_on_own_death`, called right after this).
    pub(crate) fn talent_on_own_death(&mut self, dead: Uid) {
        let Some(t) = self.talents_of(dead) else { return };
        let t = t as usize;
        for i in 0..self.level.enemies[t].talents.len() {
            match self.level.enemies[t].talents[i].clone() {
                TalentImpl::DeadSpawn { enemy, cnt, .. } if enemy != usize::MAX => self.queue_summons(dead, enemy, cnt),
                _ => {}
            }
        }
    }

    /// `EtBuffToBlocker`: a carrier was blocked by `op` / released.
    pub(crate) fn talent_on_block(&mut self, enemy: Uid, op: Uid, blocked: bool) {
        let Some(t) = self.talents_of(enemy) else { return };
        let t = t as usize;
        for i in 0..self.level.enemies[t].talents.len() {
            if let TalentImpl::BuffToBlocker { .. } = self.level.enemies[t].talents[i] {
                if blocked {
                    if let Some(spec) = self.talent_specs[t].main[i] {
                        let b = self.add_buff(spec, op, Some(enemy));
                        if let Some(st) = self.world.talent[enemy as usize].as_mut() {
                            st.blocker_buff = b;
                        }
                    }
                } else if let Some(b) = self.world.talent[enemy as usize].as_mut().and_then(|s| s.blocker_buff.take()) {
                    self.remove_buff(b, "unblocked");
                }
            }
        }
    }

    /// An enemy died: stack talents of the others.
    pub(crate) fn talent_on_enemy_death(&mut self, dead: Uid) {
        let live = self.live_hostiles();
        for e in live {
            if e == dead || self.world.side[e as usize] != Side::Enemy {
                continue;
            }
            let t = self.world.enemy[e as usize].expect("enemy").template as usize;
            for i in 0..self.level.enemies[t].talents.len() {
                if let TalentImpl::StackOnEnemyDeath { .. } = self.level.enemies[t].talents[i] {
                    if let Some(spec) = self.talent_specs[t].main[i] {
                        self.add_buff(spec, e, Some(e));
                    }
                }
            }
        }
    }

    /// Physical dodge of `dst` (`EtEvade`), before the formula. A dodged
    /// packet deals nothing and triggers no on-hit callbacks. RNG: one
    /// draw per packet that reaches an active check (`RngConsumption`).
    pub(crate) fn talent_evades(&mut self, src: Uid, dst: Uid, dtype: DamageType) -> bool {
        if dtype != DamageType::Physical || src == dst {
            return false;
        }
        let Some(t) = self.talents_of(dst) else { return false };
        let t = t as usize;
        for i in 0..self.level.enemies[t].talents.len() {
            let TalentImpl::Evade { prob, window } = self.level.enemies[t].talents[i] else { continue };
            let (active, rule) = match window {
                EvadeWindow::Unblocked => (self.world.blocked_by[dst as usize].is_none(), "unblocked"),
                EvadeWindow::Initial(_) | EvadeWindow::LowHp { .. } => {
                    let until = self.world.talent[dst as usize].as_ref().map(|s| s.evade_until).unwrap_or(Fp::ZERO);
                    (self.play_time < until, "window")
                }
            };
            if !active {
                continue;
            }
            // `RngConsumption`: a reached check always draws, also at p = 1.
            let hit = self.roll(prob);
            if hit {
                let (s, d) = (self.world.uref(src), self.world.uref(dst));
                self.emit(Kind::Dodge, Some(s), Some(d), || Payload::Dodge { prob, rule });
                return true;
            }
        }
        false
    }

    /// Fragile / protect stage: directional damage reduction of `dst`
    /// against a packet from `src`. Returns the multiplier.
    pub(crate) fn talent_damage_scale(&self, src: Uid, dst: Uid, dtype: DamageType) -> Option<Fp> {
        let t = self.talents_of(dst)? as usize;
        let mut out: Option<Fp> = None;
        for imp in &self.level.enemies[t].talents {
            match *imp {
                TalentImpl::Directional { dr, protect_front, .. } if false => {
                    if !matches!(dtype, DamageType::Physical | DamageType::Magical) || src == dst {
                        continue;
                    }
                    let d = self.world.pos[src as usize].0 - self.world.pos[dst as usize].0;
                    let facing = self.world.facing[dst as usize] as i64;
                    // 假设： equal x counts as the front.
                    let from_front = d.mul(Fp::from_int(facing)) >= Fp::ZERO;
                    if from_front == protect_front {
                        out = Some(out.unwrap_or(Fp::ONE).mul(Fp::ONE - dr));
                    }
                }
                // 假设： dmg_res is a protect-stage factor (1 - dr), like
                // Weakness.damage_resistance; self damage excluded.
                TalentImpl::DamageResist { dr } if matches!(dtype, DamageType::Physical | DamageType::Magical) && src != dst => {
                    out = Some(out.unwrap_or(Fp::ONE).mul(Fp::ONE - dr));
                }
                _ => {}
            }
        }
        out
    }

    /// Stun spec from buff_table `stun` with the given life (cached per
    /// duration).
    pub(crate) fn stun_spec(&mut self, duration: Fp) -> SpecId {
        if let Some(&(_, id)) = self.stun_specs.iter().find(|(d, _)| *d == duration) {
            return id;
        }
        let spec = crate::buff::spec_from_buff_table(&self.buff_table_stun, Some(duration), SourceKind::Abnormal).expect("buff_table stun");
        let id = self.buffs.register(spec);
        self.stun_specs.push((duration, id));
        id
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;

    #[test]
    fn formula_rule_by_magnitude() {
        assert_eq!(formula_for(Attr::Def, 300.0), FormulaItem::Addition);
        assert_eq!(formula_for(Attr::Def, -0.5), FormulaItem::Multiplier);
        assert_eq!(formula_for(Attr::MoveSpeed, 4.0), FormulaItem::Multiplier);
        assert_eq!(formula_for(Attr::AttackSpeed, -0.5), FormulaItem::Multiplier);
        assert_eq!(formula_for(Attr::AttackSpeed, 5.0), FormulaItem::Addition);
        assert_eq!(formula_for(Attr::MagicResistance, 0.5), FormulaItem::Addition);
    }
}

/// Battle-level talent checks on real roguelike levels (empty squad; the
/// carrier is driven directly through the talent hooks).
#[cfg(all(test, feature = "repo-tests"))]
mod battle_tests {
    use super::*;
    use crate::data::{GameData, Level};
    use crate::event::NullSink;
    use crate::snapshot::{Snapshot, SCHEMA};
    use serde_json::{json, Value};
    use std::sync::OnceLock;

    fn data() -> Option<&'static GameData> {
        static D: OnceLock<Option<GameData>> = OnceLock::new();
        D.get_or_init(|| {
            let root = crate::default_gamedata(&crate::repo_root());
            root.join("excel/character_table.json").is_file().then(|| GameData::load(&root).expect("gamedata"))
        })
        .as_ref()
    }

    /// First roguelike level with an enemy whose talents satisfy `pred`,
    /// stepped until that enemy is live and at least one other unit exists.
    fn battle_with(pred: impl Fn(&TalentImpl) -> bool) -> Option<(Battle<NullSink>, Uid, usize)> {
        battle_with_mask(pred, 0)
    }
    fn battle_with_mask(pred: impl Fn(&TalentImpl) -> bool, _unused_config:u32) -> Option<(Battle<NullSink>, Uid, usize)> {

        // T10a: these tests observe talents. An EnemySkill cooldown cast
        // (enemy_skill.rs CooldownCast) adds its own attribute buffs, so the
        // talent fixtures compile with that mechanism off.

        let data = data()?;
        let root = crate::default_gamedata(&crate::repo_root());
        let table: Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).ok()?).ok()?;
        for (topic, d) in table["details"].as_object()? {
            for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
                let snap: Snapshot = serde_json::from_value(json!({
                    "schema": SCHEMA, "stageId": stage_id, "levelId": st["levelId"], "difficulty": "NORMAL",
                    "roguelikeInput": {"shield":0, "hp": 10, "maxHp": 10, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
                    "squad": [], "deployScript": []
                }))
                .unwrap();
                let Ok(level) = Level::load(data, &snap) else { continue };
                let Some(ti) = level.enemies.iter().position(|t| t.talents.iter().any(&pred)) else { continue };
                let Ok(mut b) = Battle::new_with(data, &snap, NullSink, false, crate::battle::BattleOpts {   ..Default::default() }) else { continue };
                while b.outcome.is_none() && b.frame < 30 * 900 {
                    b.tick();
                    let hit = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].map(|e| e.template as usize) == Some(ti));
                    if let Some(u) = hit {
                        if b.world.len() >= 2 {
                            return Some((b, u, ti));
                        }
                    }
                }
            }
        }
        None
    }

    /// Another unit, preferring a live one.
    fn other(b: &Battle<NullSink>, u: Uid) -> Uid {
        let n = b.world.len() as Uid;
        (0..n).find(|&x| x != u && b.world.alive[x as usize]).or_else(|| (0..n).find(|&x| x != u)).unwrap()
    }

    #[test]
    fn speedup_talent_is_timed_and_has_a_cooldown() {
        let Some((mut b, u, ti)) = battle_with(|i| matches!(i, TalentImpl::TimedOnDamaged { .. })) else { return };
        let TalentImpl::TimedOnDamaged { life, .. } = b.level.enemies[ti].talents.iter().find(|i| matches!(i, TalentImpl::TimedOnDamaged { .. })).cloned().unwrap() else { unreachable!() };
        let pre = b.world.attrs[u as usize].get(Attr::MoveSpeed);
        b.deal_damage(u, u, Fp::ONE, DamageType::True, Fp::ZERO, Fp::ZERO);
        let up = b.world.attrs[u as usize].get(Attr::MoveSpeed);
        assert!(up > pre);
        let n = b.buffs.insts.len();
        b.deal_damage(u, u, Fp::ONE, DamageType::True, Fp::ZERO, Fp::ZERO);
        assert_eq!(b.buffs.insts.len(), n, "retrigger inside the cooldown");
        let ticks = (life.to_f64() * 30.0).ceil() as u32 + 2;
        for _ in 0..ticks {
            b.tick();
        }
        if b.world.alive[u as usize] {
            assert_eq!(b.world.attrs[u as usize].get(Attr::MoveSpeed), pre, "buff expires after its life");
        }
    }

    #[test]
    fn stun_on_attack_sets_the_abnormal_flag() {
        let Some((mut b, u, _)) = battle_with(|i| matches!(i, TalentImpl::StunOnAttack { .. })) else { return };
        // Target the carrier itself when no other unit is alive.
        let o = Some(other(&b, u)).filter(|&o| b.world.alive[o as usize]).unwrap_or(u);
        b.talent_on_attack_hit(u, o);
        assert_ne!(b.world.abnormal[o as usize] & crate::buff::ABN_STUNNED, 0);
    }

    #[test]
    fn directional_reduction_depends_on_side() {
        let Some((mut b, u, ti)) = battle_with_mask(|i| matches!(i, TalentImpl::Directional { .. }), 0) else { return };
        let TalentImpl::Directional { dr, protect_front, .. } = b.level.enemies[ti].talents.iter().find(|i| matches!(i, TalentImpl::Directional { .. })).cloned().unwrap() else { unreachable!() };
        let o = other(&b, u);
        b.world.facing[u as usize] = 1;
        let (x, y) = b.world.pos[u as usize];
        b.world.pos[o as usize] = (x + Fp::ONE, y); // in front
        let front = b.talent_damage_scale(o, u, DamageType::Physical);
        b.world.pos[o as usize] = (x - Fp::ONE, y); // behind
        let back = b.talent_damage_scale(o, u, DamageType::Physical);
        let reduced = Some(Fp::ONE - dr);
        if protect_front {
            assert_eq!((front, back), (reduced, None));
        } else {
            assert_eq!((front, back), (None, reduced));
        }
        assert_eq!(b.talent_damage_scale(o, u, DamageType::True), None);
    }

    #[test]
    fn evade_drops_physical_packets_and_consumes_rng_per_packet() {
        let Some((mut b, u, ti)) = battle_with(|i| matches!(i, TalentImpl::Evade { window: EvadeWindow::Unblocked, .. })) else { return };
        let TalentImpl::Evade { prob, .. } = b.level.enemies[ti].talents.iter().find(|i| matches!(i, TalentImpl::Evade { .. })).cloned().unwrap() else { unreachable!() };
        let o = other(&b, u);
        b.world.blocked_by[u as usize] = None;
        let r0 = b.rng_rolls;
        let n = 400;
        let dodged = (0..n).filter(|_| b.talent_evades(o, u, DamageType::Physical)).count();
        assert_eq!(b.rng_rolls - r0, n as u64);
        let rate = dodged as f64 / n as f64;
        assert!((rate - prob.to_f64()).abs() < 0.1, "rate {rate} prob {prob:?}");
        // magic and blocked: never, and no roll
        let r1 = b.rng_rolls;
        assert!(!b.talent_evades(o, u, DamageType::Magical));
        b.world.blocked_by[u as usize] = Some(o);
        assert!(!b.talent_evades(o, u, DamageType::Physical));
        assert_eq!(b.rng_rolls, r1);
    }
}
