use attestation_types::claim_path::ArrayIndex;
use attestation_types::claim_path::SdJwtClaimsPathPointer;
use attestation_types::claim_path::SdJwtPathComponent;
use utils::vec_at_least::VecNonEmpty;

/// Why a claims path pointer selects nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SelectionError {
    #[error("no claims found at claims path pointer")]
    Missing,

    #[error("claims path pointer component does not match the type of the claim")]
    TypeMismatch,
}

pub(crate) trait ClaimNode: Sized {
    /// A missing key drops this branch. A key on a non-object invalidates the whole selection.
    fn property(&self, key: &str) -> Result<Option<&Self>, ()>;
    fn elements(&self) -> Option<&[Self]>;
}

/// Resolve a typed claims path against a JSON-shaped value, keeping the concrete indices of wildcard matches.
pub(crate) fn select<'a, T: ClaimNode>(
    path: &SdJwtClaimsPathPointer,
    first: Option<&'a T>,
) -> Result<VecNonEmpty<(SdJwtClaimsPathPointer, &'a T)>, SelectionError> {
    let value = first.ok_or(SelectionError::Missing)?;

    let mut selected = vec![(SdJwtClaimsPathPointer::new(path.claim().clone(), Vec::new()), value)];
    for component in path.components() {
        let mut next = Vec::new();
        for (mut prefix, value) in selected {
            match component {
                SdJwtPathComponent::Key(key) => {
                    let child = value
                        .property(key.as_str())
                        .map_err(|()| SelectionError::TypeMismatch)?;
                    if let Some(child) = child {
                        prefix.push(component.clone());
                        next.push((prefix, child));
                    }
                }
                SdJwtPathComponent::Index(index) => {
                    let array = value.elements().ok_or(SelectionError::TypeMismatch)?;
                    if let Some(child) = index.get(array) {
                        prefix.push(component.clone());
                        next.push((prefix, child));
                    }
                }
                SdJwtPathComponent::All => {
                    let array = value.elements().ok_or(SelectionError::TypeMismatch)?;
                    next.extend(ArrayIndex::enumerate(array).map(|(index, child)| {
                        let mut path = prefix.clone();
                        path.push(SdJwtPathComponent::Index(index));
                        (path, child)
                    }));
                }
            }
        }
        selected = next;
    }
    VecNonEmpty::try_from(selected).map_err(|_| SelectionError::Missing)
}
