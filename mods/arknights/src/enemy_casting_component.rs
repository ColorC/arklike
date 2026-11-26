//! [STUB AbilityStandard/RebornTalent] Ordinary named abilities and fake
//! death use the same cast producer and exact BuffUID cleanup as skills.
use crate::{
    component::{CAbility, CKind, CompPlan},
    data::EnemyTemplate,
    fp::Fp,
    prefab::{Comp, EnemyPrefab},
};
use std::{collections::BTreeSet, sync::Arc};

#[derive(Clone, Debug)]
pub struct Reborn {
    pub manual: bool,
    pub recharge: Fp,
    pub ability_path: Option<String>,
    pub mode: Option<u8>,
    pub retained: Vec<String>,
    pub valid_buff: String,
    pub finish_ability: bool,
    pub detach_ability: bool,
}

fn mode(p: &EnemyPrefab, path: &str) -> Option<u8> {
    p.comps
        .iter()
        .find(|c| c.kind == "unit")?
        .opts
        .get("_modes")?
        .as_array()?
        .iter()
        .position(|m| {
            m["$ref"]
                .as_str()
                .and_then(|s| s.rsplit_once('#'))
                .is_some_and(|(mp, _)| path == mp || path.starts_with(&format!("{mp}/")))
        })
        .and_then(|m| u8::try_from(m).ok())
}
fn alias(c: &Comp) -> String {
    c.opts
        .get("_metadata")
        .and_then(|m| m["namedAsAlias"].as_str())
        .filter(|s| !s.is_empty())
        .or(c.alias.as_deref().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| c.path.rsplit('/').next().unwrap_or(&c.path))
        .to_string()
}
/// [STUB ActiveAbilityWrapper] A global talent may address an attached
/// wrapper in the current mode. Retain the native mode on the real plan;
/// the legacy same-mode validation only understood mode-local callers.
fn reconcile_global_wrapper_calls(t:&EnemyTemplate,p:&EnemyPrefab,out:&mut CompPlan){
    for wrapper in p.comps.iter().filter(|c|c.class=="ActiveAbilityWrapper"&&c.opt_i64("_isInfinity")!=0){
        let name=alias(wrapper);
        let Ok(Some(binding@crate::toggle_group::Binding::Group(_)))=crate::toggle_group::binding(p,wrapper)else{continue;};
        let crate::toggle_group::Binding::Group(config)=&binding else{continue;};
        if config.children.iter().any(|(path,class)|!out.abilities.iter().any(|a|a.path==*path&&a.class==*class)){continue;}
        let mut callers=Vec::new();
        for ability in p.comps.iter().filter(|c|c.class=="PassiveBuffAbility"&&mode(p,&c.path).is_none()){
            let marker=format!("{}:PassiveBuffAbility (TriggerAbility {name}: no compiled AnimatedActionToTargetAbility of that name)",ability.path);
            if !out.refused.contains(&marker){continue;}
            let board=crate::enemy_casting_buff::board(t,&ability.path);
            let bb=|key:&str|board.iter().find(|(k,_)|k.eq_ignore_ascii_case(key)).map(|(_,v)|*v);
            let _strings=crate::component::AbilityBbStr::set(crate::enemy_casting_buff::board_strings(t,&ability.path));
            let buffs=ability.buffs.get("_buffs").into_iter().flatten().map(|b|crate::enemy_casting_buff::bind_literal(b,&bb,true,true))
                .filter_map(Result::transpose).collect::<Result<Vec<_>,_>>();
            if let Ok(buffs)=buffs {
                callers.push((marker,CAbility { skill_inactive: false,toggle_group:None,alias:alias(ability),selector:None,path:ability.path.clone(),class:ability.class.clone(),kind:CKind::Passive{buffs},talent:true,mode:None}));
            }
        }
        if callers.is_empty(){continue;}
        if !out.abilities.iter().any(|a|a.path==wrapper.path&&a.class==wrapper.class){
            out.abilities.push(CAbility { skill_inactive: false,toggle_group:Some(binding),alias:name,selector:None,path:wrapper.path.clone(),class:wrapper.class.clone(),kind:CKind::Dormant,talent:true,mode:mode(p,&wrapper.path)});
        }
        let marker=format!("{}:ActiveAbilityWrapper (ActiveAbilityWrapper not cast by any compiled TriggerAbility)",wrapper.path);
        out.refused.retain(|r|*r!=marker);
        for (marker,caller) in callers {out.refused.retain(|r|*r!=marker);out.abilities.push(caller);}
    }
}

/// [STUB CreateBuffUseAbilitySelector] A named ability carries its live
/// selector independently of its cast payload. Sparse projection omits its
/// reference; restore that reference from the same original component.
pub(crate) fn bind_selector_carriers(t: &EnemyTemplate, p: &EnemyPrefab, out: &mut CompPlan) {
    let original = match crate::enemy_casting_buff::with_fields(p, &t.prefab) {
        Ok(p) => p,
        Err(why) => { out.refused.push(why); return; }
    };
    // Keep successful ordinary bindings and their original key accounting.
    // Only repair unresolved passive boards after the main component pass.
    let repaired=crate::enemy_passive_blackboard::bind_passives(t,&original,out);
    out.refused.retain(|reason|!repaired.iter().any(|path|reason.starts_with(&format!("{path}:PassiveBuffAbility ("))));
    crate::enemy_passive_attachment_appearance_hosts::bind_passives(t,&original,out);
    crate::enemy_passive_blackboard::materialize_passive_boards(t,&original,out);
    crate::enemy_passive_templates::finish_preparation(t,&original,out);
    crate::enemy_skill_object_hosts::finish(&original,out);
    crate::enemy_attack_context_hosts::bind(t,&original,out);
    crate::enemy_passive_event_hosts::bind_attack(t,&original,out);
    crate::enemy_passive_event_hosts::bind_event_selectors(t,&original,out);
    crate::enemy_buff_lifecycle_hosts::bind_selector_hosts(t,&original,out);
    for ability in &mut out.abilities {
        // [STUB ProjectileToTileAbility] Its installed tile Host owns a typed
        // tile selector; do not reinterpret it as an entity-selector carrier.
        if matches!(&ability.kind, CKind::CastingComponent{plan} if plan.tile.is_some()) {continue;}
        if ability.selector.is_some() || ability.alias.is_empty() { continue; }
        let Some(raw) = original.at(&ability.path).find(|c| c.class == ability.class
            && c.opts.get("_selector").is_some_and(|v| !v.is_null())) else { continue; };
        let board = crate::enemy_casting_buff::board(t, &ability.path);
        let bb = |key: &str| board.iter().find(|(k,_)| k.eq_ignore_ascii_case(key)).map(|(_,v)|*v);
        match crate::selector_runtime::compile_selector(&original, raw, &bb) {
            Ok(selector) => ability.selector = Some(Arc::new(selector)),
            Err(why) => out.refused.push(format!("{}:{} selector carrier ({why})", ability.path, ability.class)),
        }
    }
    crate::enemy_attack_spatial_timing_payload_hosts::bind_ranges(t,&original,out);
    reconcile_global_wrapper_calls(t,p,out);
    // [STUB EmptyAnimatedAbility] The full literal host owns its cast
    // behaviours. Retire only the old "no cast events" diagnostic for that
    // exact owner after successful compilation of the real payload.
    let hosted=out.abilities.iter().filter(|a|matches!(&a.kind,CKind::CastingComponent{plan} if plan.class=="EmptyAnimatedAbility")
        || (a.class=="EmptyAnimatedAbility" && matches!(a.kind,CKind::SkillCast{..})
            && crate::enemy_empty_animated::owns(&original,&a.path)
            && crate::enemy_casting_buff::compile_component(t,&a.path).is_ok()))
        .map(|a|format!("{}:",a.path)).collect::<Vec<_>>();
    out.refused.retain(|r|!hosted.iter().any(|path|r.starts_with(path)
        && (r.contains("cast events of this ability")||r[path.len()..].starts_with("EnemySkill (")||r.ends_with(":EmptyAnimatedAbility (EmptyAnimatedAbility)"))));
    // The earlier C22 pass may also have produced this same path/name.
    // Keep one handle so ordinary original-object lookup remains unambiguous.
    let old_slots=std::mem::take(&mut out.mode_slot);
    let had_slots=old_slots.len()==out.abilities.len();
    let mut seen=BTreeSet::new();let mut index=0;let mut kept_slots=Vec::new();
    out.abilities.retain(|ability|{
        let keep=if crate::enemy_empty_animated::owns(&original,&ability.path) {
            if let CKind::SkillCast{alias,..}=&ability.kind {seen.insert((ability.path.clone(),alias.clone()))}else{true}
        }else{true};
        if keep&&had_slots {kept_slots.push(old_slots[index]);}index+=1;keep
    });
    out.mode_slot=if had_slots {kept_slots}else{old_slots};
}

/// [STUB ActiveAbilityWrapper] EasyToStartAbility delays its spell, then
/// attaches the authored children for the wrapper's own finite/infinite life.
#[derive(Clone, Debug)]
pub struct Wrapper {
    pub path: String,
    pub children: Vec<CAbility>,
    pub pre_delay: Fp,
    pub duration: Option<Fp>,
}

pub(crate) fn compile_wrapper(
    t: &EnemyTemplate,
    p: &EnemyPrefab,
    path: &str,
) -> Result<Wrapper, String> {
    let a = p
        .at(path)
        .find(|c| c.class == "ActiveAbilityWrapper")
        .ok_or("wrapper ability missing")?;
    if a.opt_i64("_enableUpdateCooldown") != 0 {
        return Err("wrapper UpdateCooldown timer not represented".into());
    }
    if a.opt_i64("_waitForAttackEvent")!=0 {
        return Err("wrapper waiting for an owner attack event requires its explicit producer".into());
    }
    if a.opts.get("_selector").is_some_and(|v|!v.is_null()&&!v["$ref"].as_str().is_some_and(|r|r.ends_with("#SelfSelector"))) || a.buffs.values().any(|b|!b.is_empty()) || a.actions.is_some() {
        return Err("wrapper own selector/Buff/action payload requires its explicit Host".into());
    }
    let board = crate::enemy_casting_buff::board(t, path);
    let bb = |key: &str| {
        board
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|x| x.1)
    };
    let _strings =
        crate::component::AbilityBbStr::set(crate::enemy_casting_buff::board_strings(t, path));
    let pre_delay = Fp::from_data(a.opt_f64("_preDelay")).max(Fp::ZERO);
    let duration = if a.opt_i64("_isInfinity") != 0 {
        None
    } else {
        // ActiveAbilityWrapper._GetLifeTime f92d50 uses duration when
        // the authored key is empty, then native GetFloatOrDefault(0).
        // This is a known native default, not missing-source substitution.
        let key=a.opt_str("_durationKey");
        Some(Fp::from_data(bb(if key.is_empty(){"duration"}else{key}).unwrap_or(0.)))
    };
    let refs = a
        .opts
        .get("_wrappedAbilities")
        .and_then(|v| v.as_array())
        .ok_or("wrapper child references missing")?;
    let mut children = Vec::new();
    for r in refs {
        let (cp, class) = r["$ref"]
            .as_str()
            .and_then(|s| s.rsplit_once('#'))
            .ok_or("wrapper child reference invalid")?;
        if children
            .iter()
            .any(|a: &CAbility| a.path == cp && a.class == class)
        {
            return Err("wrapper duplicate child reference".into());
        }
        let matches = p.at(cp).filter(|c| c.class == class).collect::<Vec<_>>();
        if matches.len() != 1 {
            return Err(format!(
                "wrapper child identity missing/ambiguous: {cp}#{class}"
            ));
        }
        let child = matches[0];
        let kind = match class {
            "PassiveBuffAbility" => {
                let mut buffs = Vec::new();
                for b in child.buffs.get("_buffs").into_iter().flatten() {
                    if let Some(b) = crate::enemy_casting_buff::bind_literal(b, &bb, true, true)? {
                        buffs.push(b);
                    }
                }
                CKind::Passive { buffs }
            }
            "AuraAbility" => crate::component::bind_physics_aura(p,child,&bb,true,true)?,
            "EmptyAbility" => CKind::Dormant,
            _ => return Err(format!("wrapper child {class} has no ordinary attach host")),
        };
        children.push(CAbility { skill_inactive: false,
            toggle_group: Some(crate::toggle_group::Binding::Child {
                parent: path.into(),
            }),
            alias: alias(child),
            selector: None,
            path: cp.into(),
            class: class.into(),
            kind,
            talent: false,
            mode: None,
        });
    }
    if children.is_empty() {
        return Err("wrapper has no authored children".into());
    }
    Ok(Wrapper {
        path: path.into(),
        children,
        pre_delay,
        duration,
    })
}

pub(crate) fn prepare(
    t: &EnemyTemplate,
    p: &EnemyPrefab,
    in_attack: &dyn Fn(&str) -> bool,
    out: &mut CompPlan,
) -> BTreeSet<String> {
    let original = crate::enemy_casting_buff::with_fields(p, &t.prefab).ok();
    let p = original.as_ref().unwrap_or(p);
    crate::enemy_element_attack_payload_hosts::prepare(t, p, out);
    // [STUB EnemySkill] Install the same fully compiled skill handles before
    // validating TriggerEnemySkill nodes in the owner's passive Buffs.
    let mut paths = crate::enemy_damage_acceptance_defense_hosts::prepare(t,p,out);
    paths.extend(crate::enemy_passive_attachment_appearance_hosts::prepare_auras(t,p,out));
    paths.extend(crate::enemy_skill_object_hosts::prepare(t,p,out));
    paths.extend(crate::enemy_attack_payload_hosts::arrival_auras(t,p,out));
    paths.extend(crate::enemy_element_attack_payload_hosts::prepare_auras(t,p,out));
    paths.extend(crate::enemy_empty_animated::bind_skill_handles(t,p,out));
    paths.extend(crate::enemy_active_buff::bind_skill_handles(t,p,out));
    paths.extend(crate::enemy_passive_templates::bind_skill_handles(t,p,out));
    paths.extend(crate::enemy_toggle_checkers::bind_skill_handles(t,p,out));
    // EnemySkill wrappers also need their ordinary child entries. They start
    // detached (Binding::Child), then share comp_attach/comp_detach with the
    // existing toggle-group wrapper host.
    for wrapper in p.comps.iter().filter(|c| {
        c.class == "ActiveAbilityWrapper"
            && (p.at(&c.path).any(|c| c.class == "BuffDuringCastingFixed") || c.opt_i64("_isInfinity")==0)
    }) {
        match compile_wrapper(t, p, &wrapper.path) {
            Ok(plan) => {
                for child in plan.children {
                    paths.insert(child.path.clone());
                    out.abilities.push(child);
                }
            }
            Err(why) => out
                .refused
                .push(format!("{}:ActiveAbilityWrapper ({why})", wrapper.path)),
        }
    }
    // Durbus has two abilities and two Talent components on one transform;
    // their aliases remain separate while the passenger host keeps ordinals.
    match crate::enemy_casting_transport::compile(t) {
        Ok(plans) => {
            for plan in plans {
                paths.insert(plan.path.clone());
                out.abilities.push(CAbility { skill_inactive: false,
                    toggle_group: None,
                    alias: plan.alias.clone(),
                    selector: Some(plan.selector.clone()),
                    path: plan.path.clone(),
                    class: "DurbusAbility".into(),
                    kind: CKind::Transport,
                    talent: true,
                    mode: mode(p, &plan.path),
                });
                if let Some(fall) = plan.fall.as_ref() {
                    out.abilities.push(CAbility { skill_inactive: false,
                        toggle_group: None,
                        alias: fall.alias.clone(),
                        selector: None,
                        path: plan.path.clone(),
                        class: "AnimatedActionToOwnerAbility".into(),
                        kind: CKind::Transport,
                        talent: true,
                        mode: mode(p, &plan.path),
                    });
                }
                for (key, _, _) in &t.talent_bb {
                    if key
                        .to_ascii_lowercase()
                        .starts_with(&format!("{}.", plan.alias.to_ascii_lowercase()))
                    {
                        out.consumed_keys.insert(key.clone());
                    }
                }
                out.owned_families.insert(plan.alias.to_ascii_lowercase());
            }
        }
        Err(why) => {
            out.refused
                .push(format!("{}:DurbusAbility ({why})", t.prefab));
        }
    }
    fn find_named(v:&serde_json::Value,out:&mut BTreeSet<String>){
        match v{serde_json::Value::Object(m)=>{if v["$type"].as_str().is_some_and(|s|s.rsplit('+').next().and_then(|s|s.split(',').next())==Some("TriggerAbility")){if let Some(name)=v["_abilityName"].as_str().filter(|s|!s.is_empty()){out.insert(name.into());}}for value in m.values(){find_named(value,out);}},serde_json::Value::Array(a)=>for value in a{find_named(value,out)},_=>{}}
    }
    paths.extend(crate::enemy_casting_steal::prepare(t,p,out));
    let mut named_ends=BTreeSet::new();
    for c in &p.comps{if p.at(&c.path).any(|x|x.class=="BuffDuringCastingFixed"){if let Some(actions)=&c.actions{find_named(actions,&mut named_ends);}}}
    let mut named_active=crate::enemy_active_buff::named_dependencies(t,p);
    named_active.extend(crate::enemy_toggle_checkers::dependencies(t,p,false));
    let candidates = p
        .comps
        .iter()
        .filter(|c| {
            if c.class=="GloballUniqueBuffAbility" && !p.comps.iter().any(|s|s.class=="EnemySkill"&&(c.path==s.path||c.path.starts_with(&format!("{}/",s.path)))) {return true;}
            if (crate::enemy_attack_spatial_timing_payload_hosts::chain_attack(c) || crate::enemy_attack_spatial_timing_payload_hosts::channel(p,c))
                && !p.comps.iter().any(|s|s.class=="EnemySkill"&&(c.path==s.path||c.path.starts_with(&format!("{}/",s.path)))) {return true;}
            if crate::enemy_attack_multitarget_mode_payload_hosts::ordinary_candidate(p,c){return true;}
            if crate::enemy_headshot_payload_hosts::candidate(p,c) {return true;}
            if crate::enemy_attack_payload_hosts::candidate(p,c)
                && !p.comps.iter().any(|s|s.class=="EnemySkill" && (s.path==c.path || c.path.starts_with(&format!("{}/",s.path)))) {return true;}
            if c.kind=="ability"&&named_active.contains(&alias(c)){return true;}
            if c.class=="AnimatedActionToOwnerAbility" && (c.buffs.get("_activeBuffs").is_some_and(|b|!b.is_empty()) || p.at(&c.path).any(|x|matches!(x.class.as_str(),"BuffToOwner"|"PassiveBuffAbility"))){return true;}
            if p.at(&c.path).any(|x|x.class=="AppearTalent")&&c.kind=="ability"&&c.class!="PassiveBuffAbility" {return true;}
            if c.class=="AnimatedActionToTargetAbility" && p.at(&c.path).any(|x|x.class=="SetAttributeAsDynamicVar"){return true;}
            if (c.class=="MultiRangedAttack"&&in_attack(&c.path))||matches!(c.class.as_str(),"MainTargetMultiRangedAttack"|"CrossRangedAttack"|"CooledChargeRangedAttack") {return true;}
            if c.class=="ActiveAbilityWrapper" && c.opt_i64("_isInfinity")!=0 {return false;}
            (matches!(
                c.class.as_str(),
                "AbilitySequenceGroup" | "AbilityFirstSucceedGroup" | "ActiveAbilityWrapper" |
                "BuffDuringCastingFixed" | "BuffToOwnerDuringAbility" | "ActiveBuffAbility"
            ) || (c.class=="BuffToOwner" && crate::enemy_owner_buff_hosts::has_target_host(p,&c.path))
                || (c.class=="EmptyAnimatedAbility" && c.buffs.get("_activeBuffs").is_some_and(|b|!b.is_empty()))
                || (matches!(c.class.as_str(),"BuffToOwner"|"ActionToOwner"|"BuffAfterAffecting")
                && p.at(&c.path).any(|a|a.class=="EmptyAnimatedAbility")) || (matches!(
                c.class.as_str(),
                "Act45SideLineAbility" | "Act45SideLineAbility2"
            ) && p.at(&c.path).any(|c| c.kind == "talent")))
                && (!in_attack(&c.path)
                    || crate::enemy_owner_buff_hosts::has_target_host(p,&c.path)
                    || p.at(&c.path).any(|a| {
                        p.at(&c.path).any(|b| b.class == "BuffToOwnerDuringAbility")
                            || (a.class=="RangedAttack"&&(crate::enemy_casting_extra::is_attached_projectile(a.opt_str("_projectileKey"))||crate::enemy_casting_extra::is_lasso_projectile(a.opt_str("_projectileKey"))))
                            || matches!(
                                a.class.as_str(),
                                "ChannelingMeleeAttack"
                                    | "LrwzrdRangedAttack"
                                    | "RangedAttackWithExtraActions"
                                    | "AbilityFirstSucceedGroup"
                            | "EmptyAnimatedAbility"
                            )
                    }) || p.comps.iter().any(|a| a.class == "AbilityFirstSucceedGroup"
                        && in_attack(&a.path) && c.path.starts_with(&format!("{}/", a.path))))
                && !p.comps.iter().any(|s| {
                    s.class == "EnemySkill"
                        && (c.path == s.path || c.path.starts_with(&format!("{}/", s.path)))
                        // A missing ESkillData disables only the EnemySkill
                        // container. Its named ability is still callable by
                        // TriggerAbility (for example a reborn talent handle).
                        && crate::enemy_skill_objects::objects(&t.prefab).into_iter().flatten()
                            .any(|o|o.path==s.path&&t.skills_raw.iter().any(|r|r["prefabKey"].as_str().is_some_and(|k|k.eq_ignore_ascii_case(&o.skill_key))))
                })
        })
        .map(|c| {
            // During can be on a child of the mode's actual ordinary group.
            // Install that ancestor as producer, never a detached child cast.
            p.comps.iter().filter(|a| ((a.class == "AbilityFirstSucceedGroup" && in_attack(&a.path))
                || a.class == "AbilitySequenceGroup")
                && c.path.starts_with(&format!("{}/", a.path)))
                .min_by_key(|a| a.path.len()).map_or_else(|| c.path.clone(), |a| a.path.clone())
        })
        .collect::<BTreeSet<_>>();
    for path in candidates {
        if paths.contains(&path) {
            continue;
        }
        let Some(a) = p.at(&path).find(|c| matches!(c.kind.as_str(),"ability"|"attack") && c.class!="PassiveBuffAbility") else {
            continue;
        };
        match crate::enemy_casting_buff::compile_component(t, &path) {
            Ok(mut plan) => {
                out.consumed_keys.extend(crate::enemy_owner_buff_hosts::cooldown_keys(t,p,&path));
                out.consumed_keys.extend(crate::enemy_attack_spatial_timing_payload_hosts::attack_keys(t,&plan));
                if in_attack(&path) {
                    out.consumed_keys.extend(crate::enemy_attack_payload_hosts::attack_keys(t,p,&path,&plan));
                    out.consumed_keys.extend(crate::enemy_headshot_payload_hosts::attack_keys(t,p,&path,&plan));
                    out.consumed_keys.extend(crate::enemy_attack_multitarget_mode_payload_hosts::column_keys(t,p,&plan));
                    out.headshot_ammo |= crate::enemy_headshot_payload_hosts::candidate(p,a);
                    plan.attack_triggered = true;
                    if plan.native_sequence.is_some(){plan.cooldown=plan.native_period;}else if !crate::enemy_attack_spatial_timing_payload_hosts::channel(p,a) {plan.cooldown = t.base_attack_time;}
                }
                if let Some(m) = &plan.movement {
                    paths.extend(m.handled_aura_paths.iter().cloned());
                }
                fn own_children(plan: &crate::enemy_casting_buff::Plan, paths: &mut BTreeSet<String>) {
                    for child in &plan.children { paths.insert(child.path.clone()); own_children(child, paths); }
                }
                own_children(&plan, &mut paths);
                let plan = Arc::new(plan);
                let reborn = p.at(&path).find(|c| c.class == "RebornTalent");
                let reborn = match reborn.map(|c| compile_reborn(t, p, c, &plan)).transpose() {
                    Ok(r) => r,
                    Err(why) => {
                        out.refused.push(format!("{path}:RebornTalent ({why})"));
                        continue;
                    }
                };
                out.abilities.push(CAbility { skill_inactive: false,
                    toggle_group: None,
                    alias: alias(a),
                    selector: plan.selector.clone(),
                    path: path.clone(),
                    class: a.class.clone(),
                    kind: CKind::CastingComponent { plan: plan.clone() },
                    talent: reborn.is_some() || p.at(&path).any(|c| c.kind == "talent"),
                    mode: mode(p, &path),
                });
                if let Some(reborn) = reborn {
                    out.abilities.push(reborn);
                }
                // Bind the nearest Talent family's strings and numeric keys.
                if let Some(tc) = p
                    .comps
                    .iter()
                    .filter(|c| {
                        c.kind == "talent"
                            && (path == c.path || path.starts_with(&format!("{}/", c.path)))
                    })
                    .max_by_key(|c| c.path.len())
                {
                    let family = tc.opt_str("_overwriteTalentKey");
                    let family = if family.is_empty() {
                        tc.path.rsplit('/').next().unwrap_or("")
                    } else {
                        family
                    };
                    let prefix = format!("{}.", family.to_ascii_lowercase());
                    out.owned_families.insert(family.to_ascii_lowercase());
                    out.consumed_keys.extend(
                        t.talent_bb
                            .iter()
                            .filter(|(k, _, _)| k.to_ascii_lowercase().starts_with(&prefix))
                            .map(|x| x.0.clone()),
                    );
                }
                // [STUB TriggerAbility] Named attacks outside the Talent
                // transform consume that caller's attack@ blackboard too.
                for prefix in crate::enemy_toggle_checkers::named_attack_prefixes(p,&alias(a)) {
                    out.consumed_keys.extend(t.talent_bb.iter()
                        .filter(|(key,_,_)|key.to_ascii_lowercase().starts_with(&prefix))
                        .map(|(key,_,_)|key.clone()));
                }
                paths.insert(path);
            }
            Err(why) => {
                // Keep the original owner/path visible when another payload
                // dependency fails; this is not completion of that member.
                out.refused
                    .push(format!("{path}:{} (literal casting: {why})", a.class));
            }
        }
    }
    // [STUB RebornTalent] A separate talent can own an ActiveBuff skill as
    // its named rebirth handle. Compile that reference, not only talents
    // colocated on an ability object.
    for talent in p.comps.iter().filter(|c|c.class=="RebornTalent"&&c.opt_i64("_useAbilityToHandle")!=0) {
        if paths.contains(&talent.path)||out.abilities.iter().any(|a|a.path==talent.path&&matches!(a.kind,CKind::Reborn{..})){continue;}
        let name=talent.opt_str("_abilityName");
        let Some(ability)=p.comps.iter().find(|a|a.class=="ActiveBuffAbility"&&alias(a)==name)else{continue;};
        match crate::enemy_casting_buff::compile_component(t,&ability.path).and_then(|plan|compile_reborn(t,p,talent,&plan)){
            Ok(bound)=>{out.abilities.push(bound);paths.insert(talent.path.clone());
                let family=talent.opt_str("_overwriteTalentKey");let family=if family.is_empty(){talent.path.rsplit('/').next().unwrap_or("")}else{family};
                out.owned_families.insert(family.to_ascii_lowercase());
                let prefix=format!("{}.",family.to_ascii_lowercase());out.consumed_keys.extend(t.talent_bb.iter().filter(|(key,_,_)|key.to_ascii_lowercase().starts_with(&prefix)).map(|x|x.0.clone()));
            }
            Err(why)=>out.refused.push(format!("{}:RebornTalent ({why})",talent.path)),
        }
    }
    paths.extend(crate::enemy_special_ranged_hosts::prepare_listeners(t,p,out));
    paths.extend(crate::enemy_reborn_lifecycle::prepare(t,p,out));
    paths.extend(crate::enemy_passive_templates::bind_mode_passives(t,p,out));
    paths
}

fn compile_reborn(t: &EnemyTemplate, p: &EnemyPrefab, c: &Comp,
    ability: &crate::enemy_casting_buff::Plan) -> Result<CAbility, String> {
    crate::enemy_reborn_lifecycle::bind(t,p,c,Some(ability))
}

#[cfg(all(test, feature = "repo-tests"))]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn template() -> EnemyTemplate {
        let mut t = crate::data::Level::load(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
        )
        .unwrap()
        .enemies
        .remove(0);
        t.prefab = "enemy_1394_dhzts".into();
        t.talent_bb = vec![
            ("Reborning.duration".into(), 5.0, None),
            ("Reborning.value".into(), -10.0, None),
            ("Reborning.damage_magic".into(), 0.1, None),
            ("Reborning.def_add".into(), 0.3, None),
            ("Reborning.interval".into(), 0.5, None),
        ];
        t.skills.clear();
        t.skills_raw.clear();
        t
    }
    #[test]
    // TEXT RebornTalent Reborning.duration "生命值归零后进入重生，重生后恢复生命值"
    fn original_reborn_compiles_the_handle_timer_and_retained_keys() {
        let mut t = template();
        t.comp = crate::component::compile(&t, &|_| false);
        let a = t
            .comp
            .abilities
            .iter()
            .find(|a| {
                matches!(
                    a.kind,
                    CKind::Reborn {
                        handle: Some(_),
                        ..
                    }
                )
            })
            .unwrap_or_else(|| {
                panic!(
                    "original RebornTalent handle: {}",
                    t.comp.refused.join("; ")
                )
            });
        let CKind::Reborn {
            duration,
            hp_ratio,
            handle: Some(config),
            ..
        } = &a.kind
        else {
            unreachable!()
        };
        assert_eq!(*duration, Fp::from_int(5));
        assert_eq!(*hp_ratio, Fp::ONE);
        assert_eq!(config.mode, Some(1));
        assert_eq!(
            config.ability_path.as_deref(),
            Some("enemy_1394_dhzts/Modes/Default/Body/Talents/Reborning")
        );
        assert!(t
            .comp
            .abilities
            .iter()
            .any(|a| a.path == config.ability_path.as_ref().unwrap().as_str()
                && matches!(a.kind, CKind::CastingComponent { .. })));
    }
}
#[cfg(all(test, feature = "repo-tests"))]
pub(crate) mod wrapper_tests {
    use super::*;
    pub(crate) fn template() -> EnemyTemplate {
        let mut t = crate::data::Level::load(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
        )
        .unwrap()
        .enemies
        .remove(0);
        t.prefab = "enemy_7072_xbfrog".into();
        t.skills_raw = vec![
            serde_json::json!({"prefabKey":"Stun","cooldown":0.,"initCooldown":0.,"spCost":0.,"blackboard":[{"key":"duration","value":3.}]}),
        ];
        t
    }
    #[test]
    // TEXT enemy_7072_xbfrog Stun.duration "释放技能后进入眩晕状态"
    fn finite_wrapper_retains_its_pre_delay_and_detached_passive_child() {
        let t = template();
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy(&t.prefab).unwrap(),
            &t.prefab,
        )
        .unwrap();
        let plan = compile_wrapper(&t, &p, "enemy_7072_xbfrog/Skills/Stun").unwrap();
        assert!((plan.pre_delay.to_f64() - 1.67).abs() < 0.00001);
        assert_eq!(plan.duration, Some(Fp::from_int(3)));
        assert_eq!(plan.children.len(), 1);
        assert!(matches!(
            plan.children[0].toggle_group,
            Some(crate::toggle_group::Binding::Child { .. })
        ));
        assert_eq!(plan.children[0].kind.buffs()[0].key, "xbpffr[stun]");
    }
}
