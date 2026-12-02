use std::fmt::Debug;
use std::future::Future;
use std::pin::Pin;
use std::task::Poll;
use serde::{Deserialize, Serialize, Serializer};

// PCon storage under the `no_obfuscated_pointer` feature: the data is stored
// inline, with no heap allocation and no pointer to follow.
//
// Same API and trait impls as `ObPtr` (see obfuscated_pointer.rs), so PCon
// compiles unchanged against either one. This exists to measure what the
// obfuscated pointer costs. It gives up the obfuscation: the data sits in the
// PCon itself.
#[repr(transparent)]
pub struct Inline<T> {
    t: T,
}

impl<T> Inline<T> {
    #[inline(always)]
    pub fn new(t: T) -> Self {
        Self { t }
    }

    #[inline(always)]
    pub fn get(&self) -> &T {
        &self.t
    }

    #[inline(always)]
    #[allow(dead_code)]
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.t
    }

    // Consumes and moves the content out.
    #[inline(always)]
    pub fn mov(self) -> T {
        self.t
    }
}

// Inline can be deserialized.
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Inline<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(Inline::new(T::deserialize(deserializer)?))
    }
}

// Inline can be serialized (it's ok because PCon is not serialize).
impl<T: Serialize> Serialize for Inline<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.t.serialize(serializer)
    }
}

// Cloneable if what's underneath is cloneable.
impl<T: Clone> Clone for Inline<T> {
    fn clone(&self) -> Self {
        Inline::new(self.t.clone())
    }
}

impl<T: PartialEq> PartialEq for Inline<T> {
    fn eq(&self, other: &Self) -> bool {
        self.t == other.t
    }
}

impl<T: Debug> Debug for Inline<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.t.fmt(f)
    }
}

// Can poll on futures inside Inline.
impl<T: Future + Unpin> Future for Inline<T> {
    type Output = T::Output;

    fn poll(self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.get_mut().t).poll(cx)
    }
}
