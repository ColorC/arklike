//! Event bus adapter over [`td_core::event`], specialized to [`crate::backend::Mech`].

use crate::backend::Mech;
use std::io::Write;

pub use td_core::event::{
    abnormal_names, attrs_json, to_json, unit_state_name, AttackHint, BuffAttributeState,
    BuffEvent, DamageProducer, DamageStages, EventLevel, JsonlSink, Kind, NullSink, Outcome,
    RefusalCode, Side, UnitRef,
};

pub type Payload = td_core::event::Payload<Mech>;
pub type Event = td_core::event::Event<Mech>;

pub trait Sink {
    /// When false, `emit` is never called and events are not built.
    const ENABLED: bool;
    fn emit(&mut self, ev: &Event, classes: &[String]);
}

impl Sink for NullSink {
    const ENABLED: bool = false;
    fn emit(&mut self, _: &Event, _: &[String]) {}
}

impl<W: Write> Sink for JsonlSink<W> {
    const ENABLED: bool = true;
    fn emit(&mut self, ev: &Event, classes: &[String]) {
        <Self as td_core::event::Sink<Mech>>::emit(self, ev, classes);
    }
}
