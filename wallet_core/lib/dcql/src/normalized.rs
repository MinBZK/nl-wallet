use attestation_types::claim_path::SdJwtClaimsPathPointer;
use attestation_types::claim_path::SdJwtClaimsPathPointerError;
use attestation_types::credential_format::Format;
use crypto::x509::KeyIdentifier;
use derive_more::IntoIterator;
use error_category::ErrorCategory;
use itertools::Either;
use itertools::Itertools;
use serde::Deserialize;
use serde::Serialize;
use utils::vec_at_least::Iter;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;

use crate::ClaimPath;
use crate::ClaimsQuery;
use crate::ClaimsSelection;
use crate::CredentialQuery;
use crate::CredentialQueryFormat;
use crate::CredentialQueryIdentifier;
use crate::Query;
use crate::TrustedAuthoritiesQuery;
use crate::unique_id_vec::MayHaveUniqueId;
use crate::unique_id_vec::UniqueIdVec;
use crate::unique_id_vec::UniqueIdVecError;

#[derive(Debug, Clone, PartialEq, Eq, IntoIterator, Serialize, Deserialize)]
pub struct NormalizedCredentialRequests(UniqueIdVec<NormalizedCredentialRequest>);

impl AsRef<[NormalizedCredentialRequest]> for NormalizedCredentialRequests {
    fn as_ref(&self) -> &[NormalizedCredentialRequest] {
        let Self(unique_vec) = self;

        unique_vec.as_ref()
    }
}

impl NormalizedCredentialRequests {
    pub fn nonempty_iter(&self) -> Iter<'_, NormalizedCredentialRequest> {
        self.0.nonempty_iter()
    }
}

impl TryFrom<Vec<NormalizedCredentialRequest>> for NormalizedCredentialRequests {
    type Error = UniqueIdVecError;

    fn try_from(value: Vec<NormalizedCredentialRequest>) -> Result<Self, Self::Error> {
        let unique_vec = UniqueIdVec::try_from(value)?;

        Ok(Self(unique_vec))
    }
}

/// Request for a credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NormalizedCredentialRequest {
    MsoMdoc {
        id: CredentialQueryIdentifier,
        doctype_value: String,
        claims: VecNonEmpty<MdocAttributeRequest>,
        aki: Vec<KeyIdentifier>,
    },
    #[serde(rename = "dc+sd-jwt")]
    SdJwt {
        id: CredentialQueryIdentifier,
        vct_values: VecNonEmpty<String>,
        claims: VecNonEmpty<SdJwtAttributeRequest>,
        aki: Vec<KeyIdentifier>,
    },
}

impl NormalizedCredentialRequest {
    pub fn format(&self) -> Format {
        match self {
            Self::MsoMdoc { .. } => Format::MsoMdoc,
            Self::SdJwt { .. } => Format::SdJwt,
        }
    }

    pub fn id(&self) -> &CredentialQueryIdentifier {
        match self {
            Self::MsoMdoc { id, .. } => id,
            Self::SdJwt { id, .. } => id,
        }
    }

    pub fn credential_types(&self) -> impl Iterator<Item = &str> {
        match self {
            Self::MsoMdoc { doctype_value, .. } => std::slice::from_ref(doctype_value),
            Self::SdJwt { vct_values, .. } => vct_values.as_slice(),
        }
        .iter()
        .map(String::as_str)
    }

    pub fn claim_paths(&self) -> impl Iterator<Item = VecNonEmpty<ClaimPath>> {
        match self {
            Self::MsoMdoc { claims, .. } => Either::Left(claims.iter().map(|claim| claim.path.clone())),
            Self::SdJwt { claims, .. } => Either::Right(claims.iter().map(|claim| claim.path.to_vec_nonempty())),
        }
    }

    pub fn aki(&self) -> &[KeyIdentifier] {
        match self {
            NormalizedCredentialRequest::MsoMdoc { aki, .. } => aki,
            NormalizedCredentialRequest::SdJwt { aki, .. } => aki,
        }
    }
}

impl MayHaveUniqueId for NormalizedCredentialRequest {
    fn id(&self) -> Option<&str> {
        Some(self.id().as_ref())
    }
}

/// Request for a single mdoc attribute with the given [path].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MdocAttributeRequest {
    pub path: VecNonEmpty<ClaimPath>,
    pub intent_to_retain: Option<bool>,
}

/// Request for a single SD-JWT attribute with the given [path].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SdJwtAttributeRequest {
    pub path: SdJwtClaimsPathPointer,
}

#[derive(Debug, thiserror::Error, ErrorCategory)]
#[cfg_attr(test, derive(PartialEq, Eq))]
#[category(critical)]
pub enum UnsupportedDcqlFeatures {
    #[error("'credential_sets' are not supported")]
    CredentialSets,
    #[error("multiple credential queries are not supported")]
    MultipleCredentialQueries,
    #[error("disclosing only non-selectively disclosable claims is not supported")]
    NoClaims,
    #[error("'claim_sets' are not supported")]
    ClaimSets,
    #[error("claim query with 'values' is not supported")]
    ClaimValues,
    #[error("received unsupported 'trusted_authorities' variant: {0:?}")]
    UnsupportedTrustedAuthority(VecNonEmpty<String>),
    #[error("requests that do not require a cryptographic holder binding proof are not supported")]
    CryptographicHolderBindingNotRequired,
    #[error("mdoc claim paths only support keys")]
    UnsupportedClaimPathVariant,
    #[error("invalid SD-JWT claim path: {0}")]
    InvalidSdJwtClaimPath(#[source] SdJwtClaimsPathPointerError),
    #[error("'intent_to_retain' is not allowed for dc+sd-jwt format")]
    IntentToRetainPresent,
}

impl TryFrom<Query> for NormalizedCredentialRequests {
    type Error = UnsupportedDcqlFeatures;

    fn try_from(source: Query) -> Result<Self, Self::Error> {
        if !source.credential_sets.is_empty() {
            return Err(UnsupportedDcqlFeatures::CredentialSets);
        }
        let requests = source
            .credentials
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, _>>()?;
        // This unwrap is safe, because source.credentials is also `UniqueIdVec`.
        Ok(requests.try_into().unwrap())
    }
}

impl From<NormalizedCredentialRequests> for Query {
    fn from(value: NormalizedCredentialRequests) -> Self {
        Self {
            credentials: value
                .into_iter()
                .map(CredentialQuery::from)
                .collect_vec()
                .try_into()
                // This unwrap is safe, the source is also a `UniqueIdVec`.
                .unwrap(),
            credential_sets: vec![],
        }
    }
}

impl TryFrom<CredentialQuery> for NormalizedCredentialRequest {
    type Error = UnsupportedDcqlFeatures;

    fn try_from(source: CredentialQuery) -> Result<Self, Self::Error> {
        if source.multiple {
            return Err(UnsupportedDcqlFeatures::MultipleCredentialQueries);
        }
        if !source.require_cryptographic_holder_binding {
            return Err(UnsupportedDcqlFeatures::CryptographicHolderBindingNotRequired);
        }

        let claims = match source.claims_selection {
            ClaimsSelection::NoSelectivelyDisclosable => {
                return Err(UnsupportedDcqlFeatures::NoClaims);
            }
            ClaimsSelection::Combinations { .. } => {
                return Err(UnsupportedDcqlFeatures::ClaimSets);
            }
            ClaimsSelection::All { claims } => claims,
        };

        let aki = source
            .trusted_authorities
            .into_iter()
            .map(|trusted_authority| match trusted_authority {
                TrustedAuthoritiesQuery::Aki(aki) => Ok(aki.into_inner()),
                TrustedAuthoritiesQuery::Other(unsupported) => {
                    Err(UnsupportedDcqlFeatures::UnsupportedTrustedAuthority(unsupported))
                }
            })
            .collect::<Result<Vec<Vec<_>>, _>>()? // check for failures
            .into_iter()
            .flatten()
            .collect();

        let request = match source.format {
            CredentialQueryFormat::MsoMdoc { doctype_value } => {
                let claims = claims
                    .into_nonempty_iter()
                    .map(MdocAttributeRequest::try_from)
                    .collect::<Result<_, _>>()?;

                Self::MsoMdoc {
                    id: source.id,
                    doctype_value,
                    claims,
                    aki,
                }
            }
            CredentialQueryFormat::SdJwt { vct_values } => {
                let claims = claims
                    .into_nonempty_iter()
                    .map(SdJwtAttributeRequest::try_from)
                    .collect::<Result<_, _>>()?;

                Self::SdJwt {
                    id: source.id,
                    vct_values,
                    claims,
                    aki,
                }
            }
        };

        Ok(request)
    }
}

impl From<NormalizedCredentialRequest> for CredentialQuery {
    fn from(value: NormalizedCredentialRequest) -> Self {
        let (id, format, claims, aki) = match value {
            NormalizedCredentialRequest::MsoMdoc {
                id,
                doctype_value,
                claims,
                aki,
            } => (
                id,
                CredentialQueryFormat::MsoMdoc { doctype_value },
                claims.into_iter().map(ClaimsQuery::from).collect_vec(),
                aki,
            ),
            NormalizedCredentialRequest::SdJwt {
                id,
                vct_values,
                claims,
                aki,
            } => (
                id,
                CredentialQueryFormat::SdJwt { vct_values },
                claims.into_iter().map(ClaimsQuery::from).collect_vec(),
                aki,
            ),
        };

        // The reverse mapping, in `TryFrom<CredentialQuery> for NormalizedCredentialRequest` above, flattens multiple
        // AKI values in the `trusted_authorities` array of the `CredentialQuery`, resulting in a `Vec<KeyIdentifier>`
        // as opposed to what otherwise might be a `Vec<Vec<KeyIdentifier>>`.
        // As a result, this conversion here will always yield a single AKI value in the `trusted_authorities` array.
        // Therefore, converting a CredentialQuery to a NormalizedCredentialRequest and then back again would not
        // yield an identical result if the `trusted_authorities` array contained multiple AKI values, although
        // semantically the difference has no effect.
        let trusted_authorities = VecNonEmpty::try_from(aki)
            .into_iter()
            .map(TrustedAuthoritiesQuery::Aki)
            .collect();

        Self {
            id,
            format,
            multiple: false,
            trusted_authorities,
            require_cryptographic_holder_binding: true,
            claims_selection: ClaimsSelection::All {
                claims: claims
                    .try_into()
                    // This unwrap is safe as the source is guaranteed not to be empty and no identifiers are used.
                    .unwrap(),
            },
        }
    }
}

fn check_mdoc_claims_query(claims_query: &ClaimsQuery) -> Result<(), UnsupportedDcqlFeatures> {
    if claims_query
        .path
        .nonempty_iter()
        .any(|p| !matches!(p, ClaimPath::SelectByKey(_)))
    {
        return Err(UnsupportedDcqlFeatures::UnsupportedClaimPathVariant);
    }

    Ok(())
}

impl TryFrom<ClaimsQuery> for MdocAttributeRequest {
    type Error = UnsupportedDcqlFeatures;

    fn try_from(source: ClaimsQuery) -> Result<Self, Self::Error> {
        check_mdoc_claims_query(&source)?;

        let request = Self {
            path: source.path,
            intent_to_retain: source.intent_to_retain,
        };

        Ok(request)
    }
}

impl From<MdocAttributeRequest> for ClaimsQuery {
    fn from(value: MdocAttributeRequest) -> Self {
        Self {
            // Just set the identifier to `None`, as it is only useful for `claim_sets`, which we do not support.
            id: None,
            path: value.path,
            values: vec![],
            intent_to_retain: value.intent_to_retain,
        }
    }
}

impl TryFrom<ClaimsQuery> for SdJwtAttributeRequest {
    type Error = UnsupportedDcqlFeatures;

    fn try_from(source: ClaimsQuery) -> Result<Self, Self::Error> {
        if source.intent_to_retain.is_some() {
            return Err(UnsupportedDcqlFeatures::IntentToRetainPresent);
        }

        let path =
            SdJwtClaimsPathPointer::try_from(source.path).map_err(UnsupportedDcqlFeatures::InvalidSdJwtClaimPath)?;

        Ok(Self { path })
    }
}

impl From<SdJwtAttributeRequest> for ClaimsQuery {
    fn from(value: SdJwtAttributeRequest) -> Self {
        Self {
            // Just set the identifier to `None`, as it is only useful for `claim_sets`, which we do not support.
            id: None,
            path: value.path.into_vec_nonempty(),
            values: vec![],
            intent_to_retain: None,
        }
    }
}

#[cfg(any(test, feature = "test"))]
pub mod mock {
    use attestation_types::claim_path::SdJwtClaimsPathPointer;
    use attestation_types::pid_constants::PID_ATTESTATION_TYPE;
    use attestation_types::pid_constants::PID_MDOC_DOCTYPE;
    use attestation_types::pid_constants::ROOT_PID_ATTESTATION_TYPE;
    use crypto::x509::KeyIdentifier;
    use itertools::Itertools;
    use mdoc::examples::EXAMPLE_ATTRIBUTES;
    use mdoc::examples::EXAMPLE_DOC_TYPE;
    use mdoc::examples::EXAMPLE_NAMESPACE;
    use utils::vec_at_least::VecNonEmpty;
    use utils::vec_nonempty;

    use super::MdocAttributeRequest;
    use super::NormalizedCredentialRequest;
    use super::NormalizedCredentialRequests;
    use super::SdJwtAttributeRequest;
    use crate::ClaimPath;
    use crate::ClaimsQuery;
    use crate::ClaimsSelection;
    use crate::CredentialQuery;
    use crate::CredentialQueryFormat;
    use crate::Query;

    impl Query {
        pub fn new_mock_single(credential_query: CredentialQuery) -> Self {
            Self {
                credentials: vec![credential_query].try_into().unwrap(),
                credential_sets: vec![],
            }
        }

        pub fn new_mock_mdoc_iso_example() -> Self {
            Self::new_mock_single(CredentialQuery::new_mock_mdoc_iso_example())
        }

        pub fn new_mock_mdoc_pid_example() -> Self {
            Self::new_mock_single(CredentialQuery::new_mock_mdoc_pid_example())
        }

        pub fn new_mock_sd_jwt_pid_example() -> Self {
            Self::new_mock_single(CredentialQuery::new_mock_sd_jwt_pid_example())
        }
    }

    impl CredentialQuery {
        pub fn new_mock_mdoc<'a>(
            id: &str,
            doc_type: &str,
            name_space: &'a str,
            attributes: impl IntoIterator<Item = &'a str>,
        ) -> Self {
            Self::new_mock_mdoc_with_name_spaces(
                id,
                doc_type,
                attributes.into_iter().map(|attribute| (name_space, attribute)),
            )
        }

        pub fn new_mock_mdoc_with_name_spaces<'a>(
            id: &str,
            doc_type: &str,
            attributes: impl IntoIterator<Item = (&'a str, &'a str)>,
        ) -> Self {
            CredentialQuery {
                id: id.try_into().expect("identifier should be valid"),
                format: CredentialQueryFormat::MsoMdoc {
                    doctype_value: doc_type.to_string(),
                },
                multiple: false,
                trusted_authorities: vec![],
                require_cryptographic_holder_binding: true,
                claims_selection: ClaimsSelection::All {
                    claims: attributes
                        .into_iter()
                        .map(|(name_space, attribute)| ClaimsQuery {
                            id: None,
                            path: vec_nonempty![
                                ClaimPath::SelectByKey(name_space.to_string()),
                                ClaimPath::SelectByKey(attribute.to_string()),
                            ],
                            values: vec![],
                            intent_to_retain: None,
                        })
                        .collect_vec()
                        .try_into()
                        .expect("should contain at least one attribute"),
                },
            }
        }

        pub fn new_mock_sd_jwt(id: &str, vcts: &[&str], attribute_paths: &[&[&str]]) -> Self {
            CredentialQuery {
                id: id.try_into().expect("identifier should be valid"),
                format: CredentialQueryFormat::SdJwt {
                    vct_values: vcts
                        .iter()
                        .copied()
                        .map(str::to_string)
                        .collect_vec()
                        .try_into()
                        .expect("`new_mock_sd_jwt` should be called with a non-empty slice of VCTs"),
                },
                multiple: false,
                trusted_authorities: vec![],
                require_cryptographic_holder_binding: true,
                claims_selection: ClaimsSelection::All {
                    claims: attribute_paths
                        .iter()
                        .map(|attributes| ClaimsQuery {
                            id: None,
                            path: attributes
                                .iter()
                                .map(|attribute| ClaimPath::SelectByKey(attribute.to_string()))
                                .collect_vec()
                                .try_into()
                                .expect(
                                    "`new_mock_sd_jwt` should be called with a slice of non-empty slices of claim \
                                     paths",
                                ),
                            values: vec![],
                            intent_to_retain: None,
                        })
                        .collect_vec()
                        .try_into()
                        .expect("should contain at least one attribute"),
                },
            }
        }

        pub fn new_mock_mdoc_iso_example() -> Self {
            Self::new_mock_mdoc(
                "mdoc_iso_example",
                EXAMPLE_DOC_TYPE,
                EXAMPLE_NAMESPACE,
                EXAMPLE_ATTRIBUTES.iter().copied(),
            )
        }

        pub fn new_mock_mdoc_pid_example() -> Self {
            Self::new_mock_mdoc(
                "mdoc_pid_example",
                PID_MDOC_DOCTYPE,
                PID_MDOC_DOCTYPE,
                ["bsn", "given_name", "family_name"],
            )
        }

        pub fn new_mock_sd_jwt_pid_example() -> Self {
            Self::new_mock_sd_jwt(
                "mock_sd_jwt_example",
                &[PID_ATTESTATION_TYPE],
                &[&["bsn"], &["given_name"], &["family_name"]],
            )
        }

        pub fn new_mock_sd_jwt_eu_pid_example() -> Self {
            Self::new_mock_sd_jwt(
                "mock_sd_jwt_example",
                &[ROOT_PID_ATTESTATION_TYPE],
                &[&["given_name"], &["family_name"]],
            )
        }
    }

    impl NormalizedCredentialRequests {
        pub fn new_mock_mdoc_from_slices(input: &[(&str, &[&[&str]])], intent_to_retain: Option<bool>) -> Self {
            input
                .iter()
                .copied()
                .enumerate()
                .map(|(index, (doctype, paths))| {
                    NormalizedCredentialRequest::new_mock_from_slices(
                        &format!("mdoc_{index}"),
                        MockCredentialFormat::MsoMdoc { intent_to_retain },
                        &[doctype],
                        paths,
                    )
                })
                .collect_vec()
                .try_into()
                .expect("should contain at least one request")
        }

        pub fn new_mock_sd_jwt_from_slices(input: &[(&[&str], &[&[&str]])]) -> Self {
            input
                .iter()
                .copied()
                .enumerate()
                .map(|(index, (credential_types, paths))| {
                    NormalizedCredentialRequest::new_mock_from_slices(
                        &format!("sd_jwt_{index}"),
                        MockCredentialFormat::SdJwt,
                        credential_types,
                        paths,
                    )
                })
                .collect_vec()
                .try_into()
                .expect("should contain at least one request")
        }

        pub fn new_mock_mdoc_iso_example() -> Self {
            vec![NormalizedCredentialRequest::new_mock_mdoc_iso_example()]
                .try_into()
                .unwrap()
        }

        pub fn new_mock_mdoc_pid_example() -> Self {
            vec![NormalizedCredentialRequest::new_mock_mdoc_pid_example()]
                .try_into()
                .unwrap()
        }

        pub fn new_mock_sd_jwt_pid_example() -> Self {
            vec![NormalizedCredentialRequest::new_mock_sd_jwt_pid_example()]
                .try_into()
                .unwrap()
        }

        pub fn example_with_single_credential() -> Self {
            vec![NormalizedCredentialRequest::new_mock_from_slices(
                "my_credential",
                MockCredentialFormat::MsoMdoc { intent_to_retain: None },
                &["org.iso.7367.2.1.mVC"],
                &[
                    &["org.iso.7367.2.1", "vehicle_holder"],
                    &["org.iso.18013.5.1", "first_name"],
                ],
            )]
            .try_into()
            .unwrap()
        }

        pub fn example_with_name_and_address() -> Self {
            vec![NormalizedCredentialRequest::new_mock_from_slices(
                "my_credential",
                MockCredentialFormat::SdJwt,
                &["https://credentials.example.com/identity_credential"],
                &[
                    &["last_name"],
                    &["first_name"],
                    &["address", "street_address"],
                    &["postal_code"],
                ],
            )]
            .try_into()
            .unwrap()
        }

        pub fn example_with_multiple_credentials() -> Self {
            vec![
                NormalizedCredentialRequest::new_mock_from_slices(
                    "pid",
                    MockCredentialFormat::SdJwt,
                    &["https://credentials.example.com/identity_credential"],
                    &[&["given_name"], &["family_name"], &["address", "street_address"]],
                ),
                NormalizedCredentialRequest::new_mock_from_slices(
                    "mdl",
                    MockCredentialFormat::MsoMdoc { intent_to_retain: None },
                    &["org.iso.7367.2.1.mVC"],
                    &[
                        &["org.iso.7367.2.1", "vehicle_holder"],
                        &["org.iso.18013.5.1", "first_name"],
                    ],
                ),
            ]
            .try_into()
            .unwrap()
        }
    }

    #[derive(Debug, Clone, Copy)]
    enum MockCredentialFormat {
        MsoMdoc { intent_to_retain: Option<bool> },
        SdJwt,
    }

    impl NormalizedCredentialRequest {
        pub fn with_aki(self, aki: Vec<KeyIdentifier>) -> Self {
            match self {
                Self::MsoMdoc {
                    id,
                    doctype_value,
                    claims,
                    ..
                } => Self::MsoMdoc {
                    id,
                    doctype_value,
                    claims,
                    aki,
                },
                Self::SdJwt {
                    id, vct_values, claims, ..
                } => Self::SdJwt {
                    id,
                    vct_values,
                    claims,
                    aki,
                },
            }
        }

        fn new_mock_from_slices(
            id: &str,
            format: MockCredentialFormat,
            credential_types: &[&str],
            paths: &[&[&str]],
        ) -> Self {
            let id = id.try_into().expect("identifier should be valid");

            let credential_types_iter = credential_types.iter().copied().map(str::to_string);
            let paths_iter = paths.iter().copied().map(|path| {
                let claim_path: Vec<_> = path
                    .iter()
                    .copied()
                    .map(|key| ClaimPath::SelectByKey(key.to_string()))
                    .collect();

                VecNonEmpty::try_from(claim_path).expect("empy path not allowed")
            });

            match format {
                MockCredentialFormat::MsoMdoc { intent_to_retain } => Self::MsoMdoc {
                    id,
                    doctype_value: credential_types_iter
                        .exactly_one()
                        .expect("should have exactly one credential type for mdoc"),
                    claims: paths_iter
                        .map(|path| MdocAttributeRequest { path, intent_to_retain })
                        .collect_vec()
                        .try_into()
                        .expect("should contain at least one claim"),
                    aki: vec![],
                },
                MockCredentialFormat::SdJwt => Self::SdJwt {
                    id,
                    vct_values: credential_types_iter
                        .collect_vec()
                        .try_into()
                        .expect("should have at least one credential type for SD-JWT"),
                    claims: paths
                        .iter()
                        .map(|path| SdJwtAttributeRequest {
                            path: SdJwtClaimsPathPointer::from_keys(path),
                        })
                        .collect_vec()
                        .try_into()
                        .expect("should contain at least one claim"),
                    aki: vec![],
                },
            }
        }

        pub fn new_mock_mdoc_iso_example() -> Self {
            let attributes = EXAMPLE_ATTRIBUTES
                .iter()
                .map(|attribute| vec![EXAMPLE_NAMESPACE, attribute])
                .collect_vec();

            Self::new_mock_from_slices(
                "mdoc_iso_example",
                MockCredentialFormat::MsoMdoc { intent_to_retain: None },
                &[EXAMPLE_DOC_TYPE],
                &attributes.iter().map(Vec::as_slice).collect_vec(),
            )
        }

        pub fn new_mock_mdoc_pid_example() -> Self {
            Self::new_mock_from_slices(
                "mdoc_pid_example",
                MockCredentialFormat::MsoMdoc { intent_to_retain: None },
                &[PID_MDOC_DOCTYPE],
                &[
                    &[PID_MDOC_DOCTYPE, "bsn"],
                    &[PID_MDOC_DOCTYPE, "given_name"],
                    &[PID_MDOC_DOCTYPE, "family_name"],
                ],
            )
        }

        pub fn new_mock_sd_jwt_pid_example() -> Self {
            Self::new_mock_from_slices(
                "sd_jwt_pid_example",
                MockCredentialFormat::SdJwt,
                &[PID_ATTESTATION_TYPE],
                &[&["bsn"], &["given_name"], &["family_name"]],
            )
        }
    }
}

#[cfg(test)]
mod test {
    use attestation_types::claim_path::SdJwtClaimsPathPointer;
    use attestation_types::claim_path::SdJwtClaimsPathPointerError;
    use rstest::rstest;
    use utils::vec_at_least::VecNonEmpty;
    use utils::vec_nonempty;

    use super::MdocAttributeRequest;
    use super::NormalizedCredentialRequest;
    use super::NormalizedCredentialRequests;
    use super::SdJwtAttributeRequest;
    use super::UnsupportedDcqlFeatures;
    use crate::ClaimPath;
    use crate::ClaimsQuery;
    use crate::ClaimsQueryValue;
    use crate::ClaimsSelection;
    use crate::CredentialQuery;
    use crate::Query;
    use crate::TrustedAuthoritiesQuery;

    #[rstest]
    #[case(
        Query::example_with_single_credential(),
        Ok(NormalizedCredentialRequests::example_with_single_credential())
    )]
    #[case(
        Query::example_with_multiple_credentials(),
        Ok(NormalizedCredentialRequests::example_with_multiple_credentials())
    )]
    #[case(Query::example_with_credential_sets(), Err(UnsupportedDcqlFeatures::CredentialSets))]
    #[case(Query::example_with_claim_sets(), Err(UnsupportedDcqlFeatures::ClaimSets))]
    #[case(
        Query::example_with_values(),
        Ok(NormalizedCredentialRequests::example_with_name_and_address())
    )]
    #[case(
        Query::new_mock_mdoc_iso_example(),
        Ok(NormalizedCredentialRequests::new_mock_mdoc_iso_example())
    )]
    #[case(
        Query::new_mock_mdoc_pid_example(),
        Ok(NormalizedCredentialRequests::new_mock_mdoc_pid_example())
    )]
    #[case(
        mdoc_query_multiple_queries(),
        Err(UnsupportedDcqlFeatures::MultipleCredentialQueries)
    )]
    #[case(
        mdoc_query_with_unsupported_trusted_authorities(),
        Err(UnsupportedDcqlFeatures::UnsupportedTrustedAuthority(vec_nonempty!["unsupported".to_string()]))
    )]
    #[case(mdoc_query_without_claims(), Err(UnsupportedDcqlFeatures::NoClaims))]
    #[case(mdoc_query_with_claim_sets(), Err(UnsupportedDcqlFeatures::ClaimSets))]
    #[case(
        mdoc_query_with_invalid_claim_path_variant_all(),
        Err(UnsupportedDcqlFeatures::UnsupportedClaimPathVariant)
    )]
    #[case(
        mdoc_query_with_invalid_claim_path_variant_by_index(),
        Err(UnsupportedDcqlFeatures::UnsupportedClaimPathVariant)
    )]
    #[case(mdoc_query_with_values(), Ok(normalized_mdoc_with_ns_attr()))]
    #[case(
        mdoc_query_without_cryptographic_holder_binding_requirement(),
        Err(UnsupportedDcqlFeatures::CryptographicHolderBindingNotRequired)
    )]
    #[case(sd_jwt_single_query(), Ok(sd_jwt_single_request()))]
    #[case(sd_jwt_values_query(), Ok(normalized_sd_jwt_family_name()))]
    #[case(sd_jwt_no_selectively_disclosable_query(), Err(UnsupportedDcqlFeatures::NoClaims))]
    #[case(sd_jwt_intent_to_retain_query(), Err(UnsupportedDcqlFeatures::IntentToRetainPresent))]
    fn test_conversion(
        #[case] query: Query,
        #[case] expected: Result<NormalizedCredentialRequests, UnsupportedDcqlFeatures>,
    ) {
        let result = NormalizedCredentialRequests::try_from(query.clone());

        assert_eq!(result, expected);

        // If the conversion succeeds, test that the conversion back matches the input.
        // Note: this requires that the input does not use `ClaimsQuery` identifiers, and that
        // claim values are stripped from the input before comparing, since normalization drops them.
        if let Ok(normalized) = result {
            assert_eq!(Query::from(normalized), strip_claim_values(query));
        }
    }

    fn key(key: &str) -> ClaimPath {
        ClaimPath::SelectByKey(key.to_string())
    }

    #[rstest]
    #[case(vec_nonempty![key("nationalities"), ClaimPath::SelectAll])]
    #[case(vec_nonempty![key("nationalities"), ClaimPath::SelectByInteger(0)])]
    #[case(vec_nonempty![key("degrees"), ClaimPath::SelectAll, key("type")])]
    #[case(vec_nonempty![key("matrix"), ClaimPath::SelectAll, ClaimPath::SelectAll])]
    fn sd_jwt_preserves_claim_path(#[case] path: VecNonEmpty<ClaimPath>) {
        let query = ClaimsQuery {
            id: None,
            path,
            values: vec![],
            intent_to_retain: None,
        };
        let normalized = SdJwtAttributeRequest::try_from(query.clone()).unwrap();
        assert_eq!(ClaimsQuery::from(normalized), query);
    }

    #[rstest]
    #[case(vec_nonempty![ClaimPath::SelectAll], false)]
    #[case(vec_nonempty![ClaimPath::SelectByInteger(0)], false)]
    #[case(vec_nonempty![key("rows"), ClaimPath::SelectAll, ClaimPath::SelectByInteger(-1)], true)]
    fn sd_jwt_rejects_invalid_claim_path(#[case] path: VecNonEmpty<ClaimPath>, #[case] negative_index: bool) {
        let query = ClaimsQuery {
            id: None,
            path: path.clone(),
            values: vec![],
            intent_to_retain: None,
        };
        let expected = if negative_index {
            SdJwtClaimsPathPointerError::NegativeArrayIndex(path)
        } else {
            SdJwtClaimsPathPointerError::NoLeadingClaimName(path)
        };

        assert_eq!(
            SdJwtAttributeRequest::try_from(query),
            Err(UnsupportedDcqlFeatures::InvalidSdJwtClaimPath(expected))
        );
    }

    fn mdoc_example_query_mutate_first_credential_query<F>(mutate: F) -> Query
    where
        F: FnOnce(CredentialQuery) -> CredentialQuery,
    {
        let mut query = Query::new_mock_mdoc_iso_example();
        query.credentials = vec![mutate(query.credentials.into_iter().next().unwrap())]
            .try_into()
            .unwrap();
        query
    }

    fn mdoc_query_multiple_queries() -> Query {
        mdoc_example_query_mutate_first_credential_query(|mut c| {
            c.multiple = true;
            c
        })
    }

    fn mdoc_query_with_unsupported_trusted_authorities() -> Query {
        mdoc_example_query_mutate_first_credential_query(|mut c| {
            c.trusted_authorities
                .push(TrustedAuthoritiesQuery::Other(vec_nonempty!["unsupported".to_string()]));
            c
        })
    }

    fn mdoc_query_without_claims() -> Query {
        mdoc_example_query_mutate_first_credential_query(|mut c| {
            c.claims_selection = ClaimsSelection::NoSelectivelyDisclosable;
            c
        })
    }

    fn mdoc_query_with_claim_sets() -> Query {
        mdoc_example_query_mutate_first_credential_query(|mut c| {
            c.claims_selection = ClaimsSelection::Combinations {
                claims: vec![mdoc_claims_query()].try_into().unwrap(),
                claim_sets: vec_nonempty![vec!["1".to_string().try_into().unwrap()].try_into().unwrap()],
            };
            c
        })
    }

    fn mdoc_query_with_invalid_claim_path_variant_all() -> Query {
        let claims_query = {
            let mut claims_query = mdoc_claims_query();
            claims_query.path = vec_nonempty![ClaimPath::SelectByKey("ns".to_string()), ClaimPath::SelectAll];
            claims_query
        };
        mdoc_example_query_mutate_first_credential_query(move |mut c| {
            c.claims_selection = ClaimsSelection::All {
                claims: vec![claims_query].try_into().unwrap(),
            };
            c
        })
    }

    fn mdoc_query_with_invalid_claim_path_variant_by_index() -> Query {
        let claims_query = {
            let mut claims_query = mdoc_claims_query();
            claims_query.path = vec_nonempty![ClaimPath::SelectByKey("ns".to_string()), ClaimPath::SelectByInteger(1)];
            claims_query
        };
        mdoc_example_query_mutate_first_credential_query(move |mut c| {
            c.claims_selection = ClaimsSelection::All {
                claims: vec![claims_query].try_into().unwrap(),
            };
            c
        })
    }

    fn mdoc_query_with_values() -> Query {
        let claims_query = {
            let mut claims_query = mdoc_claims_query();
            claims_query.values = vec![ClaimsQueryValue::Boolean(true)];
            claims_query
        };
        mdoc_example_query_mutate_first_credential_query(move |mut c| {
            c.claims_selection = ClaimsSelection::All {
                claims: vec![claims_query].try_into().unwrap(),
            };
            c
        })
    }

    fn mdoc_query_without_cryptographic_holder_binding_requirement() -> Query {
        mdoc_example_query_mutate_first_credential_query(move |mut c| {
            c.require_cryptographic_holder_binding = false;
            c
        })
    }

    fn mdoc_claims_query() -> ClaimsQuery {
        ClaimsQuery {
            id: None,
            path: vec_nonempty![
                ClaimPath::SelectByKey("ns".to_string()),
                ClaimPath::SelectByKey("attr".to_string()),
            ],
            values: vec![],
            intent_to_retain: Some(true),
        }
    }

    fn sd_jwt_single_query() -> Query {
        Query::new_mock_single(CredentialQuery::new_mock_sd_jwt(
            "sd_jwt_0",
            &["pid", "another_pid"],
            &[&["given_name"], &["family_name"], &["address", "street_address"]],
        ))
    }

    fn sd_jwt_single_request() -> NormalizedCredentialRequests {
        NormalizedCredentialRequests::new_mock_sd_jwt_from_slices(&[(
            &["pid", "another_pid"],
            &[&["given_name"], &["family_name"], &["address", "street_address"]],
        )])
    }

    fn normalized_mdoc_with_ns_attr() -> NormalizedCredentialRequests {
        vec![NormalizedCredentialRequest::MsoMdoc {
            id: "mdoc_iso_example".try_into().unwrap(),
            doctype_value: "org.iso.18013.5.1.mDL".to_string(),
            aki: vec![],
            claims: vec_nonempty![MdocAttributeRequest {
                path: vec_nonempty![
                    ClaimPath::SelectByKey("ns".to_string()),
                    ClaimPath::SelectByKey("attr".to_string()),
                ],
                intent_to_retain: Some(true),
            }],
        }]
        .try_into()
        .unwrap()
    }

    fn normalized_sd_jwt_family_name() -> NormalizedCredentialRequests {
        vec![NormalizedCredentialRequest::SdJwt {
            id: "intent_to_retain".try_into().unwrap(),
            vct_values: vec_nonempty!["pid".to_string()],
            aki: vec![],
            claims: vec_nonempty![SdJwtAttributeRequest {
                path: SdJwtClaimsPathPointer::from_keys(&["family_name"]),
            }],
        }]
        .try_into()
        .unwrap()
    }

    fn sd_jwt_values_query() -> Query {
        let mut credential_query = CredentialQuery::new_mock_sd_jwt("intent_to_retain", &["pid"], &[&["family_name"]]);

        credential_query.claims_selection = ClaimsSelection::All {
            claims: vec![ClaimsQuery {
                id: None,
                path: vec_nonempty![ClaimPath::SelectByKey("family_name".to_string())],
                values: vec![ClaimsQueryValue::String("Name".to_string())],
                intent_to_retain: None,
            }]
            .try_into()
            .unwrap(),
        };

        Query {
            credentials: vec![credential_query].try_into().unwrap(),
            credential_sets: vec![],
        }
    }

    fn sd_jwt_no_selectively_disclosable_query() -> Query {
        let mut credential_query = CredentialQuery::new_mock_sd_jwt("intent_to_retain", &["pid"], &[&["family_name"]]);

        credential_query.claims_selection = ClaimsSelection::NoSelectivelyDisclosable;

        Query {
            credentials: vec![credential_query].try_into().unwrap(),
            credential_sets: vec![],
        }
    }

    fn sd_jwt_intent_to_retain_query() -> Query {
        let mut credential_query = CredentialQuery::new_mock_sd_jwt("intent_to_retain", &["pid"], &[&["family_name"]]);

        credential_query.claims_selection = ClaimsSelection::All {
            claims: vec![ClaimsQuery {
                id: None,
                path: vec_nonempty![ClaimPath::SelectByKey("family_name".to_string())],
                values: vec![],
                intent_to_retain: Some(true),
            }]
            .try_into()
            .unwrap(),
        };

        Query {
            credentials: vec![credential_query].try_into().unwrap(),
            credential_sets: vec![],
        }
    }

    fn strip_claim_values(query: Query) -> Query {
        Query {
            credentials: query
                .credentials
                .into_iter()
                .map(|mut cq| {
                    if let ClaimsSelection::All { claims } = cq.claims_selection {
                        cq.claims_selection = ClaimsSelection::All {
                            claims: claims
                                .into_iter()
                                .map(|mut c| {
                                    c.values = vec![];
                                    c
                                })
                                .collect::<Vec<_>>()
                                .try_into()
                                .unwrap(),
                        };
                    }
                    cq
                })
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
            credential_sets: query.credential_sets,
        }
    }
}
