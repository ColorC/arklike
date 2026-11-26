//! Map.random uses the independent level seed, never the controller stream.
use crate::backend::Mech;
use crate::battle::{ Battle};
use crate::event::Sink;
use crate::fp::Fp;

impl<S: Sink> Battle<S> {
    /// RandomVector2 / Range(float): x then y; each
    /// Sample narrows to float before the float multiply and addition.
    pub(crate) fn map_random_offset(&mut self, range: (f32, f32)) -> Option<(Fp, Fp)> {
        if !range.0.is_finite() || !range.1.is_finite() {
            self.refuse(Mech::Component, "Map.random nonfinite RandomVector2 extent".into());
            return None;
        }
        if range == (0.0, 0.0) {
            // Range(0,0) is zero for every legal Sample, independent of the
            // unresolved initialization consumer order (A-1101). If a real

            // record their logical consumption and keep that state opaque.
            if let Some(rng) = self.map_rng.as_mut() {
                rng.next_f64();
                rng.next_f64();
            }
            self.map_rng_rolls += 2;
            return Some((Fp::ZERO, Fp::ZERO));
        }
        {}
        // 假设： Map initialization's additional consumers are
        // not all closed. Only nonzero results depend on that sequence.
        let Some(rng) = self.map_rng.as_mut() else {
            self.refuse(Mech::Component, "Map.random unseeded Reset state unavailable for nonzero range".into());
            return None;
        };
        let x = rng.next_f64() as f32;
        let y = rng.next_f64() as f32;
        self.map_rng_rolls += 2;
        Some((Fp::from_f32((range.0 - -range.0) * x + -range.0),
              Fp::from_f32((range.1 - -range.1) * y + -range.1)))
    }
}
