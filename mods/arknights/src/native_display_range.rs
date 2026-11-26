//! PC91 Character/Unit/BasicSkill virtual rangeToShow getters.
//! This is the single primary IDrawableRange getter, not Act41's
//! GetRangeOfMode primary-plus-extra display union.
use crate::{battle::Battle, event::Sink, world::Uid};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Drawable {
    Mode(u8),
    Skill { prefab: String, reference: String },
}

fn data() -> &'static Value { crate::native_card_placement::assets() }
fn flag(v: &Value, name: &str) -> Result<bool, String> {
    match (v[name].as_bool(), v[name].as_i64()) {
        (Some(v), _) => Ok(v), (_, Some(0)) => Ok(false), (_, Some(1)) => Ok(true),
        _ => Err(format!("rangeToShow original {name} bool absent")),
    }
}
fn reference(v: &Value) -> Result<Option<String>, String> {
    if v.is_null() { return Ok(None); }
    v["$ref"].as_str().map(|s| Some(s.into())).ok_or("rangeToShow source reference absent".into())
}

impl<S: Sink> Battle<S> {
    fn native_skill_ability_drawable(
        &self, prefab: &str, ability: &str, depth: usize,
    ) -> Result<Option<Drawable>, String> {
        if depth > 64 { return Err("Ability.rangeToShow cyclic wrapped ability source".into()); }
        let source = &data()["skill_display_sources"][prefab];
        let row = source["abilities"].get(ability)
            .ok_or_else(|| format!("{prefab}: original ability {ability} source absent"))?;
        match row["getter_owner"].as_str().ok_or("Ability rangeToShow virtual identity absent")? {
            "ActiveAbilityWrapper" | "AnimatedAbilityWrapper" => {
                let wrapped = row["wrapped"].as_array().ok_or("wrappedAbilities original array is null")?;
                for child in wrapped {
                    let child = reference(child)?.ok_or("wrappedAbilities original element is null")?;
                    if let Some(drawable) = self.native_skill_ability_drawable(prefab, &child, depth + 1)? {
                        return Ok(Some(drawable));
                    }
                }
            }
            "Ability" | "AuraAbility" | "ProjectileAuraAbility" => {},
            name => return Err(format!("{prefab}: unknown Ability.rangeToShow virtual identity {name}")),
        }
        if let Some(drawable) = self.native_skill_ref(prefab, &row["selector"])? { return Ok(Some(drawable)); }
        if matches!(row["getter_owner"].as_str(), Some("AuraAbility" | "ProjectileAuraAbility")) {
            if let Some(range) = row["fallback_ranges"].as_array().and_then(|a| a.first()) {
                return Ok(Some(Drawable::Skill { prefab: prefab.into(), reference: range.as_str()
                    .ok_or("AuraAbility original Range identity absent")?.into() }));
            }
        }
        Ok(None)
    }
    fn native_mode_drawable(&self, owner: Uid, mode: u8) -> Result<Option<Drawable>, String> {
        let op = self.world.op.get(owner as usize).and_then(Option::as_ref)
            .ok_or("Unit.rangeToShow Character data absent")?;
        let template = self.ops.get(op.template as usize).ok_or("Unit.rangeToShow Character template absent")?;
        let rows = data()["mode_display"][&template.char_id].as_array()
            .ok_or_else(|| format!("{}: UnitMode primary drawable asset absent", template.char_id))?;
        let row = rows.get(mode as usize).ok_or("UnitMode rangeToShow index outside source array")?;
        match row["primary_present"].as_bool() {
            Some(true) => Ok(Some(Drawable::Mode(mode))),
            Some(false) => Ok(None),
            None => Err("UnitMode primary drawable pointer source absent".into()),
        }
    }
    fn native_unit_drawable(&self, owner: Uid) -> Result<Option<Drawable>, String> {
        let state = self.world.comp.get(owner as usize).and_then(Option::as_ref)
            .ok_or("Unit.rangeToShow current/default mode producer absent")?;
        if !state.mode_known { return Err("Unit.rangeToShow current mode unknown".into()); }
        let mode = if state.mode_present { state.mode } else {
            state.default_mode.ok_or("Unit.rangeToShow default mode source absent")?
        };
        self.native_mode_drawable(owner, mode)
    }
    fn native_skill_ref(&self, prefab: &str, value: &Value) -> Result<Option<Drawable>, String> {
        Ok(reference(value)?.map(|reference| Drawable::Skill { prefab: prefab.into(), reference }))
    }
    fn native_basic_skill_drawable(
        &self, owner: Uid, prefab: &str, source: &Value, force: bool,
    ) -> Result<Option<Drawable>, String> {
        let op = self.world.op[owner as usize].as_ref().ok_or("BasicSkill owner Character data absent")?;
        let skill = self.ops[op.template as usize].skill.as_ref().ok_or("BasicSkill SkillData absent")?;
        if !force && skill.range_id.is_none() { return Ok(None); }
        let abilities = source["ability_refs"].as_array().ok_or("BasicSkill generated ability identities absent")?;
        // BasicSkill.m_ability is the Ability on the skill root; its getter
        // returns that exact ability's selector. No group-child guessing.
        if let Some(ability) = abilities.first() {
            if let Some(drawable) = self.native_skill_ability_drawable(prefab,
                ability.as_str().ok_or("BasicSkill m_ability identity absent")?, 0)? { return Ok(Some(drawable)); }
        }
        let mode = source["fields"]["_rangeIdModeIndex"].as_i64().ok_or("BasicSkill rangeIdModeIndex source absent")?;
        if mode >= 0 {
            return self.native_mode_drawable(owner, u8::try_from(mode).map_err(|_| "BasicSkill mode index outside u8")?);
        }
        let state = self.world.comp[owner as usize].as_ref().ok_or("BasicSkill default mode producer absent")?;
        self.native_mode_drawable(owner, state.default_mode.ok_or("BasicSkill default mode source absent")?)
    }
    fn native_cast_skill_drawable(
        &self, owner: Uid, prefab: &str, source: &Value, cast: bool,
    ) -> Result<Option<Drawable>, String> {
        let f = &source["fields"];
        if cast && flag(f, "_hideRangeToShow")? { return Ok(None); }
        let force = if cast { flag(f, "_forceToShowRange")? } else { false };
        let base = if cast { flag(f, "_forceUseBaseShowRange")? } else { false };
        if !base {
            if cast {
                if let Some(drawable) = self.native_skill_ref(prefab, &f["_rangeToShow"])? { return Ok(Some(drawable)); }
            }
            let op = self.world.op[owner as usize].as_ref().ok_or("Skill range owner absent")?;
            let skill = self.ops[op.template as usize].skill.as_ref().ok_or("Skill range data absent")?;
            if !force && skill.range_id.is_none() { return Ok(None); }
            if let Some(drawable) = self.native_skill_ref(prefab, &f["_trigger"])? { return Ok(Some(drawable)); }
        }
        self.native_basic_skill_drawable(owner, prefab, source, force)
    }
    /// Character.get_rangeToShowab1a60: Unit first, skill only if null.
    pub(crate) fn native_character_drawable(&self, owner: Uid) -> Result<Option<Drawable>, String> {
        if let Some(drawable) = self.native_unit_drawable(owner)? { return Ok(Some(drawable)); }
        let op = self.world.op[owner as usize].as_ref().ok_or("Character range owner absent")?;
        let Some(skill) = self.ops[op.template as usize].skill.as_ref() else { return Ok(None); };
        let prefab = skill.prefab_id.as_deref().ok_or("Character range SkillData.prefabKey absent")?;
        let source = data()["skill_display_sources"].get(prefab)
            .ok_or_else(|| format!("{prefab}: BasicSkill serialized drawable asset absent"))?;
        match source["getter_owner"].as_str().ok_or("BasicSkill virtual getter identity absent")? {
            "BasicSkill" => self.native_basic_skill_drawable(owner, prefab, source, false),
            "NextAttackOrCombatSkill" => self.native_cast_skill_drawable(owner, prefab, source, false),
            "ReplacementSkill" => {
                if let Some(drawable) = self.native_skill_ref(prefab, &source["fields"]["_rangeToShow"])? { return Ok(Some(drawable)); }
                self.native_cast_skill_drawable(owner, prefab, source, false)
            }
            "CastSkill" => self.native_cast_skill_drawable(owner, prefab, source, true),
            "RetriggerableCastSkillWithCost" => {
                let original = self.native_cast_skill_drawable(owner, prefab, source, true)?;
                if original.is_none() { return Ok(None); }
                let affecting = self.skill_state(owner).ok_or("BasicSkill.isAffecting state producer absent")?.active.is_some();
                if affecting && flag(&source["fields"], "_showRetriggerAbilityRange")? {
                    if let Some(ability) = reference(&source["fields"]["_retriggerAbility"])? {
                        // Base Ability/AbilitySequenceGroup returns its own
                        // _selector, including null; never the active child.
                        return self.native_skill_ability_drawable(prefab, &ability, 0);
                    }
                }
                Ok(original)
            }
            name => Err(format!("{prefab}: unknown native rangeToShow getter {name}")),
        }
    }
    fn native_drawable_contains(&self, owner: Uid, index: usize, drawable: &Drawable) -> Result<bool, String> {
        match drawable {
            Drawable::Mode(mode) => Ok(self.native_sight_tiles_of_mode(owner, *mode)?.contains(&index)),
            Drawable::Skill { prefab, reference } => {
                let source = &data()["skill_display_sources"][prefab];
                let mut row = source["drawables"].get(reference)
                    .ok_or_else(|| format!("{prefab}: drawable {reference} source absent"))?;
                if row["class"] == "SelectorTrigger" {
                    let selector = row["selectors"].as_array().and_then(|a| a.first())
                        .ok_or("SelectorTrigger.CheckTargetIn original m_selector is null")?;
                    row = source["drawables"].get(selector.as_str().ok_or("SelectorTrigger selector identity missing")?)
                        .ok_or("SelectorTrigger selector source absent")?;
                }
                if row["class"] == "EmptyRangeSelector" { return Ok(false); }
                let range = row["ranges"].as_array().and_then(|a| a.first())
                    .ok_or("RangeSelector.CheckTargetIn original m_range is null")?;
                let cell = CellOf::at(self, index)?;
                match range["class"].as_str().ok_or("drawable Range class source absent")? {
                    "GlobalRange" => Ok(true), "EmptyRange" => Ok(false),
                    "AutoLoadBoxRange" => {
                        let grids = self.current_base_range(owner).ok_or("AutoLoadBoxRange current range producer absent")?;
                        Ok(self.fixed_grid_contains_cell(owner, &grids, cell))
                    }
                    "ConstBoxRange" => {
                        let id = range["fields"]["_rangeId"].as_str().ok_or("ConstBoxRange rangeId source absent")?;
                        let grids = self.range_grids.get(id).ok_or_else(|| format!("ConstBoxRange {id}: range_table asset absent"))?;
                        Ok(self.fixed_grid_contains_cell(owner, grids, cell))
                    }
                    class => {
                        let path = range["path"].as_str().ok_or("drawable Range object path absent")?;
                        let position = self.world.pos[owner as usize];
                        let point = crate::route::centre(cell);
                        if let Some(area) = crate::range_area::box_area(path) {
                            return area.contains((position.0.to_f64(), position.1.to_f64()),
                                crate::range_area::Area::body_rotation_deg(self.world.native_facing[owner as usize].body_direction),
                                (point.0.to_f64(), point.1.to_f64())).map_err(|e| e.to_string());
                        }
                        Err(format!("{prefab}: {class} {path} native drawable shape asset/state absent"))
                    }
                }
            }
        }
    }
    pub(crate) fn native_character_display_contains(&self, owner: Uid, index: usize) -> Result<bool, String> {
        self.level.tiles.get(index).ok_or("rangeToShow target Tile absent")?;
        let Some(drawable) = self.native_character_drawable(owner)? else { return Ok(false); };
        self.native_drawable_contains(owner, index, &drawable)
    }
}

struct CellOf;
impl CellOf {
    fn at<S: Sink>(battle: &Battle<S>, index: usize) -> Result<crate::data::Cell, String> {
        battle.level.tiles.get(index).ok_or("drawable target Tile absent")?;
        let width = usize::try_from(battle.level.width).map_err(|_| "drawable Map width invalid")?;
        if width == 0 { return Err("drawable Map width is zero".into()); }
        Ok(crate::data::Cell { row: (index / width) as i32, col: (index % width) as i32 })
    }
}
