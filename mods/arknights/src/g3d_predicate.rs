//! shared enemy / root-tile predicates (rule-spec).
//!
//! The node interpreter resolves the requested ActionTargetType first. These
//! methods preserve the original cast/null branches, and report missing host
//! state instead of making a predicate succeed with a fabricated value.
use crate::battle::Battle;
use crate::event::Sink;
use crate::world::Uid;

/// TileData.HeightType names present in the source resource node fields.
/// Values match the native enum and the raw level `heightType` field.
pub(crate) fn height_from_name(name: &str) -> Option<i64> {
    match name {
        "LOWLAND" => Some(0),
        "HIGHLAND" => Some(1),
        _ => None,
    }
}

impl<S: Sink> Battle<S> {
    /// Nodes.IfEnemyIsMovingBySelf.Execute ->
    /// Enemy.get_isMovingBySelf: !disappeared && MOVE &&
    /// !Blackboard.isHanging. No displacement, speed or alive heuristic.
    pub(crate) fn g3d_enemy_moves_by_self(&self, target: Option<Uid>) -> Result<bool, String> {
        let Some(uid) = target else { return Ok(false) };
        let u = uid as usize;
        let enemy = self.world.enemy.get(u).ok_or("IfEnemyIsMovingBySelf target is not allocated")?;
        if enemy.is_none() { return Ok(false); }
        if self.world.disappeared[u] { return Ok(false); }
        if !self.sm_enabled(uid) {
            return Err("IfEnemyIsMovingBySelf native enemy state machine is unavailable".into());
        }
        let sm = &self.world.esm[u];
        if sm.state != crate::enemy_sm::MOVE { return Ok(false); }
        {}
        Ok(self.enemy_is_moving_by_self(uid))
    }

    /// Nodes.CheckHeightTypeOfCharacterRootTile.Execute.
    /// Character.get_rootTile returns m_rootTile; M1's deploy /
    /// predefined host records that tile as OperatorComp.tile. Token derives
    /// Character and Trap derives Token, so their root tiles are included.
    pub(crate) fn g3d_character_root_height(&self, target: Option<Uid>, wanted: i64, unset: bool) -> Result<bool, String> {
        let Some(uid) = target else { return Ok(false) };
        let op = self.world.op.get(uid as usize).ok_or("CheckHeightTypeOfCharacterRootTile target is not allocated")?;
        let Some(op) = op else { return Ok(false) };
        let tile = self.level.tile(op.tile).ok_or("CheckHeightTypeOfCharacterRootTile Character.rootTile is unavailable")?;
        Ok((tile.height_type == wanted) != unset)
    }

    /// Nodes.CheckEnemyId.Execute, static _filterIds branch.
    /// Enemy._AssignData writes LevelData.EnemyData.key@0x20 to
    /// Entity.id@0x148 (getter ). Prefab identity is independent.
    pub(crate) fn g3d_enemy_id(&self, target: Option<Uid>, ids: &[String], unset: bool) -> Result<bool, String> {
        let Some(uid) = target else { return Ok(false) };
        let enemy = self.world.enemy.get(uid as usize).ok_or("CheckEnemyId target is not allocated")?;
        let Some(enemy) = enemy else { return Ok(false) };
        let template = self.level.enemies.get(enemy.template as usize).ok_or("CheckEnemyId enemy data key is unavailable")?;
        Ok(ids.iter().any(|id| id == &template.key) != unset)
    }
}
