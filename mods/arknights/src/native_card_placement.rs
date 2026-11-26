//! PC91 AdditionalBuildCondition consumers, shared by every Card modifier.
//!
//! Combineb2ea60 ORs the nine fields. _CheckBuildableb2ecd0 selects the
//! manual mask only for spawnManually, checks advanced bits independently,
//! then Tile.GetCharacter/HasWalkEnemy and dynamic conditions. BuildAta9d3a0
//! copies the additional fields into BuildParam; it does not rerun this gate.
//! Ordinary UI/script placement calls this gate. Native/forced BuildAt keeps
//! the shared native_card_misc snapshot without acquiring a manual gate.
use crate::{
    battle::Battle,
    data::Cell,
    event::Sink,
    native_card_misc::ExtraBuildParameters,
    snapshot::Direction,
    world::Uid,
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

pub(crate) fn assets() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        let data: Value = serde_json::from_str(crate::rule_data_str!("native_card_placement_assets.json"))
            .expect("native Card placement source snapshot");
        assert_eq!(data["schema"], "ak_game.native-card-placement.v1");
        data
    })
}

fn integer(value: &Value, key: &str) -> Result<i32, String> {
    let n = value[key].as_i64().ok_or_else(|| format!("BuildCondition.{key} source field missing"))?;
    i32::try_from(n).or_else(|_| u32::try_from(n).map(|n| n as i32))
        .map_err(|_| format!("BuildCondition.{key} outside native int32"))
}
fn flag(value: &Value, key: &str) -> Result<bool, String> {
    match (value[key].as_bool(), value[key].as_i64()) {
        (Some(v), _) => Ok(v),
        (_, Some(0)) => Ok(false),
        (_, Some(1)) => Ok(true),
        _ => Err(format!("BuildCondition.{key} source bool missing")),
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Condition {
    pub extra: ExtraBuildParameters,
    pub tile_key: String,
}
impl Condition {
    pub(crate) fn read(raw: &Value) -> Result<Self, String> {
        Ok(Self {
            extra: ExtraBuildParameters {
                buildable_type: integer(raw, "buildableType")?,
                advanced_mask: integer(raw, "advancedBuildableMask")?,
                exclude_no_target: flag(raw, "excludeNoTargetTile")?,
                exclude_walk_enemy: flag(raw, "_excludeOccupiedByWalkEnemy")?,
                allow_walk_enemy_in_host_range: flag(raw, "allowWalkEnemyInHostRange")?,
                check_manually: flag(raw, "checkManuallyBuildableType")?,
                manually_type: integer(raw, "manuallyBuildableType")?,
                dynamic_mask: integer(raw, "dynamicBuildConditionMask")?,
                ignore_tile_types: integer(raw, "ignoreBuildableTypeTileTypes")?,
            },
            tile_key: raw["tileKey"].as_str().ok_or("BuildCondition.tileKey source string missing")?.into(),
        })
    }
}

/// Exact CardBuff delegate binding. Constructor-null delegates need no entry.
/// A typed delegate is retained only while its original CardBuff id is live.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ExtraChecker {
    /// Kalts2StatesRecorder._CheckKalts2ExtraBuildable9b6510.
    OwnerRange { owner: Uid },
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Runtime {
    pub checkers: BTreeMap<(usize, u64), (i32, ExtraChecker)>,
    /// Card data tokenOrHostUniqueId, projected to the logical Card identity.
    /// A present None is the native zero initial field, not an unknown host.
    pub host_cards: BTreeMap<usize, Option<usize>>,
}

/// Tile.get_TileTypesMask8fb420 -> BattleMiscDB.GetTileTypesMaskb3f130.
/// The native DB starts with DEFAULT and ORs every matching table category.
pub(crate) fn source_tile_types(key: &str) -> Result<u32, String> {
    let data = assets();
    let enums = data["tile_type_enum"].as_object().ok_or("TileTypesMask enum source absent")?;
    let mut mask = enums["DEFAULT"].as_u64().ok_or("TileTypesMask.DEFAULT source absent")? as u32;
    for (name, keys) in data["tile_type_dict"].as_object().ok_or("BattleMiscDB.tileTypeDict source absent")? {
        if keys.as_array().ok_or("BattleMiscDB tile type key array absent")?
            .iter().any(|v| v.as_str() == Some(key))
        {
            mask |= enums.get(name).and_then(Value::as_u64)
                .ok_or_else(|| format!("TileTypesMask enum category {name} source absent"))? as u32;
        }
    }
    Ok(mask)
}

/// Pure native field branches; occupancy, live enemy/range and dynamic
/// delegates are read by the Battle adapter only after these pass.
pub(crate) fn field_masks_allow(
    condition: &ExtraBuildParameters,
    tile_buildable: i32,
    tile_advanced: i32,
    tile_types: u32,
    spawn_manually: bool,
) -> bool {
    let mask = if spawn_manually && condition.check_manually {
        condition.manually_type
    } else {
        condition.buildable_type
    };
    let ignore_type = condition.ignore_tile_types as u32 & tile_types != 0;
    (ignore_type || tile_buildable & mask != 0)
        && condition.advanced_mask & tile_advanced == tile_advanced
}

impl<S: Sink> Battle<S> {
    /// Publishes the same field already consumed by Conveyor and tile nodes.
    pub(crate) fn initialize_native_card_placement(&mut self, data: &crate::data::GameData) -> Result<(), String> {
        self.controller.tile_type_masks = self.level.tiles.iter()
            .map(|tile| source_tile_types(&tile.key).map(Some)).collect::<Result<_, _>>()?;
        for ti in 0..self.cards.len() {
            // Ordinary/level Card data starts with tokenOrHostUniqueId=0.
            // Actual host assignment updates this cell through the setter.
            self.environments.native_card_placement.host_cards.insert(ti, None);
        }
        let mut ids = std::collections::BTreeSet::new();
        for template in &self.ops {
            for id in assets()["mode_range_ids"][&template.char_id].as_array().into_iter().flatten() {
                ids.insert(id.as_str().ok_or("UnitMode ConstBoxRange source id missing")?.to_string());
            }
            if let Some(prefab) = template.skill.as_ref().and_then(|s| s.prefab_id.as_deref()) {
                for (_, drawable) in assets()["skill_display_sources"][prefab]["drawables"].as_object().into_iter().flatten() {
                    for range in drawable["ranges"].as_array().into_iter().flatten() {
                        if range["class"] == "ConstBoxRange" {
                            ids.insert(range["fields"]["_rangeId"].as_str().ok_or("Skill ConstBoxRange source id missing")?.to_string());
                        }
                    }
                }
            }
        }
        for id in ids {
            if !self.range_grids.contains_key(&id) {
                let grids = data.range_grids(&id).ok_or_else(|| format!("ConstBoxRange {id}: original range_table row absent"))?;
                self.range_grids.insert(id, grids);
            }
        }
        Ok(())
    }
    pub(crate) fn native_card_host_assigned(&mut self, ti: usize, host: Option<usize>) -> Result<(), String> {
        self.cards.get(ti).ok_or("Card tokenOrHostUniqueId target absent")?;
        if let Some(host) = host { self.cards.get(host).ok_or("Card tokenOrHostUniqueId host absent")?; }
        self.environments.native_card_placement.host_cards.insert(ti, host);
        Ok(())
    }
    pub(crate) fn set_native_card_extra_checker(
        &mut self, ti: usize, id: u64, mask: i32, checker: ExtraChecker,
    ) -> Result<(), String> {
        if !self.native_card_misc_live_ids(ti)?.contains(&id) {
            return Err("CardBuff.SetExtraCardBuildableChecker identity is not live".into());
        }
        self.environments.native_card_placement.checkers.insert((ti, id), (mask, checker));
        Ok(())
    }
    fn native_placement_condition(&self, ti: usize) -> Result<Condition, String> {
        let template = self.ops.get(ti).ok_or("Card placement template absent")?;
        let key = &template.char_id;
        let mut condition = if let Some(profile) = self.custom_profiles.operator(key) {
            profile.placement_condition()
        } else {
            // Snapshot starts with the native Character constructor and applies
            // actual serialized TypeTree fields; constructor-retained members
            // carry separate evidence in the extraction receipt.
            let raw = assets()["conditions"].get(key)
                .ok_or_else(|| format!("{key}: original Character._buildCondition asset absent"))?;
            Condition::read(raw)?
        };
        condition.extra.combine(self.native_card_misc(ti)?.extra_build);
        // Existing authored DeckMiscTalent projections are additional bits
        // in this same condition, not changes to the Character profession.
        for plan in &template.equipment_talent_hosts {
            if let crate::equipment_talent_hosts::Kind::DeckMisc(m) = &plan.kind {
                condition.extra.buildable_type |= m.buildable as i32;
                condition.extra.advanced_mask |= m.advanced as i32;
            }
        }
        Ok(condition)
    }
    fn native_placement_character(&self, index: usize) -> Result<Option<Uid>, String> {
        let Some(uid) = self.op_at_cell.get(index).copied().flatten() else { return Ok(None); };
        if !self.unit_unity_nonnull(uid)? { return Ok(None); }
        Ok(Some(uid))
    }
    fn native_tile_has_walk_enemy(&self, index: usize) -> Result<bool, String> {
        // Original Tile.m_enemies membership, not arbitrary path positions.
        for &uid in self.environments.entities.on_tile.get(&index).into_iter().flatten() {
            if self.world.enemy.get(uid as usize).is_some_and(Option::is_some)
                && self.unit_unity_nonnull(uid)? && self.changeable_motion_mode(uid) == 0
            { return Ok(true); }
        }
        Ok(false)
    }
    fn native_placement_host(&self, ti: usize) -> Result<Option<Uid>, String> {
        let host = self.environments.native_card_placement.host_cards.get(&ti)
            .ok_or("Card data tokenOrHostUniqueId producer absent")?;
        let Some(host) = host else { return Ok(None); };
        // GetFirstCharacterByUidb10b40 iterates UnitManager.characters
        // (the ALLY side bucket), then casts each entry to Character.
        for &uid in &self.world.ally_units {
            if self.unit_unity_nonnull(uid)? && self.world.unit_meta[uid as usize].actual_character
                && self.world.op[uid as usize].as_ref().is_some_and(|o| o.template as usize == *host)
            { return Ok(Some(uid)); }
        }
        Ok(None)
    }
    fn native_placement_in_owner_range(&self, owner: Uid, index: usize) -> Result<bool, String> {
        if !self.unit_unity_nonnull(owner)? { return Ok(false); }
        self.native_character_display_contains(owner, index)
    }
    fn native_dynamic_buildable(
        &self, ti: usize, index: usize, mask: i32, spawn_manually: bool,
    ) -> Result<bool, String> {
        // b2ecd0 examines the first set bit among bit0/bit1 only. Bits above
        // these two have no branch in this client's original method.
        let selected = if mask & 1 != 0 { 1 } else if mask & 2 != 0 { 2 } else { return Ok(true); };
        if selected == 1 {
            // ExtraBuildConditionUtil.cctor60a8c0 installs exactly this node.
            let character = self.native_placement_character(index)?;
            let tagged = character.is_some_and(|uid| self.buffs.contains_enabled(
                uid, assets()["mlyss_buff_key"].as_str().expect("source literal"), None));
            if if spawn_manually { !tagged } else { tagged } { return Ok(false); }
        }
        let live = self.native_card_misc_live_ids(ti)?;
        let mut result = true;
        for id in live {
            if let Some(&(checker_mask, checker)) = self.environments.native_card_placement.checkers.get(&(ti, id)) {
                if checker_mask & selected == 0 { continue; }
                // Native Card.CheckExtraBuildableCondiFromCardBuff ANDs all
                // matching delegates; it does not short-circuit their reads.
                let pass = match checker {
                    ExtraChecker::OwnerRange { owner } => {
                        self.unit_unity_nonnull(owner)? && self.world.alive[owner as usize]
                            && self.native_placement_in_owner_range(owner, index)?
                    }
                };
                result &= pass;
            }
        }
        Ok(result)
    }
    /// Shared nine-field placement consumer. Other original Card readiness,
    /// overlap, rune and route gates remain in their existing shared callers.
    pub(crate) fn check_native_card_placement(
        &self, ti: usize, cell: Cell, _direction: Direction, spawn_manually: bool,
    ) -> Result<bool, String> {
        let tile = self.level.tile(cell).ok_or("Card placement Tile absent")?;
        let index = (cell.row * self.level.width + cell.col) as usize;
        let condition = self.native_placement_condition(ti)?;
        let types = self.controller.tile_type_masks.get(index).copied().flatten()
            .ok_or("Tile.get_TileTypesMask original producer absent")?;
        let options = crate::tile_options::current(tile)?;
        if !field_masks_allow(&condition.extra, options.buildable, options.advanced, types, spawn_manually) {
            return Ok(false);
        }
        if !crate::level_globals::player_side_belongs(0, tile.player_side_mask as u8) { return Ok(false); }
        if condition.extra.exclude_no_target && self.native_placement_character(index)?.is_none() { return Ok(false); }
        if condition.extra.exclude_walk_enemy && self.native_tile_has_walk_enemy(index)? {
            if !condition.extra.allow_walk_enemy_in_host_range { return Ok(false); }
            let Some(host) = self.native_placement_host(ti)? else { return Ok(false); };
            if !self.native_placement_in_owner_range(host, index)? { return Ok(false); }
        }
        if !condition.tile_key.is_empty() && condition.tile_key != tile.key { return Ok(false); }
        self.native_dynamic_buildable(ti, index, condition.extra.dynamic_mask, spawn_manually)
    }
}
