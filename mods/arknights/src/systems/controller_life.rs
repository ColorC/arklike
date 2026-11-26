//! Controller life fields are original values, separate from the legacy UI scalar.
use crate::{ability_context::Reference,battle::{Battle},buff_binding::{Handle,Known},
    controller_life::{self as n,Host,Modifier,Runtime},event::Sink,obscured_int::{self as o,Value}};

fn known<T:Copy>(field:&Known<T>,name:&str)->Result<T,String>{
    field.read().ok_or_else(||format!("Controller life {name} original producer Host missing"))
}
fn ready(field:&Known<bool>,name:&str)->Result<(),String>{
    if known(field,name)?{Ok(())}else{Err(format!("Controller life {name} initialization Host missing"))}
}
pub(crate) struct Fields<'a>(pub &'a mut Runtime,pub bool,pub bool);
impl Fields<'_>{
    fn obscured_class(&mut self)->Result<(),String>{ready(&self.0.obscured_class,"ObscuredInt class")}
}
impl o::Host for Fields<'_>{
    fn metadata(&mut self,t:u32)->Result<(),String>{
        ready(self.0.obscured_metadata.entry(t).or_default(),&format!("ObscuredInt {t:08x} independent metadata"))
    }
    fn class(&mut self)->Result<(),String>{self.obscured_class()}
    fn crypto_key(&mut self)->Result<i32,String>{known(&self.0.crypto_key,"ObscuredInt static cryptoKey")}
    fn write_crypto_key(&mut self,v:i32)->Result<(),String>{ready(&self.0.crypto_key_storage,"ObscuredInt actual static-field storage")?;self.0.crypto_key.write(v);Ok(())}
    fn detector_running(&mut self)->Result<u32,String>{
        // /8e call ACTkDetector.ExistsAndIsRunning. This is the
        // actual call result boundary, never inferred from a missing singleton.
        known(&self.0.detector_running,"ACTkDetector.ExistsAndIsRunning result")
    }
    fn detection_metadata(&mut self)->Result<(),String>{ready(&self.0.detection_metadata,"InternalDecrypt detector metadata")}
    fn detector_instance(&mut self)->Result<Option<Handle>,String>{known(&self.0.detector,"ObscuredCheatingDetector singleton+8")}
    fn cheating_detected(&mut self,_:Handle)->Result<(),String>{Err("ObscuredCheatingDetector.OnCheatingDetected943f244 callback Host pending".into())}
}
impl Host for Fields<'_>{
    fn enter(&mut self,t:u32)->Result<(),String>{
        ready(self.0.metadata.entry(t).or_default(),&format!("{t:08x} independent metadata"))?;
        ready(&self.0.class_ready,"BattleController class")?;
        // All these wrappers have independent patch cells. A class initialized
        // result is not proof that any patch cell is null (ordinary branch).
        match known(self.0.patches.entry(t).or_default(),&format!("{t:08x} patch cell"))?{
            None=>Ok(()),Some(_)=>Err(format!("Controller {t:08x} patched dispatch Host pending")),
        }
    }
    fn is_playing(&mut self)->Result<bool,String>{
        // /fc34 ASM L535-597/ARM25988b0 -> state+220; CMP W0,#2.
        self.enter(n::PLAYING)?;self.enter(n::STATE)?;
        Ok(known(&self.0.fields.state,"m_state+220")?==2)
    }
    //  ASM L598-627; separate metadata/class/patch and field+18.
    fn player_side(&mut self)->Result<i32,String>{self.enter(n::SIDE)?;known(&self.0.fields.player_side,"playerSide+18")}
    fn maximum(&mut self)->Result<Value,String>{known(&self.0.fields.maximum,"m_maxLeftPoint+238 raw20")}
    fn dictionary(&mut self)->Result<Option<Handle>,String>{known(&self.0.fields.life_dict,"m_lifePointDict+b8")}
    fn initial_dictionary(&mut self,w:n::Dictionary)->Result<Option<Handle>,String>{
        let (f,name)=match w{
            n::Dictionary::Life=>(&self.0.fields.life_dict,"m_lifePointDict+b8"),
            n::Dictionary::Temp=>(&self.0.fields.temp_dict,"m_tempLifePointDict+d0"),
            n::Dictionary::LossEnemy=>(&self.0.fields.loss_enemy_dict,"m_lifePointLossByEnemy+2d0"),
            n::Dictionary::LossOther=>(&self.0.fields.loss_other_dict,"m_lifePointLossByOthers+2d8"),
        };known(f,name)
    }
    // Actual MethodSpec256558/9, class-inst8791 from real Controller GOT;
    // direct BLs establish bodies6d525c0/6d526a4, ASM L2580-2863. Their
    // unread genericMethodTable pointer rows are not manufactured successes.
    fn get(&mut self,dictionary:Handle,side:i32)->Result<Value,String>{
        if !self.1{return Err("ListDict life source 已删除的旧路径 disabled; get_Item6d525c0 actual Host pending".into())}
        self.0.dictionaries.get_with_equality(dictionary,side,self.2)
    }
    fn set(&mut self,dictionary:Handle,side:i32,value:Value)->Result<(),String>{
        if !self.1{return Err("ListDict life source 已删除的旧路径 disabled; set_Item6d526a4 actual Host pending".into())}
        self.0.dictionaries.set_with_equality(dictionary,side,value,self.2)
    }
    fn obscured_class(&mut self)->Result<(),String>{Fields::obscured_class(self)}
    fn wrap(&mut self,v:i32)->Result<Value,String>{o::from_i32(v,self)}
    fn unwrap(&mut self,v:Value)->Result<i32,String>{o::to_i32(v,self)}
    //  ASM L628-657; getter fields remain independent of callbacks.
    fn game_mode(&mut self)->Result<Option<Handle>,String>{self.enter(n::MODE)?;known(&self.0.fields.mode,"gameMode+170")}
    fn life_empty(&mut self,_:Handle,_:i32)->Result<(),String>{
        Err("GameMode.OnLifePointEmpty interface methodIndex0x60 actual instance/dispatch Host pending (0600fc43); a owns mode algorithm".into())
    }
    fn modifier_class(&mut self)->Result<(),String>{Err("Controller0600fc7a Modifier independent class initialization Host pending".into())}
    fn new_modifier(&mut self,_:i32,_:Option<Reference>,_:i32)->Result<Modifier,String>{
        Err("Controller0600fc7a Modifier.NewLifePointDelta raw0x88/actual source ObjectPtr Host pending".into())
    }
    fn shared_flag(&mut self,_:&mut Modifier,_:u32)->Result<(),String>{Err("Modifier.set_sharedFlag actual raw0x88 field Host pending".into())}
    fn apply_global(&mut self,_:&mut Modifier,_:Option<Reference>)->Result<bool,String>{Err("Controller._ApplyGlobalModifier0600fd38 actual global list/Modifier Host pending".into())}
    fn modify_mode(&mut self,_:Handle,_:&mut Modifier)->Result<(),String>{Err("GameMode.OnModifyLifePoint interface methodIndex0x1d actual instance/dispatch Host pending; a owns mode algorithm".into())}
    //  ASM L658-686/full116B, raw m_eventPool+60.
    fn event_pool(&mut self)->Result<Option<Handle>,String>{self.enter(n::EVENT_POOL)?;known(&self.0.fields.event_pool,"eventPool+60")}
    fn final_delta(&mut self,_:&mut Modifier)->Result<i64,String>{Err("Modifier.get_finalDelta actual FP/raw0x88 Host pending".into())}
    fn box_fp(&mut self,_:i64)->Result<Option<Handle>,String>{Err("Controller0600fc7a FP box23ca960 actual allocation Host pending".into())}
    fn emit(&mut self,_:Handle,_:i32,_:Option<Handle>)->Result<(),String>{Err("Controller0600fc7a event0x22 actual EventPool generic Emit Host pending".into())}
    fn audio_class(&mut self)->Result<(),String>{Err("Controller0600fc7a TorappuAudio independent class initialization Host pending".into())}
    fn audio(&mut self)->Result<(),String>{Err("Controller0600fc7a TorappuAudio.PlayBattle original literal/resource Host pending".into())}
}
struct DictionaryStage<'a>{runtime:&'a mut Runtime,equality:bool,dictionary:bool}
impl crate::controller_dictionary_stage::Host for DictionaryStage<'_>{
    fn equality_class(&mut self)->Result<Option<Handle>,String>{known(&self.runtime.dictionary_ctor.equality_class,"ctor actual Equality class global")}
    fn allocate(&mut self,c:Option<Handle>)->Result<Option<Handle>,String>{
        let c=c.ok_or("native ObjectNew null class before metadata flags136")?;self.runtime.dictionaries.allocate_native_object(c)
    }
    fn equality_target(&mut self)->Result<Option<Handle>,String>{known(&self.runtime.dictionary_ctor.equality_target,"ctor actual Equality target MethodInfo global")}
    fn equality_ctor(&mut self,o:Handle,m:Option<Handle>)->Result<(),String>{
        if !self.equality{return Err("Controller Equality ctor source 已删除的旧路径 disabled".into())}
        let a=&mut self.runtime.dictionaries;let fields=a.delegate(o);
        if let Some(address)=a.native_gc.addresses.get(&o).and_then(|v|v.read()){fields.source_target_slot_address.write(address.wrapping_add(0x20));}
        a.construct_equality(Some(o),None,m)
    }
    fn dictionary_class(&mut self)->Result<Option<Handle>,String>{known(&self.runtime.dictionary_ctor.dictionary_class,"ctor actual Dictionary class global")}
    fn dictionary_ctor(&mut self,o:Handle,e:Handle)->Result<(),String>{
        if !self.dictionary{return Err("Controller Dictionary ctor source 已删除的旧路径 disabled".into())}
        self.runtime.dictionaries.bind_native_dictionary_fields(o);self.runtime.dictionaries.construct_dictionary(Some(o),Some(e))
    }
    fn install(&mut self,c:Handle,f:crate::controller_dictionary_stage::Field,d:Handle)->Result<(),String>{
        if known(&self.runtime.dictionary_ctor.controller,"actual constructor controller instance")?!=c{return Err("Controller dictionary ctor receiver binding mismatch".into())}
        use crate::controller_dictionary_stage::Field;let fields=&self.runtime.fields;
        let target=match f{Field::Life=>&fields.life_dict,Field::CharacterLimit=>&fields.character_limit_dict,Field::Temp=>&fields.temp_dict,Field::LossEnemy=>&fields.loss_enemy_dict,Field::LossOther=>&fields.loss_other_dict};target.write(Some(d));Ok(())
    }
    fn barrier(&mut self,c:Handle,f:crate::controller_dictionary_stage::Field,_:Handle)->Result<(),String>{
        let address=Known::default();if let Some(base)=self.runtime.dictionaries.native_gc.addresses.get(&c).and_then(|v|v.read()){address.write(base.wrapping_add(u64::from(f.offset())));}
        self.runtime.dictionaries.equality_barrier.apply(&address)
    }
}
impl<S:Sink> Battle<S>{
    fn life_host(&mut self)->Fields<'_>{let enabled=true;let equality=true;Fields(&mut self.controller_life,enabled,equality)}
    fn life_source_enabled(&self)->Result<(),String>{
        {Ok(())}
    }
    /// Controller ARM259ca8c..cab0 (equality-source.asm context):
    /// after the real allocator/null guard, Equality.ctor(this,null,actual method).
    /// Caller supplies that allocated delegate and transported MethodInfo; this
    /// fragment neither allocates nor installs a Dictionary/whole Controller.
    pub(crate) fn native_controller_construct_life_equality(&mut self,delegate:Handle,method:Option<Handle>)->Result<(),String>{
        self.life_source_enabled()?;
        {}
        let slow=true;let _slow=self.controller_life.dictionaries.native_gc_slow_scope(slow);
        let enabled=true;self.controller_life.dictionaries.with_native_source(enabled,|a|a.construct_equality(Some(delegate),None,method))
    }
    /// Controller 259cab4..cae4: after real Dictionary allocation,
    /// ctor6d52d84 precedes installation/barrier into field+b8. This API is
    /// that constructor stage only; the enclosing allocation/install is pending.
    pub(crate) fn native_controller_construct_life_dictionary(&mut self,dictionary:Handle,equality:Option<Handle>)->Result<(),String>{
        self.life_source_enabled()?;
        {}
        let slow=true;let _slow=self.controller_life.dictionaries.native_gc_slow_scope(slow);
        let enabled=true;self.controller_life.dictionaries.with_native_source(enabled,|a|a.construct_dictionary(Some(dictionary),equality))
    }
    /// Controller 259cab4..cabc: transported actual class, ObjectNew,
    /// original null guard, before Dictionary ctor/field installation. Does not
    /// manufacture a class from a MethodSpec, infer zero payload or install b8.
    pub(crate) fn native_controller_allocate_life_dictionary(&mut self,class:Handle)->Result<Handle,String>{
        self.life_source_enabled()?;
        {}
        let slow=true;let _slow=self.controller_life.dictionaries.native_gc_slow_scope(slow);
        self.controller_life.dictionaries.with_native_source(true,|a|{
            let object=a.allocate_native_object(class)?.ok_or("Controller original null Dictionary allocation before ctor")?;
            a.bind_native_dictionary_fields(object);Ok(object)
        })
    }
    /// One original field-production fragment. Caller resumes at its
    /// original instruction range with real captured globals/receiver; this API
    /// does not run intervening ctor stages, complete LoadGame or emit OnBorn.
    pub(crate) fn native_controller_ctor_dictionary_stage(&mut self,field:crate::controller_dictionary_stage::Field,controller:Option<Handle>)->Result<Handle,String>{
        self.life_source_enabled()?;
        {}
        let native=true;let equality=true;let dictionary=true;
        // Scope the existing original allocator/constructor adapters. The scope
        // is restored on Err/panic; completed native field writes are retained.
        let slow=true;
        let runtime=&mut self.controller_life;
        // Native allocator's scope borrows its arena; set the actual domain for
        // this whole fragment using the same RAII guard without moving fields.
        let scope=runtime.dictionaries.native_source_scope(native);
        let _slow=runtime.dictionaries.native_gc_slow_scope(slow);
        let result=crate::controller_dictionary_stage::construct(field,controller,&mut DictionaryStage{runtime,equality,dictionary});drop(scope);result
    }
    pub(crate) fn native_controller_max_life(&mut self)->Result<i32,String>{self.life_source_enabled()?;n::maximum(&mut self.life_host())}
    pub(crate) fn native_controller_get_life(&mut self,side:i32)->Result<i32,String>{self.life_source_enabled()?;n::get(side,&mut self.life_host())}
    pub(crate) fn native_controller_set_life(&mut self,value:i32,side:i32,force:u8)->Result<(),String>{self.life_source_enabled()?;n::set(value,side,force,&mut self.life_host())}
    pub(crate) fn native_controller_initialize_life_side_fragment(&mut self,side:i32)->Result<(),String>{self.life_source_enabled()?;n::initialize_side_fragment(side,&mut self.life_host())}
    pub(crate) fn native_controller_modify_life(&mut self,value:i32,source:Option<Reference>,side:i32,exit:u8)->Result<bool,String>{self.life_source_enabled()?;n::modify(value,source,side,exit,&mut self.life_host())}
    pub(crate) fn native_modify_life_node(&mut self)->Result<bool,String>{
        self.life_source_enabled()?;
        //  C L48-100: GetActionTarget(Snapshot), BB.GetIntOrDefault,
        // actual Cooperate mode/type + virtual bool, side1/2 or side0,
        // _isSub/_reachExit. Old Op{src,delta} discarded those raw arguments.
        // Refuse at this transport boundary; never recover them from delta's
        // sign, the interpreter UID, or a guessed default GameMode.
        Err("Nodes.ModifyLifePoint0601792f actual Snapshot/BB/mode/raw _isSub/_reachExit argument transport Host pending before Controller0600fc7a".into())
    }
}
