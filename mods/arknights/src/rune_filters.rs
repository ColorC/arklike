//! RuneData filter-list production, independent of the remaining Rune manager.
use serde_json::Value;

//  L43-81: literal key -> Selector field, in call order.
pub(crate) const KEYS: [&str;13] = [
    "char","char_exclude","enemy","enemy_exclude","action_hidden_group",
    "enemy_level_type","skill","tile","tag","filter_tag","filter_tag_exclude",
    "sub_profession_exclude","filter_map_tag",
];
pub(crate) const MASK_KEYS: [&str;4] = ["profession","buildable","player_side","side"];

#[derive(Clone,Debug,Default,PartialEq)]
pub(crate) struct Filters {
    // A new Selector's reference fields are null. Empty List is distinct.
    pub(crate) lists: [Option<Vec<String>>;13],
}

/// Blackboard.TryGetString L42-63 scans all rows in order, comparing
/// keys with ignoreCase, and returns the first matching NONEMPTY valueStr.
/// An earlier empty value does not hide a later nonempty duplicate.
pub(crate) fn try_string<'a>(board:Option<&'a [Value]>,key:&str)->Result<Option<&'a str>,String>{
    {try_string_with(board,key,&mut ascii_string_key)}
}

pub(crate) fn try_string_with<'a>(board:Option<&'a [Value]>,key:&str,
    compare:&mut impl FnMut(&str,&str)->Result<bool,String>)->Result<Option<&'a str>,String>{
    if key.is_empty(){return Ok(None);}
    let Some(board)=board else{return Ok(None)};
    for row in board {
        let raw=row.get("key").ok_or("Rune filter: blackboard key source missing")?;
        if raw.is_null(){continue;}
        let name=raw.as_str().ok_or("Rune filter: blackboard key is not a native string")?;
        //  L47-48 -> mscorlib; the same contract

        if !compare(name,key)?{continue;}
        match row.get("valueStr").ok_or_else(||format!("Rune filter {key}: valueStr source missing"))? {
            Value::Null=>{},
            Value::String(s) if !s.is_empty()=>return Ok(Some(s)),
            Value::String(_)=>{},
            _=>return Err(format!("Rune filter {key}: valueStr is not a native string/null")),
        }
    }
    Ok(None)
}

impl Filters {
    pub(crate) fn populate(&mut self,board:Option<&[Value]>)->Result<(),String>{
        {self.populate_with(board,&mut ascii_string_key)}
    }

    pub(crate) fn populate_with(&mut self,board:Option<&[Value]>,
        compare:&mut impl FnMut(&str,&str)->Result<bool,String>)->Result<(),String>{
        //  L45-81: preserve the thirteen calls' write/error prefix.
        for (i,key) in KEYS.iter().enumerate(){self.populate_one_with(i,board,key,compare)?;}
        Ok(())
    }

    pub(crate) fn populate_one(&mut self,index:usize,board:Option<&[Value]>,key:&str)->Result<(),String>{
        {self.populate_one_with(index,board,key,&mut ascii_string_key)}
    }

    pub(crate) fn populate_one_with(&mut self,index:usize,board:Option<&[Value]>,key:&str,
        compare:&mut impl FnMut(&str,&str)->Result<bool,String>)->Result<(),String>{
        //  L41-64: failed TryGetString/BBnull clears the existing list.
        // GlobalDefaults ARM09502b24..58 creates char[1] {'|'} and
        // stores DEFAULT_SEPARATOR+10. Split uses RemoveEmptyEntries1.
        match try_string_with(board,key,compare)? {
            None=>self.lists[index]=None,
            Some(s)=>{
                let values=s.split('|').filter(|v|!v.is_empty()).map(str::to_owned);
                // Existing list AddRange; otherwise new List(values). Do not
                // trim, sort, deduplicate or collapse Some(empty) into null.
                if let Some(list)=&mut self.lists[index]{list.extend(values);}
                else{self.lists[index]=Some(values.collect());}
            }
        }
        Ok(())
    }
}

pub(crate) fn is_filter_key(key:&str)->bool{
    {KEYS.iter().any(|k|k.eq_ignore_ascii_case(key))}
}

/// CollectionExtensions.ContainsItem L44-79, ignoreCase=true.
/// Rune.Verify L65-80 calls include before exclude. This overload
/// uses the bool String.Compare overload and its unresolved culture dispatch,
/// unlike generic ContainsItem's exact String.Equals chain.
pub(crate) fn contains_item(list:&[String],item:&str)->Result<bool,String>{
    {contains_item_with(list,item,&mut ascii_list_item)}
}

pub(crate) fn contains_item_with(list:&[String],item:&str,
    compare:&mut impl FnMut(&str,&str)->Result<bool,String>)->Result<bool,String>{
    for value in list {
        if compare(value,item)?{return Ok(true);}
    }
    Ok(false)
}

// 假设： e69f5a41 compatibility transports, selected only by the

// these are not a locale-independent implementation of String.Compare.
fn ascii_string_key(a:&str,b:&str)->Result<bool,String>{
    if !a.is_ascii(){return Err("Rune filter: Unicode key comparison Host unresolved".into());}
    Ok(a.eq_ignore_ascii_case(b))
}
fn ascii_list_item(a:&str,b:&str)->Result<bool,String>{
    if !a.is_ascii() || !b.is_ascii(){return Err("Rune filter: Unicode ContainsItem comparison Host unresolved".into());}
    Ok(a.eq_ignore_ascii_case(b))
}
