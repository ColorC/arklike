
use crate::combo_immune::{buff_input_masks, native_list_mask, NativeListKind as K};
use crate::component::{bind_buff};
use crate::prefab::PrefabBuff;
use serde_json::{json, Value};

#[test]
fn original_mask_methods_keep_int32_shift_semantics_without_admitting_gameplay() {
    assert_eq!(native_list_mask(&Value::Null, K::Combos).unwrap(), 0);
    assert_eq!(native_list_mask(&json!([]), K::Flags).unwrap(), 0);
    assert_eq!(native_list_mask(&json!([0, 64, -64, 0]), K::Combos).unwrap(), 1);
    assert_eq!(native_list_mask(&json!([63, -1]), K::Flags).unwrap(), i64::MIN);
    assert_eq!(native_list_mask(&json!([31, 32]), K::Flags).unwrap(), (1i64 << 31) | (1i64 << 32));
    assert_eq!(native_list_mask(&json!(["SLEEPING", "ISOLATE", "SLEEPING"]), K::Combos).unwrap(), 5);
    assert_eq!(native_list_mask(&json!(["E_NUM"]), K::Combos).unwrap(), 8);
    for v in [json!(1), json!({}), json!([null]), json!([true]), json!([1.5]), json!([2147483648i64]), json!(["unknown"])] {
        assert!(native_list_mask(&v, K::Combos).is_err(), "{v}");
    }
    assert!(native_list_mask(&json!(["SLEEPING"]), K::Flags).is_err());
}

#[test]
fn metadata_flag_defaults_match_the_existing_named_decoder_and_keep_private_flags() {
    let doc: Value = serde_json::from_str(crate::rule_data_str!("abnormal_enum_values.json")).unwrap();
    let flags = doc["values"]["AbnormalFlag"].as_object().unwrap();
    assert_eq!(flags.len(), 47);
    for (name, value) in flags {
        assert_eq!(crate::prefab::abnormal_flag_value(name), value.as_i64());
    }
    assert_eq!(native_list_mask(&json!(["UNMOVABLE", "UNMOVABLE_PRIVATE"]), K::Flags).unwrap(), (1 << 13) | (1 << 22));
    assert_eq!(native_list_mask(&json!(["STUNNED", "STUNNED_NO_AMPLIFY_DAMAGE"]), K::Flags).unwrap(), 1 | (1 << 19));
    assert_eq!(doc["values"]["AbnormalCombo"], json!({"SLEEPING":0,"SHELTERING":1,"ISOLATE":2,"E_NUM":3}));
}

#[test]
fn positive_projection_counts_require_both_lists_and_matching_lengths() {
    let mut b = PrefabBuff { abnormal_other: 1, ..Default::default() };
    assert!(buff_input_masks(&b).is_err());
    b.abnormal_combos = json!([0]);
    assert!(buff_input_masks(&b).is_err(), "missing anti list is not guessed empty");
    b.abnormal_antis = json!([]);
    assert_eq!(buff_input_masks(&b).unwrap(), (0, 1));
    b.abnormal_other = 0;
    assert!(buff_input_masks(&b).unwrap_err().contains("counts disagree"));
    b.abnormal_other = 1;
    b.abnormal_combos = json!("SLEEPING");
    assert!(buff_input_masks(&b).is_err());
    b.abnormal_combos = json!(["invalid"]);
    assert!(buff_input_masks(&b).is_err());
    assert_eq!(buff_input_masks(&PrefabBuff::default()).unwrap(), (0, 0), "old zero combined count has no entries");
}

#[test]
fn all_positive_embedded_projections_have_source_lists_and_original_masks() {
    fn walk(v: &Value, found: &mut usize) {
        match v {
            Value::Object(o) => {
                if o.get("abnormal_other").and_then(Value::as_u64).is_some_and(|n| n > 0) {
                    let b: PrefabBuff = serde_json::from_value(v.clone()).unwrap();
                    buff_input_masks(&b).unwrap();
                    *found += 1;
                    return;
                }
                for v in o.values() { walk(v, found); }
            }
            Value::Array(a) => for v in a { walk(v, found); },
            _ => {}
        }
    }
    let d: Value = serde_json::from_str(crate::rule_data_str!("unit_prefabs.json")).unwrap();
    let mut found = 0; walk(&d, &mut found);
    assert_eq!(found, 40);
    let sleep = &crate::prefab::get().db_buffs["sleep"];
    assert_eq!(buff_input_masks(sleep).unwrap(), (0, 1));
    let anti = &crate::prefab::get().db_buffs["resistable_abnormal_flag_anti"];
    assert_eq!(buff_input_masks(anti).unwrap(), (1 | (1 << 16) | (1 << 23), 0));
    let p = &crate::prefab::get().enemies["enemy_2036_syshop"];
    let sleep = p.comps.iter().flat_map(|c| c.buffs.values().flatten()).find(|b| b.key == "syshop_s[sleep]").unwrap();
    assert_eq!(buff_input_masks(sleep).unwrap(), (0, 1));
    let why = bind_buff(sleep, &|_| None, true, true).unwrap_err();
    assert!(why.contains("native anti=0x0, combo=0x1; attribute/status host missing"), "{why}");
}

fn row() -> Value {
    json!({"buffKey":"original_lists_probe", "templateKey":"empty", "lifeTimeType":2,
        "triggerLifeType":0, "overrideType":0, "overrideOnEventPriority":true, "onEventPriority":0,
        "attributes":{"abnormalFlags":[],"abnormalImmunes":[],"abnormalAntis":null,
            "abnormalCombos":["SLEEPING"],"abnormalComboImmunes":[],"attributeModifiers":[]}})
}

#[test]
fn db_native_and_inline_adapters_preserve_the_original_lists_and_still_refuse_sleep() {
    let raw = row();
    let db = crate::prefab::db_buff_of(&raw).unwrap();
    let native = crate::prefab::buff_of(&raw);
    for b in [&db, &native] {
        assert_eq!(b.abnormal_antis, json!([]), "explicit native null is known empty-mask input");
        assert_eq!(buff_input_masks(b).unwrap(), (0, 1));
        assert!(bind_buff(b, &|_| None, true, true).unwrap_err().contains("attribute/status host missing"));
    }
    let mut child = raw;
    child["lifeTimeType"] = json!("INFINITY");
    child["triggerLifeType"] = json!("IMMEDIATELY");
    child["overrideType"] = json!("DEFAULT");
    let body = json!({"eventToActions":{"ON_BUFF_START":[{
        "$type":"Torappu.Battle.Action.Nodes+CreateBuff, Assembly-CSharp",
        "_buffOwner":"BUFF_OWNER", "_buff":child}]}});
    let why = crate::nodes::with_owner_side(true, || crate::nodes::compile("original_lists_probe", &body, &|_| None, &|_| None)).unwrap_err();
    assert!(why.contains("native anti=0x0, combo=0x1; attribute/status host missing"), "{why}");
}
