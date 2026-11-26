//! Re-entrant snapshot-cached buff list iterator guard.
//!
//! Allows callbacks during buff event dispatch to add or remove buffs on the
//! live list without invalidating or mutating active outer iteration frames.

use std::{cell::RefCell, rc::Rc};

pub type BuffUid = u32;

#[derive(Default, Debug)]
pub struct OwnerEventState {
    depth: u16,
    cache: Vec<BuffUid>,
}

/// Owned snapshot iterator that tracks nested iteration depth via `Drop`.
pub struct OwnedIteratorGuard {
    state: Option<Rc<RefCell<OwnerEventState>>>,
    entries: Vec<BuffUid>,
}

impl OwnedIteratorGuard {
    pub fn new(state: Option<Rc<RefCell<OwnerEventState>>>, live: &[BuffUid]) -> Self {
        let entries = if let Some(state) = &state {
            let mut s = state.borrow_mut();
            let old = s.depth;
            s.depth = old.checked_add(1).expect("buff iterator depth overflow");
            if old == 0 {
                s.cache.clear();
                s.cache.extend_from_slice(live);
            }
            s.cache.clone()
        } else {
            live.to_vec()
        };
        Self { state, entries }
    }

    pub fn reversed(mut self) -> Self {
        self.entries.reverse();
        self
    }

    pub fn iter(&self) -> impl Iterator<Item = BuffUid> + '_ {
        self.entries.iter().copied()
    }
}

impl Drop for OwnedIteratorGuard {
    fn drop(&mut self) {
        if let Some(state) = &self.state {
            let mut s = state.borrow_mut();
            s.depth = s.depth.checked_sub(1).expect("unpaired buff iterator drop");
        }
    }
}
