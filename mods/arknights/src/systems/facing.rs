//! Production facing Host; logical animator state is independent of sprites.
use crate::battle::{Battle};
use crate::event::Sink;
use crate::facing::{NativeFacing,parse_direction};
use crate::fp::Fp;
use crate::world::{Uid,World};

impl<S:Sink> Battle<S> {
    pub(crate) fn init_native_facing(&mut self,uid:Uid,direction:(f32,f32)) {
        {}
        let u=uid as usize;
        let mut state=NativeFacing::default();
        if let Some(e)=self.world.enemy[u] {
            if let Some(p)=crate::prefab::get().enemy(&self.level.enemies[e.template as usize].prefab) {
                if let Some((kind,switcher))=&p.facing_animator {
                    state.animator=match kind.as_str(){"SingleSpineAnimator"=>0,"CharacterAnimator"=>1,"EmptyAnimator"=>2,_=>3};
                    state.has_switcher=*switcher;
                }
                if let Some(c)=p.comps.iter().find(|c|c.class=="Enemy") {
                    state.fixed_rotation=c.opt_i64("_isFixedRotation")!=0;
                    state.body_direction_policy=c.opt_i64("_bodyDirectionPolicy");
                    state.use_move_dir_as_face_dir=c.opt_i64("_useMoveDirAsFaceDir")!=0;
                    state.dont_set_on_born=c.opt_i64("_dontSetEnemyFaceByCursorWhenBorn")!=0;
                }
            }
        } else if self.world.op[u].is_some() {
            // 假设： Operator bindings preserve Character but omit
            // its loaded Graphic prefab in 461/462 records. Use the actual
            // CharacterAnimator ordinary methods, not the enemy override.
            state.animator=1;
            let o=self.world.op[u].as_ref().expect("operator");
            let key=&self.ops[o.template as usize].char_id;
            state.fixed_rotation=if self.custom_profiles.operator(key).is_some() {
                false
            } else {
                match crate::attack_timing::fixed_rotation_for(key) {
                    Some(v)=>v,
                    None=>{self.refuse(crate::backend::Mech::Component,format!("native operator fixedRotation source missing for {key}"));return;}
                }
            };
            state.body_direction=parse_direction(direction,0.0).expect("finite deploy direction");
        }
        let skip=state.dont_set_on_born;
        self.world.native_facing[u]=state;
        if !skip {
            let mut face=direction;
            if self.world.op[u].is_some() && !state.fixed_rotation && matches!(state.body_direction,crate::facing::Direction::Up|crate::facing::Direction::Down) {
                if let Some(lr)=self.native_initial_l_or_r(self.native_grid(uid).col) {
                    let v=lr.vector();face=(face.0+v.0*0.5,face.1+v.1*0.5);
                    let mag=(face.0*face.0+face.1*face.1).sqrt();
                    face=(face.0/mag,face.1/mag);
                }
            }
            self.native_face_to(uid,face,true,false);
        }
    }
    /// Map.TryGetInitialLOrR counts every authored route's
    /// startPosition.col, ignoring equality. Only a single occupied side wins.
    pub(crate) fn native_initial_l_or_r(&self,col:i32)->Option<crate::facing::Direction> {
        let left=self.level.routes.iter().flatten().any(|r|r.start.col<col);
        let right=self.level.routes.iter().flatten().any(|r|r.start.col>col);
        match (left,right) {(true,false)=>Some(crate::facing::Direction::Left),(false,true)=>Some(crate::facing::Direction::Right),_=>None}
    }
    /// Phase 0 of the running FaceSwitcher turn of operator `u` at this
    /// frame: (old back, old left, yaw radians). ctor /
    /// _ConstructTweenChain: StartBattleTween 0 -> 1 over
    /// switchTime * FP.Half; b__16_0 sets Quaternion.Lerp(start,
    /// Euler(x, ±90, z), v) (normalized lerp: c12 cammou, one tick into a
    /// 0.15 s turn, FaceSwitcher rotation (0, 0.3398, 0, 0.9405)). None
    /// once the phase switch is reached (phase-1 yaw not modelled) or
    /// without a turn.
    pub(crate) fn face_turn_phase0(&self,u:Uid)->Option<(bool,bool,f32)> {
        let f=&self.world.native_facing[u as usize];
        let t=f.turn?;
        if !f.has_switcher || f.animator!=1 {return None;}
        let id=&self.ops[self.world.op[u as usize].as_ref()?.template as usize].char_id;
        let dur=Fp::from_f32(crate::projectile_motion::operator_switch_time(id)?).mul(Fp::from_raw(1<<31));
        let ticks=|frames:u32|Fp::from_raw(self.dt.raw()*frames as i64);
        // Both halves plus two ticks (the phase-1 tween's first tick is not
        // read) must have passed since the previous turn.
        if t.prev.is_some_and(|p|ticks(t.frame-p)<dur+dur+self.dt+self.dt) {return None;}
        let elapsed=ticks(self.frame.checked_sub(t.frame)?);
        if dur<=Fp::ZERO || elapsed>=dur {return None;}
        let v=elapsed.div(dur).as_f32();
        let s=std::f32::consts::FRAC_1_SQRT_2*if t.clockwise {1.0} else {-1.0};
        let (y,w)=(s*v,(1.0-v)+std::f32::consts::FRAC_1_SQRT_2*v);
        Some((t.up_or_down==crate::facing::Direction::Up,t.face_l_or_r!=crate::facing::Direction::Right,2.0*y.atan2(w)))
    }
    /// Entity.FaceTo: fixedRotation/canMove gate, then faceTo write
    /// and virtual OnFaceChanged. Entity.SetBodyDirection remains separate.
    pub(crate) fn native_face_to(&mut self,uid:Uid,v:(f32,f32),force:bool,idle:bool)->bool {
        {}
        let u=uid as usize;
        let ab=self.world.abnormal[u];
        let can_move=ab&(crate::buff::ABN_STUNNED|crate::buff::ABN_UNMOVABLE_ANY|crate::buff::ABN_FROZEN|crate::buff::ABN_PALSY)==0;
        if !force && (self.world.native_facing[u].fixed_rotation || !can_move) {return false;}
        if !v.0.is_finite()||!v.1.is_finite() {
            self.refuse(crate::backend::Mech::Component,"native facing nonfinite vector".to_string());return false;
        }
        let st=&mut self.world.native_facing[u];
        st.face_to=v;
        if let Err(e)=st.on_face_changed(v,force,idle) {
            self.refuse(crate::backend::Mech::Component,format!("native animator facing {e:?}"));return false;
        }
        if let Some((up_or_down,face_l_or_r,clockwise))=st.switched.take() {
            let prev=st.turn.map(|t|t.frame);
            st.turn=Some(crate::facing::FaceTurn{frame:self.frame,up_or_down,face_l_or_r,clockwise,prev});
        }
        true
    }
    pub(crate) fn native_set_body(&mut self,uid:Uid,v:(f32,f32),force:bool)->bool {
        let Ok(dir)=parse_direction(v,0.0) else {self.refuse(crate::backend::Mech::Component,"native body nonfinite vector".into());return false;};
        let u=uid as usize;
        // OperatorComp also carries the authored four-way direction for
        // deployed traps/tokens whose graphical facing is not initialized.
        let op_dir=match dir {
            crate::facing::Direction::Up=>crate::snapshot::Direction::Up,
            crate::facing::Direction::Right=>crate::snapshot::Direction::Right,
            crate::facing::Direction::Down=>crate::snapshot::Direction::Down,
            crate::facing::Direction::Left=>crate::snapshot::Direction::Left,
        };
        let unchanged=self.world.op[u].as_ref().map_or(self.world.native_facing[u].body_direction==dir,|op|op.range_dir==op_dir);
        if unchanged {return force;}
        // Entity.set_direction: both callbacks see their own side
        // of the write; force does not re-emit an unchanged direction.
        self.run_owner_event(uid,crate::nodes::Ev::BeforeDirectionChange,None);
        self.world.native_facing[u].body_direction=dir;
        if let Some(op)=self.world.op[u].as_mut() {
            op.range_dir=op_dir;
            self.rebuild_range(uid);
        }
        self.run_owner_event(uid,crate::nodes::Ev::DirectionChanged,None);
        true
    }
    pub(crate) fn native_set_body_and_face(&mut self,uid:Uid,v:(f32,f32),force:bool)->bool {
        let u=uid as usize;
        if self.world.enemy[u].is_some() {
            // Enemy.SetBodyDirectionWithPolicy, followed by FaceTo.
            match self.world.native_facing[u].body_direction_policy {
                0=>{self.native_set_body(uid,v,force);},
                1=>{let d=self.world.native_facing[u].face_l_or_r.vector();self.native_set_body(uid,d,force);},
                _=>{},
            }
        } else {self.native_set_body(uid,v,force);}
        self.native_face_to(uid,v,force,false);true
    }
    pub(crate) fn face_to_target(&mut self,uid:Uid,target:Uid) {self.face_to_target_force(uid,target,false);}
    fn face_to_target_force(&mut self,uid:Uid,target:Uid,force:bool) {
        {}
        let a=self.world.pos[uid as usize];let b=self.world.pos[target as usize];
        let v=((b.0-a.0).as_f32(),(b.1-a.1).as_f32());
        if crate::facing::face_to_target_turns(v) {self.native_face_to(uid,v,force,false);}
    }
    /// AbstractAnimatedAbility.OnCastStart calls slot105
    /// DealWithFaceDirection before playing its animation. Preserve
    /// the original priority; no flag means no facing setter is invoked.
    pub(crate) fn apply_ability_facing(&mut self,uid:Uid,target:Uid,p:crate::attack_timing::FacingOptions) {
        {}
        if p.target {self.face_to_target_force(uid,target,p.force);}
        else if p.default {let v=self.world.native_facing[uid as usize].body_direction.vector();self.native_face_to(uid,v,p.force,false);}
        else if p.front {
            // Entity.FaceToFront = faceLOrR vector*0.5 + DOWN.
            let lr=self.world.native_facing[uid as usize].face_l_or_r.vector();
            self.native_face_to(uid,(lr.0*0.5,lr.1*0.5-1.0),p.force,false);
        } else if p.first_target && self.world.alive[target as usize] {self.face_to_target_force(uid,target,p.force);}
    }
    pub(crate) fn face_attack_for_slot(&mut self,uid:Uid,target:Uid,combat:bool) {
        {}
        let u=uid as usize;
        let unit=if let Some(e)=self.world.enemy[u] {self.level.enemies[e.template as usize].prefab.as_str()}
            else if let Some(o)=self.world.op[u].as_ref() {self.ops[o.template as usize].char_id.as_str()}
            else {self.refuse(crate::backend::Mech::Component,"attack facing has no actual Unit template".into());return;};
        let Some(mode)=self.world.comp[u].as_ref().filter(|c|c.mode_present && c.mode_known).map(|c|c.mode as usize) else {
            self.refuse(crate::backend::Mech::Component,"native attack facing: current mode source unknown".into());
            return;
        };
        //  L49-73: enemy FSM has already selected its child and
        // retained the native array index. Bind that receiver, without an
        // extra draw or a parent-group animation-facing substitution.
        let child=self.world.enemy[u].and_then(|_|self.world.esm[u].groups[usize::from(combat)].current);
        let options=if self.custom_profiles.operator(unit).is_some() || self.custom_profiles.enemy(unit).is_some() {
            Ok(crate::attack_timing::FacingOptions { target: true, ..Default::default() })
        } else {
            match child {
                Some(index)=>crate::attack_timing::facing_for_group_child(unit,mode,combat,index as usize),
                None=>crate::attack_timing::facing_for_slot(unit,mode,combat),
            }
        };
        match options {
            Ok(p)=>self.apply_ability_facing(uid,target,p),
            Err(e)=>self.refuse(crate::backend::Mech::Component,format!("native attack facing: {e}")),
        }
    }
    /// Enemy._MoveByRoute saves movement intent and independently computes
    /// the face direction from its cursor; never use a render displacement.
    pub(crate) fn move_face_to(&mut self,uid:Uid,move_dir:(f32,f32),turn_dir:(f32,f32)) {
        {}
        let u=uid as usize;
        if !self.world.native_facing[u].disable_switch_face_by_move {
            let mut v=move_dir;
            if !self.world.native_facing[u].use_move_dir_as_face_dir && move_dir.1.abs()>0.992 {
                let epsilon=f32::from_bits(0x3727c5ac);
                v=(if turn_dir.0.abs()<epsilon {move_dir.0}else{turn_dir.0},0.0);
            }
            self.native_face_to(uid,v,false,false);
        }
        self.world.native_facing[u].last_move_dir=move_dir;
    }
    /// The node's gridPosition is integer location, distinct from mapPosition.
    pub(crate) fn native_grid(&self,uid:Uid)->crate::data::Cell {
        self.world.op[uid as usize].as_ref().map_or_else(||World::cell_of(self.world.pos[uid as usize]),|o|o.tile)
    }
    pub(crate) fn native_facing_tick(&mut self,_dt:Fp) {
        {}
        // Character.TryFaceToIdleDirection uses the deployed body
        // direction. Active attack/skill states retain their own facing.
        let idle:Vec<Uid>=self.live_ops.iter().copied().filter(|&u|self.world.op_state[u as usize]==crate::systems::combat::OP_IDLE && !self.live_enemies.iter().any(|&e|self.world.blocked_by[e as usize]==Some(u))).collect();
        for uid in idle {let v=self.world.native_facing[uid as usize].body_direction.vector();self.native_face_to(uid,v,false,true);}
    }
}
