//! Actual ListDict<PlayerSide,ObscuredInt> / Pair24 List ordinary controls.
//! Evidence: out/T15b/life-dict-source.json/.asm. No integer-map backing.
use crate::{buff_binding::{Handle,Known},obscured_int::Value};
use std::{collections::BTreeMap,cell::Cell,rc::Rc};
use crate::{life_equality as equality,native_managed_object as managed};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Pair(pub [u8;24]);
impl Pair{
    pub fn key(self)->i32{i32::from_le_bytes(self.0[..4].try_into().unwrap())}
    pub fn value(self)->Value{Value(self.0[4..24].try_into().unwrap())}
}
pub trait Host{
    fn table(&mut self,method:Handle)->Result<Handle,String>;
    fn class_table(&mut self,class:Handle)->Result<Handle,String>;
    fn entry(&mut self,table:Handle,offset:u32)->Result<Handle,String>;
    fn method_class(&mut self,method:Handle)->Result<Option<Handle>,String>;
    fn initialize_method(&mut self,method:Handle)->Result<(),String>;
    fn size(&mut self,list:Handle)->Result<i32,String>;
    fn write_size(&mut self,list:Handle,value:i32)->Result<(),String>;
    fn items(&mut self,list:Handle)->Result<Option<Handle>,String>;
    fn version(&mut self,list:Handle)->Result<u32,String>;
    fn write_version(&mut self,list:Handle,value:u32)->Result<(),String>;
    fn length(&mut self,array:Handle)->Result<u64,String>;
    fn tail(&mut self,array:Handle,index:u32)->Result<[u8;8],String>;
    fn head(&mut self,array:Handle,index:u32)->Result<[u8;16],String>;
    fn write_tail(&mut self,array:Handle,index:u32,value:[u8;8])->Result<(),String>;
    fn write_head(&mut self,array:Handle,index:u32,value:[u8;16])->Result<(),String>;
    fn equality(&mut self,list:Handle)->Result<Option<Handle>,String>;
    fn compare(&mut self,delegate:Handle,key:i32,pair_key:i32)->Result<u32,String>;
    fn pair_constructor(&mut self,method:Handle,key:i32,value:Value)->Result<Pair,String>;
    fn set_capacity(&mut self,list:Handle,value:i32,method:Handle)->Result<(),String>;
}
fn nn(v:Option<Handle>,what:&str)->Result<Handle,String>{v.ok_or_else(||format!("ListDict life null {what}"))}
/// Source MethodInfo+20 -> class+c0 -> slot. Most call sites reload the
/// parent/slot after a null-class thunk; Count/Equality prepare-only do not.
fn resolve_from(parent:Handle,table:Handle,offset:u32,reload:bool,h:&mut impl Host)->Result<Handle,String>{
    let method=h.entry(table,offset)?;
    if h.method_class(method)?.is_none(){h.initialize_method(method)?;if reload{let table=h.table(parent)?;return h.entry(table,offset)}}
    Ok(method)
}
pub fn resolve(parent:Handle,offset:u32,reload:bool,h:&mut impl Host)->Result<Handle,String>{let table=h.table(parent)?;resolve_from(parent,table,offset,reload,h)}
/// Common/6d534b4 ASM L223-284/full248B: signed fresh count every iteration,
/// captured equality BEFORE get_Item; null equality checked AFTER pair read.
/// slot90 only prepares metadata; invoke uses delegate+18/+40/+28 fields.
pub fn index_of(receiver:Option<Handle>,key:i32,method:Handle,h:&mut impl Host)->Result<i32,String>{
    let list=nn(receiver,"IndexOf receiver before metadata")?;let mut index=0i32;
    loop{
        resolve(method,0x38,false,h)?;
        if index>=h.size(list)?{return Ok(-1)}
        let equality=h.equality(list)?;resolve(method,8,true,h)?;
        let pair=list_get(list,index,h)?;
        let equality=nn(equality,"equality delegate after pair read")?;
        resolve(method,0x90,false,h)?;
        if h.compare(equality,key,pair.key())?&1!=0{return Ok(index)}
        index=index.wrapping_add(1);
    }
}
/// Common/6d525c0 ASM L1-57/full228B: negative IndexOf returns original
/// default(TValue)=zero20; this is not an unknown field fallback.
pub fn get(receiver:Option<Handle>,key:i32,method:Handle,h:&mut impl Host)->Result<Value,String>{
    let find=resolve(method,0,true,h)?;let index=index_of(receiver,key,find,h)?;
    if index<0{return Ok(Value::zero())}
    let list=nn(receiver,"get_Item receiver after IndexOf")?;
    resolve(method,8,true,h)?;Ok(list_get(list,index,h)?.value())
}
fn pair_method(parent:Handle,h:&mut impl Host)->Result<Handle,String>{
    let table=h.table(parent)?;let method=h.entry(table,0x20)?;
    let class=match h.method_class(method)?{
        Some(c)=>c,None=>{h.initialize_method(method)?;let table=h.table(parent)?;let method=h.entry(table,0x20)?;nn(h.method_class(method)?,"_MakePair declaring class after lazy initialization")?},
    };
    let table=h.class_table(class)?;h.entry(table,0xa0)
}
/// Common/6d526a4 ASM L58-222/full660B: Find -> actual Pair ctor -> receiver
/// null -> SetPair or AddPair. Never invent the unavailable ctor6d0ef0c.
pub fn set(receiver:Option<Handle>,key:i32,value:Value,method:Handle,h:&mut impl Host)->Result<(),String>{
    let find=resolve(method,0,true,h)?;let index=index_of(receiver,key,find,h)?;
    let ctor=pair_method(method,h)?;let pair=h.pair_constructor(ctor,key,value)?;
    let list=nn(receiver,"set_Item receiver after Pair constructor")?;
    if index>=0{resolve(method,0x28,true,h)?;list_set(list,index,pair,h)}
    else{let add=resolve(method,0x30,true,h)?;add_inline(list,pair,add,h)}
}
fn array(list:Handle,h:&mut impl Host)->Result<Handle,String>{nn(h.items(list)?,"Pair24 backing array")}
fn read_pair(a:Handle,i:u32,h:&mut impl Host)->Result<Pair,String>{
    let tail=h.tail(a,i)?;let head=h.head(a,i)?;
    let mut raw=[0;24];raw[..16].copy_from_slice(&head);raw[16..].copy_from_slice(&tail);Ok(Pair(raw))
}
fn store_pair(a:Handle,i:u32,p:Pair,h:&mut impl Host)->Result<(),String>{
    // Original tail STR precedes head STR Q. Pair24 contains no references;
    // do not add the reference List's GC barrier or update version here.
    h.write_tail(a,i,p.0[16..].try_into().unwrap())?;h.write_head(a,i,p.0[..16].try_into().unwrap())
}
/// mscorlib/6e43878 ASM L285-310/full104B: uint index<size, backing null,
/// uint index<array.length, tail8 then head16 copy. No metadata read.
pub fn list_get(list:Handle,index:i32,h:&mut impl Host)->Result<Pair,String>{
    if h.size(list)? as u32<=index as u32{return Err("Pair24 List.get_Item index outside size".into())}
    let a=array(list,h)?;if h.length(a)? as u32<=index as u32{return Err("Pair24 List.get_Item array bounds".into())}
    read_pair(a,index as u32,h)
}
/// mscorlib/6e438e0 ASM L311-349/full156B: tail/head store BEFORE reading
/// version and incrementing it. No size write or reference barrier.
pub fn list_set(list:Handle,index:i32,pair:Pair,h:&mut impl Host)->Result<(),String>{
    if h.size(list)? as u32<=index as u32{return Err("Pair24 List.set_Item index outside size".into())}
    let a=array(list,h)?;if h.length(a)? as u32<=index as u32{return Err("Pair24 List.set_Item array bounds".into())}
    store_pair(a,index as u32,pair,h)?;let version=h.version(list)?;h.write_version(list,version.wrapping_add(1))
}
/// Common ASM L58-222/ARM6d52884..91c inline List.Add: version/items read,
/// version write before null; fast size before stores, resize via slot58.
pub fn add_inline(list:Handle,pair:Pair,method:Handle,h:&mut impl Host)->Result<(),String>{
    let version=h.version(list)?;let a=h.items(list)?;h.write_version(list,version.wrapping_add(1))?;
    let a=nn(a,"Add backing after version write")?;let size=h.size(list)?;
    if (size as u32)<h.length(a)? as u32{h.write_size(list,size.wrapping_add(1))?;store_pair(a,size as u32,pair,h)}
    else{let resize=resolve(method,0x58,true,h)?;add_resize(list,pair,resize,h)}
}
/// mscorlib/6e43d08 ASM L350-398/full196B: capture table BEFORE size;
/// Ensure(slot60), size write BEFORE fresh items read (unlike reference List).
pub fn add_resize(list:Handle,pair:Pair,method:Handle,h:&mut impl Host)->Result<(),String>{
    let table=h.table(method)?;let size=h.size(list)?;
    let ensure=resolve_from(method,table,0x60,true,h)?;let next=size.wrapping_add(1);
    ensure_capacity(list,next,ensure,h)?;h.write_size(list,next)?;
    let a=array(list,h)?;if (size as u32)>=h.length(a)? as u32{return Err("Pair24 List.AddWithResize array bounds after size write".into())}
    store_pair(a,size as u32,pair,h)
}
/// mscorlib/6e44698 ASM L399-435/full148B: original 64-bit length load,
/// signed W early-out, zero/full-X test, W double/clamp then signed max.
/// Actual set_Capacity6e436c4 remains a fallible child, not Vec growth.
pub fn ensure_capacity(list:Handle,min:i32,method:Handle,h:&mut impl Host)->Result<(),String>{
    let a=array(list,h)?;let length=h.length(a)?;
    if (length as u32 as i32)>=min{return Ok(())}
    let grown=if length==0{4}else{(length as u32).wrapping_mul(2).min(0x7fefffff)};
    let next=(grown as i32).max(min);let setter=resolve(method,0xc0,true,h)?;h.set_capacity(list,next,setter)
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Binding{pub method_spec:u32,pub class_inst:u32}
pub const GET:Binding=Binding{method_spec:256558,class_inst:8791};
pub const SET:Binding=Binding{method_spec:256559,class_inst:8791};
pub const CTOR:Binding=Binding{method_spec:256557,class_inst:8791};
#[derive(Clone,Debug,Default)]pub struct Fields{pub items:Known<Option<Handle>>,pub size:Known<i32>,pub version:Known<u32>,pub equality:Known<Option<Handle>>,pub items_address:Known<u64>,pub equality_address:Known<u64>}
#[derive(Clone,Debug,Default)]pub struct MethodFields{pub rgctx:Known<Option<Handle>>,pub class:Known<Option<Handle>>,pub binding:Known<Binding>,pub thunk:Known<Handle>,pub callable:equality::Method}
#[derive(Clone,Debug,Default)]pub struct ClassFields{pub table:Known<Option<Handle>>,pub flags:Known<u8>,pub initialized:Known<i32>,pub static_fields:Known<Option<Handle>>,pub virtual_equals:Known<Option<Handle>>,pub error_index:Known<u32>,pub generic:Known<Option<Handle>>,pub nullable_underlying:Known<Option<Handle>>,pub descriptor:Known<Option<Handle>>,pub instance_size:Known<u32>,pub flags137:Known<u8>}
#[derive(Clone,Debug,Default)]pub struct StaticFields{pub reference:Known<Option<Handle>>,pub address:Known<u64>}
#[derive(Default)]pub struct Table{pub entries:BTreeMap<u32,Known<Option<Handle>>>}
#[derive(Clone,Debug,Default)]pub struct Slot{pub head:Known<[u8;16]>,pub tail:Known<[u8;8]>}
#[derive(Default)]pub struct Array{pub class:Known<Handle>,pub length:Known<u64>,pub slots:BTreeMap<u32,Slot>}
pub type Delegate=equality::Fields;
#[derive(Default)]pub struct NativeGcKind{pub free_list:Known<Option<Handle>>,pub auxiliary:Known<Option<Handle>>}
#[derive(Default)]pub struct NativeGc{
    pub lock_enabled:Known<u32>,pub lock_word:Known<u64>,pub large_padding:Known<i32>,
    pub statistic:Known<u64>,pub object_count:Known<u64>,pub tracker_flag:Known<u8>,pub oom_callback:Known<Option<equality::Code>>,
    pub size_indices:BTreeMap<u64,Known<u64>>,pub free_list:Known<Option<Handle>>,pub free_heads:BTreeMap<(Handle,u64),Known<Option<Handle>>>,
    pub addresses:BTreeMap<Handle,Known<u64>>,pub resolver_config:Known<Option<Handle>>,
    pub configs:BTreeMap<Handle,Known<Option<Handle>>>,
    // Native2419dc0/2419e9c/2419e44 globals; independent actual fields.
    pub epoch:Known<u64>,pub observed_epoch:Known<u64>,pub collection_enabled:Known<u32>,
    pub typed_kind:Known<i32>,pub kinds:BTreeMap<i32,NativeGcKind>,
    pub stack_counter:Known<u32>,pub adjust_frame_pointer:Known<u64>,
}
pub struct NativeSourceScope(Rc<Cell<bool>>,bool);
impl Drop for NativeSourceScope{fn drop(&mut self){self.0.set(self.1)}}
#[derive(Default)]pub struct Arena{
    pub get_method:Known<Handle>,pub set_method:Known<Handle>,pub ctor_method:Known<Handle>,pub pair_array_class:Known<Handle>,
    pub comparer_dispatch_flag:Known<u8>,statics:BTreeMap<Handle,StaticFields>,object_classes:BTreeMap<Handle,Known<Option<Handle>>>,
    pub equality_barrier:equality::WriteBarrier,equality_source:Rc<Cell<bool>>,
    pub native_gc:NativeGc,native_source:Rc<Cell<bool>>,native_gc_slow_source:Rc<Cell<bool>>,
    objects:BTreeMap<Handle,Fields>,methods:BTreeMap<Handle,MethodFields>,classes:BTreeMap<Handle,ClassFields>,
    tables:BTreeMap<Handle,Table>,arrays:BTreeMap<Handle,Array>,delegates:BTreeMap<Handle,Delegate>,
}
fn known<T:Copy>(f:&Known<T>,what:&str)->Result<T,String>{f.read().ok_or_else(||format!("ListDict life actual {what} producer Host missing"))}
impl Arena{
    // Registering projected identities supplies no constructor/CLR zeros.
    pub fn fields(&mut self,id:Handle)->Fields{self.objects.entry(id).or_default().clone()}
    pub fn method(&mut self,id:Handle)->MethodFields{self.methods.entry(id).or_default().clone()}
    pub fn class(&mut self,id:Handle)->ClassFields{self.classes.entry(id).or_default().clone()}
    pub fn table_fields(&mut self,id:Handle)->&mut Table{self.tables.entry(id).or_default()}
    pub fn array_fields(&mut self,id:Handle)->&mut Array{self.arrays.entry(id).or_default()}
    pub fn delegate(&mut self,id:Handle)->Delegate{self.delegates.entry(id).or_default().clone()}
    pub fn static_fields(&mut self,id:Handle)->StaticFields{self.statics.entry(id).or_default().clone()}
    pub fn object_class_field(&mut self,id:Handle)->Known<Option<Handle>>{self.object_classes.entry(id).or_default().clone()}
    fn static_record(&self,c:Handle)->Result<StaticFields,String>{
        let f=self.classes.get(&c).ok_or("Life Dictionary actual static owner class record unproduced")?;
        let s=nn(known(&f.static_fields,"class+b8 static storage")?,"class+b8 static storage")?;
        self.statics.get(&s).cloned().ok_or("Life Dictionary actual static+0 reference record unproduced".into())
    }
    pub fn construct_dictionary(&mut self,receiver:Option<Handle>,equality:Option<Handle>)->Result<(),String>{
        let m=known(&self.ctor_method,"Controller ctor6d52d84 MethodInfo")?;
        if known(&self.method_fields(m)?.binding,"ctor closed MethodSpec/class-inst")?!=CTOR{return Err("Life Dictionary ctor MethodSpec/class-inst mismatch".into())}
        crate::life_dictionary_ctor::construct(receiver,equality,m,self)
    }
    fn object(&self,id:Handle)->Result<Fields,String>{self.objects.get(&id).cloned().ok_or("ListDict life actual dictionary fields unproduced".into())}
    fn method_fields(&self,id:Handle)->Result<MethodFields,String>{self.methods.get(&id).cloned().ok_or("ListDict life actual MethodInfo record unproduced".into())}
    fn array_record(&self,id:Handle)->Result<&Array,String>{
        let a=self.arrays.get(&id).ok_or("ListDict life actual Pair24[] record unproduced")?;
        if known(&a.class,"Pair24[] actual class")?!=known(&self.pair_array_class,"closed Pair24[] class")?{return Err("ListDict life Pair24[] class mismatch".into())}Ok(a)
    }
    fn slot(&self,a:Handle,i:u32)->Result<Slot,String>{self.arrays.get(&a).and_then(|a|a.slots.get(&i)).cloned().ok_or("ListDict life actual Pair24 slot unproduced".into())}
    fn entry_method(&self,expected:Binding)->Result<Handle,String>{
        let m=known(if expected==GET{&self.get_method}else{&self.set_method},"Controller get_Item6d525c0/set_Item6d526a4 MethodInfo")?;
        if known(&self.method_fields(m)?.binding,"closed MethodSpec/class-inst")?!=expected{return Err("ListDict life MethodSpec/class-inst mismatch".into())}Ok(m)
    }
    pub fn native_gc_slow_scope(&mut self,enabled:bool)->NativeSourceScope{NativeSourceScope(self.native_gc_slow_source.clone(),self.native_gc_slow_source.replace(enabled))}
    pub fn native_source_scope(&mut self,enabled:bool)->NativeSourceScope{NativeSourceScope(self.native_source.clone(),self.native_source.replace(enabled))}
    pub fn with_native_source<T>(&mut self,enabled:bool,f:impl FnOnce(&mut Self)->T)->T{
        let _scope=self.native_source_scope(enabled);f(self)
    }
    pub fn allocate_native_object(&mut self,class:Handle)->Result<Option<Handle>,String>{
        if !self.native_source.get(){return Err("native ObjectNew23ca96c source 已删除的旧路径 disabled".into())}managed::allocate(class,self)
    }
    pub fn bind_native_dictionary_fields(&mut self,object:Handle){
        let fields=self.fields(object);
        if let Some(address)=self.native_gc.addresses.get(&object).and_then(|f|f.read()){
            fields.items_address.write(address.wrapping_add(0x10));fields.equality_address.write(address.wrapping_add(0x28));
        }
        // GC fast path did not zero payload. Existing fields retain their cells;
        // unprojected count/version/items/equality stay Unknown.
    }
    pub fn with_equality_source<T>(&mut self,enabled:bool,f:impl FnOnce(&mut Self)->T)->T{
        struct Scope(Rc<Cell<bool>>,bool);impl Drop for Scope{fn drop(&mut self){self.0.set(self.1)}}
        let _scope=Scope(self.equality_source.clone(),self.equality_source.replace(enabled));f(self)
    }
    pub fn get(&mut self,list:Handle,key:i32)->Result<Value,String>{self.get_with_equality(list,key,true)}
    pub fn get_with_equality(&mut self,list:Handle,key:i32,enabled:bool)->Result<Value,String>{
        self.with_equality_source(enabled,|h|{let m=h.entry_method(GET)?;get(Some(list),key,m,h)})
    }
    pub fn set(&mut self,list:Handle,key:i32,value:Value)->Result<(),String>{self.set_with_equality(list,key,value,true)}
    pub fn set_with_equality(&mut self,list:Handle,key:i32,value:Value,enabled:bool)->Result<(),String>{
        self.with_equality_source(enabled,|h|{let m=h.entry_method(SET)?;set(Some(list),key,value,m,h)})
    }
    pub fn construct_equality(&mut self,receiver:Option<Handle>,target:Option<Handle>,method:Option<Handle>)->Result<(),String>{
        equality::construct(receiver,target,method,self)
    }
    pub fn invoke_equality(&mut self,delegate:Handle,left:i32,right:i32)->Result<u32,String>{self.call_equality(delegate,left,right,true)}
    fn call_equality(&mut self,delegate:Handle,left:i32,right:i32,enabled:bool)->Result<u32,String>{
        // Common/6d53560..578: actual delegate +18, +28, +40.
        let d=self.delegates.get(&delegate).ok_or("ListDict life actual Equality delegate record unproduced")?;
        let code=known(&d.method_pointer,"delegate function+18")?;
        let method=known(&d.method_info,"delegate MethodInfo+28")?;
        let target=known(&d.target,"delegate target+40")?;
        if !enabled{return Err("ListDict life actual Equality delegate callable Host pending; source 已删除的旧路径 disabled".into())}
        match code{
            Some(equality::STATIC_TWO)=>equality::invoke_static_two(target,left,right,method,self),
            _=>Err(format!("ListDict life actual Equality delegate callable Host pending for {code:?}; no inferred integer/default equality")),
        }
    }
}
impl Host for Arena{
    fn table(&mut self,m:Handle)->Result<Handle,String>{let c=nn(self.method_class(m)?,"MethodInfo+20 class")?;self.class_table(c)}
    fn class_table(&mut self,c:Handle)->Result<Handle,String>{let c=self.classes.get(&c).ok_or("ListDict life actual class record unproduced")?;nn(known(&c.table,"class+c0 rgctx table")?,"class+c0 table")}
    fn entry(&mut self,t:Handle,o:u32)->Result<Handle,String>{let e=self.tables.get(&t).and_then(|t|t.entries.get(&o)).ok_or_else(||format!("ListDict life actual rgctx slot{o:x} unproduced"))?;nn(known(e,"rgctx MethodInfo entry")?,"rgctx MethodInfo entry")}
    fn method_class(&mut self,m:Handle)->Result<Option<Handle>,String>{known(&self.method_fields(m)?.class,"MethodInfo+20 class")}
    fn initialize_method(&mut self,m:Handle)->Result<(),String>{let _=known(&self.method_fields(m)?.thunk,"MethodInfo lazy thunk pointer+0")?;Err("ListDict life actual MethodInfo lazy initializer thunk Host pending".into())}
    fn size(&mut self,l:Handle)->Result<i32,String>{known(&self.object(l)?.size,"size+18")}
    fn write_size(&mut self,l:Handle,v:i32)->Result<(),String>{self.object(l)?.size.write(v);Ok(())}
    fn items(&mut self,l:Handle)->Result<Option<Handle>,String>{known(&self.object(l)?.items,"items+10")}
    fn version(&mut self,l:Handle)->Result<u32,String>{known(&self.object(l)?.version,"version+1c")}
    fn write_version(&mut self,l:Handle,v:u32)->Result<(),String>{self.object(l)?.version.write(v);Ok(())}
    fn length(&mut self,a:Handle)->Result<u64,String>{known(&self.array_record(a)?.length,"array length+18")}
    fn tail(&mut self,a:Handle,i:u32)->Result<[u8;8],String>{known(&self.slot(a,i)?.tail,"Pair tail+10")}
    fn head(&mut self,a:Handle,i:u32)->Result<[u8;16],String>{known(&self.slot(a,i)?.head,"Pair head+0")}
    fn write_tail(&mut self,a:Handle,i:u32,v:[u8;8])->Result<(),String>{self.arrays.get_mut(&a).ok_or("Pair24 actual array missing at store")?.slots.entry(i).or_default().tail.write(v);Ok(())}
    fn write_head(&mut self,a:Handle,i:u32,v:[u8;16])->Result<(),String>{self.arrays.get_mut(&a).ok_or("Pair24 actual array missing at store")?.slots.entry(i).or_default().head.write(v);Ok(())}
    fn equality(&mut self,l:Handle)->Result<Option<Handle>,String>{known(&self.object(l)?.equality,"m_equals+28")}
    fn compare(&mut self,d:Handle,key:i32,pair_key:i32)->Result<u32,String>{self.call_equality(d,key,pair_key,self.equality_source.get())}
    fn pair_constructor(&mut self,_:Handle,_:i32,_:Value)->Result<Pair,String>{Err("ListDict life actual Pair24 constructor6d0ef0c source missing (need-bodies); no guessed field copy".into())}
    fn set_capacity(&mut self,_:Handle,_:i32,_:Handle)->Result<(),String>{Err("Pair24 List.set_Capacity6e436c4 actual array allocation/copy/class Host pending; body available, not Vec growth".into())}
}

impl Arena{
    fn callable(&self,method:Option<Handle>)->Result<equality::Method,String>{
        let m=nn(method,"Equality MethodInfo before runtime field read")?;Ok(self.method_fields(m)?.callable)
    }
}
impl equality::ConstructorHost for Arena{
    fn resolve_method(&mut self,m:Option<Handle>)->Result<Option<equality::Code>,String>{let method=self.callable(m)?;if self.native_source.get(){managed::resolve_method(&method,self)}else{equality::resolve_method(&method)}}
    fn fields(&mut self,d:Handle)->Result<Delegate,String>{self.delegates.get(&d).cloned().ok_or("Equality actual allocated delegate fields unproduced".into())}
    fn barrier(&mut self,d:Handle,_:Option<Handle>)->Result<(),String>{
        let slot=equality::ConstructorHost::fields(self,d)?.source_target_slot_address;self.equality_barrier.apply(&slot)
    }
    fn parameter_count(&mut self,m:Option<Handle>)->Result<u8,String>{equality::known(&self.callable(m)?.parameter_count,"MethodInfo count+52")}
    fn is_static(&mut self,m:Option<Handle>)->Result<u32,String>{equality::is_static(&self.callable(m)?)}
    fn extra_flags(&mut self,m:Option<Handle>)->Result<u8,String>{equality::known(&self.callable(m)?.extra_flags,"MethodInfo flags+53")}
}
impl equality::InvokeHost for Arena{
    fn base_pointer(&mut self,target:Option<Handle>)->Result<Option<equality::Code>,String>{
        let target=nn(target,"static-two driver invoke target before +10")?;
        let d=self.delegates.get(&target).ok_or("Equality actual static-two invoke target record unproduced")?;
        known(&d.base_pointer,"invoke target function+10")
    }
    fn static_call(&mut self,code:Option<equality::Code>,left:i32,right:i32,_:Option<Handle>)->Result<u32,String>{
        match code{
            Some(equality::PLAYER_SIDE_EQUALS)=>Ok(equality::player_side_equals(left,right)),
            _=>Err(format!("Equality actual static callable {code:?} Host pending; PlayerSideEquality binding is not inferred")),
        }
    }
}

impl crate::life_dictionary_ctor::Host for Arena{
    fn table(&mut self,m:Handle)->Result<Handle,String>{Host::table(self,m)}
    fn class_table(&mut self,c:Handle)->Result<Handle,String>{Host::class_table(self,c)}
    fn entry(&mut self,t:Handle,o:u32)->Result<Handle,String>{Host::entry(self,t,o)}
    fn method_class(&mut self,m:Handle)->Result<Option<Handle>,String>{Host::method_class(self,m)}
    fn resolve(&mut self,m:Handle,o:u32,reload:bool)->Result<Handle,String>{resolve(m,o,reload,self)}
    fn class_flags(&mut self,c:Handle)->Result<u8,String>{known(&self.classes.get(&c).ok_or("Life Dictionary actual class record unproduced")?.flags,"class flags+136")}
    fn setup_class(&mut self,c:Handle)->Result<Handle,String>{if self.native_source.get(){managed::setup(c,self)}else{Err("Life Dictionary runtime type setup2367d08 Host pending".into())}}
    fn initialized(&mut self,c:Handle)->Result<i32,String>{known(&self.classes.get(&c).ok_or("Life Dictionary actual class record unproduced")?.initialized,"class initialized+e0")}
    fn initialize(&mut self,c:Handle)->Result<(),String>{if self.native_source.get(){managed::initialize(c,self)}else{Err("Life Dictionary runtime class initialization23ca958/cctor Host pending".into())}}
    fn static_reference(&mut self,c:Handle)->Result<Option<Handle>,String>{known(&self.static_record(c)?.reference,"actual static+0 reference")}
    fn write_static_reference(&mut self,c:Handle,v:Option<Handle>)->Result<(),String>{self.static_record(c)?.reference.write(v);Ok(())}
    fn static_barrier(&mut self,c:Handle,_:Option<Handle>)->Result<(),String>{let address=self.static_record(c)?.address;self.equality_barrier.apply(&address)}
    fn write_items(&mut self,r:Option<Handle>,v:Option<Handle>)->Result<(),String>{let r=nn(r,"base List receiver at items write")?;self.object(r)?.items.write(v);Ok(())}
    fn write_equality(&mut self,r:Handle,v:Handle)->Result<(),String>{self.object(r)?.equality.write(Some(v));Ok(())}
    fn barrier(&mut self,r:Handle,o:u32,_:Option<Handle>)->Result<(),String>{
        let f=self.object(r)?;let address=match o{0x10=>f.items_address,0x28=>f.equality_address,_=>return Err("Life Dictionary unimplemented reference slot".into())};self.equality_barrier.apply(&address)
    }
    fn memory_barrier(&mut self)->Result<(),String>{
        // Runtime23ca878 ->23fb554 full4+8B, dictionary-ctor-source.asm L181-183 DMB ISH/RET.
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);Ok(())
    }
    fn create_comparer(&mut self,_:Handle)->Result<Option<Handle>,String>{Err("EqualityComparer.CreateComparer06003458 actual67fdc94 full1932B source missing (need-bodies); no inferred enum comparer".into())}
    fn allocate_delegate(&mut self,c:Handle)->Result<Option<Handle>,String>{
        if !self.native_source.get(){return Err("Life Dictionary Equality actual managed allocator23ca96c Host pending".into())}
        let object=self.allocate_native_object(c)?;
        if let Some(object)=object{let fields=self.delegate(object);if let Some(address)=self.native_gc.addresses.get(&object).and_then(|f|f.read()){fields.source_target_slot_address.write(address.wrapping_add(0x20));}}Ok(object)
    }
    fn dispatch_flag(&mut self)->Result<u8,String>{known(&self.comparer_dispatch_flag,"native dispatch global via GOTc6796d0")}
    fn object_class(&mut self,o:Handle)->Result<Handle,String>{let f=self.object_classes.get(&o).ok_or("Life Dictionary actual comparer object class unproduced")?;nn(known(f,"comparer object+0 class")?,"comparer class at virtual metadata read")}
    fn normalize_vtable(&mut self,_:Handle)->Result<(),String>{Err("Life Dictionary runtime normalize vtable2368028 Host pending".into())}
    fn virtual_equals(&mut self,c:Handle)->Result<Option<Handle>,String>{known(&self.classes.get(&c).ok_or("Life Dictionary actual comparer class unproduced")?.virtual_equals,"class vslot8 MethodInfo+1c8")}
    fn delegate_ctor(&mut self,r:Handle,t:Handle,m:Option<Handle>,_:Handle)->Result<(),String>{self.construct_equality(Some(r),Some(t),m)}
}

impl Arena{
    fn native_class(&self,c:Handle)->Result<ClassFields,String>{self.classes.get(&c).cloned().ok_or("native ObjectNew actual class record unproduced".into())}
    fn native_header(&self,o:Handle)->Result<Known<Option<Handle>>,String>{self.object_classes.get(&o).cloned().ok_or("native GC actual object/header record unproduced".into())}
}
impl managed::ClassHost for Arena{
    fn flags136(&mut self,c:Handle)->Result<u8,String>{known(&self.native_class(c)?.flags,"native class flags+136")}
    fn cold_metadata(&mut self,_:Handle)->Result<(),String>{Err("Life Dictionary runtime type setup2367d08 cold metadata23acc90 lock/InitLocked23af0cc Host pending".into())}
    fn error_index(&mut self,c:Handle)->Result<u32,String>{known(&self.native_class(c)?.error_index,"native class error handle+d8")}
    fn raise_type_error(&mut self,_:u32)->Result<(),String>{Err("native TypeSetup exception handle237308c/raise23e9ac8 Host pending".into())}
    fn initialized(&mut self,c:Handle)->Result<i32,String>{known(&self.native_class(c)?.initialized,"native class initialized+e0")}
    fn cold_class_init(&mut self,_:Handle)->Result<(),String>{Err("Life Dictionary runtime class initialization23ca958/23a8620 cold lock/cctor/exception Host pending".into())}
    fn generic_class(&mut self,c:Handle)->Result<Option<Handle>,String>{known(&self.native_class(c)?.generic,"native class generic+60")}
    fn nullable_class(&mut self,c:Handle)->Result<Option<Handle>,String>{known(&self.native_class(c)?.nullable_underlying,"native nullable class+40")}
}
impl managed::ObjectHost for Arena{
    fn descriptor(&mut self,c:Handle)->Result<Option<Handle>,String>{known(&self.native_class(c)?.descriptor,"native class descriptor+8")}
    fn instance_size(&mut self,c:Handle)->Result<u32,String>{known(&self.native_class(c)?.instance_size,"native class instance size+f8")}
    fn typed_gc(&mut self,s:u64,c:Handle)->Result<Option<Handle>,String>{managed::typed_gc(s,c,self)}
    fn atomic_gc(&mut self,_:u64)->Result<Option<Handle>,String>{Err("native GC atomic241ecc8/2421164 Host pending".into())}
    fn nonreference_gc(&mut self,_:Handle)->Result<Option<Handle>,String>{Err("native ObjectNew nonreference2381758/GC241eef4 zero-memory Host pending; body available, no inferred zero payload".into())}
    fn write_header(&mut self,o:Option<Handle>,c:Handle)->Result<(),String>{let o=nn(o,"ObjectNew class header store")?;self.native_header(o)?.write(Some(c));Ok(())}
    fn increment_objects(&mut self)->Result<(),String>{let v=known(&self.native_gc.object_count,"native allocated-object counter via GOTc6ae120")?;self.native_gc.object_count.write(v.wrapping_add(1));Ok(())}
    fn flags137(&mut self,c:Handle)->Result<u8,String>{known(&self.native_class(c)?.flags137,"native class flags+137")}
    fn finalizer(&mut self,_:Option<Handle>)->Result<(),String>{Err("native object finalizer registration2373a0c Host pending".into())}
    fn tracker_flag(&mut self)->Result<u8,String>{known(&self.native_gc.tracker_flag,"native tracking global via GOTc5f62e0")}
    fn track(&mut self,_:Option<Handle>,_:Handle)->Result<(),String>{Err("native object tracking callback23ec098 Host pending".into())}
}
impl managed::GcHost for Arena{
    fn large_padding(&mut self)->Result<i32,String>{known(&self.native_gc.large_padding,"GC signed large-size padding ce8df90")}
    fn lock_enabled(&mut self)->Result<u32,String>{known(&self.native_gc.lock_enabled,"GC lock-enabled cecad88")}
    fn lock_word(&mut self)->Result<u64,String>{known(&self.native_gc.lock_word,"GC raw eight-byte lock cecad90")}
    fn write_lock_word(&mut self,v:u64)->Result<(),String>{self.native_gc.lock_word.write(v);Ok(())}
    fn wait_lock(&mut self)->Result<(),String>{Err("native GC contended lock2419a94 Host pending after byte exchange".into())}
    fn size_index(&mut self,s:u64)->Result<u64,String>{let f=self.native_gc.size_indices.get(&s).ok_or("native GC actual size-index entry unproduced")?;known(f,"GC size-index table cecf0d0")}
    fn free_list(&mut self)->Result<Option<Handle>,String>{known(&self.native_gc.free_list,"GC actual free-list array pointer cecad80")}
    fn free_head(&mut self,t:Handle,i:u64)->Result<Option<Handle>,String>{let f=self.native_gc.free_heads.get(&(t,i)).ok_or("native GC free-list head entry unproduced")?;known(f,"GC actual free-list head")}
    fn header(&mut self,o:Handle)->Result<Option<Handle>,String>{known(&self.native_header(o)?,"GC free-node next/header+0")}
    fn write_free_head(&mut self,t:Handle,i:u64,v:Option<Handle>)->Result<(),String>{self.native_gc.free_heads.get(&(t,i)).ok_or("native GC free-list entry missing at write")?.write(v);Ok(())}
    fn statistic(&mut self)->Result<u64,String>{known(&self.native_gc.statistic,"GC raw statistic cece040")}
    fn write_statistic(&mut self,v:u64)->Result<(),String>{self.native_gc.statistic.write(v);Ok(())}
    fn write_header(&mut self,o:Option<Handle>,c:Handle)->Result<(),String>{managed::ObjectHost::write_header(self,o,c)}
    fn object_barrier(&mut self,o:Handle)->Result<(),String>{let address=self.native_gc.addresses.get(&o).cloned().unwrap_or_default();self.equality_barrier.apply(&address)}
    fn slow_allocate(&mut self,size:u64,_:Handle)->Result<Option<Handle>,String>{if !self.native_gc_slow_source.get(){return Err("native typed GC slow prelude2419dc0/allocation2419e9c/adjust2419e44 source 已删除的旧路径 disabled".into())}crate::native_gc_slow::typed_slow(size,self)}
    fn out_of_memory_callback(&mut self)->Result<Option<equality::Code>,String>{known(&self.native_gc.oom_callback,"GC out-of-memory callback ce8dfa8")}
    fn out_of_memory(&mut self,_:Option<equality::Code>,_:u64)->Result<Option<Handle>,String>{Err("native GC out-of-memory callback via ce8dfa8 Host pending".into())}
}
impl managed::PointerHost for Arena{
    fn config_2f0(&mut self)->Result<Option<Handle>,String>{
        let c=nn(known(&self.native_gc.resolver_config,"resolver236080c actual config via GOTc668338")?,"resolver config before+2f0")?;
        known(self.native_gc.configs.get(&c).ok_or("native resolver actual config record unproduced")?,"resolver config+2f0")
    }
}

// Controller/Common allocator dependency. Exact original
// native-gc-slow-source.asm L87-239; the same headers, lists, lock and statistic
// as typed GC's fast path. Registration never produces a kind or empty list.
impl Arena{
    fn gc_kind(&self,kind:i32)->Result<&NativeGcKind,String>{self.native_gc.kinds.get(&kind).ok_or("native GC actual signed-kind descriptor ce8e048 unproduced".into())}
}
impl crate::native_gc_slow::Host for Arena{
    fn epoch(&mut self)->Result<u64,String>{known(&self.native_gc.epoch,"GC epoch cecadc0")}
    fn observed_epoch(&mut self)->Result<u64,String>{known(&self.native_gc.observed_epoch,"GC observed epoch cecbec8")}
    fn write_observed_epoch(&mut self,v:u64)->Result<(),String>{self.native_gc.observed_epoch.write(v);Ok(())}
    fn collection_enabled(&mut self)->Result<u32,String>{known(&self.native_gc.collection_enabled,"GC collection enable cecadc8")}
    fn lock_enabled(&mut self)->Result<u32,String>{managed::GcHost::lock_enabled(self)}
    fn lock_word(&mut self)->Result<u64,String>{managed::GcHost::lock_word(self)}
    fn write_lock_word(&mut self,v:u64)->Result<(),String>{managed::GcHost::write_lock_word(self,v)}
    fn wait_lock(&mut self)->Result<(),String>{managed::GcHost::wait_lock(self)}
    fn collect_before_allocation(&mut self)->Result<(),String>{Err("native GC collector241e108 Host pending (full220B available)".into())}
    fn typed_kind(&mut self)->Result<i32,String>{known(&self.native_gc.typed_kind,"GC actual typed kind cecad78")}
    fn large_padding(&mut self)->Result<i32,String>{managed::GcHost::large_padding(self)}
    fn size_index(&mut self,s:u64)->Result<u64,String>{managed::GcHost::size_index(self,s)}
    fn kind_table(&mut self,k:i32)->Result<Option<Handle>,String>{known(&self.gc_kind(k)?.free_list,"GC actual signed-kind free-list+0")}
    fn free_head(&mut self,t:Handle,i:u64)->Result<Option<Handle>,String>{managed::GcHost::free_head(self,t,i)}
    fn header(&mut self,o:Handle)->Result<Option<Handle>,String>{managed::GcHost::header(self,o)}
    fn write_free_head(&mut self,t:Handle,i:u64,v:Option<Handle>)->Result<(),String>{managed::GcHost::write_free_head(self,t,i,v)}
    fn clear_header(&mut self,o:Handle)->Result<(),String>{self.native_header(o)?.write(None);Ok(())}
    fn statistic(&mut self)->Result<u64,String>{managed::GcHost::statistic(self)}
    fn write_statistic(&mut self,v:u64)->Result<(),String>{managed::GcHost::write_statistic(self,v)}
    fn auxiliary(&mut self,k:i32)->Result<Option<Handle>,String>{known(&self.gc_kind(k)?.auxiliary,"GC actual signed-kind auxiliary+8")}
    fn allocate_auxiliary(&mut self,_:u64)->Result<Option<Handle>,String>{Err("native GC auxiliary allocation2418ce0 Host pending (full304B available)".into())}
    fn clear_auxiliary(&mut self,_:Handle,_:u64)->Result<(),String>{Err("native GC auxiliary memset1d4bb80/actual raw memory Host pending".into())}
    fn write_auxiliary(&mut self,k:i32,o:Handle)->Result<(),String>{self.gc_kind(k)?.auxiliary.write(Some(o));Ok(())}
    fn refill(&mut self,_:u64,_:i32)->Result<Option<Handle>,String>{Err("native GC free-list refill241e9a8 Host pending (full304B available)".into())}
    fn grow_size_map(&mut self,_:u64)->Result<(),String>{Err("native GC size-map growth2421014 body packed; exact need-bodies request".into())}
    fn collect_small(&mut self)->Result<(),String>{Err("native GC small collection2419520 Host pending (full1396B available)".into())}
    fn allocate_large(&mut self,_:u64,_:i32,_:u32)->Result<Option<Handle>,String>{Err("native GC large allocation2420fb0 body packed; exact need-bodies request".into())}
    fn stack_counter(&mut self)->Result<u32,String>{known(&self.native_gc.stack_counter,"GC stack protection counter cecbed8")}
    fn write_stack_counter(&mut self,v:u32)->Result<(),String>{self.native_gc.stack_counter.write(v);Ok(())}
    fn adjust_frame_pointer(&mut self)->Result<u64,String>{known(&self.native_gc.adjust_frame_pointer,"GC actual adjust2419e44 frame pointer")}
    fn clear_stack(&mut self,_:Option<Handle>,_:u64)->Result<Option<Handle>,String>{Err("native GC stack clear2424d10 Host pending (full108B available)".into())}
}
