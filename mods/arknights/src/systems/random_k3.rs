//! K3 (`2`): random spawn groups and packs as the native
//! preprocessor does them before the scheduler starts.
//!
//! `RoguelikeGameMode.GetSchedulerPreprocessor` ->
//! `RoguelikeBattleTopicHolder.GetSchedulerPreprocessor`: topic
//! `rogue_1` gets `RoguelikeSchedulerPreprocessor`, `rogue_2`.. `rogue_6`
//! (Sami is `rogue_3`) get `Roguelike2SchedulerPreprocessor`, whose
//! `DoPreprocess` is (read in K3):
//!
//! 1. Collect: for every wave / fragment / action in order, an action of
//!    type SPAWN (0), ACTIVATE_PREDEFINED (6) or type 13 (mask 0x2041) with
//!    a non-empty `randomSpawnGroupKey` becomes a `RandomActionPtr {
//!    (wave, fragment, groupKey), packKey, actionIndex, weight (float),
//!    isEmpty = IsNullOrEmpty(key), order = running counter }`, appended to
//!    `m_randomActionGroups[(wave, fragment, groupKey)]` (a `Dictionary`:
//!    enumeration = insertion order). `hiddenGroup` is not looked at:
//!    a hidden member takes part in the draw.
//! 2. Draw: per group in dictionary order, `chosen = UniformWithWeight(
//!    RoguelikeGameMode.s_randomRogueScheduler, list)`; when `chosen` is not
//!    null and not `isEmpty` it is taken out of the list; every pointer left
//!    in the list (the losers, and a chosen empty member) goes to
//!    `actionsToDelete`.
//! 3. Delete: waves from the last, fragments from the last; the fragment's
//!    `actions` array is copied to a `List`, the queued pointers of that
//!    fragment are popped and `RemoveAt(actionIndex)`-ed, the non-empty
//!    `packKey` of each one goes to a set cleared per fragment, then every
//!    remaining action (from the end) whose `randomSpawnGroupPackKey` is in
//!    the set is removed too; the array is written back when its length
//!    changed. Removed actions are gone: `_DealFragment` never queues them
//!    (no item, no wait, no frame).
//!
//! RNG: `s_randomRogueScheduler` is a static `System.Random` of its own --
//! the battle stream is not drawn from. K4 read it: `RoguelikeGameMode.Init`
//!  sets it to `RandomFactory.Create(m_input.meta.seed, DEFAULT)`
//! (+0x9c of RoguelikeInput = meta.seed; DEFAULT ->
//! `LegacyRandom(seed)`, the `.cctor` seed is replaced)
//! every battle, and the draw is `RandomExtensions.UniformWithWeight`
//! (`LegacyRandom::pick_weighted_native`). With `1` on the
//! draw is reproduced from the seed (device-checked, m1-calib-k4-report.md)
//! carry the device picks (`randomGroupPicks`, `m1_calib.py convert`); a
//! group with a pick takes it and draws nothing, the rest `pick_weighted`.
//!
//! `RoguelikeSchedulerPreprocessor.DoPreprocess` (`rogue_1`) is
//! the same collect / draw / delete without the pack pass (`packs` false).
//!
//! Not modelled (假设： not taken): the retain branch (mimic enemies,
//! gold traps, rogue2 box) that runs only when the preprocessor's retain
//! counters are >= 0, and `_ProcessActionSingleCountViaInputResults`.

use crate::rng::LegacyRngExt;
use crate::data::Level;
use crate::rng::LegacyRandom;
use crate::snapshot::RandomGroupPick;

struct Ptr {
    action: usize,
    weight: i64,
    is_empty: bool,
    pack: Option<String>,
}

/// Per (wave, fragment, action): whether the action survives the
/// preprocessor. Notes: one line per group, `w<wave> f<frag> <group> ->
/// a<action> (<source>)`.
///
/// K4 (`1`, `native_draw`): the stream is the native one
/// (`LegacyRandom(meta.seed)`, `pick_weighted_native`), so the snapshot
/// picks are not taken; a pick that differs from the draw is noted.
pub fn preprocess(level: &Level, picks: &[RandomGroupPick], stream_seed: i32, packs_on: bool, native_draw: bool) -> (Vec<Vec<Vec<bool>>>, Vec<String>) {
    preprocess_retain(level, picks, stream_seed, packs_on, native_draw, None)
}

/// K4 `RoguelikeSchedulerPreprocessor.get_mimicTrapGroups` members:
/// `RoguelikeBattleUtil.CheckIsGoldTrap` keys 假设：
///. C18 read it:
/// CheckIsGoldTrap is the topic's `goldChestTrapId` (trap_051_vultres);
/// these three are the `CheckIsRogue2GoldTrap` box traps
pub const GOLD_TRAPS: [&str; 3] = ["trap_108_smbox", "trap_109_smrbox", "trap_110_smbbox"];

/// C18: the topic keys of the retain branch (`data/roguelike_retain.json`,
/// `tools/extract_roguelike_retain.py`, roguelike_topic_table gameConst).
#[derive(serde::Deserialize)]
pub struct RetainKeys {
    pub mimic_enemy_ids: Vec<String>,
    pub gold_chest_trap_id: Option<String>,
    pub box_trap_ids: Vec<String>,
}

pub fn retain_keys(topic: &str) -> Option<&'static RetainKeys> {
    #[derive(serde::Deserialize)]
    struct F {
        topics: std::collections::BTreeMap<String, RetainKeys>,
    }
    static D: std::sync::OnceLock<F> = std::sync::OnceLock::new();
    D.get_or_init(|| serde_json::from_str(crate::rule_data_str!("roguelike_retain.json")).expect("roguelike_retain.json")).topics.get(topic)
}

/// C18 (`1`, with `native_draw` and the retain data): the
/// retain branch of `DoPreprocess` as read (C18):
///
/// 1. Collect (as `preprocess`); besides, a SPAWN member whose key
///    `CheckIsMimicEnemy` (topic `mimicEnemyIds`) adds its
///    weight to `mimicEnemyGroups[group]`, an ACTIVATE_PREDEFINED member
///    whose token key `CheckIsGoldTrap` (== topic
///    `goldChestTrapId`, trap_051_vultres) to `mimicTrapGroups[group]`, and
///    one that `CheckIsRogue2GoldTrap` (topic `normBoxTrapId` /
///    `rareBoxTrapId` / `badBoxTrapId` / `toolBoxTrapId`; only rogue_6 sets
///    the tool box) to the box groups (+0x58). Dictionaries: insertion order = the group's first
///    such member.
/// 2. With the retain counters `mimicEnemyCnt` / `goldTrapCnt` >= 0 (the
///    `Roguelike2SchedulerPreprocessor` ctor copies
///    RoguelikeInput+0x48 = meta.chestCnt / goldTrapCnt and +0x78 =
///    meta.boxInfo; RoguelikeInput embeds BattleRoguelikeMeta at +0x38):
///    `mimicEnemyCnt` times a `UniformWithWeight` over mimicEnemyGroups (the
///    group leaves the dictionary, joins the selected list), the same for
///    `goldTrapCnt` over mimicTrapGroups.
/// 3. `hasRogue2Box`: per boxInfo (key, n), n times: a draw over the box
///    groups (the group leaves the dictionary); in the chosen group every
///    member whose token key `!=` the box key (`string.op_Inequality`) is
///    deleted. Then every member of each box group left is deleted.
/// 4. Per group, per member: a SPAWN mimic member is kept only when its
///    group was selected in 2; any other SPAWN member is kept only when
///    its group was selected neither as a mimic-enemy nor as a mimic-trap
///    group; ACTIVATE_PREDEFINED likewise with the gold chest trap; other
///    types are kept. The deleted members leave the group lists.
/// 5. The group draws of `preprocess` over the lists left (an empty list
///    draws nothing), then the delete pass.
///
/// So a retained box spends one value in 3 and one in its own group draw
/// (K4's "two values per box" held only because the box groups are the
/// first groups of every Sami level), and with `chestCnt` 0 a mimic member
/// never spawns. 假设： the token key of an ACTIVATE_PREDEFINED member
/// is its key up to '#' (`GetPredefinedTokenKey` not read, as K4).
/// `hasRogue2Box` (getter, C18 read) = `boxinfo` (the struct's
/// +0x18 Dictionary) neither null nor empty.
pub fn preprocess_retain_c18(level: &Level, stream_seed: i32, packs_on: bool, keys: &RetainKeys, boxes: &[(String, i64)], mimic_enemy_cnt: i64, gold_trap_cnt: i64) -> (Vec<Vec<Vec<bool>>>, Vec<String>) {
    // PC rule-spec DoPreprocess: the entire retain block is
    // guarded by BOTH counters >= 0. A negative sentinel bypasses side
    // draws, box filtering and mimic filtering, rather than meaning zero.
    if mimic_enemy_cnt < 0 || gold_trap_cnt < 0 {
        return preprocess_retain(level, &[], stream_seed, packs_on, true, None);
    }
    let mut keep: Vec<Vec<Vec<bool>>> = level.waves.iter().map(|w| w.fragments.iter().map(|f| vec![true; f.actions.len()]).collect()).collect();
    let tok = |a: &crate::data::Action| a.key.split('#').next().unwrap_or("").to_string();
    // 1. collect, with the three side dictionaries (group index, weight)
    let mut groups: Vec<((usize, usize, String), Vec<Ptr>)> = Vec::new();
    let mut d_enemy: Vec<(usize, i64)> = Vec::new();
    let mut d_trap: Vec<(usize, i64)> = Vec::new();
    let mut d_box: Vec<(usize, i64)> = Vec::new();
    let add = |d: &mut Vec<(usize, i64)>, gi: usize, w: i64| match d.iter_mut().find(|x| x.0 == gi) {
        Some(x) => x.1 += w,
        None => d.push((gi, w)),
    };
    for (wi, w) in level.waves.iter().enumerate() {
        for (fi, f) in w.fragments.iter().enumerate() {
            for (ai, a) in f.actions.iter().enumerate() {
                if !matches!(a.ty, 0 | 6 | 13) {
                    continue;
                }
                let Some(g) = a.group.as_deref().filter(|g| !g.is_empty()) else { continue };
                let p = Ptr { action: ai, weight: a.weight, is_empty: a.key.is_empty(), pack: a.pack.clone().filter(|p| !p.is_empty()) };
                let gi = match groups.iter().position(|(k, _)| k.0 == wi && k.1 == fi && k.2 == g) {
                    Some(gi) => {
                        groups[gi].1.push(p);
                        gi
                    }
                    None => {
                        groups.push(((wi, fi, g.to_string()), vec![p]));
                        groups.len() - 1
                    }
                };
                if a.ty == 0 && keys.mimic_enemy_ids.iter().any(|m| *m == a.key) {
                    add(&mut d_enemy, gi, a.weight);
                }
                if a.ty == 6 {
                    let t = tok(a);
                    if keys.gold_chest_trap_id.as_deref() == Some(t.as_str()) {
                        add(&mut d_trap, gi, a.weight);
                    }
                    if keys.box_trap_ids.iter().any(|b| *b == t) {
                        add(&mut d_box, gi, a.weight);
                    }
                }
            }
        }
    }
    let mut stream = LegacyRandom::new(stream_seed);
    let mut notes = Vec::new();
    let mut dead: Vec<Vec<bool>> = groups.iter().map(|(_, l)| vec![false; l.len()]).collect();
    // 2. mimic draws
    let draw_side = |d: &mut Vec<(usize, i64)>, n: i64, what: &str, notes: &mut Vec<String>, stream: &mut LegacyRandom| -> Vec<usize> {
        let mut sel = Vec::new();
        for _ in 0..n.max(0) {
            if d.is_empty() {
                break;
            }
            let w: Vec<i64> = d.iter().map(|x| x.1).collect();
            let j = stream.pick_weighted_native(&w).unwrap_or(0);
            let (gi, _) = d.remove(j);
            let ((wi, fi, g), _) = &groups[gi];
            notes.push(format!("w{wi} f{fi} {g} selected ({what})"));
            sel.push(gi);
        }
        sel
    };
    let sel_enemy = draw_side(&mut d_enemy, mimic_enemy_cnt, "mimic enemy", &mut notes, &mut stream);
    let sel_trap = draw_side(&mut d_trap, gold_trap_cnt, "gold trap", &mut notes, &mut stream);
    // 3. boxes
    let act = |gi: usize, k: usize| -> &crate::data::Action {
        let ((wi, fi, _), l) = &groups[gi];
        &level.waves[*wi].fragments[*fi].actions[l[k].action]
    };
    if !boxes.is_empty() {
        'boxes: for (ty, n) in boxes {
            for _ in 0..(*n).max(0) {
                if d_box.is_empty() {
                    break 'boxes;
                }
                let w: Vec<i64> = d_box.iter().map(|x| x.1).collect();
                let j = stream.pick_weighted_native(&w).unwrap_or(0);
                let (gi, _) = d_box.remove(j);
                for k in 0..groups[gi].1.len() {
                    if tok(act(gi, k)) != *ty {
                        dead[gi][k] = true;
                    }
                }
                let ((wi, fi, g), _) = &groups[gi];
                notes.push(format!("w{wi} f{fi} {g} selected (retain {ty})"));
            }
        }
    }
    for &(gi, _) in &d_box {
        let ((wi, fi, g), _) = &groups[gi];
        notes.push(format!("w{wi} f{fi} {g} -> none (retain)"));
        for x in dead[gi].iter_mut() {
            *x = true;
        }
    }
    // 4. mimic flags
    for gi in 0..groups.len() {
        let (in_e, in_t) = (sel_enemy.contains(&gi), sel_trap.contains(&gi));
        for k in 0..groups[gi].1.len() {
            let a = act(gi, k);
            let keep_it = match a.ty {
                0 => {
                    let m = keys.mimic_enemy_ids.iter().any(|x| *x == a.key);
                    (in_e && m) || !(m || in_e || in_t)
                }
                6 => {
                    let gtrap = keys.gold_chest_trap_id.as_deref() == Some(tok(a).as_str());
                    (in_t && gtrap) || !(gtrap || in_e || in_t)
                }
                _ => true,
            };
            if !keep_it {
                dead[gi][k] = true;
            }
        }
    }
    // 5. draws over what is left, then the delete pass
    let mut delete: Vec<(usize, usize, usize, Option<String>)> = Vec::new();
    for (gi, ((wi, fi, g), list)) in groups.iter().enumerate() {
        let live: Vec<usize> = (0..list.len()).filter(|&k| !dead[gi][k]).collect();
        let mut chosen = None;
        if !live.is_empty() {
            let w: Vec<i64> = live.iter().map(|&k| list[k].weight).collect();
            if let Some(j) = stream.pick_weighted_native(&w) {
                chosen = Some(live[j]);
                notes.push(format!("w{wi} f{fi} {g} -> a{} (seed)", list[live[j]].action));
            }
        }
        for (k, p) in list.iter().enumerate() {
            if Some(k) == chosen && !p.is_empty {
                continue;
            }
            delete.push((*wi, *fi, p.action, p.pack.clone()));
        }
    }
    delete_pass(level, &mut keep, &delete, packs_on);
    (keep, notes)
}

fn delete_pass(level: &Level, keep: &mut [Vec<Vec<bool>>], delete: &[(usize, usize, usize, Option<String>)], packs_on: bool) {
    for (wi, w) in level.waves.iter().enumerate() {
        for (fi, f) in w.fragments.iter().enumerate() {
            let mut packs: Vec<&str> = Vec::new();
            let mut any = false;
            for d in delete.iter().filter(|d| d.0 == wi && d.1 == fi) {
                keep[wi][fi][d.2] = false;
                any = true;
                if let Some(p) = &d.3 {
                    packs.push(p.as_str());
                }
            }
            if !any || packs.is_empty() || !packs_on {
                continue;
            }
            for (ai, a) in f.actions.iter().enumerate() {
                if keep[wi][fi][ai] && a.pack.as_deref().is_some_and(|p| packs.contains(&p)) {
                    keep[wi][fi][ai] = false;
                }
            }
        }
    }
}

/// K4 (`8`, with `native_draw`): the retain data
/// (`meta.boxInfo` present, `Roguelike2RetainData` +0x48 / +0x4c >= 0).
/// `DoPreprocess` collects the gold-trap groups
/// (`mimicTrapGroups`, weight = sum of their gold-trap members) and, before
/// the group draws, draws one of them per retained box
/// (`UniformWithWeight`, the group leaves the dictionary); those groups are
/// decided there and skip the per-group draw. Device-checked (K4 report
/// §3): with `boxInfo = {}` no gold-trap group consumes a draw (85 / 96
/// inferred picks vs 68 / 96 without); per retained box two stream values
/// are consumed before the group draws 假设：
///. The chosen group keeps the member
/// of the retained type; every other gold-trap group is removed whole.
pub fn preprocess_retain(level: &Level, picks: &[RandomGroupPick], stream_seed: i32, packs_on: bool, native_draw: bool, retain: Option<&[(String, i64)]>) -> (Vec<Vec<Vec<bool>>>, Vec<String>) {
    let mut keep: Vec<Vec<Vec<bool>>> = level.waves.iter().map(|w| w.fragments.iter().map(|f| vec![true; f.actions.len()]).collect()).collect();
    // 1. collect, insertion order
    let mut groups: Vec<((usize, usize, String), Vec<Ptr>)> = Vec::new();
    for (wi, w) in level.waves.iter().enumerate() {
        for (fi, f) in w.fragments.iter().enumerate() {
            for (ai, a) in f.actions.iter().enumerate() {
                if !matches!(a.ty, 0 | 6 | 13) {
                    continue;
                }
                let Some(g) = a.group.as_deref().filter(|g| !g.is_empty()) else { continue };
                let p = Ptr { action: ai, weight: a.weight, is_empty: a.key.is_empty(), pack: a.pack.clone().filter(|p| !p.is_empty()) };
                match groups.iter_mut().find(|(k, _)| k.0 == wi && k.1 == fi && k.2 == g) {
                    Some((_, v)) => v.push(p),
                    None => groups.push(((wi, fi, g.to_string()), vec![p])),
                }
            }
        }
    }
    // 2. draw
    let mut stream = LegacyRandom::new(stream_seed);
    let mut notes = Vec::new();
    let mut delete: Vec<(usize, usize, usize, Option<String>)> = Vec::new();
    let key_of = |wi: usize, fi: usize, ai: usize| level.waves[wi].fragments[fi].actions[ai].key.split('#').next().unwrap_or("").to_string();
    let mut retained: Vec<(usize, Option<usize>)> = Vec::new(); // (group index, kept action)
    if let (true, Some(r)) = (native_draw, retain) {
        let mut remaining: Vec<usize> = (0..groups.len()).filter(|&gi| groups[gi].1.iter().any(|p| GOLD_TRAPS.contains(&key_of(groups[gi].0 .0, groups[gi].0 .1, p.action).as_str()))).collect();
        for &gi in &remaining {
            retained.push((gi, None));
        }
        'boxes: for (ty, n) in r {
            for _ in 0..(*n).max(0) {
                if remaining.is_empty() {
                    break 'boxes;
                }
                let w: Vec<i64> = remaining.iter().map(|&gi| groups[gi].1.iter().filter(|p| GOLD_TRAPS.contains(&key_of(groups[gi].0 .0, groups[gi].0 .1, p.action).as_str())).map(|p| p.weight).sum()).collect();
                let j = stream.pick_weighted_native(&w).unwrap_or(0);
                stream.next_f64();
                let gi = remaining.remove(j);
                let ((wi, fi, g), list) = &groups[gi];
                let kept = list.iter().find(|p| key_of(*wi, *fi, p.action) == *ty).map(|p| p.action);
                notes.push(format!("w{wi} f{fi} {g} -> {} (retain {ty})", kept.map(|a| format!("a{a}")).unwrap_or_else(|| "none".into())));
                if let Some(x) = retained.iter_mut().find(|x| x.0 == gi) {
                    x.1 = kept;
                }
            }
        }
    }
    for (gi, ((wi, fi, g), list)) in groups.iter().enumerate() {
        let device = picks.iter().find(|p| p.wave == *wi && p.fragment == *fi && p.group == *g);
        if let Some(&(_, kept)) = retained.iter().find(|x| x.0 == gi) {
            if kept.is_none() {
                notes.push(format!("w{wi} f{fi} {g} -> none (retain)"));
            }
            for p in list {
                if Some(p.action) != kept {
                    delete.push((*wi, *fi, p.action, p.pack.clone()));
                }
            }
            continue;
        }
        if native_draw {
            let weights: Vec<i64> = list.iter().map(|x| x.weight).collect();
            let j = stream.pick_weighted_native(&weights);
            if let Some(j) = j {
                let differs = device.is_some_and(|p| p.action != list[j].action);
                notes.push(format!("w{wi} f{fi} {g} -> a{} (seed){}", list[j].action, if differs { format!("; snapshot pick a{} differs", device.unwrap().action) } else { String::new() }));
            }
            for (k, p) in list.iter().enumerate() {
                if Some(k) == j && !p.is_empty {
                    continue;
                }
                delete.push((*wi, *fi, p.action, p.pack.clone()));
            }
            continue;
        }
        let chosen = match device.and_then(|p| list.iter().position(|x| x.action == p.action)) {
            Some(j) => {
                notes.push(format!("w{wi} f{fi} {g} -> a{} (snapshot)", list[j].action));
                Some(j)
            }
            None => {
                if let Some(p) = device {
                    notes.push(format!("w{wi} f{fi} {g}: snapshot pick a{} is not a member, drawn", p.action));
                }
                let weights: Vec<i64> = list.iter().map(|x| x.weight).collect();
                let j = stream.pick_weighted(&weights);
                if let Some(j) = j {
                    notes.push(format!("w{wi} f{fi} {g} -> a{} (stream)", list[j].action));
                }
                j
            }
        };
        for (j, p) in list.iter().enumerate() {
            if Some(j) == chosen && !p.is_empty {
                continue;
            }
            delete.push((*wi, *fi, p.action, p.pack.clone()));
        }
    }
    // 3. delete, per fragment, packs of the deleted members after them
    for (wi, w) in level.waves.iter().enumerate() {
        for (fi, f) in w.fragments.iter().enumerate() {
            let mut packs: Vec<&str> = Vec::new();
            let mut any = false;
            for d in delete.iter().filter(|d| d.0 == wi && d.1 == fi) {
                keep[wi][fi][d.2] = false;
                any = true;
                if let Some(p) = &d.3 {
                    packs.push(p.as_str());
                }
            }
            if !any || packs.is_empty() || !packs_on {
                continue;
            }
            for (ai, a) in f.actions.iter().enumerate() {
                if keep[wi][fi][ai] && a.pack.as_deref().is_some_and(|p| packs.contains(&p)) {
                    keep[wi][fi][ai] = false;
                }
            }
        }
    }
    (keep, notes)
}
