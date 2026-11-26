//! Rune.VerifyMapTag, not the full Rune manager lifecycle.
use serde_json::Value;

pub(crate) fn enabled()->bool{false}
pub(crate) fn is_key(key:&str)->bool{key=="filter_map_tag"}

pub(crate) fn from_rune(raw:&Value,map:Option<&Value>)->Result<bool,String>{
    // A new native projection may not consume a historical ASCII transport.
    // Enable the shared block4096 independently from map2048 to test it.
    {
        return Err("Rune map tag: shared comparison block is rolled back (4096)".into());
    }

}

pub(crate) fn from_rune_with(raw:&Value,map:Option<&Value>,
    compare:&mut impl FnMut(&str,&str)->Result<bool,String>)->Result<bool,String>{
    let board=raw["blackboard"].as_array().ok_or("Rune map tag: blackboard source missing")?;
    // InitIfNot / masks precede ALL filter queries and
    // VerifySelf, even if the eventual map filter is null or the map is null.
    for key in crate::rune_filters::MASK_KEYS {
        if crate::rune_filters::try_string_with(Some(board),key,compare)?.is_some(){
            return Err(format!("Rune map tag: additional {key} mask Host unresolved"));
        }
    }
    let mut filters=crate::rune_filters::Filters::default();
    filters.populate_with(Some(board),compare)?;
    verify(filters.lists[12].as_deref(),map)
}

/// None map means missing Host context; Some(Null) is a known native null.
pub(crate) fn verify(filter:Option<&[String]>,map:Option<&Value>)->Result<bool,String>{
    //  ARM02c88888..94: map-null OR filter-null returns true.
    // A missing context is harmless only when all possible maps give true.
    if filter.is_none() || map.is_some_and(Value::is_null){return Ok(true);}
    let map=map.ok_or("Rune map tag: MapData context missing")?;
    let filter=filter.unwrap();
    let object=map.as_object().ok_or("Rune map tag: MapData is not an object/null")?;
    // 02c888ac..b4 checks Count before reading map.tags. Nonnull empty
    // filter is false, unlike the null filter above.
    for value in filter {
        let tags=object.get("tags").ok_or("Rune map tag: MapData.tags source missing")?;
        // Common generic06392dbc..2e70: null collection is false.
        if tags.is_null(){continue;}
        let tags=tags.as_array().ok_or("Rune map tag: tags is not String[]/null")?;
        for tag in tags {
            match tag {
                Value::Null=>{},
                // MapData.tags is String. Array shared05f5b414
                // calls +140/slot0 -> String.Equals(object) (metadata;
                // virtual-dispatch does not enumerate this BCL receiver). Equals at
                // 08b9155c..84 compares length then raw UTF16 bytes through
                // SpanHelpers.SequenceEqual: exact, no culture fold.
                Value::String(tag) if tag==value=>return Ok(true),
                Value::String(_)=>{},
                _=>return Err("Rune map tag: tag is not a native string/null".into()),
            }
        }
    }
    Ok(false)
}
