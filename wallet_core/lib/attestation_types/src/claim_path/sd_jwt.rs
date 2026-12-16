use std::fmt::Display;
use std::fmt::Formatter;

use nutype::nutype;
use serde::Deserialize;
use serde::Serialize;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

use super::ArrayIndex;
use super::ClaimPath;
use super::ClaimsPathPointerWire;
use super::NegativeArrayIndexError;
use super::TypedClaimsPathPointer;
use super::display_path;

/// Name of a claim in an SD-JWT. The names `_sd` and `...` are reserved for digests of selectively disclosable claims.
#[nutype(
    validate(predicate = |name| !["...", "_sd"].contains(&name)),
    derive(Debug, Clone, TryFrom, FromStr, Into, AsRef, Display, PartialEq, Eq, Hash, Serialize, Deserialize)
)]
pub struct ClaimName(String);

impl ClaimName {
    #[inline]
    pub fn as_str(&self) -> &str {
        self.as_ref()
    }
}

/// Claims path pointer into the claims of an SD-JWT, following [OpenID4VCI App. C.1]: a top-level claim name, followed
/// by nested path components.
///
/// [OpenID4VCI App. C.1]: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#appendix-C.1
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "ClaimsPathPointerWire", into = "ClaimsPathPointerWire")]
pub struct SdJwtClaimsPathPointer {
    claim: ClaimName,
    components: Vec<SdJwtPathComponent>,
}

/// Path component of an [`SdJwtClaimsPathPointer`] after the top-level claim name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SdJwtPathComponent {
    /// Select a claim in an object.
    Key(ClaimName),

    /// Select an array element.
    Index(ArrayIndex),

    /// Select all elements of an array.
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SdJwtClaimsPathPointerError {
    #[error("claims path pointer does not start with a claim name: {}", display_path(.0.as_slice()))]
    NoLeadingClaimName(VecNonEmpty<ClaimPath>),

    #[error("negative array index in claims path pointer: {}", display_path(.0.as_slice()))]
    NegativeArrayIndex(VecNonEmpty<ClaimPath>),

    #[error("reserved claim name in claims path pointer: {}", display_path(.0.as_slice()))]
    ReservedClaimName(VecNonEmpty<ClaimPath>),
}

/// Error converting a [`ClaimPath`] into an [`SdJwtPathComponent`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SdJwtPathComponentError {
    #[error("{0}")]
    NegativeArrayIndex(#[source] NegativeArrayIndexError),

    #[error("reserved claim name: {0}")]
    ReservedClaimName(#[source] ClaimNameError),
}

impl SdJwtClaimsPathPointer {
    pub fn new(claim: ClaimName, components: Vec<SdJwtPathComponent>) -> Self {
        Self { claim, components }
    }

    pub fn claim(&self) -> &ClaimName {
        &self.claim
    }

    pub fn components(&self) -> &[SdJwtPathComponent] {
        &self.components
    }

    pub fn push(&mut self, component: SdJwtPathComponent) {
        self.components.push(component);
    }

    /// The claim name followed by the keys of all path components, if the pointer selects only by key.
    pub fn key_path(&self) -> Option<VecNonEmpty<&str>> {
        let keys = self
            .components
            .iter()
            .map(|component| match component {
                SdJwtPathComponent::Key(key) => Some(key.as_str()),
                SdJwtPathComponent::Index(_) | SdJwtPathComponent::All => None,
            })
            .collect::<Option<Vec<_>>>()?;

        let mut key_path = vec_nonempty![self.claim.as_str()];
        key_path.extend(keys);
        Some(key_path)
    }

    /// Convert to a generic claim path.
    pub fn to_vec_nonempty(&self) -> VecNonEmpty<ClaimPath> {
        let mut path = vec_nonempty![ClaimPath::SelectByKey(self.claim.to_string())];
        path.extend(self.components.iter().cloned().map(ClaimPath::from));
        path
    }

    /// Convert to the elements of a generic claim path.
    pub fn to_vec(&self) -> Vec<ClaimPath> {
        self.to_vec_nonempty().into_inner()
    }

    /// Convert into a generic claim path.
    pub fn into_vec_nonempty(self) -> VecNonEmpty<ClaimPath> {
        let mut path = vec_nonempty![ClaimPath::SelectByKey(self.claim.into_inner())];
        path.extend(self.components.into_iter().map(ClaimPath::from));
        path
    }
}

impl Display for SdJwtClaimsPathPointer {
    /// Formats the pointer as a comma-separated list in brackets, e.g. `[claim, key, 0, null]`, for error reporting
    /// only. Keys are not quoted, so a key containing `, ` or `]`, or a key such as `null` or `0`, is ambiguous.
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&display_path(self.to_vec_nonempty().as_slice()))
    }
}

#[cfg(any(test, feature = "test"))]
impl SdJwtClaimsPathPointer {
    /// Create a pointer that selects only by key, for use in tests. Panics if `keys` is empty or contains a reserved
    /// claim name.
    pub fn from_keys(keys: &[&str]) -> Self {
        let (claim, keys) = keys.split_first().expect("keys should not be empty");

        Self::new(
            claim.parse().expect("claim name should not be reserved"),
            keys.iter()
                .map(|key| SdJwtPathComponent::Key(key.parse().expect("claim name should not be reserved")))
                .collect(),
        )
    }
}

impl TryFrom<VecNonEmpty<ClaimPath>> for SdJwtClaimsPathPointer {
    type Error = SdJwtClaimsPathPointerError;

    fn try_from(value: VecNonEmpty<ClaimPath>) -> Result<Self, Self::Error> {
        let [ClaimPath::SelectByKey(claim), components @ ..] = value.as_slice() else {
            return Err(SdJwtClaimsPathPointerError::NoLeadingClaimName(value));
        };
        let claim = ClaimName::try_from(claim.as_str())
            .map_err(|_| SdJwtClaimsPathPointerError::ReservedClaimName(value.clone()))?;
        let components = components
            .iter()
            .cloned()
            .map(SdJwtPathComponent::try_from)
            .collect::<Result<_, _>>()
            .map_err(|error| match error {
                SdJwtPathComponentError::NegativeArrayIndex(_) => {
                    SdJwtClaimsPathPointerError::NegativeArrayIndex(value.clone())
                }
                SdJwtPathComponentError::ReservedClaimName(_) => {
                    SdJwtClaimsPathPointerError::ReservedClaimName(value.clone())
                }
            })?;

        Ok(Self { claim, components })
    }
}

impl TryFrom<ClaimPath> for SdJwtPathComponent {
    type Error = SdJwtPathComponentError;

    fn try_from(value: ClaimPath) -> Result<Self, Self::Error> {
        match value {
            ClaimPath::SelectByKey(key) => ClaimName::try_from(key)
                .map(Self::Key)
                .map_err(SdJwtPathComponentError::ReservedClaimName),
            ClaimPath::SelectAll => Ok(Self::All),
            ClaimPath::SelectByInteger(index) => ArrayIndex::try_from(index)
                .map(Self::Index)
                .map_err(SdJwtPathComponentError::NegativeArrayIndex),
        }
    }
}

impl TypedClaimsPathPointer for SdJwtClaimsPathPointer {
    fn to_vec_nonempty(&self) -> VecNonEmpty<ClaimPath> {
        Self::to_vec_nonempty(self)
    }

    fn into_vec_nonempty(self) -> VecNonEmpty<ClaimPath> {
        Self::into_vec_nonempty(self)
    }
}

impl TryFrom<ClaimsPathPointerWire> for SdJwtClaimsPathPointer {
    type Error = SdJwtClaimsPathPointerError;

    fn try_from(ClaimsPathPointerWire(path): ClaimsPathPointerWire) -> Result<Self, Self::Error> {
        Self::try_from(path)
    }
}

impl From<SdJwtClaimsPathPointer> for ClaimsPathPointerWire {
    fn from(value: SdJwtClaimsPathPointer) -> Self {
        Self(value.into_vec_nonempty())
    }
}

impl From<SdJwtPathComponent> for ClaimPath {
    fn from(value: SdJwtPathComponent) -> Self {
        match value {
            SdJwtPathComponent::Key(key) => Self::SelectByKey(key.into_inner()),
            SdJwtPathComponent::Index(index) => Self::SelectByInteger(index.into()),
            SdJwtPathComponent::All => Self::SelectAll,
        }
    }
}

#[cfg(test)]
mod test {
    use rstest::rstest;
    use serde_json::Value;
    use serde_json::json;
    use utils::vec_at_least::VecNonEmpty;

    use super::SdJwtClaimsPathPointer;
    use super::SdJwtClaimsPathPointerError;
    use super::SdJwtPathComponent;
    use crate::claim_path::ClaimPath;

    #[rstest]
    #[case::claim(json!(["claim"]), SdJwtClaimsPathPointer::new("claim".parse().unwrap(), vec![]))]
    #[case::nested(
        json!(["claim", "key", 0, null]),
        SdJwtClaimsPathPointer::new(
            "claim".parse().unwrap(),
            vec![
                SdJwtPathComponent::Key("key".parse().unwrap()),
                SdJwtPathComponent::Index(0.try_into().unwrap()),
                SdJwtPathComponent::All,
            ],
        )
    )]
    fn test_sd_jwt_claims_path_pointer_serde(#[case] json: Value, #[case] expected: SdJwtClaimsPathPointer) {
        let path: SdJwtClaimsPathPointer = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(path, expected);
        assert_eq!(serde_json::to_value(path).unwrap(), json);
    }

    #[rstest]
    #[case::index_at_root(
        json!([0]),
        SdJwtClaimsPathPointerError::NoLeadingClaimName,
        "claims path pointer does not start with a claim name: [0]"
    )]
    #[case::wildcard_at_root(
        json!([null, "key"]),
        SdJwtClaimsPathPointerError::NoLeadingClaimName,
        "claims path pointer does not start with a claim name: [null, key]"
    )]
    #[case::negative_index(
        json!(["claim", -1]),
        SdJwtClaimsPathPointerError::NegativeArrayIndex,
        "negative array index in claims path pointer: [claim, -1]"
    )]
    #[case::nested_negative_index(
        json!(["claim", null, -2, "key"]),
        SdJwtClaimsPathPointerError::NegativeArrayIndex,
        "negative array index in claims path pointer: [claim, null, -2, key]"
    )]
    #[case::reserved_claim(
        json!(["_sd"]),
        SdJwtClaimsPathPointerError::ReservedClaimName,
        "reserved claim name in claims path pointer: [_sd]"
    )]
    #[case::reserved_key(
        json!(["claim", 0, "..."]),
        SdJwtClaimsPathPointerError::ReservedClaimName,
        "reserved claim name in claims path pointer: [claim, 0, ...]"
    )]
    fn test_sd_jwt_claims_path_pointer_try_from_error(
        #[case] json: Value,
        #[case] expected: fn(VecNonEmpty<ClaimPath>) -> SdJwtClaimsPathPointerError,
        #[case] expected_message: &str,
    ) {
        let path = serde_json::from_value::<VecNonEmpty<ClaimPath>>(json).unwrap();
        let error = SdJwtClaimsPathPointer::try_from(path.clone()).unwrap_err();
        assert_eq!(error, expected(path));
        assert_eq!(error.to_string(), expected_message);
    }

    #[rstest]
    #[case::claim(json!(["claim"]), "[claim]")]
    #[case::nested(json!(["claim", "key", 0, null]), "[claim, key, 0, null]")]
    fn test_sd_jwt_claims_path_pointer_display(#[case] json: Value, #[case] expected: &str) {
        let path: SdJwtClaimsPathPointer = serde_json::from_value(json).unwrap();
        assert_eq!(path.to_string(), expected);
    }

    #[rstest]
    #[case::claim(json!(["claim"]), Some(vec!["claim"]))]
    #[case::keys(json!(["claim", "key", "nested"]), Some(vec!["claim", "key", "nested"]))]
    #[case::index(json!(["claim", 0, "key"]), None)]
    #[case::wildcard(json!(["claim", "key", null]), None)]
    fn test_sd_jwt_claims_path_pointer_key_path(#[case] json: Value, #[case] expected: Option<Vec<&str>>) {
        let path: SdJwtClaimsPathPointer = serde_json::from_value(json).unwrap();
        assert_eq!(path.key_path().map(VecNonEmpty::into_inner), expected);
    }

    #[test]
    fn test_sd_jwt_claims_path_pointer_from_keys() {
        let path = SdJwtClaimsPathPointer::from_keys(&["place_of_birth", "locality"]);
        assert_eq!(
            serde_json::to_value(path).unwrap(),
            json!(["place_of_birth", "locality"])
        );
    }
}
