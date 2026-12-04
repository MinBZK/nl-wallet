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
}
