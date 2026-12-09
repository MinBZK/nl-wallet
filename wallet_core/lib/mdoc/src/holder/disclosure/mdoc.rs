use attestation_types::claim_path::MdocDataElementPath;
use p256::ecdsa::VerifyingKey;

use super::super::Mdoc;
use super::MissingAttributesError;
use crate::errors::Result;
use crate::iso::disclosure::IssuerSigned;
use crate::iso::mdocs::DeviceKey;
use crate::iso::mdocs::DocType;

#[derive(Debug, Clone)]
pub struct PartialMdoc {
    pub(super) doc_type: DocType,
    pub(super) issuer_signed: IssuerSigned,
    device_key: DeviceKey,
}

impl PartialMdoc {
    pub fn try_new<'a>(
        mdoc: Mdoc,
        paths: impl IntoIterator<Item = &'a MdocDataElementPath>,
    ) -> std::result::Result<Self, MissingAttributesError> {
        let (mso, issuer_signed) = mdoc.into_components();

        let issuer_signed = issuer_signed.into_attribute_subset(paths)?;

        let partial_mdoc = Self {
            doc_type: mso.doc_type,
            issuer_signed,
            device_key: mso.device_key_info.device_key,
        };

        Ok(partial_mdoc)
    }

    pub fn doc_type(&self) -> &str {
        &self.doc_type
    }

    pub fn issuer_signed(&self) -> &IssuerSigned {
        &self.issuer_signed
    }

    pub fn into_issuer_signed(self) -> IssuerSigned {
        self.issuer_signed
    }

    pub fn public_key(&self) -> Result<VerifyingKey> {
        Ok((&self.device_key).try_into()?)
    }
}

#[cfg(any(test, feature = "test"))]
mod examples {

    use std::sync::LazyLock;

    use attestation_types::claim_path::MdocDataElementPath;
    use attestation_types::pid_constants::PID_MDOC_DOCTYPE;
    use crypto::mock_remote::MockRemoteEcdsaKey;
    use crypto::server_keys::generate::Ca;
    use futures::FutureExt;

    use super::PartialMdoc;
    use crate::holder::Mdoc;
    use crate::iso::mdocs::MdocStatus;

    static PID_EXAMPLE_CLAIM_PATHS: LazyLock<Vec<MdocDataElementPath>> = LazyLock::new(|| {
        ["bsn", "given_name", "family_name"]
            .iter()
            .map(|attr| MdocDataElementPath::new(PID_MDOC_DOCTYPE.to_string(), attr.to_string()))
            .collect()
    });

    impl PartialMdoc {
        /// Create a mock [`DisclosureMdoc`] with all the attributes from the PID example.
        pub fn new_mock_with_ca_and_key(ca: &Ca, device_key: &MockRemoteEcdsaKey) -> Self {
            let mdoc = Mdoc::new_mock_with_ca_and_key(ca, device_key).now_or_never().unwrap();

            Self::try_new(mdoc, PID_EXAMPLE_CLAIM_PATHS.iter()).unwrap()
        }

        pub fn new_mock_with_ca_key_and_status(
            ca: &Ca,
            device_key: &MockRemoteEcdsaKey,
            status: Option<MdocStatus>,
        ) -> Self {
            let mdoc = Mdoc::new_mock_with_ca_key_and_status(ca, device_key, status)
                .now_or_never()
                .unwrap();

            Self::try_new(mdoc, PID_EXAMPLE_CLAIM_PATHS.iter()).unwrap()
        }
    }
}
