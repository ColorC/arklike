//! ActiveBuffAbility.SetLifeTime and Buff.FetchDuration, ordinary native paths.
//! A computed lifetime is not an isAffecting result or a completed cast Host.
use crate::fp::Fp;
use serde::Deserialize;
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flags {
    #[serde(rename = "m_Enabled")]
    pub enabled: bool,
    #[serde(rename = "_ignoreInfiniteBuffCooldown")]
    pub ignore_infinite: bool,
    #[serde(rename = "_enableUpdateCooldown")]
    pub enable_update: bool,
    #[serde(rename = "_updateLifetimeWhenSpellStart")]
    pub update_on_spell: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(rename = "category")]
    pub source: String,
    pub prefab: String,
    pub path: String,
    #[serde(default, rename = "cid", alias = "path_id")]
    pub path_id: i64,
    pub ordinal: usize,
    pub flags: Flags,
    pub buffs: Value,
    pub other_fields: Value,
    pub same_object_classes: Vec<Option<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog { pub schema: String, pub records: Vec<Input> }

pub fn catalog() -> &'static Catalog {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(crate::rule_data_str!("active_buff_lifetime.json"))
        .expect("original ActiveBuffAbility lifetime inputs"))
}

pub fn find(source: &str, prefab: &str, path: &str) -> Result<&'static Input, String> {
    let prefab = crate::prefab::owner_key(prefab, path);
    let mut matches = catalog().records.iter().filter(|r| r.source == source && r.prefab == prefab && r.path == path);
    let input = matches.next().ok_or_else(|| format!("ActiveBuffAbility original lifetime input missing: {path}"))?;
    if matches.next().is_some() { return Err(format!("ActiveBuffAbility ambiguous component identity: {path}")); }
    Ok(input)
}

#[derive(Clone, Debug)]
pub struct Pair { pub key: String, pub value: f32, pub string: Option<String> }

pub fn board(raw: &Value) -> Result<Vec<Pair>, String> {
    // Blackboard.Assign L48-49: a null input list contributes nothing.
    if raw.is_null() { return Ok(Vec::new()); }
    raw.as_array().ok_or("lifetime blackboard is not an array")?.iter().map(|e| {
        let key = e.get("key").and_then(Value::as_str).ok_or("lifetime blackboard key missing")?;
        let value = number(e, "value")?;
        let string = match e.get("valueStr") {
            None | Some(Value::Null) => None, // ESkillData's optional string member.
            Some(Value::String(s)) => Some(s.clone()),
            _ => return Err("lifetime blackboard valueStr invalid".into()),
        };
        Ok(Pair { key: key.into(), value, string })
    }).collect()
}

fn number(raw: &Value, key: &str) -> Result<f32, String> {
    let value = raw.get(key).and_then(Value::as_f64).ok_or_else(|| format!("lifetime input missing numeric {key}"))? as f32;
    if !value.is_finite() { return Err(format!("lifetime input nonfinite {key}")); }
    Ok(value)
}

fn same(a: &str, b: &str) -> Result<bool, String> {
    if a == b { return Ok(true); }
    // Assign/_TryGetFloat use String.Compare(ignoreCase=true). Preserve the
    // proven culture-independent ASCII subset, as EnemySkill's key adapter.
    if !a.is_ascii() || !b.is_ascii() || a.bytes().chain(b.bytes()).any(|c| c.is_ascii_control()) {
        return Err("lifetime blackboard culture/string comparison Host missing".into());
    }
    if !a.eq_ignore_ascii_case(b) { return Ok(false); }
    if a.bytes().zip(b.bytes()).any(|(x,y)| x != y && x.eq_ignore_ascii_case(&b'i')) {
        return Err("lifetime blackboard I/i culture Host missing".into());
    }
    Ok(true)
}

fn assign(destination: &mut Vec<Pair>, source: &[Pair]) -> Result<(), String> {
    //  L48-53: the empty destination preserves duplicate pairs.
    if destination.is_empty() { destination.extend_from_slice(source); return Ok(()); }
    for pair in source {
        let mut index = None;
        for (i, prior) in destination.iter().enumerate() {
            if same(&prior.key, &pair.key)? { index = Some(i); break; }
        }
        //  L61-68: replace the whole pair in its original slot.
        if let Some(i) = index { destination[i] = pair.clone(); } else { destination.push(pair.clone()); }
    }
    Ok(())
}

/// SkillData.InitIfNot257a5a0 assigns duration even when it is zero or a
/// same-name pair already exists. MathUtil.GE(float)6945130 uses 1e-5f.
/// Keep list order, duplicate keys and strings until the native Assign call.
pub(crate) fn initialized_skill_board(level: &Value) -> Result<Value, String> {
    let mut pairs=board(level.get("blackboard").ok_or("SkillData.blackboard missing")?)?;
    let duration=number(level,"duration")?;
    if duration >= -1e-5f32 {
        assign(&mut pairs,&[Pair{key:"duration".into(),value:duration,string:None}])?;
    }
    Ok(Value::Array(pairs.into_iter().map(|p|serde_json::json!({
        "key":p.key,"value":p.value,"valueStr":p.string
    })).collect()))
}

pub(crate) fn try_float(pairs: &[Pair], key: &str) -> Result<Option<f32>, String> {
    if key.is_empty() { return Ok(None); }
    // TryGetFloat current81 full140B ARM41f6510..41f659c tails
    // to _TryGetNumber at41f5ef0; TryGetFP uses the same query.
    // iterate in order; a same-key string pair is skipped, not coerced to0.
    for pair in pairs {
        if same(&pair.key, key)? && pair.string.as_ref().is_none_or(String::is_empty) {
            return Ok(Some(pair.value));
        }
    }
    Ok(None)
}
fn try_fp(pairs: &[Pair], key: &str) -> Result<Option<Fp>, String> {
    Ok(try_float(pairs, key)?.map(Fp::from_f32))
}

fn assign_prefix(destination: &mut Vec<Pair>, source: &[Pair], prefix: &str) -> Result<(), String> {
    for pair in source {
        // _TryToStripPrefix L38-54 uses OrdinalIgnoreCase (5).
        // Non-ASCII needs the managed string Host, not byte slicing.
        if !pair.key.is_ascii() || !prefix.is_ascii() { return Err("lifetime prefix string Host missing".into()); }
        if pair.key.len() < prefix.len() || !pair.key[..prefix.len()].eq_ignore_ascii_case(prefix) { continue; }
        let key = &pair.key[prefix.len()..];
        // AssignByPrefix L94-116 invokes Assign(key,float), losing
        // valueStr and lowercasing the new key under the managed culture.
        if key.contains('I') { return Err("lifetime prefix lowercase culture Host missing".into()); }
        let p = Pair { key: key.to_ascii_lowercase(), value: pair.value, string: None };
        assign(destination, &[p])?;
    }
    Ok(())
}

///  L56-126. Deliberately reads the original BuffData even for
/// loadFromDB=true. Entity.AddBuff's database lookup is a different method.
pub fn fetch_duration(data: &Value, extra: &[Pair], extra2: Option<&[Pair]>) -> Result<Fp, String> {
    let text = |name: &str| -> Result<&str, String> { match data.get(name) {
        Some(Value::Null) => Ok(""), Some(Value::String(s)) => Ok(s),
        _ => Err(format!("FetchDuration {name} missing/invalid")),
    }};
    let key = text("durationKey")?;
    let key = if key.is_empty() { "duration" } else { key };
    let buff_key = text("buffKey")?;
    let strip = match data.get("stripBlackboardParamsWithBuffKey").and_then(Value::as_i64) {
        Some(0) => false, Some(1) => true, _ => return Err("FetchDuration strip flag missing/invalid".into()),
    };
    let own = board(data.get("blackboard").ok_or("FetchDuration blackboard input missing")?)?;
    let mut merged = Vec::new();
    if strip && !buff_key.is_empty() {
        let prefix = format!("{buff_key}."); // usage0xcbc4988 = "{0}.".
        assign_prefix(&mut merged, extra, &prefix)?;
        if let Some(second) = extra2 { assign_prefix(&mut merged, second, &prefix)?; }
        assign(&mut merged, &own)?;
        // ContainsKey checks a string pair too; fallback only on absence.
        let mut contains = false;
        for pair in &merged { if same(&pair.key, key)? { contains = true; break; } }
        if !contains {
            let a = try_fp(extra, key)?;
            let b = match extra2 { Some(second) => try_fp(second, key)?, None => None };
            if let Some(value) = b.or(a) {
                //  L94-110: the second TryGetFP overwrites the out
                // parameter even on failure. See try_getfp fallback below.
                let value = if extra2.is_some() && b.is_none() { Fp::ZERO } else { value };
                assign(&mut merged, &[Pair { key: key.into(), value: value.as_f32(), string: None }])?;
            }
        }
    } else {
        assign(&mut merged, extra)?;
        if let Some(second) = extra2 { assign(&mut merged, second)?; }
        assign(&mut merged, &own)?;
    }
    let duration = match try_fp(&merged, key)? { Some(v) => v, None => Fp::from_f32(number(data, "lifeTime")?) };
    let kind = data.get("lifeTimeType").and_then(Value::as_u64).filter(|v| *v <= 255)
        .ok_or("FetchDuration lifeTimeType missing/invalid")?;
    // Native selector64abc30..64abc48 (24B complete FDE): 0=>0,2=>sentinel,
    // otherwise the resolved duration. Buff.cctor L50-51 sets -1.
    Ok(match kind { 0 => Fp::ZERO, 2 => -Fp::ONE, _ => duration })
}

/// Consts.cctor @254ef1c..254ef38 writes FP(int180000) to
/// Consts.INFINITY_TIME+0x20. This is not FP.MaxValue or an absent value.
pub const INFINITY_TIME: Fp = Fp::from_int(180_000);

pub fn set_lifetime(input: &Input, ability_board: Option<&Value>) -> Result<Fp, String> {
    let mut life = Fp::ZERO;
    set_lifetime_in_place(input, ability_board, &mut life)?;
    Ok(life)
}

///  L63/L96 write immediately: a later FetchDuration failure must
/// preserve the already-written prefix, including before a null array error.
pub fn set_lifetime_in_place(input: &Input, ability_board: Option<&Value>, life: &mut Fp) -> Result<(), String> {
    let read_board = || match ability_board {
        Some(raw) => board(raw),
        None => Err("ActiveBuffAbility blackboard Host missing".into()),
    };
    let mut pairs = None;
    if input.flags.enable_update {
        pairs = Some(read_board()?);
        *life = try_fp(pairs.as_ref().unwrap(), "duration")?.unwrap_or(Fp::ZERO);
    } else { *life = Fp::ZERO; }
    let buffs = input.buffs.as_array().ok_or("ActiveBuffAbility null/missing BuffData[]")?;
    for buff in buffs {
        if pairs.is_none() { pairs = Some(read_board()?); }
        let duration = fetch_duration(buff, pairs.as_ref().unwrap(), None)?;
        // L83-90 uses MathUtil.Equals (epsilon), not exact equality.
        if crate::nodes::Cmp::Eq.test_source(duration, -Fp::ONE, true) && !input.flags.ignore_infinite {
            *life = INFINITY_TIME;
            return Ok(());
        }
        *life = (*life).max(duration); // L92-97: TSMath.Max, no zero clamp.
    }
    Ok(())
}
