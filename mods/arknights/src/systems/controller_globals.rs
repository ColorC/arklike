//! Concrete Controller fields and source creation entry points.
//! Asset compilation is not a scene Factory or a Unity GlobalBuff instance.
use crate::{battle::{Battle},controller_globals::{self as native,Factory,Global,Store,ListId},event::Sink};
use serde_json::Value;

struct FieldHost<'a>{store:&'a mut Store}
impl native::FieldHost for FieldHost<'_>{
    type List=ListId;
    fn allocate(&mut self)->Result<Option<ListId>,String>{Ok(Some(self.store.allocate()))}
    fn construct(&mut self,id:ListId)->Result<(),String>{self.store.construct(id)}
    fn assign(&mut self,id:ListId)->Result<(),String>{self.store.assign(id)}
}

struct Path;
impl native::PathHost for Path {
    fn file_util_class(&mut self)->Result<(),String>{Err("ResourceRouter0601187f: independent FileUtil class initialization Host missing".into())}
    fn prefix(&mut self)->Result<String,String>{
        // Actual current81 metadata literal, never a key-normalization rule.
        Ok("battle/prefabs/[uc]globalbuffs".into())
    }
    fn combine(&mut self,_:&str,_:Option<&str>)->Result<String,String>{Err("FileUtil.Combine Common0600062b PathUtil/Replace/Trim Host missing".into())}
}
struct FactoryHost<'a,S:Sink>{_factory:Factory,battle:&'a mut Battle<S>}
impl<S:Sink> native::VectorMetadataHost for FactoryHost<'_,S>{
    fn once(&mut self,w:native::VectorLiteral)->Result<u8,String>{
        let f=match w{native::VectorLiteral::One=>&self.battle.controller_globals.vector_metadata.one,native::VectorLiteral::Zero=>&self.battle.controller_globals.vector_metadata.zero};
        f.read().ok_or_else(||format!("GlobalBuff Vector3 {w:?} metadata/once original flag producer missing (060117cf)"))
    }
    fn resolve_vector3(&mut self)->Result<(),String>{Err("GlobalBuff Vector3 metadata slot initialization Host missing".into())}
    fn write_once(&mut self,w:native::VectorLiteral,v:u8)->Result<(),String>{match w{native::VectorLiteral::One=>self.battle.controller_globals.vector_metadata.one.write(v),native::VectorLiteral::Zero=>self.battle.controller_globals.vector_metadata.zero.write(v)};Ok(())}
}
impl<S:Sink> native::FactoryHost for FactoryHost<'_,S>{
    type Transform=std::num::NonZeroUsize;
    fn enter(&mut self)->Result<(),String>{Ok(())} // existing ordinary-path runtime profile
    fn path(&mut self,key:Option<&str>)->Result<String,String>{native::global_buff_path(key,&mut Path)}
    fn resource_class(&mut self)->Result<(),String>{Err("BattleFactory.CreateGlobalBuff resource class initialization Host missing".into())}
    fn pool_allocate(&mut self,_:&str)->Result<Option<Global>,String>{Err("BattleFactory.CreateGlobalBuff real resource instance Host missing (6544490)".into())}
    fn unity_class(&mut self)->Result<(),String>{self.battle.native_unity_class()}
    fn unity_null(&mut self,g:Option<Global>)->Result<bool,String>{self.battle.native_unity_global_null(g)}
    fn transform(&mut self,_:Global)->Result<Option<Self::Transform>,String>{Err("GlobalBuff Component.get_transform real instance Host missing".into())}
    fn parent(&mut self)->Result<Option<Self::Transform>,String>{Err("BattleFactory globalBuffRoot+38 field Host missing".into())}
    fn set_parent(&mut self,_:Self::Transform,_:Option<Self::Transform>)->Result<(),String>{Err("GlobalBuff Transform.set_parent Host missing".into())}
    fn vector_metadata(&mut self,which:native::VectorLiteral)->Result<(),String>{native::prepare_vector(which,self)}
    fn one(&mut self)->Result<[u32;3],String>{Err("GlobalBuff Vector3.one fields Host missing".into())}
    fn set_scale(&mut self,_:Self::Transform,_:[u32;3])->Result<(),String>{Err("GlobalBuff Transform.set_localScale Host missing".into())}
    fn zero(&mut self)->Result<[u32;3],String>{Err("GlobalBuff Vector3.zero fields Host missing".into())}
    fn set_position(&mut self,_:Self::Transform,_:[u32;3])->Result<(),String>{Err("GlobalBuff Transform.set_localPosition Host missing".into())}
}

struct CreateHost<'a,S:Sink>{battle:&'a mut Battle<S>}
impl<S:Sink> native::Host for CreateHost<'_,S>{
    type Data=Value;
    fn enter(&mut self,_:u32)->Result<(),String>{Ok(())} // independent ordinary method entry
    fn count(&mut self)->Result<i32,String>{
        // Common SafeCount; current LevelData owns the concrete
        // GlobalBuffData input (LevelData+58). Its IList count is read once.
        i32::try_from(self.battle.level.global_buffs.len()).map_err(|_|"GlobalBuff input count exceeds Int32".into())
    }
    //  ASM L1218-1247 ordinary reads this+38; it is independent
    // of the caller's method gate and of the later PoolManager operation.
    fn factory(&mut self)->Result<Option<Factory>,String>{self.battle.controller_globals.factory()}
    fn item(&mut self,index:i32)->Result<Option<Value>,String>{
        let value=self.battle.level.global_buffs.get(usize::try_from(index).map_err(|_|"GlobalBuff negative index")?)
            .ok_or("GlobalBuff input index out of range after callback")?.clone();
        if value.is_null(){Ok(None)}else if value.is_object(){Ok(Some(value))}else{Err("GlobalBuffData original object identity missing".into())}
    }
    fn key(&mut self,data:&Value)->Result<Option<String>,String>{
        match data.get("prefabKey"){
            Some(Value::Null)=>Ok(None),Some(Value::String(value))=>Ok(Some(value.clone())),
            _=>Err("GlobalBuffData original prefabKey field missing/invalid".into()),
        }
    }
    fn create(&mut self,factory:Factory,key:Option<&str>)->Result<Option<Global>,String>{native::factory_create(key,&mut FactoryHost{_factory:factory,battle:self.battle})}
    fn unity_null(&mut self,g:Option<Global>)->Result<bool,String>{
        //  C91-94 / C56-59: caller E0, then own callee entry.
        self.battle.native_unity_class()?;self.battle.native_unity_global_null(g)
    }
    fn log_failure(&mut self,data:Option<&Value>)->Result<(),String>{
        let data=data.ok_or("Controller GlobalBuff log null GlobalBuffData")?;
        let _key=self.key(data)?;
        Err("Controller GlobalBuff original String.Concat/LogError Host missing".into())
    }
    fn on_init(&mut self,_:Global,_:Option<&Value>)->Result<(),String>{
        // +200 -> slot12 -> GlobalBuff.OnInit (virtual-dispatch). The a
        // line owns the actual class; no duplicate effect algorithm here.
        Err("Controller GlobalBuff.OnInit instance/callback Host missing (06010727)".into())
    }
    fn append(&mut self,object:Global)->Result<(),String>{self.battle.controller_globals.append(object)}
}

impl<S:Sink> Battle<S>{
    pub(crate) fn initialize_controller_global_list(&mut self)->Result<(),String>{
        {return Err("Controller GlobalBuff list initializer 已删除的旧路径 disabled".into());}

    }
    pub(crate) fn controller_create_level_globals(&mut self)->Result<(),String>{
        {return Err("Controller GlobalBuff bulk 已删除的旧路径 disabled".into());}

    }
    /// Native single-object entry for upstream Rune/GlobalBuff callers.
    /// Caller passes an actual GlobalBuffData; unavailable dependencies Err.
    pub(crate) fn controller_create_global_buff(&mut self,data:Option<&Value>)->Result<Global,String>{
        {return Err("Controller GlobalBuff single 已删除的旧路径 disabled".into());}

    }
}
