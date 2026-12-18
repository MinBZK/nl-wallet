use std::collections::HashSet;
use std::num::TryFromIntError;

use attestation_types::claim_path::ClaimNameError;
use attestation_types::claim_path::ClaimPath;
use attestation_types::claim_path::SdJwtClaimsPathPointer;
use base64::prelude::*;
use chrono::NaiveDate;
use derive_more::AsRef;
use derive_more::Display;
use derive_more::From;
use indexmap::IndexMap;
use itertools::Itertools;
use mdoc::iso::mdocs::Entry;
use mdoc::iso::mdocs::NameSpace;
use sd_jwt::claims::ArrayClaim;
use sd_jwt::claims::ClaimValue;
use sd_jwt::claims::ObjectClaims;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Number;
use serde_with::base64::Base64;
use serde_with::base64::UrlSafe;
use serde_with::formats::Unpadded;
use serde_with::serde_as;
use utils::vec_at_least::VecNonEmpty;

use crate::decoded_claims::claim_path;
use crate::decoded_claims::claim_path::TypeMismatch;
use crate::metadata::AttestationClaims;
use crate::metadata::ClaimConstraint;

#[serde_as]
#[derive(Debug, Clone, Display, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum Attribute {
    Null,
    Number(i64),
    Bool(bool),
    Text(String),
    #[display("[{}]", _0.iter().join(", "))]
    Array(Vec<Attribute>),
    #[display("{{{}}}", _0.iter().map(|(k, v)| format!("{}: {}", k, v)).join(", "))]
    Object(IndexMap<String, Attribute>),

    // mdoc only
    Date(chrono::NaiveDate),
    #[display("{}", BASE64_URL_SAFE_NO_PAD.encode(_0))]
    Bytes(#[serde_as(as = "Base64<UrlSafe, Unpadded>")] Vec<u8>),
}

#[derive(Debug, thiserror::Error)]
pub enum AttributeError {
    #[error("unable to convert mdoc cbor value: {0:?}")]
    FromCborConversion(Box<ciborium::Value>),

    #[error("unable to convert integer to cbor: {0}")]
    NumberFromCborIntegerConversion(#[source] TryFromIntError),

    #[error("unable to convert number from claim value: {0}")]
    NumberFromClaimValueConversion(Number),

    #[error("unable to convert map key, expected string: {0:?}")]
    MapKeyConversion(Box<ciborium::Value>),
}

#[derive(Debug, thiserror::Error)]
pub enum AttributesError {
    #[error("attributes without claim: {0:?}")]
    AttributesWithoutClaim(Vec<Vec<String>>),

    #[error("attribute error at: {0}")]
    Attribute(#[from] AttributeError),

    #[error("attribute error at {0}: {1}")]
    AttributeAtPath(String, #[source] AttributeError),

    #[error("missing a mandatory attribute: {0:?}")]
    MissingMandatoryAttribute(Vec<VecNonEmpty<ClaimPath>>),

    #[error("attribute \"{0}\" is not an mdoc namespace")]
    NotNamespaced(String),
}

#[derive(Debug, thiserror::Error)]
pub enum ClaimValueError {
    #[error("claim name error: {0}")]
    ClaimName(ClaimNameError),

    #[error("Date to ClaimValue conversion not supported: {0}")]
    DateConversion(chrono::NaiveDate),

    #[error("Bytes to ClaimValue conversion not supported: {0:?}")]
    BytesConversion(Vec<u8>),
}

impl From<Attribute> for ciborium::Value {
    fn from(value: Attribute) -> Self {
        match value {
            Attribute::Number(number) => ciborium::Value::Integer(number.into()),
            Attribute::Bool(boolean) => ciborium::Value::Bool(boolean),
            Attribute::Text(text) => ciborium::Value::Text(text),
            Attribute::Null => ciborium::Value::Null,
            Attribute::Array(elements) => ciborium::Value::Array(elements.into_iter().map(Self::from).collect()),
            Attribute::Date(dt) => {
                ciborium::Value::Tag(1004, Box::new(ciborium::Value::Text(dt.format("%Y-%m-%d").to_string())))
            }
            Attribute::Bytes(items) => ciborium::Value::Bytes(items),
            Attribute::Object(map) => ciborium::Value::Map(
                map.into_iter()
                    .map(|(k, v)| (ciborium::Value::Text(k), ciborium::Value::from(v)))
                    .collect(),
            ),
        }
    }
}

impl TryFrom<Attribute> for ClaimValue {
    type Error = ClaimValueError;

    fn try_from(value: Attribute) -> Result<Self, Self::Error> {
        match value {
            Attribute::Null => Ok(ClaimValue::Null),
            Attribute::Number(number) => Ok(ClaimValue::Number(number.into())),
            Attribute::Bool(boolean) => Ok(ClaimValue::Bool(boolean)),
            Attribute::Text(text) => Ok(ClaimValue::String(text)),
            Attribute::Array(elements) => Ok(ClaimValue::Array(
                elements
                    .into_iter()
                    .map(|attr| Ok(ArrayClaim::Value(attr.try_into()?)))
                    .try_collect()?,
            )),
            Attribute::Object(map) => map_to_claim_value(map),
            Attribute::Date(date) => Err(ClaimValueError::DateConversion(date)),
            Attribute::Bytes(bytes) => Err(ClaimValueError::BytesConversion(bytes)),
        }
    }
}

impl TryFrom<ciborium::Value> for Attribute {
    type Error = AttributeError;

    fn try_from(value: ciborium::Value) -> Result<Self, Self::Error> {
        match value {
            ciborium::Value::Text(text) => Ok(Attribute::Text(text)),
            ciborium::Value::Bool(bool) => Ok(Attribute::Bool(bool)),
            ciborium::Value::Integer(integer) => Ok(Attribute::Number(
                i64::try_from(integer).map_err(AttributeError::NumberFromCborIntegerConversion)?,
            )),
            ciborium::Value::Null => Ok(Attribute::Null),
            ciborium::Value::Array(elements) => Ok(Attribute::Array(
                elements.into_iter().map(Attribute::try_from).try_collect()?,
            )),
            ciborium::Value::Bytes(bytes) => Ok(Attribute::Bytes(bytes)),
            ciborium::Value::Tag(1004, inner) => match *inner {
                ciborium::Value::Text(s) => NaiveDate::parse_from_str(&s, "%Y-%m-%d")
                    .map_err(|_| AttributeError::FromCborConversion(Box::new(ciborium::Value::Text(s.clone()))))
                    .map(Attribute::Date),
                other => Err(AttributeError::FromCborConversion(Box::new(ciborium::Value::Tag(
                    1004,
                    Box::new(other),
                )))),
            },
            ciborium::Value::Map(entries) => {
                let map = entries
                    .into_iter()
                    .map(|(k, v)| {
                        let key = match k {
                            ciborium::Value::Text(s) => Ok(s),
                            other => Err(AttributeError::MapKeyConversion(Box::new(other))),
                        }?;
                        Ok((key, Attribute::try_from(v)?))
                    })
                    .collect::<Result<IndexMap<_, _>, AttributeError>>()?;
                Ok(Attribute::Object(map))
            }
            _ => Err(AttributeError::FromCborConversion(Box::new(value))),
        }
    }
}

impl TryFrom<ClaimValue> for Attribute {
    type Error = AttributeError;

    fn try_from(value: ClaimValue) -> Result<Self, Self::Error> {
        match value {
            ClaimValue::Null => Ok(Attribute::Null),
            ClaimValue::Number(number) => Ok(Attribute::Number(
                number
                    .as_i64()
                    .ok_or(AttributeError::NumberFromClaimValueConversion(number))?,
            )),
            ClaimValue::Bool(boolean) => Ok(Attribute::Bool(boolean)),
            ClaimValue::String(text) => Ok(Attribute::Text(text)),
            ClaimValue::Array(elements) => Ok(Attribute::Array(
                elements
                    .into_iter()
                    .filter_map(|value| match value {
                        ArrayClaim::Value(claim_value) => Some(Attribute::try_from(claim_value)),
                        _ => None, // ignore hashes in Arrays
                    })
                    .try_collect()?,
            )),
            ClaimValue::Object(object_claims) => Ok(Attribute::Object(object_claims_to_map(object_claims)?)),
        }
    }
}

impl TryFrom<Attributes> for ClaimValue {
    type Error = ClaimValueError;

    fn try_from(value: Attributes) -> Result<Self, Self::Error> {
        map_to_claim_value(value.0)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize, AsRef, From)]
pub struct Attributes(IndexMap<String, Attribute>);

impl TryFrom<ObjectClaims> for Attributes {
    type Error = AttributesError;

    fn try_from(value: ObjectClaims) -> Result<Self, Self::Error> {
        Ok(Attributes(object_claims_to_map(value)?))
    }
}

fn object_claims_to_map(object_claims: ObjectClaims) -> Result<IndexMap<String, Attribute>, AttributeError> {
    object_claims
        .claims
        .into_iter()
        .map(|(k, v)| Ok((k.into_inner(), v.try_into()?)))
        .collect::<Result<_, AttributeError>>()
}

fn map_to_claim_value(attributes: IndexMap<String, Attribute>) -> Result<ClaimValue, ClaimValueError> {
    Ok(ClaimValue::Object(ObjectClaims {
        _sd: None,
        claims: attributes
            .into_iter()
            .map(|(k, v)| Ok((k.parse().map_err(ClaimValueError::ClaimName)?, v.try_into()?)))
            .collect::<Result<_, ClaimValueError>>()?,
    }))
}

#[derive(Debug, Clone, Copy)]
pub enum AttributesTraversalBehaviour {
    AllPaths,
    OnlyLeaves,
}

impl claim_path::ClaimNode for Attribute {
    type Key<'k> = &'k str;

    fn entry(&self, key: &str) -> Result<Option<&Self>, TypeMismatch> {
        let Self::Object(map) = self else {
            return Err(TypeMismatch);
        };
        Ok(map.get(key))
    }

    fn elements(&self) -> Result<&[Self], TypeMismatch> {
        match self {
            Self::Array(elements) => Ok(elements),
            _ => Err(TypeMismatch),
        }
    }
}

impl Attributes {
    pub fn into_inner(self) -> IndexMap<String, Attribute> {
        self.0
    }

    /// Returns a flattened view of the attributes. The keys are the attribute paths, and the values are leaf
    /// attributes. These leafs are never object attributes.
    pub fn flattened(&self) -> IndexMap<VecNonEmpty<&str>, &Attribute> {
        /// Recursive depth first traversal helper to flatten all leaf nodes.
        ///
        /// - `prefix` is the path to the current level
        /// - `attrs` are the attributes at the current nesting level
        /// - `result` is a running index map of attributes by path (deepest-first)
        fn traverse_depth_first<'a>(
            prefix: &[&'a str],
            attrs: &'a IndexMap<String, Attribute>,
            result: &mut IndexMap<VecNonEmpty<&'a str>, &'a Attribute>,
        ) {
            attrs.iter().for_each(|(key, attr)| {
                let path = prefix
                    .iter()
                    .copied()
                    .chain(std::iter::once(key.as_str()))
                    .collect_vec();

                match attr {
                    Attribute::Object(nested) => {
                        traverse_depth_first(&path, nested, result);
                    }
                    attribute => {
                        result.insert(VecNonEmpty::try_from(path).unwrap(), attribute);
                    }
                }
            })
        }

        let mut result = IndexMap::with_capacity(self.0.len());
        traverse_depth_first(&[], &self.0, &mut result);
        result
    }

    pub fn validate(&self, metadata: &impl AttestationClaims) -> Result<(), AttributesError> {
        let flattened_attributes = self.flattened();
        let claim_constraints = metadata.claim_constraints().collect_vec();

        // Collect the key paths for all claims. Only SelectByKey claim paths are supported.
        let claim_key_paths = claim_constraints
            .iter()
            .filter_map(ClaimConstraint::key_path)
            .collect_vec();

        let attributes_without_claim = flattened_attributes
            .keys()
            .filter(|path| !claim_key_paths.contains(path))
            .map(|path| path.iter().map(ToString::to_string).collect_vec())
            .collect_vec();

        if !attributes_without_claim.is_empty() {
            return Err(AttributesError::AttributesWithoutClaim(attributes_without_claim));
        }

        // Every mandatory claim has to be present in the attributes. A mandatory claim without a key path is by
        // definition missing, as no attribute can match it.
        let missing_mandatory = claim_constraints
            .iter()
            .filter(|claim| claim.mandatory)
            .filter(|claim| {
                !claim
                    .key_path()
                    .is_some_and(|path| flattened_attributes.contains_key(&path))
            })
            .map(|claim| claim.path.as_ref().clone())
            .collect_vec();

        if !missing_mandatory.is_empty() {
            return Err(AttributesError::MissingMandatoryAttribute(missing_mandatory));
        }

        // No internal attributes can be in the attributes as they are forbidden as claim in the type metadata
        Ok(())
    }

    /// Convert a map of namespaced entries (`Entry`) into attributes that are always exactly two levels deep: the
    /// mdoc namespace, then the element identifier within that namespace.
    pub fn from_mdoc_attributes(attributes: IndexMap<NameSpace, Vec<Entry>>) -> Result<Self, AttributesError> {
        let result = attributes
            .into_iter()
            .map(|(name_space, entries)| {
                let entries = entries
                    .into_iter()
                    .map(|entry| {
                        let value = Attribute::try_from(entry.value).map_err(|error| {
                            AttributesError::AttributeAtPath(format!("{name_space}.{}", entry.name), error)
                        })?;

                        Ok((entry.name, value))
                    })
                    .collect::<Result<IndexMap<_, _>, AttributesError>>()?;

                Ok((name_space, Attribute::Object(entries)))
            })
            .collect::<Result<IndexMap<_, _>, AttributesError>>()?;

        Ok(Self(result))
    }

    /// Convert attributes that are exactly two levels deep back into a map of namespaced entries, which is the
    /// inverse of [`Attributes::from_mdoc_attributes()`].
    pub fn to_mdoc_attributes(self) -> Result<IndexMap<NameSpace, Vec<Entry>>, AttributesError> {
        self.0
            .into_iter()
            .map(|(name_space, attribute)| {
                let Attribute::Object(entries) = attribute else {
                    return Err(AttributesError::NotNamespaced(name_space));
                };

                let entries = entries
                    .into_iter()
                    .map(|(name, attribute)| Entry {
                        name,
                        value: attribute.into(),
                    })
                    .collect_vec();

                Ok((name_space, entries))
            })
            .collect()
    }

    pub fn claim_paths(&self, behaviour: AttributesTraversalBehaviour) -> Vec<VecNonEmpty<ClaimPath>> {
        /// Recursive depth first traversal helper to collect all claim paths from nested attributes.
        ///
        /// Depth first is necessary because the SD-JWT conceal functionality for leafs (any attribute that is not an
        /// object) doesn't work properly if the parent node is already concealed (and therefore not present
        /// anymore in the resulting claims).
        ///
        /// - `prefix` is the path to the current level
        /// - `attrs` are the attributes at the current nesting level
        /// - `result` is a running collection of all full paths (deepest-first)
        fn traverse_depth_first(
            prefix: &[ClaimPath],
            attrs: &IndexMap<String, Attribute>,
            result: &mut Vec<VecNonEmpty<ClaimPath>>,
            behaviour: AttributesTraversalBehaviour,
        ) {
            for (key, attr) in attrs {
                let path = prefix
                    .iter()
                    .cloned()
                    .chain(std::iter::once(ClaimPath::SelectByKey(key.clone())))
                    .collect_vec();

                // If it's a nested attribute, recurse deeper first
                if let Attribute::Object(nested) = attr {
                    traverse_depth_first(&path, nested, result, behaviour);
                }

                match (attr, behaviour) {
                    (Attribute::Object(_), AttributesTraversalBehaviour::OnlyLeaves) => {}
                    (Attribute::Object(_), AttributesTraversalBehaviour::AllPaths) | (_, _) => {
                        // Push current path after children have been processed (post-order)
                        result.push(VecNonEmpty::try_from(path).unwrap());
                    }
                }
            }
        }

        let mut result = Vec::with_capacity(self.0.len());
        traverse_depth_first(&[], self.as_ref(), &mut result, behaviour);
        result
    }

    /// Retrieve the non-object attribute value at the specified location, if it exists.
    pub fn get(&self, claim_paths: &VecNonEmpty<ClaimPath>) -> Result<Option<&Attribute>, AttributesHandlingError> {
        let Some(mut attr) = self.as_ref().get(
            claim_paths
                .first()
                .try_key_path()
                .ok_or(AttributesHandlingError::InvalidClaimPath)?,
        ) else {
            return Ok(None);
        };

        // We already handled the first element above, so skip it here
        for claim_path in &claim_paths[1..] {
            let claim_path = claim_path
                .try_key_path()
                .ok_or(AttributesHandlingError::InvalidClaimPath)?;

            attr = match attr {
                Attribute::Object(map) => match map.get(claim_path) {
                    Some(map) => map,
                    None => return Ok(None),
                },
                _ => return Ok(None),
            };
        }

        let attr = match attr {
            Attribute::Object(_) => return Ok(None),
            value => value,
        };

        Ok(Some(attr))
    }

    /// Check if a value exists at all of the provided claim paths.
    /// Note that an invalid path will result in a mismatch.
    pub fn has_claim_paths<'a, 'b>(
        &'a self,
        claim_paths: impl IntoIterator<Item = &'b VecNonEmpty<ClaimPath>>,
    ) -> bool {
        claim_paths
            .into_iter()
            .all(|claim_path| self.has_claim_path(claim_path))
    }

    /// Check if a value exists at the provided claim path.
    /// Note that an invalid path will result in a mismatch.
    pub fn has_claim_path(&self, claim_path: &VecNonEmpty<ClaimPath>) -> bool {
        !self.select(claim_path).is_empty()
    }

    fn select(&self, claim_path: &VecNonEmpty<ClaimPath>) -> Vec<(SdJwtClaimsPathPointer, &Attribute)> {
        let Ok(path) = SdJwtClaimsPathPointer::try_from(claim_path.clone()) else {
            return Vec::new();
        };
        claim_path::select(&path, self.0.get(path.claim().as_str()))
            .map(VecNonEmpty::into_inner)
            .unwrap_or_default()
    }

    /// Insert the specified attribute at the specified location.
    pub fn insert(
        &mut self,
        claim_paths: &VecNonEmpty<ClaimPath>,
        attribute: Attribute,
    ) -> Result<(), AttributesHandlingError> {
        let Self(root_map) = self;

        // Traverse the tree using all but the last claim path. This should always result
        // in a nested attribute, which we create if the attribute is entirely absent.
        let leaf_map = claim_paths
            .iter()
            // This is guaranteed to be at least 0 because `claims_paths` is not empty.
            .take(claim_paths.len().get() - 1)
            .try_fold(root_map, |map, claim_path| {
                let claim_path = claim_path
                    .try_key_path()
                    .ok_or(AttributesHandlingError::InvalidClaimPath)?;

                // Find the attribute at the path or create a new nested attribute.
                let attribute = map
                    .entry(claim_path.to_string())
                    .or_insert_with(|| Attribute::Object(IndexMap::new()));

                // If the attribute is a leaf the claim path is longer than expected and thus invalid.
                let child_map = match attribute {
                    Attribute::Object(map) => map,
                    _ => return Err(AttributesHandlingError::InvalidClaimPath),
                };

                Ok(child_map)
            })?;

        // If the last claim path is not already present, insert the attribute.
        let last_claim_path = claim_paths
            .last()
            .try_key_path()
            .ok_or(AttributesHandlingError::InvalidClaimPath)?;

        match leaf_map.get(last_claim_path) {
            Some(Attribute::Object(_)) => Err(AttributesHandlingError::InvalidClaimPath),
            Some(_) => Err(AttributesHandlingError::ClaimAlreadyExists),
            None => {
                leaf_map.insert(last_claim_path.to_string(), attribute);

                Ok(())
            }
        }
    }

    /// Prune attributes from a tree by only keeping those specified by a list of claim paths.
    pub fn prune<'a>(&mut self, keep_claim_paths: impl IntoIterator<Item = &'a VecNonEmpty<ClaimPath>>) {
        fn retain(value: &mut Attribute, path: &mut Vec<ClaimPath>, selected: &HashSet<Vec<ClaimPath>>) -> bool {
            if selected.contains(path.as_slice()) {
                return true;
            }
            let mut retain_child = |step, child: &mut Attribute| {
                path.push(step);
                let keep = retain(child, path, selected);
                path.pop();
                keep
            };
            match value {
                Attribute::Object(map) => {
                    map.retain(|key, value| retain_child(ClaimPath::SelectByKey(key.clone()), value));
                    !map.is_empty()
                }
                Attribute::Array(array) => {
                    let mut index = 0;
                    array.retain_mut(|value| {
                        let keep = retain_child(ClaimPath::SelectByInteger(index), value);
                        index += 1;
                        keep
                    });
                    !array.is_empty()
                }
                _ => false,
            }
        }
        let selected = keep_claim_paths
            .into_iter()
            .flat_map(|path| {
                self.select(path)
                    .into_iter()
                    .map(|(path, _)| path.into_vec_nonempty().into_inner())
            })
            .collect();
        self.0
            .retain(|key, value| retain(value, &mut vec![ClaimPath::SelectByKey(key.clone())], &selected));
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum AttributesHandlingError {
    #[error("invalid claim path")]
    InvalidClaimPath,
    #[error("cannot insert claim: already exists")]
    ClaimAlreadyExists,
}

#[cfg(any(test, feature = "test"))]
mod examples {
    use attestation_types::claim_path::ClaimPath;
    use indexmap::IndexMap;
    use itertools::Itertools;

    use super::Attribute;
    use super::Attributes;

    impl Attributes {
        pub fn example<'a>(
            attributes: impl IntoIterator<Item = (impl IntoIterator<Item = &'a str>, Attribute)>,
        ) -> Self {
            attributes
                .into_iter()
                .fold(Self::from(IndexMap::new()), |mut attributes, (path, value)| {
                    let path = path
                        .into_iter()
                        .map(|element| ClaimPath::SelectByKey(element.to_string()))
                        .collect_vec()
                        .try_into()
                        .expect("path should consist of at least one path element");

                    attributes.insert(&path, value).expect("paths are inconsistent");

                    attributes
                })
        }

        /// Replaces the attribute at `claim_path`, which is expected to be present already. Note that the path
        /// depends on the format: mdoc attributes are exactly one level deep, under its name space, while
        /// SD-JWT attributes are nested according to its Type Metadata.
        pub fn overwrite<'a>(&mut self, claim_path: impl IntoIterator<Item = &'a str>, value: Attribute) {
            let path = claim_path.into_iter().collect_vec();
            let (last, parents) = path
                .split_last()
                .expect("claim path should contain at least one path element");

            let leaf_map = parents.iter().fold(&mut self.0, |map, key| {
                match map.get_mut(*key).expect("attribute should be present at claim path") {
                    Attribute::Object(child_map) => child_map,
                    _ => panic!("claim path should not traverse a leaf attribute"),
                }
            });

            *leaf_map
                .get_mut(*last)
                .expect("attribute should be present at claim path") = value;
        }
    }
}

#[cfg(feature = "test")]
mod mock {
    use attestation_types::pid_constants::ADDRESS_ATTESTATION_TYPE;
    use attestation_types::pid_constants::PID_ADDRESS_GROUP;
    use attestation_types::pid_constants::PID_AGE_OVER_18;
    use attestation_types::pid_constants::PID_BIRTH_DATE;
    use attestation_types::pid_constants::PID_BSN;
    use attestation_types::pid_constants::PID_FAMILY_NAME;
    use attestation_types::pid_constants::PID_GIVEN_NAME;
    use attestation_types::pid_constants::PID_MDOC_DOCTYPE;
    use attestation_types::pid_constants::PID_RECOVERY_CODE;
    use attestation_types::pid_constants::PID_RESIDENT_CITY;
    use attestation_types::pid_constants::PID_RESIDENT_COUNTRY;
    use attestation_types::pid_constants::PID_RESIDENT_HOUSE_NUMBER;
    use attestation_types::pid_constants::PID_RESIDENT_POSTAL_CODE;
    use attestation_types::pid_constants::PID_RESIDENT_STREET;

    use super::Attribute;
    use super::Attributes;

    impl Attributes {
        pub fn nl_pid_example() -> Self {
            Self::example([
                ([PID_GIVEN_NAME], Attribute::Text("Willeke Liselotte".to_string())),
                ([PID_FAMILY_NAME], Attribute::Text("De Bruijn".to_string())),
                ([PID_BIRTH_DATE], Attribute::Text("1997-05-10".to_string())),
                ([PID_AGE_OVER_18], Attribute::Bool(true)),
                ([PID_BSN], Attribute::Text("999991772".to_string())),
                ([PID_RECOVERY_CODE], Attribute::Text("123".to_string())),
            ])
        }

        /// The same attributes as [`Attributes::nl_pid_example()`], prefixed with an mdoc namespace.
        pub fn nl_pid_mdoc_example() -> Self {
            Self::example([
                (
                    [PID_MDOC_DOCTYPE, PID_GIVEN_NAME],
                    Attribute::Text("Willeke Liselotte".to_string()),
                ),
                (
                    [PID_MDOC_DOCTYPE, PID_FAMILY_NAME],
                    Attribute::Text("De Bruijn".to_string()),
                ),
                (
                    [PID_MDOC_DOCTYPE, PID_BIRTH_DATE],
                    Attribute::Text("1997-05-10".to_string()),
                ),
                ([PID_MDOC_DOCTYPE, PID_AGE_OVER_18], Attribute::Bool(true)),
                ([PID_MDOC_DOCTYPE, PID_BSN], Attribute::Text("999991772".to_string())),
                (
                    [PID_MDOC_DOCTYPE, PID_RECOVERY_CODE],
                    Attribute::Text("123".to_string()),
                ),
            ])
        }

        /// The same attributes as [`Attributes::nl_pid_address_example()`], prefixed with an mdoc namespace. Note that
        /// the address is not grouped, as an mdoc has no nesting of its own.
        pub fn nl_pid_address_mdoc_example() -> Self {
            Self::example([
                (
                    [ADDRESS_ATTESTATION_TYPE, PID_RESIDENT_STREET],
                    Attribute::Text("Turfmarkt".to_string()),
                ),
                (
                    [ADDRESS_ATTESTATION_TYPE, PID_RESIDENT_HOUSE_NUMBER],
                    Attribute::Text("147".to_string()),
                ),
                (
                    [ADDRESS_ATTESTATION_TYPE, PID_RESIDENT_POSTAL_CODE],
                    Attribute::Text("2511 DP".to_string()),
                ),
                (
                    [ADDRESS_ATTESTATION_TYPE, PID_RESIDENT_CITY],
                    Attribute::Text("Den Haag".to_string()),
                ),
                (
                    [ADDRESS_ATTESTATION_TYPE, PID_RESIDENT_COUNTRY],
                    Attribute::Text("Nederland".to_string()),
                ),
            ])
        }

        pub fn nl_pid_address_example() -> Self {
            Self::example([
                (
                    [PID_ADDRESS_GROUP, PID_RESIDENT_STREET],
                    Attribute::Text("Turfmarkt".to_string()),
                ),
                (
                    [PID_ADDRESS_GROUP, PID_RESIDENT_HOUSE_NUMBER],
                    Attribute::Text("147".to_string()),
                ),
                (
                    [PID_ADDRESS_GROUP, PID_RESIDENT_POSTAL_CODE],
                    Attribute::Text("2511 DP".to_string()),
                ),
                (
                    [PID_ADDRESS_GROUP, PID_RESIDENT_CITY],
                    Attribute::Text("Den Haag".to_string()),
                ),
                (
                    [PID_ADDRESS_GROUP, PID_RESIDENT_COUNTRY],
                    Attribute::Text("Nederland".to_string()),
                ),
            ])
        }
    }
}

#[cfg(test)]
pub mod test {
    use std::assert_matches;

    use attestation_types::claim_path::ClaimPath;
    use attestation_types::claim_path::SdJwtClaimsPathPointer;
    use indexmap::IndexMap;
    use mdoc::Entry;
    use rstest::rstest;
    use sd_jwt_vc_metadata::NormalizedTypeMetadata;
    use serde_json::json;
    use serde_valid::json::ToJsonString;
    use utils::vec_at_least::VecNonEmpty;
    use utils::vec_nonempty;

    use super::Attribute;
    use super::Attributes;
    use super::AttributesError;
    use super::AttributesHandlingError;
    use super::AttributesTraversalBehaviour;
    use crate::decoded_claims::SelectionError;
    use crate::decoded_claims::claim_path;

    #[test]
    fn prune_overlapping_array_queries() {
        let source = json!({"rows": [
            {"v": 0, "extra": 1}, {}, {"v": 2, "extra": 3}
        ], "empty": [], "other": true});
        let mut attributes =
            Attributes::try_from(serde_json::from_value::<sd_jwt::claims::ObjectClaims>(source).unwrap()).unwrap();
        let paths: Vec<VecNonEmpty<ClaimPath>> =
            serde_json::from_value(json!([["rows", null, "v"], ["rows", 2], ["empty"]])).unwrap();
        assert!(attributes.has_claim_paths(&paths));
        attributes.prune(&paths);
        assert_eq!(
            sd_jwt::claims::ClaimValue::try_from(attributes)
                .unwrap()
                .into_bare_json(),
            json!({"rows": [{"v": 0}, {"v": 2, "extra": 3}], "empty": []})
        );
    }

    pub fn complex_attributes() -> IndexMap<String, Attribute> {
        IndexMap::from([
            (String::from("birth_date"), Attribute::Text(String::from("1963-08-12"))),
            (
                String::from("place_of_birth"),
                Attribute::Object(IndexMap::from([
                    (String::from("locality"), Attribute::Text(String::from("The Hague"))),
                    (
                        String::from("country"),
                        Attribute::Object(IndexMap::from([
                            (String::from("name"), Attribute::Text(String::from("The Netherlands"))),
                            (String::from("area_code"), Attribute::Number(33.into())),
                        ])),
                    ),
                ])),
            ),
            (
                String::from("financial"),
                Attribute::Object(IndexMap::from([
                    (String::from("has_debt"), Attribute::Bool(true)),
                    (String::from("has_job"), Attribute::Bool(false)),
                    (String::from("debt_amount"), Attribute::Number((-10_000).into())),
                ])),
            ),
        ])
    }

    fn setup_issuable_attributes() -> Attributes {
        IndexMap::from_iter(vec![
            ("city".to_string(), Attribute::Text("The Capital".to_string())),
            ("postal_code".to_string(), Attribute::Null),
            ("street".to_string(), Attribute::Text("Main St.".to_string())),
            (
                "house".to_string(),
                Attribute::Object(IndexMap::from_iter(vec![
                    ("number".to_string(), Attribute::Number(1.into())),
                    ("letter".to_string(), Attribute::Text("A".to_string())),
                ])),
            ),
        ])
        .into()
    }

    #[test]
    fn test_serialize_attributes() {
        let attributes = setup_issuable_attributes();
        assert_eq!(
            serde_json::to_value(attributes).unwrap(),
            json!({
                "city": {
                    "type": "text",
                    "value": "The Capital"
                },
                "postal_code": {
                    "type": "null"
                },
                "street": {
                    "type": "text",
                    "value": "Main St."
                },
                "house": {
                    "type": "object",
                    "value": {
                        "number": {
                            "type": "number",
                            "value": 1
                        },
                        "letter": {
                            "type": "text",
                            "value": "A"
                        }
                    }
                }
            })
        );
    }

    /// The attributes of an mdoc are always exactly two levels deep, regardless of any metadata.
    #[test]
    fn test_from_mdoc_attributes() {
        let mdoc_attributes = IndexMap::from([(
            String::from("org.iso.7367.2.1"),
            vec![
                Entry {
                    name: String::from("registration_date"),
                    value: ciborium::Value::Tag(1004, Box::new(ciborium::Value::Text(String::from("2024-03-01")))),
                },
                Entry {
                    name: String::from("basic_vehicle_info"),
                    value: ciborium::Value::Map(vec![(
                        ciborium::Value::Text(String::from("make")),
                        ciborium::Value::Text(String::from("Volkswagen")),
                    )]),
                },
            ],
        )]);

        let result = Attributes::from_mdoc_attributes(mdoc_attributes.clone()).unwrap();

        // Note that the namespace level is an `Attribute::Object`, which is tagged like any other attribute.
        let expected_json = json!({
            "org.iso.7367.2.1": {
                "type": "object",
                "value": {
                    "registration_date": { "type": "date", "value": "2024-03-01" },
                    "basic_vehicle_info": {
                        "type": "object",
                        "value": { "make": { "type": "text", "value": "Volkswagen" } },
                    },
                },
            },
        });

        assert_eq!(
            serde_json::to_value(&result).unwrap().to_json_string_pretty().unwrap(),
            expected_json.to_json_string_pretty().unwrap(),
        );

        // Converting back should yield exactly the input again.
        assert_eq!(result.to_mdoc_attributes().unwrap(), mdoc_attributes);
    }

    /// Attributes that are not laid out in mdoc namespaces cannot be converted.
    #[test]
    fn test_attributes_to_mdoc_attributes_error_not_namespaced() {
        let error = setup_issuable_attributes()
            .to_mdoc_attributes()
            .expect_err("attributes that are not namespaced should not convert to mdoc attributes");

        assert_matches!(error, AttributesError::NotNamespaced(name) if name == "city");
    }

    /// A data element value may be any CBOR value, including a map, which ISO 7367-2 mVC relies on for e.g.
    /// `chassis_number_info`.
    #[test]
    fn test_attributes_map_valued_data_element_round_trip() {
        let mdoc_attributes = IndexMap::from([(
            String::from("com.example.address"),
            vec![
                Entry {
                    name: String::from("city"),
                    value: ciborium::Value::Text(String::from("Den Haag")),
                },
                Entry {
                    name: String::from("house"),
                    value: ciborium::Value::Map(vec![(
                        ciborium::Value::Text(String::from("number")),
                        ciborium::Value::Integer(1.into()),
                    )]),
                },
            ],
        )]);

        let attributes = Attributes::from_mdoc_attributes(mdoc_attributes.clone())
            .expect("a map-valued data element should convert from mdoc attributes");

        let expected_json = json!({
            "com.example.address": {
                "type": "object",
                "value": {
                    "city": { "type": "text", "value": "Den Haag" },
                    "house": { "type": "object", "value": { "number": { "type": "number", "value": 1 } } },
                },
            },
        });

        assert_eq!(
            serde_json::to_value(&attributes)
                .unwrap()
                .to_json_string_pretty()
                .unwrap(),
            expected_json.to_json_string_pretty().unwrap(),
        );

        // Converting back should yield exactly the input again, with the map still a map.
        assert_eq!(
            attributes
                .to_mdoc_attributes()
                .expect("a map-valued data element should convert to mdoc attributes"),
            mdoc_attributes
        );
    }

    #[rstest]
    #[case(
        vec_nonempty![ClaimPath::SelectByKey("house".to_string()), ClaimPath::SelectByKey("number".to_string())],
        Ok(Some(&Attribute::Number(1.into()))))
    ]
    #[case(
        vec_nonempty![ClaimPath::SelectByKey("house".to_string()), ClaimPath::SelectByKey("foobar".to_string())],
        Ok(None))
    ]
    #[case(
        vec_nonempty![ClaimPath::SelectByKey("foobar".to_string())],
        Ok(None))
    ]
    #[case(
        vec_nonempty![ClaimPath::SelectByKey("city".to_string()), ClaimPath::SelectByKey("number".to_string())],
        Ok(None))
    ]
    #[case(vec_nonempty![ClaimPath::SelectByInteger(1)], Err(AttributesHandlingError::InvalidClaimPath))]
    #[case(vec_nonempty![ClaimPath::SelectAll], Err(AttributesHandlingError::InvalidClaimPath))]
    fn test_attributes_get_and_has_claim_paths(
        #[case] claim_paths: VecNonEmpty<ClaimPath>,
        #[case] expected: Result<Option<&Attribute>, AttributesHandlingError>,
    ) {
        let attributes = setup_issuable_attributes();

        assert_eq!(attributes.get(&claim_paths), expected);

        let has_claim_path = attributes.has_claim_paths(&[claim_paths]);

        match expected {
            Ok(Some(_)) => assert!(has_claim_path),
            _ => assert!(!has_claim_path),
        }
    }

    #[test]
    fn test_object_claim_path_exists_but_has_no_leaf_attribute() {
        let attributes = setup_issuable_attributes();
        let path = ClaimPath::select_by_keys(&["house"]);

        assert_eq!(attributes.get(&path), Ok(None));
        assert!(attributes.has_claim_path(&path));
    }

    #[rstest]
    #[case::index_on_text(json!(["city", 0]))]
    #[case::wildcard_on_object(json!(["house", null]))]
    fn test_attributes_select_array_step_on_non_array(#[case] path: serde_json::Value) {
        let attributes = setup_issuable_attributes();
        let path: SdJwtClaimsPathPointer = serde_json::from_value(path).unwrap();

        let selected = claim_path::select(&path, attributes.as_ref().get(path.claim().as_str()));

        assert_matches!(selected, Err(SelectionError::TypeMismatch));
    }

    #[rstest]
    #[case(
        vec![ClaimPath::SelectByKey("foo".to_string())],
        Ok(json!({
            "outer": {
                "type": "object",
                "value": {
                    "inner": {
                        "type": "text",
                        "value": "value"
                    }
                }
            },
            "foo": {
                "type": "bool",
                "value": true
            }
        }))
    )]
    #[case(
        vec![ClaimPath::SelectByKey("outer".to_string()), ClaimPath::SelectByKey("foo".to_string())],
        Ok(json!({
            "outer": {
                "type": "object",
                "value": {
                    "foo": {
                        "type": "bool",
                        "value": true
                    },
                    "inner": {
                        "type": "text",
                        "value": "value"
                    }
                }
            }
        }))
    )]
    #[case(
        vec![ClaimPath::SelectByKey("outer".to_string())],
        Err(AttributesHandlingError::InvalidClaimPath)
    )]
    #[case(
        vec![ClaimPath::SelectByKey("outer".to_string()), ClaimPath::SelectByKey("inner".to_string())],
        Err(AttributesHandlingError::ClaimAlreadyExists)
    )]
    #[case(
        vec![ClaimPath::SelectByInteger(0)],
        Err(AttributesHandlingError::InvalidClaimPath)
    )]
    #[case(
        vec![ClaimPath::SelectAll],
        Err(AttributesHandlingError::InvalidClaimPath)
    )]
    fn test_attributes_insert(
        #[case] claim_paths: Vec<ClaimPath>,
        #[case] expected: Result<serde_json::Value, AttributesHandlingError>,
    ) {
        let mut attributes: Attributes = IndexMap::from_iter([(
            "outer".to_string(),
            Attribute::Object(IndexMap::from_iter([(
                "inner".to_string(),
                Attribute::Text("value".to_string()),
            )])),
        )])
        .into();

        let result = attributes
            .insert(&claim_paths.try_into().unwrap(), Attribute::Bool(true))
            .map(|_| serde_json::to_value(attributes).unwrap());

        assert_eq!(result, expected);
    }

    #[rstest]
    #[case(&[], IndexMap::new())]
    #[case(
        &[vec_nonempty![ClaimPath::SelectByKey("name".to_string())]],
        IndexMap::from([("name".to_string(), Attribute::Text("Wallet".to_string()))]),
    )]
    #[case(
        &[
            vec_nonempty![ClaimPath::SelectByKey("nothing".to_string())],
            vec_nonempty![ClaimPath::SelectByKey("address".to_string()), ClaimPath::SelectByKey("street".to_string())],
            vec_nonempty![ClaimPath::SelectAll],
            vec_nonempty![ClaimPath::SelectByKey("country".to_string()), ClaimPath::SelectByKey("iso".to_string())],
            vec_nonempty![ClaimPath::SelectByInteger(0)],
            vec_nonempty![ClaimPath::SelectByKey("address".to_string()), ClaimPath::SelectByKey("state".to_string())],
        ],
        IndexMap::from([
            (
                "country".to_string(),
                Attribute::Object(IndexMap::from([("iso".to_string(), Attribute::Text("NL".to_string()))])),
            ),
            (
                "address".to_string(),
                Attribute::Object(IndexMap::from([("street".to_string(), Attribute::Text("Gracht".to_string()))])),
            ),
        ]),
    )]
    fn test_attributes_prune(
        #[case] keep_claim_paths: &[VecNonEmpty<ClaimPath>],
        #[case] expected_attributes: IndexMap<String, Attribute>,
    ) {
        let mut attributes = example_attributes();
        attributes.prune(keep_claim_paths);

        assert_eq!(*attributes.as_ref(), expected_attributes);
    }

    #[test]
    fn test_attributes_mvc_chassis_number_info_round_trip() {
        let mdoc_attributes = IndexMap::from([(
            String::from("org.iso.7367.2.1"),
            vec![
                Entry {
                    name: String::from("registration_number"),
                    value: ciborium::Value::Text(String::from("AB-CD-12")),
                },
                Entry {
                    name: String::from("chassis_number_info"),
                    value: ciborium::Value::Map(vec![(
                        ciborium::Value::Text(String::from("vehicle_identification_number")),
                        ciborium::Value::Text(String::from("WVWZZZ1JZXW000001")),
                    )]),
                },
                Entry {
                    name: String::from("basic_vehicle_info"),
                    value: ciborium::Value::Map(vec![(
                        ciborium::Value::Text(String::from("make")),
                        ciborium::Value::Text(String::from("Volkswagen")),
                    )]),
                },
            ],
        )]);

        let attributes = Attributes::from_mdoc_attributes(mdoc_attributes.clone())
            .expect("mVC's map-valued data elements should convert from mdoc attributes");

        let expected_json = json!({
            "org.iso.7367.2.1": {
                "type": "object",
                "value": {
                    "registration_number": { "type": "text", "value": "AB-CD-12" },
                    "chassis_number_info": {
                        "type": "object",
                        "value": {
                            "vehicle_identification_number": { "type": "text", "value": "WVWZZZ1JZXW000001" },
                        },
                    },
                    "basic_vehicle_info": {
                        "type": "object",
                        "value": { "make": { "type": "text", "value": "Volkswagen" } },
                    },
                },
            },
        });

        assert_eq!(
            serde_json::to_value(&attributes)
                .unwrap()
                .to_json_string_pretty()
                .unwrap(),
            expected_json.to_json_string_pretty().unwrap(),
        );

        // Converting back should yield exactly the input again, with both nested objects still maps.
        assert_eq!(
            attributes
                .to_mdoc_attributes()
                .expect("mVC's map-valued data elements should convert to mdoc attributes"),
            mdoc_attributes
        );
    }

    fn example_attributes() -> Attributes {
        IndexMap::from([
            ("name".to_string(), Attribute::Text("Wallet".to_string())),
            (
                "address".to_string(),
                Attribute::Object(IndexMap::from([
                    ("street".to_string(), Attribute::Text("Gracht".to_string())),
                    ("number".to_string(), Attribute::Number(123.into())),
                ])),
            ),
            (
                "country".to_string(),
                Attribute::Object(IndexMap::from([
                    ("iso".to_string(), Attribute::Text("NL".to_string())),
                    ("area_code".to_string(), Attribute::Number(31.into())),
                ])),
            ),
            ("adult".to_string(), Attribute::Bool(true)),
        ])
        .into()
    }

    #[test]
    fn test_attributes_flattened() {
        assert_eq!(
            example_attributes().flattened(),
            IndexMap::from([
                (vec_nonempty!["name"], &Attribute::Text("Wallet".to_string())),
                (
                    vec_nonempty!["address", "street"],
                    &Attribute::Text("Gracht".to_string())
                ),
                (vec_nonempty!["address", "number"], &Attribute::Number(123.into())),
                (vec_nonempty!["country", "iso"], &Attribute::Text("NL".to_string())),
                (vec_nonempty!["country", "area_code"], &Attribute::Number(31.into())),
                (vec_nonempty!["adult"], &Attribute::Bool(true)),
            ]),
        );
    }

    #[test]
    fn test_validate_ok() {
        let metadata_json = json!({
            "vct": "com.example.pid",
            "display": [{"locale": "en", "name": "example"}],
            "claims": [
                {
                    "path": ["name"],
                    "display": [{"locale": "en", "label": "name"}],
                },
                {
                    "path": ["birth_date"],
                    "display": [{"locale": "en", "label": "birth date"}],
                },
                {
                    "path": ["address", "street"],
                    "display": [{"locale": "en", "label": "address street"}],
                },
                {
                    "path": ["address", "number"],
                    "display": [{"locale": "en", "label": "address number"}],
                },
                {
                    "path": ["country", "iso"],
                    "display": [{"locale": "en", "label": "country iso"}],
                },
                {
                    "path": ["country", "area_code"],
                    "display": [{"locale": "en", "label": "country area code"}],
                },
                {
                    "path": ["adult"],
                    "display": [{"locale": "en", "label": "adult"}],
                },
            ]
        });
        let type_metadata = NormalizedTypeMetadata::from_single_example(serde_json::from_value(metadata_json).unwrap());

        let result = example_attributes().validate(&type_metadata);
        assert_matches!(result, Ok(_));
    }

    #[test]
    fn test_validate_attributes_without_claim() {
        let metadata_json = json!({
            "vct": "com.example.pid",
            "display": [{"locale": "en", "name": "example"}],
            "claims": [
                {
                    "path": ["name"],
                    "display": [{"locale": "en", "label": "name"}],
                },
                {
                    "path": ["birth_date"],
                    "display": [{"locale": "en", "label": "birth date"}],
                },
                {
                    "path": ["address", "street"],
                    "display": [{"locale": "en", "label": "address street"}],
                },
                {
                    "path": ["address", "number"],
                    "display": [{"locale": "en", "label": "address number"}],
                },
                {
                    "path": ["country", "iso"],
                    "display": [{"locale": "en", "label": "country iso"}],
                },
                {
                    "path": ["adult"],
                    "display": [{"locale": "en", "label": "adult"}],
                },
                {
                    "path": ["country", 0, "area_code"],
                    "display": [{"locale": "en", "label": "first country area code"}],
                },
            ]
        });
        let type_metadata = NormalizedTypeMetadata::from_single_example(serde_json::from_value(metadata_json).unwrap());

        let result = example_attributes().validate(&type_metadata);
        assert_matches!(result, Err(AttributesError::AttributesWithoutClaim(message)) if message == vec![vec!["country", "area_code"]]);
    }

    #[test]
    fn test_validate_missing_mandatory_attribute() {
        let metadata_json = json!({
            "vct": "com.example.pid",
            "display": [{"locale": "en", "name": "example"}],
            "claims": [
                {
                    "path": ["name"],
                    "display": [{"locale": "en", "label": "name"}],
                },
                {
                    "path": ["birth_date"],
                    "display": [{"locale": "en", "label": "birth date"}],
                    "mandatory": true,
                },
                {
                    "path": ["birth", "city"],
                    "display": [{"locale": "en", "label": "birth city"}],
                    "mandatory": true,
                },
                {
                    "path": ["address", "street"],
                    "display": [{"locale": "en", "label": "address street"}],
                },
                {
                    "path": ["address", "number"],
                    "display": [{"locale": "en", "label": "address number"}],
                },
                {
                    "path": ["country", "iso"],
                    "display": [{"locale": "en", "label": "country iso"}],
                },
                {
                    "path": ["country", "area_code"],
                    "display": [{"locale": "en", "label": "country iso"}],
                },
                {
                    "path": ["adult"],
                    "display": [{"locale": "en", "label": "adult"}],
                },
                {
                    "path": ["nationality", null, "passport_number"],
                    "display": [{"locale": "en", "label": "passport number"}],
                    "mandatory": true,
                },
            ]
        });
        let type_metadata = NormalizedTypeMetadata::from_single_example(serde_json::from_value(metadata_json).unwrap());

        let result = example_attributes().validate(&type_metadata);
        let expected_paths = vec![
            vec_nonempty![ClaimPath::SelectByKey("birth_date".to_string())],
            vec_nonempty![
                ClaimPath::SelectByKey("birth".to_string()),
                ClaimPath::SelectByKey("city".to_string())
            ],
            vec_nonempty![
                ClaimPath::SelectByKey("nationality".to_string()),
                ClaimPath::SelectAll,
                ClaimPath::SelectByKey("passport_number".to_string())
            ],
        ];
        assert_matches!(
            result,
            Err(AttributesError::MissingMandatoryAttribute(paths)) if paths == expected_paths
        );
    }

    mod test_claim_paths_from_attributes {
        use attestation_types::claim_path::ClaimPath;

        use super::*;

        #[test]
        fn single_attribute_should_return_correct_claimpaths() {
            let result: Attributes =
                IndexMap::from([(String::from("a"), Attribute::Text(String::from("1234")))]).into();

            let expected = vec![vec_nonempty![ClaimPath::SelectByKey(String::from("a"))]];

            assert_eq!(result.claim_paths(AttributesTraversalBehaviour::AllPaths), expected);
            assert_eq!(result.claim_paths(AttributesTraversalBehaviour::OnlyLeaves), expected);
        }

        #[test]
        fn nested_attribute_should_return_correct_claimpaths() {
            let result: Attributes = IndexMap::from([
                (String::from("b"), Attribute::Text(String::from("1234"))),
                (
                    String::from("a"),
                    Attribute::Object(IndexMap::from([(
                        String::from("a1"),
                        Attribute::Object(IndexMap::from([
                            (String::from("a2"), Attribute::Text(String::from("1234"))),
                            (String::from("a3"), Attribute::Text(String::from("1234"))),
                        ])),
                    )])),
                ),
            ])
            .into();

            let expected_all = vec![
                vec_nonempty![ClaimPath::SelectByKey(String::from("b"))],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("a")),
                    ClaimPath::SelectByKey(String::from("a1")),
                    ClaimPath::SelectByKey(String::from("a2")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("a")),
                    ClaimPath::SelectByKey(String::from("a1")),
                    ClaimPath::SelectByKey(String::from("a3")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("a")),
                    ClaimPath::SelectByKey(String::from("a1")),
                ],
                vec_nonempty![ClaimPath::SelectByKey(String::from("a"))],
            ];

            assert_eq!(result.claim_paths(AttributesTraversalBehaviour::AllPaths), expected_all);

            let expected_leaves = vec![
                vec_nonempty![ClaimPath::SelectByKey(String::from("b"))],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("a")),
                    ClaimPath::SelectByKey(String::from("a1")),
                    ClaimPath::SelectByKey(String::from("a2")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("a")),
                    ClaimPath::SelectByKey(String::from("a1")),
                    ClaimPath::SelectByKey(String::from("a3")),
                ],
            ];

            assert_eq!(
                result.claim_paths(AttributesTraversalBehaviour::OnlyLeaves),
                expected_leaves
            );
        }

        #[test]
        fn test_complex() {
            let result: Attributes = complex_attributes().into();

            let expected_all = vec![
                vec_nonempty![ClaimPath::SelectByKey(String::from("birth_date"))],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("place_of_birth")),
                    ClaimPath::SelectByKey(String::from("locality")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("place_of_birth")),
                    ClaimPath::SelectByKey(String::from("country")),
                    ClaimPath::SelectByKey(String::from("name")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("place_of_birth")),
                    ClaimPath::SelectByKey(String::from("country")),
                    ClaimPath::SelectByKey(String::from("area_code")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("place_of_birth")),
                    ClaimPath::SelectByKey(String::from("country")),
                ],
                vec_nonempty![ClaimPath::SelectByKey(String::from("place_of_birth"))],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("financial")),
                    ClaimPath::SelectByKey(String::from("has_debt")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("financial")),
                    ClaimPath::SelectByKey(String::from("has_job")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("financial")),
                    ClaimPath::SelectByKey(String::from("debt_amount")),
                ],
                vec_nonempty![ClaimPath::SelectByKey(String::from("financial"))],
            ];

            assert_eq!(result.claim_paths(AttributesTraversalBehaviour::AllPaths), expected_all);

            let expected_leaves = vec![
                vec_nonempty![ClaimPath::SelectByKey(String::from("birth_date"))],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("place_of_birth")),
                    ClaimPath::SelectByKey(String::from("locality")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("place_of_birth")),
                    ClaimPath::SelectByKey(String::from("country")),
                    ClaimPath::SelectByKey(String::from("name")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("place_of_birth")),
                    ClaimPath::SelectByKey(String::from("country")),
                    ClaimPath::SelectByKey(String::from("area_code")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("financial")),
                    ClaimPath::SelectByKey(String::from("has_debt")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("financial")),
                    ClaimPath::SelectByKey(String::from("has_job")),
                ],
                vec_nonempty![
                    ClaimPath::SelectByKey(String::from("financial")),
                    ClaimPath::SelectByKey(String::from("debt_amount")),
                ],
            ];

            assert_eq!(
                result.claim_paths(AttributesTraversalBehaviour::OnlyLeaves),
                expected_leaves
            );
        }
    }
}
