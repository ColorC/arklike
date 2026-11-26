//! PC rule-spec FilterBuffToggleChecker (fc39d0-fc3dfb).
//! Its condition belongs to the checker, independently of group membership.
use crate::prefab::Comp;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub key: String,
    pub exclude: bool,
}

pub(crate) fn load(c: &Comp) -> Result<Config, String> {
    for key in c.opts.keys() {
        if !matches!(key.as_str(), "m_Enabled" | "_buffKey" | "_excludeBuff") {
            return Err(format!("FilterBuffToggleChecker unsupported {key}"));
        }
    }
    if c.opts.get("m_Enabled").is_some_and(|v| v.as_i64() != Some(1)) {
        return Err("FilterBuffToggleChecker disabled component".into());
    }
    let key = c.opts.get("_buffKey").and_then(|v| v.as_str())
        .ok_or("FilterBuffToggleChecker serialized _buffKey missing")?;
    let exclude = match c.opts.get("_excludeBuff") {
        Some(v) if v.as_bool().is_some() => v.as_bool().unwrap(),
        Some(v) if v.as_i64() == Some(0) => false,
        Some(v) if v.as_i64() == Some(1) => true,
        _ => return Err("FilterBuffToggleChecker serialized _excludeBuff missing/invalid".into()),
    };
    Ok(Config { key: key.into(), exclude })
}

/// .ctor: PeriodicTicker(10, false); OnAttached: Reset(false).
/// Tick 1e4ac40 decrements a positive count, then tests equality with zero.
/// Next 1e4abe0 restores 10 before the condition callback executes.
#[derive(Clone, Debug, Default)]
pub struct Ticker {
    remaining: u8,
}
impl Ticker {
    pub fn reset(&mut self) { self.remaining = 0; }
    pub fn tick(&mut self) -> bool {
        if self.remaining > 0 { self.remaining -= 1; }
        if self.remaining != 0 { return false; }
        self.remaining = 10;
        true
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn ticker_is_immediately_ready_and_counts_attached_ticks() {
        let mut a = Ticker::default();
        let ready: Vec<_> = (1..=25).filter(|_| a.tick()).collect();
        assert_eq!(ready, [1, 11, 21]);
        let mut b = Ticker::default();
        assert!(b.tick());
        assert!(!a.tick());
        a.reset();
        assert!(a.tick());
        assert!(!b.tick());
    }
    #[test]
    fn missing_inputs_are_not_an_empty_buff_key_or_positive_condition() {
        let c = Comp::default();
        assert!(load(&c).is_err());
    }
    #[test]
    fn every_extracted_checker_has_explicit_class_inputs() {
        let all: serde_json::Value = serde_json::from_str(crate::rule_data_str!("filter_buff_checker_inputs.json")).unwrap();
        let rows=all["components"].as_array().unwrap();
        assert_eq!(rows.len(),71);
        for row in rows {
            let mut c=Comp::default();
            c.class="FilterBuffToggleChecker".into();
            c.opts=serde_json::from_value(row["fields"].clone()).unwrap();
            assert!(load(&c).is_ok(),"{}: {:?}",row["path"],load(&c));
        }
    }
    #[test]
    fn affected_levels_bind_standalone_conditions_at_compile_time() {
        let data=crate::c10e_tests::data().expect("gamedata required");
        for (level, topic) in [("Obt/Roguelike/RO5/level_rogue5_6-2","rogue_5"),
                               ("Obt/Roguelike/RO6/level_rogue6_t-4","rogue_6")] {
            let snap=crate::c13_tests::level_snap(level,topic);
            let battle=crate::battle::Battle::new(data,&snap,crate::event::NullSink,false).unwrap();
            let mut seen=0;
            for a in battle.level.enemies.iter().flat_map(|t|&t.comp.abilities)
                .chain(battle.ops.iter().flat_map(|t|&t.comp_talents)) {
                if let crate::component::CKind::Toggle{checker:crate::component::Checker::BuffPresence,buff_filter,..}=&a.kind {
                    assert!(buff_filter.is_some(),"{}",a.path);seen+=1;
                }
            }
            assert!(seen>0,"{level}: {:?}",battle.refused);
        }
    }
}
