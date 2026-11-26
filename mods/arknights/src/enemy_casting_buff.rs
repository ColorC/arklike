//! [STUB BuffDuringCastingFixed] Buffs belong to the caster for exactly its
//! cast, including pre-delay. BuffData supplies values/stack rules; ending a
//! cast removes its returned BuffUIDs, never every buff with the same key.
use crate::{component::CBuff, prefab::EnemyPrefab, world::Uid};

// Recursive CreateBuff edges bind lazily at the actual event; the ordinary
// BuffStore still owns every returned child UID and parent relationship.
fn bind(
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Option<CBuff>, String> {
    bind_literal(b, bb, true, true)
}

/// [STUB AbnormalAnti] Casting BuffData rejects matching ordinary status
/// Buffs while enabled. Keep the original lists on assets; only the bound
/// runtime plan carries the literal anti mask.
pub(crate) fn bind_literal(b:&crate::prefab::PrefabBuff,bb:&dyn Fn(&str)->Option<f64>,enemy:bool,known:bool)->Result<Option<CBuff>,String>{
    // The shared devour holder is a mode controller template. It owns the
    // card/deck lock and release lifecycle, so it must be intercepted before
    // ordinary template event compilation (which would reject its
    // ON_BUFF_FINISH card nodes as a lazy child).
    if b.template == "enemy_common[devour_holder]" {
        return match crate::enemy_passive_event_hosts::bind_literal(b, bb, enemy, known) {
            Some(result) => result,
            None => Err("devour holder Host missing".into()),
        };
    }
    let (anti,combo)=crate::combo_immune::buff_input_masks(b)?;
    if anti==0 && combo==1 {return crate::enemy_casting_animation_sequence_hosts::bind_sleep(b,bb,enemy,known);}
    if anti==0 || combo!=0{return crate::enemy_passive_blackboard::bind_buff(b,bb,enemy,known);}
    if anti&!((1i64<<46)-1)!=0{return Err(format!("buff {}: anti flag outside ordinary native range",b.key));}
    let mut mask=0;
    for flag in 0..46 {
        if anti&(1i64<<flag)!=0 {
            mask|=crate::buff::abn_from_native(flag).or_else(||crate::buff::abn_from_native_c23(flag))
                .ok_or_else(||format!("buff {}: anti flag {flag} has no ordinary status consumer",b.key))?;
        }
    }
    let mut data=b.clone();data.abnormal_other=0;data.abnormal_antis=serde_json::json!([]);data.abnormal_combos=serde_json::json!([]);
    let mut bound=crate::enemy_passive_blackboard::bind_buff(&data,bb,enemy,known)?;
    if let Some(bound)=&mut bound {
        let graph=bound.graph.get_or_insert_with(||std::sync::Arc::new(crate::nodes::Graph::default()));
        std::sync::Arc::make_mut(graph).literal_anti=mask;
    }
    Ok(bound)
}

fn owner_actions(actions:&serde_json::Value)->serde_json::Value {
    // [STUB ActionToOwner] Its authored owner/source roles resolve to the
    // actual ability caster, without inventing a Buff instance for actions.
    fn walk(v:&mut serde_json::Value){
        match v {
            serde_json::Value::Object(m)=>for (key,value) in m {
                if value.as_str()==Some("ABILITY_OWNER") || (matches!(key.as_str(),"_targetType"|"_sourceType"|"_ownerType"|"_target"|"_buffOwner"|"_specialBuffSource")
                    && value.as_str().is_some_and(|s|matches!(s,"BUFF_OWNER"|"BUFF_SOURCE"))) {*value="SOURCE".into();}
                else {walk(value);}
            },
            serde_json::Value::Array(a)=>for value in a {walk(value);},
            _=>{}
        }
    }
    let mut result=actions.clone();walk(&mut result);result
}

#[derive(serde::Deserialize)]
pub(crate) struct Fields {
    #[serde(default, rename = "cid", alias = "source_path_id")]
    pub(crate) source_path_id:Option<i64>,
    #[serde(default)]
    pub(crate) source_kind:Option<String>,
    pub(crate) component_index: usize,
    pub(crate) path: String,
    pub(crate) class: String,
    pub(crate) opts: std::collections::BTreeMap<String, serde_json::Value>,
    pub(crate) actions: Option<serde_json::Value>,
}
#[derive(serde::Deserialize)]
pub(crate) struct FieldFile {
    #[serde(default)]
    pub(crate) source_components:std::collections::BTreeMap<String,Vec<Fields>>,
    pub(crate) enemies: std::collections::BTreeMap<String, Vec<Fields>>,
    #[serde(default)]
    pub(crate) templates: std::collections::BTreeMap<String, crate::prefab::TemplateInfo>,
    #[serde(default)]
    pub(crate) animations:
        std::collections::BTreeMap<String, std::collections::BTreeMap<String, serde_json::Value>>,
}

fn field_data() -> &'static FieldFile {
    static FIELDS: std::sync::OnceLock<FieldFile> = std::sync::OnceLock::new();
    FIELDS.get_or_init(|| {
        let mut fields: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_casting_fields.json"))
            .expect("casting fields schema");
        let route: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_route_movement_lifecycle_fields.json")).expect("route lifecycle fields");
        for (key,value) in route.enemies {fields.enemies.insert(key,value);}
        for (key,value) in route.templates {fields.templates.entry(key).or_insert(value);}
        for (key,value) in route.animations {fields.animations.entry(key).or_insert(value);}
        // [STUB EmptyAnimatedAbility] Explicit zeros and serialized actions
        // are asset inputs too; the sparse prefab alone omits them.
        let animated: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_empty_animated_fields.json"))
            .expect("empty animated fields schema");
        for (key,value) in animated.enemies { fields.enemies.entry(key).or_insert(value); }
        for (key,value) in animated.templates { fields.templates.entry(key).or_insert(value); }
        for (key,value) in animated.animations { fields.animations.entry(key).or_insert(value); }
        let active: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_active_buff_fields.json"))
            .expect("active buff fields schema");
        for (key,value) in active.enemies { fields.enemies.insert(key,value); }
        for (key,value) in active.templates { fields.templates.entry(key).or_insert(value); }
        for (key,value) in active.animations { fields.animations.entry(key).or_insert(value); }
        let passive: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_passive_templates_fields.json"))
            .expect("passive template dependencies");
        for (key,value) in passive.enemies {fields.enemies.insert(key,value);}
        for (key,value) in passive.templates {fields.templates.entry(key).or_insert(value);}
        for (key,value) in passive.animations {fields.animations.entry(key).or_insert(value);}
        let blackboard: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_passive_blackboard_fields.json"))
            .expect("passive blackboard dependencies");
        for (key,value) in blackboard.enemies {fields.enemies.insert(key,value);}
        for (key,value) in blackboard.templates {fields.templates.entry(key).or_insert(value);}
        for (key,value) in blackboard.animations {fields.animations.entry(key).or_insert(value);}
        let events: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_passive_event_hosts_fields.json"))
            .expect("passive event Host dependencies");
        for (key,value) in events.enemies {fields.enemies.insert(key,value);}
        for (key,value) in events.templates {fields.templates.insert(key,value);}
        for (key,value) in events.animations {fields.animations.insert(key,value);}
        let toggles: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_toggle_checkers_fields.json"))
            .expect("toggle checker and cast dependencies");
        for (key,value) in toggles.enemies {fields.enemies.insert(key,value);}
        for (key,value) in toggles.templates {fields.templates.insert(key,value);}
        for (key,value) in toggles.animations {fields.animations.insert(key,value);}
        // [STUB DurbusAbility] Explicit zero/empty fields and sibling
        // selector/validator/Buff dependencies from all 20 transport assets.
        let transport: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_transport_fields.json"))
            .expect("transport fields schema");
        for (key,value) in transport.enemies {fields.enemies.insert(key,value);}
        for (key,value) in transport.templates {fields.templates.entry(key).or_insert(value);}
        for (key,value) in transport.animations {fields.animations.entry(key).or_insert(value);}
        let owner: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_owner_buff_hosts_fields.json"))
            .expect("owner buff Host dependencies");
        for (key,value) in owner.enemies {fields.enemies.insert(key,value);}
        for (key,value) in owner.templates {fields.templates.insert(key,value);}
        for (key,value) in owner.animations {fields.animations.insert(key,value);}
        let damage_events: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_damage_event_hosts_fields.json"))
            .expect("damage event casting dependencies");
        for (key,value) in damage_events.enemies {fields.enemies.insert(key,value);}
        for (key,value) in damage_events.templates {fields.templates.entry(key).or_insert(value);}
        for (key,value) in damage_events.animations {fields.animations.entry(key).or_insert(value);}
        let groups: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_ability_groups_fields.json"))
            .expect("ability group dependencies");
        for (key,value) in groups.enemies { fields.enemies.insert(key,value); }
        for (key,value) in groups.templates { fields.templates.insert(key,value); }
        for (key,value) in groups.animations { fields.animations.insert(key,value); }
        let reborn: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_reborn_lifecycle_fields.json"))
            .expect("reborn lifecycle dependencies");
        for (key,value) in reborn.enemies { fields.enemies.insert(key,value); }
        for (key,value) in reborn.templates { fields.templates.insert(key,value); }
        for (key,value) in reborn.animations { fields.animations.insert(key,value); }
        let skills: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_skill_object_hosts_fields.json")).expect("skill object fields");
        for (key,value) in skills.enemies { fields.enemies.insert(key,value); }
        for (key,value) in skills.templates { fields.templates.insert(key,value); }
        for (key,value) in skills.animations { fields.animations.insert(key,value); }
        // [STUB SpecialRangedAttack] Literal ability fields and direct dependencies.
        let special: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_special_ranged_hosts_fields.json"))
            .expect("special ranged fields");
        fields.enemies.extend(special.enemies);
        fields.templates.extend(special.templates);
        for (key,clips) in special.animations {fields.animations.entry(key).or_default().extend(clips);}
        let lifecycle: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_buff_lifecycle_fields.json")).expect("buff lifecycle fields");
        for (key,value) in lifecycle.enemies { fields.enemies.insert(key,value); }
        for (key,value) in lifecycle.templates { fields.templates.entry(key).or_insert(value); }
        for (key,value) in lifecycle.animations { fields.animations.entry(key).or_insert(value); }
        let attacks: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_attack_payload_hosts_fields.json")).expect("attack payload fields");
        for (key,value) in attacks.enemies { fields.enemies.insert(key,value); }
        for (key,value) in attacks.templates { fields.templates.insert(key,value); }
        for (key,value) in attacks.animations { fields.animations.insert(key,value); }
        let owner: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_casting_owner_action_hosts_fields.json")).expect("owner action fields");
        fields.enemies.extend(owner.enemies);
        fields.templates.extend(owner.templates);
        for (key, clips) in owner.animations { fields.animations.entry(key).or_default().extend(clips); }
        let targeting: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_target_range_selector_hosts_fields.json")).expect("target range dependencies");
        fields.enemies.extend(targeting.enemies);
        fields.templates.extend(targeting.templates);
        for (key, clips) in targeting.animations { fields.animations.entry(key).or_default().extend(clips); }
        let modifier: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_modifier_damage_event_hosts_fields.json")).expect("modifier damage fields");
        for (key,value) in modifier.enemies {fields.enemies.insert(key,value);}
        for (key,value) in modifier.templates {fields.templates.entry(key).or_insert(value);}
        for (key,value) in modifier.animations {fields.animations.entry(key).or_insert(value);}
        let summon: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_template_summon_action_hosts_fields.json")).expect("template summon action fields");
        fields.enemies.extend(summon.enemies);
        fields.templates.extend(summon.templates);
        for (key, clips) in summon.animations { fields.animations.entry(key).or_default().extend(clips); }
        let payload:FieldFile=serde_json::from_str(crate::rule_data_str!("enemy_projectile_payload_hosts_fields.json")).expect("projectile payload dependencies");
        fields.enemies.extend(payload.enemies);
        fields.templates.extend(payload.templates);
        for (key,clips) in payload.animations {fields.animations.entry(key).or_default().extend(clips);}
        let context: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_attack_context_hosts_fields.json")).expect("attack context fields");
        // Scope projection owns component paths, never a whole shared enemy.
        for (key,incoming) in context.enemies {
            let paths=incoming.iter().map(|f|f.path.clone()).collect::<std::collections::BTreeSet<_>>();
            let current=fields.enemies.entry(key).or_default();
            current.retain(|f|!paths.contains(&f.path));current.extend(incoming);
        }
        fields.templates.extend(context.templates);
        for (key,clips) in context.animations {fields.animations.entry(key).or_default().extend(clips);}
        // [STUB ProjectileToTileAbility/SpawnTokenOnTileAbility] Explicit tile
        // fields, including authored zeros, and direct Buff/animation inputs.
        let tile: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_tile_cast_deployment_hosts_fields.json")).expect("tile deployment fields");
        for (key,incoming) in tile.enemies {
            let paths=incoming.iter().map(|f|f.path.clone()).collect::<std::collections::BTreeSet<_>>();
            let current=fields.enemies.entry(key).or_default();
            current.retain(|f|!paths.contains(&f.path));current.extend(incoming);
        }
        fields.templates.extend(tile.templates);
        for (key, clips) in tile.animations { fields.animations.entry(key).or_default().extend(clips); }
        let sequence: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_casting_animation_sequence_hosts_fields.json")).expect("casting animation/sequence fields");
        for (key,incoming) in sequence.enemies {
            let paths=incoming.iter().map(|f|f.path.clone()).collect::<std::collections::BTreeSet<_>>();
            let current=fields.enemies.entry(key).or_default();
            current.retain(|f|!paths.contains(&f.path));current.extend(incoming);
        }
        fields.templates.extend(sequence.templates);
        for (key,clips) in sequence.animations {fields.animations.entry(key).or_default().extend(clips);}
        // [STUB HitBehaviour/Heal] Merge only assigned object paths.
        let hit_heal: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_projectile_hit_heal_hosts_fields.json")).expect("hit/heal dependencies");
        for (key,incoming) in hit_heal.enemies {
            let paths=incoming.iter().map(|f|f.path.clone()).collect::<std::collections::BTreeSet<_>>();
            let current=fields.enemies.entry(key).or_default();
            current.retain(|f|!paths.contains(&f.path));current.extend(incoming);
        }
        fields.templates.extend(hit_heal.templates);
        for (key,clips) in hit_heal.animations {fields.animations.entry(key).or_default().extend(clips);}
        crate::enemy_passive_attachment_appearance_hosts::merge_fields(&mut fields);
        crate::enemy_attack_animation_multihit_hosts::merge_fields(&mut fields);
        // [STUB TileSelector/Transport] Only this slice's paths and their
        // direct references own the restored options, Buffs and animations.
        let spatial: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_tile_spatial_effects_hosts_fields.json")).expect("tile spatial fields");
        for (key,incoming) in spatial.enemies {
            let paths=incoming.iter().map(|f|f.path.clone()).collect::<std::collections::BTreeSet<_>>();
            let current=fields.enemies.entry(key).or_default();
            current.retain(|f|!paths.contains(&f.path));current.extend(incoming);
        }
        fields.templates.extend(spatial.templates);
        for (key,clips) in spatial.animations {fields.animations.entry(key).or_default().extend(clips);}
        crate::enemy_global_unique_environment_hosts::merge_fields(&mut fields);
        // [STUB persistent projectile hosts] Merge only this fixed slice's
        // component paths, preserving other workers' fields on the same enemy.
        let persistent: FieldFile=serde_json::from_str(crate::rule_data_str!("enemy_persistent_projectile_hosts_fields.json")).expect("persistent projectile fields");
        for (key,incoming) in persistent.enemies {
            let paths=incoming.iter().map(|f|f.path.clone()).collect::<std::collections::BTreeSet<_>>();
            let current=fields.enemies.entry(key).or_default();
            current.retain(|f|!paths.contains(&f.path));current.extend(incoming);
        }
        crate::enemy_headshot_payload_hosts::merge_fields(&mut fields);
        crate::enemy_skill_binding_equipment_hosts::merge_fields(&mut fields);
        crate::enemy_bounce_physics_hosts::merge_fields(&mut fields);
        crate::enemy_element_attack_payload_hosts::merge_fields(&mut fields);
        crate::enemy_attack_spatial_timing_payload_hosts::merge_fields(&mut fields);
        crate::enemy_attack_multitarget_mode_payload_hosts::merge_fields(&mut fields);
        let source:FieldFile=serde_json::from_str(crate::rule_data_str!("native_sequence_gameplay_sources.json")).expect("original Sequence gameplay sources");
        fields.source_components.extend(source.source_components);
        fields.templates.extend(source.templates);
        // A7: trace abilities and their selector / range / validator fields
        // (scripts/m1_enemy_trace_enemy_fields.py); only (path, class)
        // components no other table restores, never a whole shared enemy.
        let trace: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_trace_enemy_fields.json")).expect("enemy trace fields");
        for (key,incoming) in trace.enemies {
            let current=fields.enemies.entry(key).or_default();
            let have=current.iter().map(|f|(f.path.clone(),f.class.clone())).collect::<std::collections::BTreeSet<_>>();
            current.extend(incoming.into_iter().filter(|f|!have.contains(&(f.path.clone(),f.class.clone()))));
        }
        // A7: Spine clips (main, else front set) no table above carried
        // (scripts/m1_enemy_animation_fill.py); never replaces a clip.
        let fill: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_animation_fill.json")).expect("enemy animation fill");
        for (key,clips) in fill.animations {
            let current=fields.animations.entry(key).or_default();
            for (name,clip) in clips {current.entry(name).or_insert(clip);}
        }
        fields
    })
}

pub(crate) fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    field_data().templates.get(key)
}

/// The clip `key` of `prefab`'s animator; a grafted key (C14) looks in the
/// base's animator, then in each donor's.
fn animation_clip(prefab: &str, key: &str) -> Option<&'static serde_json::Value> {
    let all = &field_data().animations;
    if let Some(c) = all.get(prefab).and_then(|m| m.get(key)) {
        return Some(c);
    }
    let (base, paths) = crate::prefab::graft_parts(prefab)?;
    std::iter::once(base).chain(paths.into_iter().filter_map(|g| g.split('/').next()))
        .find_map(|k| all.get(k).and_then(|m| m.get(key)))
}

pub(crate) fn animation(prefab: &str, key: &str) -> Option<(crate::fp::Fp, Option<crate::fp::Fp>)> {
    let clip = animation_clip(prefab, key)?;
    let duration = clip["duration"]
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)?;
    let hit = clip["events"]
        .as_array()
        .and_then(|events| events.iter().find(|e| e["name"] == "OnAttack"))
        .and_then(|e| e["t"].as_f64())
        .map(crate::fp::Fp::from_data);
    Some((crate::fp::Fp::from_data(duration), hit))
}

pub(crate) fn animation_events(prefab:&str,key:&str)->Option<Vec<crate::fp::Fp>> {
    let clip=animation_clip(prefab,key)?;
    Some(clip["events"].as_array()?.iter().filter(|e|e["name"]=="OnAttack").filter_map(|e|e["t"].as_f64().map(crate::fp::Fp::from_data)).collect())
}
pub(crate) fn known_absent_animation(prefab:&str,key:&str)->bool {
    // Complete offline clip inventories for this slice distinguish a named
    // visual clip that does not exist from an unavailable animation asset.
    static DATA:std::sync::OnceLock<serde_json::Value>=std::sync::OnceLock::new();
    DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("enemy_casting_animation_sequence_hosts_fields.json")).unwrap())["animations"].get(prefab).and_then(|v|v.as_object()).is_some_and(|clips|!clips.contains_key(key))
}

pub(crate) fn with_fields(p: &EnemyPrefab, key: &str) -> Result<EnemyPrefab, String> {
    let fields = field_data();
    let mut out = p.clone();
    // C14: a grafted key reads the base's rows at their own indices (the
    // base comps come first), then each donor's rows for the grafted
    // objects at the index the same component has in `p`. A donor key
    // with a grafted `p` (callers that key by an object's path) reads the
    // rows of the components `p` has.
    let own = p.comps.first().is_none_or(|c| c.path.split('/').next().is_some_and(|r| r.eq_ignore_ascii_case(key)));
    let sources: Vec<(&str, Option<&str>)> = match crate::prefab::graft_parts(key) {
        Some((base, paths)) => std::iter::once((base, None)).chain(paths.into_iter().map(|g| (g.split('/').next().unwrap_or(""), Some(g)))).collect(),
        None if own => vec![(key, None)],
        None => vec![(key, Some(key))],
    };
    for (src, graft) in sources {
    if let Some(fields) = fields.enemies.get(src) {
        for field in fields {
            let index = match graft {
                None => field.component_index,
                Some(g) => {
                    if !crate::prefab::under(&field.path, g) {
                        continue;
                    }
                    let donor = crate::prefab::get().enemies.get(src).ok_or("casting component identity missing")?;
                    let same = |c: &crate::prefab::Comp| c.path == field.path && c.class == field.class;
                    let nth = donor.comps.iter().take(field.component_index).filter(|c| same(c)).count();
                    let Some(i) = out.comps.iter().enumerate().filter(|(_, c)| same(c)).nth(nth).map(|(i, _)| i) else { continue };
                    i
                }
            };
            let c = out
                .comps
                .get_mut(index)
                .ok_or("casting component identity missing")?;
            if c.path != field.path || c.class != field.class {
                return Err("casting component identity mismatch".into());
            }
            let raw =
                serde_json::json!({"class":field.class,"go_path":field.path,"fields":field.opts});
            c.buffs.extend(crate::prefab::comp_of(&raw).buffs);
            if matches!(c.class.as_str(), "BuffToOwnerDuringAbility" | "ExtraAbilityPreloads") {
                c.kind = "other".into();
            }
            c.opts.extend(field.opts.clone());
            if let Some(actions) = &field.actions {
                c.actions = Some(actions.clone());
                crate::prefab::node_kinds(actions, &mut c.nodes);
            }
        }
    }
    if let Some(sources)=fields.source_components.get(src){
        for source in sources.iter().filter(|s| graft.is_none_or(|g| crate::prefab::under(&s.path, g))) {
            let id=source.source_path_id.ok_or("original component source PathID missing")?;
            let kind=source.source_kind.as_deref().ok_or("original component source kind missing")?;
            let raw=serde_json::json!({"class":source.class,"go_path":source.path,"kind":kind,"cid":id,"fields":source.opts});
            let mut component=crate::prefab::comp_of(&raw);component.opts.extend(source.opts.clone());
            if let Some(actions)=&source.actions{component.actions=Some(actions.clone());crate::prefab::node_kinds(actions,&mut component.nodes);}
            crate::native_component_source::merge(&mut out,crate::native_component_source::Source{path:source.path.clone(),class:source.class.clone(),path_id:id,kind:kind.into(),component})?;
        }
    }
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct Behaviour {
    /// Native cast event which starts this exact component list.
    pub start: u8,
    pub end: u8,
    /// Preserve component identity even when two components share a path.
    pub component_index: usize,
    pub buffs: Vec<CBuff>,
}

pub fn compile(
    p: &EnemyPrefab,
    path: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Vec<Behaviour>, String> {
    compile_filtered(p, path, bb, &[], true)
}

fn compile_filtered(
    p: &EnemyPrefab,
    path: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
    skip: &[String],
    include_owner_during: bool,
) -> Result<Vec<Behaviour>, String> {
    let original = with_fields(
        p,
        path.split('/').next().ok_or("casting owner path missing")?,
    )?;
    let p = &original;
    // [STUB BuffDuringCasting] Serialized cast immunity lists share the
    // exact returned-UID lifetime from cast start (2) to cast end (3).
    p.comps
        .iter()
        .enumerate()
        .filter(|(_, c)| c.path == path && (matches!(c.class.as_str(),"BuffDuringCastingFixed"|"BuffDuringCasting")
            || include_owner_during && c.class == "BuffToOwnerDuringAbility"))
        .map(|(component_index, c)| {
            let (start, end) = if matches!(c.class.as_str(),"BuffDuringCastingFixed"|"BuffDuringCasting") { (2, 3) } else {
                let start = c.opt_i64("_startEvent");
                let end = c.opt_i64("_endEvent");
                if !matches!(start, 2 | 4 | 5) || !matches!(end, 3 | 4 | 5 | 6) {
                    return Err(format!("owner-during cast events {start}/{end} unavailable"));
                }
                (start as u8, end as u8)
            };
            let mut buffs = Vec::new();
            if c.opts.get("m_Enabled").and_then(serde_json::Value::as_i64) == Some(0) {
                return Ok(Behaviour {
                    start,
                    end,
                    component_index,
                    buffs,
                });
            }
            for b in c
                .buffs
                .get("_buffs")
                .into_iter()
                .flatten()
                .filter(|b| !skip.contains(&b.key))
            {
                if let Some(b) = bind(b, bb)? {
                    buffs.push(b);
                }
            }
            Ok(Behaviour {
                start,
                    end,
                component_index,
                buffs,
            })
        })
        .collect()
}

/// Owner classes already using the ordinary attack/skill cast callbacks.
/// Other classes retain their explicit refusal until their payload is hosted.
pub fn has_cast_host(p: &EnemyPrefab, path: &str) -> bool {
    p.at(path).any(|c| {
        matches!(
            c.class.as_str(),
            "EmptyAbility"
                | "GloballUniqueBuffAbility"
                | "EmptyAnimatedAbility"
                | "Heal"
                | "MeleeAttack"
                | "RangedAttack"
                | "AnimatedActionToOwnerAbility"
                | "AnimatedActionToTargetAbility"
                | "AbilityRandomGroup"
                | "AbilitySequenceGroup"
                | "AbilityParallelGroup"
                | "SummonEnemyToTileAbility"
                | "SpawnTokenOnTileAbility"
                | "AbilitySelectableGroup"
                | "AbilityFirstSucceedGroup"
                | "MultiMeleeAttack"
                | "MultiRangedAttack"
                | "MainTargetMultiRangedAttack"
                | "CrossRangedAttack"
                | "CooledChargeRangedAttack"
                | "Act45SideLineAbility"
                | "Act45SideLineAbility2"
                | "RushAttack"
                | "PycjmpJumpAbility"
                | "ProjectileToTileAbility"
                | "MultiProjectileToTileAbility"
                | "AttachListenerToTileAbility"
                | "ActiveBuffAbility"
                | "ActiveAbilityWrapper"
                | "ChannelingMeleeAttack"
                | "LrwzrdRangedAttack"
                | "RangedAttackWithExtraActions" | "NoTargetRangedAttack" | "RangedAttackWithProjectilesRotatingAround"
        )
    })
}

/// Child behaviours receive their enclosing EnemySkill's board, rather than
/// looking up the child's object name as though it were another skill row.
fn creator_binding<'a>(
    t: &'a crate::data::EnemyTemplate,
    path: &str,
) -> Option<(&'a serde_json::Value, &'static crate::enemy_skill_objects::SkillObject)> {
    let object = crate::enemy_skill_objects::catalog()
        .enemies.get(&t.prefab).into_iter().flatten()
        .filter(|o| path == o.path || path.starts_with(&format!("{}/", o.path)))
        .max_by_key(|o| o.path.len())?;
    let row = t.skills_raw.iter().find(|r| {
        r["prefabKey"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(&object.skill_key))
    })?;
    Some((row, object))
}
fn creator_row<'a>(t: &'a crate::data::EnemyTemplate, path: &str) -> Option<&'a serde_json::Value> {
    creator_binding(t,path).map(|(row,_)|row)
}

pub(crate) fn prefixes(t: &crate::data::EnemyTemplate, path: &str) -> Vec<String> {
    let Some(p) = crate::prefab::get().enemy(&t.prefab) else {
        return Vec::new();
    };
    let Ok(p) = with_fields(p, &t.prefab) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(unit) = p.comps.iter().find(|c| c.kind == "unit") {
        if let Some(modes) = unit
            .opts
            .get("_modes")
            .and_then(serde_json::Value::as_array)
        {
            for (index, m) in modes.iter().enumerate() {
                let Some((mp, _)) = m["$ref"].as_str().and_then(|s| s.rsplit_once('#')) else {
                    continue;
                };
                if p.at(mp).any(|m| {
                    ["_attack", "_combat"].iter().any(|key| {
                        m.opts
                            .get(*key)
                            .and_then(|v| v["$ref"].as_str())
                            .and_then(|s| s.rsplit_once('#'))
                            .is_some_and(|(ap, _)| ap == path || path.starts_with(&format!("{ap}/")))
                    })
                }) {
                    for talent in p.comps.iter().filter(|c| {
                        c.kind == "talent" && crate::enemy_element_attack_payload_hosts::talent_in_mode(&p,c,index)
                    }) {
                        let key = talent.opt_str("_overwriteTalentKey");
                        let key = if key.is_empty() {
                            talent.path.rsplit('/').next().unwrap_or("")
                        } else {
                            key
                        };
                        out.push(format!("{}.attack@", key.to_ascii_lowercase()));
                    }
                }
            }
        }
    }
    if creator_row(t, path).is_none() {
        if let Some(ability)=p.at(path).find(|c|c.kind=="ability") {
            let alias=ability.opts.get("_metadata").and_then(|m|m["namedAsAlias"].as_str())
                .filter(|s|!s.is_empty()).or(ability.alias.as_deref())
                .unwrap_or_else(||path.rsplit('/').next().unwrap_or(""));
            out.extend(crate::enemy_toggle_checkers::named_attack_prefixes(&p,alias));
            out.extend(crate::enemy_attack_spatial_timing_payload_hosts::selector_prefixes(&p,alias));
        }
        // [STUB ActiveBuffAbility] A named rebirth handle can live outside
        // its Talent object. Bind the referring Talent's authored board.
        // Assumption: a sole authored mode variant of the family supplies shared
        // values such as interval, while the rebirth board supplies duration.
        let name=path.rsplit('/').next().unwrap_or("");
        let direct=format!("{}.",name.to_ascii_lowercase());
        if t.talent_bb.iter().any(|(key,_,_)|key.to_ascii_lowercase().starts_with(&direct)){out.push(direct);}
        else if let Some((family,_))=name.split_once('['){
            let family=format!("{}[",family.to_ascii_lowercase());
            let siblings=t.talent_bb.iter().filter_map(|(key,_,_)|{let key=key.to_ascii_lowercase();key.starts_with(&family).then(||key.split_once('.').map(|(family,_)|format!("{family}."))).flatten()}).collect::<std::collections::BTreeSet<_>>();
            if siblings.len()==1{out.extend(siblings);}
        }
        if let Some(ability)=p.at(path).find(|c|c.kind=="ability"){
            let alias=ability.opts.get("_metadata").and_then(|v|v["namedAsAlias"].as_str()).filter(|s|!s.is_empty()).or(ability.alias.as_deref()).unwrap_or(name);
            for talent in p.comps.iter().filter(|c|c.class=="RebornTalent"&&c.opt_i64("_useAbilityToHandle")!=0&&c.opt_str("_abilityName")==alias){
                let key=talent.opt_str("_overwriteTalentKey");let key=if key.is_empty(){talent.path.rsplit('/').next().unwrap_or("")}else{key};
                let prefix=format!("{}.",key.to_ascii_lowercase());if !out.contains(&prefix){out.push(prefix);}
            }
        }
        if let Some(talent) = p
            .comps
            .iter()
            .filter(|c| {
                c.kind == "talent" && (path == c.path || path.starts_with(&format!("{}/", c.path)))
            })
            .max_by_key(|c| c.path.len())
        {
            let key = talent.opt_str("_overwriteTalentKey");
            let key = if key.is_empty() {
                talent.path.rsplit('/').next().unwrap_or("")
            } else {
                key
            };
            if !key.is_empty() {
                out.push(format!("{}.", key.to_ascii_lowercase()));
            }
        }
    }
    if let Some(prefix) = p
        .at(path)
        .find(|c| c.kind == "ability")
        .and_then(|c| c.opts.get("_metadata"))
        .and_then(|m| m["blackboardPrefix"].as_str())
        .filter(|p| !p.is_empty())
    {
        out.push(prefix.to_ascii_lowercase());
    }
    out
}

fn strip_prefixes<T: Clone>(mut board: Vec<(String, T)>, prefixes: &[String]) -> Vec<(String, T)> {
    for prefix in prefixes {
        let mut short = board
            .iter()
            .filter_map(|(k, v)| {
                Some((
                    k.to_ascii_lowercase().strip_prefix(prefix)?.to_string(),
                    v.clone(),
                ))
            })
            .collect::<Vec<_>>();
        short.extend(board);
        board = short;
    }
    board
}

pub(crate) fn board(t: &crate::data::EnemyTemplate, path: &str) -> Vec<(String, f64)> {
    let board = if let Some(row) = creator_row(t, path) {
        row["blackboard"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| Some((v["key"].as_str()?.to_string(), v["value"].as_f64()?)))
            .collect()
    } else if let Some(board) = crate::enemy_headshot_payload_hosts::literal_clone_board(t) {
        board
    } else {
        t.talent_bb
            .iter()
            .map(|(k, v, _)| (k.clone(), *v))
            .collect()
    };
    strip_prefixes(board, &prefixes(t, path))
}

pub(crate) fn board_strings(t: &crate::data::EnemyTemplate, path: &str) -> Vec<(String, String)> {
    let board = if let Some(row) = creator_row(t, path) {
        row["blackboard"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| {
                Some((
                    v["key"].as_str()?.to_ascii_lowercase(),
                    v["valueStr"].as_str()?.to_string(),
                ))
            })
            .collect()
    } else {
        t.talent_bb
            .iter()
            .filter_map(|(k, _, v)| Some((k.to_ascii_lowercase(), v.clone()?)))
            .collect()
    };
    strip_prefixes(board, &prefixes(t, path))
}

#[derive(Clone, Debug, Default)]
pub struct Held {
    pub(crate) native_plan_attachments:std::collections::BTreeSet<(Uid,String)>,
    pub(crate) native_sequences:std::collections::BTreeMap<(Uid,usize),NativeSequence>,
    pub(crate) native_retired_sequences:std::collections::BTreeMap<(Uid,usize),Cast>,
    pub(crate) native_sequence_callbacks:std::collections::BTreeMap<(Uid,usize),SequenceCallback>,
    pub(crate) native_child_timers:std::collections::BTreeMap<(Uid,String),crate::world::PeriodicTimer>,
    pub(crate) native_attached_plans:std::collections::BTreeMap<(Uid,String),std::sync::Arc<Plan>>,
    pub(crate) native_leaf_clocks:std::collections::BTreeMap<(Uid,usize),NativeLeafClock>,
    pub(crate) native_zero_waits:std::collections::BTreeMap<(Uid,usize),(u64,u64,bool)>,
    pub(crate) native_sequence_finishes:Vec<(Uid,usize,u64,NativeFinish)>,
    pub(crate) attack_mode_payloads:crate::enemy_attack_multitarget_mode_payload_hosts::State,
    pub(crate) parallel_owner: Option<Uid>,
    pub(crate) parallel_skills: Vec<(Uid,usize,u8,Option<Uid>)>,
    pub(crate) unique_state: crate::enemy_global_unique_environment_hosts::State,
    pub(crate) cast_targets: crate::enemy_cast_targets_hosts::State,
    pub(crate) selector_succeeded:std::collections::BTreeMap<(u32,String),std::collections::BTreeSet<u32>>,
    pub(crate) random_groups:std::collections::BTreeMap<(u32,String),crate::enemy_casting_animation_sequence_hosts::ChoiceState>,
    pub(crate) blink_defer:u32,
    pub(crate) blink_pending:Vec<(u32,(crate::fp::Fp,crate::fp::Fp),u16)>,
    pub(crate) row_routes:std::collections::BTreeMap<(usize,i32),usize>,
    pub(crate) affecting: std::collections::BTreeMap<(u32,String),crate::enemy_active_buff::Affect>,
    pub ignore_non_move: std::collections::BTreeSet<u32>,
    pub instances: std::collections::BTreeMap<(u32, String, usize), Vec<u32>>,
    pub casts: std::collections::BTreeMap<(u32, usize), Cast>,
    pub specs: std::collections::BTreeMap<(usize, String, usize), Vec<crate::buff::SpecId>>,
    pub generation: std::collections::BTreeMap<(u32, String), u64>,
    pub next: u64,
    pub attack_element: std::collections::BTreeMap<(u32,String),crate::fp::Fp>,
    pub retreats: std::collections::BTreeMap<u32,(crate::fp::Fp,crate::fp::Fp)>,
    pub last_input: std::collections::BTreeMap<u32,u32>,
    /// Unit.managedProjectiles (Enemy.get_managedProjectiles RVA ):
    /// source Uid -> projectile ids in Projectile.Init append order.
    pub managed_projectiles: std::collections::BTreeMap<u32,Vec<u32>>,
    pub finish_normal: std::collections::BTreeMap<(u32,String),bool>,
    pub end_context:Option<(u32,String,bool)>,
    pub last_ability: std::collections::BTreeMap<u32,String>,
    pub payload_specs: std::collections::BTreeMap<(usize, String, usize), Vec<crate::buff::SpecId>>,
    pub ran: std::collections::BTreeSet<(u32, String, usize)>,
    pub component_ready: std::collections::BTreeMap<(u32, usize), crate::fp::Fp>,
    /// Per (enemy template, ability path): the string board and the compiled
    /// during-cast behaviours of `enemy_during_event`. Both are pure in that
    /// key but re-read (and clone) the whole prefab, once per cast event.
    pub(crate) during_compiled: std::collections::BTreeMap<(usize, String), (Vec<(String, String)>, Result<Vec<Behaviour>, String>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeFinish {
    pub reason: i32,
    pub reset_cd: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NativeSpell {
    Done,
    Finish(NativeFinish),
}
#[derive(Clone, Debug)]
pub(crate) struct SequenceConfig {
    pub always_next: bool,
    pub stop_when_not_casting: bool,
    pub force_next: bool,
    pub interrupt_if_target_dead: bool,
    pub fire_cast_start: bool,
    pub also_interrupt: bool,
    pub interrupt_indices: Vec<usize>,
    pub time_mode: u8,
    pub longest_cooldown: bool,
    pub reset_children: bool,
    pub stop_children_affect: bool,
    pub update_after_attach: bool,
    pub check_can_use: bool,
    pub cast_to_input_pos: bool,
    pub loops: Vec<(usize, crate::enemy_aura_runtime::Validator)>,
}
#[derive(Clone, Debug)]
pub(crate) struct NativeSequence {
    pub cast_id: u64,
    pub current: usize,
    pub first_attack: bool,
    pub started: bool,
    pub active_child: Option<usize>,
    pub config: SequenceConfig,
}
#[derive(Clone, Debug)]
pub(crate) struct NativeLeafClock {
    pub clock: crate::enemy_slot_clock::Clock,
    pub start: crate::fp::Fp,
    pub duration: crate::fp::Fp,
    pub frames_left: u32,
    pub event_position: f32,
    pub event_speed: f32,
    pub event_received: bool,
}
#[derive(Clone, Debug)]
pub(crate) struct SequenceCallback {
    pub parent_key: usize,
    pub parent_id: u64,
    pub child_index: usize,
    pub path: String,
    pub first_attack: bool,
}

fn native_sequence_config(
    a: &crate::prefab::Comp,
    children: &[std::sync::Arc<Plan>],
    prefab: &crate::prefab::EnemyPrefab,
) -> Result<Option<SequenceConfig>, String> {
    if a.class != "AbilitySequenceGroup" {
        return Ok(None);
    }
    let flag = |key: &str| match a.opts.get(key).and_then(|v| v.as_i64()) {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(format!("{} native Sequence flag {key} missing", a.path)),
    };
    if flag("_setDataExceptRedundance")? {
        return Err(format!("{} native Sequence duplicate SetData signal binding Host pending",a.path));
    }
    let time_mode = u8::try_from(a.opts.get("_timeMode").and_then(|v|v.as_i64()).ok_or("native Sequence time mode source missing")?).map_err(|_| "native Sequence time mode invalid")?;
    if time_mode > 3 { return Err("native Sequence time mode invalid".into()); }
    let mut loops = Vec::new();
    if flag("_enableLoop")? {
        for setting in a.opts.get("_abilityLoopSettings").and_then(|v|v.as_array()).ok_or("native Sequence loop settings missing")? {
            let index = setting["loopIndex"].as_u64().ok_or("native Sequence loop index missing")? as usize;
            if index >= children.len() { return Err("native Sequence loop index outside abilities".into()); }
            // Unity null validators are skipped by _LoopValid, not true.
            if setting["validator"].is_null() { continue; }
            let (path,class)=setting["validator"]["$ref"].as_str().and_then(|r|r.rsplit_once('#')).ok_or("native Sequence loop validator reference missing")?;
            let source=prefab.at(path).find(|c|c.class==class).ok_or("native Sequence loop validator body missing")?;
            loops.push((index,crate::enemy_aura_runtime::compile_validator(prefab,source)?));
        }
    }
    for child in children {
        if child.native_sequence.is_some() { continue; }
        if !matches!(child.class.as_str(), "MeleeAttack"|"RangedAttack"|"MultiMeleeAttack"|"MultiRangedAttack"|"AnimatedActionToOwnerAbility"|"AnimatedActionToTargetAbility"|"EmptyAnimatedAbility"|"ActiveBuffAbility"|"SummonEnemyToTileAbility"|"ChannelingMeleeAttack"|"CrossRangedAttack"|"PycjmpJumpAbility"|"SpawnTokenOnTileAbility"|"AbilityParallelGroup"|"AbilityFirstSucceedGroup"|"AbilityRandomGroup"|"AbilitySelectableGroup") {
            return Err(format!("{} native Sequence child category/Cast override Host pending",child.path));
        }
    }
    let indices = a
        .opts
        .get("_interruptableSubAbilityIndice")
        .and_then(|v| v.as_array())
        .ok_or("native Sequence interrupt indices missing")?
        .iter()
        .map(|v| {
            v.as_u64()
                .map(|n| n as usize)
                .ok_or("native Sequence index invalid")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(SequenceConfig {
        always_next: flag("_alwaysNext")?,
        stop_when_not_casting: flag("_stopMoveNextWhenNotCasting")?,
        force_next: flag("_forceNextIfCastFail")?,
        interrupt_if_target_dead: flag("_interruptIfTargetDead")?,
        fire_cast_start: flag("_fireCastStartEventWhenCast")?,
        also_interrupt: flag("_alsoInterruptCurrentSubAbility")?,
        interrupt_indices: indices,
        time_mode,
        longest_cooldown: flag("_useLongestAbilityCooldown")?,
        reset_children: flag("_alsoResetSubAbilityCooldown")?,
        stop_children_affect: flag("_alsoStopSubAbilityAffect")?,
        update_after_attach: flag("_updateCooldownAfterSubAbilitiesAttached")?,
        check_can_use: flag("_checkCanUseSubAbility")?,
        cast_to_input_pos: flag("_castToInputPosIfTargetInvalid")?,
        loops,
    }))
}

#[derive(Clone, Debug)]
pub struct Cast {
    pub id: u64,
    pub plan: std::sync::Arc<Plan>,
    pub target: Option<u32>,
    /// [STUB EnemySkill] Actual action slot selected at cast start; it stays
    /// stable until this exact cast finishes or is interrupted.
    pub action_state: Option<u8>,
    pub spell_at: crate::fp::Fp,
    pub end_at: crate::fp::Fp,
    pub spelled: bool,
    pub remaining: u32,
    pub children: Vec<SubCast>,
}

#[derive(Clone, Debug)]
pub struct SubCast {
    pub plan: std::sync::Arc<Plan>,
    pub start_at: crate::fp::Fp,
    pub spell_at: crate::fp::Fp,
    pub end_at: crate::fp::Fp,
    pub started: bool,
    pub finished: bool,
    pub remaining: u32,
}


/// Native group enums share neither AbstractAnimatedAbility's Blackboard
/// mode nor its serialized cooldown. PC2.7.91 Parallel f8a780, Sequence
/// f8f630, First f888c0, Random f8d020, Selectable fb94e0.
#[derive(Clone, Debug)]
pub(crate) struct GroupClock {
    pub(crate) time_mode:u8,
    pub(crate) update_after_attach:bool,
    pub(crate) owner_attack_time:bool,
    pub(crate) category:u8,
    pub(crate) rule:GroupCooldown,
}
#[derive(Clone, Debug)]
pub(crate) enum GroupCooldown { Indexed(usize), Aggregate { active:Vec<bool>, longest:bool } }
impl GroupClock {
    pub(crate) fn cached_period(&self,children:&[std::sync::Arc<Plan>])->Result<crate::fp::Fp,String> {
        use crate::fp::Fp;
        match &self.rule {
            GroupCooldown::Indexed(index)=>children.get(*index).map(|c|c.native_period).ok_or("native group cooldown child outside source array".into()),
            GroupCooldown::Aggregate{active,longest}=>{
                if active.len()!=children.len(){return Err("native group category/child identity mismatch".into());}
                // The native accumulator starts at FP zero and visits only
                // Category.ACTIVE (4), including authored repeated refs.
                Ok(children.iter().zip(active).filter(|(_,a)|**a).fold(Fp::ZERO,|v,(c,_)|if *longest{v.max(c.native_period)}else{v+c.native_period}))
            }
        }
    }
    pub(crate) fn period(&self,children:&[std::sync::Arc<Plan>],attack:crate::fp::Fp)->Result<crate::fp::Fp,String>{
        if self.owner_attack_time && self.time_mode==0 {Ok(attack)}else{self.cached_period(children)}
    }
}
fn group_clock(a:&crate::prefab::Comp,children:&[std::sync::Arc<Plan>])->Result<Option<GroupClock>,String>{
    if !matches!(a.class.as_str(),"AbilitySequenceGroup"|"AbilityParallelGroup"|"AbilityFirstSucceedGroup"|"AbilityRandomGroup"|"AbilitySelectableGroup"){return Ok(None);}
    let time_mode=u8::try_from(a.opts.get("_timeMode").and_then(|v|v.as_i64()).ok_or("native group timeMode source missing")?).map_err(|_|"native group timeMode invalid")?;
    let update_after_attach=match a.opts.get("_updateCooldownAfterSubAbilitiesAttached").and_then(|v|v.as_i64()){Some(0)=>false,Some(1)=>true,_=>return Err("native group attach cooldown flag source missing".into())};
    let aggregate=matches!(a.class.as_str(),"AbilitySequenceGroup"|"AbilityParallelGroup");
    let (category,rule)=if aggregate {
        let categories=children.iter().map(|c|c.native_category.ok_or_else(||format!("{}: native get_category Host missing",c.path))).collect::<Result<Vec<_>,_>>()?;
        let union=categories.iter().fold(0,|v,c|v|c);
        let category=if union&4!=0{4}else if union&2!=0{2}else{0};
        let longest=if a.class=="AbilityParallelGroup"{true}else{match a.opts.get("_useLongestAbilityCooldown").and_then(|v|v.as_i64()){Some(0)=>false,Some(1)=>true,_=>return Err("native Sequence longest cooldown flag missing".into())}};
        (category,GroupCooldown::Aggregate{active:categories.iter().map(|v|v&4!=0).collect(),longest})
    } else {
        let category=u8::try_from(a.opts.get("_category").and_then(|v|v.as_u64()).ok_or("native group category source missing")?).map_err(|_|"native group category invalid")?;
        let index=usize::try_from(a.opts.get("_coolDownAbilityIndex").and_then(|v|v.as_u64()).ok_or("native group cooldown child index missing")?).map_err(|_|"native group cooldown child index invalid")?;
        (category,GroupCooldown::Indexed(index))
    };
    Ok(Some(GroupClock{time_mode,update_after_attach,owner_attack_time:matches!(a.class.as_str(),"AbilitySequenceGroup"|"AbilityParallelGroup"|"AbilityRandomGroup"),category,rule}))
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub(crate) native_group_clock:Option<GroupClock>,
    pub(crate) native_category:Option<u8>,
    pub(crate) native_sequence:Option<SequenceConfig>,
    pub(crate) native_period:crate::fp::Fp,
    pub(crate) native_reset_strategy:u8,
    pub(crate) native_ignore_owner_dead:bool,
    pub(crate) unique_buff: Option<crate::enemy_global_unique_environment_hosts::Unique>,
    pub(crate) target_behaviours: Vec<crate::enemy_cast_targets_hosts::Behaviour>,
    pub(crate) exclude_success:Option<bool>,
    pub group: crate::enemy_casting_animation_sequence_hosts::Group,
    pub spell_times: Vec<crate::fp::Fp>,
    pub special: Option<std::sync::Arc<crate::enemy_special_ranged_hosts::Delivery>>,
    pub control_lasso: bool,
    pub active_buff: Option<crate::enemy_active_buff::Plan>,
    pub path: String,
    pub facing: crate::attack_timing::FacingOptions,
    pub class: String,
    pub prefab_key: String,
    pub mode: Option<u8>,
    pub cooldown: crate::fp::Fp,
    pub init_cooldown: crate::fp::Fp,
    pub max_trigger: i64,
    pub sp_cost: crate::fp::Fp,
    pub ignore_silence: bool,
    pub auto: bool,
    pub attack_triggered: bool,
    pub family_mask: i32,
    pub trigger: Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>,
    pub(crate) tile_ready: Option<std::sync::Arc<crate::enemy_casting_tile::TileReady>>,
    pub(crate) predicate: Option<std::sync::Arc<crate::enemy_casting_trigger::Predicate>>,
    pub min_targets: i64,
    pub selector: Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>,
    pub self_target: bool,
    pub allow_no_target: bool,
    pub interrupt_if_target_dead: bool,
    pub duration: crate::fp::Fp,
    pub pre_delay: crate::fp::Fp,
    pub during: Vec<Behaviour>,
    pub events: Vec<(u8, bool, Vec<CBuff>)>,
    pub(crate) owner_buff_absent: std::collections::BTreeMap<usize,Vec<String>>,
    pub after_affect: Vec<(usize, bool, Vec<CBuff>)>,
    pub owner_dynamic:Option<(crate::attributes::Attr,crate::fp::Fp)>,
    pub action_events:Vec<(u8,bool,Vec<crate::nodes::Op>)>,
    pub active: Vec<CBuff>,
    pub actions: Vec<crate::nodes::Op>,
    pub damage: Option<(crate::data::DamageType, crate::fp::Fp)>,
    pub heal: Option<crate::fp::Fp>,
    /// [STUB AbstractAnimatedAbility] Authored elemental payload on a real hit.
    pub element: Option<(u8, crate::fp::Fp, crate::damage_context::SourceAttackType)>,
    pub projectile: Option<String>,
    pub channel_interval: Option<crate::fp::Fp>,
    pub deliver_buffs: bool,
    /// Ordinary ranged payloads retain their full area HitBehaviour plan.
    pub packet_hits: Option<std::sync::Arc<crate::projectile_hits::HitPlan>>,
    pub packet_extra: Option<std::sync::Arc<crate::projectile_stop_buffs::Plan>>,
    pub deliver_attachments: bool,
    pub cached_atk: bool,
    pub enabled: bool,
    pub children: Vec<std::sync::Arc<Plan>>,
    pub hit_count: u32,
    /// Melee `_splitDamage` (MultiMeleeAttack): the spell count k (0: not
    /// split). MeleeModifierSplitter divides the calculated damage
    /// (Modifier.Split after ApplyDamage.CreateDamageModifier
    ///  ran CalculateDamageBySource, P3 D19b), so each hit carries
    /// k as `packet_split`. A projectile `_splitDamage` (MultiRangedAttack)
    /// keeps its atk-scale division in `damage`.
    pub split: u32,
    pub hit_interval: crate::fp::Fp,
    pub buff_first: bool,
    pub buff_last: bool,
    pub pull: Option<crate::fp::Fp>,
    pub(crate) wrapper: Option<std::sync::Arc<crate::enemy_casting_component::Wrapper>>,
    pub(crate) extra: Option<std::sync::Arc<crate::enemy_casting_extra::Plan>>,
    pub(crate) line: Option<std::sync::Arc<crate::enemy_casting_line::Plan>>,
    pub(crate) movement: Option<std::sync::Arc<crate::enemy_casting_move::Plan>>,
    pub(crate) tile: Option<std::sync::Arc<crate::enemy_casting_tile::Plan>>,
}
impl Plan {
    pub(crate) fn spell_delta(&self,shot:u32)->crate::fp::Fp {
        self.spell_times.get(shot as usize+1).zip(self.spell_times.get(shot as usize)).map_or(self.hit_interval,|(next,at)|*next-*at)
    }
    pub(crate) fn blocks_movement(&self)->bool {
        // EmptyAnimatedAbility with no payload is the EnemySkillAnimOnly
        // shape (C4): it emits the authored animation/cooldown but does not
        // hold the Enemy FSM's movement slot. Payload-bearing animated casts
        // retain the family-mask movement ownership.
        if self.class == "EmptyAnimatedAbility"
            && self.active.is_empty()
            && self.actions.is_empty()
            && self.damage.is_none()
            && self.heal.is_none()
            && self.children.is_empty()
            && self.special.is_none()
            && self.extra.is_none()
            && self.line.is_none()
            && self.movement.is_none()
            && self.tile.is_none()
        {
            return false;
        }
        self.family_mask&3!=0 && !self.special.as_ref().is_some_and(|d|d.cross)
    }
    pub(crate) fn cast_end_at(&self,start:crate::fp::Fp)->crate::fp::Fp {
        // An infinite wrapper has no countdown deadline. Keep the maximum
        // absolute timestamp rather than overflowing start + FP.MaxValue.
        if self.wrapper.as_ref().is_some_and(|w|w.duration.is_none()) {crate::fp::Fp::from_raw(i64::MAX)}else{start+self.duration}
    }
}

/// [STUB EnemySkill/BuffDuringCastingFixed] Literal cast: cooldown/SP and
/// duration use the skill row/ability blackboard. An unspecified animation
/// duration uses the authored ability period; no synthetic render clock.
pub fn compile_skill(
    t: &crate::data::EnemyTemplate,
    row: &serde_json::Value,
    object: &crate::enemy_skill_objects::SkillObject,
) -> Result<Plan, String> {
    compile_at(t, Some((row, object)), &object.path, false)
}

/// An ordinary component beneath a real EnemySkill keeps that exact creator's
/// row and settings. Talent/normal-attack owners have no fabricated skill row.
pub fn compile_component(
    t: &crate::data::EnemyTemplate,
    path: &str,
) -> Result<Plan, String> {
    compile_at(t, creator_binding(t, path), path, false)
}

fn compile_at(
    t: &crate::data::EnemyTemplate,
    creator: Option<(&serde_json::Value, &crate::enemy_skill_objects::SkillObject)>,
    path: &str,
    require_during: bool,
) -> Result<Plan, String> {
    use crate::fp::Fp;
    let original = with_fields(
        crate::prefab::get()
            .enemy(&t.prefab)
            .ok_or("casting prefab missing")?,
        &t.prefab,
    )?;
    let p = &original;
    let path = &path.to_string();
    let here: Vec<_> = p.at(path).collect();
    if require_during && !here.iter().any(|c| c.class == "BuffDuringCastingFixed") {
        return Err("not a casting buff owner".into());
    }
    let abilities: Vec<_> = here
        .iter()
        .filter(|c| {
            matches!(c.kind.as_str(), "ability" | "attack") && c.class != "BuffToOwnerDuringAbility"
                && (!matches!(c.class.as_str(), "EmptyAbility" | "PassiveBuffAbility")
                    || !here.iter().any(|other| matches!(other.kind.as_str(), "ability" | "attack")
                        && !matches!(other.class.as_str(), "EmptyAbility" | "PassiveBuffAbility")))
        })
        .collect();
    if abilities.len() != 1 {
        return Err(format!(
            "casting owner requires its full ability group: {path}"
        ));
    }
    let a = abilities[0];
    let control_lasso=crate::enemy_attack_payload_hosts::control_lasso(p,a).transpose()?;
    if a.class=="Heal" && ["_isCont","_isHpRatio","_hasNoActionNode","_applyEPHeal","_applyHealScaleToEPHealScale","_ignoreHealFree"].iter().any(|k|a.opt_i64(k)!=0) {
        return Err("Heal continuous/HP-ratio/elemental branch not hosted".into());
    }
    if !has_cast_host(p, path) {
        return Err(format!("casting payload {} unimplemented: {path}", a.class));
    }
    let mut children = Vec::new();
    if matches!(a.class.as_str(), "AbilitySequenceGroup" | "AbilityFirstSucceedGroup" | "AbilityParallelGroup" | "AbilityRandomGroup") {
        let refs = a
            .opts
            .get("_abilities")
            .and_then(serde_json::Value::as_array)
            .ok_or("casting sequence abilities missing")?;
        for reference in refs {
            let (cp, class) = reference["$ref"]
                .as_str()
                .and_then(|s| s.rsplit_once('#'))
                .ok_or("casting sequence child reference")?;
            if !cp.starts_with(&format!("{path}/")) {
                return Err(format!("casting sequence external/cyclic child: {cp}"));
            }
            if !p.at(cp).any(|c| c.kind == "ability" && c.class == class) {
                return Err(format!("casting sequence child missing: {cp}#{class}"));
            }
            children.push(std::sync::Arc::new(compile_at(t, creator, cp, false)?));
        }
        if children.is_empty() {
            return Err(format!("casting empty sequence: {path}"));
        }
    }
    if a.class=="AbilityParallelGroup" {
        // [STUB AbilityParallelGroup] Existing parallel children retain their
        // live affecting deadlines and update the parent's longest deadline.
        for key in ["_alsoCheckChildrenAffecting","_updateCooldownAfterSubAbilitiesAttached"] {
            if a.opts.get(key).is_some_and(|v|!matches!(v.as_i64(),Some(0|1))){return Err(format!("parallel group {key} missing/invalid"));}
        }
        for key in ["_useEscaptime"] {
            if a.opt_i64(key)!=0 {return Err(format!("parallel group {key} needs its explicit completion branch"));}
        }
        if a.opts.get("_mainAbility").is_some_and(|v|!v.is_null()) {return Err("parallel group explicit main-ability completion branch unavailable".into());}
    }
    let group=crate::enemy_casting_animation_sequence_hosts::group(p,a,children.len())?;
    // [STUB AbilitySelectableGroup] Authored configs are tested in order.
    // The choice happens at this group step, after preceding sequence effects.
    if a.class == "AbilitySelectableGroup" {
        for key in ["_selectAbilitySequentially", "_updateCooldownBySubAbilityCooldownDuringCasting", "_updateSubAbilitiesWhenExtendUpdated", "_useCurAbCheckAtPreCastPhase"] {
            if a.opt_i64(key) != 0 { return Err(format!("selectable group {key} requires its explicit state transition")); }
        }
        if here.iter().any(|c| matches!(c.class.as_str(), "BuffDuringCastingFixed" | "BuffToOwner" | "BuffToOwnerDuringAbility")) {
            return Err("selectable group container-owned buff lifecycle requires an explicit wrapper".into());
        }
        for config in a.opts.get("_abilityConfigs").and_then(serde_json::Value::as_array).ok_or("selectable group configs missing")? {
            for key in ["_alwaysUseTrigger", "_useInputTarget", "_checkInputTargetInTrigger"] {
                if config[key].as_i64().unwrap_or(0) != 0 { return Err(format!("selectable group config {key} requires its input-target branch")); }
            }
            let (cp, class) = config["_ability"]["$ref"].as_str().and_then(|v| v.rsplit_once('#')).ok_or("selectable child reference missing")?;
            if !cp.starts_with(&format!("{path}/")) || !p.at(cp).any(|c| c.class == class) { return Err("selectable child identity missing or external".into()); }
            let (tp, tc) = config["_trigger"]["$ref"].as_str().and_then(|v| v.rsplit_once('#')).ok_or("selectable child trigger missing")?;
            let trigger = p.at(tp).find(|c| c.class == tc).ok_or("selectable trigger body missing")?;
            let mut child = compile_at(t, creator, cp, false)?;
            if !child.children.is_empty() { return Err("selectable nested child sequence requires its own wrapper lifecycle".into()); }
            if tc=="TileTrigger" {child.tile_ready=Some(std::sync::Arc::new(crate::enemy_casting_tile::compile_trigger(p,trigger,&|k| creator.and_then(|(row,_)|row["blackboard"].as_array()).into_iter().flatten().find(|v|v["key"].as_str()==Some(k)).and_then(|v|v["value"].as_f64()).or_else(||t.talent_bb.iter().find(|v|v.0==k).map(|v|v.1)))?));}
            if matches!(tc,"SelectorTrigger"|"SelectorTriggerWithCertainCondition"){
                let child_board=board(t,cp);let child_bb=|key:&str|child_board.iter().find(|(k,_)|k.eq_ignore_ascii_case(key)).map(|(_,v)|*v);
                let selector=p.at(tp).find(|c|c.kind=="selector").ok_or("selectable config selector missing")?;
                let mut holder=selector.clone();holder.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{tp}#{}",selector.class)}));
                child.trigger=Some(std::sync::Arc::new(crate::selector_runtime::compile_selector(p,&holder,&child_bb)?));
                if tc=="SelectorTriggerWithCertainCondition"{child.predicate=Some(std::sync::Arc::new(crate::enemy_casting_trigger::compile(p,trigger,&child_bb)?));}
            }
            child.min_targets = match tc { "TileTrigger"=>trigger.opt_i64("_minTileNum"), "AlwaysTrigger" => 0, "SelectorTrigger" | "SelectorTriggerWithCertainCondition" | "RangedSelectorTrigger" => trigger.opt_i64("_minTargetNum").max(1), other => return Err(format!("selectable trigger {other} unsupported")) };
            children.push(std::sync::Arc::new(child));
        }
        if children.is_empty() { return Err("selectable group has no authored child".into()); }
    }
    // [STUB AbilityFirstSucceedGroup] _abilities retains native order. The
    // first enabled child with a real selectable target owns this cast.
    if a.class == "AbilityFirstSucceedGroup" {
        for key in ["_useEscaptime"] {
            if a.opt_i64(key) != 0 { return Err(format!("first-succeed group {key} needs its timer transition")); }
        }
        if here.iter().any(|c| matches!(c.class.as_str(), "BuffDuringCastingFixed" | "BuffToOwner" | "BuffToOwnerDuringAbility")) {
            return Err("first-succeed container buff lifecycle requires its explicit wrapper".into());
        }
    }
    if !a.nodes.is_empty() && a.actions.is_none() && !a.opts.contains_key("_actions") {
        return Err(format!("casting action body missing: {path}"));
    }
    let mut board = board(t, path);
    let mut string_board = board_strings(t, path);
    if let Some((row, _)) = creator {
        let prefix = a
            .opts
            .get("_metadata")
            .and_then(|m| m["blackboardPrefix"].as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        for v in row["blackboard"].as_array().into_iter().flatten() {
            if let Some(key) = v["key"].as_str() {
                let key = key.to_ascii_lowercase();
                let keys = if !prefix.is_empty() && key.starts_with(&prefix) {
                    vec![key.clone(), key[prefix.len()..].into()]
                } else {
                    vec![key]
                };
                for key in keys {
                    if let Some(n) = v["value"].as_f64() {
                        board.retain(|(k, _)| !k.eq_ignore_ascii_case(&key));
                        board.push((key.clone(), n));
                    }
                    if let Some(n) = v["valueStr"].as_str() {
                        string_board.retain(|(k, _)| !k.eq_ignore_ascii_case(&key));
                        string_board.push((key, n.to_string()));
                    }
                }
            }
        }
    }
    let bb = |key: &str| {
        board
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|x| x.1)
            .or_else(|| {
                t.talent_bb
                    .iter()
                    .find(|(k, _, _)| k.eq_ignore_ascii_case(key))
                    .map(|x| x.1)
            })
    };
    let strings = |key: &str| {
        string_board
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|x| x.1.clone())
    };
    let _string_scope = crate::component::AbilityBbStr::set(string_board.clone());
    let wrapper = if a.class == "ActiveAbilityWrapper" {
        Some(std::sync::Arc::new(
            crate::enemy_casting_component::compile_wrapper(t, p, path)?,
        ))
    } else {
        None
    };
    // [STUB BuffToOwnerDuringAbility] Plain owner lists follow their authored
    // start/end events. Only a damage-calculation list needs the splash host.
    let owner_during = here.iter().any(|c| c.class == "BuffToOwnerDuringAbility");
    let splash_during = here.iter().filter(|c| c.class == "BuffToOwnerDuringAbility")
        .flat_map(|c| c.buffs.get("_buffs").into_iter().flatten())
        .any(|b| crate::prefab::template_info(&b.template).and_then(|t| t.body.as_ref())
            .and_then(|body| body["eventToActions"]["ON_CALCULATE_DAMAGE"].as_array())
            .is_some_and(|actions| !actions.is_empty()));
    crate::enemy_headshot_payload_hosts::validate(t,p,a,&bb)?;
    let special = if let Some(p)=crate::enemy_passive_attachment_appearance_hosts::appearance_delivery(t,a,&bb,&strings)?{Some(p)}else if let Some(p)=crate::enemy_projectile_payload_hosts::ability(a,&bb,&strings)?{Some(p)}else{crate::enemy_special_ranged_hosts::compile(t,p,a,&bb,&strings)?
        .or(crate::enemy_target_range_selector_hosts::delayed_area(a,&bb)?)};
    let mut extra = if matches!(
        a.class.as_str(),
        "ChannelingMeleeAttack"
            | "LrwzrdRangedAttack"
            | "RangedAttackWithExtraActions" | "NoTargetRangedAttack" | "RangedAttackWithProjectilesRotatingAround"
    ) && special.is_none() || splash_during || (special.is_none() && a.class=="RangedAttack" && (crate::enemy_casting_extra::is_attached_projectile(a.opt_str("_projectileKey"))||crate::enemy_casting_extra::is_lasso_projectile(a.opt_str("_projectileKey"))))
    {
        Some(std::sync::Arc::new(
            crate::enemy_casting_extra::compile_with_strings(&t.prefab, path, &bb, &strings)?,
        ))
    } else {
        None
    };
    let line = if matches!(
        a.class.as_str(),
        "Act45SideLineAbility" | "Act45SideLineAbility2"
    ) {
        Some(std::sync::Arc::new(crate::enemy_casting_line::compile(
            &t.prefab, path, &bb,
        )?))
    } else {
        None
    };
    let movement = if matches!(a.class.as_str(), "RushAttack" | "PycjmpJumpAbility") {
        Some(std::sync::Arc::new(crate::enemy_casting_move::compile(
            &t.prefab, path, &bb,
        )?))
    } else {
        None
    };
    let mut tile = if matches!(
        a.class.as_str(),
        "ProjectileToTileAbility" | "MultiProjectileToTileAbility" | "AttachListenerToTileAbility" | "SpawnTokenOnTileAbility"
    ) {
        Some(std::sync::Arc::new(match crate::enemy_attack_multitarget_mode_payload_hosts::column_plan(t,p,a,&bb)? {
            Some(plan)=>plan, None=>crate::enemy_casting_tile::compile(&t.prefab,path,&bb)?,
        }))
    } else {
        None
    };
    if let Some(child) = p.comps.iter().find(|c| {
        c.kind == "ability"
            && c.path.starts_with(&format!("{path}/"))
            && !wrapper
                .as_ref()
                .is_some_and(|w| w.children.iter().any(|a| a.path == c.path))
            && !tile
                .as_ref()
                .is_some_and(|t| t.handled_paths.contains(&c.path))
            && !children
                .iter()
                .any(|p| c.path == p.path || c.path.starts_with(&format!("{}/", p.path)))
    }) {
        return Err(format!(
            "casting child payload {}: {}",
            child.class, child.path
        ));
    }
    let bind = |list: Option<&Vec<crate::prefab::PrefabBuff>>| -> Result<Vec<CBuff>, String> {
        list.into_iter()
            .flatten()
            .map(|b| self::bind(b, &bb))
            .filter_map(Result::transpose)
            .collect()
    };
    let native_sequence=native_sequence_config(a,&children,p)?;
    let mut events = Vec::new();
    let mut target_behaviours = Vec::new();
    let mut owner_buff_absent=std::collections::BTreeMap::new();
    let mut after_affect = Vec::new();
    let mut action_events=Vec::new();
    for c in &here {
        match c.class.as_str() {
            "BuffToCastTargets" => {
                if c.opts.get("m_Enabled").and_then(serde_json::Value::as_i64) != Some(0) {
                    target_behaviours.push(crate::enemy_cast_targets_hosts::compile(c, &bb)?);
                }
            },
            "BoxRangeSelectorWithDirection" | "GlobalRange" | "PhysicsRange" => {},
            "ExCludeCastTargetsWhenSucceeded"=>{
                if !a.opts.get("_selector").and_then(|v|v["$ref"].as_str()).is_some_and(|s|s.ends_with("#AdvancedSelectorWithExCludeWhenSucceeded")) {
                    return Err("successful-target behaviour requires its actual selector".into());
                }
                if c.opts.get("_clearSelectorCacheWhenCastOnTarget").and_then(|v|v.as_i64()).is_none(){return Err("successful-target clear policy missing".into());}
            },
            "ActionToOwner"=>{
                let event=c.opt_i64("_runActionOnEvent");if !(2..=6).contains(&event){return Err("casting owner action event unsupported".into());}
                let actions=c.actions.as_ref().ok_or("casting owner action body missing")?;
                action_events.push((event as u8,c.opt_i64("_onlyRunOnce")!=0,crate::nodes::with_owner_side(true,||crate::nodes::compile_tile_actions(&owner_actions(actions),&bb,&strings))?));
            },
            "BuffToOwner" => {
                if c.opt_i64("_extraCondition") == 2 && c.opt_i64("_extraConditionTiming")==c.opt_i64("_runActionOnEvent") {
                    // [STUB BuffToOwner.OnEvent] Condition 2 applies only
                    // when none of this behaviour's buff keys already exist.
                    owner_buff_absent.insert(events.len(),c.buffs.get("_buffs").into_iter().flatten().map(|b|b.key.clone()).collect());
                } else if c.opt_i64("_extraCondition") != 0 {
                    return Err(format!("casting BuffToOwner condition: {path}"));
                }
                let event = c.opt_i64("_runActionOnEvent");
                if !(2..=6).contains(&event) {
                    return Err("casting BuffToOwner event".into());
                }
                events.push((
                    event as u8,
                    c.opt_i64("_onlyRunOnce") != 0,
                    bind(c.buffs.get("_buffs"))?,
                ));
            }
            "BuffAfterAffecting" => {
                // [STUB BuffAfterAffecting] Text: apply the owner's finish
                // effects after its cast stops affecting. For the ordinary
                // branch an interrupted bridge must not become completed;
                // the explicit stop-only option also fires on interruption.
                let index=p.comps.iter().position(|x|std::ptr::eq(x,*c)).ok_or("after-affect identity missing")?;
                after_affect.push((index,c.opt_i64("_onlyCheckOnStopAffect")!=0,bind(c.buffs.get("_buffs"))?));
            }
            "BuffDuringSkill" => {
                events.push((2,false,bind(c.buffs.get("_buffs"))?));
            }
            "SetAttributeAsDynamicVar" => {},
            "BuffDuringCastingFixed" | "BuffDuringCasting" | "EnemySkill" | "Talent" | "AppearTalent" | "RebornTalent" => {}
            "RecoverSpForEnemySkill" => {}
            "FilterBuffTargetValidator" if group.repeat.is_some() ||
                native_sequence.as_ref().is_some_and(|cfg| !cfg.loops.is_empty()) &&
                a.opts.get("_abilityLoopSettings").and_then(|v|v.as_array()).is_some_and(|settings|
                    settings.iter().any(|s|s["validator"]["$ref"].as_str()==Some(format!("{}#{}",c.path,c.class).as_str()))) => {
                // The exact referenced validator has already been compiled
                // into Sequence._LoopValid above; it is not an unowned
                // adjacent behaviour or the legacy terminal repeat helper.
            }
            "PassiveBuffAbility" if a.class != "PassiveBuffAbility" => {}
            "BuffToOwnerDuringAbility" if extra.is_some() || owner_during => {}
            "PyczogJumpActionBehaviour" if movement.is_some() => {}
            "ExtraAbilities" if tile.is_some() => {}
            "ThreePartOneshotAnimation" => {let _=crate::enemy_casting_extra::oneshot_timing(&t.prefab,path)?;}
            "ThreePartChannelingAnimation" => {
                let mut visual = (*c).clone();
                for k in [
                    // [STUB ThreePartChannelingAnimation] Native Entity
                    // attack/animation-finished signals release the ordinary
                    // cast at this same logical end; casting_stop owns that
                    // transition and exact During UID cleanup in this Host.
                    "_fireAttackFinishEvent",
                    "_fireAnimEndEvent",
                    "_delayToFireAttackSkillEvent",
                    "_faceToDefault",
                    "_faceToFront",
                    "_playIdleAnimInTheEnd",
                    "_earlyFinishEndIdleAnimation",
                    // These fields choose directional visual clips. The
                    // ordinary native-facing host now supplies that direction.
                    "_overrideDownAnimation", "_overrideUpAnimation", "_down", "_up",
                ] {
                    visual.opts.remove(k);
                }
                if let Some(why) = crate::component::channeling_animation_refusal(&visual) {
                    return Err(format!("casting animation behaviour {why}: {path}"));
                }
            }
            _ if c.kind == "ability"
                || c.kind == "selector"
                || c.kind == "range"
                || c.class.ends_with("Trigger")
                || crate::component::is_presentation(&c.class) => {}
            "ExtraAbilityPreloads" => {}, // [STUB ExtraAbilityPreloads] preload inventory has no cast action.
            other => return Err(format!("casting adjacent behaviour {other}: {path}")),
        }
    }
    let selector = if wrapper.is_none()
        && !crate::enemy_passive_event_hosts::is_devour_skill(p,path)
        && extra.is_none()
        && tile.is_none()
        && a.class!="SummonEnemyToTileAbility"
        && movement.is_none()
        && a.opts.get("_selector").is_some_and(|v| !v.is_null()
            && !v["$ref"].as_str().is_some_and(|s|s.ends_with("#EmptyRangeSelector")))
    {
        Some(std::sync::Arc::new(
            crate::selector_runtime::compile_selector(p, a, &bb)?,
        ))
    } else {
        None
    };
    let mut auto = false;
    let mut trigger = None;
    let mut min_targets = 0;
    let mut tile_ready = None;
    let mut predicate = None;
    if let Some(reference) = creator.and_then(|(_, o)| o.settings.trigger.as_ref()) {
        let (tp, tc) = reference
            .reference
            .rsplit_once('#')
            .ok_or("casting trigger reference")?;
        let tr = p
            .at(tp)
            .find(|c| c.class == tc)
            .ok_or("casting trigger missing")?;
        match tc {
            "LevelBranchTrigger"=>{
                auto=true;
                predicate=Some(std::sync::Arc::new(crate::enemy_casting_trigger::Predicate::Branch(
                    crate::level_branch_trigger::bind_reference(&reference.reference,creator.and_then(|(row,_)|row.get("blackboard")))?
                )));
            },
            "SelectorTriggerWithCertainCondition"=>{auto=true;predicate=Some(std::sync::Arc::new(crate::enemy_casting_trigger::compile(p,tr,&bb)?));min_targets=tr.opt_i64("_minTargetNum");},
            "GroupTrigger" | "EntityOnRouteTrigger" => {
                auto = true;
                predicate = Some(std::sync::Arc::new(crate::enemy_casting_trigger::compile(p, tr, &bb)?));
            }
            "NeverTrigger" => {}
            "AlwaysTrigger" => auto = true,
            "TileTrigger" => {
                auto = true;
                tile_ready = Some(std::sync::Arc::new(
                    crate::enemy_casting_tile::compile_trigger(p, tr, &bb)?,
                ));
            }
            "SelectorTrigger" | "RangedSelectorTrigger" => {
                auto = true;
                min_targets = tr
                    .opts
                    .get("_minTargetNum")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(1);
                let mut holder = tr.clone();
                if !holder.opts.contains_key("_selector") {
                    let selector = p
                        .at(tp)
                        .find(|c| c.kind == "selector")
                        .ok_or("casting trigger selector missing")?;
                    holder.opts.insert(
                        "_selector".into(),
                        serde_json::json!({"$ref":format!("{}#{}",selector.path,selector.class)}),
                    );
                }
                if tile.is_none() && extra.is_none() && !crate::enemy_passive_event_hosts::is_devour_skill(p,path) {
                    trigger = Some(std::sync::Arc::new(
                        crate::selector_runtime::compile_selector(p, &holder, &bb)?,
                    ));
                }
            }
            other => return Err(format!("casting trigger {other}: {path}")),
        }
    }
    if creator.is_none() {
        // Ordinary mode attacks own a separate trigger reference. In the
        // fixed FirstSucceedGroup chain it is the same-path OR GroupTrigger.
        for mode in p.comps.iter().filter(|c| c.class == "UnitMode") {
            for (ability_key, trigger_key) in [("_attack", "_attackTrigger"), ("_combat", "_combatTrigger")] {
                let belongs = mode.opts.get(ability_key).and_then(|v| v["$ref"].as_str())
                    .and_then(|r| r.rsplit_once('#')).is_some_and(|(ap, _)| ap == path);
                if !belongs { continue; }
                let Some((tp, tc)) = mode.opts.get(trigger_key).and_then(|v| v["$ref"].as_str())
                    .and_then(|r| r.rsplit_once('#')) else { continue; };
                if tc == "GroupTrigger" {
                    let tr = p.at(tp).find(|c| c.class == tc).ok_or("ordinary casting mode trigger missing")?;
                    predicate = Some(std::sync::Arc::new(crate::enemy_casting_trigger::compile(p, tr, &bb)?));
                }
            }
        }
    }
    let native_group_clock=group_clock(a,&children)?;
    let period = if let Some(clock)=&native_group_clock {
        clock.period(&children,t.base_attack_time)?
    } else if a.opt_i64("_timeMode") == 0 {
        t.base_attack_time
    } else if a.opt_i64("_timeMode")==3 {
        Fp::from_data(bb(a.opt_str("_cooldownKey")).ok_or("fixed Blackboard cooldown input missing")?)
    } else {
        Fp::from_data(a.opt_f64("_cooldown"))
    };
    let (mut duration, mut pre_delay) =
        if let Some(rec) = crate::enemy_skill::skill_timing(path).filter(|r| r.refused.is_none()) {
            let timing = crate::attack_timing::Timing {
                clip: rec.clip.filter(|n| *n > 0.0).map(Fp::from_data),
                hit: Some(Fp::from_data(rec.pre_delay)),
                wait_event: false,
                max_anim_scale: Fp::from_data(rec.max_anim_scale),
                escape: Fp::from_data(rec.escape_time),
                reselect: false,
                three: None,
                nopre: None,
                spells: [Fp::ZERO; crate::attack_timing::MAX_SPELLS],
                n_spells: 0,
            };
            timing.times(period)
        } else {
            (
                period.max(Fp::ZERO),
                Fp::from_data(a.opt_f64("_preDelay"))
                    .max(Fp::ZERO)
                    .min(period.max(Fp::ZERO)),
            )
        };
    if let Some((length,hit))=crate::enemy_casting_animation_sequence_hosts::timing(&t.prefab,p,a,period)? {duration=length;pre_delay=hit;}
    let object_animation=if creator.is_some_and(|(_,object)|object.path==*path){
        crate::enemy_skill_object_hosts::animated_timing(&t.prefab,a,period)?
            .or(crate::enemy_target_range_selector_hosts::animated_timing(&t.prefab,p,a,period)?)
    }else{None};
    if let Some((length,hit))=object_animation {
        duration=length;pre_delay=hit;
        if let Some(tile)=&mut tile {std::sync::Arc::make_mut(tile).launch_delay=hit;}
    }
    let oneshot=crate::enemy_casting_extra::oneshot_timing(&t.prefab,path)?;
    if let Some(timing)=&oneshot {(duration,pre_delay)=timing.times(period);}
    // [STUB AbilityStandard] FIXED_TIME (2) uses serialized timing even when
    // a ranged payload has no animation; tile-center bombing uses this path.
    if control_lasso.is_none() && creator.is_none() && extra.is_none() && oneshot.is_none() && a.opt_i64("_timeMode") != 2 && a.class!="CooledChargeRangedAttack" && !crate::enemy_attack_spatial_timing_payload_hosts::channel(p,a) && matches!(a.class.as_str(),
        "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "MultiRangedAttack" | "MainTargetMultiRangedAttack" | "CrossRangedAttack" | "CooledChargeRangedAttack" | "RangedAttackWithExtraActions" | "NoTargetRangedAttack" | "RangedAttackWithProjectilesRotatingAround" | "ProjectileToTileAbility") && (a.class!="ProjectileToTileAbility" || tile.as_ref().is_some_and(|p|p.selector.reference.ends_with("#SmdeerTileSelector"))) {
        let (clip, hit) = animation(&t.prefab, a.opt_str("_animKey"))
            .ok_or("ordinary animated cast clip missing")?;
        let hit = hit.ok_or("ordinary animated cast attack event missing")?;
        if a.opt_i64("_timeMode") == 0 {
            let timing = crate::attack_timing::Timing {
                clip: Some(clip), hit: Some(hit), max_anim_scale: Fp::from_data(a.opt_f64("_maxAnimScale")),
                wait_event: false, escape: Fp::from_data(a.opt_f64("_escapeTime")), reselect: false,
                three: None, nopre: None, spells: [Fp::ZERO; crate::attack_timing::MAX_SPELLS], n_spells: 0,
            };
            (duration, pre_delay) = timing.times(period);
        } else { duration = clip; pre_delay = hit; }
        if let Some(tile)=&mut tile {std::sync::Arc::make_mut(tile).launch_delay=pre_delay;}
    }
    if a.opt_i64("_timeMode")==1 && a.opt_str("_animKey").is_empty()
        && matches!(a.class.as_str(),"AnimatedActionToOwnerAbility"|"EmptyAnimatedAbility") {
        // AbstractAnimatedAbility.DoAttach f90640 -> EmptyAnimator61de90:
        // its out time is0 even though the virtual lookup returns false.
        duration=Fp::ZERO;pre_delay=Fp::ZERO;
    }
    let group_child=crate::enemy_ability_groups::is_child(p,path);
    if group_child && matches!(a.class.as_str(),"EmptyAnimatedAbility"|"AnimatedActionToOwnerAbility"|"AnimatedActionToTargetAbility")
        && a.opt_i64("_timeMode")!=2 && !a.opt_str("_animKey").is_empty() {
        // [STUB AbilitySequenceGroup] Reborn.duration describes the whole
        // transition; the animation leaves retain their own authored clips,
        // while a FIXED_TIME rest reads its own rest_duration key.
        let (clip,hit)=animation(&t.prefab,a.opt_str("_animKey")).ok_or("group child animation missing")?;
        duration=if a.opt_i64("_timeMode")==3 && period>Fp::ZERO {period}else{clip};pre_delay=if a.opt_i64("_waitForAttackEvent")!=0 {hit.unwrap_or(duration)}else{Fp::from_data(a.opt_f64("_preDelay"))};
    }
    if creator.is_none() && !(owner_during && extra.is_none()) {
        // [STUB EmptyAnimatedAbility] The finishing leaf holds its authored
        // end animation when no logical cooldown is configured.
        if matches!(a.class.as_str(),"EmptyAnimatedAbility"|"AnimatedActionToOwnerAbility")&&period==Fp::ZERO&&!a.opt_str("_animKey").is_empty(){
            if let Some((clip,hit))=animation(&t.prefab,a.opt_str("_animKey")){duration=clip;pre_delay=if a.opt_i64("_waitForAttackEvent")!=0{hit.unwrap_or(clip)}else{Fp::ZERO};}
        }
        if !group_child {if let Some(value) = bb("duration") {
            duration = Fp::from_data(value).max(Fp::ZERO);
        }}
    }
    if let Some(line) = &line {
        duration = line.duration;
    }
    if let Some(m) = &movement {
        duration = m.pre_delay + m.distance.unwrap_or(Fp::ZERO).div(m.speed);
    }
    if let Some(tile) = &tile {
        let tile_duration = tile.listener.as_ref().map_or(
            tile.launch_delay
                + tile
                    .repeat_delta
                    .mul(Fp::from_int(if tile.one_by_one{0}else{tile.launches.saturating_sub(1) as i64})),
            |l| l.duration,
        );
        duration=if object_animation.is_some() || tile.selector.reference.ends_with("#SmdeerTileSelector"){duration.max(tile_duration)}else{tile_duration};
    }
    if !children.is_empty() {
        duration = if matches!(a.class.as_str(), "AbilitySelectableGroup" | "AbilityFirstSucceedGroup" | "AbilityParallelGroup" | "AbilityRandomGroup") {
            if group.finish_first {children.iter().map(|c|c.duration).min()}else{children.iter().map(|c| c.duration).max()}.ok_or("selectable group children missing")?
        } else { children.iter().fold(Fp::ZERO, |sum, c| sum + c.duration) };
    }
    let target_timing=if !target_behaviours.is_empty() {
        crate::enemy_cast_targets_hosts::timing(p,path,duration)?
    } else { crate::enemy_owner_buff_hosts::target_timing(p,path,duration)? };
    if let Some((length,hit))=target_timing {duration=length;pre_delay=hit.unwrap_or(length);}
    if let (Some(extra),Some((length,Some(hit))))=(&mut extra,target_timing) {
        if matches!(extra.kind,crate::enemy_casting_extra::Kind::AttachedArea(_)) {
            let extra=std::sync::Arc::make_mut(extra);extra.duration=length;extra.pre=hit;extra.first=hit;
        }
    }
    let hit_count = if target_timing.is_some_and(|(_,hit)|hit.is_none()) {0} else if matches!(a.class.as_str(), "MultiMeleeAttack" | "MultiRangedAttack" | "MainTargetMultiRangedAttack") {
        let count = bb("times")
            .map(|n| n as i64)
            .unwrap_or(1 + a.opt_i64("_additionalTimes"));
        u32::try_from(count)
            .ok()
            .filter(|n| *n > 0)
            .ok_or("casting invalid multi-hit count")?
    } else {
        1
    };
    // [STUB MultiMeleeAttack] All callers share event/timer scheduling. Missing
    // melee inputs refuse instead of distributing hits over the cast duration.
    use crate::enemy_attack_animation_multihit_hosts::MeleeSchedule;
    let channel=crate::enemy_attack_spatial_timing_payload_hosts::channel_schedule(&t.prefab,p,a,hit_count)?;
    if let Some((length,_))=&channel {duration=*length;}
    let melee=if let Some((_,times))=channel {Some(MeleeSchedule::Events(times))}else{crate::enemy_attack_animation_multihit_hosts::melee_schedule(&t.prefab,a,hit_count,period,bb("hit_interval"))?};
    let spell_times=match &melee {
        Some(MeleeSchedule::Events(times))=>times.clone(),
        Some(MeleeSchedule::Timer(_))=>vec![],
        None=>crate::enemy_casting_animation_sequence_hosts::spell_times(&t.prefab,a,hit_count)?,
    };
    if let Some(first)=spell_times.first(){pre_delay=*first;}
    if a.class=="MultiMeleeAttack" {
        let last=match &melee {
            Some(MeleeSchedule::Events(times))=>times.last().copied().unwrap_or(pre_delay),
            Some(MeleeSchedule::Timer(delta))=>pre_delay+delta.mul(Fp::from_int(hit_count.saturating_sub(1)as i64)),
            None=>unreachable!(),
        };
        duration=duration.max(last+Fp::from_data(a.opt_f64("_minPostDelay")).max(Fp::ZERO));
    }
    let hit_interval = if let Some(MeleeSchedule::Timer(delta))=&melee {*delta} else if a.class=="MultiMeleeAttack" && spell_times.len()>1 {spell_times[1]-spell_times[0]} else if hit_count > 1 {
        let delta = Fp::from_data(bb("hit_interval").unwrap_or(a.opt_f64("_triggerDelta")));
        if special.is_some() || delta > Fp::ZERO {
            delta
        } else {
            duration.div(Fp::from_int(hit_count as i64))
        }
    } else {
        Fp::ZERO
    };
    if special.is_some() && hit_count>1 {
        // [STUB MultiRangedAttack] Keep every stated hit inside its cast;
        // an explicit zero delta means simultaneous shots, not interpolation.
        duration=duration.max(pre_delay+hit_interval.mul(Fp::from_int(hit_count.saturating_sub(1)as i64)));
    }
    let actions = if a.class == "SummonEnemyToTileAbility" {
        vec![crate::enemy_casting_complex::compile_ability(p,a,&bb,&strings)?]
    } else if let Some(actions) = crate::enemy_skill_object_hosts::tile_summons(p,a,&bb,&strings)? {
        actions
    } else if extra.is_some() || special.is_some() {
        vec![]
    } else {
        match a.actions.as_ref().or_else(|| a.opts.get("_actions")) {
            Some(_) if tile.is_some() => vec![],
            Some(v) if !v.is_null() => crate::nodes::with_owner_side(true, || crate::nodes::compile_tile_actions(&owner_actions(v), &bb, &strings))?,
            _ => vec![],
        }
    };
    let damage = if extra.is_none()
        && matches!(
            a.class.as_str(),
            "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "MultiRangedAttack" | "MainTargetMultiRangedAttack" | "CrossRangedAttack" | "CooledChargeRangedAttack" | "RangedAttackWithExtraActions" | "NoTargetRangedAttack" | "RangedAttackWithProjectilesRotatingAround"
        ) {
        let dtype = match a.opt_i64("_damageType") {
            1 => crate::data::DamageType::Physical,
            2 => crate::data::DamageType::Magical,
            3 => crate::data::DamageType::True,
            n => return Err(format!("casting damage type {n}")),
        };
        let mut scale = Fp::from_data(
            bb(a.opt_str("_atkScaleKey")).unwrap_or(1.0)
                * a.opts
                    .get("_atkScale")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(1.0),
        );
        if a.opt_i64("_splitDamage") != 0 && !a.opt_str("_projectileKey").is_empty() {
            scale = scale.div(Fp::from_int(hit_count as i64));
        }
        // Literal zero-scale support skills (e.g. ChargeRift) deliver their
        // active buff; they do not invent an attack of the owner's full ATK.
        (scale != Fp::ZERO).then_some((dtype, scale))
    } else {
        None
    };
    let element = if (damage.is_some() || matches!(a.class.as_str(),"MeleeAttack"|"RangedAttack"|"MultiMeleeAttack"|"MultiRangedAttack")) && a.opt_i64("_elementDamageType") != 0 {
        let ratio=Fp::from_data(bb("ep_damage_ratio").unwrap_or(a.opt_f64("_epDamageRatio")));
        if ratio>Fp::ZERO {
            let kind=u8::try_from(a.opt_i64("_elementDamageType")).ok().filter(|k|(1..=5).contains(k)).ok_or("casting element type Host missing")?;
            let attack=crate::damage_context::SourceAttackType::parse(a.opts.get("_attackType").ok_or("casting elemental attack type missing")?)?;
            Some((kind,ratio,attack))
        } else {None}
    } else {None};
    let mode = p
        .comps
        .iter()
        .find(|c| c.kind == "unit")
        .and_then(|c| c.opts.get("_modes"))
        .and_then(serde_json::Value::as_array)
        .and_then(|ms| {
            ms.iter().position(|m| {
                m["$ref"]
                    .as_str()
                    .and_then(|r| r.rsplit_once('#'))
                    .is_some_and(|(mp, _)| path.starts_with(&format!("{mp}/")))
            })
        })
        .map(|m| m as u8);
    if let Some(life)=control_lasso {duration=life;}
    if let Some(payload)=special.as_ref().and_then(|d|d.payload.as_ref()).filter(|p|p.linked) {
        duration=pre_delay+payload.life.ok_or("linked projectile duration missing")?;
    }
    let mut projectile =
        (control_lasso.is_none() && extra.is_none() && tile.is_none() && !a.opt_str("_projectileKey").is_empty())
            .then(|| a.opt_str("_projectileKey").to_string());
    let mut channel_interval = None;
    let mut deliver_buffs = false;
    let mut packet_hits = None;
    let packet_extra=projectile.as_ref().map(|key|crate::projectile_stop_buffs::compile(key,&bb,false)).transpose()?.flatten();
    let mut deliver_attachments = false;
    if let Some(key) = &projectile.clone().filter(|_|special.is_none()) {
        static PROJECTILES: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
        let source = PROJECTILES.get_or_init(|| {
            serde_json::from_str(crate::rule_data_str!("enemy_skill_projectile_delivery.json"))
                .expect("projectile classes")
        });
        let classes = source["projectiles"][key]["classes"]
            .as_array()
            .ok_or("casting projectile classes missing")?;
        if classes
            .iter()
            .any(|c| c.as_str() == Some("LassoProjectile"))
        {
            // [STUB LassoProjectile] Text: continuously channel to accelerate
            // the target. The ability's authored period is the repeat interval;
            // hit_duration/duration bound the channel. No trace-hit substitute.
            if classes.iter().any(|c| {
                !matches!(
                    c.as_str(),
                    Some("LassoProjectile" | "HarpoonRenderer" | "HarpoonMovement")
                )
            }) {
                return Err(format!("casting lasso adjacent behaviour: {key}"));
            }
            let interval = Fp::from_data(a.opt_f64("_cooldown"));
            if interval <= Fp::ZERO {
                return Err(format!("casting lasso interval missing: {key}"));
            }
            channel_interval = Some(interval);
            projectile = None;
        } else {
            let ordinary_area = creator.is_none() && damage.is_some()
                && !crate::enemy_attack_payload_hosts::trace_projectile(key)
                && matches!(a.class.as_str(),"RangedAttack"|"MultiRangedAttack")
                && a.buffs.get("_activeBuffs").is_none_or(|v|v.is_empty())
                && classes.iter().any(|c|c.as_str()==Some("HitBehaviour"))
                && classes.iter().all(|c|matches!(c.as_str(),Some("SimpleProjectile"|"HitBehaviour"|"CircleRange"|"AdvancedMovement"|"EffectBehaviour")));
            if ordinary_area {
                // [STUB RangedAttack] Use the existing ordinary area-hit
                // consumer, rather than passing an area asset as one trace hit.
                packet_hits=Some(std::sync::Arc::new(crate::projectile_hits::compile(key,&bb)?
                    .ok_or_else(||format!("ordinary ranged hit plan missing: {key}"))?));
            } else if crate::enemy_attack_payload_hosts::trace_projectile(key) {
                (deliver_buffs,deliver_attachments)=crate::enemy_attack_payload_hosts::trace_delivery(key)?;
            } else {
                let delivery = crate::enemy_skill_projectile::delivery(key)?;
                deliver_buffs = delivery.buffs;
                deliver_attachments = delivery.attachments;
            }
            if crate::prefab::get()
                .projectiles
                .get(key)
                .and_then(|p| p.speed)
                .is_none_or(|speed| speed <= 0.0)
            {
                return Err(format!("casting projectile motion missing: {key}"));
            }
        }
    }
    let mut active = Vec::new();
    let mut pull = None;
    for buff in a
        .buffs
        .get("_activeBuffs")
        .into_iter()
        .flatten()
        .filter(|_| extra.is_none())
    {
        if crate::prefab::template_info(&buff.template)
            .is_some_and(|info| info.kinds == ["DragTowardSource"])
        {
            // [STUB DragTowardSource] "将场上所有的<无谓>吸向自己".
            // Reuse the shared force/mass pull; force is the skill blackboard.
            if buff.life_type != 0 {
                return Err("casting persistent DragTowardSource not hosted".into());
            }
            pull = Some(Fp::from_data(
                bb("force").ok_or("casting drag force missing")?,
            ));
        } else if let Some(buff) = self::bind(buff, &bb)? {
            active.push(buff);
        }
    }
    if let Some(e) = &extra {
        duration = e.duration.max(e.pre + e.post);
    }
    if hit_count==0 && (!active.is_empty() || !actions.is_empty() || damage.is_some() || projectile.is_some()) {
        return Err(format!("target cast has gameplay payload but no authored attack event: {path}"));
    }
    if let Some(w) = &wrapper {
        pre_delay = w.pre_delay;
        duration = w.duration.map_or(Fp::from_raw(i64::MAX),|life|w.pre_delay+life);
    }
    let active_buff=if a.class=="ActiveBuffAbility" {
        let effect=crate::enemy_active_buff::compile(&t.prefab,p,a,&bb)?;
        pre_delay=Fp::from_data(a.opt_f64("_preDelay")).max(Fp::ZERO);
        duration=pre_delay+Fp::from_data(a.opt_f64("_escapeTime")).max(Fp::ZERO)
            +if effect.wait {effect.life}else{Fp::ZERO};
        Some(effect)
    }else{None};
    let mut skip = tile
        .as_ref()
        .map_or_else(Vec::new, |t| t.handled_buff_keys.clone());
    if let Some(e) = &extra {
        skip.extend(e.handled_buff_keys.iter().cloned());
    }
    let mut during = compile_filtered(p, path, &bb, &skip, extra.is_none())?;
    if creator.is_some_and(|(_,o)|o.settings.immune_stun_when_affecting!=0) {
        // [STUB EnemySkill] The serialized "immuneStunWhenAffecting" lasts
        // for this cast only and uses the ordinary immunity Buff consumer.
        let data=crate::nodes::prefab_buff_of_template_json(&serde_json::json!({
            "buffKey":"enemy_skill_cast_stun_immunity","templateKey":"empty",
            "lifeTimeType":"INFINITY","overrideOnEventPriority":true,"onEventPriority":"DEFAULT",
            "attributes":{"abnormalFlags":[],"abnormalImmunes":["STUNNED"],"abnormalAntis":[],"abnormalCombos":[],"abnormalComboImmunes":[],"attributeModifiers":[]}
        }))?;
        let buff=self::bind(&data,&bb)?.ok_or("skill stun immunity Buff missing")?;
        during.push(Behaviour{start:2,end:3,component_index:usize::MAX-1,buffs:vec![buff]});
    }
    // [STUB AbilityStandard._selectTargetTiming] A self selector checked at
    // cast start owns the caster as its spell target even if an event-4 owner
    // action consumes the condition marker before the payload is delivered.
    let self_target=matches!(a.class.as_str(),"AnimatedActionToOwnerAbility"|"ActiveBuffAbility")
        || a.opt_i64("_selectTargetTiming")==0 && selector.as_ref().is_some_and(|s|s.self_only);
    let native_period=if let Some(effect)=&active_buff {effect.life}
    else if let Some(effect)=&wrapper {effect.duration.unwrap_or(crate::active_buff_lifetime::INFINITY_TIME)}
    else if native_group_clock.is_some(){period}else if a.opt_i64("_timeMode")==1{
        // Before DoAttach, get_cooldown reads the serialized/bound value.
        // DoAttach later writes the actual clip time; Sequence only refreshes
        // its cached sum afterward when its authored flag requests it.
        Fp::from_data(bb(a.opt_str("_cooldownKey")).unwrap_or(a.opt_f64("_cooldown")))
    }else{period};
    // _animKey is an inherited serialized AbstractAnimatedAbility field;
    // its native category getter f91d00 returns ACTIVE. Other nonanimated
    // getters are explicit (ActiveBuff f581c0, Wrapper f93020, Empty60a660).
    // Unknown categories remain unavailable until a parent consumes them.
    let native_category=if let Some(clock)=&native_group_clock{Some(clock.category)}
        else if a.opts.contains_key("_animKey")||matches!(a.class.as_str(),"ActiveBuffAbility"|"ActiveAbilityWrapper"){Some(4)}
        else if a.class=="EmptyAbility"{Some(2)}else{None};
    Ok(Plan {
        native_group_clock,native_category,
        native_sequence,native_period,
        native_reset_strategy:u8::try_from(a.opt_i64("_resetCdStrategy")).map_err(|_|"reset strategy invalid")?,
        native_ignore_owner_dead:a.opt_i64("_ignoreIfOwnerDead")!=0,
        unique_buff:crate::enemy_global_unique_environment_hosts::compile(p,a,&bb)?,
        target_behaviours,
        exclude_success:here.iter().find(|c|c.class=="ExCludeCastTargetsWhenSucceeded"&&c.opt_i64("m_Enabled")!=0).map(|c|c.opt_i64("_clearSelectorCacheWhenCastOnTarget")!=0),
        special,
        element,
        active_buff,
        path: path.clone(),
        facing: crate::attack_timing::FacingOptions {
            target: a.opt_i64("_faceToTarget") != 0,
            default: here.iter().any(|c| c.opt_i64("_faceToDefault") != 0),
            front: here.iter().any(|c| c.opt_i64("_faceToFront") != 0),
            ..Default::default()
        },
        group,
        spell_times,
        class: a.class.clone(),
        prefab_key: creator.map_or_else(
            || a.opts.get("_metadata").and_then(|m|m["namedAsAlias"].as_str()).filter(|s|!s.is_empty())
                .or(a.alias.as_deref().filter(|s|!s.is_empty()))
                .or_else(||a.opts.get("_abilityAlias").and_then(|v|v.as_str()).filter(|s|!s.is_empty()))
                .unwrap_or_else(||path.rsplit('/').next().unwrap_or(path)).to_string(),
            |(_, o)| o.skill_key.clone(),
        ),
        mode,
        cooldown: match creator {
            Some((row, _)) => {
                Fp::from_data(row["cooldown"].as_f64().ok_or("casting cooldown missing")?)
            }
            None if crate::enemy_attack_spatial_timing_payload_hosts::channel(p,a) => period,
            None => Fp::ZERO,
        },
        init_cooldown: match creator {
            Some((_, o)) if o.settings.overwrite_init_cooldown >= 0 => {
                Fp::from_int(o.settings.overwrite_init_cooldown as i64)
            }
            Some((row, _)) => Fp::from_data(
                row["initCooldown"]
                    .as_f64()
                    .ok_or("casting initial cooldown missing")?,
            ),
            None => Fp::ZERO,
        },
        max_trigger: creator.map_or(-1, |(_, o)| o.settings.max_trigger_time as i64),
        sp_cost: match creator {
            Some((row, _)) => {
                Fp::from_data(row["spCost"].as_f64().ok_or("casting SP cost missing")?)
            }
            None => Fp::ZERO,
        },
        ignore_silence: creator.is_some_and(|(_, o)| o.settings.ignore_silence != 0),
        auto,
        attack_triggered: creator.is_some_and(|(_, o)| o.settings.trigger.is_none()
            && o.settings.family_mask & 3 != 0),
        // [STUB FilterAbilityFamily] Ordinary casts retain their real mode slot;
        // skills retain EnemySkill's authored family mask.
        family_mask: creator.map_or_else(||p.comps.iter().filter(|c|c.class=="UnitMode").fold(0,|mask,c|{
            [("_attack",1),("_combat",2)].iter().fold(mask,|mask,(key,bit)|
                if c.opts.get(*key).and_then(|v|v["$ref"].as_str()).and_then(|r|r.rsplit_once('#'))
                    .is_some_and(|(root,_)|root==path||path.starts_with(&format!("{root}/"))) {mask|bit}else{mask})
        }), |(_, o)| o.settings.family_mask),
        trigger,
        min_targets,
        tile_ready,
        predicate,
        selector,
        self_target,
        allow_no_target: a.opt_i64("_allowNoTarget") != 0,
        interrupt_if_target_dead: a.opt_i64("_interuptIfTargetDead") != 0 || a.opt_i64("_interruptIfTargetDead") != 0,
        duration,
        pre_delay,
        during,
        owner_dynamic:here.iter().find(|c|c.class=="SetAttributeAsDynamicVar").map(|c|Ok::<_,String>((
            crate::attributes::Attr::from_native(c.opt_i64("_attributeType")).ok_or("dynamic attribute unsupported")?,
            Fp::from_data(bb(c.opt_str("_scaleVar")).ok_or("dynamic attribute scale missing")?)
        ))).transpose()?,
        action_events,
        after_affect,
        events,
        owner_buff_absent,
        active: if extra.is_none() && a.class == "ActiveBuffAbility" {
            bind(a.buffs.get("_buffs"))?
        } else {
            active
        },
        actions,
        damage,
        // Heal.DoSetData f5e700: m_healScale = blackboard.GetFloatOrDefault(
        // DAT_188c25e98, 1.0) -- a missing key heals atk x 1. [猜想] the
        // literal is "heal_scale" (unresolved address; same key as ApplyHeal).
        heal: if a.class=="Heal" {Some(bb("heal_scale").map(Fp::from_data).unwrap_or(Fp::ONE))}else{None},
        projectile,
        control_lasso: control_lasso.is_some(),
        channel_interval,
        deliver_buffs,
        packet_hits,
        packet_extra,
        deliver_attachments,
        cached_atk: a.opt_i64("_useCachedAtkOnly") != 0,
        enabled: creator.is_none_or(|(_, o)| o.settings.enabled != 0)
            && a.opts.get("m_Enabled").and_then(serde_json::Value::as_i64) != Some(0),
        children,
        hit_count,
        split: if a.opt_i64("_splitDamage") != 0 && a.opt_str("_projectileKey").is_empty() { hit_count } else { 0 },
        hit_interval,
        buff_first: a.opt_i64("_onlyFeedActiveBuffToFirstOne") != 0,
        buff_last: a.opt_i64("_onlyFeedActiveBuffToLastOne") != 0,
        pull,
        wrapper,
        extra,
        line,
        movement,
        tile,
    })
}

pub(crate) fn target_modes(plan: &Plan, out: &mut Vec<u8>) {
    for buff in plan.active.iter().chain(plan.during.iter().flat_map(|b| b.buffs.iter()))
        .chain(plan.events.iter().flat_map(|(_, _, buffs)| buffs.iter()))
        .chain(plan.after_affect.iter().flat_map(|(_,_,buffs)|buffs.iter())) {
        if let Some(graph) = &buff.graph { graph.switch_modes(out); }
        for (_,node) in &buff.program {if let crate::template::Node::SwitchMode{mode,..}=node{out.push(*mode);}}
    }
    for child in &plan.children { target_modes(child, out); }
}

/// An ordinary component handle lets TriggerEnemySkill/lookup use the same
/// cast producer as automatic skills, including NeverTrigger skill objects.
pub(crate) fn component(plan: &Plan, family: i32) -> crate::component::CAbility {
    use crate::fp::Fp;
    crate::component::CAbility { skill_inactive: false,
        toggle_group: None,
        alias: String::new(),
        selector: None,
        path: plan.path.clone(),
        class: plan.class.clone(),
        talent: false,
        mode: plan.mode,
        kind: crate::component::CKind::SkillCast {
            alias: plan.prefab_key.clone(),
            family: family as u8,
            timing: crate::attack_timing::Timing {
                clip: None,
                hit: Some(plan.pre_delay),
                wait_event: false,
                max_anim_scale: Fp::ONE,
                escape: Fp::ZERO,
                reselect: false,
                three: None,
                nopre: None,
                spells: [Fp::ZERO; crate::attack_timing::MAX_SPELLS],
                n_spells: 0,
            },
            cooldown: Some(plan.duration),
            facing: Default::default(),
        },
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    fn during() -> crate::prefab::PrefabBuff {
        crate::prefab::get()
            .enemy("enemy_1569_ldevil")
            .unwrap()
            .comps
            .iter()
            .find(|c| {
                c.path == "enemy_1569_ldevil/Modes/Default/Body/Talents/reborn"
                    && c.class == "BuffDuringCastingFixed"
            })
            .unwrap()
            .buffs["_buffs"][0]
            .clone()
    }
    fn branch(buff: &CBuff) -> String {
        let graph = buff.graph.as_ref().unwrap();
        let crate::nodes::Op::RandomBranch(op) =
            &graph.ops(crate::nodes::Ev::BuffTrigger).unwrap()[0]
        else {
            panic!("original branch action missing")
        };
        op.id.clone()
    }
    #[test]
    // TEXT enemy_1569_ldevil reborn.branch_id "召唤"
    fn original_template_and_talent_string_board_reach_the_branch_node() {
        let data = crate::c10e_tests::data().expect("installed data");
        let mut t = crate::data::Level::load(data, &crate::c13_tests::basic())
            .unwrap()
            .enemies
            .remove(0);
        t.prefab = "enemy_1569_ldevil".into();
        t.skills_raw.clear();
        t.talent_bb = vec![("reborn.branch_id".into(), 0.0, Some("ldevil_born".into()))];
        let path = "enemy_1569_ldevil/Modes/Default/Body/Talents/reborn";
        let strings = board_strings(&t, path);
        assert!(strings
            .iter()
            .any(|(k, v)| k == "branch_id" && v == "ldevil_born"));
        assert!(crate::prefab::template_info("enemy_ldevil_summon_reborn")
            .unwrap()
            .body
            .is_some());
        let _scope = crate::component::AbilityBbStr::set(strings);
        let buff = bind(&during(), &|_| None).unwrap().unwrap();
        assert_eq!(branch(&buff), "ldevil_born");
    }
    #[test]
    // TEXT PickRandomBranchPhase branch_id "按调用者黑板召唤"
    fn nested_binding_scope_restores_the_outer_creator_instead_of_losing_it() {
        let _outer =
            crate::component::AbilityBbStr::set(vec![("branch_id".into(), "outer".into())]);
        {
            let _inner =
                crate::component::AbilityBbStr::set(vec![("branch_id".into(), "inner".into())]);
            assert_eq!(
                branch(&bind(&during(), &|_| None).unwrap().unwrap()),
                "inner"
            );
        }
        assert_eq!(
            branch(&bind(&during(), &|_| None).unwrap().unwrap()),
            "outer"
        );
        assert_eq!(
            animation("enemy_1347_fyshp", "C_Stun").unwrap(),
            (crate::fp::Fp::ONE, Some(crate::fp::Fp::ONE))
        );
    }
    fn original_enemy(id:&str)->crate::data::EnemyTemplate {
        let data=crate::c10e_tests::data().expect("installed game tables");
        let mut t=crate::data::Level::load(data,&crate::c13_tests::basic()).unwrap().enemies.remove(0);
        let db:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(data.root.join("levels/enemydata/enemy_database.json")).unwrap()).unwrap();
        let row=&db["enemies"].as_array().unwrap().iter().find(|e|e["key"]==id).unwrap()["value"][0]["enemyData"];
        t.key=id.into();t.prefab=id.into();
        t.skills_raw=row["skills"].as_array().unwrap().clone();
        t.talent_bb=row["talentBlackboard"].as_array().unwrap().iter().map(|v|(
            v["key"].as_str().unwrap().to_string(),v["value"].as_f64().unwrap(),v["valueStr"].as_str().map(str::to_string))).collect();
        t.skills.clear();t.skill_objects.clear();t.skill_refused.clear();
        t
    }
    #[test]
    // TEXT enemy_10003_trwlpl Eat.token_key "被击倒时吐出正在消化的食物": ordinary component compilation retains the actual Eat row and the live food Buff's token_key/cnt reads.
    fn ordinary_eat_component_keeps_creator_duration_and_dynamic_food_key() {
        let t=original_enemy("enemy_10003_trwlpl");
        let compiled=crate::component::compile(&t,&|_|false);
        for (mode,name,seconds) in [("Eat","Eat",20),("EatInit","InitEat",40)] {
            let path=format!("enemy_10003_trwlpl/Modes/{mode}/Body/Skills/{name}");
            assert!(compiled.refused.iter().all(|r|!r.starts_with(&format!("{path}:"))),"{:?}",compiled.refused);
            let plan=compile_component(&t,&path).unwrap();
            assert_eq!(plan.duration,crate::fp::Fp::from_int(seconds));
            assert_eq!(plan.prefab_key,name);
            let graph=plan.during.iter().flat_map(|b|&b.buffs).find(|b|b.key=="enemy_trwlpl_s").unwrap().graph.as_ref().unwrap();
            let gain=graph.ops(crate::nodes::Ev::BeforeTrySetHpZero).unwrap().iter().find_map(|op|match op {
                crate::nodes::Op::CastingSide(p)=>Some(p.as_ref()),_=>None,
            }).unwrap();
            assert!(matches!(gain,crate::enemy_casting_side::Plan::GainToken{runtime_key:Some(key),count:crate::nodes::BbRef::Rt(_),..} if key=="token_key"));
        }
        let strings=board_strings(&t,"enemy_10003_trwlpl/Talents/InitEat");
        assert!(strings.iter().any(|(k,v)|k=="token_key"&&v=="trap_173_slfrut"));
    }
    #[test]
    // TEXT enemy_2092_skzamy DeepBreath.interval "逐渐消灭所有场地及其上单位": ordinary component entry reads each original skill row's columns, 3.5/6-second interval, duration and SP cost.
    fn ordinary_seal_component_uses_the_real_skill_creator_board() {
        let t=original_enemy("enemy_2092_skzamy");
        let compiled=crate::component::compile(&t,&|_|false);
        for (mode,start,end,interval,duration,sp) in [(1,1,9,3.5,35,180),(2,13,22,3.5,35,180),(3,24,35,6.,60,180),(4,24,35,6.,60,280)] {
            let path=format!("enemy_2092_skzamy/Modes/s{mode}/Body/Skills/DeepBreathS{mode}");
            assert!(compiled.refused.iter().all(|r|!r.starts_with(&format!("{path}:"))),"{:?}",compiled.refused);
            let plan=compile_component(&t,&path).unwrap();
            assert_eq!(plan.duration,crate::fp::Fp::from_int(duration));
            assert_eq!(plan.sp_cost,crate::fp::Fp::from_int(sp));
            let graph=plan.during.iter().flat_map(|b|&b.buffs).find(|b|b.key=="enemy_amiy[inform_env_sys]").unwrap().graph.as_ref().unwrap();
            let op=graph.ops(crate::nodes::Ev::BuffStart).unwrap().iter().find_map(|op|match op {
                crate::nodes::Op::CastingSeal(p)=>Some(p.as_ref()),_=>None,
            }).unwrap();
            assert!(matches!(op,crate::enemy_casting_seal::Plan::Start{start:a,end:b,interval:i,..} if *a==start&&*b==end&&*i==crate::fp::Fp::from_data(interval)));
        }
    }

    #[test]
    fn remaining_casting_paths_bind_their_own_original_skill_rows() {
        let paths=[
            "enemy_10210_muwiz/Skills/LockDamage","enemy_1250_lyengs/Skills/Charge","enemy_1250_lyengs_2/Skills/Charge",
            "enemy_1275_dwlock/Skills/DeathEye","enemy_1280_sgmag_2/Skills/AddVG","enemy_1336_bldbat/Skills/BloodHit",
            "enemy_1417_mmdudu_2/Skills/RockYou","enemy_1436_dsdivi_2/Skills/0",
            "enemy_1535_wlfmster/Modes/M2/Skill/WildCalling","enemy_2074_skzgly/Skills/PowerAttack",
            "enemy_2075_skgly2/Skills/PowerAttack","enemy_2080_skzlwy/Modes/M2/Body/Skills/Rebuild",
            "enemy_2137_shsdgo/Skills/Jump","enemy_2146_cadesd/Modes/Default/Body/Skills/Blink",
        ];
        let mut errors=vec![];
        for path in paths {
            let t=original_enemy(path.split('/').next().unwrap());
            if let Err(why)=compile_component(&t,path){errors.push(format!("{path}: {why}"));}
            let components=crate::component::compile(&t,&|_|false);
            errors.extend(components.refused.iter().filter(|r|r.contains("BuffDuringCastingFixed"))
                .map(|r|format!("{} ordinary owner: {r}",t.prefab)));
        }
        assert!(errors.is_empty(),"{}",errors.join("\n"));
    }

    #[test]
    // TEXT EmptyAnimatedAbility AmiyDoom "最终阶段施法": the original named owner remains in its actual mode and supplies that same name to cross-ability blackboard callbacks.
    fn seal_final_mode_keeps_its_named_doom_cast_owner() {
        let t=original_enemy("enemy_2092_skzamy");
        let path="enemy_2092_skzamy/Modes/s5/Body/Common/Doom";
        let plan=compile_component(&t,path).unwrap();
        assert_eq!(plan.prefab_key,"AmiyDoom");
        assert_eq!(plan.selector.as_ref().unwrap().side,7);
        assert!(!plan.during.is_empty());
        let components=crate::component::compile(&t,&|_|false);
        assert!(components.refused.iter().all(|r|!r.starts_with(&format!("{path}:"))),"{:?}",components.refused);
        assert!(components.abilities.iter().any(|a|a.path==path&&a.alias=="AmiyDoom"&&a.mode==Some(4)
            &&matches!(a.kind,crate::component::CKind::CastingComponent{..})));
    }

    #[test]
    // TEXT enemy_2092_skzamy AmiyDoom "消灭场上所有单位": the real owner spell kills both sides on its map layer, preserves the authored boss marker and other layers, and writes the actual final-phase flag.
    fn doom_owner_spell_executes_all_side_layer_payload_and_global_marker() {
        use crate::{attributes::{Attr,AttrSet,N_ATTR},battle::Battle,event::{NullSink,Side},fp::Fp,world::{Uid,EnemyComp}};
        let data=crate::c10e_tests::data().unwrap();
        let mut b=Battle::new(data,&crate::c13_tests::basic(),NullSink,false).unwrap();b.deploy_queue.clear();
        let t=original_enemy("enemy_2092_skzamy");
        let plan=compile_component(&t,"enemy_2092_skzamy/Modes/s5/Body/Common/Doom").unwrap();
        // This controlled fixture drives only the real final-mode cast;
        // the separate registration assertion checks its installed owner.
        let mut t=t;t.comp=Default::default();b.level.enemies[0]=t;
        let mut raw=[Fp::ZERO;N_ATTR];raw[Attr::MaxHp.idx()]=Fp::from_int(1000);
        let spawn=|b:&mut Battle<NullSink>|->Uid{
            let u=b.world.spawn(Side::Enemy,1,(Fp::ONE,Fp::ONE),AttrSet::new(raw));b.buffs.ensure_owner(u);
            b.world.enemy[u as usize]=Some(EnemyComp{template:0,block_cost:1,apply_way:1,range_radius:Fp::ONE,life_point_reduce:1,
                flying:false,unblockable:false,unharmful:false,always_count_as_killed:false});
            b.world.unit_meta[u as usize].native_kind="Enemy";b.change_motion_mode(u,0,false);b.live_enemies.push(u);b.sched.wave_live+=1;u
        };
        let owner=spawn(&mut b);let victim=spawn(&mut b);let other_layer=spawn(&mut b);
        b.world.comp[owner as usize]=Some(crate::systems::components::CompState{mode:4,mode_present:true,mode_known:true,..Default::default()});
        b.world.unit_meta[other_layer as usize].player_side=1;
        let player=b.deploy_squad_unit(0,crate::data::Cell{row:0,col:0},crate::snapshot::Direction::Right,0);
        let mut marker=crate::buff::BuffSpec::simple("enemy_amiy_passive",crate::buff::SourceKind::EnemyTalent,None,vec![]);
        marker.native_ability_events_empty=true;marker.trigger_actions_known_empty=true;
        let marker=b.buffs.register(marker);b.add_buff(marker,owner,Some(owner));
        let before=b.node_refusal_epoch;let spell=plan.pre_delay;let end=plan.duration;
        assert!(b.casting_start_attached(owner,912,None,std::sync::Arc::new(plan)));
        if spell>Fp::ZERO {
            b.play_time=spell-Fp::from_data(0.001);b.enemy_casting_tick(owner);
            assert!(b.world.alive[player as usize]&&b.world.alive[victim as usize]);
        }
        b.play_time=spell;b.enemy_casting_tick(owner);
        assert!(!b.world.alive[player as usize],"refused={:?}; spell={spell:?} end={end:?}; global={:?}; source_alive={}; layers={:?}; motion={}; casts={:?}",b.refused,b.enemy_casting_bridge.global,b.world.alive[owner as usize],(b.world.unit_meta[owner as usize].player_side,b.world.unit_meta[player as usize].player_side),b.changeable_motion_mode(player),b.enemy_casting_held.casts.keys().collect::<Vec<_>>());assert!(!b.world.alive[victim as usize]);
        assert!(b.world.alive[owner as usize]&&b.world.alive[other_layer as usize]);
        assert_eq!(b.enemy_casting_bridge.global.get(&("ENEMY".into(),"enemy_skzamy_dead".into())),Some(&crate::enemy_casting_bridge::GlobalValue::Number(Fp::ONE)));
        b.play_time=end;b.enemy_casting_tick(owner);
        assert!(!b.enemy_casting_held.casts.contains_key(&(owner,912)));
        assert_eq!(b.node_refusal_epoch,before,"{:?}",b.refused);
    }

    #[test]
    fn r1_group_enum_parallel_uses_active_child_cooldown_not_animated_blackboard() {
        use crate::fp::Fp;
        for mode in ["Fire","Fire_2"] {
            let t=original_enemy("enemy_2150_shchmr");
            let path=format!("enemy_2150_shchmr/Modes/{mode}/Body/Skills/Fire");
            let plan=compile_component(&t,&path).unwrap();
            let clock=plan.native_group_clock.as_ref().unwrap();
            assert_eq!(clock.time_mode,3);assert!(clock.update_after_attach);
            assert_eq!(plan.native_period,plan.children.iter().map(|c|c.native_period).max().unwrap());
            assert!(plan.native_period>Fp::ZERO);
        }
    }
    #[test]
    fn r1_group_cooldown_source_contract_excludes_passive_and_keeps_indexed_category() {
        use crate::fp::Fp;
        let t=original_enemy("enemy_2081_skztxs");
        let mut leaf=compile_component(&t,"enemy_2081_skztxs/Modes/Default/Body/Skills/Hack/UpAttack").unwrap();
        leaf.duration=Fp::from_int(99);leaf.native_period=Fp::from_int(2);
        let first=std::sync::Arc::new(leaf.clone());leaf.native_period=Fp::from_int(7);
        let second=std::sync::Arc::new(leaf.clone());leaf.native_period=Fp::from_int(123);
        let children=vec![first,second,std::sync::Arc::new(leaf)];
        let mut clock=GroupClock{time_mode:3,update_after_attach:false,owner_attack_time:true,category:4,rule:GroupCooldown::Aggregate{active:vec![true,true,false],longest:true}};
        assert_eq!(clock.period(&children,Fp::from_int(30)).unwrap(),Fp::from_int(7));
        clock.rule=GroupCooldown::Aggregate{active:vec![true,true,false],longest:false};
        assert_eq!(clock.period(&children,Fp::from_int(30)).unwrap(),Fp::from_int(9));
        clock.time_mode=0;assert_eq!(clock.period(&children,Fp::from_int(30)).unwrap(),Fp::from_int(30));
        clock.owner_attack_time=false;clock.rule=GroupCooldown::Indexed(1);
        assert_eq!(clock.period(&children,Fp::from_int(30)).unwrap(),Fp::from_int(7));
        clock.rule=GroupCooldown::Indexed(9);assert!(clock.period(&children,Fp::ONE).is_err());
    }

}

