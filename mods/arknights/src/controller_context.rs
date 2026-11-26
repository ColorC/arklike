//! The Context field initializer inside BattleController's constructor.
//! Other Controller fields/global effects are not initialized by this helper.
pub trait Host {
    type Context: Copy;
    fn allocate(&mut self)->Result<Option<Self::Context>,String>;
    fn construct(&mut self,context:Self::Context)->Result<(),String>;
    fn assign_field(&mut self,context:Self::Context)->Result<(),String>;
}

///  ASM L296-307 (controller-context-source.asm), full3448B:
/// ARM259c9b8..259c9e4: new non-null Context,
/// call BEFORE writing Controller+88. No reuse/null-success branch.
/// Constructor failure preserves the old field and any allocation prefix.
/// This is the field initializer subchain, not the surrounding constructor,
/// its other fields, metadata initialization, base constructor or late patch.
pub fn initialize(h:&mut impl Host)->Result<(),String>{
    let context=h.allocate()?.ok_or("BattleController.ctor null Context allocation (0600fc62)")?;
    h.construct(context)?;
    h.assign_field(context)
}
