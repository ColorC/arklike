//! Level Rune Blackboard queries; missing transport values remain errors.
use serde_json::Value;

pub(crate) fn same_key(a:&str,b:&str)->Result<bool,String>{
    if a==b{return Ok(true);}
    // mscorlib ARM08b905d8..dc: ignoreCase bit0 ->.
    //  ARM08b903ac..d4 uses table09c4103f, whose current
    // static bytes point outside the method (no captured plaintext found).
    // CultureInfo/CompareInfo call branches exist in the same complete body;
    // their selected case and runtime collation Host are not assumed here.
    // 假设： Protected dispatch/culture dependencies are unhosted.
    // Neither an ASCII mismatch nor an ASCII case fold proves the result.
    // Equal text is reflexive (also covers Unicode/control chars); otherwise
    // propagate the missing Host. Compatibility routing is outside this
    // native value predicate; map2048 never selects comparison semantics.
    Err("Rune Blackboard: distinct-string culture comparison Host unresolved (06000265 -> 06000266)".into())
}

// e69f5a41's numeric-query transport. It is not proof of equivalence.
fn number_same_key(a:&str,b:&str)->Result<bool,String>{
    if a==b{return Ok(true);}
    if !a.is_ascii() || !b.is_ascii() || a.bytes().chain(b.bytes()).any(|c|c.is_ascii_control()){
        return Err("Rune Blackboard number: culture/string comparison Host unresolved".into());
    }
    if !a.eq_ignore_ascii_case(b){return Ok(false);}
    if a.bytes().zip(b.bytes()).any(|(x,y)|x!=y && x.eq_ignore_ascii_case(&b'i')){
        return Err("Rune Blackboard number: I/i culture comparison Host unresolved".into());
    }
    Ok(true)
}

pub(crate) fn try_integer(board:&[Value],key:&str)->Result<Option<i64>,String>{
    {try_integer_with(board,key,&mut number_same_key)}
}

pub(crate) fn try_integer_with(board:&[Value],key:&str,
    compare:&mut impl FnMut(&str,&str)->Result<bool,String>)->Result<Option<i64>,String>{
    // TryGetInt ARM041f673c/44: FRINTM / FCVTMS after the
    // shared _TryGetNumber result; retain native finite Int32 saturation.
    Ok(try_number_with(board,key,compare)?.map(|number|i64::from(crate::g3f::blackboard_int(number))))
}

pub(crate) fn try_bool_with(board:&[Value],key:&str,
    compare:&mut impl FnMut(&str,&str)->Result<bool,String>)->Result<Option<bool>,String>{
    //  L40-57 -> Common ARM09510388..3a8 (float,
    // not FP): FCMP abs(value),epsilon; CSET LS, then negate bit0.
    Ok(try_number_with(board,key,compare)?.map(|number|!crate::controller_tick::clamp::is_zero_scalar(number)))
}

pub(crate) fn try_number_with(board:&[Value],key:&str,
    compare:&mut impl FnMut(&str,&str)->Result<bool,String>)->Result<Option<f32>,String>{
    // TryGetInt ARM041f673c/44 -> _TryGetNumber L44-62.
    // The caller uses only the success arm, so the native false/out=0 is
    // represented by None; no zero is substituted for missing input data.
    if key.is_empty(){return Ok(None);}
    for row in board {
        let raw=row.get("key").ok_or("Rune Blackboard number: key source missing")?;
        if raw.is_null(){continue;}
        let name=raw.as_str().ok_or("Rune Blackboard number: key is not a string/null")?;
        if !compare(name,key)?{continue;}
        match row.get("valueStr").ok_or("Rune Blackboard number: valueStr source missing")? {
            Value::String(s) if !s.is_empty()=>continue,
            Value::Null|Value::String(_)=>{},
            _=>return Err("Rune Blackboard number: valueStr is not a string/null".into()),
        }
        let number=row.get("value").and_then(Value::as_f64)
            .ok_or("Rune Blackboard number: numeric source missing/invalid")? as f32;
        if !number.is_finite(){return Err("Rune Blackboard number: native Single transport nonfinite/outside range".into());}
        return Ok(Some(number));
    }
    Ok(None)
}
