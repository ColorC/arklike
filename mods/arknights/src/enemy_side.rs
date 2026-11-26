//! Native Enemy side producer, independent from its CLR class and summoner.
//! Only the current81 leaf in enemy_native_sides.json is newly certified.
use std::sync::OnceLock;
use serde_json::Value;
use crate::event::Side;

impl<S: crate::event::Sink> crate::battle::Battle<S> {
    pub(crate) fn enemy_host(&self, uid: crate::world::Uid) -> bool {
        let u = uid as usize;
        {
            self.world.enemy[u].is_some()
        }
    }

    pub(crate) fn character_host(&self, uid: crate::world::Uid) -> bool {
        let u = uid as usize;
        {
            self.world.op[u].is_some()
        }
    }

    /// Relative TargetOptions side conversion, gated with the registry
        pub(crate) fn target_side_matches(&self, owner: crate::world::Uid, target: crate::world::Uid, relative: i64) -> bool {
        // C3 (side_any.rs): a flagged owner's opposite-side test takes both
        // sides (relative 3, TargetOptions ignoreTargetSide) minus itself.
        if relative == 2 && self.side_any_of(owner) {
            return owner != target && self.world.side[target as usize].mask() & !self.world.side[owner as usize].target_mask(3) == 0;
        }
        let source = self.world.side[owner as usize];
        let target = self.world.side[target as usize];
        {
            target.mask() & !source.target_mask(relative) == 0
        }
    }

    /// Enemies an ally-sourced effect may hit: `live_enemies` holds neutral
    /// enemy-class units too (enemy_3003_alymot `_sideTypeIndex` 2 -> mask 4,
    /// "友好单位" that enemies attack). Texts of our operators' effects say
    /// "敌人" and the native nodes gate on IfTargetSide ENEMY, so literal
    /// ally hosts read this list instead of `live_enemies`.
    pub(crate) fn live_hostiles(&self) -> Vec<crate::world::Uid> {
        self.live_enemies.iter().copied().filter(|&t| self.world.side[t as usize] != Side::Neutral).collect()
    }
}

/// Review round 1: the Enemy unit component's serialized `_sideTypeIndex` /
/// `_blockVolume` of every bindings enemy prefab
/// (`data/enemy_unit_fields.json`, tools/extract_enemy_unit_fields.py).
fn unit_fields() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(crate::rule_data_str!("enemy_unit_fields.json")).expect("enemy unit fields schema"))
}

/// Classes overriding `get_sideTypeIndex` (vslot 221): ArkDexEnemy
/// , TeamSideEnemy, TeamSideEnemyGiantBoss.
/// Their bodies are not read here.
const SIDE_OVERRIDES: &[&str] = &["ArkDexEnemy", "TeamSideEnemy", "TeamSideEnemyGiantBoss"];

/// Enemy.get_blockVolume (non-virtual): `_blockVolume` (+0x328)
/// + `m_blockVolumeAddition` (+0x4a8). The addition starts at 0; its
/// writer (set_blockVolumeAddition, node AddEnemyBlockVolume
/// ) is not an M1 producer, so the volume is the serialized
/// field. The blocker check stays `free < volume` (movement.rs; BlockManager
/// .CheckBlockVolumeNotExceeded body missing), so a `_blockVolume`
/// of 0 (21 prefabs) is blocked without using any block count
/// 假设：. None: the prefab is not in the leaf.
pub(crate) fn native_is_giant(prefab:&str)->Result<bool,String>{let prefab = crate::prefab::base_key(prefab); 
    let class=unit_fields()["assets"].get(prefab).and_then(|a|a["class"].as_str()).ok_or_else(||format!("{prefab}: native Enemy class missing"))?;
    Ok(matches!(class,"EnemyGiantBoss"|"TeamSideEnemyGiantBoss"))
}
pub(crate) fn native_block_volume(prefab: &str) -> Option<i64> {
    let prefab = crate::prefab::base_key(prefab); 
    unit_fields()["assets"].get(prefab)?["_blockVolume"].as_i64()
}

/// Enemy.get_sideTypeIndex -> IndexConvertToBinaryMask ->
/// BObject.PreInit. The device leaf (enemy_native_sides.json,
/// rule-spec) first, then the bindings leaf (review round 1: every bindings
/// enemy prefab). Ok(None): the prefab is in neither leaf, or its class
/// overrides the getter -- the caller keeps the side-2 adapter and refuses
/// [STUB ].
/// The side a spawning enemy takes, including the classes that override
/// `get_sideTypeIndex` (vslot 221), read from their bodies (PC rule-spec):
/// - TeamSideEnemy.get_sideTypeIndex b035f0 / TeamSideEnemyGiantBoss
///   .get_sideTypeIndex b021f0 return `m_teamSide`, which `_SetSideData`
///   (b02ce0 / b01ff0, called from Init b022b0) writes from
///   `Enemy.options.unharmful`: 0 (ally mask 1) when unharmful, else 1
///   (enemy mask 2);
/// - ArkDexEnemy.get_sideTypeIndex a83810 returns the constant 1 (enemy).
/// `unharmful` is the spawn's own option (scheduler action
/// `isUnharmfulAndAlwaysCountAsKilled`, or a runtime spawn's option).
pub(crate) fn native_enemy_side_for_spawn(prefab: &str, unharmful: bool) -> Result<Option<Side>, String> {
    let prefab = crate::prefab::base_key(prefab); 
    match unit_fields()["assets"].get(prefab).and_then(|a| a["class"].as_str()) {
        Some("TeamSideEnemy" | "TeamSideEnemyGiantBoss") => Ok(Some(if unharmful { Side::Ally } else { Side::Enemy })),
        Some("ArkDexEnemy") => Ok(Some(Side::Enemy)),
        _ => native_enemy_side(prefab),
    }
}

pub(crate) fn native_enemy_side(prefab: &str) -> Result<Option<Side>, String> {
    let prefab = crate::prefab::base_key(prefab); 
    static DATA: OnceLock<Value> = OnceLock::new();
    let data = DATA.get_or_init(|| serde_json::from_str(crate::rule_data_str!("enemy_native_sides.json")).expect("native Enemy side asset schema"));
    let asset = match data["assets"].get(prefab) {
        Some(a) => {
            if a["class"].as_str() != Some("Enemy") {
                return Err(format!("Enemy side producer: {prefab} is not an original Enemy asset"));
            }
            a
        }
        None => match unit_fields()["assets"].get(prefab) {
            Some(a) if !a["class"].as_str().is_some_and(|c| SIDE_OVERRIDES.contains(&c)) => a,
            _ => return Ok(None),
        },
    };
    let index = asset["_sideTypeIndex"].as_u64().ok_or_else(||format!("Enemy side producer: {prefab} missing _sideTypeIndex"))?;
    let side = match 1u32.wrapping_shl((index & 31) as u32) {
        1 => Side::Ally, 2 => Side::Enemy, 4 => Side::Neutral,
        mask => return Err(format!("Enemy side producer: unsupported native mask {mask} for {prefab}")),
    };
    Ok(Some(side))
}
