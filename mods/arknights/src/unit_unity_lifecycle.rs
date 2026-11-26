//! Restricted PC91 Unit Unity-native existence binding.
//!
//! Factory.CreateCharacter925b70/CreateToken926d50/CreateEnemy925f50 return
//! successfully only after Unity Object.op_Equality6dcf290 rejects a null or
//! native-destroyed component. This records that boolean fact, never an
//! invented m_CachedPtr/address, render object, prefab instance or pool.
//!
//! Unit.OnBornb18920 registers after Entity.OnBorn; OnFinishb18e40 does not
//! unregister. Unit.OnRecycleb199f0 unregisters before the pool deactivates
//! its GameObject. GameObjectPool._RecycleInternal2ab8d30 retains that object;
//! ReleaseUnused2ab8540 may later Destroy it. Therefore this public read is
//! deliberately limited to currently registered Units. Retained pool facts
//! cannot certify the existence of an old, unregistered Unity object.
use crate::{
    ability_context::Reference,
    battle::Battle,
    buff_binding::Handle,
    event::Sink,
    unity_object::{self as native, Arena, Fields, Key},
    world::Uid,
};

struct UnitNative<'a> {
    arena: &'a Arena,
}

impl native::Host for UnitNative<'_> {
    fn once(&mut self, _: u32) -> Result<u8, String> {
        Err("Unit Unity predicate does not supply operator metadata".into())
    }
    fn metadata(&mut self, _: usize) -> Result<(), String> {
        Err("Unit Unity predicate does not supply operator metadata".into())
    }
    fn publish_once(&mut self, _: u32) -> Result<(), String> {
        Err("Unit Unity predicate does not publish operator metadata".into())
    }
    fn class(&mut self) -> Result<(), String> {
        Err("Unit Unity predicate does not supply Object class initialization".into())
    }
    fn cached_ptr(&mut self, object: Handle) -> Result<u64, String> {
        self.arena.objects.get(&object)
            .and_then(|f| f.cached_ptr.read())
            .ok_or("Unit Unity binding does not supply a numeric m_CachedPtr+10".into())
    }
    fn cached_ptr_nonzero(&mut self, object: Handle) -> Result<u32, String> {
        let fields = self.arena.objects.get(&object)
            .ok_or("Unit Unity object field record missing")?;
        match (fields.cached_ptr.read(), fields.cached_ptr_nonzero.read()) {
            (Some(ptr), Some(fact)) if (ptr != 0) != fact => {
                Err("Unit Unity m_CachedPtr+10 and nonzero fact disagree".into())
            }
            (Some(ptr), _) => Ok(native::intptr_not_equal(ptr, 0)),
            (None, Some(fact)) => Ok(u32::from(fact)),
            (None, None) => Err("Unit Unity m_CachedPtr+10 nonzero fact producer missing".into()),
        }
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn unit_unity_creation_error(&mut self, reason: String) {
        self.refuse(crate::backend::Mech::Component, reason.clone());
        if self.strict_error.is_none() {
            self.strict_error = Some(format!("Unit Unity creation source/Host failure: {reason}"));
        }
    }

    /// Producer event at the successful translated factory return, before
    /// Unit initialization/Born. Raw World::spawn never invokes this event.
    pub(crate) fn publish_unit_unity_created(&mut self, uid: Uid) -> Result<(), String> {
        let index = uid as usize;
        let meta = self.world.unit_meta.get(index)
            .ok_or("Unit Unity creation allocation missing")?;
        match meta.native_kind {
            // RallyPoint.ctor aff990 chains to Trap.ctor and PropLikeStaticBlockToken
            // .ctor afdf90 to Token.ctor: both come out of the same
            // BattleFactory.CreateToken926d50 (ResourceRouter.GetTokenPath) as
            // every Token / Trap, with the same operator runtime data.
            "Character" | "Token" | "Trap" | "MapDependentTrap" | "BossHudTrap" | "RallyPoint" | "PropLikeStaticBlockToken" => {
                let op = self.world.op.get(index).and_then(Option::as_ref)
                    .ok_or("Unit Unity Character factory runtime data missing")?;
                self.ops.get(op.template as usize)
                    .ok_or("Unit Unity Character factory template missing")?;
            }
            "Enemy" => {
                let enemy = self.world.enemy.get(index).and_then(Option::as_ref)
                    .ok_or("Unit Unity Enemy factory runtime data missing")?;
                self.level.enemies.get(enemy.template as usize)
                    .ok_or("Unit Unity Enemy factory template missing")?;
            }
            kind => return Err(format!("Unit Unity {kind} successful factory source not established")),
        }
        let arena = &mut self.controller_life.unity;
        let key = Key::Reference(Reference::Entity { owner: uid });
        let object = match arena.resolve(key) {
            Ok(object) => object,
            Err(_) => {
                // Arena identities are opaque logical handles, not native
                // addresses or instance UIDs. Never derive a pointer from uid.
                let next = arena.objects.keys().map(|h| h.get()).max().unwrap_or(0)
                    .checked_add(1).and_then(Handle::new)
                    .ok_or("Unit Unity logical binding namespace exhausted")?;
                arena.binding(key).write(next);
                next
            }
        };
        let fields: Fields = arena.fields(object);
        if fields.cached_ptr.read() == Some(0) || fields.cached_ptr_nonzero.read() == Some(false) {
            return Err("Unit Unity creation cannot resurrect a destroyed existing binding".into());
        }
        fields.cached_ptr_nonzero.write(true);
        Ok(())
    }

    /// Exact one-null Unity predicate for the current UnitManager domain.
    /// No Entity.alive, BObject.instanceUid, Born or visibility read occurs.
    /// Unregistered Units may have reached pool destruction; refuse them.
    pub(crate) fn unit_unity_nonnull(&self, uid: Uid) -> Result<bool, String> {
        if !self.world.registered_units.contains(&uid) {
            return Err("Unit Unity existence outside current UnitManager registration provenance".into());
        }
        let arena = &self.controller_life.unity;
        let object = arena.resolve(Key::Reference(Reference::Entity { owner: uid }))?;
        Ok(native::alive(Some(object), &mut UnitNative { arena })? & 1 != 0)
    }
}
