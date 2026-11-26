//! Source NewBuff entry and shared Reset fields, before the legacy add path.
use crate::{battle::{Battle},buff::{BuffUid,SpecId},buff_binding::{self,Handle},buff_new as native,event::Sink,world::Uid};

struct Host<'a,S:Sink>{battle:&'a mut Battle<S>,container:Handle,spec:SpecId}
impl<S:Sink> Host<'_,S>{
    fn reset_args(&mut self)->Result<crate::buff_reset_header::Args,String>{
        let _=self.spec;
        Err("Buff.Reset0600fe5e actual BuffConfig template/data input producer Host missing; M1 BuffSpec is not that value".into())
    }
}
// These are the still-unimplemented native child Hosts, not successful stubs.
// In particular current M1 BuffSpec is not BuffConfig, and BuffStore::add is not
// Pool.New/Reset. Both remain inaccessible after a failed source child.
macro_rules! missing {
    ($($name:ident($($arg:ident:$ty:ty),*)->$ret:ty => $why:literal;)*) => {$ (
        fn $name(&mut self,$($arg:$ty),*)->Result<$ret,String>{$(let _=$arg;)*Err($why.into())}
    )*};
}
impl<S:Sink> native::Host for Host<'_,S>{
    type Buff=BuffUid;type Pool=Handle;type Entity=crate::ability_context::Reference;
    type List=Handle;type Pointer=crate::ability_context::Pointer;type Registry=Handle;type Group=Handle;
    fn enter(&mut self)->Result<(),String>{Ok(())} // ordinary non-hotfix entry profile
    fn check_finished(&mut self)->Result<(),String>{
        {return self.battle.native_container_check_finished(self.container); }

    }
    fn owner(&mut self)->Result<Option<Self::Entity>,String>{
        self.battle.native_container_owner(self.container)
    }
    fn reset(&mut self,buff:BuffUid)->Result<(),String>{
        // Reset cannot receive a fabricated config/data/container. The shared
        // concrete prefix below is the producer once Pool/config are hosted.
        let mut args=self.reset_args()?;
        //  original Reset call passes this, captured once at entry.
        args.container=Some(self.container);
        self.battle.native_buff_reset(buff,args)
    }
    fn finished(&mut self,buff:BuffUid)->Result<bool,String>{
        {return self.battle.native_buff_finished(buff)}

    }
    fn buff_started(&mut self,buff:BuffUid)->Result<bool,String>{
        {return self.battle.native_buff_started(buff)}

    }
    missing! {
        abnormal_anti()->bool => "BuffContainer._CheckThroughBuffAbnormalAnti original config/attributes Host missing";
        levitate_condition()->bool => "BuffContainer._CheckThroughLevitateBuffCondition original config/owner Host missing";
        ground_bound_condition()->bool => "BuffContainer._CheckThroughGroundBoundBuffCondition original config/owner Host missing";
        source_unity_nonnull()->bool => "NewBuff source UnityEngine.Object.op_Inequality Host missing";
        source()->Option<Self::Entity> => "NewBuff actual source Entity argument bridge Host missing";
        abnormal(entity:Self::Entity,flag:u32)->bool => "NewBuff actual Entity.attributes/GetAbnormalFlag Host missing";
        pool()->Option<Handle> => "BuffContainer.get_pool original singleton/pool Host missing";
        loan(pool:Handle)->Option<BuffUid> => "NewBuff Pool.New original Buff constructor/instance lifecycle Host missing";
        custom_effect_empty()->bool => "NewBuff original customOverrideEffectKey argument Host missing";
        override_effect(buff:BuffUid)->() => "Buff.OverrideEffectKey original effect/key Host missing";
        status_resistable_anti(buff:BuffUid)->bool => "BuffContainer status-resistable anti actual Buff fields Host missing";
        release(pool:Handle,buff:BuffUid)->() => "NewBuff Pool.Recycle original pool Host missing";
        list()->Option<Handle> => "BuffContainer sorted double-buffered list+18 producer Host missing";
        pointer(buff:BuffUid)->Self::Pointer => "NewBuff native Buff ObjectPtr generic/instance UID Host missing";
        add_list(list:Handle,pointer:Self::Pointer)->() => "BuffContainer list virtual+1a0 slot6 Add Host missing";
        registry()->Option<Handle> => "BuffContainer UID dictionary+28 producer Host missing";
        instance_uid(buff:BuffUid)->u32 => "Buff.get_instanceUid0600fe27 original field producer Host missing";
        add_registry(registry:Handle,uid:u32,buff:BuffUid)->() => "BuffContainer native UID dictionary.Add Host missing";
        owner_started(owner:Self::Entity)->bool => "NewBuff actual owner.started+24 field producer Host missing";
        start(buff:BuffUid)->() => "Buff.OnStart0600fe7d original guards/callback Host missing";
        abnormal_anti_mask(buff:BuffUid)->i64 => "Buff original abnormalAntiMask getter Host missing";
        filter_abnormal_anti(mask:i64)->() => "BuffContainer._FilterBuffAbnormalAnti0600ff5d native filter/iteration Host missing";
        override_key_empty(buff:BuffUid)->bool => "Buff original overrideKey/String.IsNullOrEmpty Host missing";
        enable(buff:BuffUid)->() => "Buff.set_isEnabled original callback/attributes Host missing";
        group(buff:BuffUid)->Option<Handle> => "BuffContainer original override map/group producer Host missing";
        add_group(group:Handle,buff:BuffUid)->bool => "Buff.OverrideGroup.Add original group state Host missing";
        finish_remove(buff:BuffUid)->() => "BuffContainer._FinishAndRemoveBuff0600ff5e actual list/registry/pool Host missing";
    }
}

struct Reset<'a>{fields:&'a buff_binding::Fields}
impl buff_binding::ResetHost for Reset<'_>{
    fn enter(&mut self)->Result<(),String>{Ok(())}
    fn write_data(&mut self,d:Option<Handle>)->Result<(),String>{self.fields.data.write(d);Ok(())}
    fn data_barrier(&mut self)->Result<(),String>{Ok(())} // Rust field model; not native GC/ABI completion
    fn write_container(&mut self,c:Option<Handle>)->Result<(),String>{self.fields.container.write(c);Ok(())}
    fn container_barrier(&mut self)->Result<(),String>{Ok(())}
}
impl<S:Sink> Battle<S>{
    /// Field-level producer interface, given actual Reset arguments. Prefix
    /// success is deliberately not reported as full Reset/creation success.
    /// No current caller may substitute BuffSpec/owner UID for these handles.
    pub(crate) fn native_buff_reset_binding(&mut self,buff:BuffUid,data:Option<Handle>,container:Option<Handle>)->Result<(),String>{
        let fields=self.buff_bindings.reset_fields(buff);
        buff_binding::reset_binding(data,container,&mut Reset{fields:&fields})?;
        Err("Buff.Reset0600fe5e binding prefix written; config.data.get_key and remaining Reset fields/BB/actions Host pending".into())
    }
    /// One selector covers both existing add implementations. It is enabled
    /// only with the unclosed shared writer; DEFAULT_OFF still isolates32768.
    pub(crate) fn source_buff_new(&mut self,spec:SpecId,owner:Uid)->Option<Option<BuffUid>>{
        {return None;}

    }
}
