//! A6 G4: Battle.Abilities.CreepTileLogAbility (trap_061_creep
//! `CommonAbilities/LogCreep`, `_tileMode` 1).
//!
//! The class has no battle effect besides its BattleLogger write
//! (rule-spec, all without an xLua hotfix):
//! * GetActiveBuffs fe2420 / GetPassiveBuffs fe24f0 / GetEventActions
//!   fe2480 / GetProjectileActions fe2550 return null; get_cooldown fe2d30
//!   is FP 0; get_category fe2cd0 is 2; OnWaitForPreDelay fe2890 /
//!   OnWaitForPostDelay fe2800 yield one static wait object. No node casts
//!   it (it is not a TriggerAbility target), so only attach/detach matter.
//! * OnAttached fe25e0 (token; rule-spec ):
//!   AbilityStandard.OnAttached, then BattleController.eventPool.Register(3,
//!   `_LogOnGameOver`); OnDetached fe26f0 unregisters the same handler.
//!   BattleEvent 3 is GameOver (act46_environment BATTLE_EVENT_GROUPS).
//! * `_LogOnGameOver` fe2920 (token; rule-spec, ELF
//!   ):
//!   ```text
//!   for row in 0..Map.height { for col in 0..Map.width {
//!     tile = Map.GetTile(row, col) as CreepTile // isinst CreepTile; null -> next
//!     if tile.modeIndex != this._tileMode (+0x118) -> next // DynamicBuffTile vslot 50
//!     logger.LogExtraBattleInfo("SIMPLE,creep_tile,cnt", 1)
//!     logger.LogExtraBattleInfo("SIMPLE,,creep_tile", 1)
//!     ch = tile.GetCharacter
//!     if ch && BattleUtil.CheckProfessionMask(0x27f, ch.data.profession, false)
//!       logger.LogExtraBattleInfo(String.Format("SIMPLE,{0},character_on_creep_tile", ch.id), 1)
//!   } }
//!   ```
//!   Literals from the rule-spec ELF literal globals, and
//!    (scripts/runtime/resolve_81_literal.py, usage 5); the cast
//!   class is the CreepTile klass (pc global 0x188c596a8, the same class
//!   object every CreepTile method initializes).
//!
//! BattleLogger.LogExtraBattleInfo(string, int) (pc 7426b0) adds
//! `value` to `m_stats.extraBattleInfoStats[key]` and nothing reads it in
//! battle. The project's structured logger (`Battle.extra_battle_info`,
//! G3-B, component.rs `LogExtraBattleInfo`) stores a SIMPLE entry under the
//! two fields of the native "SIMPLE,{id},{key}" string (node Execute
//!  formats "{0},{1},{2}", literal ), so the three keys
//! above are stored as ("creep_tile","cnt"), ("","creep_tile") and
//! (Entity.id,"character_on_creep_tile").
use crate::{
    backend::Mech,
    battle::Battle,
    component::CKind,
    event::{Kind, Payload, Sink},
    world::Uid,
};
use serde_json::Value;

pub const CLASS: &str = "CreepTileLogAbility";

/// Serialized fields `prefab::comp_of` keeps for this class; default
/// (0 / null) fields, `m_Enabled` and `_metadata` are already dropped.
/// `_attachPassiveBuffsOnDummy` only gates GetPassiveBuffs, which is null.
const FIELDS: &[&str] = &["_tileMode", "_attachPassiveBuffsOnDummy"];

fn tile_mode(v: Option<&Value>) -> Result<i32, String> {
    match v {
        // A zero `_tileMode` is a default and is not kept by comp_of.
        None | Some(Value::Null) => Ok(0),
        Some(v) => v.as_i64().and_then(|n| i32::try_from(n).ok())
            .ok_or_else(|| format!("{CLASS} _tileMode: int32 required ({v})")),
    }
}

/// component.rs ability arm: an attached ability without battle effect
/// (CKind::Dormant); the GameOver logger reads `_tileMode` from the same
/// serialized prefab at the event (`Battle::creep_tile_log_game_over`).
pub(crate) fn compile(a: &crate::prefab::Comp) -> Result<CKind, String> {
    if !a.buffs.is_empty() || !a.nodes.is_empty() {
        return Err(format!("{CLASS} with buffs/actions"));
    }
    if let Some(k) = a.opts.keys().find(|k| !FIELDS.contains(&k.as_str())) {
        // `_selector` (non-null) or any unknown field has no native reader
        // in this class; refuse rather than drop it.
        return Err(format!("{CLASS} field {k}"));
    }
    tile_mode(a.opts.get("_tileMode"))?;
    Ok(CKind::Dormant)
}

/// `_tileMode` of the serialized CreepTileLogAbility at `path` of the
/// predefined entity `key` (the asset compile validated).
pub(crate) fn asset_tile_mode(key: &str, path: &str) -> Result<i32, String> {
    let raw = crate::predefined_assets::entity(key).ok_or_else(|| format!("{CLASS} {key}: prefab asset missing"))?;
    let c = raw["components"].as_array().into_iter().flatten()
        .find(|c| c["class"] == CLASS && (c["go_path"] == path || c["path"] == path))
        .ok_or_else(|| format!("{CLASS} {key}/{path}: component missing"))?;
    tile_mode(c["fields"].get("_tileMode"))
}

impl<S: Sink> Battle<S> {
    /// BattleLogger.LogExtraBattleInfo(string, int) for a native key whose
    /// id field is not an Entity (see module docs); additive, overwrite false.
    pub(crate) fn log_extra_battle_info_key(&mut self, id: &str, key: &str, value: i64) {
        let slot = self.extra_battle_info.entry((id.to_string(), key.to_string())).or_insert(0);
        *slot = slot.wrapping_add(value);
        let result = *slot;
        self.emit(Kind::ExtraBattleInfo, None, None, || Payload::Raw {
            logic: serde_json::json!({"id": id, "key": key, "value": value, "overwrite": false, "result": result})
                .as_object().unwrap().clone(),
            pre: Default::default(),
            post: Default::default(),
        });
    }

    /// BattleEvent 3 (GameOver): every attached CreepTileLogAbility runs
    /// `_LogOnGameOver`. Attached = live owner with the ability active
    /// (common abilities attach at birth and detach at finish/death).
    /// 【猜想】EventPool callbacks run in registration (attach) order; live
    /// predefined devices are visited in uid (spawn) order.
    pub(crate) fn creep_tile_log_game_over(&mut self) {
        let mut attached: Vec<(Uid, String)> = Vec::new();
        for uid in 0..self.world.len() as Uid {
            if !self.world.alive[uid as usize] { continue; }
            let Some(t) = self.comp_tpl(uid) else { continue };
            for i in 0..self.comp_n(t) {
                if self.comp_ability(t, i).class != CLASS || !self.comp_active(uid, t, i) { continue; }
                attached.push((uid, self.comp_ability(t, i).path.clone()));
            }
        }
        for (uid, path) in attached {
            let key = match self.world.op[uid as usize].as_ref() {
                Some(op) => self.ops[op.template as usize].char_id.clone(),
                None => { self.refuse(Mech::Component, format!("{CLASS} {path}: owner is not a Character/Trap")); continue; }
            };
            match asset_tile_mode(&key, &path) {
                Ok(mode) => {
                    if let Err(e) = self.creep_tile_log_on_game_over(mode) { self.refuse(Mech::Component, e); }
                }
                Err(e) => self.refuse(Mech::Component, e),
            }
        }
    }

    /// `_LogOnGameOver` fe2920 for one ability instance.
    pub(crate) fn creep_tile_log_on_game_over(&mut self, tile_mode: i32) -> Result<(), String> {
        for row in 0..self.level.height {
            for col in 0..self.level.width {
                let index = (row * self.level.width + col) as usize;
                // `as CreepTile`: only tiles with the installed CreepTile plan.
                let Some(plan) = self.tile_plans.get(index).and_then(Option::as_ref) else { continue };
                if plan.creep.is_none() { continue; }
                // DynamicBuffTile.get_modeIndex (vslot 50): the CreepTile's
                // own DynamicBuffTile stage (tiles_creep.rs).
                let mode = plan.dynamic.as_ref().ok_or_else(|| format!("{CLASS}: CreepTile Dynamic plan missing"))?.mode;
                if mode != tile_mode { continue; }
                self.log_extra_battle_info_key("creep_tile", "cnt", 1);
                self.log_extra_battle_info_key("", "creep_tile", 1);
                // Tile.GetCharacter: the live placed Character (tiles_creep.rs
                // _CheckTriggerable reads the same slot).
                let Some(ch) = self.op_at_cell[index].filter(|&u| self.world.alive[u as usize]) else { continue };
                let Some(op) = self.world.op[ch as usize].as_ref() else { continue };
                let profession = &self.ops[op.template as usize].profession;
                let bit = crate::template::profession_bit(profession);
                if bit == 0 && profession != "NONE" {
                    return Err(format!("{CLASS}: Character profession {profession:?} has no native category"));
                }
                // BattleUtil.CheckProfessionMask b40670 (0x27f, profession, false):
                // the eight combat classes; TOKEN 128 / TRAP 256 fail.
                if bit & 0x27f == bit {
                    self.log_extra_battle_info(ch, "character_on_creep_tile", 1, false);
                }
            }
        }
        Ok(())
    }
}
