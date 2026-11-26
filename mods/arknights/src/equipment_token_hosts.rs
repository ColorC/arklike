//! [STUB Token/EquipmentData] Literal token clauses use real token entities.
//! Selected module candidates provide the numbers; no character/module ID cases.
use crate::{fp::Fp, snapshot::SquadChar};
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

/// Authored root Character/Token/Trap (including PropLikeStaticBlockToken)
/// `_occupiedRemainingCharacterCnt`, read for the original slice's linked
/// token assets from bindings/tokens.json + traps.json. These are asset data,
/// independent of `maxDeployCount` and the module's runtime slot-free modifier.
/// Squad Character root `_occupiedRemainingCharacterCnt` (operators.json,
/// scripts/gen_token_occupancy.py). Native Character.get_occupiedRemainingCharacterCnt
///  (ab1590) = `_occupiedRemainingCharacterCnt && !m_isBuiltPredefined
/// && !m_dontOccupyDeployCnt`; Card getter (6f3120) likewise. The
/// robot operators (char_285_medic2, char_286_cast3,...) author 0: 「不受部署数量限制」.
/// None: not a squad Character root (tokens keep their own sources).
pub fn authored_character_occupied(char_id: &str) -> Option<i64> {
    static TABLE:OnceLock<BTreeMap<String,i64>>=OnceLock::new();
    TABLE.get_or_init(||serde_json::from_str(crate::rule_data_str!("character_occupied_counts.json")).expect("authored character occupancy")).get(char_id).copied()
}

pub fn occupied_character_count(token: &str) -> Result<i64, String> {
    static SOURCES:OnceLock<Vec<Value>>=OnceLock::new();
    let sources=SOURCES.get_or_init(||[
        crate::rule_data_str!("predefined_prefabs.json"),
        crate::rule_data_str!("enemy_casting_token_cards.json"),
        crate::rule_data_str!("enemy_casting_legion_tokens.json"),
    ].into_iter().map(|s|serde_json::from_str(s).expect("canonical token bindings")).collect());
    let mut found=None;
    for source in sources {
        for component in source["entities"][token]["components"].as_array().into_iter().flatten() {
            if let Some(value)=component["fields"].get("_occupiedRemainingCharacterCnt") {
                let count=value.as_i64().or_else(||value.as_f64().filter(|v|v.is_finite()&&v.fract()==0.0).map(|v|v as i64)).filter(|v|*v>=0).ok_or("token occupied count invalid")?;
                if found.is_some_and(|old|old!=count){return Err(format!("token {token}: occupied count sources disagree"));}
                found=Some(count);
            }
        }
    }
    static EQUIPPED:OnceLock<BTreeMap<String,i64>>=OnceLock::new();
    if let Some(&n)=EQUIPPED.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_token_occupancy.json")).expect("native module token occupancy")).get(token){
        if found.is_some_and(|old|old!=n){return Err(format!("token {token}: occupied count sources disagree"));}
        return Ok(n);
    }
    // Every authored Token/Trap root value, extracted from the same dumps by
    // scripts/gen_token_occupancy.py (replaces a partial hand-copied list).
    static AUTHORED:OnceLock<BTreeMap<String,i64>>=OnceLock::new();
    let Some(&count)=AUTHORED.get_or_init(||serde_json::from_str(crate::rule_data_str!("token_occupied_counts.json")).expect("authored token occupancy")).get(token) else {
        return found.ok_or_else(||format!("token {token}: _occupiedRemainingCharacterCnt source not installed"));
    };
    if found.is_some_and(|old|old!=count){return Err(format!("token {token}: occupied count sources disagree"));}
    Ok(count)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Wave54Remaining(crate::module_runtime_wave54_remaining::Token),
    Wave54Rosmon(crate::module_runtime_wave54_rosmon::Token),
    Wave54Shadow,
    WolfSteal { each:Fp, cap:Fp },
    WolfPen { fixed:Fp },
    /// [STUB bgsnow_t_2] Selected token DATA_ONLY board replaces its base board.
    TypewriterArmor { far:Fp, near:Fp, duration:Fp },
    Wave48C(crate::equipment_wave48_c::Token),
    Wave47(crate::equipment_wave47::Token),
    Wave46(crate::equipment_wave46::Token),
    /// [STUB EquipmentData] The ordinary battery/styler producer consumes this selected board.
    ExistingDeviceBoard,
    /// [STUB TokenOrHostTargetValidator] Timed invisibility and nearby host sharing.
    Hidden { duration:Fp, share:bool },
    /// [STUB DisableInvisible] Camera eight-neighbor reveal and movement slow.
    RevealSlow { speed:Fp },
    /// [STUB GlobalAuraAbility] Mechanical damage bonus; speed applies to tokens.
    Mechanical { scale:Fp, speed:Fp },
    /// Existing ordinary token data consumers; validated when a real token spawns.
    ExistingOtter { speed:Fp },
    ExistingRespawn { delta:Fp },
    /// The ordinary Role::Decoy controller owns drain, taunt and evasion.
    /// Spawn validates its bound data instead of installing duplicate effects.
    ExistingDecoy {
        prob: Fp,
        hp_loss: Fp,
        res: Fp,
    },
    Burst {
        threshold: Option<Fp>,
        value: Fp,
        stun: Fp,
    },
    HostRangeStats {
        def: Fp,
        speed: Fp,
    },
    RogueStats {
        hp: Fp,
        atk: Fp,
        heal: Fp,
    },
    Lifetime {
        seconds: Fp,
    },
    BlockedAtk {
        scale: Fp,
    },
    BlockedFragile {
        scale: Fp,
    },
    KillHostSp {
        sp: Fp,
    },
    SeaOperatorCount {
        count: u32,
        atk: Fp,
    },
}

impl Effect {
    pub fn inherited_by_token(&self) -> bool {
        if matches!(self,Self::Wave54Rosmon(_)){return true;}
        matches!(self, Self::Wave48C(_)|Self::Wave47(_)|Self::Wave46(_)|Self::Burst { .. } | Self::RogueStats { .. } | Self::Hidden{..} | Self::RevealSlow{..} | Self::Mechanical{..} | Self::ExistingRespawn{..})
    }
}

fn rendered(c: &Value) -> String {
    let raw = c["description"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| c["upgradeDescription"].as_str().filter(|s| !s.is_empty()))
        .or_else(|| c["additionalDescription"].as_str())
        .or_else(|| c["overrideDescripton"].as_str())
        .unwrap_or("");
    crate::skill::render(raw, &crate::skill::blackboard(&c["blackboard"])).0
}
fn number(s: &str) -> Option<f64> {
    s.chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<String>()
        .parse()
        .ok()
}
fn after(text: &str, marker: &str) -> Option<f64> {
    number(text.split_once(marker)?.1)
}
fn active<'a>(part: &'a Value, bundle: &str, sc: &SquadChar) -> Option<&'a Value> {
    crate::optalent::active_candidate(
        &part[bundle],
        sc.evolve_phase as i64,
        sc.level,
        sc.potential_rank,
    )
}
pub(crate) fn phase_text(phase: &Value, sc: &SquadChar) -> String {
    let mut texts = Vec::new();
    for part in phase["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["isToken"] == false)
    {
        for bundle in ["addOrOverrideTalentDataBundle", "overrideTraitDataBundle"] {
            if let Some(c) = active(part, bundle, sc) {
                texts.push(rendered(c));
            }
        }
    }
    texts.join("；")
}
fn phase_board(phase: &Value, sc: &SquadChar, keys: &[&str]) -> Option<BTreeMap<String, f64>> {
    phase["parts"]
        .as_array()?
        .iter()
        .filter(|p| p["isToken"] == false)
        .filter_map(|p| active(p, "addOrOverrideTalentDataBundle", sc))
        .map(|c| crate::skill::blackboard(&c["blackboard"]))
        .find(|b| keys.iter().all(|k| b.contains_key(*k)))
}
fn resource_has_node(part: &Value, wanted: &str) -> bool {
    static B: OnceLock<BTreeMap<String, Vec<Value>>> = OnceLock::new();
    static T: OnceLock<BTreeMap<String, Value>> = OnceLock::new();
    let b = B.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("equipment_bindings.json"))
            .expect("module bindings")
    });
    let t = T.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("equipment_templates.json"))
            .expect("module templates")
    });
    fn scan(v: &Value, wanted: &str, t: &BTreeMap<String, Value>, depth: u32) -> bool {
        if depth > 12 {
            return false;
        }
        match v {
            Value::Array(a) => a.iter().any(|v| scan(v, wanted, t, depth + 1)),
            Value::Object(m) => {
                m.get("$type").and_then(Value::as_str).is_some_and(|s| {
                    s.split(',')
                        .next()
                        .unwrap_or("")
                        .ends_with(&format!("+{wanted}"))
                }) || m
                    .get("templateKey")
                    .and_then(Value::as_str)
                    .and_then(|s| t.get(s))
                    .is_some_and(|v| scan(v, wanted, t, depth + 1))
                    || m.values().any(|v| scan(v, wanted, t, depth + 1))
            }
            _ => false,
        }
    }
    part["resKey"]
        .as_str()
        .and_then(|k| b.get(k))
        .is_some_and(|a| a.iter().any(|v| scan(v, wanted, t, 0)))
}

/// Owner DATA_ONLY candidates whose complete replacement text is this Host's
/// contract. Base candidates stay on their ordinary compiler.
pub fn owner_candidate(c: &Value, _game_tag: Option<&str>) -> Option<Result<Vec<Effect>, String>> {
    if c["$equipmentDataOnly"]==true||c["$equipmentResource"].is_string(){let prose=rendered(c);let prose=if prose.is_empty(){c["$equipmentPhaseText"].as_str().unwrap_or("")}else{&prose};if let Some(e)=crate::equipment_wave46::token(c,prose,false){return Some(Ok(e));}}
    let text = rendered(c);
    let bb = crate::skill::blackboard(&c["blackboard"]);
    // [STUB TokenOrHostTargetValidator] Base and equipped summon candidates
    // share these same token consumers; L1 must retain the native base clause.
    if text.starts_with("无人机在部署后的")&&text.contains("秒内处于隐匿状态（不会成为敌方远程单位的攻击目标）") {
        return Some(Ok(vec![Effect::Hidden{duration:Fp::from_data(after(&text,"部署后的")?),share:text.contains("周围四格则享受相同效果")}]));
    }
    if text.starts_with("可以使用5个移动摄影车。摄影车周围8格内敌人的隐匿效果失效") {
        let speed=if text.contains("且移动速度-"){-Fp::from_data(after(&text,"且移动速度-")?/100.0)}else{Fp::ZERO};
        return Some(Ok(vec![Effect::RevealSlow{speed}]));
    }
    if text.starts_with("可以使用5个发条羽兽召唤物。")&&text.ends_with("发条羽兽和衡沙对机械敌人伤害提升20%") {
        return Some(Ok(vec![Effect::Mechanical{scale:Fp::from_data(1.2),speed:Fp::ZERO}]));
    }
    if c["$equipmentDataOnly"] != true && !c["$equipmentResource"].is_string() {return None;}
    if text.starts_with("无人机在部署后的")&&text.contains("秒内处于隐匿状态")&&text.contains("周围四格则享受相同效果") {
        return Some(Ok(vec![Effect::Hidden{duration:Fp::from_data(after(&text,"部署后的")?),share:true}]));
    }
    if text.starts_with("可以使用5个发条羽兽")&&text.contains("对机械敌人伤害提升20%")&&bb.len()==3&&bb.get("cnt")==Some(&5.0)&&bb.get("damage_scale")==Some(&1.2){
        return Some(Ok(vec![Effect::Mechanical{scale:Fp::from_data(bb["damage_scale"]),speed:Fp::from_data(*bb.get("attack_speed")?)}]));
    }
    if text.starts_with("虚影的再部署时间-")&&bb.is_empty(){return Some(Ok(vec![Effect::ExistingRespawn{delta:-Fp::from_data(after(&text,"再部署时间-")?)}]));}
    if text.starts_with("Mon3tr在生命值首次低于")
        && text.contains("和被击倒后（不包括撤退）")
        && text.contains("周围8格")
        && text.contains("点真实伤害")
    {
        let threshold = after(&text, "首次低于")? * 0.01;
        let value = after(&text, "造成")?;
        let stun = after(&text, "晕眩")?;
        return Some(Ok(vec![Effect::Burst {
            threshold: Some(Fp::from_data(threshold)),
            value: Fp::from_data(value),
            stun: Fp::from_data(stun),
        }]));
    }
    if text.contains("攻击范围内存在")
        && text.contains("名及以上其他干员时")
        && text.contains("不受技能影响")
        && bb.len() == 2
    {
        let count = *bb.get("cnt")?;
        let atk = *bb.get("atk")?;
        if count >= 1.0 && count.fract() == 0.0 && atk >= 0.0 {
            return Some(Ok(vec![Effect::SeaOperatorCount {
                count: count as u32,
                atk: Fp::from_data(atk),
            }]));
        }
    }
    None
}

/// Called for the selected candidate before ordinary token component lowering.
/// None retains the existing explicit unsupported branch.
pub fn compile(
    part: &Value,
    c: &Value,
    phase: &Value,
    _owner: &Value,
    sc: &SquadChar,
    game_tag: Option<&str>,
) -> Option<Result<Vec<Effect>, String>> {
    if let Some(e)=crate::module_runtime_wave54_remaining::token_effect(part,c,phase,sc){return Some(Ok(e));}
    if let Some(e)=crate::module_runtime_wave54_rosmon::token_effect(part,c,game_tag){return Some(Ok(vec![e]));}
    if let Some(p)=crate::module_runtime_wave54_shadow::token_plan(part,c,phase,sc){return Some(p);}
    let token = part["isToken"] == true;
    if token {
        let b=crate::skill::blackboard(&c["blackboard"]);let prose=phase_text(phase,sc);
        if prose.contains("敌人被狼群阻挡时")&&b.values().all(|v|v.is_finite()) {
            if part["target"]=="TALENT_DATA_ONLY"&&b.len()==1&&b.contains_key("def_penetrate_fixed") {
                // [STUB WolfPen] The selected owner host supplies penetration
                // to both owner and wolf. Do not add the same operand twice.
                return Some(Ok(vec![Effect::WolfPen{fixed:Fp::from_data(b["def_penetrate_fixed"])}]));
            }
            if part["target"]=="TALENT"&&b.len()==2&&b.contains_key("vigil_def")&&b.contains_key("vigil_def_max") {
                return Some(Ok(vec![Effect::WolfSteal{each:Fp::from_data(b["vigil_def"]),cap:Fp::from_data(b["vigil_def_max"])}]));
            }
        }
    }
    if token && part["target"]=="TALENT_DATA_ONLY" {
        if let Some(effect)=crate::operator_mode_aura::typewriter_token(c){return Some(Ok(vec![effect]));}
    }
    if let Some(result)=crate::equipment_wave48_c::shared_death_token(part,c,phase,sc){return Some(result);}
    // DATA_ONLY device operands are consumed by small_a::DeviceAttack and
    // passive_tokens::Device, both binding the real equipment token data.
    if token&&part["target"]=="TALENT_DATA_ONLY"{
        let b=crate::skill::blackboard(&c["blackboard"]);let t=rendered(c);
        if (b.len()==3&&["cnt","atk","duration"].iter().all(|k|b.contains_key(*k))&&t.contains("仅对术师和辅助干员生效")&&t.contains("装备者攻击力+"))
            ||(b.len()==2&&b.contains_key("def")&&b.contains_key("duration")&&t.contains("使一名近战位上的单位防御力+")&&t.contains("2层")&&t.contains("防御加成不叠加")){return Some(Ok(vec![Effect::ExistingDeviceBoard]));}
    }

    let text = rendered(c);
    let prose = phase_text(phase, sc);
    if let Some(e)=crate::equipment_wave48_a::token(c,&prose,token,part["target"].as_str().unwrap_or("")){return Some(Ok(e));}
    if let Some(e)=crate::equipment_wave48_c::token(c,&prose,token,part["target"].as_str().unwrap_or("")){return Some(Ok(e));}
    if let Some(e)=crate::equipment_wave47::token(c,&prose,token,part["target"].as_str().unwrap_or("")){return Some(Ok(e));}
    if let Some(e)=crate::equipment_wave46::token(c,&prose,token){return Some(Ok(e));}
    let bb = crate::skill::blackboard(&c["blackboard"]);
    if token {
        if bb.contains_key("hidden_duration")&&bb.keys().all(|k|k=="hidden_duration")&&text.contains("部署后隐匿") {
            return Some(Ok(vec![Effect::Hidden{duration:Fp::from_data(bb["hidden_duration"]),share:prose.contains("周围四格则享受相同效果")}]));
        }
        if bb.contains_key("e_hidden_duration")&&bb.len()==1&&prose.contains("周围四格则享受相同效果"){
            return Some(Ok(vec![Effect::Hidden{duration:Fp::from_data(bb["e_hidden_duration"]),share:true}]));
        }
        if bb.contains_key("move_speed")&&bb.keys().all(|k|matches!(k.as_str(),"move_speed"|"max_deploy_count"|"max_deck_stack_cnt"))&&prose.contains("摄影车周围8格内敌人的隐匿效果失效且移动速度-"){
            return Some(Ok(vec![Effect::RevealSlow{speed:Fp::from_data(bb["move_speed"])}]));
        }
        if bb.contains_key("attack_speed")&&bb.keys().all(|k|matches!(k.as_str(),"attack_speed"|"max_deploy_count"))&&text.starts_with("使阻挡的敌人攻击速度-"){
            return Some(Ok(vec![Effect::ExistingOtter{speed:Fp::from_data(bb["attack_speed"])}]));
        }
        if bb.len()==1&&bb.contains_key("respawn_time")&&text.starts_with("再部署时间-"){
            return Some(Ok(vec![Effect::ExistingRespawn{delta:Fp::from_data(bb["respawn_time"])}]));
        }
        if bb.is_empty()&&text.starts_with("对机械敌人伤害提升20%，攻击速度+"){
            let board=phase_board(phase,sc,&["attack_speed","damage_scale"])?;
            return Some(Ok(vec![Effect::Mechanical{scale:Fp::from_data(board["damage_scale"]),speed:Fp::from_data(board["attack_speed"])}]));
        }
    }
    if token && part["target"] == "TALENT_DATA_ONLY" {
        if text.contains("拥有")
            && text.contains("法术抗性")
            && text.contains("物理闪避")
            && text.contains("更容易吸引敌人的攻击")
            && text.contains("同时每秒流失")
            && bb.len() == 3
            && bb.contains_key("max_deploy_count")
            && bb.contains_key("prob")
            && bb.contains_key("hp_ratio")
        {
            let res = after(&text, "拥有")?;
            return Some(Ok(vec![Effect::ExistingDecoy {
                prob: Fp::from_data(bb["prob"]),
                hp_loss: Fp::from_data(bb["hp_ratio"]),
                res: Fp::from_data(res),
            }]));
        }
        if text.starts_with("生命值首次低于")
            && text.contains("和被击倒后（不包括撤退）")
            && text.contains("周围8格")
            && bb.contains_key("value")
            && bb.contains_key("stun")
        {
            let ratio = after(&text, "首次低于")? * 0.01;
            return Some(Ok(vec![Effect::Burst {
                threshold: Some(Fp::from_data(ratio)),
                value: Fp::from_data(bb["value"]),
                stun: Fp::from_data(bb["stun"]),
            }]));
        }
        if text.contains("在凯尔希攻击范围内时攻击速度提高")
            && text.contains("防御力提高")
            && text.contains("不在凯尔希攻击范围内时防御力降至0")
        {
            let board = phase_board(phase, sc, &["def", "attack_speed"])?;
            return Some(Ok(vec![Effect::HostRangeStats {
                def: Fp::from_data(board["def"]),
                speed: Fp::from_data(board["attack_speed"]),
            }]));
        }
        if text
            == format!(
                "部署后持续{}秒",
                bb.get("duration")
                    .map(|v| format!("{v:.4}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_string())
                    .unwrap_or_default()
            )
            && bb.len() == 1
        {
            return Some(Ok(vec![Effect::Lifetime {
                seconds: Fp::from_data(bb["duration"]),
            }]));
        }
    }
    // [STUB HpRatioToggleChecker/BslimeTalent_1] Hidden threshold part and
    // the visible owner/death candidate share one per-token threshold latch.
    if token
        && part["target"] == "TALENT"
        && bb.len() == 3
        && bb.contains_key("hp_ratio")
        && bb.contains_key("value")
        && bb.contains_key("stun")
        && prose.contains("生命值首次低于")
        && resource_has_node(part, "CheckContainsBuff")
    {
        return Some(Ok(vec![Effect::Burst {
            threshold: Some(Fp::from_data(bb["hp_ratio"])),
            value: Fp::from_data(bb["value"]),
            stun: Fp::from_data(bb["stun"]),
        }]));
    }
    // [STUB GlobalAuraAbility/TokenOrHostTargetValidator] Mode is explicit;
    // the token's normal healing restrictions and outside-range DEF host stay.
    if prose.contains("集成战略")
        && prose.contains("不占用部署位")
        && prose.contains("生命上限和攻击力+")
    {
        let relevant =
            token && part["target"] == "TALENT_DATA_ONLY" && text.contains("不占用部署位")
                || !token
                    && part["target"] == "TALENT"
                    && bb.contains_key("max_hp")
                    && bb.contains_key("atk");
        if relevant {
            let Some(mode) = game_tag else {
                return Some(Err("token integrated-strategy context missing".into()));
            };
            if mode != "roguelike" {
                return Some(Ok(vec![]));
            }
            let board = phase_board(phase, sc, &["max_hp", "atk"])?;
            return Some(Ok(vec![Effect::RogueStats {
                hp: Fp::from_data(board["max_hp"]),
                atk: Fp::from_data(board["atk"]),
                heal: Fp::from_data(board.get("heal_scale").copied().unwrap_or(1.0)),
            }]));
        }
    }
    if token
        && part["target"] == "TRAIT"
        && bb.len() == 1
        && bb.contains_key("atk_scale")
        && prose.contains("攻击被阻挡的敌人")
    {
        return Some(Ok(vec![Effect::BlockedAtk {
            scale: Fp::from_data(bb["atk_scale"]),
        }]));
    }
    if part["target"] == "TRAIT"
        && bb.len() == 1
        && bb.contains_key("damage_scale")
        && prose.contains("自身及自身召唤物阻挡的敌人")
        && prose.contains("脆弱")
    {
        return Some(Ok(vec![Effect::BlockedFragile {
            scale: Fp::from_data(bb["damage_scale"]),
        }]));
    }
    if token
        && part["target"] == "TALENT"
        && bb.len() == 1
        && bb.contains_key("sp")
        && prose.contains("击倒敌人时获得")
        && resource_has_node(part, "CreateBuffToHost")
    {
        return Some(Ok(vec![Effect::KillHostSp {
            sp: Fp::from_data(bb["sp"]),
        }]));
    }
    if token
        && part["target"] == "TALENT"
        && bb.is_empty()
        && prose.contains("名及以上其他干员时")
        && prose.contains("不受技能影响")
        && resource_has_node(part, "CreateBuffToHost")
    {
        let board = phase_board(phase, sc, &["cnt", "atk"])?;
        return Some(Ok(vec![Effect::SeaOperatorCount {
            count: board["cnt"] as u32,
            atk: Fp::from_data(board["atk"]),
        }]));
    }
    None
}
