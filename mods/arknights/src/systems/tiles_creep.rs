//! Current81 CreepTile mechanical trigger/switch subset.
//! 假设： Direction/effect weighted visual pick has no RNG Host yet.
//! This two-level subset leaves the visual draw unresolved, behind bit64.
use crate::attributes::Attr;
use crate::battle::Battle;
use crate::data::Cell;
use crate::event::Sink;

impl<S: Sink> Battle<S> {
    /// Whether a neighbour changed mode; NOT the native Tile.Trigger bool.
    /// External trigger producers call this; no automatic tick or recursion.
    pub(crate) fn creep_tile_on_trigger(&mut self, cell: Cell) -> Result<bool, String> {
        if cell.row < 0
            || cell.col < 0
            || cell.row >= self.level.height
            || cell.col >= self.level.width
        {
            return Err("CreepTile trigger: source cell outside map".into());
        }
        let index = (cell.row * self.level.width + cell.col) as usize;
        let plan = self
            .tile_plans
            .get(index)
            .and_then(Option::as_ref)
            .ok_or_else(|| "CreepTile trigger: source plan missing".to_string())?;
        let source = plan
            .creep
            .as_ref()
            .ok_or_else(|| "CreepTile trigger: Creep plan not installed".to_string())?
            .clone();
        let d = plan
            .dynamic
            .as_ref()
            .ok_or_else(|| "CreepTile trigger: source Dynamic plan missing".to_string())?;
        d.mode_plan()?;
        // _CheckTriggerable: mode, live GetCharacter, stop options,
        // RuneBlock current getter, then native FP approximate cooldown.
        if d.mode != source.creep_mode {
            return Ok(false);
        }
        let resident = self.op_at_cell[index].filter(|&u| self.world.alive[u as usize]);
        if let Some(uid) = resident {
            if self.tile_plan_accepts(&source.stop, uid) {
                match source.rune_min_block {
                    None => return Ok(false),
                    Some(n) => {
                        // Stats has no block_cnt cache. Entity.get_blockCnt
                        //  -> GetValueRoundToInt(5); use the existing
                        // current81 raw-Q32 ties-even helper, never floor.
                        let current = crate::g3f::round_fp_to_i32(
                            self.world.attrs[uid as usize].get(Attr::BlockCnt),
                        );
                        if current >= i64::from(n) {
                            return Ok(false);
                        }
                    }
                }
            }
        }
        let elapsed = self.play_time - source.started;
        // FP subtraction is wrapping; no float/seconds or frame conversion.
        let threshold = source
            .protect
            .raw()
            .wrapping_sub(crate::enemy_sm::IS_ZERO_RAW);
        if elapsed.raw() < threshold {
            return Ok(false);
        }

        let grids = self
            .range_grids
            .get(&source.range_id)
            .ok_or_else(|| format!("CreepTile range {}: grids not registered", source.range_id))?;
        // Registration owns rotation-symmetry validation. Preserve original
        // range order; never infer facing, sort, deduplicate, or flood-fill.
        let mut targets = Vec::with_capacity(grids.len());
        for &(dr, dc) in grids {
            let row = cell
                .row
                .checked_add(dr)
                .ok_or_else(|| "CreepTile range row overflow".to_string())?;
            let col = cell
                .col
                .checked_add(dc)
                .ok_or_else(|| "CreepTile range col overflow".to_string())?;
            if row >= 0 && col >= 0 && row < self.level.height && col < self.level.width {
                targets.push(Cell { row, col });
            }
        }
        let mut propagated = false;
        for target in targets {
            let i = (target.row * self.level.width + target.col) as usize;
            // _ValidateTile compares SOURCE _defaultMode. Re-read
            // immediately before each _TryCastOnTile switch.
            let Some(p) = self.tile_plans.get(i).and_then(Option::as_ref) else {
                continue;
            };
            if p.creep.is_none() {
                continue;
            }
            let target_d = p
                .dynamic
                .as_ref()
                .ok_or_else(|| "CreepTile target: Dynamic plan missing".to_string())?;
            target_d.mode_plan()?;
            if target_d.mode != source.default_mode {
                continue;
            }
            propagated |= self.switch_tile_mode(target, source.creep_mode)?;
        }
        Ok(propagated)
    }

    /// OnSwitchMode: host calls AFTER dynamic buffs are reapplied,
    /// only for an actual mode change. Non-creep mode retains prior started.
    pub(crate) fn creep_mode_switched(&mut self, index: usize, next: i32) {
        if let Some(c) = self
            .tile_plans
            .get_mut(index)
            .and_then(Option::as_mut)
            .and_then(|p| p.creep.as_mut())
        {
            if next == c.creep_mode {
                c.started = self.play_time;
            }
        }
    }
}
