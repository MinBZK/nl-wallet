use std::collections::HashSet;

use attestation_types::claim_path::ClaimPath;
use attestation_types::claim_path::MdocDataElementPath;
use attestation_types::claim_path::SdJwtClaimsPathPointer;
use attestation_types::credential_format::Format;
use attestation_types::credential_kind::CredentialKind;
use crypto::x509::CertificateNameError;
use crypto::x509::KeyIdentifier;
use dcql::CredentialQueryIdentifier;
use dcql::disclosure::DisclosedCredential;
use dcql::normalized::NormalizedCredentialRequest;
use dcql::unique_id_vec::MayHaveUniqueId;
use indexmap::IndexMap;
use itertools::Itertools;
use mdoc::DataElementIdentifier;
use mdoc::DataElementValue;
use mdoc::ItemsRequest;
use mdoc::NameSpace;
use mdoc::holder::disclosure::claim_path_to_mdoc_path;
use mdoc::verifier::DisclosedDocument;
use sd_jwt::sd_jwt::VerifiedSdJwtPresentation;
use serde::Deserialize;
use serde::Serialize;
use token_status_list::verification::verifier::RevocationStatus;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

use crate::attributes::Attribute;
use crate::attributes::Attributes;
use crate::attributes::AttributesError;
use crate::validity::IssuanceValidity;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "format", content = "attributes", rename_all = "snake_case")]
pub enum DisclosedAttributes {
    MsoMdoc(IndexMap<NameSpace, IndexMap<String, Attribute>>),
    #[serde(rename = "dc+sd-jwt")]
    SdJwt(Attributes),
}

impl DisclosedAttributes {
    pub fn has_claim_path(&self, claim_path: &VecNonEmpty<ClaimPath>) -> bool {
        match self {
            Self::MsoMdoc(name_spaces) => claim_path_to_mdoc_path(claim_path)
                .and_then(|(name_space_id, attribute_id)| {
                    name_spaces
                        .get(name_space_id)
                        .map(|name_space| name_space.contains_key(attribute_id))
                })
                .unwrap_or(false),
            Self::SdJwt(attributes) => attributes.has_claim_path(claim_path),
        }
    }

    /// Only keep the attributes specified by a list of claim paths, removing any other other claims.
    pub fn prune<'a>(&mut self, keep_claim_paths: impl IntoIterator<Item = &'a VecNonEmpty<ClaimPath>>) {
        match self {
            Self::MsoMdoc(name_spaces) => {
                let mdoc_paths = keep_claim_paths
                    .into_iter()
                    .flat_map(claim_path_to_mdoc_path)
                    .collect::<HashSet<_>>();

                name_spaces.retain(|doc_type, name_space| {
                    name_space
                        .retain(|name_space_id, _| mdoc_paths.contains(&(doc_type.as_str(), name_space_id.as_str())));

                    !name_space.is_empty()
                });
            }
            Self::SdJwt(attributes) => attributes.prune(keep_claim_paths),
        }
    }
}

impl TryFrom<IndexMap<NameSpace, IndexMap<DataElementIdentifier, DataElementValue>>> for DisclosedAttributes {
    type Error = AttributesError;

    fn try_from(
        map: IndexMap<NameSpace, IndexMap<DataElementIdentifier, DataElementValue>>,
    ) -> Result<Self, Self::Error> {
        Ok(DisclosedAttributes::MsoMdoc(
            map.into_iter()
                .map(|(namespace, attributes)| {
                    Ok((
                        namespace,
                        attributes
                            .into_iter()
                            .map(|(key, value)| Ok((key, value.try_into()?)))
                            .collect::<Result<_, Self::Error>>()?,
                    ))
                })
                .collect::<Result<_, Self::Error>>()?,
        ))
    }
}

/// Attestation that was disclosed; consisting of attributes, validity information and the issuer CA's common name.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DisclosedAttestation {
    pub attestation_type: String,
    #[serde(flatten)]
    pub attributes: DisclosedAttributes,

    /// The issuer CA's common name
    pub ca: String,
    pub issuance_validity: IssuanceValidity,
    pub revocation_status: Option<RevocationStatus>,

    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub aki: Vec<KeyIdentifier>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisclosedAttestations {
    /// The identifier of the [`dcql::CredentialQuery`] that this attestation is a disclosure of.
    pub id: CredentialQueryIdentifier,

    pub attestations: VecNonEmpty<DisclosedAttestation>,
}

impl MayHaveUniqueId for DisclosedAttestations {
    fn id(&self) -> Option<&str> {
        Some(self.id.as_ref())
    }
}

impl TryFrom<DisclosedDocument> for DisclosedAttestation {
    type Error = DisclosedAttestationError;

    fn try_from(doc: DisclosedDocument) -> Result<Self, Self::Error> {
        Ok(DisclosedAttestation {
            attestation_type: doc.doc_type,
            attributes: doc.attributes.try_into()?,
            ca: doc.ca,
            issuance_validity: (&doc.validity_info).try_into()?,
            revocation_status: doc.revocation_status,
            aki: doc.aki,
        })
    }
}

impl TryFrom<VerifiedSdJwtPresentation> for DisclosedAttestation {
    type Error = DisclosedAttestationError;

    fn try_from(sd_jwt_presentation: VerifiedSdJwtPresentation) -> Result<Self, Self::Error> {
        let attributes = DisclosedAttributes::SdJwt(sd_jwt_presentation.sd_jwt().decoded_claims()?.try_into()?);
        let ca = sd_jwt_presentation
            .issuer_leaf_certificate()
            .issuer_common_names()?
            .first()
            .ok_or(DisclosedAttestationError::EmptyIssuerCommonName)?
            .to_string();

        let revocation_status = sd_jwt_presentation.revocation_status();

        let aki = sd_jwt_presentation
            .sd_jwt()
            .issuer_certificate_chain()
            .into_nonempty_iter()
            .filter_map(|cert| cert.authority_key_id())
            .collect_vec();

        let claims = sd_jwt_presentation.into_claims();

        let issuance_validity = IssuanceValidity::new(
            claims.iat.into(),
            claims.nbf.map(Into::into),
            claims.exp.map(Into::into),
        );

        Ok(DisclosedAttestation {
            attestation_type: claims.vct,
            attributes,
            ca,
            issuance_validity,
            revocation_status,
            aki,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DisclosedAttestationError {
    #[error("error converting to attributes: {0}")]
    IntoAttributes(#[from] AttributesError),

    #[error("parse error while converting validity_info: {0}")]
    ParseError(#[from] chrono::ParseError),

    #[error("error converting SD JWT to disclosed object: {0}")]
    DisclosedObjectConversion(#[from] sd_jwt::error::DecoderError),

    #[error("missing issuer certificate in SD JWT")]
    MissingIssuerCertificate,

    #[error("error reading issuer certificate: {0}")]
    CertificateNameError(#[from] CertificateNameError),

    #[error("empty issuer common name in SD JWT issuer certificate")]
    EmptyIssuerCommonName,
}

impl DisclosedCredential for DisclosedAttestation {
    fn format(&self) -> Format {
        match &self.attributes {
            DisclosedAttributes::MsoMdoc(_) => Format::MsoMdoc,
            DisclosedAttributes::SdJwt(_) => Format::SdJwt,
        }
    }

    fn credential_type(&self) -> &str {
        &self.attestation_type
    }

    fn aki(&self) -> &[KeyIdentifier] {
        &self.aki
    }

    fn missing_claim_paths<'a, 'b>(
        &'a self,
        request_claim_paths: impl IntoIterator<Item = &'b VecNonEmpty<ClaimPath>>,
    ) -> HashSet<VecNonEmpty<ClaimPath>> {
        request_claim_paths
            .into_iter()
            .flat_map(|claim_path| (!self.attributes.has_claim_path(claim_path)).then(|| claim_path.clone()))
            .collect()
    }
}

/// The claim paths requested from a credential, typed for the credential format of the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestedClaimPaths {
    MsoMdoc(VecNonEmpty<MdocDataElementPath>),
    SdJwt(VecNonEmpty<SdJwtClaimsPathPointer>),
}

impl RequestedClaimPaths {
    pub fn format(&self) -> Format {
        match self {
            Self::MsoMdoc(_) => Format::MsoMdoc,
            Self::SdJwt(_) => Format::SdJwt,
        }
    }
}

pub trait AttestationRequest {
    fn format(&self) -> Format;
    fn credential_types(&self) -> impl NonEmptyIterator<Item = String>;
    fn claim_paths(&self) -> impl Iterator<Item = VecNonEmpty<ClaimPath>>;
    fn requested_claim_paths(&self) -> RequestedClaimPaths;
    fn aki(&self) -> &[KeyIdentifier];

    /// The requested attestation types, each combined with the single format the request is made in.
    fn credential_kinds(&self) -> HashSet<CredentialKind> {
        let format = self.format();

        self.credential_types()
            .map(|attestation_type| CredentialKind::new(format, attestation_type))
            .collect()
    }
}

impl AttestationRequest for NormalizedCredentialRequest {
    fn format(&self) -> Format {
        self.format()
    }

    fn credential_types(&self) -> impl NonEmptyIterator<Item = String> {
        match self.clone() {
            Self::MsoMdoc { doctype_value, .. } => vec_nonempty![doctype_value].into_nonempty_iter(),
            Self::SdJwt { vct_values, .. } => vct_values.into_nonempty_iter(),
        }
    }

    fn claim_paths(&self) -> impl Iterator<Item = VecNonEmpty<ClaimPath>> {
        self.claim_paths()
    }

    fn requested_claim_paths(&self) -> RequestedClaimPaths {
        match self {
            Self::MsoMdoc { claims, .. } => {
                RequestedClaimPaths::MsoMdoc(claims.nonempty_iter().map(|claim| claim.path.clone()).collect())
            }
            Self::SdJwt { claims, .. } => {
                RequestedClaimPaths::SdJwt(claims.nonempty_iter().map(|claim| claim.path.clone()).collect())
            }
        }
    }

    fn aki(&self) -> &[KeyIdentifier] {
        self.aki()
    }
}

impl AttestationRequest for ItemsRequest {
    fn format(&self) -> Format {
        Format::MsoMdoc
    }

    fn credential_types(&self) -> impl NonEmptyIterator<Item = String> {
        vec_nonempty![self.doc_type.clone()].into_nonempty_iter()
    }

    fn claim_paths(&self) -> impl Iterator<Item = VecNonEmpty<ClaimPath>> {
        self.claims().into_iter().map(MdocDataElementPath::into_vec_nonempty)
    }

    fn requested_claim_paths(&self) -> RequestedClaimPaths {
        RequestedClaimPaths::MsoMdoc(self.claims().collect())
    }

    fn aki(&self) -> &[KeyIdentifier] {
        &[]
    }
}

impl<T: AttestationRequest> AttestationRequest for &T {
    fn format(&self) -> Format {
        (*self).format()
    }

    fn credential_types(&self) -> impl NonEmptyIterator<Item = String> {
        (*self).credential_types()
    }

    fn claim_paths(&self) -> impl Iterator<Item = VecNonEmpty<ClaimPath>> {
        (*self).claim_paths()
    }

    fn requested_claim_paths(&self) -> RequestedClaimPaths {
        (*self).requested_claim_paths()
    }

    fn aki(&self) -> &[KeyIdentifier] {
        (*self).aki()
    }
}

#[cfg(test)]
mod test {
    use attestation_types::claim_path::ClaimPath;
    use attestation_types::credential_format::Format;
    use chrono::Utc;
    use dcql::disclosure::DisclosedCredential;
    use indexmap::IndexMap;
    use itertools::Itertools;
    use mdoc::examples::EXAMPLE_ATTRIBUTES;
    use mdoc::examples::EXAMPLE_DOC_TYPE;
    use mdoc::examples::EXAMPLE_NAMESPACE;
    use rstest::rstest;
    use serde_json::json;
    use token_status_list::verification::verifier::RevocationStatus;
    use utils::vec_at_least::NonEmptyIterator;
    use utils::vec_at_least::VecNonEmpty;
    use utils::vec_nonempty;

    use super::DisclosedAttestation;
    use super::DisclosedAttributes;
    use crate::attributes::Attribute;
    use crate::validity::IssuanceValidity;

    impl DisclosedAttestation {
        fn mdoc_example() -> Self {
            Self {
                attestation_type: EXAMPLE_DOC_TYPE.to_string(),
                attributes: DisclosedAttributes::MsoMdoc(IndexMap::from([(
                    EXAMPLE_NAMESPACE.to_string(),
                    EXAMPLE_ATTRIBUTES
                        .iter()
                        .map(|attribute| (attribute.to_string(), Attribute::Null))
                        .collect(),
                )])),
                ca: "Example CA".to_string(),
                issuance_validity: IssuanceValidity::new(Utc::now(), None, None),
                revocation_status: Some(RevocationStatus::Valid),
                aki: vec![],
            }
        }

        fn sd_jwt_example() -> Self {
            Self {
                attestation_type: EXAMPLE_DOC_TYPE.to_string(),
                attributes: DisclosedAttributes::SdJwt(
                    IndexMap::from([
                        ("family_name".to_string(), Attribute::Null),
                        (
                            "address".to_string(),
                            Attribute::Object(IndexMap::from([("street".to_string(), Attribute::Null)])),
                        ),
                    ])
                    .into(),
                ),
                ca: "Example CA".to_string(),
                issuance_validity: IssuanceValidity::new(Utc::now(), None, None),
                revocation_status: Some(RevocationStatus::Valid),
                aki: vec![],
            }
        }
    }

    #[rstest]
    #[case(&[], &[])]
    #[case(&[claim_path(&vec_nonempty!["pid", "bsn"])], &[("pid", ["bsn"].as_slice())])]
    #[case(
        &[
            claim_path(&vec_nonempty!["pid", "family_name"]),
            claim_path(&vec_nonempty!["address", "street_address"]),
            claim_path(&vec_nonempty!["pid", "given_name"]),
        ],
        &[("pid", ["given_name", "family_name"].as_slice()), ("address", ["street_address"].as_slice())],
    )]
    #[case(
        &[
            claim_path(&vec_nonempty!["pid", "favourite_colour"]),
            claim_path(&vec_nonempty!["too_short"]),
            claim_path(&vec_nonempty!["pid", "bsn"]),
            claim_path(&vec_nonempty!["some", "long", "path"]),
            claim_path(&vec_nonempty!["swallow", "average_airspeed"]),
        ],
        &[("pid", ["bsn"].as_slice())],
    )]
    fn test_disclosed_attributes_prune(
        #[case] keep_claim_paths: &[VecNonEmpty<ClaimPath>],
        #[case] expected_attributes: &[(&str, &[&str])],
    ) {
        let mut pruned_attributes = DisclosedAttributes::MsoMdoc(IndexMap::from([
            (
                "pid".to_string(),
                IndexMap::from([
                    ("bsn".to_string(), Attribute::Text("123456789".to_string())),
                    ("given_name".to_string(), Attribute::Text("John".to_string())),
                    ("family_name".to_string(), Attribute::Text("Doe".to_string())),
                ]),
            ),
            (
                "address".to_string(),
                IndexMap::from([
                    ("street_address".to_string(), Attribute::Text("Main Street".to_string())),
                    ("house_number".to_string(), Attribute::Text("123".to_string())),
                ]),
            ),
        ]));

        pruned_attributes.prune(keep_claim_paths.iter());

        if let DisclosedAttributes::MsoMdoc(attributes) = &pruned_attributes {
            for ((name_space_id, attributes), (expected_name_space_id, expected_attributes)) in
                attributes.iter().zip_eq(expected_attributes.iter())
            {
                assert_eq!(name_space_id, expected_name_space_id);
                itertools::assert_equal(attributes.keys(), expected_attributes.iter());
            }
        } else {
            panic!()
        };
    }

    #[rstest]
    #[case(json!([
        {
            "attestation_type": "com.example.pid",
            "ca": "ca.example.com",
            "issuance_validity": {
                "signed": "2014-11-28 12:00:09 UTC",
                "validFrom": "2014-11-28 12:00:09 UTC",
                "validUntil": "2014-11-28 12:00:09 UTC"
            },
            "format": "mso_mdoc",
            "attributes": {
                "com.example.pid": {
                    "bsn": {
                        "type": "text",
                        "value": "0912345678"
                    }
                }
            }
        },
        {
            "attestation_type": "com.example.address",
            "ca": "ca.example.com",
            "issuance_validity": {
                "signed": "2014-11-28 12:00:09 UTC",
                "validFrom": "2014-11-28 12:00:09 UTC",
                "validUntil": "2014-11-28 12:00:09 UTC"
            },
            "format": "mso_mdoc",
            "attributes": {
                "com.example.address": {
                    "street": {
                        "type": "text",
                        "value": "Hoofdstraat"
                    }
                }
            }
        }
    ]))]
    #[case(json!([
        {
            "attestation_type": "com.example.pid",
            "ca": "ca.example.com",
            "issuance_validity": {
                "signed": "2014-11-28 12:00:09 UTC",
                "validFrom": "2014-11-28 12:00:09 UTC",
                "validUntil": "2014-11-28 12:00:09 UTC"
            },
            "format": "mso_mdoc",
            "attributes": {
                "com.example.pid": {
                    "bsn": {
                        "type": "text",
                        "value": "0912345678"
                    }
                }
            }
        },
        {
            "attestation_type": "com.example.address",
            "ca": "ca.example.com",
            "issuance_validity": {
                "signed": "2014-11-28 12:00:09 UTC",
                "validFrom": "2014-11-28 12:00:09 UTC",
                "validUntil": "2014-11-28 12:00:09 UTC"
            },
            "format": "dc+sd-jwt",
            "attributes": {
                "address": {
                    "type": "object",
                    "value": {
                        "street": {"type": "text", "value": "Main St"},
                        "house_number": {"type": "number", "value": 123},
                        "locality": {"type": "text", "value": "Anytown"},
                        "region": {"type": "text", "value": "Anystate"},
                        "country": {"type": "text", "value": "US"}
                    }
                }
            }
        }
    ]))]
    #[case(json!([
        {
            "attestation_type": "com.example.pid",
            "ca": "ca.example.com",
            "issuance_validity": {
                "signed": "2014-11-28 12:00:09 UTC",
                "validFrom": "2014-11-28 12:00:09 UTC",
                "validUntil": "2014-11-28 12:00:09 UTC"
            },
            "format": "dc+sd-jwt",
            "attributes": {
                "nationalities": {
                    "type": "array",
                    "value": [
                        {
                            "type": "text",
                            "value": "DE"
                        },
                        {
                            "type": "text",
                            "value": "NL"
                        }
                    ]
                },
                "is_over_65": {
                    "type": "bool",
                    "value": true
                },
                "address": {
                    "type": "object",
                    "value": {
                        "street": {
                            "type": "text",
                            "value": "Main St"
                        },
                        "house": {
                            "type": "object",
                            "value": {
                                "number": {
                                    "type": "number",
                                    "value": 123
                                },
                                "letter": {
                                    "type": "text",
                                    "value": "A"
                                }
                            }
                        }
                    }
                }
            }
        }
    ]))]
    fn serialize_disclosed_attestation_ok(#[case] attestations: serde_json::Value) {
        serde_json::from_value::<Vec<DisclosedAttestation>>(attestations).unwrap();
    }

    fn claim_path(elements: &VecNonEmpty<&str>) -> VecNonEmpty<ClaimPath> {
        elements
            .nonempty_iter()
            .map(|key| ClaimPath::SelectByKey(key.to_string()))
            .collect()
    }

    #[rstest]
    #[case(Format::MsoMdoc, vec![], vec![])]
    #[case(
        Format::MsoMdoc,
        vec![
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "family_name"]),
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "issue_date"]),
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "expiry_date"]),
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "document_number"]),
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "portrait"]),
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "driving_privileges"]),
        ],
        vec![],
    )]
    #[case(
        Format::MsoMdoc,
        vec![claim_path(&vec_nonempty!["org.iso.18013.5.1", "is_rich"])],
        vec![claim_path(&vec_nonempty!["org.iso.18013.5.1", "is_rich"])],
    )]
    #[case(
        Format::MsoMdoc,
        vec![
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "family_name"]),
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "is_rich"]),
        ],
        vec![claim_path(&vec_nonempty!["org.iso.18013.5.1", "is_rich"])],
    )]
    #[case(
        Format::MsoMdoc,
        vec![
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "family_name"]),
            claim_path(&vec_nonempty!["vroom", "driving_privileges"]),
        ],
        vec![claim_path(&vec_nonempty!["vroom", "driving_privileges"])],
    )]
    #[case(
        Format::MsoMdoc,
        vec![
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "portrait"]),
            claim_path(&vec_nonempty!["foobar"]),
            claim_path(&vec_nonempty!["org.iso.18013.5.1", "driving_privileges"]),
            claim_path(&vec_nonempty!["foobar", "bleh", "blah"]),
        ],
        vec![
            claim_path(&vec_nonempty!["foobar", "bleh", "blah"]),
            claim_path(&vec_nonempty!["foobar"]),
        ],
    )]
    #[case(
        Format::MsoMdoc,
        vec![vec_nonempty![ClaimPath::SelectAll]],
        vec![vec_nonempty![ClaimPath::SelectAll]]
    )]
    #[case(Format::SdJwt, vec![], vec![])]
    #[case::whole_sd_jwt_object(Format::SdJwt, vec![claim_path(&vec_nonempty!["address"])], vec![])]
    #[case(
        Format::SdJwt,
        vec![
            claim_path(&vec_nonempty!["address", "street"]),
            claim_path(&vec_nonempty!["family_name"]),
        ],
        vec![],
    )]
    #[case(
        Format::SdJwt,
        vec![
            claim_path(&vec_nonempty!["family_name", "something"]),
            claim_path(&vec_nonempty!["address"]),
            claim_path(&vec_nonempty!["address", "house_number", "something"]),
        ],
        vec![
            claim_path(&vec_nonempty!["family_name", "something"]),
            claim_path(&vec_nonempty!["address", "house_number", "something"]),
        ],
    )]
    #[case(
        Format::SdJwt,
        vec![
            claim_path(&vec_nonempty!["address", "street"]),
            claim_path(&vec_nonempty!["address", "house_number"]),
        ],
        vec![claim_path(&vec_nonempty!["address", "house_number"])],
    )]
    fn test_disclosed_attestation_missing_claim_paths(
        #[case] credential_format: Format,
        #[case] request_claim_paths: Vec<VecNonEmpty<ClaimPath>>,
        #[case] expected_missing_attributes: Vec<VecNonEmpty<ClaimPath>>,
    ) {
        let disclosed_attestation = match credential_format {
            Format::MsoMdoc => DisclosedAttestation::mdoc_example(),
            Format::SdJwt => DisclosedAttestation::sd_jwt_example(),
        };

        let missing_attributes = disclosed_attestation.missing_claim_paths(&request_claim_paths);

        assert_eq!(missing_attributes, expected_missing_attributes.into_iter().collect());
    }
}
