//! Blackboard.TryGetInt's original inline FP sequence, not host floor.
//! FPCR/FPSR must come from the active original context. No default environment.
use crate::buff_binding::Known;
#[derive(Clone,Debug,Default)]
pub struct Fields{pub control:Known<u32>,pub status:Known<u32>}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Output{pub value:i32,pub status:u32}
pub const IOC:u32=1;
pub const IXC:u32=1<<4;
pub const IDC:u32=1<<7;
pub const SUPPORTED_CONTROL:u32=(3<<22)|(1<<24)|(1<<25);
///  integer-source.asm L49-56 / ARM41f6738..6754:
/// FRINTM S0,S8; FCVTMS W8,S8;
/// FCMP rounded S0,+Inf; CSEL INT_MIN on EQ. Fixed floor rounding ignores
/// RMode; the input flush and cumulative exceptions still consume FP state.
/// Supports standard binary32, traps disabled, RMode/FZ/DN. Other controls
/// remain an unimplemented FP context branch before the first FP instruction.
pub fn convert(bits:u32,control:u32,initial_status:u32)->Result<Output,String>{
    if control&!SUPPORTED_CONTROL!=0{return Err("TryGetInt inline FPCR controls/traps unsupported; original FP context Host pending".into())}
    let sign=bits>>31!=0;let magnitude=bits&0x7fff_ffff;
    let output=|value,flags|Output{value,status:initial_status|flags};
    if magnitude>0x7f80_0000{return Ok(output(0,IOC))} // NaN -> FCVTMS invalid, no guessed fallback.
    if magnitude==0x7f80_0000{return Ok(output(i32::MIN,IOC))} // +Inf explicit CSEL; -Inf FCVTMS.
    if magnitude==0{return Ok(output(0,0))}
    let exponent=((bits>>23)&255) as i32-127;
    if magnitude<0x0080_0000 && control&(1<<24)!=0{return Ok(output(0,IDC))}
    if exponent<0{return Ok(output(if sign{-1}else{0},IXC))}
    if exponent>31{return Ok(output(if sign{i32::MIN}else{i32::MAX},IOC))}
    let significand=u64::from((bits&0x7f_ffff)|0x80_0000);
    let (whole,fraction)=if exponent<23{
        let shift=(23-exponent) as u32;(significand>>shift,significand&((1u64<<shift)-1)!=0)
    }else{(significand<<((exponent-23) as u32),false)};
    let rounded=whole+u64::from(sign&&fraction);
    let limit=if sign{1u64<<31}else{i32::MAX as u64};
    // Invalid conversion saturates and does not additionally signal inexact.
    if rounded>limit{return Ok(output(if sign{i32::MIN}else{i32::MAX},IOC))}
    let value=if sign{-(rounded as i64)}else{rounded as i64} as i32;
    Ok(output(value,if fraction{IXC}else{0}))
}
