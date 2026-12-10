use std::collections::HashSet;
use std::fmt;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::hash::Hash;
use std::num::NonZeroUsize;

use derive_more::Index;
use futures::FutureExt;
use itertools::Itertools;
use nonempty_collections::FromNonEmptyIterator;
pub use nonempty_collections::IntoNonEmptyIterator;
pub use nonempty_collections::Singleton;
pub use nonempty_collections::iter::NonEmptyIterator;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::Serializer;
use serde::de;
use serde_with::DeserializeAs;
use serde_with::OneOrMany;
use serde_with::SerializeAs;
use serde_with::formats::Format;

#[derive(Debug, thiserror::Error)]
#[error("{kind}")]
pub struct VecAtLeastNError<T> {
    inner: Vec<T>,

    #[source]
    kind: VecAtLeastNErrorKind,
}

impl<T> VecAtLeastNError<T> {
    pub fn into_kind(self) -> VecAtLeastNErrorKind {
        self.kind
    }

    pub fn into_inner(self) -> Vec<T> {
        self.inner
    }
}

#[derive(Debug, thiserror::Error)]
pub enum VecAtLeastNErrorKind {
    #[error(
        "vector does not contain least {expected} {noun}, received {received}",
        noun=if *expected == 1 { "item" } else { "items" }
    )]
    TooFewItems { received: usize, expected: usize },
    #[error("at least one item appears more than once")]
    DuplicateItems,
}

/// A macro that creates a `VecNonEmpty` from a list of expressions.
///
/// # Examples
/// ```
/// use utils::vec_nonempty;
///
/// let vec1 = vec_nonempty![1, 2, 3]; // Creates a `VecNonEmpty<i32>`
/// let vec2 = vec_nonempty![1; 3]; // Creates a `VecNonEmpty<i32>` with 3 times the element 1, similar to `vec![1; 3]`
/// ```
#[macro_export]
macro_rules! vec_nonempty {
    // Version without type parameter (relies on type inference)
    // .unwrap() requires `Debug` to be implemented for `T`, so `.unwrap_or_else` is used
    ($($x:expr),+ $(,)?) => (
        $crate::vec_at_least::VecNonEmpty::try_from(vec![$($x),+]).unwrap_or_else(|_| panic!("vec_nonempty! called with empty list"))
    );

    // Version with length parameter
    ($x:expr; $l:expr) => (
        $crate::vec_at_least::VecNonEmpty::try_from(vec![$x; $l]).unwrap_or_else(|_| panic!("vec_nonempty! called with empty list"))
    );
}

// These should cover the most common use cases of `VecAtLeastN`.
pub type VecNonEmpty<T> = VecAtLeastN<T, 1, false>;
pub type VecNonEmptyUnique<T> = VecAtLeastN<T, 1, true>;
pub type VecAtLeastTwo<T> = VecAtLeastN<T, 2, false>;
pub type VecAtLeastTwoUnique<T> = VecAtLeastN<T, 2, true>;

/// Newtype for a [`Vec<T>`] that contains at least `N` values, with optional uniqueness validation.
/// For convenience, a number of common use cases have been defined as type aliases. Note that a
/// type with an `N` value of 0 is not valid and will cause a runtime panic when constructed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Index, Serialize)]
pub struct VecAtLeastN<T, const N: usize, const UNIQUE: bool>(Vec<T>);

impl<T, const N: usize, const UNIQUE: bool> VecAtLeastN<T, N, UNIQUE> {
    fn new(inner: Vec<T>) -> Result<Self, VecAtLeastNError<T>> {
        // Unfortunately this cannot be a compile time check on N, so
        // it is checked at runtime in the type's only constructor.
        assert!(N > 0, "minimum length N must be a positive integer");

        // Check for at least N items.
        let length = inner.len();

        if length >= N {
            Ok(Self(inner))
        } else {
            Err(VecAtLeastNError {
                inner,
                kind: VecAtLeastNErrorKind::TooFewItems {
                    received: length,
                    expected: N,
                },
            })
        }
    }

    pub fn len(&self) -> NonZeroUsize {
        // Guaranteed to succeed, as N is at least 1.
        self.0.len().try_into().unwrap()
    }

    pub fn first(&self) -> &T {
        // Guaranteed to succeed, as N is at least 1.
        self.0.first().unwrap()
    }

    pub fn split_first(&self) -> (&T, &[T]) {
        // Guaranteed to succeed, as N is at least 1.
        self.0.split_first().unwrap()
    }

    pub fn into_first(self) -> T {
        // Guaranteed to succeed, as N is at least 1.
        self.0.into_iter().next().unwrap()
    }

    pub fn last(&self) -> &T {
        // Guaranteed to succeed, as N is at least 1.
        self.0.last().unwrap()
    }

    pub fn into_last(mut self) -> T {
        // Guaranteed to succeed, as N is at least 1.
        self.0.pop().unwrap()
    }

    pub fn into_inner_last(mut self) -> (Vec<T>, T) {
        let last = self.0.pop().unwrap();

        (self.0, last)
    }

    /// Reverses the order of the items in place, like [`slice::reverse()`].
    pub fn reverse(&mut self) {
        self.0.reverse();
    }

    pub fn as_slice(&self) -> &[T] {
        &self.0
    }

    pub fn into_inner(self) -> Vec<T> {
        self.0
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.0.iter()
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.0.iter_mut()
    }

    pub fn nonempty_iter(&self) -> Iter<'_, T> {
        Iter { iter: self.0.iter() }
    }

    pub fn nonempty_iter_mut(&mut self) -> IterMut<'_, T> {
        IterMut {
            inner: self.0.iter_mut(),
        }
    }
}

impl<T, const N: usize> VecAtLeastN<T, N, false> {
    pub fn insert(&mut self, index: usize, element: T) {
        self.0.insert(index, element);
    }

    pub fn push(&mut self, e: T) {
        self.0.push(e);
    }
}

impl<A, const N: usize> Extend<A> for VecAtLeastN<A, N, false> {
    fn extend<T: IntoIterator<Item = A>>(&mut self, iter: T) {
        self.0.extend(iter);
    }
}

/// Should be used as the constructor for types where the uniqueness constraint is not set.
impl<T, const N: usize> TryFrom<Vec<T>> for VecAtLeastN<T, N, false> {
    type Error = VecAtLeastNError<T>;

    fn try_from(value: Vec<T>) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

/// Should be used as the constructor for types that require uniqueness
/// among its items.  Note that this places extra trait bounds on `T`.
impl<T, const N: usize> TryFrom<Vec<T>> for VecAtLeastN<T, N, true>
where
    T: Eq + Hash,
{
    type Error = VecAtLeastNError<T>;

    fn try_from(value: Vec<T>) -> Result<Self, Self::Error> {
        // Perform the check on the number of items in the internal constructor.
        let vec_at_least = Self::new(value)?;

        // Additionally check for uniqueness.
        if !vec_at_least.0.iter().all_unique() {
            return Err(VecAtLeastNError {
                inner: vec_at_least.0,
                kind: VecAtLeastNErrorKind::DuplicateItems,
            });
        }

        Ok(vec_at_least)
    }
}

/// Create a deduplicated VecNonEmptyUnique from a VecNonEmpty.
///
/// Note: only works for N=1 since for N > 1 we cannot maintain the guarantee that
/// the vec is at least N because of the deduplication.
impl<T: Eq + Hash> From<VecNonEmpty<T>> for VecNonEmptyUnique<T> {
    fn from(value: VecNonEmpty<T>) -> Self {
        let mut seen = HashSet::with_capacity(value.len().get());
        let mask = value.iter().map(|item| seen.insert(item)).collect_vec();

        Self(
            value
                .0
                .into_iter()
                .zip(mask)
                .filter_map(|(item, keep)| keep.then_some(item))
                .collect(),
        )
    }
}

impl<T, const N: usize> From<VecAtLeastN<T, N, true>> for VecAtLeastN<T, N, false> {
    fn from(value: VecAtLeastN<T, N, true>) -> Self {
        Self(value.0)
    }
}

impl<T, const N: usize, const UNIQUE: bool> AsRef<[T]> for VecAtLeastN<T, N, UNIQUE> {
    fn as_ref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T, const N: usize, const UNIQUE: bool> From<VecAtLeastN<T, N, UNIQUE>> for Vec<T> {
    fn from(value: VecAtLeastN<T, N, UNIQUE>) -> Self {
        value.into_inner()
    }
}

impl<'de, T, const N: usize, const UNIQUE: bool> Deserialize<'de> for VecAtLeastN<T, N, UNIQUE>
where
    T: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let inner = Vec::<T>::deserialize(deserializer)?;
        let vec_at_least_n = Self::new(inner).map_err(de::Error::custom)?;

        Ok(vec_at_least_n)
    }
}

#[must_use = "non-empty iterators are lazy and do nothing unless consumed"]
#[derive(Clone)]
pub struct Iter<'a, T: 'a> {
    iter: std::slice::Iter<'a, T>,
}

impl<T> NonEmptyIterator for Iter<'_, T> {}

impl<'a, T> IntoIterator for Iter<'a, T> {
    type Item = &'a T;

    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter
    }
}

impl<T: Debug> Debug for Iter<'_, T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.iter.fmt(f)
    }
}

#[derive(Debug)]
#[must_use = "non-empty iterators are lazy and do nothing unless consumed"]
pub struct IterMut<'a, T: 'a> {
    inner: std::slice::IterMut<'a, T>,
}

impl<T> NonEmptyIterator for IterMut<'_, T> {}

impl<'a, T> IntoIterator for IterMut<'a, T> {
    type Item = &'a mut T;

    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner
    }
}

/// An owned non-empty iterator over values from an [`VecAtLeastN`].
#[derive(Clone)]
#[must_use = "non-empty iterators are lazy and do nothing unless consumed"]
pub struct IntoIter<T> {
    inner: std::vec::IntoIter<T>,
}

impl<T> NonEmptyIterator for IntoIter<T> {}

impl<T> IntoIterator for IntoIter<T> {
    type Item = T;

    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner
    }
}

impl<T: Debug> Debug for IntoIter<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.inner.fmt(f)
    }
}

impl<T, const N: usize, const UNIQUE: bool> IntoNonEmptyIterator for VecAtLeastN<T, N, UNIQUE> {
    type IntoNEIter = IntoIter<T>;

    fn into_nonempty_iter(self) -> Self::IntoNEIter {
        IntoIter {
            inner: self.0.into_iter(),
        }
    }
}

impl<'a, T, const N: usize, const UNIQUE: bool> IntoNonEmptyIterator for &'a VecAtLeastN<T, N, UNIQUE> {
    type IntoNEIter = Iter<'a, T>;

    fn into_nonempty_iter(self) -> Self::IntoNEIter {
        self.nonempty_iter()
    }
}

impl<T, const N: usize, const UNIQUE: bool> IntoIterator for VecAtLeastN<T, N, UNIQUE> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, T, const N: usize, const UNIQUE: bool> IntoIterator for &'a VecAtLeastN<T, N, UNIQUE> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, T, const N: usize, const UNIQUE: bool> IntoIterator for &'a mut VecAtLeastN<T, N, UNIQUE> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl<T> FromNonEmptyIterator<T> for VecNonEmpty<T> {
    fn from_nonempty_iter<I>(iter: I) -> Self
    where
        I: IntoNonEmptyIterator<Item = T>,
    {
        VecNonEmpty::new(iter.into_iter().collect::<Vec<_>>())
            // .unwrap() requires `Debug` to be implemented for `T`, so `.unwrap_or_else` is used
            .unwrap_or_else(|_| panic!("NonEmptyIterator produces empty iterator"))
    }
}

impl<T: Eq + Hash> FromNonEmptyIterator<T> for VecNonEmptyUnique<T> {
    fn from_nonempty_iter<I>(iter: I) -> Self
    where
        I: IntoNonEmptyIterator<Item = T>,
    {
        VecNonEmpty::new(iter.into_iter().collect::<Vec<_>>())
            // .unwrap() requires `Debug` to be implemented for `T`, so `.unwrap_or_else` is used
            .unwrap_or_else(|_| panic!("NonEmptyIterator produces empty iterator"))
            .into()
    }
}

// A type that can be instantiated via a single item
// <https://docs.rs/nonempty-collections/1.1.0/nonempty_collections/trait.Singleton.html>
impl<T> Singleton for VecNonEmpty<T> {
    type Item = T;

    fn singleton(item: Self::Item) -> Self {
        vec_nonempty![item]
    }
}

// A type that can be instantiated via a single item
// <https://docs.rs/nonempty-collections/1.1.0/nonempty_collections/trait.Singleton.html>
impl<T> Singleton for VecNonEmptyUnique<T> {
    type Item = T;

    fn singleton(item: Self::Item) -> Self {
        VecNonEmptyUnique::new(vec![item]).unwrap_or_else(|_| panic!("singleton should never fail"))
    }
}

// The trait implementations below allow this type to be used in combination
// with `serde_with` by specifying a `#[serde_as(as = "Vec<T>")]` macro.

impl<T, U, const N: usize, const UNIQUE: bool> SerializeAs<VecAtLeastN<T, N, UNIQUE>> for Vec<U>
where
    U: SerializeAs<T>,
{
    fn serialize_as<S>(source: &VecAtLeastN<T, N, UNIQUE>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        // Use the `SerializeAs<Vec<T>> for Vec<U>` trait implementation.
        Vec::<U>::serialize_as(&source.0, serializer)
    }
}

impl<'de, T, U, const N: usize> DeserializeAs<'de, VecAtLeastN<T, N, false>> for Vec<U>
where
    U: DeserializeAs<'de, T>,
{
    fn deserialize_as<D>(deserializer: D) -> Result<VecAtLeastN<T, N, false>, D::Error>
    where
        D: Deserializer<'de>,
    {
        // Use the `DeserializeAs<'de, Vec<T>> for Vec<U>` trait implementation.
        let vec: Vec<T> = Vec::<U>::deserialize_as(deserializer)?;
        let vec_at_least = vec.try_into().map_err(de::Error::custom)?;

        Ok(vec_at_least)
    }
}

impl<'de, T, U, const N: usize> DeserializeAs<'de, VecAtLeastN<T, N, true>> for Vec<U>
where
    T: Eq + Hash,
    U: DeserializeAs<'de, T>,
{
    fn deserialize_as<D>(deserializer: D) -> Result<VecAtLeastN<T, N, true>, D::Error>
    where
        D: Deserializer<'de>,
    {
        // Use the `DeserializeAs<'de, Vec<T>> for Vec<U>` trait implementation.
        let vec: Vec<T> = Vec::<U>::deserialize_as(deserializer)?;
        let vec_at_least = vec.try_into().map_err(de::Error::custom)?;

        Ok(vec_at_least)
    }
}

impl<T, U, F, const N: usize, const UNIQUE: bool> SerializeAs<VecAtLeastN<T, N, UNIQUE>> for OneOrMany<U, F>
where
    F: Format,
    Self: SerializeAs<Vec<T>>,
{
    fn serialize_as<S>(source: &VecAtLeastN<T, N, UNIQUE>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        <Self as SerializeAs<Vec<T>>>::serialize_as(&source.0, serializer)
    }
}

impl<'de, T, U, F, const N: usize, const UNIQUE: bool> DeserializeAs<'de, VecAtLeastN<T, N, UNIQUE>> for OneOrMany<U, F>
where
    F: Format,
    Self: DeserializeAs<'de, Vec<T>>,
    VecAtLeastN<T, N, UNIQUE>: TryFrom<Vec<T>, Error = VecAtLeastNError<T>>,
{
    fn deserialize_as<D>(deserializer: D) -> Result<VecAtLeastN<T, N, UNIQUE>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let vec: Vec<T> = <Self as DeserializeAs<'de, Vec<T>>>::deserialize_as(deserializer)?;
        vec.try_into().map_err(de::Error::custom)
    }
}

#[must_use = "non-empty iterators are lazy and do nothing unless consumed"]
pub struct RepeatN<T: Clone> {
    inner: std::iter::RepeatN<T>,
}

pub fn repeat_n<T: Clone>(value: T, count: NonZeroUsize) -> RepeatN<T> {
    RepeatN {
        inner: std::iter::repeat_n(value, count.get()),
    }
}

impl<T: Clone> NonEmptyIterator for RepeatN<T> {}

impl<T: Clone> IntoIterator for RepeatN<T> {
    type Item = T;

    type IntoIter = std::iter::RepeatN<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner
    }
}

impl<T: Clone + Debug> Debug for RepeatN<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.inner.fmt(f)
    }
}

/// Like [`futures::future::try_join_all`], but for a non-empty collection of futures, so that the result is
/// non-empty as well. The outputs are in the same order as the futures.
///
/// Like [`futures::future::try_join_all`], this consumes the iterator before returning, so that the returned future
/// does not contain it. The returned future is therefore `Send` if the futures are, even if the iterator is not.
pub fn try_join_all<I, F, T, E>(futures: I) -> impl Future<Output = Result<VecNonEmpty<T>, E>>
where
    I: IntoNonEmptyIterator<Item = F>,
    F: Future<Output = Result<T, E>>,
{
    let (first, rest) = futures.into_nonempty_iter().next();
    let joined = futures::future::try_join(first, futures::future::try_join_all(rest));

    async move {
        let (first, rest) = joined.await?;

        let mut outputs = VecNonEmpty::singleton(first);
        outputs.extend(rest);

        Ok(outputs)
    }
}

/// Like [`futures::future::select_ok`], but for a non-empty collection of futures, so that there is at least one
/// error when none of the futures succeeds. The futures run concurrently and the output of the first one to succeed is
/// returned, which drops the others. If all of them fail, their errors are returned in the same order as the futures,
/// so that this order does not depend on the order in which the futures complete.
///
/// This is [`try_join_all`] with the output and error of every future swapped, so that joining stops at the first
/// output and otherwise collects the errors. Note that for a large number of futures, or when the iterator does not
/// provide an upper bound in its `size_hint()`, [`futures::future::try_join_all`] returns the results of the futures
/// in order. An output is then only returned once all of the futures before it have completed, which can be later than
/// the first output and can be that of another future.
///
/// Like [`try_join_all`], this consumes the iterator before returning, so that the returned future does not contain
/// it. The returned future is therefore `Send` if the futures are, even if the iterator is not.
pub fn select_ok<I, F, T, E>(futures: I) -> impl Future<Output = Result<T, VecNonEmpty<E>>>
where
    I: IntoNonEmptyIterator<Item = F>,
    F: Future<Output = Result<T, E>>,
{
    let joined = try_join_all(futures.into_nonempty_iter().map(|future| future.map(swap_result)));

    async move { swap_result(joined.await) }
}

fn swap_result<T, E>(result: Result<T, E>) -> Result<E, T> {
    match result {
        Ok(output) => Err(output),
        Err(error) => Ok(error),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::HashSet;
    use std::future::pending;
    use std::future::ready;
    use std::num::NonZeroUsize;
    use std::panic;
    use std::rc::Rc;
    use std::time::Duration;

    use nonempty_collections::IntoNonEmptyIterator;
    use nonempty_collections::NonEmptyIterator;
    use rstest::rstest;
    use serde_json::Value;
    use serde_json::json;
    use serde_with::OneOrMany;
    use serde_with::serde_as;
    use tokio::time::Instant;
    use tokio::time::sleep;
    use tokio::time::timeout;

    use super::VecAtLeastN;
    use super::VecAtLeastTwo;
    use super::VecAtLeastTwoUnique;
    use super::VecNonEmpty;
    use super::VecNonEmptyUnique;
    use super::repeat_n;
    use super::select_ok;
    use super::try_join_all;

    #[test]
    #[should_panic]
    fn test_vec_at_least_n0_panic() {
        let _ = VecAtLeastN::<(), 0, false>::try_from(vec![]);
    }

    #[test]
    #[should_panic]
    fn test_vec_at_least_n0_unique_panic() {
        let _ = VecAtLeastN::<(), 0, true>::try_from(vec![]);
    }

    #[rstest]
    #[case(vec![], false)]
    #[case(vec![1], true)]
    #[case(vec![1, 2], true)]
    #[case(vec![1, 2, 3], true)]
    fn test_vec_nonempty(#[case] input: Vec<usize>, #[case] expected_is_ok: bool) {
        let vec = VecNonEmpty::try_from(input);

        assert_eq!(vec.is_ok(), expected_is_ok);
    }

    #[test]
    fn test_vec_nonempty_deserialize() {
        let result = serde_json::from_value::<VecNonEmpty<()>>(json!([]));

        assert!(result.is_err());
    }

    #[test]
    fn test_vec_non_empty_to_vec_non_empty_unique_and_back() {
        let vec = vec_nonempty![1, 2, 2, 3, 3];
        let vec_unique: VecNonEmptyUnique<_> = vec.into();
        assert_eq!(vec_unique.0, vec![1, 2, 3]);
        assert_eq!(vec_nonempty![1, 2, 3], vec_unique.into());
    }

    #[test]
    fn test_vec_nonempty_macro() {
        let uints = vec_nonempty![1; 3];
        assert_eq!(3, uints.len().get());
        assert_eq!(vec![1, 1, 1], uints.0);

        let str_slices = vec_nonempty!["a", "b"];
        assert_eq!("a", *str_slices.first());

        #[derive(Debug, PartialEq)]
        struct Test {
            x: usize,
        }
        let tests = vec_nonempty![Test { x: 1 }];
        assert_eq!(Test { x: 1 }, *tests.first());
    }

    #[rstest]
    #[case(vec![], false)]
    #[case(vec![1], false)]
    #[case(vec![1, 2], true)]
    #[case(vec![1, 2, 3], true)]
    #[case(vec![1, 1], true)]
    #[case(vec![1, 2, 1], true)]
    fn test_vec_at_least_two(#[case] input: Vec<usize>, #[case] expected_is_ok: bool) {
        let vec = VecAtLeastTwo::try_from(input);

        assert_eq!(vec.is_ok(), expected_is_ok);
    }

    #[rstest]
    #[case(vec![], false)]
    #[case(vec![1], false)]
    #[case(vec![1, 2], true)]
    #[case(vec![1, 2, 3], true)]
    #[case(vec![1, 1], false)]
    #[case(vec![1, 2, 1], false)]
    fn test_vec_at_least_two_unique(#[case] input: Vec<usize>, #[case] expected_is_ok: bool) {
        let vec = VecAtLeastTwoUnique::try_from(input);

        assert_eq!(vec.is_ok(), expected_is_ok);
    }

    #[test]
    fn test_vec_nonempty_index() {
        let vec = vec_nonempty![1, 2, 3];
        assert_eq!(vec[0], 1);
        assert_eq!(vec[1], 2);
        assert_eq!(vec[2], 3);
        let out_of_bounds = panic::catch_unwind(|| assert_eq!(vec[3], 3));
        assert!(out_of_bounds.is_err());
    }

    #[test]
    fn test_vec_nonempty_split_first() {
        assert_eq!(vec_nonempty![1].split_first(), (&1, [].as_slice()));
        assert_eq!(vec_nonempty![1, 2, 3].split_first(), (&1, [2, 3].as_slice()));
    }

    #[rstest]
    #[case::single(vec_nonempty![1], vec_nonempty![1])]
    #[case::multiple(vec_nonempty![1, 2, 3], vec_nonempty![3, 2, 1])]
    fn test_vec_nonempty_reverse(#[case] mut vec: VecNonEmpty<usize>, #[case] expected: VecNonEmpty<usize>) {
        vec.reverse();

        assert_eq!(vec, expected);
    }

    #[test]
    fn test_nonempty_iter() {
        let vec = vec_nonempty![1, 2, 3];
        let iter = vec.nonempty_iter();
        let (first, mut rest_iter) = iter.next();
        assert_eq!(first, &1);
        assert_eq!(rest_iter.next(), Some(&2));
        assert_eq!(rest_iter.next(), Some(&3));
        assert_eq!(rest_iter.next(), None);
    }

    #[test]
    fn test_into_nonempty_iter() {
        let vec = vec_nonempty![1, 2, 3];
        let iter = vec.into_nonempty_iter();
        let (first, mut rest_iter) = iter.next();
        assert_eq!(first, 1);
        assert_eq!(rest_iter.next(), Some(2));
        assert_eq!(rest_iter.next(), Some(3));
        assert_eq!(rest_iter.next(), None);
    }

    #[test]
    fn test_nonempty_iter_map() {
        let vec = vec_nonempty![1, 2, 3];

        let incremented_vec = vec.nonempty_iter().map(|x| x + 1).collect::<VecNonEmpty<_>>();
        assert_eq!(incremented_vec, vec_nonempty![2, 3, 4]);

        let incremented_vec = vec.nonempty_iter().map(|x| x + 1).collect::<Vec<_>>();
        assert_eq!(incremented_vec, vec![2, 3, 4]);

        let incremented_set = vec.nonempty_iter().map(|x| x + 1).collect::<HashSet<_>>();
        assert_eq!(incremented_set, HashSet::from([2, 3, 4]));

        let into_vec = vec.into_nonempty_iter().collect::<VecNonEmpty<_>>();
        assert_eq!(into_vec, vec_nonempty![1, 2, 3]);
    }

    #[test]
    fn test_nonempty_iter_fold() {
        let vec = vec_nonempty![1, 2, 3];
        assert_eq!(6, vec.nonempty_iter().fold(0, |acc, x| acc + x));
    }

    #[test]
    fn test_repeat_n() {
        let repeated = repeat_n("item", NonZeroUsize::new(3).unwrap())
            .into_iter()
            .collect::<Vec<_>>();

        assert_eq!(repeated, vec!["item", "item", "item"]);
    }

    #[test]
    fn test_repeat_n_is_nonempty_iterator() {
        let repeated = repeat_n(42, NonZeroUsize::MIN).collect::<VecNonEmpty<_>>();

        assert_eq!(repeated, vec_nonempty![42]);
    }

    #[test]
    fn test_repeat_n_zips_with_nonempty_iterator() {
        let vec = vec_nonempty![1, 2, 3];

        let zipped = vec
            .into_nonempty_iter()
            .zip(repeat_n("item", NonZeroUsize::new(3).unwrap()))
            .collect::<VecNonEmpty<_>>();

        assert_eq!(zipped, vec_nonempty![(1, "item"), (2, "item"), (3, "item")]);
    }

    #[test]
    fn test_repeat_n_does_not_clone_last_item() {
        #[derive(Debug)]
        struct CloneCounter {
            clone_count: Rc<Cell<usize>>,
        }

        impl Clone for CloneCounter {
            fn clone(&self) -> Self {
                self.clone_count.set(self.clone_count.get() + 1);

                Self {
                    clone_count: Rc::clone(&self.clone_count),
                }
            }
        }

        let clone_count = Rc::new(Cell::new(0));
        let item = CloneCounter {
            clone_count: Rc::clone(&clone_count),
        };

        let repeated = repeat_n(item, NonZeroUsize::new(3).unwrap())
            .into_iter()
            .collect::<Vec<_>>();

        assert_eq!(repeated.len(), 3);
        assert_eq!(clone_count.get(), 2);
    }

    #[tokio::test]
    async fn test_try_join_all_single_future() {
        let outputs = try_join_all(vec_nonempty![ready(Ok::<_, ()>(42))]).await;

        assert_eq!(outputs, Ok(vec_nonempty![42]));
    }

    #[tokio::test]
    async fn test_try_join_all_send_with_non_send_iterator() {
        fn assert_send<T: Send>(_: &T) {}

        // The closure captures an `Rc`, so the iterator is not `Send`, but the futures it creates are.
        let offset = Rc::new(10);
        let joined = try_join_all(
            vec_nonempty![1, 2]
                .into_nonempty_iter()
                .map(move |value| ready(Ok::<_, ()>(value + *offset))),
        );

        assert_send(&joined);
        assert_eq!(joined.await, Ok(vec_nonempty![11, 12]));
    }

    #[tokio::test(start_paused = true)]
    async fn test_try_join_all_keeps_order_and_runs_concurrently() {
        let start = Instant::now();

        // The first future finishes last and the last future finishes first.
        let outputs = try_join_all(
            vec_nonempty![30, 20, 10]
                .into_nonempty_iter()
                .map(|delay_ms| async move {
                    sleep(Duration::from_millis(delay_ms)).await;

                    Ok::<_, ()>(delay_ms)
                }),
        )
        .await;

        assert_eq!(outputs, Ok(vec_nonempty![30, 20, 10]));

        // The futures ran concurrently, so joining them took as long as the slowest one.
        assert_eq!(start.elapsed(), Duration::from_millis(30));
    }

    #[rstest]
    #[case::first_fails(0)]
    #[case::middle_fails(1)]
    #[case::last_fails(2)]
    #[tokio::test(start_paused = true)]
    async fn test_try_join_all_error(#[case] failing_index: usize, #[values(true, false)] others_complete: bool) {
        let result = timeout(
            Duration::from_secs(1),
            try_join_all(vec_nonempty![0, 1, 2].into_nonempty_iter().map(|index| async move {
                if index == failing_index {
                    Err(index)
                } else if others_complete {
                    Ok(index)
                } else {
                    // If the other futures never complete, the error has to short-circuit the join.
                    pending().await
                }
            })),
        )
        .await
        .expect("try_join_all should return as soon as a future fails");

        assert_eq!(result, Err(failing_index));
    }

    #[rstest]
    #[case::ok(Ok(42), Ok(42))]
    #[case::error(Err(42), Err(vec_nonempty![42]))]
    #[tokio::test]
    async fn test_select_ok_single_future(
        #[case] future_result: Result<i32, i32>,
        #[case] expected_result: Result<i32, VecNonEmpty<i32>>,
    ) {
        let result = select_ok(vec_nonempty![ready(future_result)]).await;

        assert_eq!(result, expected_result);
    }

    #[tokio::test]
    async fn test_select_ok_send_with_non_send_iterator() {
        fn assert_send<T: Send>(_: &T) {}

        // The closure captures an `Rc`, so the iterator is not `Send`, but the futures it creates are.
        let offset = Rc::new(10);
        let selected = select_ok(
            vec_nonempty![1, 2]
                .into_nonempty_iter()
                .map(move |value| ready(Err::<(), _>(value + *offset))),
        );

        assert_send(&selected);
        assert_eq!(selected.await, Err(vec_nonempty![11, 12]));
    }

    #[rstest]
    #[case::first_succeeds(0)]
    #[case::middle_succeeds(1)]
    #[case::last_succeeds(2)]
    #[tokio::test(start_paused = true)]
    async fn test_select_ok_output(#[case] succeeding_index: usize, #[values(true, false)] others_complete: bool) {
        let result = timeout(
            Duration::from_secs(1),
            select_ok(vec_nonempty![0, 1, 2].into_nonempty_iter().map(|index| async move {
                if index == succeeding_index {
                    Ok(index)
                } else if others_complete {
                    Err(index)
                } else {
                    // If the other futures never complete, the output has to short-circuit the selection.
                    pending().await
                }
            })),
        )
        .await
        .expect("select_ok should return as soon as a future succeeds");

        assert_eq!(result, Ok(succeeding_index));
    }

    #[tokio::test(start_paused = true)]
    async fn test_select_ok_returns_first_output_to_complete() {
        let start = Instant::now();

        // The last future fails first, after which the middle future is the first to succeed.
        let result = select_ok(
            vec_nonempty![(30, true), (20, true), (10, false)]
                .into_nonempty_iter()
                .map(|(delay_ms, succeeds)| async move {
                    sleep(Duration::from_millis(delay_ms)).await;

                    if succeeds { Ok(delay_ms) } else { Err(delay_ms) }
                }),
        )
        .await;

        assert_eq!(result, Ok(20));

        // Selecting did not wait for the first future, which succeeds later.
        assert_eq!(start.elapsed(), Duration::from_millis(20));
    }

    #[tokio::test(start_paused = true)]
    async fn test_select_ok_keeps_error_order_and_runs_concurrently() {
        let start = Instant::now();

        // The last future fails first and the middle future fails last.
        let result = select_ok(
            vec_nonempty![20, 30, 10]
                .into_nonempty_iter()
                .map(|delay_ms| async move {
                    sleep(Duration::from_millis(delay_ms)).await;

                    Err::<(), _>(delay_ms)
                }),
        )
        .await;

        assert_eq!(result, Err(vec_nonempty![20, 30, 10]));

        // The futures ran concurrently, so selecting took as long as the slowest one.
        assert_eq!(start.elapsed(), Duration::from_millis(30));
    }

    #[serde_as]
    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    #[serde(transparent)]
    struct TestOneOrMany(#[serde_as(as = "OneOrMany<_>")] VecNonEmpty<i32>);

    #[test]
    fn test_serde_one_or_many_with_one() {
        let items = TestOneOrMany(vec_nonempty![1]);
        let serialized = serde_json::to_value(&items).unwrap();
        assert_eq!(json!(1), serialized);

        let deserialized = serde_json::from_value(serialized.clone()).unwrap();
        assert_eq!(items, deserialized);

        // Test same for multiple items
        let deserialized = serde_json::from_value(Value::Array(vec![serialized])).unwrap();
        assert_eq!(items, deserialized);
    }

    #[test]
    fn test_serde_one_or_many_with_many() {
        let items = TestOneOrMany(vec_nonempty![1, 2, 3]);
        let serialized = serde_json::to_value(&items).unwrap();
        assert_eq!(json!([1, 2, 3]), serialized);

        let deserialized = serde_json::from_value(serialized).unwrap();
        assert_eq!(items, deserialized);
    }
}
