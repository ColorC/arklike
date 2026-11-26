//! DynamicBuffTile / DynamicBuffTileFixed 的离线计划编译器。
//! Modes bind through the normal map compiler and BuffStore lifecycle.

use crate::data::Tile;
use crate::tiles::{TileAsset, TilePlan};

#[derive(Clone, Debug)]
pub struct DynamicPlan {
    pub mode: i32,
    pub initial_mode: i32,
    pub fixed: bool,
    pub apply_enemy_on_switch: bool,
    pub modes: Vec<TilePlan>,
}

impl DynamicPlan {
    fn checked_index(&self, mode: i32) -> Result<usize, String> {
        let index = usize::try_from(mode)
            .ok()
            .filter(|&index| index < self.modes.len());
        index.ok_or_else(|| {
            format!(
                "unsupported dynamic mode {mode}: mode count {}",
                self.modes.len()
            )
        })
    }

    pub fn mode_plan(&self) -> Result<&TilePlan, String> {
        Ok(&self.modes[self.checked_index(self.mode)?])
    }

    /// 只更新计划索引；调用者须随后按原 SwitchMode 顺序执行生命周期。
    /// 不表示 buff、视觉或 OnSwitchMode 已执行。
    pub fn set_mode(&mut self, next: i32) -> Result<bool, String> {
        self.checked_index(next)?;
        if self.mode == next {
            return Ok(false);
        }
        self.mode = next;
        Ok(true)
    }
}

pub fn compile(tile: &Tile, asset: &TileAsset) -> Result<DynamicPlan, String> {
    let fixed = match asset.class.as_str() {
        "DynamicBuffTile" | "ReedTile" => false,
        "DynamicBuffTileFixed" => true,
        other => return Err(format!("unsupported dynamic tile class {other}")),
    };
    // [STUB ReedTile] The authored extinguished/burning modes use the same
    // ordinary mode Buff lifecycle. The other two components are geometry
    // and a game-over content log, not a second mode controller.
    let reed = asset.class=="ReedTile" && asset.classes.iter().all(|c|
        matches!(c.as_str(),"ReedTile"|"ConstBoxRange"|"RunActionsForTile"));
    if !reed && (asset.classes.len() != 1 || asset.classes[0] != asset.class) {
        return Err("unsupported dynamic tile: requires exactly one matching component".into());
    }
    if asset.map_layer != 0 {
        return Err(format!(
            "unsupported dynamic tile map_layer {}",
            asset.map_layer
        ));
    }

    // Init ：取关卡 Tile.blackboard 的 dynamic，缺省 0。
    // prefab default_mode 不覆盖关卡输入。取 int 时沿用 Blackboard 的 FP floor；越界不饱和成合法 mode。
    let mode = match tile
        .blackboard
        .iter()
        .find(|entry| entry.0.eq_ignore_ascii_case("dynamic"))
    {
        None => 0,
        Some((_, value, text)) => {
            let integer = value.floor();
            if text.is_some()
                || !value.is_finite()
                || value.fract()!=0.0
                || integer < f64::from(i32::MIN)
                || integer > f64::from(i32::MAX)
            {
                return Err(format!(
                    "unsupported dynamic initial mode: numeric int required ({value:?}, {text:?})"
                ));
            }
            integer as i32
        }
    };

    let mut modes = Vec::with_capacity(asset.dynamic_buffs.len());
    for (index, raw) in asset.dynamic_buffs.iter().enumerate() {
        let object = raw
            .as_object()
            .ok_or_else(|| format!("unsupported dynamic mode {index}: object required"))?;
        let buffs = object
            .get("buffs")
            .and_then(|value| value.as_array())
            .ok_or_else(|| format!("unsupported dynamic mode {index}: buffs array required"))?;
        let effects = object
            .get("effects")
            .and_then(|value| value.as_array())
            .ok_or_else(|| format!("unsupported dynamic mode {index}: effects array required"))?;
        // _UpdateEffects consumes visual effect keys; they are retained in
        // the source catalog. They do not replace tile battle-state logic.
        let _visual_effects = effects;
        let mut mode_asset = asset.clone();
        mode_asset.buffs = buffs.clone();
        // traceBuffUids 直接 return 1；CharLeave
        // 无条件清动态 UID。不可继承 base 的 clear_on_leave=false。
        mode_asset.clear_on_leave = true;
        // bind 自行按 target side 分别编译 ally/enemy owner 上下文。
        // 每个 mode 都必须成功，不以初始空 mode 跳过其他模式的拒绝。
        let mut plan = crate::tiles::bind(tile, &mode_asset)
            .map_err(|error| format!("unsupported dynamic mode {index}: {error}"))?;
        plan.clear_on_leave = true;
        // 不引用尚未加入的 TilePlan.dynamic；bind 构造时须使其保持 None。
        modes.push(plan);
    }
    let plan = DynamicPlan {
        mode,
        initial_mode: mode,
        fixed,
        apply_enemy_on_switch: asset.apply_enemy_on_switch,
        modes,
    };
    plan.mode_plan()?;
    Ok(plan)
}
