use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroU16, NonZeroU32, NonZeroU64, NonZeroUsize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

static CATALOG_SEALED: AtomicBool = AtomicBool::new(false);

static CATALOG_GATE: std::sync::RwLock<()> = std::sync::RwLock::new(());

pub fn catalog_sealed() -> bool {
    CATALOG_SEALED.load(Ordering::SeqCst)
}

thread_local! {
    static CATALOG_LEASE: std::cell::RefCell<std::rc::Weak<std::sync::RwLockReadGuard<'static, ()>>> =
        const { std::cell::RefCell::new(std::rc::Weak::new()) };
}

pub struct CatalogLease {
    _gate: std::rc::Rc<std::sync::RwLockReadGuard<'static, ()>>,
}

pub fn prepare_catalog() -> CatalogLease {
    CATALOG_LEASE.with(|cached| {
        if let Some(gate) = cached.borrow().upgrade() {
            return CatalogLease { _gate: gate };
        }
        let gate = std::rc::Rc::new(CATALOG_GATE.read().expect("Catalog gate poisoned"));
        *cached.borrow_mut() = std::rc::Rc::downgrade(&gate);
        CatalogLease { _gate: gate }
    })
}

pub fn seal_catalog() {
    assert!(
        CATALOG_LEASE.with(|lease| lease.borrow().strong_count() == 0),
        "Cannot seal during catalog preparation"
    );
    let _gate = CATALOG_GATE.write().expect("Catalog gate poisoned");
    CATALOG_SEALED.store(true, Ordering::SeqCst);
}

pub fn catalog_write() -> CatalogLease {
    let lease = prepare_catalog();
    assert!(
        !CATALOG_SEALED.load(Ordering::SeqCst),
        "Rules catalog is sealed"
    );
    lease
}

pub fn trace_side_channels_active() -> bool {
    crate::damage_trace::armed()
        || crate::dotnet_rng::rng_trace_enabled()
        || crate::cards::pile_trace_enabled()
        || ["STS2_TRACE_RNG", "STS2_TRACE_PILES"]
            .iter()
            .any(|name| std::env::var_os(name).is_some())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CausalError {
    UnknownDefinition,
    OutputLimit,
    DepthLimit,
    UnsupportedState(&'static str),
}

#[derive(Clone, Debug, Default)]
pub struct DefinitionCatalog {
    bindings: BTreeMap<String, Vec<(usize, String)>>,
    identity: String,
}

impl DefinitionCatalog {
    pub fn new(identity: String, bindings: impl IntoIterator<Item = (usize, String)>) -> Self {
        let mut result: BTreeMap<String, Vec<(usize, String)>> = BTreeMap::new();
        for (pointer, name) in bindings {
            let entries = result.entry(name.clone()).or_default();
            if let Some(&(previous, _)) = entries.first() {
                assert_eq!(previous, pointer, "Ambiguous semantic definition role");
            } else {
                entries.push((pointer, name));
            }
        }
        Self {
            bindings: result,
            identity,
        }
    }

    pub fn from_variants(
        identity: String,
        bindings: impl IntoIterator<Item = (usize, String, String)>,
    ) -> Self {
        let mut result: BTreeMap<String, Vec<(usize, String)>> = BTreeMap::new();
        for (pointer, base_role, variant_tag) in bindings {
            let entries = result.entry(base_role.clone()).or_default();
            if entries.iter().any(|(existing, _)| *existing == pointer) {
                continue;
            }
            let canonical = if entries.is_empty() {
                base_role
            } else if variant_tag.is_empty() {
                format!("{base_role}#{}", entries.len())
            } else {
                let candidate = format!("{base_role}@{variant_tag}");
                if entries.iter().any(|(_, id)| id == &candidate) {
                    format!("{candidate}#{}", entries.len())
                } else {
                    candidate
                }
            };
            entries.push((pointer, canonical));
        }
        Self {
            bindings: result,
            identity,
        }
    }

    pub fn identity(&self) -> &str {
        &self.identity
    }
}

pub struct CausalWriter<'a> {
    catalog: &'a DefinitionCatalog,
    bytes: Vec<u8>,
    limit: usize,
    depth: usize,
    depth_limit: usize,
    failed: bool,
    derive_tagged: bool,
    owner: Option<&'static str>,
    state: Option<&'static str>,
    sequence_index: Option<usize>,
}

impl<'a> CausalWriter<'a> {
    pub fn new(catalog: &'a DefinitionCatalog, limit: usize, depth_limit: usize) -> Self {
        let mut result = Self {
            catalog,
            bytes: Vec::new(),
            limit,
            depth: 0,
            depth_limit,
            failed: false,
            derive_tagged: false,
            owner: None,
            state: None,
            sequence_index: None,
        };
        result.tag("sts2env-causal-fields-v2");
        result.tag(catalog.identity());
        result
    }

    fn bytes(&mut self, bytes: &[u8]) {
        if self
            .bytes
            .len()
            .checked_add(bytes.len())
            .is_none_or(|length| length > self.limit)
        {
            self.failed = true;
        } else if !self.failed {
            self.bytes.extend_from_slice(bytes);
        }
    }

    pub fn tag(&mut self, text: &str) {
        self.bytes(&(text.len() as u64).to_le_bytes());
        self.bytes(text.as_bytes());
    }

    pub fn tag_derive_once(&mut self, identity: &str) {
        if !self.derive_tagged {
            self.derive_tagged = true;
            self.tag(identity);
        }
    }

    pub fn enter(&mut self, name: &str) -> Result<(), CausalError> {
        if self.depth >= self.depth_limit {
            return Err(CausalError::DepthLimit);
        }
        self.depth += 1;
        self.tag(name);
        Ok(())
    }

    pub fn leave(&mut self) {
        self.depth -= 1;
    }

    pub fn replace_owner(&mut self, owner: &'static str) -> Option<&'static str> {
        self.owner.replace(owner)
    }
    pub fn replace_owner_option(&mut self, owner: Option<&'static str>) {
        self.owner = owner;
    }
    pub fn replace_state(&mut self, state: &'static str) -> Option<&'static str> {
        self.state.replace(state)
    }
    pub fn replace_state_option(&mut self, state: Option<&'static str>) {
        self.state = state;
    }

    pub fn definition(&mut self, _: usize) -> Result<(), CausalError> {
        Err(CausalError::UnknownDefinition)
    }

    fn definition_key(&mut self, key: &str, pointer: usize) -> Result<(), CausalError> {
        let Some(entries) = self.catalog.bindings.get(key) else {
            return Err(CausalError::UnknownDefinition);
        };
        let Some((_, canonical)) = entries.iter().find(|(entry_ptr, _)| *entry_ptr == pointer)
        else {
            return Err(CausalError::UnknownDefinition);
        };
        self.tag("definition");
        self.tag(canonical);
        Ok(())
    }

    pub fn definition_named(&mut self, role: &str, pointer: usize) -> Result<(), CausalError> {
        let key = match (self.owner, self.state, role) {
            (Some(owner), _, "after_death") => format!("monster/{owner}/after_death"),
            (Some(owner), Some(state), "effect") => format!("monster/{owner}/{state}/effect"),
            (None, None, role) => role.to_owned(),
            _ => return Err(CausalError::UnknownDefinition),
        };
        self.definition_key(&key, pointer)
    }

    pub fn predicate(&mut self, kind: &str, pointer: usize) -> Result<(), CausalError> {
        let (Some(owner), Some(state), Some(index)) = (self.owner, self.state, self.sequence_index)
        else {
            return Err(CausalError::UnknownDefinition);
        };
        self.definition_key(
            &format!("monster/{owner}/{state}/condition/{index}/{kind}"),
            pointer,
        )
    }

    pub fn sequence<'v, T: CausalHash + 'v>(
        &mut self,
        len: usize,
        values: impl IntoIterator<Item = &'v T>,
    ) -> Result<(), CausalError> {
        self.tag("sequence");
        len.causal_feed(self)?;
        for (index, value) in values.into_iter().enumerate() {
            let previous = self.sequence_index.replace(index);
            let result = value.causal_feed(self);
            self.sequence_index = previous;
            result?;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<u8>, CausalError> {
        if self.failed {
            Err(CausalError::OutputLimit)
        } else {
            Ok(self.bytes)
        }
    }
}

pub trait CausalHash {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError>;
}

macro_rules! integers {
    ($($ty:ty),*) => {$(
        impl CausalHash for $ty {
            fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
                writer.tag(stringify!($ty)); writer.bytes(&self.to_le_bytes()); Ok(())
            }
        }
    )*};
}
integers!(u8, u16, u32, u64, u128, i8, i16, i32, i64, i128);

impl CausalHash for usize {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.tag("usize");
        writer.bytes(&(*self as u64).to_le_bytes());
        Ok(())
    }
}
impl CausalHash for isize {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.tag("isize");
        writer.bytes(&(*self as i64).to_le_bytes());
        Ok(())
    }
}
impl CausalHash for bool {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.tag("bool");
        writer.bytes(&[u8::from(*self)]);
        Ok(())
    }
}
impl CausalHash for char {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.tag("char");
        (*self as u32).causal_feed(writer)
    }
}
impl CausalHash for f32 {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.tag("f32-bits");
        writer.bytes(&self.to_bits().to_le_bytes());
        Ok(())
    }
}
impl CausalHash for f64 {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.tag("f64-bits");
        writer.bytes(&self.to_bits().to_le_bytes());
        Ok(())
    }
}
impl CausalHash for str {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.tag("str");
        writer.tag(self);
        Ok(())
    }
}
impl CausalHash for String {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        self.as_str().causal_feed(writer)
    }
}
impl CausalHash for () {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.tag("unit");
        Ok(())
    }
}
impl<T: CausalHash + ?Sized> CausalHash for &T {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        (*self).causal_feed(writer)
    }
}
impl<T: CausalHash + ?Sized> CausalHash for Box<T> {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        (**self).causal_feed(writer)
    }
}
impl<T: CausalHash + ?Sized> CausalHash for Arc<T> {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        (**self).causal_feed(writer)
    }
}
impl<T: CausalHash> CausalHash for Option<T> {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        match self {
            Some(value) => {
                writer.tag("Some");
                value.causal_feed(writer)
            }
            None => {
                writer.tag("None");
                Ok(())
            }
        }
    }
}
impl<T: CausalHash> CausalHash for [T] {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.sequence(self.len(), self.iter())
    }
}
impl<T: CausalHash, const N: usize> CausalHash for [T; N] {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        self.as_slice().causal_feed(writer)
    }
}
impl<T: CausalHash> CausalHash for Vec<T> {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        self.as_slice().causal_feed(writer)
    }
}
impl<A: smallvec::Array> CausalHash for smallvec::SmallVec<A>
where
    A::Item: CausalHash,
{
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        self.as_slice().causal_feed(writer)
    }
}
impl<K: CausalHash, V: CausalHash> CausalHash for BTreeMap<K, V> {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.tag("map");
        self.len().causal_feed(writer)?;
        for (key, value) in self {
            key.causal_feed(writer)?;
            value.causal_feed(writer)?;
        }
        Ok(())
    }
}
impl<T: CausalHash> CausalHash for BTreeSet<T> {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.tag("set");
        self.len().causal_feed(writer)?;
        for value in self {
            value.causal_feed(writer)?;
        }
        Ok(())
    }
}
macro_rules! nonzero {
    ($($ty:ty),*) => {$(impl CausalHash for $ty {
        fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> { self.get().causal_feed(writer) }
    })*};
}
nonzero!(NonZeroU16, NonZeroU32, NonZeroU64, NonZeroUsize);
macro_rules! tuples {
    ($(($($name:ident),+)),*) => {$(impl<$($name: CausalHash),+> CausalHash for ($($name,)+) {
        fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
            writer.tag("tuple");
            #[allow(non_snake_case)] let ($($name,)+) = self;
            $($name.causal_feed(writer)?;)+ Ok(())
        }
    })*};
}
tuples!((A), (A, B), (A, B, C), (A, B, C, D), (A, B, C, D, E));

impl CausalHash for crate::monster_ai::EffectFn {
    fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
        writer.definition(*self as usize)
    }
}
