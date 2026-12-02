use crate::causal::{CausalError, CausalHash, CausalWriter};
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq)]
pub struct CowVec<T>(Arc<Vec<T>>);

impl<T: std::fmt::Debug> std::fmt::Debug for CowVec<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl<T> CowVec<T> {
    pub fn new() -> Self {
        Self(Arc::new(Vec::new()))
    }
    pub fn with_capacity(capacity: usize) -> Self {
        Self(Arc::new(Vec::with_capacity(capacity)))
    }
    pub fn shared_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn strong_count(&self) -> usize {
        Arc::strong_count(&self.0)
    }
}

impl<T: Clone> CowVec<T> {
    pub fn push(&mut self, value: T) {
        Arc::make_mut(&mut self.0).push(value);
    }
    pub fn into_vec(self) -> Vec<T> {
        Arc::unwrap_or_clone(self.0)
    }
    pub fn detached_clone(&self) -> Self {
        Self::from(self.0.as_ref().clone())
    }
}

impl<T> Default for CowVec<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T> From<Vec<T>> for CowVec<T> {
    fn from(values: Vec<T>) -> Self {
        Self(Arc::new(values))
    }
}
impl<T> FromIterator<T> for CowVec<T> {
    fn from_iter<I: IntoIterator<Item = T>>(values: I) -> Self {
        Self::from(values.into_iter().collect::<Vec<_>>())
    }
}
impl<T> std::ops::Deref for CowVec<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<T: Clone> std::ops::DerefMut for CowVec<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}
impl<T: Clone> Extend<T> for CowVec<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, values: I) {
        Arc::make_mut(&mut self.0).extend(values);
    }
}
impl<T: Clone> IntoIterator for CowVec<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}
impl<'a, T> IntoIterator for &'a CowVec<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
impl<'a, T: Clone> IntoIterator for &'a mut CowVec<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        Arc::make_mut(&mut self.0).iter_mut()
    }
}
impl<T: CausalHash> CausalHash for CowVec<T> {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        self.0.as_slice().causal_feed(writer)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CowValue<T>(Arc<T>);
impl<T: Default> Default for CowValue<T> {
    fn default() -> Self {
        Self::from(T::default())
    }
}
impl<T> From<T> for CowValue<T> {
    fn from(value: T) -> Self {
        Self(Arc::new(value))
    }
}
impl<T> std::ops::Deref for CowValue<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}
impl<T: Clone> std::ops::DerefMut for CowValue<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}
impl<T: Clone> CowValue<T> {
    pub fn detached_clone(&self) -> Self {
        Self::from(self.0.as_ref().clone())
    }
    pub fn shared_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn into_inner(self) -> T {
        Arc::unwrap_or_clone(self.0)
    }
}
impl<T: CausalHash> CausalHash for CowValue<T> {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        self.0.causal_feed(writer)
    }
}
