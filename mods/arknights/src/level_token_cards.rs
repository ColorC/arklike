//! Level-provided Deck.TokenCard data, sharing Character construction and Locate.
//! PC rule-spec: ConvertToBattlePlayerData b09410, TokenCard.Init 71c9b0,
//! Card.Draw 6eb980, TokenCard.rawCost 71e470, BuildCondition b2ecd0.
use crate::data::{GameData, Level, OperatorTemplate, PredefinedInst, Tile};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Plan {
    pub initial: i64,
    pub policy: Option<i64>,
    pub infinity: Option<bool>,
    pub max_deploy: Option<i64>,
    pub max_deck_stack:Option<i64>,
    pub recharge_only_once:Option<bool>,
    pub occupied: Option<i64>,
    pub condition: Value,
    pub profile: Option<crate::predefined::Profile>,
    pub refusal: Option<String>,
    pub hidden: bool,
    pub ignore_routes: Option<bool>,
}

#[derive(Clone,Copy)]
struct CardFacts {initial:i64,policy:i64,infinity:bool,max_deploy:i64,max_stack:i64,recharge_once:bool}
/// Card.Init/TokenCard.Init do not depend on an admitted field-unit attack
/// Host. Read the original deck input and attributes before compiling it.
fn card_facts(data:&GameData,card:&Value)->Result<CardFacts,String>{
    let key=card["inst"]["characterKey"].as_str().ok_or("tokenCards characterKey missing")?;
    let fields=root_fields(key).ok_or_else(||format!("{key}: token root fields missing"))?;
    let n=|k:&str|fields[k].as_i64().ok_or_else(||format!("{key}: token field {k} missing"));
    let policy=n("_cardPolicy")?;
    if !(0..=2).contains(&policy){return Err(format!("{key}: TokenCard policy {policy} not installed"));}
    let initial=card["initialCnt"].as_i64().filter(|&n|n>=0).ok_or("token initialCnt missing/negative")?;
    let infinity=n("_isInfinity")?!=0;
    // Native71c9b0 takes the explicit infinite branch without reading count
    // attributes. This is the source's one, not a missing-data default.
    let (max_deploy,max_stack)=if infinity{(1,1)}else{
        let inst=&card["inst"];
        let phase=inst["phase"].as_u64().ok_or("token phase missing")? as usize;
        let level=inst["level"].as_i64().ok_or("token level missing")?;
        let attrs=crate::attributes_data::basic(&data.character_table[key],phase,level,0)?;
        let deploy=attrs.get("maxDeployCount").ok_or("token maxDeployCount missing")? as i64;
        let stack=attrs.get("maxDeckStackCnt").ok_or("token maxDeckStackCnt missing")? as i64;
        (deploy.max(initial),stack.max(deploy).max(initial))
    };
    Ok(CardFacts{initial,policy,infinity,max_deploy,max_stack,recharge_once:n("_rechargeOnlyOnce")?!=0})
}

impl Plan {
    pub fn permits(&self, tile: &Tile) -> bool {
        if self.refusal.is_some() {
            return false;
        }
        let c = &self.condition;
        let mask = if c["checkManuallyBuildableType"].as_i64() == Some(1) {
            c["manuallyBuildableType"].as_i64().unwrap()
        } else {
            c["buildableType"].as_i64().unwrap()
        };
        let advanced = c["advancedBuildableMask"].as_i64().unwrap() as u32;
        crate::level_globals::player_side_belongs(0, tile.player_side_mask as u8)
            && tile.buildable & mask != 0
            && advanced & tile.advanced_buildable_mask as u32 == tile.advanced_buildable_mask as u32
            && c["tileKey"]
                .as_str()
                .is_none_or(|k| k.is_empty() || k == tile.key)
    }
}

impl<S: crate::event::Sink> crate::battle::Battle<S> {
    pub(crate) fn token_card_buildable(&self,ti:usize,cell:crate::data::Cell)->Result<bool,String> {
        if !self.check_native_card_placement(ti,cell,crate::snapshot::Direction::Right,true)? {return Ok(false);}
        self.token_card_routes_buildable(ti,cell)
    }
    pub(crate) fn token_card_routes_buildable(
        &self,
        ti: usize,
        cell: crate::data::Cell,
    ) -> Result<bool, String> {
        let Some(p) = &self.ops[ti].level_token_card else {
            return Ok(true);
        };
        if let Some(why) = &p.refusal {
            return Err(why.clone());
        }
        self.level.tile(cell).ok_or("token tile outside map")?;
        let Some(options) = &p
            .profile
            .as_ref()
            .ok_or("token profile missing")?
            .tile_options
        else {
            return Ok(true);
        };
        let mut candidate = self.level.clone();
        let idx = (cell.row * candidate.width + cell.col) as usize;
        options.apply(&mut candidate.tiles[idx])?;
        if p.ignore_routes == Some(true) {
            return Ok(true);
        }
        if !candidate.extra_routes.is_null()
            && candidate
                .extra_routes
                .as_array()
                .is_none_or(|a| !a.is_empty())
        {
            return Err("token placement extra route reachability Host pending".into());
        }
        for (i, route) in candidate.routes.iter().enumerate() {
            // Check the engine's constructed Route objects, not unused table
            // placeholders (e.g. a no-motion route with no wave consumer).
            if self.plans.get(i).is_some_and(Option::is_some) {
                if let Some(route) = route {
                    if !crate::route::token_route_reachable(&candidate, route)? {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }

    /// Shared Tile.LocateCharacter option receipt and Map.UpdateRoutes path.
    pub(crate) fn locate_token_card(
        &mut self,
        uid: crate::world::Uid,
        profile: &crate::predefined::Profile,
    ) -> Result<(), String> {
        let cell = self.world.op[uid as usize]
            .as_ref()
            .ok_or("token OperatorComp missing")?
            .tile;
        let idx = (cell.row * self.level.width + cell.col) as usize;
        if let Some(options) = &profile.tile_options {
            let before = crate::tile_options::current(&self.level.tiles[idx])?;
            options.apply(&mut self.level.tiles[idx])?;
            self.pass_ground[idx] = self.level.tiles[idx].walkable();
            self.update_native_passability(idx)?;
            let written = crate::tile_options::current(&self.level.tiles[idx])?;
            self.predefined_tile_receipts.insert(
                uid,
                crate::predefined::TileReceipt {
                    index: idx,
                    before,
                    written,
                    rewrite_height_type: options.height.is_some(),
                },
            );
            if written != before {
                self.refresh_casting_tile_routes()?;
            }
        }
        if let Some(r) = profile.init_hp_ratio {
            self.world.hp[uid as usize] = self.world.stats[uid as usize].max_hp.mul(r);
        }
        Ok(())
    }
}

/// Old snapshots may contain one squad row per token count. Level declarations
/// are authoritative and converted once, including interactive empty-squad input.
pub(crate) fn normalize_snapshot(
    snap: &crate::snapshot::Snapshot,
    level: &Level,
) -> Result<crate::snapshot::Snapshot, String> {
    let mut out = snap.clone();
    for card in &level.token_card_data {
        let key = card["inst"]["characterKey"]
            .as_str()
            .ok_or("tokenCards characterKey missing")?;
        out.squad.retain(|sc| sc.char_id != key);
        out.squad.push(serde_json::from_value(serde_json::json!({
            "charId":key,"evolvePhase":card["inst"]["phase"],"level":card["inst"]["level"],
            "mainSkillLvl":card["mainSkillLvl"].as_i64().unwrap_or(1),"skillIndex":card["skillIndex"].as_i64().unwrap_or(0).max(0),
            "potentialRank":card["inst"]["potentialRank"].as_i64().unwrap_or(0),
            "favorPoint":card["inst"]["favorPoint"].as_i64().unwrap_or(0)
        })).map_err(|e|format!("{key}: token inst conversion {e}"))?);
    }
    Ok(out)
}

pub(crate) fn prepare(
    data: &GameData,
    level: &Level,
    ops: &mut Vec<OperatorTemplate>,
) -> Result<(), String> {
    for card in &level.token_card_data {
        let key = card["inst"]["characterKey"]
            .as_str()
            .ok_or("tokenCards characterKey missing")?;
        let t = match compile(data, level, card) {
            Ok(t) => t,
            Err(why) => {
                // Publish the real hand data with a per-card dependency error.
                // Unused unavailable cards do not execute partial components.
                let sc = crate::snapshot::SquadChar {
                    char_id: key.into(),
                    evolve_phase: card["inst"]["phase"].as_u64().unwrap_or(0) as usize,
                    level: card["inst"]["level"].as_i64().unwrap_or(1),
                    main_skill_lvl: card["mainSkillLvl"].as_u64().unwrap_or(1) as usize,
                    skill_index: card["skillIndex"].as_u64().unwrap_or(0) as usize,
                    potential_rank: card["inst"]["potentialRank"].as_i64().unwrap_or(0),
                    favor_point: card["inst"]["favorPoint"].as_i64().unwrap_or(0),
                    current_equip: None,
                    battle_attributes: None,
                };
                let mut t = data.operator(&sc)?;
                t.comp_talents.clear();
                t.cond_parts.clear();
                t.refusals.clear();
                t.skill = None;
                t.skill_switch = None;
                let fields = root_fields(key);
                let number = |name: &str| fields.and_then(|f| f[name].as_i64());
                let (facts,refusal)=match card_facts(data,card){
                    Ok(facts)=>(Some(facts),format!("{key}: {why}")),
                    Err(card_why)=>(None,format!("{key}: {why}; Card Init dependency: {card_why}")),
                };
                t.level_token_card = Some(Plan {
                    initial: card["initialCnt"]
                        .as_i64()
                        .ok_or("token initialCnt missing")?,
                    policy: facts.map(|v|v.policy).or_else(||number("_cardPolicy")),
                    infinity: facts.map(|v|v.infinity).or_else(||number("_isInfinity").map(|n|n!=0)),
                    max_deploy: facts.map(|v|v.max_deploy),
                    max_deck_stack:facts.map(|v|v.max_stack),
                    recharge_only_once:facts.map(|v|v.recharge_once).or_else(||number("_rechargeOnlyOnce").map(|n|n!=0)),
                    occupied: number("_occupiedRemainingCharacterCnt"),
                    ignore_routes: number("_ignoreBlockAnyRoutes").map(|n|n!=0),
                    condition: fields.map(|f|f["_buildCondition"].clone()).unwrap_or(Value::Null),
                    profile: None,
                    refusal: Some(refusal),
                    hidden: card["hidden"].as_bool().unwrap_or(false),
                });
                t
            }
        };
        ops.retain(|t| t.char_id != key);
        ops.push(t);
    }
    Ok(())
}

/// Authored Character/Token root, also retained on unavailable hand entries.
pub(crate) fn root_fields(key: &str) -> Option<&'static Value> {
    crate::predefined_assets::entity(key)?["components"].as_array()?.iter()
        .find(|c|c["kind"]=="unit").map(|c|&c["fields"])
}

fn compile(data: &GameData, level: &Level, card: &Value) -> Result<OperatorTemplate, String> {
    let key = card["inst"]["characterKey"]
        .as_str()
        .ok_or("tokenCards characterKey missing")?;
    let raw = crate::predefined_assets::entity(key)
        .ok_or_else(|| format!("{key}: token card prefab missing"))?;
    let f = root_fields(key).ok_or("token root fields missing")?;
    let facts=card_facts(data,card)?;
    let n = |k: &str| {
        f[k].as_i64()
            .ok_or_else(|| format!("{key}: token field {k} missing"))
    };
    let condition = f["_buildCondition"].clone();
    for k in [
        "buildableType",
        "advancedBuildableMask",
        "checkManuallyBuildableType",
        "manuallyBuildableType",
    ] {
        if condition[k].as_i64().is_none() {
            return Err(format!("{key}: BuildCondition.{k} missing"));
        }
    }
    for k in [
        "isTryingOverlapCharacater",
        "limitByHostAttackRange",
        "limitByHostAbilityRange",
        "canNotBuildInHostAttackRange",
        "_checkUpdateBuildable",
    ] {
        if condition[k].as_i64().unwrap_or(0) != 0 {
            return Err(format!("{key}: BuildCondition.{k} Host pending"));
        }
    }
    if condition["extraLocateRange"]
        .as_str()
        .is_some_and(|s| !s.is_empty())
        || condition["extraBuildConditionArray"]["SerializedState"]
            .as_str()
            .is_some_and(|s| s != "null" && s != "[]")
    {
        return Err(format!("{key}: extra BuildCondition Host pending"));
    }
    let inst = &card["inst"];
    let p = PredefinedInst {
        key: key.into(),
        alias: card["alias"].as_str().unwrap_or(key).into(),
        hidden: false,
        raw: card.clone(),
        cell: crate::data::Cell { row: 0, col: 0 },
        direction: 0,
        level: inst["level"].as_i64().ok_or("token level missing")?,
        phase: inst["phase"].as_u64().ok_or("token phase missing")? as usize,
        potential_rank: inst["potentialRank"].as_i64().unwrap_or(0),
        skill_index: card["skillIndex"].as_i64().unwrap_or(0),
        main_skill_lvl: card["mainSkillLvl"].as_i64().unwrap_or(1),
        token: true,
        executed: false,
        creation_refusal: None,
    };
    let mut t = crate::predefined::source_template(
        data,
        &p,
        raw,
        &level.character_runes,
        level.rune_map_data.as_ref(),
    )?;
    let profile = crate::predefined::profile_of(raw, level, &p)?;
    // BuildAta9d3a0 copies the Character's virtual get_sideType into the
    // BuildParam. Deck playerSide0 does not force this unit to side ALLY.
    if !matches!(n("_occupiedRemainingCharacterCnt")?, 0 | 1) {
        return Err("TokenCard occupied count >1 Host pending".into());
    }
    // Card.OnFetchDataFromPrefab copies Character.originBuildCondition.
    // BattleCharacterData.buildCondition (default ALL in the probe dump)
    // is not the card's m_originBuildableCondition.
    t.level_token_card = Some(Plan {
        initial:facts.initial,
        policy: Some(facts.policy),
        infinity: Some(facts.infinity),
        max_deploy: Some(facts.max_deploy),
        max_deck_stack:Some(facts.max_stack),
        recharge_only_once:Some(facts.recharge_once),
        occupied: Some(n("_occupiedRemainingCharacterCnt")?),
        ignore_routes: Some(n("_ignoreBlockAnyRoutes")? != 0),
        condition,
        profile: Some(profile),
        refusal: None,
        hidden: card["hidden"].as_bool().unwrap_or(false),
    });
    Ok(t)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::battle::{Battle, BattleOpts};
    use crate::event::NullSink;
    use crate::snapshot::Snapshot;
    use serde_json::json;
    fn snapshot() -> Snapshot {
        serde_json::from_value(
            json!({"schema":crate::snapshot::SCHEMA,"stageId":"sub_02-03",
            "levelId":"Obt/Main/level_sub_02-03","difficulty":"NORMAL","squad":[],
            "roguelikeInput":{"hp":3,"maxHp":3,"meta":{"seed":1}},"maxTicks":36000}),
        )
        .unwrap()
    }
    #[test]
    fn unavailable_unit_host_keeps_real_card_header_and_attempt_reports_original_refusal(){
        let d=crate::c10e_tests::data().expect("game data required");
        let assets=crate::predefined_assets::level_cards();
        let sample=&assets["card_samples"]["trap_019_electric"];
        let relative=sample["level"].as_str().unwrap();
        let mut snap=snapshot();snap.level_id=relative.strip_prefix("levels/").unwrap().strip_suffix(".json").unwrap().into();
        let mut b=Battle::new(d,&snap,NullSink,false).expect("unused unavailable field-unit Host must not fail deck data construction");
        let ti=b.ops.iter().position(|t|t.char_id=="trap_019_electric").unwrap();
        let plan=b.ops[ti].level_token_card.as_ref().unwrap();
        let original=plan.refusal.clone().expect("original unit Host refusal retained");
        assert!(original.contains("predefined ranged trigger body missing"));
        assert!(plan.max_deploy.is_some());assert!(plan.max_deck_stack.is_some());
        assert_eq!(b.cards[ti].remaining,Some(plan.initial));
        let epoch=b.node_refusal_epoch;b.native_card_respawn_tick();assert_eq!(b.node_refusal_epoch,epoch);
        let why=b.check_squad_deploy(&crate::snapshot::DeployOrder{tick:0,char_id:"trap_019_electric".into(),row:0,col:0,direction:crate::snapshot::Direction::Right}).unwrap_err();
        assert_eq!(why.0,original);assert_eq!(why.2,Some(crate::backend::Mech::DeployTile));
    }
    #[test]
    fn level_card_source_and_compilation_census() {
        let d = crate::c10e_tests::data().expect("game data required");
        let assets=crate::predefined_assets::level_cards();
        assert!(assets["missing"].as_object().unwrap().is_empty());
        let mut results=serde_json::Map::new();
        for (key,sample) in assets["card_samples"].as_object().unwrap() {
            assert!(root_fields(key).is_some(),"{key}: source root absent");
            let relative=sample["level"].as_str().unwrap();
            let raw:Value=serde_json::from_str(&std::fs::read_to_string(d.root.join(relative)).unwrap()).unwrap();
            let id=relative.strip_prefix("levels/").unwrap().strip_suffix(".json").unwrap();
            let mut snap=snapshot();snap.level_id=id.into();
            let status=match Level::load(d,&snap) {
                Err(e)=>format!("level Host: {e}"),
                Ok(level)=>match compile(d,&level,&raw[sample["field"].as_str().unwrap()]["tokenCards"][sample["index"].as_u64().unwrap() as usize]) {
                    Ok(_)=>"compiled".into(), Err(e)=>e
                }
            };
            results.insert(key.clone(),json!(status));
        }
        println!("TOKEN_CARD_CENSUS={}",Value::Object(results));
    }

    #[test]
    fn live_and_script_token_deployment_share_gates_and_event_bytes() {
        let d = crate::c10e_tests::data().expect("game data required");
        let snap = snapshot();
        let mut live = crate::session::Session::new(d, &snap, &json!({"events":"core"})).unwrap();
        let before = live.state();
        let card = before["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["card"] == "trap_001_crate")
            .unwrap();
        assert_eq!(
            (card["kind"].clone(), card["remaining"].clone()),
            (json!("token"), json!(6))
        );
        assert!(live.legal_tiles("trap_001_crate")["tiles"]
            .as_array()
            .unwrap()
            .contains(&json!([7, 4])));
        live.push_op(crate::session::Operation::Deploy {
            card: "trap_001_crate".into(),
            col: 7,
            row: 4,
            dir: "right".into(),
        });
        live.step(1).unwrap();
        let after = live.state();
        let card = after["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["card"] == "trap_001_crate")
            .unwrap();
        assert_eq!(card["remaining"], json!(5));
        assert!(card["cooldown"].as_u64().unwrap() > 0);
        assert_eq!(live.battle.deployed, 0);
        let mut recorded = snap;
        recorded.deploy_script.push(crate::snapshot::DeployOrder {
            tick: 0,
            char_id: "trap_001_crate".into(),
            row: 4,
            col: 7,
            direction: crate::snapshot::Direction::Right,
        });
        let mut replay =
            crate::session::Session::new(d, &recorded, &json!({"events":"core"})).unwrap();
        replay.step(1).unwrap();
        assert_eq!(live.summary(), replay.summary());
    }

    #[test]
    fn converted_token_card_runes_run_once() {
        let d = crate::c10e_tests::data().expect("game data required");
        // Authored RO6 C-2 rune says crate deployment cost +5 (5 -> 10).
        let snap = crate::c10e_tests::snap(
            "rogue_6",
            "ro6_c_2",
            &json!("Obt/Roguelike/RO6/level_rogue6_c-2"),
        );
        let b = Battle::new_with(d, &snap, NullSink, false, BattleOpts::default()).unwrap();
        let card = b
            .ops
            .iter()
            .find(|t| t.char_id == "trap_001_crate")
            .unwrap();
        assert!(card.level_token_card.as_ref().unwrap().refusal.is_none());
        assert_eq!(
            card.cost, 10,
            "Token conversion and squad preprocessing must not both apply +5"
        );
    }

    #[test]
    fn level_cards_are_counted_once_and_deploy_through_character_entry() {
        let d = crate::c10e_tests::data().expect("game data required");
        let snap = snapshot();
        let mut b = Battle::new_with(d, &snap, NullSink, false, BattleOpts::default()).unwrap();
        let ti = b
            .ops
            .iter()
            .position(|t| t.level_token_card.is_some())
            .unwrap();
        let p = b.ops[ti].level_token_card.as_ref().unwrap();
        assert_eq!((p.initial, p.max_deploy, p.occupied), (6, Some(6), Some(0)));
        assert_eq!(b.cards[ti].remaining, Some(6));
        let cell = crate::data::Cell { row: 4, col: 7 };
        assert!(
            b.token_card_buildable(ti, cell).unwrap(),
            "condition {:?}; tile {:?}",
            p.condition,
            b.level.tile(cell)
        );
        let original = crate::tile_options::current(b.level.tile(cell).unwrap()).unwrap();
        b.cost = 50;
        let uid = b.deploy_squad_unit(ti, cell, crate::snapshot::Direction::Right, 5);
        assert_eq!(b.cards[ti].remaining, Some(5));
        assert_eq!(b.card_cost(ti), 5);
        assert_eq!(b.deployed, 0);
        assert_eq!(
            b.world.unit_meta[uid as usize].native_kind,
            "MapDependentTrap"
        );
        assert!(b.world.attack[uid as usize].is_none());
        assert!(b.world.native_facing[uid as usize].fixed_rotation);
        assert!(
            b.level
                .tile(cell)
                .unwrap()
                .native_options
                .unwrap()
                .obstacle_like
        );
        assert!(b
            .buffs
            .insts
            .iter()
            .enumerate()
            .any(|(id, i)| i.owner == uid && b.buffs.spec_of(id as u32).key == "trap_crate_log"));
        b.world.unit_meta[uid as usize].filter_tags.push("native_fixture_tag".into());
        assert!(b.run_op(&crate::systems::nodes::Ctx{target:Some(uid),..Default::default()},
            &crate::nodes::Op::CheckFilterTag{at:crate::nodes::Role::Target,tag:"native_fixture_tag".into()}));
        assert!(b.withdraw_node(uid,false,false,true));
        assert_eq!(
            crate::tile_options::current(b.level.tile(cell).unwrap()).unwrap(),
            original
        );
        assert_eq!(b.cards[ti].remaining, Some(5));
        assert_eq!(b.cards[ti].spawned, 0);
        assert_eq!(b.cards[ti].ready_frame, 151);
        // Accept older evidence snapshots that expanded a token stack in squad.
        let mut legacy = snap;
        for _ in 0..6 {
            legacy.squad.push(
                serde_json::from_value(
                    json!({"charId":"trap_001_crate","level":1,"evolvePhase":0}),
                )
                .unwrap(),
            );
        }
        let b = Battle::new_with(d, &legacy, NullSink, false, BattleOpts::default()).unwrap();
        assert_eq!(
            b.ops[..b.n_squad]
                .iter()
                .filter(|t| t.char_id == "trap_001_crate")
                .count(),
            1
        );
    }
}
