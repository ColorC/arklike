//! [STUB angel_e_003_t1_override/agoat2_t_1/cerber_e_003[t_2]]
//! Complete literal operands; no unknown key becomes a zero or success.
use crate::{data::GameData,fp::Fp,skill::{blackboard,render},trait_support};
use serde_json::Value;

#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Plan {
    DamagePen{speed:Fp,each:Fp,cap:u32,life:Fp},
    NormalHot{scale:Fp,life:Fp,cap:u32,element:Fp},
    DeployAlone{atk:Fp,speed:Fp,grid:Vec<(i32,i32)>},
}
fn n(v:f64)->String{format!("{v:.4}").trim_end_matches('0').trim_end_matches('.').to_string()}
pub fn compile(c:&Value,d:&GameData,support:Option<&trait_support::Plan>)->Option<Result<Plan,String>>{
    let raw=c["description"].as_str()?;
    let bb=blackboard(&c["blackboard"]);
    let (mut text,_,missing)=render(raw,&bb);
    let family=if text.contains("连续造成伤害时逐渐无视敌人防御力"){0}
        else if text.contains("普通治疗使目标每秒额外受到一次"){1}
        else if text.starts_with("部署时若周围四格内没有其他友方单位"){2}else{return None;};
    if !missing.is_empty()||bb.values().any(|x|!x.is_finite()){return Some(Err("module remaining unresolved/nonfinite operands".into()));}
    while let Some(start)=text.find('（'){
        let Some(end)=text[start..].find('）')else{return Some(Err("module remaining malformed annotation".into()));};
        // Keep the authored stack-size parenthesis; only potential deltas go.
        let inside=&text[start+3..start+end];
        if !inside.starts_with('+'){break;}
        text.replace_range(start..start+end+3,"");
    }
    let get=|k:&str|bb.get(k).copied().ok_or_else(||format!("module remaining operand {k} absent"));
    let count=|v:f64|if v>=1.0&&v.fract()==0.0&&v<=u32::MAX as f64{Ok(v as u32)}else{Err("module remaining invalid stack cap".to_string())};
    Some((||{
        match family{
            0=>{
                let(speed,each,cap,life)=(get("attack_speed")?,get("def_penetrate_fixed")?,get("max_stack_cnt")?,get("duration")?);
                let expected=format!("攻击速度+{}；连续造成伤害时逐渐无视敌人防御力，最高无视{}点防御力（每次造成伤害提升{}点），{}秒内未攻击则失去加成",n(speed),n(each*cap),n(each),n(life));
                if text!=expected||bb.len()!=4||speed<0.0||each<=0.0||life<=0.0{return Err("damage penetration complete text/operands unsupported".into());}
                Ok(Plan::DamagePen{speed:Fp::from_data(speed),each:Fp::from_data(each),cap:count(cap)?,life:Fp::from_data(life)})
            },
            1=>{
                let(scale,life,cap)=(get("heal_scale")?,get("duration")?,get("max_stack_cnt")?);
                let expected=format!("普通治疗使目标每秒额外受到一次治疗量和元素损伤回复量为{}%的增益治疗，持续{}秒（最多叠加{}层）",n(scale*100.0),n(life),n(cap));
                let element=support.filter(|p|p.kind==trait_support::Kind::ElementHeal).ok_or("normal HoT element-heal trait operand absent")?.value;
                if text!=expected||bb.len()!=3||scale<=0.0||life<=0.0||element<=Fp::ZERO{return Err("normal HoT complete text/operands unsupported".into());}
                Ok(Plan::NormalHot{scale:Fp::from_data(scale),life:Fp::from_data(life),cap:count(cap)?,element})
            },
            _=>{
                let(atk,speed)=(get("atk")?,get("attack_speed")?);
                if text!=format!("部署时若周围四格内没有其他友方单位，攻击力+{}%，攻击速度+{}",n(atk*100.0),n(speed))||bb.len()!=2||atk<0.0||speed<0.0{return Err("deployment isolation complete text/operands unsupported".into());}
                let grid=d.range_grids("x-5").ok_or("deployment isolation authored x-5 range absent")?;
                if grid.is_empty(){return Err("deployment isolation range empty".into());}
                Ok(Plan::DeployAlone{atk:Fp::from_data(atk),speed:Fp::from_data(speed),grid})
            }
        }
    })())
}
