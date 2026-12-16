use std::collections::HashSet;

use attestation_types::claim_path::ClaimPath;
use attestation_types::claim_path::MdocDataElementPath;
use indexmap::IndexMap;
use itertools::Itertools;
use utils::vec_at_least::VecNonEmpty;

use super::MissingAttributesError;
use crate::iso::disclosure::IssuerSigned;
use crate::iso::mdocs::Attributes;
use crate::utils::serialization::TaggedBytes;

/// Helper function for converting a claim path to a tuple of name space and element identifier.
/// This will return `None` if:
/// * Any of the path elements is not a key path.
/// * The claim path does not consist of two elements.
pub fn claim_path_to_mdoc_path(path: &VecNonEmpty<ClaimPath>) -> Option<(&str, &str)> {
    path.iter()
        .map(ClaimPath::try_key_path)
        .collect::<Option<Vec<_>>>()
        .and_then(|path| path.into_iter().collect_tuple())
}

impl IssuerSigned {
    /// Test if the [`IssuerSigned`] contains all of the attributes addressed by the paths. The resulting error, if
    /// any, will contain a list of missing attributes.
    pub fn matches_requested_attributes<'a>(
        &self,
        paths: impl IntoIterator<Item = &'a MdocDataElementPath>,
    ) -> Result<(), MissingAttributesError> {
        let missing_attributes = paths
            .into_iter()
            .filter(|path| {
                let attribute_present =
                    self.name_spaces
                        .as_ref()
                        .and_then(|name_spaces| {
                            name_spaces.as_ref().get(path.namespace()).map(|attributes| {
                                attributes.as_ref().iter().any(|TaggedBytes(signed_item)| {
                                    signed_item.element_identifier == path.data_element()
                                })
                            })
                        })
                        .unwrap_or(false);

                !attribute_present
            })
            .cloned()
            .collect::<HashSet<_>>();

        if !missing_attributes.is_empty() {
            return Err(MissingAttributesError(missing_attributes));
        }

        Ok(())
    }

    /// Prune the [`IssuerSigned`] of any attributes that are not addressed by the paths. This may result in its
    /// `name_spaces` field to be set to `None`.
    pub fn into_attribute_subset<'a>(
        self,
        paths: impl IntoIterator<Item = &'a MdocDataElementPath>,
    ) -> Result<Self, MissingAttributesError> {
        let paths = paths.into_iter().collect_vec();
        self.matches_requested_attributes(paths.iter().copied())?;

        let requested = paths
            .iter()
            .map(|path| (path.namespace(), path.data_element()))
            .collect::<HashSet<_>>();

        // Remove all of the attributes that are not addressed by a path,
        // which may cause name_spaces to be returned as None.
        let name_spaces = self.name_spaces.and_then(|name_spaces| {
            name_spaces
                .into_iter()
                .flat_map(|(name_space, attributes)| {
                    let attributes = attributes
                        .into_inner()
                        .into_iter()
                        .filter(|TaggedBytes(signed_item)| {
                            requested.contains(&(name_space.as_str(), signed_item.element_identifier.as_str()))
                        })
                        .collect_vec();

                    // This will return None if the attributes are empty and will subsequently be filtered out.
                    Attributes::try_from(attributes)
                        .ok()
                        .map(|attributes| (name_space, attributes))
                })
                .collect::<IndexMap<_, _>>()
                .try_into()
                .ok()
        });

        Ok(Self { name_spaces, ..self })
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::collections::HashSet;

    use attestation_types::claim_path::MdocDataElementPath;
    use itertools::Itertools;
    use rstest::rstest;

    use super::super::MissingAttributesError;
    use crate::IssuerNameSpaces;
    use crate::examples::Example;
    use crate::iso::disclosure::DeviceResponse;
    use crate::iso::disclosure::IssuerSigned;
    use crate::utils::serialization::TaggedBytes;

    fn issuer_signed_example() -> IssuerSigned {
        DeviceResponse::example()
            .documents
            .unwrap()
            .into_iter()
            .next()
            .unwrap()
            .issuer_signed
    }

    fn path(namespace: &str, data_element: &str) -> MdocDataElementPath {
        MdocDataElementPath::new(namespace.to_string(), data_element.to_string())
    }

    #[rstest]
    #[case(vec![], None)]
    #[case(vec![path("org.iso.18013.5.1", "family_name")], None)]
    #[case(
        vec![
            path("org.iso.18013.5.1", "family_name"),
            path("org.iso.18013.5.1", "issue_date"),
            path("org.iso.18013.5.1", "expiry_date"),
            path("org.iso.18013.5.1", "document_number"),
            path("org.iso.18013.5.1", "portrait"),
            path("org.iso.18013.5.1", "driving_privileges"),
        ],
        None,
    )]
    #[case(
        vec![path("org.iso.18013.5.1", "is_rich")],
        Some(vec![path("org.iso.18013.5.1", "is_rich")].into_iter().collect()),
    )]
    #[case(
        vec![
            path("org.iso.18013.5.1", "family_name"),
            path("org.iso.18013.5.1", "is_rich"),
        ],
        Some(vec![path("org.iso.18013.5.1", "is_rich")].into_iter().collect()),
    )]
    #[case(
        vec![
            path("org.iso.18013.5.1", "family_name"),
            path("vroom", "driving_privileges"),
        ],
        Some(vec![path("vroom", "driving_privileges")].into_iter().collect()),
    )]
    fn test_issuer_signed_matches_requested_attributes(
        #[case] claim_paths: Vec<MdocDataElementPath>,
        #[case] expected_missing_attributes: Option<HashSet<MdocDataElementPath>>,
    ) {
        let matches = issuer_signed_example().matches_requested_attributes(&claim_paths);

        match expected_missing_attributes {
            None => matches.expect("should match requested attributes"),
            Some(attributes) => {
                assert_matches!(
                    matches.expect_err("should match not requested attributes"),
                    MissingAttributesError(missing_attributes)
                        if missing_attributes == attributes
                );
            }
        }
    }

    #[derive(Debug)]
    enum IntoAttributeSubsetResult<'a> {
        Success(HashSet<(&'a str, &'a str)>),
        Failure(HashSet<MdocDataElementPath>),
    }

    #[rstest]
    #[case(vec![], IntoAttributeSubsetResult::Success(HashSet::new()))]
    #[case(
        vec![path("foo", "bar"), path("bleh", "blah")],
        IntoAttributeSubsetResult::Failure(HashSet::from([path("foo", "bar"), path("bleh", "blah")])),
    )]
    #[case(
        vec![path("org.iso.18013.5.1", "family_name")],
        IntoAttributeSubsetResult::Success(HashSet::from([("org.iso.18013.5.1", "family_name")])),
    )]
    #[case(
        vec![
            path("org.iso.18013.5.1", "family_name"),
            path("org.iso.18013.5.1", "issue_date"),
            path("org.iso.18013.5.1", "expiry_date"),
            path("org.iso.18013.5.1", "document_number"),
            path("org.iso.18013.5.1", "portrait"),
            path("org.iso.18013.5.1", "driving_privileges"),
        ],
        IntoAttributeSubsetResult::Success(HashSet::from([
            ("org.iso.18013.5.1", "family_name"),
            ("org.iso.18013.5.1", "issue_date"),
            ("org.iso.18013.5.1", "expiry_date"),
            ("org.iso.18013.5.1", "document_number"),
            ("org.iso.18013.5.1", "portrait"),
            ("org.iso.18013.5.1", "driving_privileges"),
        ])),
    )]
    #[case(
        vec![path("org.iso.18013.5.1", "family_name"), path("foo", "bar")],
        IntoAttributeSubsetResult::Failure(HashSet::from([path("foo", "bar")])),
    )]
    fn test_issuer_signed_into_attribute_subset(
        #[case] claim_paths: Vec<MdocDataElementPath>,
        #[case] expected_result: IntoAttributeSubsetResult,
    ) {
        let source_issuer_signed = issuer_signed_example();
        let dest_issuer_signed_result = source_issuer_signed.clone().into_attribute_subset(&claim_paths);

        let expected_attribute_paths = match expected_result {
            IntoAttributeSubsetResult::Success(expected_attribute_paths) => expected_attribute_paths,
            IntoAttributeSubsetResult::Failure(expected_missing_paths) => {
                let MissingAttributesError(missing_paths) =
                    dest_issuer_signed_result.expect_err("getting IssuerSigned attribute subset should not succeed");

                assert_eq!(missing_paths, expected_missing_paths);

                return;
            }
        };

        let dest_issuer_signed =
            dest_issuer_signed_result.expect("getting IssuerSigned attribute subset should succeed");

        assert_eq!(source_issuer_signed.issuer_auth, dest_issuer_signed.issuer_auth);

        let (source_name_spaces, dest_name_spaces) = [source_issuer_signed, dest_issuer_signed]
            .into_iter()
            .map(|issuer_signed| {
                issuer_signed
                    .name_spaces
                    .map(IssuerNameSpaces::into_inner)
                    .unwrap_or_default()
            })
            .collect_tuple()
            .unwrap();

        // Determine the set of paths present in the destination, while checking
        // that each item is present in the source and matches that item exactly.
        let dest_attribute_paths = dest_name_spaces
            .iter()
            .flat_map(|(name_space, attributes)| {
                attributes.as_ref().iter().map(|TaggedBytes(item)| {
                    let path = (name_space.as_str(), item.element_identifier.as_str());

                    let source_item = source_name_spaces.get(name_space.as_str()).and_then(|attributes| {
                        attributes.as_ref().iter().find_map(|TaggedBytes(source_item)| {
                            (source_item.element_identifier == item.element_identifier).then_some(source_item)
                        })
                    });

                    assert_eq!(source_item, Some(item));

                    path
                })
            })
            .collect::<HashSet<_>>();

        let mdoc_paths = claim_paths
            .iter()
            .map(|path| (path.namespace(), path.data_element()))
            .collect::<HashSet<_>>();

        // Check that all paths present in the destination were actually
        // requested and that this matches the expected paths.
        assert!(dest_attribute_paths.is_subset(&mdoc_paths));
        assert_eq!(dest_attribute_paths, expected_attribute_paths);

        // Of all the items that were not moved from the source to the destination,
        // check that they were indeed not present in the source.
        let contains_unmoved_item = mdoc_paths
            .difference(&dest_attribute_paths)
            .any(|(name_space, element_id)| {
                source_name_spaces
                    .get(*name_space)
                    .map(|attributes| {
                        attributes
                            .as_ref()
                            .iter()
                            .any(|TaggedBytes(item)| item.element_identifier == *element_id)
                    })
                    .unwrap_or(false)
            });

        assert!(!contains_unmoved_item);
    }
}
