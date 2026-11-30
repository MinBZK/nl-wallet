use attestation_types::status_claim::StatusListClaim;
use chrono::DateTime;
use chrono::Utc;
use dcql::ClaimsQuery;
use dcql::CredentialQueryFormat;
use serde::Deserialize;
use serde::Serialize;
use serde_with::FromInto;
use serde_with::TryFromInto;
use serde_with::serde_as;
use url::Url;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

use super::status::StatusWireFormat;
use super::validation::RegistrationCertificateValidationError;

/// Persisted in wallet events as part of [`Organization`](crate::organization::Organization).
/// Events are retained, so changes must preserve deserialization of existing records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultiLanguageString {
    pub lang: String,
    pub value: String,
}

pub type MultiLanguageStringSet = VecNonEmpty<MultiLanguageString>;

#[derive(Deserialize)]
#[serde(untagged)]
enum ServiceDescriptionsWireFormat {
    Nested(VecNonEmpty<MultiLanguageStringSet>),
    Flat(MultiLanguageStringSet),
}

/// ETSI TS 119 475 Annex B models this as an array of arrays, while the EUDI reference implementation sends a single
/// array of objects. Both forms are accepted and normalized to the nested ETSI representation.
impl From<ServiceDescriptionsWireFormat> for VecNonEmpty<MultiLanguageStringSet> {
    fn from(descriptions: ServiceDescriptionsWireFormat) -> Self {
        match descriptions {
            ServiceDescriptionsWireFormat::Nested(descriptions) => descriptions,
            ServiceDescriptionsWireFormat::Flat(description) => vec_nonempty![description],
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Credential {
    #[serde(flatten)]
    pub format: CredentialQueryFormat,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim: Option<Vec<ClaimsQuery>>,
}

#[derive(Deserialize)]
pub struct SupervisoryAuthority {
    pub email: Option<String>,
    pub phone: Option<String>,
    pub uri: Option<Url>,
}

/// Intermediary data is parsed so it is not discarded, but its WRPAC binding is deliberately left to PVW-6062.
#[derive(Deserialize)]
pub struct Intermediary {
    pub sub: String,
    #[serde(alias = "name")]
    pub sname: Option<String>,
}

/// Wire representation; deserialize into [`ParsedRegistrationCertificate`] before using the payload.
#[serde_as]
#[derive(Deserialize)]
pub struct UncheckedRegistrationCertificate {
    pub name: Option<String>,
    pub sub: String,
    pub sub_ln: Option<String>,
    pub sub_gn: Option<String>,
    pub sub_fn: Option<String>,
    pub country: String,
    pub registry_uri: Url,
    pub support_uri: String,
    pub info_uri: Option<Url>,
    pub privacy_policy: Option<Url>,
    #[serde_as(deserialize_as = "FromInto<ServiceDescriptionsWireFormat>")]
    pub srv_description: VecNonEmpty<MultiLanguageStringSet>,
    pub supervisory_authority: SupervisoryAuthority,
    pub entitlements: VecNonEmpty<Url>,
    pub credentials: Option<Vec<Credential>>,
    pub purpose: Option<MultiLanguageStringSet>,
    pub intended_use_id: Option<String>,
    pub provides_attestations: Option<Vec<Credential>>,
    pub public_body: Option<bool>,
    #[serde(with = "chrono::serde::ts_seconds")]
    pub iat: DateTime<Utc>,
    #[serde(default, with = "chrono::serde::ts_seconds_option")]
    pub exp: Option<DateTime<Utc>>,
    #[serde_as(deserialize_as = "TryFromInto<StatusWireFormat>")]
    pub status: StatusListClaim,
    pub policy_id: Vec<String>,
    pub certificate_policy: Url,
    pub intermediary: Option<Intermediary>,
}

impl jwt::JwtTyp for UncheckedRegistrationCertificate {
    const TYP: &'static str = jwt::jades_b_b::JADES_B_B_JWT_TYP;
}

impl cose::CoseTyp for UncheckedRegistrationCertificate {
    const TYP: &'static str = cose::wrprc_cwt::WRPRC_CWT_TYPE;
}

impl cose::Validity for UncheckedRegistrationCertificate {
    fn expiration(&self) -> Option<DateTime<Utc>> {
        self.exp
    }

    /// ETSI TS 119 475 V1.2.1 does not define an `nbf` field for the registration certificate.
    fn not_before(&self) -> Option<DateTime<Utc>> {
        None
    }
}

#[derive(Debug)]
pub enum Subject {
    LegalPerson { legal_name: String },
    NaturalPerson { given_name: String, family_name: String },
}

/// A payload whose intrinsic field and cross-field rules have been checked during parsing.
///
/// This does not establish signature trust, WRPAC binding, current validity, revocation status, or query authorization.
/// The payload is read-only so those intrinsic guarantees cannot be invalidated after construction.
#[derive(Deserialize)]
#[serde(try_from = "UncheckedRegistrationCertificate")]
pub struct ParsedRegistrationCertificate {
    payload: UncheckedRegistrationCertificate,
    subject: Subject,
}

impl TryFrom<UncheckedRegistrationCertificate> for ParsedRegistrationCertificate {
    type Error = RegistrationCertificateValidationError;

    fn try_from(payload: UncheckedRegistrationCertificate) -> Result<Self, Self::Error> {
        let subject = payload.parse_structure()?;

        Ok(Self { payload, subject })
    }
}

impl ParsedRegistrationCertificate {
    pub fn payload(&self) -> &UncheckedRegistrationCertificate {
        &self.payload
    }

    pub fn subject(&self) -> &Subject {
        &self.subject
    }
}

impl jwt::JwtTyp for ParsedRegistrationCertificate {
    const TYP: &'static str = jwt::jades_b_b::JADES_B_B_JWT_TYP;
}

impl cose::CoseTyp for ParsedRegistrationCertificate {
    const TYP: &'static str = cose::wrprc_cwt::WRPRC_CWT_TYPE;
}

impl cose::Validity for ParsedRegistrationCertificate {
    fn expiration(&self) -> Option<DateTime<Utc>> {
        self.payload.expiration()
    }

    fn not_before(&self) -> Option<DateTime<Utc>> {
        self.payload.not_before()
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use dcql::CredentialQueryFormat;
    use rstest::rstest;
    use serde_json::Value;
    use serde_json::json;

    use super::super::RegistrationCertificateValidationError;
    use super::super::mock::ANNEX_C_EXAMPLE;
    use super::super::test::valid_payload_json;
    use super::super::validation::SERVICE_PROVIDER_ENTITLEMENT;
    use super::Credential;
    use super::ParsedRegistrationCertificate;
    use super::UncheckedRegistrationCertificate;

    #[test]
    fn deserialize_valid_payload() {
        let certificate: ParsedRegistrationCertificate = serde_json::from_value(valid_payload_json()).unwrap();

        assert_eq!(certificate.payload().sub, "LEIXG-529900T8BM49AURSDO55");
    }

    #[rstest]
    #[case::invalid_country("country", json!("N"), RegistrationCertificateValidationError::InvalidCountry)]
    #[case::ambiguous_subject("sub_gn", json!("Jane"), RegistrationCertificateValidationError::AmbiguousSubjectType)]
    #[case::missing_credentials("credentials", json!(null), RegistrationCertificateValidationError::MissingServiceProviderCredentials)]
    #[case::missing_purpose("purpose", json!(null), RegistrationCertificateValidationError::MissingServiceProviderPurpose)]
    fn reject_intrinsically_invalid_payload_during_deserialization(
        #[case] field: &str,
        #[case] value: Value,
        #[case] expected_error: RegistrationCertificateValidationError,
    ) {
        let mut json = valid_payload_json();
        json["entitlements"] = json!([SERVICE_PROVIDER_ENTITLEMENT]);
        json[field] = value;

        let error = serde_json::from_value::<ParsedRegistrationCertificate>(json).unwrap_err();

        assert_eq!(error.to_string(), expected_error.to_string());
    }

    #[test]
    fn parse_annex_c_example() {
        let json: Value = serde_json::from_str(ANNEX_C_EXAMPLE).unwrap();
        assert_eq!(
            json["credentials"][0]["claim"][0]["path"],
            json!(["age_equal_or_over", "18"])
        );
        let payload: UncheckedRegistrationCertificate = serde_json::from_str(ANNEX_C_EXAMPLE).unwrap();

        assert_eq!(payload.srv_description.as_slice().len(), 1);
        assert_matches!(
            &payload.credentials.as_ref().unwrap()[0].format,
            CredentialQueryFormat::SdJwt { .. }
        );
        assert_eq!(
            payload.intermediary.as_ref().unwrap().sname.as_deref(),
            Some("Intermediary Services Ltd.")
        );
        assert_matches!(ParsedRegistrationCertificate::try_from(payload), Ok(_));
    }

    #[test]
    fn accept_flat_service_description() {
        let mut json = valid_payload_json();
        json["srv_description"] = json!([{"lang": "en", "value": "Service"}, {"lang": "nl", "value": "Dienst"}]);

        let payload: UncheckedRegistrationCertificate = serde_json::from_value(json).unwrap();
        assert_eq!(payload.srv_description.as_slice().len(), 1);
        assert_eq!(payload.srv_description[0].as_slice().len(), 2);
    }

    #[test]
    fn reject_registry_content_field_in_wrprc_payload() {
        let mut json = valid_payload_json();
        json["srv_description"] = json!([[{"lang": "en-US", "content": "Service"}]]);

        assert!(serde_json::from_value::<UncheckedRegistrationCertificate>(json).is_err());
    }

    #[test]
    fn credential_claim_values_reject_other_json_types() {
        let valid: Credential = serde_json::from_value(json!({
            "format": "dc+sd-jwt",
            "meta": { "vct_values": ["urn:eudi:pid:1"] },
            "claim": [{ "path": ["age"], "values": ["18", 18, true] }]
        }))
        .unwrap();
        assert_eq!(valid.claim.unwrap()[0].values.len(), 3);

        for invalid_value in [json!(null), json!(1.5), json!([]), json!({})] {
            let result = serde_json::from_value::<Credential>(json!({
                "format": "dc+sd-jwt",
                "meta": { "vct_values": ["urn:eudi:pid:1"] },
                "claim": [{ "path": ["age"], "values": [invalid_value] }]
            }));
            assert!(result.is_err(), "value should be rejected");
        }
    }

    #[rstest]
    #[case("registry_uri")]
    #[case("info_uri")]
    #[case("privacy_policy")]
    #[case("certificate_policy")]
    fn reject_malformed_top_level_url(#[case] field: &str) {
        let mut json = valid_payload_json();
        json[field] = json!("not a URL");

        assert!(serde_json::from_value::<UncheckedRegistrationCertificate>(json).is_err());
    }

    #[test]
    fn reject_malformed_nested_urls() {
        let mut invalid_authority = valid_payload_json();
        invalid_authority["supervisory_authority"]["uri"] = json!("not a URL");
        assert!(serde_json::from_value::<UncheckedRegistrationCertificate>(invalid_authority).is_err());

        let mut invalid_status = valid_payload_json();
        invalid_status["status"]["uri"] = json!("not a URL");
        assert!(serde_json::from_value::<UncheckedRegistrationCertificate>(invalid_status).is_err());

        let mut invalid_annex_c_status: Value = serde_json::from_str(ANNEX_C_EXAMPLE).unwrap();
        invalid_annex_c_status["status"]["status_list"]["uri"] = json!("not a URL");
        assert!(serde_json::from_value::<UncheckedRegistrationCertificate>(invalid_annex_c_status).is_err());
    }

    #[test]
    fn registration_certificate_payload_types_use_jades_type() {
        assert_eq!(
            <ParsedRegistrationCertificate as jwt::JwtTyp>::TYP,
            jwt::jades_b_b::JADES_B_B_JWT_TYP
        );
        assert_eq!(
            <UncheckedRegistrationCertificate as jwt::JwtTyp>::TYP,
            jwt::jades_b_b::JADES_B_B_JWT_TYP
        );
    }
}
