use serde::Deserialize;
use serde::Serialize;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

use super::ClaimPath;

/// Claims path pointer into an mdoc, following [OpenID4VCI App. C.2]: a namespace and a data element identifier,
/// followed by nested path components.
///
/// [OpenID4VCI App. C.2]: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#appendix-C.2
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "VecNonEmpty<ClaimPath>", into = "VecNonEmpty<ClaimPath>")]
pub struct MdocClaimsPathPointer {
    namespace: String,
    data_element: String,
    components: Vec<MdocPathComponent>,
}

/// Path component of an [`MdocClaimsPathPointer`] after the data element identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MdocPathComponent {
    /// Select an entry in a map by text key.
    Key(String),

    /// Select an entry in a map by integer key or, if non-negative, an array element by index.
    Integer(i64),

    /// Select all elements of an array.
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MdocClaimsPathPointerError {
    #[error("claims path pointer does not start with a namespace")]
    NoLeadingNamespace,

    #[error("claims path pointer does not have a data element identifier after the namespace")]
    NoDataElement,
}

impl MdocClaimsPathPointer {
    pub fn new(namespace: String, data_element: String, components: Vec<MdocPathComponent>) -> Self {
        Self {
            namespace,
            data_element,
            components,
        }
    }

    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    pub fn data_element(&self) -> &str {
        &self.data_element
    }

    pub fn components(&self) -> &[MdocPathComponent] {
        &self.components
    }

    pub fn push(&mut self, component: MdocPathComponent) {
        self.components.push(component);
    }
}

impl TryFrom<VecNonEmpty<ClaimPath>> for MdocClaimsPathPointer {
    type Error = MdocClaimsPathPointerError;

    fn try_from(value: VecNonEmpty<ClaimPath>) -> Result<Self, Self::Error> {
        let mut path = value.into_iter();
        let Some(ClaimPath::SelectByKey(namespace)) = path.next() else {
            return Err(MdocClaimsPathPointerError::NoLeadingNamespace);
        };
        let Some(ClaimPath::SelectByKey(data_element)) = path.next() else {
            return Err(MdocClaimsPathPointerError::NoDataElement);
        };
        let components = path.map(MdocPathComponent::from).collect();

        Ok(Self {
            namespace,
            data_element,
            components,
        })
    }
}

impl From<ClaimPath> for MdocPathComponent {
    fn from(value: ClaimPath) -> Self {
        match value {
            ClaimPath::SelectByKey(key) => Self::Key(key),
            ClaimPath::SelectByInteger(integer) => Self::Integer(integer),
            ClaimPath::SelectAll => Self::All,
        }
    }
}

impl From<MdocClaimsPathPointer> for VecNonEmpty<ClaimPath> {
    fn from(value: MdocClaimsPathPointer) -> Self {
        let mut path = vec_nonempty![
            ClaimPath::SelectByKey(value.namespace),
            ClaimPath::SelectByKey(value.data_element)
        ];
        path.extend(value.components.into_iter().map(ClaimPath::from));
        path
    }
}

impl From<MdocPathComponent> for ClaimPath {
    fn from(value: MdocPathComponent) -> Self {
        match value {
            MdocPathComponent::Key(key) => Self::SelectByKey(key),
            MdocPathComponent::Integer(integer) => Self::SelectByInteger(integer),
            MdocPathComponent::All => Self::SelectAll,
        }
    }
}

#[cfg(test)]
mod test {
    use rstest::rstest;
    use serde_json::Value;
    use serde_json::json;
    use utils::vec_at_least::VecNonEmpty;

    use super::MdocClaimsPathPointer;
    use super::MdocClaimsPathPointerError;
    use super::MdocPathComponent;
    use crate::claim_path::ClaimPath;

    #[rstest]
    #[case::data_element(
        json!(["namespace", "data_element"]),
        MdocClaimsPathPointer::new(String::from("namespace"), String::from("data_element"), vec![])
    )]
    #[case::nested(
        json!(["namespace", "data_element", "key", -1, 0, null]),
        MdocClaimsPathPointer::new(
            String::from("namespace"),
            String::from("data_element"),
            vec![
                MdocPathComponent::Key(String::from("key")),
                MdocPathComponent::Integer(-1),
                MdocPathComponent::Integer(0),
                MdocPathComponent::All,
            ],
        )
    )]
    fn test_mdoc_claims_path_pointer_serde(#[case] json: Value, #[case] expected: MdocClaimsPathPointer) {
        let path: MdocClaimsPathPointer = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(path, expected);
        assert_eq!(serde_json::to_value(path).unwrap(), json);
    }

    #[rstest]
    #[case::integer_namespace(json!([0, "data_element"]), MdocClaimsPathPointerError::NoLeadingNamespace)]
    #[case::wildcard_namespace(json!([null, "data_element"]), MdocClaimsPathPointerError::NoLeadingNamespace)]
    #[case::namespace_only(json!(["namespace"]), MdocClaimsPathPointerError::NoDataElement)]
    #[case::integer_data_element(json!(["namespace", 0]), MdocClaimsPathPointerError::NoDataElement)]
    #[case::wildcard_data_element(json!(["namespace", null, "key"]), MdocClaimsPathPointerError::NoDataElement)]
    fn test_mdoc_claims_path_pointer_try_from_error(#[case] json: Value, #[case] expected: MdocClaimsPathPointerError) {
        let error = MdocClaimsPathPointer::try_from(serde_json::from_value::<VecNonEmpty<ClaimPath>>(json).unwrap())
            .unwrap_err();
        assert_eq!(error, expected);
    }
}
