use std::fmt::Display;
use std::fmt::Formatter;

use serde::Deserialize;
use serde::Serialize;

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

#[cfg(feature = "mock")]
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
