//! PC2.7.91 Act44SideBattleManager source gameplay state.
//! InitParams7c49c0; score7c4480; rush7c58c0/7c4250; card events7c4f10/7c5110.
//! CollectBonusTile/DoUpdateBonusTileEffect, screen/audio, card effect plugins
//! and OnGameOver affect presentation only and have no modeled state.
use crate::{fp::Fp, world::Uid};
use serde_json::Value;
use std::collections::BTreeMap;

pub const KEY: &str = "env_act44side_level_ctrl";
pub const PCKSTP: &str = "trap_252_pckstp";
pub const DEPLOY_CARD_BUFF: &str = "deploy_card_buff";
pub const DEPLOY_DECK_BUFF: &str = "deploy_deck_buff";
pub type Blackboard = Vec<(String, f64, Option<String>)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Normal,
    Rush,
}
#[derive(Clone, Debug)]
pub struct CardView {
    pub card: usize,
    pub profession: u32,
    pub hidden: bool,
    pub ready: bool,
    pub cost: i32,
    pub has_bonus: bool,
}
#[derive(Clone, Debug)]
pub struct CharacterView {
    pub uid: Uid,
    pub card: usize,
}
pub trait Host {
    fn deck(&self) -> Result<Vec<CardView>, String>;
    fn pckstps(&self) -> Result<Vec<(Uid, u32)>, String>;
    fn switch_mode(&mut self, state: &mut State, uid: Uid, mode: u32) -> Result<(), String>;
    fn deploy_card_bonus(
        &mut self,
        state: &mut State,
        card: usize,
        delta: f32,
    ) -> Result<(), String>;
    fn deploy_deck_bonus(
        &mut self,
        state: &mut State,
        card: usize,
        no_sp: bool,
    ) -> Result<(), String>;
    fn respawn_card_bonus(
        &mut self,
        state: &mut State,
        card: usize,
        ratio_delta: f32,
    ) -> Result<(), String>;
    fn characters(&self) -> Result<Vec<CharacterView>, String>;
    /// Native vslot233: Withdraw(false,false,true,false), including refund.
    fn withdraw_manual(&mut self, state: &mut State, uid: Uid) -> Result<(), String>;
    fn finish_deploy_bonuses(&mut self, state: &mut State, card: usize) -> Result<(), String>;
    fn finish_game(&mut self, state: &mut State) -> Result<(), String>;
}
pub fn value(board: &Blackboard, key: &str) -> Option<f32> {
    board
        .iter()
        .find(|(k, _, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v, _)| *v as f32)
}
fn integer(board: &Blackboard, key: &str, default: i32) -> Result<i32, String> {
    let Some(v) = value(board, key) else {
        return Ok(default);
    };
    Ok(crate::g3f::pc_blackboard_int(v))
}
fn string<'a>(board: &'a Blackboard, key: &str) -> &'a str {
    board
        .iter()
        .find(|(k, _, _)| k.eq_ignore_ascii_case(key))
        .and_then(|(_, _, s)| s.as_deref())
        .unwrap_or("")
}

#[derive(Clone, Debug)]
pub struct State {
    pub board: Blackboard,
    pub stage: Stage,
    pub cur_score: i32,
    pub total_score: i32,
    pub origin_total_score: i32,
    pub total_score_add: i32,
    pub progress_multi: i32,
    pub rush_timer: f32,
    pub rush_duration: f32,
    pub card_cost_delta: f32,
    pub respawn_ratio_delta: f32,
    pub enemy_score: i32,
    pub character_score: i32,
    pub extra: bool,
    pub grade: f32,
    pub max_play_time: i32,
    /// CLR zero fields; InitParams does not assign these three fields.
    pub character_grade: i32,
    pub hit_grade_rate: f32,
    pub hit_grade_max_rate: f32,
    pub enemy_fall_grade: Option<BTreeMap<String, i32>>,
    pub enemy_push_grade: Option<BTreeMap<String, i32>>,
    pub pckstps: Option<Vec<Uid>>,
    pub active_pckstp: i32,
    pub chosen_cards: Vec<usize>,
    pub respawn_needed: Vec<usize>,
}
impl State {
    pub fn new(board: Blackboard) -> Result<Self, String> {
        let total = integer(&board, "total_score", 1000)?;
        let extra = integer(&board, "level", 0)? != 0;
        Ok(Self {
            cur_score: integer(&board, "init_score", 1)?,
            total_score: total,
            origin_total_score: total,
            total_score_add: integer(&board, "total_score_add_each_time", 1000)?,
            card_cost_delta: integer(&board, "cost", 0)? as f32,
            respawn_ratio_delta: value(&board, "respawn_dec_racio").unwrap_or(-0.5),
            rush_duration: value(&board, "duration").unwrap_or(30.),
            enemy_score: integer(&board, "enemy_score", 10)?,
            character_score: integer(&board, "character_score", 50)?,
            max_play_time: if extra {
                integer(&board, "times", 10)?
            } else {
                0
            },
            board,
            stage: Stage::Normal,
            progress_multi: 1,
            rush_timer: 0.,
            extra,
            grade: 0.,
            character_grade: 0,
            hit_grade_rate: 0.,
            hit_grade_max_rate: 0.,
            enemy_fall_grade: None,
            enemy_push_grade: None,
            pckstps: None,
            active_pckstp: 0,
            chosen_cards: vec![],
            respawn_needed: vec![],
        })
    }
    /// 7c45a0 is a separate callable method, not called by native Init7c20b0.
    pub fn init_enemy_grade_dictionary(&mut self) -> Result<(), String> {
        let ids = string(&self.board, "enemy_key")
            .split('|')
            .collect::<Vec<_>>();
        let fall = string(&self.board, "enemy_falldown_grade")
            .split('|')
            .collect::<Vec<_>>();
        let push = string(&self.board, "enemy_push_ymgpck_grade")
            .split('|')
            .collect::<Vec<_>>();
        let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
        for i in 0..ids.len().min(fall.len()).min(push.len()) {
            let parse = |s: &str| {
                s.trim()
                    .parse::<i32>()
                    .map_err(|_| format!("Act44 DotNetExtensionMethods.ToInt32 invalid: {s}"))
            };
            if a.insert(ids[i].to_owned(), parse(fall[i])?).is_some()
                || b.insert(ids[i].to_owned(), parse(push[i])?).is_some()
            {
                return Err("Act44 duplicate enemy grade key".into());
            }
        }
        self.enemy_fall_grade = Some(a);
        self.enemy_push_grade = Some(b);
        Ok(())
    }
    pub fn in_rush(&self) -> bool {
        self.stage == Stage::Rush
    }
    pub fn remaining_rate(&self) -> f32 {
        let v = 1. - self.rush_timer / self.rush_duration;
        if v < 0. {
            0.
        } else if v > 1. {
            1.
        } else {
            v
        }
    }
    pub fn gain_grade(&mut self, value: f32) {
        let next = self.grade + value;
        self.grade = if next < 99999. { next } else { 99999. };
    }
    pub fn touch_grade(
        &mut self,
        is_enemy: bool,
        enemy_key: Option<&str>,
        block_count: i32,
        hit_count: i32,
    ) -> Result<(), String> {
        if !self.extra {
            return Ok(());
        }
        let gain = if is_enemy {
            let table = self
                .enemy_push_grade
                .as_ref()
                .ok_or("Act44 m_enemyPushYmgpckGrade not initialized by native producer")?;
            enemy_key.and_then(|k| table.get(k)).map_or(0., |&base| {
                let a = hit_count as f32 * self.hit_grade_rate;
                let rate = if a < self.hit_grade_max_rate {
                    a
                } else {
                    self.hit_grade_max_rate
                };
                (rate + 1.) * base as f32
            })
        } else {
            block_count.wrapping_mul(self.character_grade) as f32
        };
        self.gain_grade(gain);
        Ok(())
    }
    pub fn enemy_fall_down_grade(&mut self, key: &str) -> Result<(), String> {
        let table = self
            .enemy_fall_grade
            .as_ref()
            .ok_or("Act44 m_enemyFallDownGrade not initialized by native producer")?;
        if let Some(&gain) = table.get(key) {
            self.gain_grade(gain as f32);
        }
        Ok(())
    }
    pub fn touch_score<H: Host>(
        &mut self,
        host: &mut H,
        is_enemy: bool,
        is_character: bool,
        block_count: i32,
    ) -> Result<(), String> {
        let score = if is_enemy {
            self.enemy_score
        } else if is_character {
            block_count.wrapping_mul(self.character_score)
        } else {
            0
        };
        self.gain_score(host, score)
    }
    pub fn gain_score<H: Host>(&mut self, host: &mut H, score: i32) -> Result<(), String> {
        self.cur_score = self.cur_score.wrapping_add(score);
        if self.cur_score >= self.total_score {
            self.cur_score = self.cur_score.wrapping_sub(self.total_score);
            if self.progress_multi < 9 {
                self.total_score = self.total_score.wrapping_add(self.total_score_add);
                self.progress_multi += 1;
            }
            if self.stage == Stage::Normal {
                self.start_rush(host)?;
            } else {
                self.rush_timer = 0.;
                self.choose_card(host)?;
            }
        }
        Ok(())
    }
    fn ensure_pckstps<H: Host>(&mut self, host: &H) -> Result<(), String> {
        if self.pckstps.is_none() {
            self.pckstps = Some(host.pckstps()?.iter().map(|(u, _)| *u).collect());
        }
        Ok(())
    }
    fn switch_pckstps<H: Host>(
        &mut self,
        host: &mut H,
        rush: bool,
        except: bool,
    ) -> Result<(), String> {
        self.ensure_pckstps(host)?;
        let list = self.pckstps.clone().unwrap();
        let except = if except
            && !rush
            && self.active_pckstp != -1
            && (self.active_pckstp as usize) < list.len()
        {
            self.active_pckstp
        } else {
            -1
        };
        for (i, uid) in list.into_iter().enumerate() {
            if i as i32 != except {
                host.switch_mode(self, uid, u32::from(rush))?;
            }
        }
        Ok(())
    }
    fn choose_card<H: Host>(&mut self, host: &mut H) -> Result<(), String> {
        let mut chosen = None;
        let mut max = -1;
        for card in host.deck()? {
            if card.profession != 0x100
                && card.profession != 0x80
                && !card.hidden
                && !card.has_bonus
                && card.ready
                && card.cost >= max
            {
                max = card.cost;
                chosen = Some(card.card);
            }
        }
        if let Some(card) = chosen {
            host.deploy_card_bonus(self, card, self.card_cost_delta)?;
            host.deploy_deck_bonus(self, card, false)?;
            self.chosen_cards.push(card);
        }
        Ok(())
    }
    pub fn start_rush<H: Host>(&mut self, host: &mut H) -> Result<(), String> {
        self.stage = Stage::Rush;
        self.rush_timer = 0.;
        self.chosen_cards.clear();
        self.respawn_needed.clear();
        self.ensure_pckstps(host)?;
        self.active_pckstp = -1;
        let views = host.pckstps()?;
        for (i, &uid) in self.pckstps.as_ref().unwrap().iter().enumerate() {
            if views.iter().any(|(u, m)| *u == uid && *m == 1) {
                self.active_pckstp = i as i32;
                break;
            }
        }
        self.switch_pckstps(host, true, false)?;
        self.choose_card(host)
    }
    pub fn end_rush<H: Host>(&mut self, host: &mut H, except_active: bool) -> Result<(), String> {
        self.rush_timer = 0.;
        self.switch_pckstps(host, false, except_active)?;
        for character in host.characters()?.into_iter().rev() {
            if self.respawn_needed.contains(&character.card) {
                host.withdraw_manual(self, character.uid)?;
            }
        }
        for card in self.chosen_cards.clone() {
            host.finish_deploy_bonuses(self, card)?;
        }
        self.chosen_cards.clear();
        self.respawn_needed.clear();
        self.total_score = self.origin_total_score;
        self.cur_score = 0;
        self.progress_multi = 1;
        self.stage = Stage::Normal;
        Ok(())
    }
    pub fn on_character_born(&mut self, card: usize) {
        if self.stage == Stage::Rush {
            if let Some(i) = self.chosen_cards.iter().position(|c| *c == card) {
                self.respawn_needed.push(card);
                self.chosen_cards.remove(i);
            }
        }
    }
    pub fn on_character_finish<H: Host>(
        &mut self,
        host: &mut H,
        card: usize,
        reason: u8,
    ) -> Result<(), String> {
        if self.stage != Stage::Rush {
            return Ok(());
        }
        if let Some(i) = self.respawn_needed.iter().position(|c| *c == card) {
            if reason == 11 {
                host.deploy_card_bonus(self, card, self.card_cost_delta)?;
                host.deploy_deck_bonus(self, card, true)?;
            } else {
                self.respawn_needed.remove(i);
                host.respawn_card_bonus(self, card, self.respawn_ratio_delta)?;
            }
        }
        Ok(())
    }
    pub fn tick<H: Host>(
        &mut self,
        host: &mut H,
        delta: Fp,
        fixed_play_time: Fp,
    ) -> Result<(), String> {
        if self.stage == Stage::Rush {
            self.rush_timer += delta.as_f32();
            if self.rush_timer > self.rush_duration {
                self.end_rush(host, true)?;
            }
        }
        if self.extra
            && self.max_play_time as f32 > 1e-5
            && (Fp::from_int(self.max_play_time as i64) - fixed_play_time).raw() < 42950
        {
            host.finish_game(self)?;
        }
        Ok(())
    }
}

pub fn class_asset(resource: &Value) -> Result<bool, String> {
    let Some(components) = resource["components"].as_array() else {
        return Ok(false);
    };
    if !components
        .iter()
        .any(|c| c["class"] == "Act44SideBattleManager")
    {
        return Ok(false);
    }
    if components.len() != 2
        || components
            .iter()
            .filter(|c| c["class"] == "GlobalEnvSystem")
            .count()
            != 1
        || components
            .iter()
            .filter(|c| c["class"] == "Act44SideBattleManager")
            .count()
            != 1
    {
        return Err("Act44 component topology not restored".into());
    }
    if components
        .iter()
        .any(|c| c["fields"]["m_Enabled"].as_i64() != Some(1))
    {
        return Err("Act44 disabled lifecycle not restored".into());
    }
    Ok(true)
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "act44_environment_tests.rs"]
mod tests;
