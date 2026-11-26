//! [STUB StackableDefense] Skill prose: a DEF bonus per remaining layer.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
#[derive(Clone, Debug)]
pub struct Plan {
    pub count: u32,
    pub defense: Fp,
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty()
        || !text.starts_with("获得")
        || !text.contains("每受到一次伤害消耗一层")
        || !text.contains("可主动关闭技能")
    {
        return None;
    }
    Some(Plan {
        count: *bb.get("cnt")? as u32,
        defense: Fp::from_data(*bb.get("def")?),
    })
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn incomplete_stack_text_is_not_accepted() {
        assert!(compile(&serde_json::json!({"description":"获得{cnt}层防御力","blackboard":[{"key":"cnt","value":20.0}]})).is_none());
    }
}
