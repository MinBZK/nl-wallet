//! Data structures with which a verifier requests attributes from a holder.

use std::borrow::Cow;
use std::fmt::Debug;

use attestation_types::claim_path::ClaimPath;
use ciborium::de::Error as CiboriumError;
use ciborium::value::Value;
use coset::CoseSign1;
use indexmap::IndexMap;
use nonempty_collections::FromNonEmptyIterator;
use nonempty_collections::NEIndexMap;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::Serializer;
use serde::de::Error as _;
use serde_with::skip_serializing_none;
use url::Url;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

use crate::iso::engagement::*;
use crate::iso::mdocs::*;
use crate::utils::cose::TypedCose;
use crate::utils::serialization::CborError;
use crate::utils::serialization::CborSeq;
use crate::utils::serialization::ReaderAuthenticationString;
use crate::utils::serialization::RequiredValue;
use crate::utils::serialization::TaggedBytes;
use crate::utils::serialization::cbor_deserialize;

/// Sent by the RP to the holder to request the disclosure of attributes out of one or more mdocs.
/// For each mdoc out of which attributes are requested, a [`DocRequest`] is included.
///
/// ```cddl
/// DeviceRequest = {
///     "version" : tstr,
///     "docRequests" : [+ DocRequest],
/// }
/// ```
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRequest {
    /// Version of DeviceRequest structure
    pub version: DeviceRequestVersion,

    /// Requested documents
    pub doc_requests: VecNonEmpty<DocRequest>,

    /// This is a custom and optional field. Other implementations should ignore it.
    pub return_url: Option<Url>,
}

#[derive(thiserror::Error, Debug)]
pub enum DeviceRequestParseError {
    #[error("malformed CBOR: {0}")]
    MalformedCbor(#[source] CborError),
    #[error("invalid DeviceRequest structure: {0}")]
    InvalidStructure(#[source] CborError),
}

/// Version of [`DeviceRequest`] structure
///
/// In the currently implemented version of the spec its value shall be "1.0". If other versions are specified in the
/// future, the major version of a [`DeviceRequest`] structure shall not be higher than the major version of the device
/// engagement structure communicated by the mdoc in the same transaction.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceRequestVersion {
    #[default]
    #[serde(rename = "1.0")]
    V1_0,
}

/// Contains an array of all requested documentes, as part of a [`DeviceRequest`].
///
/// ```cddl
/// DocRequest = {
///     "itemsRequest" : ItemsRequestBytes,
///     ? "readerAuth" : ReaderAuth
/// }
/// ```
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocRequest {
    pub items_request: ItemsRequestBytes,

    /// mdoc reader authentication
    pub reader_auth: Option<ReaderAuth>,
}

/// The signature over the [`ReaderAuthentication`] structure.
///
/// ```cddl
/// ReaderAuth = COSE_Sign1
/// ```
pub type ReaderAuth = TypedCose<CoseSign1, Value>;

/// The data that the mdoc reader authenticates.
///
/// The mdoc reader shall generate this structure and calculate the signature. In order to verify the data, the mdoc
/// shall generate the structure as well and validate the signature.
///
/// ```cddl
/// ReaderAuthentication = [
///     "ReaderAuthentication",
///     SessionTranscript,
///     ItemsRequestBytes
/// ]
/// ```
pub type ReaderAuthentication<'a> = CborSeq<ReaderAuthenticationKeyed<'a>>;

/// See [`ReaderAuthentication`].
///
/// ```cddl
/// ReaderAuthenticationBytes = #6.24(bstr .cbor ReaderAuthentication)
/// ```
pub type ReaderAuthenticationBytes<'a> = TaggedBytes<ReaderAuthentication<'a>>;

/// See [`ReaderAuthentication`].
// In production code, this struct is never deserialized.
#[cfg_attr(any(test, feature = "test"), derive(Deserialize))]
#[derive(Serialize, Debug, Clone)]
pub struct ReaderAuthenticationKeyed<'a> {
    pub reader_auth_string: RequiredValue<ReaderAuthenticationString>,
    pub session_transcript: Cow<'a, SessionTranscript>,
    pub items_request_bytes: Cow<'a, ItemsRequestBytes>,
}

impl<'a> ReaderAuthenticationKeyed<'a> {
    pub fn new(session_transcript: &'a SessionTranscript, items_request_bytes: &'a ItemsRequestBytes) -> Self {
        ReaderAuthenticationKeyed {
            reader_auth_string: Default::default(),
            session_transcript: Cow::Borrowed(session_transcript),
            items_request_bytes: Cow::Borrowed(items_request_bytes),
        }
    }
}

/// Contains the [`ItemsRequest`] structure as a tagged CBOR bytestring.
///
/// ```cddl
/// ItemsRequestBytes = #6.24(bstr .cbor ItemsRequest)
/// ```
pub type ItemsRequestBytes = TaggedBytes<ItemsRequest>;

/// Requests attributes out of an mdoc of a specified doctype to be disclosed, as part of a [`DocRequest`] in a
/// [`DeviceRequest`].
///
/// ```cddl
/// ItemsRequest = {
///     "docType" : DocType,
///     "nameSpaces" : NameSpaces,
///     ? "requestInfo" : {* tstr => any}
/// }
/// ```
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemsRequest {
    /// Document type requested
    pub doc_type: DocType,
    pub name_spaces: NameSpaces,

    /// Additional information
    pub request_info: Option<IndexMap<String, Value>>,
}

impl ItemsRequest {
    pub fn claims(&self) -> impl NonEmptyIterator<Item = VecNonEmpty<ClaimPath>> {
        self.name_spaces.nonempty_iter().flat_map(|(namespace, data_elements)| {
            data_elements.nonempty_iter().map(move |(identifier, _)| {
                vec_nonempty![
                    ClaimPath::SelectByKey(namespace.clone()),
                    ClaimPath::SelectByKey(identifier.clone()),
                ]
            })
        })
    }
}

impl DeviceRequest {
    pub fn try_from_bytes(bytes: &[u8]) -> Result<Self, DeviceRequestParseError> {
        let value: Value = cbor_deserialize(bytes).map_err(DeviceRequestParseError::MalformedCbor)?;

        value.deserialized().map_err(|error| {
            DeviceRequestParseError::InvalidStructure(CborError::Deserialization(CiboriumError::Semantic(
                None,
                error.to_string(),
            )))
        })
    }

    pub fn from_doc_requests(doc_requests: VecNonEmpty<DocRequest>) -> Self {
        DeviceRequest {
            doc_requests,
            version: DeviceRequestVersion::V1_0,
            return_url: None,
        }
    }

    pub fn from_items_requests(items_requests: impl IntoNonEmptyIterator<Item = ItemsRequest>) -> Self {
        Self::from_doc_requests(
            items_requests
                .into_nonempty_iter()
                .map(|items_request| DocRequest {
                    items_request: items_request.into(),
                    reader_auth: None,
                })
                .collect(),
        )
    }
}

/// Requested data elements for each NameSpace
///
/// The attribute names that the RP wishes disclosed, grouped per namespace, as part of a [`ItemsRequest`].
///
/// ```cddl
/// NameSpaces = {
///     + NameSpace => DataElements
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameSpaces(NEIndexMap<NameSpace, DataElements>);

impl NameSpaces {
    pub fn nonempty_iter(&self) -> impl NonEmptyIterator<Item = (&NameSpace, &DataElements)> {
        self.0.nonempty_iter()
    }

    pub fn get(&self, name_space: &str) -> Option<&DataElements> {
        self.0.get(name_space)
    }
}

impl FromNonEmptyIterator<(NameSpace, DataElements)> for NameSpaces {
    fn from_nonempty_iter<I: IntoNonEmptyIterator<Item = (NameSpace, DataElements)>>(iter: I) -> Self {
        Self(iter.into_nonempty_iter().collect())
    }
}

impl Serialize for NameSpaces {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter())
    }
}

impl<'de> Deserialize<'de> for NameSpaces {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name_spaces = IndexMap::deserialize(deserializer)?;

        NEIndexMap::try_from_map(name_spaces)
            .map(Self)
            .ok_or_else(|| D::Error::invalid_length(0, &"a non-empty map"))
    }
}

/// Requested data element identifiers with intent to retain values
///
/// The attribute names that the RP wishes disclosed within a particular namespace, as part of a [`ItemsRequest`],
/// along with a boolean with which the RP can claim its intention to (not) retain the attribute value after receiving
/// and verifying it.
///
/// ```cddl
/// DataElements = {
///     + DataElementIdentifier => IntentToRetain
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataElements(NEIndexMap<DataElementIdentifier, IntentToRetain>);

impl DataElements {
    pub fn nonempty_iter(&self) -> impl NonEmptyIterator<Item = (&DataElementIdentifier, &IntentToRetain)> {
        self.0.nonempty_iter()
    }

    pub fn get(&self, data_element: &str) -> Option<&IntentToRetain> {
        self.0.get(data_element)
    }
}

impl FromNonEmptyIterator<(DataElementIdentifier, IntentToRetain)> for DataElements {
    fn from_nonempty_iter<I: IntoNonEmptyIterator<Item = (DataElementIdentifier, IntentToRetain)>>(iter: I) -> Self {
        Self(iter.into_nonempty_iter().collect())
    }
}

impl Serialize for DataElements {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter())
    }
}

impl<'de> Deserialize<'de> for DataElements {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let data_elements = IndexMap::deserialize(deserializer)?;

        NEIndexMap::try_from_map(data_elements)
            .map(Self)
            .ok_or_else(|| D::Error::invalid_length(0, &"a non-empty map"))
    }
}

///  Claimed intention of the RP to (not) retain the attribute value after receiving and verifying it, as part of
/// [`DataElements`] within a [`ItemsRequest`].
///
/// ```cddl
/// IntentToRetain = bool
/// ```
pub type IntentToRetain = bool;

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use attestation_types::claim_path::ClaimPath;
    use ciborium::value::Value;
    use rstest::rstest;
    use utils::vec_at_least::NonEmptyIterator;
    use utils::vec_at_least::VecNonEmpty;
    use utils::vec_nonempty;

    use super::DeviceRequest;
    use super::DeviceRequestParseError;
    use super::ItemsRequest;
    use crate::examples::Example;
    use crate::utils::serialization::cbor_deserialize;
    use crate::utils::serialization::cbor_serialize;

    #[test]
    fn test_device_request_try_from_bytes_reports_malformed_cbor() {
        assert_matches!(
            DeviceRequest::try_from_bytes(&[0xff]),
            Err(DeviceRequestParseError::MalformedCbor(_))
        );
    }

    #[test]
    fn test_device_request_try_from_bytes_reports_truncated_cbor_encoding() {
        assert_matches!(
            DeviceRequest::try_from_bytes(&[0x81]),
            Err(DeviceRequestParseError::MalformedCbor(_))
        );
    }

    #[test]
    fn test_device_request_try_from_bytes_reports_invalid_structure() {
        let bytes = cbor_serialize(&42u8).unwrap();

        assert_matches!(
            DeviceRequest::try_from_bytes(&bytes),
            Err(DeviceRequestParseError::InvalidStructure(_))
        );
    }

    #[test]
    fn test_device_request_try_from_bytes_reports_unsupported_version_as_invalid_structure() {
        let device_request = DeviceRequest::example();
        let bytes = cbor_serialize(&device_request).unwrap();
        let mut value: Value = cbor_deserialize(bytes.as_slice()).unwrap();
        let Value::Map(fields) = &mut value else {
            panic!("DeviceRequest should serialize as a CBOR map");
        };
        let (_, version) = fields
            .iter_mut()
            .find(|(key, _)| matches!(key, Value::Text(key) if key == "version"))
            .expect("DeviceRequest map should contain a version field");
        *version = Value::Text("1.1".to_string());

        let bytes = cbor_serialize(&value).unwrap();

        assert_matches!(
            DeviceRequest::try_from_bytes(&bytes),
            Err(DeviceRequestParseError::InvalidStructure(_))
        );
    }

    #[test]
    fn test_device_request_try_from_bytes_parses_valid_request() {
        let device_request = DeviceRequest::example();
        let bytes = cbor_serialize(&device_request).unwrap();

        assert_eq!(DeviceRequest::try_from_bytes(&bytes).unwrap(), device_request);
    }

    fn text(text: &str) -> Value {
        Value::Text(text.to_string())
    }

    fn items_request_value(name_spaces: Vec<(Value, Value)>) -> Value {
        Value::Map(vec![
            (text("docType"), text("doc_type")),
            (text("nameSpaces"), Value::Map(name_spaces)),
        ])
    }

    #[rstest]
    #[case::no_name_spaces(items_request_value(vec![]))]
    #[case::no_data_elements(items_request_value(vec![(text("name_space"), Value::Map(vec![]))]))]
    fn test_items_request_rejects_empty_maps(#[case] value: Value) {
        let bytes = cbor_serialize(&value).unwrap();

        cbor_deserialize::<ItemsRequest, _>(bytes.as_slice()).expect_err("empty maps should be rejected");
    }

    #[test]
    fn test_items_request_claims_keep_order() {
        let value = items_request_value(vec![
            (
                text("name_space_b"),
                Value::Map(vec![(text("b"), Value::Bool(false)), (text("a"), Value::Bool(true))]),
            ),
            (text("name_space_a"), Value::Map(vec![(text("c"), Value::Bool(false))])),
        ]);
        let bytes = cbor_serialize(&value).unwrap();

        let items_request: ItemsRequest = cbor_deserialize(bytes.as_slice()).unwrap();
        let claims: VecNonEmpty<_> = items_request.claims().collect();

        let path = |name_space: &str, data_element: &str| {
            vec_nonempty![
                ClaimPath::SelectByKey(name_space.to_string()),
                ClaimPath::SelectByKey(data_element.to_string()),
            ]
        };
        assert_eq!(
            claims,
            vec_nonempty![
                path("name_space_b", "b"),
                path("name_space_b", "a"),
                path("name_space_a", "c"),
            ]
        );

        let reserialized: Value = cbor_deserialize(cbor_serialize(&items_request).unwrap().as_slice()).unwrap();
        assert_eq!(reserialized, value);
    }
}

#[cfg(test)]
mod examples {
    use utils::vec_at_least::IntoNonEmptyIterator;
    use utils::vec_at_least::NonEmptyIterator;

    use super::ItemsRequest;
    use crate::examples::EXAMPLE_ATTRIBUTES;
    use crate::examples::EXAMPLE_DOC_TYPE;
    use crate::examples::EXAMPLE_NAMESPACE;

    impl ItemsRequest {
        /// Build an [`ItemsRequest`] from a list of attributes.
        fn from_attributes(
            doc_type: String,
            name_space: String,
            attributes: impl NonEmptyIterator<Item = impl Into<String>>,
        ) -> Self {
            Self {
                doc_type,
                name_spaces: [(
                    name_space,
                    attributes.map(|attribute| (attribute.into(), false)).collect(),
                )]
                .into_nonempty_iter()
                .collect(),
                request_info: None,
            }
        }

        pub fn new_example() -> Self {
            Self::from_attributes(
                EXAMPLE_DOC_TYPE.to_string(),
                EXAMPLE_NAMESPACE.to_string(),
                EXAMPLE_ATTRIBUTES.nonempty_iter().copied(),
            )
        }
    }
}
