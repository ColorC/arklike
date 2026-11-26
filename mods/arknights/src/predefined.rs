//! C14 (`2`): predefined tokens on the field from the battle
//! start (level `predefines`, `hidden = false`).
//!
//! `BattleController._LoadPredefinedData` walks `characterInsts`
//! then `tokenInsts`, skips the hidden ones and calls
//! `_CreatePredefinedCharacter`: the inst is converted to a
//! CharacterData (main skill / talent blackboard overrides applied), built
//! by `BattleFactory.CreateCharacter` / `CreateToken`, the tile's character
//! is cleared, `Character.BuildAsPredefined` (`_BuildAtInternal`
//! on that tile with the inst direction, side from the tile) and
//! `Tile.LocateCharacter` put it on the field, then the game mode's
//! OnPredefinedCharacterLocated runs. `RoguelikeBattleManager.
//! PreprocessLevelPredefines` lets relics whose effect flag bit 5
//! is set rewrite the predefines first (no relic in the M1 snapshots is
//! read as having it 假设：).
//!
//! The default path compiles the extracted native Character/Token/Trap
//! prefab graph, talents, selectors, skill and original tile/body fields.
//! Every declaration retains its own dependency error, including hidden
//! declarations activated later. A family is accepted only when its actual
//! dependencies compile; no character-key behaviour allowlist is used.
//! Character Rune preprocessing runs before construction; supported relic
//! card attributes are folded into the template before the unit is born.
//! Missing native branches remain explicit refusals, not empty abilities.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::attributes::{Attr, AttrSet, N_ATTR};
use crate::backend::Mech;
use crate::battle::Battle;
use crate::data::{GameData, Level, OperatorTemplate, PredefinedInst};
use crate::event::{Kind, Payload, Side, Sink};
use crate::fp::Fp;
use crate::snapshot::{Direction, SquadChar};
use crate::world::{Blocker, OperatorComp, Selector};

#[derive(Deserialize)]
struct Doc {
    schema: String,
    inert: BTreeMap<String, Inert>,
    #[serde(default)]
    refused: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Inert {
    pub buffs: Vec<InertBuff>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InertBuff {
    pub key: String,
    pub template: Option<String>,
    /// `lifeTimeType` (2 INFINITY).
    pub life: i64,
    #[serde(default)]
    pub flags: Vec<i64>,
    #[serde(default)]
    pub immunes: Vec<i64>,
    #[serde(default)]
    pub antis: Vec<i64>,
    #[serde(default)]
    pub combos: Vec<i64>,
    #[serde(default)]
    pub combo_immunes: Vec<i64>,
}


fn doc() -> &'static Doc {
    static D: OnceLock<Doc> = OnceLock::new();
    D.get_or_init(|| {
        let d: Doc = serde_json::from_str(crate::rule_data_str!("predefined_inert.json")).expect("data/predefined_inert.json");
        assert_eq!(d.schema, "ak_game.predefined-inert.v1");
        d
    })
}

/// The inert entry of a characterKey (None: not inert).
pub fn inert(key: &str) -> Option<&'static Inert> {
    doc().inert.get(key)
}

/// Why a predefined characterKey is not inert (extractor reason).
pub fn refused_reason(key: &str) -> Option<&'static str> {
    doc().refused.get(key).map(String::as_str)
}

/// Permanent (abnormal flags, immunities) of an inert unit's passive buffs.
/// HEAL_FREE (7) maps to `ABN_HEAL_FREE`; other flags through
/// `abn_from_native` (an unexecuted flag refuses). An immunity to a flag
/// that no executed source sets (`abn_from_native` None: SILENCED 12, COLD
/// 23,...) has nothing to mask and is dropped; anti entries refuse.
/// `abnormalComboImmunes` become the unit's base AbnormalComboManager mask
/// (T08a `combo_immune::mask`); `abnormalCombos` still refuse (no executed
/// combo source).
pub fn state_flags(i: &Inert) -> Result<(u32, u32, u8), String> {
    let (mut abn, mut imm, mut combo) = (0u32, 0u32, 0u8);
    for b in &i.buffs {
        if b.flags.is_empty() && b.immunes.is_empty() && b.antis.is_empty() && b.combos.is_empty() && b.combo_immunes.is_empty() {
            continue;
        }
        if b.life != 2 {
            return Err(format!("{}: lifeTimeType {} with abnormal attributes", b.key, b.life));
        }
        if !b.antis.is_empty() || !b.combos.is_empty() {
            return Err(format!("{}: abnormalAntis / abnormalCombos", b.key));
        }
        for &f in &b.flags {
            abn |= match f {
                7 => crate::buff::ABN_HEAL_FREE,
                _ => crate::buff::abn_from_native(f).ok_or_else(|| format!("{}: abnormal flag {f} not executed", b.key))?,
            };
        }
        for &f in &b.immunes {
            // FROZEN [16] keeps its immunity counter (A-6501); the state itself
            // is not executed through this path (`abn_from_native` above).
            imm |= {
                crate::buff::abn_immune_from_native(f).unwrap_or(0)
            };
        }
        for &c in &b.combo_immunes {
            let c = u8::try_from(c).map_err(|_| format!("{}: abnormalComboImmune {c}", b.key))?;
            if c >= 3 {
                return Err(format!("{}: abnormalComboImmune {c} outside the native short[3]", b.key));
            }
            combo |= 1 << c;
        }
        let _ = &b.template;
    }
    Ok((abn, imm, combo))
}

/// One predefined unit to put on the field (`Battle::spawn_predefined`).
#[derive(Clone, Debug)]
pub struct Spawn {
    pub(crate) tile_before: Option<crate::tile_options::Options>,
    pub profile: Option<Profile>,
    pub template: usize,
    pub inst: PredefinedInst,
    pub abn: u32,
    pub immune: u32,
    /// T08a: base AbnormalComboManager mask (`abnormalComboImmunes`).
    pub combo: u8,
}

#[derive(Clone, Debug)]
pub struct TileRewrite {
    pub keep_passable: bool,
    pub keep_buildable: bool,
    pub passable: i64,
    pub buildable: i64,
    /// Review round 1 (F6): TrapMode `_tileOptions.overrideObstacleLikeMoveCost`.
    /// Tile.RefreshTileOptionsViaToken hands the token's whole
    /// `tileOptions` to Tile.TryUpdateOptions (only passable /
    /// buildable can be kept), whose Tile.RewriteOptions writes
    /// Options.isObstacleLike (+0x98, Tile.OverwriteObstacleLikeMoveCost
    /// 's field) -- Tile.get_moveCost then gives 1000.
    pub obstacle_like: bool,
    /// [STUB TrapMode._rewriteTileHeightType] When the default TrapMode sets
    /// this flag, its `_tileOptions.heightType` is written into the tile it
    /// stands on (the duel walls trap_239_dyffgd / trap_766_duelwal raise
    /// their tile to high ground, trap_240_dyffdd keeps it ground). The flag
    /// forces the height write (the authored `forceSetHeightType` stays 0 on
    /// these modes).
    pub height: Option<i64>,
    /// Token.get_rewriteTileHeight/get_rewriteHeight inside the height-type branch.
    pub overlap_height: Option<f32>,
}

impl TileRewrite {
    /// Write the token's options into the tile (TryUpdateOptions ->
    /// RewriteOptions). Err: the tile has no native Options state to hold
    /// isObstacleLike. Returns whether isObstacleLike changed.
    pub(crate) fn apply(&self, tile: &mut crate::data::Tile) -> Result<bool, String> {
        // Validate height state before publishing any tile-option mutations.
        if let Some(height)=self.overlap_height {
            let state=tile.native_options.as_mut().ok_or("predefined physical Tile state missing")?;
            state.physical_height.overwrite_overlap(height)?;
        }
        if !self.keep_passable { tile.passable_mask = self.passable; }
        if !self.keep_buildable { tile.buildable = self.buildable; }
        if let Some(h) = self.height { tile.height_type = h; }
        match tile.native_options.as_mut() {
            Some(s) => {
                let changed = s.obstacle_like != self.obstacle_like;
                s.obstacle_like = self.obstacle_like;
                Ok(changed)
            }
            None if !self.obstacle_like => Ok(false),
            None => Err(format!("tile {}: Options.isObstacleLike state missing (Tile.Init seed)", tile.key)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub native_kind: &'static str,
    pub side: Side,
    pub category: i64,
    pub filter_tags: Vec<String>,
    pub tile_options: Option<TileRewrite>,
    pub init_hp_ratio: Option<Fp>,
}

pub(crate) fn profile_of(raw: &serde_json::Value, level: &Level, inst: &PredefinedInst) -> Result<Profile, String> {
    let comps = raw["components"].as_array().ok_or("prefab has no components")?;
    let root = comps.iter().find(|c| c["kind"] == "unit").ok_or("prefab has no Character/Token root")?;
    let class = root["class"].as_str().ok_or("root class missing")?;
    if !matches!(class, "Trap" | "MapDependentTrap" | "Token" | "BossHudTrap") {
        return Err(format!("root {class}: subclass lifecycle not installed"));
    }
    let f = &root["fields"];
    for key in ["_syncSpViaTiles"] {
        if f[key].as_i64().unwrap_or(0) != 0 { return Err(format!("{class} {key}")); }
    }
    // `_preprocessData` (Character._AssignData L168-178): the
    // root's UnitDataFlowConfig must parse here; source_template runs its
    // Init / GetDelta (unit_data_flow.rs) before any template is accepted.
    crate::unit_data_flow::configs(raw)?;
    // [STUB Trap._rewriteTileHeightTypeOnModeBySelf] This flag lets each
    // TrapMode's requested logical height rewrite run again when the trap
    // enters that mode. Placement writes the default mode's request (below);
    // when every mode asks for the same height, a later mode writes the value
    // placement already wrote, so it is hosted (trap_238_dydfst: both modes
    // ask for ground). Modes asking for different heights, or only some
    // modes asking, would need the switch-time write and still refuse.
    let by_self = f["_rewriteTileHeightTypeOnModeBySelf"].as_i64().unwrap_or(0);
    if by_self != 0 {
        let asks: Vec<Option<i64>> = comps.iter().filter(|m| m["class"] == "TrapMode")
            .map(|m| (m["fields"]["_rewriteTileHeightType"].as_i64() != Some(0))
                .then(|| m["fields"]["_tileOptions"]["heightType"].as_i64().unwrap_or(-1))).collect();
        let uniform = asks.iter().all(Option::is_none)
            || (f["_rewriteTileOptions"].as_i64() == Some(1) && asks.iter().all(|a| a.is_some() && *a == asks[0]));
        let mut overlaps=Vec::new();
        for m in comps.iter().filter(|m|m["class"]=="TrapMode") {
            let fields=&m["fields"];
            let overlap=if fields["_rewriteTileHeightType"].as_i64()==Some(0) {None}
                else {Some(match fields["_rewriteTileHeight"].as_i64() {
                    Some(0)=>(false,None),
                    Some(1)=>(true,Some((fields["_rewriteHeight"].as_f64().filter(|v|v.is_finite()).ok_or("TrapMode rewriteHeight missing/invalid")? as f32).to_bits())),
                    _=>return Err("TrapMode rewriteTileHeight source missing/invalid".into()),
                })};
            overlaps.push(overlap);
        }
        let overlap_uniform=overlaps.first().is_none_or(|first|overlaps.iter().all(|v|v==first));
        if by_self != 1 || !uniform || !overlap_uniform {
            return Err(format!("{class} _rewriteTileHeightTypeOnModeBySelf active height rewrite"));
        }
    }
    // [STUB Trap default-mode placement] Height-on-mode delegates to the
    // actual default TrapMode below. ignoreBlockAnyRoutes bypasses the
    // placement-route gate; predefined Locate already uses that path.
    for key in ["_rewriteTileHeightTypeOnMode", "_ignoreBlockAnyRoutes"] {
        if !matches!(f[key].as_i64().unwrap_or(0), 0 | 1) {
            return Err(format!("{class} {key}: invalid flag"));
        }
    }
    if f["_traitAbility"].get("$ref").is_some() { return Err(format!("{class} trait host")); }
    let side = match f["_sideType"].as_i64().unwrap_or(0) {
        1 => Side::Ally,
        2 => Side::Enemy,
        n => return Err(format!("{class}: initSideType {n}, tile player-side conversion required")),
    };
    if inst.cell.row < 0 || inst.cell.col < 0 || inst.cell.row >= level.height || inst.cell.col >= level.width {
        return Err("predefined tile outside map".into());
    }
    let mut tile_options = None;
    if f["_rewriteTileOptions"].as_i64() == Some(1) {
        let m0 = f["_modes"][0]["$ref"].as_str().ok_or("token has no default mode")?;
        let m0 = m0.split('#').next().unwrap_or(m0);
        let m = comps.iter().find(|c| c["go_path"].as_str().or_else(|| c["path"].as_str()) == Some(m0)).ok_or("token default mode missing")?;
        let mf = &m["fields"];
        if mf["_rewriteTileAdvancedBuildMask"].as_i64().unwrap_or(0) != 0 {
            return Err("TrapMode advanced tile options".into());
        }
        let height = match mf["_rewriteTileHeightType"].as_i64().unwrap_or(0) {
            0 => None,
            1 => Some(mf["_tileOptions"]["heightType"].as_i64().ok_or("TrapMode heightType missing")?),
            n => return Err(format!("TrapMode _rewriteTileHeightType {n}: invalid flag")),
        };
        tile_options = Some(TileRewrite {
            keep_passable: mf["_keepCurrentPassableMask"].as_i64() == Some(1),
            keep_buildable: mf["_keepCurrentBuildableType"].as_i64() == Some(1),
            passable: mf["_tileOptions"]["passableMask"].as_i64().ok_or("TrapMode passableMask missing")?,
            buildable: mf["_tileOptions"]["buildableType"].as_i64().ok_or("TrapMode buildableType missing")?,
            obstacle_like: mf["_tileOptions"]["overrideObstacleLikeMoveCost"].as_i64().ok_or("TrapMode overrideObstacleLikeMoveCost missing")? != 0,
            height,
            overlap_height:if height.is_some() {
                match mf["_rewriteTileHeight"].as_i64() {
                    Some(0)=>None,
                    Some(1)=>Some(mf["_rewriteHeight"].as_f64().filter(|v|v.is_finite()).ok_or("TrapMode rewriteHeight missing/invalid")? as f32),
                    _=>return Err("TrapMode rewriteTileHeight source missing/invalid".into()),
                }
            }else{None},
        });
    }
    Ok(Profile {
        native_kind: match class { "Token"=>"Token", "MapDependentTrap"=>"MapDependentTrap", "BossHudTrap"=>"BossHudTrap", _=>"Trap" },
        side,
        category: f["_category"].as_i64().unwrap_or(1),
        filter_tags: f["_filterTag"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        tile_options,
        init_hp_ratio: (f["_customInitHpRatio"].as_i64() == Some(1)).then(|| Fp::from_data(f["_initHpRatio"].as_f64().unwrap_or(1.0))),
    })
}

pub(crate) fn source_template(data: &GameData, p: &PredefinedInst, raw: &serde_json::Value, character_runes: &[serde_json::Value], map_data:Option<&serde_json::Value>) -> Result<OperatorTemplate, String> {
    source_template_with_attacks(data,p,raw,character_runes,map_data,&std::collections::BTreeSet::new())
}

pub(crate) fn source_template_with_attacks(data: &GameData, p: &PredefinedInst, raw: &serde_json::Value, character_runes: &[serde_json::Value], map_data:Option<&serde_json::Value>, hosted:&std::collections::BTreeSet<String>) -> Result<OperatorTemplate, String> {
    let sc = SquadChar {
        char_id: p.key.clone(), evolve_phase: p.phase, level: p.level,
        main_skill_lvl: p.main_skill_lvl.max(1) as usize, skill_index: p.skill_index.max(0) as usize,
        potential_rank: p.potential_rank, favor_point: p.raw["inst"]["favorPoint"].as_i64().unwrap_or(0),
        current_equip: None, battle_attributes: None,
    };
    let mut t = data.operator(&sc)?;
    {
        let runes = crate::character_runes::RunePlan::compile_in_map(character_runes,map_data);
        let meta = crate::character_runes::CharacterMeta::from_table(&p.key, &data.character_table[&p.key])?;
        runes.apply_attributes(&meta, &mut t)?;
    }
    if p.raw["overrideTalents"].as_array().is_some_and(|a| !a.is_empty()) {
        return Err("predefined talent override conversion not installed".into());
    }
    let mut bb = Vec::new();
    let mut flow_talents = Vec::new();
    for (i, talent) in data.character_table[&p.key]["talents"].as_array().into_iter().flatten().enumerate() {
        if let Some(c) = crate::optalent::active_candidate(talent, p.phase as i64, p.level, p.potential_rank) {
            let explicit = c["prefabKey"].as_str().filter(|s| !s.is_empty());
            let prefix = explicit.map(str::to_owned).unwrap_or_else(|| (i + 1).to_string());
            flow_talents.push(crate::unit_data_flow::TalentSource { key: prefix.clone(), explicit_key: explicit.is_some(), data: c });
            for e in c["blackboard"].as_array().into_iter().flatten() {
                if let Some(k) = e["key"].as_str() { bb.push((format!("{prefix}.{k}"), e["value"].as_f64().unwrap_or(0.0), e["valueStr"].as_str().filter(|s| !s.is_empty()).map(str::to_string))); }
            }
        }
    }
    // `_preprocessData`: UnitDataFlowConfig.Init then each consumer's
    // GetDelta (Character._AssignData L168-178, _AssignSkill /
    // _AssignTalents / _AssignTrait); TALENT Deltas merge into `bb` here,
    // before every consumer of the talent boards below.
    let data_flow = crate::unit_data_flow::apply_predefined(data, p, raw, &flow_talents, character_runes, map_data, &mut bb)?;
    let mut pf = crate::predefined_assets::prefab(raw);
    // The component's whole native role is the load-time Init/GetDelta that
    // just ran (no runtime method reads m_dataFlowConfig besides
    // ReassignTalents, which has no Host here).
    if data_flow { pf.comps.retain(|c| c.class != "UnitDataFlowConfig"); }
    crate::predefined_animated::board(data,p,&pf,&mut bb)?;
    // [STUB PassiveSkill] The written delayed four-cell detonation owns
    // this controller now; retain all other passive attributes and buffs.
    if t.skill.as_ref().is_some_and(|s|s.text.contains("周围四格")&&s.original_blackboard.contains_key("attack@stun")){
        for a in &mut pf.comps{if a.class=="PassiveBuffAbility"{if let Some(buffs)=a.buffs.get_mut("_buffs"){buffs.retain(|b|b.template!="switch_mode_when_trigger");}}}
        pf.comps.retain(|a|a.class!="PassiveBuffAbility"||a.buffs.values().any(|v|!v.is_empty()));
    }
    let unique=crate::relic_remaining_devices::unique(&mut pf,&bb)?;
    // [STUB MeleeAttack / SelectorTrigger] Only fully compiled ordinary modes
    // are admitted. Other timing/payload shapes retain the guard below.
    let mut skill_bb=Vec::new();let mut skill_mode=0;
    if let Some(sid)=data.character_table[&p.key]["skills"][p.skill_index.max(0) as usize]["skillId"].as_str() {
        let lv=&data.skill_table[sid]["levels"][p.main_skill_lvl.max(1) as usize-1];
        let mut lv=crate::trap_runtime::override_skill_blackboard(lv,&p.raw["overrideSkillBlackboard"])?;
        let meta=crate::character_runes::CharacterMeta::from_table(&p.key,&data.character_table[&p.key])?;
        crate::character_runes::RunePlan::compile_in_map(character_runes,map_data).preprocess_skill_level(&meta,&mut lv)?;
        if let Some(c)=crate::predefined_assets::doc()["skills"][sid]["components"].as_array().into_iter().flatten().find(|c|c["kind"]=="skill") {
            skill_mode=c["fields"]["_attackBlackboardModeIndex"].as_i64().unwrap_or(0);
            for row in lv["blackboard"].as_array().into_iter().flatten(){if let (Some(k),Some(v))=(row["key"].as_str(),row["value"].as_f64()){skill_bb.push((k.to_string(),v,row["valueStr"].as_str().map(str::to_string)));}}
        }
    }
    // A6 g9j: a talent RangedAttack cast by this prefab's own
    // TriggerAbilityUseSelectorMergeBB nodes opens the selector-cast Host for
    // the rest of this unit's compilation (talent_selector_cast.rs).
    let _selector_casts=crate::talent_selector_cast::Scope::enter(crate::talent_selector_cast::scan(&pf));
    let attacks=crate::predefined_combat::compile_with_skill(&pf,&bb,&skill_bb,skill_mode)?;
    let mut hosted=hosted.clone();
    hosted.extend(attacks.iter().map(|a|a.path.clone()));
    // Tree traps use an authored AnimatedActionToTargetAbility as their
    // normal attack slot. Its tile selector and damage payload are consumed
    // by the passive tree host; keep the mode from being rejected as an
    // uninstalled generic normal attack.
    if pf.comps.iter().any(|c| c.kind == "unit" && matches!(c.class.as_str(), "Trap" | "MapDependentTrap")) {
        for m in pf.comps.iter().filter(|c| c.kind == "mode") {
            if m.opts.get("_attack").and_then(|v| v["$ref"].as_str()).is_some_and(|r| {
                let path=r.split('#').next().unwrap_or(r);
                pf.at(path).any(|c| c.class == "AnimatedActionToTargetAbility")
            }) { hosted.insert(m.path.clone()); }
        }
    }
    t.predefined_attacks=attacks.into_iter().map(std::sync::Arc::new).collect();
    // A6 g9g: Trap._commonAbilities RangedAttackWithExtraActions
    // (predefined_ranged_extra.rs). Only a fully compiled set leaves the
    // common compiler; any Err keeps that compiler's original refusal.
    {
        let num=|k:&str|bb.iter().find(|(n,_,_)|n.eq_ignore_ascii_case(k)).map(|(_,v,_)|*v);
        let text=|k:&str|bb.iter().find(|(n,_,_)|n.eq_ignore_ascii_case(k)).and_then(|(_,_,s)|s.clone());
        if let Ok(plans)=crate::predefined_ranged_extra::compile(raw,&num,&text) {
            pf.comps.retain(|c|!plans.iter().any(|p|p.path==c.path));
            t.predefined_ranged_extra=plans.into_iter().map(std::sync::Arc::new).collect();
        }
    }
    // The common compiler owns buffs, selectors and mode abilities. The
    // Character/Token root and TrapMode tile fields are consumed above.
    let mut cp = crate::component::CompPlan::default();
    crate::component::compile_prefab(None, &bb, &pf, &|_| false, &mut cp, true);
    // [STUB UnitMode] An uninstalled future mode does not prevent creation
    // in the fully hosted initial mode. Retain its exact errors and reject
    // activation before any detach/publication; never attach partial effects.
    let modes:Vec<_>=pf.comps.iter().find(|c|c.kind=="unit").and_then(|c|c.opts.get("_modes")).and_then(|v|v.as_array()).into_iter().flatten()
        .filter_map(|r|r["$ref"].as_str().map(|r|r.split('#').next().unwrap().to_string())).collect();
    let initial=t.default_mode_index.ok_or("predefined initial mode missing")?;
    let predefined_device = pf.comps.iter().any(|c| c.kind == "unit" && matches!(c.class.as_str(), "Trap" | "MapDependentTrap"));
    for refusal in &cp.refused {
        if predefined_device && (refusal.contains("BuffDuringCastingFixed owning ability cast Host not restored")
            || refusal.contains(":AnimatedActionToOwnerAbility")
            || refusal.contains("GlobalAuraAbility (template")
            || refusal.contains("TriggerAbility Spawn: no compiled AnimatedActionToTargetAbility")
            || refusal.contains(":Heal (Heal)")
            || refusal.contains(":PassiveAttachmentAbility (PassiveAttachmentAbility options)")
            || refusal.contains("TriggerAbility AllyToEnemy:")
            || refusal.contains("TriggerAbility EnemyToAlly:")) { continue; }
        if let Some(mode)=modes.iter().position(|m|refusal.starts_with(&format!("{m}/"))).filter(|&m|m!=initial as usize) {
            t.unhosted_modes.entry(mode as u8).or_default().push(refusal.clone());
        }else{return Err(cp.refused.join("; "));}
    }
    for m in pf.comps.iter().filter(|c| c.kind == "mode") {
        // [STUB RangedAttack] A caller supplies only modes with an installed
        // ordinary selector/damage/active-Buff consumer.
        if pf.comps.iter().any(|c| c.kind == "unit" && matches!(c.class.as_str(), "Trap" | "MapDependentTrap"))
            && m.opts.get("_attack").and_then(|v| v["$ref"].as_str()).is_some_and(|r| {
                let path = r.split('#').next().unwrap_or(r);
                pf.at(path).any(|c| matches!(c.class.as_str(), "RangedAttack" | "AnimatedActionToTargetAbility"))
            }) { continue; }
        if hosted.contains(&m.path) {continue;}
        // The mode's ability only runs through its trigger: a `_attackTrigger`
        // that is a NeverTrigger (`NeverTrigger.Check` returns false) never
        // casts, so no normal-attack lifecycle exists to restore. The gold
        // trap `trap_051_vultres` is such a mode (`_attack` a Heal under a

        // Passive abilities and state still use the ordinary unit lifecycle.
        let never_trigger = m.opts.get("_attackTrigger").and_then(|v| v["$ref"].as_str()).is_some_and(|r| {
            let path = r.split('#').next().unwrap_or(r);
            pf.at(path).any(|c| c.class == "NeverTrigger")
        });
        if never_trigger {
            continue;
        }
        // [STUB EmptyAbility] A native empty normal slot has no damage,
        // buffs or actions even when its selector trigger is live.
        let empty_slot=["_attack","_combat"].iter().all(|key|m.opts.get(*key).and_then(|v|v["$ref"].as_str()).is_none_or(|r|{
            let path=r.split('#').next().unwrap_or(r);
            pf.at(path).any(|c|matches!(c.class.as_str(),"EmptyAbility"|"EmptyActiveAbility"))
                &&pf.at(path).all(|c|c.buffs.is_empty()&&c.nodes.is_empty())
        }));
        if empty_slot {continue;}
        if ["_attack", "_combat", "_attackTrigger"].iter().any(|k| m.opts.get(*k).and_then(|v| v["$ref"].as_str()).is_some_and(|r| {
            let path=r.split('#').next().unwrap_or(r);
            !pf.at(path).any(|c| c.class == "NeverTrigger")
                && !pf.at(path).any(|c| matches!(c.class.as_str(), "EmptyAbility" | "EmptyActiveAbility") && c.buffs.is_empty() && c.nodes.is_empty())
        })) {
            return Err(format!("{}: predefined normal attack lifecycle", m.path));
        }
    }
    t.comp_talents = cp.abilities;
    t.comp_talents.extend(unique);
    t.cond_parts.clear();
    t.refusals.retain(|(m,_)| !matches!(m, Mech::OperatorTrait | Mech::OperatorTalent));
    let sid = data.character_table[&p.key]["skills"][p.skill_index.max(0) as usize]["skillId"].as_str();
    let skill_raw = sid.and_then(|sid| crate::predefined_assets::doc()["skills"].get(sid));
    if let Some(skill_raw)=skill_raw.filter(|_|t.skill.as_ref().is_some_and(|s|s.original_blackboard.contains_key("respawn_time")||s.original_blackboard.contains_key("attack@stun"))){
        if !crate::relic_remaining_devices::born_skill(&mut t,skill_raw)?{crate::trap_runtime::compile_predefined_skill_with_runes_in_map(data,p,&mut t,raw,Some(skill_raw),character_runes,map_data)?;}
    }
    else if let Some(skill_raw)=skill_raw.filter(|_|t.skill.as_ref().is_some_and(|s|s.original_blackboard.contains_key("toolgun_damage"))){crate::relic_remaining_devices::toolgun(&mut t,skill_raw)?;}
    else if sid.is_some_and(crate::enemy_casting_card::empty_main_skill) {
        // The complete native CastSkill payload is EmptyAbility; retain
        // ordinary attributes, passives and aura receivers without inventing
        // a missing main-skill level or a combat action.
        t.skill=None;t.skill_switch=None;
    } else if let Err(why)=crate::trap_runtime::compile_predefined_skill_with_runes_in_map(data,p,&mut t,raw,skill_raw,character_runes,map_data) {
        // A skill's unavailable activation Host remains an explicit skill
        // refusal; it does not replace the fully compiled birth/passive body.
        let skill=t.skill.as_mut().ok_or_else(||why.clone())?;
        skill.family=crate::skill::Family::Unsupported("predefined skill Host missing");
        skill.refusal=Some(why.clone());skill.prefab=None;t.skill_switch=None;
        t.refusals.push((Mech::SkillCastOther,why));
    }
    if t.refusals.iter().any(|(m,_)|*m!=Mech::SkillCastOther) { return Err(format!("template dependency {:?}", t.refusals)); }
    t.predefined = true;
    Ok(t)
}

/// Shared Character/Token creation plan. Hidden declarations create no
/// entity until the scheduler activates their complete alias.
pub fn plan(data: &GameData, level: &mut Level, ops: &mut Vec<OperatorTemplate>) -> Vec<Spawn> {
    let mut out = Vec::new();
    let mut templates = BTreeMap::<String,usize>::new();
    let mut accepted: BTreeMap<String, bool> = BTreeMap::new();
    let mut why = BTreeMap::new();
    for i in 0..level.predefined.len() {
        let p = level.predefined[i].clone();
        let result = (|| {
            let raw = crate::predefined_assets::entity(&p.key).ok_or("no extracted prefab")?;
            let profile = profile_of(raw, level, &p)?;
            let template = source_template(data, &p, raw, &level.character_runes, level.rune_map_data.as_ref())?;
            Ok::<_,String>((profile,template))
        })();
        match result {
            Ok((profile,t)) => {
                level.predefined[i].creation_refusal = None;
                if !p.hidden { accepted.entry(p.key.clone()).or_insert(true); }
                let tile_before=if !p.hidden && profile.tile_options.is_some() {crate::tile_options::current(&level.tiles[(p.cell.row*level.width+p.cell.col)as usize]).ok()} else {None};
                // Predefined creation precedes enemy route construction.
                // Apply the initial token's native tile options before
                // Battle::new_with compiles those paths, as well as at locate.
                if !p.hidden {
                    if let Some(o)=&profile.tile_options {
                        let idx=(p.cell.row*level.width+p.cell.col)as usize;
                        // TryUpdateOptions: CheckAllRoutesReachable
                        // runs only for a dirty rewrite outside a batched
                        // update; these rewrites precede every route
                        // (Battle::new_with compiles them after) 假设：.
                        if let Err(e)=o.apply(&mut level.tiles[idx]) { level.load_refusals.push((Mech::SpecialTiles, format!("{}: {e}", p.key))); }
                    }
                }
                let signature = format!("{}:{}:{}:{}:{}:{}:{}:{:?}:{:?}",p.key,p.level,p.phase,p.potential_rank,p.skill_index,p.main_skill_lvl,p.raw["inst"]["favorPoint"],p.raw["overrideTalents"],p.raw["overrideSkillBlackboard"]);
                let ti=*templates.entry(signature).or_insert_with(|| { let ti=ops.len();ops.push(t);ti });
                level.predefined[i].executed = !p.hidden;
                out.push(Spawn { tile_before, profile: Some(profile), template: ti, inst: p, abn: 0, immune: 0, combo: 0 });
            }
            Err(e) => {
                level.predefined[i].creation_refusal = Some(e.clone());
                if !p.hidden { accepted.insert(p.key.clone(),false); why.entry(p.key).or_insert(e); }
            }
        }
    }
    level.load_refusals.retain(|(m,k)| !(*m == Mech::PredefinedToken && accepted.get(k).copied() == Some(true)));
    for (m,k) in &mut level.load_refusals {
        if *m == Mech::PredefinedToken { if let Some(e)=why.get(k) { *k=format!("{k} ({e})"); } }
    }
    out
}

impl<S: Sink> Battle<S> {
    pub(crate) fn log_extra_battle_info(&mut self, target: crate::world::Uid, key: &str, value: i64, overwrite: bool) -> bool {
        let Some(meta)=self.world.unit_meta.get(target as usize) else { return false; };
        let id=meta.id.clone();
        if id.is_empty() { self.refuse(Mech::Component, "BattleLogger: missing Entity.id".into()); return false; }
        let slot=self.extra_battle_info.entry((id.clone(),key.into())).or_insert(0);
        if overwrite { *slot=value; } else { *slot=slot.wrapping_add(value); }
        let result=*slot;
        self.emit(Kind::ExtraBattleInfo,Some(self.world.uref(target)),None,|| Payload::Raw {
            logic: serde_json::json!({"id":id,"key":key,"value":value,"overwrite":overwrite,"result":result}).as_object().unwrap().clone(),
            pre: Default::default(), post: Default::default(),
        });
        true
    }

    pub(crate) fn log_enemy_total(&mut self, target: crate::world::Uid, key: &str) -> bool {
        let value=self.sched.total_enemies_count;
        self.log_extra_battle_info(target,key,value,true)
    }

    pub(crate) fn activate_predefined(&mut self, alias: &str) -> bool {
        self.try_activate_predefined(alias).is_ok()
    }

    pub(crate) fn try_activate_predefined(&mut self, alias: &str) -> Result<(), String> {
        {}
        let inst=self.level.predefined.iter().find(|p| p.alias==alias).ok_or("missing declaration")?;
        if let Some(e)=&inst.creation_refusal { return Err(format!("unsupported creation dependency: {e}")); }
        let s=self.predefined_spawns.iter().find(|s| s.inst.alias==alias && s.inst.key==inst.key).cloned().ok_or("compiled creation plan missing")?;
        let cell=s.inst.cell;
        if cell.row < 0 || cell.col < 0 || cell.row >= self.level.height || cell.col >= self.level.width {
            return Err(format!("predefined tile outside map: row {} col {} (height {} width {})", cell.row, cell.col, self.level.height, self.level.width));
        }
        let before=self.world.len();
        let refusal_epoch=self.node_refusal_epoch;
        self.spawn_predefined(vec![s]);
        if self.world.len()==before { return Err("construction created no unit".into()); }
        if self.node_refusal_epoch!=refusal_epoch {return Err("construction birth effect refused".into());}
        Ok(())
    }
}

fn template_of(data: &GameData, p: &PredefinedInst) -> Result<OperatorTemplate, String> {
    let sc = SquadChar {
        char_id: p.key.clone(),
        evolve_phase: p.phase,
        level: p.level,
        main_skill_lvl: p.main_skill_lvl.max(1) as usize,
        skill_index: p.skill_index.max(0) as usize,
        potential_rank: p.potential_rank,
        favor_point: 0,
        current_equip: None,
        battle_attributes: None,
    };
    let mut t = data.operator(&sc)?;
    // The description of an inert unit (城防路障: 可以阻挡多名敌人) is the
    // card text of its attributes: character_table `trait` is null and the
    // prefab `_traitAbility` is null (extractor), so the OperatorTrait
    // description classification does not apply.
    t.refusals.retain(|(m, _)| *m != Mech::OperatorTrait);
    if t.skill.is_some() || !t.refusals.is_empty() || !t.comp_talents.is_empty() || !t.cond_parts.is_empty() {
        return Err(format!("{}: template has a skill / talent / refusal {:?}", p.key, t.refusals));
    }
    t.predefined = true;
    Ok(t)
}

/// Templates (appended to `ops`) and spawns for the level's inert
/// predefined units; a characterKey executes only when every inst of it
/// does, and then loses its `PredefinedToken` refusal.

fn direction(d: i64) -> Direction {
    match d {
        0 => Direction::Up,
        2 => Direction::Down,
        3 => Direction::Left,
        _ => Direction::Right,
    }
}

impl<S: Sink> Battle<S> {
    /// Put the planned predefined units on the field before the first
    /// frame: no cost, no deploy slot (`deployed` unchanged); they take a
    /// deploy sequence number (they are the earliest-located characters for
    /// the enemy range selection's last-deployed rule 假设：). No relic
    /// `born` hook and no conditional talent state: an inert unit has
    /// neither.
    pub(crate) fn spawn_predefined(&mut self, spawns: Vec<Spawn>) {
        for s in spawns {
            self.register_predefined_normal_attacks(s.template);
            let tpl = self.ops[s.template].clone();
            let cell = s.inst.cell;
            let idx = (cell.row * self.level.width + cell.col) as usize;
            let class = (self.level.enemies.len() + s.template) as u16;
            let mut raw = [Fp::ZERO; N_ATTR];
            raw[Attr::Cost.idx()] = Fp::from_int(tpl.cost);
            raw[Attr::MaxHp.idx()] = tpl.max_hp;
            raw[Attr::Atk.idx()] = tpl.atk;
            raw[Attr::Def.idx()] = tpl.def;
            raw[Attr::MagicResistance.idx()] = tpl.res;
            raw[Attr::AttackSpeed.idx()] = tpl.attack_speed;
            raw[Attr::BaseAttackTime.idx()] = tpl.base_attack_time;
            raw[Attr::BlockCnt.idx()] = Fp::from_int(tpl.block_cnt);
            raw[Attr::SpRecoveryPerSec.idx()] = tpl.sp_recovery;
            raw[Attr::SpRecoverRatio.idx()] = Fp::ONE;
            // AttributesData ctor L348-354: slowDown(+2e0)=1.
            raw[Attr::SlowDown.idx()] = Fp::ONE;
            let attrs = AttrSet::new(raw);
            let stats = crate::world::Stats::from_attrs(&attrs);
            if s.inst.hidden && self.op_at_cell.get(idx).is_none() {
                self.refuse(Mech::PredefinedToken, format!("{} outside map", s.inst.alias));
                continue;
            }
            // [STUB AppearSkill] A withdrawal device consumes the existing
            // occupant through its born effect, so leave that character live
            // until the ordinary Withdraw path applies the respawn modifier.
            let withdraw_device=tpl.skill.as_ref().and_then(|s|s.prefab.as_ref()).is_some_and(|p|matches!(p.relic_device_born,Some(crate::relic_remaining_devices::Born::Crane{..})));
            if let Some(old) = self.op_at_cell[idx].filter(|_|!withdraw_device) {
                self.finish_unit_code(old, None, "replaced", 9);
            }
            let side = s.profile.as_ref().map(|p| p.side).unwrap_or(Side::Ally);
            let uid = self.world.spawn_unborn(side, class, crate::route::centre(cell), attrs);
            self.world.unit_meta[uid as usize] = crate::world::UnitMeta {
                native_kind: s.profile.as_ref().map(|p| p.native_kind).unwrap_or(if s.inst.token { "Trap" } else { "Character" }), player_side: 0, id: tpl.char_id.clone(), category: s.profile.as_ref().map(|p| p.category).unwrap_or(1),
                filter_tags: s.profile.as_ref().map(|p| p.filter_tags.clone()).unwrap_or_default(),
                actual_character: true, predefined: true, created_time: self.play_time, token_host: None,
            };
            self.world.motion[uid as usize].mode = i32::from(tpl.airborne_on_deploy);
            self.world.motion[uid as usize].path_mode = i32::from(tpl.airborne_on_deploy);
            self.buffs.ensure_owner(uid);
            let u = uid as usize;
            self.deploy_seq += 1;
            let dir = direction(s.inst.direction);
            let range_bits=crate::grid_range::GridRange::from_grid(self.level.width,self.level.height,cell,dir,&tpl.range);
            self.world.op[u] = Some(OperatorComp {
                template: s.template as u16,
                tile: cell,
                melee: tpl.melee,
                deploy_seq: self.deploy_seq,
                range_bits,
                range_dir: dir,
                range_extend: 0,
                skill: tpl.skill.as_ref().map(|def| crate::world::SkillState { def: s.template as u16, sp: def.init_sp, charges: 0, active: None }),
                fly_first: false,
                selector: Selector::Advanced,
                deployed_at: self.play_time,
                cond: Vec::new(),
                skill_buffs: Vec::new(),
            });
            self.world.state_abn[u] = s.abn;
            self.world.state_immune[u] = s.immune;
            self.world.abnormal[u] = s.abn;
            self.world.combo_immune_base[u] = s.combo;
            let cap = attrs.get(Attr::BlockCnt).floor_int();
            if cap > 0 {
                self.world.blocker[u] = Some(Blocker { capacity: cap, used: 0 });
            }
            self.op_at_cell[idx] = Some(uid);
            self.live_ops.push(uid);
            if let Err(reason)=self.publish_unit_unity_created(uid) {self.unit_unity_creation_error(reason);continue;}
            if let Some(profile) = &s.profile {
                if let Some(o) = &profile.tile_options {
                    let old_options=crate::tile_options::current(&self.level.tiles[idx]).ok();
                    match o.apply(&mut self.level.tiles[idx]) {
                        // A changed isObstacleLike changes the WALK move cost
                        // (route_dirty bit 1): Map.UpdateRoutes is not run here.
                        Ok(true) => {},
                        Ok(false) => {}
                        Err(e) => self.refuse(Mech::SpecialTiles, e),
                    }
                    self.pass_ground[idx] = self.level.tiles[idx].walkable();
                    // : keep the shared Map fields synchronized;
                    // this does not close the enclosing Token route Host.
                    if let Err(e)=self.update_native_passability(idx) {self.refuse(Mech::SpecialTiles,e);continue;}
                    if let Ok(written)=crate::tile_options::current(&self.level.tiles[idx]) {
                        if let Some(before)=s.tile_before.or(old_options) {self.predefined_tile_receipts.insert(uid,TileReceipt{index:idx,before,written,rewrite_height_type:o.height.is_some()});}
                        if old_options.is_some_and(|old|old!=written) {if let Err(e)=self.refresh_casting_tile_routes(){self.refuse(Mech::SpecialTiles,e);}}
                    }
                }
                if let Some(r) = profile.init_hp_ratio { self.world.hp[u] = stats.max_hp.mul(r); }
                self.comp_init_before_born(uid);
                self.owner_born_event(uid);
                self.comp_attach_common_born(uid);
            }
            let r = self.world.uref(uid);
            let (cost, hp, d) = (self.cost, self.world.hp[u], crate::systems::deploy::dir_name(dir));
            let attrs = self.world.attrs[u];
            self.emit(Kind::Deploy, Some(r), None, || Payload::Deploy { row: cell.row, col: cell.col, dir: d, cost_pre: cost, cost_post: cost, hp, attrs });
            self.tile_sync_unit(uid);
            if s.profile.is_some() {
                self.relic_on_born(uid);
                if !self.owner_post_born_event(uid) { continue; }
                self.remaining_device_on_born(uid);
            }
        }
    }
}
/// UID-owned token option layer. The initial planner preserves its pre-write
/// value so initial and later native Locate use the same removal contract.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TileReceipt {
    pub index: usize,
    pub before: crate::tile_options::Options,
    pub written: crate::tile_options::Options,
    pub rewrite_height_type: bool,
}
impl<S: Sink> Battle<S> {
    pub(crate) fn release_predefined_tile_options(
        &mut self,
        uid: crate::world::Uid,
    ) -> Result<bool, String> {
        let Some(r) = self.predefined_tile_receipts.remove(&uid) else {
            return Ok(false);
        };
        if self.op_at_cell.get(r.index).copied().flatten() != Some(uid) {
            return Ok(false);
        }
        let now = crate::tile_options::current(&self.level.tiles[r.index])?;
        // [STUB Tile.RestoreOptionsOnlyViaToken/GetTopToken] This UID is the
        // actual top token. Restore only fields still equal to this layer's write;
        // later non-token tile effects retain their independent values.
        let keep = |now, own, before| if now == own { before } else { now };
        let next = crate::tile_options::Options {
            buildable: keep(now.buildable, r.written.buildable, r.before.buildable),
            passable: keep(now.passable, r.written.passable, r.before.passable),
            advanced: keep(now.advanced, r.written.advanced, r.before.advanced),
            height: keep(now.height, r.written.height, r.before.height),
            obstacle_like: if now.obstacle_like == r.written.obstacle_like {
                r.before.obstacle_like
            } else {
                now.obstacle_like
            },
            force_height: if now.force_height == r.written.force_height {
                r.before.force_height
            } else {
                now.force_height
            },
        };
        let tile = &mut self.level.tiles[r.index];
        tile.buildable = next.buildable as i64;
        tile.passable_mask = next.passable as i64;
        tile.advanced_buildable_mask = next.advanced as i64;
        tile.height_type = next.height as i64;
        let state = tile
            .native_options
            .as_mut()
            .ok_or("predefined tile option state missing")?;
        state.obstacle_like = next.obstacle_like;
        state.force_height = next.force_height;
        // RestoreOptionsOnlyViaToken 8f8140 / OnTokenFinished 8f6210:
        // clear unconditionally for a height-type writer; never restore a
        // previous token's overlap or keep a later equal-valued write.
        if r.rewrite_height_type {state.physical_height.overwrite_overlap(0.0)?;}
        self.pass_ground[r.index] = self.level.tiles[r.index].walkable();
        self.update_native_passability(r.index)?;
        if now != next {
            self.refresh_casting_tile_routes()?;
        }
        Ok(true)
    }
}
