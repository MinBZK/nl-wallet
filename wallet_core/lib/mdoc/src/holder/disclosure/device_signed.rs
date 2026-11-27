use coset::Header;
use crypto::keys::CredentialEcdsaKey;
use crypto::wscd::DisclosureWscd;
use indexmap::IndexMap;
use p256::PublicKey;
use p256::SecretKey;

use crate::errors::Result;
use crate::iso::*;
use crate::utils::cose::SignedCose;
use crate::utils::crypto::dh_hmac_key;
use crate::utils::serialization::TaggedBytes;
use crate::utils::serialization::cbor_serialize;

impl DeviceSigned {
    pub async fn new_signatures<K, W>(keys_and_challenges: Vec<(K, &[u8])>, wscd: &W) -> Result<Vec<DeviceSigned>>
    where
        K: CredentialEcdsaKey,
        W: DisclosureWscd<Key = K>,
    {
        let coses = SignedCose::sign_without_payload(keys_and_challenges, wscd, Header::default()).await?;

        coses
            .into_iter()
            .map(|cose| {
                // TODO Hold the `SignedCose` in an outgoing `DeviceSigned`. `cose.into_unverified()` parses the headers
                // that were just written, while the message is only serialized afterwards. (PVW-4132)
                let device_signed = DeviceSigned {
                    name_spaces: IndexMap::new().into(),
                    device_auth: DeviceAuth::DeviceSignature(cose.into_unverified()?),
                };

                Ok(device_signed)
            })
            .collect()
    }

    pub fn new_mac(
        private_key: &SecretKey,
        reader_pub_key: &PublicKey,
        session_transcript: &SessionTranscript,
        device_auth: &DeviceAuthenticationBytes,
    ) -> Result<DeviceSigned> {
        let key = dh_hmac_key(
            private_key,
            reader_pub_key,
            &cbor_serialize(&TaggedBytes(session_transcript))?,
            "EMacKey",
            32,
        )?;

        let cose = SignedCose::mac_without_payload(cbor_serialize(device_auth)?, &key);

        // TODO Hold the `SignedCose` in an outgoing `DeviceSigned`. `cose.into_unverified()` parses the headers that
        // were just written, while the message is only serialized afterwards. (PVW-4132)
        let device_signed = DeviceSigned {
            name_spaces: IndexMap::new().into(),
            device_auth: DeviceAuth::DeviceMac(cose.into_unverified()?),
        };
        Ok(device_signed)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crypto::examples::Examples;
    use crypto::server_keys::generate::Ca;
    use p256::SecretKey;
    use token_status_list::verification::client::mock::StatusListClientStub;
    use token_status_list::verification::verifier::RevocationVerifier;

    use crate::DeviceAuthenticationBytes;
    use crate::DeviceSigned;
    use crate::Document;
    use crate::examples::Example;
    use crate::examples::IsoCertTimeGenerator;
    use crate::holder::Mdoc;
    use crate::verifier::SUPPORTED_DEVICE_ALGORITHMS;
    use crate::verifier::SUPPORTED_ISSUER_ALGORITHMS;

    #[tokio::test]
    async fn test_mac_device_signed() {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let mdoc = Mdoc::new_example_resigned(&ca).await;

        let eph_reader_key = Examples::ephemeral_reader_key();
        let session_transcript = DeviceAuthenticationBytes::example().0.0.session_transcript;

        // We grab the private key directly from the `Examples` instead of obtaining a `LocalEcdsaKey` from `mdoc`,
        // because we need to access it directly in this test to convert it to a `SecretKey`.
        let secret_key = SecretKey::from(Examples::static_device_key().as_nonzero_scalar());

        let mac_device_signed = DeviceSigned::new_mac(
            &secret_key,
            &eph_reader_key.public_key(),
            &session_transcript,
            &DeviceAuthenticationBytes::example(),
        )
        .unwrap();

        let (mso, issuer_signed) = mdoc.into_components();
        let document = Document {
            doc_type: mso.doc_type,
            issuer_signed,
            device_signed: mac_device_signed,
            errors: None,
        };
        document
            .verify(
                Some(&eph_reader_key),
                &session_transcript,
                &IsoCertTimeGenerator,
                &ca.to_trust_anchors(),
                &RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(
                    ca.generate_issuer_status_list_mock().unwrap(),
                ))),
                SUPPORTED_ISSUER_ALGORITHMS.as_slice(),
                SUPPORTED_DEVICE_ALGORITHMS.as_slice(),
            )
            .await
            .unwrap();
    }
}
