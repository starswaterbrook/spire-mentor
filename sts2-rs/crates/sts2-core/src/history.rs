use crate::causal::{CausalError, CausalHash, CausalWriter};
use std::sync::Arc;

pub const CHUNK_LEN: usize = 64;

#[derive(Clone)]
struct Chunk<T> {
    previous: Option<Arc<Chunk<T>>>,
    values: Vec<T>,
}

pub struct History<T> {
    head: Option<Arc<Chunk<T>>>,
    len: usize,
}

#[derive(Clone)]
pub struct Iter<'a, T> {
    chunks: Vec<std::slice::Iter<'a, T>>,
    front: usize,
    back: usize,
    remaining: usize,
}

impl<T> History<T> {
    pub fn new() -> Self {
        Self { head: None, len: 0 }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn last(&self) -> Option<&T> {
        self.head.as_ref()?.values.last()
    }
    pub fn contains(&self, value: &T) -> bool
    where
        T: PartialEq,
    {
        self.iter().any(|item| item == value)
    }
    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.iter().cloned().collect()
    }
    pub fn get(&self, index: usize) -> Option<&T> {
        if index >= self.len {
            return None;
        }
        let mut end = self.len;
        let mut node = self.head.as_deref();
        while let Some(chunk) = node {
            let start = end - chunk.values.len();
            if index >= start {
                return chunk.values.get(index - start);
            }
            end = start;
            node = chunk.previous.as_deref();
        }
        None
    }
    pub fn iter(&self) -> Iter<'_, T> {
        let mut chunks = Vec::with_capacity(self.len.div_ceil(CHUNK_LEN));
        let mut node = self.head.as_deref();
        while let Some(Chunk { previous, values }) = node {
            chunks.push(values.iter());
            node = previous.as_deref();
        }
        chunks.reverse();
        let back = chunks.len();
        Iter {
            chunks,
            front: 0,
            back,
            remaining: self.len,
        }
    }
    pub fn clear(&mut self) {
        *self = Self::new();
    }
    pub fn shared_with(&self, other: &Self) -> bool {
        match (&self.head, &other.head) {
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            (None, None) => false,
            _ => false,
        }
    }
    pub fn shared_chunks_with(&self, other: &Self) -> usize {
        let mut left = self.head.as_deref();
        let mut right = other.head.as_deref();
        let mut left_len = self.len;
        let mut right_len = other.len;
        while let (Some(a), Some(b)) = (left, right) {
            if std::ptr::eq(a, b) {
                let mut count = 0;
                while let Some(chunk) = left {
                    count += 1;
                    left = chunk.previous.as_deref();
                }
                return count;
            }
            if left_len >= right_len {
                left_len -= a.values.len();
                left = a.previous.as_deref();
            } else {
                right_len -= b.values.len();
                right = b.previous.as_deref();
            }
        }
        0
    }
}
impl<T: Clone> History<T> {
    pub fn push(&mut self, value: T) {
        if self
            .head
            .as_ref()
            .is_none_or(|head| head.values.len() == CHUNK_LEN)
        {
            self.head = Some(Arc::new(Chunk {
                previous: self.head.take(),
                values: Vec::with_capacity(CHUNK_LEN),
            }));
        }
        Arc::make_mut(self.head.as_mut().unwrap())
            .values
            .push(value);
        self.len = self.len.checked_add(1).expect("History length overflow");
    }
    pub fn detached_clone(&self) -> Self {
        self.iter().cloned().collect()
    }
}
impl<T> Clone for History<T> {
    fn clone(&self) -> Self {
        Self {
            head: self.head.clone(),
            len: self.len,
        }
    }
}
impl<T> Default for History<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T> Drop for History<T> {
    fn drop(&mut self) {
        let mut head = self.head.take();
        while let Some(chunk) = head {
            match Arc::try_unwrap(chunk) {
                Ok(mut chunk) => head = chunk.previous.take(),
                Err(_) => break,
            }
        }
    }
}
impl<T: Clone> FromIterator<T> for History<T> {
    fn from_iter<I: IntoIterator<Item = T>>(values: I) -> Self {
        let mut history = Self::new();
        for value in values {
            history.push(value);
        }
        history
    }
}
impl<T: Clone> From<Vec<T>> for History<T> {
    fn from(values: Vec<T>) -> Self {
        values.into_iter().collect()
    }
}
impl<T> std::ops::Index<usize> for History<T> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        self.get(index).expect("History index out of bounds")
    }
}
impl<T: PartialEq> PartialEq for History<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}
impl<T: Eq> Eq for History<T> {}
impl<T: PartialEq> PartialEq<[T]> for History<T> {
    fn eq(&self, other: &[T]) -> bool {
        self.len == other.len() && self.iter().eq(other.iter())
    }
}
impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for History<T> {
    fn eq(&self, other: &[T; N]) -> bool {
        self == other.as_slice()
    }
}
impl<T: PartialEq> PartialEq<Vec<T>> for History<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        self == other.as_slice()
    }
}
impl<T: std::fmt::Debug> std::fmt::Debug for History<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}
impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;
    fn next(&mut self) -> Option<Self::Item> {
        while self.front < self.back {
            if let Some(value) = self.chunks[self.front].next() {
                self.remaining -= 1;
                return Some(value);
            }
            self.front += 1;
        }
        None
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}
impl<T> DoubleEndedIterator for Iter<'_, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        while self.front < self.back {
            if let Some(value) = self.chunks[self.back - 1].next_back() {
                self.remaining -= 1;
                return Some(value);
            }
            self.back -= 1;
        }
        None
    }
}
impl<T> ExactSizeIterator for Iter<'_, T> {}
impl<T> std::iter::FusedIterator for Iter<'_, T> {}
impl<'a, T> IntoIterator for &'a History<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<T: CausalHash> CausalHash for History<T> {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        let Self { head: _, len } = self;
        writer.sequence(*len, self.iter())
    }
}
