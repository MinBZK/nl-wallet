use std::fmt::Display;
use std::fmt::Formatter;

use serde::Deserialize;
use serde::Serialize;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

use super::ArrayIndex;
use super::ClaimPath;
use super::NegativeArrayIndexError;

/// Claims path pointer into the claims of an SD-JWT, following [OpenID4VCI App. C.1]: a top-level claim name, followed
/// by nested path components.
///
/// [OpenID4VCI App. C.1]: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#appendix-C.1
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "VecNonEmpty<ClaimPath>", into = "VecNonEmpty<ClaimPath>")]
pub struct SdJwtClaimsPathPointer {
    claim: String,
    components: Vec<SdJwtPathComponent>,
}

/// Path component of an [`SdJwtClaimsPathPointer`] after the top-level claim name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SdJwtPathComponent {
    /// Select a claim in an object.
    Key(String),

    /// Select an array element.
    Index(ArrayIndex),

    /// Select all elements of an array.
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SdJwtClaimsPathPointerError {
    #[error("claims path pointer does not start with a claim name")]
    NoLeadingClaimName,

    #[error("negative array index: {0}")]
    NegativeArrayIndex(i64),
}

impl SdJwtClaimsPathPointer {
    pub fn new(claim: String, components: Vec<SdJwtPathComponent>) -> Self {
        Self { claim, components }
    }

    pub fn claim(&self) -> &str {
        &self.claim
    }

    pub fn components(&self) -> &[SdJwtPathComponent] {
        &self.components
    }

    pub fn push(&mut self, component: SdJwtPathComponent) {
        self.components.push(component);
    }

    /// Convert to a generic claim path.
    pub fn to_vec_nonempty(&self) -> VecNonEmpty<ClaimPath> {
        let mut path = vec_nonempty![ClaimPath::SelectByKey(self.claim.clone())];
        path.extend(self.components.iter().cloned().map(ClaimPath::from));
        path
    }

    /// Convert to the elements of a generic claim path.
    pub fn to_vec(&self) -> Vec<ClaimPath> {
        self.to_vec_nonempty().into_inner()
    }
}

impl Display for SdJwtClaimsPathPointer {
    /// Formats the pointer as a comma-separated list in brackets, e.g. `[claim, key, 0, null]`, for error reporting
    /// only. Keys are not quoted, so a key containing `, ` or `]`, or a key such as `null` or `0`, is ambiguous.
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}", self.claim)?;
        for component in &self.components {
            match component {
                SdJwtPathComponent::Key(key) => write!(f, ", {key}")?,
                SdJwtPathComponent::Index(index) => write!(f, ", {index}")?,
                SdJwtPathComponent::All => f.write_str(", null")?,
            }
        }
        f.write_str("]")
    }
}

#[cfg(any(test, feature = "test"))]
impl SdJwtClaimsPathPointer {
    /// Create a pointer that selects only by key, for use in tests. Panics if `keys` is empty.
    pub fn from_keys(keys: &[&str]) -> Self {
        let (claim, keys) = keys.split_first().expect("keys should not be empty");

        Self::new(
            claim.to_string(),
            keys.iter()
                .map(|key| SdJwtPathComponent::Key(key.to_string()))
                .collect(),
        )
    }
}

impl TryFrom<VecNonEmpty<ClaimPath>> for SdJwtClaimsPathPointer {
    type Error = SdJwtClaimsPathPointerError;

    fn try_from(value: VecNonEmpty<ClaimPath>) -> Result<Self, Self::Error> {
        let mut path = value.into_iter();
        let Some(ClaimPath::SelectByKey(claim)) = path.next() else {
            return Err(SdJwtClaimsPathPointerError::NoLeadingClaimName);
        };
        let components = path.map(SdJwtPathComponent::try_from).collect::<Result<_, _>>()?;

        Ok(Self { claim, components })
    }
}

impl TryFrom<ClaimPath> for SdJwtPathComponent {
    type Error = SdJwtClaimsPathPointerError;

    fn try_from(value: ClaimPath) -> Result<Self, Self::Error> {
        match value {
            ClaimPath::SelectByKey(key) => Ok(Self::Key(key)),
            ClaimPath::SelectAll => Ok(Self::All),
            ClaimPath::SelectByInteger(index) => ArrayIndex::try_from(index)
                .map(Self::Index)
                .map_err(|NegativeArrayIndexError(index)| SdJwtClaimsPathPointerError::NegativeArrayIndex(index)),
        }
    }
}

impl From<SdJwtClaimsPathPointer> for VecNonEmpty<ClaimPath> {
    fn from(value: SdJwtClaimsPathPointer) -> Self {
        let mut path = vec_nonempty![ClaimPath::SelectByKey(value.claim)];
        path.extend(value.components.into_iter().map(ClaimPath::from));
        path
    }
}

impl From<SdJwtPathComponent> for ClaimPath {
    fn from(value: SdJwtPathComponent) -> Self {
        match value {
            SdJwtPathComponent::Key(key) => Self::SelectByKey(key),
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
    #[case::claim(json!(["claim"]), SdJwtClaimsPathPointer::new(String::from("claim"), vec![]))]
    #[case::nested(
        json!(["claim", "key", 0, null]),
        SdJwtClaimsPathPointer::new(
            String::from("claim"),
            vec![
                SdJwtPathComponent::Key(String::from("key")),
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
    #[case::index_at_root(json!([0]), SdJwtClaimsPathPointerError::NoLeadingClaimName)]
    #[case::wildcard_at_root(json!([null]), SdJwtClaimsPathPointerError::NoLeadingClaimName)]
    #[case::negative_index(json!(["claim", -1]), SdJwtClaimsPathPointerError::NegativeArrayIndex(-1))]
    #[case::nested_negative_index(json!(["claim", null, -2]), SdJwtClaimsPathPointerError::NegativeArrayIndex(-2))]
    fn test_sd_jwt_claims_path_pointer_try_from_error(
        #[case] json: Value,
        #[case] expected: SdJwtClaimsPathPointerError,
    ) {
        let error = SdJwtClaimsPathPointer::try_from(serde_json::from_value::<VecNonEmpty<ClaimPath>>(json).unwrap())
            .unwrap_err();
        assert_eq!(error, expected);
    }

    #[rstest]
    #[case::claim(json!(["claim"]), "[claim]")]
    #[case::nested(json!(["claim", "key", 0, null]), "[claim, key, 0, null]")]
    fn test_sd_jwt_claims_path_pointer_display(#[case] json: Value, #[case] expected: &str) {
        let path: SdJwtClaimsPathPointer = serde_json::from_value(json).unwrap();
        assert_eq!(path.to_string(), expected);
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
