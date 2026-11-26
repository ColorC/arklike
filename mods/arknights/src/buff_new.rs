//! Ordinary BuffContainer.NewBuff control flow; each native child is fallible.
//! A loaned Buff is not automatically returned on an exception in this method.
pub trait Host {
    type Buff: Copy; type Pool: Copy; type Entity: Copy; type List: Copy;
    type Pointer; type Registry: Copy; type Group: Copy;
    fn enter(&mut self)->Result<(),String>;
    fn check_finished(&mut self)->Result<(),String>;
    fn abnormal_anti(&mut self)->Result<bool,String>;
    fn levitate_condition(&mut self)->Result<bool,String>;
    fn ground_bound_condition(&mut self)->Result<bool,String>;
    fn source_unity_nonnull(&mut self)->Result<bool,String>;
    fn source(&mut self)->Result<Option<Self::Entity>,String>;
    fn owner(&mut self)->Result<Option<Self::Entity>,String>;
    fn abnormal(&mut self,entity:Self::Entity,flag:u32)->Result<bool,String>;
    fn pool(&mut self)->Result<Option<Self::Pool>,String>;
    fn loan(&mut self,pool:Self::Pool)->Result<Option<Self::Buff>,String>;
    fn reset(&mut self,buff:Self::Buff)->Result<(),String>;
    fn custom_effect_empty(&mut self)->Result<bool,String>;
    fn override_effect(&mut self,buff:Self::Buff)->Result<(),String>;
    fn status_resistable_anti(&mut self,buff:Self::Buff)->Result<bool,String>;
    fn release(&mut self,pool:Self::Pool,buff:Self::Buff)->Result<(),String>;
    fn list(&mut self)->Result<Option<Self::List>,String>;
    fn pointer(&mut self,buff:Self::Buff)->Result<Self::Pointer,String>;
    fn add_list(&mut self,list:Self::List,pointer:Self::Pointer)->Result<(),String>;
    fn registry(&mut self)->Result<Option<Self::Registry>,String>;
    fn instance_uid(&mut self,buff:Self::Buff)->Result<u32,String>;
    fn add_registry(&mut self,registry:Self::Registry,uid:u32,buff:Self::Buff)->Result<(),String>;
    fn owner_started(&mut self,owner:Self::Entity)->Result<bool,String>;
    fn start(&mut self,buff:Self::Buff)->Result<(),String>;
    fn abnormal_anti_mask(&mut self,buff:Self::Buff)->Result<i64,String>;
    fn filter_abnormal_anti(&mut self,mask:i64)->Result<(),String>;
    fn finished(&mut self,buff:Self::Buff)->Result<bool,String>;
    fn override_key_empty(&mut self,buff:Self::Buff)->Result<bool,String>;
    fn enable(&mut self,buff:Self::Buff)->Result<(),String>;
    fn group(&mut self,buff:Self::Buff)->Result<Option<Self::Group>,String>;
    fn add_group(&mut self,group:Self::Group,buff:Self::Buff)->Result<bool,String>;
    fn buff_started(&mut self,buff:Self::Buff)->Result<bool,String>;
    fn finish_remove(&mut self,buff:Self::Buff)->Result<(),String>;
}

///  current loaded-C L52-133, full876B; buff-new-source.asm L1-219.
/// Native abnormal values37/38, owner.started+24 and buff.started+1f9 are
/// distinct fields. A missing/null input is never a successful empty collection.
pub fn run<H:Host>(h:&mut H)->Result<Option<H::Buff>,String>{
    h.enter()?;
    h.check_finished()?;
    if !h.abnormal_anti()? || !h.levitate_condition()? || !h.ground_bound_condition()? {return Ok(None);}
    if h.source_unity_nonnull()? {
        let source=h.source()?.ok_or("NewBuff source null after Unity comparison (0600ff24)")?;
        if h.abnormal(source,37)? {
            let owner=h.owner()?.ok_or("NewBuff anti owner null (0600ff24)")?;
            if h.abnormal(owner,38)? {return Ok(None);}
        }
    }
    let pool=h.pool()?.ok_or("NewBuff pool null (0600ff24)")?;
    let buff=h.loan(pool)?.ok_or("NewBuff pool returned null Buff (0600ff24)")?;
    h.reset(buff)?;
    if !h.custom_effect_empty()? {h.override_effect(buff)?;}
    if !h.status_resistable_anti(buff)? {
        // Re-read pool after Reset/anti callbacks; not necessarily the loan pool.
        let pool=h.pool()?.ok_or("NewBuff release pool null (0600ff24)")?;
        h.release(pool,buff)?;
        return Ok(None);
    }
    // L95-110: load list BEFORE converting ObjectPtr; its null check is AFTER
    // conversion. Likewise registry is loaded before the independent UID getter.
    // +1a0 -> slot6 -> SortedDoubleBufferedBuffList.Add (virtual-dispatch).
    let list=h.list()?;
    let pointer=h.pointer(buff)?;
    h.add_list(list.ok_or("NewBuff list null (0600ff24)")?,pointer)?;
    let registry=h.registry()?;
    let uid=h.instance_uid(buff)?;
    h.add_registry(registry.ok_or("NewBuff registry null (0600ff24)")?,uid,buff)?;
    let owner=h.owner()?.ok_or("NewBuff start owner null (0600ff24)")?;
    if h.owner_started(owner)? {h.start(buff)?;}
    let mask=h.abnormal_anti_mask(buff)?;
    h.filter_abnormal_anti(mask)?;
    if !h.finished(buff)? {
        if h.override_key_empty(buff)? {h.enable(buff)?;return Ok(Some(buff));}
        let group=h.group(buff)?.ok_or("NewBuff override group null (0600ff24)")?;
        if h.add_group(group,buff)? {return Ok(Some(buff));}
    } else if !h.buff_started(buff)? {return Ok(Some(buff));}
    h.finish_remove(buff)?;
    Ok(None)
}
