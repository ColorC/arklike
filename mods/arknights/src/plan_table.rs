//! Shared, copy-on-write talent plan tables (perf only).
//!
//! Operator templates keep their compiled talent plans in a [`Table`]: an
//! `Arc<Vec<P>>` that derefs to the vector and clones it on write
//! (`Arc::make_mut`), so data building, fixtures and summons that edit a
//! table keep their `Vec` code. Runtime callers that iterate the plans
//! while mutating the battle take a [`View`]: one `Arc` clone instead of a
//! deep copy of every plan (BTreeMap / String / JSON). A writer that edits
//! the template while a view is held copies the table first, so the view
//! keeps the plans as they were when it was taken -- the same contract as
//! the owned `Vec<Plan>` snapshot it replaces.
use std::{ops::Deref, sync::Arc};

#[derive(Clone, Debug)]
pub struct Table<P>(Arc<Vec<P>>);

impl<P> Default for Table<P> {
    fn default() -> Self {
        Table(Arc::new(Vec::new()))
    }
}

impl<P> From<Vec<P>> for Table<P> {
    fn from(v: Vec<P>) -> Self {
        Table(Arc::new(v))
    }
}

impl<P> Deref for Table<P> {
    type Target = Vec<P>;
    fn deref(&self) -> &Vec<P> {
        &self.0
    }
}

impl<P: Clone> std::ops::DerefMut for Table<P> {
    fn deref_mut(&mut self) -> &mut Vec<P> {
        Arc::make_mut(&mut self.0)
    }
}

impl<'a, P> IntoIterator for &'a Table<P> {
    type Item = &'a P;
    type IntoIter = std::slice::Iter<'a, P>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<P: Clone> IntoIterator for Table<P> {
    type Item = P;
    type IntoIter = std::vec::IntoIter<P>;
    fn into_iter(self) -> Self::IntoIter {
        Arc::unwrap_or_clone(self.0).into_iter()
    }
}

impl<P> Table<P> {
    /// Every plan (no filter).
    pub fn view(&self) -> View<P> {
        View { t: self.0.clone(), keep: None }
    }
    /// The plans `keep` accepts, in table order.
    pub fn view_filtered(&self, keep: fn(&P) -> bool) -> View<P> {
        View { t: self.0.clone(), keep: Some(keep) }
    }
}

/// A snapshot of a template's plans: iterates as the owned `Vec<P>` it
/// replaces, yielding [`Ref`]s that deref to the plan.
pub struct View<P> {
    t: Arc<Vec<P>>,
    keep: Option<fn(&P) -> bool>,
}

impl<P> View<P> {
    pub fn empty() -> Self {
        View { t: Arc::new(Vec::new()), keep: None }
    }
    pub fn iter(&self) -> impl Iterator<Item = &P> + '_ {
        let keep = self.keep;
        self.t.iter().filter(move |p| keep.is_none_or(|k| k(p)))
    }
    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }
    pub fn len(&self) -> usize {
        self.iter().count()
    }
    pub fn get(&self, i: usize) -> Option<&P> {
        self.iter().nth(i)
    }
}

impl<'a, P> IntoIterator for &'a View<P> {
    type Item = &'a P;
    type IntoIter = Box<dyn Iterator<Item = &'a P> + 'a>;
    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}

/// One plan of a [`View`], kept alive by the shared table.
pub struct Ref<P> {
    t: Arc<Vec<P>>,
    i: usize,
}

impl<P> Deref for Ref<P> {
    type Target = P;
    fn deref(&self) -> &P {
        &self.t[self.i]
    }
}

pub struct IntoIter<P> {
    t: Arc<Vec<P>>,
    i: usize,
    keep: Option<fn(&P) -> bool>,
}

impl<P> Iterator for IntoIter<P> {
    type Item = Ref<P>;
    fn next(&mut self) -> Option<Ref<P>> {
        while self.i < self.t.len() {
            let i = self.i;
            self.i += 1;
            if self.keep.is_none_or(|k| k(&self.t[i])) {
                return Some(Ref { t: self.t.clone(), i });
            }
        }
        None
    }
}

impl<P> IntoIterator for View<P> {
    type Item = Ref<P>;
    type IntoIter = IntoIter<P>;
    fn into_iter(self) -> IntoIter<P> {
        IntoIter { t: self.t, i: 0, keep: self.keep }
    }
}
