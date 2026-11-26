//! [STUB LInsertTokenInst/MRandomInsertTokenCard] Real predefined templates.
use crate::{
    data::{Cell, Level, PredefinedInst},
    relic::{self, TokenCard},
    rng::LegacyRandom,
    snapshot::Snapshot,
};
pub fn prepare(
    level: &mut Level,
    snap: &Snapshot,
    rng: &mut LegacyRandom,
) -> Result<Vec<TokenCard>, String> {
    let ri = &snap.roguelike_input;
    let (rows, _) = relic::rows(&ri.relic_buffs, &ri.outer_buffs, &ri.extra_buffs);
    let mut cards = Vec::new();
    for row in rows {
        if !matches!(
            row.key.as_str(),
            "level_insert_token_inst" | "misc_random_insert_token_card"
        ) {
            continue;
        }
        if !crate::relic_global_remaining_conditions::matches(&row, ri)? {
            continue;
        }
        let choices: Vec<_> = row
            .bb
            .text("token_key")
            .ok_or("token_key required")?
            .split('|')
            .collect();
        let hidden = row.key == "misc_random_insert_token_card";
        let key = if hidden {
            choices[(rng.next_f64() * choices.len() as f64) as usize]
        } else {
            choices[0]
        };
        // Text does not choose a location: use the first available buildable tile,
        // excluding scripted operator cells and already declared field devices.
        let cell = level
            .tiles
            .iter()
            .enumerate()
            .find(|(i, t)| {
                t.buildable > 0
                    && !level
                        .predefined
                        .iter()
                        .any(|p| !p.hidden && p.cell.row * level.width + p.cell.col == *i as i32)
                    && !snap.initialization_deploy_script.as_ref().unwrap_or(&snap.deploy_script)
                        .iter()
                        .any(|o| o.row * level.width + o.col == *i as i32)
            })
            .map(|(i, _)| Cell {
                row: i as i32 / level.width,
                col: i as i32 % level.width,
            })
            .ok_or("inserted device has no available tile")?;
        let lv = row.bb.num("level").unwrap_or(1.) as i64;
        let skill = row.bb.num("skill").unwrap_or(0.) as i64;
        level.predefined.push(PredefinedInst {
            alias: if hidden {
                "remaining_card"
            } else {
                "remaining_device"
            }
            .into(),
            hidden,
            raw: serde_json::Value::Null,
            key: key.into(),
            cell,
            direction: 1,
            level: lv,
            phase: 0,
            potential_rank: 0,
            skill_index: skill,
            main_skill_lvl: 1,
            token: true,
            executed: false,
            creation_refusal: None,
        });
        if hidden {
            cards.push(TokenCard {
                key: Some(key.into()),
                level: Some(lv),
                skill: Some(skill),
                cnt: row.bb.num("count").unwrap_or(1.) as i64,
            });
        }
    }
    Ok(cards)
}
