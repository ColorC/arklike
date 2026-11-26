//! AbilityStandard's purpose-mask producer and OnAttached cache subchain.
//! Nonempty lists require actual IList and IDamageOrHealSourceNode Hosts.

#[derive(Clone, Debug, Default)]
pub struct State {
    /// Native +0x10c; unknown before its actual Check write.
    pub purpose_mask: Option<u32>,
    /// Native +0x108; written by OnAttached after Check returns.
    pub is_damage_or_heal: Option<bool>,
}

pub trait Host {
    type List: Copy;
    type Node: Copy;
    fn enter(&mut self, token: u32) -> Result<(), String>;
    fn event_actions(&mut self, event: u8) -> Result<Option<Self::List>, String>;
    fn projectile_actions(&mut self, event: u8, projectile: Option<usize>) -> Result<Option<Self::List>, String>;
    fn list_count(&mut self, list: Self::List) -> Result<i32, String>;
    /// IList.get_Item then isinst IDamageOrHealSourceNode. A known null or
    /// non-interface node is None; an unknown node/type must return Err.
    fn item_source_node(&mut self, list: Self::List, index: i32) -> Result<Option<Self::Node>, String>;
    /// IDamageOrHealSourceNode.get_purposeMask, interface slot0.
    fn node_purpose(&mut self, node: Self::Node) -> Result<u32, String>;
    fn virtual_purpose_mask(&mut self) -> Result<u32, String>;
    fn force_damage_or_heal(&mut self) -> Result<bool, String>;
}

/// ActionUtil.GeneratePurposeMask full1252B ARM316db04..316dfe8:
/// SafeCount once (Common/MethodSpec278303 @63ab7b8);
/// count<1 returns0, otherwise fixed count/index, isinst source node, OR.
/// The native specialized getter shortcuts and interface dispatch call the
/// same node property. Node behaviour remains a required fallible Host.
pub fn list_mask<H: Host>(list: Option<H::List>, h: &mut H) -> Result<u32, String> {
    h.enter(0x0601890c)?;
    // SafeCount's complete204B ARM63ab7b8..63ab884: null returns0
    // without calling ICollection.Count; non-null dispatches Count once.
    let count = match list { None => 0, Some(list) => h.list_count(list)? };
    if count < 1 { return Ok(0); }
    let list = list.ok_or("native purpose-list is null after positive SafeCount")?;
    let mut mask = 0;
    for index in 0..count {
        if let Some(node) = h.item_source_node(list, index)? {
            mask |= h.node_purpose(node)?;
        }
    }
    Ok(mask)
}

/// Standard.GeneratePurposeMask full216B ARM255d1f0..255d2c8:
/// +5f0 -> slot75 GetEventActions(4), helper, then +420 -> slot46
/// GetProjectileActions(0,null), helper, then OR (virtual-dispatch).
pub fn generate_standard<H: Host>(h: &mut H) -> Result<u32, String> {
    h.enter(0x0600f6d3)?;
    let actions = h.event_actions(4)?;
    let first = list_mask(actions, h)?;
    let projectiles = h.projectile_actions(0, None)?;
    Ok(first | list_mask(projectiles, h)?)
}

impl State {
    /// CheckIsDamageOrHealSource full172B ARM255d144..255d1f0:
    /// +710 -> slot93 GeneratePurposeMask (virtual-dispatch), load force+d1 at
    /// 255d1c8, store mask+10c at255d1cc, then force || (mask & 3)!=0.
    pub fn check_source(&mut self, h: &mut impl Host) -> Result<bool, String> {
        h.enter(0x0600f6d2)?;
        let mask = h.virtual_purpose_mask()?;
        let force = h.force_damage_or_heal()?;
        self.purpose_mask = Some(mask);
        Ok(force || mask & 3 != 0)
    }

    /// OnAttached L43-45: caller writes the bool cache only AFTER
    /// the check returns. Caller must have completed playback timing0 first.
    /// This is the cache subchain, not the entire virtual OnAttached/event0.
    pub fn cache_for_attach(&mut self, h: &mut impl Host) -> Result<(), String> {
        let result = self.check_source(h)?;
        self.is_damage_or_heal = Some(result);
        Ok(())
    }

    pub fn known_mask(&self) -> Result<u32, String> {
        // get_purposeMask full104B ARM:25562e0 reads +10c.
        self.purpose_mask.ok_or_else(|| "AbilityStandard purposeMask producer missing".into())
    }
    pub fn known_damage_or_heal(&self) -> Result<bool, String> {
        self.is_damage_or_heal.ok_or_else(|| "AbilityStandard isDmgOrHealAbility producer missing".into())
    }
}
