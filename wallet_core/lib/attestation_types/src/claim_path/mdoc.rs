use std::fmt::Display;
use std::fmt::Formatter;

use derive_more::Constructor;
use derive_more::Display;
use serde::Deserialize;
use serde::Serialize;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

use super::ClaimPath;
use super::ClaimsPathPointerWire;
use super::TypedClaimsPathPointer;
use super::display_path;

/// Claims path pointer into an mdoc, following [OpenID4VCI App. C.2]: a namespace and a data element identifier,
/// followed by nested path components.
///
/// [OpenID4VCI App. C.2]: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#appendix-C.2
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "ClaimsPathPointerWire", into = "ClaimsPathPointerWire")]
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

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MdocClaimsPathPointerError {
    #[error("claims path pointer does not start with a namespace: {}", display_path(.0.as_slice()))]
    NoLeadingNamespace(VecNonEmpty<ClaimPath>),

    #[error(
        "claims path pointer does not have a data element identifier after the namespace: {}",
        display_path(.0.as_slice())
    )]
    NoDataElement(VecNonEmpty<ClaimPath>),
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

    /// Convert to a generic claim path.
    pub fn to_vec_nonempty(&self) -> VecNonEmpty<ClaimPath> {
        let mut path = vec_nonempty![
            ClaimPath::SelectByKey(self.namespace.clone()),
            ClaimPath::SelectByKey(self.data_element.clone())
        ];
        path.extend(self.components.iter().cloned().map(ClaimPath::from));
        path
    }

    /// Convert to the elements of a generic claim path.
    pub fn to_vec(&self) -> Vec<ClaimPath> {
        self.to_vec_nonempty().into_inner()
    }

    /// Convert into a generic claim path.
    pub fn into_vec_nonempty(self) -> VecNonEmpty<ClaimPath> {
        let mut path = vec_nonempty![
            ClaimPath::SelectByKey(self.namespace),
            ClaimPath::SelectByKey(self.data_element)
        ];
        path.extend(self.components.into_iter().map(ClaimPath::from));
        path
    }
}

impl Display for MdocClaimsPathPointer {
    /// Formats the pointer as a comma-separated list in brackets, e.g. `[namespace, data_element, key, -1, null]`, for
    /// error reporting only. Keys are not quoted, so a key containing `, ` or `]`, or a key such as `null` or `0`, is
    /// ambiguous.
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&display_path(self.to_vec_nonempty().as_slice()))
    }
}

impl TryFrom<VecNonEmpty<ClaimPath>> for MdocClaimsPathPointer {
    type Error = MdocClaimsPathPointerError;

    fn try_from(value: VecNonEmpty<ClaimPath>) -> Result<Self, Self::Error> {
        match value.as_slice() {
            [
                ClaimPath::SelectByKey(namespace),
                ClaimPath::SelectByKey(data_element),
                components @ ..,
            ] => Ok(Self {
                namespace: namespace.clone(),
                data_element: data_element.clone(),
                components: components.iter().cloned().map(MdocPathComponent::from).collect(),
            }),
            [ClaimPath::SelectByKey(_), ..] => Err(MdocClaimsPathPointerError::NoDataElement(value)),
            _ => Err(MdocClaimsPathPointerError::NoLeadingNamespace(value)),
        }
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

impl TypedClaimsPathPointer for MdocClaimsPathPointer {
    fn to_vec_nonempty(&self) -> VecNonEmpty<ClaimPath> {
        Self::to_vec_nonempty(self)
    }

    fn into_vec_nonempty(self) -> VecNonEmpty<ClaimPath> {
        Self::into_vec_nonempty(self)
    }
}

impl TryFrom<ClaimsPathPointerWire> for MdocClaimsPathPointer {
    type Error = MdocClaimsPathPointerError;

    fn try_from(ClaimsPathPointerWire(path): ClaimsPathPointerWire) -> Result<Self, Self::Error> {
        Self::try_from(path)
    }
}

impl From<MdocClaimsPathPointer> for ClaimsPathPointerWire {
    fn from(value: MdocClaimsPathPointer) -> Self {
        Self(value.into_vec_nonempty())
    }
}

/// Claims path pointer into an mdoc in a presentation request, following [OpenID4VP §7.2]: exactly a namespace and a
/// data element identifier.
///
/// [OpenID4VP §7.2]: https://openid.net/specs/openid-4-verifiable-presentations-1_0.html#section-7.2
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Constructor, Display)]
#[display("[{namespace}, {data_element}]")]
#[serde(try_from = "ClaimsPathPointerWire", into = "ClaimsPathPointerWire")]
pub struct MdocDataElementPath {
    namespace: String,
    data_element: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "claims path pointer does not consist of a namespace and a data element identifier: {}",
    display_path(.0.as_slice())
)]
pub struct MdocDataElementPathError(pub VecNonEmpty<ClaimPath>);

impl MdocDataElementPath {
    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    pub fn data_element(&self) -> &str {
        &self.data_element
    }

    /// Convert to a generic claim path.
    pub fn to_vec_nonempty(&self) -> VecNonEmpty<ClaimPath> {
        vec_nonempty![
            ClaimPath::SelectByKey(self.namespace.clone()),
            ClaimPath::SelectByKey(self.data_element.clone())
        ]
    }

    /// Convert into a generic claim path.
    pub fn into_vec_nonempty(self) -> VecNonEmpty<ClaimPath> {
        vec_nonempty![
            ClaimPath::SelectByKey(self.namespace),
            ClaimPath::SelectByKey(self.data_element)
        ]
    }
}

impl TryFrom<VecNonEmpty<ClaimPath>> for MdocDataElementPath {
    type Error = MdocDataElementPathError;

    fn try_from(value: VecNonEmpty<ClaimPath>) -> Result<Self, Self::Error> {
        match value.as_slice() {
            [ClaimPath::SelectByKey(namespace), ClaimPath::SelectByKey(data_element)] => {
                Ok(Self::new(namespace.clone(), data_element.clone()))
            }
            _ => Err(MdocDataElementPathError(value)),
        }
    }
}

impl TryFrom<ClaimsPathPointerWire> for MdocDataElementPath {
    type Error = MdocDataElementPathError;

    fn try_from(ClaimsPathPointerWire(path): ClaimsPathPointerWire) -> Result<Self, Self::Error> {
        Self::try_from(path)
    }
}

impl From<MdocDataElementPath> for ClaimsPathPointerWire {
    fn from(value: MdocDataElementPath) -> Self {
        Self(value.into_vec_nonempty())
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
    use super::MdocDataElementPath;
    use super::MdocDataElementPathError;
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
    fn test_mdoc_claims_path_pointer_try_from_error(
        #[case] json: Value,
        #[case] expected: fn(VecNonEmpty<ClaimPath>) -> MdocClaimsPathPointerError,
    ) {
        let path = serde_json::from_value::<VecNonEmpty<ClaimPath>>(json).unwrap();
        let error = MdocClaimsPathPointer::try_from(path.clone()).unwrap_err();
        assert_eq!(error, expected(path));
    }

    #[test]
    fn test_mdoc_claims_path_pointer_error_display() {
        let error = MdocClaimsPathPointer::try_from(
            serde_json::from_value::<VecNonEmpty<ClaimPath>>(json!(["namespace", 0])).unwrap(),
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "claims path pointer does not have a data element identifier after the namespace: [namespace, 0]"
        );
    }

    #[rstest]
    #[case::data_element(json!(["namespace", "data_element"]), "[namespace, data_element]")]
    #[case::nested(
        json!(["namespace", "data_element", "key", -1, null]),
        "[namespace, data_element, key, -1, null]"
    )]
    fn test_mdoc_claims_path_pointer_display(#[case] json: Value, #[case] expected: &str) {
        let path: MdocClaimsPathPointer = serde_json::from_value(json).unwrap();
        assert_eq!(path.to_string(), expected);
    }

    #[test]
    fn test_mdoc_data_element_path_serde() {
        let json = json!(["namespace", "data_element"]);

        let path: MdocDataElementPath = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(
            path,
            MdocDataElementPath::new(String::from("namespace"), String::from("data_element"))
        );
        assert_eq!(path.to_string(), "[namespace, data_element]");
        assert_eq!(serde_json::to_value(path).unwrap(), json);
    }

    #[rstest]
    #[case::namespace_only(json!(["namespace"]))]
    #[case::nested(json!(["namespace", "data_element", "key"]))]
    #[case::integer_namespace(json!([0, "data_element"]))]
    #[case::wildcard_namespace(json!([null, "data_element"]))]
    #[case::integer_data_element(json!(["namespace", 0]))]
    #[case::wildcard_data_element(json!(["namespace", null]))]
    fn test_mdoc_data_element_path_try_from_error(#[case] json: Value) {
        let path = serde_json::from_value::<VecNonEmpty<ClaimPath>>(json.clone()).unwrap();

        let error = MdocDataElementPath::try_from(path.clone()).unwrap_err();
        assert_eq!(error, MdocDataElementPathError(path));

        serde_json::from_value::<MdocDataElementPath>(json).expect_err("should not deserialize");
    }

    #[test]
    fn test_mdoc_data_element_path_error_display() {
        let path = serde_json::from_value::<VecNonEmpty<ClaimPath>>(json!(["namespace", "data_element", 0])).unwrap();

        assert_eq!(
            MdocDataElementPath::try_from(path).unwrap_err().to_string(),
            "claims path pointer does not consist of a namespace and a data element identifier: [namespace, \
             data_element, 0]"
        );
    }
}
