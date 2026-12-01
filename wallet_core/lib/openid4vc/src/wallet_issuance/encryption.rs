use derive_more::Constructor;
use error_category::ErrorCategory;
use itertools::Itertools;
use jwe::algorithm::CompressionAlgorithm;
use jwe::algorithm::EcdhAlgorithm;
use jwe::algorithm::EncryptionAlgorithm;
use jwe::encryption::JwePublicKey;
use jwe::error::EcdhPublicJwkError;
use jwk_simple::Algorithm;
use nonempty_collections::NESet;
use serde::Deserialize;
use serde::Serialize;
use serde_with::DisplayFromStr;
use serde_with::serde_as;
use utils::vec_at_least::VecNonEmpty;

use crate::jwe::JweCompressionAlgorithm;
use crate::jwe::JweEncryptionAlgorithm;
use crate::metadata::issuer_metadata::CredentialRequestEncryption;
use crate::metadata::issuer_metadata::CredentialResponseEncryption;
use crate::metadata::issuer_metadata::IssuerMetadata;

/// The order of preference of the Credential Response key algorithm. Since key wrapping does not provide appreciable
/// benefit in this scenario, prefer not to use it. However, if the Issuer indicates that key wrapping has to be used,
/// prefer the largest AES key length.
const PREFERRED_RESPONSE_ALGORITHMS: &[EcdhAlgorithm] = &[
    EcdhAlgorithm::EcdhEs,
    EcdhAlgorithm::EcdhEsA256kw,
    EcdhAlgorithm::EcdhEsA192kw,
    EcdhAlgorithm::EcdhEsA128kw,
];

#[derive(Debug, thiserror::Error, ErrorCategory)]
pub enum EncryptionMetadataError {
    #[error(
        "response encryption is required, but the Issuer did not provide \"credential_request_encryption\" metadata"
    )]
    #[category(critical)]
    MissingRequestEncryptionMetadata,

    #[error(
        "no suitable request encryption JWK candidate received: {}",
        .0.iter().join(", ")
    )]
    #[category(pd)]
    NoSupportedJwk(VecNonEmpty<CredentialRequestJwkError>),

    #[error("no supported request encryption algorithm found among those listed: {}", .0.iter().join(", "))]
    #[category(pd)]
    NoSupportedRequestEncryptionAlgorithm(NESet<JweEncryptionAlgorithm>),

    #[error("no supported response key algorithm found among those listed: {}", .0.iter().join(", "))]
    #[category(pd)]
    NoSupportedResponseKeyAlgorithm(NESet<Algorithm>),

    #[error("no supported response encryption algorithm found among those listed: {}", .0.iter().join(", "))]
    #[category(pd)]
    NoSupportedResponseEncryptionAlgorithm(NESet<JweEncryptionAlgorithm>),
}

#[derive(Debug, thiserror::Error)]
pub enum CredentialRequestJwkError {
    #[error("unsupported or inconsistent JWK: {0}")]
    EcdhJwk(#[source] EcdhPublicJwkError),

    #[error("JWK does not have a \"kid\" value")]
    MissingKid,
}

/// Data type that is the result of selecting both the Credential Request and Response parameters amongst those offered
/// by the Issuer in its Issuer Metadata. The Wallet uses these parameters when sending Credential Requests and
/// receiving Credential Responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Constructor)]
pub(crate) struct CredentialMessageEncryptionParameters {
    pub request_parameters: CredentialRequestEncryptionParameters,

    pub response_parameters: Option<CredentialResponseEncryptionParameters>,
}

/// Data type that is the result of selecting a Credential Request encryption JWK to use amongst those present in the
/// Issuer Metadata. The Wallet uses the values within this type to encrypt Credential Requests before sending them to
/// the Issuer.
#[serde_as]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Constructor)]
pub(crate) struct CredentialRequestEncryptionParameters {
    pub public_key: JwePublicKey,

    #[serde_as(as = "DisplayFromStr")]
    pub encryption_algorithm: EncryptionAlgorithm,

    #[serde_as(as = "Option<DisplayFromStr>")]
    pub compression: Option<CompressionAlgorithm>,
}

/// Data type that is the result of selecting a Credential Response encryption parameters amongst those offered in the
/// Issuer Metadata. This consists of the selected candidate for the `alg` value and the candidate for the `enc` value.
#[serde_as]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Constructor)]
pub(crate) struct CredentialResponseEncryptionParameters {
    #[serde_as(as = "DisplayFromStr")]
    pub key_algorithm: EcdhAlgorithm,

    #[serde_as(as = "DisplayFromStr")]
    pub encryption_algorithm: EncryptionAlgorithm,
}

impl IssuerMetadata {
    pub(crate) fn select_encryption_parameters(
        &self,
    ) -> Result<Option<CredentialMessageEncryptionParameters>, EncryptionMetadataError> {
        let credential_response_encryption_required = self
            .credential_response_encryption
            .as_ref()
            .is_some_and(|response_encryption| response_encryption.encryption_required);

        if credential_response_encryption_required && self.credential_request_encryption.is_none() {
            return Err(EncryptionMetadataError::MissingRequestEncryptionMetadata);
        }

        let request_parameters = self
            .credential_request_encryption
            .as_ref()
            .and_then(|request_encryption| {
                request_encryption
                    .select_encryption_parameters(credential_response_encryption_required)
                    .transpose()
            })
            .transpose()?;

        // If Credential Request encryption is not provided by the Issuer or if the Wallet supports none of the options
        // offered, OpenID4VCI mandates that Credential Response encryption should not be used either, so we need not
        // consider `credential_response_encryption`.
        let Some(request_parameters) = request_parameters else {
            return Ok(None);
        };

        let response_encryption_algorithm = self
            .credential_response_encryption
            .as_ref()
            .and_then(|response_encryption| response_encryption.select_encryption_parameters().transpose())
            .transpose()?;

        let parameters = CredentialMessageEncryptionParameters::new(request_parameters, response_encryption_algorithm);

        Ok(Some(parameters))
    }
}

impl CredentialRequestEncryption {
    /// Selection algorithm for the JWKs present in the `credential_request_encryption` section of the Issuer Metadata.
    /// If the metadata indicates that either request or response encryption is mandatory through their respective
    /// `encryption_required` fields, this will return an error if none of the JWKs contain a valid and supported public
    /// key. If encryption is optional, this method will return `None`.
    fn select_encryption_parameters(
        &self,
        credential_response_encryption_required: bool,
    ) -> Result<Option<CredentialRequestEncryptionParameters>, EncryptionMetadataError> {
        // Find the first JWK that both contains a `kid` value and is supported and internally consistent, while
        // collecting an error for each JWK that does not meet these criteria. Note that, according to the OpenID4VCI
        // spec, every advertised Credential Request encryption JWK must have a `kid` value. For our purposes it is only
        // relevant that the selected JWK has one.
        let mut jwk_errors = Vec::new();
        let public_key = self.jwks.keys.iter().find_map(|jwk| {
            if jwk.kid().is_none() {
                jwk_errors.push(CredentialRequestJwkError::MissingKid);

                return None;
            }

            match JwePublicKey::try_from_jwk(jwk) {
                Ok(public_key) => Some(public_key),
                Err(error) => {
                    jwk_errors.push(CredentialRequestJwkError::EcdhJwk(error));

                    None
                }
            }
        });

        let Some(public_key) = public_key else {
            if self.encryption_required || credential_response_encryption_required {
                // If no supported JWK is found and encryption is mandatory, return an error containing all of the JWK
                // errors encountered.
                return Err(EncryptionMetadataError::NoSupportedJwk(jwk_errors.try_into().expect(
                    "self.jwks.keys is non-empty and none of the JWKs parsed successfully",
                )));
            } else {
                // If encryption is optional, succeed and return no encryption parameters.
                return Ok(None);
            }
        };

        // Amongst the supported encryption algorithms, pick one based on preference.
        let Some(encryption_algorithm) = JweEncryptionAlgorithm::find_preferred_known(&self.enc_values_supported)
        else {
            if self.encryption_required || credential_response_encryption_required {
                // Return an error if all of them are unsupported and encryption is mandatory.
                return Err(EncryptionMetadataError::NoSupportedRequestEncryptionAlgorithm(
                    self.enc_values_supported.clone(),
                ));
            } else {
                // If encryption is optional, return no encryption parameters.
                return Ok(None);
            }
        };

        // Find the first compression algorithm that the Issuer supports, which will always be "deflate" as this is the
        // only one known.
        let compression = self
            .zip_values_supported
            .iter()
            .find_map(|compression| match compression {
                JweCompressionAlgorithm::Known(compression) => Some(*compression),
                JweCompressionAlgorithm::Unknown(_) => None,
            });

        let parameters = CredentialRequestEncryptionParameters::new(public_key, encryption_algorithm, compression);

        Ok(Some(parameters))
    }
}

impl CredentialResponseEncryption {
    /// Selection of both the `alg` and `enc` values to be used for Credential Response encryption, based on those
    /// options presented in the `credential_response_encryption` section of the Issuer Metadata. If the metadata
    /// indicates that response encryption is mandatory through the `encryption_required` field, this will return an
    /// error if a valid value cannot be selected for either of these. If encryption is optional, this method will
    /// return `None`.
    ///
    /// Note that the `zip_values_supported` field is intentionally not considered, as in order to prevent zip bombs, we
    /// do not wish to receive a JWE payload that is compressed using Deflate.
    fn select_encryption_parameters(
        &self,
    ) -> Result<Option<CredentialResponseEncryptionParameters>, EncryptionMetadataError> {
        // Amongst the offered known JWK key algorithms, pick one based on preference.
        let Some(key_algorithm) = PREFERRED_RESPONSE_ALGORITHMS
            .iter()
            .copied()
            .find(|algorithm| self.alg_values_supported.contains(&(*algorithm).into()))
        else {
            if self.encryption_required {
                // Return an error if all of the proposed key algorithms are unsupported and encryption is mandatory.
                return Err(EncryptionMetadataError::NoSupportedResponseKeyAlgorithm(
                    self.alg_values_supported.clone(),
                ));
            } else {
                // If encryption is optional, return no encryption parameters.
                return Ok(None);
            }
        };

        // Amongst the supported encryption algorithms, pick one based on preference.
        let Some(encryption_algorithm) = JweEncryptionAlgorithm::find_preferred_known(&self.enc_values_supported)
        else {
            if self.encryption_required {
                // Return an error if all of the proposed encryption algorithms are unsupported and encryption is
                // mandatory.
                return Err(EncryptionMetadataError::NoSupportedResponseEncryptionAlgorithm(
                    self.enc_values_supported.clone(),
                ));
            } else {
                // If encryption is optional, return no encryption parameters.
                return Ok(None);
            }
        };

        let parameters = CredentialResponseEncryptionParameters::new(key_algorithm, encryption_algorithm);

        Ok(Some(parameters))
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::collections::HashMap;
    use std::collections::HashSet;

    use jwe::algorithm::EcdhAlgorithm;
    use jwe::algorithm::EncryptionAlgorithm;
    use jwk_simple::Algorithm;
    use jwk_simple::EcCurve;
    use jwk_simple::EcParams;
    use jwk_simple::Key;
    use jwk_simple::KeyParams;
    use jwk_simple::KeyUse;
    use jwk_simple::RsaParams;
    use jwk_simple::encoding::Base64UrlBytes;
    use nonempty_collections::NESet;
    use nonempty_collections::nes;
    use p256::SecretKey;
    use p256::elliptic_curve::Generate;
    use p256::elliptic_curve::sec1::ToSec1Point;
    use rstest::rstest;
    use utils::vec_at_least::VecNonEmpty;
    use utils::vec_nonempty;

    use super::EncryptionMetadataError;
    use crate::jwe::JweEncryptionAlgorithm;
    use crate::jwks::Jwks;
    use crate::metadata::issuer_metadata::CredentialRequestEncryption;
    use crate::metadata::issuer_metadata::CredentialResponseEncryption;
    use crate::metadata::issuer_metadata::IssuerEndpoints;
    use crate::metadata::issuer_metadata::IssuerMetadata;

    fn ec_key(curve: EcCurve, index: Option<usize>) -> Key {
        let encoded_point = SecretKey::generate().public_key().to_sec1_point(false);

        let key = Key::new(KeyParams::Ec(EcParams::new_public(
            curve,
            encoded_point.x().unwrap().to_vec().into(),
            encoded_point.y().unwrap().to_vec().into(),
        )))
        .with_alg(Algorithm::EcdhEs)
        .with_use(KeyUse::Encryption);

        if let Some(index) = index {
            key.with_kid(format!("ec-key-{index}"))
        } else {
            key
        }
    }

    fn valid_ec_key(index: usize) -> Key {
        ec_key(EcCurve::P256, Some(index))
    }

    fn invalid_ec_key(index: usize) -> Key {
        ec_key(EcCurve::P521, Some(index))
    }

    fn ec_key_without_kid() -> Key {
        ec_key(EcCurve::P256, None)
    }

    fn rsa_key(index: usize) -> Key {
        Key::new(KeyParams::Rsa(RsaParams::new_public(
            Base64UrlBytes::new(vec![1, 2, 3]),
            Base64UrlBytes::new(vec![1, 0, 1]),
        )))
        .with_kid(format!("rsa-key-{index}"))
        .with_alg(Algorithm::Rs256)
        .with_use(KeyUse::Encryption)
    }

    fn credential_request_encryption_with_algs(
        keys: VecNonEmpty<Key>,
        enc_values_supported: NESet<JweEncryptionAlgorithm>,
        encryption_required: bool,
    ) -> CredentialRequestEncryption {
        CredentialRequestEncryption {
            jwks: Jwks::new(keys),
            enc_values_supported,
            zip_values_supported: HashSet::new(),
            encryption_required,
        }
    }

    fn credential_request_encryption(keys: VecNonEmpty<Key>, encryption_required: bool) -> CredentialRequestEncryption {
        credential_request_encryption_with_algs(
            keys,
            nes![EncryptionAlgorithm::A128Gcm.into(), EncryptionAlgorithm::A256Gcm.into()],
            encryption_required,
        )
    }

    fn credential_response_encryption_with_both_algs(
        alg_values_supported: NESet<Algorithm>,
        enc_values_supported: NESet<JweEncryptionAlgorithm>,
        encryption_required: bool,
    ) -> CredentialResponseEncryption {
        CredentialResponseEncryption {
            alg_values_supported,
            enc_values_supported,
            zip_values_supported: HashSet::new(),
            encryption_required,
        }
    }

    fn credential_response_encryption_with_key_algs(
        alg_values_supported: NESet<Algorithm>,
        encryption_required: bool,
    ) -> CredentialResponseEncryption {
        credential_response_encryption_with_both_algs(
            alg_values_supported,
            nes![EncryptionAlgorithm::A192Gcm.into(), EncryptionAlgorithm::A128Gcm.into()],
            encryption_required,
        )
    }

    fn credential_response_encryption(encryption_required: bool) -> CredentialResponseEncryption {
        credential_response_encryption_with_key_algs(
            nes![Algorithm::EcdhEsA128kw, Algorithm::EcdhEsA256kw],
            encryption_required,
        )
    }

    fn issuer_metadata(
        credential_request_encryption: Option<CredentialRequestEncryption>,
        credential_response_encryption: Option<CredentialResponseEncryption>,
    ) -> IssuerMetadata {
        // Include the encryption parameters in bare-minimum Issuer Metadata.
        let credential_issuer = "https://example.com/issuer".parse().unwrap();
        let endpoints = IssuerEndpoints::new_mock(&credential_issuer);

        IssuerMetadata {
            credential_issuer: "https://example.com/issuer".parse().unwrap(),
            authorization_servers: None,
            endpoints,
            credential_request_encryption,
            credential_response_encryption,
            batch_credential_issuance: None,
            display: None,
            issuer_info: None,
            credential_configurations_supported: HashMap::new(),
        }
    }

    #[rstest]
    #[case::request_encryption_unsupported_response_encryption_unsupported(None, None)]
    #[case::request_encryption_unsupported_response_encryption_optional(
        None,
        Some((nes![Algorithm::EcdhEsA192kw, Algorithm::EcdhEs], false, EcdhAlgorithm::EcdhEs)),
    )]
    #[case::request_encryption_optional_response_encryption_unsupported(Some(false), None)]
    #[case::request_encryption_required_response_encryption_unsupported(Some(true), None)]
    #[case::request_encryption_optional_response_encryption_optional(
        Some(false),
        Some((nes![Algorithm::EcdhEsA192kw, Algorithm::EcdhEsA256kw], false, EcdhAlgorithm::EcdhEsA256kw)),
    )]
    #[case::request_encryption_required_response_encryption_optional(
        Some(true),
        Some((nes![Algorithm::EcdhEsA128kw, Algorithm::EcdhEsA192kw], false, EcdhAlgorithm::EcdhEsA192kw)),
    )]
    #[case::request_encryption_optional_response_encryption_required(
        Some(false),
        Some((nes![Algorithm::EcdhEsA256kw, Algorithm::EcdhEs], true, EcdhAlgorithm::EcdhEs)),
    )]
    #[case::request_encryption_required_response_encryption_required(
        Some(true),
        Some((nes![Algorithm::EcdhEsA128kw, Algorithm::EcdhEs], true, EcdhAlgorithm::EcdhEs)),
    )]
    fn test_ok(
        #[case] request_encryption_required: Option<bool>,
        #[case] response_encryption_options: Option<(NESet<Algorithm>, bool, EcdhAlgorithm)>,
    ) {
        // Given a list of JWKs, the selection procedure should choose the first one that is supported and validates
        // correctly. Additionally, it should select algorithms to be used for Credential Response encryption.
        let credential_request_encryption = request_encryption_required.map(|request_encryption_required| {
            credential_request_encryption(
                vec_nonempty![invalid_ec_key(0), rsa_key(1), valid_ec_key(2), valid_ec_key(3)],
                request_encryption_required,
            )
        });
        let (credential_response_encryption, expected_response_key_alg) = response_encryption_options
            .map(|(alg_values_supported, encryption_required, expected_key_alg)| {
                let response_encryption =
                    credential_response_encryption_with_key_algs(alg_values_supported, encryption_required);

                (response_encryption, expected_key_alg)
            })
            .unzip();

        let parameters = issuer_metadata(credential_request_encryption, credential_response_encryption)
            .select_encryption_parameters()
            .expect("selecting encryption parameters from issuer metadata should succeed");

        if request_encryption_required.is_some() {
            let parameters = parameters.expect("a public key should be selected");

            assert_eq!(parameters.request_parameters.public_key.id(), Some("ec-key-2"));
            assert_eq!(
                parameters.request_parameters.encryption_algorithm,
                EncryptionAlgorithm::A256Gcm
            );
            assert_eq!(parameters.request_parameters.compression, None);

            if let Some(expected_key_alg) = expected_response_key_alg {
                let response_parameters = parameters
                    .response_parameters
                    .expect("credential response encryption parameters should be selected");

                // Check that the preferred response key algorithm is selected.
                assert_eq!(response_parameters.key_algorithm, expected_key_alg);
                assert_eq!(response_parameters.encryption_algorithm, EncryptionAlgorithm::A192Gcm);
            } else {
                assert!(parameters.response_parameters.is_none());
            }
        } else {
            assert!(parameters.is_none());
        }
    }

    #[test]
    fn test_error_missing_request_encryption_metadata() {
        // Issuer Metadata that indicates that Credential Response encryption is required but fails to provide
        // Credential Request encryption parameters should lead to an error.
        let error = issuer_metadata(None, Some(credential_response_encryption(true)))
            .select_encryption_parameters()
            .expect_err("selecting encryption parameters from issuer metadata should fail");

        assert_matches!(error, EncryptionMetadataError::MissingRequestEncryptionMetadata);
    }

    #[rstest]
    fn test_error_no_supported_jwk(
        #[values(
            /// request_encryption_optional
            false,
            /// request_encryption_required
            true
        )]
        request_encryption_required: bool,
        #[values(
            /// response_encryption_unsupported
            None,
            /// response_encryption_optional
            Some(false),
            /// response_encryption_required
            Some(true)
        )]
        response_encryption_required: Option<bool>,
    ) {
        // If all of the JWKs are lacking a `kid`, are invalid or use unsupported algorithms, the selection procedure
        // should return an error only if either encryption is mandatory. Otherwise, it should return `None`.
        let credential_request_encryption = credential_request_encryption(
            vec_nonempty![
                ec_key_without_kid(),
                invalid_ec_key(1),
                invalid_ec_key(2),
                rsa_key(3),
                invalid_ec_key(4),
                rsa_key(5),
                ec_key_without_kid(),
            ],
            request_encryption_required,
        );
        let credential_response_encryption = response_encryption_required.map(credential_response_encryption);

        let result = issuer_metadata(Some(credential_request_encryption), credential_response_encryption)
            .select_encryption_parameters();

        if request_encryption_required || response_encryption_required.unwrap_or_default() {
            let error = result.expect_err("selecting encryption parameters from issuer metadata should fail");

            assert_matches!(
                error,
                EncryptionMetadataError::NoSupportedJwk(errors) if errors.len().get() == 7
            );
        } else {
            let parameters = result.expect("selecting encryption parameters from issuer metadata should succeed");

            assert!(parameters.is_none());
        }
    }

    #[rstest]
    fn test_error_no_supported_request_encryption_algorithm(
        #[values(
            /// request_encryption_optional
            false,
            /// request_encryption_required
            true
        )]
        request_encryption_required: bool,
        #[values(
            /// response_encryption_unsupported
            None,
            /// response_encryption_optional
            Some(false),
            /// response_encryption_required
            Some(true)
        )]
        response_encryption_required: Option<bool>,
    ) {
        // If the metadata only contains unsupported encryption algorithms, the selection procedure should return an
        // error only if either encryption is mandatory. Otherwise, it should return `None`.
        let enc_values_supported = nes![
            JweEncryptionAlgorithm::Unknown("foo".to_string()),
            JweEncryptionAlgorithm::Unknown("bar".to_string())
        ];
        let credential_request_encryption = credential_request_encryption_with_algs(
            vec_nonempty![valid_ec_key(0), valid_ec_key(1), valid_ec_key(2)],
            enc_values_supported.clone(),
            request_encryption_required,
        );
        let credential_response_encryption = response_encryption_required.map(credential_response_encryption);

        let result = issuer_metadata(Some(credential_request_encryption), credential_response_encryption)
            .select_encryption_parameters();

        if request_encryption_required || response_encryption_required.unwrap_or_default() {
            let error = result.expect_err("selecting encryption parameters from issuer metadata should fail");

            assert_matches!(
                error,
                EncryptionMetadataError::NoSupportedRequestEncryptionAlgorithm(algs)
                    if algs == enc_values_supported
            );
        } else {
            let parameters = result.expect("selecting encryption parameters from issuer metadata should succeed");

            assert!(parameters.is_none());
        }
    }

    #[rstest]
    fn test_error_no_supported_response_key_algorithm(
        #[values(
            /// response_encryption_optional
            false,
            /// response_encryption_required
            true
        )]
        response_encryption_required: bool,
    ) {
        // If the metadata only contains unsupported key algorithms, the selection procedure should return an error only
        // if response encryption is mandatory. Otherwise, it should return `None`.
        let alg_values_supported = nes![Algorithm::A128kw, Algorithm::RsaOaep256];
        let credential_request_encryption = credential_request_encryption(
            vec_nonempty![invalid_ec_key(0), rsa_key(1), valid_ec_key(2), valid_ec_key(3)],
            false,
        );
        let credential_response_encryption = credential_response_encryption_with_both_algs(
            alg_values_supported.clone(),
            nes![EncryptionAlgorithm::A192Gcm.into(), EncryptionAlgorithm::A128Gcm.into()],
            response_encryption_required,
        );

        let result = issuer_metadata(
            Some(credential_request_encryption),
            Some(credential_response_encryption),
        )
        .select_encryption_parameters();

        if response_encryption_required {
            let error = result.expect_err("selecting encryption parameters from issuer metadata should fail");

            assert_matches!(
                error,
                EncryptionMetadataError::NoSupportedResponseKeyAlgorithm(algs)
                    if algs == alg_values_supported
            );
        } else {
            let parameters = result
                .expect("selecting encryption parameters from issuer metadata should succeed")
                .expect("a public key should be selected");

            assert!(parameters.response_parameters.is_none());
        }
    }

    #[rstest]
    fn test_error_no_supported_response_encryption_algorithm(
        #[values(
            /// response_encryption_optional
            false,
            /// response_encryption_required
            true
        )]
        response_encryption_required: bool,
    ) {
        // If the metadata only contains unsupported encryption algorithms, the selection procedure should return an
        // error only if response encryption is mandatory. Otherwise, it should return `None`.
        let enc_values_supported = nes![
            JweEncryptionAlgorithm::Unknown("foo".to_string()),
            JweEncryptionAlgorithm::Unknown("bar".to_string())
        ];
        let credential_request_encryption = credential_request_encryption(
            vec_nonempty![invalid_ec_key(0), rsa_key(1), valid_ec_key(2), valid_ec_key(3)],
            false,
        );
        let credential_response_encryption = credential_response_encryption_with_both_algs(
            nes![Algorithm::EcdhEsA128kw, Algorithm::EcdhEsA256kw],
            enc_values_supported.clone(),
            response_encryption_required,
        );

        let result = issuer_metadata(
            Some(credential_request_encryption),
            Some(credential_response_encryption),
        )
        .select_encryption_parameters();

        if response_encryption_required {
            let error = result.expect_err("selecting encryption parameters from issuer metadata should fail");

            assert_matches!(
                error,
                EncryptionMetadataError::NoSupportedResponseEncryptionAlgorithm(algs)
                    if algs == enc_values_supported
            );
        } else {
            let parameters = result
                .expect("selecting encryption parameters from issuer metadata should succeed")
                .expect("a public key should be selected");

            assert!(parameters.response_parameters.is_none());
        }
    }
}
