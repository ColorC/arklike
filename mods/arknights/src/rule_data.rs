//! Rule-table data provider and compact JSON decoder for `ak_rules`.
//!
//! - With feature `embedded-data` (default for native Rust / CLI): `rule_data_str!`
//!   embeds the compact readable JSON tables in `data/*.json` and transparently
//!   expands `ak.compact.v3` tables using `data/_shared.json` into a temporary
//!   `Cow<'static, str>` consumed by each module's `OnceLock` loader.
//! - Without `embedded-data` (used by `td_wasm` so browser builds stay lightweight):
//!   only minimal base tile metadata and empty valid table skeletons are embedded;
//!   users can supply full `data/*.json` (plus optional `_shared.json`) at runtime
//!   via `load_files(...)`.

#[cfg(feature = "embedded-data")]
#[macro_export]
macro_rules! rule_data_str {
    ($name:literal) => {
        &*$crate::rule_data::expand_embedded(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/data/",
            $name
        )))
    };
}

#[cfg(not(feature = "embedded-data"))]
#[macro_export]
macro_rules! rule_data_str {
    ($name:literal) => {
        &*$crate::rule_data::get($name)
    };
}

use serde_json::Value;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{OnceLock, RwLock};

static USER_DATA: OnceLock<RwLock<BTreeMap<String, &'static str>>> = OnceLock::new();
static USER_SHARED: OnceLock<RwLock<Option<std::sync::Arc<Shared>>>> = OnceLock::new();

fn store() -> &'static RwLock<BTreeMap<String, &'static str>> {
    USER_DATA.get_or_init(|| RwLock::new(BTreeMap::new()))
}

fn user_shared_slot() -> &'static RwLock<Option<std::sync::Arc<Shared>>> {
    USER_SHARED.get_or_init(|| RwLock::new(None))
}

/// Register user-supplied `data/*.json` files at runtime (keyed by bare filename,
/// e.g. `"unit_prefabs.json"` and optionally `"_shared.json"`).
pub fn load_files<I>(files: I) -> usize
where
    I: IntoIterator<Item = (String, String)>,
{
    let mut guard = store().write().unwrap_or_else(|e| e.into_inner());
    let mut count = 0usize;
    let mut shared_updated = false;
    for (raw_key, content) in files {
        let norm = raw_key.replace('\\', "/");
        let key = norm.rsplit('/').next().unwrap_or(&norm).to_string();
        if !key.ends_with(".json") {
            continue;
        }
        if key == "_shared.json" {
            shared_updated = true;
        }
        let leaked: &'static str = Box::leak(content.into_boxed_str());
        guard.insert(key, leaked);
        count += 1;
    }
    if shared_updated {
        if let Some(&raw) = guard.get("_shared.json") {
            let parsed = std::sync::Arc::new(Shared::parse(raw));
            *user_shared_slot().write().unwrap_or_else(|e| e.into_inner()) = Some(parsed);
        }
    }
    count
}

/// Number of user-supplied rule-data JSON files currently registered.
pub fn loaded_count() -> usize {
    store().read().unwrap_or_else(|e| e.into_inner()).len()
}

// ---- Readable Compact JSON (`ak.shared.v1` + `ak.compact.v3`) decoder ------

struct Shared {
    strs: Vec<String>,
    /// Pre-escaped JSON string literals for `$s` entries (including quotes) for fast shape/key output.
    strs_json: Vec<String>,
    /// Columnar shapes: each shape is a list of indices into `strs_json`.
    shapes: Vec<Vec<usize>>,
    /// Pre-serialized expanded JSON strings for `$d` deduplicated subtrees.
    defs: Vec<String>,
}

fn from_b36(s: &str) -> usize {
    usize::from_str_radix(s, 36).expect("compact JSON base36 index")
}

fn write_json_escaped(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn decode_template(t: &str, strs: &[String]) -> String {
    let bytes = t.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(t.len() + 16);
    let mut i = 0usize;
    while i < n {
        if bytes[i] == b'{' {
            if i + 1 < n && bytes[i + 1] == b'{' {
                out.push('{');
                i += 2;
            } else {
                let rel_end = t[i + 1..].find('}').expect("unclosed template brace");
                let idx = from_b36(&t[i + 1..i + 1 + rel_end]);
                out.push_str(&strs[idx]);
                i = i + 1 + rel_end + 1;
            }
        } else if bytes[i] == b'}' && i + 1 < n && bytes[i + 1] == b'}' {
            out.push('}');
            i += 2;
        } else {
            let ch = t[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn write_f64_num(x: f64, out: &mut String) {
    let num = serde_json::Number::from_f64(x).expect("finite compact float");
    let _ = write!(out, "{num}");
}

fn val_as_f64(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().expect("finite numeric coord"),
        Value::String(s) if s.starts_with('%') => {
            let f: f32 = s[1..].parse().expect("valid f32 tag");
            f as f64
        }
        _ => panic!("unexpected coordinate value in mount shorthand"),
    }
}

fn write_decoded_key(k: &str, strs: &[String], strs_json: &[String], out: &mut String) {
    match k.as_bytes().first().copied() {
        Some(b'@') => out.push_str(&strs_json[from_b36(&k[1..])]),
        Some(b'^') => write_json_escaped(&decode_template(&k[1..], strs), out),
        Some(b'~') => write_json_escaped(&k[1..], out),
        _ => write_json_escaped(k, out),
    }
}

fn write_expanded_inner(
    v: &Value,
    strs: &[String],
    strs_json: &[String],
    shapes: &[Vec<usize>],
    defs: &[String],
    out: &mut String,
) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            let _ = write!(out, "{n}");
        }
        Value::String(s) => match s.as_bytes().first().copied() {
            Some(b'$') => out.push_str(&defs[from_b36(&s[1..])]),
            Some(b'%') => {
                let f: f32 = s[1..].parse().expect("valid f32 tag");
                write_f64_num(f as f64, out);
            }
            Some(b'^') => write_json_escaped(&decode_template(&s[1..], strs), out),
            Some(b'@') => out.push_str(&strs_json[from_b36(&s[1..])]),
            Some(b'~') => write_json_escaped(&s[1..], out),
            _ => write_json_escaped(s, out),
        },
        Value::Array(arr) => {
            if let Some(Value::String(tag)) = arr.first() {
                if tag.starts_with('#') {
                    if tag == "#P" {
                        let x = val_as_f64(&arr[1]);
                        let y = val_as_f64(&arr[2]);
                        let z = val_as_f64(&arr[3]);
                        let nx = if x == 0.0 { 0.0 } else { -x };
                        out.push_str(r#"{"l":["#);
                        write_f64_num(x, out);
                        out.push(',');
                        write_f64_num(y, out);
                        out.push(',');
                        write_f64_num(z, out);
                        out.push_str(r#"],"r":["#);
                        write_f64_num(nx, out);
                        out.push(',');
                        write_f64_num(y, out);
                        out.push(',');
                        write_f64_num(z, out);
                        out.push_str("]}");
                        return;
                    }
                    if tag == "#X" {
                        let x = val_as_f64(&arr[1]);
                        let y = val_as_f64(&arr[2]);
                        let z = val_as_f64(&arr[3]);
                        let nx = if x == 0.0 { 0.0 } else { -x };
                        out.push_str("[[");
                        write_f64_num(x, out);
                        out.push(',');
                        write_f64_num(y, out);
                        out.push(',');
                        write_f64_num(z, out);
                        out.push_str("],[");
                        write_f64_num(nx, out);
                        out.push(',');
                        write_f64_num(y, out);
                        out.push(',');
                        write_f64_num(z, out);
                        out.push_str("]]");
                        return;
                    }
                    let ks = &shapes[from_b36(&tag[1..])];
                    out.push('{');
                    for (i, &kidx) in ks.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        out.push_str(&strs_json[kidx]);
                        out.push(':');
                        write_expanded_inner(&arr[i + 1], strs, strs_json, shapes, defs, out);
                    }
                    out.push('}');
                    return;
                }
            }
            out.push('[');
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_expanded_inner(item, strs, strs_json, shapes, defs, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (i, (k, val)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_decoded_key(k, strs, strs_json, out);
                out.push(':');
                write_expanded_inner(val, strs, strs_json, shapes, defs, out);
            }
            out.push('}');
        }
    }
}

impl Shared {
    fn parse(raw: &str) -> Self {
        let doc: Value = serde_json::from_str(raw).expect("parse data/_shared.json");
        let raw_strs = doc["$s"].as_array().expect("_shared.json $s array");
        let mut strs = Vec::with_capacity(raw_strs.len());
        let mut strs_json = Vec::with_capacity(raw_strs.len());
        for item in raw_strs {
            let rs = item.as_str().expect("_shared.json $s string");
            let decoded = match rs.as_bytes().first().copied() {
                Some(b'^') => decode_template(&rs[1..], &strs),
                Some(b'~') => rs[1..].to_string(),
                _ => rs.to_string(),
            };
            let mut j = String::with_capacity(decoded.len() + 2);
            write_json_escaped(&decoded, &mut j);
            strs.push(decoded);
            strs_json.push(j);
        }
        let raw_shapes = doc["$h"].as_array().expect("_shared.json $h array");
        let mut shapes = Vec::with_capacity(raw_shapes.len());
        for sh in raw_shapes {
            let idxs: Vec<usize> = sh
                .as_array()
                .expect("_shared.json shape array")
                .iter()
                .map(|v| v.as_u64().expect("shape key index") as usize)
                .collect();
            shapes.push(idxs);
        }
        let raw_defs = doc["$d"].as_array().expect("_shared.json $d array");
        let mut defs = Vec::with_capacity(raw_defs.len());
        for d in raw_defs {
            let mut buf = String::with_capacity(64);
            write_expanded_inner(d, &strs, &strs_json, &shapes, &defs, &mut buf);
            defs.push(buf);
        }
        Self {
            strs,
            strs_json,
            shapes,
            defs,
        }
    }

    fn expand_doc(&self, raw: &str) -> String {
        let doc: Value = serde_json::from_str(raw).expect("parse compact rule JSON");
        let root = doc.get("$v").expect("compact rule JSON $v");
        let mut out = String::with_capacity(raw.len().saturating_mul(4));
        write_expanded_inner(root, &self.strs, &self.strs_json, &self.shapes, &self.defs, &mut out);
        out
    }
}

#[cfg(feature = "embedded-data")]
fn embedded_shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| Shared::parse(include_str!("../data/_shared.json")))
}

#[cfg(feature = "embedded-data")]
pub fn expand_embedded(raw: &'static str) -> Cow<'static, str> {
    if !raw.starts_with(r#"{"$fmt":"ak.compact.v3""#) {
        return Cow::Borrowed(raw);
    }
    Cow::Owned(embedded_shared().expand_doc(raw))
}

#[cfg(not(feature = "embedded-data"))]
pub fn get(name: &str) -> Cow<'static, str> {
    if let Some(&raw) = store().read().unwrap_or_else(|e| e.into_inner()).get(name) {
        if raw.starts_with(r#"{"$fmt":"ak.compact.v3""#) {
            if let Some(shared) = user_shared_slot().read().unwrap_or_else(|e| e.into_inner()).as_ref() {
                return Cow::Owned(shared.expand_doc(raw));
            }
        }
        return Cow::Borrowed(raw);
    }
    match name {
        "ability_cooldown_inputs.json" => Cow::Borrowed(r##"{"schema":"ak_game.ability-cooldown-inputs.v1","entries":{},"unidentified_components":[]}"##),
        "abnormal_combo_mapping.json" => Cow::Borrowed(r##"{"flags":[524328,262184,524328],"schema":"ak_game.abnormal-combo-mapping.v1"}"##),
        "abnormal_enum_values.json" => Cow::Borrowed(r##"{"schema":"ak_game.abnormal-enums.v1","values":{"AbnormalCombo":{"E_NUM":3,"ISOLATE":2,"SHELTERING":1,"SLEEPING":0},"AbnormalFlag":{"ALLY_TARGET_FREE":15,"ANTI_STATUS_RESISTABLE":30,"ATTRACTED":41,"BLOCK_FREE":3,"BUFF_ADD_CAN_BE_CANCELED_IF_DEFENSE":37,"CAMOUFLAGE":17,"COLD":23,"DEFENSE_BUFF_ADD_IF_CANCELABLE_BUFF":38,"DISABLE_COMBAT":20,"DISARMED":11,"DISARMED_COMBAT":31,"DOZE":43,"DURANCE":26,"ELEMENT_FREE_ALL":21,"E_NUM":46,"FEARED":33,"FEARED_PRIVATE":42,"FORCE_DISARMED":18,"FORCE_LEVITATE":36,"FROZEN":16,"GROUND_BOUND":45,"HEAL_FREE":7,"HIDDEN":4,"INVINCIBLE":5,"INVISIBLE":9,"LEVITATE":25,"MOTION_TARGET_FREE":35,"NOT_WITHDRAWABLE":27,"OUT_OF_GROUND":28,"PALSY":39,"PALSYING":40,"SILENCED":12,"SKILL_ACTIVABLE_IN_ABNORMAL":34,"SKILL_NOT_ACTIVATABLE":24,"SP_MODIFY_STOPPED":29,"SP_RECOVER_STOPPED":1,"STUNNED":0,"STUNNED_NO_AMPLIFY_DAMAGE":19,"TARGET_FREE":2,"TELEPORTED":44,"TOWER_TARGET_FREE":32,"UNBALANCE_IMMUNE":8,"UNDEADABLE":6,"UNMOVABLE":13,"UNMOVABLE_PRIVATE":22,"UNUSED_PLACEHOLDER_1":10,"UNUSED_PLACEHOLDER_2":14}}}"##),
        "act41_display_ranges.json" => Cow::Borrowed(r##"{"schema":"ak_game.act41-display.v1","entities":{}}"##),
        "act44_buff_templates.json" => Cow::Borrowed(r##"{"schema":"ak_game.act44-templates.v1","native_producer":"PC2.7.91 Act44SideBattleManager._CreateDeployDeckBuff7c35f0","templates":{"act44side_deploy_cnt_free":{"templateKey":"act44side_deploy_cnt_free","effectKey":"","onEventPriority":"DEFAULT","eventToActions":{"ON_BUFF_FINISH":[{"$type":"Torappu.Battle.Action.Nodes+SetCharacterDontOccupyDeployCntFlag, Assembly-CSharp","_targetType":"BUFF_OWNER","_isUnset":false}],"ON_BUFF_START":[{"$type":"Torappu.Battle.Action.Nodes+ModifySp, Assembly-CSharp","_targetType":"BUFF_OWNER","_modifyByRatio":false,"_modifyRatio":0.0,"_modifyByRatioBasedOnCurSP":false,"_modifyBySpCost":false,"_dontCheckSpType":false,"_spMask":"ALL","_forceFlag":false,"_dontShowSpUI":false,"_modifyValue":0,"_spString":"sp","_isMinis":false,"_customModifierKey":""}]}}}}"##),
        "act44_level_script_map.json" => Cow::Borrowed(r##"{"schema":"ak_game.native-level-script-map.v1","map":{"levelScriptDataCharacterDict":{},"levelScriptDataEnemyDict":{},"levelScriptDataLevelDict":{"level_act44side_sp01":["level_act44side_sp01"],"level_act44side_sp02":["level_act44side_sp02"],"level_act44side_sp03":["level_act44side_sp03"]},"levelScriptDataGameModeDict":{},"levelScriptDataMiscList":[]}}"##),
        "action_target_contract.json" => Cow::Borrowed(r##"{"schema":"ak_game.action-target-contract.v1","enum":{"members":{"TARGET":{"value":0},"SOURCE":{"value":1},"BUFF_SOURCE":{"value":2},"BUFF_OWNER":{"value":3},"MODIFIER_TARGET":{"value":4},"MODIFIER_SOURCE":{"value":5},"MAIN_TARGET":{"value":6},"MAINBUFF_SOURCE":{"value":7},"PROJECTILE_SOURCE":{"value":8},"PROJECTILE_TRACETARGET":{"value":9},"ABILITY_OWNER":{"value":10}}}}"##),
        "active_buff_lifetime.json" => Cow::Borrowed(r##"{"records":[],"schema":"ak_game.active-buff-lifetime.v1"}"##),
        "after_affecting_inputs.json" => Cow::Borrowed(r##"{"records":[],"schema":"ak_game.after-affecting-inputs.v1"}"##),
        "appear_skill_timing.json" => Cow::Borrowed(r##"{"schema":"original-appear-skill-wait-v1","units":{"trap_123_stmbot":{"Born":{"seconds":1.0}},"trap_194_arcsoda":{"Born":{"seconds":1.0}}}}"##),
        "area_melee_attacks.json" => Cow::Borrowed(r##"{"operators":{},"schema":"ak_game.area-melee.v1"}"##),
        "around_target_inputs.json" => Cow::Borrowed(r##"{"objects":[],"schema":"ak_game.around-target-inputs.v1"}"##),
        "attack_motion.json" => Cow::Borrowed(r##"{"operators":{},"schema":"ak_game.attack-motion.v1"}"##),
        "attack_timing.json" => Cow::Borrowed(r##"{"facing":{},"facing_slots":{},"reference_lookup":{},"schema":"ak_game.attack-timing.v1","unit_fixed_rotation":{},"units":{}}"##),
        "aura_colliders.json" => Cow::Borrowed(r##"{"boxes":{},"ranges":{},"refused":{},"schema":"arknights.g3d.missing-range-aura-collider-inventory.v2"}"##),
        "buff_event_priorities.json" => Cow::Borrowed(r##"{}"##),
        "buff_trigger_audio.json" => Cow::Borrowed(r##"{"schema":"m1.buff-trigger-audio.v1","audio":{}}"##),
        "burst_attack_inputs.json" => Cow::Borrowed(r##"{"schema":"ak_game.burst-attack-inputs.v1","groups":{},"skills":{}}"##),
        "character_attack_inputs.json" => Cow::Borrowed(r##"{"schema":"ak_game.character-attack-inputs.v1","units":{}}"##),
        "character_collision.json" => Cow::Borrowed(r##"{"schema":"arknights.character-root-collision.v1","status":"complete","character_denominator":0,"processed_count":0,"unprocessed_ids":[],"entities":{}}"##),
        "character_occupied_counts.json" => Cow::Borrowed(r##"{}"##),
        "common_abilities.json" => Cow::Borrowed(r##"{"schema":"ak_game.common-ability-assets.v1","abilities":{}}"##),
        "enemy_ability_groups_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_active_buff_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_animation_fill.json" => Cow::Borrowed(r##"{"animations":{},"enemies":{},"schema":"ak_game.enemy-casting-fields.v1","templates":{}}"##),
        "enemy_attack_animation_multihit_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_attack_cast.json" => Cow::Borrowed(r##"{"enemies":{},"idle_when_born":{},"legacy_excluded":[],"schema":"ak_game.enemy-attack-cast.v1"}"##),
        "enemy_attack_column_projectiles.json" => Cow::Borrowed(r##"{}"##),
        "enemy_attack_context_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"projectiles":{}}"##),
        "enemy_attack_multitarget_mode_payload_hosts_fields.json" => Cow::Borrowed(r##"{"enemies":{},"templates":{},"animations":{}}"##),
        "enemy_attack_payload_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"projectiles":{}}"##),
        "enemy_attack_spatial_timing_payload_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"projectiles":{}}"##),
        "enemy_aura_fields.json" => Cow::Borrowed(r##"{"validators":{},"auras":{},"geometry":{},"selectors":{}}"##),
        "enemy_aura_templates.json" => Cow::Borrowed(r##"{}"##),
        "enemy_bounce_physics_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"physics":{}}"##),
        "enemy_buff_lifecycle_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_buff_lifecycle_hosts.json" => Cow::Borrowed(r##"{}"##),
        "enemy_casting_animation_sequence_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_casting_animation_sequence_hosts_projectiles.json" => Cow::Borrowed(r##"{}"##),
        "enemy_casting_attached_projectiles.json" => Cow::Borrowed(r##"{}"##),
        "enemy_casting_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_casting_legion_tokens.json" => Cow::Borrowed(r##"{"entities":{},"skills":{},"templates":{}}"##),
        "enemy_casting_owner_action_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_casting_ranges.json" => Cow::Borrowed(r##"{"x-5":[[1,0],[0,-1],[0,0],[0,1],[-1,0]]}"##),
        "enemy_casting_rope_templates.json" => Cow::Borrowed(r##"{}"##),
        "enemy_casting_seal.json" => Cow::Borrowed(r##"{"environments":{},"templates":{}}"##),
        "enemy_casting_sui_assets.json" => Cow::Borrowed(r##"{"entities":{},"templates":{},"manager":{},"projectile":[],"seal_trap":"","sacrifice_ids":[],"shield_controller_key":""}"##),
        "enemy_casting_tile_projectiles.json" => Cow::Borrowed(r##"{}"##),
        "enemy_casting_token_cards.json" => Cow::Borrowed(r##"{"entities":{}}"##),
        "enemy_damage_acceptance_defense_hosts_props.json" => Cow::Borrowed(r##"{"enemy_10059_cjgfod":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_10060_cjbfod":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_10154_mnmblx":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1196_msfyin":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1196_msfyin_2":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1198_msfshu":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1198_msfshu_2":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1200_msfjin":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1200_msfjin_2":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1202_msfzhi":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1202_msfzhi_2":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1204_msfhu":{"_acceptSpecificDamageType":1,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1204_msfhu_2":{"_acceptSpecificDamageType":1,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1206_msfpin":{"_acceptSpecificDamageType":1,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1206_msfpin_2":{"_acceptSpecificDamageType":1,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1208_msfji":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1208_msfji_2":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1210_msfden":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1210_msfden_2":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1211_msfsui":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1245_ltseal":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1288_duskls":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":1,"_specificModeIndex":1},"enemy_1288_duskls_2":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":1,"_specificModeIndex":1},"enemy_1292_duskld":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":1,"_specificModeIndex":1},"enemy_1292_duskld_2":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":1,"_specificModeIndex":1},"enemy_1380_dthmak":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1553_lrdead_2":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_1554_lrtsia_2":{"_acceptSpecificDamageType":0,"_acceptDamageType":2,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_2101_dyspll":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_2121_dyspl2":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_2122_dybgzd":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_6030_frgzac":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_6031_visfrg":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_7063_xbchpy":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_7071_xbfiry":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0},"enemy_9010_acpupp":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":1,"_specificModeIndex":1},"enemy_9023_acdums":{"_acceptSpecificDamageType":0,"_acceptDamageType":0,"_onlyAffectSpecificModeIndex":0,"_specificModeIndex":0}}"##),
        "enemy_damage_event_hosts.json" => Cow::Borrowed(r##"{}"##),
        "enemy_damage_event_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_delay_to_born.json" => Cow::Borrowed(r##"{"enemy_prefabs":0,"nonzero":{},"schema":"ak_game.enemy-delay-to-born.v1"}"##),
        "enemy_duo_ranged_attacks.json" => Cow::Borrowed(r##"{"enemy_10018_sgrobh/Modes/Default/Body/Attack#DuoRangedAttack":{"_projectileKey":"projectile_enemy_sgrobh_1","_mountPointType":2,"_duoProjectileKey":"projectile_enemy_sgrobh_1","_duoMountPointType":5,"_lastTargetDuoAttack":0,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_10018_sgrobh/Modes/Default/Body/Combat#DuoRangedAttack":{"_projectileKey":"projectile_enemy_sgrobh_1","_mountPointType":2,"_duoProjectileKey":"projectile_enemy_sgrobh_1","_duoMountPointType":5,"_lastTargetDuoAttack":0,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_10018_sgrobh/Modes/Global/Body/Attack#DuoRangedAttack":{"_projectileKey":"projectile_enemy_sgrobh_2","_mountPointType":2,"_duoProjectileKey":"projectile_enemy_sgrobh_2","_duoMountPointType":5,"_lastTargetDuoAttack":0,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_10018_sgrobh/Modes/Global/Body/Combat#DuoRangedAttack":{"_projectileKey":"projectile_enemy_sgrobh_2","_mountPointType":2,"_duoProjectileKey":"projectile_enemy_sgrobh_2","_duoMountPointType":5,"_lastTargetDuoAttack":0,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_10018_sgrobh_2/Modes/Default/Body/Attack#DuoRangedAttack":{"_projectileKey":"projectile_enemy_sgrobh_1","_mountPointType":2,"_duoProjectileKey":"projectile_enemy_sgrobh_1","_duoMountPointType":5,"_lastTargetDuoAttack":0,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_10018_sgrobh_2/Modes/Default/Body/Combat#DuoRangedAttack":{"_projectileKey":"projectile_enemy_sgrobh_1","_mountPointType":2,"_duoProjectileKey":"projectile_enemy_sgrobh_1","_duoMountPointType":5,"_lastTargetDuoAttack":0,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_10018_sgrobh_2/Modes/Global/Body/Attack#DuoRangedAttack":{"_projectileKey":"projectile_enemy_sgrobh_2","_mountPointType":2,"_duoProjectileKey":"projectile_enemy_sgrobh_2","_duoMountPointType":5,"_lastTargetDuoAttack":0,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_10018_sgrobh_2/Modes/Global/Body/Combat#DuoRangedAttack":{"_projectileKey":"projectile_enemy_sgrobh_2","_mountPointType":2,"_duoProjectileKey":"projectile_enemy_sgrobh_2","_duoMountPointType":5,"_lastTargetDuoAttack":0,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_1517_xi/Modes/Reborn/Body/Attack#DuoRangedAttack":{"_projectileKey":"projectile_enemy_xi","_mountPointType":2,"_duoProjectileKey":"projectile_enemy_xi","_duoMountPointType":5,"_lastTargetDuoAttack":1,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_1560_cnvlap/Modes/Default/Body/Talents/Funnel#DuoRangedAttack":{"_projectileKey":"projectile_enemy_cnvlap_funnel_1","_mountPointType":5,"_duoProjectileKey":"projectile_enemy_cnvlap_funnel_2","_duoMountPointType":6,"_lastTargetDuoAttack":1,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_1560_cnvlap/Modes/S1/Body/Talents/Funnel2#DuoRangedAttack":{"_projectileKey":"projectile_enemy_cnvlap_funnel_1","_mountPointType":5,"_duoProjectileKey":"projectile_enemy_cnvlap_funnel_2","_duoMountPointType":6,"_lastTargetDuoAttack":1,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]},"enemy_1590_muama/Skills/HorizontalLineAttack#DuoRangedAttack":{"_projectileKey":"projectile_enemy_muama_line_h","_mountPointType":5,"_duoProjectileKey":"projectile_enemy_muama_line_h","_duoMountPointType":6,"_lastTargetDuoAttack":1,"_multiProjectilePerTarget":1,"_multiProjectileMountPointTypes":[8]},"enemy_1590_muama/Skills/VerticalLine#DuoRangedAttack":{"_projectileKey":"projectile_enemy_muama_line_v","_mountPointType":6,"_duoProjectileKey":"projectile_enemy_muama_line_v","_duoMountPointType":9,"_lastTargetDuoAttack":1,"_multiProjectilePerTarget":1,"_multiProjectileMountPointTypes":[10]},"enemy_1591_mutwin/Skills/HorizontalLineAttack#DuoRangedAttack":{"_projectileKey":"projectile_enemy_mutwin_line_h","_mountPointType":5,"_duoProjectileKey":"projectile_enemy_mutwin_line_h","_duoMountPointType":6,"_lastTargetDuoAttack":1,"_multiProjectilePerTarget":1,"_multiProjectileMountPointTypes":[8]},"enemy_1591_mutwin/Skills/VerticalLine#DuoRangedAttack":{"_projectileKey":"projectile_enemy_mutwin_line_v","_mountPointType":6,"_duoProjectileKey":"projectile_enemy_mutwin_line_v","_duoMountPointType":9,"_lastTargetDuoAttack":1,"_multiProjectilePerTarget":1,"_multiProjectileMountPointTypes":[10]},"enemy_1591_mutwin_2/Skills/HorizontalLineAttack#DuoRangedAttack":{"_projectileKey":"projectile_enemy_mutwin_line_h","_mountPointType":5,"_duoProjectileKey":"projectile_enemy_mutwin_line_h","_duoMountPointType":6,"_lastTargetDuoAttack":1,"_multiProjectilePerTarget":1,"_multiProjectileMountPointTypes":[8]},"enemy_1591_mutwin_2/Skills/VerticalLine#DuoRangedAttack":{"_projectileKey":"projectile_enemy_mutwin_line_v","_mountPointType":6,"_duoProjectileKey":"projectile_enemy_mutwin_line_v","_duoMountPointType":9,"_lastTargetDuoAttack":1,"_multiProjectilePerTarget":1,"_multiProjectileMountPointTypes":[10]},"enemy_5054_dqxi/Modes/Reborn/Body/Attack#DuoRangedAttack":{"_projectileKey":"projectile_enemy_xi","_mountPointType":2,"_duoProjectileKey":"projectile_enemy_xi","_duoMountPointType":5,"_lastTargetDuoAttack":1,"_multiProjectilePerTarget":0,"_multiProjectileMountPointTypes":[]}}"##),
        "enemy_dynamic_rune_abilities.json" => Cow::Borrowed(r##"{"abilities":{"invisible":[{"go_path":"Invisible","kind":"checker","fields":{"m_Enabled":1,"_isInitToggled":1,"_disableWhenAttack":0,"_disableWhenBlocked":1,"_disableWhenInAttackState":0,"_disableWhenInCombatState":0,"_disableWhenOutputHeal":0,"_disableWhenTakeDamage":0,"_disableWhenAppliedModifier":0,"_disableWhenAppliedDamageModifier":0,"_disableWhenMoving":0,"_restoreDelay":3.0,"_disableDuringReborn":0},"class":"AdvancedCompoundToggleChecker"},{"go_path":"Invisible","kind":"ability","fields":{"m_Enabled":1,"_selector":null,"_metadata":{"namedAsAlias":"","blackboardPrefix":""},"_overrideSignalId":"","_interruptAbilityOnDetach":0,"_attachPassiveBuffsOnDummy":1,"_ignoreIfOwnerDead":0,"_forceAsDmgOrHealAbility":0,"_buffs":[{"attributes":{"abnormalFlags":[9],"abnormalImmunes":[],"abnormalAntis":[],"abnormalCombos":[],"abnormalComboImmunes":[],"attributeModifiers":[]},"buffKey":"common_invisible","loadFromDB":0,"isDurableBuff":0,"isDamageMissable":0,"isSilenceable":0,"isStunnable":0,"isFreezable":0,"isLevitatable":0,"isGroundBoundable":0,"statusResistable":2,"templateKey":"empty","disableOverride":0,"overrideKey":"","overrideType":0,"maxStackCnt":1,"refreshRemainingTimeWhenStackMax":0,"clearAllStackCntWhenTimeUp":0,"maxValidStackCnt":-1,"independentCharacterSource":0,"overrideEffectKey":"common_invisible","overrideOnEventPriority":0,"onEventPriority":0,"audioSignal":"","lifeTimeType":2,"takeSnapshotWhenExtend":0,"durationKey":"","remainingTimeKey":"","lifeTime":0.0,"triggerLifeType":0,"triggerCnt":0,"triggerInterval":-1.0,"waitFirstTriggerInterval":1,"firstTriggerInterval":-1.0,"priority":-1,"priorityBBKeys":[],"stripBlackboardParamsWithBuffKey":0,"blackboard":[],"enableInitDirectionFromSource":0}],"_checker":{"$ref":"Invisible#AdvancedCompoundToggleChecker"},"_unmanagedBuffsWhenToggleOn":[],"_setToggleFalseOnDetached":0,"_isInverseToggle":0,"_buffsWhenToggleOff":[]},"class":"ToggleablePassiveBuffAbility"}]}}"##),
        "enemy_element_attack_payload_hosts_fields.json" => Cow::Borrowed(r##"{"enemies":{}}"##),
        "enemy_element_block_templates.json" => Cow::Borrowed(r##"{}"##),
        "enemy_element_mode_inputs.json" => Cow::Borrowed(r##"{"enemies":{},"census":[],"unavailable":[]}"##),
        "enemy_empty_animated_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_empty_animated_ranges.json" => Cow::Borrowed(r##"{"b-2":[[0,-1],[0,0],[0,1]]}"##),
        "enemy_environment_tile_condition_templates.json" => Cow::Borrowed(r##"{}"##),
        "enemy_foot_offsets.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.enemy-foot-offsets.v1","offsets":{},"unresolved":{}}"##),
        "enemy_global_aura_fields.json" => Cow::Borrowed(r##"{}"##),
        "enemy_global_aura_templates.json" => Cow::Borrowed(r##"{}"##),
        "enemy_global_aura_tokens.json" => Cow::Borrowed(r##"{}"##),
        "enemy_global_unique_environment_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_headshot_payload_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"literal_clone_boards":{},"projectiles":{}}"##),
        "enemy_instant_owner_action_fields.json" => Cow::Borrowed(r##"{"enemies":{"enemy_10037_cnvpcar":[{"actions":[{"$type":"Torappu.Battle.Action.Nodes+InstantKill","_killSource":false,"_markReachExit":false,"_noReason":false,"_noSource":false,"_resultIfInRallyPointMode":false,"_skipReborn":false,"_switchState":false,"_targetType":"SOURCE","_withdrawIfRallyPoint":false}],"class":"InstantActionToOwnerAbility","component_index":3,"opts":{"_attachPassiveBuffsOnDummy":1,"_forceAsDmgOrHealAbility":0,"_ignoreIfOwnerDead":0,"_interruptAbilityOnDetach":1,"_metadata":{"blackboardPrefix":"","namedAsAlias":""},"_selector":null,"m_Enabled":1},"path":"enemy_10037_cnvpcar/Modes/Default/Body/Combat"}],"enemy_10037_cnvpcar_2":[{"actions":[{"$type":"Torappu.Battle.Action.Nodes+InstantKill","_killSource":false,"_markReachExit":false,"_noReason":false,"_noSource":false,"_resultIfInRallyPointMode":false,"_skipReborn":false,"_switchState":false,"_targetType":"SOURCE","_withdrawIfRallyPoint":false}],"class":"InstantActionToOwnerAbility","component_index":3,"opts":{"_attachPassiveBuffsOnDummy":1,"_forceAsDmgOrHealAbility":0,"_ignoreIfOwnerDead":0,"_interruptAbilityOnDetach":1,"_metadata":{"blackboardPrefix":"","namedAsAlias":""},"_selector":null,"m_Enabled":1},"path":"enemy_10037_cnvpcar_2/Modes/Default/Body/Combat"}]}}"##),
        "enemy_mode_selectors.json" => Cow::Borrowed(r##"{}"##),
        "enemy_modifier_damage_event_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_multi_melee_animation_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_native_sides.json" => Cow::Borrowed(r##"{"assets":{"enemy_2088_skzdwz":{"class":"Enemy","_sideTypeIndex":2}}}"##),
        "enemy_owner_buff_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_passive_attached_projectiles.json" => Cow::Borrowed(r##"{}"##),
        "enemy_passive_attachment_appearance_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_passive_attachment_appearance_projectiles.json" => Cow::Borrowed(r##"{"projectiles":{},"ranges":{}}"##),
        "enemy_passive_blackboard_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_passive_event_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"circuit_projectiles":{},"animation_emitters":{}}"##),
        "enemy_passive_templates_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_persistent_projectile_hosts_fields.json" => Cow::Borrowed(r##"{"enemies":{},"templates":{},"animations":{},"projectiles":{}}"##),
        "enemy_projectile_hit_heal_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"projectiles":{}}"##),
        "enemy_projectile_payload_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"projectiles":{},"ranges":{}}"##),
        "enemy_projectile_talents.json" => Cow::Borrowed(r##"{"enemies":{},"devices":{},"projectiles":{},"templates":{}}"##),
        "enemy_reborn_lifecycle_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_root_geometry.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-root-geometry.v1","denominator":0,"entries":{}}"##),
        "enemy_route_movement_lifecycle_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_route_movement_lifecycle_hosts.json" => Cow::Borrowed(r##"{}"##),
        "enemy_skill_binding_equipment_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"projectiles":{}}"##),
        "enemy_skill_modes.json" => Cow::Borrowed(r##"{"enemies":{},"schema":"ak_game.enemy-skill-mode-inputs.v1"}"##),
        "enemy_skill_object_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_skill_object_tile_projectiles.json" => Cow::Borrowed(r##"{"projectile_enemy_dyjsww_s[tile_end]":[{"class":"SimpleProjectile","fields":{"m_Enabled":1,"_randomDelayToBorn":0.0,"_bodyTransform":{"$ref":"projectile_enemy_dyjsww_s[tile_end]/Body#Transform"},"_keepAlreadyHitTime":-1.0,"_mainEffect":"","_clearMainEffectWhenReached":1,"_actionController":{"_detachBuffsWhenTargetLeave":0,"_detachAllBuffsWhenStopped":0,"_onlyAddBuffsToTraceTarget":0,"_onlyAddBuffsToTargetOnce":0,"_dontAddBuffs":0,"_excludeAttachments":0,"_useSelfBlackboard":0,"_extraBuffsInTheEnd":[],"_useExtraBuffsWhenStopHit":0,"_addExtraBuffsWhenReached":0,"_detachAllExtraBuffsWhenStopped":0},"_fixDealHitTargetLeft":1,"_stopGraphicProjectileWhenClearMainEffect":0,"_overrideAudioSignal":"","_fireProjectileReachedEvent":0,"_eliminatableStatus":0,"_movementAdjustableStatus":0,"_managedBySource":0,"_projectileType":0,"_containsChildrenBehaviours":0,"_canHitSameTargetMultipleTimes":0,"_lifeTimeType":2,"_lifeTime":10.0,"_getLifeTimeFromBB":0,"_hitNumType":1,"_maxHitNum":1,"_getMaxHitNumFromBB":0,"_maxHitNumBBKey":"","_stopAfterMaxHit":1,"_stopAfterFirstHit":0,"_stopWhenSourceInvalid":1,"_alwaysHitTraceTargetInTheEnd":1,"_alwaysHitTraceTargetWhenReached":0,"_alwaysReachInTheEnd":0,"_limitedMaxHitNumToSourceBlockedCnt":0,"_allowZeroBlockCntLimit":0}},{"class":"AttachToTarget","fields":{"m_Enabled":1,"_rotateToTarget":1,"_forceReachedWhenTimeup":1,"_useSourceDirection":0,"_useTargetDirection":0,"_useStartToTarget":0,"_awayFromSourceAsDirection":0,"_flyToTargetLocationOnly":0,"_useSourceDirectionRandomArcAngleStart":0,"_useSourceToTargetRandomArcAngleStart":0,"_useSourceDirectionArcAngleWithRatio":0,"_useSourceToTargetArcAngleWithRatio":0,"_sourceDirectionArcAngleRatio":0.0,"_sourceToTargetArcAngle":0.0,"_adjustSourceToTargetArcAngleBySourceFace":0,"_flyToPredefinedLocation":0,"_predefinedLocation":0,"_freezeRotationZ":0,"_freezeRotationXY":0,"_exactMatchCameraForward":0,"_resetToTargetPosWhenReached":0,"_resetToTracetargetMapPosV3":0,"_handleWithIBuildableTarget":0,"_forceResetToTargetPosWhenReached":0,"_fixProjectileZWhenReached":0,"_fixOnProjectileReached":1,"_onlyReachedInTime":0.0,"_keepUpdate":0,"_attachToMountPoint":0,"_ignoreMountPointHeight":0,"_mountPointType":1,"_checkReached":0,"_delayAfterReached":0,"_updateDelayTimeOnlyOnce":0,"_delayTime":0.0,"_extraDelayTime":0.0,"_delayToStart":0.0,"_immediatelyReach":0,"_stopIfTargetDead":0,"_stopIfTargetDisappeared":0,"_followTarget":0}},{"class":"EffectBehaviour","fields":{"m_Enabled":1,"_effectsWhenStart":[],"_effectsWhenReached":[],"_effectsWhenHit":[],"_effectsToTargetWhenStart":["enemy_dyjsww_C1_talent_03_range_01","tile_066_grey"],"_effectsToTileWhenStart":[],"_effectsWhenStop":["enemy_dyjsww_C1_talent_03_range_01_end"],"_effectOnTrigger":[],"_replaceHitEffectAfterFirstHit":0,"_repalceEffectsWhenHit":[],"_onlyPlayHitEffectOnTraceTarget":0,"_onlyPlayHitEffectOnNotTraceTarget":0,"_onlyPlayHitEffectOnce":0,"_clearHitEffectOnStop":0,"_clearPlayEffectOnStop":1,"_clearEffectsOnTileOnStop":0,"_clearReachedEffectWhenStop":0,"_alwaysPlayStartEffects":0,"_playStartEffectOnlyOnProjectile":1,"_useSourceFaceVector":0,"_useSourceFaceVectorOnHit":0,"_useSourceFaceVectorOnStart":0,"_forceReachTargetGround":0,"_followTargetGround":0,"_replaceMainEffectWhenReach":0,"_mainEffectToReplace":"","_useTraceTargetWhenReach":0,"_setReachEffectOnProjectile":0,"_syncEffectScaleViaProjectile":0}}]}"##),
        "enemy_skill_objects.json" => Cow::Borrowed(r##"{"enemies":{},"schema":"ak_game.enemy-skill-objects.v1"}"##),
        "enemy_skill_projectile_delivery.json" => Cow::Borrowed(r##"{"schema":"m1.enemy-skill-projectile-delivery.v2","projectiles":{}}"##),
        "enemy_skill_timing.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-skill-timing.v1","skills":{}}"##),
        "enemy_slot_clocks.json" => Cow::Borrowed(r##"{"abilities":{},"schema":"ak_game.enemy-slot-clocks.v1"}"##),
        "enemy_special_ranged_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_special_ranged_projectiles.json" => Cow::Borrowed(r##"{}"##),
        "enemy_target_range_selector_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"contact_circles":{},"spawn_tokens":{},"spawn_ranges":{},"fixed_empty_abilities":{},"delayed_area_projectiles":{},"contact_line_projectiles":{}}"##),
        "enemy_template_summon_action_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_template_summon_action_projectiles.json" => Cow::Borrowed(r##"{"projectile_enemy_duspfr":[{"class":"LassoProjectile","fields":{"m_Enabled":1,"_randomDelayToBorn":0.0,"_bodyTransform":{"$ref":"projectile_enemy_duspfr#Transform"},"_keepAlreadyHitTime":1.0,"_mainEffect":"","_clearMainEffectWhenReached":0,"_actionController":{"_detachBuffsWhenTargetLeave":0,"_detachAllBuffsWhenStopped":1,"_onlyAddBuffsToTraceTarget":0,"_onlyAddBuffsToTargetOnce":0,"_dontAddBuffs":0,"_excludeAttachments":0,"_useSelfBlackboard":0,"_extraBuffsInTheEnd":[],"_useExtraBuffsWhenStopHit":0,"_addExtraBuffsWhenReached":0,"_detachAllExtraBuffsWhenStopped":0},"_fixDealHitTargetLeft":0,"_stopGraphicProjectileWhenClearMainEffect":0,"_overrideAudioSignal":"","_fireProjectileReachedEvent":0,"_eliminatableStatus":0,"_movementAdjustableStatus":0,"_managedBySource":0,"_projectileType":0,"_containsChildrenBehaviours":0,"_canHitSameTargetMultipleTimes":0,"_lifeTimeType":2,"_lifeTime":5.0,"_getLifeTimeFromBB":0,"_linkDuration":3600.0,"_isSilenceable":1,"_keepHitTarget":1,"_splitDamage":1,"_dontHitInvincibleTarget":0,"_maxHitTimes":-1,"_keepWhenRallyPointLikeSwitch":0}},{"class":"EffectBehaviour","fields":{"m_Enabled":1,"_effectsWhenStart":[],"_effectsWhenReached":[],"_effectsWhenHit":["enemy_duspfr_2_attack_01_hit"],"_effectsToTargetWhenStart":[],"_effectsToTileWhenStart":[],"_effectsWhenStop":[],"_effectOnTrigger":[],"_replaceHitEffectAfterFirstHit":0,"_repalceEffectsWhenHit":[],"_onlyPlayHitEffectOnTraceTarget":0,"_onlyPlayHitEffectOnNotTraceTarget":0,"_onlyPlayHitEffectOnce":0,"_clearHitEffectOnStop":1,"_clearPlayEffectOnStop":0,"_clearEffectsOnTileOnStop":0,"_clearReachedEffectWhenStop":0,"_alwaysPlayStartEffects":0,"_playStartEffectOnlyOnProjectile":0,"_useSourceFaceVector":0,"_useSourceFaceVectorOnHit":0,"_useSourceFaceVectorOnStart":0,"_forceReachTargetGround":0,"_followTargetGround":0,"_replaceMainEffectWhenReach":0,"_mainEffectToReplace":"","_useTraceTargetWhenReach":0,"_setReachEffectOnProjectile":0,"_syncEffectScaleViaProjectile":0}},{"class":"HarpoonRenderer","fields":{"m_Enabled":1,"_mainEffect":"enemy_duspfr_2_attack_01_front_start2","_throwEffect":0,"_includeInactive":0,"_useEndPointAsStartPos":0,"_hookStartPoint":0,"_hookedStartPointType":0,"_finishOnMountPointInvalid":0,"_spawnOnSource":0,"_independentUpdateAfterReached":0,"_useHitAsEndPoint":0,"_followProjectile":0,"_onlyUpdateEnd":0,"_useOffsetByProjectileDirection":0}},{"class":"HarpoonMovement","fields":{"m_Enabled":1,"_rotateToTarget":1,"_forceReachedWhenTimeup":1,"_useSourceDirection":0,"_useTargetDirection":0,"_useStartToTarget":0,"_awayFromSourceAsDirection":0,"_flyToTargetLocationOnly":0,"_useSourceDirectionRandomArcAngleStart":0,"_useSourceToTargetRandomArcAngleStart":0,"_useSourceDirectionArcAngleWithRatio":0,"_useSourceToTargetArcAngleWithRatio":0,"_sourceDirectionArcAngleRatio":0.0,"_sourceToTargetArcAngle":0.0,"_adjustSourceToTargetArcAngleBySourceFace":0,"_flyToPredefinedLocation":0,"_predefinedLocation":0,"_freezeRotationZ":0,"_freezeRotationXY":0,"_exactMatchCameraForward":0,"_resetToTargetPosWhenReached":0,"_resetToTracetargetMapPosV3":0,"_handleWithIBuildableTarget":0,"_forceResetToTargetPosWhenReached":0,"_fixProjectileZWhenReached":0,"_fixOnProjectileReached":0,"_onlyReachedInTime":0.0,"_speed":10.0,"_acceleration":0.0,"_stayWhenReached":0,"_keepUpdateDirection":0,"_keepUpdateTargetpos":0,"_independentUpdateAfterReached":0,"_extendToLenth":0,"_extendLenth":15.0}}]}"##),
        "enemy_template_summon_action_ranges.json" => Cow::Borrowed(r##"{"x-2":[[2,-1],[2,0],[2,1],[1,-2],[1,-1],[1,0],[1,1],[1,2],[0,-2],[0,-1],[0,0],[0,1],[0,2],[-1,-2],[-1,-1],[-1,0],[-1,1],[-1,2],[-2,-1],[-2,0],[-2,1]]}"##),
        "enemy_tile_cast_deployment_assets.json" => Cow::Borrowed(r##"{"colliders":{},"ranges":{},"tokens":{}}"##),
        "enemy_tile_cast_deployment_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_tile_cast_deployment_projectiles.json" => Cow::Borrowed(r##"{}"##),
        "enemy_tile_spatial_effects_assets.json" => Cow::Borrowed(r##"{"ranges":{},"tokens":{}}"##),
        "enemy_tile_spatial_effects_hosts_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_toggle_checkers_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{},"ranges":{}}"##),
        "enemy_trace_enemy_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{}}"##),
        "enemy_transport_fields.json" => Cow::Borrowed(r##"{"schema":"ak_game.enemy-casting-fields.v1","enemies":{},"templates":{},"animations":{}}"##),
        "enemy_unit_fields.json" => Cow::Borrowed(r##"{"assets":{},"schema":"ak_game.enemy-unit-fields.v1"}"##),
        "env_system_assets.json" => Cow::Borrowed(r##"{"catalog":"","entities":{}}"##),
        "environment_buff_templates.json" => Cow::Borrowed(r##"{"schema":"ak_game.environment-buff-templates.v2","manager_classes":[],"callers":[],"templates":{}}"##),
        "equipment_bindings.json" => Cow::Borrowed(r##"{}"##),
        "equipment_charge_openers.json" => Cow::Borrowed(r##"{"skchr_catap2_1":{"sequence_class":"AbilitySequenceGroup","attack_class":"MultiMeleeAttack","attack":{"_atkScale":1.0,"_atkScaleKey":"atk_scale","_damageType":1,"_attackType":1,"_animKey":"Skill_1_Begin","_additionalTimes":4},"range_id":"2-2","selector_class":"BlockedOrAdvancedSelector","selector":{"_targetSide":2,"_targetMotion":1,"_limitTargetNum":0,"_limitedMaxTargetNumToBlockedCnt":0,"_ignoreHitRange":0},"predelay_guard_seconds":null},"skchr_catap2_2":{"sequence_class":"AbilitySequenceGroup","attack_class":"MeleeAttack","attack":{"_atkScale":1.0,"_atkScaleKey":"atk_scale","_damageType":1,"_attackType":1,"_animKey":"Skill_2_Begin"},"range_id":"2-2","selector_class":"BlockedOrAdvancedSelector","selector":{"_targetSide":2,"_targetMotion":1,"_limitTargetNum":0,"_limitedMaxTargetNumToBlockedCnt":0,"_ignoreHitRange":0},"predelay_guard_seconds":0.1599999964237213}}"##),
        "equipment_native_condition_templates.json" => Cow::Borrowed(r##"{}"##),
        "equipment_templates.json" => Cow::Borrowed(r##"{}"##),
        "equipment_token_occupancy.json" => Cow::Borrowed(r##"{"token_10000_silent_healrb":0,"token_10001_deepcl_tentac":1,"token_10002_kalts_mon3tr":1,"token_10003_cgbird_bird":0,"token_10004_otter_motter":1,"token_10005_mgllan_drone1":1,"token_10005_mgllan_drone2":1,"token_10005_mgllan_drone3":1,"token_10006_vodfox_doll":0,"token_10007_phatom_twin":1,"token_10008_cqbw_box":0,"token_10009_weedy_cannon":0,"token_10010_folivo_car":1,"token_10011_beewax_oblisk":0,"token_10012_rosmon_shield":0,"token_10013_robin_mine":0,"token_10014_bstalk_crab":0,"token_10015_dusk_drgn":0,"token_10016_rfrost_mine":0,"token_10017_skadi2_dedant":0,"token_10018_robrta_mach":0,"token_10019_nearl2_sword":0,"token_10020_ling_soul1":1,"token_10020_ling_soul2":1,"token_10020_ling_soul3":1,"token_10021_blkngt_hypnos":0,"token_10022_kazema_shadow":0,"token_10023_windft_wrench":0,"token_10024_ebnhlz_rcube":0,"token_10025_doroth_recttp":0,"token_10026_bgsnow_subbow":0,"token_10027_ironmn_pile1":0,"token_10027_ironmn_pile2":0,"token_10027_ironmn_pile3":0,"token_10028_vigil_wolf":0,"token_10029_slent2_protrb":0,"token_10030_mlyss_wtrman":0,"token_10031_swire2_gdtrap":0,"token_10032_jesca2_jckshd":0,"token_10034_ray_sndbst":0,"token_10035_wisdel_wward":0,"token_10036_lasher_mcbird":1,"token_10037_mitm_trshrb":0,"token_10040_siege2_vlion":0,"token_10044_wulfen_mine":0,"token_10054_phatm2_encdool":0,"token_10055_phatm2_mndclv":0,"token_10056_angel2_target":0,"token_10058_sbell2_icetgt":0}"##),
        "extra_projectile_inputs.json" => Cow::Borrowed(r##"{"objects":[],"schema":"ak_game.extra-projectile-inputs.v1","stage":""}"##),
        "fan_templates.json" => Cow::Borrowed(r##"{"templates":{}}"##),
        "filter_buff_checker_inputs.json" => Cow::Borrowed(r##"{"components":[]}"##),
        "g6_passive_hosts.json" => Cow::Borrowed(r##"{}"##),
        "giant_locate_ranges.json" => Cow::Borrowed(r##"{"assets":{},"schema":"ak_game.giant-locate-ranges.v1"}"##),
        "global_buffs.json" => Cow::Borrowed(r##"{"globals":{},"schema":"ak_game.global-buffs.v1","templates":{}}"##),
        "grid_position_ranges.json" => Cow::Borrowed(r##"{"schema":"ak_game.grid-position-ranges.v1","ranges":{"char_2027_wang/Modes/Default/Body/GeneralAbilities/SpawnToken/BuildStone/Selector":{"cells":[[-1,0],[1,0],[0,-1],[0,1]],"extendable":0,"blackboard":0},"char_2027_wang/Modes/Default/Body/GeneralAbilities/SpawnToken/Selector":{"cells":[[-1,0],[1,0],[0,-1],[0,1]],"extendable":0,"blackboard":0},"char_2027_wang/Modes/S2/Body/GeneralAbilities/SpawnToken/BuildStone/Selector":{"cells":[[-1,0],[1,0],[0,-1],[0,1]],"extendable":0,"blackboard":0},"char_2027_wang/Modes/S2/Body/GeneralAbilities/SpawnToken/Selector":{"cells":[[-1,0],[1,0],[0,-1],[0,1]],"extendable":0,"blackboard":0},"enemy_7086_xb2wrk/CommonAbilities/SurvivalTraceTarget/TileSelector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7088_xb2bullb/Modes/Default/Body/Attack/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7088_xb2bullb/Modes/Default/Body/Combat/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7088_xb2bullb_2/Modes/Default/Body/Attack/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7088_xb2bullb_2/Modes/Default/Body/Combat/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7089_xb2crabb/Modes/Default/Body/Attack/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7089_xb2crabb/Modes/Default/Body/Combat/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7089_xb2crabb_2/Modes/Default/Body/Attack/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7089_xb2crabb_2/Modes/Default/Body/Combat/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7091_xb2crab2b/Modes/Default/Body/Attack/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7091_xb2crab2b/Modes/Default/Body/Combat/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7091_xb2crab2b_2/Modes/Default/Body/Attack/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7091_xb2crab2b_2/Modes/Default/Body/Combat/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7094_xb2ostrch/Modes/Default/Body/Attack/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7094_xb2ostrch/Modes/Default/Body/Combat/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7094_xb2ostrch_2/Modes/Default/Body/Attack/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7094_xb2ostrch_2/Modes/Default/Body/Combat/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7109_xb2crab1b/Modes/Default/Body/Attack/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7109_xb2crab1b/Modes/Default/Body/Combat/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7109_xb2crab1b_2/Modes/Default/Body/Attack/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"enemy_7109_xb2crab1b_2/Modes/Default/Body/Combat/Selector":{"cells":[[0,0]],"extendable":0,"blackboard":0},"trap_545_xb2fmf/Others/Direction/Talents/2/TileSelector":{"cells":[[1,0],[-1,0],[0,1],[0,-1],[1,1],[1,-1],[-1,1],[-1,-1]],"extendable":0,"blackboard":0},"trap_547_xb2fmf2/Others/Direction/Talents/1/TileSelector":{"cells":[[1,0],[-1,0],[0,1],[0,-1],[1,1],[1,-1],[-1,1],[-1,-1]],"extendable":0,"blackboard":0}}}"##),
        "group_skill_effects.json" => Cow::Borrowed(r##"{"animations":{"char_4116_blkkgt":{"back":{"Skill_3_Begin":{"duration":0.2666666805744171,"events":[]},"Skill_3_End":{"duration":1.5666667222976685,"events":[{"float":0.0,"int":0,"name":"OnAttack","string":"","t":0.3333333432674408}]},"Skill_3_Loop":{"duration":3.1666667461395264,"events":[{"float":0.0,"int":0,"name":"OnAttack","string":"","t":0.1666666716337204},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":0.5},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":0.8333333134651184},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":1.1666666269302368},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":1.5},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":1.8333333730697632},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":2.1666667461395264},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":2.5},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":2.8333332538604736},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":3.1666667461395264}]}},"front":{"Skill_3_Begin":{"duration":0.2666666805744171,"events":[]},"Skill_3_End":{"duration":1.5666667222976685,"events":[{"float":0.0,"int":0,"name":"OnAttack","string":"","t":0.3333333432674408}]},"Skill_3_Loop":{"duration":3.1666667461395264,"events":[{"float":0.0,"int":0,"name":"OnAttack","string":"","t":0.1666666716337204},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":0.5},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":0.8333333134651184},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":1.1666666269302368},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":1.5},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":1.8333333730697632},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":2.1666667461395264},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":2.5},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":2.8333332538604736},{"float":0.0,"int":0,"name":"OnAttack","string":"","t":3.1666667461395264}]}}}},"harpoons":{"projectile_chr_blkkgt_s3":{"_pullForceLevel":0,"_linkDuration":1.0,"_lifeTime":1.0,"_pullSourceOffset":0.5},"projectile_chr_blkkgt_s3[end]":{"_pullForceLevel":0,"_linkDuration":1.0,"_lifeTime":1.0,"_pullSourceOffset":0.0}},"owners":{"skchr_blemsh_2":"char_423_blemsh","skchr_blkkgt_3":"char_4116_blkkgt","skchr_elysm_2":"char_401_elysm","skchr_etlchi_2":"char_4010_etlchi","skchr_lava2_2":"char_1011_lava2","skchr_spuria_2":"char_4015_spuria","skchr_toddi_1":"char_363_toddi","skchr_vendla_2":"char_494_vendla","skchr_yu_3":"char_2026_yu"}}"##),
        "healing_skill_operands.json" => Cow::Borrowed(r##"{"sensi_s_2[recover_magic]":{"character_keys":["char_4141_marcil"],"operation":"CheckTargetRootTile(BUFF_OWNER) -> ModifySp(BUFF_OWNER, magic_sp)"}}"##),
        "level_branch_triggers.json" => Cow::Borrowed(r##"{"records":[{"component_ordinal":24,"path":"enemy_1508_faust/Skills/SummonBallis/Trigger","prefab":"enemy_1508_faust","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":48,"path":"enemy_1510_frstar2/Modes/Reborn/Skills/SummonFrosts/Trigger","prefab":"enemy_1510_frstar2","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":55,"path":"enemy_1515_bsnake/Modes/Reborn/Skills/SummonFlame","prefab":"enemy_1515_bsnake","settings":{"_branchId":"","_isLoop":1,"m_Enabled":1}},{"component_ordinal":32,"path":"enemy_1521_dslily/Modes/Default/Skills/SummonTentac/Trigger","prefab":"enemy_1521_dslily","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":57,"path":"enemy_1521_dslily/Modes/G1/Skills/SummonTentacG1/Trigger","prefab":"enemy_1521_dslily","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":84,"path":"enemy_1521_dslily/Modes/G2/Skills/SummonTentacG2/Trigger","prefab":"enemy_1521_dslily","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":17,"path":"enemy_1522_captan/Modes/Default/Skills/SummonFcanon/Trigger","prefab":"enemy_1522_captan","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":21,"path":"enemy_1522_captan/Modes/Default/Skills/SummonBmbmot/Trigger","prefab":"enemy_1522_captan","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":53,"path":"enemy_1523_mandra/Modes/P2/Skills/SummonDupilr/Summon/Trigger","prefab":"enemy_1523_mandra","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":41,"path":"enemy_1524_bldkgt/Modes/Reborn/Skill/SummonBldbld/Trigger","prefab":"enemy_1524_bldkgt","settings":{"_branchId":"","_isLoop":1,"m_Enabled":1}},{"component_ordinal":60,"path":"enemy_1524_bldkgt/Modes/M2/Skill/SummonBldbld2/Trigger","prefab":"enemy_1524_bldkgt","settings":{"_branchId":"","_isLoop":1,"m_Enabled":1}},{"component_ordinal":18,"path":"enemy_1552_mmamiy/Skills/SummonAmblls","prefab":"enemy_1552_mmamiy","settings":{"_branchId":"","_isLoop":1,"m_Enabled":1}},{"component_ordinal":26,"path":"enemy_2006_flsnip/Skills/SummonBallis/Trigger","prefab":"enemy_2006_flsnip","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":38,"path":"enemy_2007_flwitch/Skills/SummonFrosts/Trigger","prefab":"enemy_2007_flwitch","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":18,"path":"enemy_2019_cshost/Modes/Default/Skills/Summon/Trigger","prefab":"enemy_2019_cshost","settings":{"_branchId":"","_isLoop":0,"m_Enabled":1}},{"component_ordinal":17,"path":"enemy_6013_smith/Skills/SummonSnflwr","prefab":"enemy_6013_smith","settings":{"_branchId":"branch_snflwr","_isLoop":0,"m_Enabled":1}}],"schema":"ak_game.level-branch-triggers.v1"}"##),
        "level_global_assets.json" => Cow::Borrowed(r##"{"schema":"m1.level-global-fields.current81.v1","gated_templates":[],"prefabs":{},"templates":{}}"##),
        "level_token_card_prefabs.json" => Cow::Borrowed(r##"{"card_samples":{},"entities":{},"schema":"ak_game.level-token-card-prefabs.v1","skill_variants":{},"skills":{},"templates":{}}"##),
        "map_heights.json" => Cow::Borrowed(r##"{"denominator":0,"generator":"","levels":{},"rule":"","schema":"ak_game.map-heights.v1","unresolved":{}}"##),
        "medic_chain_ranges.json" => Cow::Borrowed(r##"{"operators":{"char_4071_peper":"projectile_chr_peper"},"ranges":{"projectile_chr_peper":"x-4"}}"##),
        "melee_splash_inputs.json" => Cow::Borrowed(r##"{"objects":{},"schema":"ak_game.melee-splash-inputs.v1"}"##),
        "modifier_cancel.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.modifier-cancel.v1","contract":"deltaType==0 short-circuits true; otherwise MathUtil.IsZero(get_value)","epsilon_host":"existing current81 FP MathUtil epsilon: enemy_sm::IS_ZERO_RAW; strict abs(value)<epsilon"}"##),
        "module_runtime_ids.json" => Cow::Borrowed(r##"[]"##),
        "module_runtime_wave48_ids.json" => Cow::Borrowed(r##"["uniequip_002_accast","uniequip_002_acfend","uniequip_002_acguad","uniequip_002_acmedc","uniequip_002_acnipe","uniequip_002_acpion","uniequip_002_acspec","uniequip_002_acsupo","uniequip_002_akkord","uniequip_002_alanna","uniequip_002_amoris","uniequip_002_aphris","uniequip_002_aprot2","uniequip_002_asbest","uniequip_002_astesi","uniequip_002_bobb","uniequip_002_botany","uniequip_002_branch","uniequip_002_brigid","uniequip_002_cairn","uniequip_002_caper","uniequip_002_cathy","uniequip_002_cello","uniequip_002_cetsyr","uniequip_002_chilc","uniequip_002_chimes","uniequip_002_chnut","uniequip_002_christ","uniequip_002_closur","uniequip_002_ctable","uniequip_002_demetr","uniequip_002_dolris","uniequip_002_durnar","uniequip_002_etlchi","uniequip_002_glider","uniequip_002_harold","uniequip_002_haruka","uniequip_002_heidi","uniequip_002_hodrer","uniequip_002_ines","uniequip_002_jcinta","uniequip_002_ju","uniequip_002_kaitou","uniequip_002_kichi","uniequip_002_laios","uniequip_002_lemuen","uniequip_002_mantra","uniequip_002_mberry","uniequip_002_mcnist","uniequip_002_mlynar","uniequip_002_monstr","uniequip_002_mortis","uniequip_002_narant","uniequip_002_nasti","uniequip_002_necras","uniequip_002_nowell","uniequip_002_nymph","uniequip_002_oblvns","uniequip_002_odda","uniequip_002_papyrs","uniequip_002_pepe","uniequip_002_peper","uniequip_002_philae","uniequip_002_pianst"]"##),
        "motion_mask.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.motion-mask.v1","enums":{"MotionMask":{"members":{"NONE":{"value":0},"WALK_ONLY":{"value":1},"FLY_ONLY":{"value":2},"ALL":{"value":3}}}}}"##),
        "mount_points.json" => Cow::Borrowed(r##"{"denominators":{},"enemies":{},"generator":"","operators":{},"rule":"","schema":"ak_game.mount-points.v2","unresolved":{}}"##),
        "mystic_charge.json" => Cow::Borrowed(r##"{"rule":"","schema":"ak_game.mystic-charge.v1","select_groups":{},"units":{}}"##),
        "native_card_placement_assets.json" => Cow::Borrowed(r##"{"schema":"ak_game.native-card-placement.v1","tile_type_enum":{"NONE":0,"DEFAULT":1,"HOLE":2,"END":4,"START":8,"FAKE_HIGHLAND":16,"RESPAWN_ABNORMAL":32},"tile_type_dict":{"END":["tile_end","tile_end_cooperate","tile_allygoal"],"START":["tile_start","tile_start_cooperate","tile_enemygoal"],"HOLE":["tile_hole"],"FAKE_HIGHLAND":["tile_passable_wall","tile_passable_wall_forbidden"],"RESPAWN_ABNORMAL":["tile_sleep_wall","tile_sleep_road","tile_merope","tile_rarope"]},"mlyss_buff_key":"mlyss_wtrman_s_begin","ability_ignore_type_key":"allow_build_type_include_none_by_ability","projectile_ignore_type_key":"ignore_build_type_by_project","conditions":{},"constructor_retained_fields":[],"skill_display_sources":{},"skill_display_missing_classes":[],"mode_display":{},"mode_range_ids":{}}"##),
        "native_fp_division_vectors.json" => Cow::Borrowed(r##"{"derivation":"","vectors":[]}"##),
        "native_sequence_gameplay_sources.json" => Cow::Borrowed(r##"{"source_components":{},"enemies":{},"templates":{}}"##),
        "opera_buff_templates.json" => Cow::Borrowed(r##"{"schema":"ak_game.opera-buff-templates.v1","templates":{}}"##),
        "opera_commands.json" => Cow::Borrowed(r##"{"configs":{}}"##),
        "operator_attack_cast_assets.json" => Cow::Borrowed(r##"{"skills":{"skchr_texas_2":{"animation":"Skill","animation_seconds":2.1666667461395264,"max_animation_scale":2.0,"mount_point_type":2}},"projectiles":{"projectile_sword_rain":{"class":"SimpleProjectile","random_delay_to_born":0.5,"random_delay_key":null}}}"##),
        "operator_attack_slots.json" => Cow::Borrowed(r##"{"schema":"ak_game.operator-attack-slots.v1","units":{}}"##),
        "operator_born.json" => Cow::Borrowed(r##"{"schema":"ak_game.operator-born.v1","characters_with_field":462,"use_real_born_time_from_anim":["char_1012_skadi2","char_101_sora","char_1048_orchd2","char_4037_demetr","char_4134_cetsyr","char_4145_ulpia"],"born_clip_seconds":{"char_1012_skadi2":1.0,"char_101_sora":3.4666666984558105,"char_1048_orchd2":1.0,"char_4037_demetr":1.0,"char_4134_cetsyr":1.0,"char_4145_ulpia":1.0}}"##),
        "operator_mode_aura.json" => Cow::Borrowed(r##"{"validators":{},"grids":{},"skill_modes":{},"skill_stems":{},"unit_modes":{}}"##),
        "operator_mode_aura_equipment.json" => Cow::Borrowed(r##"{}"##),
        "operator_mode_aura_templates.json" => Cow::Borrowed(r##"{}"##),
        "operator_mode_buff_skills.json" => Cow::Borrowed(r##"{"skills":{},"templates":{}}"##),
        "operator_modes.json" => Cow::Borrowed(r##"{}"##),
        "operator_passive_carriers.json" => Cow::Borrowed(r##"{"common":{},"common_roots":0,"critical_callers":[],"schema":"ak_game.operator-passive-carriers.v1","templates":{}}"##),
        "operator_prefabs.json" => Cow::Borrowed(r##"{"cast_skills":{},"mode_others":{},"modes":{},"ops":{},"schema":"ak_game.operator-prefabs.v1","skills":{},"templates":{}}"##),
        "operator_selectable_groups.json" => Cow::Borrowed(r##"{"schema":"ak_game.operator-selectable-groups.v1","groups":{}}"##),
        "operator_traits.json" => Cow::Borrowed(r##"{"mode_general":{},"mount_point_types":{},"schema":"ak_game.operator-traits.v1","traits":{}}"##),
        "operator_withdraw.json" => Cow::Borrowed(r##"{"default":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":0.5},"operators_read":462,"rows":{"char_1033_swire2":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":0.0},"char_1036_fang2":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":1.0},"char_192_falco":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":1.0},"char_220_grani":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":1.0},"char_222_bpipe":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":1.0},"char_261_sddrag":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":1.0},"char_272_strong":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":0.0},"char_290_vigna":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":1.0},"char_322_lmlee":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":0.0},"char_4155_talr":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":0.0},"char_455_nothin":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":0.0},"char_496_wildmn":{"max_withdraw_cost_ratio_of_raw_cost":1.0,"withdraw_cost_recover_ratio":1.0}},"schema":"ak_game.operator-withdraw.v1"}"##),
        "operator_wrapped_skills.json" => Cow::Borrowed(r##"{"schema":"ak_game.operator-wrapped-skills.v1","skills":{},"templates":{}}"##),
        "predefined_animated_timing.json" => Cow::Borrowed(r##"{"abilities":{"trap_222_rgdysm/Modes/Default/Body/GeneralAbilities/Summon":{"clip":1.0,"hit":0.6333333253860474},"trap_253_boxnma/Modes/Default/Body/GeneralAbilities/HitAnimation":{"clip":0.699999988079071,"hit":0.06666667014360428},"trap_258_rgcssm/Modes/Default/Body/GeneralAbilities/SwitchAnimation":{"clip":null,"hit":null},"trap_258_rgcssm/Modes/M1/Body/GeneralAbilities/Summon":{"clip":1.0,"hit":0.6333333253860474}}}"##),
        "predefined_collision.json" => Cow::Borrowed(r##"{"schema":"arknights.character-root-collision.v1","status":"complete","character_denominator":0,"processed_count":0,"unprocessed_ids":[],"unsupported_ids":[],"missing_ids":[],"entities":{}}"##),
        "predefined_inert.json" => Cow::Borrowed(r##"{"inert":{"trap_097_hstone":{"buffs":[{"antis":[],"combo_immunes":[0],"combos":[],"flags":[7,15],"immunes":[0,16,12,23],"key":"hstone_c[log_killed]","life":2,"template":"log_killed"},{"antis":[],"combo_immunes":[],"combos":[],"flags":[],"immunes":[],"key":"hstone_c[log_born]","life":0,"template":"log_born"}]}},"refused":{"char_504_rguard":"no prefab binding","char_505_rcast":"no prefab binding","char_506_rmedic":"no prefab binding","char_507_rsnipe":"no prefab binding","trap_001_crate":"skills sktok_crate","trap_002_emp":"skills sktok_emp","trap_005_sensor":"skills sktok_sensor","trap_007_ballis":"skills sktok_ballis","trap_008_farm":"skills sktok_farm","trap_010_frosts":"skills sktok_frosts","trap_011_ore":"skills sktok_ore","trap_013_blower":"skills sktok_blower","trap_014_tower":"skills sktok_tower","trap_015_tree":"skills sktok_tree","trap_022_frosts_friend":"skills sktok_frosts_friend","trap_024_npcsld":"skills sktok_npcsld","trap_025_prison":"skills sktok_prison","trap_027_stone":"skills sktok_stone","trap_032_mound":"skills sktok_mound","trap_037_airsup":"skills sktok_airsup","trap_042_tidectrl":"skills sktok_tidectrl_1,sktok_tidectrl_2,sktok_tidectrl_3","trap_043_dupilr":"skills sktok_dupilr","trap_057_wpnsts":"skills sktok_wpnsts_1,sktok_wpnsts_2","trap_058_gunctrl":"skills sktok_gunctrl","trap_061_creep":"skills sktok_creep","trap_062_magicstart":"talents","trap_063_magicturn":"talents","trap_075_bgarmn":"skills sktok_bgarmn_1","trap_076_bgarms":"skills sktok_bgarms_1","trap_077_rmtarmn":"skills sktok_rmtarmn_1","trap_078_rmtarms":"skills sktok_rmtarms_1","trap_086_larva":"skills sktok_larva","trap_092_vgctrl":"skills sktok_vgctrl","trap_106_smtree":"skills sktok_smtree","trap_107_smpow":"skills sktok_smpow","trap_111_wdfarm":"skills sktok_wdfarm","trap_124_eradio":"skills sktok_eradio","trap_134_condtr":"skills sktok_condtr","trap_162_lrctrl":"skills sktok_lrctrl","trap_183_sheltk":"talents","trap_196_cnnon":"skills sktok_cnnon","trap_211_cjgtow":"skills sktok_cjgtow_1","trap_212_cjbtow":"skills sktok_cjbtow_1","trap_218_fttree":"skills sktok_fttree_1","trap_219_fttreant":"skills sktok_fttreant_1","trap_222_rgdysm":"skills sktok_rgdysm_1","trap_224_dyrbox":"skills sktok_dyrbox","trap_225_dysbox":"skills sktok_dysbox","trap_226_dychss":"talents","trap_238_dydfst":"skills sktok_dydfst_1,sktok_dydfst_2,sktok_dydfst_3,sktok_dydfst_4,sktok_dydfst_5","trap_239_dyffgd":"skills sktok_duelwal","trap_240_dyffdd":"skills sktok_duelwal","trap_251_buftrp":"components GlobalRange,TileSelector","trap_253_boxnma":"skills sktok_boxnma","trap_258_rgcssm":"skills sktok_rgcssm","trap_265_xdice1":"skills sktok_xdice1","trap_278_dyfgdd":"skills sktok_duelwal","trap_320_shtlbx":"skills sktok_shtlbx","trap_322_shrbox":"skills sktok_shrbox","trap_325_shfort":"skills sktok_shfort","trap_327_shchst":"skills sktok_shchst","trap_480_roadblockxb":"skills sktok_roadblock","trap_760_skztzs":"talents","trap_761_skzthx":"talents","trap_762_skztxy":"skills sktok_skztxy_1","trap_766_duelwal":"skills sktok_duelwal","trap_767_duelcdt":"skills sktok_duelcdt_1,sktok_duelcdt_2"},"schema":"ak_game.predefined-inert.v1"}"##),
        "predefined_prefabs.json" => Cow::Borrowed(r##"{"counts":{},"entities":{},"missing_skills":{},"policy":{},"schema":"ak_game.predefined-prefabs.v1","skill_routes":{},"skills":{},"templates":{}}"##),
        "predefined_range_colliders.json" => Cow::Borrowed(r##"{"schema":"ak_game.prefab-range-colliders.v1","entities":{"trap_086_larva":{"body_transform":null,"colliders":{"trap_086_larva/Modes/DarkMode/Body/Attack/AoeSelector":[{"class":"CircleCollider2D","enabled":true,"offset":[0.0,0.0],"size":null,"radius":1.100000023841858,"under_body":false,"body_affine":[1.0,0.0,0.0,1.0,0.0,0.0],"body_rotation_deg":0.0,"uniform_scale":1.0,"skew":0.0}]}},"trap_226_dychss":{"body_transform":null,"colliders":{"trap_226_dychss/Modes/S1/Body/Attack/Selector":[{"class":"CircleCollider2D","enabled":true,"offset":[0.0,0.0],"size":null,"radius":1.0,"under_body":false,"body_affine":[1.0,0.0,0.0,1.0,0.0,0.0],"body_rotation_deg":0.0,"uniform_scale":1.0,"skew":0.0}]}}},"operator_entities":{"sktok_larva":{"body_transform":null,"colliders":{"sktok_larva/PollutedArea/Trigger":[{"class":"CircleCollider2D","enabled":true,"offset":[0.0,0.0],"size":null,"radius":1.100000023841858,"under_body":false,"body_affine":[1.0,0.0,0.0,1.0,0.0,0.0],"body_rotation_deg":0.0,"uniform_scale":1.0,"skew":0.0}]}}},"templates":{"enemy_nhapos_t[born]":{"body":{"eventToActions":{"ON_BUFF_START":[{"$type":"Torappu.Battle.Action.Nodes+AttributeModifierWithLevelProgress, Assembly-CSharp","_targetType":"BUFF_OWNER","_attributeType":"ATK","_isFinalScale":false,"_guaranteedPercentageString":"guaranteed_percentage","_maxPercentageString":"max_percentage"},{"$type":"Torappu.Battle.Action.Nodes+AttributeModifierWithLevelProgress, Assembly-CSharp","_targetType":"BUFF_OWNER","_attributeType":"MAX_HP","_isFinalScale":false,"_guaranteedPercentageString":"guaranteed_percentage","_maxPercentageString":"max_percentage"},{"$type":"Torappu.Battle.Action.Nodes+AttributeModifierWithLevelProgress, Assembly-CSharp","_targetType":"BUFF_OWNER","_attributeType":"DEF","_isFinalScale":false,"_guaranteedPercentageString":"guaranteed_percentage","_maxPercentageString":"max_percentage"},{"$type":"Torappu.Battle.Action.Nodes+CheckCurrentLevelProgressRatio, Assembly-CSharp","_ownerType":"BUFF_OWNER","_levelProgressKey":"add_weapon_effect","_condType":"GE"},{"$type":"Torappu.Battle.Action.Nodes+CreateBuff, Assembly-CSharp","_buff":{"attributes":{"abnormalFlags":[],"abnormalImmunes":[],"abnormalAntis":[],"abnormalCombos":[],"abnormalComboImmunes":[],"attributeModifiers":[]},"buffKey":"nhapos_wepon_effect","loadFromDB":false,"isDurableBuff":false,"isDamageMissable":false,"isSilenceable":false,"isStunnable":false,"isFreezable":false,"isLevitatable":false,"isGroundBoundable":false,"statusResistable":"AUTOMATIC","templateKey":"empty","disableOverride":false,"overrideKey":null,"overrideType":"DEFAULT","maxStackCnt":1,"refreshRemainingTimeWhenStackMax":false,"clearAllStackCntWhenTimeUp":false,"maxValidStackCnt":-1,"independentCharacterSource":false,"overrideEffectKey":"enemy_nhapos_attack_weapon","overrideOnEventPriority":false,"onEventPriority":"DEFAULT","audioSignal":null,"lifeTimeType":"INFINITY","takeSnapshotWhenExtend":false,"durationKey":null,"remainingTimeKey":null,"lifeTime":0.0,"triggerLifeType":"IMMEDIATELY","triggerCnt":0,"triggerInterval":-1.0,"waitFirstTriggerInterval":true,"firstTriggerInterval":-1.0,"priority":-1,"priorityBBKeys":[],"stripBlackboardParamsWithBuffKey":false,"blackboard":[],"enableInitDirectionFromSource":false},"_buffOwner":"BUFF_OWNER","_useSpecialBuffSource":false,"_specialBuffSource":"BUFF_SOURCE","_isDerivedBuff":false,"_finishDerivedBuffIfParentFinish":false,"_inherateSourceProjectileFromParentBuff":false,"_hookEffectKeyFromSourceProjectile":false}],"ON_OWNER_KILLED":[{"$type":"Torappu.Battle.Action.Nodes+CreateEffect, Assembly-CSharp","_targetType":"BUFF_OWNER","_sourceType":"SOURCE","_effectKey":"enemy_nhapos_attack_range_end","_useSourceFaceVactor":false,"_useSourceToTargetDirection":false,"_useConstDirection":false,"_constDirection":"UP","_createEffectHoldBySource":false,"_createEffectConstDirectionHoldBySource":false,"_useAttackPlaybackSpeed":false,"_manualSetPlaybackSpeed":false,"_blackboardKey":"","_playbackSpeed":1.0}]}},"kinds":["AttributeModifierWithLevelProgress","CheckCurrentLevelProgressRatio","CreateBuff","CreateEffect"],"on_event_priority":"DEFAULT"}}}"##),
        "predefined_ranged_extra_projectiles.json" => Cow::Borrowed(r##"{"bindings_schema":"arknights-agent.interpreter.bindings.v1","entities":{},"schema":"ak_game.predefined-ranged-extra-projectiles.v1"}"##),
        "predefined_spawn_closure.json" => Cow::Borrowed(r##"{"entities":{},"schema":"ak_game.predefined-spawn-closure.v1","skill_routes":{},"skills":{},"templates":{}}"##),
        "prefab_around_target_assets.json" => Cow::Borrowed(r##"{"skills":{},"projectiles":{},"colliders":{}}"##),
        "prefab_other_ak.json" => Cow::Borrowed(r##"{}"##),
        "prefab_range_colliders.json" => Cow::Borrowed(r##"{"schema":"ak_game.prefab-range-colliders.v1","entities":{}}"##),
        "prefab_ranged_extra.json" => Cow::Borrowed(r##"{"skills":{},"projectiles":{}}"##),
        "projectile_hits.json" => Cow::Borrowed(r##"{"assets":{},"operators":{},"schema":"ak_game.projectile-hits.v1"}"##),
        "projectile_lifetimes.json" => Cow::Borrowed(r##"{"binding":{},"generator":"","projectiles":{},"schema":"ak_game.projectile-lifetimes.v1"}"##),
        "projectile_managed_by_source.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.projectile-managed-by-source.v1","keys":["projectile_char_ghost2_e_range","projectile_char_leizi2_s3","projectile_char_leizi2_s3_graphic","projectile_char_leizi2_s3_logic","projectile_char_leizi2_t_1","projectile_char_leizi2_t_1[start]","projectile_char_leizi2_t_1[start]_graphic","projectile_char_leizi2_t_1[start]_logic","projectile_char_leizi2_t_1_2","projectile_char_leizi2_t_1_2_graphic","projectile_char_leizi2_t_1_2_logic","projectile_char_leizi2_t_1_graphic","projectile_char_leizi2_t_1_logic","projectile_chr_angel2_t1","projectile_chr_angel2_t1_graphic","projectile_chr_angel2_t1_logic","projectile_chr_blaze2_s3","projectile_chr_blaze2_s3_graphic","projectile_chr_blaze2_s3_logic","projectile_chr_chen3_s3","projectile_chr_lemuen_s3_aim","projectile_chr_liesel_s2_1","projectile_chr_liesel_s2_2","projectile_chr_liesel_s2_3","projectile_chr_marcil_s3_mark","projectile_chr_marcil_s3_mark_graphic","projectile_chr_marcil_s3_mark_logic","projectile_chr_orchd2_t","projectile_cnnon_target_mark","projectile_enemy_achunt_ray","projectile_enemy_mnchrs_line","projectile_enemy_mnctur_mark","projectile_enemy_mnctur_mark_adv","projectile_enemy_mpprme_ray","projectile_enemy_mulaze_mark","projectile_enemy_shchmr_mark","projectile_enemy_shsdgo","projectile_enemy_xdmon[m2]"]}"##),
        "projectile_movements.json" => Cow::Borrowed(r##"{"binding":{},"generator":"","operator_ranged_heal":{},"projectiles":{},"schema":"ak_game.projectile-movements.v2"}"##),
        "projectile_stop_buffs.json" => Cow::Borrowed(r##"{"controllers":{},"active":{},"templates":{},"movements":{},"projectiles":{}}"##),
        "relic_buff_event_timers.json" => Cow::Borrowed(r##"{}"##),
        "relic_global_hosts.json" => Cow::Borrowed(r##"{"atk_up_locate_on_begin_tile":{"class":"CertainTileWithExtraRangeGlobalBuff","fields":{"_tileEffect":"","_excludeBorderTiles":0,"_selectTileType":0,"_tileBBKey":"","_tileRemovedEffectKey":"","_extraRangeID":0,"_excludeCenterTile":0,"_centerTileEffect":"rogue_4_relic_fight_6"}},"rogue_2_attribute_up[random_tile]":{"class":"RandomTileGlobalBuff","fields":{"_tileEffect":"rogue_2_relic_fight_127_buff","_excludeBorderTiles":0,"_buildableType":3,"_weightType":0}},"rogue_2_attribute_up_2[random_tile]":{"class":"RandomTileGlobalBuff","fields":{"_tileEffect":"rogue_2_relic_fight_128_buff","_excludeBorderTiles":0,"_buildableType":3,"_weightType":0}},"rogue_3_blackfog[random_tile]":{"class":"SharedRandomTileGlobalBuff","fields":{"_tileEffect":"enemy_smgrd_buff_03_range","_excludeBorderTiles":0,"_buildableType":3,"_weightType":1,"_tickForEnemy":1,"_tickInterval":0.30000001192092896}},"rogue_3_camouflagrange":{"class":"RandomTileWithExtraRangeGlobalBuff","fields":{"_tileEffect":"","_excludeBorderTiles":1,"_buildableType":3,"_weightType":0,"_extraRangeID":0,"_centerTileEffect":"rogue_3_relic_fight_11_02"}},"rogue_3_spchain":{"class":"RandomTileWithExtraRangeGlobalBuff","fields":{"_tileEffect":"","_excludeBorderTiles":1,"_buildableType":3,"_weightType":0,"_extraRangeID":0,"_centerTileEffect":"rogue_3_relic_fight_10"}},"rogue_4_finaldefense[end_tile]":{"class":"CertainTileWithExtraRangeGlobalBuff","fields":{"_tileEffect":"","_excludeBorderTiles":0,"_selectTileType":0,"_tileBBKey":"","_tileRemovedEffectKey":"","_extraRangeID":0,"_excludeCenterTile":0,"_centerTileEffect":"rogue_4_relic_fight_6"}},"rogue_5_copper_s_6[god_damage]":{"class":"RandomTileWithCertainKeyGlobalBuff","fields":{"_tileEffect":"rogue_5_lightning_01_crosshair","_excludeBorderTiles":1,"_buildableType":3,"_weightType":1,"tileKeys":["tile_dygmny_1","tile_dygmny_2","tile_dygmny_3"]}},"rogue_5_left_or_right_most_tile_col[attri_up]":{"class":"CertainTileAndChoseColTilesGlobalBuff","fields":{"_tileEffect":"mapeff_v063_ground_02","_excludeBorderTiles":0,"_tileKey":["tile_dygmny_1","tile_dygmny_3"],"_sequenceSelect":1}},"rogue_5_relic_farmer_1[cost]":{"class":"RandomTileWithCertainKeyGlobalBuff","fields":{"_tileEffect":"rogue_5_C_01","_excludeBorderTiles":1,"_buildableType":3,"_weightType":1,"tileKeys":["tile_dygmny_1","tile_dygmny_2","tile_dygmny_3"]}},"rogue_5_relic_legacy_140[camouflage]":{"class":"RandomTileWithCertainKeyGlobalBuff","fields":{"_tileEffect":"rogue_5_relic_legacy_140_buff","_excludeBorderTiles":1,"_buildableType":3,"_weightType":1,"tileKeys":["tile_dygmny_1","tile_dygmny_2","tile_dygmny_3"]}},"rogue_5_relic_legacy_141[modify_sp]":{"class":"RandomTileWithCertainKeyGlobalBuff","fields":{"_tileEffect":"rogue_5_relic_legacy_141_buff","_excludeBorderTiles":1,"_buildableType":3,"_weightType":1,"tileKeys":["tile_dygmny_1","tile_dygmny_2","tile_dygmny_3"]}},"rogue_5_relic_legacy_142[recovery]":{"class":"RandomTileWithCertainKeyGlobalBuff","fields":{"_tileEffect":"rogue_5_relic_legacy_142_buff","_excludeBorderTiles":1,"_buildableType":3,"_weightType":1,"tileKeys":["tile_dygmny_1","tile_dygmny_2","tile_dygmny_3"]}}}"##),
        "relic_remaining_prefabs.json" => Cow::Borrowed(r##"{"entities":{},"skills":{},"templates":{}}"##),
        "replacement_effects.json" => Cow::Borrowed(r##"{"schema":"ak_game.replacement-effects.v1","templates":{},"ranges":{}}"##),
        "replacement_skills.json" => Cow::Borrowed(r##"{"defaults":{},"replacement":{},"schema":"ak_game.replacement-skills.v1","unsupported_replacement":{}}"##),
        "roguelike_retain.json" => Cow::Borrowed(r##"{"schema":"ak_game.roguelike-retain.v1","topics":{"rogue_1":{"box_trap_ids":[],"gold_chest_trap_id":"trap_051_vultres","mimic_enemy_ids":["enemy_2001_duckmi","enemy_2002_bearmi"]},"rogue_2":{"box_trap_ids":["trap_065_normbox","trap_066_rarebox","trap_068_badbox"],"gold_chest_trap_id":"trap_051_vultres","mimic_enemy_ids":["enemy_2001_duckmi","enemy_2002_bearmi","enemy_2034_sythef","enemy_2085_skzjxd"]},"rogue_3":{"box_trap_ids":["trap_108_smbox","trap_109_smrbox","trap_110_smbbox"],"gold_chest_trap_id":"trap_051_vultres","mimic_enemy_ids":["enemy_2001_duckmi","enemy_2002_bearmi","enemy_2034_sythef"]},"rogue_4":{"box_trap_ids":["trap_757_skzbox","trap_759_skzwyx","trap_758_skzmbx"],"gold_chest_trap_id":"trap_051_vultres","mimic_enemy_ids":["enemy_2001_duckmi","enemy_2002_bearmi","enemy_2034_sythef","enemy_2085_skzjxd"]},"rogue_5":{"box_trap_ids":["trap_223_dynbox","trap_224_dyrbox","trap_225_dysbox"],"gold_chest_trap_id":"trap_051_vultres","mimic_enemy_ids":["enemy_2001_duckmi","enemy_2002_bearmi","enemy_2034_sythef","enemy_2085_skzjxd","enemy_2125_dylnpp"]},"rogue_6":{"box_trap_ids":["trap_321_shnbox","trap_322_shrbox","trap_323_shsbox","trap_320_shtlbx"],"gold_chest_trap_id":"trap_051_vultres","mimic_enemy_ids":["enemy_2001_duckmi","enemy_2002_bearmi","enemy_2034_sythef","enemy_2085_skzjxd","enemy_2125_dylnpp"]}}}"##),
        "rune_builtin_registry.json" => Cow::Borrowed(r##"{"schema":"ak_game.rune-builtin-registry.v1","registration_call_count":0,"unique_key_count":0,"keys":[],"registrations":[],"external_extensions":[]}"##),
        "rune_global_callers.json" => Cow::Borrowed(r##"{"schema":"ak_game.rune-global-caller-census.v1","runeCount":0,"physicalLevels":0,"callers":[]}"##),
        "rune_selector_enums.json" => Cow::Borrowed(r##"{"schema":"ak_game.pc-rune-selector-enums.v1","enums":{"Torappu.ProfessionCategory":{"underlying":"System.Int32","members":{"NONE":{"value":0},"WARRIOR":{"value":1},"SNIPER":{"value":2},"TANK":{"value":4},"MEDIC":{"value":8},"SUPPORT":{"value":16},"CASTER":{"value":32},"SPECIAL":{"value":64},"TOKEN":{"value":128},"TRAP":{"value":256},"PIONEER":{"value":512}}},"Torappu.BuildableType":{"underlying":"System.Int32","members":{"NONE":{"value":0},"MELEE":{"value":1},"RANGED":{"value":2},"ALL":{"value":3}}},"Torappu.PlayerSideMask":{"underlying":"System.Byte","members":{"ALL":{"value":0},"SIDE_A":{"value":2},"SIDE_B":{"value":4},"SIDE_C":{"value":8},"SIDE_D":{"value":16},"NONE":{"value":255}}},"Torappu.Battle.SideType":{"underlying":"System.Int32","members":{"NONE":{"value":0},"ALLY":{"value":1},"ENEMY":{"value":2},"BOTH_ALLY_AND_ENEMY":{"value":3},"NEUTRAL":{"value":4},"ALL":{"value":7}}}}}"##),
        "selector_rest_post_sort.json" => Cow::Borrowed(r##"{"rows":{},"schema":"ak_game.selector-rest-post-sort.v1"}"##),
        "separate_move_controllers.json" => Cow::Borrowed(r##"{"schema":"ak_game.separate-move-controllers.v1","enemies":{}}"##),
        "sight_range_assets.json" => Cow::Borrowed(r##"{"entities":{}}"##),
        "skill_begin_anim.json" => Cow::Borrowed(r##"{"schema":"ak_game.skill-begin-anim.v1","units":{}}"##),
        "skill_cast_hold.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.skill-cast-hold.v1","entries":{"skchr_sidero_1":{"ability":"Heal","time_mode":0,"pre_delay":0.0},"skcom_heal_self":{"ability":"Heal","time_mode":0,"pre_delay":0.0}}}"##),
        "skill_cast_lifecycle.json" => Cow::Borrowed(r##"{"schema":"ak_game.skill-cast-lifecycle.v1","entries":{}}"##),
        "skill_hit_buffs.json" => Cow::Borrowed(r##"{}"##),
        "skill_prefab_classes.json" => Cow::Borrowed(r##"{}"##),
        "skill_root_inputs.json" => Cow::Borrowed(r##"{"schema":"ak_game.skill-root-inputs.v1","entries":{},"templates":{}}"##),
        "skill_sp_recovery.json" => Cow::Borrowed(r##"{"schema":"ak_game.skill-sp-recovery.v1","entries":{},"unresolved":[]}"##),
        "source_attack_type.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.source-attack-type-enum.v1","enums":{"SourceAttackType":{"members":{"NONE":{"value":0},"NORMAL":{"value":1},"SPLASH":{"value":2},"BUFF":{"value":4},"ADDITION":{"value":8}}},"DamageType":{"members":{"NONE":{"value":0},"PHYSICAL":{"value":1},"MAGICAL":{"value":2},"PURE":{"value":3},"HEAL":{"value":4},"ELEMENT":{"value":5},"E_NUM":{"value":6}}},"DamageTypeMask":{"members":{"NONE":{"value":0},"PHYSICAL":{"value":2},"MAGICAL":{"value":4},"PURE":{"value":8},"HEAL":{"value":16},"ELEMENT":{"value":32},"ANY_ATTACK":{"value":46},"ANY_HEAL":{"value":16},"PHYSICAL_AND_MAGICAL":{"value":6},"ANY_ATTACK_EXCEPT_ELEMENT":{"value":14}}}}}"##),
        "source_condition_nodes.json" => Cow::Borrowed(r##"{"schema":"ak_game.source-condition-node-census.v1","counts":{},"nodes":[]}"##),
        "target_skills.json" => Cow::Borrowed(r##"{"schema":"ak_game.target-skills.v1","entities":{},"templates":{},"marker_reads":{}}"##),
        "template_body_fallback.json" => Cow::Borrowed(r##"{"templates":{}}"##),
        "tile_cast_character_collisions.json" => Cow::Borrowed(r##"{"schema":"arknights.required-character-token-trap-geometry.v1","entities":{}}"##),
        "tile_cast_enemy_collisions.json" => Cow::Borrowed(r##"{"schema":"arknights.current-root-enemy-colliders.v2","entities":{}}"##),
        "tile_height_enum.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.tile-height-enum.v1","enums":{"HeightType":{"members":{"LOWLAND":{"value":0},"HIGHLAND":{"value":1},"E_NUM":{"value":2}}}}}"##),
        "tile_move_cost.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.tile-move-cost.v1","classes":{"BuffTile":{"getter":"base_tile"},"CastTile":{"getter":"base_tile"},"CoopFootballTile":{"getter":"base_tile"},"CooperateEndTile":{"getter":"base_tile"},"CooperateStartTile":{"getter":"base_tile"},"CreepTile":{"getter":"base_tile"},"DirectionTile":{"getter":"base_tile"},"DynamicBuffQuickSandTile":{"getter":"base_tile"},"DynamicBuffTile":{"getter":"base_tile"},"DynamicBuffTileFixed":{"getter":"base_tile"},"DynamicBuffTileFixedWithExtraOptions":{"getter":"base_tile"},"DynamicBuffTileWithExtraOptions":{"getter":"base_tile"},"DynamicBuffWoodrdTile":{"getter":"base_tile"},"GravityButtonTile":{"getter":"base_tile"},"HoleTile":{"getter":"hole_tile"},"IceCornerTile":{"getter":"base_tile"},"IceTile":{"getter":"base_tile"},"ReplaceTile":{"getter":"base_tile"},"Tile":{"getter":"base_tile"},"UpdateableBuffTile":{"getter":"base_tile"},"WordTile":{"getter":"word_tile"}}}"##),
        "tile_obstacle.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.tile-obstacle.v1","classes":{"BuffTile":{"getter":"base_tile"},"CastTile":{"getter":"base_tile"},"CoopFootballTile":{"getter":"base_tile"},"CooperateEndTile":{"getter":"base_tile"},"CooperateStartTile":{"getter":"base_tile"},"CreepTile":{"getter":"base_tile"},"DirectionTile":{"getter":"base_tile"},"DynamicBuffQuickSandTile":{"getter":"base_tile"},"DynamicBuffTile":{"getter":"base_tile"},"DynamicBuffTileFixed":{"getter":"base_tile"},"DynamicBuffTileFixedWithExtraOptions":{"getter":"base_tile"},"DynamicBuffTileWithExtraOptions":{"getter":"base_tile"},"DynamicBuffWoodrdTile":{"getter":"base_tile"},"GravityButtonTile":{"getter":"base_tile"},"HoleTile":{"getter":"hole_tile"},"IceCornerTile":{"getter":"base_tile"},"IceTile":{"getter":"base_tile"},"ReplaceTile":{"getter":"base_tile"},"Tile":{"getter":"base_tile"},"UpdateableBuffTile":{"getter":"base_tile"},"WordTile":{"getter":"base_tile"}}}"##),
        "tile_option_enums.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.tile-option-enums.v1","enums":{"BuildableType":{"members":{"NONE":{"value":0},"MELEE":{"value":1},"RANGED":{"value":2},"ALL":{"value":3}}},"AdvancedBuildableMask":{"members":{"NONE":{"value":0},"DEFAULT":{"value":1},"DEEP_SEA":{"value":2},"TIDE_SEA":{"value":4},"NIGHT":{"value":8},"HIDE":{"value":16},"WOODRD_HOLE":{"value":32},"RIDGE_FIELD":{"value":64},"ENEMY_FTPRG":{"value":128},"RED_FOG":{"value":256},"ACT47SIDE_DURING_BALLOON_FLOAT":{"value":512},"ACT47SIDE_BANNED":{"value":1024}}}}}"##),
        "tile_prefabs.json" => Cow::Borrowed(r##"{"schema":"arknights.m1.tile-prefabs.v1","build_masks":{},"token_flags":{},"assets":{"tile_end":{"class":"Tile","classes":["Tile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}},"tile_fence":{"class":"Tile","classes":["Tile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}},"tile_fence_bound":{"class":"Tile","classes":["Tile","TileBlackboard"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[{"go_path":"tile_fence_bound","class":"TileBlackboard","kind":"other","fields":{"m_Enabled":1,"_blackboardPairs":[{"key":"tile_blockable","value":0.0,"valueStr":""}]}}],"extra_options":{}},"tile_floor":{"class":"Tile","classes":["Tile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}},"tile_flystart":{"class":"Tile","classes":["Tile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}},"tile_forbidden":{"class":"Tile","classes":["Tile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}},"tile_hole":{"class":"HoleTile","classes":["HoleTile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}},"tile_road":{"class":"Tile","classes":["Tile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}},"tile_start":{"class":"Tile","classes":["Tile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}},"tile_telin":{"class":"Tile","classes":["Tile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}},"tile_telout":{"class":"Tile","classes":["Tile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}},"tile_wall":{"class":"Tile","classes":["Tile"],"enabled":true,"target_options":{},"source_side":0,"buffs":[],"clear_on_leave":false,"default_blackboard":[],"inject_env_flag":true,"map_layer":0,"dynamic_buffs":[],"default_mode":0,"apply_enemy_on_switch":false,"root_behaviours":[],"extra_options":{}}},"templates":{}}"##),
        "toggle_group_assets.json" => Cow::Borrowed(r##"{"schema":"m1.current81.toggle-group.reference-closure.v1","components":[]}"##),
        "token_collision.json" => Cow::Borrowed(r##"{"schema":"arknights.character-root-collision.v1","character_denominator":0,"processed_count":0,"unprocessed_ids":[],"entities":{}}"##),
        "token_native_roots.json" => Cow::Borrowed(r##"{"entities":{},"schema":"ak_game.token-native-roots.v1"}"##),
        "token_occupied_counts.json" => Cow::Borrowed(r##"{}"##),
        "trap_block_radius.json" => Cow::Borrowed(r##"{"rows":{},"schema":"ak_game.trap-block-radius.v1"}"##),
        "unit_prefabs.json" => Cow::Borrowed(r##"{"attack_anims":{},"db_buffs":{},"enemies":{},"enemy_ignore_target_free":{},"op_ignore_target_free":{},"op_projectile":{},"projectiles":{},"schema":"ak_game.unit-prefabs.v1","templates":{}}"##),
        _ => Cow::Borrowed("{}"),
    }
}

#[cfg(feature = "embedded-data")]
pub fn get(name: &str) -> Cow<'static, str> {
    if let Some(&raw) = store().read().unwrap_or_else(|e| e.into_inner()).get(name) {
        if raw.starts_with(r#"{"$fmt":"ak.compact.v3""#) {
            if let Some(shared) = user_shared_slot().read().unwrap_or_else(|e| e.into_inner()).as_ref() {
                return Cow::Owned(shared.expand_doc(raw));
            }
            return Cow::Owned(embedded_shared().expand_doc(raw));
        }
        return Cow::Borrowed(raw);
    }
    Cow::Borrowed("{}")
}
