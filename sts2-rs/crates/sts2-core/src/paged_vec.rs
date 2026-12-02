use crate::causal::{CausalError, CausalHash, CausalWriter};
use std::sync::Arc;

pub const PAGE_LEN: usize = 32;

#[derive(Clone)]
pub struct PagedVec<T> {
    pages: Arc<Vec<Arc<Vec<T>>>>,
    len: usize,
}

pub type Iter<'a, T> = std::iter::Flatten<
    std::iter::Map<
        std::slice::Iter<'a, Arc<Vec<T>>>,
        for<'b> fn(&'b Arc<Vec<T>>) -> std::slice::Iter<'b, T>,
    >,
>;
pub type IterMut<'a, T> = std::iter::Flatten<
    std::iter::Map<
        std::slice::IterMut<'a, Arc<Vec<T>>>,
        for<'b> fn(&'b mut Arc<Vec<T>>) -> std::slice::IterMut<'b, T>,
    >,
>;

fn page_iter<T>(page: &Arc<Vec<T>>) -> std::slice::Iter<'_, T> {
    page.iter()
}
fn page_iter_mut<T: Clone>(page: &mut Arc<Vec<T>>) -> std::slice::IterMut<'_, T> {
    Arc::make_mut(page).iter_mut()
}

impl<T> PagedVec<T> {
    pub fn new() -> Self {
        Self {
            pages: Arc::new(Vec::new()),
            len: 0,
        }
    }
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            pages: Arc::new(Vec::with_capacity(capacity.div_ceil(PAGE_LEN))),
            len: 0,
        }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn get(&self, index: usize) -> Option<&T> {
        self.pages.get(index / PAGE_LEN)?.get(index % PAGE_LEN)
    }
    pub fn iter(&self) -> Iter<'_, T> {
        self.pages
            .iter()
            .map(page_iter::<T> as fn(&Arc<Vec<T>>) -> std::slice::Iter<'_, T>)
            .flatten()
    }
    pub fn last(&self) -> Option<&T> {
        self.pages.last()?.last()
    }
    pub fn first(&self) -> Option<&T> {
        self.get(0)
    }
    pub fn clear(&mut self) {
        *self = Self::new();
    }
    pub fn shared_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pages, &other.pages)
    }
    pub fn shared_pages_with(&self, other: &Self) -> usize {
        self.pages
            .iter()
            .zip(other.pages.iter())
            .filter(|(left, right)| Arc::ptr_eq(left, right))
            .count()
    }
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
}
impl<T: Clone> PagedVec<T> {
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index >= self.len {
            return None;
        }
        Arc::make_mut(Arc::make_mut(&mut self.pages).get_mut(index / PAGE_LEN)?)
            .get_mut(index % PAGE_LEN)
    }
    pub fn iter_mut(&mut self) -> IterMut<'_, T> {
        Arc::make_mut(&mut self.pages)
            .iter_mut()
            .map(page_iter_mut::<T> as fn(&mut Arc<Vec<T>>) -> std::slice::IterMut<'_, T>)
            .flatten()
    }
    pub fn push(&mut self, value: T) {
        let pages = Arc::make_mut(&mut self.pages);
        if self.len % PAGE_LEN == 0 {
            pages.push(Arc::new(Vec::with_capacity(PAGE_LEN)));
        }
        Arc::make_mut(pages.last_mut().expect("An append has a page")).push(value);
        self.len = self
            .len
            .checked_add(1)
            .expect("Paged arena length overflow");
    }
    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        let pages = Arc::make_mut(&mut self.pages);
        let value = Arc::make_mut(pages.last_mut()?).pop();
        self.len -= 1;
        if self.len % PAGE_LEN == 0 {
            pages.pop();
        }
        value
    }
    pub fn truncate(&mut self, len: usize) {
        if len >= self.len {
            return;
        }
        if len == 0 {
            self.clear();
            return;
        }
        let pages = Arc::make_mut(&mut self.pages);
        pages.truncate(len.div_ceil(PAGE_LEN));
        if len % PAGE_LEN != 0 {
            Arc::make_mut(pages.last_mut().unwrap()).truncate(len % PAGE_LEN);
        }
        self.len = len;
    }
    pub fn to_vec(&self) -> Vec<T> {
        self.iter().cloned().collect()
    }
    pub fn remove(&mut self, index: usize) -> T {
        assert!(index < self.len, "Paged arena removal out of bounds");
        let mut values = std::mem::take(self).into_vec();
        let value = values.remove(index);
        *self = Self::from(values);
        value
    }
    pub fn retain(&mut self, predicate: impl FnMut(&T) -> bool) {
        let mut values = std::mem::take(self).into_vec();
        values.retain(predicate);
        *self = Self::from(values);
    }
    pub fn resize(&mut self, len: usize, value: T) {
        self.truncate(len);
        while self.len < len {
            self.push(value.clone());
        }
    }
    pub fn into_vec(self) -> Vec<T> {
        Arc::unwrap_or_clone(self.pages)
            .into_iter()
            .flat_map(Arc::unwrap_or_clone)
            .collect()
    }
    pub fn detached_clone(&self) -> Self {
        self.iter().cloned().collect()
    }
}
impl<T> Default for PagedVec<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T: Clone> From<Vec<T>> for PagedVec<T> {
    fn from(values: Vec<T>) -> Self {
        let mut result = Self::with_capacity(values.len());
        result.extend(values);
        result
    }
}
impl<T: Clone> FromIterator<T> for PagedVec<T> {
    fn from_iter<I: IntoIterator<Item = T>>(values: I) -> Self {
        let mut result = Self::new();
        result.extend(values);
        result
    }
}
impl<T: Clone> Extend<T> for PagedVec<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, values: I) {
        for value in values {
            self.push(value);
        }
    }
}
impl<T> std::ops::Index<usize> for PagedVec<T> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        self.get(index).expect("Paged arena index out of bounds")
    }
}
impl<T: Clone> std::ops::IndexMut<usize> for PagedVec<T> {
    fn index_mut(&mut self, index: usize) -> &mut T {
        self.get_mut(index)
            .expect("Paged arena index out of bounds")
    }
}
impl<T: std::fmt::Debug> std::fmt::Debug for PagedVec<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}
impl<T: PartialEq> PartialEq for PagedVec<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}
impl<T: Eq> Eq for PagedVec<T> {}
impl<'a, T> IntoIterator for &'a PagedVec<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<'a, T: Clone> IntoIterator for &'a mut PagedVec<T> {
    type Item = &'a mut T;
    type IntoIter = IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
impl<T: Clone> IntoIterator for PagedVec<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}
impl<T: CausalHash> CausalHash for PagedVec<T> {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        let Self { pages: _, len } = self;
        writer.sequence(*len, self.iter())
    }
}
