use std::fmt::Display;
use std::fmt::Formatter;

use serde::Deserialize;
use serde::Serialize;
use utils::vec_at_least::VecNonEmpty;

mod mdoc;
mod sd_jwt;

pub use mdoc::MdocClaimsPathPointer;
pub use mdoc::MdocClaimsPathPointerError;
pub use mdoc::MdocDataElementPath;
pub use mdoc::MdocDataElementPathError;
pub use mdoc::MdocPathComponent;
pub use sd_jwt::ClaimName;
pub use sd_jwt::ClaimNameError;
pub use sd_jwt::SdJwtClaimsPathPointer;
pub use sd_jwt::SdJwtClaimsPathPointerError;
pub use sd_jwt::SdJwtPathComponent;
pub use sd_jwt::SdJwtPathComponentError;

/// Element of a claims path pointer.
///
/// <https://openid.net/specs/openid-4-verifiable-presentations-1_0-28.html#name-claims-path-pointer>
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ClaimPath {
    /// Select a claim in an object.
    SelectByKey(String),

    /// Select all elements within an array.
    SelectAll,

    /// Select an array element by index (non-negative only) or, in mdoc, a CBOR map entry by integer key.
    SelectByInteger(i64),
}

impl ClaimPath {
    /// Whether `pattern` covers the entire `path`. An array wildcard covers itself and any non-negative index.
    pub fn covers(pattern: &VecNonEmpty<Self>, path: &VecNonEmpty<Self>) -> bool {
        pattern.len() == path.len()
            && pattern.iter().zip(path).all(|(pattern, step)| {
                pattern == step
                    || matches!((pattern, step), (Self::SelectAll, Self::SelectByInteger(index)) if *index >= 0)
            })
    }

    pub fn matches_key_path<'a, 'b>(
        claim_path: impl IntoIterator<Item = &'a Self>,
        key_path: impl IntoIterator<Item = &'b str>,
    ) -> bool {
        // Both closures allow the items of both iterators to be inferred as `Option<&str>` with a common lifetime, so
        // they can be compared.
        #[expect(clippy::redundant_closure, reason = "the closure is needed for lifetime inference")]
        claim_path
            .into_iter()
            .map(|path| path.try_key_path())
            .eq(key_path.into_iter().map(|key| Some(key)))
    }

    pub fn try_key_path(&self) -> Option<&str> {
        match self {
            ClaimPath::SelectByKey(key) => Some(key.as_str()),
            _ => None,
        }
    }

    pub fn try_into_key_path(self) -> Option<String> {
        match self {
            ClaimPath::SelectByKey(key) => Some(key),
            _ => None,
        }
    }
}

/// A `ClaimPath` can be converted to a string only for error reporting and testing purposes. This implementation is NOT
/// used when serializing the type. Note that output values of `null` and string consisting only of digits are
/// ambiguous.
impl Display for ClaimPath {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ClaimPath::SelectByKey(key) => write!(f, "{key}"),
            ClaimPath::SelectAll => f.write_str("null"),
            ClaimPath::SelectByInteger(index) => write!(f, "{index}"),
        }
    }
}

/// A claims path pointer of a specific credential format, for code that is generic over the format.
pub trait TypedClaimsPathPointer {
    /// Convert to a generic claim path.
    fn to_vec_nonempty(&self) -> VecNonEmpty<ClaimPath>;

    /// Convert into a generic claim path.
    fn into_vec_nonempty(self) -> VecNonEmpty<ClaimPath>;
}

/// Wire format of the per-format claims path pointers, so that converting them into a generic claim path is explicit.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct ClaimsPathPointerWire(VecNonEmpty<ClaimPath>);

/// Formats a claims path pointer as a comma-separated list in brackets, e.g. `[claim, key, 0, null]`.
fn display_path(path: &[ClaimPath]) -> String {
    let components = path.iter().map(ToString::to_string).collect::<Vec<_>>();
    format!("[{}]", components.join(", "))
}

/// Non-negative index of an array element in a claim path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, derive_more::Display)]
pub struct ArrayIndex(i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("negative array index: {0}")]
pub struct NegativeArrayIndexError(pub i64);

impl ArrayIndex {
    /// Select the element at this index, if the array has one.
    pub fn get<T>(self, array: &[T]) -> Option<&T> {
        usize::try_from(self.0).ok().and_then(|index| array.get(index))
    }

    /// Pair each element of an array with its index.
    pub fn enumerate<T>(array: &[T]) -> impl Iterator<Item = (Self, &T)> {
        // An array never has more than `isize::MAX` elements, so the index does not overflow.
        (0..).map(Self).zip(array)
    }
}

impl TryFrom<i64> for ArrayIndex {
    type Error = NegativeArrayIndexError;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        if value < 0 {
            return Err(NegativeArrayIndexError(value));
        }

        Ok(Self(value))
    }
}

impl From<ArrayIndex> for i64 {
    fn from(value: ArrayIndex) -> Self {
        value.0
    }
}

#[cfg(feature = "test")]
mod mock {
    use std::num::ParseIntError;
    use std::str::FromStr;

    use utils::vec_at_least::VecNonEmpty;

    use super::ClaimPath;

    /// Parse a `ClaimPath` entry from a string, for use in tests. Note that this makes it impossible to create a
    /// `SelectByKey` entry that contains either the string of `null` or one that consists solely of digits, optionally
    /// preceded by a minus sign.
    impl FromStr for ClaimPath {
        type Err = ParseIntError;

        fn from_str(s: &str) -> Result<Self, Self::Err> {
            match s {
                "null" => Ok(ClaimPath::SelectAll),
                s if s.strip_prefix('-').unwrap_or(s).chars().all(|c| c.is_ascii_digit()) => {
                    s.parse().map(ClaimPath::SelectByInteger)
                }
                s => Ok(ClaimPath::SelectByKey(String::from(s))),
            }
        }
    }

    impl ClaimPath {
        pub fn select_by_keys(keys: &[&str]) -> VecNonEmpty<ClaimPath> {
            keys.iter()
                .map(|key| ClaimPath::SelectByKey(String::from(*key)))
                .collect::<Vec<_>>()
                .try_into()
                .unwrap()
        }
    }
}

#[cfg(test)]
mod test {
    use rstest::rstest;
    use serde_json::Value;
    use serde_json::json;

    use super::ClaimPath;

    #[rstest]
    #[case(json!("key"), ClaimPath::SelectByKey(String::from("key")))]
    #[case(json!("-1"), ClaimPath::SelectByKey(String::from("-1")))]
    #[case(json!(null), ClaimPath::SelectAll)]
    #[case(json!(0), ClaimPath::SelectByInteger(0))]
    #[case(json!(2), ClaimPath::SelectByInteger(2))]
    #[case(json!(-1), ClaimPath::SelectByInteger(-1))]
    #[case(json!(i64::MIN), ClaimPath::SelectByInteger(i64::MIN))]
    fn test_claim_path_serde(#[case] json: Value, #[case] expected: ClaimPath) {
        let claim_path: ClaimPath = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(claim_path, expected);

        assert_eq!(serde_json::to_value(&claim_path).unwrap(), json);
    }

    #[rstest]
    #[case(json!(1.5))]
    #[case(json!(u64::MAX))]
    #[case(json!(true))]
    #[case(json!([]))]
    #[case(json!({}))]
    fn test_claim_path_deserialize_error(#[case] json: Value) {
        let _ = serde_json::from_value::<ClaimPath>(json).unwrap_err();
    }
}
