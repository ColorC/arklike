//! GlobalBuff ordinary Blackboard/add-times/source dispatch ring, current81.
//! Initialized prefab/TargetOptions and source callbacks are prerequisites.
//! Native target-map registration remains a separate, fallible Host.
use std::{cell::{Cell,RefCell},collections::BTreeMap};
use serde_json::Value;
use crate::rune_blackboard as bb;

#[derive(Debug)]
pub(crate) struct State {
    pub blackboard: RefCell<Option<Vec<Value>>>,
    pub limit: Cell<i32>,
    counts: RefCell<BTreeMap<String,i32>>,
}

impl State {
    ///  L37-48 / ctor L35-45: null stays null; a present
    /// list is copied in order, including duplicate/null keys and strings.
    ///  L127-140: initialized options precede GetIntOrDefault(-1),
    /// then Clear the existing dictionaries. This is that ordinary suffix,
    /// not the Factory/whole OnInit lifecycle or an invented source callback.
    pub fn initialized(board:Option<Vec<Value>>)->Result<Self,String>{
        Self::initialized_with(board,&mut bb::same_key)
    }
    pub fn initialized_with(board:Option<Vec<Value>>,
        compare:&mut impl FnMut(&str,&str)->Result<bool,String>)->Result<Self,String>{
        let limit=match &board {
            None=>-1,
            Some(rows)=>match bb::try_integer_with(rows,"add_times",compare)? {
                Some(value)=>value as i32,None=>-1,
            },
        };
        Ok(Self{blackboard:RefCell::new(board),limit:Cell::new(limit),counts:RefCell::new(BTreeMap::new())})
    }

    ///  L41-63: nonpositive means unlimited, and must not even read
    /// the Unit id. With a positive limit, ContainsKey precedes a fresh id
    /// getter and TryGetValue(out=0), whose success bool is ignored.
    fn verify_times(&self,h:&mut impl Host)->Result<bool,String>{
        if self.limit.get()<=0{return Ok(true);}
        let first=h.entity_id()?;
        let contains=self.counts.borrow().contains_key(&first);
        if !contains{return Ok(true);}
        let second=h.entity_id()?;
        let value=self.counts.borrow().get(&second).copied().unwrap_or(0);
        Ok(value<self.limit.get())
    }

    ///  L76-100: after the complete buff loop, including all-null
    /// AddBuff results, positive limits count ONE call (not one buff). A
    /// thrown dependency skips this suffix and preserves previous effects.
    fn count_call(&self,h:&mut impl Host)->Result<(),String>{
        if self.limit.get()<1{return Ok(());}
        let first=h.entity_id()?;
        let contains=self.counts.borrow().contains_key(&first);
        let second=h.entity_id()?;
        let value=if contains {
            self.counts.borrow().get(&second).copied().ok_or("GlobalBuff count Dictionary indexer key missing")?.wrapping_add(1)
        }else{1};
        self.counts.borrow_mut().insert(second,value);Ok(())
    }

    ///  L59-177 ordinary base method. +240 -> slot16 ->
    /// GlobalBuff._VerifyTarget (virtual-dispatch). isInit is unused by this
    /// base body; derived overrides must dispatch separately.
    pub fn try_add(&self,h:&mut impl Host)->Result<(),String>{
        self.try_add_with(h,&mut bb::same_key)
    }
    pub fn try_add_with(&self,h:&mut impl Host,
        compare:&mut impl FnMut(&str,&str)->Result<bool,String>)->Result<(),String>{
        // IsNullOrEmpty<Object> VA0639c2f8 (208B), used as BuffData.
        // Known null is empty here; null after a callback in the loop throws.
        if matches!(h.buffs_len()?,None|Some(0)){return Ok(());}
        if !h.verify_target()?{return Ok(());}
        let board=self.blackboard.borrow().clone();
        if !h.verify_extra(board.as_deref())?{return Ok(());}
        if !self.verify_times(h)?{return Ok(());}
        let mut i=0;
        loop {
            let len=h.buffs_len()?.ok_or("GlobalBuff null _buffs after validation/callback")?;
            if i>=len{return self.count_call(h);}
            // L102-119 initializes false and queries for EACH buff; an
            // absent/null Blackboard is different from an unresolved key.
            let owner_source={
                let board=self.blackboard.borrow();
                match board.as_deref(){
                    None=>false,
                    Some(rows)=>bb::try_bool_with(rows,"set_owner_as_source",compare)?.unwrap_or(false),
                }
            };
            let board=self.blackboard.borrow().clone();
            if let Some(buff)=h.add_buff(i,owner_source,board.as_deref())? {
                // L120-175: Entity -> native ObjectPtr, target dictionary,
                // Buff.instanceUid. Never replace these by UID/alive.
                h.record_buff(buff)?;
            }
            i+=1;
        }
    }

    #[cfg(all(test, feature = "repo-tests"))]
    pub fn count(&self,id:&str)->Option<i32>{self.counts.borrow().get(id).copied()}

    /// PC91 GlobalBuff.OnRemoved760820 clears cached-added-units only when
    /// the initialized positive limit enabled that dictionary's consumer.
    pub(crate) fn on_removed(&self) {
        if self.limit.get()>0 {self.counts.borrow_mut().clear();}
    }
}

/// Every method is a potentially failing source dependency. Buff handles
/// here identify returned simulator objects, not native instanceUid values.
pub(crate) trait Host {
    fn buffs_len(&mut self)->Result<Option<usize>,String>;
    fn verify_target(&mut self)->Result<bool,String>;
    fn verify_extra(&mut self,board:Option<&[Value]>)->Result<bool,String>;
    fn entity_id(&mut self)->Result<String,String>;
    fn add_buff(&mut self,index:usize,owner_source:bool,board:Option<&[Value]>)->Result<Option<u32>,String>;
    fn record_buff(&mut self,buff:u32)->Result<(),String>;
}
