use std::collections::HashMap;
use std::collections::HashSet;

use attestation_types::claim_path::ArrayIndex;
use attestation_types::claim_path::MdocClaimsPathPointer;
use attestation_types::claim_path::MdocPathComponent;
use ciborium::Value;
use ciborium::value::Integer;
use derive_more::Display;
use error_category::ErrorCategory;
use mdoc::DataElementIdentifier;
use mdoc::IssuerSigned;
use mdoc::NameSpace;
use mdoc::holder::Mdoc;
use mdoc::holder::disclosure::PartialMdoc;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

use super::claim_path::ClaimNode;
use super::claim_path::Selection;
use super::claim_path::SelectionError;
use super::claim_path::Step;
use super::claim_path::TypeMismatch;
use super::claim_path::select_step;

/// All decoded claims of a (partial) mdoc, grouped per namespace.
///
/// Nested CBOR maps only have text or integer keys, without duplicates.
#[derive(Debug, Clone, PartialEq)]
pub struct MdocClaims(HashMap<NameSpace, HashMap<DataElementIdentifier, Value>>);

#[derive(Debug, thiserror::Error, ErrorCategory)]
pub enum MdocClaimsError {
    #[error("invalid CBOR map key in attribute \"{element_identifier}\" of namespace \"{name_space}\": {error}")]
    #[category(pd)]
    InvalidMapKey {
        name_space: NameSpace,
        element_identifier: DataElementIdentifier,
        #[source]
        error: MapKeyError,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum MapKeyError {
    #[error("unsupported key type: {0}")]
    UnsupportedType(UnsupportedKeyType),

    #[error("duplicate key")]
    Duplicate,
}

/// CBOR type of a map key that is neither text nor an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Display)]
#[display(rename_all = "snake_case")]
pub enum UnsupportedKeyType {
    Bytes,
    Float,
    Bool,
    Null,
    Tag,
    Array,
    Map,
    Other,
}

/// Supported CBOR map key.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MapKey<'a> {
    Text(&'a str),
    Integer(Integer),
}

impl<'a> MapKey<'a> {
    fn parse(key: &'a Value) -> Result<Self, UnsupportedKeyType> {
        match key {
            Value::Text(text) => Ok(Self::Text(text)),
            Value::Integer(integer) => Ok(Self::Integer(*integer)),
            Value::Bytes(_) => Err(UnsupportedKeyType::Bytes),
            Value::Float(_) => Err(UnsupportedKeyType::Float),
            Value::Bool(_) => Err(UnsupportedKeyType::Bool),
            Value::Null => Err(UnsupportedKeyType::Null),
            Value::Tag(_, _) => Err(UnsupportedKeyType::Tag),
            Value::Array(_) => Err(UnsupportedKeyType::Array),
            Value::Map(_) => Err(UnsupportedKeyType::Map),
            // `Value` is non-exhaustive.
            _ => Err(UnsupportedKeyType::Other),
        }
    }
}

/// Tagged values are typed values, such as dates, so selection does not look inside them.
impl ClaimNode for Value {
    type Key<'k> = MapKey<'k>;

    fn entry(&self, key: MapKey<'_>) -> Result<Option<&Self>, TypeMismatch> {
        let Self::Map(entries) = self else {
            return Err(TypeMismatch);
        };
        let value = entries
            .iter()
            .find_map(|(entry_key, value)| (MapKey::parse(entry_key) == Ok(key)).then_some(value));

        Ok(value)
    }

    fn elements(&self) -> Result<&[Self], TypeMismatch> {
        match self {
            Self::Array(elements) => Ok(elements),
            _ => Err(TypeMismatch),
        }
    }
}

impl MdocClaims {
    pub fn from_mdoc(mdoc: Mdoc) -> Result<Self, MdocClaimsError> {
        Self::from_issuer_signed(mdoc.into_issuer_signed())
    }

    pub fn from_partial_mdoc(partial_mdoc: PartialMdoc) -> Result<Self, MdocClaimsError> {
        Self::from_issuer_signed(partial_mdoc.into_issuer_signed())
    }

    fn from_issuer_signed(issuer_signed: IssuerSigned) -> Result<Self, MdocClaimsError> {
        let claims = issuer_signed
            .into_entries_by_namespace()
            .into_iter()
            .map(|(name_space, entries)| {
                let attributes = entries
                    .into_iter()
                    .map(|entry| match check_map_keys(&entry.value) {
                        Ok(()) => Ok((entry.name, entry.value)),
                        Err(error) => Err(MdocClaimsError::InvalidMapKey {
                            name_space: name_space.clone(),
                            element_identifier: entry.name,
                            error,
                        }),
                    })
                    .collect::<Result<_, _>>()?;

                Ok((name_space, attributes))
            })
            .collect::<Result<_, _>>()?;

        Ok(Self(claims))
    }

    /// Select borrowed values and their concrete paths, replacing array wildcards with indices, following
    /// [OpenID4VCI App. C.2.1].
    ///
    /// A path with wildcards can select multiple values. For example, if the data element `rows` is
    /// `[{"v": "a"}, {"v": "b"}]`, the path `[namespace, "rows", null, "v"]` selects `"a"` at
    /// `[namespace, "rows", 0, "v"]` and `"b"` at `[namespace, "rows", 1, "v"]`.
    ///
    /// An integer component selects a map entry if all selected values are maps, or an array element if all selected
    /// values are arrays and the integer is non-negative. Missing keys or indices drop only the affected branches.
    /// If no values remain, the result is [`SelectionError::Missing`]. If any path component is applied to an
    /// incompatible type, the result is [`SelectionError::TypeMismatch`].
    ///
    /// [OpenID4VCI App. C.2.1]: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#appendix-C.2.1
    pub fn select(
        &self,
        path: &MdocClaimsPathPointer,
    ) -> Result<VecNonEmpty<(MdocClaimsPathPointer, &Value)>, SelectionError> {
        let first = self
            .0
            .get(path.namespace())
            .and_then(|attributes| attributes.get(path.data_element()))
            .ok_or(SelectionError::Missing)?;

        let selected =
            path.components()
                .iter()
                .try_fold(vec_nonempty![(Vec::new(), first)], |selected, component| {
                    let step = match component {
                        MdocPathComponent::Key(key) => Step::Key(MapKey::Text(key)),
                        MdocPathComponent::Integer(integer) => integer_step(&selected, *integer)?,
                        MdocPathComponent::All => Step::All,
                    };
                    select_step(selected, step, component, |index| {
                        MdocPathComponent::Integer(index.into())
                    })
                })?;

        let selected = selected
            .into_nonempty_iter()
            .map(|(components, value)| {
                let path = MdocClaimsPathPointer::new(
                    path.namespace().to_string(),
                    path.data_element().to_string(),
                    components,
                );
                (path, value)
            })
            .collect();

        Ok(selected)
    }
}

/// Interpret an integer path component as a map key if all selected values are maps, or as an array index if all
/// selected values are arrays and the integer is non-negative.
fn integer_step<'a, C>(selected: &Selection<C, Value>, integer: i64) -> Result<Step<MapKey<'a>>, SelectionError> {
    if selected.iter().all(|(_, value)| value.is_map()) {
        return Ok(Step::Key(MapKey::Integer(integer.into())));
    }

    if selected.iter().all(|(_, value)| value.is_array())
        && let Ok(index) = ArrayIndex::try_from(integer)
    {
        return Ok(Step::Index(index));
    }

    Err(SelectionError::TypeMismatch)
}

/// Recursively checks that all CBOR maps in `value` have unique text or integer keys.
///
/// Recursion depth is bounded by `ciborium`'s nesting limit (256) for deserialized values.
fn check_map_keys(value: &Value) -> Result<(), MapKeyError> {
    match value {
        Value::Map(entries) => {
            let mut keys = HashSet::with_capacity(entries.len());

            entries.iter().try_for_each(|(key, value)| {
                let map_key = MapKey::parse(key).map_err(MapKeyError::UnsupportedType)?;

                if !keys.insert(map_key) {
                    return Err(MapKeyError::Duplicate);
                }

                check_map_keys(value)
            })
        }
        Value::Array(values) => values.iter().try_for_each(check_map_keys),
        Value::Tag(_, value) => check_map_keys(value),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod test {
    use std::assert_matches;
    use std::collections::HashMap;

    use attestation_types::claim_path::MdocClaimsPathPointer;
    use attestation_types::claim_path::MdocDataElementPath;
    use ciborium::Value;
    use crypto::mock_remote::MockRemoteEcdsaKey;
    use crypto::server_keys::generate::Ca;
    use indexmap::IndexMap;
    use mdoc::Entry;
    use mdoc::holder::Mdoc;
    use mdoc::holder::disclosure::PartialMdoc;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use rstest::rstest;
    use serde_json::json;
    use utils::generator::mock::MockTimeGenerator;

    use super::MapKey;
    use super::MapKeyError;
    use super::MdocClaims;
    use super::MdocClaimsError;
    use super::UnsupportedKeyType;
    use super::check_map_keys;
    use crate::decoded_claims::SelectionError;
    use crate::decoded_claims::claim_path::ClaimNode;

    const DOC_TYPE: &str = "com.example.doc_type";
    const NAME_SPACE: &str = "com.example.name_space";
    const OTHER_NAME_SPACE: &str = "com.example.other_name_space";

    /// RFC 8943 full-date, tagging a text string.
    const TAG_FULL_DATE: u64 = 1004;
    /// IANA map datatype, tagging a map.
    const TAG_MAP: u64 = 259;
    /// IANA mathematical finite set, tagging an array.
    const TAG_SET: u64 = 258;

    fn map(key: Value, value: Value) -> Value {
        Value::Map(vec![(key, value)])
    }

    fn entry(name: &str, value: Value) -> Entry {
        Entry {
            name: name.to_string(),
            value,
        }
    }

    async fn mdoc_with_name_spaces(name_spaces: IndexMap<String, Vec<Entry>>) -> Mdoc {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let device_key = MockRemoteEcdsaKey::new("identifier".to_string(), SigningKey::generate());

        Mdoc::new_unverified_from_data(
            DOC_TYPE.to_string(),
            name_spaces,
            None,
            &ca,
            &device_key,
            &MockTimeGenerator::default(),
        )
        .await
    }

    fn example_name_spaces() -> IndexMap<String, Vec<Entry>> {
        IndexMap::from([
            (
                NAME_SPACE.to_string(),
                vec![
                    entry("given_name", "Willeke".into()),
                    entry(
                        "address",
                        Value::Map(vec![
                            ("street".into(), "Turfmarkt".into()),
                            (Value::from(1), "positive".into()),
                            (Value::from(-1), "negative".into()),
                        ]),
                    ),
                ],
            ),
            (OTHER_NAME_SPACE.to_string(), vec![entry("number", Value::from(42))]),
        ])
    }

    fn claim_path(name_space: &str, element_identifier: &str) -> MdocDataElementPath {
        MdocDataElementPath::new(name_space.to_string(), element_identifier.to_string())
    }

    #[tokio::test]
    async fn test_mdoc_claims_from_mdoc() {
        let mdoc = mdoc_with_name_spaces(example_name_spaces()).await;

        let MdocClaims(claims) = MdocClaims::from_mdoc(mdoc).expect("mdoc should have valid claims");

        let expected: HashMap<_, HashMap<_, _>> = example_name_spaces()
            .into_iter()
            .map(|(name_space, entries)| {
                let attributes = entries.into_iter().map(|entry| (entry.name, entry.value)).collect();
                (name_space, attributes)
            })
            .collect();
        assert_eq!(claims, expected);
    }

    #[tokio::test]
    async fn test_mdoc_claims_from_partial_mdoc() {
        let mdoc = mdoc_with_name_spaces(example_name_spaces()).await;
        let partial_mdoc = PartialMdoc::try_new(mdoc, &[claim_path(NAME_SPACE, "address")]).unwrap();

        let MdocClaims(claims) = MdocClaims::from_partial_mdoc(partial_mdoc).expect("mdoc should have valid claims");

        assert!(claims.keys().eq([NAME_SPACE]));
        assert!(claims[NAME_SPACE].keys().eq(["address"]));
    }

    #[tokio::test]
    async fn test_mdoc_claims_from_partial_mdoc_without_claims() {
        let mdoc = mdoc_with_name_spaces(example_name_spaces()).await;
        let partial_mdoc = PartialMdoc::try_new(mdoc, &[]).unwrap();

        let MdocClaims(claims) = MdocClaims::from_partial_mdoc(partial_mdoc).expect("mdoc should have valid claims");

        assert!(claims.is_empty());
    }

    #[tokio::test]
    async fn test_mdoc_claims_from_mdoc_invalid_map_key() {
        let mut name_spaces = example_name_spaces();
        name_spaces[OTHER_NAME_SPACE].push(entry("invalid", map(Value::Bool(true), Value::Null)));
        let mdoc = mdoc_with_name_spaces(name_spaces).await;

        let error = MdocClaims::from_mdoc(mdoc).expect_err("mdoc should have an invalid map key");

        assert_matches!(
            error,
            MdocClaimsError::InvalidMapKey {
                name_space,
                element_identifier,
                error: MapKeyError::UnsupportedType(UnsupportedKeyType::Bool),
            } if name_space == OTHER_NAME_SPACE && element_identifier == "invalid"
        );
    }

    #[rstest]
    #[case::text(Value::from("text"))]
    #[case::integer(Value::from(1))]
    #[case::bool(Value::Bool(true))]
    #[case::null(Value::Null)]
    #[case::bytes(Value::Bytes(vec![1, 2, 3]))]
    #[case::float(Value::Float(1.5))]
    #[case::empty_map(Value::Map(vec![]))]
    #[case::empty_array(Value::Array(vec![]))]
    #[case::text_key(map("key".into(), "value".into()))]
    #[case::positive_integer_key(map(Value::from(1), "value".into()))]
    #[case::negative_integer_key(map(Value::from(-1), "value".into()))]
    #[case::equal_text_and_integer_key(Value::Map(vec![
        ("1".into(), Value::Null),
        (Value::from(1), Value::Null),
    ]))]
    #[case::equal_keys_in_different_maps(Value::Array(vec![
        map("key".into(), Value::Null),
        map("key".into(), Value::Null),
    ]))]
    #[case::nested_map(map("outer".into(), map(Value::from(-1), map("inner".into(), Value::Null))))]
    #[case::map_in_array(Value::Array(vec![map("key".into(), Value::Null)]))]
    #[case::map_in_tag(Value::Tag(TAG_MAP, Box::new(map("key".into(), Value::Null))))]
    #[case::full_date(Value::Tag(TAG_FULL_DATE, Box::new("2024-03-01".into())))]
    fn test_check_map_keys_valid(#[case] value: Value) {
        check_map_keys(&value).expect("map keys should be valid");
    }

    #[rstest]
    #[case::bool_key(Value::Bool(true), UnsupportedKeyType::Bool)]
    #[case::null_key(Value::Null, UnsupportedKeyType::Null)]
    #[case::bytes_key(Value::Bytes(vec![1]), UnsupportedKeyType::Bytes)]
    #[case::float_key(Value::Float(1.0), UnsupportedKeyType::Float)]
    #[case::array_key(Value::Array(vec!["key".into()]), UnsupportedKeyType::Array)]
    #[case::map_key(map("key".into(), Value::Null), UnsupportedKeyType::Map)]
    #[case::tagged_text_key(Value::Tag(TAG_FULL_DATE, Box::new("2024-03-01".into())), UnsupportedKeyType::Tag)]
    fn test_check_map_keys_unsupported_type(
        #[case] key: Value,
        #[case] expected_key_type: UnsupportedKeyType,
        #[values(
            |value| value,
            |value| map("outer".into(), value),
            |value| Value::Array(vec![Value::Null, value]),
            |value| Value::Tag(TAG_MAP, Box::new(value)),
        )]
        wrap: fn(Value) -> Value,
    ) {
        let value = wrap(map(key, Value::Null));

        let error = check_map_keys(&value).expect_err("map keys should be invalid");

        assert_matches!(error, MapKeyError::UnsupportedType(key_type) if key_type == expected_key_type);
    }

    #[rstest]
    #[case::text_key(Value::from("key"))]
    #[case::integer_key(Value::from(-1))]
    fn test_check_map_keys_duplicate(
        #[case] key: Value,
        #[values(
            |value| value,
            |value| map("outer".into(), value),
            |value| Value::Array(vec![Value::Null, value]),
            |value| Value::Tag(TAG_MAP, Box::new(value)),
        )]
        wrap: fn(Value) -> Value,
    ) {
        let value = wrap(Value::Map(vec![
            (key.clone(), Value::Null),
            ("other".into(), Value::Null),
            (key.clone(), Value::Bool(true)),
        ]));

        let error = check_map_keys(&value).expect_err("map keys should be invalid");

        assert_matches!(error, MapKeyError::Duplicate);
    }

    fn example_map() -> Value {
        Value::Map(vec![
            ("key".into(), "text".into()),
            (Value::from(1), "positive".into()),
            (Value::from(-1), "negative".into()),
            ("1".into(), "text one".into()),
        ])
    }

    #[rstest]
    #[case::text(MapKey::Text("key"), Some("text"))]
    #[case::positive_integer(MapKey::Integer(1.into()), Some("positive"))]
    #[case::negative_integer(MapKey::Integer((-1).into()), Some("negative"))]
    #[case::text_of_integer(MapKey::Text("1"), Some("text one"))]
    #[case::missing_text(MapKey::Text("missing"), None)]
    #[case::missing_integer(MapKey::Integer(2.into()), None)]
    fn test_value_entry(#[case] key: MapKey, #[case] expected: Option<&str>) {
        let value = example_map();

        let entry = value.entry(key).expect("value should be a map");

        assert_eq!(entry.map(|entry| entry.as_text().unwrap()), expected);
    }

    #[rstest]
    #[case::array(Value::Array(vec![]))]
    #[case::text(Value::from("key"))]
    #[case::tagged_map(Value::Tag(TAG_MAP, Box::new(example_map())))]
    fn test_value_entry_type_mismatch(#[case] value: Value) {
        value.entry(MapKey::Text("key")).expect_err("value should not be a map");
    }

    #[test]
    fn test_value_elements() {
        let value = Value::Array(vec![Value::from(1), Value::Null]);

        let elements = value.elements().expect("value should be an array");

        assert_eq!(elements, [Value::from(1), Value::Null]);
    }

    #[rstest]
    #[case::map(example_map())]
    #[case::text(Value::from("key"))]
    #[case::tagged_array(Value::Tag(TAG_SET, Box::new(Value::Array(vec![]))))]
    fn test_value_elements_type_mismatch(#[case] value: Value) {
        value.elements().expect_err("value should not be an array");
    }

    fn array(values: impl IntoIterator<Item = Value>) -> Value {
        Value::Array(values.into_iter().collect())
    }

    fn selection_claims() -> MdocClaims {
        let attributes = HashMap::from([
            (
                "rows".to_string(),
                array([
                    array([map("v".into(), "a".into()), Value::Map(vec![])]),
                    array([]),
                    array([map("v".into(), "b".into())]),
                ]),
            ),
            ("mixed".to_string(), array([map("v".into(), true.into()), 42.into()])),
            ("mixed_arrays".to_string(), array([array(["a".into()]), 42.into()])),
            ("integer_keys".to_string(), example_map()),
            (
                "maps".to_string(),
                array([map(Value::from(1), "a".into()), map(Value::from(1), "b".into())]),
            ),
            (
                "maps_and_arrays".to_string(),
                array([map(Value::from(0), "map".into()), array(["array".into()])]),
            ),
            ("nullable".to_string(), Value::Null),
        ]);

        MdocClaims(HashMap::from([(NAME_SPACE.to_string(), attributes)]))
    }

    fn selected(path: serde_json::Value, value: Value) -> (MdocClaimsPathPointer, Value) {
        (serde_json::from_value(path).unwrap(), value)
    }

    #[rstest]
    #[case::data_element(
        json!([NAME_SPACE, "nullable"]),
        Ok(vec![selected(json!([NAME_SPACE, "nullable"]), Value::Null)])
    )]
    #[case::nested_wildcards(
        json!([NAME_SPACE, "rows", null, null, "v"]),
        Ok(vec![
            selected(json!([NAME_SPACE, "rows", 0, 0, "v"]), "a".into()),
            selected(json!([NAME_SPACE, "rows", 2, 0, "v"]), "b".into()),
        ])
    )]
    #[case::wildcard_index_skips_short_arrays(
        json!([NAME_SPACE, "rows", null, 1]),
        Ok(vec![selected(json!([NAME_SPACE, "rows", 0, 1]), Value::Map(vec![]))])
    )]
    #[case::text_key(
        json!([NAME_SPACE, "integer_keys", "key"]),
        Ok(vec![selected(json!([NAME_SPACE, "integer_keys", "key"]), "text".into())])
    )]
    #[case::positive_integer_key(
        json!([NAME_SPACE, "integer_keys", 1]),
        Ok(vec![selected(json!([NAME_SPACE, "integer_keys", 1]), "positive".into())])
    )]
    #[case::negative_integer_key(
        json!([NAME_SPACE, "integer_keys", -1]),
        Ok(vec![selected(json!([NAME_SPACE, "integer_keys", -1]), "negative".into())])
    )]
    #[case::text_key_of_integer(
        json!([NAME_SPACE, "integer_keys", "1"]),
        Ok(vec![selected(json!([NAME_SPACE, "integer_keys", "1"]), "text one".into())])
    )]
    #[case::integer_key_after_wildcard(
        json!([NAME_SPACE, "maps", null, 1]),
        Ok(vec![
            selected(json!([NAME_SPACE, "maps", 0, 1]), "a".into()),
            selected(json!([NAME_SPACE, "maps", 1, 1]), "b".into()),
        ])
    )]
    #[case::missing_name_space(json!([OTHER_NAME_SPACE, "nullable"]), Err(SelectionError::Missing))]
    #[case::missing_data_element(json!([NAME_SPACE, "missing"]), Err(SelectionError::Missing))]
    #[case::missing_index(json!([NAME_SPACE, "rows", 3]), Err(SelectionError::Missing))]
    #[case::missing_integer_key(json!([NAME_SPACE, "integer_keys", 2]), Err(SelectionError::Missing))]
    #[case::missing_text_key(json!([NAME_SPACE, "integer_keys", "missing"]), Err(SelectionError::Missing))]
    #[case::empty_array_wildcard(json!([NAME_SPACE, "rows", 1, null]), Err(SelectionError::Missing))]
    #[case::negative_index(json!([NAME_SPACE, "rows", -1]), Err(SelectionError::TypeMismatch))]
    #[case::integer_on_maps_and_arrays(
        json!([NAME_SPACE, "maps_and_arrays", null, 0]),
        Err(SelectionError::TypeMismatch)
    )]
    #[case::integer_on_scalar(json!([NAME_SPACE, "nullable", 0]), Err(SelectionError::TypeMismatch))]
    #[case::text_key_on_array(json!([NAME_SPACE, "rows", "v"]), Err(SelectionError::TypeMismatch))]
    #[case::key_type_mismatch_discards_matches(
        json!([NAME_SPACE, "mixed", null, "v"]),
        Err(SelectionError::TypeMismatch)
    )]
    #[case::index_type_mismatch_discards_matches(
        json!([NAME_SPACE, "mixed_arrays", null, 0]),
        Err(SelectionError::TypeMismatch)
    )]
    #[case::wildcard_on_map(json!([NAME_SPACE, "integer_keys", null]), Err(SelectionError::TypeMismatch))]
    #[case::wildcard_type_mismatch_discards_matches(
        json!([NAME_SPACE, "mixed_arrays", null, null]),
        Err(SelectionError::TypeMismatch)
    )]
    fn test_mdoc_claims_select(
        #[case] path: serde_json::Value,
        #[case] expected: Result<Vec<(MdocClaimsPathPointer, Value)>, SelectionError>,
    ) {
        let claims = selection_claims();

        let selected = claims.select(&serde_json::from_value(path).unwrap()).map(|selected| {
            selected
                .into_iter()
                .map(|(path, value)| (path, value.clone()))
                .collect::<Vec<_>>()
        });

        assert_eq!(selected, expected);
    }

    #[test]
    fn test_map_key_error_display() {
        let error = MapKeyError::UnsupportedType(UnsupportedKeyType::Bytes);

        assert_eq!(error.to_string(), "unsupported key type: bytes");
    }
}
