use std::collections::HashMap;
use std::collections::HashSet;

use attestation_types::claim_path::ClaimPath;
use attestation_types::claim_path::SdJwtClaimsPathPointer;
use attestation_types::claim_path::SdJwtPathComponent;
use derive_more::Display;
use indexmap::IndexMap;
use indexmap::IndexSet;
use itertools::Itertools;
use nutype::nutype;
use sd_jwt_vc_metadata::ClaimSelectiveDisclosureMetadata;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Map;
use serde_json::Number;
use serde_json::Value;
use serde_with::serde_as;
use serde_with::skip_serializing_none;
use thiserror::Error;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_at_least::VecNonEmptyUnique;
use utils::vec_nonempty;

use crate::disclosure::Disclosure;
use crate::disclosure::DisclosureContent;
use crate::disclosure::DisclosureContentSerializationError;
use crate::encoder::SdObjectEncoder;
use crate::error::ClaimError;
use crate::error::EncoderError;
use crate::hasher::Hasher;
use crate::sd_jwt::verify_selective_disclosability;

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

#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize, Eq, PartialEq, Default)]
pub struct ObjectClaims {
    /// Selectively disclosable claims of the SD-JWT.
    pub _sd: Option<VecNonEmptyUnique<String>>,

    /// Non-selectively disclosable claims of the SD-JWT.
    #[serde(flatten)]
    pub claims: IndexMap<ClaimName, ClaimValue>,
}

impl ObjectClaims {
    pub fn digests(&self) -> Vec<(String, ClaimType)> {
        let object_digests = self
            ._sd
            .iter()
            .flat_map(|digests| digests.iter().map(|digest| (digest.clone(), ClaimType::Object)));

        self.claims
            .values()
            .flat_map(ClaimValue::digests)
            .chain(object_digests)
            .collect()
    }

    pub fn get(&self, key: &ClaimName) -> Option<&ClaimValue> {
        self.claims.get(key)
    }

    /// Converts to a plain JSON object, discarding any digests (`_sd` and `...` array elements).
    pub fn into_bare_json(self) -> Map<String, Value> {
        self.claims
            .into_iter()
            .map(|(name, value)| (name.into_inner(), value.into_bare_json()))
            .collect()
    }

    fn remove(&mut self, key: &ClaimName) -> Option<ClaimValue> {
        self.claims.shift_remove(key)
    }

    fn insert(&mut self, key: ClaimName, value: ClaimValue) -> Option<ClaimValue> {
        self.claims.insert(key, value)
    }

    fn conceal<H: Hasher>(&mut self, key: ClaimName, salt: String, hasher: &H) -> Result<Disclosure, EncoderError> {
        // Remove the value from the object
        let value_to_conceal = self
            .remove(&key)
            .ok_or_else(|| ClaimError::ObjectFieldNotFound(key.clone(), Box::new(self.clone())))?;

        // Create a disclosure for the value
        let disclosure = Disclosure::try_new(DisclosureContent::ObjectProperty(salt, key, value_to_conceal)).map_err(
            |DisclosureContentSerializationError { content, error }| {
                let DisclosureContent::ObjectProperty(_, key, value) = *content else {
                    unreachable!()
                };
                // In case of an error, restore the removed entry so that the original object is intact
                self.insert(key, value);
                error
            },
        )?;

        // Hash the disclosure.
        let digest = hasher.encoded_digest(disclosure.encoded());

        // Add the digest to the "_sd" array if it exists; otherwise, create the array and insert the digest.
        self.push_digest(digest);

        Ok(disclosure)
    }

    /// Push `new_digest` to the digests in `_sd`. Maintains alphabetical ordering if possible, as recommended in:
    /// <https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-22.html#section-4.2.4.1>
    fn push_digest(&mut self, new_digest: String) {
        if self._sd.is_none() {
            // `try_new` will always return `Ok` because the newly created vec is not empty with a single unique value
            self._sd = VecNonEmptyUnique::try_from(vec![new_digest]).ok();
        } else {
            // Make sure the digests are sorted.
            let (new_digest_option, mut digests) = self._sd.take().unwrap().into_inner().into_iter().fold(
                (Some(new_digest), vec![]),
                |(new_digest, mut digests), digest| match new_digest {
                    Some(new_digest) if digest.as_str() > new_digest.as_str() => {
                        digests.push(new_digest);
                        digests.push(digest);
                        (None, digests)
                    }
                    new_digest_option => {
                        digests.push(digest);
                        (new_digest_option, digests)
                    }
                },
            );
            if let Some(new_digest) = new_digest_option {
                digests.push(new_digest);
            }

            // `try_new` will always return `Ok` because digests is non-empty
            self._sd = VecNonEmptyUnique::try_from(digests).ok();
        }
    }

    /// Select disclosures for the claims path pointer, starting at this object. A pointer that does not match any
    /// claim yields `None`.
    pub(crate) fn select_disclosures(
        &self,
        path: &SdJwtClaimsPathPointer,
        disclosures: &IndexMap<String, Disclosure>,
    ) -> Result<Option<DisclosureSelection>, ClaimError> {
        self.select_property_disclosures(path.claim(), path.components(), disclosures)
    }

    fn select_property_disclosures(
        &self,
        key: &str,
        rest: &[SdJwtPathComponent],
        disclosures: &IndexMap<String, Disclosure>,
    ) -> Result<Option<DisclosureSelection>, ClaimError> {
        if let Some(child) = self.get(&key.parse()?) {
            return child.select_disclosures(rest, disclosures);
        }
        let Some((digest, child)) = self.disclosed_property(key, disclosures) else {
            return Ok(None);
        };
        let mut selection = child.select_disclosures(rest, disclosures)?;
        if let Some(selection) = &mut selection {
            selection.digests.insert(digest.to_owned());
        }
        Ok(selection)
    }

    fn disclosed_property<'a>(
        &'a self,
        key: &str,
        disclosures: &'a IndexMap<String, Disclosure>,
    ) -> Option<(&'a str, &'a ClaimValue)> {
        self._sd
            .as_ref()?
            .iter()
            .find_map(|digest| match &disclosures.get(digest)?.content {
                DisclosureContent::ObjectProperty(_, name, value) if name.as_str() == key => {
                    Some((digest.as_str(), value))
                }
                _ => None,
            })
    }

    fn verify_selective_disclosability(
        &self,
        claim_path: &[ClaimPath],
        claim_path_index: usize,
        disclosures: &IndexMap<String, Disclosure>,
        sd_metadata: &HashMap<Vec<ClaimPath>, ClaimSelectiveDisclosureMetadata>,
        claim: &str,
    ) -> Result<(), ClaimError> {
        let head = &claim_path[..=claim_path_index];

        let has_next = !claim_path[claim_path_index + 1..].is_empty();

        let should_be_disclosable = sd_metadata
            .get(&head.to_vec())
            .unwrap_or(&ClaimSelectiveDisclosureMetadata::Allowed);

        let claim_value = if let Some(claim_value) = self.get(&claim.parse()?) {
            verify_selective_disclosability(should_be_disclosable, false, head)?;
            claim_value
        } else if let Some((_, claim_value)) = self.disclosed_property(claim, disclosures) {
            verify_selective_disclosability(should_be_disclosable, true, head)?;
            claim_value
        } else {
            return Err(ClaimError::ObjectFieldNotFound(claim.parse()?, Box::new(self.clone())));
        };

        if has_next {
            claim_value.verify_selective_disclosability(claim_path, claim_path_index + 1, disclosures, sd_metadata)?;
        }
        Ok(())
    }
}

#[derive(Debug, Error, PartialEq)]
pub enum NonSelectivelyDisclosableClaimsError {
    #[error("invalid disclosure: {0}")]
    Disclosure(#[source] ClaimError),
}

/// Plain claims grouped by where they are revealed.
#[derive(Debug, PartialEq, Eq)]
pub struct ClaimDisclosability {
    /// Plain claims in the issuer-signed payload.
    payload: IndexSet<VecNonEmpty<ClaimPath>>,
    /// Plain claims relative to each disclosure. Keys use decoded array indices so copies can be compared
    /// independently of salts and decoys.
    disclosures: IndexMap<VecNonEmpty<ClaimPath>, IndexSet<VecNonEmpty<ClaimPath>>>,
}

impl ClaimDisclosability {
    /// Record the plain claim paths in the signed payload and relative to each supplied disclosure.
    /// Array indices refer to the decoded values, so decoys and salts do not affect comparisons between copies.
    pub(crate) fn from_claims(
        claims: &ClaimValue,
        disclosures: &IndexMap<String, Disclosure>,
    ) -> Result<Self, NonSelectivelyDisclosableClaimsError> {
        let mut result = Self {
            payload: IndexSet::new(),
            disclosures: IndexMap::new(),
        };
        result.payload = result.collect_plain_claims(claims, disclosures, &mut Vec::new())?;
        Ok(result)
    }

    fn record_disclosure(&mut self, parent: &[ClaimPath], step: ClaimPath, children: IndexSet<VecNonEmpty<ClaimPath>>) {
        let path = match parent.split_first() {
            Some((first, rest)) => {
                let mut path = vec_nonempty![first.clone()];
                path.extend(rest.iter().cloned().chain([step]));
                path
            }
            None => vec_nonempty![step],
        };
        self.disclosures.entry(path).or_default().extend(children);
    }

    /// Return the plain paths relative to this value. Each nested disclosure starts its own group at its
    /// absolute path, including disclosures with no plain children.
    fn collect_plain_claims(
        &mut self,
        value: &ClaimValue,
        disclosures: &IndexMap<String, Disclosure>,
        path: &mut Vec<ClaimPath>,
    ) -> Result<IndexSet<VecNonEmpty<ClaimPath>>, NonSelectivelyDisclosableClaimsError> {
        let mut plain = IndexSet::new();
        match value {
            ClaimValue::Object(object) => {
                for (name, child) in &object.claims {
                    let key = ClaimPath::SelectByKey(name.to_string());
                    path.push(key.clone());
                    plain.extend(prefix_all(self.collect_plain_claims(child, disclosures, path)?, key));
                    path.pop();
                }
                for digest in object._sd.iter().flatten() {
                    let Some(disclosure) = disclosures.get(digest) else {
                        continue;
                    };
                    let (_, name, child) = disclosure
                        .content
                        .try_as_object_property(digest)
                        .map_err(NonSelectivelyDisclosableClaimsError::Disclosure)?;
                    let key = ClaimPath::SelectByKey(name.to_string());
                    path.push(key.clone());
                    let children = self.collect_plain_claims(child, disclosures, path)?;
                    path.pop();
                    self.record_disclosure(path, key, children);
                }
            }
            ClaimValue::Array(array) => {
                let mut index = 0;
                for element in array {
                    let Some(child) = element
                        .resolve_to_value(disclosures)
                        .map_err(NonSelectivelyDisclosableClaimsError::Disclosure)?
                    else {
                        continue;
                    };
                    let step = ClaimPath::SelectByInteger(index);
                    path.push(step.clone());
                    let children = self.collect_plain_claims(child, disclosures, path)?;
                    path.pop();
                    match element {
                        ArrayClaim::Hash { .. } => self.record_disclosure(path, step, children),
                        ArrayClaim::Value(_) => plain.extend(prefix_all(children, step)),
                    }
                    index += 1;
                }
            }
            ClaimValue::Null | ClaimValue::Bool(_) | ClaimValue::Number(_) | ClaimValue::String(_) => {}
        }
        Ok(plain)
    }

    fn absolute_plain_paths(&self) -> impl Iterator<Item = VecNonEmpty<ClaimPath>> {
        self.disclosures
            .iter()
            .flat_map(|(prefix, claims)| {
                claims.iter().cloned().map(move |mut claim| {
                    for step in prefix.iter().rev() {
                        claim.insert(0, step.clone());
                    }
                    claim
                })
            })
            .chain(self.payload.iter().cloned())
    }

    /// Return the plain claim paths that a presentation reveals in addition to the requested values.
    /// [OpenID4VP §6.4] permits extra claims that cannot be disclosed separately. The wallet rejects a
    /// presentation if this check finds any. A selected object or array includes its entire subtree.
    /// The containers needed to reach a selected value are also allowed.
    ///
    /// For example, requesting `["address"]` includes `["address", "street"]`. Requesting
    /// `["degrees", null, "type"]` allows the enclosing array and each matching object. A visible
    /// `["degrees", 0, "university"]` is reported as an extra claim.
    ///
    /// [OpenID4VP §6.4]: https://openid.net/specs/openid-4-verifiable-presentations-1_0.html#section-6.4
    pub(crate) fn unrequested_plain_claims<'a>(
        claims: &ClaimValue,
        disclosures: &IndexMap<String, Disclosure>,
        requests: impl Iterator<Item = &'a SdJwtClaimsPathPointer>,
    ) -> Result<Vec<VecNonEmpty<ClaimPath>>, NonSelectivelyDisclosableClaimsError> {
        let analysis = Self::from_claims(claims, disclosures)?;
        let plain: IndexSet<_> = analysis.absolute_plain_paths().collect();
        let requests = requests.map(SdJwtClaimsPathPointer::to_vec_nonempty).collect_vec();
        let selected = analysis
            .disclosures
            .keys()
            .chain(plain.iter())
            .filter(|path| requests.iter().any(|query| ClaimPath::covers(query, path)))
            .map(VecNonEmpty::as_slice)
            .collect::<HashSet<_>>();
        // A selected value includes its entire subtree and the containers needed to reach it.
        let containers: HashSet<_> = selected
            .iter()
            .flat_map(|path| (1..path.len()).map(|end| &path[..end]))
            .collect();
        Ok(plain
            .iter()
            .filter(|path| {
                !containers.contains(path.as_slice())
                    && !(1..=path.len().get()).any(|end| selected.contains(&path[..end]))
            })
            .cloned()
            .collect())
    }
}

/// Inserts `[path]` at the beginning of all elements in `[sub_claims]`.
fn prefix_all(sub_claims: IndexSet<VecNonEmpty<ClaimPath>>, path: ClaimPath) -> IndexSet<VecNonEmpty<ClaimPath>> {
    let mut prefixed: IndexSet<_> = sub_claims
        .into_iter()
        .map(|mut claim| {
            claim.insert(0, path.clone());
            claim
        })
        .collect();
    prefixed.insert(vec_nonempty![path]);
    prefixed
}

#[derive(Clone, Debug, Default)]
pub(crate) struct DisclosureSelection {
    /// Digests needed to disclose the selected values.
    pub(crate) digests: HashSet<String>,
    /// Digests of earlier array elements needed to preserve the requested indices.
    pub(crate) index_prefixes: HashSet<String>,
}

impl DisclosureSelection {
    pub(crate) fn extend(&mut self, other: Self) {
        self.digests.extend(other.digests);
        self.index_prefixes.extend(other.index_prefixes);
    }
}

#[cfg_attr(test, derive(derive_more::Unwrap), unwrap(ref))]
#[derive(Debug, Clone, Default, Serialize, Deserialize, Eq, PartialEq)]
#[serde(untagged)]
pub enum ClaimValue {
    Array(Vec<ArrayClaim>),
    Object(ObjectClaims),
    #[default]
    Null,
    Bool(bool),
    Number(Number),
    String(String),
}

impl ClaimValue {
    /// Converts to a plain JSON value, discarding any digests (`_sd` and `...` array elements).
    ///
    /// Note that discarding `...` array elements shifts the indices of the remaining elements.
    pub fn into_bare_json(self) -> Value {
        match self {
            Self::Array(elements) => {
                Value::Array(elements.into_iter().filter_map(ArrayClaim::into_bare_json).collect())
            }
            Self::Object(object) => Value::Object(object.into_bare_json()),
            Self::Null => Value::Null,
            Self::Bool(bool) => Value::Bool(bool),
            Self::Number(number) => Value::Number(number),
            Self::String(string) => Value::String(string),
        }
    }

    pub(crate) fn traverse_by_claim_paths<'a, 'b>(
        &'a mut self,
        mut claim_paths: impl Iterator<Item = &'b ClaimPath>,
    ) -> Result<Option<&'a mut ClaimValue>, ClaimError> {
        claim_paths.try_fold(Some(self), |maybe_object, claim_path| {
            maybe_object.map_or(Ok(None), |object| object.traverse(claim_path))
        })
    }

    fn traverse<'a>(&'a mut self, claim_path: &ClaimPath) -> Result<Option<&'a mut ClaimValue>, ClaimError> {
        match (self, claim_path) {
            (ClaimValue::Array(array), ClaimPath::SelectByInteger(index)) => {
                match array.get_mut(usize::try_from(*index).map_err(|_| ClaimError::NegativeArrayIndex(*index))?) {
                    Some(ArrayClaim::Value(value)) => Ok(Some(value)),
                    Some(ArrayClaim::Hash { .. }) => Err(ClaimError::ExpectedArrayElement(claim_path.to_owned())),
                    None => Ok(None),
                }
            }
            (ClaimValue::Object(object), ClaimPath::SelectByKey(key)) => {
                Ok(object.claims.get_mut(&key.parse::<ClaimName>()?))
            }
            (_, ClaimPath::SelectAll) => Err(ClaimError::UnsupportedTraversalPath(ClaimPath::SelectAll)),
            (element, path) => Err(ClaimError::UnexpectedElement(
                Box::new(element.clone()),
                vec![path.clone()],
            )),
        }
    }

    /// Recursively discover all placeholder digests for arrays and objects.
    pub fn digests(&self) -> Vec<(String, ClaimType)> {
        match self {
            ClaimValue::Array(claims) => claims.iter().flat_map(ArrayClaim::digests).collect(),
            ClaimValue::Object(object) => object.digests(),
            // There are no digests in any primitive value.
            _ => Default::default(),
        }
    }

    pub(crate) fn conceal<H: Hasher>(
        &mut self,
        path: &ClaimPath,
        salt: String,
        hasher: &H,
    ) -> Result<Disclosure, EncoderError> {
        match path {
            ClaimPath::SelectByKey(key) => {
                let Self::Object(object) = self else {
                    return Err(ClaimError::ClaimTypeMismatch {
                        expected: ClaimType::Object,
                        actual: self.clone().into(),
                        path: path.to_owned(),
                    })?;
                };
                object.conceal(key.parse().map_err(ClaimError::ReservedClaimName)?, salt, hasher)
            }
            ClaimPath::SelectByInteger(index) => {
                let Self::Array(array) = self else {
                    return Err(ClaimError::ClaimTypeMismatch {
                        expected: ClaimType::Array,
                        actual: self.clone().into(),
                        path: path.to_owned(),
                    })?;
                };
                let index = usize::try_from(*index).map_err(|_| EncoderError::NegativeArrayIndex(*index))?;
                array
                    .get_mut(index)
                    .map(|value| {
                        let element = std::mem::take(value);
                        let disclosure = Disclosure::try_new(DisclosureContent::ArrayElement(salt, element)).map_err(
                            |DisclosureContentSerializationError { content, error, .. }| {
                                // In case of an error, restore the removed entry so that the original array is intact
                                let DisclosureContent::ArrayElement(_, array_element) = *content else {
                                    unreachable!()
                                };
                                *value = array_element;
                                error
                            },
                        )?;
                        let digest = hasher.encoded_digest(disclosure.encoded());
                        *value = ArrayClaim::Hash { digest };
                        Ok(disclosure)
                    })
                    .unwrap_or_else(|| Err(ClaimError::IndexOutOfBounds(index, array.clone()))?)
            }
            ClaimPath::SelectAll => Err(ClaimError::UnsupportedTraversalPath(path.clone()))?,
        }
    }

    pub(crate) fn add_decoy<H: Hasher>(
        &mut self,
        path: &[ClaimPath],
        hasher: &H,
        salt_len: usize,
    ) -> Result<(), EncoderError> {
        let Some(parent) = self.traverse_by_claim_paths(path.iter())? else {
            return Err(ClaimError::ParentNotFound(path.to_vec()))?;
        };
        parent.add_decoy_here(hasher, salt_len)
    }

    fn add_decoy_here<H: Hasher>(&mut self, hasher: &H, salt_len: usize) -> Result<(), EncoderError> {
        match self {
            ClaimValue::Array(array) => {
                array.push(ArrayClaim::Hash {
                    digest: SdObjectEncoder::random_digest(hasher, salt_len, true)?,
                });
                Ok(())
            }
            ClaimValue::Object(object) => {
                object.push_digest(SdObjectEncoder::random_digest(hasher, salt_len, false)?);
                Ok(())
            }
            _ => Err(ClaimError::UnexpectedElement(Box::new(self.clone()), vec![]))?,
        }
    }

    /// Select disclosures for the given path components. A missing key or index yields `None`, while a matching plain
    /// value can yield an empty selection. Applying a component to the wrong container returns an error for the whole
    /// path.
    fn select_disclosures(
        &self,
        path: &[SdJwtPathComponent],
        disclosures: &IndexMap<String, Disclosure>,
    ) -> Result<Option<DisclosureSelection>, ClaimError> {
        let Some((head, rest)) = path.split_first() else {
            let mut selection = DisclosureSelection::default();
            let mut pending = self.digests();
            while let Some((digest, claim_type)) = pending.pop() {
                if let Some(disclosure) = disclosures.get(&digest) {
                    disclosure.verify_matching_claim_type(claim_type, digest.as_str())?;
                    pending.extend(disclosure.digests());
                    selection.digests.insert(digest);
                }
            }
            return Ok(Some(selection));
        };

        match (self, head) {
            (Self::Object(object), SdJwtPathComponent::Key(key)) => {
                object.select_property_disclosures(key, rest, disclosures)
            }
            (Self::Array(elements), SdJwtPathComponent::All | SdJwtPathComponent::Index(_)) => {
                let mut selection = None;
                let mut index = 0;
                let mut preceding = Vec::new();
                for element in elements {
                    let mut digests = Vec::new();
                    let Some(child) =
                        element.resolve_with_digests(disclosures, &mut |digest| digests.push(digest.to_owned()))?
                    else {
                        continue; // Decoys have no index in the unsecured payload.
                    };
                    if matches!(head, SdJwtPathComponent::Index(target) if i64::from(*target) != index) {
                        preceding.extend(digests);
                    } else {
                        if let Some(child_selection) = child.select_disclosures(rest, disclosures)? {
                            let selected = selection.get_or_insert_with(DisclosureSelection::default);
                            selected.extend(child_selection);
                            selected.digests.extend(digests);
                            selected.index_prefixes.extend(preceding.drain(..));
                        }
                        if matches!(head, SdJwtPathComponent::Index(_)) {
                            break;
                        }
                    }
                    index += 1;
                }
                Ok(selection)
            }
            _ => Err(ClaimError::UnexpectedElement(
                Box::new(self.clone()),
                path.iter().cloned().map(ClaimPath::from).collect(),
            )),
        }
    }

    /// Traverses the claim structure and disclosures for [`claim_path`] and verifies for each path element whether its
    /// selective disclosability matches with the `sd_metadata`.
    ///
    /// Errors when the [`claim_paths`] does not resolve to an existing claim or the selective disclosability accorting
    /// to the `sd_metadata`.
    pub(crate) fn verify_selective_disclosability(
        &self,
        claim_path: &[ClaimPath],
        claim_path_index: usize,
        disclosures: &IndexMap<String, Disclosure>,
        sd_metadata: &HashMap<Vec<ClaimPath>, ClaimSelectiveDisclosureMetadata>,
    ) -> Result<(), ClaimError> {
        // Verify whether the index is valid
        if claim_path.len() <= claim_path_index {
            return Err(ClaimError::EmptyPath);
        }

        let path_item = &claim_path[claim_path_index];

        match (path_item, self) {
            (ClaimPath::SelectByInteger(index), _) => {
                Err(ClaimError::UnsupportedTraversalPath(ClaimPath::SelectByInteger(*index)))
            }
            (ClaimPath::SelectByKey(key), ClaimValue::Object(object_claims)) => object_claims
                .verify_selective_disclosability(claim_path, claim_path_index, disclosures, sd_metadata, key),
            (ClaimPath::SelectAll, ClaimValue::Array(array_claims)) => {
                for array_claim in array_claims {
                    array_claim.verify_selective_disclosability(
                        claim_path,
                        claim_path_index,
                        disclosures,
                        sd_metadata,
                    )?;
                }
                Ok(())
            }
            (_, claim_value) => Err(ClaimError::UnexpectedElement(
                Box::new(claim_value.clone()),
                claim_path[..=claim_path_index].to_vec(),
            )),
        }
    }
}

#[serde_as]
#[derive(Debug, Clone, Serialize, Deserialize, Eq, PartialEq)]
#[serde(untagged)]
pub enum ArrayClaim {
    Hash {
        #[serde(rename = "...")]
        digest: String,
    },
    Value(ClaimValue),
}

impl ArrayClaim {
    fn into_bare_json(self) -> Option<Value> {
        match self {
            Self::Hash { .. } => None,
            Self::Value(value) => Some(value.into_bare_json()),
        }
    }

    pub fn digests(&self) -> Vec<(String, ClaimType)> {
        match &self {
            ArrayClaim::Hash { digest } => vec![(digest.to_string(), ClaimType::Array)],
            ArrayClaim::Value(value) => value.digests(),
        }
    }

    pub(crate) fn resolve_to_value<'a>(
        &'a self,
        disclosures: &'a IndexMap<String, Disclosure>,
    ) -> Result<Option<&'a ClaimValue>, ClaimError> {
        self.resolve_with_digests(disclosures, &mut |_| {})
    }

    fn resolve_with_digests<'a>(
        &'a self,
        disclosures: &'a IndexMap<String, Disclosure>,
        on_digest: &mut impl FnMut(&str),
    ) -> Result<Option<&'a ClaimValue>, ClaimError> {
        match self {
            Self::Value(value) => Ok(Some(value)),
            Self::Hash { digest } => {
                let Some(disclosure) = disclosures.get(digest) else {
                    return Ok(None);
                };
                let (_, element) = disclosure.content.try_as_array_element(digest)?;
                on_digest(digest);
                element.resolve_with_digests(disclosures, on_digest)
            }
        }
    }

    fn verify_selective_disclosability(
        &self,
        claim_path: &[ClaimPath],
        claim_path_index: usize,
        disclosures: &IndexMap<String, Disclosure>,
        sd_metadata: &HashMap<Vec<ClaimPath>, ClaimSelectiveDisclosureMetadata>,
    ) -> Result<(), ClaimError> {
        let head = &claim_path[..=claim_path_index];

        let has_next = !claim_path[claim_path_index + 1..].is_empty();

        let should_be_disclosable = sd_metadata
            .get(&head.to_vec())
            .unwrap_or(&ClaimSelectiveDisclosureMetadata::Allowed);

        let value = match self {
            ArrayClaim::Hash { digest } => {
                verify_selective_disclosability(should_be_disclosable, true, head)?;
                let Some(disclosure) = disclosures.get(digest) else {
                    // There is no disclosure for this digest, this is not an error because this could be a decoy hash.
                    return Ok(());
                };
                let (_, array_claim) = disclosure.content.try_as_array_element(digest)?;
                array_claim.resolve_to_value(disclosures)?
            }
            ArrayClaim::Value(value) => {
                verify_selective_disclosability(should_be_disclosable, false, head)?;
                Some(value)
            }
        };

        if let Some(value) = value
            && has_next
        {
            value.verify_selective_disclosability(claim_path, claim_path_index + 1, disclosures, sd_metadata)?;
        }

        Ok(())
    }
}

impl From<ClaimValue> for ArrayClaim {
    fn from(value: ClaimValue) -> Self {
        ArrayClaim::Value(value)
    }
}

impl Default for ArrayClaim {
    fn default() -> Self {
        ArrayClaim::Value(Default::default())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Display)]
pub enum ClaimType {
    Array,
    Object,
    String,
    Number,
    Bool,
    Null,
}

impl From<ClaimValue> for ClaimType {
    fn from(value: ClaimValue) -> Self {
        match value {
            ClaimValue::Array(_) => ClaimType::Array,
            ClaimValue::Object(_) => ClaimType::Object,
            ClaimValue::Null => ClaimType::Null,
            ClaimValue::Bool(_) => ClaimType::Bool,
            ClaimValue::Number(_) => ClaimType::Number,
            ClaimValue::String(_) => ClaimType::String,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::num::NonZeroUsize;

    use rstest::rstest;
    use serde_json::json;

    use super::*;
    use crate::hasher::Sha256Hasher;
    use crate::test::array_disclosure;
    use crate::test::object_disclosure;

    #[test]
    fn test_claim_value_into_bare_json() {
        let claim_value: ClaimValue = serde_json::from_value(json!({
            "_sd": ["digest_1"],
            "string": "value",
            "number": 42,
            "bool": true,
            "null": null,
            "array": [{"...": "digest_2"}, "element"],
            "object": {
                "_sd": ["digest_3"],
                "nested": "value",
            },
        }))
        .unwrap();

        let expected = json!({
            "string": "value",
            "number": 42,
            "bool": true,
            "null": null,
            "array": ["element"],
            "object": {
                "nested": "value",
            },
        });
        assert_eq!(claim_value.into_bare_json(), expected);
    }

    #[test]
    fn test_object_claims_conceal() {
        let mut object_claims: ObjectClaims = serde_json::from_value(json!({
            "name": "John Doe",
            "age": 30,
            "is_student": false
        }))
        .unwrap();

        let hasher = Sha256Hasher;
        let disclosure = object_claims
            .conceal("name".try_into().unwrap(), "salt123".to_string(), &hasher)
            .unwrap();

        assert_eq!(object_claims.claims.len(), 2);
        assert!(object_claims._sd.is_some());
        assert_eq!(object_claims._sd.unwrap().len(), NonZeroUsize::MIN);

        assert_eq!(
            disclosure.content,
            DisclosureContent::ObjectProperty(
                "salt123".to_string(),
                "name".parse().unwrap(),
                ClaimValue::String("John Doe".to_string())
            )
        );
    }

    #[test]
    fn test_claim_value_conceal_array() {
        let mut array_claims: ClaimValue = serde_json::from_value(json!(["John Doe", 30, false])).unwrap();

        let hasher = Sha256Hasher;
        let disclosure = array_claims
            .conceal(&ClaimPath::SelectByInteger(1), "salt123".to_string(), &hasher)
            .unwrap();

        // First conceal should result in an Array element disclosure with a value array claim.
        {
            let array_claims = array_claims.unwrap_array_ref();

            assert_eq!(array_claims.len(), 3);
            assert_matches!(array_claims[0], ArrayClaim::Value(_));
            assert_matches!(array_claims[1], ArrayClaim::Hash { .. });
            assert_matches!(array_claims[2], ArrayClaim::Value(_));

            assert_eq!(
                disclosure.content,
                DisclosureContent::ArrayElement(
                    "salt123".to_string(),
                    ArrayClaim::Value(ClaimValue::Number(30.into()))
                )
            );
        }

        let disclosure = array_claims
            .conceal(&ClaimPath::SelectByInteger(1), "salt123".to_string(), &hasher)
            .unwrap();

        // Second conceal should result in an Array element disclosure with a hash array claim.
        let array_claims = array_claims.unwrap_array_ref();

        assert_eq!(array_claims.len(), 3);
        assert_matches!(array_claims[0], ArrayClaim::Value(_));
        assert_matches!(array_claims[1], ArrayClaim::Hash { .. });
        assert_matches!(array_claims[2], ArrayClaim::Value(_));

        assert_matches!(
            disclosure.content,
            DisclosureContent::ArrayElement(_, ArrayClaim::Hash { .. })
        );
    }

    #[rstest]
    #[case(json!("John Doe"), "name".parse().unwrap(), ClaimError::ClaimTypeMismatch { expected: ClaimType::Object, actual: ClaimType::String, path: "name".parse().unwrap() })]
    #[case(json!("John Doe"), "0".parse().unwrap(), ClaimError::ClaimTypeMismatch { expected: ClaimType::Array, actual: ClaimType::String, path: ClaimPath::SelectByInteger(0) })]
    #[case(json!("John Doe"), ClaimPath::SelectAll, ClaimError::UnsupportedTraversalPath(ClaimPath::SelectAll))]
    #[case(json!(30), "name".parse().unwrap(), ClaimError::ClaimTypeMismatch { expected: ClaimType::Object, actual: ClaimType::Number, path: "name".parse().unwrap() })]
    #[case(json!(30), "0".parse().unwrap(), ClaimError::ClaimTypeMismatch { expected: ClaimType::Array, actual: ClaimType::Number, path: ClaimPath::SelectByInteger(0) })]
    #[case(json!(30), ClaimPath::SelectAll, ClaimError::UnsupportedTraversalPath(ClaimPath::SelectAll))]
    #[case(json!(false), "name".parse().unwrap(), ClaimError::ClaimTypeMismatch { expected: ClaimType::Object, actual: ClaimType::Bool, path: "name".parse().unwrap() })]
    #[case(json!(false), "0".parse().unwrap(), ClaimError::ClaimTypeMismatch { expected: ClaimType::Array, actual: ClaimType::Bool, path: ClaimPath::SelectByInteger(0) })]
    #[case(json!(false), ClaimPath::SelectAll, ClaimError::UnsupportedTraversalPath(ClaimPath::SelectAll))]
    #[case(json!(null), "name".parse().unwrap(), ClaimError::ClaimTypeMismatch { expected: ClaimType::Object, actual: ClaimType::Null, path: "name".parse().unwrap() })]
    #[case(json!(null), "0".parse().unwrap(), ClaimError::ClaimTypeMismatch { expected: ClaimType::Array, actual: ClaimType::Null, path: ClaimPath::SelectByInteger(0) })]
    #[case(json!(null), ClaimPath::SelectAll, ClaimError::UnsupportedTraversalPath(ClaimPath::SelectAll))]
    fn test_claim_value_conceal_primitives(
        #[case] value: serde_json::Value,
        #[case] path: ClaimPath,
        #[case] expected: ClaimError,
    ) {
        let mut claim_value: ClaimValue = serde_json::from_value(value).unwrap();

        let hasher = Sha256Hasher;
        let error = claim_value.conceal(&path, "salt123".to_string(), &hasher).unwrap_err();

        let EncoderError::ClaimStructure(claims_error) = error else {
            panic!("assertion failed: expected `EncoderError::ClaimsStructure(_)`");
        };
        assert_eq!(claims_error, expected);
    }

    #[test]
    fn test_claim_value_negative_index() {
        let mut array_claims: ClaimValue = serde_json::from_value(json!([{"name": "John Doe"}])).unwrap();
        let path = [
            ClaimPath::SelectByInteger(-1),
            ClaimPath::SelectByKey(String::from("name")),
        ];

        let error = array_claims.traverse_by_claim_paths(path.iter()).unwrap_err();
        assert_matches!(error, ClaimError::NegativeArrayIndex(-1));

        let error = array_claims
            .conceal(&path[0], "salt123".to_string(), &Sha256Hasher)
            .unwrap_err();
        assert_matches!(error, EncoderError::NegativeArrayIndex(-1));
    }

    #[test]
    fn test_object_claims_push_digest_alphabetic_ordering() {
        let mut object_claims: ObjectClaims = ObjectClaims::default();
        object_claims.push_digest("zebra".to_string());
        object_claims.push_digest("alpha".to_string());
        object_claims.push_digest("beta".to_string());
        object_claims.push_digest("gamma".to_string());
        object_claims.push_digest("delta".to_string());

        assert_eq!(
            object_claims
                ._sd
                .unwrap()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["alpha", "beta", "delta", "gamma", "zebra"]
        );
    }

    #[test]
    fn deserialize_nested_string_array() {
        let expected = ClaimValue::Array(vec![ArrayClaim::Value(ClaimValue::Array(vec![ArrayClaim::Value(
            ClaimValue::String("string".to_string()),
        )]))]);

        let value = serde_json::to_value(&expected).unwrap();
        let claim: ClaimValue = serde_json::from_value(value).unwrap();

        assert_eq!(claim, expected);
    }

    #[test]
    fn test_select_whole_array_with_nested_disclosures_and_decoys() {
        let (city, city_disclosure) = object_disclosure("city", json!("Utrecht"));
        let (element, element_disclosure) = array_disclosure(json!({"_sd": [city]}));
        let (other_element, other_element_disclosure) = array_disclosure(json!({"other":"private"}));
        let (addresses, addresses_disclosure) = object_disclosure(
            "addresses",
            json!([{"...":"decoy"}, {"...":element}, {"...":"another decoy"}, {"...":other_element}]),
        );
        let (sibling, sibling_disclosure) = object_disclosure("other", json!("unrequested"));
        let claims: ObjectClaims = serde_json::from_value(json!({"_sd": [addresses, sibling]})).unwrap();
        let city_only = HashSet::from([addresses.clone(), element.clone(), city.clone()]);
        let all = HashSet::from([addresses.clone(), element.clone(), city.clone(), other_element.clone()]);
        let second_only = HashSet::from([addresses.clone(), other_element.clone()]);
        let needed_prefix = HashSet::from([element.clone()]);
        let disclosures = IndexMap::from([
            (addresses, addresses_disclosure),
            (element, element_disclosure),
            (other_element, other_element_disclosure),
            (city, city_disclosure),
            (sibling, sibling_disclosure),
        ]);

        for (path, expected, prefixes) in [
            (json!(["addresses"]), &all, HashSet::new()),
            (json!(["addresses", null]), &all, HashSet::new()),
            (json!(["addresses", null, "city"]), &city_only, HashSet::new()),
            (json!(["addresses", 0]), &city_only, HashSet::new()),
            (json!(["addresses", 1]), &second_only, needed_prefix),
        ] {
            let path: SdJwtClaimsPathPointer = serde_json::from_value(path).unwrap();
            let selection = claims.select_disclosures(&path, &disclosures).unwrap().unwrap();
            assert_eq!(&selection.digests, expected);
            assert_eq!(selection.index_prefixes, prefixes);
        }
    }

    #[test]
    fn wallet_policy_reports_extra_plain_claims_in_payload_and_disclosure() {
        let (jobs, disclosure) = object_disclosure("jobs", json!([{"title": "engineer", "office": true}, {}]));
        let claims = serde_json::from_value(json!({"nationalities": ["NL", "BE"], "_sd": [jobs]})).unwrap();
        let disclosures = IndexMap::from([(jobs, disclosure)]);
        let requests: Vec<SdJwtClaimsPathPointer> =
            serde_json::from_value(json!([["nationalities", 0], ["jobs", null, "title"]])).unwrap();
        let unrequested =
            ClaimDisclosability::unrequested_plain_claims(&claims, &disclosures, requests.iter()).unwrap();
        let expected: HashSet<VecNonEmpty<ClaimPath>> =
            serde_json::from_value(json!([["nationalities", 1], ["jobs", 0, "office"], ["jobs", 1]])).unwrap();
        assert_eq!(unrequested.into_iter().collect::<HashSet<_>>(), expected);
    }

    #[test]
    fn wallet_policy_allows_containers_of_selected_claims() {
        let claims = serde_json::from_value(json!({"degrees": [{"type": "BSc"}, {"type": "MSc"}]})).unwrap();
        let request = serde_json::from_value(json!(["degrees", null, "type"])).unwrap();
        let unrequested =
            ClaimDisclosability::unrequested_plain_claims(&claims, &IndexMap::new(), [&request].into_iter()).unwrap();

        assert!(unrequested.is_empty());
    }

    #[test]
    fn test_claim_disclosability_ignores_decoys_in_nested_arrays() {
        let (digest, element) = array_disclosure(json!({"city": "Utrecht"}));
        let analyze = |addresses| {
            let (parent_digest, parent) = object_disclosure("addresses", addresses);
            let claims = serde_json::from_value(json!({"country": "NL", "_sd": [parent_digest]})).unwrap();
            let disclosures = IndexMap::from([(parent_digest, parent), (digest.clone(), element.clone())]);
            ClaimDisclosability::from_claims(&claims, &disclosures).unwrap()
        };
        let plain = analyze(json!([{"...": digest}]));
        let with_decoys = analyze(json!([{"...": "decoy"}, {"...": digest}, {"...": "another decoy"}]));

        assert_eq!(with_decoys, plain);
        assert_eq!(plain.payload, IndexSet::from([ClaimPath::select_by_keys(&["country"])]));
        assert!(plain.disclosures[&ClaimPath::select_by_keys(&["addresses"])].is_empty());
        assert_eq!(
            plain.absolute_plain_paths().collect::<IndexSet<_>>(),
            serde_json::from_value::<IndexSet<VecNonEmpty<ClaimPath>>>(json!([["addresses", 0, "city"], ["country"]]))
                .unwrap()
        );
    }

    #[test]
    fn test_invalid_disclosure_includes_source_in_message() {
        let (digest, element) = array_disclosure(json!("NL"));
        let claims = serde_json::from_value(json!({"_sd": [digest]})).unwrap();
        let error = ClaimDisclosability::from_claims(&claims, &IndexMap::from([(digest, element)])).unwrap_err();

        let NonSelectivelyDisclosableClaimsError::Disclosure(source) = &error;
        assert_matches!(source, ClaimError::DisclosureTypeMismatch { .. });
        assert_eq!(error.to_string(), format!("invalid disclosure: {source}"));
    }

    #[rstest]
    #[case(json!(1), json!([]))]
    #[case(json!(true), json!([]))]
    #[case(json!(null), json!([]))]
    #[case(json!(""), json!([]))]
    #[case(json!({}), json!([]))]
    #[case(json!([]), json!([]))]
    #[case(json!({"value": 5}), json!([["value"]]))]
    #[case(json!({"a": 1, "b": true}), json!([["a"], ["b"]]))]
    #[case(json!([1, 2]), json!([[0], [1]]))]
    #[case(json!([1, "a", true]), json!([[0], [1], [2]]))]
    #[case(json!([["a"], [2]]), json!([[0], [0, 0], [1], [1, 0]]))]
    #[case(json!([{"a": 1}, {"a": 2}]), json!([[0], [0, "a"], [1], [1, "a"]]))]
    #[case(json!({"a": [1, 2]}), json!([["a"], ["a", 0], ["a", 1]]))]
    #[case(json!([1, {"a": 2}]), json!([[0], [1], [1, "a"]]))]
    #[case(json!([1, [2]]), json!([[0], [1], [1, 0]]))]
    #[case(json!([{"a": 1}, {"b": 2}]), json!([[0], [0, "a"], [1], [1, "b"]]))]
    #[case(json!([1, {"...": "decoy"}, 2, 3]), json!([[0], [1], [2]]))]
    #[case(json!([{"...": "decoy"}]), json!([]))]
    fn plain_claim_paths_in_payload(#[case] value: serde_json::Value, #[case] expected: serde_json::Value) {
        let claims = serde_json::from_value(value).unwrap();
        let analysis = ClaimDisclosability::from_claims(&claims, &IndexMap::new()).unwrap();

        assert_eq!(
            analysis.payload,
            serde_json::from_value::<IndexSet<VecNonEmpty<ClaimPath>>>(expected).unwrap()
        );
    }
}
