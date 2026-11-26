//! Current81 BattleController GlobalBuff creation, separate from GlobalBuff behavior.
use std::num::NonZeroUsize;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Global(pub NonZeroUsize);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Factory(pub NonZeroUsize);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct ListId(NonZeroUsize);

// Shared original list fields/typed array host. Allocation of an arena record
// is not original CLR zeroing, empty array, class or successful construction.
pub use crate::global_buff_list::List;
#[derive(Default)]
pub struct Store {
    lists:Vec<List>,
    pub arrays:crate::global_buff_list::Arena,
    pub vector_metadata:VectorMetadata,
    pub list:Option<Option<ListId>>,pub factory:Option<Option<Factory>>,
}
impl Store {
    pub fn allocate(&mut self)->ListId{self.lists.push(List::default());ListId(NonZeroUsize::new(self.lists.len()).unwrap())}
    pub fn construct(&mut self,id:ListId)->Result<(),String>{let list=self.get(id)?.clone();list.construct(&mut self.arrays)}
    pub fn assign(&mut self,id:ListId)->Result<(),String>{self.get(id)?;self.list=Some(Some(id));Ok(())}
    pub fn get(&self,id:ListId)->Result<&List,String>{self.lists.get(id.0.get()-1).ok_or("Controller GlobalBuff list identity missing".into())}
    pub fn get_mut(&mut self,id:ListId)->Result<&mut List,String>{self.lists.get_mut(id.0.get()-1).ok_or("Controller GlobalBuff list identity missing".into())}
    pub fn current(&self)->Result<ListId,String>{self.list.ok_or("Controller m_globalBuffs+68 field producer missing")?.ok_or("Controller m_globalBuffs+68 is null".into())}
    pub fn append(&mut self,value:Global)->Result<(),String>{let id=self.current()?;let list=self.get(id)?.clone();list.add(value,&mut self.arrays)}
    pub fn factory(&self)->Result<Option<Factory>,String>{self.factory.ok_or(
        "BattleController.get_factory0600fc00: _factory+38 scene field binding Host missing".into())}
}

pub trait FieldHost {
    type List:Copy;
    fn allocate(&mut self)->Result<Option<Self::List>,String>;
    fn construct(&mut self,list:Self::List)->Result<(),String>;
    fn assign(&mut self,list:Self::List)->Result<(),String>;
}
///  ASM L245-258 / ARM259c8ec..259c920: new List<GlobalBuff>, ctor, write +68.
/// Its List ctor/mscorlib shared71b971c installs the empty backing;
/// size/version require their independent allocation writer; never default0.
pub fn initialize_field(h:&mut impl FieldHost)->Result<(),String>{
    let list=h.allocate()?.ok_or("Controller.ctor null GlobalBuff list allocation")?;
    h.construct(list)?;h.assign(list)
}

pub trait Host {
    type Data:Clone;
    fn enter(&mut self,token:u32)->Result<(),String>;
    /// Common actual GlobalBuffData SafeCount MethodSpec.
    fn count(&mut self)->Result<i32,String>;
    fn factory(&mut self)->Result<Option<Factory>,String>;
    fn item(&mut self,index:i32)->Result<Option<Self::Data>,String>;
    fn key(&mut self,data:&Self::Data)->Result<Option<String>,String>;
    fn create(&mut self,factory:Factory,key:Option<&str>)->Result<Option<Global>,String>;
    fn unity_null(&mut self,object:Option<Global>)->Result<bool,String>;
    fn log_failure(&mut self,data:Option<&Self::Data>)->Result<(),String>;
    fn on_init(&mut self,object:Global,data:Option<&Self::Data>)->Result<(),String>;
    /// Reread Controller+68 after OnInit; never capture its old list handle.
    fn append(&mut self,object:Global)->Result<(),String>;
}

///  C L65-172 / ASM L863-1085: cached initial count, fresh factory and TWO indexer
/// reads each iteration. Unity-null logs and skips init/add, then continues.
pub fn create_all(h:&mut impl Host)->Result<(),String>{
    h.enter(0x0600fd1b)?;
    let count=h.count()?;
    for i in 0..count {
        let factory=h.factory()?;
        let data=h.item(i)?.ok_or("Controller bulk null GlobalBuffData")?;
        let factory=factory.ok_or("Controller bulk null BattleFactory")?;
        let key=h.key(&data)?;
        let object=h.create(factory,key.as_deref())?;
        let null=h.unity_null(object)?;
        let fresh=h.item(i)?;
        if null {h.log_failure(fresh.as_ref())?;}
        else {
            let object=object.ok_or("Controller bulk raw null GlobalBuff after Unity check")?;
            h.on_init(object,fresh.as_ref())?;h.append(object)?;
        }
    }
    Ok(())
}

///  C L54-113 / ASM L1086-1217: unlike bulk, Unity-null logs but raw NONNULL still
/// receives OnInit and is appended. A raw null logs then raises, not success.
pub fn create_one<D:Clone,H:Host<Data=D>>(data:Option<&D>,h:&mut H)->Result<Global,String>{
    h.enter(0x0600fd1c)?;
    let factory=h.factory()?;
    let data=data.ok_or("Controller single null GlobalBuffData")?;
    let factory=factory.ok_or("Controller single null BattleFactory")?;
    let key=h.key(data)?;
    let object=h.create(factory,key.as_deref())?;
    if h.unity_null(object)?{h.log_failure(Some(data))?;}
    let object=object.ok_or("Controller single raw null GlobalBuff after logging")?;
    h.on_init(object,Some(data))?;h.append(object)?;Ok(object)
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum VectorLiteral{One,Zero}
#[derive(Default)]
pub struct VectorMetadata{pub one:crate::buff_binding::Known<u8>,pub zero:crate::buff_binding::Known<u8>}
pub trait VectorMetadataHost{
    fn once(&mut self,which:VectorLiteral)->Result<u8,String>;
    fn resolve_vector3(&mut self)->Result<(),String>;
    fn write_once(&mut self,which:VectorLiteral,value:u8)->Result<(),String>;
}
///  ARM2869c30..9c50 and2869c88..9ca8: two independent raw
/// byte flags. A resolver failure leaves its flag unchanged; no static read.
pub fn prepare_vector(which:VectorLiteral,h:&mut impl VectorMetadataHost)->Result<(),String>{
    if h.once(which)?==0{h.resolve_vector3()?;h.write_once(which,1)?;}Ok(())
}
pub trait FactoryHost {
    type Transform:Copy;
    fn enter(&mut self)->Result<(),String>;
    fn path(&mut self,key:Option<&str>)->Result<String,String>;
    fn resource_class(&mut self)->Result<(),String>;
    fn pool_allocate(&mut self,path:&str)->Result<Option<Global>,String>;
    fn unity_class(&mut self)->Result<(),String>;
    fn unity_null(&mut self,object:Option<Global>)->Result<bool,String>;
    fn transform(&mut self,object:Global)->Result<Option<Self::Transform>,String>;
    fn parent(&mut self)->Result<Option<Self::Transform>,String>;
    fn set_parent(&mut self,transform:Self::Transform,parent:Option<Self::Transform>)->Result<(),String>;
    fn vector_metadata(&mut self,which:VectorLiteral)->Result<(),String>;
    fn one(&mut self)->Result<[u32;3],String>;
    fn set_scale(&mut self,transform:Self::Transform,value:[u32;3])->Result<(),String>;
    fn zero(&mut self)->Result<[u32;3],String>;
    fn set_position(&mut self,transform:Self::Transform,value:[u32;3])->Result<(),String>;
}
pub trait PathHost {
    fn file_util_class(&mut self)->Result<(),String>;
    fn prefix(&mut self)->Result<String,String>;
    fn combine(&mut self,prefix:&str,key:Option<&str>)->Result<String,String>;
}
///  ASM L1369-1396 / ARM2869d24..2869d50: FileUtil class init, then
/// original literal, then Common Combine. No case-folding here.
pub fn global_buff_path(key:Option<&str>,h:&mut impl PathHost)->Result<String,String>{
    h.file_util_class()?;let prefix=h.prefix()?;h.combine(&prefix,key)
}
///  ASM L1248-1368 / ARM2869b8c..2869cd0: path, PoolManager allocation,
/// Unity-null, then THREE distinct transform reads/parent/scale/position.
/// Parent/null root and Vector3 data must come from the actual Host.
pub fn factory_create(key:Option<&str>,h:&mut impl FactoryHost)->Result<Option<Global>,String>{
    h.enter()?;
    let path=h.path(key)?;
    h.resource_class()?;
    let object=h.pool_allocate(&path)?;
    h.unity_class()?;
    if h.unity_null(object)?{return Ok(None);}
    let object=object.ok_or("BattleFactory raw null GlobalBuff after Unity check")?;
    let t=h.transform(object)?.ok_or("BattleFactory first null Transform")?;
    let parent=h.parent()?;h.set_parent(t,parent)?;
    //  current loaded-C L68-94 / ARM2869c2c..9c54 and
    // 2869c84..9cac: distinct metadata/once requests precede null checks.
    // Raw Vector3 static reads follow each check, never hidden in prepare.
    let t=h.transform(object)?;h.vector_metadata(VectorLiteral::One)?;
    let t=t.ok_or("BattleFactory second null Transform")?;
    let one=h.one()?;h.set_scale(t,one)?;
    let t=h.transform(object)?;h.vector_metadata(VectorLiteral::Zero)?;
    let t=t.ok_or("BattleFactory third null Transform")?;
    let zero=h.zero()?;h.set_position(t,zero)?;Ok(Some(object))
}
