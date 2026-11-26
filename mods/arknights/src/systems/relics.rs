//! Relic / outer / extra buff rows and operator talents in battle (C3).
//!
//! Order (rule-spec `RoguelikeBattleManager`): every row is compiled before the
//! battle starts. Level effects rewrite the level options / hidden groups
//! before the scheduler is built; pre-battle data effects (skill cost,
//! deploy cost) rewrite the operator templates; unit effects become
//! permanent buffs registered per template and added when the unit is
//! deployed / spawned (after the `deploy` / `spawn` event, so the event log
//! shows the base unit and then each buff with its attribute pre / post).
//! Every row emits one `relic_apply` event at frame 0.

use crate::attributes::{Attr, FormulaItem};
use crate::backend::Mech;
use crate::battle::Battle;
use crate::buff::{BuffSpec, Effect, OverrideType, SourceKind, SpecId};
use crate::data::{DamageType, Level, OperatorTemplate};
use crate::event::{Kind, Payload, Sink};
use crate::fp::Fp;
use crate::relic::{self, Effect as RE, LevelEffect, Resolution};
use crate::snapshot::RoguelikeInput;
use crate::template::{profession_bit, Node, Trigger};
use crate::world::Uid;
use serde_json::{json, Map, Value};

/// One compiled row, kept until the battle can register specs and emit.
pub struct Entry {
    pub source: SourceKind,
    pub owner: String,
    pub key: String,
    pub class: Option<&'static str>,
    pub result: &'static str,
    pub detail: String,
    pub effect: Option<RE>,
    pub mech: Option<Mech>,
    /// Level / template field changes: (field, pre, post).
    pub changes: Vec<(String, Value, Value)>,
}

pub struct Prep {
    pub entries: Vec<Entry>,
    pub hidden_groups: Vec<String>,
    pub life_add: i64,
    /// LMaxCostAdd modifies BattleOptions.MAX_COST_CEIL before LoadOptions.
    /// None keeps LoadOptions' ordinary sync with level maxCost.
    pub max_cost_ceil: Option<i64>,
    /// Review round 3: `battlePlayerData.tokens` after the relic inits
    /// (MInsertTokenCard), in insertion order. The list a roguelike battle
    /// starts from is empty 假设：.
    pub token_cards: Vec<relic::TokenCard>,
}

fn base_fold(v: Fp, add: Fp, mul: Fp, fs: Fp) -> Fp {
    (v + add).mul(mul + Fp::ONE).mul(fs)
}

/// AttributesData.WriteAttributesField L40-44 -> L134-164:
/// FP.AsFloat, round the float to nearest even, then ARM FCVTZS to int32.
/// This helper handles the integer/ObscuredInt branch, not floating fields.
pub(crate) fn write_integer_attribute(value: Fp) -> i64 {
    crate::attributes_data::int_from_float(value.as_f32())
}

/// Compile every row and apply the pre-battle effects to the level and the
/// operator templates.
pub fn prepare(level: &mut Level, ops: &mut [OperatorTemplate], ri: &RoguelikeInput, hidden: &[String]) -> Prep {
    prepare_with_ceiling(level,ops,ri,hidden,None)
}
pub fn prepare_with_ceiling(level: &mut Level, ops: &mut [OperatorTemplate], ri: &RoguelikeInput, hidden: &[String], initial_ceil:Option<i64>) -> Prep {
    let (rows, missing) = relic::rows(&ri.relic_buffs, &ri.outer_buffs, &ri.extra_buffs);
    let (rows, merged) = {
        let enabled:Vec<_>=rows.iter().map(|r|crate::relic_global_remaining_conditions::matches(r,ri).unwrap_or(false)).collect();
        relic::preprocess_globals_enabled(rows,&enabled)
    };
    let mut entries = Vec::new();
    let mut hidden_groups = hidden.to_vec();
    let mut life_add = 0;
    let mut max_cost_ceil: Option<i64> = initial_ceil;
    let mut token_cards: Vec<relic::TokenCard> = Vec::new();
    for m in missing {
        entries.push(Entry {
            source: m.source,
            owner: m.owner,
            class: relic::native_class(&m.key),
            key: m.key,
            result: "input_missing",
            detail: m.why,
            effect: None,
            mech: Some(Mech::RelicInputMissing),
            changes: vec![],
        });
    }
    // deploy cost accumulators per template (_ClearAttributeCache: add 0, mul 0, fs 1)
    let mut cost_acc = vec![(Fp::ZERO, Fp::ZERO, Fp::ONE); ops.len()];
    let mut respawn_acc = vec![(Fp::ZERO, Fp::ZERO, Fp::ONE); ops.len()];
    // RoguelikeBattleManager.PreprocessEnemy (after the level runes,
    // Scheduler._CreateEnemyItem L128-179): EAttributeAdd/Mul rows sum
    // into per-attribute caches (_ClearAttributeCache: add 0, mul 0,
    // fs 1) and fold once into EnemyData.attributes before the enemy exists.
    // A field of the data itself: present from the spawn frame, untouched by
    // DoFakeDeath, inherited by DoReborn.
    let mut enemy_acc: Vec<std::collections::BTreeMap<Attr, (Fp, Fp, Fp)>> = vec![Default::default(); level.enemies.len()];
    for (row_index, row) in rows.into_iter().enumerate() {
        let class = relic::native_class(&row.key);
        let mut e = Entry { source: row.source, owner: row.owner.clone(), key: row.key.clone(), class, result: "applied", detail: String::new(), effect: None, mech: None, changes: vec![] };
        if let Some(dst) = merged[row_index] {
            e.result = "merged";
            e.detail = format!("native GlobalBuffData key merge into input row {dst}; selector and prefab bound once after all preprocessing");
            entries.push(e);
            continue;
        }
        match crate::relic_global_remaining_conditions::matches(&row,ri){
            Ok(true)=>{},Ok(false)=>{e.result="not_triggered";entries.push(e);continue;},
            Err(why)=>{e.result="refused";e.mech=Some(Mech::RelicTriggered);e.detail=why;entries.push(e);continue;}
        }
        match relic::compile(&row) {
            Resolution::NoBattleClass => {
                e.result = "no_battle_class";
                e.detail = "key not in the 2.7.81 relic registry: no battle object".into();
            }
            Resolution::Refused(why) => {
                e.result = "refused";
                e.mech = Some(if why.contains("triggered") { Mech::RelicTriggered } else { Mech::RelicRowRefused });
                e.detail = why;
            }
            Resolution::Applied(eff) => {
                let eff=if let RE::Remaining(mut plan)=eff {
                    if let Err(why)=crate::relic_remaining::preprocess(&mut plan,level,ops,ri){e.result="refused";e.mech=Some(Mech::RelicRowRefused);e.detail=why;}
                    RE::Remaining(plan)
                }else{eff};
                let o = &mut level.options;
                match &eff {
                    RE::Level(le) => {
                        let field = le.field().to_string();
                        let (pre, post) = match le {
                            LevelEffect::CharLimitAdd(v) => {
                                let p = o.character_limit;
                                {o.character_limit+=v;}
                                (json!(p), json!(o.character_limit))
                            }
                            LevelEffect::InitCostAdd(v) => {
                                let p = o.initial_cost;
                                {o.initial_cost+=v;}
                                (json!(p), json!(o.initial_cost))
                            }
                            LevelEffect::MaxCostAdd { value, ceil } => {
                                let p = o.max_cost;
                                {
                                    if let Some(ceil) = ceil {
                                        o.max_cost = (o.max_cost as i32).wrapping_add(*value as i32) as i64;
                                        // .cctor:100 starts at99; each
                                        // Preprocess clears the one-shot sync flag.
                                        let before = max_cost_ceil.unwrap_or(99);
                                        let after = (before as i32).wrapping_add(*ceil as i32) as i64;
                                        max_cost_ceil = Some(after);
                                        e.changes.push(("max_cost_ceil".into(),json!(before),json!(after)));
                                    }
                                }
                                (json!(p), json!(o.max_cost))
                            }
                            LevelEffect::LifePointAdd(v) => {
                                {
                                    let p = ri.hp + life_add;
                                    life_add += v;
                                    (json!(p), json!(ri.hp + life_add))
                                }
                            }
                            LevelEffect::CostIncreaseTimeMul(s) => {
                                let p = o.cost_increase_time;
                                o.cost_increase_time = o.cost_increase_time.mul(*s);
                                (json!(p.to_f64()), json!(o.cost_increase_time.to_f64()))
                            }
                            LevelEffect::HiddenGroupEnable(k) => {
                                let p = json!(hidden_groups.clone());
                                if !hidden_groups.contains(k) {
                                    hidden_groups.push(k.clone());
                                }
                                (p, json!(hidden_groups.clone()))
                            }
                            LevelEffect::HiddenGroupDisable(k) => {
                                let p = json!(hidden_groups.clone());
                                hidden_groups.retain(|g| g != k);
                                (p, json!(hidden_groups.clone()))
                            }
                        };
                        e.changes.push((field, pre, post));
                    }
                    RE::SkillCostMul { sel, scale } => {
                        let mut updates=Vec::new();
                        for (i,t) in ops.iter().enumerate() {
                            if !sel.char_ok_template(t) {continue;}
                            if let Some(sk)=&t.skill {
                                let old=sk.sp_cost;
                                let new={
                                    match predefined_skill_cost(old,*scale) {
                                        Ok(v)=>v,
                                        Err(why)=>{e.result="refused";e.mech=Some(Mech::RelicRowRefused);e.detail=why;break;}
                                    }
                                };
                                updates.push((i,old,new));
                            }
                        }
                        if e.mech.is_none() {
                            for (i,old,new) in updates {
                                ops[i].skill.as_mut().unwrap().sp_cost=new;
                                e.changes.push((format!("{}.sp_cost",ops[i].char_id),json!(old.to_f64()),json!(new.to_f64())));
                            }
                        }
                    }
                    RE::EnemyAttr { sel, mods } => {
                        if let Some(&(a, _, _)) = mods.iter().find(|(a, _, _)| crate::enemy_runes::field_name(*a).is_none()) {
                            e.result = "refused";
                            e.mech = Some(Mech::RelicRowRefused);
                            e.detail = format!("enemy attribute {}: EnemyData field missing", a.bb_key());
                        } else {
                            for (t, et) in level.enemies.iter().enumerate() {
                                if !sel.enemy_ok_tagged(&et.key, et.level_type, &et.filter_tags) {
                                    continue;
                                }
                                for &(a, item, v) in mods {
                                    let acc = enemy_acc[t].entry(a).or_insert((Fp::ZERO, Fp::ZERO, Fp::ONE));
                                    match item {
                                        FormulaItem::BaseAddition => acc.0 += v,
                                        FormulaItem::BaseMultiplier => acc.1 += v,
                                        _ => acc.2 = acc.2.mul(v),
                                    }
                                }
                            }
                        }
                    }
                    RE::CharAttr { sel, cost, respawn, inert, .. } => {
                        for (i, t) in ops.iter().enumerate() {
                            // K1: BattleCharacterData cost already folded.
                            if t.battle_attrs || !sel.char_ok_template(t) {
                                continue;
                            }
                            for (acc, list) in [(&mut cost_acc[i], cost), (&mut respawn_acc[i], respawn)] {
                                for &(item, v) in list {
                                    match item {
                                        FormulaItem::BaseAddition => acc.0 += v,
                                        FormulaItem::BaseMultiplier => acc.1 += v,
                                        _ => acc.2 = acc.2.mul(v),
                                    }
                                }
                            }
                        }
                        if !inert.is_empty() {
                            e.detail = format!("data fields without an M1 reader: {}", inert.join(","));
                        }
                    }
                    // MInsertTokenCard.OnInit: an existing card of
                    // the same token id (String.op_Equality on +0x10) gets
                    // `cnt` (+0xa4) += the row cnt; otherwise the new card
                    // is appended (List.Add, ToArray back into
                    // battlePlayerData.tokens).
                    RE::TokenCard(card) => match &card.key {
                        None => e.detail = "no token_key: nothing inserted (_TryAddCntIfAlreadyExist true)".into(),
                        Some(k) => {
                            let field = format!("token_cards.{k}.cnt");
                            if let Some(c) = token_cards.iter_mut().find(|c| c.key.as_deref() == Some(k.as_str())) {
                                let pre = c.cnt;
                                c.cnt += card.cnt;
                                e.changes.push((field, json!(pre), json!(c.cnt)));
                            } else {
                                token_cards.push(card.clone());
                                e.changes.push((field, Value::Null, json!(card.cnt)));
                            }
                            e.detail = "token card in battlePlayerData.tokens; a deploy of it is not in the snapshot deploy script".into();
                        }
                    },
                    _ => {}
                }
                if e.mech.is_none(){e.effect = Some(eff);}
            }
        }
        entries.push(e);
    }
    // `_ApplyFinalAttributes` L101-136 on each enemy's touched fields.
    for (t, acc) in enemy_acc.into_iter().enumerate() {
        let et = &mut level.enemies[t];
        let mut changes = vec![];
        for (a, (add, mul, fs)) in acc {
            if (add, mul, fs) == (Fp::ZERO, Fp::ZERO, Fp::ONE) {
                continue;
            }
            let (Some(field), Some(old)) = (crate::enemy_runes::field_name(a), crate::enemy_runes::read_attribute(et, a)) else { continue };
            let folded = crate::attributes_data::apply_final_attribute(field, old, add, mul, fs);
            crate::enemy_runes::write_attribute(et, a, folded);
            let new = crate::enemy_runes::read_attribute(et, a).unwrap_or(folded);
            changes.push((format!("{}.{}", et.key, field), json!(old.to_f64()), json!(new.to_f64())));
        }
        if !changes.is_empty() {
            entries.push(Entry {
                source: SourceKind::Relic,
                owner: et.key.clone(),
                key: "enemy_attributes".into(),
                class: None,
                result: "applied",
                detail: "summed EAttributeAdd/Mul rows, folded once into EnemyData before spawn (PreprocessEnemy 0xd92750)".into(),
                effect: None,
                mech: None,
                changes,
            });
        }
    }
    // `_ApplyFinalAttributes` L97-114: clamp, then WriteAttributesField(FP).
    for (i, t) in ops.iter_mut().enumerate() {
        let (a, m, f) = cost_acc[i];
        if (a, m, f) != (Fp::ZERO, Fp::ZERO, Fp::ONE) {
            let p = t.cost;
            let cost = base_fold(Fp::from_int(t.cost), a, m, f);
            t.cost = {
                let (min, max) = crate::attributes::range(Attr::Cost);
                write_integer_attribute(cost.clamp(min, max))
            };
            entries.push(Entry {
                source: SourceKind::Relic,
                owner: t.char_id.clone(),
                key: "deploy_cost".into(),
                class: None,
                result: "applied",
                detail: "summed CharAttr cost modifiers, folded once (_ApplyFinalAttributes)".into(),
                effect: None,
                mech: None,
                changes: vec![(format!("{}.cost", t.char_id), json!(p), json!(t.cost))],
            });
        }
    }
    // respawnTime: the same fold (`_ApplyFinalAttributes`), written back as the card's integer respawn time.
    for (i, t) in ops.iter_mut().enumerate() {
        let (a, m, f) = respawn_acc[i];
        if (a, m, f) != (Fp::ZERO, Fp::ZERO, Fp::ONE) {
            let p = t.respawn_time_data.unwrap_or(t.respawn_time);
            let v = write_integer_attribute(base_fold(Fp::from_int(p), a, m, f)).max(0);
            t.respawn_time = v;
            t.respawn_time_data = Some(v);
            entries.push(Entry {
                source: SourceKind::Relic,
                owner: t.char_id.clone(),
                key: "respawn_time".into(),
                class: None,
                result: "applied",
                detail: "summed CharAttr respawn_time modifiers, folded once (_ApplyFinalAttributes)".into(),
                effect: None,
                mech: None,
                changes: vec![(format!("{}.respawn_time", t.char_id), json!(p), json!(v))],
            });
        }
    }
    // InitialCost talents.
    for t in ops.iter() {
        if t.initial_cost_bonus != 0 {
            let p = level.options.initial_cost;
            level.options.initial_cost += t.initial_cost_bonus;
            entries.push(Entry {
                source: SourceKind::Talent,
                owner: t.char_id.clone(),
                key: "talent_initial_cost".into(),
                class: None,
                result: "applied",
                detail: String::new(),
                effect: None,
                mech: None,
                changes: vec![("initial_cost".into(), json!(p), json!(level.options.initial_cost))],
            });
        }
    }
    Prep { entries, hidden_groups, life_add, max_cost_ceil, token_cards }
}

///  -> ->: static predefined card data also
/// receives native character relic preprocessing, before any unit is born.
/// Character attributes, squad caches, and main-skill SP cost run here;
/// global unit buffs keep their own Host.
pub(crate) fn prepare_predefined_cards(
    data: &crate::data::GameData,
    prep: &mut Prep,
    ops: &mut [OperatorTemplate],
    squad: &[OperatorTemplate],
) {
    let mut failures = Vec::new();
    for t in ops.iter_mut().filter(|t| t.predefined && !t.battle_attrs) {
        let result = (|| -> Result<Vec<(String,Value,Value)>,String> {
            let meta = crate::character_runes::CharacterMeta::from_table(&t.char_id,&data.character_table[&t.char_id])?;
            let mut acc = std::collections::BTreeMap::<Attr,(Fp,Fp,Fp)>::new();
            let mut next = t.clone();
            let mut changes = Vec::new();
            for e in &prep.entries {
                let sel = match &e.effect {
                    Some(RE::CharAttr{sel,..})|Some(RE::SkillCostMul{sel,..})|Some(RE::SquadAttr{sel,..})=>sel,
                    _=>continue,
                };
                // RelicTargetSelector ctor:65-85, Verify:55-113.
                // Empty/absent lists keep the native default. Explicit masks
                // are ANDed with 0x2ff; zero is unrestricted ONLY for targets.
                let mask = predefined_profession_mask(sel).map_err(|why| format!("{}: {why}",e.key))?;
                // Static predefined cards begin with SharedData.extraProfession=0
                // ; unsupported producers remain explicit row refusals.
                if mask != 0 && meta.profession_mask & !mask != 0 { continue; }
                if !sel.sub_profession.as_ref().is_none_or(|list| t.sub_profession.is_empty() || list.contains(&t.sub_profession)) {continue;}
                if !sel.melee.is_none_or(|melee| {let mask=if melee {1}else{2};meta.buildable_mask & !mask==0}) {continue;}
                if !sel.chars.as_ref().is_none_or(|list| list.contains(&t.char_id)) {continue;}
                match &e.effect {
                    Some(RE::CharAttr{mods,cost,respawn,inert,..}) => {
                        if !respawn.is_empty() {return Err(format!("{}: predefined card fields have no Host: respawn_time",e.key));}
                        if !inert.is_empty() {return Err(format!("{}: predefined card fields have no Host: {}",e.key,inert.join(",")));}
                        for (attr,item,value) in mods.iter().copied().chain(cost.iter().map(|&(i,v)|(Attr::Cost,i,v))) {
                            predefined_accumulate(&mut acc,attr,item,value,&e.key)?;
                        }
                    }
                    Some(RE::SquadAttr{mods,..}) => {
                        // OnInit/59 -> VerifyProfession:
                        // count uses only the profession subset, not char,
                        // sub-profession, or buildable target filters.
                        let count = predefined_squad_count(squad,mask).map_err(|why| format!("{}: {why}",e.key))?;
                        for &(attr,item,value) in mods {
                            // DoPreProcess/5a multiplies Single values
                            // BEFORE FP(float), then adds to the shared cache.
                            let delta = Fp::from_f32(value.as_f32() * count as f32);
                            predefined_accumulate(&mut acc,attr,item,delta,&e.key)?;
                        }
                    }
                    Some(RE::SkillCostMul{scale,..}) => {
                        // : a null mainSkill is a legitimate return;
                        // no card-null gate, stack-layer multiplier or clamp.
                        if let Some(skill) = &mut next.skill {
                            let old = skill.sp_cost;
                            let new = predefined_skill_cost(old,*scale).map_err(|why| format!("{}: {why}",e.key))?;
                            skill.sp_cost = new;
                            changes.push((format!("{}.sp_cost",t.char_id),json!(old.to_f64()),json!(new.to_f64())));
                        }
                    }
                    _=>unreachable!(),
                }
            }
            for (attr,(add,mul,scale)) in acc {
                let old=crate::character_runes::read_attribute(&next,attr)?;
                let value=base_fold(old,add,mul,scale);
                crate::character_runes::write_attribute(&mut next,attr,value)?;
                let new=crate::character_runes::read_attribute(&next,attr)?;
                changes.push((format!("{}.{}",t.char_id,attr.bb_key()),json!(old.to_f64()),json!(new.to_f64())));
            }
            *t=next;Ok(changes)
        })();
        let (result,detail,mech,changes)=match result {
            Ok(changes)=>("applied",String::from("native predefined card raw attributes and main-skill SP cost"),None,changes),
            Err(e)=>("refused",e,Some(Mech::RelicRowRefused),Vec::new()),
        };
        if !changes.is_empty() || mech.is_some() {
            failures.push(Entry {source:SourceKind::Relic,owner:t.char_id.clone(),key:"predefined_character_attributes".into(),class:None,result,detail,effect:None,mech,changes});
        }
    }
    prep.entries.extend(failures);
}

/// Dedicated to the native character-card preprocessing path above.
pub(crate) fn predefined_profession_mask(sel: &relic::Selector) -> Result<u32,String> {
    let Some(list) = sel.profession.as_ref().filter(|list| !list.is_empty()) else { return Ok(0x2ff); };
    let mut mask = 0;
    for p in list {
        let bit = crate::template::profession_bit(p);
        if bit == 0 { return Err(format!("unknown native profession {p}")); }
        mask |= bit;
    }
    Ok(mask & 0x2ff)
}

pub(crate) fn predefined_squad_count(squad: &[OperatorTemplate], mask: u32) -> Result<i32,String> {
    let mut count = 0_i32;
    for member in squad {
        let actual = crate::template::profession_bit(&member.profession);
        if actual == 0 { return Err(format!("unknown squad profession {}",member.profession)); }
        // Unlike Verify(Data), VerifyProfession has no mask-zero wildcard.
        if std::iter::once(&member.profession).chain(member.relic_extra_professions.iter()).any(|p| {let bit=crate::template::profession_bit(p);bit!=0&&bit & !mask==0}) {
            count = count.checked_add(1).ok_or("native squad count exceeds int32")?;
        }
    }
    Ok(count)
}

fn predefined_accumulate(
    acc: &mut std::collections::BTreeMap<Attr,(Fp,Fp,Fp)>,
    attr: Attr,
    item: FormulaItem,
    value: Fp,
    key: &str,
) -> Result<(),String> {
    let a=acc.entry(attr).or_insert((Fp::ZERO,Fp::ZERO,Fp::ONE));
    match item {
        FormulaItem::BaseAddition=>a.0+=value,
        FormulaItem::BaseMultiplier=>a.1+=value,
        FormulaItem::FinalScaler|FormulaItem::BaseFinalScaler=>a.2=a.2.mul(value),
        _=>return Err(format!("{key}: predefined card formula {item:?} not native preprocessing cache")),
    }
    Ok(())
}

fn predefined_skill_cost(old: Fp, scale: Fp) -> Result<Fp,String> {
    let cost = old.floor_int();
    if old != Fp::from_int(cost) || i32::try_from(cost).is_err() {
        return Err("native main-skill spCost must be int32".into());
    }
    let rounded = (cost as f32 * scale.as_f32()).round_ties_even();
    if !rounded.is_finite() || f64::from(rounded) < f64::from(i32::MIN) || f64::from(rounded) > f64::from(i32::MAX) {
        return Err("native main-skill spCost conversion outside verified finite int32 domain".into());
    }
    Ok(Fp::from_int(rounded as i32 as i64))
}

/// Spec for one relic / talent attribute row: no override group (each row
/// is its own buff), permanent.
fn plain_spec(key: String, kind: SourceKind, mods: Vec<(Attr, FormulaItem, Fp)>) -> BuffSpec {
    let mut s = BuffSpec::simple(key, kind, None, mods);
    s.override_key = String::new();
    s
}

impl<S: Sink> Battle<S> {
    /// Register specs for every applied unit effect and emit `relic_apply`.
    pub(crate) fn install_relics(&mut self, prep: Prep) {
        self.prepare_dynamic_token_relics(&prep);
        self.relic_op_specs = vec![Vec::new(); self.ops.len()];
        self.relic_enemy_specs = vec![Vec::new(); self.level.enemies.len()];
        // Rows in input order (C11-O: the talent buffs are the prefab
        // talent objects', systems/components.rs).
        for e in prep.entries {
            let mut targets: Vec<String> = Vec::new();
            if let Some(eff) = &e.effect {
                let key = format!("{}:{}:{}", e.source.name(), e.owner, e.key);
                match eff {
                    RE::CharAttr { sel, mods, .. } if !mods.is_empty() => {
                        let id = self.buffs.register(plain_spec(key, e.source, mods.clone()));
                        for ti in 0..self.ops.len() {
                            let t = &self.ops[ti];
                            if sel.char_ok_template(t) {
                                targets.push(t.char_id.clone());
                                // K1: folded into BattleCharacterData.
                                if (!t.battle_attrs && ti<self.n_squad)||self.dynamic_generated_token(ti) {
                                    self.relic_op_specs[ti].push(id);
                                }
                            }
                        }
                    }
                    RE::SquadAttr { sel, mods } => {
                        let hit: Vec<usize> = (0..self.n_squad)
                            .filter(|&i| {
                                let t = &self.ops[i];
                                sel.char_ok_template(t)
                            })
                            .collect();
                        let native= true;
                        let n={
                            match predefined_profession_mask(sel).and_then(|mask|predefined_squad_count(&self.ops[..self.n_squad],mask)) {
                                Ok(n)=>Fp::from_int(n as i64),
                                Err(why)=>{self.refuse(Mech::RelicRowRefused,format!("{}: {why}",e.key));continue;}
                            }
                        };
                        let mods: Vec<_> = mods.iter().map(|&(a,i,v)| (a,i,{Fp::from_f32(v.as_f32()*n.as_f32())})).collect();
                        if !hit.is_empty() {
                            let id = self.buffs.register(plain_spec(key, e.source, mods));
                            for ti in hit {
                                targets.push(self.ops[ti].char_id.clone());
                                if !self.ops[ti].battle_attrs {
                                    self.relic_op_specs[ti].push(id);
                                }
                            }
                        }
                    }
                    // Folded into level.enemies by prepare_with_ceiling (no
                    // runtime buff: native EAttribute* rows write EnemyData).
                    RE::EnemyAttr { sel, .. } => {
                        for et in &self.level.enemies {
                            if sel.enemy_ok_tagged(&et.key, et.level_type,&et.filter_tags) {
                                targets.push(et.key.clone());
                            }
                        }
                    }
                    RE::Remaining(plan)=>self.install_remaining_relic(plan),
                    RE::DynamicAbility(plan)=>self.install_relic_dynamic_ability(plan),
                    RE::RemainingHost{key,bb,sel}=>self.install_relic_remaining_host(key,bb,sel),
                    RE::Spatial(plan)=>self.install_relic_spatial_with_source(plan,e.source),
                    RE::Global { ally, sel, profession_mask, buffs, sub_key } => {
                        for gb in buffs {
                            let mut s = BuffSpec::simple(format!("{key}:{sub_key}:{}", gb.buff_key), e.source, gb.life, gb.mods.clone());
                            s.override_type = OverrideType::from_native(gb.override_type);
                            s.override_key = if gb.disable_override {
                                String::new()
                            } else if gb.override_key.is_empty() {
                                gb.buff_key.clone()
                            } else {
                                gb.override_key.clone()
                            };
                            s.max_stack = gb.max_stack as i32;
                            if !gb.program.is_empty() {
                                self.programs.push(gb.program.clone());
                                s.effect = Effect::Template((self.programs.len() - 1) as u32);
                            }
                            // C19 (`1`): the template as a graph.
                            s.graph = gb.graph.clone();
                            let id = self.buffs.register(s);
                            self.relic_global_sides.insert(id, if *ally { crate::event::Side::Ally } else { crate::event::Side::Enemy });
                            if *ally {
                                for ti in 0..self.ops.len() {
                                    let t = &self.ops[ti];
                                    let mask_ok = profession_mask.map(|m| m & t.relic_profession_mask() != 0).unwrap_or(true);
                                    if mask_ok && sel.char_ok_template(t) {
                                        if !targets.contains(&t.char_id) {
                                            targets.push(t.char_id.clone());
                                        }
                                        self.relic_op_specs[ti].push(id);
                                    }
                                }
                            } else {
                                for t in 0..self.level.enemies.len() {
                                    let et = &self.level.enemies[t];
                                    if sel.enemy_ok_tagged(&et.key, et.level_type,&et.filter_tags) {
                                        if !targets.contains(&et.key) {
                                            targets.push(et.key.clone());
                                        }
                                        self.relic_enemy_specs[t].push(id);
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let Some(m) = e.mech {
                self.refuse(m, format!("{}:{}:{} {}", e.source.name(), e.owner, e.key, e.detail));
            }
            let effect_name = e.effect.as_ref().map(effect_name);
            self.emit(Kind::RelicApply, None, None, || {
                let mut logic = Map::new();
                logic.insert("source_kind".into(), json!(e.source.name()));
                logic.insert("owner".into(), json!(e.owner));
                logic.insert("key".into(), json!(e.key));
                logic.insert("native_class".into(), json!(e.class));
                logic.insert("result".into(), json!(e.result));
                if let Some(n) = effect_name {
                    logic.insert("effect".into(), json!(n));
                }
                if !e.detail.is_empty() {
                    logic.insert("detail".into(), json!(e.detail));
                }
                if !targets.is_empty() {
                    logic.insert("targets".into(), json!(targets));
                }
                let mut pre = Map::new();
                let mut post = Map::new();
                for (f, p, q) in &e.changes {
                    pre.insert(f.clone(), p.clone());
                    post.insert(f.clone(), q.clone());
                }
                Payload::Raw { logic, pre, post }
            });
        }
        self.has_programs = !self.programs.is_empty();
    }

    /// Bind explicitly authored Limbus enemy listeners from the relic rows.
    pub(crate) fn install_fan_enemy_relics(&mut self, relics: &[Value]) {
        use std::collections::{btree_map::Entry, BTreeMap, BTreeSet};

        let mut seen = BTreeMap::new();
        let mut ordered = Vec::new();
        let mut conflicts = BTreeSet::new();
        for relic in relics {
            let data = relic.get("relicData").unwrap_or(relic);
            let Some(input) = data.get("fanEnemyBuffs") else { continue };
            let owner = data["id"].as_str().unwrap_or("?");
            if self.topic_id != "rogue_limbus" {
                self.refuse(Mech::RelicRowRefused, format!("{owner}: fanEnemyBuffs requires rogue_limbus"));
                continue;
            }
            let Some(rows) = input.as_array() else {
                self.refuse(Mech::RelicRowRefused, format!("{owner}: fanEnemyBuffs must be an array"));
                continue;
            };
            for (i, row) in rows.iter().enumerate() {
                let Some(key) = row["buffKey"].as_str().filter(|key| !key.is_empty()) else {
                    self.refuse(Mech::RelicRowRefused, format!("{owner}: fanEnemyBuffs[{i}] requires buffKey"));
                    continue;
                };
                match seen.entry(key) {
                    Entry::Vacant(entry) => {
                        entry.insert(row);
                        ordered.push((owner, key, row));
                    }
                    Entry::Occupied(entry) if *entry.get() != row => {
                        conflicts.insert(key);
                    }
                    Entry::Occupied(_) => {}
                }
            }
        }
        for (owner, key, row) in ordered {
            if conflicts.contains(key) {
                self.refuse(Mech::RelicRowRefused, format!("{owner}: conflicting fanEnemyBuffs definitions for {key}"));
                continue;
            }
            if !row["eventToActions"].is_object() {
                self.refuse(Mech::RelicRowRefused, format!("{owner}: fanEnemyBuffs {key} requires inline eventToActions"));
                continue;
            }
            let spec = match self.fan_row_spec(row, None, SourceKind::Relic, true) {
                Ok(spec) => spec,
                Err(why) => {
                    self.refuse(Mech::RelicRowRefused, format!("{owner}: fanEnemyBuffs {key}: {why}"));
                    continue;
                }
            };
            let id = self.buffs.register(spec);
            self.relic_global_sides.insert(id, crate::event::Side::Enemy);
            for specs in &mut self.relic_enemy_specs {
                specs.push(id);
            }
            self.emit(Kind::RelicApply, None, None, || Payload::Raw {
                logic: Map::from_iter([
                    ("source_kind".into(), json!(SourceKind::Relic.name())),
                    ("owner".into(), json!(owner)),
                    ("key".into(), json!(key)),
                    ("native_class".into(), Value::Null),
                    ("result".into(), json!("applied")),
                    ("effect".into(), json!("fanEnemyBuffs")),
                ]),
                pre: Map::new(),
                post: Map::new(),
            });
        }
        self.has_programs = !self.programs.is_empty();
    }

    /// Restore only the authored fan globals cleared during native reborn.
    pub(crate) fn reattach_fan_enemy_relics(&mut self, uid: Uid) {
        let u = uid as usize;
        let side = crate::event::Side::Enemy;
        if self.world.side[u] != side || !self.enemy_host(uid) {
            return;
        }
        let Some(specs) = self.world.enemy[u].as_ref()
            .and_then(|enemy| self.relic_enemy_specs.get(enemy.template as usize))
        else { return };
        for id in specs.clone() {
            if self.relic_global_sides.get(&id) != Some(&side) || !self.buffs.specs[id as usize].fan_row {
                continue;
            }
            let held = self.buffs.by_owner.get(u).into_iter().flatten().any(|&buff| {
                let inst = &self.buffs.insts[buff as usize];
                !inst.finished && inst.spec == id
            });
            if !held {
                self.add_independent_buff(id, uid, None);
            }
        }
    }

    /// Add the template's relic / talent / global buffs to a new unit.
    pub(crate) fn relic_on_born(&mut self, uid: Uid) {
        let u = uid as usize;
        let specs: Vec<SpecId> = if self.enemy_host(uid) {
            match self.world.enemy[u].as_ref() {
                Some(en) => self.relic_enemy_specs.get(en.template as usize).cloned().unwrap_or_default(),
                None => return,
            }
        } else {
            match self.world.op[u].as_ref() {
                Some(op) => self.relic_op_specs.get(op.template as usize).cloned().unwrap_or_default(),
                None => return,
            }
        };
        if self.character_host(uid) {
            let t = self.world.op[u].as_ref().map(|o| o.template as usize).unwrap_or(0);
            let v = self.ops[t].talent_born_sp;
            if v != Fp::ZERO {
                self.modify_sp(uid, v, "talent_born_sp");
            }
        }
        for id in specs {
            // [STUB GlobalBuff.TryAddBuff] A predefined Character/Trap can
            // belong to the enemy side; CLR inheritance is not allegiance.
            if self.relic_global_sides.get(&id).is_some_and(|side| *side != self.world.side[u]) { continue; }
            self.add_independent_buff(id, uid, None);
            if let Effect::Template(p) = self.buffs.specs[id as usize].effect {
                for (trig, node) in self.programs[p as usize].clone() {
                    if trig == Trigger::OwnerBorn {
                        if let Node::ModifySp { value } = node {
                            self.modify_sp(uid, value, "buff_owner_born");
                        }
                    }
                }
            }
        }
        self.tick_remaining_misc();
        self.tick_remaining_layers();
        self.tick_relic_spatial();
        self.refresh_relic_dynamic_abilities();
    }

    /// The template/talent path uses the same total-SP modifier as nodes.
        fn modify_sp(&mut self, uid: Uid, value: Fp, reason: &'static str) {
        {
            self.modify_entity_sp(uid, value, false, reason);
            return;
        }

    }

    /// Enabled template nodes of `owner` for `trig`, in buff order.
    fn nodes_of(&self, owner: Uid, trig: Trigger) -> Vec<Node> {
        let mut out = Vec::new();
        let Some(list) = self.buffs.by_owner.get(owner as usize) else { return out };
        for &b in list {
            let i = &self.buffs.insts[b as usize];
            if !i.enabled {
                continue;
            }
            if let Effect::Template(p) = self.buffs.specs[i.spec as usize].effect {
                for &(t, n) in &self.programs[p as usize] {
                    if t == trig {
                        out.push(n);
                    }
                }
            }
        }
        out
    }

    /// Evade nodes of the target: one roll per reached node (`RngConsumption`).
    pub(crate) fn buff_evades(&mut self, src: Uid, dst: Uid, dtype: DamageType) -> bool {
        if !self.has_programs || src == dst || self.ammo_unavoidable(src) || self.active_wz_unavoidable(src) || self.equipment_mode_unavoidable(src,dst,dtype) {
            return false;
        }
        for n in self.nodes_of(dst, Trigger::TakeDamage) {
            if let Node::Evade { mask, prob } = n {
                if !mask.has(dtype) {
                    continue;
                }
                if self.roll(prob) {
                    let (s, d) = (self.world.uref(src), self.world.uref(dst));
                    self.emit(Kind::Dodge, Some(s), Some(d), || Payload::Dodge { prob, rule: "buff_evade" });
                    return true;
                }
            }
        }
        false
    }

    /// Legacy64 DamageScale aggregation: target then source. A-0270 is
    /// replaced by the native mixed event runner when MODIFIER_ORDER is on.
    pub(crate) fn buff_damage_scale(&self, src: Uid, dst: Uid, dtype: DamageType, v: Fp) -> Fp {
        self.buff_damage_scale_with_flags(Some(src), dst, dtype, v, 0)
    }

    /// Native shared flags accompany the modifier, including a sourceless
    /// environment packet. They are not guessed from source identity.
    pub(crate) fn buff_damage_scale_with_flags(&self, src: Option<Uid>, dst: Uid, dtype: DamageType, v: Fp, shared_flags: u32) -> Fp {
        if !self.has_programs {
            return v;
        }
        let mut v = v;
        let targets = std::iter::once((dst, Trigger::TakeDamage)).chain(src.map(|s| (s, Trigger::OutputDamage)));
        for (owner, trig) in targets {
            // C8: one ActionUtil.RunActions per enabled template buff, in
            // buff order (condition nodes CheckBlocked / IfNot; DamageScale
            // returns true). C9: walked in place (C8 collected the lists
            // into a Vec<Vec<Node>> per packet).
            let Some(list) = self.buffs.by_owner.get(owner as usize) else { continue };
            for &b in list {
                let i = &self.buffs.insts[b as usize];
                if !i.enabled {
                    continue;
                }
                let Effect::Template(p) = self.buffs.specs[i.spec as usize].effect else { continue };
                let mut result = true;
                for &(t, n) in &self.programs[p as usize] {
                    if t != trig {
                        continue;
                    }
                    let run = if n == Node::IfNot { !result } else { result };
                    if !run {
                        break;
                    }
                    result = match n {
                        Node::DamageScale { mask, scale } => {
                            if mask.has(dtype) {
                                v = v.mul(scale);
                            }
                            true
                        }
                        Node::CheckSharedFlag { mask } => shared_flags & mask != 0,
                        // C12-E: CheckBlocked.Execute (P1 report
                        // §4; Op::CheckBlocked): an enemy owner is in combat
                        // while blocked (by the source when asked), an
                        // operator owner while it blocks (the source).
                        Node::CheckBlocked { by_source } => match self.world.enemy[owner as usize] {
                            Some(_) => self.world.blocked_by[owner as usize].is_some_and(|b| !by_source || Some(b) == src),
                            None => self.live_hostiles().iter().any(|&e| self.world.blocked_by[e as usize] == Some(owner) && (!by_source || Some(e) == src)),
                        },
                        _ => true,
                    };
                }
            }
        }
        v
    }

    /// Native supported C3 actions execute in the same per-buff list as
    /// graph actions. Each buff starts with result=true; CheckExecute failure
    /// terminates only that list, and actions write the current modifier back.
    pub(crate) fn c3_damage_actions_at_event(&mut self, b: crate::buff::BuffUid,
        src: Option<Uid>, dst: Uid, mut info: crate::systems::nodes::ModInfo,
        shared_flags: u32, trig: Trigger) -> crate::systems::nodes::ModInfo {
        let inst = self.buffs.insts[b as usize];
        if inst.finished || !inst.enabled { return info; }
        let Effect::Template(p) = self.buffs.specs[inst.spec as usize].effect else { return info };
        let nodes = self.programs[p as usize].clone();
        let mut result = true;
        for (t, node) in nodes {
            if t != trig { continue; }
            if !(if node == Node::IfNot { !result } else { result }) { break; }
            info.value = self.packet_value.expect("active C3 modifier");
            result = match node {
                Node::DamageScale { mask, scale } => {
                    if self.modifier_is_cancelled(info.cancelled,info.value) || !mask.has(info.dtype) { false }
                    else { self.packet_value = Some(info.value.mul(scale)); true }
                }
                Node::CheckSharedFlag { mask } => shared_flags & mask != 0,
                Node::CheckBlocked { by_source } => match self.world.enemy[inst.owner as usize] {
                    Some(_) => self.world.blocked_by[inst.owner as usize].is_some_and(|u| !by_source || Some(u) == src),
                    None => self.live_hostiles().iter().any(|&u| self.world.blocked_by[u as usize] == Some(inst.owner) && (!by_source || Some(u) == src)),
                },
                Node::IfNot => true,
                Node::ModifySp { value } => {
                    // : the supported ALL mask is still checked, and
                    // GetIntOrDefault precedes Modifier.NewSp/ApplyModifier.
                    if self.entity_sp(inst.owner).2 & 7 == 0 { false }
                    else {
                        let value = Fp::from_int(i64::from(crate::g3f::blackboard_int(value.as_f32())));
                        {
                            self.node_modify_sp_with_ui(inst.owner, value, false, false)
                        }
                    }
                }
                Node::SwitchMode { mode, restart } => {
                    let cx = crate::systems::nodes::Ctx { buff: Some(b), source: inst.source,
                        target: Some(inst.owner), modifier: Some((src, dst)), modk: Some(info),
                        packet_base: Some(info.value), ignore_for_sp: info.ignore_for_sp, ..Default::default() };
                    self.run_list(&cx, &[crate::nodes::Op::SwitchMode { at: crate::nodes::Role::Target,
                        mode, restart }])
                }
                Node::Evade { mask, prob } => {
                    // /58: cancelled or a failing modifier filter ->
                    // false without Dice. No self/sourceless exclusion exists.
                    if self.modifier_is_cancelled(info.cancelled,info.value) || !info.damage || !mask.has(info.dtype) || src.is_some_and(|o|self.ammo_unavoidable(o)||self.active_wz_unavoidable(o)||self.equipment_mode_unavoidable(o,dst,info.dtype)) { false }
                    else if !self.roll(prob) { false }
                    else {
                        // All represented packets use the default ignore-cancel
                        // mask. Cancel(EVADE=2) succeeds while not cancelled.
                        info.cancelled = true;
                        self.cancel_live_modifier(crate::systems::nodes::CancelReason::Miss,info.value);
                        let s = src.map(|u| self.world.uref(u));
                        let d = self.world.uref(dst);
                        self.emit(Kind::Dodge, s, Some(d), || Payload::Dodge { prob, rule: "buff_evade" });
                        // Native snapshot SOURCE is this buff's source, not the
                        // incoming damage's source or necessarily the owner.
                        if let Some(owner) = inst.source {
                            info = self.evade_damage_event(owner, src, dst, info, shared_flags);
                            self.packet_value = Some(info.value);
                        }
                        true
                    }
                }
            };
        }
        info.value = self.packet_value.expect("active C3 modifier");
        info
    }

    /// Legacy64 C3 side effects after a settled packet.
    pub(crate) fn buff_after_damage(&mut self, src: Uid, dst: Uid) {
        self.buff_after_damage_from(Some(src), dst);
    }

    /// Legacy64 C3 callback for a packet that may have no source.
    pub(crate) fn buff_after_damage_from(&mut self, src: Option<Uid>, dst: Uid) {
        { return; }

    }

    /// Charger trait: the killer gains cost (假设： capped at max cost).
    pub(crate) fn trait_on_kill(&mut self, killer: Uid) {
        let Some(op) = self.world.op[killer as usize].as_ref() else { return };
        let gain = self.ops[op.template as usize].cost_on_kill;
        if gain == 0 {
            return;
        }
        let pre = self.cost;
        self.cost = (self.cost + gain).min(self.level.options.max_cost.max(pre));
        let post = self.cost;
        let r = self.world.uref(killer);
        self.emit(Kind::CostChange, Some(r), None, || {
            let mut logic = Map::new();
            logic.insert("reason".into(), json!("trait_cost_on_kill"));
            logic.insert("value".into(), json!(gain));
            let mut a = Map::new();
            a.insert("cost".into(), json!(pre));
            let mut b = Map::new();
            b.insert("cost".into(), json!(post));
            Payload::Raw { logic, pre: a, post: b }
        });
    }
}

fn effect_name(e: &RE) -> &'static str {
    match e {
        RE::CharAttr { .. } => "char_attribute",
        RE::SquadAttr { .. } => "squad_attribute",
        RE::EnemyAttr { .. } => "enemy_attribute",
        RE::Level(_) => "level",
        RE::SkillCostMul { .. } => "skill_cost",
        RE::Global { .. } => "global_buff",
        RE::TokenCard(_) => "token_card",
        RE::Spatial(_) => "spatial_global_buff",
        RE::Remaining(_) => "remaining_relic",
        RE::DynamicAbility(_) => "dynamic_ability",
        RE::RemainingHost{..} => "run_global_buff",
    }
}
