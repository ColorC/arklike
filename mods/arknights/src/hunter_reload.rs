//! [STUB HunterBulletBarPluginTalent] Shared magazine and reload clock.
use crate::fp::Fp;
#[derive(Clone,Debug)]pub(crate) struct Magazine{pub count:u32,pub capacity:u32,pub last:Fp,pub filling:bool,empty_bonus:u32}
impl Magazine{
    pub fn new(capacity:u32,now:Fp)->Self{Self::with_empty_bonus(capacity,now,0)}
    /// [STUB HunterBulletBarPluginTalent] Literal extra_add applies to the
    /// next reload from zero, never every refill or above magazine capacity.
    pub fn with_empty_bonus(capacity:u32,now:Fp,empty_bonus:u32)->Self{assert!(capacity>0);Self{count:capacity,capacity,last:now,filling:false,empty_bonus}}
    pub fn tick(&mut self,now:Fp,interval:Fp,can_load:bool){assert!(interval>Fp::ZERO);if self.count<self.capacity&&can_load&&now-self.last>=interval{let add=1+if self.count==0{self.empty_bonus}else{0};self.count=self.count.saturating_add(add).min(self.capacity);self.last=now;}if self.count==self.capacity{self.filling=false;}}
    pub fn spend(&mut self,now:Fp)->bool{if self.count==0||self.filling{return false;}self.count-=1;self.last=now;true}
    pub fn fill_before_firing(&mut self,now:Fp){self.filling=self.count<self.capacity;self.last=now;}
    pub fn recover(&mut self,n:u32){self.count=(self.count+n).min(self.capacity);if self.count==self.capacity{self.filling=false;}}
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{
    use super::*;
    #[test]fn only_the_first_reload_from_zero_gets_the_extra_round(){let mut m=Magazine::with_empty_bonus(3,Fp::ZERO,1);for _ in 0..3{assert!(m.spend(Fp::ZERO));}m.tick(Fp::ONE,Fp::ONE,true);assert_eq!(m.count,2);m.tick(Fp::from_int(2),Fp::ONE,true);assert_eq!(m.count,3);let mut one=Magazine::with_empty_bonus(1,Fp::ZERO,10);one.spend(Fp::ZERO);one.tick(Fp::ONE,Fp::ONE,true);assert_eq!(one.count,1);}
    #[test]fn firing_idle_loading_and_forced_fill_share_one_clock(){let mut m=Magazine::new(3,Fp::ZERO);assert!(m.spend(Fp::ZERO));m.tick(Fp::from_int(2),Fp::ONE,false);assert_eq!(m.count,2);m.fill_before_firing(Fp::from_int(2));assert!(!m.spend(Fp::from_int(2)));m.tick(Fp::from_data(2.9),Fp::ONE,true);assert_eq!(m.count,2);m.tick(Fp::from_int(3),Fp::ONE,true);assert!(m.spend(Fp::from_int(3)));m.recover(100);assert_eq!(m.count,3);}
}
